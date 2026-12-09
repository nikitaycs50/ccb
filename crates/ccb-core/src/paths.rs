//! Well-known locations. ccb uses XDG-style paths on macOS and Linux alike
//! (docs/v2/TRD.md §16).

use std::path::PathBuf;

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    match std::env::var_os(var) {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => home().join(fallback),
    }
}

pub fn config_file() -> PathBuf {
    if let Some(p) = std::env::var_os("CCB_CONFIG") {
        return PathBuf::from(p);
    }
    xdg("XDG_CONFIG_HOME", ".config").join("ccb").join("config.toml")
}

pub fn state_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("CCB_STATE_DIR") {
        return PathBuf::from(p);
    }
    xdg("XDG_STATE_HOME", ".local/state").join("ccb")
}

pub fn cache_dir() -> PathBuf {
    xdg("XDG_CACHE_HOME", ".cache").join("ccb")
}

pub fn journal_dir() -> PathBuf {
    state_dir().join("journal")
}

/// `~/ccb-backups` unless overridden; per-source subfolders are appended by callers.
pub fn default_output_root() -> PathBuf {
    home().join("ccb-backups")
}
