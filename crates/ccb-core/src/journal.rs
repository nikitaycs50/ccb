//! Journaled, reversible mutation of live files (TRD §11.6).
//!
//! Every write goes to a temp sibling and is renamed into place; replaced and
//! deleted files are kept as hidden "aside" siblings until commit, so a failed
//! or interrupted operation can always be rolled back (`ccb recover`).

use crate::{fsx, Error, IoCtx, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Add,
    Replace,
    Delete,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "j", rename_all = "snake_case")]
pub enum Rec {
    Begin { id: String, command: String, target_root: String, detail: String, started: String },
    Op { i: u64, action: Action, target: String, aside: Option<String>, created_dirs: Vec<String> },
    Done { i: u64 },
    Commit,
    RolledBack,
}

pub struct Journal {
    pub id: String,
    pub path: PathBuf,
    file: File,
    ops: Vec<(u64, Action, PathBuf, Option<PathBuf>, Vec<PathBuf>)>,
    next: u64,
    finished: bool,
    root: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenJournal {
    pub id: String,
    pub path: PathBuf,
    pub command: String,
    pub target_root: String,
    pub started: String,
    pub ops: usize,
}

fn rec_line(r: &Rec) -> Vec<u8> {
    let mut v = serde_json::to_vec(r).unwrap_or_default();
    v.push(b'\n');
    v
}

impl Journal {
    pub fn begin(command: &str, target_root: &Path, detail: &str) -> Result<Journal> {
        let dir = crate::paths::journal_dir();
        fsx::ensure_dir(&dir, true)?;
        let id = format!("{}-{}", crate::fmt::stamp(), &fsx::unique().replace('-', "")[..6.min(fsx::unique().len())]);
        let path = dir.join(format!("{id}.jsonl"));
        let file = OpenOptions::new().create_new(true).append(true).open(&path).ctx("create journal", &path)?;
        let mut j = Journal { id: id.clone(), path, file, ops: Vec::new(), next: 0, finished: false, root: target_root.to_path_buf() };
        j.append(&Rec::Begin {
            id,
            command: command.into(),
            target_root: target_root.display().to_string(),
            detail: detail.into(),
            started: crate::fmt::rfc3339(SystemTime::now()),
        })?;
        Ok(j)
    }

    fn append(&mut self, r: &Rec) -> Result<()> {
        self.file.write_all(&rec_line(r)).ctx("write journal", &self.path)?;
        self.file.sync_data().ctx("fsync journal", &self.path)
    }

    fn create_parents(&self, target: &Path) -> Result<Vec<PathBuf>> {
        let mut created = Vec::new();
        let mut p = target.parent().map(Path::to_path_buf);
        let mut missing = Vec::new();
        while let Some(d) = p {
            if d.exists() {
                break;
            }
            missing.push(d.clone());
            p = d.parent().map(Path::to_path_buf);
        }
        for d in missing.into_iter().rev() {
            fs::create_dir(&d).or_else(|e| if d.is_dir() { Ok(()) } else { Err(e) }).ctx("create dir", &d)?;
            created.push(d);
        }
        Ok(created)
    }

    /// Write `src` to `target` atomically; returns BLAKE3 of what was written.
    pub fn write_file(&mut self, target: &Path, src: &mut dyn Read, mtime: Option<SystemTime>, mode: u32) -> Result<String> {
        let exists = fs::symlink_metadata(target).is_ok();
        let i = self.next;
        self.next += 1;
        let aside = if exists { Some(fsx::sibling(target, "old")) } else { None };
        let created = if exists { Vec::new() } else { self.planned_parents(target) };
        let action = if exists { Action::Replace } else { Action::Add };
        self.append(&Rec::Op {
            i,
            action,
            target: target.display().to_string(),
            aside: aside.as_ref().map(|a| a.display().to_string()),
            created_dirs: created.iter().map(|d| d.display().to_string()).collect(),
        })?;
        self.ops.push((i, action, target.to_path_buf(), aside.clone(), created.clone()));
        let made = self.create_parents(target)?;
        debug_assert!(made.len() <= created.len() || created.is_empty());
        if let Some(a) = &aside {
            if fs::hard_link(target, a).is_err() {
                fs::copy(target, a).ctx("keep old copy", a)?;
            }
        }
        let tmp = fsx::sibling(target, "tmp");
        let res = (|| {
            let mut f = File::create(&tmp).ctx("create", &tmp)?;
            let mut hw = crate::hash::HashingWriter::new(&mut f);
            std::io::copy(src, &mut hw).ctx("write", &tmp)?;
            let h = hw.hex();
            f.sync_all().ctx("fsync", &tmp)?;
            drop(f);
            fsx::set_mode(&tmp, mode);
            if let Some(t) = mtime {
                fsx::set_mtime(&tmp, t)?;
            }
            fs::rename(&tmp, target).ctx("rename", target)?;
            if let Some(d) = target.parent() {
                fsx::fsync_dir(d)?;
            }
            Ok(h)
        })();
        if res.is_err() {
            let _ = fs::remove_file(&tmp);
            return res;
        }
        self.append(&Rec::Done { i })?;
        res
    }

    fn planned_parents(&self, target: &Path) -> Vec<PathBuf> {
        let mut v = Vec::new();
        let mut p = target.parent().map(Path::to_path_buf);
        while let Some(d) = p {
            if d.exists() {
                break;
            }
            v.push(d.clone());
            p = d.parent().map(Path::to_path_buf);
        }
        v.reverse();
        v
    }

    /// Move `target` aside (deleted at commit, restored on rollback).
    pub fn delete(&mut self, target: &Path) -> Result<()> {
        if fs::symlink_metadata(target).is_err() {
            return Ok(());
        }
        let i = self.next;
        self.next += 1;
        let aside = fsx::sibling(target, "del");
        self.append(&Rec::Op {
            i,
            action: Action::Delete,
            target: target.display().to_string(),
            aside: Some(aside.display().to_string()),
            created_dirs: vec![],
        })?;
        self.ops.push((i, Action::Delete, target.to_path_buf(), Some(aside.clone()), vec![]));
        fs::rename(target, &aside).ctx("move aside", target)?;
        if let Some(d) = target.parent() {
            fsx::fsync_dir(d)?;
        }
        self.append(&Rec::Done { i })?;
        Ok(())
    }

    pub fn commit(mut self) -> Result<()> {
        for (_, action, target, aside, _) in &self.ops {
            if let Some(a) = aside {
                remove_any(a);
            }
            if *action == Action::Delete {
                // Tidy an emptied session/project subdir, but never the root
                // or its top-level dirs (projects/, todos/, …).
                if let Some(parent) = target.parent() {
                    let deep = parent.strip_prefix(&self.root).map(|r| r.components().count() >= 2).unwrap_or(false);
                    if deep {
                        let _ = fs::remove_dir(parent);
                    }
                }
            }
        }
        self.append(&Rec::Commit)?;
        self.finished = true;
        let _ = fs::remove_file(&self.path);
        Ok(())
    }

    pub fn rollback(mut self) -> Result<()> {
        let ops = std::mem::take(&mut self.ops);
        let r = undo_ops(ops.into_iter().map(|(_, a, t, s, c)| (a, t, s, c)).collect());
        if r.is_ok() {
            self.append(&Rec::RolledBack)?;
            self.finished = true;
            let _ = fs::remove_file(&self.path);
        }
        r
    }
}

impl Drop for Journal {
    fn drop(&mut self) {
        // An unfinished journal stays on disk for `ccb recover`.
        let _ = self.finished;
    }
}

fn remove_any(p: &Path) {
    if p.is_dir() {
        let _ = fs::remove_dir_all(p);
    } else {
        let _ = fs::remove_file(p);
    }
}

type UndoOp = (Action, PathBuf, Option<PathBuf>, Vec<PathBuf>);

fn undo_ops(ops: Vec<UndoOp>) -> Result<()> {
    let mut first_err: Option<Error> = None;
    for (action, target, aside, created) in ops.into_iter().rev() {
        let r: Result<()> = (|| {
            match action {
                Action::Add => {
                    if target.exists() {
                        fs::remove_file(&target).ctx("remove", &target)?;
                    }
                    for d in created.iter().rev() {
                        let _ = fs::remove_dir(d);
                    }
                }
                Action::Replace | Action::Delete => {
                    if let Some(a) = &aside {
                        if fs::symlink_metadata(a).is_ok() {
                            fs::rename(a, &target).ctx("restore", &target)?;
                        }
                    }
                }
            }
            // stray temp files from an interrupted write
            if let (Some(dir), Some(name)) = (target.parent(), target.file_name()) {
                let prefix = format!(".{}.ccb-tmp-", name.to_string_lossy());
                if let Ok(rd) = fs::read_dir(dir) {
                    for e in rd.flatten() {
                        if e.file_name().to_string_lossy().starts_with(&prefix) {
                            let _ = fs::remove_file(e.path());
                        }
                    }
                }
            }
            Ok(())
        })();
        if let Err(e) = r {
            first_err.get_or_insert(e);
        }
    }
    match first_err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn parse_journal(path: &Path) -> Result<(Vec<Rec>, bool)> {
    let f = File::open(path).ctx("open journal", path)?;
    let mut recs = Vec::new();
    let mut closed = false;
    for line in BufReader::new(f).lines() {
        let line = line.ctx("read journal", path)?;
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<Rec>(&line) {
            Ok(r) => {
                if matches!(r, Rec::Commit | Rec::RolledBack) {
                    closed = true;
                }
                recs.push(r);
            }
            Err(_) => break, // torn last line
        }
    }
    Ok((recs, closed))
}

/// Journals that were neither committed nor rolled back.
pub fn open_journals() -> Vec<OpenJournal> {
    let dir = crate::paths::journal_dir();
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(&dir) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().and_then(|s| s.to_str()) != Some("jsonl") {
            continue;
        }
        if let Ok((recs, closed)) = parse_journal(&p) {
            if closed {
                let _ = fs::remove_file(&p);
                continue;
            }
            let mut oj = OpenJournal {
                id: p.file_stem().unwrap().to_string_lossy().to_string(),
                path: p.clone(),
                command: String::new(),
                target_root: String::new(),
                started: String::new(),
                ops: 0,
            };
            for r in &recs {
                match r {
                    Rec::Begin { command, target_root, started, .. } => {
                        oj.command = command.clone();
                        oj.target_root = target_root.clone();
                        oj.started = started.clone();
                    }
                    Rec::Op { .. } => oj.ops += 1,
                    _ => {}
                }
            }
            out.push(oj);
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// Fail if an unfinished journal exists (call before any mutation).
pub fn ensure_no_open() -> Result<()> {
    if let Some(j) = open_journals().into_iter().next() {
        return Err(Error::OpenJournal(j.id));
    }
    Ok(())
}

/// Roll back (default) or finalize (`resume`) an interrupted journal.
pub fn recover(id: &str, resume: bool) -> Result<usize> {
    let path = crate::paths::journal_dir().join(format!("{id}.jsonl"));
    let (recs, closed) = parse_journal(&path)?;
    if closed {
        let _ = fs::remove_file(&path);
        return Ok(0);
    }
    let mut ops: Vec<UndoOp> = Vec::new();
    for r in recs {
        if let Rec::Op { action, target, aside, created_dirs, .. } = r {
            ops.push((action, PathBuf::from(target), aside.map(PathBuf::from), created_dirs.into_iter().map(PathBuf::from).collect()));
        }
    }
    let n = ops.len();
    if resume {
        for (_, _, aside, _) in &ops {
            if let Some(a) = aside {
                remove_any(a);
            }
        }
    } else {
        undo_ops(ops)?;
    }
    let mut f = OpenOptions::new().append(true).open(&path).ctx("open journal", &path)?;
    f.write_all(&rec_line(if resume { &Rec::Commit } else { &Rec::RolledBack })).ctx("write journal", &path)?;
    drop(f);
    let _ = fs::remove_file(&path);
    Ok(n)
}
