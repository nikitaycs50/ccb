//! App state and update logic (Elm-style: events in, state out).

use crate::data::*;
use crate::list::{Lst, RowKey, SortKey};
use crate::theme::Theme;
use crate::viewer::Viewer;
use crate::BrowseOpts;
use ccb_claude::restore::{self, Mode, RestoreRequest};
use ccb_claude::scan::{Inventory, Project, Session};
use ccb_claude::{prune, ClaudeRoot};
use ccb_core::events::Cancel;
use ccb_core::fmt;
use crossbeam_channel::{Receiver, Sender};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Src {
    Claude,
    Grok,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Overview,
    Projects,
    Archives,
    Jobs,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pane {
    A,
    B,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Ok,
    Warn,
    Err,
}

pub struct ArchiveView {
    pub path: PathBuf,
    pub data: ArchiveData,
    pub projects: Lst,
    pub sessions: Lst,
    pub focus: Pane,
    /// sid → badge
    pub badges: HashMap<String, Badge>,
    pub remap: Option<(String, String)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Badge {
    New,
    Same,
    Newer,
    Older,
}

impl Badge {
    pub fn label(self) -> &'static str {
        match self {
            Badge::New => "+ new",
            Badge::Same => "= same",
            Badge::Newer => "» newer",
            Badge::Older => "« newer live",
        }
    }
}

pub struct PlanView {
    pub gen: u64,
    pub archive: PathBuf,
    pub claude: Option<Box<restore::RestorePlan>>,
    pub grok: Option<Box<ccb_grok::restore::GrokRestorePlan>>,
    pub req: RestoreRequest,
    pub grok_req: ccb_grok::restore::GrokRestoreRequest,
    pub loading: bool,
    pub error: Option<String>,
    pub offset: usize,
    pub show_identical: bool,
}

pub enum Page {
    Viewer(Box<Viewer>),
    Archive(Box<ArchiveView>),
    Plan(Box<PlanView>),
}

#[derive(Clone)]
pub enum Pending {
    BackupClaude { projects: Vec<String>, sessions: Vec<String>, label: String },
    DeleteClaude { projects: Vec<String>, sessions: Vec<String>, backup_first: bool },
    Undo(Undo),
    RestoreClaude,
    RestoreGrok,
    GrokBackup { global: bool, hashes: Vec<String> },
    GrokDelete { hashes: Vec<String>, backup_first: bool },
    VerifyArchive(PathBuf),
    DeleteArchive(PathBuf),
    Quit,
}

pub struct Confirm {
    pub title: String,
    pub lines: Vec<(String, Level)>,
    pub danger: bool,
    /// Text the user must type (dangerous variants).
    pub need: Option<String>,
    pub typed: String,
    pub yes: String,
    pub action: Pending,
    pub focus_yes: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Overview,
    Projects,
    Archives,
    Jobs,
    SwitchSource,
    Open,
    Back,
    Backup,
    BackupAll,
    Delete,
    DeleteNoBackup,
    Undo,
    Resume,
    Export,
    Pager,
    Reveal,
    CopyId,
    CopyPath,
    Rescan,
    Verify,
    Restore,
    Filter,
    SortSize,
    SortTime,
    SortName,
    SortCreated,
    SelectAll,
    ClearSel,
    ToggleThinking,
    PruneMissing,
    ThemeDark,
    ThemeLight,
    ThemeContrast,
    ThemeMono,
    Help,
    Quit,
}

pub const ACTIONS: &[(Act, &str, &str)] = &[
    (Act::Overview, "1", "Go to Overview"),
    (Act::Projects, "2", "Go to Projects"),
    (Act::Archives, "3", "Go to Archives"),
    (Act::Jobs, "4", "Go to Jobs"),
    (Act::SwitchSource, "` / ^T", "Switch source (Claude ↔ Grok)"),
    (Act::Open, "⏎", "Open"),
    (Act::Back, "esc", "Back"),
    (Act::Backup, "b", "Back up selection"),
    (Act::BackupAll, "B", "Back up everything"),
    (Act::Delete, "d", "Delete selection (backup first)"),
    (Act::DeleteNoBackup, "D", "Delete selection WITHOUT backup"),
    (Act::Undo, "u", "Undo last delete/restore"),
    (Act::Resume, "o", "Resume session in Claude Code"),
    (Act::Export, "e", "Export session to Markdown"),
    (Act::Pager, "E", "Open session in $PAGER"),
    (Act::Reveal, "f", "Reveal in Finder / file manager"),
    (Act::CopyId, "y", "Copy id"),
    (Act::CopyPath, "Y", "Copy path"),
    (Act::Rescan, "r", "Rescan"),
    (Act::Verify, "v", "Verify archive"),
    (Act::Restore, "R", "Restore (plan first)"),
    (Act::Filter, "/", "Filter (fuzzy; !missing !live !risk)"),
    (Act::SortSize, "s", "Sort by size"),
    (Act::SortTime, "t", "Sort by last activity"),
    (Act::SortName, "p", "Sort by name"),
    (Act::SortCreated, "c", "Sort by created"),
    (Act::SelectAll, "a", "Select all visible"),
    (Act::ClearSel, "A", "Clear selection"),
    (Act::ToggleThinking, "T", "Toggle thinking blocks (viewer)"),
    (Act::PruneMissing, "P", "Prune projects whose folder is gone"),
    (Act::ThemeDark, ":theme dark", "Theme: dark"),
    (Act::ThemeLight, ":theme light", "Theme: light"),
    (Act::ThemeContrast, ":theme high-contrast", "Theme: high contrast"),
    (Act::ThemeMono, ":theme mono", "Theme: mono"),
    (Act::Help, "?", "Help"),
    (Act::Quit, "q", "Quit"),
];

pub enum Overlay {
    None,
    Help { scroll: usize },
    Palette { q: String, cur: usize },
    Menu { items: Vec<Act>, cur: usize },
    Confirm(Box<Confirm>),
    Error(String),
}

#[derive(Default)]
pub struct Rects {
    pub lists: Vec<(Rect, Pane)>,
    pub tabs: Vec<(Rect, Screen)>,
    pub sources: Vec<(Rect, Src)>,
    pub viewer: Option<Rect>,
    pub confirm_yes: Option<Rect>,
    pub confirm_no: Option<Rect>,
}

/// External command to run with the terminal suspended.
pub struct Suspend {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub temp: Option<PathBuf>,
}

pub struct App {
    pub opts: BrowseOpts,
    pub theme: Theme,
    pub tx: Sender<Msg>,
    pub rx: Receiver<Msg>,
    pub src: Src,
    pub screen: Screen,
    pub focus: Pane,
    pub root: ClaudeRoot,
    pub inv: Option<Box<Inventory>>,
    pub scan_err: Option<String>,
    pub scanning: bool,
    pub indexed: (usize, usize),
    pub projects: Lst,
    pub sessions: Lst,
    pub sessions_for: Option<String>,
    pub grok: Option<Box<GrokData>>,
    pub grok_err: Option<String>,
    pub grok_loading: bool,
    pub ws: Lst,
    pub archives: Vec<ArchiveRow>,
    pub arch_list: Lst,
    pub jobs: Vec<Job>,
    pub jobs_list: Lst,
    pub stack: Vec<Page>,
    pub overlay: Overlay,
    pub filtering: bool,
    pub toast: Option<(String, Instant, Level)>,
    pub last_undo: Option<(Undo, String)>,
    pub gen: u64,
    pub rects: Rects,
    pub last_click: Option<(Instant, u16, u16)>,
    pub quit: bool,
    pub suspend: Option<Suspend>,
    pub cleanup_days: u64,
}

pub fn ts(t: Option<SystemTime>) -> i64 {
    t.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Days left before retention deletes this session (None if > 7 or unknown).
pub fn risk_days(last: Option<SystemTime>, cleanup: u64) -> Option<i64> {
    let age = SystemTime::now().duration_since(last?).ok()?.as_secs() as i64 / 86400;
    let left = cleanup as i64 - age;
    (left <= 7).then_some(left.max(0))
}

impl App {
    pub fn new(opts: BrowseOpts, theme: Theme) -> App {
        let (tx, rx) = crossbeam_channel::unbounded();
        let root = ClaudeRoot::resolve(opts.claude_dir.as_deref());
        let cleanup_days = root.cleanup_period_days();
        let mut app = App {
            src: if opts.start_grok { Src::Grok } else { Src::Claude },
            screen: if opts.archive.is_some() { Screen::Archives } else { Screen::Projects },
            focus: Pane::A,
            root,
            inv: None,
            scan_err: None,
            scanning: true,
            indexed: (0, 0),
            projects: Lst::new(SortKey::Time, true),
            sessions: Lst::new(SortKey::Time, true),
            sessions_for: None,
            grok: None,
            grok_err: None,
            grok_loading: true,
            ws: Lst::new(SortKey::Time, true),
            archives: vec![],
            arch_list: Lst::new(SortKey::Time, true),
            jobs: vec![],
            jobs_list: Lst::new(SortKey::Time, true),
            stack: vec![],
            overlay: Overlay::None,
            filtering: false,
            toast: None,
            last_undo: None,
            gen: 0,
            rects: Rects::default(),
            last_click: None,
            quit: false,
            suspend: None,
            cleanup_days,
            tx,
            rx,
            theme,
            opts,
        };
        if app.opts.missing_only {
            app.projects.filter = "!missing".into();
            app.ws.filter = "!missing".into();
        }
        spawn_scan(app.tx.clone(), app.root.clone());
        spawn_grok(app.tx.clone(), app.opts.grok_user_dir.clone());
        app.load_archives();
        if let Some(a) = app.opts.archive.clone() {
            app.open_archive(a);
        }
        app
    }

    pub fn busy(&self) -> bool {
        self.scanning || self.indexed.0 < self.indexed.1 || self.jobs.iter().any(|j| j.state == JobState::Running) || self.toast.is_some()
    }

    pub fn toast(&mut self, msg: impl Into<String>, l: Level) {
        self.toast = Some((msg.into(), Instant::now(), l));
    }

    fn load_archives(&mut self) {
        spawn_archives(self.tx.clone(), vec![self.opts.claude_backups.clone(), self.opts.grok_backups.clone()], self.opts.archive.clone());
    }

    pub fn rescan(&mut self) {
        self.scanning = true;
        spawn_scan(self.tx.clone(), self.root.clone());
        self.grok_loading = true;
        spawn_grok(self.tx.clone(), self.opts.grok_user_dir.clone());
        self.load_archives();
    }

    // ------------------------------------------------------------- data → lists

    pub fn current_project(&self) -> Option<&Project> {
        let inv = self.inv.as_ref()?;
        inv.projects.get(self.projects.current()?)
    }

    pub fn current_session(&self) -> Option<&Session> {
        let p = self.current_project()?;
        p.sessions.get(self.sessions.current()?)
    }

    pub fn refresh_projects(&mut self) {
        let Some(inv) = &self.inv else { return };
        let cd = self.cleanup_days;
        let flags: Vec<Vec<&str>> = inv
            .projects
            .iter()
            .map(|p| {
                let mut f = vec![];
                if p.is_missing() {
                    f.push("missing");
                }
                if p.path.is_none() {
                    f.push("unknown");
                }
                if p.has_live() {
                    f.push("live");
                }
                if p.sessions.iter().any(|s| risk_days(s.last_activity, cd).is_some()) {
                    f.push("risk");
                }
                f
            })
            .collect();
        let rows: Vec<RowKey> = inv
            .projects
            .iter()
            .zip(flags.iter())
            .map(|(p, f)| RowKey {
                id: &p.encoded,
                text: crate::util::home_short(&p.label()),
                size: p.bytes,
                time: ts(p.last_activity),
                created: p
                    .sessions
                    .iter()
                    .filter_map(|s| s.meta.as_ref().and_then(|m| m.first_ts.clone()))
                    .min()
                    .and_then(|s| fmt::parse_rfc3339(&s))
                    .map(|t| ts(Some(t)))
                    .unwrap_or(0),
                flags: f,
            })
            .collect();
        self.projects.rebuild(rows);
        self.refresh_sessions(true);
    }

    pub fn refresh_sessions(&mut self, keep: bool) {
        let enc = self.current_project().map(|p| p.encoded.clone());
        if !keep || enc != self.sessions_for {
            let sort = self.sessions.sort;
            self.sessions = Lst { sort, ..Default::default() };
        }
        self.sessions_for = enc;
        let p = match (self.inv.as_ref(), self.projects.current()) {
            (Some(inv), Some(i)) => inv.projects.get(i),
            _ => None,
        };
        let Some(p) = p else {
            self.sessions.rebuild(vec![]);
            return;
        };
        let cd = self.cleanup_days;
        let flags: Vec<Vec<&str>> = p
            .sessions
            .iter()
            .map(|s| {
                let mut f = vec![];
                if s.live {
                    f.push("live");
                }
                if risk_days(s.last_activity, cd).is_some() {
                    f.push("risk");
                }
                f
            })
            .collect();
        let rows: Vec<RowKey> = p
            .sessions
            .iter()
            .zip(flags.iter())
            .map(|(s, f)| RowKey {
                id: &s.id,
                text: format!("{} {}", s.title(), s.meta.as_ref().and_then(|m| m.git_branch.clone()).unwrap_or_default()),
                size: s.bytes,
                time: ts(s.last_activity),
                created: s.meta.as_ref().and_then(|m| m.first_ts.as_deref()).and_then(fmt::parse_rfc3339).map(|t| ts(Some(t))).unwrap_or(0),
                flags: f,
            })
            .collect();
        self.sessions.rebuild(rows);
    }

    pub fn refresh_ws(&mut self) {
        let Some(g) = &self.grok else { return };
        let flags: Vec<Vec<&str>> = g
            .workspaces
            .iter()
            .map(|w| {
                if w.missing {
                    vec!["missing"]
                } else if w.project_path.is_empty() {
                    vec!["unknown"]
                } else {
                    vec![]
                }
            })
            .collect();
        let rows: Vec<RowKey> = g
            .workspaces
            .iter()
            .zip(flags.iter())
            .map(|(w, f)| RowKey { id: &w.hash, text: crate::util::home_short(&w.label()), size: w.bytes, time: ts(w.last_used), created: 0, flags: f })
            .collect();
        self.ws.rebuild(rows);
    }

    pub fn refresh_archives(&mut self) {
        let want = self.src == Src::Claude;
        let rows: Vec<RowKey> = self
            .archives
            .iter()
            .filter(|a| a.claude == want)
            .map(|a| RowKey {
                id: a.path.to_str().unwrap_or(""),
                text: format!("{} {} {}", a.name, a.kind, a.host),
                size: a.size,
                time: ts(a.created),
                created: ts(a.created),
                flags: &[],
            })
            .collect();
        // map visible ids back to indices in self.archives
        let idx: Vec<usize> = self.archives.iter().enumerate().filter(|(_, a)| a.claude == want).map(|(i, _)| i).collect();
        self.arch_list.rebuild(rows);
        self.arch_list.ids = self.arch_list.ids.iter().map(|&i| idx[i]).collect();
    }

    pub fn refresh_jobs(&mut self) {
        let ids: Vec<String> = self.jobs.iter().map(|j| j.id.to_string()).collect();
        let rows: Vec<RowKey> =
            self.jobs.iter().zip(ids.iter()).map(|(j, id)| RowKey { id, text: j.kind.clone(), size: 0, time: j.id as i64, created: 0, flags: &[] }).collect();
        self.jobs_list.sort = Some((SortKey::Time, true));
        self.jobs_list.rebuild(rows);
    }

    // ------------------------------------------------------------- messages

    pub fn on_msg(&mut self, m: Msg) {
        match m {
            Msg::Scanned(r) => {
                self.scanning = false;
                match r {
                    Ok(inv) => {
                        self.indexed = (0, inv.session_count());
                        // keep already-indexed metas
                        let old: HashMap<String, ccb_claude::index::SessionMeta> = self
                            .inv
                            .as_ref()
                            .map(|i| i.projects.iter().flat_map(|p| p.sessions.iter()).filter_map(|s| s.meta.clone().map(|m| (s.id.clone(), m))).collect())
                            .unwrap_or_default();
                        let mut inv = inv;
                        for p in inv.projects.iter_mut() {
                            for s in p.sessions.iter_mut() {
                                if let Some(m) = old.get(&s.id) {
                                    s.meta = Some(m.clone());
                                }
                            }
                        }
                        self.inv = Some(inv);
                        self.scan_err = None;
                        if let Some(sel) = self.opts.project.take() {
                            if let Some(inv) = &self.inv {
                                if let Ok(ix) = ccb_claude::select::select(&inv.projects, &sel) {
                                    let key = inv.projects[ix[0]].encoded.clone();
                                    self.refresh_projects();
                                    if let Some(pos) = self.projects.keys.iter().position(|k| *k == key) {
                                        self.projects.set_cursor(pos);
                                    }
                                }
                            }
                        }
                        self.refresh_projects();
                    }
                    Err(e) => self.scan_err = Some(e),
                }
            }
            Msg::Index { done, total, batch } => {
                self.indexed = (done, total);
                if let Some(inv) = &mut self.inv {
                    let map: HashMap<String, ccb_claude::index::SessionMeta> = batch.into_iter().collect();
                    if !map.is_empty() {
                        for p in inv.projects.iter_mut() {
                            for s in p.sessions.iter_mut() {
                                if let Some(m) = map.get(&s.id) {
                                    s.meta = Some(m.clone());
                                }
                            }
                        }
                    }
                }
                if done >= total || done % 256 < 64 {
                    self.refresh_projects();
                }
            }
            Msg::Grok(r) => {
                self.grok_loading = false;
                match r {
                    Ok(g) => {
                        self.grok = Some(g);
                        self.grok_err = None;
                        self.refresh_ws();
                    }
                    Err(e) => {
                        self.grok = None;
                        self.grok_err = Some(e);
                    }
                }
            }
            Msg::Archives(rows) => {
                self.archives = rows;
                self.refresh_archives();
            }
            Msg::ArchiveOpened(gen, path, r) => {
                if gen != self.gen {
                    return;
                }
                match r {
                    Ok(data) => {
                        let mut av = ArchiveView {
                            path,
                            data,
                            projects: Lst::new(SortKey::Time, true),
                            sessions: Lst::new(SortKey::Time, true),
                            focus: Pane::A,
                            badges: HashMap::new(),
                            remap: None,
                        };
                        self.compute_badges(&mut av);
                        rebuild_archive_lists(&mut av);
                        // replace a loading placeholder or push
                        self.stack.push(Page::Archive(Box::new(av)));
                    }
                    Err(e) => self.overlay = Overlay::Error(format!("Cannot open archive: {e}")),
                }
            }
            Msg::Transcript(gen, r) => {
                let w = self.rects.viewer.map(|r| r.width).unwrap_or(100);
                let theme = self.theme.clone();
                for p in self.stack.iter_mut().rev() {
                    if let Page::Viewer(v) = p {
                        if v.gen == gen {
                            match r {
                                Ok(m) => {
                                    let first = v.msgs.is_none();
                                    v.msgs = Some(m);
                                    v.relayout(w, &theme);
                                    if first && v.follow {
                                        v.cursor = v.lines.len().saturating_sub(1);
                                        v.clamp();
                                    }
                                }
                                Err(e) => v.error = Some(e),
                            }
                        }
                        break;
                    }
                }
            }
            Msg::Plan(gen, r) => {
                if let Some(Page::Plan(pv)) = self.stack.last_mut() {
                    if pv.gen == gen {
                        pv.loading = false;
                        match r {
                            Ok(p) => {
                                pv.claude = Some(p);
                                pv.error = None;
                            }
                            Err(e) => pv.error = Some(e),
                        }
                    }
                }
            }
            Msg::GrokPlan(gen, r) => {
                if let Some(Page::Plan(pv)) = self.stack.last_mut() {
                    if pv.gen == gen {
                        pv.loading = false;
                        match r {
                            Ok(p) => pv.grok = Some(p),
                            Err(e) => pv.error = Some(e),
                        }
                    }
                }
            }
            Msg::Job(id, ev) => self.on_job(id, ev),
        }
    }

    fn on_job(&mut self, id: usize, ev: JobEv) {
        let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) else { return };
        let mut after: Option<Result<JobDone, (String, bool, String)>> = None;
        match ev {
            JobEv::Stage(s, total) => {
                j.stage = s.clone();
                j.total = total;
                j.done = 0;
                j.log.push(format!("stage: {s}"));
            }
            JobEv::Progress(d, l) => {
                j.done = d;
                j.label = l;
            }
            JobEv::Warn(w) => j.log.push(format!("warning: {w}")),
            JobEv::Done(r) => {
                j.ended = Some(Instant::now());
                match r {
                    Ok(d) => {
                        j.state = JobState::Done;
                        j.result = Some(d.summary.clone());
                        j.log.push(d.summary.clone());
                        after = Some(Ok(d));
                    }
                    Err(e) => {
                        let cancelled = j.cancel.is_cancelled() || e.contains("cancelled");
                        j.state = if cancelled { JobState::Cancelled } else { JobState::Failed };
                        j.log.push(format!("error: {e}"));
                        j.result = Some(e.clone());
                        after = Some(Err((e, cancelled, j.kind.clone())));
                    }
                }
            }
        }
        let kind = j.kind.clone();
        match after {
            Some(Ok(d)) => {
                if let Some(u) = d.undo {
                    self.last_undo = Some((u, kind));
                    self.toast(format!("{} · u undo", d.summary), Level::Ok);
                } else {
                    self.toast(d.summary.clone(), Level::Ok);
                }
                if d.rescan {
                    self.rescan();
                }
                if d.archives {
                    self.load_archives();
                }
            }
            Some(Err((e, cancelled, kind))) => {
                if cancelled {
                    self.toast(format!("{kind} cancelled; changes rolled back"), Level::Warn);
                } else {
                    self.overlay = Overlay::Error(format!("{kind} failed:\n\n{e}"));
                }
                self.rescan();
            }
            None => {}
        }
        self.refresh_jobs();
    }

    fn compute_badges(&self, av: &mut ArchiveView) {
        let ArchiveData::Claude(o) = &av.data else { return };
        let live_dir = self.root.dir.clone();
        for f in &o.manifest.files {
            if f.kind != ccb_claude::layout::FileKind::Transcript {
                continue;
            }
            let (Some(sid), Some(rel)) = (f.session.clone(), f.rel()) else { continue };
            let live = live_dir.join(rel);
            let b = match std::fs::metadata(&live) {
                Err(_) => Badge::New,
                Ok(m) if m.len() == f.size => Badge::Same,
                Ok(m) if m.len() < f.size => Badge::Newer,
                Ok(_) => Badge::Older,
            };
            av.badges.insert(sid, b);
        }
        let home = ccb_core::paths::home().display().to_string();
        if !o.manifest.host.home.is_empty() && o.manifest.host.home != home {
            av.remap = Some((o.manifest.host.home.clone(), home));
        }
    }

    // ------------------------------------------------------------- navigation

    pub fn open_archive(&mut self, p: PathBuf) {
        self.gen += 1;
        spawn_open_archive(self.tx.clone(), self.gen, p);
    }

    fn open_viewer_live(&mut self) {
        let Some(p) = self.current_project() else { return };
        let Some(s) = self.current_session() else { return };
        let (title, sid, path, live) = (s.title(), s.id.clone(), p.path.clone(), s.live);
        let Some(abs) = s.transcript.as_ref().map(|t| t.abs.clone()) else {
            self.toast("This session has no transcript", Level::Warn);
            return;
        };
        self.gen += 1;
        let mut v = Viewer::new(title, sid, path, live, None, self.gen);
        v.follow = live;
        let key = TranscriptSrcKey::File(abs);
        v.source = Some(key.clone());
        spawn_transcript(self.tx.clone(), self.gen, key);
        self.stack.push(Page::Viewer(Box::new(v)));
    }

    fn open_viewer_archive(&mut self) {
        let Some(Page::Archive(av)) = self.stack.last() else { return };
        let ArchiveData::Claude(o) = &av.data else { return };
        let Some(pi) = av.projects.current() else { return };
        let Some(proj) = o.manifest.projects.get(pi) else { return };
        let Some(si) = av.sessions.current() else { return };
        let Some(sess) = proj.sessions.get(si) else { return };
        let member = format!("{}projects/{}/{}.jsonl", ccb_claude::manifest::PREFIX, proj.encoded, sess.id);
        self.gen += 1;
        let v = Viewer::new(
            sess.title.clone().unwrap_or_else(|| "(untitled)".into()),
            sess.id.clone(),
            proj.path.clone(),
            false,
            Some(av.path.file_name().unwrap_or_default().to_string_lossy().to_string()),
            self.gen,
        );
        let key = TranscriptSrcKey::Archive { archive: av.path.clone(), member };
        let mut v = v;
        v.source = Some(key.clone());
        spawn_transcript(self.tx.clone(), self.gen, key);
        self.stack.push(Page::Viewer(Box::new(v)));
    }

    pub fn breadcrumbs(&self) -> Vec<String> {
        let mut v = vec![match self.screen {
            Screen::Overview => "Overview".to_string(),
            Screen::Projects => if self.src == Src::Claude { "Projects" } else { "Workspaces" }.to_string(),
            Screen::Archives => "Archives".to_string(),
            Screen::Jobs => "Jobs".to_string(),
        }];
        if self.screen == Screen::Projects && self.src == Src::Claude && self.stack.is_empty() {
            if let Some(p) = self.current_project() {
                v.push(crate::util::mid(&crate::util::home_short(&p.label()), 50));
            }
        }
        for p in &self.stack {
            v.push(match p {
                Page::Viewer(vw) => crate::util::trunc(&vw.title, 50),
                Page::Archive(a) => a.path.file_name().unwrap_or_default().to_string_lossy().to_string(),
                Page::Plan(_) => "Restore plan".into(),
            });
        }
        v
    }

    fn switch_source(&mut self) {
        self.src = if self.src == Src::Claude { Src::Grok } else { Src::Claude };
        self.stack.clear();
        self.focus = Pane::A;
        self.filtering = false;
        self.refresh_archives();
        let name = if self.src == Src::Claude { "Claude Code" } else { "Grok / Cursor" };
        self.toast(format!("Source: {name}"), Level::Info);
    }

    pub fn focused_list(&mut self) -> Option<&mut Lst> {
        if let Some(top) = self.stack.last_mut() {
            return match top {
                Page::Archive(av) => Some(if av.focus == Pane::A { &mut av.projects } else { &mut av.sessions }),
                _ => None,
            };
        }
        match (self.screen, self.src) {
            (Screen::Projects, Src::Claude) => Some(if self.focus == Pane::A { &mut self.projects } else { &mut self.sessions }),
            (Screen::Projects, Src::Grok) => Some(&mut self.ws),
            (Screen::Archives, _) => Some(&mut self.arch_list),
            (Screen::Jobs, _) => Some(&mut self.jobs_list),
            _ => None,
        }
    }

    fn after_list_change(&mut self) {
        if self.stack.is_empty() && self.screen == Screen::Projects && self.src == Src::Claude && self.focus == Pane::A {
            self.refresh_sessions(false);
        }
        if let Some(Page::Archive(av)) = self.stack.last_mut() {
            if av.focus == Pane::A {
                rebuild_archive_sessions(av);
            }
        }
    }

    fn rebuild_focused(&mut self) {
        if let Some(Page::Archive(av)) = self.stack.last_mut() {
            rebuild_archive_lists(av);
            return;
        }
        match (self.screen, self.src) {
            (Screen::Projects, Src::Claude) => {
                if self.focus == Pane::A {
                    self.refresh_projects()
                } else {
                    self.refresh_sessions(true)
                }
            }
            (Screen::Projects, Src::Grok) => self.refresh_ws(),
            (Screen::Archives, _) => self.refresh_archives(),
            (Screen::Jobs, _) => self.refresh_jobs(),
            _ => {}
        }
    }

    // ------------------------------------------------------------- input

    pub fn on_key(&mut self, k: KeyEvent) {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && k.code == KeyCode::Char('c') {
            self.request_quit();
            return;
        }
        // overlays first
        if !matches!(self.overlay, Overlay::None) {
            self.on_overlay_key(k);
            return;
        }
        // inline filter editing
        if self.filtering {
            self.on_filter_key(k);
            return;
        }
        if let Some(Page::Viewer(v)) = self.stack.last_mut() {
            if v.searching {
                match k.code {
                    KeyCode::Esc => {
                        v.searching = false;
                        v.search.clear();
                        v.matches.clear();
                    }
                    KeyCode::Enter => v.searching = false,
                    KeyCode::Backspace => {
                        v.search.pop();
                        v.goto_first_match();
                    }
                    KeyCode::Char(c) => {
                        v.search.push(c);
                        v.goto_first_match();
                    }
                    _ => {}
                }
                return;
            }
        }
        if ctrl {
            match k.code {
                KeyCode::Char('t') => self.switch_source(),
                KeyCode::Char('p') => self.overlay = Overlay::Palette { q: String::new(), cur: 0 },
                KeyCode::Char('d') => self.page(0.5),
                KeyCode::Char('u') => self.page(-0.5),
                KeyCode::Char('f') => self.page(1.0),
                KeyCode::Char('b') => self.page(-1.0),
                _ => {}
            }
            return;
        }
        // page-specific keys
        if let Some(top) = self.stack.last() {
            let handled = match top {
                Page::Viewer(_) => self.viewer_key(k),
                Page::Archive(_) => self.archive_key(k),
                Page::Plan(_) => self.plan_key(k),
            };
            if handled {
                return;
            }
        }
        match k.code {
            KeyCode::Char('q') => self.request_quit(),
            KeyCode::Char('1') => self.goto(Screen::Overview),
            KeyCode::Char('2') => self.goto(Screen::Projects),
            KeyCode::Char('3') => self.goto(Screen::Archives),
            KeyCode::Char('4') => self.goto(Screen::Jobs),
            KeyCode::Char('`') => self.switch_source(),
            KeyCode::Char('?') => self.overlay = Overlay::Help { scroll: 0 },
            KeyCode::Char(':') => self.overlay = Overlay::Palette { q: String::new(), cur: 0 },
            KeyCode::Char('.') => self.open_menu(),
            KeyCode::Tab | KeyCode::BackTab => self.cycle_focus(k.code == KeyCode::BackTab),
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Char('h') | KeyCode::Left => self.act(Act::Back),
            KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => self.act(Act::Open),
            KeyCode::Down | KeyCode::Char('j') => self.mv(1),
            KeyCode::Up | KeyCode::Char('k') => self.mv(-1),
            KeyCode::PageDown => self.page(1.0),
            KeyCode::PageUp => self.page(-1.0),
            KeyCode::Home | KeyCode::Char('g') => {
                if let Some(l) = self.focused_list() {
                    l.home();
                }
                self.after_list_change();
            }
            KeyCode::End | KeyCode::Char('G') => {
                if let Some(l) = self.focused_list() {
                    l.end();
                }
                self.after_list_change();
            }
            KeyCode::Char(' ') => {
                if let Some(l) = self.focused_list() {
                    l.toggle();
                    l.move_by(1);
                }
                self.after_list_change();
            }
            KeyCode::Char('a') => self.act(Act::SelectAll),
            KeyCode::Char('A') => self.act(Act::ClearSel),
            KeyCode::Char('/') => self.act(Act::Filter),
            KeyCode::Char('s') => self.act(Act::SortSize),
            KeyCode::Char('t') => self.act(Act::SortTime),
            KeyCode::Char('p') => self.act(Act::SortName),
            KeyCode::Char('c') => self.act(Act::SortCreated),
            KeyCode::Char('b') => self.act(Act::Backup),
            KeyCode::Char('B') => self.act(Act::BackupAll),
            KeyCode::Char('d') => self.act(Act::Delete),
            KeyCode::Char('D') => self.act(Act::DeleteNoBackup),
            KeyCode::Char('u') => self.act(Act::Undo),
            KeyCode::Char('o') => self.act(Act::Resume),
            KeyCode::Char('e') => self.act(Act::Export),
            KeyCode::Char('E') => self.act(Act::Pager),
            KeyCode::Char('f') => self.act(Act::Reveal),
            KeyCode::Char('y') => self.act(Act::CopyId),
            KeyCode::Char('Y') => self.act(Act::CopyPath),
            KeyCode::Char('r') => self.act(Act::Rescan),
            KeyCode::Char('v') => self.act(Act::Verify),
            KeyCode::Char('R') => self.act(Act::Restore),
            KeyCode::Char('P') => self.act(Act::PruneMissing),
            KeyCode::Char('x') => self.cancel_job(),
            _ => {}
        }
    }

    fn on_filter_key(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Esc => {
                if let Some(l) = self.focused_list() {
                    l.filter.clear();
                }
                self.filtering = false;
                self.rebuild_focused();
            }
            KeyCode::Enter => self.filtering = false,
            KeyCode::Down => self.mv(1),
            KeyCode::Up => self.mv(-1),
            KeyCode::Backspace => {
                if let Some(l) = self.focused_list() {
                    l.filter.pop();
                }
                self.rebuild_focused();
                self.after_list_change();
            }
            KeyCode::Char(c) => {
                if let Some(l) = self.focused_list() {
                    l.filter.push(c);
                    l.cursor = 0;
                }
                self.rebuild_focused();
                self.after_list_change();
            }
            _ => {}
        }
    }

    fn on_overlay_key(&mut self, k: KeyEvent) {
        let ov = std::mem::replace(&mut self.overlay, Overlay::None);
        self.overlay = match ov {
            Overlay::Help { scroll } => match k.code {
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('?') | KeyCode::Enter => Overlay::None,
                KeyCode::Down | KeyCode::Char('j') => Overlay::Help { scroll: scroll + 1 },
                KeyCode::Up | KeyCode::Char('k') => Overlay::Help { scroll: scroll.saturating_sub(1) },
                KeyCode::PageDown => Overlay::Help { scroll: scroll + 10 },
                KeyCode::PageUp => Overlay::Help { scroll: scroll.saturating_sub(10) },
                _ => Overlay::Help { scroll },
            },
            Overlay::Error(_) => Overlay::None,
            Overlay::Palette { mut q, mut cur } => {
                let items = palette_items(&q);
                match k.code {
                    KeyCode::Esc => Overlay::None,
                    KeyCode::Enter => {
                        if let Some(a) = items.get(cur) {
                            self.overlay = Overlay::None;
                            self.act(*a);
                            return;
                        }
                        Overlay::None
                    }
                    KeyCode::Down => {
                        cur = (cur + 1).min(items.len().saturating_sub(1));
                        Overlay::Palette { q, cur }
                    }
                    KeyCode::Up => {
                        cur = cur.saturating_sub(1);
                        Overlay::Palette { q, cur }
                    }
                    KeyCode::Backspace => {
                        q.pop();
                        Overlay::Palette { q, cur: 0 }
                    }
                    KeyCode::Char(c) => {
                        q.push(c);
                        Overlay::Palette { q, cur: 0 }
                    }
                    _ => Overlay::Palette { q, cur },
                }
            }
            Overlay::Menu { items, mut cur } => match k.code {
                KeyCode::Esc | KeyCode::Char('.') => Overlay::None,
                KeyCode::Down | KeyCode::Char('j') => {
                    cur = (cur + 1).min(items.len().saturating_sub(1));
                    Overlay::Menu { items, cur }
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    cur = cur.saturating_sub(1);
                    Overlay::Menu { items, cur }
                }
                KeyCode::Enter => {
                    let a = items.get(cur).copied();
                    self.overlay = Overlay::None;
                    if let Some(a) = a {
                        self.act(a);
                    }
                    return;
                }
                _ => Overlay::Menu { items, cur },
            },
            Overlay::Confirm(mut c) => {
                if c.need.is_some() {
                    match k.code {
                        KeyCode::Esc => Overlay::None,
                        KeyCode::Enter => {
                            if c.need.as_deref() == Some(c.typed.trim()) {
                                self.overlay = Overlay::None;
                                self.run_pending(c.action.clone());
                                return;
                            }
                            Overlay::Confirm(c)
                        }
                        KeyCode::Backspace => {
                            c.typed.pop();
                            Overlay::Confirm(c)
                        }
                        KeyCode::Char(ch) => {
                            c.typed.push(ch);
                            Overlay::Confirm(c)
                        }
                        _ => Overlay::Confirm(c),
                    }
                } else {
                    match k.code {
                        KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('q') => Overlay::None,
                        KeyCode::Char('y') => {
                            self.overlay = Overlay::None;
                            self.run_pending(c.action.clone());
                            return;
                        }
                        KeyCode::Tab | KeyCode::Left | KeyCode::Right | KeyCode::Char('h') | KeyCode::Char('l') => {
                            c.focus_yes = !c.focus_yes;
                            Overlay::Confirm(c)
                        }
                        KeyCode::Enter => {
                            if c.focus_yes {
                                self.overlay = Overlay::None;
                                self.run_pending(c.action.clone());
                                return;
                            }
                            Overlay::None
                        }
                        _ => Overlay::Confirm(c),
                    }
                }
            }
            Overlay::None => Overlay::None,
        };
    }

    fn viewer_key(&mut self, k: KeyEvent) -> bool {
        let theme = self.theme.clone();
        let Some(Page::Viewer(v)) = self.stack.last_mut() else { return false };
        match k.code {
            KeyCode::Down | KeyCode::Char('j') => v.move_by(1),
            KeyCode::Up | KeyCode::Char('k') => v.move_by(-1),
            KeyCode::PageDown | KeyCode::Char('J') => v.move_by(v.height as isize),
            KeyCode::PageUp | KeyCode::Char('K') => v.move_by(-(v.height as isize)),
            KeyCode::Home | KeyCode::Char('g') => {
                v.cursor = 0;
                v.offset = 0;
            }
            KeyCode::End | KeyCode::Char('G') => {
                v.cursor = v.lines.len().saturating_sub(1);
                v.clamp();
            }
            KeyCode::Char(']') => v.jump_prompt(true),
            KeyCode::Char('[') => v.jump_prompt(false),
            KeyCode::Char(' ') | KeyCode::Enter => {
                v.toggle_expand(&theme);
            }
            KeyCode::Char('T') => {
                v.show_thinking = !v.show_thinking;
                let w = v.laid_width;
                v.relayout(w, &theme);
                let on = v.show_thinking;
                self.toast(if on { "Thinking shown" } else { "Thinking hidden" }, Level::Info);
            }
            KeyCode::Char('O') => v.show_outline = !v.show_outline,
            KeyCode::Char('F') => {
                v.follow = !v.follow;
                let on = v.follow;
                if on {
                    v.cursor = v.lines.len().saturating_sub(1);
                    v.clamp();
                }
                self.toast(if on { "Following new records" } else { "Follow off" }, Level::Info);
            }
            KeyCode::Char('/') => {
                v.searching = true;
                v.search.clear();
            }
            KeyCode::Char('n') => v.next_match(true),
            KeyCode::Char('N') => v.next_match(false),
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Char('h') | KeyCode::Left | KeyCode::Char('q') => {
                self.stack.pop();
            }
            _ => return false,
        }
        true
    }

    fn archive_key(&mut self, k: KeyEvent) -> bool {
        let Some(Page::Archive(av)) = self.stack.last_mut() else { return false };
        match k.code {
            KeyCode::Tab | KeyCode::BackTab => {
                av.focus = if av.focus == Pane::A { Pane::B } else { Pane::A };
                true
            }
            KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => {
                if av.focus == Pane::A {
                    if matches!(av.data, ArchiveData::Claude(_)) {
                        av.focus = Pane::B;
                    }
                } else {
                    self.open_viewer_archive();
                }
                true
            }
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Char('h') | KeyCode::Left => {
                if av.focus == Pane::B {
                    av.focus = Pane::A;
                } else {
                    self.stack.pop();
                }
                true
            }
            KeyCode::Char('r') | KeyCode::Char('R') => {
                self.act(Act::Restore);
                true
            }
            KeyCode::Char('M') => {
                if let Some((o, n)) = av.remap.clone() {
                    let msg = format!("Remap suggestion: {o} → {n} (applied in the restore plan)");
                    self.toast(msg, Level::Info);
                }
                true
            }
            _ => false,
        }
    }

    fn plan_key(&mut self, k: KeyEvent) -> bool {
        let Some(Page::Plan(pv)) = self.stack.last_mut() else { return false };
        match k.code {
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Char('q') => {
                self.stack.pop();
            }
            KeyCode::Down | KeyCode::Char('j') => pv.offset += 1,
            KeyCode::Up | KeyCode::Char('k') => pv.offset = pv.offset.saturating_sub(1),
            KeyCode::PageDown => pv.offset += 20,
            KeyCode::PageUp => pv.offset = pv.offset.saturating_sub(20),
            KeyCode::Char('i') => pv.show_identical = !pv.show_identical,
            KeyCode::Char('m') if pv.claude.is_some() || pv.loading => {
                pv.req.mode = match pv.req.mode {
                    Mode::Merge => Mode::Overwrite,
                    Mode::Overwrite => Mode::Mirror,
                    Mode::Mirror => Mode::Merge,
                };
                self.replan();
            }
            KeyCode::Char('M') => {
                if pv.req.remap.is_empty() {
                    if let Some(c) = &pv.claude {
                        let home = ccb_core::paths::home().display().to_string();
                        if let Some(o) = c.opened().map(|o| o.manifest.host.home.clone()).filter(|h| !h.is_empty() && *h != home) {
                            pv.req.remap = vec![(o, home)];
                            pv.req.rewrite_cwd = true;
                        }
                    }
                } else {
                    pv.req.remap.clear();
                    pv.req.rewrite_cwd = false;
                }
                self.replan();
            }
            KeyCode::Char('c') => {
                pv.req.on_conflict = match pv.req.on_conflict {
                    restore::OnConflict::Skip => restore::OnConflict::KeepBoth,
                    restore::OnConflict::KeepBoth => restore::OnConflict::Overwrite,
                    restore::OnConflict::Overwrite => restore::OnConflict::Skip,
                };
                self.replan();
            }
            KeyCode::Enter | KeyCode::Char('y') => self.confirm_restore(),
            _ => return false,
        }
        true
    }

    fn replan(&mut self) {
        self.gen += 1;
        let gen = self.gen;
        let Some(Page::Plan(pv)) = self.stack.last_mut() else { return };
        pv.gen = gen;
        pv.loading = true;
        pv.claude = None;
        let (tx, archive, req, root) = (self.tx.clone(), pv.archive.clone(), pv.req.clone(), self.root.clone());
        std::thread::spawn(move || {
            let r = restore::plan(&archive, &req, &root).map(Box::new).map_err(|e| e.to_string());
            let _ = tx.send(Msg::Plan(gen, r));
        });
    }

    fn mv(&mut self, d: isize) {
        if let Some(l) = self.focused_list() {
            l.move_by(d);
        }
        self.after_list_change();
    }

    fn page(&mut self, frac: f32) {
        if let Some(Page::Viewer(v)) = self.stack.last_mut() {
            let n = (v.height as f32 * frac) as isize;
            v.move_by(n);
            return;
        }
        if let Some(l) = self.focused_list() {
            let n = (l.height.max(1) as f32 * frac) as isize;
            l.move_by(n);
        }
        self.after_list_change();
    }

    fn cycle_focus(&mut self, back: bool) {
        if self.screen == Screen::Projects && self.src == Src::Claude {
            let order = [Pane::A, Pane::B];
            let i = order.iter().position(|p| *p == self.focus).unwrap_or(0);
            self.focus = order[if back { (i + order.len() - 1) % order.len() } else { (i + 1) % order.len() }];
        }
    }

    fn goto(&mut self, s: Screen) {
        self.screen = s;
        self.stack.clear();
        self.filtering = false;
        if s == Screen::Archives {
            self.refresh_archives();
        }
    }

    fn request_quit(&mut self) {
        let running = self.jobs.iter().filter(|j| j.state == JobState::Running && j.mutating).count();
        if running > 0 {
            self.overlay = Overlay::Confirm(Box::new(Confirm {
                title: "Quit while a job is running?".into(),
                lines: vec![(format!("{running} job(s) are still changing data. Quitting cancels them and rolls back."), Level::Warn)],
                danger: true,
                need: None,
                typed: String::new(),
                yes: "Quit".into(),
                action: Pending::Quit,
                focus_yes: false,
            }));
        } else {
            self.quit = true;
        }
    }

    fn cancel_job(&mut self) {
        if self.screen != Screen::Jobs {
            return;
        }
        if let Some(i) = self.jobs_list.current() {
            if let Some(j) = self.jobs.get(i) {
                if j.state == JobState::Running {
                    j.cancel.cancel();
                    let k = j.kind.clone();
                    self.toast(format!("Cancelling {k}…"), Level::Warn);
                }
            }
        }
    }

    fn open_menu(&mut self) {
        let items: Vec<Act> = match (self.stack.last(), self.screen, self.src) {
            (Some(Page::Viewer(_)), _, _) => vec![Act::Resume, Act::Export, Act::Pager, Act::ToggleThinking, Act::CopyId, Act::Reveal, Act::Back],
            (Some(Page::Archive(_)), _, _) => vec![Act::Restore, Act::Verify, Act::CopyPath, Act::Reveal, Act::Back],
            (Some(Page::Plan(_)), _, _) => vec![Act::Back],
            (None, Screen::Projects, Src::Claude) => {
                vec![Act::Open, Act::Backup, Act::Delete, Act::Resume, Act::Export, Act::Reveal, Act::CopyId, Act::CopyPath, Act::Undo, Act::PruneMissing]
            }
            (None, Screen::Projects, Src::Grok) => vec![Act::Backup, Act::Delete, Act::Reveal, Act::CopyPath, Act::Undo],
            (None, Screen::Archives, _) => vec![Act::Open, Act::Restore, Act::Verify, Act::Reveal, Act::CopyPath, Act::Delete],
            (None, Screen::Overview, _) => vec![Act::BackupAll, Act::PruneMissing, Act::Verify, Act::Rescan],
            _ => vec![Act::Rescan, Act::Help],
        };
        self.overlay = Overlay::Menu { items, cur: 0 };
    }

    pub fn on_mouse(&mut self, m: MouseEvent) {
        if !self.opts.mouse {
            return;
        }
        let (x, y) = (m.column, m.row);
        let inside = |r: &Rect| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if let Overlay::Confirm(c) = &self.overlay {
                    if self.rects.confirm_yes.as_ref().is_some_and(inside) && c.need.is_none() {
                        let a = c.action.clone();
                        self.overlay = Overlay::None;
                        self.run_pending(a);
                    } else if self.rects.confirm_no.as_ref().is_some_and(inside) {
                        self.overlay = Overlay::None;
                    }
                    return;
                }
                if !matches!(self.overlay, Overlay::None) {
                    self.overlay = Overlay::None;
                    return;
                }
                if let Some((_, s)) = self.rects.tabs.iter().find(|(r, _)| inside(r)) {
                    let s = *s;
                    self.goto(s);
                    return;
                }
                if let Some((_, s)) = self.rects.sources.iter().find(|(r, _)| inside(r)) {
                    if *s != self.src {
                        self.switch_source();
                    }
                    return;
                }
                let hit = self.rects.lists.iter().find(|(r, _)| inside(r)).copied();
                if let Some((r, pane)) = hit {
                    let row = (y - r.y) as usize;
                    let double = self.last_click.is_some_and(|(t, lx, ly)| t.elapsed() < Duration::from_millis(400) && lx == x && ly == y);
                    self.last_click = Some((Instant::now(), x, y));
                    if let Some(Page::Archive(av)) = self.stack.last_mut() {
                        av.focus = pane;
                    } else {
                        self.focus = pane;
                    }
                    if let Some(l) = self.focused_list() {
                        let target = l.offset + row;
                        if target < l.len() {
                            l.set_cursor(target);
                        }
                    }
                    self.after_list_change();
                    if double {
                        self.act(Act::Open);
                    }
                }
            }
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let d = if m.kind == MouseEventKind::ScrollDown { 3 } else { -3 };
                if let Some(Page::Viewer(v)) = self.stack.last_mut() {
                    v.move_by(d);
                    return;
                }
                let hit = self.rects.lists.iter().find(|(r, _)| inside(r)).map(|(_, p)| *p);
                if let Some(p) = hit {
                    if let Some(Page::Archive(av)) = self.stack.last_mut() {
                        av.focus = p;
                    } else {
                        self.focus = p;
                    }
                }
                self.mv(d);
            }
            MouseEventKind::Down(MouseButton::Right) => self.open_menu(),
            _ => {}
        }
    }

    // ------------------------------------------------------------- actions

    pub fn act(&mut self, a: Act) {
        match a {
            Act::Overview => self.goto(Screen::Overview),
            Act::Projects => self.goto(Screen::Projects),
            Act::Archives => self.goto(Screen::Archives),
            Act::Jobs => self.goto(Screen::Jobs),
            Act::SwitchSource => self.switch_source(),
            Act::Help => self.overlay = Overlay::Help { scroll: 0 },
            Act::Quit => self.request_quit(),
            Act::Rescan => {
                self.rescan();
                self.toast("Rescanning…", Level::Info);
            }
            Act::Back => {
                if self.stack.pop().is_none() && self.screen == Screen::Projects && self.focus == Pane::B {
                    self.focus = Pane::A;
                }
            }
            Act::Open => self.open(),
            Act::Filter => {
                if self.focused_list().is_some() {
                    self.filtering = true;
                }
            }
            Act::SortSize | Act::SortTime | Act::SortName | Act::SortCreated => {
                let k = match a {
                    Act::SortSize => SortKey::Size,
                    Act::SortTime => SortKey::Time,
                    Act::SortCreated => SortKey::Created,
                    _ => SortKey::Name,
                };
                if let Some(l) = self.focused_list() {
                    l.set_sort(k);
                }
                self.rebuild_focused();
            }
            Act::SelectAll => {
                if let Some(l) = self.focused_list() {
                    l.select_all();
                }
            }
            Act::ClearSel => {
                if let Some(l) = self.focused_list() {
                    l.clear_sel();
                }
            }
            Act::ToggleThinking => {
                let t = self.theme.clone();
                if let Some(Page::Viewer(v)) = self.stack.last_mut() {
                    v.show_thinking = !v.show_thinking;
                    let w = v.laid_width;
                    v.relayout(w, &t);
                }
            }
            Act::ThemeDark | Act::ThemeLight | Act::ThemeContrast | Act::ThemeMono => {
                let name = match a {
                    Act::ThemeDark => "dark",
                    Act::ThemeLight => "light",
                    Act::ThemeContrast => "high-contrast",
                    _ => "mono",
                };
                let ascii = !self.theme.g.rounded;
                self.theme = Theme::named(name, ascii);
                if name == "mono" {
                    self.theme.mono = true;
                }
                let t = self.theme.clone();
                for p in self.stack.iter_mut() {
                    if let Page::Viewer(v) = p {
                        let w = v.laid_width;
                        v.relayout(w, &t);
                    }
                }
            }
            Act::Backup => self.backup_selection(),
            Act::BackupAll => self.confirm_backup(vec![], vec![], "everything".into()),
            Act::Delete => self.delete_selection(true),
            Act::DeleteNoBackup => self.delete_selection(false),
            Act::Undo => self.undo(),
            Act::Resume => self.resume(),
            Act::Export => self.export(false),
            Act::Pager => self.export(true),
            Act::Reveal => self.reveal(),
            Act::CopyId => self.copy(false),
            Act::CopyPath => self.copy(true),
            Act::Verify => self.verify(),
            Act::Restore => self.start_restore(),
            Act::PruneMissing => self.prune_missing(),
        }
    }

    fn open(&mut self) {
        if !self.stack.is_empty() {
            return;
        }
        match (self.screen, self.src) {
            (Screen::Projects, Src::Claude) => {
                if self.focus == Pane::A {
                    if self.current_project().is_some() {
                        self.focus = Pane::B;
                    }
                } else {
                    self.open_viewer_live();
                }
            }
            (Screen::Archives, _) => {
                if let Some(i) = self.arch_list.current() {
                    let p = self.archives[i].path.clone();
                    self.open_archive(p);
                }
            }
            (Screen::Overview, _) => self.goto(Screen::Projects),
            _ => {}
        }
    }

    fn selected_claude(&self) -> (Vec<String>, Vec<String>) {
        if self.focus == Pane::B {
            (vec![], self.sessions.targets())
        } else {
            (self.projects.targets(), vec![])
        }
    }

    fn backup_selection(&mut self) {
        match (self.screen, self.src, self.stack.is_empty()) {
            (Screen::Projects, Src::Claude, true) => {
                let (p, s) = self.selected_claude();
                let label = if !s.is_empty() { format!("{} session(s)", s.len()) } else { format!("{} project(s)", p.len()) };
                self.confirm_backup(p, s, label);
            }
            (Screen::Projects, Src::Grok, true) => {
                let hashes = self.ws.targets();
                if hashes.is_empty() {
                    return;
                }
                let n = hashes.len();
                self.overlay = Overlay::Confirm(Box::new(Confirm {
                    title: format!("Back up {n} workspace(s)?"),
                    lines: vec![(format!("Zip → {}", crate::util::home_short(&self.opts.grok_backups.display().to_string())), Level::Info)],
                    danger: false,
                    need: None,
                    typed: String::new(),
                    yes: "Back up".into(),
                    action: Pending::GrokBackup { global: false, hashes },
                    focus_yes: true,
                }));
            }
            (Screen::Overview, Src::Grok, _) => {
                self.overlay = Overlay::Confirm(Box::new(Confirm {
                    title: "Back up all Grok / Cursor context?".into(),
                    lines: vec![],
                    danger: false,
                    need: None,
                    typed: String::new(),
                    yes: "Back up".into(),
                    action: Pending::GrokBackup { global: true, hashes: vec![] },
                    focus_yes: true,
                }))
            }
            _ => self.confirm_backup(vec![], vec![], "everything".into()),
        }
    }

    fn confirm_backup(&mut self, projects: Vec<String>, sessions: Vec<String>, label: String) {
        if self.src == Src::Grok {
            self.overlay = Overlay::Confirm(Box::new(Confirm {
                title: "Back up all Grok / Cursor context?".into(),
                lines: vec![(format!("Zip → {}", crate::util::home_short(&self.opts.grok_backups.display().to_string())), Level::Info)],
                danger: false,
                need: None,
                typed: String::new(),
                yes: "Back up".into(),
                action: Pending::GrokBackup { global: true, hashes: vec![] },
                focus_yes: true,
            }));
            return;
        }
        let Some(inv) = &self.inv else { return };
        let bytes: u64 = if projects.is_empty() && sessions.is_empty() {
            inv.total_bytes()
        } else {
            inv.projects.iter().filter(|p| projects.contains(&p.encoded)).map(|p| p.bytes).sum::<u64>()
                + inv.projects.iter().flat_map(|p| p.sessions.iter()).filter(|s| sessions.contains(&s.id)).map(|s| s.bytes).sum::<u64>()
        };
        self.overlay = Overlay::Confirm(Box::new(Confirm {
            title: format!("Back up {label}?"),
            lines: vec![
                (format!("{} of Claude Code context", fmt::bytes(bytes)), Level::Info),
                (format!("Archive → {}", crate::util::home_short(&self.opts.claude_backups.display().to_string())), Level::Info),
            ],
            danger: false,
            need: None,
            typed: String::new(),
            yes: "Back up".into(),
            action: Pending::BackupClaude { projects, sessions, label },
            focus_yes: true,
        }));
    }

    fn delete_selection(&mut self, backup_first: bool) {
        if !self.stack.is_empty() {
            return;
        }
        match (self.screen, self.src) {
            (Screen::Projects, Src::Claude) => {
                let (p, s) = self.selected_claude();
                if p.is_empty() && s.is_empty() {
                    return;
                }
                let Some(inv) = &self.inv else { return };
                let plan = prune::plan_selected(inv, &p, &s);
                if plan.candidates.is_empty() {
                    self.toast(if plan.excluded_live > 0 { "Live sessions cannot be deleted" } else { "Nothing to delete" }, Level::Warn);
                    return;
                }
                let n = plan.candidates.len();
                let mut lines: Vec<(String, Level)> = plan
                    .candidates
                    .iter()
                    .take(6)
                    .map(|c| {
                        let what = match (&c.session, &c.title) {
                            (Some(_), Some(t)) => crate::util::trunc(t, 60),
                            (Some(s), None) => s[..s.len().min(8)].to_string(),
                            _ => crate::util::mid(&crate::util::home_short(&c.label), 60),
                        };
                        (format!("• {what}  ({})", fmt::bytes(c.bytes)), Level::Info)
                    })
                    .collect();
                if n > 6 {
                    lines.push((format!("… and {} more", n - 6), Level::Info));
                }
                lines.push((format!("Total {} · {} item(s)", fmt::bytes(plan.bytes), n), Level::Info));
                if plan.excluded_live > 0 {
                    lines.push((format!("{} live item(s) excluded", plan.excluded_live), Level::Warn));
                }
                lines.push(if backup_first {
                    (
                        format!(
                            "Backup first → {}/prune-….tar.zst · u undoes",
                            crate::util::mid(&crate::util::home_short(&self.opts.claude_backups.display().to_string()), 40)
                        ),
                        Level::Ok,
                    )
                } else {
                    ("NO BACKUP — this cannot be undone".into(), Level::Err)
                });
                self.overlay = Overlay::Confirm(Box::new(Confirm {
                    title: format!("Delete {n} {}?", if s.is_empty() { "project(s)" } else { "session(s)" }),
                    lines,
                    danger: true,
                    need: if backup_first { None } else { Some(n.to_string()) },
                    typed: String::new(),
                    yes: "Delete".into(),
                    action: Pending::DeleteClaude { projects: p, sessions: s, backup_first },
                    focus_yes: false,
                }));
            }
            (Screen::Projects, Src::Grok) => {
                let hashes = self.ws.targets();
                let Some(g) = &self.grok else { return };
                let sel: Vec<&ccb_grok::workspaces::Workspace> = g.workspaces.iter().filter(|w| hashes.contains(&w.hash)).collect();
                if sel.is_empty() {
                    return;
                }
                let n = sel.len();
                let total: u64 = sel.iter().map(|w| w.bytes).sum();
                let mut lines: Vec<(String, Level)> = sel
                    .iter()
                    .take(6)
                    .map(|w| (format!("• {}  ({})", crate::util::mid(&crate::util::home_short(&w.label()), 60), fmt::bytes(w.bytes)), Level::Info))
                    .collect();
                if n > 6 {
                    lines.push((format!("… and {} more", n - 6), Level::Info));
                }
                lines.push((format!("Total {}", fmt::bytes(total)), Level::Info));
                if g.running {
                    lines.push((format!("{} is running", g.inst.app_name), Level::Warn));
                }
                lines.push(if backup_first {
                    ("Backup first: one ccb-clean-*.zip per workspace (1.x format)".into(), Level::Ok)
                } else {
                    ("NO BACKUP".into(), Level::Err)
                });
                self.overlay = Overlay::Confirm(Box::new(Confirm {
                    title: format!("Delete {n} workspace(s)?"),
                    lines,
                    danger: true,
                    need: if backup_first { None } else { Some(n.to_string()) },
                    typed: String::new(),
                    yes: "Delete".into(),
                    action: Pending::GrokDelete { hashes, backup_first },
                    focus_yes: false,
                }));
            }
            (Screen::Archives, _) => {
                if let Some(i) = self.arch_list.current() {
                    let a = &self.archives[i];
                    self.overlay = Overlay::Confirm(Box::new(Confirm {
                        title: "Delete this archive file?".into(),
                        lines: vec![
                            (a.name.clone(), Level::Info),
                            (format!("{} · {}", a.kind, fmt::bytes(a.size)), Level::Info),
                            ("This removes the backup itself.".into(), Level::Warn),
                        ],
                        danger: true,
                        need: Some("1".into()),
                        typed: String::new(),
                        yes: "Delete".into(),
                        action: Pending::DeleteArchive(a.path.clone()),
                        focus_yes: false,
                    }));
                }
            }
            _ => {}
        }
    }

    fn prune_missing(&mut self) {
        if self.src == Src::Grok {
            self.ws.filter = "!missing".into();
            self.screen = Screen::Projects;
            self.refresh_ws();
            self.ws.select_all();
            self.delete_selection(true);
            return;
        }
        let Some(inv) = &self.inv else { return };
        let missing: Vec<String> = inv.projects.iter().filter(|p| p.is_missing()).map(|p| p.encoded.clone()).collect();
        if missing.is_empty() {
            self.toast("No projects with missing folders", Level::Ok);
            return;
        }
        self.screen = Screen::Projects;
        self.stack.clear();
        self.focus = Pane::A;
        self.projects.filter = "!missing".into();
        self.refresh_projects();
        self.projects.selected = missing.into_iter().collect();
        self.delete_selection(true);
    }

    fn undo(&mut self) {
        let Some((u, kind)) = self.last_undo.clone() else {
            self.toast("Nothing to undo", Level::Info);
            return;
        };
        let what = match &u {
            Undo::Claude { archive, .. } | Undo::Grok { zip: archive, .. } => archive.file_name().unwrap_or_default().to_string_lossy().to_string(),
        };
        self.overlay = Overlay::Confirm(Box::new(Confirm {
            title: format!("Undo the last {kind}?"),
            lines: vec![(format!("Restores everything from {what}"), Level::Info)],
            danger: false,
            need: None,
            typed: String::new(),
            yes: "Undo".into(),
            action: Pending::Undo(u),
            focus_yes: true,
        }));
    }

    fn start_restore(&mut self) {
        // from the archive list or inside an archive
        let (path, scope_p, scope_s) = match self.stack.last() {
            Some(Page::Archive(av)) => {
                let (p, s) = match &av.data {
                    ArchiveData::Claude(o) => {
                        if av.focus == Pane::B {
                            (vec![], av.sessions.targets())
                        } else if !av.projects.selected.is_empty() {
                            (
                                av.projects
                                    .targets()
                                    .iter()
                                    .filter_map(|k| o.manifest.projects.iter().find(|p| &p.encoded == k).map(|p| p.encoded.clone()))
                                    .collect(),
                                vec![],
                            )
                        } else {
                            (vec![], vec![])
                        }
                    }
                    ArchiveData::Grok(_) => (av.projects.targets(), vec![]),
                };
                (av.path.clone(), p, s)
            }
            None if self.screen == Screen::Archives => match self.arch_list.current() {
                Some(i) => (self.archives[i].path.clone(), vec![], vec![]),
                None => return,
            },
            _ => return,
        };
        let is_zip = matches!(ccb_core::archive::sniff(&path), Ok(ccb_core::archive::ArchiveKind::Zip));
        self.gen += 1;
        let gen = self.gen;
        let home = ccb_core::paths::home().display().to_string();
        let mut req = RestoreRequest {
            projects: scope_p.clone(),
            sessions: scope_s,
            safety_dir: self.opts.claude_backups.clone(),
            level: self.opts.level,
            ..Default::default()
        };
        if let Some(Page::Archive(av)) = self.stack.last() {
            if let Some((o, n)) = &av.remap {
                if *n == home {
                    req.remap = vec![(o.clone(), n.clone())];
                    req.rewrite_cwd = true;
                }
            }
        }
        let grok_req = ccb_grok::restore::GrokRestoreRequest {
            workspace: scope_p.first().cloned().filter(|_| scope_p.len() == 1),
            safety_dir: self.opts.grok_backups.clone(),
            no_auto_close: true,
            ..Default::default()
        };
        let pv = PlanView {
            gen,
            archive: path.clone(),
            claude: None,
            grok: None,
            req: req.clone(),
            grok_req: grok_req.clone(),
            loading: true,
            error: None,
            offset: 0,
            show_identical: false,
        };
        self.stack.push(Page::Plan(Box::new(pv)));
        let tx = self.tx.clone();
        if is_zip {
            let ud = self.grok.as_ref().map(|g| g.inst.user_dir.clone()).or(self.opts.grok_user_dir.clone());
            std::thread::spawn(move || {
                let r = match ccb_grok::GrokInstall::detect(ud.as_deref()) {
                    Some(inst) => ccb_grok::restore::plan(&inst, &path, &grok_req).map(Box::new).map_err(|e| e.to_string()),
                    None => Err("Grok / Cursor data dir not found".into()),
                };
                let _ = tx.send(Msg::GrokPlan(gen, r));
            });
        } else {
            let root = self.root.clone();
            std::thread::spawn(move || {
                let r = restore::plan(&path, &req, &root).map(Box::new).map_err(|e| e.to_string());
                let _ = tx.send(Msg::Plan(gen, r));
            });
        }
    }

    fn confirm_restore(&mut self) {
        let Some(Page::Plan(pv)) = self.stack.last() else { return };
        if let Some(p) = &pv.claude {
            let writes = p.writes();
            if writes == 0 {
                self.toast("Nothing to restore: live data already has everything", Level::Ok);
                return;
            }
            let mut lines = vec![(
                format!("{} file(s) · {} into {}", writes, fmt::bytes(p.write_bytes), crate::util::home_short(&p.target_root.display().to_string())),
                Level::Info,
            )];
            if p.safety_files > 0 {
                lines.push((format!("Safety archive of {} touched file(s) first · u undoes", p.safety_files), Level::Ok));
            }
            for w in &p.warnings {
                lines.push((w.clone(), Level::Warn));
            }
            let dels = p.count(restore::Action::Delete);
            self.overlay = Overlay::Confirm(Box::new(Confirm {
                title: format!("Restore ({:?})?", p.mode).to_lowercase().replacen('r', "R", 1),
                lines,
                danger: dels > 0,
                need: if dels > 0 { Some(dels.to_string()) } else { None },
                typed: String::new(),
                yes: "Restore".into(),
                action: Pending::RestoreClaude,
                focus_yes: dels == 0,
            }));
        } else if let Some(g) = &pv.grok {
            let mut lines =
                vec![(format!("Overwrite {} database(s)", g.targets.len()), Level::Info), ("Safety zip of the replaced files first".into(), Level::Ok)];
            if g.running {
                lines.push(("The app is running; it may overwrite the restore. Quit it first.".into(), Level::Warn));
            }
            self.overlay = Overlay::Confirm(Box::new(Confirm {
                title: "Restore Grok / Cursor databases?".into(),
                lines,
                danger: true,
                need: None,
                typed: String::new(),
                yes: "Restore".into(),
                action: Pending::RestoreGrok,
                focus_yes: false,
            }));
        }
    }

    fn verify(&mut self) {
        let path = match self.stack.last() {
            Some(Page::Archive(av)) => Some(av.path.clone()),
            None if self.screen == Screen::Archives => self.arch_list.current().map(|i| self.archives[i].path.clone()),
            None if self.screen == Screen::Overview => self.archives.iter().find(|a| a.claude == (self.src == Src::Claude)).map(|a| a.path.clone()),
            _ => None,
        };
        if let Some(p) = path {
            self.run_pending(Pending::VerifyArchive(p));
        }
    }

    fn resume(&mut self) {
        let (sid, path, live) = match self.stack.last() {
            Some(Page::Viewer(v)) if v.archive.is_none() => (v.sid.clone(), v.project_path.clone(), v.live),
            None if self.screen == Screen::Projects && self.src == Src::Claude => match (self.current_project(), self.current_session()) {
                (Some(p), Some(s)) => (s.id.clone(), p.path.clone(), s.live),
                _ => return,
            },
            _ => {
                self.toast("Resume works on live sessions (restore archived ones first)", Level::Warn);
                return;
            }
        };
        if live {
            self.toast("This session is live in another Claude Code window", Level::Warn);
            return;
        }
        let Some(dir) = path.filter(|p| std::path::Path::new(p).is_dir()) else {
            self.toast("Project folder is missing: restore with --remap, or recreate it", Level::Err);
            return;
        };
        self.suspend = Some(Suspend { program: "claude".into(), args: vec!["--resume".into(), sid], cwd: Some(PathBuf::from(dir)), temp: None });
    }

    fn export(&mut self, pager: bool) {
        let (key, title, sid, project) = match self.stack.last() {
            Some(Page::Viewer(v)) => (v.source.clone(), v.title.clone(), v.sid.clone(), v.project_path.clone().unwrap_or_default()),
            None if self.screen == Screen::Projects && self.src == Src::Claude => match (self.current_project(), self.current_session()) {
                (Some(p), Some(s)) => (s.transcript.as_ref().map(|t| TranscriptSrcKey::File(t.abs.clone())), s.title(), s.id.clone(), p.label()),
                _ => return,
            },
            _ => return,
        };
        let Some(key) = key else { return };
        let msgs = match &key {
            TranscriptSrcKey::File(p) => std::fs::File::open(p).map(|f| ccb_claude::transcript::parse(std::io::BufReader::new(f))).map_err(|e| e.to_string()),
            TranscriptSrcKey::Archive { archive, member } => (|| {
                let o = ccb_claude::manifest::Opened::open(archive).map_err(|e| e.to_string())?;
                let f = o.manifest.files.iter().find(|f| &f.path == member).ok_or("missing")?;
                let r = o.open_file(f).map_err(|e| e.to_string())?;
                Ok(ccb_claude::transcript::parse(std::io::BufReader::new(r)))
            })(),
        };
        let msgs = match msgs {
            Ok(m) => m,
            Err(e) => {
                self.overlay = Overlay::Error(e);
                return;
            }
        };
        let md = ccb_claude::export::markdown(
            &title,
            &[("Session", sid.clone()), ("Project", project)],
            &msgs,
            &ccb_claude::export::ExportOpts { tools: ccb_claude::export::Tools::Summary, thinking: false },
        );
        if pager {
            let p = std::env::temp_dir().join(format!("ccb-{}.md", &sid[..sid.len().min(8)]));
            if std::fs::write(&p, md).is_ok() {
                let pager = std::env::var("PAGER").unwrap_or_else(|_| "less".into());
                let mut parts = pager.split_whitespace().map(str::to_string);
                let prog = parts.next().unwrap_or_else(|| "less".into());
                let mut args: Vec<String> = parts.collect();
                if prog == "less" && args.is_empty() {
                    args.push("-R".into());
                }
                args.push(p.display().to_string());
                self.suspend = Some(Suspend { program: prog, args, cwd: None, temp: Some(p) });
            }
            return;
        }
        let dir = self.opts.claude_backups.parent().map(|p| p.join("exports")).unwrap_or_else(|| PathBuf::from("exports"));
        let slug: String = title
            .chars()
            .map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|s| !s.is_empty())
            .take(8)
            .collect::<Vec<_>>()
            .join("-");
        let file = dir.join(format!("{}-{}.md", if slug.is_empty() { "session".into() } else { slug }, &sid[..sid.len().min(8)]));
        match ccb_core::fsx::ensure_dir(&dir, false).and_then(|_| ccb_core::fsx::write_atomic(&file, md.as_bytes(), 0o644)) {
            Ok(()) => self.toast(format!("Exported → {}", crate::util::home_short(&file.display().to_string())), Level::Ok),
            Err(e) => self.overlay = Overlay::Error(e.to_string()),
        }
    }

    fn target_path(&self) -> Option<PathBuf> {
        match self.stack.last() {
            Some(Page::Viewer(v)) => match &v.source {
                Some(TranscriptSrcKey::File(p)) => Some(p.clone()),
                Some(TranscriptSrcKey::Archive { archive, .. }) => Some(archive.clone()),
                None => None,
            },
            Some(Page::Archive(av)) => Some(av.path.clone()),
            Some(Page::Plan(pv)) => Some(pv.archive.clone()),
            None => match (self.screen, self.src) {
                (Screen::Projects, Src::Claude) => {
                    if self.focus == Pane::B {
                        self.current_session().and_then(|s| s.transcript.as_ref().map(|t| t.abs.clone()))
                    } else {
                        self.current_project().map(|p| p.path.clone().map(PathBuf::from).filter(|x| x.exists()).unwrap_or_else(|| p.dir.clone()))
                    }
                }
                (Screen::Projects, Src::Grok) => {
                    let g = self.grok.as_ref()?;
                    let i = self.ws.current()?;
                    Some(g.workspaces.get(i)?.dir.clone())
                }
                (Screen::Archives, _) => self.arch_list.current().map(|i| self.archives[i].path.clone()),
                _ => None,
            },
        }
    }

    fn reveal(&mut self) {
        let Some(p) = self.target_path() else { return };
        let r = if cfg!(target_os = "macos") {
            std::process::Command::new("open").arg("-R").arg(&p).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status()
        } else {
            let dir = if p.is_dir() { p.clone() } else { p.parent().map(|x| x.to_path_buf()).unwrap_or(p.clone()) };
            std::process::Command::new("xdg-open").arg(dir).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status()
        };
        if r.map(|s| s.success()).unwrap_or(false) {
            self.toast("Revealed", Level::Info);
        } else {
            self.toast("Could not open a file manager", Level::Warn);
        }
    }

    fn copy(&mut self, path: bool) {
        let text = if path {
            self.target_path().map(|p| p.display().to_string())
        } else {
            match self.stack.last() {
                Some(Page::Viewer(v)) => Some(v.sid.clone()),
                None if self.screen == Screen::Projects && self.src == Src::Claude => {
                    if self.focus == Pane::B {
                        self.current_session().map(|s| s.id.clone())
                    } else {
                        self.current_project().map(|p| p.encoded.clone())
                    }
                }
                None if self.src == Src::Grok && self.screen == Screen::Projects => self.ws.current_key().map(str::to_string),
                _ => self.target_path().map(|p| p.display().to_string()),
            }
        };
        if let Some(t) = text {
            crate::util::osc52(&t);
            self.toast(format!("Copied {}", crate::util::trunc(&t, 60)), Level::Ok);
        }
    }

    // ------------------------------------------------------------- jobs

    fn new_job(&mut self, kind: &str, target: String, mutating: bool) -> (usize, Cancel) {
        let id = self.jobs.len() + 1;
        let cancel = Cancel::default();
        self.jobs.push(Job {
            id,
            kind: kind.into(),
            target,
            state: JobState::Running,
            stage: "starting".into(),
            done: 0,
            total: 0,
            label: String::new(),
            started: Instant::now(),
            ended: None,
            log: vec![],
            cancel: cancel.clone(),
            result: None,
            mutating,
        });
        self.refresh_jobs();
        (id, cancel)
    }

    pub fn run_pending(&mut self, p: Pending) {
        let mutating =
            matches!(p, Pending::DeleteClaude { .. } | Pending::Undo(_) | Pending::RestoreClaude | Pending::RestoreGrok | Pending::GrokDelete { .. });
        if mutating {
            if let Some(j) = self.jobs.iter().find(|j| j.state == JobState::Running && j.mutating) {
                let k = j.kind.clone();
                self.toast(format!("Wait for the running {k} to finish (4 Jobs); changes run one at a time"), Level::Warn);
                return;
            }
        }
        let tx = self.tx.clone();
        match p {
            Pending::Quit => {
                for j in &self.jobs {
                    j.cancel.cancel();
                }
                self.quit = true;
            }
            Pending::BackupClaude { projects, sessions, label } => {
                let Some(inv) = self.inv.as_ref().map(|i| (**i).clone()) else { return };
                let (id, cancel) = self.new_job("backup", label.clone(), false);
                let out = self.opts.claude_backups.clone();
                let level = self.opts.level;
                spawn_job(tx, id, cancel, move |io| {
                    let req = ccb_claude::backup::BackupRequest { out_dir: out, projects, sessions, level, mem: 256 << 20, verify: true, ..Default::default() };
                    let o = ccb_claude::backup::run(&inv, &req, io, &|_| {})?.ok_or_else(|| ccb_core::Error::other("nothing written"))?;
                    Ok(JobDone {
                        summary: format!(
                            "Backed up {} files ({}) → {}",
                            o.files,
                            fmt::bytes(o.bytes_out),
                            o.archive.file_name().unwrap_or_default().to_string_lossy()
                        ),
                        archives: true,
                        ..Default::default()
                    })
                });
                self.toast(format!("Backing up {label}… (4 Jobs)"), Level::Info);
            }
            Pending::DeleteClaude { projects, sessions, backup_first } => {
                let Some(inv) = self.inv.as_ref().map(|i| (**i).clone()) else { return };
                let plan = prune::plan_selected(&inv, &projects, &sessions);
                let n = plan.candidates.len();
                let (id, cancel) = self.new_job("delete", format!("{n} item(s)"), true);
                let req = prune::PruneRequest { backup_first, out_dir: self.opts.claude_backups.clone(), level: self.opts.level, ..Default::default() };
                let root = self.root.dir.clone();
                self.projects.clear_sel();
                self.sessions.clear_sel();
                spawn_job(tx, id, cancel, move |io| {
                    let o = prune::apply(&inv, &plan, &req, io)?;
                    Ok(JobDone {
                        summary: format!("Deleted {} item(s) · {} freed", o.removed, fmt::bytes(o.bytes)),
                        undo: o.backup.map(|b| Undo::Claude { archive: b, root }),
                        rescan: true,
                        archives: true,
                    })
                });
            }
            Pending::Undo(u) => {
                let (id, cancel) = self.new_job("undo", String::new(), true);
                let safety = self.opts.claude_backups.clone();
                let level = self.opts.level;
                self.last_undo = None;
                spawn_job(tx, id, cancel, move |io| match u {
                    Undo::Claude { archive, root } => {
                        let croot = ClaudeRoot::at(&root);
                        let o = ccb_claude::manifest::Opened::open(&archive)?;
                        if o.manifest.kind == "pre-restore" {
                            let r = restore::undo(&archive, io)?;
                            return Ok(JobDone {
                                summary: format!("Undone: {} restored, {} removed", r.restored, r.removed),
                                rescan: true,
                                ..Default::default()
                            });
                        }
                        let req = RestoreRequest { to: Some(root), safety_dir: safety, level, mtime: restore::MtimePolicy::Preserve, ..Default::default() };
                        let plan = restore::plan(&archive, &req, &croot)?;
                        let r = restore::apply(plan, &req, io)?;
                        Ok(JobDone { summary: format!("Undone: {} file(s) restored", r.written), rescan: true, ..Default::default() })
                    }
                    Undo::Grok { zip, user_dir } => {
                        let inst = ccb_grok::GrokInstall::detect(Some(&user_dir)).ok_or_else(|| ccb_core::Error::other("Grok dir not found"))?;
                        let ws: Vec<String> = ccb_grok::archive::read_manifest(&zip)?.workspaces.iter().map(|w| w.hash.clone()).collect();
                        let mut n = 0;
                        for h in ws {
                            // recreate deleted workspaces (dirs) then restore their DBs
                            std::fs::create_dir_all(inst.workspace_root().join(&h)).map_err(|e| ccb_core::Error::io("create", &inst.workspace_root(), e))?;
                            let req = ccb_grok::restore::GrokRestoreRequest {
                                workspace: Some(h),
                                no_auto_close: true,
                                no_safety: true,
                                safety_dir: safety.clone(),
                                ..Default::default()
                            };
                            let plan = ccb_grok::restore::plan(&inst, &zip, &req)?;
                            n += ccb_grok::restore::apply(&inst, &plan, &req, io)?.written;
                        }
                        Ok(JobDone { summary: format!("Undone: {n} workspace(s) restored"), rescan: true, ..Default::default() })
                    }
                });
            }
            Pending::RestoreClaude => {
                let Some(Page::Plan(pv)) = self.stack.last() else { return };
                let Some(plan) = pv.claude.clone() else { return };
                let req = pv.req.clone();
                let name = pv.archive.file_name().unwrap_or_default().to_string_lossy().to_string();
                let root = plan.target_root.clone();
                let (id, cancel) = self.new_job("restore", name, true);
                self.stack.pop();
                spawn_job(tx, id, cancel, move |io| {
                    let o = restore::apply(*plan, &req, io)?;
                    Ok(JobDone {
                        summary: format!("Restored {} file(s) ({})", o.written, fmt::bytes(o.bytes)),
                        undo: o.safety_archive.map(|a| Undo::Claude { archive: a, root }),
                        rescan: true,
                        archives: true,
                    })
                });
            }
            Pending::RestoreGrok => {
                let Some(Page::Plan(pv)) = self.stack.last() else { return };
                let Some(plan) = pv.grok.clone() else { return };
                let req = pv.grok_req.clone();
                let ud = plan.user_dir.clone();
                let (id, cancel) = self.new_job("restore", pv.archive.file_name().unwrap_or_default().to_string_lossy().to_string(), true);
                self.stack.pop();
                spawn_job(tx, id, cancel, move |io| {
                    let inst = ccb_grok::GrokInstall::detect(Some(&ud)).ok_or_else(|| ccb_core::Error::other("Grok dir not found"))?;
                    let o = ccb_grok::restore::apply(&inst, &plan, &req, io)?;
                    Ok(JobDone {
                        summary: format!("Restored {} database(s)", o.written),
                        undo: o.safety.map(|z| Undo::Grok { zip: z, user_dir: ud }),
                        rescan: true,
                        archives: true,
                    })
                });
            }
            Pending::GrokBackup { global, hashes } => {
                let Some(g) = &self.grok else { return };
                let inst = g.inst.clone();
                let out = self.opts.grok_backups.clone();
                let (id, cancel) = self.new_job("backup", if global { "all".into() } else { format!("{} workspace(s)", hashes.len()) }, false);
                spawn_job(tx, id, cancel, move |io| {
                    let dest = ccb_grok::backup::archive_name(&out, &format!("ccb-{}-{}", fmt::hostname(), fmt::stamp()));
                    let o = if global {
                        let plan = ccb_grok::backup::plan(&inst, &ccb_grok::backup::GrokBackupRequest { out_dir: out.clone(), ..Default::default() })?;
                        ccb_grok::backup::run(&inst, &plan, "full", io)?
                    } else {
                        let all = ccb_grok::workspaces::scan(&inst.user_dir).unwrap_or_default();
                        let items = all.iter().filter(|w| hashes.contains(&w.hash)).map(ccb_grok::backup::item_for_workspace).collect();
                        ccb_grok::backup::backup_items(&inst, items, &dest, "partial", io)?
                    };
                    Ok(JobDone {
                        summary: format!("Backed up {} database(s) → {}", o.items, o.archive.path.file_name().unwrap_or_default().to_string_lossy()),
                        archives: true,
                        ..Default::default()
                    })
                });
            }
            Pending::GrokDelete { hashes, backup_first } => {
                let Some(g) = &self.grok else { return };
                let inst = g.inst.clone();
                let ws: Vec<_> = g.workspaces.iter().filter(|w| hashes.contains(&w.hash)).cloned().collect();
                let out = self.opts.grok_backups.clone();
                let ud = inst.user_dir.clone();
                let (id, cancel) = self.new_job("delete", format!("{} workspace(s)", ws.len()), true);
                self.ws.clear_sel();
                spawn_job(tx, id, cancel, move |io| {
                    let o = ccb_grok::clean::remove(&inst, &ws, backup_first, false, &out, io)?;
                    Ok(JobDone {
                        summary: format!("Deleted {} workspace(s) · {} freed", o.removed, fmt::bytes(o.bytes)),
                        undo: o.backups.first().cloned().map(|z| Undo::Grok { zip: z, user_dir: ud }),
                        rescan: true,
                        archives: true,
                    })
                });
            }
            Pending::VerifyArchive(p) => {
                let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                let (id, cancel) = self.new_job("verify", name.clone(), false);
                spawn_job(tx, id, cancel, move |io| match ccb_core::archive::sniff(&p)? {
                    ccb_core::archive::ArchiveKind::Zip => {
                        let v = ccb_grok::verify::verify(&p, true)?;
                        if v.ok() {
                            Ok(JobDone { summary: format!("{name}: OK"), ..Default::default() })
                        } else {
                            Err(ccb_core::Error::Verify(v.summary()))
                        }
                    }
                    _ => {
                        let r = ccb_claude::verify::verify(&p, false, io)?;
                        if r.ok() {
                            Ok(JobDone { summary: format!("{name}: OK · {} files", r.files), ..Default::default() })
                        } else {
                            Err(ccb_core::Error::Verify(r.summary()))
                        }
                    }
                });
            }
            Pending::DeleteArchive(p) => {
                let r = std::fs::remove_file(&p);
                let _ = std::fs::remove_file(format!("{}.sha256", p.display()));
                match r {
                    Ok(()) => self.toast("Archive deleted", Level::Ok),
                    Err(e) => self.overlay = Overlay::Error(e.to_string()),
                }
                self.load_archives();
            }
        }
    }
}

pub fn palette_items(q: &str) -> Vec<Act> {
    let q = q.trim().to_lowercase();
    let q = q.strip_prefix("theme ").map(|t| format!("theme {t}")).unwrap_or(q);
    if q.is_empty() {
        return ACTIONS.iter().map(|a| a.0).collect();
    }
    let mut m = Matcher::new(nucleo_matcher::Config::DEFAULT);
    let pat = Pattern::parse(&q, CaseMatching::Ignore, Normalization::Smart);
    let mut buf = Vec::new();
    let mut v: Vec<(u32, Act)> = ACTIONS
        .iter()
        .filter_map(|(a, key, label)| {
            let hay = format!("{label} {key}");
            pat.score(Utf32Str::new(&hay, &mut buf), &mut m).map(|s| (s, *a))
        })
        .collect();
    v.sort_by_key(|a| std::cmp::Reverse(a.0));
    v.into_iter().map(|x| x.1).collect()
}

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Matcher, Utf32Str};

pub fn rebuild_archive_lists(av: &mut ArchiveView) {
    match &av.data {
        ArchiveData::Claude(o) => {
            let rows: Vec<RowKey> = o
                .manifest
                .projects
                .iter()
                .map(|p| RowKey {
                    id: &p.encoded,
                    text: crate::util::home_short(p.path.as_deref().unwrap_or(&p.encoded)),
                    size: p.bytes,
                    time: p.last_activity.as_deref().and_then(fmt::parse_rfc3339).map(|t| ts(Some(t))).unwrap_or(0),
                    created: 0,
                    flags: &[],
                })
                .collect();
            av.projects.rebuild(rows);
        }
        ArchiveData::Grok(m) => {
            let rows: Vec<RowKey> = m
                .workspaces
                .iter()
                .map(|w| RowKey {
                    id: &w.hash,
                    text: if w.project_path.is_empty() { w.hash.clone() } else { crate::util::home_short(&w.project_path) },
                    size: w.size_bytes.max(0) as u64,
                    time: 0,
                    created: 0,
                    flags: &[],
                })
                .collect();
            av.projects.rebuild(rows);
        }
    }
    rebuild_archive_sessions(av);
}

pub fn rebuild_archive_sessions(av: &mut ArchiveView) {
    let ArchiveData::Claude(o) = &av.data else { return };
    let Some(pi) = av.projects.current() else {
        av.sessions.rebuild(vec![]);
        return;
    };
    let Some(p) = o.manifest.projects.get(pi) else { return };
    let flags: Vec<Vec<&str>> = p
        .sessions
        .iter()
        .map(|s| match av.badges.get(&s.id) {
            Some(Badge::New) => vec!["new"],
            Some(Badge::Newer) => vec!["newer"],
            Some(Badge::Same) => vec!["same"],
            Some(Badge::Older) => vec!["older"],
            _ => vec![],
        })
        .collect();
    let rows: Vec<RowKey> = p
        .sessions
        .iter()
        .zip(flags.iter())
        .map(|(s, f)| RowKey {
            id: &s.id,
            text: s.title.clone().unwrap_or_else(|| "(untitled)".into()),
            size: s.bytes,
            time: s.last_ts.as_deref().and_then(fmt::parse_rfc3339).map(|t| ts(Some(t))).unwrap_or(0),
            created: s.first_ts.as_deref().and_then(fmt::parse_rfc3339).map(|t| ts(Some(t))).unwrap_or(0),
            flags: f,
        })
        .collect();
    av.sessions.rebuild(rows);
}
