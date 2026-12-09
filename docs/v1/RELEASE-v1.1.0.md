# Release Notes — v1.1.0

> **Archived 1.x documentation.** ccb 1.x (Go, Cursor only) is no longer maintained. Current docs: [README](../../README.md). Upgrading: [MIGRATION.md](../MIGRATION.md).

**Cursor Context Backup (`ccb`)** — interactive workspace browser.

Copyright (c) 2026 [NikitaY](https://nikitay.com)

## Features

![ccb browse TUI](images/tui.png)

- `ccb browse` — MC-style full-screen TUI for live `workspaceStorage/<hash>/` folders
  - Left pane: workspace list with project path, size, multi-select
  - Right pane: stats (hash, size, created, last used, project exists) and file listing
  - Keybindings: `j`/`k` move, `PgUp`/`PgDn` page, `s`/`t`/`p` sort, `Space` toggle, `a`/`A` select/clear, `/` filter, `d` delete, `q` quit
  - Non-TTY fallback: summary table + hint to run in a terminal
- Shared `internal/workspaces` package used by `browse` and `clean`
- `--missing-only`, `--backup-first`, `--dry-run`, `-y` flags aligned with `clean`

## Changed

- `clean` deletion refactored through `workspaces.Remove()` — same safeguards, same CLI behavior
- Docs updated for context-storage terminology and browse workflow

## Platforms

Same prebuilt targets as v1.0.0 (`make cross`):

- `ccb-darwin-amd64`
- `ccb-darwin-arm64`
- `ccb-linux-amd64`
- `ccb-linux-arm64`

## Upgrade notes

Drop-in upgrade from 1.0.0. No archive format changes. Binary size may increase slightly due to TUI libraries.

## Documentation

See [HOW-TO.md](HOW-TO.md) — **Browse workspaces** section.
