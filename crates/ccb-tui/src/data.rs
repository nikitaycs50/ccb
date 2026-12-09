//! Background work: loaders and jobs. The UI thread never blocks on I/O.

use ccb_claude::index::SessionMeta;
use ccb_claude::scan::Inventory;
use ccb_claude::{manifest::Opened, ClaudeRoot};
use ccb_core::events::{Cancel, Event, Reporter};
use ccb_grok::workspaces::Workspace;
use ccb_grok::GrokInstall;
use crossbeam_channel::Sender;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime};

pub struct GrokData {
    pub inst: GrokInstall,
    pub workspaces: Vec<Workspace>,
    pub global_size: u64,
    pub global_mtime: Option<SystemTime>,
    pub running: bool,
    pub version: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ArchiveRow {
    pub path: PathBuf,
    pub name: String,
    pub source: String,
    pub kind: String,
    pub created: Option<SystemTime>,
    pub host: String,
    pub summary: String,
    pub size: u64,
    pub claude: bool,
}

pub enum ArchiveData {
    Claude(Box<Opened>),
    Grok(Box<ccb_grok::archive::Manifest>),
}

pub enum Msg {
    Scanned(Result<Box<Inventory>, String>),
    Index { done: usize, total: usize, batch: Vec<(String, SessionMeta)> },
    Grok(Result<Box<GrokData>, String>),
    Archives(Vec<ArchiveRow>),
    ArchiveOpened(u64, PathBuf, Result<ArchiveData, String>),
    Transcript(u64, Result<Vec<ccb_claude::transcript::Msg>, String>),
    Plan(u64, Result<Box<ccb_claude::restore::RestorePlan>, String>),
    GrokPlan(u64, Result<Box<ccb_grok::restore::GrokRestorePlan>, String>),
    Job(usize, JobEv),
}

pub enum JobEv {
    Stage(String, u64),
    Progress(u64, String),
    Warn(String),
    Done(Result<JobDone, String>),
}

#[derive(Clone, Debug, Default)]
pub struct JobDone {
    pub summary: String,
    pub undo: Option<Undo>,
    pub rescan: bool,
    pub archives: bool,
}

#[derive(Clone, Debug)]
pub enum Undo {
    /// Restore (merge) everything from this archive into `root`.
    Claude { archive: PathBuf, root: PathBuf },
    /// Restore this Grok zip (overwrite).
    Grok { zip: PathBuf, user_dir: PathBuf },
}

pub fn spawn_scan(tx: Sender<Msg>, root: ClaudeRoot) {
    std::thread::spawn(move || {
        let r = ccb_claude::scan::scan(&root).map(Box::new).map_err(|e| e.to_string());
        let jobs: Vec<(String, PathBuf)> = match &r {
            Ok(inv) => {
                inv.projects.iter().flat_map(|p| p.sessions.iter().filter_map(|s| s.transcript.as_ref().map(|t| (s.id.clone(), t.abs.clone())))).collect()
            }
            Err(_) => vec![],
        };
        let _ = tx.send(Msg::Scanned(r));
        index(tx, jobs);
    });
}

/// Parallel index, newest first, streamed in batches.
fn index(tx: Sender<Msg>, jobs: Vec<(String, PathBuf)>) {
    use rayon_like::par_chunks;
    let total = jobs.len();
    let done = AtomicU64::new(0);
    par_chunks(jobs, 64, |chunk| {
        let batch: Vec<(String, SessionMeta)> = chunk.into_iter().filter_map(|(sid, p)| ccb_claude::index::index_file(&p).ok().map(|m| (sid, m))).collect();
        let n = done.fetch_add(batch.len() as u64, Ordering::Relaxed) as usize + batch.len();
        let _ = tx.send(Msg::Index { done: n, total, batch });
    });
    let _ = tx.send(Msg::Index { done: total, total, batch: vec![] });
}

/// Tiny scoped-thread chunk runner (no rayon dependency in the TUI).
mod rayon_like {
    pub fn par_chunks<T: Send>(items: Vec<T>, chunk: usize, f: impl Fn(Vec<T>) + Sync) {
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(8);
        let queue = std::sync::Mutex::new(items.into_iter());
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| loop {
                    let c: Vec<T> = queue.lock().unwrap().by_ref().take(chunk).collect();
                    if c.is_empty() {
                        break;
                    }
                    f(c);
                });
            }
        });
    }
}

pub fn spawn_grok(tx: Sender<Msg>, user_dir: Option<PathBuf>) {
    std::thread::spawn(move || {
        let r = match GrokInstall::detect(user_dir.as_deref()) {
            None => Err("Grok / Cursor data not found".to_string()),
            Some(inst) => {
                let ws = ccb_grok::workspaces::scan(&inst.user_dir).unwrap_or_default();
                let md = std::fs::metadata(inst.global_db()).ok();
                Ok(Box::new(GrokData {
                    global_size: md.as_ref().map(|m| m.len()).unwrap_or(0),
                    global_mtime: md.and_then(|m| m.modified().ok()),
                    running: inst.is_running(),
                    version: inst.version(),
                    workspaces: ws,
                    inst,
                }))
            }
        };
        let _ = tx.send(Msg::Grok(r));
    });
}

pub fn spawn_archives(tx: Sender<Msg>, dirs: Vec<PathBuf>, extra: Option<PathBuf>) {
    std::thread::spawn(move || {
        let mut rows = Vec::new();
        let mut files: Vec<PathBuf> = Vec::new();
        for d in dirs {
            if let Ok(rd) = std::fs::read_dir(&d) {
                for e in rd.flatten() {
                    let n = e.file_name().to_string_lossy().to_string();
                    if !n.starts_with('.') && (n.ends_with(".tar.zst") || n.ends_with(".zip")) {
                        files.push(e.path());
                    }
                }
            }
        }
        if let Some(x) = extra {
            if x.is_file() && !files.contains(&x) {
                files.push(x);
            }
        }
        for p in files {
            if let Some(r) = archive_row(&p) {
                rows.push(r);
            }
        }
        rows.sort_by_key(|a| std::cmp::Reverse(a.created));
        let _ = tx.send(Msg::Archives(rows));
    });
}

pub fn archive_row(p: &Path) -> Option<ArchiveRow> {
    let size = std::fs::metadata(p).ok()?.len();
    let name = p.file_name()?.to_string_lossy().to_string();
    match ccb_core::archive::sniff(p).ok()? {
        ccb_core::archive::ArchiveKind::TarZst => {
            let o = Opened::open(p).ok()?;
            let m = o.manifest;
            Some(ArchiveRow {
                path: p.to_path_buf(),
                name,
                source: "claude".into(),
                kind: m.kind.clone(),
                created: ccb_core::fmt::parse_rfc3339(&m.created_at),
                host: m.host.hostname.clone(),
                summary: format!("{} proj · {} sess", m.totals.projects, m.totals.sessions),
                size,
                claude: true,
            })
        }
        ccb_core::archive::ArchiveKind::Zip => {
            let m = ccb_grok::archive::read_manifest(p).ok()?;
            let kind = m.kind.clone().unwrap_or_else(|| {
                if name.starts_with("pre-restore") {
                    "pre-restore".into()
                } else if name.starts_with("ccb-clean") {
                    "clean".into()
                } else {
                    "1.x zip".into()
                }
            });
            Some(ArchiveRow {
                path: p.to_path_buf(),
                name,
                source: m.app_name.clone().unwrap_or_else(|| "Cursor".into()).to_lowercase(),
                kind,
                created: ccb_core::fmt::parse_rfc3339(&m.created_at),
                host: m.hostname.clone(),
                summary: format!("{} ws{}", m.workspaces.len(), if m.global.is_some() { " + global" } else { "" }),
                size,
                claude: false,
            })
        }
        _ => None,
    }
}

pub fn spawn_open_archive(tx: Sender<Msg>, gen: u64, p: PathBuf) {
    std::thread::spawn(move || {
        let r = match ccb_core::archive::sniff(&p) {
            Ok(ccb_core::archive::ArchiveKind::TarZst) => Opened::open(&p).map(|o| ArchiveData::Claude(Box::new(o))).map_err(|e| e.to_string()),
            Ok(ccb_core::archive::ArchiveKind::Zip) => ccb_grok::archive::read_manifest(&p).map(|m| ArchiveData::Grok(Box::new(m))).map_err(|e| e.to_string()),
            Ok(_) => Err("not a ccb archive".into()),
            Err(e) => Err(e.to_string()),
        };
        let _ = tx.send(Msg::ArchiveOpened(gen, p, r));
    });
}

/// Transcript from a live file or an archive member.
#[derive(Clone)]
pub enum TranscriptSrcKey {
    File(PathBuf),
    Archive { archive: PathBuf, member: String },
}

pub enum TranscriptSrc {
    File(PathBuf),
    Archive { archive: PathBuf, member: String },
}

pub fn spawn_transcript(tx: Sender<Msg>, gen: u64, key: TranscriptSrcKey) {
    let src = match key {
        TranscriptSrcKey::File(p) => TranscriptSrc::File(p),
        TranscriptSrcKey::Archive { archive, member } => TranscriptSrc::Archive { archive, member },
    };
    std::thread::spawn(move || {
        let r: Result<Vec<ccb_claude::transcript::Msg>, String> = (|| match src {
            TranscriptSrc::File(p) => {
                let f = std::fs::File::open(&p).map_err(|e| e.to_string())?;
                Ok(ccb_claude::transcript::parse(std::io::BufReader::with_capacity(1 << 20, f)))
            }
            TranscriptSrc::Archive { archive, member } => {
                let o = Opened::open(&archive).map_err(|e| e.to_string())?;
                let f = o.manifest.files.iter().find(|f| f.path == member).ok_or("member not found")?;
                let r = o.open_file(f).map_err(|e| e.to_string())?;
                Ok(ccb_claude::transcript::parse(std::io::BufReader::with_capacity(1 << 20, r)))
            }
        })();
        let _ = tx.send(Msg::Transcript(gen, r));
    });
}

// ------------------------------------------------------------------ jobs

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JobState {
    Running,
    Done,
    Failed,
    Cancelled,
}

pub struct Job {
    pub id: usize,
    pub kind: String,
    pub target: String,
    pub state: JobState,
    pub stage: String,
    pub done: u64,
    pub total: u64,
    pub label: String,
    pub started: Instant,
    pub ended: Option<Instant>,
    pub log: Vec<String>,
    pub cancel: Cancel,
    pub result: Option<String>,
    pub mutating: bool,
}

/// Reporter that forwards core events to the UI, throttled.
pub struct JobReporter {
    pub id: usize,
    pub tx: Sender<Msg>,
    pub last: std::sync::Mutex<Instant>,
}

impl Reporter for JobReporter {
    fn event(&self, e: Event) {
        match e {
            Event::Stage { name, total_bytes, .. } => {
                let _ = self.tx.send(Msg::Job(self.id, JobEv::Stage(name, total_bytes)));
            }
            Event::Progress { done_bytes, label, .. } => {
                let mut l = self.last.lock().unwrap();
                if l.elapsed().as_millis() >= 80 {
                    *l = Instant::now();
                    let _ = self.tx.send(Msg::Job(self.id, JobEv::Progress(done_bytes, label)));
                }
            }
            Event::Warn(w) => {
                let _ = self.tx.send(Msg::Job(self.id, JobEv::Warn(w)));
            }
            _ => {}
        }
    }
}

/// Run `f` on a worker thread as job `id`. Confirmation already happened
/// in the TUI, so the job's prompter answers yes (and `force`).
pub fn spawn_job<F>(tx: Sender<Msg>, id: usize, cancel: Cancel, f: F)
where
    F: FnOnce(&ccb_core::events::Io) -> Result<JobDone, ccb_core::Error> + Send + 'static,
{
    std::thread::spawn(move || {
        let rep = JobReporter { id, tx: tx.clone(), last: std::sync::Mutex::new(Instant::now()) };
        let pr = ccb_core::events::AutoPrompter { yes: true, force: true };
        let io = ccb_core::events::Io { reporter: &rep, prompter: &pr, cancel: &cancel };
        let r = f(&io).map_err(|e| e.to_string());
        let _ = tx.send(Msg::Job(id, JobEv::Done(r)));
    });
}
