//! schedule, recover, version, about, completions, man, browse launcher.

use crate::ui::{bold, dim, kv, ok, path};
use crate::Ctx;
use ccb_cli::args::*;
use ccb_core::{Error, Result};
use std::path::PathBuf;

pub fn version(json: bool) -> Result<i32> {
    if json {
        println!(
            "{}",
            serde_json::json!({ "name": "ccb", "product": ccb_core::PRODUCT, "version": ccb_core::VERSION, "archive_format": 1, "os": std::env::consts::OS, "arch": std::env::consts::ARCH })
        );
    } else {
        println!("ccb {}", ccb_core::VERSION);
    }
    Ok(0)
}

pub fn about() -> Result<i32> {
    println!("{} {}", bold(&format!("ccb {}", ccb_core::VERSION)), dim(&format!("— {}", ccb_core::PRODUCT)));
    println!("Back up, restore, browse and clean up Claude Code context;");
    println!("Grok and Cursor are supported with `ccb grok …`.");
    println!("{}", ccb_core::COPYRIGHT);
    println!("https://github.com/nikitaycs50/ccb");
    Ok(0)
}

pub fn completions(shell: clap_complete::Shell) -> Result<i32> {
    let mut cmd = ccb_cli::command();
    clap_complete::generate(shell, &mut cmd, "ccb", &mut std::io::stdout());
    Ok(0)
}

pub fn man(out: Option<PathBuf>) -> Result<i32> {
    let cmd = ccb_cli::command();
    let m = clap_mangen::Man::new(cmd);
    let mut buf = Vec::new();
    m.render(&mut buf).map_err(|e| Error::other(e.to_string()))?;
    match out {
        Some(d) => {
            std::fs::create_dir_all(&d).map_err(|e| Error::io("create", &d, e))?;
            let p = d.join("ccb.1");
            std::fs::write(&p, &buf).map_err(|e| Error::io("write", &p, e))?;
            println!("{}", p.display());
        }
        None => {
            use std::io::Write;
            let _ = std::io::stdout().write_all(&buf);
        }
    }
    Ok(0)
}

pub fn recover(ctx: &Ctx, a: RecoverArgs) -> Result<i32> {
    let open = ccb_core::journal::open_journals();
    let Some(id) = a.id.clone() else {
        if ctx.g.json {
            ctx.json("recover", "any", 0, serde_json::to_value(&open)?);
            return Ok(0);
        }
        if open.is_empty() {
            println!("{}", ok("No interrupted operations"));
        } else {
            for j in &open {
                println!("  {}  {} into {} · {} op(s) · started {}", bold(&j.id), j.command, j.target_root, j.ops, j.started);
            }
            println!("{}", dim("  run `ccb recover <id>` to roll back, or `ccb recover <id> --resume` to keep the partial result"));
        }
        return Ok(0);
    };
    if !open.iter().any(|j| j.id == id) {
        return Err(Error::NotFound(format!("journal {id} (run `ccb recover` to list)")));
    }
    ctx.io.ask(ccb_core::events::Question::destructive(if a.resume {
        format!("Finalize {id}, keeping the files it wrote?")
    } else {
        format!("Roll back {id}, undoing the files it wrote?")
    }))?;
    let _lock = ccb_core::lock::mutate_lock()?;
    let n = ccb_core::journal::recover(&id, a.resume)?;
    if ctx.g.json {
        ctx.json("recover", "any", 0, serde_json::json!({ "id": id, "ops": n, "resumed": a.resume }));
    } else {
        println!("{}", ok(&format!("{} {id} ({n} operation(s))", if a.resume { "Finalized" } else { "Rolled back" })));
    }
    Ok(0)
}

#[allow(clippy::too_many_arguments)]
pub fn browse(
    ctx: &Ctx,
    grok: bool,
    archive: Option<PathBuf>,
    missing_only: bool,
    project: Option<String>,
    theme: Option<String>,
    no_mouse: bool,
    user_dir: Option<PathBuf>,
) -> Result<i32> {
    let opts = ccb_tui::BrowseOpts {
        start_grok: grok,
        claude_dir: ctx.g.claude_dir.clone(),
        grok_user_dir: user_dir.or_else(|| ctx.cfg.grok.user_dir.as_deref().filter(|s| !s.is_empty()).map(ccb_core::fsx::expand_tilde)),
        archive,
        missing_only,
        project,
        theme: theme.or_else(|| ctx.cfg.tui.theme.clone()).unwrap_or_else(|| "auto".into()),
        mouse: !no_mouse && ctx.cfg.tui.mouse.unwrap_or(true),
        claude_backups: ctx.out_dir("claude"),
        grok_backups: ctx.out_dir("grok"),
        level: ctx.cfg.claude.level.unwrap_or(3),
    };
    ccb_tui::run(opts)?;
    Ok(0)
}

// ---------------------------------------------------------------- schedule

const LABEL: &str = "com.github.nikitaycs50.ccb";

fn exe() -> String {
    // Prefer the stable Homebrew shim over a versioned Cellar path.
    for p in ["/opt/homebrew/bin/ccb", "/usr/local/bin/ccb", "/home/linuxbrew/.linuxbrew/bin/ccb"] {
        if std::path::Path::new(p).exists() {
            return p.into();
        }
    }
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "ccb".into())
}

fn job_args(a: &ScheduleArgs) -> Vec<String> {
    let mut v = vec![];
    if a.source == SourceArg::Grok {
        v.push("grok".to_string());
    }
    v.extend(["backup".to_string(), "-y".into(), "--quiet".into()]);
    if a.backup_flags.is_empty() && a.source == SourceArg::Claude {
        v.extend(["--keep".to_string(), "14,30d".into()]);
    }
    v.extend(a.backup_flags.iter().cloned());
    v
}

fn launchd_plist() -> PathBuf {
    ccb_core::paths::home().join("Library/LaunchAgents").join(format!("{LABEL}.plist"))
}

fn systemd_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| ccb_core::paths::home().join(".config"));
    base.join("systemd/user")
}

pub fn schedule(ctx: &Ctx, a: ScheduleArgs) -> Result<i32> {
    let secs = match a.every.as_str() {
        "daily" => 86400,
        "hourly" => 3600,
        other => return Err(Error::Usage(format!("--every {other:?}: use daily or hourly"))),
    };
    let log = ccb_core::paths::state_dir().join("schedule.log");
    match a.action.as_str() {
        "install" => {
            let args = job_args(&a);
            if ctx.g.dry_run {
                println!("{} {}", exe(), args.join(" "));
                return Ok(0);
            }
            ccb_core::fsx::ensure_dir(&ccb_core::paths::state_dir(), true)?;
            if cfg!(target_os = "macos") {
                let p = launchd_plist();
                let items: String = std::iter::once(exe()).chain(args.iter().cloned()).map(|s| format!("    <string>{}</string>\n", xml(&s))).collect();
                let plist = format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key><string>{LABEL}</string>\n  <key>ProgramArguments</key>\n  <array>\n{items}  </array>\n  <key>StartInterval</key><integer>{secs}</integer>\n  <key>RunAtLoad</key><true/>\n  <key>LowPriorityIO</key><true/>\n  <key>ProcessType</key><string>Background</string>\n  <key>StandardOutPath</key><string>{}</string>\n  <key>StandardErrorPath</key><string>{}</string>\n</dict>\n</plist>\n",
                    xml(&log.display().to_string()),
                    xml(&log.display().to_string())
                );
                ccb_core::fsx::write_atomic(&p, plist.as_bytes(), 0o644)?;
                let _ = std::process::Command::new("launchctl").args(["unload", &p.display().to_string()]).output();
                let st = std::process::Command::new("launchctl").args(["load", "-w", &p.display().to_string()]).status();
                if !st.map(|s| s.success()).unwrap_or(false) {
                    return Err(Error::other(format!("launchctl load {} failed", p.display())));
                }
                println!("{}", ok(&format!("Scheduled {} backup ({})", a.every, if a.source == SourceArg::Grok { "Grok" } else { "Claude Code" })));
                println!("{}", kv("agent", path(&p)));
            } else {
                let d = systemd_dir();
                let cmd = std::iter::once(exe())
                    .chain(args.iter().cloned())
                    .map(|s| if s.contains(' ') { format!("\"{s}\"") } else { s })
                    .collect::<Vec<_>>()
                    .join(" ");
                let svc = format!("[Unit]\nDescription=ccb backup\n\n[Service]\nType=oneshot\nNice=10\nIOSchedulingClass=idle\nExecStart={cmd}\n");
                let timer = format!(
                    "[Unit]\nDescription=ccb {} backup\n\n[Timer]\nOnCalendar={}\nPersistent=true\nRandomizedDelaySec=10m\n\n[Install]\nWantedBy=timers.target\n",
                    a.every,
                    if secs == 3600 { "hourly" } else { "daily" }
                );
                ccb_core::fsx::write_atomic(&d.join("ccb-backup.service"), svc.as_bytes(), 0o644)?;
                ccb_core::fsx::write_atomic(&d.join("ccb-backup.timer"), timer.as_bytes(), 0o644)?;
                let _ = std::process::Command::new("systemctl").args(["--user", "daemon-reload"]).status();
                let st = std::process::Command::new("systemctl").args(["--user", "enable", "--now", "ccb-backup.timer"]).status();
                if !st.map(|s| s.success()).unwrap_or(false) {
                    return Err(Error::other("systemctl --user enable --now ccb-backup.timer failed (is a user systemd session running?)"));
                }
                println!("{}", ok(&format!("Scheduled {} backup", a.every)));
                println!("{}", kv("timer", path(&d.join("ccb-backup.timer"))));
            }
            println!("{}", kv("runs", format!("{} {}", exe(), args.join(" "))));
            println!("{}", kv("log", path(&log)));
            Ok(0)
        }
        "status" => {
            let (installed, file) = if cfg!(target_os = "macos") {
                let p = launchd_plist();
                (p.exists(), p)
            } else {
                let p = systemd_dir().join("ccb-backup.timer");
                (p.exists(), p)
            };
            if ctx.g.json {
                ctx.json("schedule", "any", 0, serde_json::json!({ "installed": installed, "file": file, "log": log }));
                return Ok(0);
            }
            if installed {
                println!("{}", ok("Scheduled backup installed"));
                println!("{}", kv("file", path(&file)));
                if let Ok(t) = std::fs::metadata(&log).and_then(|m| m.modified()) {
                    println!("{}", kv("last run", ccb_core::fmt::ago(t)));
                }
            } else {
                println!("{}", dim("No scheduled backup. Install one with `ccb schedule install` (or `brew services start ccb`)."));
            }
            Ok(0)
        }
        "remove" | "uninstall" => {
            if cfg!(target_os = "macos") {
                let p = launchd_plist();
                if p.exists() {
                    let _ = std::process::Command::new("launchctl").args(["unload", "-w", &p.display().to_string()]).status();
                    std::fs::remove_file(&p).map_err(|e| Error::io("remove", &p, e))?;
                }
            } else {
                let _ = std::process::Command::new("systemctl").args(["--user", "disable", "--now", "ccb-backup.timer"]).status();
                for f in ["ccb-backup.timer", "ccb-backup.service"] {
                    let _ = std::fs::remove_file(systemd_dir().join(f));
                }
            }
            println!("{}", ok("Scheduled backup removed"));
            Ok(0)
        }
        other => Err(Error::Usage(format!("schedule {other:?}: use install, status or remove"))),
    }
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
