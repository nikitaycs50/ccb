//! `~/.config/ccb/config.toml` (all keys optional).

use crate::{Error, IoCtx, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// `claude` (default) or `grok`: what unprefixed commands act on.
    pub default_source: Option<String>,
    /// Root of backups; `claude/` and `grok/` are appended.
    pub output_dir: Option<String>,
    pub claude: ClaudeConfig,
    pub grok: GrokConfig,
    pub tui: TuiConfig,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ClaudeConfig {
    pub level: Option<i32>,
    pub keep: Option<String>,
    pub with_config: Option<bool>,
    pub exclude: Vec<String>,
    pub remap: BTreeMap<String, String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GrokConfig {
    pub user_dir: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TuiConfig {
    pub theme: Option<String>,
    pub mouse: Option<bool>,
    pub icons: Option<String>,
    pub start: Option<String>,
}

impl Config {
    pub fn load(path: Option<&Path>) -> Result<Config> {
        let p: PathBuf = path.map(Path::to_path_buf).unwrap_or_else(crate::paths::config_file);
        if !p.exists() {
            return Ok(Config::default());
        }
        let text = std::fs::read_to_string(&p).ctx("read config", &p)?;
        toml::from_str(&text).map_err(|e| Error::Usage(format!("config {}: {e}", p.display())))
    }

    /// Effective default source: env > config > claude.
    pub fn default_source(&self) -> String {
        if let Ok(v) = std::env::var("CCB_DEFAULT_SOURCE") {
            if !v.is_empty() {
                return v.to_ascii_lowercase();
            }
        }
        self.default_source.clone().unwrap_or_else(|| "claude".into()).to_ascii_lowercase()
    }

    /// Output root: flag > env > config > ~/ccb-backups.
    pub fn output_root(&self, flag: Option<&Path>) -> PathBuf {
        if let Some(f) = flag {
            return f.to_path_buf();
        }
        if let Some(v) = std::env::var_os("CCB_OUTPUT_DIR") {
            return PathBuf::from(v);
        }
        if let Some(o) = &self.output_dir {
            return crate::fsx::expand_tilde(o);
        }
        crate::paths::default_output_root()
    }
}
