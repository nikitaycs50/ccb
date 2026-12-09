//! `ccb doctor` (TRD §13.3).

use crate::scan::Inventory;
use ccb_core::fmt;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, Serialize)]
pub struct Line {
    pub level: Level,
    pub text: String,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Ok,
    Info,
    Warn,
}

#[derive(Debug, Clone, Serialize)]
pub struct Section {
    pub title: String,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub sections: Vec<Section>,
    pub warnings: usize,
}

fn line(level: Level, text: impl Into<String>) -> Line {
    Line { level, text: text.into() }
}

pub fn run(inv: &Inventory, backups_dir: &Path) -> Report {
    let mut sections = Vec::new();
    let root = &inv.root;
    let days = root.cleanup_period_days();
    let now = SystemTime::now();

    let mut s = vec![line(Level::Ok, format!("root: {} ({:?})", root.dir.display(), root.source).to_lowercase())];
    s.push(match &root.app_state {
        Some(p) => line(Level::Ok, format!("app state: {}", p.display())),
        None => line(Level::Info, "app state (~/.claude.json): not found"),
    });
    let version = inv.projects.iter().flat_map(|p| p.sessions.iter()).filter_map(|s| s.meta.as_ref().and_then(|m| m.cc_version.clone())).max();
    if let Some(v) = version {
        s.push(line(Level::Ok, format!("Claude Code version (from transcripts): {v}")));
    }
    sections.push(Section { title: "Claude Code".into(), lines: s });

    // sizes
    let mut by_kind: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for f in inv.projects.iter().flat_map(|p| p.files()).chain(inv.global.iter()) {
        let k = serde_json::to_value(f.kind).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
        let e = by_kind.entry(k).or_default();
        e.0 += 1;
        e.1 += f.size;
    }
    let mut s = vec![line(
        Level::Info,
        format!("{} projects · {} sessions · {} in context tier", inv.projects.len(), inv.session_count(), fmt::bytes(inv.total_bytes())),
    )];
    for (k, (n, b)) in by_kind {
        s.push(line(Level::Info, format!("{k:<20} {n:>7} files  {:>10}", fmt::bytes(b))));
    }
    sections.push(Section { title: "Sizes".into(), lines: s });

    // projects
    let missing = inv.projects.iter().filter(|p| p.is_missing()).count();
    let unknown = inv.projects.iter().filter(|p| p.path.is_none()).count();
    let mut s = vec![];
    s.push(if missing > 0 {
        line(Level::Info, format!("{missing} project(s) point to folders that no longer exist (see `ccb prune --missing-only --dry-run`)"))
    } else {
        line(Level::Ok, "every project folder exists")
    });
    if unknown > 0 {
        s.push(line(Level::Info, format!("{unknown} project(s) have an unknown original path")));
    }
    sections.push(Section { title: "Projects".into(), lines: s });

    // retention
    let mut s = vec![line(Level::Info, format!("cleanupPeriodDays = {days} (settings.json; Claude Code deletes older transcripts)"))];
    let period = Duration::from_secs(days * 86400);
    let mut due = [0usize; 3];
    for sess in inv.projects.iter().flat_map(|p| p.sessions.iter()) {
        if let Some(t) = sess.last_activity {
            let age = now.duration_since(t).unwrap_or_default();
            for (i, d) in [1u64, 7, 30].iter().enumerate() {
                if age + Duration::from_secs(d * 86400) >= period {
                    due[i] += 1;
                }
            }
        }
    }
    s.push(line(
        if due[1] > 0 { Level::Warn } else { Level::Ok },
        format!("sessions due for deletion: {} within 1 day · {} within 7 days · {} within 30 days", due[0], due[1], due[2]),
    ));
    if let Ok(md) = std::fs::metadata(root.dir.join(".last-cleanup")) {
        if let Ok(t) = md.modified() {
            s.push(line(Level::Info, format!("last cleanup run: {} ({})", fmt::local_datetime(t), fmt::ago(t))));
        }
    }
    sections.push(Section { title: "Retention".into(), lines: s });

    // backups
    let mut s = vec![];
    let archives = crate::backup::list_archives(backups_dir);
    let root_s = root.dir.display().to_string();
    match archives.iter().find(|(_, m)| (m.kind == "full" || m.kind == "partial") && m.source.root == root_s) {
        Some((p, m)) => {
            let t = fmt::parse_rfc3339(&m.created_at).unwrap_or(now);
            let age = now.duration_since(t).unwrap_or_default();
            let lvl = if age > period / 2 { Level::Warn } else { Level::Ok };
            s.push(line(lvl, format!("newest backup: {} ({}, {})", p.file_name().unwrap().to_string_lossy(), fmt::ago(t), m.kind)));
            if lvl == Level::Warn {
                s.push(line(Level::Warn, "backups are older than half the retention period: run `ccb backup` or `ccb schedule install`"));
            }
        }
        None => s.push(line(Level::Warn, format!("no Claude backups in {} — run `ccb backup`", backups_dir.display()))),
    }
    s.push(line(Level::Info, format!("{} archive(s) in {}", archives.len(), backups_dir.display())));
    if let Some(free) = ccb_core::fsx::free_space(backups_dir) {
        let need = inv.total_bytes() / 4;
        s.push(line(
            if free < need { Level::Warn } else { Level::Ok },
            format!("free space: {} (a full backup needs ~{})", fmt::bytes(free), fmt::bytes(need)),
        ));
    }
    sections.push(Section { title: "Backups".into(), lines: s });

    // live, journals, unknown
    let mut s = vec![];
    s.push(line(Level::Info, format!("{} live session(s)", inv.live.len())));
    let open = ccb_core::journal::open_journals();
    if open.is_empty() {
        s.push(line(Level::Ok, "no interrupted operations"));
    } else {
        for j in open {
            s.push(line(Level::Warn, format!("interrupted {} ({}) — run `ccb recover {}`", j.command, j.started, j.id)));
        }
    }
    if !inv.unknown_top_level.is_empty() {
        s.push(line(Level::Info, format!("not backed up (unknown to this ccb): {} — add with --include", inv.unknown_top_level.join(", "))));
    }
    if !inv.skipped.is_empty() {
        s.push(line(Level::Info, format!("{} path(s) skipped while scanning (symlinks/permissions)", inv.skipped.len())));
    }
    sections.push(Section { title: "State".into(), lines: s });

    let warnings = sections.iter().flat_map(|s| s.lines.iter()).filter(|l| l.level == Level::Warn).count();
    Report { sections, warnings }
}
