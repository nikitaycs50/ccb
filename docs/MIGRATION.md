# Upgrading from ccb 1.x to 2.0

## At a glance

ccb 2.0 (**Claude Context Backup**) is a rewrite in Rust. Its main job is now backing up, restoring, browsing and cleaning up **Claude Code** context. Everything 1.x did for **Cursor**, now called **Grok**, is still available under `ccb grok …`, and your existing backups keep working.

| | 1.x | 2.0 |
|---|---|---|
| `ccb backup` | Backs up Cursor | **Backs up Claude Code** |
| Cursor / Grok backup | `ccb backup` | `ccb grok backup` (or `ccb cursor backup`) |
| `ccb restore <1.x zip>` | Restores Cursor | **Unchanged**: the archive type is detected automatically |
| `ccb list` / `ccb verify` | Cursor zips | Any ccb archive (Claude `.tar.zst` or Grok/Cursor `.zip`) |
| `ccb clean` | Cursor workspaces | Claude projects (alias of `ccb prune`); Cursor/Grok: `ccb grok clean` |
| `ccb browse` | Cursor workspaces | New TUI: Claude by default; press `` ` `` to switch to Grok |
| Default output dir | `./ccb-backups` (current directory) | `~/ccb-backups/claude/` and `~/ccb-backups/grok/` |
| Install | `brew install nikitaycs50/tap/ccb` | Same. `brew upgrade ccb` moves you to 2.0. |

## If you used ccb for Cursor (now Grok)

### Option A: switch commands (recommended)

Put `grok` after `ccb` for commands that act on live data:

| 1.x | 2.0 |
|---|---|
| `ccb backup -y -o ~/Backups/cursor` | `ccb grok backup -y -o ~/Backups/cursor` |
| `ccb backup --global-only` | `ccb grok backup --global-only` |
| `ccb backup -w ~/src/app` | `ccb grok backup -w ~/src/app` |
| `ccb clean --older-than 6m` | `ccb grok clean --older-than 6m` |
| `ccb browse --missing-only` | `ccb grok browse --missing-only` |
| `ccb restore backup.zip --global-only` | Unchanged (or `ccb grok restore …`) |
| `ccb list ./ccb-backups/` · `ccb verify x.zip` | Unchanged |

Cron example:

```cron
# 1.x
0 3 * * 0 /opt/homebrew/bin/ccb backup -y -o /Users/me/Backups/cursor
# 2.0
0 3 * * 0 /opt/homebrew/bin/ccb grok backup -y -o /Users/me/Backups/cursor
```

If you forget, the old Cursor-only flags (`--global-only`, `-w/--workspace`, `--user-dir`, `--no-auto-close`) fail on a plain `ccb backup` / `restore` with exit code 2, and ccb prints the exact `ccb grok …` command to use. **A plain `ccb backup -y` with none of those flags will back up Claude Code instead of Cursor.** Check your cron jobs.

### Option B: keep 1.x behavior for unprefixed commands

```toml
# ~/.config/ccb/config.toml
default_source = "grok"
```

or `export CCB_DEFAULT_SOURCE=grok`. Unprefixed commands then act on Grok/Cursor as in 1.x. Use `ccb claude …` to reach Claude Code.

### Option C: stay on 1.x (not recommended)

```bash
brew uninstall ccb
brew install nikitaycs50/tap/ccb@1
$(brew --prefix ccb@1)/bin/ccb version     # or: brew link --force ccb@1
```

ccb 1.x is **no longer maintained**: no fixes, including the stale-WAL restore fix below. `ccb@1` is a frozen pin to 1.1.2, deprecated, and will be removed after 2027-12-31.

### Grok vs Cursor folders

ccb looks for Grok's data first and falls back to Cursor's (`~/Library/Application Support/{Grok,Cursor}/User` on macOS, `~/.config/{Grok,Cursor}/User` on Linux). If you have both, ccb uses Grok and says so. Pass `--user-dir` to choose.

### Your existing backups

- Every 1.x zip lists, verifies and restores with 2.0: `ccb restore ./ccb-backups/ccb-host-20260803-142200.zip`.
- Grok zips written by 2.0 have the same layout and manifest fields, so **1.x can still restore them** if you ever downgrade.
- `ccb verify` is stricter in 2.0: it also checks every database against the SHA-256 recorded in the manifest. A 1.x zip that fails this check was corrupted after it was written. Keep a second copy if you have one.
- Backups now go to `~/ccb-backups/grok/` by default. Old ones stay where they are. To keep everything together: `mv ./ccb-backups/*.zip ~/ccb-backups/grok/`, or keep passing `-o`.

### Behavior improvements for Grok users

- The pre-restore safety zip contains only the databases that will be overwritten, so restores are much faster when you restore one workspace.
- A failed restore now rolls back completely, including workspace folders the restore had created.
- Restore removes stale SQLite `-wal`/`-shm` files next to a replaced database (through the journal, so a rollback brings them back), so SQLite can't replay old changes onto the restored file. It refuses to run while Grok/Cursor has unsaved changes in its write-ahead log, unless you pass `--force`.
- Backups read each database once (hashing happens during the copy), and the archive order is stable.
- `--json` output and documented exit codes on every command.

## If you are new, or use Claude Code

```bash
brew install nikitaycs50/tap/ccb
ccb doctor                 # what's in ~/.claude, what's at risk from retention cleanup
ccb backup                 # full backup → ~/ccb-backups/claude/
ccb browse                 # explore projects, sessions, transcripts; restore from archives
brew services start ccb    # daily backups (or: ccb schedule install --every daily)
```

Claude Code deletes old sessions automatically (`cleanupPeriodDays`, default 30 days). Schedule backups, and consider raising that setting.

## Exit codes (new in 2.0)

`0` ok · `1` error · `2` usage, or a 1.x flag on a Claude command · `3` verify failed · `4` cancelled · `5` partial success · `10` doctor warnings.

## FAQ

**Why does `ccb` now default to Claude Code?** Most of the use is now Claude Code context, and the risk there is higher: Claude Code deletes old transcripts by itself.

**Will `brew upgrade` break my cron job?** Only if the cron line is a plain `ccb backup` with no Cursor-specific flags. Change it to `ccb grok backup`, or set `default_source = "grok"`. Homebrew shows this notice when you upgrade.

**Is the Cursor/Grok support going away?** No. It is kept at 1.x feature level, with safety fixes. New features land for Claude Code first.
