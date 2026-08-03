# Changelog

All notable changes to Cursor Context Backup (`ccb`) are documented here.

Format: [Keep a Changelog](https://keepachangelog.com/). Versioning: [SemVer](https://semver.org/).

## [Unreleased]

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

[1.1.1]: https://github.com/nikitaycs50/ccb/releases/tag/v1.1.1
[1.1.0]: https://github.com/nikitaycs50/ccb/releases/tag/v1.1.0
[1.0.0]: https://github.com/nikitaycs50/ccb/releases/tag/v1.0.0
