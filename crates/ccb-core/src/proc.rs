//! Process helpers (liveness, lookup by name, polite quit).

use std::process::Command;
use std::time::{Duration, Instant};

pub fn pid_alive(pid: i32) -> bool {
    if pid <= 0 {
        return false;
    }
    #[cfg(unix)]
    {
        // SAFETY: kill with signal 0 only checks permissions/existence.
        let rc = unsafe { libc::kill(pid, 0) };
        if rc == 0 {
            return true;
        }
        std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(not(unix))]
    {
        false
    }
}

/// True when a process with exactly this name runs (pgrep -x).
pub fn running_named(name: &str) -> bool {
    Command::new("pgrep").arg("-x").arg(name).output().map(|o| o.status.success() && !o.stdout.is_empty()).unwrap_or(false)
}

/// Ask a GUI app to quit and wait up to `wait` for it to exit.
pub fn quit_app(name: &str, wait: Duration) -> bool {
    if cfg!(target_os = "macos") {
        let _ = Command::new("osascript").arg("-e").arg(format!("tell application \"{name}\" to quit")).status();
    } else {
        let _ = Command::new("pkill").arg("-x").arg(name).status();
    }
    let start = Instant::now();
    while start.elapsed() < wait {
        if !running_named(name) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    !running_named(name)
}

/// Run a command with a timeout, returning trimmed stdout on success.
pub fn output_with_timeout(cmd: &str, args: &[&str], timeout: Duration) -> Option<String> {
    let mut child = Command::new(cmd).args(args).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) if st.success() => {
                let mut s = String::new();
                use std::io::Read;
                child.stdout.take()?.read_to_string(&mut s).ok()?;
                return Some(s.trim().to_string());
            }
            Ok(Some(_)) => return None,
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => return None,
        }
    }
}
