//! Simple, portable advisory lock: an exclusively-created file holding the pid.
//! A lock whose pid is no longer alive is considered stale and replaced.

use crate::{Error, IoCtx, Result};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct Lock {
    path: PathBuf,
}

impl Lock {
    pub fn acquire(path: &Path) -> Result<Lock> {
        if let Some(d) = path.parent() {
            fs::create_dir_all(d).ctx("create dir", d)?;
        }
        for _ in 0..2 {
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(mut f) => {
                    let _ = writeln!(f, "{}", std::process::id());
                    return Ok(Lock { path: path.to_path_buf() });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let pid: Option<i32> = fs::read_to_string(path).ok().and_then(|s| s.trim().parse().ok());
                    match pid {
                        Some(p) if p as u32 != std::process::id() && crate::proc::pid_alive(p) => {
                            return Err(Error::Locked(format!("{} (pid {p})", path.display())));
                        }
                        _ => {
                            let _ = fs::remove_file(path);
                        }
                    }
                }
                Err(e) => return Err(Error::io("create lock", path, e)),
            }
        }
        Err(Error::Locked(path.display().to_string()))
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// The lock serializing every mutation of live data (restore, prune, recover).
pub fn mutate_lock() -> Result<Lock> {
    Lock::acquire(&crate::paths::state_dir().join("mutate.lock"))
}
