//! Path classification (TRD §5.2), project path encoding (§3.3).

use serde::{Deserialize, Serialize};

/// `encode(path) = path.replace(/[^A-Za-z0-9]/g, "-")`
pub fn encode_path(p: &str) -> String {
    p.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tier {
    Context,
    Config,
    AppState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FileKind {
    Transcript,
    SubagentTranscript,
    SubagentMeta,
    ToolResult,
    SessionOther,
    Memory,
    ProjectOther,
    FileHistory,
    Todo,
    Plan,
    History,
    PasteCache,
    SessionEnv,
    Config,
    AppState,
    Other,
}

impl FileKind {
    pub fn is_jsonl(self) -> bool {
        matches!(self, FileKind::Transcript | FileKind::SubagentTranscript | FileKind::History)
    }
    pub fn tier(self) -> Tier {
        match self {
            FileKind::Config => Tier::Config,
            FileKind::AppState => Tier::AppState,
            _ => Tier::Context,
        }
    }
    /// Names accepted by `--only`.
    pub fn parse_only(s: &str) -> Option<Vec<FileKind>> {
        use FileKind::*;
        Some(match s {
            "transcripts" | "transcript" => vec![Transcript, SubagentTranscript, SubagentMeta, ToolResult, SessionOther],
            "memory" => vec![Memory],
            "file-history" | "checkpoints" => vec![FileHistory],
            "history" => vec![History],
            "todos" => vec![Todo],
            "plans" => vec![Plan],
            "paste-cache" => vec![PasteCache],
            "session-env" => vec![SessionEnv],
            "config" => vec![Config],
            _ => return None,
        })
    }
}

/// Top-level directories ccb understands (context or config tier).
pub const KNOWN_TOP_DIRS: &[&str] =
    &["projects", "file-history", "session-env", "todos", "plans", "paste-cache", "plugins", "agents", "commands", "skills", "output-styles", "hooks"];

pub fn is_known_top(name: &str, is_dir: bool) -> bool {
    if is_dir {
        KNOWN_TOP_DIRS.contains(&name) || DENY_TOP.contains(&name)
    } else {
        !matches!(classify(name), Class::Unknown)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Class {
    /// Never included (deny list or excluded noise). `secret` cannot be overridden.
    Deny {
        secret: bool,
    },
    Include {
        kind: FileKind,
        project: Option<String>,
        session: Option<String>,
    },
    /// Opt-in config tier.
    Config,
    /// Unknown top-level entry (reported, not included).
    Unknown,
}

const DENY_TOP: &[&str] = &[
    "sessions",
    "statsig",
    "telemetry",
    "cache",
    "debug",
    "shell-snapshots",
    "ide",
    "daemon",
    "downloads",
    "backups",
    "jobs",
    "state",
    "stats-cache.json",
    ".last-cleanup",
    ".last-update-result.json",
    "mcp-needs-auth-cache.json",
    "feedback",
];
const CONFIG_TOP_DIRS: &[&str] = &["agents", "commands", "skills", "output-styles", "hooks"];
const CONFIG_TOP_FILES: &[&str] = &["settings.json", "CLAUDE.md", "keybindings.json", "statusline.sh"];

fn is_secret(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n == ".credentials.json" || n.ends_with(".key") || n.ends_with(".pem") || n.contains("credential") || n.contains("token")
}

/// Session id from `todos/<sid>-agent-<id>.json`.
fn todo_session(name: &str) -> Option<String> {
    name.split_once("-agent-").map(|(s, _)| s.to_string())
}

/// Classify a '/'-separated path relative to the Claude root (files only).
pub fn classify(rel: &str) -> Class {
    let parts: Vec<&str> = rel.split('/').collect();
    let name = parts.last().copied().unwrap_or("");
    if is_secret(name) {
        return Class::Deny { secret: true };
    }
    if name == ".DS_Store" || ccb_core::fsx::is_ccb_temp(name) {
        return Class::Deny { secret: false };
    }
    let top = parts[0];
    if DENY_TOP.contains(&top) {
        return Class::Deny { secret: false };
    }
    let inc = |kind, project: Option<&str>, session: Option<&str>| Class::Include {
        kind,
        project: project.map(str::to_string),
        session: session.map(str::to_string),
    };
    match top {
        "projects" => match parts.len() {
            0..=2 => Class::Deny { secret: false },
            3 => {
                if let Some(sid) = name.strip_suffix(".jsonl") {
                    inc(FileKind::Transcript, Some(parts[1]), Some(sid))
                } else {
                    inc(FileKind::ProjectOther, Some(parts[1]), None)
                }
            }
            _ => {
                let p = parts[1];
                if parts[2] == "memory" {
                    return inc(FileKind::Memory, Some(p), None);
                }
                let sid = parts[2];
                let kind = match parts.get(3).copied() {
                    Some("subagents") if name.ends_with(".jsonl") => FileKind::SubagentTranscript,
                    Some("subagents") if name.ends_with(".meta.json") => FileKind::SubagentMeta,
                    Some("tool-results") => FileKind::ToolResult,
                    _ => FileKind::SessionOther,
                };
                inc(kind, Some(p), Some(sid))
            }
        },
        "file-history" if parts.len() >= 3 => inc(FileKind::FileHistory, None, Some(parts[1])),
        "session-env" if parts.len() >= 3 => inc(FileKind::SessionEnv, None, Some(parts[1])),
        "todos" => inc(FileKind::Todo, None, todo_session(name).as_deref()),
        "plans" => inc(FileKind::Plan, None, None),
        "paste-cache" => inc(FileKind::PasteCache, None, None),
        "history.jsonl" if parts.len() == 1 => inc(FileKind::History, None, None),
        "plugins" => {
            if parts.get(1).is_some_and(|d| *d == "cache" || *d == "marketplaces" || *d == "repos") {
                Class::Deny { secret: false }
            } else if name.ends_with(".json") {
                Class::Config
            } else {
                Class::Deny { secret: false }
            }
        }
        t if parts.len() == 1 && CONFIG_TOP_FILES.contains(&t) => Class::Config,
        t if CONFIG_TOP_DIRS.contains(&t) => Class::Config,
        _ => Class::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encode() {
        assert_eq!(encode_path("/Users/alice/My App/v1.2"), "-Users-alice-My-App-v1-2");
    }
    #[test]
    fn classes() {
        assert!(matches!(classify("projects/-a/s1.jsonl"), Class::Include { kind: FileKind::Transcript, .. }));
        assert!(matches!(classify("projects/-a/s1/subagents/agent-x.jsonl"), Class::Include { kind: FileKind::SubagentTranscript, .. }));
        assert!(matches!(classify("projects/-a/memory/MEMORY.md"), Class::Include { kind: FileKind::Memory, .. }));
        assert!(matches!(classify("file-history/s1/abc@v2"), Class::Include { kind: FileKind::FileHistory, .. }));
        assert_eq!(classify(".credentials.json"), Class::Deny { secret: true });
        assert_eq!(classify("sessions/123.json"), Class::Deny { secret: false });
        assert_eq!(classify("settings.json"), Class::Config);
        assert_eq!(classify("plugins/cache/x/y.json"), Class::Deny { secret: false });
        assert_eq!(classify("newthing/x"), Class::Unknown);
        if let Class::Include { session, .. } = classify("todos/s1-agent-s1.json") {
            assert_eq!(session.as_deref(), Some("s1"));
        }
    }
}
