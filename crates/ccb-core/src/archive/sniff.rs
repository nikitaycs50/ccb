use crate::{IoCtx, Result};
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    /// ccb 2 Claude archive (.tar.zst)
    TarZst,
    /// zip (Grok / Cursor, any ccb version)
    Zip,
    Unknown,
}

pub fn sniff(path: &Path) -> Result<ArchiveKind> {
    let mut f = std::fs::File::open(path).ctx("open", path)?;
    let mut magic = [0u8; 4];
    let n = f.read(&mut magic).ctx("read", path)?;
    if n < 4 {
        return Ok(ArchiveKind::Unknown);
    }
    Ok(match magic {
        [0x28, 0xB5, 0x2F, 0xFD] => ArchiveKind::TarZst,
        [0x50, 0x4B, 0x03, 0x04] | [0x50, 0x4B, 0x05, 0x06] => ArchiveKind::Zip,
        _ => ArchiveKind::Unknown,
    })
}
