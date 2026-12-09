//! zstd frame encoder with entry location tracking, and a frame-aware reader.

use crate::{Error, IoCtx, Result};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Default uncompressed bytes per frame for large files.
pub const MAX_FRAME: usize = 8 << 20;
/// Small files are batched into shared frames up to this size.
pub const BATCH_FRAME: usize = 4 << 20;
/// Files below this size are read into memory and batched.
pub const SMALL_FILE: u64 = 256 << 10;
const SPILL_AT: usize = 64 << 20;

/// Location of a tar entry inside the payload (see TRD §8.4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FrameRef {
    pub off: u64,
    pub clen: u64,
    pub uoff: u64,
}

/// In-memory buffer that spills to an anonymous temp file when large.
pub enum Sink {
    Mem(Vec<u8>),
    File { file: File, len: u64 },
}

impl Sink {
    pub fn new() -> Self {
        Sink::Mem(Vec::new())
    }
    pub fn len(&self) -> u64 {
        match self {
            Sink::Mem(v) => v.len() as u64,
            Sink::File { len, .. } => *len,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn write(&mut self, data: &[u8], spill_dir: &Path) -> std::io::Result<()> {
        if let Sink::Mem(v) = self {
            if v.len() + data.len() > SPILL_AT {
                let mut f = tempfile::tempfile_in(spill_dir).or_else(|_| tempfile::tempfile())?;
                f.write_all(v)?;
                let len = v.len() as u64;
                *self = Sink::File { file: f, len };
            }
        }
        match self {
            Sink::Mem(v) => v.extend_from_slice(data),
            Sink::File { file, len } => {
                file.write_all(data)?;
                *len += data.len() as u64;
            }
        }
        Ok(())
    }
    fn truncate(&mut self, to: u64) -> std::io::Result<()> {
        match self {
            Sink::Mem(v) => v.truncate(to as usize),
            Sink::File { file, len } => {
                file.set_len(to)?;
                file.seek(SeekFrom::Start(to))?;
                *len = to;
            }
        }
        Ok(())
    }
    /// Copy the whole sink into `w`.
    pub fn copy_to(&mut self, w: &mut dyn Write) -> std::io::Result<()> {
        match self {
            Sink::Mem(v) => w.write_all(v),
            Sink::File { file, .. } => {
                file.seek(SeekFrom::Start(0))?;
                std::io::copy(file, w).map(|_| ())
            }
        }
    }
}

impl Default for Sink {
    fn default() -> Self {
        Self::new()
    }
}

pub fn compressor(level: i32) -> Result<zstd::bulk::Compressor<'static>> {
    let mut c = zstd::bulk::Compressor::new(level).map_err(|e| Error::other(format!("zstd init: {e}")))?;
    c.include_checksum(true).map_err(|e| Error::other(format!("zstd: {e}")))?;
    c.include_contentsize(true).map_err(|e| Error::other(format!("zstd: {e}")))?;
    Ok(c)
}

pub fn compress_frame(c: &mut zstd::bulk::Compressor<'static>, data: &[u8]) -> Result<Vec<u8>> {
    c.compress(data).map_err(|e| Error::other(format!("zstd compress: {e}")))
}

#[derive(Debug, Clone, Copy)]
pub struct Checkpoint {
    out: u64,
    buf: usize,
    entries: usize,
}

/// Turns a tar byte stream into independent zstd frames, recording where each
/// entry's header lands.
pub struct FrameEncoder {
    c: zstd::bulk::Compressor<'static>,
    buf: Vec<u8>,
    max: usize,
    pub out: Sink,
    pub locs: Vec<FrameRef>,
    ended: Vec<usize>,
    spill_dir: PathBuf,
}

impl FrameEncoder {
    pub fn new(level: i32, spill_dir: &Path) -> Result<Self> {
        Ok(Self {
            c: compressor(level)?,
            buf: Vec::with_capacity(1 << 20),
            max: MAX_FRAME,
            out: Sink::new(),
            locs: Vec::new(),
            ended: Vec::new(),
            spill_dir: spill_dir.to_path_buf(),
        })
    }
    pub fn pending(&self) -> usize {
        self.buf.len()
    }
    pub fn begin_entry(&mut self) -> usize {
        self.locs.push(FrameRef { off: self.out.len(), uoff: self.buf.len() as u64, clen: 0 });
        self.locs.len() - 1
    }
    pub fn write(&mut self, mut data: &[u8]) -> Result<()> {
        while !data.is_empty() {
            let room = self.max - self.buf.len();
            let take = room.min(data.len());
            self.buf.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.buf.len() >= self.max {
                self.emit()?;
            }
        }
        Ok(())
    }
    pub fn end_entry(&mut self, idx: usize) {
        if self.buf.is_empty() {
            self.locs[idx].clen = self.out.len() - self.locs[idx].off;
        } else {
            self.ended.push(idx);
        }
    }
    pub fn flush_frame(&mut self) -> Result<()> {
        if !self.buf.is_empty() {
            self.emit()?;
        }
        Ok(())
    }
    fn emit(&mut self) -> Result<()> {
        let frame = compress_frame(&mut self.c, &self.buf)?;
        self.buf.clear();
        self.out.write(&frame, &self.spill_dir).map_err(|e| Error::io("write spool", &self.spill_dir, e))?;
        let end = self.out.len();
        for i in self.ended.drain(..) {
            self.locs[i].clen = end - self.locs[i].off;
        }
        Ok(())
    }
    /// Only valid when taken with an empty pending buffer (large-file path).
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint { out: self.out.len(), buf: self.buf.len(), entries: self.locs.len() }
    }
    pub fn rollback(&mut self, cp: Checkpoint) -> Result<()> {
        if cp.buf != 0 && self.out.len() != cp.out {
            return Err(Error::other("internal: rollback across a shared frame"));
        }
        self.out.truncate(cp.out).map_err(|e| Error::io("truncate spool", &self.spill_dir, e))?;
        self.buf.truncate(cp.buf);
        self.locs.truncate(cp.entries);
        self.ended.retain(|&i| i < cp.entries);
        Ok(())
    }
    pub fn finish(mut self) -> Result<(Sink, Vec<FrameRef>)> {
        self.flush_frame()?;
        Ok((self.out, self.locs))
    }
}

/// Size of the zstd frame at the start of `buf`, if complete.
pub fn frame_size(buf: &[u8]) -> Option<usize> {
    zstd_safe::find_frame_compressed_size(buf).ok().filter(|&n| n <= buf.len())
}

pub fn decompress_frame(frame: &[u8]) -> Result<Vec<u8>> {
    let cap = match zstd_safe::get_frame_content_size(frame) {
        Ok(Some(n)) => n as usize,
        _ => {
            return zstd::stream::decode_all(frame).map_err(|e| Error::other(format!("zstd: {e}")));
        }
    };
    zstd::bulk::decompress(frame, cap.max(1)).map_err(|e| Error::other(format!("zstd frame: {e}")))
}

/// Reads consecutive zstd frames from a file starting at `start`.
pub struct FrameIter {
    file: File,
    raw: Vec<u8>,
    pos: usize,
    /// Compressed offset of raw[pos] relative to `base`.
    off: u64,
    eof: bool,
}

impl FrameIter {
    pub fn new(path: &Path, start: u64) -> Result<Self> {
        let mut file = File::open(path).ctx("open", path)?;
        file.seek(SeekFrom::Start(start)).ctx("seek", path)?;
        Ok(Self { file, raw: Vec::new(), pos: 0, off: 0, eof: false })
    }
    fn fill(&mut self, want: usize) -> std::io::Result<()> {
        if self.pos > 0 && self.pos >= self.raw.len() / 2 {
            self.raw.drain(..self.pos);
            self.pos = 0;
        }
        let mut chunk = vec![0u8; want.max(1 << 20)];
        let n = self.file.read(&mut chunk)?;
        if n == 0 {
            self.eof = true;
        }
        self.raw.extend_from_slice(&chunk[..n]);
        Ok(())
    }
    /// Next frame: (compressed offset relative to start, compressed len, decompressed bytes).
    pub fn next_frame(&mut self) -> Result<Option<(u64, u64, Vec<u8>)>> {
        loop {
            let avail = &self.raw[self.pos..];
            if let Some(n) = frame_size(avail) {
                let data = decompress_frame(&avail[..n])?;
                let off = self.off;
                self.pos += n;
                self.off += n as u64;
                return Ok(Some((off, n as u64, data)));
            }
            if self.eof {
                if avail.is_empty() {
                    return Ok(None);
                }
                return Err(Error::Format { archive: "payload".into(), detail: "truncated or corrupt zstd frame".into() });
            }
            let want = avail.len().max(1 << 20);
            self.fill(want).map_err(|e| Error::other(format!("read: {e}")))?;
        }
    }
}

/// `Read` over the decompressed payload that knows where it is in frame terms.
pub struct PayloadStream {
    it: FrameIter,
    cur: Vec<u8>,
    pos: usize,
    cur_off: u64,
    done: bool,
    pub frames: u64,
}

impl PayloadStream {
    pub fn new(it: FrameIter) -> Self {
        Self { it, cur: Vec::new(), pos: 0, cur_off: 0, done: false, frames: 0 }
    }
    fn advance(&mut self) -> Result<bool> {
        while self.pos >= self.cur.len() {
            if self.done {
                return Ok(false);
            }
            match self.it.next_frame()? {
                Some((off, _len, data)) => {
                    self.cur = data;
                    self.pos = 0;
                    self.cur_off = off;
                    self.frames += 1;
                }
                None => {
                    self.done = true;
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
    /// (frame offset, offset inside the decompressed frame) of the next byte.
    pub fn loc(&mut self) -> Result<Option<(u64, u64)>> {
        if !self.advance()? {
            return Ok(None);
        }
        Ok(Some((self.cur_off, self.pos as u64)))
    }
    /// True if nothing but zero bytes remain.
    pub fn rest_is_zero(&mut self) -> Result<bool> {
        loop {
            if !self.advance()? {
                return Ok(true);
            }
            if self.cur[self.pos..].iter().any(|&b| b != 0) {
                return Ok(false);
            }
            self.pos = self.cur.len();
        }
    }
}

impl Read for PayloadStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self.advance() {
            Ok(true) => {}
            Ok(false) => return Ok(0),
            Err(e) => return Err(std::io::Error::other(e.to_string())),
        }
        let n = buf.len().min(self.cur.len() - self.pos);
        buf[..n].copy_from_slice(&self.cur[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}
