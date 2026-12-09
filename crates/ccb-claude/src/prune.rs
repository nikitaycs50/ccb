//! Prune (TRD §12): AND-combined criteria, backup-first, journaled deletes.

use crate::backup::{pack, unique_path, PackSpec};
use crate::manifest::Selection;
use crate::scan::{FileEntry, Inventory};
use ccb_core::events::{Io, Question};
use ccb_core::journal::Journal;
use ccb_core::{fmt, Error, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, Default)]
pub struct PruneRequest {
    pub missing_only: bool,
    pub older_than: Option<Duration>,
    pub larger_than: Option<u64>,
    pub projects: Vec<String>,
    pub any: bool,
    pub sessions: bool,
    pub backup_first: bool,
    pub out_dir: PathBuf,
    pub level: i32,
    /// Current working directory (its project is protected unless named).
    pub cwd: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    pub project: String,
    pub session: Option<String>,
    pub label: String,
    pub title: Option<String>,
    pub sessions: usize,
    pub bytes: u64,
    pub last_activity: Option<String>,
    pub reasons: Vec<String>,
    /// Paths (relative to root) removed as a unit: dirs or files.
    pub remove: Vec<String>,
    #[serde(skip)]
    pub files: Vec<FileEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PrunePlan {
    pub candidates: Vec<Candidate>,
    pub bytes: u64,
    pub excluded_live: usize,
    pub excluded_cwd: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PruneOutcome {
    pub removed: usize,
    pub bytes: u64,
    pub backup: Option<PathBuf>,
}

fn linked_paths(sid: &str, files: &[&FileEntry]) -> Vec<String> {
    let mut v = vec![];
    for f in files {
        let top = f.rel.split('/').next().unwrap_or("");
        let p = match top {
            "file-history" | "session-env" => format!("{top}/{sid}"),
            _ => f.rel.clone(),
        };
        if !v.contains(&p) {
            v.push(p);
        }
    }
    v
}

pub fn plan(inv: &Inventory, req: &PruneRequest) -> Result<PrunePlan> {
    if !req.missing_only && req.older_than.is_none() && req.larger_than.is_none() {
        return Err(Error::Usage("prune needs at least one criterion: --missing-only, --older-than DUR, --larger-than SIZE".into()));
    }
    let named: Vec<usize> = crate::select::select_many(&inv.projects, &req.projects)?;
    let now = SystemTime::now();
    let cwd_project = req.cwd.as_ref().map(|c| crate::layout::encode_path(&c.display().to_string()));
    let mut out = Vec::new();
    let mut excluded_live = 0;
    let mut excluded_cwd = None;
    let test = |missing: bool, last: Option<SystemTime>, bytes: u64| -> Vec<String> {
        let mut hits = Vec::new();
        let mut checks = 0;
        if req.missing_only {
            checks += 1;
            if missing {
                hits.push("missing".to_string());
            }
        }
        if let Some(d) = req.older_than {
            checks += 1;
            if last.is_some_and(|t| now.duration_since(t).unwrap_or_default() > d) {
                hits.push(format!("older than {}", fmt::duration_short(d)));
            }
        }
        if let Some(sz) = req.larger_than {
            checks += 1;
            if bytes > sz {
                hits.push(format!("larger than {}", fmt::bytes(sz)));
            }
        }
        if (req.any && !hits.is_empty()) || (!req.any && hits.len() == checks) {
            hits
        } else {
            vec![]
        }
    };
    for (pi, p) in inv.projects.iter().enumerate() {
        if !named.is_empty() && !named.contains(&pi) {
            continue;
        }
        if named.is_empty() && cwd_project.as_deref() == Some(p.encoded.as_str()) {
            excluded_cwd = Some(p.label());
            continue;
        }
        if req.sessions {
            for s in &p.sessions {
                let reasons = test(p.is_missing(), s.last_activity, s.bytes);
                if reasons.is_empty() {
                    continue;
                }
                if s.live {
                    excluded_live += 1;
                    continue;
                }
                let files: Vec<&FileEntry> = s.files().collect();
                let mut remove = vec![];
                if let Some(t) = &s.transcript {
                    remove.push(t.rel.clone());
                }
                if !s.side.is_empty() {
                    remove.push(format!("projects/{}/{}", p.encoded, s.id));
                }
                remove.extend(linked_paths(&s.id, &s.linked.iter().collect::<Vec<_>>()));
                out.push(Candidate {
                    project: p.encoded.clone(),
                    session: Some(s.id.clone()),
                    label: p.label(),
                    title: s.meta.as_ref().and_then(|m| m.title.clone()),
                    sessions: 1,
                    bytes: s.bytes,
                    last_activity: s.last_activity.map(fmt::rfc3339),
                    reasons,
                    remove,
                    files: files.into_iter().cloned().collect(),
                });
            }
        } else {
            let reasons = test(p.is_missing(), p.last_activity, p.bytes);
            if reasons.is_empty() {
                continue;
            }
            if p.has_live() {
                excluded_live += 1;
                continue;
            }
            let mut remove = vec![format!("projects/{}", p.encoded)];
            for s in &p.sessions {
                remove.extend(linked_paths(&s.id, &s.linked.iter().collect::<Vec<_>>()));
            }
            out.push(Candidate {
                project: p.encoded.clone(),
                session: None,
                label: p.label(),
                title: None,
                sessions: p.sessions.len(),
                bytes: p.bytes,
                last_activity: p.last_activity.map(fmt::rfc3339),
                reasons,
                remove,
                files: p.files().cloned().collect(),
            });
        }
    }
    let bytes = out.iter().map(|c| c.bytes).sum();
    Ok(PrunePlan { candidates: out, bytes, excluded_live, excluded_cwd })
}

pub fn apply(inv: &Inventory, plan: &PrunePlan, req: &PruneRequest, io: &Io) -> Result<PruneOutcome> {
    if plan.candidates.is_empty() {
        return Ok(PruneOutcome { removed: 0, bytes: 0, backup: None });
    }
    ccb_core::journal::ensure_no_open()?;
    let _lock = ccb_core::lock::mutate_lock()?;
    let mut backup = None;
    if req.backup_first {
        let entries: Vec<FileEntry> = plan.candidates.iter().flat_map(|c| c.files.iter().cloned()).collect();
        let dest = unique_path(&req.out_dir, &format!("prune-{}", fmt::stamp()), ".tar.zst");
        let out = pack(
            PackSpec {
                root: &inv.root,
                entries,
                app_state: None,
                dest,
                kind: "prune".into(),
                selection: Selection { tiers: vec!["context".into()], ..Default::default() },
                level: req.level,
                mem: 256 << 20,
                threads: None,
                restore: None,
                inv: Some(inv),
                unknown_top_level: vec![],
            },
            io,
        )?;
        let rep = crate::verify::verify(&out.archive, true, io)?;
        if !rep.ok() {
            return Err(Error::Verify(format!("prune backup failed verification: {}", rep.summary())));
        }
        backup = Some(out.archive);
    } else {
        io.ask(Question::required(format!("Delete {} item(s) ({}) WITHOUT a backup? This cannot be undone.", plan.candidates.len(), fmt::bytes(plan.bytes))))?;
    }
    let mut j = Journal::begin("prune", &inv.root.dir, &format!("{} candidates", plan.candidates.len()))?;
    let res: Result<()> = (|| {
        for c in &plan.candidates {
            io.cancel.check()?;
            for rel in &c.remove {
                let p = ccb_core::fsx::safe_join(&inv.root.dir, rel)?;
                j.delete(&p)?;
            }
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
    Ok(PruneOutcome { removed: plan.candidates.len(), bytes: plan.bytes, backup })
}

pub fn is_dir_empty(p: &Path) -> bool {
    std::fs::read_dir(p).map(|mut r| r.next().is_none()).unwrap_or(false)
}

/// Plan deletion of exactly these projects (encoded dirs) and sessions
/// (ids), as chosen in the TUI. Live items are excluded.
pub fn plan_selected(inv: &Inventory, projects: &[String], sessions: &[String]) -> PrunePlan {
    let mut out = Vec::new();
    let mut excluded_live = 0;
    for p in &inv.projects {
        if projects.contains(&p.encoded) {
            if p.has_live() {
                excluded_live += 1;
                continue;
            }
            let mut remove = vec![format!("projects/{}", p.encoded)];
            for s in &p.sessions {
                remove.extend(linked_paths(&s.id, &s.linked.iter().collect::<Vec<_>>()));
            }
            out.push(Candidate {
                project: p.encoded.clone(),
                session: None,
                label: p.label(),
                title: None,
                sessions: p.sessions.len(),
                bytes: p.bytes,
                last_activity: p.last_activity.map(fmt::rfc3339),
                reasons: vec!["selected".into()],
                remove,
                files: p.files().cloned().collect(),
            });
            continue;
        }
        for s in &p.sessions {
            if !sessions.contains(&s.id) {
                continue;
            }
            if s.live {
                excluded_live += 1;
                continue;
            }
            let mut remove = vec![];
            if let Some(t) = &s.transcript {
                remove.push(t.rel.clone());
            }
            if !s.side.is_empty() {
                remove.push(format!("projects/{}/{}", p.encoded, s.id));
            }
            remove.extend(linked_paths(&s.id, &s.linked.iter().collect::<Vec<_>>()));
            out.push(Candidate {
                project: p.encoded.clone(),
                session: Some(s.id.clone()),
                label: p.label(),
                title: s.meta.as_ref().and_then(|m| m.title.clone()),
                sessions: 1,
                bytes: s.bytes,
                last_activity: s.last_activity.map(fmt::rfc3339),
                reasons: vec!["selected".into()],
                remove,
                files: s.files().cloned().collect(),
            });
        }
    }
    let bytes = out.iter().map(|c| c.bytes).sum();
    PrunePlan { candidates: out, bytes, excluded_live, excluded_cwd: None }
}
