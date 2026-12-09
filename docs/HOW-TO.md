# HOW-TO: ccb — Claude Context Backup

Task-oriented guide to every command. `ccb <command> --help` and `man ccb-<command>` give the full flag list.

- [Global flags](#global-flags)
- [Back up Claude Code](#back-up-claude-code)
- [List, verify, inspect](#list-verify-inspect)
- [Restore](#restore)
- [Browse (TUI)](#browse-tui)
- [Clean up (prune)](#clean-up-prune)
- [Doctor](#doctor)
- [Export a session](#export-a-session)
- [Scheduled backups](#scheduled-backups)
- [Recover an interrupted operation](#recover-an-interrupted-operation)
- [Grok and Cursor](#grok-and-cursor)
- [Scripting](#scripting)

## Global flags

Every command accepts:

| Flag | Meaning |
|---|---|
| `--claude-dir PATH` | Claude Code data directory. Default: `$CLAUDE_CONFIG_DIR`, otherwise `~/.claude` |
| `-o, --output DIR` | Backup directory. Default: `~/ccb-backups/claude` (or `…/grok`). Used as given |
| `-y, --yes` | Answer *yes* to ordinary confirmations. Destructive ones still ask |
| `--force` | Also skip destructive confirmations (for scripts) |
| `--dry-run` | Show the plan, write nothing |
| `--json` | One JSON document on stdout (see [Scripting](#scripting)) |
| `-q, --quiet` / `-v, --verbose` | Less / more output |
| `--no-color` | No colors (also `NO_COLOR=1`) |
| `--config PATH` | Config file. Default: `~/.config/ccb/config.toml` |

**Selectors.** `-p, --project SEL` accepts a project path (`~/src/app`), a folder name (`app`), the encoded directory name (`-Users-alice-src-app`), or `substring:TEXT`. If a selector matches more than one project, ccb lists them and exits with code 2. `-s, --session ID` accepts a full session id or a unique prefix.

**Durations and dates.** `7d`, `12h`, `6m` (months), `1y`, or a date such as `2026-12-01`. Sizes: `500mb`, `2gb`.

## Back up Claude Code

```bash
ccb backup                                # everything in ~/.claude that is context
ccb backup -y -q                          # no prompts, one line of output
ccb backup -p ~/src/app                   # one project (partial archive)
ccb backup -s 0f9c1e                      # one session (by id prefix)
ccb backup --since 7d                     # files changed in the last 7 days
ccb backup --since last                   # files changed since the previous backup of this ~/.claude
ccb backup --only memory --only todos     # only some kinds
ccb backup --with-config                  # also settings.json, CLAUDE.md, agents, commands, skills, …
ccb backup --with-app-state               # also ~/.claude.json (secrets redacted)
ccb backup --keep 14,30d                  # then delete older archives: keep the newest 14 OR anything < 30 days old
ccb backup -o /Volumes/Backup/claude --level 9
ccb backup --dry-run                      # what would be included, and how big
```

What's included and what never is: [SCOPE.md](SCOPE.md).

**Output.** `~/ccb-backups/claude/ccb-claude-<host>-<YYYYMMDD-HHMMSS>.tar.zst`, plus a `.sha256` sidecar (`shasum -a 256 -c` works). Scoped backups (`-p`, `-s`, `--since`, `--only`) get a `-partial` suffix. `--name STEM` picks your own file name.

**While Claude Code is running.** Backups are safe. A transcript being written is captured up to its last complete line; nothing in `~/.claude` is changed. A file that changes while it's being read is retried up to three times; if it never holds still, it's listed as skipped in the manifest (exit code `5`).

**Verification.** After writing, ccb re-reads the archive and checks every hash. `--no-verify` skips this.

**Speed knobs.** `--threads N` (default: all cores), `--mem 256mb` (memory budget for in-flight data), `--level 1–19` (zstd, default 3).

**Rotation** (`--keep N`, `DUR` or `N,DUR`) only removes `ccb-claude-*` full and partial archives of the same Claude directory in the same output folder. Safety (`pre-restore-*`) and `prune-*` archives are never rotated.

## List, verify, inspect

```bash
ccb list                                  # archives in ~/ccb-backups/claude, newest first
ccb list /Volumes/Backup/claude
ccb list ~/ccb-backups/claude/ccb-claude-mbp-20261209-101500.tar.zst            # projects in one archive
ccb list <archive> --sessions             # … with session titles and dates
ccb list <archive> --files                # every file
ccb list --live                           # live Claude Code projects (sizes, sessions, last activity)

ccb verify                                # newest archive
ccb verify <archive>                      # full check: hashes, zstd frames, every JSONL line
ccb verify <archive> --fast               # hashes only
```

`list` on one archive reads only its manifest (the first few KB), so it is instant even for multi-GB archives. `verify` exits `3` if anything is wrong. Both commands also accept Grok/Cursor `.zip` archives.

Without ccb: `tar --zstd -tvf <archive>` lists it, and `tar --zstd -xf <archive>` extracts it. Files are under `claude/…`; `manifest.json` describes everything.

## Restore

```bash
ccb restore ~/ccb-backups/claude                         # newest full backup in that folder
ccb restore <archive> --dry-run                          # the plan, per file, without writing
ccb restore <archive> -p ~/src/app                       # one project
ccb restore <archive> -s 0f9c1e                          # one session
ccb restore <archive> --only memory
ccb restore <archive> --to /tmp/claude-copy              # into another Claude directory
ccb restore <archive> --remap /Users/alice=/home/alice   # moved home folder / new machine
ccb restore <archive> --remap ~/old/app=~/src/app --rewrite-cwd
ccb restore <archive> --mode overwrite                   # archive wins where it differs
ccb restore <archive> --mode mirror                      # also delete live files not in the archive (scoped)
```

**Modes.**

| Mode | Missing locally | Archive has more lines (same session, live is a prefix) | Both changed | Only live |
|---|---|---|---|---|
| `merge` (default) | add | extend | per `--on-conflict` (default `skip`: keep live) | keep |
| `overwrite` | add | replace | replace | keep |
| `mirror` | add | replace | replace | **delete** |

In `merge` mode, `history.jsonl` is merged line by line (union, de-duplicated, in time order). `--on-conflict keep-both` writes the archived copy next to the live one as `<name>.ccb-<time>.<ext>`.

**Every restore:**
1. Shows the plan (add / extend / overwrite / delete / identical / conflict / live) and asks.
2. Skips sessions that are running right now (`--strict` makes that an error instead).
3. Writes a **safety archive** of every live file it will change or delete: `~/ccb-backups/claude/pre-restore-<time>.tar.zst`. `--no-safety` skips it and asks you to confirm.
4. Applies the change through a journal. If anything fails or you press Ctrl-C, everything rolls back.

**Undo a restore:** restore its safety archive.

```bash
ccb restore ~/ccb-backups/claude/pre-restore-20261209-101500.tar.zst
# → puts back the replaced files and removes the files that restore added
```

**Old sessions and Claude Code's cleanup.** Claude Code deletes transcripts older than `cleanupPeriodDays`. With the default `--mtime auto`, ccb gives restored transcripts that are older than that period a fresh modification time, so Claude Code doesn't delete them again at its next start. The plan says how many files this affects. `--mtime preserve` keeps the archived times; `--mtime touch` refreshes every restored file.

**Directories.** Given a folder, `restore` picks the newest **full** Claude backup in it. `--any-kind` also considers partial and safety archives. `--source claude|grok` chooses when the folder holds both kinds.

## Browse (TUI)

```bash
ccb browse                          # live Claude Code data
ccb browse --archive <archive>      # inside an archive, compared with live data
ccb browse -p ~/src/app             # start on a project
ccb browse --missing-only           # projects whose folder is gone
ccb browse --source grok            # start on the Grok/Cursor tab
ccb browse --theme light --no-mouse
```

Tabs: **1** Overview (sizes, retention risk, recent backups), **2** Projects → Sessions → transcript viewer, **3** Archives → contents → restore plan, **4** Jobs. Press **`** (or Ctrl-T) to switch between Claude Code and Grok/Cursor. Press **?** at any time for the full key list.

| Keys | Action |
|---|---|
| `j k ↑ ↓`, `g G`, `Ctrl-D Ctrl-U` | move, top/bottom, half page |
| `⏎ l →` / `esc h ←` | open / back |
| `space`, `a`, `A` | toggle selection, select all visible, clear |
| `/` | fuzzy filter. Tokens: `!missing`, `!live`, `!risk` |
| `s t p c` | sort by size, last activity, name, created (press again to reverse) |
| `b` / `B` | back up selection / everything (background job) |
| `d` | delete selection (backs up first) |
| `D` | delete **without** backup (type the name to confirm) |
| `u` | undo the last delete or restore |
| `R` | restore plan for the selected archive or items |
| `v` | verify archive |
| `P` | prune projects whose folder is gone |
| `o` | resume the session in Claude Code (`claude --resume`) |
| `e` / `E` | export Markdown / open in `$PAGER` |
| `f`, `y`, `Y` | reveal in Finder / file manager, copy id, copy path |
| `.` or right-click | action menu |
| `:` or `Ctrl-P` | command palette |
| `x` | cancel a job (Jobs tab) |
| `q` | quit (running jobs are cancelled and roll back) |

**Transcript viewer:** `]` `[` next/previous prompt, `space`/`⏎` expand tool output, `T` thinking, `O` outline, `F` follow a live session, `/` `n` `N` search.

**Restore plan:** `m` cycles merge → overwrite → mirror, `c` cycles conflict handling, `M` remaps the home folder, `i` shows identical files, `⏎` confirms.

Sessions show `● live` while Claude Code is running them, and `⏳ 4d` when Claude Code will delete them in 4 days.

## Clean up (prune)

```bash
ccb prune --missing-only --dry-run          # projects whose folder no longer exists
ccb prune --missing-only
ccb prune --older-than 90d                  # no activity for 90 days
ccb prune --larger-than 500mb --older-than 30d          # ALL criteria must match…
ccb prune --larger-than 500mb --older-than 30d --any    # …or ANY of them
ccb prune --sessions --older-than 60d -p ~/src/app      # individual sessions in one project
```

- Prune always writes `~/ccb-backups/claude/prune-<time>.tar.zst` first. Restore it to undo. `--no-backup-first` skips this and asks you to confirm.
- Never removes running sessions, or the project of the current directory unless you name it with `-p`.
- Removes the transcripts and the project's related checkpoints (`file-history/<session>`), todos and session environment. Shared files (`history.jsonl`, plans, paste cache) are left alone.
- `ccb clean` is an alias of `ccb prune`.

## Doctor

```bash
ccb doctor                 # Claude Code
ccb doctor --source grok
ccb doctor --source all
ccb doctor --json
```

Reports the Claude directory and its size by kind, Claude Code's version and `cleanupPeriodDays`, sessions that retention will delete within 7 days and whether they're backed up, running sessions, projects whose folder is gone, the newest backup and its age, scheduled-backup status, and interrupted operations. Exits `10` if there are warnings, so you can use it in monitoring.

## Export a session

```bash
ccb export 0f9c1e > session.md                        # live session, by id prefix
ccb export 0f9c1e -f ~/notes/login-fix.md
ccb export 0f9c1e --format json --tools full --thinking
ccb export ~/ccb-backups/claude/ccb-claude-mbp-20261209-101500.tar.zst:0f9c1e   # straight from an archive
```

`--tools full|summary|none` controls tool calls (default `summary`, one line each). `--thinking` includes thinking blocks.

## Scheduled backups

**Homebrew service** (simplest):

```bash
brew services start ccb        # daily: ccb backup --yes --quiet --since last --keep 14,30d
brew services info ccb
brew services stop ccb
```

**Or ccb's own scheduler** (launchd on macOS, a systemd user timer on Linux):

```bash
ccb schedule install                         # daily: ccb backup -y --quiet --keep 14,30d
ccb schedule install --every hourly
ccb schedule install -- --since last -o /Volumes/Backup/claude      # your own backup flags after --
ccb schedule install --source grok           # daily Grok/Cursor backup
ccb schedule status
ccb schedule remove
```

Logs go to `~/.local/state/ccb/schedule.log` (`$XDG_STATE_HOME/ccb`, or `CCB_STATE_DIR`). Use `ccb schedule install --dry-run` to see the job without installing it.

**cron** also works: `0 3 * * * /opt/homebrew/bin/ccb backup -y -q --keep 14,30d`.

## Recover an interrupted operation

Restores and prunes are journaled. If one was interrupted (power loss, `kill -9`), ccb refuses to start another mutating operation until you deal with it:

```bash
ccb recover                    # list interrupted operations
ccb recover <id>               # roll back (default)
ccb recover <id> --resume      # keep what was written and finish
```

## Grok and Cursor

Grok is Cursor's new name. ccb looks for Grok's data first and falls back to Cursor's:

| OS | Locations (first found wins) |
|---|---|
| macOS | `~/Library/Application Support/Grok/User`, `~/Library/Application Support/Cursor/User` |
| Linux | `~/.config/Grok/User`, `~/.config/Cursor/User` |

`--user-dir DIR` (or `[grok] user_dir` in the config) chooses explicitly. `ccb cursor …` is the same as `ccb grok …`.

```bash
ccb grok doctor                              # what was detected
ccb grok backup -y                           # → ~/ccb-backups/grok/ccb-<host>-<time>.zip
ccb grok backup --global-only
ccb grok backup -w ~/src/app                 # one workspace (project path or hash)
ccb grok list
ccb grok verify                              # CRC, SHA-256 and SQLite integrity of every database
ccb grok restore ~/ccb-backups/grok          # newest zip in the folder
ccb grok restore backup.zip -w ~/src/app
ccb grok clean --older-than 6m               # 1.x semantics: one backup zip per removed workspace
ccb grok clean --older-than 6m --missing-only
ccb grok prune --missing-only --larger-than 200mb
ccb grok browse                              # the TUI on the Grok tab
```

- Backups use SQLite's `VACUUM INTO`, so they are consistent even while the app is running.
- Restore verifies every database before touching anything, offers to quit the app, refuses to run if the app has unsaved changes in its write-ahead log (unless `--force`), writes a `pre-restore-<time>.zip` of only the databases it replaces, and rolls back on failure. Stale `-wal`/`-shm` files next to a replaced database are removed through the journal so SQLite can't replay them.
- `ccb restore <zip>`, `ccb list <zip>` and `ccb verify <zip>` detect Grok zips automatically, so 1.x habits keep working for archives.
- Zips are compatible with ccb 1.x in both directions.

To make unprefixed commands act on Grok/Cursor (1.x behaviour), set `default_source = "grok"` in the config or `CCB_DEFAULT_SOURCE=grok`. Use `ccb claude …` to reach Claude Code then.

## Scripting

`--json` prints exactly one JSON document on stdout; progress and prompts go to stderr.

```json
{ "schema": 1, "command": "backup", "source": "claude", "ok": true, "exit_code": 0, "result": { … }, "warnings": [] }
```

Non-interactive use: `-y` covers normal prompts. Destructive steps (overwrite, mirror, delete without backup) also need `--force`. Without a terminal and without those flags, ccb exits `2` with a message naming the flag it needs, instead of waiting for input. `ok` is true for exit codes 0, 5 and 10.

| Exit | Meaning |
|---|---|
| 0 | OK |
| 1 | Error |
| 2 | Usage error, ambiguous selector, a 1.x Cursor flag on a Claude command, or a confirmation needed without a terminal |
| 3 | Verification failed |
| 4 | Cancelled (you declined a confirmation) |
| 5 | Partial: conflicts skipped, running sessions skipped, or unstable files skipped |
| 10 | `doctor` found warnings |
| 130 | Interrupted (Ctrl-C); changes were rolled back |
