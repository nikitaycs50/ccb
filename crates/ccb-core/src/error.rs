use std::path::Path;

/// Every error carries enough context to tell the user what failed and why.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Usage(String),
    #[error("{query:?} is ambiguous; it matches:\n  {}\nuse a longer path, the full encoded dir, or the hash", matches.join("\n  "))]
    Ambiguous { query: String, matches: Vec<String> },
    #[error("not found: {0}")]
    NotFound(String),
    #[error("{op} {path}: {source}")]
    Io {
        path: String,
        op: &'static str,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid archive {archive}: {detail}")]
    Format { archive: String, detail: String },
    #[error("verification failed: {0}")]
    Verify(String),
    #[error("cancelled")]
    Cancelled,
    #[error("another ccb process is running (lock {0}); wait for it to finish or remove a stale lock")]
    Locked(String),
    #[error("an interrupted operation needs recovery (journal {0}); run `ccb recover` first")]
    OpenJournal(String),
    #[error("{cause}{}", rollback.as_ref().map(|r| format!("; ROLLBACK ALSO FAILED: {r} — run `ccb recover`")).unwrap_or_else(|| "; all changes were rolled back".into()))]
    RolledBack { cause: Box<Error>, rollback: Option<Box<Error>> },
    #[error("database: {0}")]
    Db(String),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// Process exit code (see docs/v2/TRD.md §15.3).
    pub fn exit_code(&self) -> i32 {
        match self {
            Error::Usage(_) | Error::Ambiguous { .. } => 2,
            Error::Verify(_) => 3,
            Error::Cancelled => 4,
            Error::RolledBack { cause, .. } => cause.exit_code().max(1),
            _ => 1,
        }
    }
    pub fn io(op: &'static str, path: &Path, source: std::io::Error) -> Self {
        Error::Io { path: path.display().to_string(), op, source }
    }
    pub fn other(s: impl Into<String>) -> Self {
        Error::Other(s.into())
    }
}

/// Attach an operation + path to io errors.
pub trait IoCtx<T> {
    fn ctx(self, op: &'static str, path: &Path) -> Result<T>;
}

impl<T> IoCtx<T> for std::result::Result<T, std::io::Error> {
    fn ctx(self, op: &'static str, path: &Path) -> Result<T> {
        self.map_err(|e| Error::io(op, path, e))
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Other(format!("json: {e}"))
    }
}
