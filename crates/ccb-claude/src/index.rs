//! Single-pass transcript indexer (TRD §6.2). Implements `ByteSink` so the
//! backup pipeline can fuse indexing into the copy.

use ccb_core::snapshot::ByteSink;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum TitleSource {
    Custom,
    Ai,
    FirstPrompt,
    #[default]
    None,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionMeta {
    pub title: Option<String>,
    pub title_source: TitleSource,
    pub first_ts: Option<String>,
    pub last_ts: Option<String>,
    pub cwd: Option<String>,
    pub git_branch: Option<String>,
    pub cc_version: Option<String>,
    pub lines: u64,
    pub user_msgs: u32,
    pub assistant_msgs: u32,
    pub tool_uses: u32,
    pub bad_lines: u32,
    pub tail_incomplete: bool,
}

#[derive(Deserialize, Default)]
struct Probe<'a> {
    #[serde(rename = "type", borrow, default)]
    ty: Option<Cow<'a, str>>,
    #[serde(borrow, default)]
    timestamp: Option<Cow<'a, str>>,
    #[serde(borrow, default)]
    cwd: Option<Cow<'a, str>>,
    #[serde(rename = "gitBranch", borrow, default)]
    git_branch: Option<Cow<'a, str>>,
    #[serde(borrow, default)]
    version: Option<Cow<'a, str>>,
    #[serde(rename = "aiTitle", borrow, default)]
    ai_title: Option<Cow<'a, str>>,
    #[serde(rename = "customTitle", borrow, default)]
    custom_title: Option<Cow<'a, str>>,
    #[serde(borrow, default)]
    message: Option<MsgProbe<'a>>,
    #[serde(rename = "toolUseResult", default)]
    tool_use_result: Option<serde::de::IgnoredAny>,
    #[serde(rename = "isMeta", default)]
    is_meta: Option<bool>,
}

#[derive(Deserialize, Default)]
struct MsgProbe<'a> {
    #[serde(borrow, default)]
    content: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct BlockProbe<'a> {
    #[serde(rename = "type", borrow)]
    ty: Cow<'a, str>,
    #[serde(borrow, default)]
    text: Option<Cow<'a, str>>,
}

pub fn excerpt(s: &str, max: usize) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > max {
        let mut t: String = one.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    } else {
        one
    }
}

/// Human text of a user prompt (string content or text blocks), if any.
pub fn prompt_text(content: &RawValue) -> Option<String> {
    let raw = content.get();
    if raw.starts_with('"') {
        return serde_json::from_str::<String>(raw).ok();
    }
    let blocks: Vec<BlockProbe> = serde_json::from_str(raw).ok()?;
    let mut out = String::new();
    for b in blocks {
        if b.ty == "text" {
            if let Some(t) = b.text {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(&t);
            }
        } else if b.ty == "tool_result" {
            return None;
        }
    }
    (!out.is_empty()).then_some(out)
}

#[derive(Default)]
pub struct LineProbe {
    pub meta: SessionMeta,
    carry: Vec<u8>,
    ai: Option<String>,
    custom: Option<String>,
    first_prompt: Option<String>,
    fallback_prompt: Option<String>,
}

impl LineProbe {
    pub fn new() -> Self {
        Self::default()
    }

    fn line(&mut self, line: &[u8]) {
        let m = &mut self.meta;
        m.lines += 1;
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.iter().all(|b| b.is_ascii_whitespace()) {
            return;
        }
        let p: Probe = match serde_json::from_slice(line) {
            Ok(p) => p,
            Err(_) => {
                m.bad_lines += 1;
                return;
            }
        };
        if let Some(ts) = &p.timestamp {
            if m.first_ts.is_none() {
                m.first_ts = Some(ts.to_string());
            }
            m.last_ts = Some(ts.to_string());
        }
        if m.cwd.is_none() {
            if let Some(c) = &p.cwd {
                m.cwd = Some(c.to_string());
            }
        }
        if let Some(b) = &p.git_branch {
            if !b.is_empty() {
                m.git_branch = Some(b.to_string());
            }
        }
        if let Some(v) = &p.version {
            m.cc_version = Some(v.to_string());
        }
        match p.ty.as_deref() {
            Some("user") => {
                if p.tool_use_result.is_some() {
                    return;
                }
                let text = p.message.as_ref().and_then(|m| m.content).and_then(prompt_text);
                if let Some(t) = text {
                    if p.is_meta == Some(true) {
                        return;
                    }
                    m.user_msgs += 1;
                    let trimmed = t.trim_start();
                    if trimmed.starts_with('<') {
                        if self.fallback_prompt.is_none() {
                            self.fallback_prompt = Some(excerpt(trimmed, 120));
                        }
                    } else if self.first_prompt.is_none() {
                        self.first_prompt = Some(excerpt(trimmed, 120));
                    }
                }
            }
            Some("assistant") => {
                m.assistant_msgs += 1;
                if let Some(c) = p.message.as_ref().and_then(|m| m.content) {
                    if c.get().starts_with('[') {
                        if let Ok(blocks) = serde_json::from_str::<Vec<BlockProbe>>(c.get()) {
                            m.tool_uses += blocks.iter().filter(|b| b.ty == "tool_use").count() as u32;
                        }
                    }
                }
            }
            Some("ai-title") => self.ai = p.ai_title.map(|s| s.to_string()),
            Some("custom-title") => self.custom = p.custom_title.map(|s| s.to_string()),
            _ => {}
        }
    }

    pub fn finish(mut self) -> SessionMeta {
        if !self.carry.is_empty() {
            self.meta.tail_incomplete = true;
        }
        let (t, s) = if let Some(c) = self.custom.filter(|s| !s.trim().is_empty()) {
            (Some(c), TitleSource::Custom)
        } else if let Some(a) = self.ai.filter(|s| !s.trim().is_empty()) {
            (Some(a), TitleSource::Ai)
        } else if let Some(p) = self.first_prompt.or(self.fallback_prompt) {
            (Some(p), TitleSource::FirstPrompt)
        } else {
            (None, TitleSource::None)
        };
        self.meta.title = t.map(|s| excerpt(&s, 120));
        self.meta.title_source = s;
        self.meta
    }
}

impl ByteSink for LineProbe {
    fn reset(&mut self) {
        *self = LineProbe::default();
    }
    fn feed(&mut self, mut data: &[u8]) {
        while let Some(i) = memchr::memchr(b'\n', data) {
            if self.carry.is_empty() {
                self.line(&data[..i]);
            } else {
                let mut l = std::mem::take(&mut self.carry);
                l.extend_from_slice(&data[..i]);
                self.line(&l);
            }
            data = &data[i + 1..];
        }
        self.carry.extend_from_slice(data);
    }
}

/// Index a transcript file on disk.
pub fn index_file(path: &Path) -> std::io::Result<SessionMeta> {
    let mut f = std::fs::File::open(path)?;
    let mut probe = LineProbe::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        probe.feed(&buf[..n]);
    }
    Ok(probe.finish())
}

/// First `cwd` found in the first ~1 MiB of a transcript (cheap).
pub fn quick_cwd(path: &Path) -> Option<String> {
    #[derive(Deserialize)]
    struct C<'a> {
        #[serde(borrow, default)]
        cwd: Option<Cow<'a, str>>,
    }
    let f = std::fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    f.take(1 << 20).read_to_end(&mut buf).ok()?;
    for line in buf.split(|&b| b == b'\n') {
        if memchr::memmem::find(line, b"\"cwd\"").is_none() {
            continue;
        }
        if let Ok(c) = serde_json::from_slice::<C>(line) {
            if let Some(c) = c.cwd {
                return Some(c.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn probe_titles_and_counts() {
        let data = br#"{"type":"user","timestamp":"2026-12-01T10:00:00Z","cwd":"/w/app","message":{"role":"user","content":"Fix the   login test"}}
{"type":"assistant","timestamp":"2026-12-01T10:00:05Z","message":{"content":[{"type":"text","text":"ok"},{"type":"tool_use","name":"Bash","input":{}}]}}
{"type":"user","toolUseResult":{},"message":{"content":[{"type":"tool_result","content":"x"}]}}
{"type":"ai-title","aiTitle":"Fix flaky login"}
not json
{"type":"user","timestamp":"2026-12-01T10:01"#;
        let mut p = LineProbe::new();
        p.feed(&data[..50]);
        p.feed(&data[50..]);
        let m = p.finish();
        assert_eq!(m.user_msgs, 1);
        assert_eq!(m.assistant_msgs, 1);
        assert_eq!(m.tool_uses, 1);
        assert_eq!(m.bad_lines, 1);
        assert_eq!(m.title.as_deref(), Some("Fix flaky login"));
        assert_eq!(m.title_source, TitleSource::Ai);
        assert_eq!(m.cwd.as_deref(), Some("/w/app"));
        assert!(m.tail_incomplete);
        assert_eq!(m.last_ts.as_deref(), Some("2026-12-01T10:00:05Z"));
    }
}
