//! Backup pipeline (TRD §9): plan → parallel pack → spool → finalize →
//! quick verify → rotate.

use crate::index::{LineProbe, SessionMeta};
use crate::layout::{FileKind, Tier};
use crate::manifest::*;
use crate::root::ClaudeRoot;
use crate::scan::{FileEntry, Inventory};
use ccb_core::archive::frames::{FrameEncoder, BATCH_FRAME, SMALL_FILE};
use ccb_core::archive::{ArchiveWriter, FrameRef};
use ccb_core::events::{Event, Io, Question};
use ccb_core::snapshot::{snapshot_into, ByteSink, NoSink, SnapResult};
use ccb_core::{fmt, fsx, Error, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime};

#[derive(Debug, Clone, Default)]
pub struct BackupRequest {
    pub out_dir: PathBuf,
    pub projects: Vec<String>,
    pub sessions: Vec<String>,
    pub only: Vec<String>,
    /// Duration, date, or "last".
    pub since: Option<String>,
    pub with_config: bool,
    pub with_app_state: bool,
    pub no_redact: bool,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub level: i32,
    pub threads: Option<usize>,
    pub mem: u64,
    pub keep: Option<String>,
    pub verify: bool,
    pub name: Option<String>,
    pub dry_run: bool,
}

#[derive(Debug, Clone)]
pub struct BackupPlan {
    pub entries: Vec<FileEntry>,
    pub app_state: Option<Vec<u8>>,
    pub bytes: u64,
    pub projects: usize,
    pub sessions: usize,
    pub kind: String,
    pub archive_path: PathBuf,
    pub selection: Selection,
    pub warnings: Vec<String>,
    pub live_sessions: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct BackupOutcome {
    pub archive: PathBuf,
    pub sha256: String,
    pub kind: String,
    pub files: u64,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub duration_ms: u128,
    pub skipped: Vec<MSkipped>,
    pub rotated: Vec<PathBuf>,
    pub projects: usize,
    pub sessions: usize,
}

fn globset(pats: &[String]) -> Result<Option<GlobSet>> {
    if pats.is_empty() {
        return Ok(None);
    }
    let mut b = GlobSetBuilder::new();
    for p in pats {
        b.add(Glob::new(p).map_err(|e| Error::Usage(format!("bad glob {p:?}: {e}")))?);
    }
    Ok(Some(b.build().map_err(|e| Error::Usage(e.to_string()))?))
}

/// Archives of this root in `dir`, newest first: (path, manifest).
pub fn list_archives(dir: &Path) -> Vec<(PathBuf, Manifest)> {
    let mut v = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return v };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if !n.ends_with(".tar.zst") || n.starts_with('.') {
            continue;
        }
        if let Ok(o) = Opened::open(&e.path()) {
            v.push((e.path(), o.manifest));
        }
    }
    v.sort_by(|a, b| b.1.created_at.cmp(&a.1.created_at));
    v
}

fn since_cutoff(req: &BackupRequest, root: &ClaudeRoot) -> Result<Option<SystemTime>> {
    match req.since.as_deref() {
        None => Ok(None),
        Some("last") => {
            let root_s = root.dir.display().to_string();
            let last = list_archives(&req.out_dir)
                .into_iter()
                .find(|(_, m)| (m.kind == "full" || m.kind == "partial") && m.source.root == root_s)
                .and_then(|(_, m)| fmt::parse_rfc3339(&m.created_at));
            match last {
                Some(t) => Ok(Some(t)),
                None => Err(Error::Usage(format!("--since last: no previous Claude backup in {} (run a full backup first)", req.out_dir.display()))),
            }
        }
        Some(s) => fmt::parse_since(s).map(Some),
    }
}

/// Redact secrets from `~/.claude.json` (PRD §6.2).
pub fn redact_app_state(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut v: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| Error::other(format!(".claude.json: {e}")))?;
    fn scrub_mcp(v: &mut serde_json::Value) {
        if let Some(servers) = v.get_mut("mcpServers").and_then(|m| m.as_object_mut()) {
            for (_, s) in servers.iter_mut() {
                if let Some(o) = s.as_object_mut() {
                    o.remove("env");
                    o.remove("headers");
                }
            }
        }
    }
    if let Some(o) = v.as_object_mut() {
        for k in ["oauthAccount", "userID", "machineID", "primaryApiKey", "customApiKeyResponses"] {
            o.remove(k);
        }
    }
    scrub_mcp(&mut v);
    if let Some(projects) = v.get_mut("projects").and_then(|p| p.as_object_mut()) {
        for (_, p) in projects.iter_mut() {
            scrub_mcp(p);
        }
    }
    Ok(serde_json::to_vec_pretty(&v)?)
}

pub fn plan(inv: &Inventory, req: &BackupRequest) -> Result<BackupPlan> {
    let root = &inv.root;
    let cutoff = since_cutoff(req, root)?;
    let mut kinds: Option<HashSet<FileKind>> = None;
    for o in &req.only {
        let ks = FileKind::parse_only(o).ok_or_else(|| {
            Error::Usage(format!("unknown --only {o:?}; use transcripts, memory, file-history, history, todos, plans, paste-cache, session-env, config"))
        })?;
        kinds.get_or_insert_with(HashSet::new).extend(ks);
    }
    let with_config = req.with_config || kinds.as_ref().is_some_and(|k| k.contains(&FileKind::Config));
    let excl = globset(&req.exclude)?;
    let selected_projects: Option<Vec<usize>> = if req.projects.is_empty() { None } else { Some(crate::select::select_many(&inv.projects, &req.projects)?) };
    let mut session_filter: Option<HashSet<String>> = None;
    for s in &req.sessions {
        match inv.find_session(s) {
            Some((_, sess)) => {
                session_filter.get_or_insert_with(HashSet::new).insert(sess.id.clone());
            }
            None => return Err(Error::NotFound(format!("session {s:?} (use `ccb list --sessions` or browse)"))),
        }
    }
    let scoped = selected_projects.is_some() || session_filter.is_some();
    let kind_ok = |k: FileKind| kinds.as_ref().is_none_or(|ks| ks.contains(&k));
    let new_enough = |t: SystemTime| cutoff.is_none_or(|c| t >= c);
    let mut entries: Vec<FileEntry> = Vec::new();
    let mut projects = 0usize;
    let mut sessions = 0usize;
    let mut live_sessions = 0usize;
    for (pi, p) in inv.projects.iter().enumerate() {
        if let Some(sel) = &selected_projects {
            if !sel.contains(&pi) {
                continue;
            }
        }
        let mut any = false;
        for s in &p.sessions {
            if session_filter.as_ref().is_some_and(|f| !f.contains(&s.id)) {
                continue;
            }
            if !s.files().any(|f| new_enough(f.mtime)) {
                continue;
            }
            let mut took = false;
            for f in s.files() {
                if kind_ok(f.kind) {
                    entries.push(f.clone());
                    took = true;
                }
            }
            if took {
                sessions += 1;
                any = true;
                if s.live {
                    live_sessions += 1;
                }
            }
        }
        if session_filter.is_none() {
            for f in p.memory.iter().chain(p.other.iter()) {
                if kind_ok(f.kind) && new_enough(f.mtime) {
                    entries.push(f.clone());
                    any = true;
                }
            }
        }
        if any {
            projects += 1;
        }
    }
    if !scoped {
        for f in &inv.global {
            if kind_ok(f.kind) && new_enough(f.mtime) {
                entries.push(f.clone());
            }
        }
    }
    if with_config && !scoped {
        for f in &inv.config {
            if new_enough(f.mtime) {
                entries.push(f.clone());
            }
        }
    }
    // --include: files under unknown top-level entries
    if let Some(incl) = globset(&req.include)? {
        for top in &inv.unknown_top_level {
            let dir = root.dir.join(top.trim_end_matches('/'));
            let mut found = Vec::new();
            let mut sk = Vec::new();
            if dir.is_dir() {
                walk_plain(&dir, top.trim_end_matches('/'), &mut found, &mut sk);
            } else if dir.is_file() {
                if let Ok(md) = std::fs::metadata(&dir) {
                    found.push((top.clone(), dir.clone(), md));
                }
            }
            for (rel, abs, md) in found {
                if incl.is_match(&rel) && new_enough(md.modified().unwrap_or(SystemTime::UNIX_EPOCH)) {
                    entries.push(FileEntry {
                        rel,
                        abs,
                        kind: FileKind::Other,
                        size: md.len(),
                        mtime: md.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                        mode: fsx::mode_of(&md),
                        session: None,
                        project: None,
                    });
                }
            }
        }
    }
    if let Some(ex) = &excl {
        entries.retain(|f| !ex.is_match(&f.rel));
    }
    entries.sort_by(|a, b| (a.kind.tier(), &a.rel).cmp(&(b.kind.tier(), &b.rel)));
    entries.dedup_by(|a, b| a.rel == b.rel);

    let mut app_state = None;
    if req.with_app_state {
        if let Some(p) = &root.app_state {
            let bytes = std::fs::read(p).map_err(|e| Error::io("read", p, e))?;
            app_state = Some(if req.no_redact { bytes } else { redact_app_state(&bytes)? });
        }
    }
    let partial = scoped || cutoff.is_some() || kinds.is_some();
    let kind = if partial { "partial" } else { "full" }.to_string();
    let stem = req.name.clone().unwrap_or_else(|| format!("ccb-claude-{}-{}{}", fmt::hostname(), fmt::stamp(), if partial { "-partial" } else { "" }));
    let archive_path = unique_path(&req.out_dir, &stem, ".tar.zst");
    let mut tiers = vec!["context".to_string()];
    if with_config {
        tiers.push("config".into());
    }
    if app_state.is_some() {
        tiers.push("app-state".into());
    }
    let selection = Selection {
        tiers,
        projects: selected_projects.map(|v| v.iter().map(|&i| inv.projects[i].encoded.clone()).collect()),
        sessions: session_filter.map(|s| s.into_iter().collect()),
        only: (!req.only.is_empty()).then(|| req.only.clone()),
        since: cutoff.map(fmt::rfc3339),
        include: req.include.clone(),
        exclude: req.exclude.clone(),
        app_state_redacted: app_state.is_some() && !req.no_redact,
    };
    let mut warnings = Vec::new();
    if !inv.unknown_top_level.is_empty() && req.include.is_empty() {
        warnings.push(format!("not included (unknown to this ccb version): {} — use --include to add", inv.unknown_top_level.join(", ")));
    }
    let bytes = entries.iter().map(|e| e.size).sum::<u64>() + app_state.as_ref().map_or(0, |a| a.len() as u64);
    Ok(BackupPlan { entries, app_state, bytes, projects, sessions, kind, archive_path, selection, warnings, live_sessions })
}

fn walk_plain(dir: &Path, rel: &str, out: &mut Vec<(String, PathBuf, std::fs::Metadata)>, sk: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let r = format!("{rel}/{}", e.file_name().to_string_lossy());
        let Ok(md) = std::fs::symlink_metadata(e.path()) else { continue };
        if md.is_dir() {
            walk_plain(&e.path(), &r, out, sk);
        } else if md.is_file() {
            out.push((r, e.path(), md));
        } else {
            sk.push(r);
        }
    }
}

pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut p = dir.join(format!("{stem}{ext}"));
    let mut i = 2;
    while p.exists() {
        p = dir.join(format!("{stem}-{i}{ext}"));
        i += 1;
    }
    p
}

/// Packing unit: a batch of small files, or one large file.
struct Task {
    seq: usize,
    files: Vec<usize>,
    bytes: u64,
}

struct Packed {
    sink: ccb_core::archive::frames::Sink,
    locs: Vec<FrameRef>,
    results: Vec<(usize, FileResult)>,
}

#[allow(clippy::large_enum_variant)]
enum FileResult {
    Ok { snap: ccb_core::snapshot::Snap, lines: u64, meta: Option<SessionMeta> },
    Gone,
    Skipped { reason: String, detail: String },
}

struct LineCount(u64);
impl ByteSink for LineCount {
    fn reset(&mut self) {
        self.0 = 0;
    }
    fn feed(&mut self, d: &[u8]) {
        self.0 += memchr::memchr_iter(b'\n', d).count() as u64;
    }
}

fn make_tasks(entries: &[FileEntry]) -> Vec<Task> {
    let mut tasks = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    let mut cur_bytes = 0u64;
    for (i, e) in entries.iter().enumerate() {
        if e.size >= SMALL_FILE {
            if !cur.is_empty() {
                tasks.push(Task { seq: tasks.len(), files: std::mem::take(&mut cur), bytes: cur_bytes });
                cur_bytes = 0;
            }
            tasks.push(Task { seq: tasks.len(), files: vec![i], bytes: e.size });
        } else {
            cur.push(i);
            cur_bytes += e.size + 1024;
            if cur_bytes >= BATCH_FRAME as u64 {
                tasks.push(Task { seq: tasks.len(), files: std::mem::take(&mut cur), bytes: cur_bytes });
                cur_bytes = 0;
            }
        }
    }
    if !cur.is_empty() {
        tasks.push(Task { seq: tasks.len(), files: cur, bytes: cur_bytes });
    }
    tasks
}

pub struct PackSpec<'a> {
    pub root: &'a ClaudeRoot,
    pub entries: Vec<FileEntry>,
    pub app_state: Option<Vec<u8>>,
    pub dest: PathBuf,
    pub kind: String,
    pub selection: Selection,
    pub level: i32,
    pub mem: u64,
    pub threads: Option<usize>,
    pub restore: Option<RestoreInfo>,
    /// Inventory used to describe projects/sessions in the manifest.
    pub inv: Option<&'a Inventory>,
    pub unknown_top_level: Vec<String>,
}

/// Pack an explicit file list into a Claude archive (used by backup, and by
/// restore/prune safety archives).
pub fn pack(spec: PackSpec<'_>, io: &Io) -> Result<BackupOutcome> {
    let start = Instant::now();
    let out_dir = spec.dest.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    fsx::ensure_dir(&out_dir, true)?;
    let stem = spec.dest.file_name().unwrap().to_string_lossy().trim_end_matches(".tar.zst").to_string();
    let mut writer = ArchiveWriter::new(&out_dir, &stem, spec.level)?;
    let entries = &spec.entries;
    let tasks = make_tasks(entries);
    let total_bytes: u64 = entries.iter().map(|e| e.size).sum();
    io.reporter.event(Event::Stage { name: "pack".into(), total_bytes, total_items: entries.len() as u64 });
    let done_bytes = AtomicU64::new(0);
    let done_items = AtomicU64::new(0);
    let mem = spec.mem.max(32 << 20);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(spec.threads.unwrap_or(0)).build().map_err(|e| Error::other(format!("thread pool: {e}")))?;

    let mut results: Vec<Option<FileResult>> = (0..entries.len()).map(|_| None).collect();
    let mut locs_all: Vec<Option<FrameRef>> = vec![None; entries.len()];
    let level = spec.level;
    let spill = out_dir.clone();
    let pack_task = |t: &Task| -> Result<Packed> {
        io.cancel.check()?;
        let mut enc = FrameEncoder::new(level, &spill)?;
        let mut res = Vec::with_capacity(t.files.len());
        for &i in &t.files {
            let e = &entries[i];
            let member = format!("{PREFIX}{}", e.rel);
            let r = if e.kind == FileKind::Transcript {
                let mut probe = LineProbe::new();
                let r = snapshot_into(&mut enc, &e.abs, &member, true, &mut probe)?;
                match r {
                    SnapResult::Ok(snap) => {
                        let meta = probe.finish();
                        FileResult::Ok { lines: meta.lines, snap, meta: Some(meta) }
                    }
                    SnapResult::Gone => FileResult::Gone,
                    SnapResult::Skipped { reason, detail } => FileResult::Skipped { reason: reason.into(), detail },
                }
            } else if e.kind.is_jsonl() {
                let mut lc = LineCount(0);
                match snapshot_into(&mut enc, &e.abs, &member, true, &mut lc)? {
                    SnapResult::Ok(snap) => FileResult::Ok { snap, lines: lc.0, meta: None },
                    SnapResult::Gone => FileResult::Gone,
                    SnapResult::Skipped { reason, detail } => FileResult::Skipped { reason: reason.into(), detail },
                }
            } else {
                match snapshot_into(&mut enc, &e.abs, &member, false, &mut NoSink)? {
                    SnapResult::Ok(snap) => FileResult::Ok { snap, lines: 0, meta: None },
                    SnapResult::Gone => FileResult::Gone,
                    SnapResult::Skipped { reason, detail } => FileResult::Skipped { reason: reason.into(), detail },
                }
            };
            let b = done_bytes.fetch_add(e.size, Ordering::Relaxed) + e.size;
            let n = done_items.fetch_add(1, Ordering::Relaxed) + 1;
            io.reporter.event(Event::Progress { done_bytes: b, done_items: n, label: short_label(e) });
            res.push((i, r));
        }
        let (sink, locs) = enc.finish()?;
        Ok(Packed { sink, locs, results: res })
    };

    let res: Result<()> = (|| {
        let mut idx = 0;
        while idx < tasks.len() {
            // window bounded by the memory budget
            let mut end = idx;
            let mut budget = 0u64;
            while end < tasks.len() && (end == idx || budget + tasks[end].bytes <= mem) {
                budget += tasks[end].bytes;
                end += 1;
            }
            let window = &tasks[idx..end];
            let packed: Vec<Result<Packed>> = pool.install(|| window.par_iter().map(&pack_task).collect());
            for (t, p) in window.iter().zip(packed) {
                let p = p?;
                debug_assert!(t.seq < tasks.len());
                let rebased = writer.append(p.sink, p.locs)?;
                for (i, r) in p.results {
                    if let FileResult::Ok { snap, .. } = &r {
                        locs_all[i] = Some(rebased[snap.entry]);
                    }
                    results[i] = Some(r);
                }
            }
            idx = end;
        }
        Ok(())
    })();
    if let Err(e) = res {
        writer.abort();
        return Err(e);
    }
    io.reporter.event(Event::StageEnd);

    // app state member
    let mut app_loc = None;
    if let Some(bytes) = &spec.app_state {
        let mut enc = FrameEncoder::new(level, &out_dir)?;
        let i = ccb_core::archive::writer::write_mem_entry(&mut enc, APP_STATE_MEMBER, bytes, 0o600, now_secs())?;
        let (sink, locs) = enc.finish()?;
        let rebased = writer.append(sink, locs)?;
        app_loc = Some((rebased[i], blake3::hash(bytes).to_hex().to_string(), bytes.len() as u64));
    }

    // manifest
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    let mut metas: HashMap<String, SessionMeta> = HashMap::new();
    let mut bytes_in = 0u64;
    for (i, e) in entries.iter().enumerate() {
        match results[i].take() {
            Some(FileResult::Ok { snap, lines, meta }) => {
                bytes_in += snap.len;
                if let (Some(m), Some(s)) = (meta, &e.session) {
                    metas.insert(s.clone(), m);
                }
                files.push(MFile {
                    path: format!("{PREFIX}{}", e.rel),
                    kind: e.kind,
                    project: e.project.clone(),
                    session: e.session.clone(),
                    size: snap.len,
                    blake3: snap.blake3,
                    mtime: fmt::rfc3339_nanos(snap.mtime),
                    mode: snap.mode,
                    jsonl: e.kind.is_jsonl().then_some(JsonlInfo { lines, tail_trimmed: snap.tail_trimmed }),
                    frame: locs_all[i].unwrap_or_default(),
                });
            }
            Some(FileResult::Gone) => {}
            Some(FileResult::Skipped { reason, detail }) => skipped.push(MSkipped { path: format!("{PREFIX}{}", e.rel), reason, detail }),
            None => {}
        }
    }
    if let Some((loc, h, n)) = app_loc {
        bytes_in += n;
        files.push(MFile {
            path: APP_STATE_MEMBER.into(),
            kind: FileKind::AppState,
            project: None,
            session: None,
            size: n,
            blake3: h,
            mtime: fmt::rfc3339_nanos(SystemTime::now()),
            mode: 0o600,
            jsonl: None,
            frame: loc,
        });
    }
    let projects = describe_projects(spec.inv, &files, &metas);
    let cc_version = metas.values().filter_map(|m| m.cc_version.clone()).max();
    let manifest = Manifest {
        format: FORMAT.into(),
        format_version: FORMAT_VERSION,
        kind: spec.kind.clone(),
        tool: Tool { name: "ccb".into(), version: ccb_core::VERSION.into() },
        created_at: fmt::rfc3339(SystemTime::now()),
        host: Host {
            hostname: fmt::hostname(),
            os: std::env::consts::OS.into(),
            arch: std::env::consts::ARCH.into(),
            home: ccb_core::paths::home().display().to_string(),
        },
        source: SourceInfo {
            ty: "claude-code".into(),
            root: spec.root.dir.display().to_string(),
            root_source: format!("{:?}", spec.root.source).to_lowercase(),
            app_state_path: spec.root.app_state.as_ref().map(|p| p.display().to_string()),
            claude_code_version_source: if cc_version.is_some() { "transcript" } else { "unknown" }.into(),
            claude_code_version: cc_version,
            cleanup_period_days: spec.root.cleanup_period_days(),
        },
        selection: spec.selection.clone(),
        compression: Compression { codec: "zstd".into(), level, max_frame_bytes: ccb_core::archive::frames::MAX_FRAME as u64 },
        totals: Totals {
            files: files.len() as u64,
            bytes: bytes_in,
            projects: projects.len() as u64,
            sessions: projects.iter().map(|p| p.sessions.len() as u64).sum(),
        },
        projects,
        files,
        skipped: skipped.clone(),
        unknown_top_level: spec.unknown_top_level.clone(),
        restore: spec.restore.clone(),
    };
    let json = serde_json::to_vec_pretty(&manifest)?;
    io.reporter.event(Event::Stage { name: "write".into(), total_bytes: 0, total_items: 0 });
    let fin = writer.finalize(&json, &spec.dest, now_secs())?;
    io.reporter.event(Event::StageEnd);
    Ok(BackupOutcome {
        archive: fin.path,
        sha256: fin.sha256,
        kind: spec.kind,
        files: manifest.totals.files,
        bytes_in,
        bytes_out: fin.size,
        duration_ms: start.elapsed().as_millis(),
        skipped,
        rotated: vec![],
        projects: manifest.totals.projects as usize,
        sessions: manifest.totals.sessions as usize,
    })
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn short_label(e: &FileEntry) -> String {
    match (&e.project, &e.session) {
        (Some(p), Some(s)) => format!("{}/{}", p.rsplit('-').next().unwrap_or(p), &s[..s.len().min(8)]),
        _ => e.rel.clone(),
    }
}

fn describe_projects(inv: Option<&Inventory>, files: &[MFile], metas: &HashMap<String, SessionMeta>) -> Vec<MProject> {
    let mut by_project: BTreeMap<String, (u64, Option<String>, BTreeMap<String, (u64, u32)>)> = BTreeMap::new();
    for f in files {
        if let Some(p) = &f.project {
            let ent = by_project.entry(p.clone()).or_default();
            ent.0 += f.size;
            if ent.1.as_deref().is_none_or(|m| f.mtime.as_str() > m) {
                ent.1 = Some(f.mtime.clone());
            }
            if let Some(s) = &f.session {
                let se = ent.2.entry(s.clone()).or_default();
                se.0 += f.size;
                if f.kind == FileKind::SubagentTranscript {
                    se.1 += 1;
                }
            }
        } else if let Some(s) = &f.session {
            // linked files (file-history, todos, session-env) count toward their session
            if let Some(inv) = inv {
                if let Some((p, _)) = inv.find_session(s) {
                    let ent = by_project.entry(p.encoded.clone()).or_default();
                    ent.0 += f.size;
                    ent.2.entry(s.clone()).or_default().0 += f.size;
                }
            }
        }
    }
    let mut out = Vec::new();
    for (enc, (bytes, last, sessions)) in by_project {
        let proj = inv.and_then(|i| i.projects.iter().find(|p| p.encoded == enc));
        let mut ms: Vec<MSession> = sessions
            .into_iter()
            .map(|(sid, (b, subs))| {
                let meta = metas.get(&sid).cloned().unwrap_or_default();
                MSession::from_meta(&sid, &meta, subs, b)
            })
            .collect();
        ms.sort_by(|a, b| b.last_ts.cmp(&a.last_ts));
        out.push(MProject {
            encoded: enc.clone(),
            path: proj.and_then(|p| p.path.clone()),
            path_source: proj.map(|p| p.path_source).unwrap_or_default(),
            path_existed: proj.and_then(|p| p.path_exists),
            bytes,
            last_activity: last,
            sessions: ms,
        });
    }
    out
}

/// Full backup flow: plan → confirm → pack → quick verify → rotate.
pub fn run(inv: &Inventory, req: &BackupRequest, io: &Io, on_plan: &dyn Fn(&BackupPlan)) -> Result<Option<BackupOutcome>> {
    let plan = plan(inv, req)?;
    on_plan(&plan);
    if plan.entries.is_empty() && plan.app_state.is_none() {
        return Err(Error::Usage("nothing to back up with these filters".into()));
    }
    if let Some(free) = fsx::free_space(&req.out_dir) {
        let need = plan.bytes / 3 + (64 << 20);
        if free < need {
            return Err(Error::other(format!("not enough free space in {}: need ~{}, have {}", req.out_dir.display(), fmt::bytes(need), fmt::bytes(free))));
        }
    }
    if req.dry_run {
        return Ok(None);
    }
    io.ask(Question::recommended(format!(
        "Back up {} files ({}) to {}?",
        plan.entries.len(),
        fmt::bytes(plan.bytes),
        fmt::short_path(&plan.archive_path.display().to_string(), 80)
    )))?;
    fsx::ensure_dir(&req.out_dir, true)?;
    let _lock = ccb_core::lock::Lock::acquire(&req.out_dir.join(".ccb.lock"))?;
    let mut outcome = pack(
        PackSpec {
            root: &inv.root,
            entries: plan.entries.clone(),
            app_state: plan.app_state.clone(),
            dest: plan.archive_path.clone(),
            kind: plan.kind.clone(),
            selection: plan.selection.clone(),
            level: req.level,
            mem: req.mem,
            threads: req.threads,
            restore: None,
            inv: Some(inv),
            unknown_top_level: inv.unknown_top_level.clone(),
        },
        io,
    )?;
    if req.verify {
        io.reporter.event(Event::Stage { name: "verify".into(), total_bytes: outcome.bytes_in, total_items: outcome.files });
        let rep = crate::verify::verify(&outcome.archive, true, io)?;
        io.reporter.event(Event::StageEnd);
        if !rep.ok() {
            return Err(Error::Verify(format!("{} failed post-write verification: {}", outcome.archive.display(), rep.summary())));
        }
    }
    if let Some(k) = &req.keep {
        outcome.rotated = rotate(&req.out_dir, &inv.root, k, &outcome.archive, false)?;
    }
    Ok(Some(outcome))
}

/// Parse `--keep 10`, `--keep 30d`, `--keep 10,30d`.
pub fn parse_keep(s: &str) -> Result<(Option<usize>, Option<std::time::Duration>)> {
    let mut n = None;
    let mut d = None;
    for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if let Ok(v) = part.parse::<usize>() {
            n = Some(v.max(1));
        } else {
            d = Some(fmt::parse_duration(part)?);
        }
    }
    if n.is_none() && d.is_none() {
        return Err(Error::Usage(format!("invalid --keep {s:?}: use N, DUR or N,DUR (e.g. 14,30d)")));
    }
    Ok((n, d))
}

/// Delete old full/partial archives of this root beyond the keep policy.
pub fn rotate(dir: &Path, root: &ClaudeRoot, keep: &str, current: &Path, dry_run: bool) -> Result<Vec<PathBuf>> {
    let (n, d) = parse_keep(keep)?;
    let root_s = root.dir.display().to_string();
    let now = SystemTime::now();
    let mut removed = Vec::new();
    let candidates: Vec<(PathBuf, Manifest)> = list_archives(dir)
        .into_iter()
        .filter(|(p, m)| {
            (m.kind == "full" || m.kind == "partial")
                && m.source.root == root_s
                && p.file_name().is_some_and(|f| f.to_string_lossy().starts_with("ccb-claude-"))
        })
        .collect();
    for (i, (p, m)) in candidates.iter().enumerate() {
        if p == current {
            continue;
        }
        let keep_by_n = n.is_some_and(|n| i < n);
        let keep_by_d = d.is_some_and(|d| fmt::parse_rfc3339(&m.created_at).is_some_and(|t| now.duration_since(t).unwrap_or_default() <= d));
        if !(keep_by_n || keep_by_d) {
            if !dry_run {
                std::fs::remove_file(p).map_err(|e| Error::io("remove", p, e))?;
                let _ = std::fs::remove_file(format!("{}.sha256", p.display()));
            }
            removed.push(p.clone());
        }
    }
    Ok(removed)
}

pub fn tier_label(t: Tier) -> &'static str {
    match t {
        Tier::Context => "context",
        Tier::Config => "config",
        Tier::AppState => "app-state",
    }
}
