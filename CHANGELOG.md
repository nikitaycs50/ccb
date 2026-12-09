# Changelog

All notable changes to `ccb` (Claude Context Backup; 1.x: Cursor Context Backup) are documented here.

Format: [Keep a Changelog](https://keepachangelog.com/). Versioning: [SemVer](https://semver.org/).

## [Unreleased]

## [2.0.0] — Unreleased

**ccb is now Claude Context Backup**: a rewrite in Rust that backs up, restores, browses and cleans up **Claude Code** context by default, and keeps **Grok** and **Cursor** support at 1.x feature level under `ccb grok …` (alias `ccb cursor …`). Upgrade guide: [docs/MIGRATION.md](docs/MIGRATION.md).

### Breaking

- Unprefixed commands act on Claude Code. A plain `ccb backup` now backs up `~/.claude`, not Cursor. Use `ccb grok backup`, or set `default_source = "grok"` (config) / `CCB_DEFAULT_SOURCE=grok` to keep 1.x behaviour.
- The 1.x Cursor-only flags (`--global-only`, `-w/--workspace`, `--user-dir`, `--no-auto-close`) on a Claude command exit with code `2` and print the matching `ccb grok …` command.
- `ccb clean` on Claude data is an alias of `ccb prune`; the 1.x behaviour is `ccb grok clean`.
- Default backup folder is `~/ccb-backups/claude/` and `~/ccb-backups/grok/` (1.x: `./ccb-backups` in the current directory).
- Exit codes are documented and stable: `0`, `1`, `2` usage, `3` verify failed, `4` cancelled, `5` partial, `10` doctor warnings, `130` interrupted.
- ccb 1.x is no longer maintained. `ccb@1` (1.1.2) stays in the tap as a frozen, deprecated pin until 2027-12-31.

### Added

- **Claude Code backup:** parallel copy, BLAKE3 hashing and zstd compression in one pass; consistent while Claude Code is running (transcripts captured to their last complete line). Full, per project, per session, `--since DUR|DATE|last`, `--only KIND`, opt-in `--with-config` and redacted `--with-app-state`, rotation with `--keep N,DUR`, post-write verification.
- **Archive format:** frame-indexed `.tar.zst` with the manifest first. Standard `tar --zstd` reads it; ccb lists archives instantly and reads single files without decompressing everything. `.sha256` sidecar.
- **Restore:** `merge` (default, never loses live data), `overwrite`, `mirror`; per project, session or kind; `--remap OLD=NEW` and `--rewrite-cwd` for moved folders and new machines; plan preview; safety archive; journaled with automatic rollback; undo by restoring the safety archive; skips running sessions; refreshes modification times so Claude Code's cleanup doesn't delete restored sessions again.
- **`ccb browse`:** new TUI with Overview, Projects → Sessions → transcript viewer (outline, search, tool output, thinking, follow live), Archives with diff against live data and an interactive restore plan, background jobs with cancel and undo, fuzzy filter, command palette, action menu, mouse support, and dark, light, high-contrast and mono themes (auto-detected). Switch between Claude Code and Grok/Cursor with `` ` ``.
- **`ccb prune`:** by missing folder, age or size, per project or session; backs up first; never touches running sessions or the current project.
- **`ccb doctor`:** sizes, retention risk (`cleanupPeriodDays`), running sessions, missing projects, backup age, interrupted operations; exit `10` on warnings.
- **`ccb export`:** a session as Markdown or JSON, from live data or straight from an archive.
- **`ccb schedule`:** daily or hourly backups through launchd (macOS) or a systemd user timer (Linux); `brew services start ccb` also works.
- **`ccb recover`:** roll back or finish an operation interrupted by a crash.
- `--json` on every command, `--dry-run` everywhere, config file `~/.config/ccb/config.toml`.
- Shell completions (bash, zsh, fish) and man pages for every command, installed by Homebrew.
- Static Linux binaries (musl) for x86_64 and arm64, alongside macOS arm64 and x86_64.

### Changed (Grok / Cursor)

- Grok is detected first, then Cursor. `--user-dir` and `[grok] user_dir` choose explicitly.
- Zips stay compatible with 1.x in both directions; 2.0 adds a few manifest fields that 1.x ignores.
- `verify` also checks every database against the SHA-256 recorded in the manifest.
- The pre-restore safety zip contains only the databases that will be replaced.
- Databases are read once; hashing happens during the copy.

### Fixed (Grok / Cursor)

- Restore could leave a stale SQLite `-wal`/`-shm` next to the restored database, which SQLite might replay onto it. Restore now removes them (journaled) and refuses to run while the app has unsaved changes in its write-ahead log, unless `--force`.
- A failed restore now rolls back completely, including workspace folders it had created.
- The bundled SQLite is 3.54.1, which fixes CVE-2026-119375 (opening a database together with an untrusted `-wal` file).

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

[2.0.0]: https://github.com/nikitaycs50/ccb/releases/tag/v2.0.0
[1.1.2]: https://github.com/nikitaycs50/ccb/releases/tag/v1.1.2
[1.1.1]: https://github.com/nikitaycs50/ccb/releases/tag/v1.1.1
[1.1.0]: https://github.com/nikitaycs50/ccb/releases/tag/v1.1.0
[1.0.0]: https://github.com/nikitaycs50/ccb/releases/tag/v1.0.0
