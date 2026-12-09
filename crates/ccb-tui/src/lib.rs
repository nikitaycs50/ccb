//! `ccb browse`: the interactive TUI (docs/v2/TUI.md).

mod app;
mod data;
mod list;
mod render;
mod theme;
mod util;
mod viewer;

use ccb_core::{Error, Result};
use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event as CEvent, KeyEventKind};
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct BrowseOpts {
    pub start_grok: bool,
    pub claude_dir: Option<PathBuf>,
    pub grok_user_dir: Option<PathBuf>,
    pub archive: Option<PathBuf>,
    pub missing_only: bool,
    pub project: Option<String>,
    pub theme: String,
    pub mouse: bool,
    pub claude_backups: PathBuf,
    pub grok_backups: PathBuf,
    pub level: i32,
}

fn io_err(e: std::io::Error) -> Error {
    Error::io("terminal", std::path::Path::new("/dev/tty"), e)
}

/// Run the TUI. Without a TTY, print a TSV listing instead (TUI.md §13).
pub fn run(opts: BrowseOpts) -> Result<()> {
    if !std::io::stdout().is_terminal() || !std::io::stdin().is_terminal() {
        return tsv(&opts);
    }
    let ascii = !theme::utf8_locale();
    let th = theme::Theme::named(&opts.theme, ascii);
    let mut app = app::App::new(opts, th);

    let mut term = setup(app.opts.mouse)?;
    // restore the terminal on panic
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = restore_term(true);
        hook(info);
    }));
    let r = event_loop(&mut term, &mut app);
    restore_term(app.opts.mouse)?;
    let _ = std::panic::take_hook();
    r
}

fn setup(mouse: bool) -> Result<Terminal<CrosstermBackend<std::io::Stdout>>> {
    terminal::enable_raw_mode().map_err(io_err)?;
    let mut out = std::io::stdout();
    out.execute(EnterAlternateScreen).map_err(io_err)?;
    if mouse {
        out.execute(EnableMouseCapture).map_err(io_err)?;
    }
    let mut t = Terminal::new(CrosstermBackend::new(out)).map_err(io_err)?;
    t.clear().map_err(io_err)?;
    Ok(t)
}

fn restore_term(mouse: bool) -> Result<()> {
    let mut out = std::io::stdout();
    if mouse {
        let _ = out.execute(DisableMouseCapture);
    }
    let _ = out.execute(LeaveAlternateScreen);
    let _ = terminal::disable_raw_mode();
    let _ = out.execute(crossterm::cursor::Show);
    Ok(())
}

fn event_loop(term: &mut Terminal<CrosstermBackend<std::io::Stdout>>, app: &mut app::App) -> Result<()> {
    let mut dirty = true;
    loop {
        // drain background messages
        while let Ok(m) = app.rx.try_recv() {
            app.on_msg(m);
            dirty = true;
        }
        if let Some((_, at, _)) = &app.toast {
            if at.elapsed() > Duration::from_secs(4) {
                app.toast = None;
                dirty = true;
            }
        }
        if dirty {
            term.draw(|f| render::draw(f, app)).map_err(io_err)?;
            dirty = false;
        }
        if app.quit {
            return Ok(());
        }
        if let Some(s) = app.suspend.take() {
            run_external(term, app, s)?;
            dirty = true;
            continue;
        }
        let timeout = if app.busy() { Duration::from_millis(50) } else { Duration::from_millis(250) };
        if event::poll(timeout).map_err(io_err)? {
            match event::read().map_err(io_err)? {
                CEvent::Key(k) if k.kind != KeyEventKind::Release => app.on_key(k),
                CEvent::Mouse(m) => app.on_mouse(m),
                CEvent::Resize(..) => {}
                _ => continue,
            }
            dirty = true;
        } else if app.busy() {
            dirty = true; // animate progress
        }
    }
}

fn run_external(term: &mut Terminal<CrosstermBackend<std::io::Stdout>>, app: &mut app::App, s: app::Suspend) -> Result<()> {
    restore_term(app.opts.mouse)?;
    let mut cmd = std::process::Command::new(&s.program);
    cmd.args(&s.args);
    if let Some(d) = &s.cwd {
        cmd.current_dir(d);
    }
    let r = cmd.status();
    if let Some(t) = &s.temp {
        let _ = std::fs::remove_file(t);
    }
    *term = setup(app.opts.mouse)?;
    match r {
        Ok(st) if st.success() => app.toast(format!("{} exited", s.program), app::Level::Info),
        Ok(st) => app.toast(format!("{} exited with {st}", s.program), app::Level::Warn),
        Err(e) => app.toast(format!("Cannot run {}: {e}", s.program), app::Level::Err),
    }
    app.rescan();
    Ok(())
}

/// Non-TTY: a TSV of projects (or Grok workspaces) for scripts.
fn tsv(opts: &BrowseOpts) -> Result<()> {
    let mut out = std::io::stdout().lock();
    let w = |e: std::io::Error| io_err(e);
    if opts.start_grok {
        let inst = ccb_grok::GrokInstall::detect(opts.grok_user_dir.as_deref()).ok_or_else(|| Error::NotFound("Grok / Cursor data not found".into()))?;
        writeln!(out, "hash\tpath\tmissing\tbytes\tlast_used").map_err(w)?;
        for ws in ccb_grok::workspaces::scan(&inst.user_dir).map_err(|e| Error::io("scan", &inst.user_dir, e))? {
            if opts.missing_only && !ws.missing {
                continue;
            }
            writeln!(out, "{}\t{}\t{}\t{}\t{}", ws.hash, ws.project_path, ws.missing, ws.bytes, ws.last_used.map(ccb_core::fmt::rfc3339).unwrap_or_default())
                .map_err(w)?;
        }
        return Ok(());
    }
    let root = ccb_claude::ClaudeRoot::resolve(opts.claude_dir.as_deref());
    let inv = ccb_claude::scan::scan(&root)?;
    writeln!(out, "encoded\tpath\tmissing\tsessions\tbytes\tlast_activity").map_err(w)?;
    for p in &inv.projects {
        if opts.missing_only && !p.is_missing() {
            continue;
        }
        writeln!(
            out,
            "{}\t{}\t{}\t{}\t{}\t{}",
            p.encoded,
            p.path.clone().unwrap_or_default(),
            p.is_missing(),
            p.sessions.len(),
            p.bytes,
            p.last_activity.map(ccb_core::fmt::rfc3339).unwrap_or_default()
        )
        .map_err(w)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
