//! `ccb grok backup` (parity with 1.x, single pass, deterministic order).

use crate::archive::{self, Finalized, Manifest, WorkspaceEntry, ZipBuilder};
use crate::detect::GrokInstall;
use crate::workspaces::{self, Workspace};
use ccb_core::events::{Event, Io};
use ccb_core::{fmt, Error, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Default)]
pub struct GrokBackupRequest {
    pub out_dir: PathBuf,
    pub global_only: bool,
    pub workspace: Option<String>,
    /// File stem without `.zip` (safety/clean archives).
    pub name: Option<String>,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub label: String,
    pub member: String,
    #[serde(skip)]
    pub src: PathBuf,
    pub size: u64,
    pub global: bool,
    #[serde(skip)]
    pub ws: Option<Workspace>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GrokPlan {
    pub items: Vec<Item>,
    pub archive_path: PathBuf,
    pub total: u64,
    pub full: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct GrokOutcome {
    pub archive: Finalized,
    pub items: usize,
    pub bytes_in: u64,
    pub warnings: Vec<String>,
}

pub fn archive_name(dir: &Path, stem: &str) -> PathBuf {
    let mut p = dir.join(format!("{stem}.zip"));
    let mut i = 2;
    while p.exists() {
        p = dir.join(format!("{stem}-{i}.zip"));
        i += 1;
    }
    p
}

pub fn plan(inst: &GrokInstall, req: &GrokBackupRequest) -> Result<GrokPlan> {
    let mut items = Vec::new();
    let gdb = inst.global_db();
    let include_global = req.workspace.is_none();
    if include_global && gdb.is_file() {
        items.push(Item {
            label: "global state.vscdb".into(),
            member: archive::GLOBAL_DB.into(),
            size: std::fs::metadata(&gdb).map(|m| m.len()).unwrap_or(0),
            src: gdb,
            global: true,
            ws: None,
        });
    }
    if !req.global_only {
        let all = workspaces::scan(&inst.user_dir).map_err(|e| Error::io("scan", &inst.workspace_root(), e))?;
        let chosen: Vec<Workspace> = match &req.workspace {
            Some(f) => workspaces::select(&all, f)?.into_iter().cloned().collect(),
            None => all,
        };
        for w in chosen {
            items.push(Item {
                label: w.label(),
                member: archive::ws_db(&w.hash),
                size: std::fs::metadata(&w.db).map(|m| m.len()).unwrap_or(0),
                src: w.db.clone(),
                global: false,
                ws: Some(w),
            });
        }
    }
    if items.is_empty() {
        return Err(Error::Usage(format!("nothing to back up in {}", inst.user_dir.display())));
    }
    let stem = req.name.clone().unwrap_or_else(|| format!("ccb-{}-{}", fmt::hostname(), fmt::stamp()));
    let total = items.iter().map(|i| i.size).sum();
    Ok(GrokPlan { items, archive_path: archive_name(&req.out_dir, &stem), total, full: req.workspace.is_none() && !req.global_only })
}

/// Snapshot, validate and zip every item. On full backups a broken
/// workspace is skipped with a warning (1.x behaviour); the global DB is fatal.
pub fn run(inst: &GrokInstall, plan: &GrokPlan, kind: &str, io: &Io) -> Result<GrokOutcome> {
    let out_dir = plan.archive_path.parent().unwrap_or(Path::new(".")).to_path_buf();
    ccb_core::fsx::ensure_dir(&out_dir, true)?;
    let tmp = tempfile::Builder::new().prefix(".ccb-tmp-").tempdir_in(&out_dir).map_err(|e| Error::io("tempdir", &out_dir, e))?;
    let mut zb = ZipBuilder::create(&plan.archive_path)?;
    let mut m = Manifest::new(&inst.app_name, inst.version(), kind);
    let mut warnings = Vec::new();
    let mut done = 0u64;
    io.reporter.event(Event::Stage { name: "snapshot".into(), total_bytes: plan.total, total_items: plan.items.len() as u64 });
    let res: Result<()> = (|| {
        for (n, it) in plan.items.iter().enumerate() {
            io.cancel.check()?;
            let snap = tmp.path().join(format!("{n}.vscdb"));
            // progress watcher on the growing snapshot (VACUUM INTO gives no callbacks)
            let stop = AtomicBool::new(false);
            let base = done;
            let r = std::thread::scope(|sc| {
                sc.spawn(|| {
                    while !stop.load(Ordering::Relaxed) {
                        let sz = std::fs::metadata(&snap).map(|m| m.len()).unwrap_or(0);
                        io.reporter.event(Event::Progress { done_bytes: base + sz.min(it.size), done_items: n as u64, label: it.label.clone() });
                        std::thread::sleep(std::time::Duration::from_millis(200));
                    }
                });
                let r = crate::sqlite::snapshot(&it.src, &snap)
                    .and_then(|_| crate::sqlite::integrity_check(&snap))
                    .and_then(|_| crate::sqlite::validate(&snap, it.global));
                stop.store(true, Ordering::Relaxed);
                r
            });
            if let Err(e) = r {
                if it.global || !plan.full {
                    return Err(e);
                }
                warnings.push(format!("skipped workspace {} ({}): {e}", it.label, it.ws.as_ref().map(|w| w.hash.as_str()).unwrap_or("")));
                let _ = std::fs::remove_file(&snap);
                done += it.size;
                continue;
            }
            let (sha, size) = zb.add_file(&it.member, &snap, |_| {})?;
            let _ = std::fs::remove_file(&snap);
            if it.global {
                m.global = Some(archive::GlobalEntry { size_bytes: size as i64, sha256: sha });
            } else if let Some(w) = &it.ws {
                if w.json.is_file() {
                    let data = std::fs::read(&w.json).map_err(|e| Error::io("read", &w.json, e))?;
                    zb.add_bytes(&archive::ws_json(&w.hash), &data)?;
                }
                m.workspaces.push(WorkspaceEntry { hash: w.hash.clone(), project_path: w.project_path.clone(), size_bytes: size as i64, sha256: sha });
            }
            done += it.size;
            io.reporter.event(Event::Progress { done_bytes: done, done_items: n as u64 + 1, label: it.label.clone() });
        }
        Ok(())
    })();
    io.reporter.event(Event::StageEnd);
    if let Err(e) = res {
        zb.abort();
        return Err(e);
    }
    if m.global.is_none() && m.workspaces.is_empty() {
        zb.abort();
        return Err(Error::other("nothing could be backed up (every database failed validation)"));
    }
    let fin = zb.finish(&m)?;
    // post-write verification: CRCs + manifest
    io.reporter.event(Event::Stage { name: "verify".into(), total_bytes: 0, total_items: 0 });
    let rep = crate::verify::verify(&fin.path, false)?;
    io.reporter.event(Event::StageEnd);
    if !rep.ok() {
        return Err(Error::Verify(format!("{}: {}", fin.path.display(), rep.summary())));
    }
    Ok(GrokOutcome { items: m.workspaces.len() + m.global.is_some() as usize, bytes_in: done, archive: fin, warnings })
}

/// Convenience used by restore/clean safety backups.
pub fn backup_items(inst: &GrokInstall, items: Vec<Item>, dest: &Path, kind: &str, io: &Io) -> Result<GrokOutcome> {
    let total = items.iter().map(|i| i.size).sum();
    let plan = GrokPlan { items, archive_path: dest.to_path_buf(), total, full: false };
    run(inst, &plan, kind, io)
}

pub fn item_for_workspace(w: &Workspace) -> Item {
    Item {
        label: w.label(),
        member: archive::ws_db(&w.hash),
        size: std::fs::metadata(&w.db).map(|m| m.len()).unwrap_or(0),
        src: w.db.clone(),
        global: false,
        ws: Some(w.clone()),
    }
}

pub fn item_for_global(inst: &GrokInstall) -> Item {
    let g = inst.global_db();
    Item {
        label: "global state.vscdb".into(),
        member: archive::GLOBAL_DB.into(),
        size: std::fs::metadata(&g).map(|m| m.len()).unwrap_or(0),
        src: g,
        global: true,
        ws: None,
    }
}
