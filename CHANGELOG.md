# Changelog

All notable changes to `ccb` (Claude Context Backup; 1.x: Cursor Context Backup) are documented here.

Format: [Keep a Changelog](https://keepachangelog.com/). Versioning: [SemVer](https://semver.org/).

## [Unreleased]

### 2.0.0 (in development, `v2` branch)

`ccb` now stands for **Claude Context Backup**. It supports Claude Code (default), Grok and Cursor.

- Full Rust rewrite as a Cargo workspace: `ccb-core`, `ccb-claude`, `ccb-grok`, `ccb-tui`, `ccb-cli`, plus `xtask`
- Claude Code: backup (frame-indexed `.tar.zst`, readable by standard `tar`), verify, list, restore (merge / overwrite / mirror, remap, safety archive, undo), prune, doctor, export, schedule, recover
- Grok / Cursor under `ccb grok …`: 1.x-compatible zips in both directions; restore moves stale `-wal`/`-shm` files aside (L19)
- New `ccb browse` TUI: overview, projects and sessions, transcript viewer, archives with restore plans, background jobs, command palette, mouse, themes
- Release tooling: CI and release workflows for macOS and Linux (arm64, x86_64), Homebrew formula template with completions, man pages, `brew services` and caveats; `ccb@1` formula
- Status, verification and deviations: [docs/v2/README.md](docs/v2/README.md#implementation-status-200-dev)

### Docs

- Planning documents for **ccb 2.0.0**, a Rust rewrite focused on Claude Code that keeps Cursor (now Grok) support: [docs/v2/](docs/v2/README.md) (PRD, TRD, TUI spec, Homebrew distribution, migration guide draft)
- 1.x docs gained a pointer to the 2.0 plan; 1.x behavior is unchanged

## [1.1.2] — 2026-08-04

Packaging release — `ccb` is ready for Homebrew distribution via `nikitaycs50/homebrew-tap`.

### Added

- GitHub Release workflow (`.github/workflows/release.yml`): tag `v*` → `make cross`, `SHA256SUMS`, attach darwin/linux amd64+arm64 binaries
- Makefile helpers: `make checksums`, `make release-dry`
- Homebrew formula draft (`packaging/homebrew/ccb.rb`) + `scripts/print-brew-formula.sh` for regenerating sha256s after each release

### Changed

- Install docs lead with Homebrew: `brew install nikitaycs50/tap/ccb` ([README](README.md), [HOW-TO](docs/HOW-TO.md)); release checklist covers tap updates ([VERSIONING](docs/VERSIONING.md))

## [1.1.1] — 2026-08-03

### Fixed

- Linux CI/build: `birthtime_linux.go` no longer references non-existent `Stat_t.Birthtim`; `DirCreatedTime` falls back to modification time as intended

## [1.1.0] — 2026-08-03

### Added

- `ccb browse` — full-screen dual-pane TUI for live workspace storage: list, stats, file contents, multi-select delete
- Shared `internal/workspaces` layer; `clean` refactored to use the same delete path
- `paths.MaxModTime`, `DirCreatedTime`, `ListFiles` for accurate workspace stats in the browser
- bubbletea/bubbles/lipgloss dependencies for the TUI

### Changed

- `clean` deletion logic extracted to `workspaces.Remove()` (behavior unchanged)
- Documentation reframe: “chat backup” → **Cursor context storage** ([docs/SCOPE.md](docs/SCOPE.md))

## [1.0.0] — 2026-08-03

### Added

- Initial release: `backup`, `restore`, `list`, `verify`, `clean`, `about`, `version`
- SQLite-safe snapshots (`VACUUM INTO`), zip archives with manifest
- Restore offers pre-restore safety zip (default Yes) with rollback on failure
- Full-width progress bars on backup and restore; colored help with `--no-color` / `NO_COLOR`
- Phased restore prompts (safety backup, extract/verify, overwrite confirm)
- macOS + Linux; incomplete workspace DBs skipped with a warning on full backup

[1.1.2]: https://github.com/nikitaycs50/ccb/releases/tag/v1.1.2
[1.1.1]: https://github.com/nikitaycs50/ccb/releases/tag/v1.1.1
[1.1.0]: https://github.com/nikitaycs50/ccb/releases/tag/v1.1.0
[1.0.0]: https://github.com/nikitaycs50/ccb/releases/tag/v1.0.0
