//! Drawing. Pure function of state (plus recording hit rects / list heights).

use crate::app::*;
use crate::data::{ArchiveData, JobState};
use crate::list::Lst;
use crate::theme::Theme;
use crate::util::{mid, pad, rpad, trunc, width};
use ccb_core::fmt;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use ratatui::Frame;
use std::time::SystemTime;

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    app.rects = Rects::default();
    if area.width < 40 || area.height < 12 {
        let p = Paragraph::new(format!("Terminal too small (need 40×12, have {}×{})", area.width, area.height)).style(app.theme.warn());
        f.render_widget(p, area);
        return;
    }
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1), Constraint::Min(5), Constraint::Length(1)])
        .split(area);
    top_bar(f, app, rows[0]);
    crumbs(f, app, rows[1]);
    body(f, app, rows[2]);
    footer(f, app, rows[3]);
    overlay(f, app, area);
}

fn blk<'a>(t: &Theme, title: String, focused: bool) -> Block<'a> {
    let mut b = Block::default().borders(Borders::ALL).border_style(t.border(focused));
    if !title.is_empty() {
        b = b.title(Span::styled(format!(" {title} "), if focused { t.accent() } else { t.muted() }));
    }
    if t.g.rounded {
        b.border_type(BorderType::Rounded)
    } else {
        b
    }
}

fn top_bar(f: &mut Frame, app: &mut App, r: Rect) {
    let t = app.theme.clone();
    let mut spans: Vec<Span> = vec![Span::styled(" ccb ", t.accent())];
    let mut x = r.x + 5;
    for (src, label) in [(Src::Claude, "Claude Code"), (Src::Grok, "Grok")] {
        let on = app.src == src;
        let s = format!(" {} {label} ", if on { "◉" } else { "○" });
        let w = width(&s) as u16;
        app.rects.sources.push((Rect::new(x, r.y, w, 1), src));
        x += w;
        spans.push(Span::styled(s, if on { t.bold() } else { t.muted() }));
    }
    spans.push(Span::raw("   "));
    x += 3;
    for (i, (sc, label)) in [
        (Screen::Overview, "Overview"),
        (Screen::Projects, if app.src == Src::Claude { "Projects" } else { "Workspaces" }),
        (Screen::Archives, "Archives"),
        (Screen::Jobs, "Jobs"),
    ]
    .iter()
    .enumerate()
    {
        let on = app.screen == *sc;
        let s = format!(" {} {label} ", i + 1);
        let w = width(&s) as u16;
        app.rects.tabs.push((Rect::new(x, r.y, w, 1), *sc));
        x += w;
        spans.push(Span::styled(s, if on { t.accent().add_modifier(Modifier::UNDERLINED) } else { t.muted() }));
    }
    // right side status
    let mut right: Vec<Span> = vec![];
    if app.scanning {
        right.push(Span::styled("⟳ scanning ".to_string(), t.info()));
    } else if app.indexed.1 > 0 && app.indexed.0 < app.indexed.1 {
        right.push(Span::styled(format!("⟳ indexing {}% ", app.indexed.0 * 100 / app.indexed.1.max(1)), t.info()));
    }
    for j in app.jobs.iter().filter(|j| j.state == JobState::Running) {
        let pct = (j.done * 100).checked_div(j.total).map(|p| format!(" {p}%")).unwrap_or_default();
        right.push(Span::styled(format!("⟳ {}{pct} ", j.kind), t.warn()));
    }
    let used: usize = spans.iter().map(|s| width(&s.content)).sum();
    let rw: usize = right.iter().map(|s| width(&s.content)).sum();
    if used + rw < r.width as usize {
        spans.push(Span::raw(" ".repeat(r.width as usize - used - rw)));
        spans.extend(right);
    }
    f.render_widget(Paragraph::new(Line::from(spans)), r);
}

fn crumbs(f: &mut Frame, app: &App, r: Rect) {
    let t = &app.theme;
    let c = app.breadcrumbs();
    let mut spans = vec![Span::raw(" ")];
    for (i, s) in c.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(format!(" {} ", t.g.arrow), t.muted()));
        }
        spans.push(Span::styled(s.clone(), if i + 1 == c.len() { t.bold() } else { t.muted() }));
    }
    if let Some(Page::Viewer(v)) = app.stack.last() {
        let mut right = vec![];
        if v.live {
            right.push(format!("{} live", t.g.live));
        }
        if let Some(a) = &v.archive {
            right.push(format!("from {a}"));
        }
        right.push("read-only".into());
        if let Some(m) = &v.msgs {
            right.push(format!("{} messages", m.len()));
        }
        if v.follow {
            right.push("following".into());
        }
        let rs = right.join(" · ") + " ";
        let used: usize = spans.iter().map(|s| width(&s.content)).sum();
        if used + width(&rs) < r.width as usize {
            spans.push(Span::raw(" ".repeat(r.width as usize - used - width(&rs))));
            spans.push(Span::styled(rs, t.muted()));
        }
    }
    f.render_widget(Paragraph::new(Line::from(spans)), r);
}

fn body(f: &mut Frame, app: &mut App, r: Rect) {
    if let Some(top) = app.stack.last() {
        match top {
            Page::Viewer(_) => return viewer(f, app, r),
            Page::Archive(_) => return archive_view(f, app, r),
            Page::Plan(_) => return plan_view(f, app, r),
        }
    }
    match (app.screen, app.src) {
        (Screen::Overview, Src::Claude) => overview_claude(f, app, r),
        (Screen::Overview, Src::Grok) => overview_grok(f, app, r),
        (Screen::Projects, Src::Claude) => projects(f, app, r),
        (Screen::Projects, Src::Grok) => workspaces(f, app, r),
        (Screen::Archives, _) => archives(f, app, r),
        (Screen::Jobs, _) => jobs(f, app, r),
    }
}

// ------------------------------------------------------------------ lists

struct Row {
    key: String,
    left: Vec<Span<'static>>,
    right: Vec<Span<'static>>,
    dim: bool,
}

#[allow(clippy::too_many_arguments)]
fn render_list(
    f: &mut Frame,
    app: &mut App,
    area: Rect,
    which: ListRef,
    title: String,
    focused: bool,
    rows_fn: &dyn Fn(&App, usize, usize) -> Row,
    empty: &str,
) {
    let t = app.theme.clone();
    let b = blk(&t, title, focused);
    let inner = b.inner(area);
    f.render_widget(b, area);
    let pane = which.pane();
    app.rects.lists.push((inner, pane));
    let filtering = app.filtering && focused;
    let (n, offset, cursor, filter) = {
        let l = list_mut(app, which);
        l.height = inner.height.saturating_sub(if !l.filter.is_empty() || filtering { 1 } else { 0 }) as usize;
        l.clamp();
        (l.len(), l.offset, l.cursor, l.filter.clone())
    };
    let mut y = inner.y;
    if !filter.is_empty() || filtering {
        let s = format!("/{}{}", filter, if filtering { "▏" } else { "" });
        let line = Line::from(vec![Span::styled(s, t.matched()), Span::styled(format!("  {n} match{}", if n == 1 { "" } else { "es" }), t.muted())]);
        f.render_widget(Paragraph::new(line), Rect::new(inner.x, y, inner.width, 1));
        y += 1;
    }
    let h = (inner.y + inner.height).saturating_sub(y) as usize;
    if n == 0 {
        f.render_widget(Paragraph::new(Span::styled(format!(" {empty}"), t.muted())), Rect::new(inner.x, y, inner.width, 1));
        return;
    }
    let w = inner.width as usize;
    for i in 0..h.min(n - offset.min(n)) {
        let idx = offset + i;
        let row = rows_fn(app, idx, w.saturating_sub(3));
        let sel = list_ref(app, which).is_selected(&row.key);
        let is_cur = idx == cursor;
        let mut spans = vec![
            Span::styled(if is_cur && focused { t.g.focus.to_string() } else { " ".into() }, t.accent()),
            Span::styled(if sel { t.g.sel.to_string() } else { " ".into() }, t.accent()),
            Span::raw(" "),
        ];
        let lw: usize = row.left.iter().map(|s| width(&s.content)).sum();
        let rw: usize = row.right.iter().map(|s| width(&s.content)).sum();
        let avail = w.saturating_sub(3);
        let mut left = row.left;
        if lw + rw + 1 > avail {
            // truncate the first span (label)
            let over = lw + rw + 1 - avail;
            if let Some(first) = left.first_mut() {
                let cw = width(&first.content);
                let nw = cw.saturating_sub(over);
                first.content = mid(&first.content, nw).into();
            }
        }
        let lw: usize = left.iter().map(|s| width(&s.content)).sum();
        spans.extend(left);
        spans.push(Span::raw(" ".repeat(avail.saturating_sub(lw + rw))));
        spans.extend(row.right);
        let mut st = Style::default();
        if sel {
            st = st.patch(t.selected());
        }
        if is_cur {
            st = st.patch(t.cursor(focused));
        }
        if row.dim {
            st = st.add_modifier(Modifier::DIM);
        }
        f.render_widget(Paragraph::new(Line::from(spans)).style(st), Rect::new(inner.x, y + i as u16, inner.width, 1));
    }
    // scroll hint
    let below = n.saturating_sub(offset + h);
    if below > 0 && h > 2 {
        let s = format!(" ↓ {below} more ");
        let x = inner.x + inner.width.saturating_sub(width(&s) as u16 + 1);
        f.render_widget(Paragraph::new(Span::styled(s, t.muted())), Rect::new(x, area.y + area.height - 1, inner.width.min(14), 1));
    }
}

#[derive(Clone, Copy)]
enum ListRef {
    Projects,
    Sessions,
    Ws,
    Arch,
    Jobs,
    AvProjects,
    AvSessions,
}

impl ListRef {
    fn pane(self) -> Pane {
        match self {
            ListRef::Sessions | ListRef::AvSessions => Pane::B,
            _ => Pane::A,
        }
    }
}

fn list_mut(app: &mut App, w: ListRef) -> &mut Lst {
    match w {
        ListRef::Projects => &mut app.projects,
        ListRef::Sessions => &mut app.sessions,
        ListRef::Ws => &mut app.ws,
        ListRef::Arch => &mut app.arch_list,
        ListRef::Jobs => &mut app.jobs_list,
        ListRef::AvProjects | ListRef::AvSessions => match app.stack.last_mut() {
            Some(Page::Archive(av)) => {
                if matches!(w, ListRef::AvProjects) {
                    &mut av.projects
                } else {
                    &mut av.sessions
                }
            }
            _ => &mut app.projects,
        },
    }
}

fn list_ref(app: &App, w: ListRef) -> &Lst {
    match w {
        ListRef::Projects => &app.projects,
        ListRef::Sessions => &app.sessions,
        ListRef::Ws => &app.ws,
        ListRef::Arch => &app.arch_list,
        ListRef::Jobs => &app.jobs_list,
        ListRef::AvProjects | ListRef::AvSessions => match app.stack.last() {
            Some(Page::Archive(av)) => {
                if matches!(w, ListRef::AvProjects) {
                    &av.projects
                } else {
                    &av.sessions
                }
            }
            _ => &app.projects,
        },
    }
}

fn ago(t: Option<SystemTime>) -> String {
    t.map(fmt::ago).unwrap_or_else(|| "—".into())
}

fn size_col(n: u64) -> String {
    rpad(&fmt::bytes(n), 9)
}

// ------------------------------------------------------------------ Claude projects

fn projects(f: &mut Frame, app: &mut App, r: Rect) {
    if let Some(e) = &app.scan_err {
        let p = Paragraph::new(vec![
            Line::from(Span::styled("Claude Code data not found", app.theme.warn())),
            Line::from(""),
            Line::from(e.clone()),
            Line::from(""),
            Line::from(Span::styled("Set --claude-dir or CLAUDE_CONFIG_DIR, or press ` to switch to Grok.", app.theme.muted())),
        ])
        .block(blk(&app.theme, "Projects".into(), true));
        f.render_widget(p, r);
        return;
    }
    let w = r.width;
    let (lists, details): (Rect, Option<Rect>) = if w >= 160 {
        let c = Layout::horizontal([Constraint::Min(80), Constraint::Length(38)]).split(r);
        (c[0], Some(c[1]))
    } else {
        (r, None)
    };
    let (pa, sa) = if w >= 60 {
        let c = Layout::horizontal([Constraint::Percentage(if w >= 160 { 48 } else { 45 }), Constraint::Min(20)]).split(lists);
        (Some(c[0]), c[1])
    } else {
        (None, lists)
    };
    // at 100–159 put details under sessions
    let (sa, details) = match details {
        Some(d) => (sa, Some(d)),
        None if w >= 100 && r.height >= 20 => {
            let c = Layout::vertical([Constraint::Min(6), Constraint::Length(9)]).split(sa);
            (c[0], Some(c[1]))
        }
        None => (sa, None),
    };
    let pf = app.focus == Pane::A;
    let cd = app.cleanup_days;
    let ptitle = format!("Projects ({}) · {}", app.projects.len(), app.projects.sort_label());
    let one_pane = pa.is_none();
    if let Some(pa) = pa {
        render_list(
            f,
            app,
            pa,
            ListRef::Projects,
            ptitle.clone(),
            pf,
            &|app, i, _w| project_row(app, i, cd),
            if app.scanning { "Scanning…" } else { "No projects" },
        );
    } else if pf {
        render_list(f, app, sa, ListRef::Projects, ptitle, true, &|app, i, _w| project_row(app, i, cd), "No projects");
    }
    if !one_pane || !pf {
        let stitle = format!("Sessions ({}) · {}", app.sessions.len(), app.sessions.sort_label());
        render_list(f, app, sa, ListRef::Sessions, stitle, !pf, &|app, i, _w| session_row(app, i, cd), "No sessions");
    }
    if let Some(d) = details {
        details_pane(f, app, d);
    }
}

fn project_row(app: &App, i: usize, cd: u64) -> Row {
    let t = &app.theme;
    let Some(p) = app.inv.as_ref().and_then(|inv| app.projects.ids.get(i).and_then(|&k| inv.projects.get(k))) else {
        return Row { key: String::new(), left: vec![], right: vec![], dim: false };
    };
    let mut left = vec![Span::styled(crate::util::home_short(&p.label()), if p.path.is_none() { t.muted() } else { t.fg() })];
    if p.is_missing() {
        left.push(Span::styled(format!("  {} missing", t.g.missing), t.danger()));
    } else if p.path.is_none() {
        left.push(Span::styled(format!("  {} unknown", t.g.unknown), t.warn()));
    }
    if p.has_live() {
        left.push(Span::styled(format!("  {}", t.g.live), t.ok()));
    }
    let risk = p.sessions.iter().filter(|s| risk_days(s.last_activity, cd).is_some()).count();
    if risk > 0 {
        left.push(Span::styled(format!("  {}{risk}", t.g.risk), t.warn()));
    }
    let right = vec![
        Span::styled(rpad(&p.sessions.len().to_string(), 4), t.muted()),
        Span::raw(" "),
        Span::styled(size_col(p.bytes), t.fg()),
        Span::styled(rpad(&ago(p.last_activity), 9), t.muted()),
    ];
    Row { key: p.encoded.clone(), left, right, dim: false }
}

fn session_row(app: &App, i: usize, cd: u64) -> Row {
    let t = &app.theme;
    let Some(s) = app.current_project().and_then(|p| app.sessions.ids.get(i).and_then(|&k| p.sessions.get(k))) else {
        return Row { key: String::new(), left: vec![], right: vec![], dim: false };
    };
    let title = match &s.meta {
        Some(_) => s.title(),
        None => "…".into(),
    };
    let mut left = vec![Span::styled(title, if s.meta.is_none() { t.muted() } else { t.fg() })];
    if s.live {
        left.push(Span::styled(format!("  {} live", t.g.live), t.ok()));
    }
    if let Some(d) = risk_days(s.last_activity, cd) {
        left.push(Span::styled(format!("  {} {d}d", t.g.risk), t.warn()));
    }
    if s.transcript.is_none() {
        left.push(Span::styled("  (no transcript)".to_string(), t.muted()));
    }
    let msgs = s.meta.as_ref().map(|m| format!("{}", m.user_msgs + m.assistant_msgs)).unwrap_or_default();
    let right = vec![
        Span::styled(rpad(&msgs, 5), t.muted()),
        Span::raw(" "),
        Span::styled(size_col(s.bytes), t.fg()),
        Span::styled(rpad(&ago(s.last_activity), 9), t.muted()),
    ];
    Row { key: s.id.clone(), left, right, dim: false }
}

fn kv<'a>(t: &Theme, k: &str, v: String, w: usize) -> Line<'a> {
    Line::from(vec![Span::styled(pad(k, 10), t.muted()), Span::styled(trunc(&v, w.saturating_sub(10)), t.fg())])
}

fn details_pane(f: &mut Frame, app: &App, r: Rect) {
    let t = &app.theme;
    let b = blk(t, "Details".into(), false);
    let inner = b.inner(r);
    let w = inner.width as usize;
    let mut lines: Vec<Line> = vec![];
    if app.focus == Pane::B {
        if let Some(s) = app.current_session() {
            lines.push(Line::from(Span::styled(trunc(&s.title(), w), t.bold())));
            lines.push(kv(t, "Id", s.id.clone(), w));
            if let Some(m) = &s.meta {
                if let Some(v) = m.first_ts.as_deref().and_then(fmt::parse_rfc3339) {
                    lines.push(kv(t, "Started", fmt::local_datetime(v), w));
                }
                if let Some(v) = s.last_activity {
                    lines.push(kv(t, "Last", fmt::local_datetime(v), w));
                }
                lines.push(kv(t, "Messages", format!("{} you · {} claude", m.user_msgs, m.assistant_msgs), w));
                lines.push(kv(t, "Tools", format!("{} calls · {} subagents", m.tool_uses, s.subagents), w));
                if let Some(b) = &m.git_branch {
                    lines.push(kv(t, "Branch", b.clone(), w));
                }
                if let Some(v) = &m.cc_version {
                    lines.push(kv(t, "Claude", v.clone(), w));
                }
            }
            lines.push(kv(t, "Size", fmt::bytes(s.bytes), w));
            if s.live {
                lines.push(Line::from(Span::styled(format!("{} running in Claude Code now", t.g.live), t.ok())));
            }
            if let Some(d) = risk_days(s.last_activity, app.cleanup_days) {
                lines.push(Line::from(Span::styled(format!("{} retention deletes this in ~{d}d", t.g.risk), t.warn())));
                lines.push(Line::from(Span::styled("  b backs it up now".to_string(), t.muted())));
            }
        }
    } else if let Some(p) = app.current_project() {
        lines.push(Line::from(Span::styled(trunc(&crate::util::home_short(&p.label()), w), t.bold())));
        lines.push(kv(t, "Path", p.path.clone().unwrap_or_else(|| "(unknown)".into()), w));
        lines.push(kv(t, "Dir", p.encoded.clone(), w));
        let live = p.sessions.iter().filter(|s| s.live).count();
        lines.push(kv(t, "Sessions", format!("{}{}", p.sessions.len(), if live > 0 { format!(" · {live} live") } else { String::new() }), w));
        let subs: usize = p.sessions.iter().map(|s| s.subagents as usize).sum();
        lines.push(kv(t, "Subagents", subs.to_string(), w));
        lines.push(kv(t, "Memory", format!("{} file(s)", p.memory.len()), w));
        lines.push(kv(t, "Size", fmt::bytes(p.bytes), w));
        if let Some(v) = p.last_activity {
            lines.push(kv(t, "Last", fmt::local_datetime(v), w));
        }
        if p.is_missing() {
            lines.push(Line::from(Span::styled(format!("{} folder no longer exists", t.g.missing), t.danger())));
        }
        let risk = p.sessions.iter().filter(|s| risk_days(s.last_activity, app.cleanup_days).is_some()).count();
        if risk > 0 {
            lines.push(Line::from(Span::styled(format!("{} {risk} session(s) deleted by retention within 7 days", t.g.risk), t.warn())));
        }
    }
    f.render_widget(Paragraph::new(lines).block(b), r);
}

// ------------------------------------------------------------------ overview

fn bar(t: &Theme, frac: f64, w: usize) -> Span<'static> {
    let n = ((frac.clamp(0.0, 1.0)) * w as f64).round() as usize;
    Span::styled(format!("{}{}", t.g.bar_full.repeat(n), t.g.bar_empty.repeat(w - n)), t.c(t.accent))
}

fn overview_claude(f: &mut Frame, app: &mut App, r: Rect) {
    let t = app.theme.clone();
    let b = blk(&t, format!("Claude Code · {}", crate::util::home_short(&app.root.dir.display().to_string())), true);
    let inner = b.inner(r);
    let w = inner.width as usize;
    let mut lines: Vec<Line> = vec![];
    let Some(inv) = &app.inv else {
        lines.push(Line::from(Span::styled(if app.scanning { "Scanning…".to_string() } else { app.scan_err.clone().unwrap_or_default() }, t.muted())));
        f.render_widget(Paragraph::new(lines).block(b), r);
        return;
    };
    let total = inv.total_bytes();
    let mut by_kind: std::collections::BTreeMap<&'static str, u64> = Default::default();
    for p in &inv.projects {
        for s in &p.sessions {
            for fe in s.files() {
                let k = if fe.kind.is_jsonl() { "transcripts" } else { "session files" };
                *by_kind.entry(k).or_default() += fe.size;
            }
        }
        *by_kind.entry("memory").or_default() += p.memory.iter().map(|m| m.size).sum::<u64>();
    }
    let other = total.saturating_sub(by_kind.values().sum());
    let parts = format!(
        "  {}",
        by_kind
            .iter()
            .map(|(k, v)| format!("{k} {}", fmt::bytes(*v)))
            .chain(std::iter::once(format!("other {}", fmt::bytes(other))))
            .collect::<Vec<_>>()
            .join(" · ")
    );
    lines.push(Line::from(vec![
        Span::styled("Storage  ", t.muted()),
        Span::styled(rpad(&fmt::bytes(total), 9), t.bold()),
        Span::raw("  "),
        bar(&t, by_kind.get("transcripts").copied().unwrap_or(0) as f64 / total.max(1) as f64, 24.min(w / 4)),
        Span::styled(trunc(&parts, w.saturating_sub(40)), t.muted()),
    ]));
    let missing = inv.projects.iter().filter(|p| p.is_missing()).count();
    let unknown = inv.projects.iter().filter(|p| p.path.is_none()).count();
    let live = inv.projects.iter().flat_map(|p| p.sessions.iter()).filter(|s| s.live).count();
    let subs: usize = inv.projects.iter().flat_map(|p| p.sessions.iter()).map(|s| s.subagents as usize).sum();
    lines.push(Line::from(vec![
        Span::styled("Projects ", t.muted()),
        Span::styled(inv.projects.len().to_string(), t.bold()),
        Span::styled(format!(" ({missing} missing, {unknown} unknown)"), if missing > 0 { t.warn() } else { t.muted() }),
        Span::styled(" · Sessions ", t.muted()),
        Span::styled(inv.session_count().to_string(), t.bold()),
        Span::styled(format!(" ({live} live)"), t.muted()),
        Span::styled(" · Subagents ", t.muted()),
        Span::styled(subs.to_string(), t.bold()),
    ]));
    lines.push(Line::from(""));
    // retention
    let cd = app.cleanup_days;
    let mut buckets = [0usize; 3];
    for s in inv.projects.iter().flat_map(|p| p.sessions.iter()) {
        if let Some(d) = risk_days(s.last_activity, cd) {
            buckets[if d <= 1 {
                0
            } else if d <= 3 {
                1
            } else {
                2
            }] += 1;
        }
    }
    let at_risk: usize = buckets.iter().sum();
    lines.push(Line::from(vec![Span::styled("Retention  ", t.muted()), Span::styled(format!("cleanupPeriodDays = {cd}"), t.fg())]));
    lines.push(Line::from(vec![
        Span::styled(format!("  ≤1 day {}   ", buckets[0]), if buckets[0] > 0 { t.danger() } else { t.muted() }),
        Span::styled(format!("≤3 days {}   ", buckets[1]), if buckets[1] > 0 { t.warn() } else { t.muted() }),
        Span::styled(format!("≤7 days {}", buckets[2]), if buckets[2] > 0 { t.warn() } else { t.muted() }),
    ]));
    if at_risk > 0 {
        lines.push(Line::from(Span::styled(
            format!("  {} {at_risk} session(s) will be deleted by Claude Code within 7 days. B backs up everything now.", t.g.warn),
            t.warn(),
        )));
    }
    // last backup
    let last = app.archives.iter().find(|a| a.claude);
    lines.push(Line::from(match last {
        Some(a) => vec![
            Span::styled("Last backup  ", t.muted()),
            Span::styled(a.name.clone(), t.fg()),
            Span::styled(format!(" · {} · {} · {}", a.kind, fmt::bytes(a.size), ago(a.created)), t.muted()),
        ],
        None => vec![Span::styled("Last backup  ", t.muted()), Span::styled("none yet: press B to make one".to_string(), t.warn())],
    }));
    lines.push(Line::from(""));
    // largest projects + activity sparkline
    lines.push(Line::from(Span::styled("Largest projects", t.bold())));
    let mut ps: Vec<_> = inv.projects.iter().collect();
    ps.sort_by_key(|a| std::cmp::Reverse(a.bytes));
    let maxb = ps.first().map(|p| p.bytes).unwrap_or(1).max(1);
    let lw = (w / 3).clamp(16, 40);
    for p in ps.iter().take(5) {
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(pad(&mid(&crate::util::home_short(&p.label()), lw), lw), if p.is_missing() { t.danger() } else { t.fg() }),
            Span::raw(" "),
            bar(&t, p.bytes as f64 / maxb as f64, 12),
            Span::styled(format!(" {}", fmt::bytes(p.bytes)), t.muted()),
        ]));
    }
    lines.push(Line::from(""));
    // activity: sessions per day over 90 days
    let days = (w.saturating_sub(4)).min(90);
    let now = SystemTime::now();
    let mut counts = vec![0u32; days];
    for s in inv.projects.iter().flat_map(|p| p.sessions.iter()) {
        if let Some(d) = s.last_activity.and_then(|t| now.duration_since(t).ok()) {
            let d = (d.as_secs() / 86400) as usize;
            if d < days {
                counts[days - 1 - d] += 1;
            }
        }
    }
    let mx = *counts.iter().max().unwrap_or(&1);
    let spark: String = counts.iter().map(|&c| if c == 0 { " " } else { t.g.spark[((c as usize * 7) / mx.max(1) as usize).min(7)] }).collect();
    lines.push(Line::from(vec![Span::styled(format!("Activity (sessions/day, {days}d)"), t.bold())]));
    lines.push(Line::from(vec![Span::raw("  "), Span::styled(spark, t.c(t.accent))]));
    lines.push(Line::from(""));
    let mut qa = vec![Span::styled("Quick actions  ", t.muted()), Span::styled("B", t.accent()), Span::styled(" back up all  ", t.fg())];
    if missing > 0 {
        qa.push(Span::styled("P", t.accent()));
        qa.push(Span::styled(format!(" prune missing ({missing})  "), t.fg()));
    }
    qa.push(Span::styled("v", t.accent()));
    qa.push(Span::styled(" verify last backup  ", t.fg()));
    qa.push(Span::styled("2", t.accent()));
    qa.push(Span::styled(" browse projects", t.fg()));
    lines.push(Line::from(qa));
    if !inv.unknown_top_level.is_empty() {
        lines.push(Line::from(Span::styled(
            format!("{} Unknown items in ~/.claude (not backed up by default): {}", t.g.warn, inv.unknown_top_level.join(", ")),
            t.muted(),
        )));
    }
    f.render_widget(Paragraph::new(lines).block(b), r);
}

fn overview_grok(f: &mut Frame, app: &mut App, r: Rect) {
    let t = app.theme.clone();
    let mut lines: Vec<Line> = vec![];
    let title = match &app.grok {
        Some(g) => format!("{} · {}", g.inst.app_name, crate::util::home_short(&g.inst.user_dir.display().to_string())),
        None => "Grok / Cursor".into(),
    };
    let b = blk(&t, title, true);
    match &app.grok {
        None => {
            lines.push(Line::from(Span::styled(if app.grok_loading { "Detecting…".to_string() } else { app.grok_err.clone().unwrap_or_default() }, t.muted())));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled("ccb looks for Grok first, then Cursor. Use ccb grok --user-dir to point at another folder.", t.muted())));
        }
        Some(g) => {
            let total: u64 = g.workspaces.iter().map(|w| w.bytes).sum::<u64>() + g.global_size;
            let missing = g.workspaces.iter().filter(|w| w.missing).count();
            lines.push(Line::from(vec![
                Span::styled("App       ", t.muted()),
                Span::styled(format!("{} {}", g.inst.app_name, g.version.clone().unwrap_or_default()), t.fg()),
                Span::styled(if g.running { format!("  {} running", t.g.live) } else { String::new() }, t.ok()),
            ]));
            lines.push(Line::from(vec![Span::styled("Storage   ", t.muted()), Span::styled(fmt::bytes(total), t.bold())]));
            lines.push(Line::from(vec![
                Span::styled("Global    ", t.muted()),
                Span::styled(format!("state.vscdb · {} · modified {}", fmt::bytes(g.global_size), ago(g.global_mtime)), t.fg()),
            ]));
            lines.push(Line::from(vec![
                Span::styled("Workspaces ", t.muted()),
                Span::styled(g.workspaces.len().to_string(), t.bold()),
                Span::styled(format!(" ({missing} missing)"), if missing > 0 { t.warn() } else { t.muted() }),
            ]));
            let last = app.archives.iter().find(|a| !a.claude);
            lines.push(Line::from(match last {
                Some(a) => vec![
                    Span::styled("Last backup ", t.muted()),
                    Span::styled(a.name.clone(), t.fg()),
                    Span::styled(format!(" · {}", ago(a.created)), t.muted()),
                ],
                None => vec![Span::styled("Last backup ", t.muted()), Span::styled("none yet: press B".to_string(), t.warn())],
            }));
            lines.push(Line::from(""));
            lines.push(Line::from(vec![
                Span::styled("Quick actions  ", t.muted()),
                Span::styled("B", t.accent()),
                Span::raw(" back up all  "),
                Span::styled("P", t.accent()),
                Span::raw(format!(" delete missing ({missing}) with backup  ")),
                Span::styled("2", t.accent()),
                Span::raw(" workspaces"),
            ]));
        }
    }
    f.render_widget(Paragraph::new(lines).block(b), r);
}

// ------------------------------------------------------------------ Grok

fn workspaces(f: &mut Frame, app: &mut App, r: Rect) {
    if app.grok.is_none() {
        return overview_grok(f, app, r);
    }
    let (la, da) = if r.width >= 110 {
        let c = Layout::horizontal([Constraint::Min(60), Constraint::Length(44)]).split(r);
        (c[0], Some(c[1]))
    } else {
        (r, None)
    };
    let title = format!("Workspaces ({}) · {}", app.ws.len(), app.ws.sort_label());
    render_list(
        f,
        app,
        la,
        ListRef::Ws,
        title,
        true,
        &|app, i, _| {
            let t = &app.theme;
            let g = app.grok.as_ref().unwrap();
            let Some(w) = app.ws.ids.get(i).and_then(|&k| g.workspaces.get(k)) else {
                return Row { key: String::new(), left: vec![], right: vec![], dim: false };
            };
            let mut left = vec![Span::styled(crate::util::home_short(&w.label()), t.fg())];
            if w.missing {
                left.push(Span::styled(format!("  {} missing", t.g.missing), t.danger()));
            }
            Row {
                key: w.hash.clone(),
                left,
                right: vec![Span::styled(size_col(w.bytes), t.fg()), Span::styled(rpad(&ago(w.last_used), 9), t.muted())],
                dim: false,
            }
        },
        "No workspaces",
    );
    if let Some(d) = da {
        let t = &app.theme;
        let g = app.grok.as_ref().unwrap();
        let mut lines = vec![
            Line::from(Span::styled("Global", t.bold())),
            kv(t, "Size", fmt::bytes(g.global_size), 42),
            kv(t, "Modified", ago(g.global_mtime), 42),
            Line::from(Span::styled(if g.running { format!("{} {} is running", t.g.live, g.inst.app_name) } else { String::new() }, t.ok())),
            Line::from(""),
        ];
        if let Some(w) = app.ws.current().and_then(|i| g.workspaces.get(i)) {
            lines.push(Line::from(Span::styled(trunc(&crate::util::home_short(&w.label()), 40), t.bold())));
            lines.push(kv(t, "Hash", w.hash.clone(), 42));
            lines.push(kv(t, "Size", fmt::bytes(w.bytes), 42));
            lines.push(kv(t, "Last used", w.last_used.map(fmt::local_datetime).unwrap_or_default(), 42));
            lines.push(kv(t, "Exists", if w.missing { "no".into() } else { "yes".into() }, 42));
        }
        f.render_widget(Paragraph::new(lines).block(blk(t, "Details".into(), false)), d);
    }
}

// ------------------------------------------------------------------ archives

fn archives(f: &mut Frame, app: &mut App, r: Rect) {
    let title = format!("Archives ({}) · {} · {}", app.arch_list.len(), if app.src == Src::Claude { "Claude" } else { "Grok" }, app.arch_list.sort_label());
    render_list(
        f,
        app,
        r,
        ListRef::Arch,
        title,
        true,
        &|app, i, _| {
            let t = &app.theme;
            let Some(a) = app.arch_list.ids.get(i).and_then(|&k| app.archives.get(k)) else {
                return Row { key: String::new(), left: vec![], right: vec![], dim: false };
            };
            let kind_style = match a.kind.as_str() {
                "pre-restore" | "prune" | "clean" => t.warn(),
                "full" => t.ok(),
                _ => t.info(),
            };
            Row {
                key: a.path.display().to_string(),
                left: vec![
                    Span::styled(a.name.clone(), t.fg()),
                    Span::styled(format!("  {}", a.kind), kind_style),
                    Span::styled(format!("  {} · {}", a.source, a.summary), t.muted()),
                ],
                right: vec![
                    Span::styled(pad(&a.host, 14), t.muted()),
                    Span::styled(size_col(a.size), t.fg()),
                    Span::styled(rpad(&ago(a.created), 9), t.muted()),
                ],
                dim: false,
            }
        },
        "No archives yet: press B to back up",
    );
}

fn archive_view(f: &mut Frame, app: &mut App, r: Rect) {
    let (is_claude, focus, remap, title_a) = match app.stack.last() {
        Some(Page::Archive(av)) => (
            matches!(av.data, ArchiveData::Claude(_)),
            av.focus,
            av.remap.clone(),
            match &av.data {
                ArchiveData::Claude(o) => {
                    format!("{} · {} · {} · {}", o.manifest.kind, o.manifest.host.hostname, o.manifest.created_at, fmt::bytes(o.manifest.totals.bytes))
                }
                ArchiveData::Grok(m) => format!("{} · {} · {}", m.kind.clone().unwrap_or_else(|| "1.x zip".into()), m.hostname, m.created_at),
            },
        ),
        _ => return,
    };
    let rows = Layout::vertical([Constraint::Length(if remap.is_some() { 2 } else { 1 }), Constraint::Min(4)]).split(r);
    let t = app.theme.clone();
    let mut head = vec![Line::from(vec![
        Span::styled(" ", t.muted()),
        Span::styled(title_a, t.muted()),
        Span::styled("   R restore plan · ⏎ preview · esc back", t.muted()),
    ])];
    if let Some((o, n)) = remap {
        head.push(Line::from(Span::styled(format!(" {} Archive is from home {o}; the restore plan will remap it to {n}.", t.g.warn), t.warn())));
    }
    f.render_widget(Paragraph::new(head), rows[0]);
    if !is_claude {
        render_list(
            f,
            app,
            rows[1],
            ListRef::AvProjects,
            "Workspaces in archive".into(),
            true,
            &|app, i, _| {
                let t = &app.theme;
                let Some(Page::Archive(av)) = app.stack.last() else { unreachable!() };
                let ArchiveData::Grok(m) = &av.data else { unreachable!() };
                let Some(w) = av.projects.ids.get(i).and_then(|&k| m.workspaces.get(k)) else {
                    return Row { key: String::new(), left: vec![], right: vec![], dim: false };
                };
                Row {
                    key: w.hash.clone(),
                    left: vec![Span::styled(if w.project_path.is_empty() { w.hash.clone() } else { crate::util::home_short(&w.project_path) }, t.fg())],
                    right: vec![Span::styled(size_col(w.size_bytes.max(0) as u64), t.fg())],
                    dim: false,
                }
            },
            "No workspaces",
        );
        return;
    }
    let c = Layout::horizontal([Constraint::Percentage(42), Constraint::Min(30)]).split(rows[1]);
    render_list(
        f,
        app,
        c[0],
        ListRef::AvProjects,
        "Projects in archive".into(),
        focus == Pane::A,
        &|app, i, _| {
            let t = &app.theme;
            let Some(Page::Archive(av)) = app.stack.last() else { unreachable!() };
            let ArchiveData::Claude(o) = &av.data else { unreachable!() };
            let Some(p) = av.projects.ids.get(i).and_then(|&k| o.manifest.projects.get(k)) else {
                return Row { key: String::new(), left: vec![], right: vec![], dim: false };
            };
            let new = p.sessions.iter().filter(|s| av.badges.get(&s.id) == Some(&Badge::New)).count();
            let mut left = vec![Span::styled(crate::util::home_short(p.path.as_deref().unwrap_or(&p.encoded)), t.fg())];
            if new > 0 {
                left.push(Span::styled(format!("  +{new} new"), t.ok()));
            }
            Row {
                key: p.encoded.clone(),
                left,
                right: vec![Span::styled(rpad(&p.sessions.len().to_string(), 4), t.muted()), Span::raw(" "), Span::styled(size_col(p.bytes), t.fg())],
                dim: false,
            }
        },
        "Empty archive",
    );
    render_list(
        f,
        app,
        c[1],
        ListRef::AvSessions,
        "Sessions".into(),
        focus == Pane::B,
        &|app, i, _| {
            let t = &app.theme;
            let Some(Page::Archive(av)) = app.stack.last() else { unreachable!() };
            let ArchiveData::Claude(o) = &av.data else { unreachable!() };
            let Some(p) = av.projects.current().and_then(|k| o.manifest.projects.get(k)) else {
                return Row { key: String::new(), left: vec![], right: vec![], dim: false };
            };
            let Some(s) = av.sessions.ids.get(i).and_then(|&k| p.sessions.get(k)) else {
                return Row { key: String::new(), left: vec![], right: vec![], dim: false };
            };
            let badge = av.badges.get(&s.id).copied();
            let bst = match badge {
                Some(Badge::New) => t.ok(),
                Some(Badge::Newer) => t.info(),
                Some(Badge::Same) => t.muted(),
                _ => t.warn(),
            };
            let last = s.last_ts.as_deref().and_then(fmt::parse_rfc3339);
            Row {
                key: s.id.clone(),
                left: vec![Span::styled(s.title.clone().unwrap_or_else(|| "(untitled)".into()), t.fg())],
                right: vec![
                    Span::styled(pad(badge.map(|b| b.label()).unwrap_or(""), 10), bst),
                    Span::styled(size_col(s.bytes), t.fg()),
                    Span::styled(rpad(&ago(last), 9), t.muted()),
                ],
                dim: badge == Some(Badge::Same),
            }
        },
        "No sessions",
    );
}

fn plan_view(f: &mut Frame, app: &mut App, r: Rect) {
    let t = app.theme.clone();
    let Some(Page::Plan(pv)) = app.stack.last_mut() else { return };
    let b = blk(&t, "Restore plan".into(), true);
    let inner = b.inner(r);
    f.render_widget(b, r);
    let mut lines: Vec<Line> = vec![];
    if pv.loading {
        lines.push(Line::from(Span::styled("Planning…", t.muted())));
    }
    if let Some(e) = &pv.error {
        lines.push(Line::from(Span::styled(e.clone(), t.danger())));
    }
    if let Some(p) = &pv.claude {
        let mode = format!("{:?}", p.mode).to_lowercase();
        lines.push(Line::from(vec![
            Span::styled("Mode ", t.muted()),
            Span::styled(mode, t.accent()),
            Span::styled(" (m)   Conflicts ", t.muted()),
            Span::styled(format!("{:?}", pv.req.on_conflict).to_lowercase(), t.accent()),
            Span::styled(" (c)   Remap ", t.muted()),
            Span::styled(
                if p.remaps.is_empty() { "off".to_string() } else { p.remaps.iter().map(|(a, b)| format!("{a} → {b}")).collect::<Vec<_>>().join(", ") },
                t.accent(),
            ),
            Span::styled(" (M)   Safety archive ", t.muted()),
            Span::styled(if pv.req.no_safety { "off" } else { "on" }.to_string(), t.ok()),
        ]));
        lines.push(Line::from(vec![
            Span::styled("Into ", t.muted()),
            Span::styled(crate::util::home_short(&p.target_root.display().to_string()), t.fg()),
            Span::styled(format!("   from {}", p.archive.file_name().unwrap_or_default().to_string_lossy()), t.muted()),
        ]));
        let summary: Vec<String> = p.counts.iter().map(|(k, v)| format!("{v} {k}")).collect();
        lines.push(Line::from(vec![Span::styled(summary.join(" · "), t.bold()), Span::styled(format!("   writes {}", fmt::bytes(p.write_bytes)), t.muted())]));
        for w in &p.warnings {
            lines.push(Line::from(Span::styled(format!("{} {w}", t.g.warn), t.warn())));
        }
        if p.at_risk > 0 {
            lines.push(Line::from(Span::styled(
                format!("{} {} restored session(s) are older than cleanupPeriodDays; mtime is refreshed so Claude Code keeps them", t.g.risk, p.at_risk),
                t.info(),
            )));
        }
        lines.push(Line::from(""));
        let head = lines.len();
        let rows: Vec<&ccb_claude::restore::PlanRow> =
            p.rows.iter().filter(|r| pv.show_identical || r.action != ccb_claude::restore::Action::Identical).collect();
        let h = (inner.height as usize).saturating_sub(head + 1);
        pv.offset = pv.offset.min(rows.len().saturating_sub(h));
        for row in rows.iter().skip(pv.offset).take(h) {
            use ccb_claude::restore::Action as A;
            let st = match row.action {
                A::Add | A::Extend | A::MergeHistory => t.ok(),
                A::Overwrite | A::KeepBoth => t.warn(),
                A::Delete | A::Conflict => t.danger(),
                _ => t.muted(),
            };
            lines.push(Line::from(vec![
                Span::styled(pad(row.action.label(), 12), st),
                Span::styled(rpad(&fmt::bytes(row.size), 9), t.muted()),
                Span::raw("  "),
                Span::styled(mid(&row.target_rel, (inner.width as usize).saturating_sub(40)), t.fg()),
                Span::styled(if row.note.is_empty() { String::new() } else { format!("  {}", row.note) }, t.muted()),
            ]));
        }
        if rows.len() > pv.offset + h {
            lines.push(Line::from(Span::styled(format!("↓ {} more", rows.len() - pv.offset - h), t.muted())));
        }
    }
    if let Some(g) = &pv.grok {
        lines.push(Line::from(vec![Span::styled("Grok / Cursor restore · overwrite only (1.x semantics)", t.bold())]));
        if g.running {
            lines.push(Line::from(Span::styled(format!("{} The app is running. Quit it before restoring.", t.g.warn), t.warn())));
        }
        for x in &g.targets {
            lines.push(Line::from(vec![
                Span::styled(pad(if x.exists { "overwrite" } else { "add" }, 12), if x.exists { t.warn() } else { t.ok() }),
                Span::styled(rpad(&fmt::bytes(x.size.max(0) as u64), 9), t.muted()),
                Span::raw("  "),
                Span::styled(x.label.clone(), t.fg()),
            ]));
        }
        if !g.wal.is_empty() {
            lines.push(Line::from(Span::styled(format!("{} stale WAL/SHM file(s) will be moved aside", g.wal.len()), t.muted())));
        }
    }
    f.render_widget(Paragraph::new(lines), inner);
}

// ------------------------------------------------------------------ jobs

fn jobs(f: &mut Frame, app: &mut App, r: Rect) {
    let c = Layout::vertical([Constraint::Percentage(55), Constraint::Min(4)]).split(r);
    render_list(
        f,
        app,
        c[0],
        ListRef::Jobs,
        format!("Jobs ({})", app.jobs.len()),
        true,
        &|app, i, w| {
            let t = &app.theme;
            let Some(j) = app.jobs_list.ids.get(i).and_then(|&k| app.jobs.get(k)) else {
                return Row { key: String::new(), left: vec![], right: vec![], dim: false };
            };
            let (st, s) = match j.state {
                JobState::Running => (t.warn(), "running"),
                JobState::Done => (t.ok(), "done"),
                JobState::Failed => (t.danger(), "failed"),
                JobState::Cancelled => (t.muted(), "cancelled"),
            };
            let el = j.ended.unwrap_or_else(std::time::Instant::now).duration_since(j.started);
            let mut right = vec![];
            if j.state == JobState::Running && j.total > 0 {
                let frac = j.done as f64 / j.total as f64;
                right.push(bar(t, frac, 16.min(w / 5)));
                let rate = j.done as f64 / el.as_secs_f64().max(0.001);
                right.push(Span::styled(format!(" {:>3}% {}/s ", (frac * 100.0) as u32, fmt::bytes(rate as u64)), t.muted()));
            }
            right.push(Span::styled(rpad(&fmt::duration_short(el), 7), t.muted()));
            Row {
                key: j.id.to_string(),
                left: vec![
                    Span::styled(format!("{:<8}", j.kind), t.bold()),
                    Span::styled(format!(" {:<10}", s), st),
                    Span::styled(format!(" {}", j.target), t.fg()),
                    Span::styled(format!("  {}", j.stage), t.muted()),
                ],
                right,
                dim: false,
            }
        },
        "No jobs yet. Backups, restores, deletes and verifies run here.",
    );
    let t = app.theme.clone();
    let mut lines: Vec<Line> = vec![];
    if let Some(j) = app.jobs_list.current().and_then(|i| app.jobs.get(i)) {
        if !j.label.is_empty() && j.state == JobState::Running {
            lines.push(Line::from(Span::styled(trunc(&j.label, c[1].width as usize - 4), t.muted())));
        }
        for l in j.log.iter().rev().take(c[1].height as usize).rev() {
            let st = if l.starts_with("error") {
                t.danger()
            } else if l.starts_with("warning") {
                t.warn()
            } else {
                t.fg()
            };
            lines.push(Line::from(Span::styled(l.clone(), st)));
        }
        if j.state == JobState::Running {
            lines.push(Line::from(Span::styled("x cancels (a cancelled restore or delete rolls back)", t.muted())));
        }
    }
    f.render_widget(Paragraph::new(lines).block(blk(&t, "Log".into(), false)), c[1]);
}

// ------------------------------------------------------------------ viewer

fn viewer(f: &mut Frame, app: &mut App, r: Rect) {
    let t = app.theme.clone();
    let Some(Page::Viewer(v)) = app.stack.last_mut() else { return };
    let show_outline = v.show_outline && r.width >= 100;
    let (oa, ma) = if show_outline {
        let c = Layout::horizontal([Constraint::Length(30), Constraint::Min(40)]).split(r);
        (Some(c[0]), c[1])
    } else {
        (None, r)
    };
    let b = blk(
        &t,
        if v.searching || !v.search.is_empty() {
            format!("/{}{}  {} match(es)", v.search, if v.searching { "▏" } else { "" }, v.matches.len())
        } else {
            String::new()
        },
        true,
    );
    let inner = b.inner(ma);
    f.render_widget(b, ma);
    app.rects.viewer = Some(inner);
    let w = inner.width.saturating_sub(1);
    if v.msgs.is_some() && v.laid_width != w {
        v.relayout(w, &t);
    }
    v.height = inner.height as usize;
    v.clamp();
    if let Some(e) = &v.error {
        f.render_widget(Paragraph::new(Span::styled(format!("Cannot read transcript: {e}"), t.danger())), inner);
        return;
    }
    if v.msgs.is_none() {
        f.render_widget(Paragraph::new(Span::styled("Loading…", t.muted())), inner);
        return;
    }
    let q = v.search.to_lowercase();
    let lines: Vec<Line> = v
        .lines
        .iter()
        .enumerate()
        .skip(v.offset)
        .take(inner.height as usize)
        .map(|(i, l)| {
            let mut line = l.line.clone();
            if i == v.cursor {
                line = line.patch_style(t.cursor(false));
            } else if !q.is_empty() && v.matches.binary_search(&i).is_ok() {
                line = line.patch_style(if t.mono { Style::default().add_modifier(Modifier::UNDERLINED) } else { Style::default().bg(t.sel_bg) });
            }
            line
        })
        .collect();
    f.render_widget(Paragraph::new(lines), inner);
    // scrollbar position
    if v.lines.len() > inner.height as usize {
        let pos = (v.offset * inner.height as usize / v.lines.len().max(1)) as u16;
        f.render_widget(Paragraph::new(Span::styled("┃", t.c(t.panel))), Rect::new(inner.x + inner.width - 1, inner.y + pos.min(inner.height - 1), 1, 1));
    }
    if let Some(oa) = oa {
        let outline = v.outline();
        let b = blk(&t, format!("Outline ({})", outline.len()), false);
        let oi = b.inner(oa);
        f.render_widget(b, oa);
        let cur = outline.iter().rposition(|(i, _, _)| *i <= v.cursor).unwrap_or(0);
        let start = cur.saturating_sub(oi.height as usize / 2);
        let ls: Vec<Line> = outline
            .iter()
            .enumerate()
            .skip(start)
            .take(oi.height as usize)
            .map(|(k, (_, time, text))| {
                let s = format!("{} {}", time, text);
                Line::from(vec![
                    Span::styled(if k == cur { t.g.focus } else { " " }.to_string(), t.accent()),
                    Span::styled(trunc(&s, oi.width as usize - 1), if k == cur { t.bold() } else { t.muted() }),
                ])
            })
            .collect();
        f.render_widget(Paragraph::new(ls), oi);
    }
}

// ------------------------------------------------------------------ footer + overlays

fn footer(f: &mut Frame, app: &App, r: Rect) {
    let t = &app.theme;
    if let Some((msg, at, lvl)) = &app.toast {
        if at.elapsed().as_secs() < 4 {
            let st = match lvl {
                Level::Ok => t.ok(),
                Level::Warn => t.warn(),
                Level::Err => t.danger(),
                Level::Info => t.info(),
            };
            f.render_widget(Paragraph::new(Span::styled(format!(" {msg}"), st.add_modifier(Modifier::BOLD))), r);
            return;
        }
    }
    let mut spans: Vec<Span> = vec![];
    // selection summary
    let sel = match (app.stack.last(), app.screen, app.src) {
        (None, Screen::Projects, Src::Claude) => {
            let l = if app.focus == Pane::A { &app.projects } else { &app.sessions };
            Some((l.selected.len(), l.hidden_selected))
        }
        (None, Screen::Projects, Src::Grok) => Some((app.ws.selected.len(), app.ws.hidden_selected)),
        _ => None,
    };
    if let Some((n, hidden)) = sel {
        if n > 0 {
            spans.push(Span::styled(format!(" {n} selected{} ", if hidden > 0 { format!(" · {hidden} hidden by filter") } else { String::new() }), t.accent()));
            spans.push(Span::styled(t.g.sep.to_string(), t.muted()));
        }
    }
    let hints: &[(&str, &str)] = match (app.stack.last(), app.screen, app.src) {
        (Some(Page::Viewer(_)), _, _) => &[
            ("]/[", "prompt"),
            ("space", "expand"),
            ("T", "thinking"),
            ("/", "search"),
            ("n/N", "match"),
            ("e", "export"),
            ("o", "resume"),
            ("E", "pager"),
            ("F", "follow"),
            ("esc", "back"),
        ],
        (Some(Page::Archive(_)), _, _) => &[("⏎", "open"), ("space", "select"), ("R", "restore plan"), ("/", "filter"), ("tab", "pane"), ("esc", "back")],
        (Some(Page::Plan(_)), _, _) => &[("⏎", "restore"), ("m", "mode"), ("c", "conflicts"), ("M", "remap"), ("i", "identical"), ("esc", "cancel")],
        (None, Screen::Projects, Src::Claude) => &[
            ("⏎", "open"),
            ("space", "select"),
            ("/", "filter"),
            ("s/t/p/c", "sort"),
            ("b", "backup"),
            ("d", "delete"),
            ("o", "resume"),
            (".", "actions"),
            ("?", "help"),
            ("q", "quit"),
        ],
        (None, Screen::Projects, Src::Grok) => {
            &[("space", "select"), ("/", "filter"), ("b", "backup"), ("d", "delete"), ("f", "reveal"), ("`", "Claude"), ("?", "help"), ("q", "quit")]
        }
        (None, Screen::Archives, _) => {
            &[("⏎", "contents"), ("R", "restore"), ("v", "verify"), ("d", "delete file"), ("y", "copy path"), ("?", "help"), ("q", "quit")]
        }
        (None, Screen::Jobs, _) => &[("x", "cancel"), ("u", "undo"), ("?", "help"), ("q", "quit")],
        (None, Screen::Overview, _) => {
            &[("B", "back up all"), ("P", "prune missing"), ("v", "verify"), ("2", "projects"), ("`", "source"), ("?", "help"), ("q", "quit")]
        }
    };
    for (k, l) in hints {
        spans.push(Span::styled(format!(" {k}"), t.accent()));
        spans.push(Span::styled(format!(" {l} "), t.muted()));
    }
    if app.last_undo.is_some() && !hints.iter().any(|h| h.0 == "u") {
        spans.push(Span::styled(" u", t.accent()));
        spans.push(Span::styled(" undo ", t.muted()));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), r);
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width.saturating_sub(2));
    let h = h.min(area.height.saturating_sub(2));
    Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h)
}

fn overlay(f: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme.clone();
    match &app.overlay {
        Overlay::None => {}
        Overlay::Error(e) => {
            let lines: Vec<Line> =
                e.lines().map(|l| Line::from(l.to_string())).chain([Line::from(""), Line::from(Span::styled("any key to close", t.muted()))]).collect();
            let r = centered(area, 80, lines.len() as u16 + 2);
            f.render_widget(Clear, r);
            f.render_widget(
                Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }).block(blk(&t, "Error".into(), true).border_style(t.danger())),
                r,
            );
        }
        Overlay::Help { scroll } => {
            let mut lines: Vec<Line> = vec![];
            for sec in HELP {
                lines.push(Line::from(Span::styled(sec.0.to_string(), t.accent())));
                for (k, d) in sec.1 {
                    lines.push(Line::from(vec![Span::styled(format!("  {:<14}", k), t.bold()), Span::styled(d.to_string(), t.fg())]));
                }
                lines.push(Line::from(""));
            }
            lines.push(Line::from(Span::styled(format!("ccb {} · {} · theme {}", ccb_core::VERSION, ccb_core::PRODUCT, t.name), t.muted())));
            let r = centered(area, 76, area.height - 4);
            let s = (*scroll).min(lines.len().saturating_sub(r.height as usize - 2));
            f.render_widget(Clear, r);
            f.render_widget(Paragraph::new(lines).scroll((s as u16, 0)).block(blk(&t, "Help · esc closes · j/k scroll".into(), true)), r);
        }
        Overlay::Palette { q, cur } => {
            let items = palette_items(q);
            let r = centered(area, 70, 18);
            f.render_widget(Clear, r);
            let b = blk(&t, "Command palette".into(), true);
            let inner = b.inner(r);
            f.render_widget(b, r);
            let mut lines = vec![Line::from(vec![Span::styled(": ", t.accent()), Span::styled(format!("{q}▏"), t.bold())]), Line::from("")];
            let h = inner.height as usize - 2;
            let start = cur.saturating_sub(h.saturating_sub(1));
            for (i, a) in items.iter().enumerate().skip(start).take(h) {
                let (_, key, label) = ACTIONS.iter().find(|x| x.0 == *a).unwrap();
                let st = if i == *cur { t.cursor(true) } else { Style::default() };
                lines.push(Line::from(vec![Span::styled(pad(label, inner.width as usize - 16), t.fg()), Span::styled(rpad(key, 14), t.muted())]).style(st));
            }
            f.render_widget(Paragraph::new(lines), inner);
        }
        Overlay::Menu { items, cur } => {
            let r = centered(area, 46, items.len() as u16 + 2);
            f.render_widget(Clear, r);
            let lines: Vec<Line> = items
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    let (_, key, label) = ACTIONS.iter().find(|x| x.0 == *a).unwrap();
                    Line::from(vec![Span::styled(pad(label, 34), t.fg()), Span::styled(rpad(key, 8), t.muted())]).style(if i == *cur {
                        t.cursor(true)
                    } else {
                        Style::default()
                    })
                })
                .collect();
            f.render_widget(Paragraph::new(lines).block(blk(&t, "Actions".into(), true)), r);
        }
        Overlay::Confirm(c) => {
            let mut lines: Vec<Line> = vec![Line::from("")];
            for (l, lvl) in &c.lines {
                let st = match lvl {
                    Level::Ok => t.ok(),
                    Level::Warn => t.warn(),
                    Level::Err => t.danger().add_modifier(Modifier::BOLD),
                    Level::Info => t.fg(),
                };
                lines.push(Line::from(Span::styled(format!(" {l}"), st)));
            }
            lines.push(Line::from(""));
            if let Some(n) = &c.need {
                let ok = c.typed.trim() == n;
                lines.push(Line::from(vec![
                    Span::styled(format!(" Type {n} to confirm: "), t.warn()),
                    Span::styled(format!("{}▏", c.typed), if ok { t.ok() } else { t.bold() }),
                ]));
                lines.push(Line::from(Span::styled(" ⏎ confirm · esc cancel", t.muted())));
            }
            let h = lines.len() as u16 + 4;
            let wmax = c.lines.iter().map(|l| width(&l.0)).max().unwrap_or(30).max(width(&c.title)) as u16 + 6;
            let r = centered(area, wmax.clamp(50, 100), h);
            f.render_widget(Clear, r);
            let b = blk(&t, c.title.clone(), true).border_style(if c.danger { t.danger() } else { t.border(true) });
            let inner = b.inner(r);
            f.render_widget(b, r);
            f.render_widget(
                Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }),
                Rect::new(inner.x, inner.y, inner.width, inner.height.saturating_sub(1)),
            );
            if c.need.is_none() {
                let yes = format!("[ y {} ]", c.yes);
                let no = "[ n Cancel ]".to_string();
                let y = inner.y + inner.height - 1;
                let x_yes = inner.x + inner.width.saturating_sub(width(&yes) as u16 + width(&no) as u16 + 3);
                let x_no = x_yes + width(&yes) as u16 + 2;
                let yes_style = if c.danger { t.danger() } else { t.ok() };
                let foc = |on: bool| if on { Modifier::REVERSED | Modifier::BOLD } else { Modifier::empty() };
                f.render_widget(
                    Paragraph::new(Span::styled(yes.clone(), yes_style.add_modifier(foc(c.focus_yes)))),
                    Rect::new(x_yes, y, width(&yes) as u16, 1),
                );
                f.render_widget(Paragraph::new(Span::styled(no.clone(), t.fg().add_modifier(foc(!c.focus_yes)))), Rect::new(x_no, y, width(&no) as u16, 1));
                app.rects.confirm_yes = Some(Rect::new(x_yes, y, width(&yes) as u16, 1));
                app.rects.confirm_no = Some(Rect::new(x_no, y, width(&no) as u16, 1));
            }
        }
    }
}

const HELP: &[(&str, &[(&str, &str)])] = &[
    (
        "Navigate",
        &[
            ("1 2 3 4", "Overview · Projects · Archives · Jobs"),
            ("` / Ctrl-T", "switch source: Claude Code ↔ Grok/Cursor"),
            ("j/k ↑/↓", "move"),
            ("g/G Home/End", "top / bottom"),
            ("Ctrl-D/U PgDn/PgUp", "half page / page"),
            ("⏎ l →", "open"),
            ("esc h ←", "back"),
            ("tab", "next pane"),
        ],
    ),
    (
        "Select, filter, sort",
        &[
            ("space", "toggle selection"),
            ("a / A", "select all visible / clear"),
            ("/", "fuzzy filter (!missing !live !risk)"),
            ("s t p c", "sort by size / last activity / name / created (again reverses)"),
        ],
    ),
    (
        "Act",
        &[
            ("b / B", "back up selection / everything"),
            ("d", "delete selection, backing up first"),
            ("D", "delete WITHOUT backup (type to confirm)"),
            ("u", "undo the last delete or restore"),
            ("R", "restore plan (archives)"),
            ("v", "verify archive"),
            ("P", "prune projects whose folder is gone"),
            ("o", "resume session in Claude Code"),
            ("e / E", "export Markdown / open in $PAGER"),
            ("f", "reveal in Finder / file manager"),
            ("y / Y", "copy id / path (OSC 52)"),
            ("r", "rescan"),
            (". or right-click", "action menu"),
            (": or Ctrl-P", "command palette"),
            ("x", "cancel job (Jobs)"),
        ],
    ),
    (
        "Transcript viewer",
        &[
            ("] / [", "next / previous prompt"),
            ("space ⏎", "expand tool output"),
            ("T", "show thinking"),
            ("O", "outline pane"),
            ("F", "follow a live session"),
            ("/ n N", "search, next, previous"),
        ],
    ),
    (
        "Restore plan",
        &[
            ("m", "mode: merge → overwrite → mirror"),
            ("c", "conflicts: skip → keep both → overwrite"),
            ("M", "remap home folder"),
            ("i", "show identical files"),
            ("⏎", "confirm"),
        ],
    ),
    (
        "Safety",
        &[
            ("", "Live sessions are never modified. Every destructive action backs up first unless you use D."),
            ("", "Restores create a safety archive; u undoes. Quitting cancels jobs, which roll back."),
        ],
    ),
];
