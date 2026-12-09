//! `restore` for Grok zips: plan → offer to quit the app → extract & verify →
//! safety zip of touched files only → journaled replace (with WAL/SHM
//! sidecars moved aside, L19) → commit.

use crate::archive::{self, Manifest};
use crate::backup::{backup_items, item_for_global, item_for_workspace};
use crate::detect::GrokInstall;
use crate::workspaces;
use ccb_core::events::{Event, Io, Question};
use ccb_core::journal::Journal;
use ccb_core::{fmt, Error, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct GrokRestoreRequest {
    pub global_only: bool,
    pub workspace: Option<String>,
    pub no_auto_close: bool,
    pub no_safety: bool,
    pub safety_dir: PathBuf,
    pub force: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Target {
    pub label: String,
    pub member: String,
    #[serde(skip)]
    pub dest: PathBuf,
    pub global: bool,
    pub size: i64,
    pub sha256: String,
    pub hash: Option<String>,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct GrokRestorePlan {
    pub zip: PathBuf,
    pub manifest: Manifest,
    pub user_dir: PathBuf,
    pub targets: Vec<Target>,
    pub running: bool,
    /// Non-empty WAL files next to targets.
    pub wal: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GrokRestoreOutcome {
    pub written: usize,
    pub safety: Option<PathBuf>,
    pub warnings: Vec<String>,
}

fn sidecars(db: &Path) -> [PathBuf; 2] {
    let s = db.display().to_string();
    [PathBuf::from(format!("{s}-wal")), PathBuf::from(format!("{s}-shm"))]
}

pub fn plan(inst: &GrokInstall, zip: &Path, req: &GrokRestoreRequest) -> Result<GrokRestorePlan> {
    let zip = archive::resolve(zip)?;
    let m = archive::read_manifest(&zip)?;
    let mut targets = Vec::new();
    let include_global = m.global.is_some() && req.workspace.is_none();
    if let Some(g) = m.global.as_ref().filter(|_| include_global) {
        let dest = inst.global_db();
        targets.push(Target {
            label: "global state.vscdb".into(),
            member: archive::GLOBAL_DB.into(),
            exists: dest.exists(),
            dest,
            global: true,
            size: g.size_bytes,
            sha256: g.sha256.clone(),
            hash: None,
        });
    }
    if !req.global_only {
        for w in &m.workspaces {
            if let Some(f) = &req.workspace {
                let probe = workspaces::Workspace {
                    hash: w.hash.clone(),
                    dir: PathBuf::new(),
                    db: PathBuf::new(),
                    json: PathBuf::new(),
                    project_path: w.project_path.clone(),
                    missing: false,
                    bytes: 0,
                    last_used: None,
                };
                if !workspaces::matches(&probe, f) {
                    continue;
                }
            }
            let dest = inst.workspace_root().join(&w.hash).join("state.vscdb");
            targets.push(Target {
                label: if w.project_path.is_empty() { w.hash.clone() } else { w.project_path.clone() },
                member: archive::ws_db(&w.hash),
                exists: dest.exists(),
                dest,
                global: false,
                size: w.size_bytes,
                sha256: w.sha256.clone(),
                hash: Some(w.hash.clone()),
            });
        }
    }
    if targets.is_empty() {
        return Err(Error::Usage("nothing to restore with these filters".into()));
    }
    let wal = targets.iter().map(|t| sidecars(&t.dest)[0].clone()).filter(|w| std::fs::metadata(w).map(|m| m.len() > 0).unwrap_or(false)).collect();
    Ok(GrokRestorePlan { zip, manifest: m, user_dir: inst.user_dir.clone(), targets, running: inst.is_running(), wal })
}

pub fn apply(inst: &GrokInstall, plan: &GrokRestorePlan, req: &GrokRestoreRequest, io: &Io) -> Result<GrokRestoreOutcome> {
    ccb_core::journal::ensure_no_open()?;
    let _lock = ccb_core::lock::mutate_lock()?;
    let mut warnings = Vec::new();
    if inst.is_running() {
        let mut still = true;
        if !req.no_auto_close
            && io.prompter.confirm(&Question::recommended(format!("{} is running. Quit it now so the restore is not overwritten?", inst.app_name)))?
        {
            still = !inst.quit();
        }
        if still {
            if !plan.wal.is_empty() && !req.force {
                return Err(Error::Usage(format!("{} is running and has unsaved changes in its write-ahead log; quit it first (or --force)", inst.app_name)));
            }
            io.ask(Question::destructive(format!("Continue the restore while {} is still running?", inst.app_name)))?;
            warnings.push(format!("restored while {} was running", inst.app_name));
        }
    }

    // Phase 1: extract & verify into a temp dir on the same filesystem
    std::fs::create_dir_all(&plan.user_dir).map_err(|e| Error::io("create", &plan.user_dir, e))?;
    let tmp = tempfile::Builder::new().prefix(".ccb-tmp-").tempdir_in(&plan.user_dir).map_err(|e| Error::io("tempdir", &plan.user_dir, e))?;
    let total: i64 = plan.targets.iter().map(|t| t.size).sum();
    io.reporter.event(Event::Stage { name: "extract".into(), total_bytes: total.max(0) as u64, total_items: plan.targets.len() as u64 });
    let mut extracted = Vec::new();
    let mut done = 0u64;
    for (i, t) in plan.targets.iter().enumerate() {
        io.cancel.check()?;
        let dest = tmp.path().join(format!("{i}.vscdb"));
        let (sha, n) = archive::extract(&plan.zip, &t.member, &dest)?;
        if !t.sha256.is_empty() && sha != t.sha256 {
            return Err(Error::Verify(format!("{}: SHA-256 does not match the manifest", t.member)));
        }
        crate::sqlite::integrity_check(&dest)?;
        crate::sqlite::validate(&dest, t.global)?;
        done += n;
        io.reporter.event(Event::Progress { done_bytes: done, done_items: i as u64 + 1, label: t.label.clone() });
        extracted.push(dest);
    }
    io.reporter.event(Event::StageEnd);

    // Phase 2: safety zip of the live files we are about to replace
    let mut safety = None;
    let touched: Vec<&Target> = plan.targets.iter().filter(|t| t.exists).collect();
    if !touched.is_empty() {
        let want = !req.no_safety && io.prompter.confirm(&Question::recommended("Create a safety backup of the live data that will be replaced?"))?;
        if want {
            let all = workspaces::scan(&inst.user_dir).unwrap_or_default();
            let mut items = Vec::new();
            for t in &touched {
                if t.global {
                    items.push(item_for_global(inst));
                } else if let Some(w) = all.iter().find(|w| Some(&w.hash) == t.hash.as_ref()) {
                    items.push(item_for_workspace(w));
                }
            }
            let dest = crate::backup::archive_name(&req.safety_dir, &format!("pre-restore-{}", fmt::stamp()));
            let out = backup_items(inst, items, &dest, "pre-restore", io)?;
            warnings.extend(out.warnings);
            safety = Some(out.archive.path);
        } else {
            io.ask(Question::required("Restore WITHOUT a safety backup — this cannot be undone easily. Continue?"))?;
        }
    }

    // Phase 3: journaled replace
    io.ask(Question::destructive(format!("Overwrite {} live database(s) with the verified archive contents?", plan.targets.len())))?;
    let mut j = Journal::begin("grok-restore", &plan.user_dir, &plan.zip.display().to_string())?;
    let res: Result<usize> = (|| {
        let mut n = 0;
        for (t, src) in plan.targets.iter().zip(&extracted) {
            io.cancel.check()?;
            for sc in sidecars(&t.dest) {
                j.delete(&sc)?;
            }
            let mut f = std::fs::File::open(src).map_err(|e| Error::io("open", src, e))?;
            j.write_file(&t.dest, &mut f, None, 0o644)?;
            n += 1;
        }
        Ok(n)
    })();
    let written = match res {
        Ok(n) => n,
        Err(e) => {
            let rb = j.rollback().err().map(Box::new);
            return Err(Error::RolledBack { cause: Box::new(e), rollback: rb });
        }
    };
    // workspace.json (best effort, but reported — L15)
    for t in plan.targets.iter().filter(|t| !t.global) {
        let hash = t.hash.as_deref().unwrap_or_default();
        let member = archive::ws_json(hash);
        let dest = inst.workspace_root().join(hash).join("workspace.json");
        let tmpj = tmp.path().join(format!("{hash}.json"));
        // not every workspace has a workspace.json in the archive
        if archive::extract(&plan.zip, &member, &tmpj).is_ok() {
            let r = std::fs::File::open(&tmpj).map_err(|e| Error::io("open", &tmpj, e)).and_then(|mut f| j.write_file(&dest, &mut f, None, 0o644).map(|_| ()));
            if let Err(e) = r {
                warnings.push(format!("workspace.json for {hash}: {e}"));
            }
        }
    }
    j.commit()?;
    Ok(GrokRestoreOutcome { written, safety, warnings })
}
