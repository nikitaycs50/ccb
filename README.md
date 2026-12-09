# ccb — Claude Context Backup

**Back up, restore, browse and clean up your coding-agent context** on macOS and Linux.

| Tool | Support | Commands |
|---|---|---|
| **Claude Code** | Default. Projects, sessions (transcripts, subagents, tool results), memory, checkpoints (file history), prompt history, todos, plans; optionally your config and `~/.claude.json` | `ccb backup`, `ccb restore`, `ccb browse`, … |
| **Grok** | 1.x feature level: SQLite-consistent backups of global and workspace storage | `ccb grok …` |
| **Cursor** | Same as Grok (Grok is Cursor's new name; ccb detects either) | `ccb grok …` or `ccb cursor …` |

Claude Code deletes sessions older than `cleanupPeriodDays` (30 days by default). `ccb` keeps them in fast, verified archives that you can browse and restore from, and gives you a terminal UI to explore and tidy everything.

```
 ccb  ◉ Claude Code  ○ Grok     1 Overview  2 Projects  3 Archives  4 Jobs              ⟳ indexing 62%
 Projects › ~/src/app
╭ Projects (31) · last ↓ ─────────────────────╮╭ Sessions (37) · last ↓ ──────────────────────╮╭ Details ──────────────────╮
│▌◆ ~/src/app                  12  512 MB  2h ││▌ Fix flaky login test   ● live       12m ago ││ Path  /Users/alice/src/app│
│ ◆ ~/old/proto  ✗ missing      4   88 MB 4mo ││  Refactor auth middleware             1d ago ││ Sessions 37 · 1 live      │
│   ~/work/api                  7   41 MB  3d ││  Migrate to Postgres 17  ⏳ 4d        26d ago ││ Memory   6 file(s)        │
╰─────────────────────────────────────────────╯╰──────────────────────────────────────────────╯╰───────────────────────────╯
 2 selected │ ⏎ open  space select  / filter  b backup  d delete  o resume  . actions  ? help  q quit
```

> **Upgrading from 1.x?** In 2.0, a plain `ccb backup` backs up **Claude Code**. Cursor/Grok users: use `ccb grok backup`, or set `default_source = "grok"`. See [docs/MIGRATION.md](docs/MIGRATION.md).

## Install

### Homebrew (macOS and Linux)

```bash
brew install nikitaycs50/tap/ccb
ccb version
```

Includes shell completions (bash, zsh, fish) and man pages (`man ccb`, `man ccb-backup`, …).

### From a release

Download `ccb-<version>-<target>.tar.xz` for your platform (`aarch64-apple-darwin`, `x86_64-apple-darwin`, `aarch64-unknown-linux-musl`, `x86_64-unknown-linux-musl`) from [Releases](https://github.com/nikitaycs50/ccb/releases), check it against `SHA256SUMS`, and put `ccb` on your `PATH`. Linux binaries are static.

### From source

```bash
cargo install --git https://github.com/nikitaycs50/ccb --locked ccb-cli
```

## Quick start

```bash
ccb doctor                         # what's in ~/.claude, and what retention will delete soon
ccb backup                         # full backup → ~/ccb-backups/claude/ccb-claude-<host>-<time>.tar.zst
ccb browse                         # explore projects, sessions, transcripts and archives
ccb restore ~/ccb-backups/claude   # merge the newest backup back (never loses live data)
brew services start ccb            # daily backups (or: ccb schedule install)
```

## What it does

- **Backup.** Copies, hashes (BLAKE3) and compresses (zstd) in one parallel pass. Live sessions are captured up to their last complete line, so a backup is consistent even while Claude Code is running. Full, per project (`-p`), per session (`-s`), incremental (`--since last`) or by kind (`--only memory`). Rotation with `--keep 14,30d`.
- **Restore.** Merge by default: adds missing sessions, extends shorter ones, and never overwrites newer live data. Use `--mode overwrite|mirror` when you want that. Shows the plan first, writes a safety archive of everything it touches, rolls back on failure, and can be undone. `--remap OLD=NEW` moves projects to a new folder or machine.
- **Browse** (`ccb browse`). Projects, sessions and a transcript viewer (outline, search, tool output, thinking); archive contents compared with live data; restore plans; background jobs; a command palette; mouse support and themes. Press `o` to resume a session in Claude Code.
- **Clean up.** `ccb prune --missing-only` removes projects whose folder is gone. Also `--older-than 90d`, `--larger-than 500mb`, and per session with `--sessions`. Always backs up first.
- **Check.** `ccb verify` re-hashes every file and checks every JSONL line. `ccb doctor` reports sizes, retention risk, live sessions and backup health.
- **Export.** `ccb export <session>` writes a readable Markdown (or JSON) transcript, from live data or straight from an archive.
- **Grok / Cursor.** `ccb grok backup | restore | list | verify | clean | prune | browse | doctor`, with 1.x-compatible zip archives.

Claude archives are standard `.tar.zst` files: `tar --zstd -xf <archive>` works without ccb. See [docs/ARCHIVE-FORMAT.md](docs/ARCHIVE-FORMAT.md).

## Documentation

| Doc | What's in it |
|---|---|
| [docs/HOW-TO.md](docs/HOW-TO.md) | Every command with examples: backup, restore, browse, prune, schedule, Grok/Cursor |
| [docs/SCOPE.md](docs/SCOPE.md) | Exactly what is and isn't backed up |
| [docs/SAFETY.md](docs/SAFETY.md) | Live sessions, journaling, rollback, safety archives, undo |
| [docs/ARCHIVE-FORMAT.md](docs/ARCHIVE-FORMAT.md) | Claude `.tar.zst` and Grok `.zip` formats |
| [docs/MIGRATION.md](docs/MIGRATION.md) | Upgrading from 1.x |
| [docs/ROADMAP.md](docs/ROADMAP.md) | What's next |
| [docs/v2/](docs/v2/README.md) | 2.0 design docs (PRD, TRD, TUI spec, distribution) |
| [docs/v1/](docs/v1/README.md) | Archived 1.x docs |

## Configuration

Optional, at `~/.config/ccb/config.toml` (or `--config`, or `CCB_CONFIG`):

```toml
default_source = "claude"        # or "grok" to keep 1.x behaviour for unprefixed commands
output_dir = "~/ccb-backups"     # claude/ and grok/ are appended

[claude]
level = 3                        # zstd level 1–19
keep = "14,30d"                  # rotation after each backup
with_config = false              # also back up settings.json, CLAUDE.md, agents, commands, skills
exclude = ["projects/*/*/tool-results/**"]

[claude.remap]                   # used on restore when the archive came from another home folder
"/Users/alice" = "/home/alice"

[grok]
user_dir = "~/Library/Application Support/Grok/User"

[tui]
theme = "auto"                   # auto, dark, light, high-contrast, mono
mouse = true
```

Environment: `CLAUDE_CONFIG_DIR` (Claude Code's own variable), `CCB_DEFAULT_SOURCE`, `CCB_OUTPUT_DIR`, `CCB_CONFIG`, `CCB_STATE_DIR`, `NO_COLOR`.

## Exit codes

`0` ok · `1` error · `2` usage error (including a 1.x Cursor flag on a Claude command) · `3` verify failed · `4` cancelled · `5` partial (conflicts or live files skipped) · `10` `doctor` found warnings · `130` interrupted.

## Not affiliated

ccb is an independent tool. It is not affiliated with or endorsed by the makers of Claude Code, Grok or Cursor. It reads their local files and never talks to their services.

## License

MIT, see [LICENSE](LICENSE). Changes: [CHANGELOG.md](CHANGELOG.md). Contributing: [CONTRIBUTING.md](CONTRIBUTING.md). Security: [SECURITY.md](SECURITY.md).
