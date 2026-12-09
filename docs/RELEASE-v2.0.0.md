# ccb 2.0.0 — Claude Context Backup

ccb is now **Claude Context Backup**: a ground-up rewrite in Rust for backing up, restoring, browsing and cleaning up **Claude Code** context: projects, sessions, subagents, memory, checkpoints, prompt history, todos and plans. **Grok** and **Cursor** are still supported at 1.x feature level under `ccb grok …`.

Claude Code deletes sessions older than `cleanupPeriodDays` (30 days by default). ccb keeps them.

## ⚠️ Read this if you used ccb 1.x for Cursor

**A plain `ccb backup` now backs up Claude Code, not Cursor.** If a cron job or script runs `ccb backup`, change it to `ccb grok backup` (or `ccb cursor backup`), or add `default_source = "grok"` to `~/.config/ccb/config.toml`. The old Cursor-only flags (`--global-only`, `-w`, `--user-dir`) on a plain command fail with exit code `2` and print the right command.

Your 1.x zips still list, verify and restore: `ccb restore <zip>` detects them. New Grok/Cursor backups go to `~/ccb-backups/grok/`, and 1.x can still read them.

Full guide: [docs/MIGRATION.md](https://github.com/nikitaycs50/ccb/blob/main/docs/MIGRATION.md)

## Install or upgrade

```bash
brew install nikitaycs50/tap/ccb      # new
brew upgrade ccb                      # from 1.x
ccb doctor                            # what's in ~/.claude, what's at risk
ccb backup                            # → ~/ccb-backups/claude/
ccb browse                            # the new TUI
brew services start ccb               # daily backups
```

macOS (Apple silicon, Intel) and Linux (x86_64, arm64; static binaries). Homebrew installs completions for bash, zsh and fish and man pages for every command.

## Highlights

- **Fast, consistent backups** while Claude Code is running: one parallel pass that copies, hashes (BLAKE3) and compresses (zstd); transcripts captured to their last complete line; verified after writing. Full, per project, per session, incremental (`--since last`), with rotation (`--keep 14,30d`).
- **Open archives:** standard `.tar.zst` that `tar --zstd -xf` extracts without ccb, with a manifest ccb reads instantly.
- **Restore that can't lose data:** merge by default, a plan before anything changes, a safety archive, automatic rollback on failure, undo, running sessions left alone, and moving projects between folders or machines with `--remap`.
- **A new TUI (`ccb browse`):** projects, sessions and a full transcript viewer; archives compared with live data; interactive restore plans; background jobs with undo; fuzzy filter, command palette, mouse support and themes. Press `o` to resume a session in Claude Code.
- **Housekeeping:** `ccb prune` for projects whose folder is gone, or by age or size (backs up first); `ccb doctor` shows retention risk and backup health; `ccb export` turns a session into Markdown.
- **Automation:** `--json` and `--dry-run` everywhere, documented exit codes, `ccb schedule` (launchd / systemd) or `brew services`.

## Grok / Cursor

- Grok is detected first, then Cursor.
- **Fixed:** restore could leave a stale SQLite write-ahead log next to the restored database. It is now removed safely, and restore refuses to run while the app has unsaved changes in it.
- Faster restores (the safety zip holds only the databases being replaced), complete rollback on failure, and stricter `verify` (SHA-256 of every database).

## 1.x

ccb 1.x is no longer maintained. If you really need it, `brew install nikitaycs50/tap/ccb@1` installs 1.1.2 (deprecated, removed after 2027-12-31).

Full list of changes: [CHANGELOG.md](https://github.com/nikitaycs50/ccb/blob/main/CHANGELOG.md). Docs: [README](https://github.com/nikitaycs50/ccb#readme) · [HOW-TO](https://github.com/nikitaycs50/ccb/blob/main/docs/HOW-TO.md).

ccb is an independent tool, not affiliated with the makers of Claude Code, Grok or Cursor.
