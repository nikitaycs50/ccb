//! `ccb export`: a session as Markdown or JSON (PRD §7.9).

use crate::transcript::{Block, Msg, Role};
use std::fmt::Write;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tools {
    Full,
    Summary,
    None,
}

pub struct ExportOpts {
    pub tools: Tools,
    pub thinking: bool,
}

fn fence(s: &str) -> String {
    let mut f = "```".to_string();
    while s.contains(&f) {
        f.push('`');
    }
    f
}

pub fn markdown(title: &str, header: &[(&str, String)], msgs: &[Msg], o: &ExportOpts) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# {title}\n");
    for (k, v) in header {
        let _ = writeln!(out, "- **{k}:** {v}");
    }
    out.push('\n');
    for m in msgs {
        let who = match m.role {
            Role::User => "User",
            Role::Assistant => "Assistant",
            Role::System => "System",
        };
        let mut body = String::new();
        for b in &m.blocks {
            match b {
                Block::Text(t) => {
                    let _ = writeln!(body, "{t}\n");
                }
                Block::Thinking(t) if o.thinking => {
                    let _ = writeln!(body, "<details><summary>thinking</summary>\n\n{t}\n\n</details>\n");
                }
                Block::Thinking(_) => {}
                Block::ToolUse { name, input } => match o.tools {
                    Tools::None => {}
                    _ => {
                        let _ = writeln!(body, "> **tool** `{name}`: {}\n", input.replace('\n', " "));
                    }
                },
                Block::ToolResult { text, is_error } => match o.tools {
                    Tools::Full => {
                        let f = fence(text);
                        let _ = writeln!(body, "{f}{}\n{text}\n{f}\n", if *is_error { " error" } else { "" });
                    }
                    Tools::Summary => {
                        let first = text.lines().next().unwrap_or("");
                        let _ = writeln!(
                            body,
                            "> result{}: {} ({} lines)\n",
                            if *is_error { " (error)" } else { "" },
                            crate::index::excerpt(first, 100),
                            text.lines().count()
                        );
                    }
                    Tools::None => {}
                },
                Block::Image => body.push_str("*[image]*\n\n"),
            }
        }
        if body.trim().is_empty() {
            continue;
        }
        let ts = m.ts.as_deref().map(|t| format!(" · {}", t[..t.len().min(19)].replace('T', " "))).unwrap_or_default();
        let _ = writeln!(out, "## {who}{}{ts}\n\n{body}", if m.sidechain { " (subagent)" } else { "" });
    }
    out
}
