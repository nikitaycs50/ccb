//! Archive verification (TRD §10).

use crate::manifest::Opened;
use ccb_core::events::{Event, Io};
use ccb_core::{Error, Result};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Failure {
    pub path: String,
    pub check: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct VerifyReport {
    pub archive: String,
    pub checks: Vec<Check>,
    pub failures: Vec<Failure>,
    pub files: u64,
    pub bytes: u64,
}

impl VerifyReport {
    pub fn ok(&self) -> bool {
        self.failures.is_empty() && self.checks.iter().all(|c| c.ok)
    }
    pub fn summary(&self) -> String {
        if self.ok() {
            return "ok".into();
        }
        let mut v: Vec<String> = self.checks.iter().filter(|c| !c.ok).map(|c| format!("{}: {}", c.name, c.detail)).collect();
        v.extend(self.failures.iter().take(5).map(|f| format!("{} ({}): {}", f.path, f.check, f.detail)));
        if self.failures.len() > 5 {
            v.push(format!("… and {} more", self.failures.len() - 5));
        }
        v.join("; ")
    }
    fn check(&mut self, name: &str, ok: bool, detail: impl Into<String>) {
        self.checks.push(Check { name: name.into(), ok, detail: detail.into() });
    }
}

struct LineValidator {
    carry: Vec<u8>,
    bad: u64,
    first_bad: Option<u64>,
    line: u64,
}
impl LineValidator {
    fn feed(&mut self, mut d: &[u8]) {
        while let Some(i) = memchr::memchr(b'\n', d) {
            if self.carry.is_empty() {
                self.check_line(&d[..i]);
            } else {
                let mut l = std::mem::take(&mut self.carry);
                l.extend_from_slice(&d[..i]);
                self.check_line(&l);
            }
            d = &d[i + 1..];
        }
        self.carry.extend_from_slice(d);
    }
    fn check_line(&mut self, l: &[u8]) {
        self.line += 1;
        if l.iter().all(|b| b.is_ascii_whitespace()) {
            return;
        }
        if serde_json::from_slice::<serde::de::IgnoredAny>(l).is_err() {
            self.bad += 1;
            self.first_bad.get_or_insert(self.line);
        }
    }
}

pub fn verify(path: &Path, fast: bool, io: &Io) -> Result<VerifyReport> {
    let mut rep = VerifyReport { archive: path.display().to_string(), ..Default::default() };
    let opened = match Opened::open(path) {
        Ok(o) => o,
        Err(e) => {
            rep.check("manifest", false, e.to_string());
            return Ok(rep);
        }
    };
    rep.check("manifest", true, format!("format v{} · {} files", opened.manifest.format_version, opened.manifest.files.len()));

    // sidecar SHA-256 in parallel with the payload scan
    let sidecar = std::path::PathBuf::from(format!("{}.sha256", path.display()));
    let side_handle = sidecar.is_file().then(|| {
        let p = path.to_path_buf();
        let sc = sidecar.clone();
        std::thread::spawn(move || -> std::result::Result<(), String> {
            let want = std::fs::read_to_string(&sc).map_err(|e| e.to_string())?;
            let want = want.split_whitespace().next().unwrap_or("").to_string();
            let (got, _) = ccb_core::hash::sha256_file(&p).map_err(|e| e.to_string())?;
            if got == want {
                Ok(())
            } else {
                Err(format!("archive SHA-256 {got} does not match sidecar {want}"))
            }
        })
    });

    let mut by_path: HashMap<&str, (usize, bool)> = HashMap::new();
    for (i, f) in opened.manifest.files.iter().enumerate() {
        if by_path.insert(f.path.as_str(), (i, false)).is_some() {
            rep.failures.push(Failure { path: f.path.clone(), check: "manifest".into(), detail: "duplicate path in manifest".into() });
        }
    }
    let total: u64 = opened.manifest.files.iter().map(|f| f.size).sum();
    io.reporter.event(Event::Stage { name: "verify".into(), total_bytes: total, total_items: opened.manifest.files.len() as u64 });
    let mut done = 0u64;
    let mut items = 0u64;
    let mut failures = Vec::new();
    let scan = ccb_core::archive::scan_payload(path, opened.payload_start, |e| {
        io.cancel.check()?;
        let Some((idx, seen)) = by_path.get_mut(e.info.path.as_str()) else {
            failures.push(Failure { path: e.info.path.clone(), check: "member".into(), detail: "not listed in manifest".into() });
            return Ok(());
        };
        if *seen {
            failures.push(Failure { path: e.info.path.clone(), check: "member".into(), detail: "appears twice".into() });
        }
        *seen = true;
        let mf = &opened.manifest.files[*idx];
        if (mf.frame.off, mf.frame.uoff) != e.loc {
            failures.push(Failure {
                path: mf.path.clone(),
                check: "frame-index".into(),
                detail: format!("index says {}+{}, found at {}+{}", mf.frame.off, mf.frame.uoff, e.loc.0, e.loc.1),
            });
        }
        if e.info.size != mf.size {
            failures.push(Failure { path: mf.path.clone(), check: "size".into(), detail: format!("{} != {}", e.info.size, mf.size) });
        }
        let jsonl = mf.kind.is_jsonl();
        let mut h = blake3::Hasher::new();
        let mut lv = LineValidator { carry: vec![], bad: 0, first_bad: None, line: 0 };
        let mut buf = vec![0u8; 1 << 20];
        let mut last = 0u8;
        loop {
            let n = e.data.read(&mut buf).map_err(|er| Error::other(format!("read {}: {er}", mf.path)))?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
            last = buf[n - 1];
            if jsonl && !fast {
                lv.feed(&buf[..n]);
            }
        }
        if h.finalize().to_hex().as_str() != mf.blake3 {
            failures.push(Failure { path: mf.path.clone(), check: "blake3".into(), detail: "content hash mismatch".into() });
        }
        if jsonl && mf.size > 0 && last != b'\n' {
            failures.push(Failure { path: mf.path.clone(), check: "jsonl".into(), detail: "does not end with a newline".into() });
        }
        if lv.bad > 0 {
            failures.push(Failure {
                path: mf.path.clone(),
                check: "jsonl".into(),
                detail: format!("{} line(s) are not valid JSON (first: line {})", lv.bad, lv.first_bad.unwrap_or(0)),
            });
        }
        done += mf.size;
        items += 1;
        io.reporter.event(Event::Progress { done_bytes: done, done_items: items, label: mf.path.clone() });
        Ok(())
    });
    io.reporter.event(Event::StageEnd);
    rep.failures.extend(failures);
    match scan {
        Ok(frames) => rep.check("payload", true, format!("{frames} zstd frames, checksums ok")),
        Err(Error::Cancelled) => return Err(Error::Cancelled),
        Err(e) => rep.check("payload", false, e.to_string()),
    }
    let missing: Vec<String> = by_path.iter().filter(|(_, (_, s))| !*s).map(|(p, _)| p.to_string()).collect();
    for m in missing {
        rep.failures.push(Failure { path: m, check: "member".into(), detail: "listed in manifest but missing from archive".into() });
    }
    rep.files = opened.manifest.files.len() as u64;
    rep.bytes = total;
    match side_handle {
        Some(h) => match h.join().unwrap_or_else(|_| Err("sidecar thread panicked".into())) {
            Ok(()) => rep.check("sha256-sidecar", true, "matches"),
            Err(e) => rep.check("sha256-sidecar", false, e),
        },
        None => rep.check("sha256-sidecar", true, "no sidecar (skipped)"),
    }
    Ok(rep)
}
