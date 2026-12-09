//! Consistent snapshot of a live file into the archive encoder (TRD §7.2):
//! fd-pinned, length-pinned; JSONL is cut at the last complete line.

use crate::archive::frames::SMALL_FILE;
use crate::archive::{tarfmt, FrameEncoder};
use crate::{Error, Result};
use std::fs::File;
use std::path::Path;
use std::time::SystemTime;

/// Receives every content byte of a snapshot (fused indexing).
pub trait ByteSink {
    fn reset(&mut self);
    fn feed(&mut self, data: &[u8]);
}

pub struct NoSink;
impl ByteSink for NoSink {
    fn reset(&mut self) {}
    fn feed(&mut self, _: &[u8]) {}
}

#[derive(Debug, Clone)]
pub struct Snap {
    pub entry: usize,
    pub len: u64,
    pub blake3: String,
    pub tail_trimmed: u64,
    pub mtime: SystemTime,
    pub mode: u32,
}

#[derive(Debug)]
pub enum SnapResult {
    Ok(Snap),
    /// Vanished before we could read it (deleted by Claude Code or the user).
    Gone,
    Skipped {
        reason: &'static str,
        detail: String,
    },
}

#[cfg(unix)]
fn read_at(f: &File, buf: &mut [u8], off: u64) -> std::io::Result<usize> {
    use std::os::unix::fs::FileExt;
    f.read_at(buf, off)
}
#[cfg(not(unix))]
fn read_at(f: &File, buf: &mut [u8], off: u64) -> std::io::Result<usize> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = f;
    f.seek(SeekFrom::Start(off))?;
    f.read(buf)
}

/// End offset (exclusive) of the last complete line within `[0, len)`.
pub fn last_newline_end(f: &File, len: u64) -> std::io::Result<u64> {
    const BLK: u64 = 64 << 10;
    let mut end = len;
    let mut buf = vec![0u8; BLK as usize];
    while end > 0 {
        let start = end.saturating_sub(BLK);
        let n = (end - start) as usize;
        let got = read_at(f, &mut buf[..n], start)?;
        if got < n {
            // file shrank; caller will detect and retry
            return Ok(start + got as u64);
        }
        if let Some(i) = memchr_rev(b'\n', &buf[..n]) {
            return Ok(start + i as u64 + 1);
        }
        end = start;
    }
    Ok(0)
}

fn memchr_rev(b: u8, s: &[u8]) -> Option<usize> {
    s.iter().rposition(|&x| x == b)
}

fn mode_of(m: &std::fs::Metadata) -> u32 {
    let mode = crate::fsx::mode_of(m);
    if mode & 0o111 != 0 {
        0o755
    } else {
        0o644
    }
}

fn secs(t: SystemTime) -> u64 {
    t.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Snapshot `abs` as archive member `rel` into `enc`.
pub fn snapshot_into(enc: &mut FrameEncoder, abs: &Path, rel: &str, jsonl: bool, sink: &mut dyn ByteSink) -> Result<SnapResult> {
    let mut last_err = String::new();
    for _attempt in 0..3 {
        let f = match File::open(abs) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(SnapResult::Gone),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => return Ok(SnapResult::Skipped { reason: "permission", detail: e.to_string() }),
            Err(e) => return Err(Error::io("open", abs, e)),
        };
        let st0 = f.metadata().map_err(|e| Error::io("stat", abs, e))?;
        let size0 = st0.len();
        let mtime = st0.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let mode = mode_of(&st0);
        let len = if jsonl && size0 > 0 { last_newline_end(&f, size0).map_err(|e| Error::io("read", abs, e))? } else { size0 };
        sink.reset();
        let mut hasher = blake3::Hasher::new();

        if len < SMALL_FILE {
            let mut data = vec![0u8; len as usize];
            let mut got = 0usize;
            while got < data.len() {
                let n = read_at(&f, &mut data[got..], got as u64).map_err(|e| Error::io("read", abs, e))?;
                if n == 0 {
                    break;
                }
                got += n;
            }
            if got < data.len() {
                last_err = "file shrank while reading".into();
                continue;
            }
            let st1 = f.metadata().map_err(|e| Error::io("stat", abs, e))?;
            if st1.len() < len || (!jsonl && (st1.len() != size0 || st1.modified().ok() != Some(mtime))) {
                last_err = "file changed while reading".into();
                continue;
            }
            hasher.update(&data);
            sink.feed(&data);
            let entry = crate::archive::writer::write_mem_entry(enc, rel, &data, mode, secs(mtime))?;
            return Ok(SnapResult::Ok(Snap { entry, len, blake3: hasher.finalize().to_hex().to_string(), tail_trimmed: size0 - len, mtime, mode }));
        }

        // large file: own frames, streamed, rollback-able
        enc.flush_frame()?;
        let cp = enc.checkpoint();
        let entry = enc.begin_entry();
        enc.write(&tarfmt::file_header(rel, len, mode, secs(mtime)))?;
        let mut buf = vec![0u8; 1 << 20];
        let mut off = 0u64;
        let mut short = false;
        while off < len {
            let want = ((len - off) as usize).min(buf.len());
            let n = read_at(&f, &mut buf[..want], off).map_err(|e| Error::io("read", abs, e))?;
            if n == 0 {
                short = true;
                break;
            }
            hasher.update(&buf[..n]);
            sink.feed(&buf[..n]);
            enc.write(&buf[..n])?;
            off += n as u64;
        }
        let st1 = f.metadata().map_err(|e| Error::io("stat", abs, e))?;
        if short || st1.len() < len || (!jsonl && (st1.len() != size0 || st1.modified().ok() != Some(mtime))) {
            enc.rollback(cp)?;
            last_err = "file changed while reading".into();
            continue;
        }
        enc.write(&vec![0u8; tarfmt::pad_len(len)])?;
        enc.end_entry(entry);
        return Ok(SnapResult::Ok(Snap { entry, len, blake3: hasher.finalize().to_hex().to_string(), tail_trimmed: size0 - len, mtime, mode }));
    }
    Ok(SnapResult::Skipped { reason: "unstable", detail: last_err })
}
