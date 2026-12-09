//! 1.x-compatible zip format (TRD §4.5.3). The manifest is written LAST so
//! hashes are computed in the same pass; 1.x finds it by name.

use ccb_core::hash::hex;
use ccb_core::{fsx, Error, IoCtx, Result};
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};

pub const MANIFEST: &str = "manifest.json";
pub const GLOBAL_DB: &str = "global/state.vscdb";

pub fn ws_db(hash: &str) -> String {
    format!("workspaces/{hash}/state.vscdb")
}
pub fn ws_json(hash: &str) -> String {
    format!("workspaces/{hash}/workspace.json")
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GlobalEntry {
    pub size_bytes: i64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorkspaceEntry {
    pub hash: String,
    #[serde(default)]
    pub project_path: String,
    pub size_bytes: i64,
    pub sha256: String,
}

/// 1.x fields first (unchanged), then additive 2.0 fields.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Manifest {
    #[serde(default)]
    pub tool_version: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub hostname: String,
    #[serde(default)]
    pub os: String,
    #[serde(default)]
    pub cursor_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global: Option<GlobalEntry>,
    #[serde(default)]
    pub workspaces: Vec<WorkspaceEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format_version: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

impl Manifest {
    pub fn new(app_name: &str, app_version: Option<String>, kind: &str) -> Manifest {
        Manifest {
            tool_version: ccb_core::VERSION.into(),
            created_at: ccb_core::fmt::rfc3339(std::time::SystemTime::now()),
            hostname: ccb_core::fmt::hostname(),
            os: if cfg!(target_os = "macos") { "darwin".into() } else { std::env::consts::OS.into() },
            cursor_version: app_version.clone(),
            global: None,
            workspaces: vec![],
            format: Some("ccb-archive".into()),
            format_version: Some(1),
            source: Some("grok".into()),
            app_name: Some(app_name.into()),
            app_version,
            kind: Some(kind.into()),
        }
    }
    /// Written by ccb 1.x (no 2.0 marker fields).
    pub fn is_v1x(&self) -> bool {
        self.format.is_none()
    }
    pub fn total_bytes(&self) -> i64 {
        self.global.as_ref().map_or(0, |g| g.size_bytes) + self.workspaces.iter().map(|w| w.size_bytes).sum::<i64>()
    }
}

pub struct ZipBuilder {
    zw: zip::ZipWriter<BufWriter<File>>,
    partial: PathBuf,
    dest: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct Finalized {
    pub path: PathBuf,
    pub sha256: String,
    pub size: u64,
}

fn zerr(p: &Path, e: impl std::fmt::Display) -> Error {
    Error::Format { archive: p.display().to_string(), detail: e.to_string() }
}

impl ZipBuilder {
    pub fn create(dest: &Path) -> Result<ZipBuilder> {
        if let Some(d) = dest.parent() {
            fsx::ensure_dir(d, true)?;
        }
        let partial = fsx::sibling(dest, "tmp");
        let f = File::create(&partial).ctx("create", &partial)?;
        Ok(ZipBuilder { zw: zip::ZipWriter::new(BufWriter::with_capacity(1 << 20, f)), partial, dest: dest.to_path_buf() })
    }

    fn opts(large: bool) -> zip::write::SimpleFileOptions {
        zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(6))
            .large_file(large)
            .unix_permissions(0o644)
    }

    /// Stream `src` into member `name`, returning (sha256, size) of the input.
    pub fn add_file(&mut self, name: &str, src: &Path, mut progress: impl FnMut(u64)) -> Result<(String, u64)> {
        let mut f = File::open(src).ctx("open", src)?;
        let len = f.metadata().ctx("stat", src)?.len();
        self.zw.start_file(name, Self::opts(len >= 0xFFFF_0000)).map_err(|e| zerr(&self.dest, e))?;
        let mut h = sha2::Sha256::new();
        let mut buf = vec![0u8; 1 << 20];
        let mut n = 0u64;
        loop {
            let k = f.read(&mut buf).ctx("read", src)?;
            if k == 0 {
                break;
            }
            h.update(&buf[..k]);
            self.zw.write_all(&buf[..k]).ctx("write zip", &self.partial)?;
            n += k as u64;
            progress(n);
        }
        Ok((hex(&h.finalize()), n))
    }

    pub fn add_bytes(&mut self, name: &str, data: &[u8]) -> Result<()> {
        self.zw.start_file(name, Self::opts(false)).map_err(|e| zerr(&self.dest, e))?;
        self.zw.write_all(data).ctx("write zip", &self.partial)
    }

    pub fn finish(mut self, manifest: &Manifest) -> Result<Finalized> {
        let json = serde_json::to_vec_pretty(manifest)?;
        self.add_bytes(MANIFEST, &json)?;
        let bw = self.zw.finish().map_err(|e| zerr(&self.dest, e))?;
        let f = bw.into_inner().map_err(|e| Error::io("flush", &self.partial, e.into_error()))?;
        f.sync_all().ctx("fsync", &self.partial)?;
        drop(f);
        fsx::set_mode(&self.partial, 0o600);
        std::fs::rename(&self.partial, &self.dest).ctx("rename", &self.dest)?;
        if let Some(d) = self.dest.parent() {
            fsx::fsync_dir(d)?;
        }
        let (sha, size) = ccb_core::hash::sha256_file(&self.dest)?;
        Ok(Finalized { path: self.dest, sha256: sha, size })
    }

    pub fn abort(self) {
        let p = self.partial.clone();
        drop(self);
        let _ = std::fs::remove_file(p);
    }
}

pub fn open(zip: &Path) -> Result<zip::ZipArchive<File>> {
    let f = File::open(zip).ctx("open", zip)?;
    zip::ZipArchive::new(f).map_err(|e| zerr(zip, e))
}

pub fn read_manifest(zip: &Path) -> Result<Manifest> {
    let mut z = open(zip)?;
    let mut m = z.by_name(MANIFEST).map_err(|_| zerr(zip, "manifest.json not found"))?;
    let mut s = Vec::new();
    m.read_to_end(&mut s).map_err(|e| zerr(zip, e))?;
    serde_json::from_slice(&s).map_err(|e| zerr(zip, format!("manifest.json: {e}")))
}

/// Extract one member to `dest`, returning (sha256, size).
pub fn extract(zip: &Path, member: &str, dest: &Path) -> Result<(String, u64)> {
    let mut z = open(zip)?;
    let mut m = z.by_name(member).map_err(|_| zerr(zip, format!("member {member:?} not found")))?;
    let mut out = File::create(dest).ctx("create", dest)?;
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut n = 0u64;
    loop {
        let k = m.read(&mut buf).map_err(|e| zerr(zip, format!("{member}: {e}")))?;
        if k == 0 {
            break;
        }
        h.update(&buf[..k]);
        out.write_all(&buf[..k]).ctx("write", dest)?;
        n += k as u64;
    }
    out.sync_all().ctx("fsync", dest)?;
    Ok((hex(&h.finalize()), n))
}

pub fn members(zip: &Path) -> Result<Vec<(String, u64)>> {
    let mut z = open(zip)?;
    let mut v = Vec::new();
    for i in 0..z.len() {
        let f = z.by_index_raw(i).map_err(|e| zerr(zip, e))?;
        let name = f.name().map_err(|e| zerr(zip, e))?.to_string();
        v.push((name, f.size()));
    }
    Ok(v)
}

/// A zip path, or the newest `ccb-*.zip` / `pre-restore-*.zip` in a directory.
pub fn resolve(path: &Path) -> Result<PathBuf> {
    if path.is_file() {
        return Ok(path.to_path_buf());
    }
    let rd = std::fs::read_dir(path).map_err(|e| Error::io("read", path, e))?;
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if !(n.starts_with("ccb-") && n.ends_with(".zip")) {
            continue;
        }
        if let Ok(t) = e.metadata().and_then(|m| m.modified()) {
            if best.as_ref().is_none_or(|b| t > b.0) {
                best = Some((t, e.path()));
            }
        }
    }
    best.map(|b| b.1).ok_or_else(|| Error::NotFound(format!("no ccb-*.zip files in {}", path.display())))
}
