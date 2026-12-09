//! Discovery: walk the Claude root into an `Inventory` (TRD §6.1).

use crate::index::{index_file, quick_cwd, SessionMeta};
use crate::layout::{classify, encode_path, Class, FileKind};
use crate::live::LiveSet;
use crate::root::ClaudeRoot;
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Serialize)]
pub struct FileEntry {
    pub rel: String,
    #[serde(skip)]
    pub abs: PathBuf,
    pub kind: FileKind,
    pub size: u64,
    #[serde(skip)]
    pub mtime: SystemTime,
    pub mode: u32,
    pub session: Option<String>,
    pub project: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, serde::Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PathSource {
    Cwd,
    AppState,
    #[default]
    Unknown,
    Ambiguous,
}

#[derive(Debug, Clone, Serialize)]
pub struct Session {
    pub id: String,
    pub transcript: Option<FileEntry>,
    pub side: Vec<FileEntry>,
    pub linked: Vec<FileEntry>,
    pub meta: Option<SessionMeta>,
    pub live: bool,
    pub bytes: u64,
    #[serde(skip)]
    pub last_activity: Option<SystemTime>,
    pub subagents: u32,
}

impl Session {
    pub fn files(&self) -> impl Iterator<Item = &FileEntry> {
        self.transcript.iter().chain(self.side.iter()).chain(self.linked.iter())
    }
    pub fn title(&self) -> String {
        self.meta.as_ref().and_then(|m| m.title.clone()).unwrap_or_else(|| "(untitled)".into())
    }
    pub fn short_id(&self) -> &str {
        &self.id[..self.id.len().min(8)]
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Project {
    pub encoded: String,
    #[serde(skip)]
    pub dir: PathBuf,
    pub path: Option<String>,
    pub path_source: PathSource,
    pub path_exists: Option<bool>,
    pub sessions: Vec<Session>,
    pub memory: Vec<FileEntry>,
    pub other: Vec<FileEntry>,
    pub bytes: u64,
    #[serde(skip)]
    pub last_activity: Option<SystemTime>,
}

impl Project {
    pub fn label(&self) -> String {
        self.path.clone().unwrap_or_else(|| self.encoded.clone())
    }
    pub fn name(&self) -> String {
        match &self.path {
            Some(p) => Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| p.clone()),
            None => self.encoded.clone(),
        }
    }
    pub fn files(&self) -> impl Iterator<Item = &FileEntry> {
        self.sessions.iter().flat_map(|s| s.files()).chain(self.memory.iter()).chain(self.other.iter())
    }
    pub fn is_missing(&self) -> bool {
        self.path_exists == Some(false)
    }
    pub fn has_live(&self) -> bool {
        self.sessions.iter().any(|s| s.live)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Skipped {
    pub path: String,
    pub reason: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Inventory {
    pub root: ClaudeRoot,
    pub projects: Vec<Project>,
    /// history.jsonl, plans, paste-cache, orphan linked files
    pub global: Vec<FileEntry>,
    pub config: Vec<FileEntry>,
    pub unknown_top_level: Vec<String>,
    pub skipped: Vec<Skipped>,
    pub denied: u64,
    pub live: LiveSet,
}

impl Inventory {
    pub fn total_bytes(&self) -> u64 {
        self.projects.iter().map(|p| p.bytes).sum::<u64>() + self.global.iter().map(|f| f.size).sum::<u64>()
    }
    pub fn session_count(&self) -> usize {
        self.projects.iter().map(|p| p.sessions.len()).sum()
    }
    pub fn find_session(&self, id: &str) -> Option<(&Project, &Session)> {
        for p in &self.projects {
            for s in &p.sessions {
                if s.id == id {
                    return Some((p, s));
                }
            }
        }
        // prefix match (unique)
        let mut hits = self.projects.iter().flat_map(|p| p.sessions.iter().map(move |s| (p, s))).filter(|(_, s)| s.id.starts_with(id));
        let first = hits.next();
        if hits.next().is_some() {
            return None;
        }
        first
    }
    /// Fill `meta` for every session (parallel).
    pub fn index_all(&mut self) {
        let jobs: Vec<(usize, usize, PathBuf)> = self
            .projects
            .iter()
            .enumerate()
            .flat_map(|(pi, p)| {
                p.sessions.iter().enumerate().filter_map(move |(si, s)| {
                    if s.meta.is_some() {
                        return None;
                    }
                    s.transcript.as_ref().map(|t| (pi, si, t.abs.clone()))
                })
            })
            .collect();
        let metas: Vec<(usize, usize, Option<SessionMeta>)> = jobs.into_par_iter().map(|(pi, si, p)| (pi, si, index_file(&p).ok())).collect();
        for (pi, si, m) in metas {
            self.projects[pi].sessions[si].meta = m;
        }
    }
}

fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, PathBuf, fs::Metadata)>, skipped: &mut Vec<Skipped>) {
    let Ok(rd) = fs::read_dir(dir) else {
        skipped.push(Skipped { path: rel.into(), reason: "permission".into(), detail: "cannot read directory".into() });
        return;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let Ok(md) = fs::symlink_metadata(e.path()) else { continue };
        if md.file_type().is_symlink() {
            skipped.push(Skipped { path: r, reason: "symlink".into(), detail: String::new() });
        } else if md.is_dir() {
            walk(&e.path(), &r, out, skipped);
        } else if md.is_file() {
            out.push((r, e.path(), md));
        }
    }
}

fn entry(rel: String, abs: PathBuf, md: &fs::Metadata, kind: FileKind, project: Option<String>, session: Option<String>) -> FileEntry {
    FileEntry { rel, abs, kind, size: md.len(), mtime: md.modified().unwrap_or(SystemTime::UNIX_EPOCH), mode: ccb_core::fsx::mode_of(md), session, project }
}

const NOISE_TOP: &[&str] = &["sessions", "statsig", "telemetry", "cache", "debug", "shell-snapshots", "ide", "daemon", "downloads", "backups", "jobs", "state"];

/// App-state project keys (`~/.claude.json` → `projects`), for path resolution.
pub fn app_state_projects(root: &ClaudeRoot) -> Vec<String> {
    #[derive(serde::Deserialize)]
    struct A {
        #[serde(default)]
        projects: BTreeMap<String, serde::de::IgnoredAny>,
    }
    root.app_state
        .as_ref()
        .and_then(|p| fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<A>(&b).ok())
        .map(|a| a.projects.into_keys().collect())
        .unwrap_or_default()
}

pub fn scan(root: &ClaudeRoot) -> ccb_core::Result<Inventory> {
    let mut skipped = Vec::new();
    let mut unknown = Vec::new();
    let mut denied = 0u64;
    let mut files: Vec<(String, PathBuf, fs::Metadata)> = Vec::new();

    let rd = match fs::read_dir(&root.dir) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(ccb_core::Error::NotFound(format!(
                "Claude Code data directory {} (is Claude Code installed? set --claude-dir or CLAUDE_CONFIG_DIR)",
                root.dir.display()
            )))
        }
        Err(e) => return Err(ccb_core::Error::io("read", &root.dir, e)),
    };
    let mut project_dirs = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Ok(md) = fs::symlink_metadata(e.path()) else { continue };
        if md.file_type().is_symlink() {
            skipped.push(Skipped { path: name, reason: "symlink".into(), detail: String::new() });
            continue;
        }
        if NOISE_TOP.contains(&name.as_str()) {
            denied += 1;
            continue;
        }
        if name == "projects" && md.is_dir() {
            if let Ok(prd) = fs::read_dir(e.path()) {
                for pe in prd.flatten() {
                    if pe.path().is_dir() && !pe.file_type().map(|t| t.is_symlink()).unwrap_or(true) {
                        project_dirs.push(pe.path());
                    }
                }
            }
            continue;
        }
        if md.is_dir() {
            if name == "plugins" {
                // manifests only; never descend into cache/marketplaces
                if let Ok(prd) = fs::read_dir(e.path()) {
                    for pe in prd.flatten() {
                        let n = pe.file_name().to_string_lossy().to_string();
                        if n == "cache" || n == "marketplaces" || n == "repos" {
                            continue;
                        }
                        let r = format!("plugins/{n}");
                        if let Ok(pmd) = fs::symlink_metadata(pe.path()) {
                            if pmd.is_dir() {
                                walk(&pe.path(), &r, &mut files, &mut skipped);
                            } else if pmd.is_file() {
                                files.push((r, pe.path(), pmd));
                            }
                        }
                    }
                }
                continue;
            }
            if !crate::layout::is_known_top(&name, true) {
                unknown.push(format!("{name}/"));
                continue;
            }
            walk(&e.path(), &name, &mut files, &mut skipped);
        } else if md.is_file() {
            files.push((name, e.path(), md));
        }
    }
    // projects in parallel
    let per_project: Vec<(Vec<(String, PathBuf, fs::Metadata)>, Vec<Skipped>)> = project_dirs
        .par_iter()
        .map(|d| {
            let mut out = Vec::new();
            let mut sk = Vec::new();
            let enc = d.file_name().unwrap().to_string_lossy().to_string();
            walk(d, &format!("projects/{enc}"), &mut out, &mut sk);
            (out, sk)
        })
        .collect();

    let mut projects: BTreeMap<String, Project> = BTreeMap::new();
    for d in &project_dirs {
        let enc = d.file_name().unwrap().to_string_lossy().to_string();
        projects.insert(
            enc.clone(),
            Project {
                encoded: enc,
                dir: d.clone(),
                path: None,
                path_source: PathSource::Unknown,
                path_exists: None,
                sessions: vec![],
                memory: vec![],
                other: vec![],
                bytes: 0,
                last_activity: None,
            },
        );
    }
    let mut sessions: BTreeMap<(String, String), Session> = BTreeMap::new();
    let mut linked: Vec<FileEntry> = Vec::new();
    let mut global = Vec::new();
    let mut config = Vec::new();

    for (pf, sk) in per_project {
        skipped.extend(sk);
        files.extend(pf);
    }
    for (rel, abs, md) in files {
        match classify(&rel) {
            Class::Deny { .. } => denied += 1,
            Class::Unknown => {
                let top = rel.split('/').next().unwrap_or("").to_string();
                let t = if rel.contains('/') { format!("{top}/") } else { top };
                if !unknown.contains(&t) {
                    unknown.push(t);
                }
            }
            Class::Config => config.push(entry(rel, abs, &md, FileKind::Config, None, None)),
            Class::Include { kind, project, session } => {
                let fe = entry(rel, abs, &md, kind, project.clone(), session.clone());
                match (project, session) {
                    (Some(p), Some(s)) => {
                        let sess = sessions.entry((p, s.clone())).or_insert_with(|| Session {
                            id: s,
                            transcript: None,
                            side: vec![],
                            linked: vec![],
                            meta: None,
                            live: false,
                            bytes: 0,
                            last_activity: None,
                            subagents: 0,
                        });
                        if kind == FileKind::Transcript {
                            sess.transcript = Some(fe);
                        } else {
                            if kind == FileKind::SubagentTranscript {
                                sess.subagents += 1;
                            }
                            sess.side.push(fe);
                        }
                    }
                    (Some(p), None) => {
                        if let Some(pr) = projects.get_mut(&p) {
                            if kind == FileKind::Memory {
                                pr.memory.push(fe);
                            } else {
                                pr.other.push(fe);
                            }
                        }
                    }
                    (None, Some(_)) => linked.push(fe),
                    (None, None) => global.push(fe),
                }
            }
        }
    }
    // attach linked files by session id
    let mut sid_index: HashMap<String, (String, String)> = HashMap::new();
    for k in sessions.keys() {
        sid_index.insert(k.1.clone(), k.clone());
    }
    for fe in linked {
        let sid = fe.session.clone().unwrap_or_default();
        match sid_index.get(&sid).and_then(|k| sessions.get_mut(k)) {
            Some(s) => s.linked.push(fe),
            None => global.push(fe),
        }
    }
    let live = LiveSet::detect(&root.dir);
    for ((p, _), mut s) in sessions {
        s.live = live.is_live(&s.id);
        s.bytes = s.files().map(|f| f.size).sum();
        s.last_activity = s.files().map(|f| f.mtime).max();
        s.side.sort_by(|a, b| a.rel.cmp(&b.rel));
        s.linked.sort_by(|a, b| a.rel.cmp(&b.rel));
        if let Some(pr) = projects.get_mut(&p) {
            pr.sessions.push(s);
        }
    }
    let app_keys = app_state_projects(root);
    let mut projects: Vec<Project> = projects.into_values().collect();
    projects.par_iter_mut().for_each(|pr| {
        pr.sessions.sort_by_key(|a| std::cmp::Reverse(a.last_activity));
        pr.bytes = pr.files().map(|f| f.size).sum();
        pr.last_activity = pr.files().map(|f| f.mtime).max();
        resolve_path(pr, &app_keys);
    });
    projects.sort_by_key(|a| std::cmp::Reverse(a.last_activity));
    global.sort_by(|a, b| a.rel.cmp(&b.rel));
    config.sort_by(|a, b| a.rel.cmp(&b.rel));
    unknown.sort();
    Ok(Inventory { root: root.clone(), projects, global, config, unknown_top_level: unknown, skipped, denied, live })
}

fn resolve_path(pr: &mut Project, app_keys: &[String]) {
    let mut first_cwd = None;
    for s in pr.sessions.iter().take(8) {
        if let Some(t) = &s.transcript {
            if let Some(c) = quick_cwd(&t.abs) {
                if encode_path(&c) == pr.encoded {
                    pr.path = Some(c);
                    pr.path_source = PathSource::Cwd;
                    break;
                }
                first_cwd.get_or_insert(c);
            }
        }
    }
    if pr.path.is_none() {
        let hits: Vec<&String> = app_keys.iter().filter(|k| encode_path(k) == pr.encoded).collect();
        match hits.len() {
            1 => {
                pr.path = Some(hits[0].clone());
                pr.path_source = PathSource::AppState;
            }
            n if n > 1 => pr.path_source = PathSource::Ambiguous,
            _ => {}
        }
    }
    let _ = first_cwd;
    pr.path_exists = pr.path.as_ref().map(|p| Path::new(p).exists());
}
