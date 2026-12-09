# HOW-TO: Cursor Context Backup (`ccb`)

> **Applies to ccb 1.x (Cursor).** ccb 2.0, a Rust rewrite focused on Claude Code that keeps Cursor (now Grok) support, is being planned in [docs/v2/](v2/README.md). This page will be rewritten for 2.0 at release.

Complete installation and usage guide for macOS and Linux.

> **ccb** — Copyright (c) 2026 [NikitaY](https://nikitay.com)

## Requirements

- **macOS** or **Linux** (Windows not supported in v1)
- **Disk space**: at least 2× the size of your global `state.vscdb` (often 1–10+ GB)
- **Homebrew** (recommended) or a prebuilt binary; Go 1.22+ only if building from source

## Installation

### Homebrew (recommended)

```bash
brew install nikitaycs50/tap/ccb
ccb version
```

Upgrade later with:

```bash
brew update && brew upgrade ccb
```

### Prebuilt binary (GitHub Releases)

```bash
# Example: macOS Apple Silicon
curl -LO https://github.com/nikitaycs50/ccb/releases/download/v1.1.2/ccb-darwin-arm64
chmod +x ccb-darwin-arm64
sudo mv ccb-darwin-arm64 /usr/local/bin/ccb

ccb version
# ccb 1.1.2
```

Other release assets: `ccb-darwin-amd64`, `ccb-linux-arm64`, `ccb-linux-amd64`, and `SHA256SUMS`.

### From source

```bash
git clone https://github.com/nikitaycs50/ccb.git
cd ccb
make build
./bin/ccb --help

# Optional: install to GOPATH/bin
make install
```

## Where Cursor stores data

| OS | Cursor `User` directory |
|----|-------------------------|
| macOS | `~/Library/Application Support/Cursor/User` |
| Linux | `~/.config/Cursor/User` |

| Path | Contents |
|------|----------|
| `globalStorage/state.vscdb` | **Global context store** — `composerData`, `bubbleId`, `checkpointId`, `agentKv:`, etc. |
| `workspaceStorage/<hash>/state.vscdb` | **Thread index** — which composer threads appear for each project |
| `workspaceStorage/<hash>/workspace.json` | Maps hash → project folder path |

`ccb` backs up whole SQLite files (not parsed context). See [SCOPE.md](SCOPE.md) for what is included and [ARCHIVE-FORMAT.md](ARCHIVE-FORMAT.md) for zip layout.

## Backup

### Full backup (recommended)

Includes global + all workspace stores:

```bash
ccb backup
# Writes: ./ccb-backups/ccb-<hostname>-<YYYYMMDD-HHMMSS>.zip
```

### Options

```bash
ccb backup -o ~/Backups/cursor          # custom output directory
ccb backup --global-only                # global DB only
ccb backup -w /path/to/my/project       # one workspace only (NO global)
ccb backup --dry-run                    # show plan, no write
ccb backup -y                           # skip confirmation (auto-suffix if zip exists)
ccb backup -v                           # verbose + log file in output dir
ccb backup --reveal                     # macOS: open backup in Finder when done (no prompt)
ccb backup --no-reveal                  # macOS: skip Finder reveal prompt
```

On **macOS**, after a successful backup `ccb` asks `Reveal backup in Finder? [Y/n]` when run interactively. Press Enter for yes. Skipped with `-y` (cron/scripts) unless you pass `--reveal`.

### `--workspace` semantics (important)

`ccb backup --workspace <path|hash>` archives **that workspace folder only** — not the global DB.

- Use for: pre-delete backups during `clean`, workspace-specific snapshots
- For full **context migration**: run a **default full backup** (no flags) or combine `--global-only` with workspace backups

### Cron example

```cron
# Weekly backup, Sundays 3am
0 3 * * 0 /usr/local/bin/ccb backup -y -o /Users/me/Backups/cursor >> /Users/me/Backups/cursor/cron.log 2>&1
```

### Expected output

```
Backup plan:
  databases: 98
  approx size: 7.1 GB
  destination: ./ccb-backups/ccb-myhost-20260803-142200.zip
Proceed with backup? [y/N]: y
[1/98] global state.vscdb
snapshot global 6.9 GB / 6.9 GB (100%) 45.2 MB/s
...
Backup complete
  files: 98
  size: ~7.1 GB
  zip: ./ccb-backups/ccb-myhost-20260803-142200.zip
  sha256: abc123...
```

## List and verify

Audit backups before restoring:

```bash
# Single archive
ccb list ./ccb-backups/ccb-myhost-20260803-142200.zip

# All archives in a directory
ccb list ./ccb-backups/

# Deep validation (zip CRC + SQLite integrity + schema)
ccb verify ./ccb-backups/ccb-myhost-20260803-142200.zip
```

## Restore

**Destructive** — overwrites live Cursor storage.

```bash
ccb restore ./ccb-backups/ccb-myhost-20260803-142200.zip
```

### Workflow

1. Shows restore plan (archive, target paths, overwrite list)
2. Detects if Cursor is running → offers to quit
3. **Offers a safety backup** of current live data (recommended, default Yes) → `pre-restore-<timestamp>.zip`
4. Extracts & verifies each DB with a full-width progress bar
5. Confirms again before overwriting live files
6. Writes with progress; on failure → rolls back from the safety zip
7. Prints how to undo (`ccb restore <safety-zip>`)

### Options

```bash
ccb restore backup.zip --global-only           # global only
ccb restore backup.zip -w abc123def...         # one workspace
ccb restore backup.zip -y                      # skip confirmation
ccb restore backup.zip --dry-run                 # plan only
ccb restore backup.zip --no-auto-close           # don't offer to quit Cursor
ccb restore backup.zip --user-dir /path/to/User  # restore into alternate tree (testing)
```

### Migration between machines

1. On source: `ccb backup -y -o ~/migration`
2. Copy zip to target machine
3. On target: `ccb verify migration/ccb-*.zip`
4. **Quit Cursor** on target
5. `ccb restore migration/ccb-*.zip -y`

Restore is **overwrite-only** in v1 — no merge with existing context.

## Clean

Removes stale `workspaceStorage/<hash>/` folders. **Never touches global storage.**

```bash
ccb clean --older-than 6m
ccb clean --older-than 180d --missing-only
ccb clean --older-than 12m --dry-run
```

### Flags

| Flag | Default | Description |
|------|---------|-------------|
| `--older-than` | required | `3m`, `6m`, `12m`, or `Nd` (e.g. `180d`) |
| `--missing-only` | off | Include workspaces whose project folder no longer exists |
| `--backup-first` | **on** | Backup each candidate before delete |
| `--no-backup-first` | off | Skip backup — **requires extra confirmation even with `-y`** |
| `-o` | `./ccb-backups` | Where pre-delete backups go |

"Last used" = mtime of `state.vscdb` (Cursor rewrites on context activity).

When both `--older-than` and `--missing-only` are set, candidates match if **older than threshold OR project folder is missing**.

"Last used" for `clean` = mtime of `state.vscdb`. For `browse`, "last used" = **max mtime of any file** under the workspace dir.

## Browse workspaces

Interactive MC-style TUI for live `workspaceStorage/<hash>/` folders. Inspect stats and files, multi-select entries, and delete unused workspaces (e.g. projects no longer on disk). **Never touches global storage.**

![ccb browse TUI — workspace list, details, and file pane](../images/tui.png)

```bash
ccb browse
ccb browse --missing-only          # only workspaces whose project path is gone
ccb browse --dry-run               # delete plan only, no removal
ccb browse -y                      # skip delete confirmation in TUI
```

### Keybindings

| Key | Action |
|-----|--------|
| `j` / `k`, `↑` / `↓` | Move focus in workspace list (scrolls as needed) |
| `PgUp` / `PgDn` | Jump one page up/down in the list |
| `Home` / `End` | Jump to first/last workspace |
| `s` | Sort by size (toggle ↑/↓; largest/newest first by default) |
| `t` | Sort by last used date (toggle ↑/↓) |
| `p` | Sort by project path (A→Z) |
| `Space` | Toggle multi-select on focused row |
| `a` | Select all visible (after filter) |
| `A` | Clear selection |
| `/` | Filter by project path or hash |
| `Enter` | Refresh file list for focused workspace |
| `d` | Delete selected (or focused if none selected) |
| `h`, `?` | Show keybindings help |
| `q`, `Ctrl+C` | Quit |

Delete uses the same safeguards as `clean`: `--backup-first` on by default (workspace-only zips to `-o`), TUI confirmation before removal.

### Flags

| Flag | Default | Description |
|------|---------|-------------|
| `--user-dir` | OS default | Override Cursor User directory |
| `--missing-only` | off | Show only workspaces whose project folder no longer exists |
| `--backup-first` | **on** | Backup each workspace before delete |
| `--no-backup-first` | off | Skip backup — confirm dialog warns in TUI |
| `-y` / `--yes` | off | Skip delete confirmation in TUI |
| `--dry-run` | off | Show delete plan without removing |
| `-o` | `./ccb-backups` | Where pre-delete backups go |

### Non-TTY

When stdout/stdin are not a terminal (scripts, CI), `ccb browse` prints a summary table and exits — no broken half-TUI.

## Troubleshooting

### Cursor is running

Backup: warns and uses SQLite online backup (safe but closing Cursor is recommended).

Restore: offers to quit Cursor. If declined, warns that files may be re-locked immediately after restore.

### Schema fail-loud error

```
required table "cursorDiskKV" missing — unexpected Cursor schema
```

On **global** storage this means Cursor’s format may have changed — do not force backup; check for a newer `ccb`.

On **workspaces**, missing `cursorDiskKV` is normal for old/idle projects. Current `ccb` accepts those workspaces (ItemTable-only) and skips only truly broken ones with a warning during full backup.

### Disk full

Global DB can exceed 1 GB. Ensure ~2× free space in output directory.

### Permission errors

Ensure read access to Cursor User dir and write access to output directory.

### Restore rollback

If restore fails mid-way, `ccb` attempts rollback from `pre-restore-*.zip`. If rollback also fails, manually restore:

```bash
ccb restore ./ccb-backups/pre-restore-<timestamp>.zip -y
```

## FAQ

**Q: What is ccb?**  
A: Run `ccb about` or `ccb --about` for a full overview (problem, mental model, commands, safety).

**Q: How do I pick which workspaces to delete?**  
A: Run `ccb browse` for an interactive TUI, or use `ccb clean --older-than` for age-based batch removal.

**Q: Will my context appear after restore?**  
A: Only if you restore **both** global and the relevant workspace DBs. Global has content; workspace has the thread index.

**Q: Can I read/search context with ccb?**  
A: No — `ccb` moves bytes, not meaning. Use dedicated parsing tools if you need searchable exports.

**Q: Does ccb upload anything?**  
A: No telemetry. All operations are local.

**Q: What about Windows?**  
A: Out of scope for v1. Path detection and testing needed first.
