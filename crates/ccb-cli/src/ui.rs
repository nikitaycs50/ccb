//! Terminal output: colors, progress, prompts, tables.

use ccb_core::events::{Event, Prompter, Question, Reporter};
use ccb_core::{Error, Result};
use indicatif::{ProgressBar, ProgressDrawTarget, ProgressStyle};
use std::io::{IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

static COLOR: AtomicBool = AtomicBool::new(true);

pub fn init_color(no_color: bool) {
    let on =
        !no_color && std::env::var_os("NO_COLOR").is_none() && std::env::var("TERM").map(|t| t != "dumb").unwrap_or(true) && std::io::stderr().is_terminal();
    COLOR.store(on, Ordering::Relaxed);
}

fn paint(code: &str, s: &str) -> String {
    if COLOR.load(Ordering::Relaxed) {
        format!("\x1b[{code}m{s}\x1b[0m")
    } else {
        s.to_string()
    }
}
pub fn bold(s: &str) -> String {
    paint("1", s)
}
pub fn dim(s: &str) -> String {
    paint("2", s)
}
pub fn green(s: &str) -> String {
    paint("32", s)
}
pub fn yellow(s: &str) -> String {
    paint("33", s)
}
pub fn red(s: &str) -> String {
    paint("31", s)
}
pub fn cyan(s: &str) -> String {
    paint("36", s)
}
pub fn accent(s: &str) -> String {
    paint("38;5;173", s)
}

pub fn ok(msg: &str) -> String {
    format!("{} {}", green("✓"), bold(msg))
}
pub fn warn_line(msg: &str) -> String {
    format!("{} {}", yellow("!"), msg)
}
pub fn kv(k: &str, v: impl AsRef<str>) -> String {
    format!("  {:<10} {}", dim(k), v.as_ref())
}

pub fn path(p: &std::path::Path) -> String {
    cyan(&ccb_core::fmt::short_path(&p.display().to_string(), 200))
}

/// Progress reporter (stderr). Silent with --quiet/--json or without a TTY.
pub struct CliReporter {
    pub enabled: bool,
    pub verbose: bool,
    bar: Mutex<Option<ProgressBar>>,
    pub warnings: Mutex<Vec<String>>,
    quiet: bool,
}

impl CliReporter {
    pub fn new(quiet: bool, json: bool, verbose: bool) -> Self {
        Self {
            enabled: !quiet && !json && std::io::stderr().is_terminal(),
            verbose,
            bar: Mutex::new(None),
            warnings: Mutex::new(Vec::new()),
            quiet: quiet || json,
        }
    }
    pub fn clear(&self) {
        if let Some(b) = self.bar.lock().unwrap().take() {
            b.finish_and_clear();
        }
    }
}

impl Reporter for CliReporter {
    fn event(&self, e: Event) {
        match e {
            Event::Stage { name, total_bytes, total_items } => {
                if !self.enabled {
                    return;
                }
                let mut g = self.bar.lock().unwrap();
                if let Some(b) = g.take() {
                    b.finish_and_clear();
                }
                let b = if total_bytes > 0 {
                    let b = ProgressBar::with_draw_target(Some(total_bytes), ProgressDrawTarget::stderr_with_hz(10));
                    b.set_style(
                        ProgressStyle::with_template(&format!(
                            "  {} {{bar:28.{}/238}} {{bytes:>9}}/{{total_bytes:<9}} {{binary_bytes_per_sec:>11}}  {{wide_msg:.dim}}",
                            paint("1", &format!("{name:<8}")),
                            if COLOR.load(Ordering::Relaxed) { "173" } else { "white" }
                        ))
                        .unwrap()
                        .progress_chars("━╸─"),
                    );
                    b
                } else {
                    let b = ProgressBar::with_draw_target(None, ProgressDrawTarget::stderr_with_hz(10));
                    b.set_style(ProgressStyle::with_template(&format!("  {{spinner}} {name} {{wide_msg:.dim}}")).unwrap());
                    b.enable_steady_tick(Duration::from_millis(100));
                    b
                };
                let _ = total_items;
                *g = Some(b);
            }
            Event::Progress { done_bytes, label, .. } => {
                if let Some(b) = self.bar.lock().unwrap().as_ref() {
                    b.set_position(done_bytes);
                    b.set_message(label);
                }
            }
            Event::StageEnd => {
                if let Some(b) = self.bar.lock().unwrap().take() {
                    b.finish_and_clear();
                }
            }
            Event::Warn(w) => {
                self.warnings.lock().unwrap().push(w.clone());
                if !self.quiet {
                    let line = warn_line(&w);
                    match self.bar.lock().unwrap().as_ref() {
                        Some(b) => b.println(line),
                        None => eprintln!("{line}"),
                    }
                }
            }
            Event::Info(i) => {
                if self.verbose && !self.quiet {
                    eprintln!("{}", dim(&i));
                }
            }
        }
    }
}

/// Interactive prompter honoring -y / --force (TRD §4.3).
pub struct CliPrompter<'a> {
    pub yes: bool,
    pub force: bool,
    pub reporter: &'a CliReporter,
}

impl Prompter for CliPrompter<'_> {
    fn confirm(&self, q: &Question) -> Result<bool> {
        let tty = std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
        if q.required {
            if self.force {
                return Ok(true);
            }
            if !tty {
                return Err(Error::Usage(format!("{} — needs an interactive confirmation (or --force)", q.text)));
            }
        } else if self.yes {
            return Ok(true);
        } else if !tty {
            return Err(Error::Usage(format!("{} — no terminal to confirm; re-run with -y", q.text)));
        }
        self.reporter.clear();
        let hint = if q.required {
            "type yes"
        } else if q.default_yes {
            "Y/n"
        } else {
            "y/N"
        };
        let marker = if q.required { red("?") } else { accent("?") };
        eprint!("{marker} {} [{hint}] ", bold(&q.text));
        let _ = std::io::stderr().flush();
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line).is_err() {
            return Ok(false);
        }
        let a = line.trim().to_ascii_lowercase();
        Ok(if q.required {
            a == "yes" || a == "y"
        } else if a.is_empty() {
            q.default_yes
        } else {
            a == "y" || a == "yes"
        })
    }
}

/// Simple aligned table (no wrapping).
pub fn table(headers: &[&str], rows: &[Vec<String>], right: &[usize]) -> String {
    let n = headers.len();
    let mut w = vec![0usize; n];
    let vis = |s: &str| unicode_len(s);
    for (i, h) in headers.iter().enumerate() {
        w[i] = vis(h);
    }
    for r in rows {
        for (i, wi) in w.iter_mut().enumerate() {
            *wi = (*wi).max(vis(r.get(i).map(String::as_str).unwrap_or("")));
        }
    }
    let mut out = String::new();
    let line = |cells: Vec<String>, out: &mut String, hdr: bool| {
        out.push_str("  ");
        for (i, c) in cells.iter().enumerate() {
            let pad = w[i].saturating_sub(vis(c));
            let cell = if hdr { dim(c) } else { c.clone() };
            if right.contains(&i) {
                out.push_str(&" ".repeat(pad));
                out.push_str(&cell);
            } else {
                out.push_str(&cell);
                if i + 1 < n {
                    out.push_str(&" ".repeat(pad));
                }
            }
            if i + 1 < n {
                out.push_str("  ");
            }
        }
        out.push('\n');
    };
    line(headers.iter().map(|s| s.to_string()).collect(), &mut out, true);
    for r in rows {
        line(r.clone(), &mut out, false);
    }
    out
}

fn unicode_len(s: &str) -> usize {
    // strip ANSI escapes
    let mut n = 0;
    let mut esc = false;
    for c in s.chars() {
        if esc {
            if c == 'm' {
                esc = false;
            }
            continue;
        }
        if c == '\x1b' {
            esc = true;
            continue;
        }
        n += 1;
    }
    n
}

pub fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}
