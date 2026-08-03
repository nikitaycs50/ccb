# Changelog

All notable changes to Cursor Context Backup (`ccb`) are documented here.

Format: [Keep a Changelog](https://keepachangelog.com/). Versioning: [SemVer](https://semver.org/).

## [Unreleased]

### Changed

- Documentation and CLI copy: reframe from "chat backup" to **Cursor context storage** (conversations, agent state, in-DB artifacts); add [docs/SCOPE.md](docs/SCOPE.md)

## [1.0.0] — 2026-08-03

### Added

- Initial release: `backup`, `restore`, `list`, `verify`, `clean`, `about`, `version`
- SQLite-safe snapshots (`VACUUM INTO`), zip archives with manifest
- Restore offers pre-restore safety zip (default Yes) with rollback on failure
- Full-width progress bars on backup and restore; colored help with `--no-color` / `NO_COLOR`
- Phased restore prompts (safety backup, extract/verify, overwrite confirm)
- macOS + Linux; incomplete workspace DBs skipped with a warning on full backup

[1.0.0]: https://github.com/nikitaycs50/ccb/releases/tag/v1.0.0
