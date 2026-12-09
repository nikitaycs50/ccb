# PRD: `ccb` 2.0.0, a Rust rewrite with Claude Code first

| | |
|---|---|
| **Status** | Draft for review. No code has been written yet. |
| **Date** | 2026-12-09 |
| **Release** | `ccb` **2.0.0** (major, breaking). It replaces the Go 1.x line. |
| **Companion docs** | [TRD.md](TRD.md) (technical design) · [TUI.md](TUI.md) (TUI spec) · [DISTRIBUTION.md](DISTRIBUTION.md) (Homebrew and releases) · [MIGRATION.md](MIGRATION.md) (1.x → 2.0) |
| **Previous product** | `ccb` 1.1.2: Cursor Context Backup (Go). See [../PRD.md](../PRD.md). |

---

## 1. Summary

`ccb` 2.0.0 is a full rewrite in **Rust**. It keeps the binary name (`ccb`), the repository and the Homebrew tap (`brew install nikitaycs50/tap/ccb`), but changes what the product is about:

- **Claude Code first.** Back up, verify, restore, browse and clean up everything Claude Code keeps under `~/.claude`: session transcripts, subagents, auto-memory, file-history checkpoints, todos, plans, prompt history and, as an opt-in, user config.
- **Grok compatibility (formerly Cursor).** Everything 1.x does today for Cursor stays available for Grok under `ccb grok …`: SQLite-consistent backups, restore with safety net and rollback, list, verify, clean and browse. Archives made by 1.x stay readable and restorable.
- **A best-in-class TUI.** `ccb browse` becomes the main way to explore and manage coding-agent context: projects, sessions, a transcript viewer, archives, diffs, background jobs. It should be fast with 100k sessions. [TUI.md](TUI.md) has the spec.
- **Built for speed.** Single-pass copy, hash and compress, parallel across files; seekable archives; an incremental index. §9 has the targets.
- **Distributed through Homebrew on macOS and Linux** (minimum), with shell completions, a man page and an optional scheduled-backup service.

**Name proposal.** Keep the acronym `ccb` and change the meaning from "Cursor Context Backup" to **"Coding Context Backup"**. That fits both sources, keeps the brew name and the muscle memory, and avoids putting a third-party trademark ("Claude", "Grok") in the product name. The docs say "for Claude Code and Grok" plus a "not affiliated" note. **Decision needed: §15, Q1.**

## 2. Background

### 2.1 What 1.x proved

`ccb` 1.x (Go, about 8.5k LOC) shipped `backup`, `restore`, `list`, `verify`, `clean`, `browse`, `about` and `version` for Cursor's SQLite context stores. These product ideas carry into 2.0 unchanged:

- **Moving bytes is safer than reading meaning.** Correctness never depends on undocumented internals.
- **Fail loudly on an unexpected schema**; skip broken secondary items with a warning.
- **Safety net on every destructive action.** The pre-restore safety archive defaults to Yes, failures roll back, and clean and browse back up first by default.
- **Friendly and scriptable at once.** `--dry-run` and `-y` everywhere, byte-weighted progress, colored help that respects `NO_COLOR`, and a plain table when browse has no TTY.
- **One static binary.** Homebrew tap, `SHA256SUMS`, no network, no telemetry.

Gaps found in the 1.x code become 2.0 requirements: verify ignores the manifest hashes; rollback leaves behind files that the restore created; the safety backup is too broad; archive order is non-deterministic; there is no format version, no `--json` and no exit codes; and the default output dir is relative to the cwd. [TRD §2.3](TRD.md#23-lessons-learned-verified-against-the-source-each-one-is-a-requirement-for-ccb-20) lists them with file references.

### 2.2 Why Claude Code is now the focus

Claude Code keeps all session context locally, in undocumented and version-dependent files under `~/.claude/` (or `$CLAUDE_CONFIG_DIR`). Users lose it through:

1. **Automatic retention cleanup.** Claude Code deletes transcripts older than `cleanupPeriodDays` (default 30) at startup. Most users don't know this.
2. **Machine migration or reinstall.** There is no export or sync. Copying `~/.claude` by hand also copies credentials and caches, and the copy breaks when the home path changes.
3. **Path changes.** Sessions are keyed by an encoded absolute project path. Moving a repo, or moving to a machine with a different home dir, orphans the sessions so `claude --resume` no longer finds them.
4. **Manual cleanup.** `~/.claude/projects` grows large (about 600 MB on one sample machine; heavy users will pass several GB). Users delete it blindly to reclaim space.

### 2.3 Why Rust

The Claude workload is many files, I/O-bound, compressible text (JSONL compresses about 8–15× with zstd), plus a light parse for indexing. A TUI that has to stay fluid across 100k sessions also benefits from predictable memory and no GC pauses. Rust gives safe parallelism (`rayon`), frame-level zstd, zero-copy JSON field extraction, `ratatui` for the TUI and a small static binary. Most of the speed comes from the algorithm: single pass, parallel stages, seekable archives, incremental indexing. Rust makes those designs safe to build.

## 3. Goals and non-goals (2.0.0)

### Goals

| # | Goal |
|---|---|
| G1 | **Never lose Claude Code context.** Make complete, verified, restorable backups trivial, including scheduled ones. |
| G2 | **Restore safely.** Merge by default, never clobber silently, safety archive and rollback, verified results. |
| G3 | **Move context between machines and paths** (`--remap`), so `claude --resume` works after migration. |
| G4 | **Best-in-class TUI** for exploring, reading, backing up, restoring and pruning context ([TUI.md](TUI.md)). |
| G5 | **Reclaim space safely** with backup-first pruning of orphaned or stale projects and sessions. |
| G6 | **Keep Grok (formerly Cursor) users whole.** Feature parity with 1.x under `ccb grok`; 1.x archives stay readable and restorable. |
| G7 | **Fast** (§9) and **scriptable** (`--json`, stable exit codes, cron, launchd and systemd friendly). |
| G8 | **Homebrew on macOS and Linux** as the primary install path, with completions, a man page and an upgrade path from 1.1.2 ([DISTRIBUTION.md](DISTRIBUTION.md)). |

### Non-goals (2.0.0)

- Cloud sync or remote destinations. Users point `-o` at a synced folder.
- Backing up project source code or in-repo `.claude/` and `CLAUDE.md` (they belong in git).
- Backing up credentials. `.credentials.json` and the OS keychain are **never** included.
- Windows. The design must not block it; target is 2.x.
- Merge-restore for Grok. Grok stays overwrite-only, as in 1.x.
- A chunk-level dedup repository, archive encryption, or full-text search across all transcripts. Planned for 2.1+ (§13).
- Sources other than Claude Code and Grok. The source seam makes them possible later.

## 4. Users and jobs-to-be-done

| Persona | Job | Key features |
|---|---|---|
| **Daily Claude Code dev** | "Don't let 30-day cleanup eat my sessions." | `ccb schedule`, `doctor` retention warning, `--since last` |
| **Machine migrator** | "Move my Claude context to a new laptop with a different home dir." | `backup`, `verify`, `restore --remap` |
| **Explorer** | "Find and read that session from three weeks ago, then resume it." | `browse`: fuzzy filter, transcript viewer, `o` to resume in Claude Code |
| **Space reclaimer** | "`~/.claude` is 3 GB; drop old or orphaned stuff safely." | `browse` overview + prune, `prune --missing-only` |
| **Recoverer** | "I deleted one project's sessions; get just those back." | Browse an archive in the TUI, restore selected sessions (merge) |
| **Scripter** | "Nightly backups, alert on failure." | `-y`, `--json`, exit codes, `brew services` / `schedule` |
| **Grok (Cursor) user on 1.x** | "Keep doing what `ccb` did for me." | `ccb grok backup/restore/list/verify/clean/browse`, 1.x zips restore as before |

## 5. Sources and mental model

### 5.1 Claude Code (primary source, `claude`)

| Layer | Location (under the Claude root) | Holds | Needed to resume? |
|---|---|---|---|
| **Transcripts** | `projects/<enc>/<sid>.jsonl` | Every record of a session | **Yes**, the core |
| **Session side-data** | `projects/<enc>/<sid>/subagents/*`, `tool-results/*` | Subagent transcripts and metadata, spilled tool outputs | Yes, for full fidelity |
| **Project memory** | `projects/<enc>/memory/*.md` | Auto-memory loaded into future sessions | Yes |
| **Checkpoints** | `file-history/<sid>/<hash>@vN` | File versions behind rewind | For rewind |
| **Todos / plans** | `todos/`, `plans/` | Task lists, plan-mode output | Nice to have |
| **Prompt history** | `history.jsonl`, `paste-cache/` | Up-arrow history, pasted blobs | Nice to have |
| **Config** (opt-in) | `settings.json`, `CLAUDE.md`, `agents/`, `commands/`, `skills/`, `output-styles/`, `keybindings.json`, hook scripts | User customization | No |
| **App state** (opt-in, sensitive) | `~/.claude.json` | Per-project trust, allowed tools, MCP servers | No |

**Project identity is the absolute path.** The folder name is a lossy encoding of it (every character that is not alphanumeric becomes `-`). `ccb` records the real path, taken from transcript `cwd` fields, so restore and remap work correctly.

### 5.2 Grok (formerly Cursor; compatibility source, `grok`, alias `cursor`)

The same model as 1.x ([../SCOPE.md](../SCOPE.md)):

| Store | Location (under the editor's `User` dir) | Holds |
|---|---|---|
| **Global** | `globalStorage/state.vscdb` | Almost all context (`composerData`, `bubbleId`, `checkpointId`, `agentKv`, …), often multi-GB |
| **Workspace** | `workspaceStorage/<hash>/state.vscdb` + `workspace.json` | Per-project thread index and the hash → folder mapping |

The `User` dir is detected by probing the Grok location first, then the legacy Cursor location. `--user-dir` overrides it. The exact Grok paths and process name are **to be confirmed** (§15, Q2).

## 6. Claude scope

### 6.1 Default backup set ("context" tier)

`projects/**` (transcripts, subagents, tool-results, memory), `file-history/**`, `todos/**`, `plans/**`, `history.jsonl`, `paste-cache/**`, `session-env/**`.

### 6.2 Opt-in tiers

- `--with-config`: `settings.json`, `CLAUDE.md`, `agents/`, `commands/`, `skills/`, `output-styles/`, `keybindings.json`, hook and statusline scripts under the root, and plugin manifests (not plugin caches or marketplace clones).
- `--with-app-state`: `~/.claude.json`, **redacted by default**: `mcpServers.*.env` and `headers`, `oauthAccount`, `userID` and `machineID` are removed. `--no-redact` needs a confirmation.

### 6.3 Never included (hard deny list)

`.credentials.json` and any key or token file, `statsig/`, `telemetry/`, `cache/`, `debug/`, `shell-snapshots/`, `ide/`, `sessions/` (live process registry), `daemon/`, `downloads/`, `backups/`, `.DS_Store`. The credential entries cannot be overridden.

### 6.4 Unknown future content

New *top-level* directories are reported (by `doctor` and `backup -v`) but not included unless `--include <glob>` is given. New files *inside* known context directories are included automatically.

## 7. Functional requirements

Priority: **P0** blocks 2.0.0 · **P1** in 2.0.0 · **P2** 2.1+ · **P3** later.

### 7.1 Command shape and source selection

```
ccb <command> …            → Claude Code (default source)
ccb grok <command> …       → Grok (formerly Cursor); alias: ccb cursor <command> …
ccb claude <command> …     → Claude Code explicitly (useful when default_source = "grok")
ccb list|verify|restore <archive>   → source auto-detected from the archive (1.x zips → Grok)
```

| ID | Requirement | Pri |
|---|---|---|
| S1 | The default source is Claude Code. `ccb grok …` and `ccb cursor …` run the Grok source with 1.x-compatible flags. | P0 |
| S2 | `list`, `verify` and `restore` detect the source from the archive. 1.x `ccb-*.zip` files work with no flags. | P0 |
| S3 | 1.x-only flags on a Claude command (`--global-only`, `-w/--workspace`, `--user-dir`, `--no-auto-close`) fail with code 2 and print the exact `ccb grok …` equivalent. This catches most 1.x cron lines (see [MIGRATION.md](MIGRATION.md)). | P0 |
| S4 | `default_source = "grok"` in the config file (or `CCB_DEFAULT_SOURCE=grok`) brings back 1.x behavior for unprefixed commands, for users who want zero script changes. `ccb claude <command>` always targets Claude Code, whatever the default. | P1 |

### 7.2 Claude: `backup` (P0)

| ID | Requirement | Pri |
|---|---|---|
| B1 | Back up the default set (§6.1) into one compressed, seekable archive (`.tar.zst`) with a manifest. | P0 |
| B2 | Consistent while Claude Code is running. JSONL is captured up to the last complete line; files rewritten during the copy are retried. No need to quit Claude Code. | P0 |
| B3 | Hash every file (BLAKE3) during the single copy pass and record it in the manifest. | P0 |
| B4 | Write atomically (`.partial` then rename), quick-verify, then print path, size, file count and SHA-256, and write a `<archive>.sha256` sidecar. | P0 |
| B5 | `--project <sel>` (repeatable) includes the linked file-history, todos and session-env. `--session <id>` (repeatable). | P0 |
| B6 | `--since <dur\|date\|last>` gives self-contained partial archives with no chains. | P1 |
| B7 | `--with-config`, `--with-app-state`, `--include/--exclude <glob>`. | P1 |
| B8 | `--dry-run` shows the plan and writes nothing. `-y` skips prompts and auto-suffixes on a name clash. | P0 |
| B9 | `--level`, `--threads`, `--mem`. | P1 |
| B10 | Byte-weighted progress with MB/s and files/s. Quiet without a TTY, or with `--quiet`. | P0 |
| B11 | `--keep <N\|dur>` rotation. It never removes `pre-restore`/`prune` archives or archives from other roots. | P1 |
| B12 | macOS `--reveal` / `--no-reveal`, as in 1.x. | P1 |

### 7.3 Claude: `restore <archive|dir>` (P0)

| ID | Requirement | Pri |
|---|---|---|
| R1 | Accept an archive or a directory (newest full Claude archive). Show the plan first: add, extend, identical, keep-live, conflict, overwrite, delete, skip-live. | P0 |
| R2 | **Default mode `merge`.** Add missing files and skip identical ones. For JSONL where one side is a strict prefix of the other, keep the longer one. Report conflicts and keep the live file. `history.jsonl` uses line-union. | P0 |
| R3 | `--mode overwrite`; `--mode mirror` also deletes in-scope files that are not in the archive. Mirror needs a confirmation that ignores `-y`. | P1 |
| R4 | Scope filters: `--project`, `--session`, `--only transcripts\|memory\|file-history\|config`. | P0 |
| R5 | `--remap OLD=NEW` (repeatable) rewrites project paths and encoded dirs. `--rewrite-cwd` also rewrites `cwd` fields (byte-safe). | P1 |
| R6 | Safety archive `pre-restore-<ts>` with only the live files that will change (default Yes). Declining needs a second confirmation. | P0 |
| R7 | Journaled, atomic per-file writes. On failure, roll back: put back changed files **and delete created ones**. `ccb recover <journal>` for crashes. | P0 |
| R8 | Check every written file against the expected BLAKE3. | P0 |
| R9 | Never write to a live session (one with a running Claude Code process). Skip it with a warning, or abort with `--strict`. | P0 |
| R10 | `--to <root>`: restore into another Claude root. | P0 |
| R11 | `--with-app-state` merges per-project entries into `~/.claude.json`. It requires Claude Code not running, keeps a backup, and writes atomically. | P2 |
| R12 | Print undo instructions. | P0 |
| R13 | **Retention-aware timestamps.** By default, keep the original mtime unless that would put the session inside the `cleanupPeriodDays` deletion window; then use now. `--mtime preserve\|touch\|auto`. Warn in the plan. | P0 |

### 7.4 Claude: `list`, `verify` (P0)

- `list <archive|dir>`: manifest summary and a project table; `--sessions` adds titles, times and counts; a directory gives one row per archive. It reads **only the manifest**, so it is instant. `--json`.
- `verify <archive>`: container integrity, **per-file size and BLAKE3 against the manifest**, no missing or extra members, every JSONL line parses and ends with a newline, and the sidecar SHA-256 matches. Exit code 3 on failure. `--json`.

### 7.5 Claude: `browse` (P0): see [TUI.md](TUI.md)

The TUI is a P0 part of 2.0.0. Headline requirements:

- **Information architecture:** sources (Claude, Grok), then projects, then sessions, then the transcript. Plus an **Overview dashboard**, an **Archives** browser and a **Jobs** panel.
- **Speed:** first frame ≤ 100 ms whatever the store size, progressive metadata fill, ≤ 16 ms input-to-frame at 100k sessions.
- **Transcript viewer:** markdown and syntax-highlighted code, collapsible tool calls and results, subagent drill-down, search inside the session, opens 60 MB sessions in ≤ 300 ms.
- **Actions** from anywhere, through keys, a command palette and the mouse: back up the selection, restore from an archive (with a visual merge plan), prune with backup-first, export, copy the id or path, reveal in Finder, **resume in Claude Code** (`o`), and undo the last delete.
- **Fuzzy filtering** everywhere. Multi-select. Background jobs with progress that never block the UI.
- Themes (auto dark/light, high-contrast, monochrome), customizable keymap, full mouse support, works over SSH and inside tmux, falls back to a non-TTY table.

### 7.6 Claude: `prune` (P0); 1.x `clean` is the equivalent

- Criteria: `--missing-only`, `--older-than <dur>`, `--larger-than <size>`, `--project`. They AND by default; `--any` ORs them; at least one is required. `--sessions` prunes individual sessions instead of whole projects.
- Removes the project dir plus linked `file-history/<sid>`, `todos/<sid>*` and `session-env/<sid>` for each session. Never removes anything else.
- **Backup-first by default:** one `prune-<ts>.tar.zst` per batch. `--no-backup-first` needs a confirmation that ignores `-y`.
- Never touches live sessions, or the project of the current directory unless it is named explicitly. Deletes are journaled and reversible until commit.
- `ccb clean` is kept as an alias of `prune`, with a one-line note.

### 7.7 Claude: `doctor` (P1)

Shows the root and its sources, sizes per tier, project counts (missing or unknown paths), **retention risk** (the `cleanupPeriodDays` value and the sessions that will be deleted within 1, 7 and 30 days), the newest backup and its age, live sessions, open journals, unknown top-level dirs, and free disk space. `--json`. Exit code 10 on warnings. P2: `--fix-retention <days>`, which edits `settings.json` with confirmation.

### 7.8 Claude: `schedule` (P1)

`schedule install --every daily|hourly [backup flags]` writes a launchd agent (macOS) or a systemd user timer (Linux), or prints a cron line with `--print`. `status` and `remove` manage it. The default job is `ccb backup -y --since last --keep 14,30d`. The Homebrew formula also exposes `brew services start ccb` for a daily backup ([DISTRIBUTION.md](DISTRIBUTION.md)).

### 7.9 Claude: `export` (P1)

`export <session|archive:session> --format md|json [--tools full|summary|none] [--thinking]` writes to stdout or `-o`. It shares the renderer with the TUI viewer. Backup and restore correctness never depend on it.

### 7.10 Grok (formerly Cursor): parity with 1.x (P0)

| 1.x command | 2.0 command | Behavior |
|---|---|---|
| `ccb backup [--global-only] [-w X]` | `ccb grok backup [--global-only] [-w X]` | SQLite `VACUUM INTO` snapshots, zip with 1.x layout, 1.x manifest plus additive fields |
| `ccb restore <zip>` | `ccb restore <zip>` (auto-detected) or `ccb grok restore <zip>` | Overwrite-only. Safety zip covers only the files it touches. Journaled rollback that also deletes created files. Offers to quit Grok. |
| `ccb list <zip\|dir>` | `ccb list …` (auto) | Same output, plus per-file hashes with `--files` |
| `ccb verify <zip>` | `ccb verify <zip>` (auto) | Now also checks the manifest SHA-256 for each DB (fixes 1.x gap L1) |
| `ccb clean --older-than …` | `ccb grok clean …` (alias `grok prune`) | Same criteria. The 1.x OR semantics are kept for compatibility, with a notice. |
| `ccb browse` | `ccb grok browse`, or the Grok tab in `ccb browse` | Workspaces view in the new TUI |

Grok archives written by 2.0 stay **readable by 1.x**: same zip layout and same manifest fields, with new fields added only. 2.0 reads every 1.x archive.

### 7.11 Common commands (P0)

`about` (rewritten for 2.0), `version [--json]`, `completions <shell>`, `recover <journal>`, `help`. The man page is generated at build time.

## 8. UX requirements

- **Default output dir:** `~/ccb-backups/` with per-source subfolders (`claude/`, `grok/`). It can be overridden with `-o`, `CCB_OUTPUT_DIR` or the config file, and is never relative to the cwd. Changed from 1.x's `./ccb-backups` (see [MIGRATION.md](MIGRATION.md)).
- **Archive names:**
  - Claude: `ccb-claude-<host>-<ts>[-partial].tar.zst`, `pre-restore-<ts>.tar.zst`, `prune-<ts>.tar.zst`.
  - Grok: `ccb-<host>-<ts>.zip`, 1.x-compatible.
- **Prompts:** `[y/N]` for destructive steps and `[Y/n]` for recommended ones. `-y` accepts defaults. Required confirmations ignore `-y` unless `--force` is also given. Without a TTY, a required prompt fails with exit code 4.
- **Output streams:** human output goes to stderr and the summary to stdout. With `--json`, exactly one JSON document goes to stdout.
- **Color:** auto with a TTY, off for `NO_COLOR`, `--no-color` or `TERM=dumb`.
- **Errors** say what failed, why, and what to try next. Missing-argument hints include examples, as in 1.x.
- **Exit codes:** 0 ok · 1 error · 2 usage/ambiguous · 3 verify failed · 4 cancelled · 5 partial success · 10 doctor warnings.

## 9. Non-functional requirements

| Area | Requirement |
|---|---|
| **Claude backup** | 1 GB / 5k files, warm cache, 8-core or Apple M-series, NVMe: **≤ 4 s** at zstd-3, **≤ 2 s** at level 1. `--since last` with < 50 MB changed: **≤ 0.5 s**. |
| **Claude index** | `list` ≤ 100 ms (manifest only). `browse` first frame ≤ 100 ms; full metadata for 1 GB ≤ 1.5 s in the background, O(new bytes) after the first run (index cache). |
| **Restore** | Merge restore of 1 GB into an empty root ≤ 5 s, plus safety-archive time for changed files. |
| **Verify** | ≥ 1 GB/s of uncompressed payload (parallel frames). |
| **Grok backup** | At least as fast as 1.x on the same DB, which is bounded by SQLite `VACUUM INTO`. Hashing is fused with the copy, so the extra 1.x hash pass is gone. |
| **TUI** | See [TUI.md §9](TUI.md#9-performance-budget). |
| **Memory** | Peak RSS ≤ 150 MB for CLI operations at any store size; TUI ≤ 250 MB at 100k sessions. |
| **Binary** | Static, ≤ 15 MB stripped (the TUI syntax highlighter included), startup ≤ 20 ms. |
| **Platforms** | macOS 12+ (arm64, x86_64), Linux (x86_64, arm64; static musl). Homebrew on both. Windows is out of scope for 2.0.0. |
| **Reliability** | No partially written archive ever carries a final name. No half-written live file ever. Kill -9 at any point is recoverable through the journal. |
| **Compatibility** | Archive formats are versioned. 2.x reads every format it has ever written, plus all 1.x zips. Unknown JSONL record types are always preserved. |
| **Privacy** | No network, no telemetry, credentials never archived, app state redacted by default. |
| **Accessibility** | No information carried by color alone. A monochrome theme. Every TUI action has a CLI equivalent. |

## 10. Compatibility and migration (summary)

[MIGRATION.md](MIGRATION.md) has the full detail. The key points:

- **Breaking:** unprefixed `ccb backup`, `clean` and `browse` now act on Claude Code. Cursor/Grok users switch to `ccb grok …`, or set `default_source = "grok"`. 1.x-only flags fail with a hint that shows the exact replacement.
- **Breaking:** the default output dir moves from `./ccb-backups` to `~/ccb-backups/<source>/`.
- **Compatible:** `ccb list|verify|restore <1.x zip>` work unchanged. Grok zips written by 2.0 restore with 1.x.
- **Homebrew:** `brew upgrade ccb` moves users to 2.0.0, and the formula caveats explain the source change. A `ccb@1` formula is kept for one year for users who need to pin 1.x.

## 11. Distribution (summary)

[DISTRIBUTION.md](DISTRIBUTION.md) has the full detail. In short: `cargo-dist` builds static binaries for darwin arm64/x86_64 and linux x86_64/arm64 on `v*` tags, publishes a GitHub Release with `SHA256SUMS`, and updates `nikitaycs50/homebrew-tap/Formula/ccb.rb`. The formula installs the binary, shell completions (bash, zsh, fish) and the man page, includes a `service` block for scheduled backups and a `test` block, and can build from source later for homebrew-core.

## 12. Success metrics

- **Zero data-loss bugs.** The round-trip, concurrency and crash-injection suites pass on every CI run and platform.
- **§9 targets met** in CI benchmarks. A regression over 15% fails the bench job.
- **Migration:** an e2e test shows `claude --resume` finds the sessions after `restore --remap` across different home dirs.
- **Grok parity:** the entire 1.x e2e suite, ported, passes against `ccb grok`. 1.x golden zips restore.
- **TUI:** every acceptance scenario in [TUI.md §12](TUI.md#12-acceptance-scenarios) passes, plus a usability pass with at least 5 users in iTerm2, Terminal.app, Ghostty/kitty/WezTerm, tmux and SSH.
- **Adoption:** Homebrew install and upgrade counts from tap analytics, plus user reports. The app itself has no telemetry.

## 13. Release scope

| Area | 2.0.0 | 2.1+ |
|---|---|---|
| Claude | backup, restore (merge/overwrite/mirror, remap, rewrite-cwd, mtime policy), list, verify, prune, doctor, schedule, export (md/json), recover | `--with-app-state` restore merge, `doctor --fix-retention`, full-text `search`, HTML export, `age` encryption, dedup repository mode |
| Grok | backup, restore, list, verify, clean, browse (1.x parity, with fixes) | Grok tar.zst format (optional), merge restore |
| TUI | Full spec in [TUI.md](TUI.md) | Plugin themes, transcript diff between two sessions |
| Platforms | macOS + Linux via Homebrew and GitHub Releases | Windows (scoop/winget), homebrew-core submission |

## 14. Milestones

| Milestone | Scope | Exit criteria |
|---|---|---|
| **M0 Spike** (1 wk) | Workspace skeleton, CI, root discovery, JSONL prefix-copy, frame-indexed tar.zst writer, manifest v1, ratatui shell with virtualized list over 100k fake rows. Answer Q2–Q5 and Q9. | 1 GB fixture ≤ 4 s; TUI scroll at 100k rows ≤ 16 ms/frame |
| **M1 Claude core** (3 wk) | backup, list, verify, restore (+journal, rollback, recover), live detection, `--json`, exit codes, completions, man page | Round-trip, concurrency and fault-injection suites green on macOS and Linux |
| **M2 Grok parity** (1.5 wk) | SQLite adapter (rusqlite, bundled), zip reader/writer, 1.x manifest compatibility, grok backup/restore/list/verify/clean, 1.x e2e suite ported | All 1.x golden zips restore; 1.x can restore 2.0 Grok zips |
| **M3 Manage** (2 wk) | prune, doctor, `--since`, `--keep`, remap, rewrite-cwd, mtime policy, config file, schedule, export | Migration e2e green |
| **M4 TUI** (3 wk) | Everything in [TUI.md](TUI.md) | Acceptance scenarios + snapshot suite green; terminal matrix pass |
| **M5 Release** (1 wk) | cargo-dist, tap formula with service/completions/man, `ccb@1` formula, docs rewrite (README, HOW-TO, SCOPE, SAFETY, ARCHIVE-FORMAT), release notes, beta on a `--HEAD` / `ccb-beta` formula | `brew install nikitaycs50/tap/ccb` gives 2.0.0 on macOS arm64/x86_64 and Linux x86_64/arm64 |

## 15. Risks and open questions

| # | Question / risk | Proposal / mitigation |
|---|---|---|
| Q1 | **Product name and trademarks.** Is "ccb = Coding Context Backup" acceptable? | Keep the `ccb` binary and formula, and avoid "Claude"/"Grok" in the product name. Docs say "for Claude Code and Grok (formerly Cursor)" with a not-affiliated note. **Owner: maintainer.** |
| Q2 | **Grok details.** Data dir (`…/Grok/User`?), process name, app bundle path, `--version` command; does it keep the `state.vscdb` layout? | Probe Grok paths first, then legacy Cursor paths; `--user-dir` override; confirm in M0 on a real install. |
| Q3 | Does Claude Code ever rewrite (not append to) a transcript? | Prefix-copy detects truncation and retries; merge treats "neither is a prefix" as a conflict. Confirm in M0. |
| Q4 | Where is `.claude.json` when `CLAUDE_CONFIG_DIR` is set? | Probe both locations and record which one was used. Confirm in M0. |
| Q5 | Long project paths: does the encoding truncate or hash them? | Store the real path. If `encode(cwd) ≠ dirname`, keep the original dirname. |
| Q6 | **Default-source switch breaks 1.x cron jobs** that run a plain `ccb backup -y`. | Formula caveats, release notes, a first-run notice when Grok/Cursor data exists, the `default_source` config, and the `ccb@1` formula. |
| Q7 | Retention can delete sessions between backups. | Daily default schedule, `doctor` warnings, and a recommendation to raise `cleanupPeriodDays`. |
| Q8 | tar.zst cannot be opened in Finder. | `ccb export` and `ccb extract` (P2) plus `tar --zstd -xf`. Revisit if users ask for it. |
| Q9 | Does Claude Code cleanup use file mtime, or timestamps inside the file? | Drives the R13 mtime policy. If it is in-file timestamps, restore must ask the user to raise `cleanupPeriodDays`. Confirm in M0. |
| Q10 | Syntax highlighting grows the binary by about 3 MB. | Accepted (≤ 15 MB budget); behind a default-on cargo feature. |

## 16. Documentation plan

| Doc | Action | When |
|---|---|---|
| `docs/v2/*` (this set) | Planning docs | Now |
| `README.md`, `docs/HOW-TO.md`, `docs/SCOPE.md`, `docs/SAFETY.md`, `docs/ARCHIVE-FORMAT.md` | Rewrite for 2.0, with Claude first and a Grok section. Move the 1.x versions to `docs/v1/`. | M5 |
| `docs/PRD.md` | Replace with this PRD; keep 1.x as `docs/v1/PRD.md` | M5 |
| `docs/VERSIONING.md`, `CONTRIBUTING.md` | Rust toolchain, `cargo-dist`, `Cargo.toml` as the version source | M5 (outline in [DISTRIBUTION.md](DISTRIBUTION.md)) |
| `docs/ROADMAP.md`, `CHANGELOG.md` | Track 2.0 progress; 2.0.0 entry with a "Breaking" section | Now / M5 |
| `packaging/homebrew/*` | Replace the manual formula with cargo-dist output; add `ccb@1.rb` | M5 |
