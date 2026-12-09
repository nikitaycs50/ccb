//! `grok clean` (1.x semantics, per-item zips) and `grok prune` (AND
//! semantics, one zip per batch). Deletes are journaled.

use crate::backup::{archive_name, backup_items, item_for_workspace};
use crate::detect::GrokInstall;
use crate::workspaces::Workspace;
use ccb_core::events::{Io, Question};
use ccb_core::journal::Journal;
use ccb_core::{fmt, Error, Result};
use serde::Serialize;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

fn older(w: &Workspace, d: Duration) -> bool {
    w.last_used.is_some_and(|t| SystemTime::now().duration_since(t).unwrap_or_default() > d)
}

/// 1.x `clean`: older-than, OR missing when `--missing-only` is set.
pub fn clean_candidates(all: &[Workspace], older_than: Duration, missing_only: bool) -> Vec<Workspace> {
    all.iter().filter(|w| older(w, older_than) || (missing_only && w.missing)).cloned().collect()
}

#[derive(Debug, Clone, Default)]
pub struct PruneCriteria {
    pub missing_only: bool,
    pub older_than: Option<Duration>,
    pub larger_than: Option<u64>,
    pub any: bool,
}

pub fn prune_candidates(all: &[Workspace], c: &PruneCriteria) -> Result<Vec<Workspace>> {
    if !c.missing_only && c.older_than.is_none() && c.larger_than.is_none() {
        return Err(Error::Usage("prune needs at least one criterion: --missing-only, --older-than DUR, --larger-than SIZE".into()));
    }
    Ok(all
        .iter()
        .filter(|w| {
            let mut tests = vec![];
            if c.missing_only {
                tests.push(w.missing);
            }
            if let Some(d) = c.older_than {
                tests.push(older(w, d));
            }
            if let Some(s) = c.larger_than {
                tests.push(w.bytes > s);
            }
            if c.any {
                tests.iter().any(|t| *t)
            } else {
                tests.iter().all(|t| *t)
            }
        })
        .cloned()
        .collect())
}

#[derive(Debug, Clone, Serialize)]
pub struct RemoveOutcome {
    pub removed: usize,
    pub bytes: u64,
    pub backups: Vec<PathBuf>,
}

/// Remove workspaces. `per_item` keeps 1.x `ccb-clean-<ts>-<hash8>.zip` names.
pub fn remove(inst: &GrokInstall, cands: &[Workspace], backup_first: bool, per_item: bool, out_dir: &std::path::Path, io: &Io) -> Result<RemoveOutcome> {
    if cands.is_empty() {
        return Ok(RemoveOutcome { removed: 0, bytes: 0, backups: vec![] });
    }
    ccb_core::journal::ensure_no_open()?;
    let _lock = ccb_core::lock::mutate_lock()?;
    if inst.is_running() {
        io.ask(Question::destructive(format!("{} is running; deleting its workspace storage now may confuse it. Continue?", inst.app_name)))?;
    }
    let mut backups = Vec::new();
    if backup_first {
        let stamp = fmt::stamp();
        if per_item {
            for w in cands {
                let dest = archive_name(out_dir, &format!("ccb-clean-{stamp}-{}", &w.hash[..w.hash.len().min(8)]));
                backups.push(backup_items(inst, vec![item_for_workspace(w)], &dest, "clean", io)?.archive.path);
            }
        } else {
            let dest = archive_name(out_dir, &format!("prune-{stamp}"));
            let items = cands.iter().map(item_for_workspace).collect();
            backups.push(backup_items(inst, items, &dest, "prune", io)?.archive.path);
        }
    } else {
        io.ask(Question::required(format!("Delete {} workspace(s) WITHOUT a backup? This cannot be undone.", cands.len())))?;
    }
    let mut j = Journal::begin("grok-remove", &inst.user_dir, &format!("{} workspaces", cands.len()))?;
    let res: Result<()> = (|| {
        for w in cands {
            io.cancel.check()?;
            j.delete(&w.dir)?;
        }
        Ok(())
    })();
    match res {
        Ok(()) => j.commit()?,
        Err(e) => {
            let rb = j.rollback().err().map(Box::new);
            return Err(Error::RolledBack { cause: Box::new(e), rollback: rb });
        }
    }
    Ok(RemoveOutcome { removed: cands.len(), bytes: cands.iter().map(|w| w.bytes).sum(), backups })
}
