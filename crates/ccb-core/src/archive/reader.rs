use super::frames::{decompress_frame, frame_size, FrameIter, FrameRef, PayloadStream};
use super::tarfmt::{self, EntryInfo};
use crate::{Error, IoCtx, Result};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

fn fmt_err(p: &Path, d: impl Into<String>) -> Error {
    Error::Format { archive: p.display().to_string(), detail: d.into() }
}

/// Read frame 0 and return (manifest bytes, payload start offset).
pub fn read_manifest(path: &Path) -> Result<(Vec<u8>, u64)> {
    let mut f = File::open(path).ctx("open", path)?;
    let total = f.metadata().ctx("stat", path)?.len();
    let mut buf = Vec::new();
    let mut want = 64 << 10;
    loop {
        let need = (want as u64).min(total) as usize;
        if buf.len() < need {
            let mut more = vec![0u8; need - buf.len()];
            f.read_exact(&mut more).ctx("read", path)?;
            buf.extend(more);
        }
        if buf.len() >= 4 && buf[..4] != [0x28, 0xB5, 0x2F, 0xFD] {
            return Err(fmt_err(path, "not a zstd stream"));
        }
        if let Some(n) = frame_size(&buf) {
            let data = decompress_frame(&buf[..n]).map_err(|e| fmt_err(path, e.to_string()))?;
            let mut r = &data[..];
            let h = tarfmt::read_header(&mut r)?.ok_or_else(|| fmt_err(path, "empty first frame"))?;
            if h.path != super::MANIFEST_NAME {
                return Err(fmt_err(path, format!("first entry is {:?}, expected manifest.json", h.path)));
            }
            if (r.len() as u64) < h.size {
                return Err(fmt_err(path, "manifest truncated"));
            }
            return Ok((r[..h.size as usize].to_vec(), n as u64));
        }
        if buf.len() as u64 >= total {
            return Err(fmt_err(path, "first frame incomplete"));
        }
        want *= 4;
    }
}

/// Open one entry via its frame reference; returns the header and a reader
/// over exactly `size` bytes of content.
pub fn open_entry(path: &Path, payload_start: u64, loc: &FrameRef) -> Result<(EntryInfo, Box<dyn Read + Send>)> {
    let mut f = File::open(path).ctx("open", path)?;
    f.seek(SeekFrom::Start(payload_start + loc.off)).ctx("seek", path)?;
    let limited = f.take(loc.clen.max(1));
    let mut dec = zstd::stream::read::Decoder::new(limited).ctx("zstd", path)?;
    std::io::copy(&mut (&mut dec).take(loc.uoff), &mut std::io::sink()).ctx("skip", path)?;
    let info = tarfmt::read_header(&mut dec)?.ok_or_else(|| fmt_err(path, "no entry at frame location"))?;
    let size = info.size;
    Ok((info, Box::new(dec.take(size))))
}

/// Every payload entry in order, with the location where it was found.
pub struct ScanEntry<'a> {
    pub info: EntryInfo,
    pub loc: (u64, u64),
    pub data: &'a mut dyn Read,
}

/// Sequential, frame-aware scan of all payload entries. Returns the number of
/// frames seen. Errors if the EOF marker is missing or junk follows it.
pub fn scan_payload(path: &Path, payload_start: u64, mut f: impl FnMut(ScanEntry<'_>) -> Result<()>) -> Result<u64> {
    let mut s = PayloadStream::new(FrameIter::new(path, payload_start)?);
    loop {
        let loc = match s.loc()? {
            Some(l) => l,
            None => return Err(fmt_err(path, "missing tar end-of-archive marker (truncated?)")),
        };
        let info = match tarfmt::read_header(&mut s)? {
            Some(i) => i,
            None => {
                if !s.rest_is_zero()? {
                    return Err(fmt_err(path, "data after end-of-archive marker"));
                }
                return Ok(s.frames);
            }
        };
        let size = info.size;
        let mut take = (&mut s).take(size);
        f(ScanEntry { info, loc, data: &mut take })?;
        // drain whatever the callback did not read, then padding
        std::io::copy(&mut take, &mut std::io::sink()).ctx("read", path)?;
        if take.limit() != 0 {
            return Err(fmt_err(path, "truncated entry"));
        }
        let mut pad = vec![0u8; tarfmt::pad_len(size)];
        s.read_exact(&mut pad).map_err(|_| fmt_err(path, "truncated padding"))?;
    }
}
