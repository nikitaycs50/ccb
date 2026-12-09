//! Claude Code source for ccb (docs/v2/TRD.md §3, §5–§13).
#![allow(clippy::type_complexity)]

pub mod backup;
pub mod doctor;
pub mod export;
pub mod index;
pub mod layout;
pub mod live;
pub mod manifest;
pub mod prune;
pub mod restore;
pub mod root;
pub mod scan;
pub mod select;
pub mod transcript;
pub mod verify;

pub use root::ClaudeRoot;
pub use scan::{Inventory, Project, Session};

/// Display name.
pub const NAME: &str = "Claude Code";
