//! Grok (formerly Cursor) source for ccb: feature parity with ccb 1.1.2,
//! 1.x-compatible zip archives, with the 1.x defects fixed (TRD §4.5).

pub mod archive;
pub mod backup;
pub mod clean;
pub mod detect;
pub mod restore;
pub mod sqlite;
pub mod verify;
pub mod workspaces;

pub use detect::GrokInstall;
