# Cursor Context Backup (`ccb`)

**Scriptable backup, restore, and cleanup for Cursor context storage** on macOS and Linux.

![ccb browse — MC-style workspace browser TUI](images/tui.png)

Cursor persists composer/agent **context** (conversations, agent state, checkpoints, in-database artifacts) in local SQLite files (`state.vscdb`) with no official export. `ccb` creates consistent snapshots (even while Cursor is running), packages them as verified zip archives, and supports safe restore with automatic rollback. It does **not** back up your project source code or editor settings.

## What is backed up

- **Context storage** in `globalStorage/state.vscdb` and `workspaceStorage/<hash>/state.vscdb` (whole-file SQLite snapshots)
- Conversations, agent state, checkpoints, and artifacts **stored inside those databases**
- Per-project thread index + `workspace.json` mapping

See **[docs/SCOPE.md](docs/SCOPE.md)** for included / not-included details (attachments, project files, etc.).

## Critical mental model

| Store | Location | What it holds |
|-------|----------|---------------|
| **Global** | `globalStorage/state.vscdb` | Almost all **context** (`composerData`, `bubbleId`, `checkpointId`, `agentKv`, …) — often multi-GB |
| **Workspace** | `workspaceStorage/<hash>/state.vscdb` | Per-project **thread index** — context won't appear in UI without matching workspace DB |

**Both** are needed for a usable restore. A full default backup includes global + all workspaces.

## Install from source

Requires Go 1.22+ on macOS or Linux.

```bash
git clone https://github.com/nikitaycs50/ccb.git
cd ccb
make build
./bin/ccb version
```

Optional: `make install` puts `ccb` in your `GOPATH/bin`.

See **[docs/HOW-TO.md](docs/HOW-TO.md)** for prebuilt binaries (when available), cron, restore workflow, and troubleshooting.

## Quick start

```bash
# Full backup (recommended before OS migration or Cursor reset)
./bin/ccb backup

# Audit a backup
./bin/ccb list ./ccb-backups/ccb-myhost-20260803-142200.zip
./bin/ccb verify ./ccb-backups/ccb-myhost-20260803-142200.zip

# Restore (offers pre-restore safety zip; default Yes)
./bin/ccb restore ./ccb-backups/ccb-myhost-20260803-142200.zip

# Browse live workspace storage (interactive TUI)
./bin/ccb browse
```

## Commands

| Command | Description |
|---------|-------------|
| `ccb backup` | Snapshot global + workspace DBs into a zip |
| `ccb restore <zip>` | Overwrite live storage from archive (with safety net) |
| `ccb list <zip-or-dir>` | Print manifest without extracting |
| `ccb verify <zip>` | Zip CRC + SQLite integrity + schema checks |
| `ccb clean` | Remove stale workspace folders (never touches global) |
| `ccb browse` | Browse workspace storage interactively (MC-style TUI; see [screenshot](images/tui.png)) |
| `ccb about` | Explain what ccb is and how it works |
| `ccb --about` | Same as `ccb about` (root flag) |
| `ccb version` | Print version |

Common flags: `-o/--output`, `-y/--yes`, `--dry-run`, `-v/--verbose`, `--no-color`, `--reveal` / `--no-reveal` (macOS Finder, backup only)

Set `NO_COLOR=1` or pass `--no-color` to disable ANSI colors (also respected when output is not a TTY).

## Safety highlights

- SQLite **online backup** (`VACUUM INTO`) — not raw file copy — safe under WAL
- **Schema fail-loud** — global must look like Cursor context storage; incomplete workspaces are skipped with a warning
- **Pre-restore safety zip** — offered on restore (default Yes); skip only after extra confirm
- **Rollback** on integrity failure during restore
- **`clean` / `browse` never touch global storage**; `--backup-first` is on by default

## `--workspace` semantics

`ccb backup --workspace <path|hash>` archives **that workspace folder only** (no global). Use for pruning backups or workspace-specific snapshots. For full **context migration** you need a default full backup or `--global-only` plus workspace backups.

## Documentation

- [SCOPE.md](docs/SCOPE.md) — what context means; included / not included
- [HOW-TO.md](docs/HOW-TO.md) — installation and usage guide
- [ARCHIVE-FORMAT.md](docs/ARCHIVE-FORMAT.md) — zip layout and manifest schema
- [SAFETY.md](docs/SAFETY.md) — WAL, rollback, threat model
- [PRD.md](docs/PRD.md) — product requirements
- [ROADMAP.md](docs/ROADMAP.md) — planned features and ideas
- [VERSIONING.md](docs/VERSIONING.md) — how to bump patch/minor/major
- [CHANGELOG.md](CHANGELOG.md) — release history
- [CONTRIBUTING.md](CONTRIBUTING.md) — build and test for contributors
- [SECURITY.md](SECURITY.md) — sensitive data and reporting issues

## Non-goals (v1)

No cloud sync, no context parsing/search, no Windows, no merge-restore, no incremental backups.

## Testing

```bash
make test       # unit + integration tests (fake Cursor User dirs only)
make test-e2e   # CLI smoke: version, backup dry-run, list, verify, browse on temp data
```

Tests never touch your live Cursor storage.

## License

MIT License — see [LICENSE](LICENSE).

© 2026 [NikitaY](https://nikitay.com). No telemetry.
