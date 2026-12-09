//! Workspace discovery (port of 1.x `paths.Discover` / `workspaces.Scan`).

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Serialize)]
pub struct Workspace {
    pub hash: String,
    #[serde(skip)]
    pub dir: PathBuf,
    #[serde(skip)]
    pub db: PathBuf,
    #[serde(skip)]
    pub json: PathBuf,
    /// Decoded project path, empty if unknown.
    pub project_path: String,
    pub missing: bool,
    pub bytes: u64,
    #[serde(skip)]
    pub last_used: Option<SystemTime>,
}

impl Workspace {
    pub fn label(&self) -> String {
        if self.project_path.is_empty() {
            "(unknown)".into()
        } else {
            self.project_path.clone()
        }
    }
}

/// `{"folder": "file:///…"}` or `{"workspace": "file:///…"}` → path.
pub fn parse_workspace_json(data: &[u8]) -> String {
    #[derive(serde::Deserialize, Default)]
    #[serde(default)]
    struct W {
        folder: String,
        workspace: String,
    }
    let w: W = serde_json::from_slice(data).unwrap_or_default();
    let uri = if w.folder.is_empty() { w.workspace } else { w.folder };
    let Some(rest) = uri.strip_prefix("file://") else { return String::new() };
    let path = rest.strip_prefix("localhost").unwrap_or(rest);
    percent_decode(path)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    let p = String::from_utf8_lossy(&out).to_string();
    let t = p.trim_end_matches('/');
    if t.is_empty() {
        "/".into()
    } else {
        t.into()
    }
}

pub fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if let Ok(md) = std::fs::symlink_metadata(e.path()) {
                if md.is_dir() {
                    total += dir_size(&e.path());
                } else {
                    total += md.len();
                }
            }
        }
    }
    total
}

pub fn list_files(dir: &Path) -> Vec<(String, u64, Option<SystemTime>)> {
    fn walk(d: &Path, rel: &str, out: &mut Vec<(String, u64, Option<SystemTime>)>) {
        if let Ok(rd) = std::fs::read_dir(d) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                let r = if rel.is_empty() { n } else { format!("{rel}/{n}") };
                if let Ok(md) = std::fs::symlink_metadata(e.path()) {
                    if md.is_dir() {
                        walk(&e.path(), &r, out);
                    } else {
                        out.push((r, md.len(), md.modified().ok()));
                    }
                }
            }
        }
    }
    let mut v = Vec::new();
    walk(dir, "", &mut v);
    v.sort();
    v
}

/// Workspaces that have a `state.vscdb`, sorted by hash.
pub fn scan(user_dir: &Path) -> std::io::Result<Vec<Workspace>> {
    let root = user_dir.join("workspaceStorage");
    let rd = match std::fs::read_dir(&root) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for e in rd.flatten() {
        if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let dir = e.path();
        let db = dir.join("state.vscdb");
        if !db.is_file() {
            continue;
        }
        let json = dir.join("workspace.json");
        let project_path = std::fs::read(&json).map(|d| parse_workspace_json(&d)).unwrap_or_default();
        let missing = !project_path.is_empty() && !Path::new(&project_path).exists();
        let last_used = std::fs::metadata(&db).and_then(|m| m.modified()).ok();
        out.push(Workspace { hash: e.file_name().to_string_lossy().to_string(), bytes: dir_size(&dir), dir, db, json, project_path, missing, last_used });
    }
    out.sort_by(|a, b| a.hash.cmp(&b.hash));
    Ok(out)
}

/// 1.x matcher: hash (case-insensitive) or path equality/suffix either way.
pub fn matches(ws: &Workspace, filter: &str) -> bool {
    let f = filter.trim();
    if ws.hash.eq_ignore_ascii_case(f) {
        return true;
    }
    if ws.project_path.is_empty() {
        return false;
    }
    let p = ws.project_path.trim_end_matches('/');
    let f = f.trim_end_matches('/');
    p == f || p.ends_with(f) || f.ends_with(p)
}

pub fn select<'a>(all: &'a [Workspace], filter: &str) -> ccb_core::Result<Vec<&'a Workspace>> {
    let v: Vec<&Workspace> = all.iter().filter(|w| matches(w, filter)).collect();
    if v.is_empty() {
        return Err(ccb_core::Error::NotFound(format!("no workspace matched {filter:?}")));
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_uri() {
        assert_eq!(parse_workspace_json(br#"{"folder":"file:///Users/a/My%20App"}"#), "/Users/a/My App");
        assert_eq!(parse_workspace_json(br#"{"workspace":"file:///x/y.code-workspace"}"#), "/x/y.code-workspace");
        assert_eq!(parse_workspace_json(br#"{"folder":"vscode-remote://x"}"#), "");
    }
}
