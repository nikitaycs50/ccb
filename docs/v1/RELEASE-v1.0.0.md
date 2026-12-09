# Release Notes — v1.0.0

> **Archived 1.x documentation.** ccb 1.x (Go, Cursor only) is no longer maintained. Current docs: [README](../../README.md). Upgrading: [MIGRATION.md](../MIGRATION.md).

**Cursor Context Backup (`ccb`)** — initial release.

Copyright (c) 2026 [NikitaY](https://nikitay.com)

## Features

- `ccb backup` — SQLite-consistent snapshots (VACUUM INTO) of global + workspace context storage (`state.vscdb`)
- `ccb restore` — overwrite restore with offered pre-restore safety zip (default Yes) and rollback
- `ccb list` — manifest inspection without extraction
- `ccb verify` — zip CRC + SQLite integrity + schema validation
- `ccb clean` — prune stale workspace storage (never touches global)
- Progress bars with throughput (MB/s)
- Confirmation prompts with `-y` / `--dry-run` support
- Schema fail-loud on global; incomplete workspaces skipped with a warning on full backup

## Platforms

Prebuilt binaries (via `make cross`):

- `ccb-darwin-amd64`
- `ccb-darwin-arm64`
- `ccb-linux-amd64`
- `ccb-linux-arm64`

## Known limitations

- macOS and Linux only (no Windows)
- Restore is overwrite-only (no merge)
- `--workspace` backup excludes global DB by design
- No incremental/differential backups
- No cloud destinations

## Upgrade notes

First release — no migration needed.

## Documentation

- [README.md](README.md)
- [HOW-TO.md](HOW-TO.md)
- [ARCHIVE-FORMAT.md](ARCHIVE-FORMAT.md)
- [SAFETY.md](SAFETY.md)
- [SCOPE.md](SCOPE.md)
