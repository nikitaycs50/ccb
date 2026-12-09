use super::frames::{compress_frame, compressor, FrameRef, Sink};
use super::tarfmt;
use crate::hash::Sha256Writer;
use crate::{fsx, Error, IoCtx, Result};
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

/// Collects packed task outputs into a spool, then writes the final archive.
pub struct ArchiveWriter {
    dir: PathBuf,
    spool_path: PathBuf,
    spool: BufWriter<File>,
    spool_len: u64,
    level: i32,
}

#[derive(Debug, Clone)]
pub struct Finalized {
    pub path: PathBuf,
    pub sha256: String,
    pub size: u64,
}

impl ArchiveWriter {
    pub fn new(dir: &Path, stem: &str, level: i32) -> Result<Self> {
        fsx::ensure_dir(dir, true)?;
        let spool_path = dir.join(format!(".{stem}.ccb-tmp-{}.spool", fsx::unique()));
        let f = OpenOptions::new().create_new(true).write(true).read(true).open(&spool_path).ctx("create spool", &spool_path)?;
        Ok(Self { dir: dir.to_path_buf(), spool_path, spool: BufWriter::with_capacity(1 << 20, f), spool_len: 0, level })
    }

    pub fn spill_dir(&self) -> &Path {
        &self.dir
    }

    /// Append a task's frames; returns the locations rebased onto the payload.
    pub fn append(&mut self, mut sink: Sink, locs: Vec<FrameRef>) -> Result<Vec<FrameRef>> {
        let base = self.spool_len;
        let n = sink.len();
        sink.copy_to(&mut self.spool).ctx("write spool", &self.spool_path)?;
        self.spool_len += n;
        Ok(locs.into_iter().map(|l| FrameRef { off: l.off + base, ..l }).collect())
    }

    pub fn payload_len(&self) -> u64 {
        self.spool_len
    }

    /// Write `<final>` = frame0(manifest) + spool + EOF frame, atomically,
    /// plus `<final>.sha256`.
    pub fn finalize(self, manifest_json: &[u8], final_path: &Path, mtime: u64) -> Result<Finalized> {
        let ArchiveWriter { spool, spool_path, level, .. } = self;
        let res = (|| {
            let spool_file = spool.into_inner().map_err(|e| Error::io("flush spool", &spool_path, e.into_error()))?;
            drop(spool_file);
            let mut c = compressor(level)?;
            let mut frame0 = tarfmt::file_header(super::MANIFEST_NAME, manifest_json.len() as u64, 0o644, mtime);
            frame0.extend_from_slice(manifest_json);
            frame0.extend(std::iter::repeat_n(0u8, tarfmt::pad_len(manifest_json.len() as u64)));
            let frame0 = compress_frame(&mut c, &frame0)?;
            let eof = compress_frame(&mut c, &tarfmt::eof_marker())?;

            let partial = fsx::sibling(final_path, "tmp");
            let out = File::create(&partial).ctx("create", &partial)?;
            let mut w = Sha256Writer::new(BufWriter::with_capacity(1 << 20, out));
            let write_all = (|| -> std::io::Result<()> {
                w.write_all(&frame0)?;
                let mut sp = File::open(&spool_path)?;
                std::io::copy(&mut sp, &mut w)?;
                w.write_all(&eof)?;
                w.flush()
            })();
            if let Err(e) = write_all {
                let _ = fs::remove_file(&partial);
                return Err(Error::io("write archive", &partial, e));
            }
            let size = w.count;
            let (bw, sha) = w.finish_hex();
            let f = bw.into_inner().map_err(|e| Error::io("flush", &partial, e.into_error()))?;
            f.sync_all().ctx("fsync", &partial)?;
            drop(f);
            fsx::set_mode(&partial, 0o600);
            fs::rename(&partial, final_path).ctx("rename", final_path)?;
            let name = final_path.file_name().unwrap().to_string_lossy();
            let sidecar = PathBuf::from(format!("{}.sha256", final_path.display()));
            fsx::write_atomic(&sidecar, format!("{sha}  {name}\n").as_bytes(), 0o600)?;
            if let Some(d) = final_path.parent() {
                fsx::fsync_dir(d)?;
            }
            Ok(Finalized { path: final_path.to_path_buf(), sha256: sha, size })
        })();
        let _ = fs::remove_file(&spool_path);
        res
    }

    /// Abandon: remove the spool.
    pub fn abort(self) {
        let _ = fs::remove_file(&self.spool_path);
    }
}

/// Encode one in-memory file as a tar entry into an encoder.
pub fn write_mem_entry(enc: &mut super::FrameEncoder, path: &str, data: &[u8], mode: u32, mtime: u64) -> Result<usize> {
    let idx = enc.begin_entry();
    enc.write(&tarfmt::file_header(path, data.len() as u64, mode, mtime))?;
    enc.write(data)?;
    enc.write(&vec![0u8; tarfmt::pad_len(data.len() as u64)])?;
    enc.end_entry(idx);
    Ok(idx)
}
