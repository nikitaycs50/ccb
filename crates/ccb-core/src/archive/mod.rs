//! ccb archive container: a standard `.tar.zst` made of independent zstd
//! frames (docs/v2/TRD.md §8). Frame 0 holds `manifest.json`; each payload
//! entry is located by a `FrameRef`; the last frame holds the tar EOF marker.

pub mod frames;
pub mod reader;
pub mod sniff;
pub mod tarfmt;
pub mod writer;

pub use frames::{FrameEncoder, FrameRef};
pub use reader::{open_entry, read_manifest, scan_payload, ScanEntry};
pub use sniff::{sniff, ArchiveKind};
pub use writer::{ArchiveWriter, Finalized};

pub const MANIFEST_NAME: &str = "manifest.json";
