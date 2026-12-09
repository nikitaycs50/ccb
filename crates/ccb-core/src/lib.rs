//! ccb-core: the source-agnostic engine shared by the Claude and Grok sources,
//! the CLI and the TUI. Nothing in this crate prints, prompts or exits.
#![allow(clippy::type_complexity)]

pub mod archive;
pub mod config;
pub mod error;
pub mod events;
pub mod fmt;
pub mod fsx;
pub mod hash;
pub mod journal;
pub mod lock;
pub mod paths;
pub mod proc;
pub mod snapshot;

pub use error::{Error, IoCtx, Result};

/// Binary / formula name.
pub const TOOL_NAME: &str = "ccb";
/// Product name.
pub const PRODUCT: &str = "Claude Context Backup";
/// App version (single source: workspace Cargo.toml).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const COPYRIGHT: &str = "Copyright (c) 2026 NikitaY (https://nikitay.com)";
