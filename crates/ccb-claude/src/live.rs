//! Live-session detection (TRD §13.1).

use ccb_core::proc::{output_with_timeout, pid_alive};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Default, Serialize)]
pub struct LiveSet {
    /// sessionId → (pid, cwd)
    pub sessions: BTreeMap<String, LiveSession>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveSession {
    pub pid: i32,
    pub cwd: Option<String>,
    pub status: Option<String>,
    pub version: Option<String>,
}

#[derive(Deserialize)]
struct Reg {
    pid: i32,
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    cwd: Option<String>,
    #[serde(rename = "procStart")]
    proc_start: Option<String>,
    status: Option<String>,
    version: Option<String>,
}

fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Parse a C-locale `lstart` ("Wed Dec  9 10:18:45 2026") to seconds since
/// the epoch, ignoring the timezone (wall-clock seconds).
fn parse_lstart(s: &str) -> Option<i64> {
    let t: Vec<&str> = s.split_whitespace().collect();
    if t.len() != 5 {
        return None;
    }
    const MON: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let m = MON.iter().position(|x| *x == t[1])? as i64 + 1;
    let d: i64 = t[2].parse().ok()?;
    let y: i64 = t[4].parse().ok()?;
    let hms: Vec<i64> = t[3].split(':').filter_map(|x| x.parse().ok()).collect();
    if hms.len() != 3 {
        return None;
    }
    // days from civil (Howard Hinnant)
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + hms[0] * 3600 + hms[1] * 60 + hms[2])
}

/// Same process start? Claude Code records `procStart` in the C locale but
/// not necessarily in the local timezone, so compare in the C locale and
/// accept a whole-hour offset (≤ 14 h). A reused pid would have to start on
/// the same minute and second to be mistaken for the original.
fn same_start(ps_out: &str, recorded: &str) -> bool {
    if norm(ps_out) == norm(recorded) {
        return true;
    }
    match (parse_lstart(ps_out), parse_lstart(recorded)) {
        (Some(a), Some(b)) => {
            let d = (a - b).abs();
            d % 3600 == 0 && d <= 14 * 3600
        }
        _ => false,
    }
}

fn start_matches(pid: i32, recorded: &str) -> bool {
    // If we cannot check, assume it matches (fail safe: treat as live).
    match output_with_timeout("env", &["LC_ALL=C", "TZ=UTC", "ps", "-o", "lstart=", "-p", &pid.to_string()], Duration::from_secs(2)) {
        Some(out) if !out.trim().is_empty() => same_start(&out, recorded),
        _ => true,
    }
}

impl LiveSet {
    pub fn detect(root: &Path) -> LiveSet {
        let mut set = LiveSet::default();
        let Ok(rd) = std::fs::read_dir(root.join("sessions")) else { return set };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let Ok(bytes) = std::fs::read(&p) else { continue };
            let Ok(r) = serde_json::from_slice::<Reg>(&bytes) else { continue };
            let Some(sid) = r.session_id else { continue };
            if !pid_alive(r.pid) {
                continue;
            }
            if let Some(ps) = &r.proc_start {
                if !start_matches(r.pid, ps) {
                    continue;
                }
            }
            set.sessions.insert(sid, LiveSession { pid: r.pid, cwd: r.cwd, status: r.status, version: r.version });
        }
        set
    }
    pub fn is_live(&self, sid: &str) -> bool {
        self.sessions.contains_key(sid)
    }
    pub fn len(&self) -> usize {
        self.sessions.len()
    }
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lstart_offsets() {
        assert!(same_start("Wed Dec  9 10:18:45 2026", "Wed Dec 9 10:18:45 2026"));
        assert!(same_start("Wed Dec  9 09:18:45 2026", "Wed Dec  9 10:18:45 2026"));
        assert!(same_start("Thu Dec 10 00:18:45 2026", "Wed Dec  9 23:18:45 2026"));
        assert!(!same_start("Wed Dec  9 10:18:46 2026", "Wed Dec  9 10:18:45 2026"));
        assert!(!same_start("Fri Dec 11 10:18:45 2026", "Wed Dec  9 10:18:45 2026"));
    }
}
