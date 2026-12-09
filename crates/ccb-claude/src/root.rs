use ccb_core::paths::home;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RootSource {
    Flag,
    Env,
    Default,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClaudeRoot {
    pub dir: PathBuf,
    pub source: RootSource,
    pub app_state: Option<PathBuf>,
}

impl ClaudeRoot {
    /// `--claude-dir` > `$CLAUDE_CONFIG_DIR` > `~/.claude` (TRD §3.1).
    pub fn resolve(flag: Option<&Path>) -> ClaudeRoot {
        let env = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()).map(PathBuf::from);
        let (dir, source) = match (flag, &env) {
            (Some(f), _) => (f.to_path_buf(), RootSource::Flag),
            (None, Some(e)) => (e.clone(), RootSource::Env),
            _ => (home().join(".claude"), RootSource::Default),
        };
        let mut cands = vec![];
        if source != RootSource::Default {
            cands.push(dir.join(".claude.json"));
        }
        if source != RootSource::Flag {
            cands.push(home().join(".claude.json"));
        }
        let app_state = cands.into_iter().find(|p| p.is_file());
        ClaudeRoot { dir, source, app_state }
    }

    pub fn at(dir: &Path) -> ClaudeRoot {
        let app = dir.join(".claude.json");
        ClaudeRoot { dir: dir.to_path_buf(), source: RootSource::Flag, app_state: app.is_file().then_some(app) }
    }

    pub fn exists(&self) -> bool {
        self.dir.join("projects").is_dir() || self.dir.is_dir()
    }

    pub fn projects_dir(&self) -> PathBuf {
        self.dir.join("projects")
    }

    /// `cleanupPeriodDays` from settings.json (default 30).
    pub fn cleanup_period_days(&self) -> u64 {
        std::fs::read(self.dir.join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| v.get("cleanupPeriodDays").and_then(|d| d.as_u64()))
            .unwrap_or(30)
    }
}
