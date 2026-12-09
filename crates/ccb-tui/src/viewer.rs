//! Transcript viewer: layout of a parsed session into styled lines.

use crate::theme::Theme;
use crate::util::{trunc, width, wrap};
use ccb_claude::transcript::{Block, Msg, Role};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use std::collections::HashSet;

pub struct VLine {
    pub line: Line<'static>,
    pub plain: String,
    pub msg: usize,
    /// (msg, block) for expandable rows.
    pub anchor: Option<(usize, usize)>,
    pub prompt: bool,
}

pub struct Viewer {
    pub title: String,
    pub sid: String,
    pub project_path: Option<String>,
    pub live: bool,
    pub archive: Option<String>,
    pub gen: u64,
    pub msgs: Option<Vec<Msg>>,
    pub error: Option<String>,
    pub show_thinking: bool,
    pub expanded: HashSet<(usize, usize)>,
    pub lines: Vec<VLine>,
    pub laid_width: u16,
    pub cursor: usize,
    pub offset: usize,
    pub height: usize,
    pub search: String,
    pub searching: bool,
    pub matches: Vec<usize>,
    pub match_i: usize,
    pub show_outline: bool,
    pub follow: bool,
    pub source: Option<crate::data::TranscriptSrcKey>,
}

impl Viewer {
    pub fn new(title: String, sid: String, project_path: Option<String>, live: bool, archive: Option<String>, gen: u64) -> Self {
        Viewer {
            title,
            sid,
            project_path,
            live,
            archive,
            gen,
            msgs: None,
            error: None,
            show_thinking: false,
            expanded: HashSet::new(),
            lines: vec![],
            laid_width: 0,
            cursor: 0,
            offset: 0,
            height: 10,
            search: String::new(),
            searching: false,
            matches: vec![],
            match_i: 0,
            show_outline: true,
            follow: false,
            source: None,
        }
    }

    pub fn outline(&self) -> Vec<(usize, String, String)> {
        self.lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.prompt)
            .map(|(i, l)| {
                let text = self.lines.get(i + 1).map(|n| n.plain.trim().to_string()).unwrap_or_default();
                let time = l.plain.split_whitespace().last().unwrap_or("").to_string();
                (i, time, text)
            })
            .collect()
    }

    pub fn relayout(&mut self, w: u16, t: &Theme) {
        let anchor_msg = self.lines.get(self.cursor).map(|l| l.msg);
        self.lines = match &self.msgs {
            Some(m) => layout(m, w as usize, t, self.show_thinking, &self.expanded),
            None => vec![],
        };
        self.laid_width = w;
        if let Some(m) = anchor_msg {
            if let Some(i) = self.lines.iter().position(|l| l.msg >= m) {
                self.cursor = i;
            }
        }
        if self.follow {
            self.cursor = self.lines.len().saturating_sub(1);
        }
        self.recompute_search();
        self.clamp();
    }

    pub fn clamp(&mut self) {
        let n = self.lines.len();
        if n == 0 {
            self.cursor = 0;
            self.offset = 0;
            return;
        }
        self.cursor = self.cursor.min(n - 1);
        let h = self.height.max(1);
        if self.cursor < self.offset {
            self.offset = self.cursor;
        } else if self.cursor >= self.offset + h {
            self.offset = self.cursor + 1 - h;
        }
    }

    pub fn move_by(&mut self, d: isize) {
        self.cursor = (self.cursor as isize + d).clamp(0, self.lines.len().saturating_sub(1) as isize) as usize;
        self.clamp();
    }

    pub fn jump_prompt(&mut self, fwd: bool) {
        let ps: Vec<usize> = self.lines.iter().enumerate().filter(|(_, l)| l.prompt).map(|(i, _)| i).collect();
        let next = if fwd { ps.iter().find(|&&i| i > self.cursor) } else { ps.iter().rev().find(|&&i| i < self.cursor) };
        if let Some(&i) = next {
            self.cursor = i;
            self.offset = i;
            self.clamp();
        }
    }

    pub fn toggle_expand(&mut self, t: &Theme) -> bool {
        // find the nearest anchor at or above the cursor within the same block
        let mut i = self.cursor;
        loop {
            if let Some(a) = self.lines.get(i).and_then(|l| l.anchor) {
                if !self.expanded.remove(&a) {
                    self.expanded.insert(a);
                }
                self.cursor = i;
                let w = self.laid_width;
                self.relayout(w, t);
                return true;
            }
            if i == 0 || self.cursor - i > 60 {
                return false;
            }
            i -= 1;
        }
    }

    pub fn recompute_search(&mut self) {
        self.matches.clear();
        if self.search.is_empty() {
            return;
        }
        let q = self.search.to_lowercase();
        for (i, l) in self.lines.iter().enumerate() {
            if l.plain.to_lowercase().contains(&q) {
                self.matches.push(i);
            }
        }
        self.match_i = self.matches.iter().position(|&m| m >= self.cursor).unwrap_or(0);
    }

    pub fn next_match(&mut self, fwd: bool) {
        if self.matches.is_empty() {
            return;
        }
        let n = self.matches.len();
        self.match_i = if fwd { (self.match_i + 1) % n } else { (self.match_i + n - 1) % n };
        self.cursor = self.matches[self.match_i];
        self.offset = self.cursor.saturating_sub(self.height / 3);
        self.clamp();
    }

    pub fn goto_first_match(&mut self) {
        self.recompute_search();
        if let Some(&m) = self.matches.get(self.match_i) {
            self.cursor = m;
            self.offset = m.saturating_sub(self.height / 3);
            self.clamp();
        }
    }
}

fn local_hm(ts: &Option<String>) -> String {
    ts.as_deref()
        .and_then(ccb_core::fmt::parse_rfc3339)
        .map(|t| {
            let s = ccb_core::fmt::local_datetime(t);
            s.split(' ').nth(1).unwrap_or("").to_string()
        })
        .unwrap_or_default()
}

fn push(out: &mut Vec<VLine>, msg: usize, spans: Vec<Span<'static>>, anchor: Option<(usize, usize)>, prompt: bool) {
    let plain: String = spans.iter().map(|s| s.content.as_ref()).collect();
    out.push(VLine { line: Line::from(spans), plain, msg, anchor, prompt });
}

/// Inline markdown → styled segments (`code`, **bold**).
fn inline(text: &str, base: Style, t: &Theme) -> Vec<(String, Style)> {
    let mut out: Vec<(String, Style)> = Vec::new();
    let mut cur = String::new();
    let mut code = false;
    let mut bold = false;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let style = |code: bool, bold: bool| {
        let mut s = base;
        if code {
            s = t.c(t.matchc).patch(Style::default());
            if !t.mono {
                s = s.bg(t.code_bg);
            }
        }
        if bold {
            s = s.add_modifier(Modifier::BOLD);
        }
        s
    };
    while i < chars.len() {
        let c = chars[i];
        if c == '`' {
            if !cur.is_empty() {
                out.push((std::mem::take(&mut cur), style(code, bold)));
            }
            code = !code;
            i += 1;
            continue;
        }
        if !code && c == '*' && chars.get(i + 1) == Some(&'*') {
            if !cur.is_empty() {
                out.push((std::mem::take(&mut cur), style(code, bold)));
            }
            bold = !bold;
            i += 2;
            continue;
        }
        cur.push(c);
        i += 1;
    }
    if !cur.is_empty() {
        out.push((cur, style(code, bold)));
    }
    out
}

/// Wrap styled segments to width, returning lines of spans.
fn wrap_segments(segs: Vec<(String, Style)>, w: usize) -> Vec<Vec<Span<'static>>> {
    let w = w.max(8);
    let mut lines: Vec<Vec<Span<'static>>> = vec![vec![]];
    let mut lw = 0usize;
    for (text, st) in segs {
        for (k, word) in text.split(' ').enumerate() {
            let mut word = word.to_string();
            let need_space = k > 0;
            let ww = width(&word);
            if need_space {
                if lw + 1 + ww > w && lw > 0 {
                    lines.push(vec![]);
                    lw = 0;
                } else {
                    lines.last_mut().unwrap().push(Span::styled(" ".to_string(), st));
                    lw += 1;
                }
            } else if lw + ww > w && lw > 0 {
                lines.push(vec![]);
                lw = 0;
            }
            while width(&word) > w {
                let cut: String = trunc_raw(&word, w - lw.min(w - 1));
                let rest = word[cut.len()..].to_string();
                lines.last_mut().unwrap().push(Span::styled(cut, st));
                lines.push(vec![]);
                lw = 0;
                word = rest;
            }
            lw += width(&word);
            lines.last_mut().unwrap().push(Span::styled(word, st));
        }
    }
    lines
}

fn trunc_raw(s: &str, w: usize) -> String {
    let mut out = String::new();
    let mut n = 0;
    for c in s.chars() {
        let cw = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        if n + cw > w {
            break;
        }
        out.push(c);
        n += cw;
    }
    if out.is_empty() {
        s.chars().next().map(|c| c.to_string()).unwrap_or_default()
    } else {
        out
    }
}

fn markdown(out: &mut Vec<VLine>, msg: usize, text: &str, indent: usize, w: usize, base: Style, t: &Theme) {
    let pad = " ".repeat(indent);
    let avail = w.saturating_sub(indent + 1).max(10);
    let mut fence = false;
    for raw in text.lines() {
        let l = raw.trim_end();
        if l.trim_start().starts_with("```") {
            fence = !fence;
            let lang = l.trim_start().trim_start_matches('`');
            push(out, msg, vec![Span::raw(pad.clone()), Span::styled(if fence { format!("┌ {lang}") } else { "└".into() }, t.muted())], None, false);
            continue;
        }
        if fence {
            let st = if l.starts_with('+') && !l.starts_with("+++") {
                t.c(t.add)
            } else if l.starts_with('-') && !l.starts_with("---") {
                t.c(t.del)
            } else if l.starts_with("@@") {
                t.info()
            } else {
                t.c(t.fg)
            };
            push(
                out,
                msg,
                vec![Span::raw(pad.clone()), Span::styled("│ ", t.muted()), Span::styled(trunc(&l.replace('\t', "    "), avail - 2), st)],
                None,
                false,
            );
            continue;
        }
        let trimmed = l.trim_start();
        if trimmed.starts_with('#') {
            let h = trimmed.trim_start_matches('#').trim();
            for seg in wrap(h, avail) {
                push(out, msg, vec![Span::raw(pad.clone()), Span::styled(seg, t.accent())], None, false);
            }
            continue;
        }
        let (bullet, body) = if let Some(b) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            ("• ".to_string(), b)
        } else if let Some(pos) = trimmed.find(". ").filter(|&p| p <= 3 && trimmed[..p].chars().all(|c| c.is_ascii_digit()) && p > 0) {
            (format!("{} ", &trimmed[..pos + 1]), &trimmed[pos + 2..])
        } else if let Some(q) = trimmed.strip_prefix("> ") {
            ("│ ".to_string(), q)
        } else {
            (String::new(), trimmed)
        };
        let lead = l.len() - trimmed.len();
        let extra = " ".repeat(lead.min(8));
        let quote = bullet == "│ ";
        let bstyle = if quote { t.muted() } else { base };
        let hang = width(&bullet) + extra.len();
        let segs = inline(body, bstyle, t);
        let wrapped = wrap_segments(segs, avail.saturating_sub(hang));
        for (k, mut spans) in wrapped.into_iter().enumerate() {
            let mut v = vec![Span::raw(pad.clone()), Span::raw(extra.clone())];
            if k == 0 {
                v.push(Span::styled(bullet.clone(), if quote { t.muted() } else { t.accent() }));
            } else {
                v.push(Span::raw(" ".repeat(width(&bullet))));
            }
            v.append(&mut spans);
            push(out, msg, v, None, false);
        }
    }
}

pub fn layout(msgs: &[Msg], w: usize, t: &Theme, thinking: bool, expanded: &HashSet<(usize, usize)>) -> Vec<VLine> {
    let mut out = Vec::with_capacity(msgs.len() * 4);
    let mut prev_role: Option<Role> = None;
    for (mi, m) in msgs.iter().enumerate() {
        let only_results = m.role == Role::User && m.blocks.iter().all(|b| matches!(b, Block::ToolResult { .. }));
        match m.role {
            Role::User if !only_results => {
                push(&mut out, mi, vec![], None, false);
                push(
                    &mut out,
                    mi,
                    vec![
                        Span::styled(t.g.user.to_string(), t.c(t.user)),
                        Span::styled(if m.sidechain { "you (subagent)" } else { "you" }.to_string(), t.c(t.user).add_modifier(Modifier::BOLD)),
                        Span::styled(format!("  {}", local_hm(&m.ts)), t.muted()),
                    ],
                    None,
                    true,
                );
                for b in &m.blocks {
                    match b {
                        Block::Text(s) => markdown(&mut out, mi, s, 2, w, t.fg(), t),
                        Block::Image => push(&mut out, mi, vec![Span::raw("  "), Span::styled("[image]".to_string(), t.muted())], None, false),
                        _ => {}
                    }
                }
                prev_role = Some(Role::User);
            }
            Role::User => {
                for (bi, b) in m.blocks.iter().enumerate() {
                    if let Block::ToolResult { text, is_error } = b {
                        let n = text.lines().count();
                        let open = expanded.contains(&(mi, bi));
                        let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
                        let mut spans = vec![
                            Span::raw("    "),
                            Span::styled(if open { t.g.expanded } else { t.g.collapsed }.to_string(), t.muted()),
                            Span::styled(if *is_error { " error " } else { " output " }.to_string(), if *is_error { t.danger() } else { t.muted() }),
                            Span::styled(format!("{n} line{}", if n == 1 { "" } else { "s" }), t.muted()),
                        ];
                        if !open && !first.is_empty() {
                            spans.push(Span::styled(format!("  {}", trunc(first, w.saturating_sub(30))), t.muted()));
                        }
                        push(&mut out, mi, spans, Some((mi, bi)), false);
                        if open {
                            for l in text.lines().take(2000) {
                                push(
                                    &mut out,
                                    mi,
                                    vec![Span::raw("      "), Span::styled(trunc(&l.replace('\t', "    "), w.saturating_sub(8)), t.c(t.fg))],
                                    None,
                                    false,
                                );
                            }
                        }
                    }
                }
            }
            Role::Assistant => {
                if prev_role != Some(Role::Assistant) {
                    push(&mut out, mi, vec![], None, false);
                    let mut h = vec![
                        Span::styled(t.g.user.to_string(), t.c(t.assistant)),
                        Span::styled("claude".to_string(), t.c(t.assistant).add_modifier(Modifier::BOLD)),
                        Span::styled(format!("  {}", local_hm(&m.ts)), t.muted()),
                    ];
                    if let Some(model) = &m.model {
                        h.push(Span::styled(format!(" {} {}", t.g.dot, model.trim_start_matches("claude-")), t.muted()));
                    }
                    push(&mut out, mi, h, None, false);
                }
                for (bi, b) in m.blocks.iter().enumerate() {
                    match b {
                        Block::Text(s) => markdown(&mut out, mi, s, 2, w, t.fg(), t),
                        Block::Thinking(s) if thinking => {
                            push(
                                &mut out,
                                mi,
                                vec![Span::raw("  "), Span::styled("∴ thinking".to_string(), t.muted().add_modifier(Modifier::ITALIC))],
                                None,
                                false,
                            );
                            markdown(&mut out, mi, s, 4, w, t.muted().add_modifier(Modifier::ITALIC), t);
                        }
                        Block::Thinking(_) => {}
                        Block::ToolUse { name, input } => {
                            let _ = bi;
                            push(
                                &mut out,
                                mi,
                                vec![
                                    Span::raw("  "),
                                    Span::styled(format!("{} ", t.g.collapsed), t.c(t.tool)),
                                    Span::styled(format!("{name:<6}"), t.c(t.tool).add_modifier(Modifier::BOLD)),
                                    Span::styled(format!(" {}", trunc(&input.replace('\n', " ⏎ "), w.saturating_sub(14))), t.fg()),
                                ],
                                None,
                                false,
                            );
                        }
                        _ => {}
                    }
                }
                prev_role = Some(Role::Assistant);
            }
            Role::System => {
                for b in &m.blocks {
                    if let Block::Text(s) = b {
                        push(
                            &mut out,
                            mi,
                            vec![Span::raw("  "), Span::styled(trunc(&format!("system: {}", s.replace('\n', " ")), w.saturating_sub(4)), t.muted())],
                            None,
                            false,
                        );
                    }
                }
            }
        }
    }
    out
}
