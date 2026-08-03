# PRD: Cursor Context Backup (`ccb`) CLI

Reference copy of the product requirements. See [HOW-TO.md](HOW-TO.md) for usage.

## Problem

Cursor stores chat/agent history locally in undocumented SQLite files (`state.vscdb`), split across global and per-workspace stores. No official export, sync, or backup mechanism.

## Goal

macOS/Linux CLI that backs up and restores Cursor chat-history data (`cursorDiskKV` content) safely, with progress feedback and confirmations, output as compressed zip. Supports pruning stale per-workspace storage.

## Commands

| Command | Purpose |
|---------|---------|
| `ccb backup` | Snapshot global + workspace DBs into zip |
| `ccb restore <zip>` | Overwrite restore with safety net |
| `ccb list <zip-or-dir>` | Manifest inspection |
| `ccb verify <zip>` | Integrity + schema validation |
| `ccb clean` | Remove stale workspace storage |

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

Cloud sync, chat parsing/search, editor file history, incremental backup, built-in scheduling.
