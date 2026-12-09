//! Grok / Cursor commands (1.x parity).

use crate::ui::{self, bold, dim, kv, ok, path, table, truncate, warn_line};
use crate::Ctx;
use ccb_cli::args::*;
use ccb_core::events::Question;
use ccb_core::{fmt, Error, Result};
use ccb_grok::{backup, clean, restore, verify, workspaces, GrokInstall};
use std::path::{Path, PathBuf};

pub fn install(ctx: &Ctx, user_dir: Option<&Path>) -> Result<GrokInstall> {
    let ud = user_dir.map(Path::to_path_buf).or_else(|| ctx.cfg.grok.user_dir.as_deref().filter(|s| !s.is_empty()).map(ccb_core::fsx::expand_tilde));
    let inst = GrokInstall::detect(ud.as_deref()).ok_or_else(|| {
        Error::NotFound(format!("Grok/Cursor data not found (looked for {} and the Cursor folder); pass --user-dir", GrokInstall::default_user_dir().display()))
    })?;
    for o in &inst.others {
        ctx.note(dim(&format!("note: also found {} (use --user-dir to pick it)", o.display())));
    }
    Ok(inst)
}

pub fn run(ctx: &Ctx, cmd: GrokCmd) -> Result<i32> {
    match cmd {
        GrokCmd::Backup(a) => backup_cmd(ctx, a),
        GrokCmd::Restore(a) => restore_cmd(ctx, a),
        GrokCmd::List(a) => {
            let p = a.path.clone().unwrap_or_else(|| ctx.out_dir("grok"));
            let a = ListArgs { path: Some(p), ..a };
            crate::claude::list_cmd(ctx, a)
        }
        GrokCmd::Verify(a) => {
            let a = VerifyArgs { archive: Some(a.archive.clone().unwrap_or_else(|| ctx.out_dir("grok"))), ..a };
            crate::claude::verify_cmd(ctx, a)
        }
        GrokCmd::Clean(a) => clean_cmd(ctx, a),
        GrokCmd::Prune(a) => prune_cmd(ctx, a),
        GrokCmd::Browse(a) => crate::misc::browse(ctx, true, None, a.missing_only, None, None, false, a.sel.user_dir.clone()),
        GrokCmd::Doctor => {
            let (_, warn) = doctor_report(ctx, None);
            Ok(if warn { 10 } else { 0 })
        }
    }
}

fn backup_cmd(ctx: &Ctx, a: GrokBackupArgs) -> Result<i32> {
    let inst = install(ctx, a.sel.user_dir.as_deref())?;
    let req =
        backup::GrokBackupRequest { out_dir: ctx.out_dir("grok"), global_only: a.global_only, workspace: a.workspace.clone(), name: None, kind: "full".into() };
    let plan = backup::plan(&inst, &req)?;
    if ctx.human() && !ctx.g.quiet {
        eprintln!("{}", bold(&format!("{} backup", inst.app_name)));
        eprintln!("{}", kv("source", path(&inst.user_dir)));
        eprintln!("{}", kv("scope", format!("{} database(s) · {}", plan.items.len(), fmt::bytes(plan.total))));
        eprintln!("{}", kv("output", path(&plan.archive_path)));
        if inst.is_running() {
            eprintln!("{}", warn_line(&format!("{} is running; snapshots are still consistent (SQLite VACUUM INTO)", inst.app_name)));
        }
    }
    if ctx.g.dry_run {
        if ctx.g.json {
            ctx.json("backup", "grok", 0, serde_json::json!({ "dry_run": true, "plan": plan }));
        } else {
            ctx.say(dim("dry-run: nothing written"));
        }
        return Ok(0);
    }
    ctx.io.ask(Question::recommended(format!("Back up {} database(s) ({})?", plan.items.len(), fmt::bytes(plan.total))))?;
    let _lock = ccb_core::lock::Lock::acquire(&req.out_dir.join(".ccb.lock"))?;
    let o = backup::run(&inst, &plan, "full", &ctx.io)?;
    for w in &o.warnings {
        ctx.io.reporter.warn(w.clone());
    }
    if ctx.g.json {
        ctx.json("backup", "grok", 0, serde_json::to_value(&o)?);
        return Ok(0);
    }
    ctx.say(format!("{}  {}", ok("Backup complete"), path(&o.archive.path)));
    ctx.say(kv("size", format!("{} → {}", fmt::bytes(o.bytes_in), fmt::bytes(o.archive.size))));
    ctx.say(kv("sha256", dim(&o.archive.sha256)));
    if a.reveal && cfg!(target_os = "macos") {
        let _ = std::process::Command::new("open").arg("-R").arg(&o.archive.path).status();
    }
    Ok(0)
}

pub fn restore_cmd(ctx: &Ctx, a: GrokRestoreArgs) -> Result<i32> {
    let inst = install(ctx, a.sel.user_dir.as_deref())?;
    let req = restore::GrokRestoreRequest {
        global_only: a.global_only,
        workspace: a.workspace.clone(),
        no_auto_close: a.no_auto_close,
        no_safety: false,
        safety_dir: ctx.out_dir("grok"),
        force: ctx.g.force,
    };
    let plan = restore::plan(&inst, &a.archive, &req)?;
    if ctx.human() && !ctx.g.quiet {
        eprintln!("{}  {} → {}", bold(&format!("{} restore plan", inst.app_name)), path(&plan.zip), path(&plan.user_dir));
        let rows: Vec<Vec<String>> = plan
            .targets
            .iter()
            .map(|t| {
                vec![truncate(&fmt::short_path(&t.label, 60), 60), fmt::bytes(t.size.max(0) as u64), if t.exists { "replace".into() } else { "add".into() }]
            })
            .collect();
        eprint!("{}", table(&["target", "size", "action"], &rows, &[1]));
        if plan.manifest.is_v1x() {
            eprintln!("{}", dim("  archive written by ccb 1.x"));
        }
        if !plan.wal.is_empty() {
            eprintln!("{}", warn_line(&format!("{} live database(s) have a write-ahead log; it will be moved aside (safety)", plan.wal.len())));
        }
        if plan.running {
            eprintln!("{}", warn_line(&format!("{} is running", inst.app_name)));
        }
    }
    if ctx.g.dry_run {
        if ctx.g.json {
            ctx.json("restore", "grok", 0, serde_json::json!({ "dry_run": true, "plan": plan }));
        } else {
            ctx.say(dim("dry-run: nothing written"));
        }
        return Ok(0);
    }
    let o = restore::apply(&inst, &plan, &req, &ctx.io)?;
    for w in &o.warnings {
        ctx.io.reporter.warn(w.clone());
    }
    if ctx.g.json {
        ctx.json("restore", "grok", 0, serde_json::to_value(&o)?);
        return Ok(0);
    }
    ctx.say(ok(&format!("Restore complete: {} database(s) written", o.written)));
    if let Some(s) = &o.safety {
        ctx.say(kv("undo", format!("ccb grok restore {}", s.display())));
    }
    Ok(0)
}

pub fn list_zip(ctx: &Ctx, p: &Path, a: &ListArgs) -> Result<i32> {
    let m = ccb_grok::archive::read_manifest(p)?;
    if ctx.g.json {
        ctx.json("list", "grok", 0, serde_json::to_value(&m)?);
        return Ok(0);
    }
    println!("{}  {}", bold(&p.file_name().unwrap().to_string_lossy()), dim(if m.is_v1x() { "(ccb 1.x zip)" } else { "(Grok zip)" }));
    println!(
        "{}",
        kv("created", format!("{} on {} ({})", fmt::parse_rfc3339(&m.created_at).map(fmt::local_datetime).unwrap_or(m.created_at.clone()), m.hostname, m.os))
    );
    println!("{}", kv("app", format!("{} {}", m.app_name.clone().unwrap_or_else(|| "Cursor".into()), m.cursor_version.clone().unwrap_or_default())));
    if let Some(g) = &m.global {
        println!("{}", kv("global", fmt::bytes(g.size_bytes.max(0) as u64)));
    }
    let rows: Vec<Vec<String>> = m
        .workspaces
        .iter()
        .map(|w| {
            vec![
                dim(&w.hash[..w.hash.len().min(12)]),
                truncate(&if w.project_path.is_empty() { "(unknown)".into() } else { fmt::short_path(&w.project_path, 64) }, 64),
                fmt::bytes(w.size_bytes.max(0) as u64),
            ]
        })
        .collect();
    if !rows.is_empty() {
        print!("{}", table(&["workspace", "project", "size"], &rows, &[2]));
    }
    if a.files {
        for (n, s) in ccb_grok::archive::members(p)? {
            println!("  {n}  {}", dim(&fmt::bytes(s)));
        }
    }
    Ok(0)
}

pub fn verify_zip(ctx: &Ctx, p: &Path, fast: bool) -> Result<i32> {
    let v = verify::verify(p, !fast)?;
    let code = if v.ok() { 0 } else { 3 };
    if ctx.g.json {
        ctx.json("verify", "grok", code, serde_json::to_value(&v)?);
        return Ok(code);
    }
    println!("{}", bold(&p.file_name().unwrap().to_string_lossy()));
    for (n, okk, d) in &v.checks {
        println!("  {} {} {}", if *okk { ui::green("✓") } else { ui::red("✗") }, n, dim(d));
    }
    if code == 0 {
        println!("{}", ok("Archive OK"));
    } else {
        println!("{} {}", ui::red("✗"), bold("Verification failed"));
    }
    Ok(code)
}

fn print_candidates(ws: &[workspaces::Workspace]) {
    let rows: Vec<Vec<String>> = ws
        .iter()
        .map(|w| {
            vec![
                truncate(&if w.missing { format!("(missing) {}", w.label()) } else { w.label() }, 64),
                w.last_used.map(fmt::local_date).unwrap_or_default(),
                fmt::bytes(w.bytes),
            ]
        })
        .collect();
    eprint!("{}", table(&["workspace", "last used", "size"], &rows, &[2]));
}

fn clean_cmd(ctx: &Ctx, a: GrokCleanArgs) -> Result<i32> {
    let inst = install(ctx, a.sel.user_dir.as_deref())?;
    let d = fmt::parse_duration(&a.older_than)?;
    let all = workspaces::scan(&inst.user_dir).map_err(|e| Error::io("scan", &inst.workspace_root(), e))?;
    let c = clean::clean_candidates(&all, d, a.missing_only);
    ctx.note(dim("tip: `ccb grok prune` combines criteria with AND and makes one backup per batch"));
    run_remove(ctx, &inst, c, !a.no_backup_first, true, "clean")
}

fn prune_cmd(ctx: &Ctx, a: GrokPruneArgs) -> Result<i32> {
    let inst = install(ctx, a.sel.user_dir.as_deref())?;
    let all = workspaces::scan(&inst.user_dir).map_err(|e| Error::io("scan", &inst.workspace_root(), e))?;
    let c = clean::prune_candidates(
        &all,
        &clean::PruneCriteria {
            missing_only: a.missing_only,
            older_than: a.older_than.as_deref().map(fmt::parse_duration).transpose()?,
            larger_than: a.larger_than.as_deref().map(fmt::parse_size).transpose()?,
            any: a.any,
        },
    )?;
    run_remove(ctx, &inst, c, !a.no_backup_first, false, "prune")
}

fn run_remove(ctx: &Ctx, inst: &GrokInstall, c: Vec<workspaces::Workspace>, backup_first: bool, per_item: bool, cmd: &str) -> Result<i32> {
    if c.is_empty() {
        if ctx.g.json {
            ctx.json(cmd, "grok", 0, serde_json::json!({ "removed": 0 }));
        } else {
            ctx.say(dim("No workspace storage candidates matched criteria"));
        }
        return Ok(0);
    }
    let total: u64 = c.iter().map(|w| w.bytes).sum();
    if ctx.human() && !ctx.g.quiet {
        eprintln!("{}", bold(&format!("{} candidates", cmd)));
        print_candidates(&c);
        eprintln!("{}", kv("total", format!("{} workspace(s) · {}", c.len(), fmt::bytes(total))));
    }
    if ctx.g.dry_run {
        if ctx.g.json {
            ctx.json(cmd, "grok", 0, serde_json::json!({ "dry_run": true, "candidates": c }));
        } else {
            ctx.say(dim("dry-run: no changes"));
        }
        return Ok(0);
    }
    ctx.io.ask(Question::destructive(format!("Delete {} workspace(s) ({})?", c.len(), fmt::bytes(total))))?;
    let o = clean::remove(inst, &c, backup_first, per_item, &ctx.out_dir("grok"), &ctx.io)?;
    if ctx.g.json {
        ctx.json(cmd, "grok", 0, serde_json::to_value(&o)?);
        return Ok(0);
    }
    ctx.say(ok(&format!("Removed {} workspace(s), reclaimed {}", o.removed, fmt::bytes(o.bytes))));
    for b in &o.backups {
        ctx.say(kv("backup", path(b)));
    }
    Ok(0)
}

/// (json, has_warnings)
pub fn doctor_report(ctx: &Ctx, user_dir: Option<PathBuf>) -> (serde_json::Value, bool) {
    let inst = match install(ctx, user_dir.as_deref()) {
        Ok(i) => i,
        Err(e) => {
            if ctx.human() {
                println!("{}\n  {} {}", bold("Grok / Cursor"), dim("·"), e);
            }
            return (serde_json::json!({ "installed": false }), false);
        }
    };
    let all = workspaces::scan(&inst.user_dir).unwrap_or_default();
    let missing = all.iter().filter(|w| w.missing).count();
    let gsize = std::fs::metadata(inst.global_db()).map(|m| m.len()).unwrap_or(0);
    let wal = std::fs::metadata(format!("{}-wal", inst.global_db().display())).map(|m| m.len()).unwrap_or(0);
    let version = inst.version();
    let running = inst.is_running();
    let newest = std::fs::read_dir(ctx.out_dir("grok"))
        .ok()
        .and_then(|rd| rd.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".zip")).filter_map(|e| e.metadata().ok()?.modified().ok()).max());
    let warn = newest.is_none();
    if ctx.human() {
        println!("{}", bold(&format!("{} (Grok / Cursor)", inst.app_name)));
        println!("  {} user dir: {}", ui::green("✓"), inst.user_dir.display());
        println!("  {} version: {}{}", dim("·"), version.clone().unwrap_or_else(|| "unknown".into()), if running { "  (running)" } else { "" });
        println!("  {} global state.vscdb: {} (WAL {})", dim("·"), fmt::bytes(gsize), fmt::bytes(wal));
        println!("  {} {} workspaces, {} with missing folders", dim("·"), all.len(), missing);
        match newest {
            Some(t) => println!("  {} newest backup: {}", ui::green("✓"), fmt::ago(t)),
            None => println!("  {} no Grok backups in {} — run `ccb grok backup`", ui::yellow("!"), ctx.out_dir("grok").display()),
        }
    }
    (
        serde_json::json!({
            "installed": true, "app": inst.app_name, "user_dir": inst.user_dir, "version": version, "running": running,
            "global_bytes": gsize, "wal_bytes": wal, "workspaces": all.len(), "missing": missing,
        }),
        warn,
    )
}
