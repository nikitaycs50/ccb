# PRD: Cursor Context Backup (`ccb`) CLI

> **Applies to ccb 1.x (Cursor, Go).** ccb 2.0, a Rust rewrite focused on Claude Code that keeps Cursor (now Grok) support, is being planned in [docs/v2/](v2/README.md). This page will be rewritten for 2.0 at release. The 2.0 PRD is [v2/PRD.md](v2/PRD.md).

Reference copy of the product requirements. See [HOW-TO.md](HOW-TO.md) for usage and [SCOPE.md](SCOPE.md) for what context means.

## Problem

Cursor stores composer/agent **context** locally in undocumented SQLite files (`state.vscdb`), split across global and per-workspace stores. No official export, sync, or backup mechanism.

## Goal

macOS/Linux CLI that backs up and restores Cursor **context storage** (`cursorDiskKV` and related SQLite content) safely, with progress feedback and confirmations, output as compressed zip. Supports pruning stale per-workspace storage.

## Commands

| Command | Purpose |
|---------|---------|
| `ccb backup` | Snapshot global + workspace DBs into zip |
| `ccb restore <zip>` | Overwrite restore with safety net |
| `ccb list <zip-or-dir>` | Manifest inspection |
| `ccb verify <zip>` | Integrity + schema validation |
| `ccb clean` | Remove stale workspace storage |
| `ccb browse` | Interactive TUI to browse and delete workspace storage |

## Key decisions

- **Go** implementation — single static binary, embedded zip/SQLite (modernc.org/sqlite)
- **VACUUM INTO** for consistent copies under WAL
- **Schema fail-loud** — refuse to write on unexpected schema
- **Restore overwrite-only** — no merge in v1
- **`--workspace`** — workspace folder only, no global (matches clean pre-delete backups)
- **Windows** out of scope for v1

## Archive format

See [ARCHIVE-FORMAT.md](ARCHIVE-FORMAT.md).

## Non-goals

Cloud sync, context parsing/search, editor file history, incremental backup, built-in scheduling.
