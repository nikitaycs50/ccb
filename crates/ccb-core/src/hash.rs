use crate::{IoCtx, Result};
use sha2::Digest;
use std::io::{Read, Write};
use std::path::Path;

pub fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Reader tee: hashes (BLAKE3) and counts everything read through it and can
/// forward each chunk to an observer (used to fuse indexing into backup).
pub struct HashingReader<'o, R> {
    inner: R,
    pub hasher: blake3::Hasher,
    pub count: u64,
    observer: Option<&'o mut dyn FnMut(&[u8])>,
}

impl<'o, R: Read> HashingReader<'o, R> {
    pub fn new(inner: R) -> Self {
        Self { inner, hasher: blake3::Hasher::new(), count: 0, observer: None }
    }
    pub fn with_observer(inner: R, obs: &'o mut dyn FnMut(&[u8])) -> Self {
        Self { inner, hasher: blake3::Hasher::new(), count: 0, observer: Some(obs) }
    }
    pub fn hex(&self) -> String {
        self.hasher.finalize().to_hex().to_string()
    }
}

impl<R: Read> Read for HashingReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.hasher.update(&buf[..n]);
            self.count += n as u64;
            if let Some(o) = self.observer.as_mut() {
                o(&buf[..n]);
            }
        }
        Ok(n)
    }
}

/// Writer tee hashing with BLAKE3.
pub struct HashingWriter<W> {
    pub inner: W,
    pub hasher: blake3::Hasher,
    pub count: u64,
}
impl<W: Write> HashingWriter<W> {
    pub fn new(inner: W) -> Self {
        Self { inner, hasher: blake3::Hasher::new(), count: 0 }
    }
    pub fn hex(&self) -> String {
        self.hasher.finalize().to_hex().to_string()
    }
}
impl<W: Write> Write for HashingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        self.count += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// Writer tee hashing with SHA-256 (archive sidecars, Grok manifests).
pub struct Sha256Writer<W> {
    pub inner: W,
    pub hasher: sha2::Sha256,
    pub count: u64,
}
impl<W: Write> Sha256Writer<W> {
    pub fn new(inner: W) -> Self {
        Self { inner, hasher: sha2::Sha256::new(), count: 0 }
    }
    pub fn finish_hex(self) -> (W, String) {
        (self.inner, hex(&self.hasher.finalize()))
    }
}
impl<W: Write> Write for Sha256Writer<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        self.count += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

pub fn blake3_reader(mut r: impl Read) -> std::io::Result<(String, u64)> {
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut n = 0u64;
    loop {
        let k = r.read(&mut buf)?;
        if k == 0 {
            break;
        }
        h.update(&buf[..k]);
        n += k as u64;
    }
    Ok((h.finalize().to_hex().to_string(), n))
}

pub fn blake3_file(p: &Path) -> Result<(String, u64)> {
    let f = std::fs::File::open(p).ctx("open", p)?;
    blake3_reader(f).ctx("read", p)
}

/// BLAKE3 of the first `len` bytes of a file.
pub fn blake3_prefix(p: &Path, len: u64) -> Result<String> {
    let f = std::fs::File::open(p).ctx("open", p)?;
    let (h, n) = blake3_reader(f.take(len)).ctx("read", p)?;
    if n != len {
        return Ok(String::new());
    }
    Ok(h)
}

pub fn sha256_reader(mut r: impl Read) -> std::io::Result<(String, u64)> {
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut n = 0u64;
    loop {
        let k = r.read(&mut buf)?;
        if k == 0 {
            break;
        }
        h.update(&buf[..k]);
        n += k as u64;
    }
    Ok((hex(&h.finalize()), n))
}

pub fn sha256_file(p: &Path) -> Result<(String, u64)> {
    let f = std::fs::File::open(p).ctx("open", p)?;
    sha256_reader(f).ctx("read", p)
}
