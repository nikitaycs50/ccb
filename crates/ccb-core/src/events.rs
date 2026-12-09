//! Core ↔ shell contract: the core reports progress and asks questions through
//! these traits; the CLI and TUI implement them.

use crate::{Error, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub enum Event {
    /// A new stage begins (e.g. "pack", "verify", "write").
    Stage {
        name: String,
        total_bytes: u64,
        total_items: u64,
    },
    /// Cumulative progress within the current stage.
    Progress {
        done_bytes: u64,
        done_items: u64,
        label: String,
    },
    Warn(String),
    Info(String),
    StageEnd,
}

pub trait Reporter: Send + Sync {
    fn event(&self, e: Event);
    fn warn(&self, msg: String) {
        self.event(Event::Warn(msg))
    }
    fn info(&self, msg: String) {
        self.event(Event::Info(msg))
    }
}

pub struct NullReporter;
impl Reporter for NullReporter {
    fn event(&self, _e: Event) {}
}

/// Collects warnings (useful for JSON output and tests).
#[derive(Default)]
pub struct CollectReporter(pub std::sync::Mutex<Vec<String>>);
impl Reporter for CollectReporter {
    fn event(&self, e: Event) {
        if let Event::Warn(w) = e {
            self.0.lock().unwrap().push(w);
        }
    }
}

#[derive(Debug, Clone)]
pub struct Question {
    pub text: String,
    /// `[Y/n]` when true, `[y/N]` when false.
    pub default_yes: bool,
    /// Required confirmations ignore `-y` (unless `--force`).
    pub required: bool,
}

impl Question {
    pub fn destructive(text: impl Into<String>) -> Self {
        Self { text: text.into(), default_yes: false, required: false }
    }
    pub fn recommended(text: impl Into<String>) -> Self {
        Self { text: text.into(), default_yes: true, required: false }
    }
    pub fn required(text: impl Into<String>) -> Self {
        Self { text: text.into(), default_yes: false, required: true }
    }
}

pub trait Prompter: Send + Sync {
    fn confirm(&self, q: &Question) -> Result<bool>;
}

/// Non-interactive prompter: `-y` semantics. Answers yes to everything except
/// required questions, which need `force`.
pub struct AutoPrompter {
    pub yes: bool,
    pub force: bool,
}
impl Prompter for AutoPrompter {
    fn confirm(&self, q: &Question) -> Result<bool> {
        if q.required {
            return if self.force { Ok(true) } else { Err(Error::Usage(format!("{} — this needs an interactive confirmation (or --force)", q.text))) };
        }
        if self.yes {
            Ok(true)
        } else {
            Ok(q.default_yes)
        }
    }
}

#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);
impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst)
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// Bundle passed to every mutating operation.
pub struct Io<'a> {
    pub reporter: &'a dyn Reporter,
    pub prompter: &'a dyn Prompter,
    pub cancel: &'a Cancel,
}

impl<'a> Io<'a> {
    pub fn ask(&self, q: Question) -> Result<()> {
        if self.prompter.confirm(&q)? {
            Ok(())
        } else {
            Err(Error::Cancelled)
        }
    }
}
