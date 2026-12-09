//! Filesystem helpers: durable atomic writes, safe joins, temp naming.

use crate::{Error, IoCtx, Result};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Process-unique suffix for temp names.
pub fn unique() -> String {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    format!("{}-{:x}-{n}", std::process::id(), t)
}

/// Marker used in every temp / aside name ccb creates next to live files.
pub const TEMP_MARK: &str = ".ccb-";

pub fn is_ccb_temp(name: &str) -> bool {
    name.starts_with('.') && (name.contains(".ccb-tmp-") || name.contains(".ccb-old-") || name.contains(".ccb-del-"))
}

/// `<dir>/.<name>.ccb-<tag>-<unique>`
pub fn sibling(target: &Path, tag: &str) -> PathBuf {
    let name = target.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    target.with_file_name(format!(".{name}.ccb-{tag}-{}", unique()))
}

pub fn fsync_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        let f = File::open(dir).ctx("open dir", dir)?;
        f.sync_all().ctx("fsync dir", dir)?;
    }
    Ok(())
}

/// Create a directory tree; newly created leaf gets mode 0700 when `private`.
pub fn ensure_dir(dir: &Path, private: bool) -> Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dir).ctx("create dir", dir)?;
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

/// Join a relative, '/'-separated archive path onto a root, refusing anything
/// that could escape it (absolute paths, `..`, empty components).
pub fn safe_join(root: &Path, rel: &str) -> Result<PathBuf> {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\0') || rel.contains('\\') {
        return Err(Error::Format { archive: rel.into(), detail: "unsafe path".into() });
    }
    let mut out = root.to_path_buf();
    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(c) => out.push(c),
            _ => return Err(Error::Format { archive: rel.into(), detail: "unsafe path component".into() }),
        }
    }
    Ok(out)
}

pub fn set_mtime(path: &Path, t: SystemTime) -> Result<()> {
    let f = fs::OpenOptions::new().write(true).open(path).or_else(|_| File::open(path)).ctx("open", path)?;
    f.set_times(fs::FileTimes::new().set_modified(t)).ctx("set mtime", path)
}

#[cfg(unix)]
pub fn mode_of(meta: &fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o777
}
#[cfg(not(unix))]
pub fn mode_of(_meta: &fs::Metadata) -> u32 {
    0o644
}

#[cfg(unix)]
pub fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode));
}
#[cfg(not(unix))]
pub fn set_mode(_path: &Path, _mode: u32) {}

/// Free bytes available to the user on the filesystem holding `path`.
pub fn free_space(path: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let mut p = path.to_path_buf();
        while !p.exists() {
            p = p.parent()?.to_path_buf();
        }
        let c = CString::new(p.as_os_str().as_bytes()).ok()?;
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: valid C string and out-pointer.
        if unsafe { libc::statvfs(c.as_ptr(), &mut st) } == 0 {
            // field widths differ between macOS (u32) and Linux (u64)
            #[allow(clippy::unnecessary_cast)]
            return Some(st.f_bavail as u64 * st.f_frsize as u64);
        }
        None
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// Write bytes durably: temp sibling, fsync, rename, fsync dir.
pub fn write_atomic(dest: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    if let Some(d) = dest.parent() {
        fs::create_dir_all(d).ctx("create dir", d)?;
    }
    let tmp = sibling(dest, "tmp");
    let res = (|| {
        let mut f = File::create(&tmp).ctx("create", &tmp)?;
        f.write_all(bytes).ctx("write", &tmp)?;
        f.sync_all().ctx("fsync", &tmp)?;
        drop(f);
        set_mode(&tmp, mode);
        fs::rename(&tmp, dest).ctx("rename", dest)?;
        if let Some(d) = dest.parent() {
            fsync_dir(d)?;
        }
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

/// Remove empty directories upward from `dir` until `stop` (exclusive).
pub fn prune_empty_dirs(mut dir: PathBuf, stop: &Path) {
    while dir.starts_with(stop) && dir != stop {
        if fs::remove_dir(&dir).is_err() {
            break;
        }
        match dir.parent() {
            Some(p) => dir = p.to_path_buf(),
            None => break,
        }
    }
}

/// Expand a leading `~/`.
pub fn expand_tilde(p: &str) -> PathBuf {
    if p == "~" {
        return crate::paths::home();
    }
    if let Some(rest) = p.strip_prefix("~/") {
        return crate::paths::home().join(rest);
    }
    PathBuf::from(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn safe_join_rejects_escape() {
        let r = Path::new("/tmp/root");
        assert!(safe_join(r, "a/b.jsonl").is_ok());
        assert!(safe_join(r, "../x").is_err());
        assert!(safe_join(r, "/etc/passwd").is_err());
        assert!(safe_join(r, "a/./b").is_ok()); // CurDir is skipped by components()
        assert!(safe_join(r, "a/../../b").is_err());
    }
}
