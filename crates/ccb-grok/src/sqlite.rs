//! SQLite snapshot + validation (port of 1.x `sqlitebak` / `schema`).

use ccb_core::{Error, Result};
use rusqlite::{Connection, OpenFlags};
use std::path::Path;

const KNOWN_PREFIXES: &[&str] = &["composerData:", "bubbleId:", "checkpointId:", "messageRequestContext:", "codeBlockDiff:", "agentKv:"];

fn db_err(p: &Path, e: impl std::fmt::Display) -> Error {
    Error::Db(format!("{}: {e}", p.display()))
}

pub fn open_ro(p: &Path) -> Result<Connection> {
    let c = Connection::open_with_flags(p, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|e| db_err(p, e))?;
    c.busy_timeout(std::time::Duration::from_secs(10)).map_err(|e| db_err(p, e))?;
    Ok(c)
}

/// Consistent snapshot with `VACUUM INTO ?1` (destination bound, not quoted).
pub fn snapshot(src: &Path, dest: &Path) -> Result<()> {
    if dest.exists() {
        std::fs::remove_file(dest).map_err(|e| Error::io("remove", dest, e))?;
    }
    let c = open_ro(src)?;
    c.execute("VACUUM INTO ?1", [dest.display().to_string()]).map_err(|e| db_err(src, format!("VACUUM INTO failed: {e}")))?;
    Ok(())
}

pub fn integrity_check(p: &Path) -> Result<()> {
    let c = open_ro(p)?;
    let r: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(|e| db_err(p, e))?;
    if r != "ok" {
        return Err(db_err(p, format!("integrity_check failed: {r}")));
    }
    Ok(())
}

fn has_table(c: &Connection, t: &str) -> bool {
    c.query_row("SELECT name FROM sqlite_master WHERE type='table' AND name=?1", [t], |r| r.get::<_, String>(0)).is_ok()
}

fn require_table(c: &Connection, p: &Path, t: &str) -> Result<()> {
    if !has_table(c, t) {
        return Err(db_err(p, format!("required table {t:?} missing — unexpected schema")));
    }
    let mut st = c.prepare(&format!("PRAGMA table_info({t})")).map_err(|e| db_err(p, e))?;
    let cols: Vec<String> = st.query_map([], |r| r.get::<_, String>(1)).map_err(|e| db_err(p, e))?.flatten().collect();
    let has = |n: &str| cols.iter().any(|c| c.eq_ignore_ascii_case(n));
    if !has("key") || !has("value") {
        return Err(db_err(p, format!("table {t:?} missing columns key/value")));
    }
    Ok(())
}

/// Fail loudly on unexpected schema (1.x `schema.Validate`).
pub fn validate(p: &Path, global: bool) -> Result<()> {
    let c = open_ro(p)?;
    require_table(&c, p, "ItemTable")?;
    if global {
        require_table(&c, p, "cursorDiskKV")?;
        let n: i64 = c.query_row("SELECT COUNT(*) FROM cursorDiskKV", [], |r| r.get(0)).map_err(|e| db_err(p, e))?;
        if n == 0 {
            return Ok(());
        }
        for pre in KNOWN_PREFIXES {
            let k: i64 = c
                .query_row("SELECT COUNT(*) FROM (SELECT 1 FROM cursorDiskKV WHERE key LIKE ?1 LIMIT 1)", [format!("{pre}%")], |r| r.get(0))
                .map_err(|e| db_err(p, e))?;
            if k > 0 {
                return Ok(());
            }
        }
        return Err(db_err(
            p,
            format!(
                "cursorDiskKV has rows but none match known context key prefixes ({}); schema may have changed — refusing to proceed",
                KNOWN_PREFIXES.join(", ")
            ),
        ));
    } else if has_table(&c, "cursorDiskKV") {
        require_table(&c, p, "cursorDiskKV")?;
    }
    Ok(())
}
