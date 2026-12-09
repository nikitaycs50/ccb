//! Headless TUI tests: render every screen at several sizes and drive keys.

use crate::app::{App, Overlay, Page, Screen, Src};
use crate::theme::Theme;
use crate::BrowseOpts;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

fn fixture(root: &Path, real_dir: &Path) {
    let proj = real_dir.display().to_string();
    let enc: String = proj.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    for (enc, cwd, n) in [(enc.as_str(), proj.as_str(), 3), ("-gone-away-proj", "/gone/away/proj", 2)] {
        let d = root.join("projects").join(enc);
        fs::create_dir_all(d.join("memory")).unwrap();
        fs::write(d.join("memory/MEMORY.md"), "- note\n").unwrap();
        for i in 0..n {
            let sid = format!("0000000{i}-aaaa-4bbb-8ccc-{:012}", enc.len() * 10 + i);
            let mut s = String::new();
            s.push_str(&format!(r#"{{"type":"user","uuid":"u{i}","sessionId":"{sid}","cwd":"{cwd}","timestamp":"2026-12-01T10:00:00Z","message":{{"role":"user","content":"fix the flaky login test number {i}"}}}}"#));
            s.push('\n');
            s.push_str(&format!(r#"{{"type":"assistant","uuid":"a{i}","sessionId":"{sid}","cwd":"{cwd}","timestamp":"2026-12-01T10:00:05Z","message":{{"role":"assistant","model":"claude-opus-5-5","content":[{{"type":"thinking","thinking":"hmm"}},{{"type":"text","text":"Sure. **Plan**:\n- read `tests/login.ts`\n- run it\n```diff\n-old\n+new\n```"}},{{"type":"tool_use","id":"t","name":"Bash","input":{{"command":"npm test"}}}}]}}}}"#));
            s.push('\n');
            s.push_str(&format!(r#"{{"type":"user","uuid":"r{i}","sessionId":"{sid}","cwd":"{cwd}","timestamp":"2026-12-01T10:00:09Z","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"t","content":"ok 1\nok 2\nFAIL 3"}}]}}}}"#));
            s.push('\n');
            fs::write(d.join(format!("{sid}.jsonl")), s).unwrap();
        }
    }
    fs::write(root.join("settings.json"), r#"{"cleanupPeriodDays": 30}"#).unwrap();
}

fn key(app: &mut App, c: KeyCode) {
    app.on_key(KeyEvent::new(c, KeyModifiers::NONE));
}

fn settle(app: &mut App) {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) {
        while let Ok(m) = app.rx.try_recv() {
            app.on_msg(m);
        }
        let jobs_running = app.jobs.iter().any(|j| j.state == crate::data::JobState::Running);
        if !app.scanning && app.indexed.0 >= app.indexed.1 && !app.grok_loading && !jobs_running {
            // allow trailing messages (transcripts, plans) to arrive
            std::thread::sleep(Duration::from_millis(50));
            while let Ok(m) = app.rx.try_recv() {
                app.on_msg(m);
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("app did not settle");
}

fn draw(app: &mut App, w: u16, h: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| crate::render::draw(f, app)).unwrap();
    let buf = term.backend().buffer().clone();
    let mut s = String::new();
    for y in 0..h {
        for x in 0..w {
            s.push_str(buf[(x, y)].symbol());
        }
        s.push('\n');
    }
    s
}

static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn new_app(tmp: &Path) -> App {
    std::env::set_var("CCB_STATE_DIR", tmp.join("state"));
    let root = tmp.join("claude");
    let real = tmp.join("real-project");
    fs::create_dir_all(&real).unwrap();
    fixture(&root, &real);
    let opts = BrowseOpts {
        start_grok: false,
        claude_dir: Some(root),
        grok_user_dir: Some(tmp.join("no-grok")),
        archive: None,
        missing_only: false,
        project: None,
        theme: "dark".into(),
        mouse: true,
        claude_backups: tmp.join("out/claude"),
        grok_backups: tmp.join("out/grok"),
        level: 3,
    };
    let mut app = App::new(opts, Theme::named("dark", false));
    settle(&mut app);
    app
}

#[test]
fn renders_all_screens_at_all_sizes() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let mut app = new_app(tmp.path());
    assert_eq!(app.inv.as_ref().unwrap().projects.len(), 2);
    let sizes = [(39, 11), (40, 12), (60, 20), (80, 24), (120, 32), (200, 50)];
    for src in [Src::Claude, Src::Grok] {
        app.src = src;
        for sc in [Screen::Overview, Screen::Projects, Screen::Archives, Screen::Jobs] {
            app.screen = sc;
            for (w, h) in sizes {
                let out = draw(&mut app, w, h);
                if w < 40 {
                    assert!(out.contains("Terminal too small"));
                }
            }
        }
    }
    app.src = Src::Claude;
    app.screen = Screen::Projects;
    let out = draw(&mut app, 200, 40);
    assert!(out.contains("Projects (2)"), "{out}");
    assert!(out.contains("missing"), "{out}");
    assert!(out.contains("Details"), "{out}");
    // overlays
    for ov in [Overlay::Help { scroll: 0 }, Overlay::Palette { q: "back".into(), cur: 0 }, Overlay::Error("boom".into())] {
        app.overlay = ov;
        for (w, h) in sizes {
            draw(&mut app, w, h);
        }
    }
    app.overlay = Overlay::None;
}

#[test]
fn keyboard_flow_viewer_filter_backup_delete_undo() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let mut app = new_app(tmp.path());
    draw(&mut app, 160, 40);

    // filter to the missing project, then clear
    key(&mut app, KeyCode::Char('/'));
    for c in "!missing".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.projects.len(), 1);
    key(&mut app, KeyCode::Char('/'));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.projects.len(), 2);

    // open the existing project's sessions, then a transcript
    let real = app.projects.keys.iter().position(|k| k.contains("real-project")).unwrap();
    app.projects.set_cursor(real);
    app.refresh_sessions(false);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.focus, crate::app::Pane::B);
    assert_eq!(app.sessions.len(), 3);
    key(&mut app, KeyCode::Enter);
    settle(&mut app);
    let out = draw(&mut app, 120, 40);
    assert!(matches!(app.stack.last(), Some(Page::Viewer(_))));
    assert!(out.contains("you"), "{out}");
    assert!(out.contains("claude"), "{out}");
    assert!(out.contains("Bash"), "{out}");
    // search + thinking toggle + expand
    key(&mut app, KeyCode::Char('/'));
    for c in "flaky".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    if let Some(Page::Viewer(v)) = app.stack.last() {
        assert!(!v.matches.is_empty());
    }
    key(&mut app, KeyCode::Char('T'));
    let out = draw(&mut app, 120, 40);
    assert!(out.contains("thinking"), "{out}");
    key(&mut app, KeyCode::Esc);
    assert!(app.stack.is_empty());

    // back up the focused session (job), then check the archive appears
    key(&mut app, KeyCode::Char('b'));
    assert!(matches!(app.overlay, Overlay::Confirm(_)));
    key(&mut app, KeyCode::Char('y'));
    settle(&mut app);
    assert_eq!(app.jobs.len(), 1);
    assert_eq!(app.jobs[0].state, crate::data::JobState::Done, "{:?}", app.jobs[0].log);

    // delete the missing project (backup first), then undo
    key(&mut app, KeyCode::Esc); // back to projects pane
    let gone = app.projects.keys.iter().position(|k| k.contains("gone")).unwrap();
    app.projects.set_cursor(gone);
    key(&mut app, KeyCode::Char('d'));
    let Overlay::Confirm(c) = &app.overlay else { panic!("no confirm") };
    assert!(c.danger && c.need.is_none());
    key(&mut app, KeyCode::Char('y'));
    settle(&mut app);
    assert!(app.jobs.iter().all(|j| j.state == crate::data::JobState::Done), "{:?}", app.jobs.iter().map(|j| &j.log).collect::<Vec<_>>());
    assert!(!tmp.path().join("claude/projects/-gone-away-proj").exists());
    assert!(tmp.path().join("claude/projects").exists());
    assert!(app.last_undo.is_some());
    key(&mut app, KeyCode::Char('u'));
    key(&mut app, KeyCode::Char('y'));
    settle(&mut app);
    assert!(tmp.path().join("claude/projects/-gone-away-proj").exists(), "{:?}", app.jobs.iter().map(|j| &j.log).collect::<Vec<_>>());
    assert_eq!(fs::read_dir(tmp.path().join("claude/projects/-gone-away-proj")).unwrap().count(), 3); // memory + 2 sessions

    // archives screen shows both archives; open one and render its plan
    key(&mut app, KeyCode::Char('3'));
    settle(&mut app);
    assert!(app.archives.len() >= 2, "{:?}", app.archives);
    key(&mut app, KeyCode::Enter);
    settle(&mut app);
    assert!(matches!(app.stack.last(), Some(Page::Archive(_))));
    draw(&mut app, 120, 30);
    key(&mut app, KeyCode::Char('R'));
    settle(&mut app);
    let out = draw(&mut app, 140, 30);
    assert!(out.contains("Restore plan"), "{out}");
    assert!(out.contains("identical") || out.contains("add"), "{out}");

    // palette runs an action
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char(':'));
    for c in "jobs".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.screen, Screen::Jobs);
    draw(&mut app, 100, 30);
}

/// `cargo test -p ccb-tui -- --ignored --nocapture` prints sample frames.
#[test]
#[ignore]
fn print_frames() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let mut app = new_app(tmp.path());
    let real = app.projects.keys.iter().position(|k| k.contains("real-project")).unwrap();
    app.projects.set_cursor(real);
    app.refresh_sessions(false);
    println!("{}", draw(&mut app, 170, 16));
    key(&mut app, KeyCode::Enter);
    println!("{}", draw(&mut app, 120, 14));
    key(&mut app, KeyCode::Enter);
    settle(&mut app);
    println!("{}", draw(&mut app, 120, 24));
    key(&mut app, KeyCode::Esc);
    app.screen = Screen::Overview;
    println!("{}", draw(&mut app, 120, 26));
    app.screen = Screen::Projects;
    key(&mut app, KeyCode::Char('d'));
    println!("{}", draw(&mut app, 100, 20));
}
