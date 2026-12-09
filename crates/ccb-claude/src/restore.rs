//! Restore (TRD §11): plan (pure) → safety archive → journaled apply →
//! post-verify → commit, with rollback on any failure.

use crate::backup::{pack, PackSpec};
use crate::layout::{encode_path, FileKind};
use crate::live::LiveSet;
use crate::manifest::*;
use crate::root::ClaudeRoot;
use crate::scan::FileEntry;
use ccb_core::events::{Event, Io, Question};
use ccb_core::journal::Journal;
use ccb_core::{fmt, fsx, hash, Error, Result};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Merge,
    Overwrite,
    Mirror,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum OnConflict {
    #[default]
    Skip,
    KeepBoth,
    Overwrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MtimePolicy {
    #[default]
    Auto,
    Preserve,
    Touch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    Add,
    Extend,
    Overwrite,
    MergeHistory,
    KeepBoth,
    Delete,
    Identical,
    KeepLive,
    Conflict,
    SkipLive,
}

impl Action {
    pub fn writes(self) -> bool {
        matches!(self, Action::Add | Action::Extend | Action::Overwrite | Action::MergeHistory | Action::KeepBoth)
    }
    /// Live data this action changes (goes into the safety archive).
    pub fn touches_live(self) -> bool {
        matches!(self, Action::Extend | Action::Overwrite | Action::MergeHistory | Action::Delete)
    }
    pub fn label(self) -> &'static str {
        match self {
            Action::Add => "add",
            Action::Extend => "extend",
            Action::Overwrite => "overwrite",
            Action::MergeHistory => "merge",
            Action::KeepBoth => "keep-both",
            Action::Delete => "delete",
            Action::Identical => "identical",
            Action::KeepLive => "keep-live",
            Action::Conflict => "conflict",
            Action::SkipLive => "skip-live",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct RestoreRequest {
    pub to: Option<PathBuf>,
    pub mode: Mode,
    pub projects: Vec<String>,
    pub sessions: Vec<String>,
    pub only: Vec<String>,
    pub remap: Vec<(String, String)>,
    pub remap_dir: Vec<(String, String)>,
    pub rewrite_cwd: bool,
    pub on_conflict: OnConflict,
    pub mtime: MtimePolicy,
    pub no_safety: bool,
    pub strict: bool,
    pub safety_dir: PathBuf,
    pub level: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanRow {
    pub action: Action,
    #[serde(skip)]
    pub member: Option<usize>,
    pub target_rel: String,
    #[serde(skip)]
    pub target: PathBuf,
    pub size: u64,
    pub kind: Option<FileKind>,
    pub project: Option<String>,
    pub session: Option<String>,
    pub note: String,
    /// Remap applies to this file's cwd values (`--rewrite-cwd`).
    #[serde(skip)]
    pub rewrite: Option<(String, String)>,
    #[serde(skip)]
    pub mtime: Option<SystemTime>,
    pub refreshed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RestorePlan {
    pub archive: PathBuf,
    pub archive_host: String,
    pub target_root: PathBuf,
    pub mode: Mode,
    pub rows: Vec<PlanRow>,
    pub counts: BTreeMap<String, usize>,
    pub write_bytes: u64,
    pub safety_files: usize,
    pub safety_bytes: u64,
    pub refreshed: usize,
    pub at_risk: usize,
    pub remaps: Vec<(String, String)>,
    pub warnings: Vec<String>,
    pub cleanup_period_days: u64,
    #[serde(skip)]
    opened: Option<Opened>,
}

impl RestorePlan {
    pub fn count(&self, a: Action) -> usize {
        self.counts.get(a.label()).copied().unwrap_or(0)
    }
    pub fn writes(&self) -> usize {
        self.rows.iter().filter(|r| r.action.writes() || r.action == Action::Delete).count()
    }
    pub fn opened(&self) -> Option<&Opened> {
        self.opened.as_ref()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RestoreOutcome {
    pub written: usize,
    pub deleted: usize,
    pub bytes: u64,
    pub safety_archive: Option<PathBuf>,
    pub refreshed: usize,
    pub skipped_live: usize,
    pub conflicts: usize,
}

/// Pick an archive: the file itself, or the newest suitable one in a dir.
pub fn resolve_archive(path: &Path, any_kind: bool) -> Result<PathBuf> {
    if path.is_file() {
        return Ok(path.to_path_buf());
    }
    if !path.is_dir() {
        return Err(Error::NotFound(path.display().to_string()));
    }
    crate::backup::list_archives(path).into_iter().find(|(_, m)| any_kind || m.kind == "full").map(|(p, _)| p).ok_or_else(|| {
        Error::NotFound(format!(
            "no {}Claude archive in {} (use --any-kind to consider partial and safety archives)",
            if any_kind { "" } else { "full " },
            path.display()
        ))
    })
}

fn remap_path(p: &str, remaps: &[(String, String)]) -> Option<(String, String, String)> {
    let mut best: Option<&(String, String)> = None;
    for r in remaps {
        let old = r.0.trim_end_matches('/');
        if (p == old || p.starts_with(&format!("{old}/"))) && best.is_none_or(|b| b.0.len() < old.len()) {
            best = Some(r);
        }
    }
    best.map(|(old, new)| {
        let old = old.trim_end_matches('/');
        let new = new.trim_end_matches('/');
        (format!("{new}{}", &p[old.len()..]), old.to_string(), new.to_string())
    })
}

fn same_content_prefix(o: &Opened, f: &MFile, live: &Path, live_len: u64) -> Result<bool> {
    let lh = hash::blake3_prefix(live, live_len)?;
    let r = o.open_file(f)?;
    let (ah, n) = hash::blake3_reader(r.take(live_len)).map_err(|e| Error::other(e.to_string()))?;
    Ok(n == live_len && ah == lh)
}

pub fn plan(archive: &Path, req: &RestoreRequest, default_root: &ClaudeRoot) -> Result<RestorePlan> {
    let o = Opened::open(archive)?;
    let m = &o.manifest;
    let target_root = req.to.clone().unwrap_or_else(|| default_root.dir.clone());
    let troot = ClaudeRoot::at(&target_root);
    let cleanup_days = if req.to.is_some() { troot.cleanup_period_days() } else { default_root.cleanup_period_days() };
    let live = LiveSet::detect(&target_root);

    // project selection over the archive's projects
    let items: Vec<(String, Option<String>)> = m.projects.iter().map(|p| (p.encoded.clone(), p.path.clone())).collect();
    let selected: Option<HashSet<String>> = if req.projects.is_empty() {
        None
    } else {
        let mut s = HashSet::new();
        for sel in &req.projects {
            for i in crate::select::select_by(&items, sel)? {
                s.insert(m.projects[i].encoded.clone());
            }
        }
        Some(s)
    };
    let sessions: Option<HashSet<String>> = if req.sessions.is_empty() {
        None
    } else {
        let mut s = HashSet::new();
        for want in &req.sessions {
            let hits: Vec<&MSession> = m.projects.iter().flat_map(|p| &p.sessions).filter(|x| x.id.starts_with(want.as_str())).collect();
            match hits.len() {
                0 => return Err(Error::NotFound(format!("session {want:?} is not in this archive"))),
                1 => {
                    s.insert(hits[0].id.clone());
                }
                _ => return Err(Error::Ambiguous { query: want.clone(), matches: hits.iter().map(|x| x.id.clone()).collect() }),
            }
        }
        Some(s)
    };
    let mut kinds: Option<HashSet<FileKind>> = None;
    for o in &req.only {
        let ks = FileKind::parse_only(o).ok_or_else(|| Error::Usage(format!("unknown --only {o:?}")))?;
        kinds.get_or_insert_with(HashSet::new).extend(ks);
    }
    // which archived projects a linked file belongs to
    let session_project: BTreeMap<&str, &str> = m.projects.iter().flat_map(|p| p.sessions.iter().map(move |s| (s.id.as_str(), p.encoded.as_str()))).collect();

    // remap: encoded dir → (new encoded, rewrite pair)
    let mut dir_map: BTreeMap<String, (String, Option<(String, String)>)> = BTreeMap::new();
    for p in &m.projects {
        if let Some((_, new)) = req.remap_dir.iter().find(|(old, _)| *old == p.encoded) {
            dir_map.insert(p.encoded.clone(), (new.clone(), None));
        } else if let Some(path) = &p.path {
            if let Some((np, old, new)) = remap_path(path, &req.remap) {
                dir_map.insert(p.encoded.clone(), (encode_path(&np), Some((old, new))));
            }
        }
    }
    let mut warnings = Vec::new();
    let local_home = ccb_core::paths::home().display().to_string();
    if req.remap.is_empty() && !m.host.home.is_empty() && m.host.home != local_home {
        let affected = m.projects.iter().filter(|p| p.path.as_deref().is_some_and(|x| x.starts_with(&m.host.home))).count();
        if affected > 0 {
            warnings.push(format!(
                "archive is from home {} ({affected} projects); to move them under {local_home} add --remap {}={local_home}",
                m.host.home, m.host.home
            ));
        }
    }

    let now = SystemTime::now();
    let risk_age = Duration::from_secs(cleanup_days.saturating_sub(1) * 86400);
    let mut rows = Vec::new();
    let mut scope_dirs: HashSet<String> = HashSet::new();
    let mut archived_targets: HashSet<String> = HashSet::new();
    for (i, f) in m.files.iter().enumerate() {
        let Some(rel) = f.rel() else { continue }; // app-state member: P2
        let proj = f.project.as_deref().or_else(|| f.session.as_deref().and_then(|s| session_project.get(s).copied()));
        if let Some(sel) = &selected {
            if !proj.is_some_and(|p| sel.contains(p)) {
                continue;
            }
        }
        if let Some(ss) = &sessions {
            if !f.session.as_ref().is_some_and(|s| ss.contains(s)) {
                continue;
            }
        }
        if kinds.as_ref().is_some_and(|k| !k.contains(&f.kind)) {
            continue;
        }
        // target rel after remap
        let mut target_rel = rel.to_string();
        let mut rewrite = None;
        if let Some(p) = &f.project {
            if let Some((newenc, rw)) = dir_map.get(p) {
                target_rel = format!("projects/{newenc}{}", &rel[("projects/".len() + p.len())..]);
                if req.rewrite_cwd && f.kind.is_jsonl() {
                    rewrite = rw.clone();
                }
            }
            scope_dirs.insert(target_rel.split('/').take(2).collect::<Vec<_>>().join("/"));
        }
        let target = fsx::safe_join(&target_root, &target_rel)?;
        archived_targets.insert(target_rel.clone());
        let arch_mtime = fmt::parse_rfc3339(&f.mtime);
        let old = arch_mtime.is_some_and(|t| now.duration_since(t).unwrap_or_default() > risk_age);
        let (mtime, refreshed) = match req.mtime {
            MtimePolicy::Preserve => (arch_mtime, false),
            MtimePolicy::Touch => (Some(now), true),
            MtimePolicy::Auto => {
                if old && f.kind.is_jsonl() {
                    (Some(now), true)
                } else {
                    (arch_mtime, false)
                }
            }
        };
        let is_live = f.session.as_ref().is_some_and(|s| live.is_live(s));
        let lmeta = std::fs::symlink_metadata(&target).ok();
        let mut note = String::new();
        let action = match lmeta {
            None => Action::Add,
            Some(md) => {
                let lsize = md.len();
                if rewrite.is_some() {
                    // content will differ by design; compare after transform is not possible cheaply
                    match req.mode {
                        Mode::Merge => {
                            note = "exists; --rewrite-cwd target differs".into();
                            Action::Conflict
                        }
                        _ => Action::Overwrite,
                    }
                } else if lsize == f.size && hash::blake3_file(&target)?.0 == f.blake3 {
                    Action::Identical
                } else if f.kind == FileKind::History && req.mode == Mode::Merge {
                    Action::MergeHistory
                } else if f.kind.is_jsonl() && lsize < f.size && same_content_prefix(&o, f, &target, lsize)? {
                    Action::Extend
                } else if f.kind.is_jsonl() && lsize > f.size && hash::blake3_prefix(&target, f.size)? == f.blake3 {
                    if req.mode == Mode::Merge {
                        note = "live copy is newer".into();
                        Action::KeepLive
                    } else {
                        Action::Overwrite
                    }
                } else if req.mode == Mode::Merge {
                    match req.on_conflict {
                        OnConflict::Skip => {
                            note = "live and archived copies differ".into();
                            Action::Conflict
                        }
                        OnConflict::KeepBoth => Action::KeepBoth,
                        OnConflict::Overwrite => Action::Overwrite,
                    }
                } else {
                    Action::Overwrite
                }
            }
        };
        let action = if is_live && (action.writes() || action == Action::Delete) {
            if req.strict {
                return Err(Error::Usage(format!(
                    "session {} is live in a running Claude Code (pid {}); close it or drop --strict",
                    f.session.as_deref().unwrap_or("?"),
                    f.session.as_ref().and_then(|s| live.sessions.get(s)).map(|l| l.pid).unwrap_or(0)
                )));
            }
            note = "session is live".into();
            Action::SkipLive
        } else {
            action
        };
        let (target_rel, target) = if action == Action::KeepBoth {
            let alt = keep_both_name(&target_rel);
            let t = fsx::safe_join(&target_root, &alt)?;
            (alt, t)
        } else {
            (target_rel, target)
        };
        rows.push(PlanRow {
            action,
            member: Some(i),
            target_rel,
            target,
            size: f.size,
            kind: Some(f.kind),
            project: f.project.clone(),
            session: f.session.clone(),
            note,
            rewrite,
            mtime,
            refreshed: refreshed && action.writes(),
        });
    }
    // mirror: delete live files in scope that the archive does not have
    if req.mode == Mode::Mirror {
        for d in &scope_dirs {
            let abs = target_root.join(d);
            let mut found = Vec::new();
            walk_files(&abs, d, &mut found);
            for (rel, p, size) in found {
                if archived_targets.contains(&rel) {
                    continue;
                }
                let sid = match crate::layout::classify(&rel) {
                    crate::layout::Class::Include { session, .. } => session,
                    _ => None,
                };
                let is_live = sid.as_ref().is_some_and(|s| live.is_live(s));
                rows.push(PlanRow {
                    action: if is_live { Action::SkipLive } else { Action::Delete },
                    member: None,
                    target_rel: rel,
                    target: p,
                    size,
                    kind: None,
                    project: d.strip_prefix("projects/").map(str::to_string),
                    session: sid,
                    note: if is_live { "session is live".into() } else { "not in archive (mirror)".into() },
                    rewrite: None,
                    mtime: None,
                    refreshed: false,
                });
            }
        }
    }
    let mut counts = BTreeMap::new();
    for r in &rows {
        *counts.entry(r.action.label().to_string()).or_insert(0) += 1;
    }
    let write_bytes = rows.iter().filter(|r| r.action.writes()).map(|r| r.size).sum();
    let safety: Vec<&PlanRow> = rows.iter().filter(|r| r.action.touches_live()).collect();
    let safety_bytes = safety.iter().map(|r| std::fs::metadata(&r.target).map(|m| m.len()).unwrap_or(0)).sum();
    let refreshed = rows.iter().filter(|r| r.refreshed).count();
    let at_risk = if req.mtime == MtimePolicy::Preserve {
        rows.iter().filter(|r| r.action.writes() && r.mtime.is_some_and(|t| now.duration_since(t).unwrap_or_default() > risk_age)).count()
    } else {
        0
    };
    if !live.is_empty() && rows.iter().any(|r| r.action == Action::SkipLive) {
        warnings
            .push(format!("{} file(s) belong to sessions live in a running Claude Code; they will be skipped", counts.get("skip-live").copied().unwrap_or(0)));
    }
    if at_risk > 0 {
        warnings.push(format!(
            "{at_risk} restored file(s) are older than cleanupPeriodDays={cleanup_days}; Claude Code may delete them again (use --mtime auto or touch)"
        ));
    }
    Ok(RestorePlan {
        archive: archive.to_path_buf(),
        archive_host: m.host.hostname.clone(),
        target_root,
        mode: req.mode,
        safety_files: safety.len(),
        safety_bytes,
        rows,
        counts,
        write_bytes,
        refreshed,
        at_risk,
        remaps: req.remap.clone(),
        warnings,
        cleanup_period_days: cleanup_days,
        opened: Some(o),
    })
}

fn keep_both_name(rel: &str) -> String {
    let stamp = fmt::stamp();
    match rel.rsplit_once('.') {
        Some((stem, ext)) if !stem.ends_with('/') => format!("{stem}.ccb-{stamp}.{ext}"),
        _ => format!("{rel}.ccb-{stamp}"),
    }
}

fn walk_files(dir: &Path, rel: &str, out: &mut Vec<(String, PathBuf, u64)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if fsx::is_ccb_temp(&name) {
            continue;
        }
        let r = format!("{rel}/{name}");
        let Ok(md) = std::fs::symlink_metadata(e.path()) else { continue };
        if md.is_dir() {
            walk_files(&e.path(), &r, out);
        } else if md.is_file() {
            out.push((r, e.path(), md.len()));
        }
    }
}

/// Byte-level, JSON-escape-aware `"cwd":"OLD…` rewrite (TRD §11.4).
pub fn rewrite_cwd(data: &[u8], old: &str, new: &str) -> Vec<u8> {
    let esc = |s: &str| {
        let j = serde_json::to_string(s).unwrap_or_default();
        j.as_bytes()[1..j.len() - 1].to_vec()
    };
    let old_e = esc(old);
    let new_e = esc(new);
    let key = b"\"cwd\"";
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        let Some(k) = memchr::memmem::find(&data[i..], key) else {
            out.extend_from_slice(&data[i..]);
            break;
        };
        let kpos = i + k;
        out.extend_from_slice(&data[i..kpos + key.len()]);
        let mut j = kpos + key.len();
        while j < data.len() && data[j].is_ascii_whitespace() {
            j += 1;
        }
        if j < data.len() && data[j] == b':' {
            j += 1;
            while j < data.len() && data[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < data.len() && data[j] == b'"' {
                let vstart = j + 1;
                let after = vstart + old_e.len();
                if data[vstart..].starts_with(&old_e) && after < data.len() && (data[after] == b'"' || data[after] == b'/') {
                    out.extend_from_slice(&data[kpos + key.len()..vstart]);
                    out.extend_from_slice(&new_e);
                    i = after;
                    continue;
                }
            }
        }
        i = kpos + key.len();
    }
    out
}

/// Line-union merge for history.jsonl; None if either side is unsorted.
pub fn merge_history(live: &[u8], arch: &[u8]) -> Option<Vec<u8>> {
    fn ts(line: &[u8]) -> Option<f64> {
        let v: serde_json::Value = serde_json::from_slice(line).ok()?;
        match v.get("timestamp")? {
            serde_json::Value::Number(n) => n.as_f64(),
            serde_json::Value::String(s) => {
                fmt::parse_rfc3339(s).map(|t| t.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0))
            }
            _ => None,
        }
    }
    let lines = |d: &[u8]| -> Vec<Vec<u8>> { d.split(|&b| b == b'\n').filter(|l| !l.is_empty()).map(|l| l.to_vec()).collect() };
    let l = lines(live);
    let a = lines(arch);
    let have: HashSet<&Vec<u8>> = l.iter().collect();
    let add: Vec<&Vec<u8>> = a.iter().filter(|x| !have.contains(x)).collect();
    let lt: Vec<f64> = l.iter().map(|x| ts(x).unwrap_or(f64::NAN)).collect();
    let at: Vec<f64> = add.iter().map(|x| ts(x).unwrap_or(f64::NAN)).collect();
    let sorted = |v: &[f64]| v.iter().all(|x| !x.is_nan()) && v.windows(2).all(|w| w[0] <= w[1]);
    if !sorted(&lt) || !sorted(&at) {
        return None;
    }
    let mut out = Vec::with_capacity(live.len() + arch.len());
    let (mut i, mut j) = (0, 0);
    while i < l.len() || j < add.len() {
        let take_live = j >= add.len() || (i < l.len() && lt[i] <= at[j]);
        if take_live {
            out.extend_from_slice(&l[i]);
            i += 1;
        } else {
            out.extend_from_slice(add[j]);
            j += 1;
        }
        out.push(b'\n');
    }
    Some(out)
}

pub fn apply(mut plan: RestorePlan, req: &RestoreRequest, io: &Io) -> Result<RestoreOutcome> {
    ccb_core::journal::ensure_no_open()?;
    let _lock = ccb_core::lock::mutate_lock()?;
    let opened = plan.opened.take().ok_or_else(|| Error::other("plan has no archive"))?;
    // history merge may fall back to conflict
    for r in plan.rows.iter_mut().filter(|r| r.action == Action::MergeHistory) {
        let f = &opened.manifest.files[r.member.unwrap()];
        let mut a = Vec::new();
        opened.open_file(f)?.read_to_end(&mut a).map_err(|e| Error::other(e.to_string()))?;
        let l = std::fs::read(&r.target).map_err(|e| Error::io("read", &r.target, e))?;
        if merge_history(&l, &a).is_none() {
            r.action = Action::Conflict;
            r.note = "history.jsonl not timestamp-ordered; cannot merge".into();
        }
    }
    let todo: Vec<&PlanRow> = plan.rows.iter().filter(|r| r.action.writes() || r.action == Action::Delete).collect();
    let skipped_live = plan.rows.iter().filter(|r| r.action == Action::SkipLive).count();
    let conflicts = plan.rows.iter().filter(|r| r.action == Action::Conflict).count();
    if todo.is_empty() {
        return Ok(RestoreOutcome { written: 0, deleted: 0, bytes: 0, safety_archive: None, refreshed: 0, skipped_live, conflicts });
    }
    if req.mode == Mode::Mirror && plan.count(Action::Delete) > 0 {
        io.ask(Question::required(format!("Mirror mode will DELETE {} live file(s) that are not in the archive. Continue?", plan.count(Action::Delete))))?;
    }
    // safety archive
    let mut safety = None;
    let touched: Vec<&PlanRow> = todo.iter().copied().filter(|r| r.action.touches_live()).collect();
    if !req.no_safety && (!touched.is_empty() || todo.iter().any(|r| r.action == Action::Add)) {
        let entries: Vec<FileEntry> = touched
            .iter()
            .filter_map(|r| {
                let md = std::fs::metadata(&r.target).ok()?;
                Some(FileEntry {
                    rel: r.target_rel.clone(),
                    abs: r.target.clone(),
                    kind: r.kind.unwrap_or(FileKind::Other),
                    size: md.len(),
                    mtime: md.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    mode: fsx::mode_of(&md),
                    session: r.session.clone(),
                    project: r.project.clone(),
                })
            })
            .collect();
        let created: Vec<String> =
            todo.iter().filter(|r| matches!(r.action, Action::Add | Action::KeepBoth)).map(|r| format!("{PREFIX}{}", r.target_rel)).collect();
        let dest = crate::backup::unique_path(&req.safety_dir, &format!("pre-restore-{}", fmt::stamp()), ".tar.zst");
        let troot = ClaudeRoot::at(&plan.target_root);
        let out = pack(
            PackSpec {
                root: &troot,
                entries,
                app_state: None,
                dest,
                kind: "pre-restore".into(),
                selection: Selection { tiers: vec!["context".into()], ..Default::default() },
                level: req.level,
                mem: 256 << 20,
                threads: None,
                restore: Some(RestoreInfo {
                    of_archive: plan.archive.display().to_string(),
                    target_root: plan.target_root.display().to_string(),
                    created_paths: created,
                    journal_id: String::new(),
                }),
                inv: None,
                unknown_top_level: vec![],
            },
            io,
        )?;
        safety = Some(out.archive);
    } else if req.no_safety && !touched.is_empty() {
        io.ask(Question::required(format!("Restore WITHOUT a safety archive will change {} live file(s) with no undo. Continue?", touched.len())))?;
    }

    let mut journal = Journal::begin("restore", &plan.target_root, &plan.archive.display().to_string())?;
    let total: u64 = todo.iter().map(|r| r.size).sum();
    io.reporter.event(Event::Stage { name: "restore".into(), total_bytes: total, total_items: todo.len() as u64 });
    let mut done = 0u64;
    let mut written = 0usize;
    let mut deleted = 0usize;
    let mut expected: Vec<(PathBuf, String)> = Vec::new();
    let res: Result<()> = (|| {
        for (n, r) in todo.iter().enumerate() {
            io.cancel.check()?;
            if r.action == Action::Delete {
                journal.delete(&r.target)?;
                deleted += 1;
                continue;
            }
            let f = &opened.manifest.files[r.member.unwrap()];
            let mode = if f.mode == 0 { 0o644 } else { f.mode };
            let h = if r.action == Action::MergeHistory {
                let mut a = Vec::new();
                opened.open_file(f)?.read_to_end(&mut a).map_err(|e| Error::other(e.to_string()))?;
                let l = std::fs::read(&r.target).map_err(|e| Error::io("read", &r.target, e))?;
                let merged = merge_history(&l, &a).ok_or_else(|| Error::other("history merge failed"))?;
                journal.write_file(&r.target, &mut &merged[..], None, mode)?
            } else if let Some((old, new)) = &r.rewrite {
                let mut a = Vec::new();
                opened.open_file(f)?.read_to_end(&mut a).map_err(|e| Error::other(e.to_string()))?;
                let out = rewrite_cwd(&a, old, new);
                journal.write_file(&r.target, &mut &out[..], r.mtime, mode)?
            } else {
                let mut rd = opened.open_file(f)?;
                let h = journal.write_file(&r.target, &mut rd, r.mtime, mode)?;
                if h != f.blake3 {
                    return Err(Error::Verify(format!("{}: written content does not match the archive", r.target_rel)));
                }
                h
            };
            expected.push((r.target.clone(), h));
            written += 1;
            done += r.size;
            io.reporter.event(Event::Progress { done_bytes: done, done_items: n as u64 + 1, label: r.target_rel.clone() });
        }
        // post-verify
        for (p, h) in &expected {
            if hash::blake3_file(p)?.0 != *h {
                return Err(Error::Verify(format!("{} changed after write", p.display())));
            }
        }
        Ok(())
    })();
    io.reporter.event(Event::StageEnd);
    match res {
        Ok(()) => journal.commit()?,
        Err(e) => {
            let rb = journal.rollback().err().map(Box::new);
            return Err(Error::RolledBack { cause: Box::new(e), rollback: rb });
        }
    }
    Ok(RestoreOutcome {
        written,
        deleted,
        bytes: done,
        safety_archive: safety,
        refreshed: plan.rows.iter().filter(|r| r.refreshed).count(),
        skipped_live,
        conflicts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cwd_rewrite_is_anchored() {
        let d = br#"{"cwd":"/Users/alice/app","x":"/Users/alice/app"}
{"cwd" : "/Users/alicex/app"}
{"cwd":"/Users/alice"}
"#;
        let out = String::from_utf8(rewrite_cwd(d, "/Users/alice", "/home/bob")).unwrap();
        assert!(out.contains(r#""cwd":"/home/bob/app","x":"/Users/alice/app""#));
        assert!(out.contains(r#""cwd" : "/Users/alicex/app""#));
        assert!(out.contains(r#"{"cwd":"/home/bob"}"#));
    }
    #[test]
    fn history_union() {
        let l = b"{\"display\":\"a\",\"timestamp\":1}\n{\"display\":\"c\",\"timestamp\":3}\n";
        let a = b"{\"display\":\"a\",\"timestamp\":1}\n{\"display\":\"b\",\"timestamp\":2}\n";
        let m = String::from_utf8(merge_history(l, a).unwrap()).unwrap();
        assert_eq!(m.lines().count(), 3);
        assert!(m.lines().nth(1).unwrap().contains("\"b\""));
    }
    #[test]
    fn remap_longest_and_boundary() {
        let r = vec![("/Users/alice".to_string(), "/home/a".to_string()), ("/Users/alice/work".to_string(), "/w".to_string())];
        assert_eq!(remap_path("/Users/alice/work/x", &r).unwrap().0, "/w/x");
        assert_eq!(remap_path("/Users/alice/y", &r).unwrap().0, "/home/a/y");
        assert!(remap_path("/Users/alicex", &r).is_none());
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct UndoOutcome {
    pub restored: usize,
    pub removed: usize,
    pub target_root: PathBuf,
}

/// Undo a restore from its `pre-restore` safety archive: put back every
/// replaced file and delete the files that restore added.
pub fn undo(safety: &Path, io: &Io) -> Result<UndoOutcome> {
    let o = Opened::open(safety)?;
    let info = match (&o.manifest.kind[..], &o.manifest.restore) {
        ("pre-restore", Some(i)) => i.clone(),
        _ => return Err(Error::Usage(format!("{} is not a pre-restore safety archive", safety.display()))),
    };
    ccb_core::journal::ensure_no_open()?;
    let _lock = ccb_core::lock::mutate_lock()?;
    let root = PathBuf::from(&info.target_root);
    let mut j = Journal::begin("undo-restore", &root, &safety.display().to_string())?;
    let mut restored = 0;
    let mut removed = 0;
    let res: Result<()> = (|| {
        for f in &o.manifest.files {
            io.cancel.check()?;
            let Some(rel) = f.rel() else { continue };
            let target = fsx::safe_join(&root, rel)?;
            let mut r = o.open_file(f)?;
            let h = j.write_file(&target, &mut r, fmt::parse_rfc3339(&f.mtime), if f.mode == 0 { 0o644 } else { f.mode })?;
            if h != f.blake3 {
                return Err(Error::Verify(format!("{rel}: undo content mismatch")));
            }
            restored += 1;
        }
        for p in &info.created_paths {
            let Some(rel) = p.strip_prefix(PREFIX) else { continue };
            let target = fsx::safe_join(&root, rel)?;
            if target.exists() {
                j.delete(&target)?;
                removed += 1;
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
    Ok(UndoOutcome { restored, removed, target_root: root })
}
