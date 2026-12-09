//! ccb — Claude Context Backup.

mod claude;
mod grok;
mod misc;
mod ui;

use ccb_cli::args::{ClaudeCmd, Cli, Cmd, Global};
use ccb_core::config::Config;
use ccb_core::events::{Cancel, Io};
use ccb_core::Error;
use clap::Parser;
use std::io::IsTerminal;
use std::path::PathBuf;

pub struct Ctx<'a> {
    pub g: Global,
    pub cfg: Config,
    pub io: Io<'a>,
    pub reporter: &'a ui::CliReporter,
}

impl Ctx<'_> {
    /// `-o` as given, otherwise `<output root>/<source>`.
    pub fn out_dir(&self, source: &str) -> PathBuf {
        match &self.g.output {
            Some(o) => o.clone(),
            None => self.cfg.output_root(None).join(source),
        }
    }
    pub fn human(&self) -> bool {
        !self.g.json
    }
    pub fn say(&self, s: impl AsRef<str>) {
        if !self.g.json && !self.g.quiet {
            println!("{}", s.as_ref());
        }
    }
    pub fn note(&self, s: impl AsRef<str>) {
        if !self.g.json && !self.g.quiet {
            eprintln!("{}", s.as_ref());
        }
    }
    pub fn json(&self, command: &str, source: &str, code: i32, result: serde_json::Value) {
        let warnings: Vec<serde_json::Value> = self.reporter.warnings.lock().unwrap().iter().map(|w| serde_json::json!({ "message": w })).collect();
        let doc = serde_json::json!({
            "schema": 1, "command": command, "source": source, "ok": code == 0 || code == 5 || code == 10,
            "exit_code": code, "result": result, "warnings": warnings,
        });
        println!("{}", serde_json::to_string_pretty(&doc).unwrap_or_default());
    }
}

const SUBCOMMANDS: &[&str] = &["backup", "restore", "list", "ls", "verify", "browse", "prune", "clean", "doctor", "export"];
const GROK_SUBS: &[&str] = &["backup", "restore", "list", "ls", "verify", "browse", "prune", "clean", "doctor"];
const VALUE_FLAGS: &[&str] = &["-o", "--output", "--claude-dir", "--config"];

/// Index of the subcommand token in argv.
fn subcommand_index(argv: &[String]) -> Option<usize> {
    let mut i = 1;
    while i < argv.len() {
        let a = &argv[i];
        if VALUE_FLAGS.contains(&a.as_str()) {
            i += 2;
            continue;
        }
        if a.starts_with('-') {
            i += 1;
            continue;
        }
        return Some(i);
    }
    None
}

fn config_flag(argv: &[String]) -> Option<PathBuf> {
    argv.iter()
        .position(|a| a == "--config")
        .and_then(|i| argv.get(i + 1))
        .map(PathBuf::from)
        .or_else(|| argv.iter().find_map(|a| a.strip_prefix("--config=").map(PathBuf::from)))
}

fn notice_file() -> PathBuf {
    ccb_core::paths::state_dir().join("notices.json")
}

/// One-time note for 1.x users (TRD §15.1).
fn first_run_notice(cfg: &Config, json: bool) {
    if json || !std::io::stderr().is_terminal() || std::env::var_os("CCB_DEFAULT_SOURCE").is_some() || cfg.default_source.is_some() {
        return;
    }
    if ccb_core::paths::config_file().exists() || ccb_grok::GrokInstall::detect(None).is_none() {
        return;
    }
    let f = notice_file();
    if std::fs::read_to_string(&f).map(|s| s.contains("v2-default-source")).unwrap_or(false) {
        return;
    }
    eprintln!(
        "{}\n  For Grok/Cursor use `ccb grok …` (e.g. `ccb grok backup -y`),\n  or set default_source = \"grok\" in ~/.config/ccb/config.toml to keep 1.x behaviour.\n",
        ui::bold("ccb 2.0 now targets Claude Code by default.")
    );
    let _ = ccb_core::fsx::ensure_dir(&ccb_core::paths::state_dir(), true);
    let _ = std::fs::write(f, "{\"seen\":[\"v2-default-source\"]}\n");
}

fn main() {
    let mut argv: Vec<String> = std::env::args().collect();
    let cfg = match Config::load(config_flag(&argv).as_deref()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{} {e}", ui::red("error:"));
            std::process::exit(2);
        }
    };
    // default_source = "grok": unprefixed commands go to the Grok namespace
    let mut unprefixed = false;
    if let Some(i) = subcommand_index(&argv) {
        let sub = argv[i].clone();
        if SUBCOMMANDS.contains(&sub.as_str()) {
            unprefixed = true;
            if cfg.default_source() == "grok" && GROK_SUBS.contains(&sub.as_str()) {
                argv.insert(i, "grok".into());
                unprefixed = false;
            }
        }
    }
    let cli = Cli::parse_from(&argv);
    ui::init_color(cli.g.no_color);
    let cancel = Cancel::default();
    {
        let c = cancel.clone();
        let _ = ctrlc::set_handler(move || {
            if c.is_cancelled() {
                std::process::exit(130);
            }
            c.cancel();
        });
    }
    if unprefixed && !matches!(cli.cmd, Cmd::Claude(ClaudeCmd::Browse(_))) {
        first_run_notice(&cfg, cli.g.json);
    }
    let reporter = ui::CliReporter::new(cli.g.quiet, cli.g.json, cli.g.verbose > 0);
    let prompter = ui::CliPrompter { yes: cli.g.yes, force: cli.g.force, reporter: &reporter };
    let ctx = Ctx { g: cli.g.clone(), cfg, io: Io { reporter: &reporter, prompter: &prompter, cancel: &cancel }, reporter: &reporter };
    let sub_args: Vec<String> = subcommand_index(&argv).map(|i| argv[i..].to_vec()).unwrap_or_default();
    let res = match cli.cmd {
        Cmd::Claude(c) | Cmd::ClaudeNs(c) => claude::run(&ctx, c, &sub_args),
        Cmd::Grok(c) => grok::run(&ctx, c),
        Cmd::Schedule(a) => misc::schedule(&ctx, a),
        Cmd::Recover(a) => misc::recover(&ctx, a),
        Cmd::Version { json } => misc::version(json || ctx.g.json),
        Cmd::About => misc::about(),
        Cmd::Completions { shell } => misc::completions(shell),
        Cmd::Man { out } => misc::man(out),
    };
    reporter.clear();
    let code = match res {
        Ok(code) => code,
        Err(e) => {
            let code = e.exit_code();
            if ctx.g.json {
                let doc = serde_json::json!({
                    "schema": 1, "ok": false, "exit_code": code,
                    "error": { "code": error_code(&e), "message": e.to_string() },
                });
                println!("{}", serde_json::to_string_pretty(&doc).unwrap_or_default());
            } else if matches!(e, Error::Cancelled) {
                eprintln!("{}", ui::yellow("cancelled"));
            } else {
                eprintln!("{} {e}", ui::red("error:"));
            }
            code
        }
    };
    std::process::exit(code);
}

fn error_code(e: &Error) -> &'static str {
    match e {
        Error::Usage(_) => "usage",
        Error::Ambiguous { .. } => "ambiguous",
        Error::NotFound(_) => "not_found",
        Error::Io { .. } => "io",
        Error::Format { .. } => "format",
        Error::Verify(_) => "verify_failed",
        Error::Cancelled => "cancelled",
        Error::Locked(_) => "locked",
        Error::OpenJournal(_) => "open_journal",
        Error::RolledBack { .. } => "rolled_back",
        Error::Db(_) => "database",
        Error::Other(_) => "error",
    }
}
