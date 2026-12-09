//! Detection of Grok / Cursor installs (TRD §4.5.1). All names live in
//! `CANDIDATES` so adjusting them is a one-line change.

use ccb_core::paths::home;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// (app name, process name, macOS bundle, Linux CLI, config folder name)
pub const CANDIDATES: &[(&str, &str, &str, &str, &str)] =
    &[("Grok", "Grok", "/Applications/Grok.app", "grok", "Grok"), ("Cursor", "Cursor", "/Applications/Cursor.app", "cursor", "Cursor")];

#[derive(Debug, Clone, Serialize)]
pub struct GrokInstall {
    /// "Grok" or "Cursor"
    pub app_name: String,
    pub process: String,
    pub user_dir: PathBuf,
    /// Other candidate dirs that also exist (reported, not used).
    pub others: Vec<PathBuf>,
    #[serde(skip)]
    bundle: String,
    #[serde(skip)]
    cli: String,
}

fn user_dir_for(folder: &str) -> PathBuf {
    if cfg!(target_os = "macos") {
        home().join("Library/Application Support").join(folder).join("User")
    } else {
        home().join(".config").join(folder).join("User")
    }
}

impl GrokInstall {
    /// Probe Grok, then Cursor. `user_dir` overrides the probe.
    pub fn detect(user_dir: Option<&Path>) -> Option<GrokInstall> {
        if let Some(d) = user_dir {
            // name the app after the folder when it is recognizable
            let s = d.display().to_string();
            let c = CANDIDATES.iter().find(|c| s.contains(&format!("/{}/", c.4))).unwrap_or(&CANDIDATES[0]);
            return Some(GrokInstall {
                app_name: c.0.into(),
                process: c.1.into(),
                user_dir: d.to_path_buf(),
                others: vec![],
                bundle: c.2.into(),
                cli: c.3.into(),
            });
        }
        let found: Vec<(usize, PathBuf)> = CANDIDATES.iter().enumerate().map(|(i, c)| (i, user_dir_for(c.4))).filter(|(_, p)| p.is_dir()).collect();
        let (i, dir) = found.first()?.clone();
        let c = CANDIDATES[i];
        Some(GrokInstall {
            app_name: c.0.into(),
            process: c.1.into(),
            user_dir: dir,
            others: found.iter().skip(1).map(|(_, p)| p.clone()).collect(),
            bundle: c.2.into(),
            cli: c.3.into(),
        })
    }

    /// Where Grok would live if installed (for messages).
    pub fn default_user_dir() -> PathBuf {
        user_dir_for(CANDIDATES[0].4)
    }

    pub fn global_db(&self) -> PathBuf {
        self.user_dir.join("globalStorage/state.vscdb")
    }
    pub fn workspace_root(&self) -> PathBuf {
        self.user_dir.join("workspaceStorage")
    }

    pub fn is_running(&self) -> bool {
        ccb_core::proc::running_named(&self.process)
    }

    pub fn quit(&self) -> bool {
        ccb_core::proc::quit_app(&self.app_name, Duration::from_secs(5))
    }

    /// Best-effort app version: bundle plist on macOS, `<cli> --version` on Linux.
    pub fn version(&self) -> Option<String> {
        if cfg!(target_os = "macos") {
            let plist = Path::new(&self.bundle).join("Contents/Info.plist");
            let text = std::fs::read_to_string(plist).ok()?;
            let key = "<key>CFBundleShortVersionString</key>";
            let after = &text[text.find(key)? + key.len()..];
            let s = after.find("<string>")? + "<string>".len();
            let e = after[s..].find("</string>")?;
            return Some(after[s..s + e].trim().to_string());
        }
        ccb_core::proc::output_with_timeout(&self.cli, &["--version"], Duration::from_secs(2))
            .and_then(|o| o.lines().next().map(|l| l.trim().to_string()))
            .filter(|s| !s.is_empty())
    }
}
