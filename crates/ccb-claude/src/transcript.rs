//! Transcript parsing for the viewer and export.

use serde_json::Value;
use std::io::BufRead;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
    System,
}

#[derive(Debug, Clone)]
pub enum Block {
    Text(String),
    Thinking(String),
    ToolUse { name: String, input: String },
    ToolResult { text: String, is_error: bool },
    Image,
}

#[derive(Debug, Clone)]
pub struct Msg {
    pub role: Role,
    pub ts: Option<String>,
    pub blocks: Vec<Block>,
    pub sidechain: bool,
    pub model: Option<String>,
}

fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .filter_map(|b| match b.get("type").and_then(Value::as_str) {
                Some("text") => b.get("text").and_then(Value::as_str).map(str::to_string),
                Some("image") => Some("[image]".into()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn input_summary(name: &str, input: &Value) -> String {
    let pick = |k: &str| input.get(k).and_then(Value::as_str).map(str::to_string);
    let s = match name {
        "Bash" => pick("command"),
        "Read" | "Write" | "Edit" | "NotebookEdit" => pick("file_path"),
        "Grep" | "Glob" => pick("pattern"),
        "WebFetch" => pick("url"),
        "WebSearch" => pick("query"),
        "Task" | "Agent" => pick("description"),
        _ => None,
    };
    s.unwrap_or_else(|| {
        let j = serde_json::to_string(input).unwrap_or_default();
        if j.len() > 400 {
            format!("{}…", &j[..j.char_indices().take_while(|(i, _)| *i < 400).last().map(|(i, _)| i).unwrap_or(0)])
        } else {
            j
        }
    })
}

/// Parse a transcript into displayable messages (tolerant of unknown records).
pub fn parse(r: impl BufRead) -> Vec<Msg> {
    let mut out = Vec::new();
    for line in r.split(b'\n').map_while(Result::ok) {
        if line.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_slice::<Value>(&line) else { continue };
        let ty = v.get("type").and_then(Value::as_str).unwrap_or("");
        let ts = v.get("timestamp").and_then(Value::as_str).map(str::to_string);
        let sidechain = v.get("isSidechain").and_then(Value::as_bool).unwrap_or(false);
        match ty {
            "user" => {
                if v.get("isMeta").and_then(Value::as_bool) == Some(true) {
                    continue;
                }
                let content = v.pointer("/message/content").cloned().unwrap_or(Value::Null);
                let mut blocks = Vec::new();
                match &content {
                    Value::String(s) => blocks.push(Block::Text(s.clone())),
                    Value::Array(a) => {
                        for b in a {
                            match b.get("type").and_then(Value::as_str) {
                                Some("text") => blocks.push(Block::Text(b.get("text").and_then(Value::as_str).unwrap_or("").into())),
                                Some("image") => blocks.push(Block::Image),
                                Some("tool_result") => blocks.push(Block::ToolResult {
                                    text: text_of(b.get("content").unwrap_or(&Value::Null)),
                                    is_error: b.get("is_error").and_then(Value::as_bool).unwrap_or(false),
                                }),
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
                if !blocks.is_empty() {
                    out.push(Msg { role: Role::User, ts, blocks, sidechain, model: None });
                }
            }
            "assistant" => {
                let model = v.pointer("/message/model").and_then(Value::as_str).map(str::to_string);
                let mut blocks = Vec::new();
                if let Some(Value::Array(a)) = v.pointer("/message/content") {
                    for b in a {
                        match b.get("type").and_then(Value::as_str) {
                            Some("text") => blocks.push(Block::Text(b.get("text").and_then(Value::as_str).unwrap_or("").into())),
                            Some("thinking") => {
                                let t = b.get("thinking").and_then(Value::as_str).unwrap_or("");
                                if !t.is_empty() {
                                    blocks.push(Block::Thinking(t.into()))
                                }
                            }
                            Some("tool_use") => {
                                let name = b.get("name").and_then(Value::as_str).unwrap_or("tool").to_string();
                                let input = input_summary(&name, b.get("input").unwrap_or(&Value::Null));
                                blocks.push(Block::ToolUse { name, input });
                            }
                            _ => {}
                        }
                    }
                }
                if !blocks.is_empty() {
                    // merge consecutive assistant records of the same turn
                    out.push(Msg { role: Role::Assistant, ts, blocks, sidechain, model });
                }
            }
            "system" => {
                if let Some(c) = v.get("content").and_then(Value::as_str) {
                    out.push(Msg { role: Role::System, ts, blocks: vec![Block::Text(c.into())], sidechain, model: None });
                }
            }
            _ => {}
        }
    }
    out
}
