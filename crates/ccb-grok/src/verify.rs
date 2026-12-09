//! `verify` for Grok zips: CRC of every member, manifest presence, each DB's
//! SHA-256 against the manifest (L1 fix), integrity + schema.

use crate::archive::{self, Manifest};
use ccb_core::Result;
use serde::Serialize;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Default)]
pub struct GrokVerify {
    pub archive: String,
    pub manifest: Option<Manifest>,
    pub checks: Vec<(String, bool, String)>,
}

impl GrokVerify {
    pub fn ok(&self) -> bool {
        self.checks.iter().all(|c| c.1)
    }
    pub fn summary(&self) -> String {
        let bad: Vec<String> = self.checks.iter().filter(|c| !c.1).map(|c| format!("{}: {}", c.0, c.2)).collect();
        if bad.is_empty() {
            "ok".into()
        } else {
            bad.join("; ")
        }
    }
}

/// `deep` also extracts each DB and runs integrity_check + schema validation.
pub fn verify(zip: &Path, deep: bool) -> Result<GrokVerify> {
    let mut v = GrokVerify { archive: zip.display().to_string(), ..Default::default() };
    let m = match archive::read_manifest(zip) {
        Ok(m) => m,
        Err(e) => {
            v.checks.push(("manifest".into(), false, e.to_string()));
            return Ok(v);
        }
    };
    v.checks.push(("manifest".into(), true, format!("{} workspace(s), global: {}", m.workspaces.len(), m.global.is_some())));
    // CRC + content hash for every member
    let mut z = archive::open(zip)?;
    let mut expected: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    if let Some(g) = &m.global {
        expected.insert(archive::GLOBAL_DB.into(), g.sha256.clone());
    }
    for w in &m.workspaces {
        expected.insert(archive::ws_db(&w.hash), w.sha256.clone());
    }
    let mut seen = std::collections::BTreeSet::new();
    for i in 0..z.len() {
        let mut f = match z.by_index(i) {
            Ok(f) => f,
            Err(e) => {
                v.checks.push((format!("member #{i}"), false, e.to_string()));
                continue;
            }
        };
        let name = match f.name() {
            Ok(n) => n.to_string(),
            Err(e) => {
                v.checks.push((format!("member #{i}"), false, format!("invalid name: {e}")));
                continue;
            }
        };
        let mut h = <sha2::Sha256 as sha2::Digest>::new();
        let mut buf = vec![0u8; 1 << 20];
        let r: std::io::Result<()> = (|| loop {
            let k = f.read(&mut buf)?;
            if k == 0 {
                return Ok(());
            }
            sha2::Digest::update(&mut h, &buf[..k]);
        })();
        if let Err(e) = r {
            v.checks.push((name.clone(), false, format!("CRC/read error: {e}")));
            continue;
        }
        if let Some(want) = expected.get(&name) {
            let got = ccb_core::hash::hex(&sha2::Digest::finalize(h));
            v.checks.push((name.clone(), &got == want, if &got == want { "sha256 ok".into() } else { format!("sha256 {got} != manifest {want}") }));
            seen.insert(name);
        }
    }
    for name in expected.keys() {
        if !seen.contains(name) {
            v.checks.push((name.clone(), false, "listed in manifest but missing".into()));
        }
    }
    if deep {
        let tmp = tempfile::tempdir().map_err(|e| ccb_core::Error::other(e.to_string()))?;
        for name in expected.keys() {
            if !seen.contains(name) {
                continue;
            }
            let dest = tmp.path().join("db.vscdb");
            archive::extract(zip, name, &dest)?;
            let r = crate::sqlite::integrity_check(&dest).and_then(|_| crate::sqlite::validate(&dest, name == archive::GLOBAL_DB));
            v.checks.push((format!("{name} (sqlite)"), r.is_ok(), r.err().map(|e| e.to_string()).unwrap_or_else(|| "integrity + schema ok".into())));
            let _ = std::fs::remove_file(&dest);
        }
    }
    v.manifest = Some(m);
    Ok(v)
}
