//! `manifest.json` schema v1 for Claude archives (TRD §8.5).

use crate::index::{SessionMeta, TitleSource};
use crate::layout::FileKind;
use crate::scan::PathSource;
use ccb_core::archive::FrameRef;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const FORMAT: &str = "ccb-archive";
pub const FORMAT_VERSION: u32 = 1;
pub const PREFIX: &str = "claude/";
pub const APP_STATE_MEMBER: &str = "app-state/claude.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Manifest {
    pub format: String,
    pub format_version: u32,
    pub kind: String,
    pub tool: Tool,
    pub created_at: String,
    pub host: Host,
    pub source: SourceInfo,
    pub selection: Selection,
    pub compression: Compression,
    pub totals: Totals,
    pub projects: Vec<MProject>,
    pub files: Vec<MFile>,
    pub skipped: Vec<MSkipped>,
    pub unknown_top_level: Vec<String>,
    pub restore: Option<RestoreInfo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tool {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Host {
    pub hostname: String,
    pub os: String,
    pub arch: String,
    pub home: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SourceInfo {
    #[serde(rename = "type")]
    pub ty: String,
    pub root: String,
    pub root_source: String,
    pub app_state_path: Option<String>,
    pub claude_code_version: Option<String>,
    pub claude_code_version_source: String,
    pub cleanup_period_days: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Selection {
    pub tiers: Vec<String>,
    pub projects: Option<Vec<String>>,
    pub sessions: Option<Vec<String>>,
    pub only: Option<Vec<String>>,
    pub since: Option<String>,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub app_state_redacted: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Compression {
    pub codec: String,
    pub level: i32,
    pub max_frame_bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Totals {
    pub files: u64,
    pub bytes: u64,
    pub projects: u64,
    pub sessions: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MProject {
    pub encoded: String,
    pub path: Option<String>,
    pub path_source: PathSource,
    pub path_existed: Option<bool>,
    pub bytes: u64,
    pub last_activity: Option<String>,
    pub sessions: Vec<MSession>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MSession {
    pub id: String,
    pub title: Option<String>,
    pub title_source: TitleSource,
    pub first_ts: Option<String>,
    pub last_ts: Option<String>,
    pub lines: u64,
    pub user_msgs: u32,
    pub assistant_msgs: u32,
    pub tool_uses: u32,
    pub subagents: u32,
    pub git_branch: Option<String>,
    pub cc_version: Option<String>,
    pub bytes: u64,
}

impl MSession {
    pub fn from_meta(id: &str, m: &SessionMeta, subagents: u32, bytes: u64) -> Self {
        MSession {
            id: id.into(),
            title: m.title.clone(),
            title_source: m.title_source,
            first_ts: m.first_ts.clone(),
            last_ts: m.last_ts.clone(),
            lines: m.lines,
            user_msgs: m.user_msgs,
            assistant_msgs: m.assistant_msgs,
            tool_uses: m.tool_uses,
            subagents,
            git_branch: m.git_branch.clone(),
            cc_version: m.cc_version.clone(),
            bytes,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct JsonlInfo {
    pub lines: u64,
    pub tail_trimmed: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MFile {
    pub path: String,
    pub kind: FileKind,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub session: Option<String>,
    pub size: u64,
    pub blake3: String,
    #[serde(default)]
    pub mtime: String,
    #[serde(default)]
    pub mode: u32,
    #[serde(default)]
    pub jsonl: Option<JsonlInfo>,
    pub frame: FrameRef,
}

impl MFile {
    /// Path relative to the Claude root (without the `claude/` prefix).
    pub fn rel(&self) -> Option<&str> {
        self.path.strip_prefix(PREFIX)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MSkipped {
    pub path: String,
    pub reason: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RestoreInfo {
    pub of_archive: String,
    pub target_root: String,
    pub created_paths: Vec<String>,
    pub journal_id: String,
}

/// An opened Claude archive: manifest + payload offset.
#[derive(Debug, Clone)]
pub struct Opened {
    pub path: std::path::PathBuf,
    pub manifest: Manifest,
    pub payload_start: u64,
}

impl Opened {
    pub fn open(path: &Path) -> ccb_core::Result<Opened> {
        let (bytes, start) = ccb_core::archive::read_manifest(path)?;
        let manifest: Manifest = serde_json::from_slice(&bytes)
            .map_err(|e| ccb_core::Error::Format { archive: path.display().to_string(), detail: format!("manifest.json: {e}") })?;
        if manifest.format != FORMAT {
            return Err(ccb_core::Error::Format { archive: path.display().to_string(), detail: "not a ccb archive".into() });
        }
        if manifest.format_version > FORMAT_VERSION {
            return Err(ccb_core::Error::Format {
                archive: path.display().to_string(),
                detail: format!("archive format v{} is newer than this ccb supports (v{FORMAT_VERSION}); upgrade ccb", manifest.format_version),
            });
        }
        Ok(Opened { path: path.to_path_buf(), manifest, payload_start: start })
    }

    pub fn open_file(&self, f: &MFile) -> ccb_core::Result<Box<dyn std::io::Read + Send>> {
        let (info, r) = ccb_core::archive::open_entry(&self.path, self.payload_start, &f.frame)?;
        if info.path != f.path {
            return Err(ccb_core::Error::Format {
                archive: self.path.display().to_string(),
                detail: format!("frame index points to {:?}, expected {:?}", info.path, f.path),
            });
        }
        Ok(r)
    }

    pub fn session_meta(&self, sid: &str) -> Option<(&MProject, &MSession)> {
        self.manifest.projects.iter().find_map(|p| p.sessions.iter().find(|s| s.id == sid).map(|s| (p, s)))
    }
}
