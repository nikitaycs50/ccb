//! Claude Code commands.

use crate::ui::{self, bold, dim, kv, ok, path, table, truncate, warn_line, yellow};
use crate::Ctx;
use ccb_claude::backup::{self, BackupRequest};
use ccb_claude::restore::{self, Action, MtimePolicy, OnConflict, RestoreRequest};
use ccb_claude::{doctor, export, manifest::Opened, prune, scan, verify, ClaudeRoot};
use ccb_cli::args::*;
use ccb_core::archive::{sniff, ArchiveKind};
use ccb_core::events::Question;
use ccb_core::{fmt, Error, Result};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub fn run(ctx: &Ctx, cmd: ClaudeCmd, sub_args: &[String]) -> Result<i32> {
    match cmd {
        ClaudeCmd::Backup(a) => {
            guard(&a.legacy, sub_args)?;
            backup_cmd(ctx, a)
        }
        ClaudeCmd::Restore(a) => restore_cmd(ctx, a),
        ClaudeCmd::List(a) => list_cmd(ctx, a),
        ClaudeCmd::Verify(a) => verify_cmd(ctx, a),
        ClaudeCmd::Browse(a) => {
            guard(&a.legacy, sub_args)?;
            browse_cmd(ctx, a)
        }
        ClaudeCmd::Prune(a) => {
            guard(&a.legacy, sub_args)?;
            prune_cmd(ctx, a)
        }
        ClaudeCmd::Clean(a) => {
            guard(&a.legacy, sub_args)?;
            ctx.note(dim("note: `clean` is now `prune` (criteria are combined with AND; add --any for OR)"));
            prune_cmd(ctx, a)
        }
        ClaudeCmd::Doctor(a) => doctor_cmd(ctx, a),
        ClaudeCmd::Export(a) => export_cmd(ctx, a),
    }
}

/// 1.x flags on a Claude command: exit 2 with the exact Grok command (PRD S3).
fn guard(l: &LegacyFlags, sub_args: &[String]) -> Result<()> {
    if let Some(flag) = l.used() {
        let rest: Vec<String> = sub_args.iter().skip_while(|a| *a == "claude").map(|a| if a.contains(' ') { format!("{a:?}") } else { a.clone() }).collect();
        return Err(Error::Usage(format!(
            "{flag} is a Grok/Cursor option. Did you mean:\n  ccb grok {}\n(ccb 2.0 targets Claude Code by default; set default_source = \"grok\" in ~/.config/ccb/config.toml to keep 1.x behaviour)",
            rest.join(" ")
        )));
    }
    Ok(())
}

pub fn root(ctx: &Ctx) -> ClaudeRoot {
    ClaudeRoot::resolve(ctx.g.claude_dir.as_deref())
}

fn scan_live(ctx: &Ctx) -> Result<scan::Inventory> {
    let r = root(ctx);
    let inv = scan::scan(&r)?;
    Ok(inv)
}

fn level(ctx: &Ctx, a: Option<i32>) -> i32 {
    a.or(ctx.cfg.claude.level).unwrap_or(3).clamp(1, 19)
}

fn backup_cmd(ctx: &Ctx, a: BackupArgs) -> Result<i32> {
    let inv = scan_live(ctx)?;
    if a.with_app_state && a.no_redact {
        ctx.io.ask(Question::required("Include ~/.claude.json WITHOUT redaction (tokens, MCP secrets)?"))?;
    }
    let mut exclude = ctx.cfg.claude.exclude.clone();
    exclude.extend(a.exclude.clone());
    let req = BackupRequest {
        out_dir: ctx.out_dir("claude"),
        projects: a.project.clone(),
        sessions: a.session.clone(),
        only: a.only.clone(),
        since: a.since.clone(),
        with_config: a.with_config || ctx.cfg.claude.with_config.unwrap_or(false),
        with_app_state: a.with_app_state,
        no_redact: a.no_redact,
        include: a.include.clone(),
        exclude,
        level: level(ctx, a.level),
        threads: a.threads,
        mem: a.mem.as_deref().map(fmt::parse_size).transpose()?.unwrap_or(256 << 20),
        keep: a.keep.clone().or_else(|| ctx.cfg.claude.keep.clone()),
        verify: !a.no_verify,
        name: a.name.clone(),
        dry_run: ctx.g.dry_run,
    };
    let show = ctx.human() && !ctx.g.quiet;
    let on_plan = |p: &backup::BackupPlan| {
        if !show {
            return;
        }
        eprintln!("{}", bold("Claude Code backup"));
        eprintln!("{}", kv("source", format!("{} {}", path(&inv.root.dir), dim(&format!("({:?})", inv.root.source).to_lowercase()))));
        eprintln!(
            "{}",
            kv(
                "scope",
                format!(
                    "{} projects · {} sessions · {} files · {}  {}",
                    p.projects,
                    p.sessions,
                    p.entries.len(),
                    fmt::bytes(p.bytes),
                    dim(&format!("({}; {})", p.kind, p.selection.tiers.join("+")))
                )
            )
        );
        if p.live_sessions > 0 {
            eprintln!("{}", kv("live", format!("{} running session(s): captured up to the last complete line", p.live_sessions)));
        }
        eprintln!("{}", kv("output", path(&p.archive_path)));
        for w in &p.warnings {
            eprintln!("{}", warn_line(w));
        }
    };
    let out = backup::run(&inv, &req, &ctx.io, &on_plan)?;
    let Some(o) = out else {
        if ctx.g.json {
            let p = backup::plan(&inv, &req)?;
            ctx.json("backup", "claude", 0, serde_json::json!({ "dry_run": true, "files": p.entries.len(), "bytes": p.bytes, "archive": p.archive_path }));
        } else {
            ctx.say(dim("dry-run: nothing written"));
        }
        return Ok(0);
    };
    let code = if o.skipped.is_empty() { 0 } else { 5 };
    if ctx.g.json {
        ctx.json("backup", "claude", code, serde_json::to_value(&o)?);
        return Ok(code);
    }
    let ratio = if o.bytes_out > 0 { o.bytes_in as f64 / o.bytes_out as f64 } else { 0.0 };
    ctx.say(format!("{}  {}", ok("Backup complete"), path(&o.archive)));
    ctx.say(kv("contents", format!("{} projects · {} sessions · {} files", o.projects, o.sessions, o.files)));
    ctx.say(kv(
        "size",
        format!(
            "{} → {}  {}",
            fmt::bytes(o.bytes_in),
            fmt::bytes(o.bytes_out),
            dim(&format!("({ratio:.1}× in {})", fmt::duration_short(std::time::Duration::from_millis(o.duration_ms as u64))))
        ),
    ));
    ctx.say(kv("sha256", dim(&o.sha256)));
    if !o.rotated.is_empty() {
        ctx.say(kv("rotated", format!("removed {} old archive(s)", o.rotated.len())));
    }
    for s in &o.skipped {
        ctx.say(warn_line(&format!("skipped {} ({}: {})", s.path, s.reason, s.detail)));
    }
    Ok(code)
}

fn parse_pairs(v: &[String], what: &str) -> Result<Vec<(String, String)>> {
    v.iter()
        .map(|s| {
            s.split_once('=')
                .map(|(a, b)| (ccb_core::fsx::expand_tilde(a.trim()).display().to_string(), ccb_core::fsx::expand_tilde(b.trim()).display().to_string()))
                .ok_or_else(|| Error::Usage(format!("{what} expects OLD=NEW, got {s:?}")))
        })
        .collect()
}

/// What a restore path refers to.
enum Target {
    Claude(PathBuf),
    Grok(PathBuf),
}

fn detect_target(p: &Path, source: Option<SourceArg>, any_kind: bool) -> Result<Target> {
    if p.is_file() {
        return match sniff(p)? {
            ArchiveKind::TarZst => Ok(Target::Claude(p.to_path_buf())),
            ArchiveKind::Zip => Ok(Target::Grok(p.to_path_buf())),
            ArchiveKind::Unknown => Err(Error::Format { archive: p.display().to_string(), detail: "not a ccb archive".into() }),
        };
    }
    if !p.is_dir() {
        return Err(Error::NotFound(p.display().to_string()));
    }
    let has_claude = !backup::list_archives(p).is_empty();
    let has_zip = std::fs::read_dir(p).map(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().ends_with(".zip"))).unwrap_or(false);
    let pick = match (source, has_claude, has_zip) {
        (Some(SourceArg::Claude), _, _) => SourceArg::Claude,
        (Some(SourceArg::Grok), _, _) => SourceArg::Grok,
        (None, true, true) => return Err(Error::Usage(format!("{} holds both Claude and Grok archives; pass --source claude|grok", p.display()))),
        (None, false, true) => SourceArg::Grok,
        _ => SourceArg::Claude,
    };
    Ok(match pick {
        SourceArg::Claude => Target::Claude(restore::resolve_archive(p, any_kind)?),
        SourceArg::Grok => Target::Grok(ccb_grok::archive::resolve(p)?),
    })
}

fn restore_cmd(ctx: &Ctx, a: RestoreArgs) -> Result<i32> {
    let target = detect_target(&a.archive, a.source, a.any_kind)?;
    let archive = match target {
        Target::Grok(zip) => {
            let ga = GrokRestoreArgs {
                archive: zip,
                sel: GrokSel { user_dir: a.user_dir.clone() },
                global_only: a.global_only,
                workspace: a.workspace.clone(),
                no_auto_close: a.no_auto_close,
            };
            return crate::grok::restore_cmd(ctx, ga);
        }
        Target::Claude(p) => p,
    };
    if a.global_only || a.workspace.is_some() || a.user_dir.is_some() {
        return Err(Error::Usage(format!("{} is a Claude Code archive; --global-only/--workspace/--user-dir apply to Grok zips only", archive.display())));
    }
    let r = root(ctx);
    // a safety archive → offer undo
    if let Ok(o) = Opened::open(&archive) {
        if o.manifest.kind == "pre-restore" && o.manifest.restore.is_some() && a.project.is_empty() && a.session.is_empty() {
            let info = o.manifest.restore.clone().unwrap();
            ctx.note(format!("{} is a safety archive from a restore into {}.", path(&archive), info.target_root));
            ctx.note(kv(
                "undo",
                format!("puts back {} replaced file(s) and removes {} file(s) that restore added", o.manifest.files.len(), info.created_paths.len()),
            ));
            if ctx.g.dry_run {
                ctx.say(dim("dry-run: nothing written"));
                return Ok(0);
            }
            ctx.io.ask(Question::destructive("Undo that restore?"))?;
            let u = restore::undo(&archive, &ctx.io)?;
            if ctx.g.json {
                ctx.json("restore", "claude", 0, serde_json::to_value(&u)?);
            } else {
                ctx.say(ok(&format!("Undone: {} file(s) restored, {} removed", u.restored, u.removed)));
            }
            return Ok(0);
        }
    }
    let mut remap = parse_pairs(&a.remap, "--remap")?;
    if remap.is_empty() {
        remap = ctx.cfg.claude.remap.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    }
    let req = RestoreRequest {
        to: a.to.clone(),
        mode: match a.mode {
            ModeArg::Merge => restore::Mode::Merge,
            ModeArg::Overwrite => restore::Mode::Overwrite,
            ModeArg::Mirror => restore::Mode::Mirror,
        },
        projects: a.project.clone(),
        sessions: a.session.clone(),
        only: a.only.clone(),
        remap,
        remap_dir: parse_pairs(&a.remap_dir, "--remap-dir")?,
        rewrite_cwd: a.rewrite_cwd,
        on_conflict: match a.on_conflict {
            ConflictArg::Skip => OnConflict::Skip,
            ConflictArg::KeepBoth => OnConflict::KeepBoth,
            ConflictArg::Overwrite => OnConflict::Overwrite,
        },
        mtime: match a.mtime {
            MtimeArg::Auto => MtimePolicy::Auto,
            MtimeArg::Preserve => MtimePolicy::Preserve,
            MtimeArg::Touch => MtimePolicy::Touch,
        },
        no_safety: a.no_safety,
        strict: a.strict,
        safety_dir: ctx.out_dir("claude"),
        level: level(ctx, None),
    };
    let plan = restore::plan(&archive, &req, &r)?;
    let order = [
        Action::Add,
        Action::Extend,
        Action::MergeHistory,
        Action::Overwrite,
        Action::KeepBoth,
        Action::Delete,
        Action::Identical,
        Action::KeepLive,
        Action::Conflict,
        Action::SkipLive,
    ];
    if ctx.human() && !ctx.g.quiet {
        eprintln!("{}  {}  {} → {}", bold("Restore plan"), dim(&format!("({:?})", plan.mode).to_lowercase()), path(&archive), path(&plan.target_root));
        for (o, n) in &plan.remaps {
            eprintln!("{}", kv("remap", format!("{o} → {n}")));
        }
        let counts: Vec<String> = order
            .iter()
            .filter(|x| plan.count(**x) > 0)
            .map(|x| {
                let s = format!("{} {}", x.label(), plan.count(*x));
                match x {
                    Action::Conflict | Action::SkipLive | Action::Delete => yellow(&s),
                    Action::Identical | Action::KeepLive => dim(&s),
                    _ => s,
                }
            })
            .collect();
        eprintln!("{}", kv("files", counts.join(" · ")));
        eprintln!(
            "{}",
            kv(
                "writes",
                format!(
                    "{}{}",
                    fmt::bytes(plan.write_bytes),
                    if plan.safety_files > 0 && !a.no_safety {
                        format!(" · safety archive covers {} file(s) ({})", plan.safety_files, fmt::bytes(plan.safety_bytes))
                    } else {
                        String::new()
                    }
                )
            )
        );
        if plan.refreshed > 0 {
            eprintln!(
                "{}",
                kv("mtime", format!("{} old file(s) get a fresh mtime so cleanupPeriodDays={} does not delete them", plan.refreshed, plan.cleanup_period_days))
            );
        }
        for w in &plan.warnings {
            eprintln!("{}", warn_line(w));
        }
        let show_rows = ctx.g.verbose > 0 || ctx.g.dry_run;
        if show_rows {
            let rows: Vec<Vec<String>> = plan
                .rows
                .iter()
                .filter(|r| ctx.g.verbose > 1 || r.action != Action::Identical)
                .take(if ctx.g.verbose > 1 { usize::MAX } else { 60 })
                .map(|r| vec![r.action.label().into(), fmt::bytes(r.size), truncate(&r.target_rel, 90), dim(&r.note)])
                .collect();
            if !rows.is_empty() {
                eprint!("{}", table(&["action", "size", "path", ""], &rows, &[1]));
            }
        }
    }
    if ctx.g.dry_run {
        if ctx.g.json {
            ctx.json("restore", "claude", 0, serde_json::json!({ "dry_run": true, "plan": plan }));
        } else {
            ctx.say(dim("dry-run: nothing written"));
        }
        return Ok(0);
    }
    if plan.writes() == 0 {
        let code = if plan.count(Action::Conflict) + plan.count(Action::SkipLive) > 0 { 5 } else { 0 };
        if ctx.g.json {
            ctx.json("restore", "claude", code, serde_json::json!({ "written": 0, "plan": plan }));
        } else {
            ctx.say(ok("Nothing to restore: live data already has everything in this archive"));
            if plan.count(Action::Conflict) > 0 {
                ctx.say(dim("  conflicts were skipped; use --on-conflict keep-both|overwrite or --mode overwrite"));
            }
        }
        return Ok(code);
    }
    ctx.io.ask(Question::destructive(format!("Apply: write {} file(s) into {}?", plan.writes(), plan.target_root.display())))?;
    let o = restore::apply(plan, &req, &ctx.io)?;
    let code = if o.skipped_live + o.conflicts > 0 { 5 } else { 0 };
    if ctx.g.json {
        ctx.json("restore", "claude", code, serde_json::to_value(&o)?);
        return Ok(code);
    }
    ctx.say(ok(&format!("Restore complete: {} written, {} deleted ({})", o.written, o.deleted, fmt::bytes(o.bytes))));
    if o.conflicts > 0 {
        ctx.say(warn_line(&format!("{} conflict(s) skipped (see --on-conflict)", o.conflicts)));
    }
    if o.skipped_live > 0 {
        ctx.say(warn_line(&format!("{} file(s) of live sessions skipped", o.skipped_live)));
    }
    if let Some(s) = &o.safety_archive {
        ctx.say(kv("undo", format!("ccb restore {}", s.display())));
    }
    Ok(code)
}

fn archive_rows(dir: &Path) -> Vec<Vec<String>> {
    let mut rows: Vec<(String, Vec<String>)> = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let size = e.metadata().map(|m| m.len()).unwrap_or(0);
        match sniff(&p) {
            Ok(ArchiveKind::TarZst) => {
                if let Ok(o) = Opened::open(&p) {
                    let m = o.manifest;
                    rows.push((
                        m.created_at.clone(),
                        vec![
                            name,
                            "claude".into(),
                            m.kind.clone(),
                            fmt::parse_rfc3339(&m.created_at).map(fmt::local_datetime).unwrap_or_default(),
                            format!("{} proj · {} sess", m.totals.projects, m.totals.sessions),
                            fmt::bytes(size),
                        ],
                    ));
                }
            }
            Ok(ArchiveKind::Zip) => {
                if let Ok(m) = ccb_grok::archive::read_manifest(&p) {
                    let kind = m.kind.clone().unwrap_or_else(|| if name.starts_with("pre-restore") { "pre-restore".into() } else { "full".into() });
                    rows.push((
                        m.created_at.clone(),
                        vec![
                            name,
                            m.app_name.clone().unwrap_or_else(|| "cursor (1.x)".into()).to_lowercase(),
                            kind,
                            fmt::parse_rfc3339(&m.created_at).map(fmt::local_datetime).unwrap_or_default(),
                            format!("{} ws{}", m.workspaces.len(), if m.global.is_some() { " + global" } else { "" }),
                            fmt::bytes(size),
                        ],
                    ));
                }
            }
            _ => {}
        }
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    rows.into_iter().map(|r| r.1).collect()
}

pub fn list_cmd(ctx: &Ctx, a: ListArgs) -> Result<i32> {
    if a.live {
        let mut inv = scan_live(ctx)?;
        if a.sessions {
            inv.index_all();
        }
        if ctx.g.json {
            ctx.json("list", "claude", 0, serde_json::to_value(&inv.projects)?);
            return Ok(0);
        }
        let mut rows = Vec::new();
        for p in &inv.projects {
            let mut status = String::new();
            if p.is_missing() {
                status = yellow("missing");
            }
            if p.has_live() {
                status = ui::green("live");
            }
            rows.push(vec![
                truncate(&fmt::short_path(&p.label(), 60), 60),
                p.sessions.len().to_string(),
                fmt::bytes(p.bytes),
                p.last_activity.map(fmt::ago).unwrap_or_default(),
                status,
            ]);
            if a.sessions {
                for s in &p.sessions {
                    rows.push(vec![
                        format!("  {} {}", dim(s.short_id()), truncate(&s.title(), 56)),
                        String::new(),
                        fmt::bytes(s.bytes),
                        s.last_activity.map(fmt::ago).unwrap_or_default(),
                        if s.live { ui::green("live") } else { String::new() },
                    ]);
                }
            }
        }
        print!("{}", table(&["project", "sessions", "size", "last active", ""], &rows, &[1, 2]));
        println!("{}", dim(&format!("  {} projects · {} sessions · {}", inv.projects.len(), inv.session_count(), fmt::bytes(inv.total_bytes()))));
        return Ok(0);
    }
    let p = a.path.clone().unwrap_or_else(|| ctx.out_dir("claude"));
    if a.path.is_none() && !p.exists() {
        if ctx.g.json {
            ctx.json("list", "any", 0, serde_json::json!({ "dir": p, "archives": [] }));
        } else {
            ctx.say(dim(&format!("no backups yet in {} (run `ccb backup`, or `ccb list --live` for live data)", p.display())));
        }
        return Ok(0);
    }
    if p.is_dir() {
        let rows = archive_rows(&p);
        if ctx.g.json {
            ctx.json("list", "any", 0, serde_json::json!({ "dir": p, "archives": rows }));
            return Ok(0);
        }
        if rows.is_empty() {
            ctx.say(dim(&format!("no ccb archives in {}", p.display())));
            return Ok(0);
        }
        println!("{}", path(&p));
        print!("{}", table(&["archive", "source", "kind", "created", "contents", "size"], &rows, &[5]));
        return Ok(0);
    }
    match sniff(&p)? {
        ArchiveKind::Zip => crate::grok::list_zip(ctx, &p, &a),
        ArchiveKind::TarZst => list_claude_archive(ctx, &p, &a),
        ArchiveKind::Unknown => Err(Error::Format { archive: p.display().to_string(), detail: "not a ccb archive".into() }),
    }
}

fn list_claude_archive(ctx: &Ctx, p: &Path, a: &ListArgs) -> Result<i32> {
    let o = Opened::open(p)?;
    let m = &o.manifest;
    if ctx.g.json {
        let mut v = serde_json::to_value(m)?;
        if !a.files {
            v.as_object_mut().map(|o| o.remove("files"));
        }
        ctx.json("list", "claude", 0, v);
        return Ok(0);
    }
    println!("{}  {}", bold(&p.file_name().unwrap().to_string_lossy()), dim(&format!("({} · format v{})", m.kind, m.format_version)));
    println!(
        "{}",
        kv("created", format!("{} on {} ({})", fmt::parse_rfc3339(&m.created_at).map(fmt::local_datetime).unwrap_or_default(), m.host.hostname, m.host.os))
    );
    println!(
        "{}",
        kv("source", format!("{}{}", m.source.root, m.source.claude_code_version.as_ref().map(|v| format!("  (Claude Code {v})")).unwrap_or_default()))
    );
    println!(
        "{}",
        kv("totals", format!("{} projects · {} sessions · {} files · {}", m.totals.projects, m.totals.sessions, m.totals.files, fmt::bytes(m.totals.bytes)))
    );
    if !m.skipped.is_empty() {
        println!("{}", kv("skipped", format!("{} file(s)", m.skipped.len())));
    }
    let mut rows = Vec::new();
    for pr in &m.projects {
        rows.push(vec![
            truncate(&fmt::short_path(pr.path.as_deref().unwrap_or(&pr.encoded), 64), 64),
            pr.sessions.len().to_string(),
            fmt::bytes(pr.bytes),
            pr.last_activity.as_deref().and_then(fmt::parse_rfc3339).map(fmt::local_date).unwrap_or_default(),
        ]);
        if a.sessions {
            for s in &pr.sessions {
                rows.push(vec![
                    format!("  {} {}", dim(&s.id[..s.id.len().min(8)]), truncate(s.title.as_deref().unwrap_or("(untitled)"), 58)),
                    format!("{}↔{}", s.user_msgs, s.assistant_msgs),
                    fmt::bytes(s.bytes),
                    s.last_ts.as_deref().and_then(fmt::parse_rfc3339).map(fmt::local_date).unwrap_or_default(),
                ]);
            }
        }
    }
    print!("{}", table(&["project", if a.sessions { "sessions/msgs" } else { "sessions" }, "size", "last active"], &rows, &[1, 2]));
    if a.files {
        let rows: Vec<Vec<String>> = m.files.iter().map(|f| vec![truncate(&f.path, 100), fmt::bytes(f.size)]).collect();
        print!("{}", table(&["file", "size"], &rows, &[1]));
    }
    Ok(0)
}

fn newest_archive(dir: &Path) -> Option<PathBuf> {
    let rd = std::fs::read_dir(dir).ok()?;
    rd.flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            !n.starts_with('.') && (n.ends_with(".tar.zst") || n.ends_with(".zip"))
        })
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH))
        .map(|e| e.path())
}

pub fn verify_cmd(ctx: &Ctx, a: VerifyArgs) -> Result<i32> {
    let p = match a.archive.clone() {
        Some(p) if p.is_dir() => newest_archive(&p).ok_or_else(|| Error::NotFound(format!("no archives in {}", p.display())))?,
        Some(p) => p,
        None => {
            let d = ctx.out_dir("claude");
            newest_archive(&d).ok_or_else(|| Error::NotFound(format!("no archives in {} (pass a path)", d.display())))?
        }
    };
    match sniff(&p)? {
        ArchiveKind::Zip => crate::grok::verify_zip(ctx, &p, a.fast),
        ArchiveKind::TarZst => {
            let rep = verify::verify(&p, a.fast, &ctx.io)?;
            let code = if rep.ok() { 0 } else { 3 };
            if ctx.g.json {
                ctx.json("verify", "claude", code, serde_json::to_value(&rep)?);
                return Ok(code);
            }
            println!("{}", bold(&p.file_name().unwrap().to_string_lossy()));
            for c in &rep.checks {
                println!("  {} {:<16} {}", if c.ok { ui::green("✓") } else { ui::red("✗") }, c.name, dim(&c.detail));
            }
            println!(
                "  {} {:<16} {}",
                if rep.failures.is_empty() { ui::green("✓") } else { ui::red("✗") },
                "files",
                dim(&format!("{} files · {} · BLAKE3{}", rep.files, fmt::bytes(rep.bytes), if a.fast { "" } else { " + JSONL" }))
            );
            for f in rep.failures.iter().take(50) {
                println!("    {} {} {}", ui::red(&f.check), f.path, dim(&f.detail));
            }
            if code == 0 {
                println!("{}", ok("Archive OK"));
            } else {
                println!("{} {}", ui::red("✗"), bold("Verification failed"));
            }
            Ok(code)
        }
        ArchiveKind::Unknown => Err(Error::Format { archive: p.display().to_string(), detail: "not a ccb archive".into() }),
    }
}

fn browse_cmd(ctx: &Ctx, a: BrowseArgs) -> Result<i32> {
    let src = a.source.unwrap_or(SourceArg::Claude);
    crate::misc::browse(ctx, src == SourceArg::Grok, a.archive, a.missing_only, a.project, a.theme, a.no_mouse, None)
}

fn prune_cmd(ctx: &Ctx, a: PruneArgs) -> Result<i32> {
    let mut inv = scan_live(ctx)?;
    if a.sessions {
        inv.index_all();
    }
    let req = prune::PruneRequest {
        missing_only: a.missing_only,
        older_than: a.older_than.as_deref().map(fmt::parse_duration).transpose()?,
        larger_than: a.larger_than.as_deref().map(fmt::parse_size).transpose()?,
        projects: a.project.clone(),
        any: a.any,
        sessions: a.sessions,
        backup_first: !a.no_backup_first,
        out_dir: ctx.out_dir("claude"),
        level: level(ctx, None),
        cwd: std::env::current_dir().ok(),
    };
    let plan = prune::plan(&inv, &req)?;
    if ctx.human() && !ctx.g.quiet {
        if plan.candidates.is_empty() {
            println!("{}", dim("Nothing matches these criteria."));
        } else {
            let rows: Vec<Vec<String>> = plan
                .candidates
                .iter()
                .map(|c| {
                    let label = match &c.session {
                        Some(s) => format!("{} {}", dim(&s[..s.len().min(8)]), truncate(c.title.as_deref().unwrap_or(""), 40)),
                        None => truncate(&fmt::short_path(&c.label, 56), 56),
                    };
                    vec![
                        label,
                        c.sessions.to_string(),
                        fmt::bytes(c.bytes),
                        c.last_activity.as_deref().and_then(fmt::parse_rfc3339).map(fmt::ago).unwrap_or_default(),
                        dim(&c.reasons.join(", ")),
                    ]
                })
                .collect();
            eprintln!("{}", bold(&format!("Prune candidates ({})", if a.sessions { "sessions" } else { "projects" })));
            eprint!("{}", table(&["item", "sessions", "size", "last active", "why"], &rows, &[1, 2]));
            eprintln!("{}", kv("total", format!("{} item(s) · {}", plan.candidates.len(), fmt::bytes(plan.bytes))));
            eprintln!("{}", kv("backup", if req.backup_first { format!("first, to {}", path(&req.out_dir)) } else { yellow("NONE (--no-backup-first)") }));
        }
        if plan.excluded_live > 0 {
            eprintln!("{}", warn_line(&format!("{} item(s) with live sessions excluded", plan.excluded_live)));
        }
        if let Some(c) = &plan.excluded_cwd {
            eprintln!("{}", dim(&format!("  current project {c} is protected (name it with --project to include)")));
        }
    }
    if ctx.g.dry_run || plan.candidates.is_empty() {
        if ctx.g.json {
            ctx.json("prune", "claude", 0, serde_json::json!({ "dry_run": ctx.g.dry_run, "plan": plan }));
        } else if ctx.g.dry_run {
            ctx.say(dim("dry-run: nothing deleted"));
        }
        return Ok(0);
    }
    ctx.io.ask(Question::destructive(format!("Delete {} item(s) ({})?", plan.candidates.len(), fmt::bytes(plan.bytes))))?;
    let o = prune::apply(&inv, &plan, &req, &ctx.io)?;
    if ctx.g.json {
        ctx.json("prune", "claude", 0, serde_json::to_value(&o)?);
        return Ok(0);
    }
    ctx.say(ok(&format!("Pruned {} item(s), freed {}", o.removed, fmt::bytes(o.bytes))));
    if let Some(b) = &o.backup {
        ctx.say(kv("backup", path(b)));
        ctx.say(kv("undo", format!("ccb restore {}", b.display())));
    }
    Ok(0)
}

fn doctor_cmd(ctx: &Ctx, a: DoctorArgs) -> Result<i32> {
    let mut code = 0;
    let mut json = serde_json::Map::new();
    if a.source == "claude" || a.source == "all" {
        let r = root(ctx);
        match scan::scan(&r) {
            Ok(mut inv) => {
                inv.index_all();
                let rep = doctor::run(&inv, &ctx.out_dir("claude"));
                if rep.warnings > 0 {
                    code = 10;
                }
                if ctx.g.json {
                    json.insert("claude".into(), serde_json::to_value(&rep)?);
                } else {
                    print_doctor(&rep);
                }
            }
            Err(e) => {
                code = 10;
                if ctx.g.json {
                    json.insert("claude".into(), serde_json::json!({ "error": e.to_string() }));
                } else {
                    println!("{}\n  {} {e}", bold("Claude Code"), ui::yellow("!"));
                }
            }
        }
    }
    if a.source == "grok" || a.source == "all" {
        let c = crate::grok::doctor_report(ctx, None);
        if c.1 {
            code = 10;
        }
        if ctx.g.json {
            json.insert("grok".into(), c.0);
        }
    }
    if ctx.g.json {
        ctx.json("doctor", &a.source, code, serde_json::Value::Object(json));
    } else if code == 0 {
        println!("{}", ok("All good"));
    }
    Ok(code)
}

pub fn print_doctor(rep: &doctor::Report) {
    for s in &rep.sections {
        println!("{}", bold(&s.title));
        for l in &s.lines {
            let icon = match l.level {
                doctor::Level::Ok => ui::green("✓"),
                doctor::Level::Info => dim("·"),
                doctor::Level::Warn => ui::yellow("!"),
            };
            println!("  {icon} {}", l.text);
        }
    }
}

fn export_cmd(ctx: &Ctx, a: ExportArgs) -> Result<i32> {
    // ARCHIVE:SESSION or live SESSION
    let (msgs, title, header) = if let Some((arch, sid)) = a.session.rsplit_once(':').filter(|(p, _)| Path::new(p).is_file()) {
        let o = Opened::open(Path::new(arch))?;
        let f = o
            .manifest
            .files
            .iter()
            .find(|f| f.kind == ccb_claude::layout::FileKind::Transcript && f.session.as_deref().is_some_and(|s| s.starts_with(sid)))
            .ok_or_else(|| Error::NotFound(format!("session {sid} in {arch}")))?;
        let r = o.open_file(f)?;
        let msgs = ccb_claude::transcript::parse(std::io::BufReader::new(r));
        let meta = o.session_meta(f.session.as_deref().unwrap_or_default());
        let title = meta.and_then(|m| m.1.title.clone()).unwrap_or_else(|| "Claude Code session".into());
        let header = vec![
            ("Session", f.session.clone().unwrap_or_default()),
            ("Project", meta.and_then(|m| m.0.path.clone()).unwrap_or_default()),
            ("Archive", arch.to_string()),
        ];
        (msgs, title, header)
    } else {
        let mut inv = scan_live(ctx)?;
        inv.index_all();
        let (p, s) = inv.find_session(&a.session).ok_or_else(|| Error::NotFound(format!("session {:?} (ambiguous or missing)", a.session)))?;
        let t = s.transcript.as_ref().ok_or_else(|| Error::NotFound("session has no transcript".into()))?;
        let f = std::fs::File::open(&t.abs).map_err(|e| Error::io("open", &t.abs, e))?;
        let msgs = ccb_claude::transcript::parse(std::io::BufReader::new(f));
        let header = vec![
            ("Session", s.id.clone()),
            ("Project", p.label()),
            ("Branch", s.meta.as_ref().and_then(|m| m.git_branch.clone()).unwrap_or_default()),
            ("Started", s.meta.as_ref().and_then(|m| m.first_ts.clone()).unwrap_or_default()),
        ];
        (msgs, s.title(), header)
    };
    let out = match a.format {
        ExportFormat::Md => export::markdown(
            &title,
            &header,
            &msgs,
            &export::ExportOpts {
                tools: match a.tools {
                    ToolsArg::Full => export::Tools::Full,
                    ToolsArg::Summary => export::Tools::Summary,
                    ToolsArg::None => export::Tools::None,
                },
                thinking: a.thinking,
            },
        ),
        ExportFormat::Json => {
            let v: Vec<serde_json::Value> = msgs
                .iter()
                .map(|m| {
                    serde_json::json!({
                        "role": format!("{:?}", m.role).to_lowercase(),
                        "timestamp": m.ts,
                        "sidechain": m.sidechain,
                        "blocks": m.blocks.iter().map(|b| match b {
                            ccb_claude::transcript::Block::Text(t) => serde_json::json!({"type":"text","text":t}),
                            ccb_claude::transcript::Block::Thinking(t) => serde_json::json!({"type":"thinking","text": if a.thinking { t.as_str() } else { "" }}),
                            ccb_claude::transcript::Block::ToolUse{name,input} => serde_json::json!({"type":"tool_use","name":name,"input":input}),
                            ccb_claude::transcript::Block::ToolResult{text,is_error} => serde_json::json!({"type":"tool_result","text":text,"is_error":is_error}),
                            ccb_claude::transcript::Block::Image => serde_json::json!({"type":"image"}),
                        }).collect::<Vec<_>>(),
                    })
                })
                .collect();
            serde_json::to_string_pretty(&serde_json::json!({ "title": title, "messages": v }))?
        }
    };
    match &a.file {
        Some(f) => {
            ccb_core::fsx::write_atomic(f, out.as_bytes(), 0o644)?;
            ctx.note(ok(&format!("Exported {} message(s) to {}", msgs.len(), f.display())));
        }
        None => print!("{out}"),
    }
    Ok(0)
}
