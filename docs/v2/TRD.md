# TRD: `ccb` 2.0.0 technical design (Rust rewrite, Claude Code first, Grok compatibility)

| | |
|---|---|
| **Status** | Draft for review. No code has been written yet. |
| **Date** | 2026-12-09 |
| **Product doc** | [PRD.md](PRD.md); requirement IDs (B1, R7, S3, …) refer to it |
| **Related** | [TUI.md](TUI.md) (TUI spec, which overrides §14 for details) · [DISTRIBUTION.md](DISTRIBUTION.md) (§22 detail) · [MIGRATION.md](../MIGRATION.md) |
| **Priorities** | As in the PRD: P0/P1 ship in 2.0.0, P2 = 2.1+, P3 = later |
| **Reference implementation** | ccb 1.1.2 (Go) in this repository: `cmd/ccb`, `internal/*`. It is removed from `main` when 2.0 lands; its source stays at tag `v1.1.2`. 1.x is not maintained. |

---

## Contents

1. Design principles
2. Reference analysis: ccb 1.x
3. Claude Code storage model (research findings)
4. Architecture, including §4.5, the Grok (formerly Cursor) source adapter
5. Domain model
6. Discovery and indexing
7. Consistent snapshot of live files
8. Archive format v1
9. Backup pipeline
10. Verify
11. Restore
12. Prune
13. Doctor, live-session detection, retention
14. Browse TUI
15. CLI specification
16. Configuration, paths, locking
17. Errors, logging, output
18. Platform notes
19. Dependencies
20. Performance engineering
21. Testing strategy
22. Build, release, distribution
23. Security and privacy
24. Implementation plan
25. Appendices: observed record types, app-state keys, glossary

---

## 1. Design principles

1. **Correctness never depends on parsing.** Backup and restore treat files as bytes. Parsing (titles, counts, `cwd`) only adds metadata and helps with planning. If parsing fails, the tool degrades and the data is still safe.
2. **One read per source byte.** Copy, hash and compress in a single pass. Never read a source file twice on the hot path.
3. **Pure core, thin shells.** `ccb-core` never prints, prompts or exits. It returns typed results and emits events through traits. The CLI and the TUI are adapters. (In ccb 1.x, domain packages printed and prompted directly; see §2.3 L9.)
4. **Every destructive action is planned, previewed, journaled and reversible.**
5. **Deterministic output.** The same input gives the same archive bytes (apart from `created_at`), so tests can compare golden files.
6. **Unknown is preserved.** Unknown JSONL record types, unknown files inside known directories and unknown manifest fields are kept and passed through.
7. **Stream everything.** Memory use is bounded by configuration, not by store size.

---

## 2. Reference analysis: ccb 1.x

### 2.1 Module map

| Go package | Responsibility | Rust counterpart |
|---|---|---|
| `cmd/ccb/main.go`, `args.go` | Cobra command tree, global flags, arg-count hints | `ccb-cli::cli` (clap derive) |
| `internal/paths` | OS default User dir, `Discover` (global DB plus `workspaceStorage/<hash>`), `workspace.json` URI decode, matchers, dir size, mtime, birthtime | `core::root`, `core::layout`, `core::project` |
| `internal/detect` | `pgrep -x Cursor`, quit via osascript/pkill, Cursor version via plist or `--version` | `core::live` (session registry plus process scan) |
| `internal/schema` | Fail-loud validation: required tables, known key prefixes, `PRAGMA integrity_check` | `core::index` (tolerant) plus `core::verify` (strict JSONL line check) |
| `internal/sqlitebak` | `VACUUM INTO` in a goroutine with polled dest size for progress, SHA-256 streaming | `core::snapshot` (prefix-pinned copy, BLAKE3 tee) |
| `internal/archive` | Manifest struct, zip writer/reader, member extract, CRC verify, newest-zip resolution | `core::archive` (tar.zst, frame index) |
| `internal/backup` | Orchestration: discover, validate, plan, confirm, snapshot, hash, zip, verify, reveal | `core::backup` plus `cli::cmd::backup` |
| `internal/restore` | Plan, Cursor-running check, 3-phase flow (safety backup, extract and verify, write), atomic replace, rollback | `core::restore`, `core::journal` |
| `internal/workspaces`, `internal/clean` | Workspace scan with stats, backup-first removal | `core::prune` |
| `internal/browse` | bubbletea dual-pane TUI, modals, sort/filter/select, async delete steps | `ccb-tui` (ratatui) |
| `internal/progress` | Byte-weighted full-width bar with throughput | `cli::progress` (indicatif) implementing `core::Reporter` |
| `internal/prompt` | `[y/N]`, `[Y/n]`, required confirm, overwrite/suffix choice | `cli::prompt` implementing `core::Prompter` |
| `internal/ui`, `about`, `version`, `logx`, `reveal`, `age` | Colors, help templates, about text, log file, Finder reveal, `--older-than` parsing | `cli::style`, `cli::about`, `tracing`, `cli::reveal`, `humantime` |

### 2.2 Key flows (as implemented)

- **Backup.** Resolve the User dir. Discover. Pick global and/or workspaces. Warn if Cursor is running. Validate the schema (global fails loudly; bad workspaces are skipped during a full backup). Sum the sizes. Choose the zip name (prompt on overwrite, or suffix with `-y`). Print the plan and confirm. For each DB: `VACUUM INTO` a temp file, poll its size for progress, run `integrity_check`, then a separate SHA-256 pass. Write the zip (manifest first, then a map of files). Run CRC verify. Print the zip SHA-256. Offer a Finder reveal.
- **Restore.** Resolve the zip, or the newest `ccb-*.zip` in a directory. Read the manifest and build targets. Print the plan. Offer to quit Cursor. Phase 1: an optional safety backup of current data (a full `backup.Run`). Phase 2: extract each DB to temp, run `integrity_check` and the schema check. Phase 3: confirm, `atomicReplace` (copy to `dest.ccb-tmp`, then rename), `integrity_check` on the live file. Best-effort `workspace.json`. On any error, call `rollback()`, which re-runs restore from the safety zip.
- **Clean / browse.** `workspaces.Scan` gives per-dir size, birthtime, max mtime and the first 50 files. Candidates come from `--older-than` (state.vscdb mtime) OR `--missing-only`. `Remove` writes a per-workspace backup zip (`ccb-clean-<ts>-<hash8>.zip`) and then `RemoveAll`.

### 2.3 Lessons learned (verified against the source; each one is a requirement for ccb 2.0)

Fixes L1–L6, L8 and L15 also apply to the **Grok adapter** (§4.5), so Grok users get the safety improvements too, without any format change.

| # | Finding in ccb 1.x | Where | 2.0 requirement |
|---|---|---|---|
| L1 | `verify` checks zip CRC, integrity and schema but **never compares the manifest SHA-256 values** with the content. | `internal/verify/verify.go` | Verify checks every file's size and BLAKE3 against the manifest and flags extra or missing members (§10). |
| L2 | Rollback re-runs a full restore from the safety zip. Files the failed restore **created** (new workspace dirs) are left behind. Rollback is also triggered on *extract* failures, before anything live has been touched. | `restore.go: rollback, extractAndVerify` | Rollback is driven by the journal. It undoes only the operations that were applied, deletes created files, and is a no-op if nothing was applied (§11.6). |
| L3 | The safety backup copies the whole live store, even when only a little will change. | `restore.go` Phase 1 | The safety archive holds only the live files that the plan will overwrite or delete (§11.5). |
| L4 | `WriteZip` loops over a Go `map`, so member order is random and archives are not reproducible. | `archive.go: WriteZip` | Sorted, deterministic entry order and fixed tar header fields (§8.6). |
| L5 | `ExtractMember` re-opens and re-scans the zip for every member. | `archive.go` | One reader per operation, plus a frame index for O(1) seeks (§8.4). |
| L6 | `atomicReplace` uses a fixed temp name (`dest.ccb-tmp`) and never fsyncs the file or the directory. | `restore.go: atomicReplace` | Unique temp name in the same dir, then `fsync(file)`, `rename`, `fsync(dir)` (§11.6). |
| L7 | Two passes per file: `VACUUM INTO`, then a separate hash pass. The hash progress is faked (`SetFileWritten(1<<62)`). | `backup.go: hashWithProgress` | Single pass: read, hash and compress together, with honest progress (§9). |
| L8 | The workspace filter means different things in different places: backup uses equality or a suffix match (`paths.MatchWorkspace`), restore uses `strings.Contains` (`restore.matchWS`). | `paths.go`, `restore.go` | One `ProjectSelector` type is used by every command (§5.4). |
| L9 | Domain packages print and prompt (`workspaces.Remove` needs a `Quiet` flag; `backup.Run` prompts). That makes reuse from the TUI awkward. | `workspaces.go`, `backup.go` | The core is UI-free and uses the `Reporter` and `Prompter` traits (§4.3). |
| L10 | Every backup, restore or clean run creates a `ccb-<ts>.log` file in the output dir. | `logx.Init` | Log to a file only with `--log-file` (§17). |
| L11 | Default output `./ccb-backups` is relative to the cwd, so backups end up scattered. | `main.go` | Fixed per-user default dir, overridable by env or config (§16). |
| L12 | `clean` requires `--older-than` even when only `--missing-only` is wanted, and the criteria combine with OR. | `clean.go` | Criteria are optional and AND by default, with `--any` for OR (PRD §7.6). |
| L13 | Manifest has only `tool_version`, so format changes cannot be detected. | `archive.go` | Explicit `format` and `format_version`; readers refuse newer major versions (§8.5). |
| L14 | On Linux, created time falls back to the oldest file mtime, because Go `Stat_t` has no birthtime. | `paths/birthtime_linux.go` | Rust `Metadata::created()` uses `statx` on Linux ≥ 4.11. |
| L15 | `workspace.json` restore errors are silently ignored. | `restore.go` | Every op has an outcome, and every failure is reported. |
| L16 | Byte formatting is implemented 3 times (`humanBytes` ×2, `humanize`). Clean prints raw byte counts. | various | One `fmt::bytes` helper used everywhere. |
| L17 | The TUI has a lot of hand-written ANSI-width fitting and padding (`fitLineWidth`, `padWidth`, `overlayModal` stripping ANSI). | `browse/*.go` | ratatui's cell buffer handles clipping and width. Unicode width comes from `unicode-width` (§14). |
| L18 | Cobra flags are package globals shared by subcommands (`userDir`, `yes`, …). | `main.go` | clap derive: one args struct per subcommand, with a flattened `GlobalArgs`. |
| L19 | **Likely bug, to confirm in M2:** restore replaces `state.vscdb` but leaves the old `state.vscdb-wal` / `-shm` in place. SQLite could replay a stale WAL onto the restored DB. | `restore.go: atomicReplace` | Move WAL/SHM sidecars into the safety archive before the replace; refuse while the app is running (§4.5.4). Backport to 1.x if confirmed. |

Things that worked well and should be kept: confirm-default semantics (`[Y/n]` for recommended steps, required confirms that ignore `-y`), the non-TTY browse fallback, a byte-weighted overall progress bar, the phased restore UX, skipping broken secondary items during a full backup, missing-argument hints with examples, colored but aligned help, and the `about` command.

---

## 3. Claude Code storage model (research findings)

> **Status of this section.** Claude Code does not document its on-disk layout. Everything below was observed on a real installation (macOS, Claude Code 2.x, December 2026) and cross-checked against `~/.claude.json`. Treat it as *observed, subject to change*. §6 and §21 explain how the design copes with drift.

### 3.1 Root resolution

```
claude_root  = --claude-dir  |  $CLAUDE_CONFIG_DIR  |  ~/.claude          (Windows: %USERPROFILE%\.claude)
app_state    = first existing of:  $CLAUDE_CONFIG_DIR/.claude.json (if env set),  ~/.claude.json
```

`ccb` records the chosen sources in the manifest (`source.root_source`, `source.app_state_path`). PRD Q4 tracks confirming the `.claude.json` location when `CLAUDE_CONFIG_DIR` is set.

### 3.2 Layout

```
~/.claude/
├── projects/                                  ★ context: one dir per project
│   └── <encoded-abs-path>/                    e.g. -Users-alice-src-my-app
│       ├── <session-uuid>.jsonl               ★ transcript (append-only JSONL)
│       ├── <session-uuid>/                    optional per-session side data
│       │   ├── subagents/agent-<id>.jsonl     ★ subagent transcript
│       │   ├── subagents/agent-<id>.meta.json   {agentType, description, model, toolUseId, spawnDepth, finished, …}
│       │   └── tool-results/<id>.txt|.json|.png   spilled large tool outputs / MCP blobs
│       └── memory/                            ★ auto-memory: MEMORY.md index + <slug>.md facts
├── file-history/<session-uuid>/<16-hex>@v<N>  ★ checkpoints (versions of edited files)
├── todos/<session-uuid>-agent-<id>.json       todo lists (older versions; may be absent)
├── plans/                                     plan-mode output
├── history.jsonl                              prompt history {display, pastedContents, project, sessionId, timestamp}
├── paste-cache/                               pasted blobs referenced from history
├── session-env/<session-uuid>/                per-session env captures
├── settings.json  CLAUDE.md  keybindings.json     user config (opt-in tier)
├── agents/  commands/  skills/  output-styles/    user config (opt-in tier)
├── plugins/  (manifests opt-in; cache/, marketplaces/ never)
├── sessions/<pid>.json                        live session registry {pid, sessionId, cwd, startedAt, procStart, status, version, …}  — NEVER backed up; used for live detection
├── .credentials.json                          Linux credential store — NEVER backed up
├── backups/  cache/  daemon/  debug/  downloads/  ide/  jobs/  shell-snapshots/  state/  statsig/  telemetry/  stats-cache.json  .last-cleanup  .last-update-result.json  mcp-needs-auth-cache.json   — excluded
~/.claude.json                                 app state: projects{<abs path>: {...}}, oauthAccount, userID, caches … (opt-in, redacted)
```

Sizing on one sample machine: `projects/` ≈ 600 MB in 80+ transcripts (median ≈ 2.5 MB, largest ≈ 60 MB), plus `file-history/` ≈ 14 MB, `history.jsonl` < 1 MB and `plugins/` ≈ 26 MB. Heavy users will easily pass 5 GB, so the design targets 1–10 GB.

### 3.3 Project path encoding

**Rule (verified):** `encode(path) = path.replace(/[^A-Za-z0-9]/g, "-")`. Every non-alphanumeric character (`/`, `.`, space, `_`, `-`, …) becomes `-`. Example: `/Users/alice/My App/v1.2` → `-Users-alice-My-App-v1-2`.

The encoding is **lossy**: `/a-b/c` and `/a/b-c` collide, and it cannot be inverted. The real path is resolved in this order:

1. The `cwd` field of the first record in any transcript of the project that has one. The observation matched `encode(cwd) == dirname` in all sampled cases.
2. Any key `k` of `app_state.projects` with `encode(k) == dirname`. That is unique in practice; if it isn't, the result is ambiguous and is reported.
3. Otherwise `None` (`path_source = "unknown"`).

Notes:
- Some `.claude.json` project keys have no `projects/` dir: chats that were never saved, or that were already deleted by retention. Some `projects/` dirs have no `.claude.json` key. So `cwd` must be the primary source.
- **Long paths:** behavior for very long paths (truncation or hashing) has not been observed; the longest dir seen was 62 characters. Detect `encode(cwd) != dirname` and keep the *original* dirname on restore unless `--remap` applies (PRD Q5).
- A session's `cwd` can change mid-session (`cd`). The project identity is the dir the transcript lives in, not later `cwd` values.

### 3.4 Transcript format (JSONL)

- One JSON object per line, UTF-8, `\n`-terminated, append-only during a session.
- Common envelope fields: `type`, `sessionId`, `uuid`, `parentUuid`, `isSidechain`, `timestamp` (RFC 3339), `cwd`, `gitBranch`, `version` (Claude Code version), `userType`, `entrypoint`.
- Conversation records: `user`, `assistant` (with `message.role` and `message.content[]` blocks such as text, thinking, tool_use and tool_result), `attachment` and `system`.
- Metadata records: `ai-title` (`aiTitle`), `custom-title`, `last-prompt`, `mode`, `permission-mode`, `file-history-snapshot` / `file-history-delta`, `tools-used`, `agent-name`, `cost-state`, `queue-operation`, `session-owner` (account and organization UUIDs: **privacy-relevant**), `continued-in` / `derived-from` (session lineage), and internal API bookkeeping (`api-request*`, `data-flow-records`, …). More than 20 types were observed; Appendix A has the full list.
- Lines can be **very large** (MBs, from tool results or images). Parsers must not assume a line fits in a small buffer.
- Session lineage: `continued-in` and `derived-from` records link sessions. The index exposes them; restore treats each session as an independent file.

### 3.5 Linkage by session id

A session `S` in project `P` owns:
`projects/P/S.jsonl`, `projects/P/S/**`, `file-history/S/**`, `todos/S*`, `session-env/S/**`. Prune and project-scoped backup and restore follow these links. `history.jsonl` lines carry `sessionId` and `project`, but the file is global. It is never split, only backed up and restored whole (merge rule: union by line, §11.3).

### 3.6 Retention cleanup

Claude Code deletes transcripts whose *last activity* is older than `cleanupPeriodDays` (user `settings.json`, default 30). `.last-cleanup` holds the last run time. The exact signal (file mtime, or timestamps inside the file) is **not confirmed** (PRD Q9), and that affects restore (§11.7) and `doctor` (§13.3).

### 3.7 Live sessions

`sessions/<pid>.json` lists running Claude Code processes with `sessionId`, `cwd`, `pid`, `procStart` and `status`. A transcript is *live* if its session id is in this registry and the pid is alive with a matching start time. §13.1 has the details.

---

## 4. Architecture

### 4.1 Cargo workspace

The 2.0 code lives in the same repository. On the `v2` branch, the Go tree (`cmd/`, `internal/`, `go.mod`, `Makefile`) is replaced by the Cargo workspace below. Go 1.x is not maintained after 2.0; its source stays at tag `v1.1.2`.

```
ccb/                                   (repo root, github.com/nikitaycs50/ccb)
├── Cargo.toml                         # [workspace]; shared lints; profile.release: lto="fat", codegen-units=1, panic="abort", strip=true
├── rust-toolchain.toml                # pinned stable; MSRV = rust-version in Cargo.toml
├── crates/
│   ├── ccb-core/                      # source-agnostic engine: archive formats, journal, fsx, hash, events, errors, config, selectors, fmt
│   ├── ccb-claude/                    # Claude Code source: root, layout, index, snapshot, backup/restore/prune/doctor, export model
│   ├── ccb-grok/                      # Grok (formerly Cursor) source: user-dir detection, SQLite snapshot, 1.x zip format, parity commands
│   ├── ccb-tui/                       # ratatui app (see TUI.md); depends on core + both sources through the Source trait
│   └── ccb-cli/                       # bin "ccb": clap tree, prompts, progress, JSON output, completions/man generation
├── xtask/                             # cargo xtask: gen-fixture (claude + grok), bench, schema export, man/completions, golden-archive refresh
├── schemas/                           # JSON Schemas (generated by schemars, checked in): manifest-claude-v1, manifest-grok-v1, output-*-v1
├── tests/                             # e2e (assert_cmd); golden archives incl. real 1.x zips produced by ccb 1.1.2 against fixtures
├── fixtures/                          # tiny synthetic Claude transcripts per Claude Code version; tiny Grok/Cursor state.vscdb fixtures
├── dist-workspace.toml                # cargo-dist config (see DISTRIBUTION.md)
└── docs/
```

Why five crates:
- The Grok crate pulls in SQLite (`rusqlite`, bundled C) and `zip`. Keeping it separate keeps compile times and the Claude code path clean, and makes a `--no-default-features --features claude` build possible.
- The TUI is large, and its dependencies (syntect, nucleo) stay out of the core.
- A future GUI or tray app can reuse the core and the sources.

### 4.2 Module responsibilities

| Crate::module | Responsibility |
|---|---|
| `core::archive::tarzst` | Claude format v1: frame-indexed tar.zst writer (spool, frames, manifest-first) and reader (manifest-only, seek, stream) (§8) |
| `core::archive::sniff` | Detect the archive type from magic bytes and manifest: `ClaudeTarZst{v}` · `GrokZip{v1x \| v2}` · unknown (§4.5.6) |
| `core::journal` | Durable op log for every mutating command; `recover` (§11.6) |
| `core::fsx` | Atomic write, fsync dir, unique temp, set mtime, free space, created time, safe path join |
| `core::hash` | BLAKE3 and SHA-256 helpers, `HashingReader`/`HashingWriter` tees |
| `core::events` | `Reporter`, `Prompter`, `Cancel` (§4.3) |
| `core::config` | Config file, env, precedence (§16) |
| `core::select` | `ProjectSelector` / `WorkspaceSelector` (one matcher per concept everywhere; L8) |
| `core::proc` | Process liveness, start time, quit helpers (used by both sources) |
| `core::error`, `core::fmt` | `Error` + exit codes; bytes, durations, timestamps (L16) |
| `claude::root` | Resolve `ClaudeRoot` and the app-state path (§3.1) |
| `claude::layout` | Walk, classify, deny list, filters, unknown top-level report (§5.2) |
| `claude::project` | `encode`, path resolution (§3.3), remap math (§5.5) |
| `claude::index` | Tolerant JSONL metadata extraction and incremental index cache (§6) |
| `claude::live` | Live-session detection (§13.1) |
| `claude::snapshot` | Prefix-pinned consistent reads (§7) |
| `claude::{backup, verify, restore, prune, doctor, schedule}` | Commands (§9–§13) |
| `claude::transcript` | Lazy transcript model (line-offset index, record decoding on demand), shared by the TUI viewer and `export` |
| `claude::appstate` | Read and redact `.claude.json`; (P2) merge and write back |
| `grok::*` | §4.5 |

### 4.3 Core–shell contract

```rust
pub trait Reporter: Send + Sync {
    fn event(&self, e: Event);           // Plan, StageStart{stage,total_bytes,total_items}, Progress{bytes,items}, Item{path,outcome}, Warn{..}, StageEnd
}
pub trait Prompter {
    fn confirm(&self, q: &Question) -> Result<bool>;   // Question{text, default: Default::{Yes,No}, required: bool}
}
pub struct Cancel(Arc<AtomicBool>);                    // checked between items and per chunk; Ctrl-C handler sets it
```

The CLI supplies `IndicatifReporter`, `TtyPrompter`, and `NonInteractivePrompter`, which answers defaults with `-y` and fails required prompts unless `--force`. The TUI supplies a `ChannelReporter` that sends events to the UI thread, and a modal-based prompter. No source crate ever prints, reads stdin or calls `exit` (L9).

### 4.4 Source abstraction

The CLI and TUI share a small, object-safe trait. Each source exposes its own richer API as well (Claude has sessions, transcripts and remap; Grok does not). The trait covers what the shared UI needs:

```rust
pub enum SourceKind { Claude, Grok }

pub trait Source: Send + Sync {
    fn kind(&self) -> SourceKind;
    fn display_name(&self) -> &str;                       // "Claude Code", "Grok" (or "Cursor" when only legacy paths exist)
    fn detect(&self) -> Detection;                        // Found{root, app_version, running} | NotInstalled
    fn inventory(&self, opts: &ScanOpts, r: &dyn Reporter) -> Result<Inventory>;   // generic tree below
    fn backup(&self, req: &BackupRequest, io: &Io) -> Result<BackupOutcome>;
    fn verify(&self, archive: &ArchiveHandle, io: &Io) -> Result<VerifyReport>;
    fn restore_plan(&self, archive: &ArchiveHandle, req: &RestoreRequest) -> Result<RestorePlan>;
    fn restore_apply(&self, plan: RestorePlan, io: &Io) -> Result<RestoreOutcome>;
    fn prune_plan(&self, req: &PruneRequest) -> Result<PrunePlan>;
    fn prune_apply(&self, plan: PrunePlan, io: &Io) -> Result<PruneOutcome>;
}
pub struct Io<'a> { pub reporter: &'a dyn Reporter, pub prompter: &'a dyn Prompter, pub cancel: &'a Cancel }

/// Generic tree used by `list`, the TUI and `--json` outputs.
pub struct Inventory { pub source: SourceKind, pub root: PathBuf, pub containers: Vec<Container>, pub notes: Vec<Note> }
pub struct Container {             // Claude: project · Grok: workspace, plus one synthetic "Global" container
    pub id: String, pub label: String, pub path: Option<PathBuf>, pub path_exists: Option<bool>,
    pub bytes: u64, pub created: Option<SystemTime>, pub last_activity: Option<SystemTime>,
    pub items: Vec<Item>, pub badges: Vec<Badge>,          // Missing, Live, RetentionRisk{days}, Unknown
}
pub struct Item {                  // Claude: session · Grok: file within the workspace dir
    pub id: String, pub title: Option<String>, pub bytes: u64,
    pub first: Option<SystemTime>, pub last: Option<SystemTime>, pub stats: ItemStats, pub badges: Vec<Badge>,
}
```

The plan types (`RestorePlan`, `PrunePlan`) are source-specific enums wrapped in an opaque struct with a generic summary (`counts`, `bytes`, `warnings`, `rows()` for display). The TUI renders a plan without knowing which source made it.

### 4.5 Grok (formerly Cursor) source adapter (`ccb-grok`)

Goal: **feature parity with ccb 1.1.2**. The same storage model ([../SCOPE.md](../SCOPE.md)) and the same zip format ([../ARCHIVE-FORMAT.md](../ARCHIVE-FORMAT.md)), with the 1.x defects (§2.3) fixed in ways that keep the format compatible.

#### 4.5.1 Detection

| What | Order of probes (first existing wins, unless `--user-dir`) |
|---|---|
| `User` dir, macOS | `~/Library/Application Support/Grok/User` → `~/Library/Application Support/Cursor/User` |
| `User` dir, Linux | `~/.config/Grok/User` → `~/.config/Cursor/User` |
| App version | macOS: `CFBundleShortVersionString` of `/Applications/Grok.app` or `/Applications/Cursor.app` (read with the `plist` crate, no subprocess). Linux: `grok --version` or `cursor --version` (2 s timeout). |
| Running process | exact process names `Grok`, `Cursor` (via `sysinfo`, falling back to `pgrep -x`) |
| Quit | macOS: `osascript -e 'tell application "<Name>" to quit'`; Linux: SIGTERM, then wait up to 5 s polling liveness (no `sleep` subprocess) |

If both Grok and Cursor dirs exist, use Grok, print a one-line notice naming the other dir, and point at `--user-dir`. **All Grok names and paths are assumptions until PRD Q2 is answered in M0.** They are kept in one table (`grok::paths::CANDIDATES`), so adjusting them is a one-line change.

#### 4.5.2 Snapshot

- `rusqlite` with the `bundled` feature (static SQLite, with no dependence on the system lib or its version). Open with `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_URI`, `file:<abs>?mode=ro`.
- `VACUUM INTO ?1`, with the destination path **bound as a parameter**. That replaces 1.x's hand-rolled quote escaping. `VACUUM INTO` is kept over the SQLite online-backup API on purpose: it runs in one read transaction, so it gives a consistent WAL snapshot that never restarts. The backup API restarts whenever another connection writes, which can starve on a busy multi-GB global DB.
- Progress: a watcher thread polls the destination file size every 200 ms, as 1.x does, and reports against the source size.
- `PRAGMA integrity_check` on the snapshot, then schema validation. This is a port of 1.x `schema.Validate`: global requires `ItemTable` + `cursorDiskKV`, plus a known key prefix when non-empty; workspaces require `ItemTable`.

#### 4.5.3 Zip format (1.x compatible, both directions)

- Same member layout: `manifest.json`, `global/state.vscdb`, `workspaces/<hash>/{state.vscdb,workspace.json}`. Same naming: `ccb-<host>-<ts>.zip`, `pre-restore-<ts>.zip`, `ccb-clean-<ts>-<hash8>.zip` (clean keeps per-item zips for compatibility).
- **Single pass (L7 fix):** each snapshot is deflated straight into the zip and hashed (SHA-256, the 1.x field) with a tee in the same pass. Because the hashes are known only afterwards, `manifest.json` is written as the **last** zip entry. 1.x finds the manifest by name in the central directory (`ReadManifestFromZip`), so 1.x can still read 2.0 Grok zips. **A CI test runs the real 1.1.2 binary against 2.0-written zips** (§21).
- Members are written in sorted order (L4). Compression is Deflate through `flate2` with the `zlib-rs` backend. Workspace DBs are compressed in parallel into temp members and `raw_copy`'d in order; the global DB streams. P2: pigz-style parallel deflate for the global DB.
- Manifest: all 1.x fields unchanged (`tool_version`, `created_at`, `hostname`, `os`, `cursor_version`, `global`, `workspaces[]`), plus **additive** fields that 1.x ignores: `format: "ccb-archive"`, `format_version: 1`, `source: "grok"`, `app_name: "Grok" | "Cursor"`, `app_version`. The 1.x field `cursor_version` keeps being written (same value as `app_version`) so 1.x `list` shows it.

#### 4.5.4 Commands (parity, with fixes)

| Command | 1.x behavior kept | Fixed or improved in 2.0 |
|---|---|---|
| `grok backup` | Full / `--global-only` / `-w`; skip broken workspaces with a warning on full backups; overwrite/suffix prompt; plan + confirm; reveal | Single pass (L7); deterministic order (L4); `--json`; fixed default output dir (L11) |
| `restore` (Grok archive) | Plan; offer to quit Grok; 3 phases; overwrite-only; `workspace.json` best-effort | Safety zip covers **only touched files** (L3); journaled atomic replace with fsync (L6); rollback deletes created dirs and files (L2) and is a no-op before the first live write; `workspace.json` failures are reported (L15); **stale `state.vscdb-wal` / `-shm` next to a target are moved into the safety zip and removed before the replace (L19)** |
| `list` / `verify` | Same output columns | `verify` checks each DB's SHA-256 against the manifest (L1) and flags missing or extra members |
| `grok clean` | `--older-than` required, OR with `--missing-only`, backup-first default, required confirm for `--no-backup-first` | Kept for compatibility, with a notice suggesting `grok prune` (AND semantics, optional criteria) |
| `grok browse` | Workspace list + details + files; sort, filter, select, delete | Runs inside the new TUI (Grok tab); same keys |

L19 is new, found while reviewing 1.x for this TRD: 1.x `atomicReplace` swaps `state.vscdb` but leaves any `state.vscdb-wal` / `-shm` in place. If Cursor crashed or was still running, SQLite could replay a WAL that belongs to the *old* database onto the restored file. The 2.0 restore therefore requires the target's WAL to be absent or checkpointed. If the WAL is non-empty and Grok is not running, ccb moves it aside (into the safety zip). If Grok is running, the restore is refused unless `--force`. As implemented, the stale sidecars are removed through the journal (so a rollback restores them) rather than moved into the safety zip. No 1.x backport: 1.x is unmaintained.

#### 4.5.5 Inventory mapping for the TUI

There is one `Container` per workspace (label = decoded project path, badges Missing/Unknown), plus a synthetic **Global** container for `globalStorage/state.vscdb` (bytes, last modified). Items are the files in the workspace dir (as in 1.x's file pane). Grok context is **not parsed** (as in 1.x), so there are no sessions or transcripts.

#### 4.5.6 Archive sniffing (`core::archive::sniff`)

```
read first 4 bytes:
  28 B5 2F FD (zstd)  → decode frame 0 → tar entry "manifest.json" → format=="ccb-archive" && source=="claude" → ClaudeTarZst{format_version}
  50 4B 03 04 (zip)   → central directory → "manifest.json" → has "source":"grok" → GrokZip{v2} ; has "tool_version" & no "format" → GrokZip{v1x}
  otherwise           → Error::Format("not a ccb archive")
```

`ccb list|verify|restore <dir>` consider `ccb-claude-*.tar.zst`, `ccb-*.zip`, `pre-restore-*.{tar.zst,zip}` and `prune-*.tar.zst`. When a directory holds both sources, `restore` asks which one to use (or takes `--source`).

---

## 5. Domain model

### 5.1 Core types

```rust
pub struct ClaudeRoot { pub dir: PathBuf, pub source: RootSource, pub app_state: Option<PathBuf> }
pub enum RootSource { Flag, Env, Default }

/// Archive-relative, '/'-separated, normalized, no '..', no leading '/'.
pub struct RelPath(String);

pub enum Tier { Context, Config, AppState }
pub enum FileKind {
    Transcript, SubagentTranscript, SubagentMeta, ToolResult, SessionOther,
    Memory, FileHistory, Todo, Plan, History, PasteCache, SessionEnv,
    Config, AppState, Other,
}

pub struct FileEntry {
    pub rel: RelPath, pub abs: PathBuf, pub kind: FileKind,
    pub size: u64, pub mtime: SystemTime, pub mode: u32,
    pub session: Option<SessionId>, pub project: Option<EncodedDir>,
}

pub struct Project {
    pub encoded: EncodedDir, pub dir: PathBuf,
    pub path: Option<PathBuf>, pub path_source: PathSource, // Cwd | AppState | Unknown | Ambiguous
    pub path_exists: Option<bool>,
    pub sessions: Vec<Session>, pub memory: Vec<FileEntry>, pub other: Vec<FileEntry>,
    pub bytes: u64, pub last_activity: Option<SystemTime>,
}

pub struct Session {
    pub id: SessionId,                          // String newtype; usually a UUID but not required
    pub transcript: FileEntry,
    pub side: Vec<FileEntry>,                   // projects/P/S/**
    pub linked: Vec<FileEntry>,                 // file-history/S/**, todos/S*, session-env/S/**
    pub meta: Option<SessionMeta>,              // filled lazily by index
    pub live: bool,
}

pub struct SessionMeta {
    pub first_ts: Option<Timestamp>, pub last_ts: Option<Timestamp>,
    pub title: Option<String>, pub title_source: TitleSource,  // Custom | Ai | FirstPrompt | None
    pub cwd: Option<String>, pub git_branch: Option<String>, pub cc_version: Option<String>,
    pub lines: u64, pub user_msgs: u32, pub assistant_msgs: u32, pub tool_uses: u32, pub subagents: u32,
    pub continued_in: Option<SessionId>, pub derived_from: Option<SessionId>,
    pub tail_incomplete: bool,                  // last line not newline-terminated at scan time
}

pub struct Inventory {
    pub root: ClaudeRoot, pub projects: Vec<Project>,
    pub global: Vec<FileEntry>,                 // history.jsonl, plans, paste-cache, orphan todos/file-history
    pub config: Vec<FileEntry>, pub app_state: Option<FileEntry>,
    pub unknown_top_level: Vec<PathBuf>, pub skipped: Vec<Skipped>,
    pub live: LiveSet,
}
```

### 5.2 Classification rules (`layout::classify`)

Rules are evaluated in order, the first match wins, and they operate on the `RelPath` relative to the root:

| Pattern | Kind | Tier |
|---|---|---|
| deny list (§6.3 of the PRD) | — (skipped silently, counted) | — |
| `projects/*/*.jsonl` | Transcript | Context |
| `projects/*/*/subagents/*.jsonl` | SubagentTranscript | Context |
| `projects/*/*/subagents/*.meta.json` | SubagentMeta | Context |
| `projects/*/*/tool-results/**` | ToolResult | Context |
| `projects/*/memory/**` | Memory | Context |
| `projects/*/*/**` (other) | SessionOther | Context |
| `projects/*/*` (other file) | Other (project-level) | Context |
| `file-history/*/**` | FileHistory | Context |
| `todos/**`, `plans/**`, `paste-cache/**`, `session-env/**` | Todo / Plan / PasteCache / SessionEnv | Context |
| `history.jsonl` | History | Context |
| `settings.json`, `CLAUDE.md`, `keybindings.json`, `agents/**`, `commands/**`, `skills/**`, `output-styles/**`, `plugins/*.json`, `plugins/*/plugin.json` | Config | Config |
| any other top-level entry | reported as unknown, not included | — |

Symlinks are never followed. They are recorded in `skipped` with reason `symlink`. Hook or statusline scripts that `settings.json` references are added to Config if they resolve inside the root, and only reported if they are outside it.

### 5.3 Session id extraction

`S` comes from `projects/P/S.jsonl`, `projects/P/S/...`, `file-history/S/...`, `session-env/S/...`, or `todos/S-agent-*.json` (prefix before `-agent-`). Ids are not validated as UUIDs, so future formats are tolerated.

### 5.4 `ProjectSelector` (one matcher everywhere; fixes L8)

```
selector := encoded-dir (exact) | absolute path (exact, after canonicalization; also matches encode(path)==dir) | "~/…" (expanded) | substring:<text> (explicit prefix)
```

Exact forms are tried first. A bare relative string such as `my-app` matches when it equals the last path component, or is a suffix that falls on a component boundary. If it matches more than one project, the command fails with code 2 and lists the matches. Substring matching only happens with the explicit `substring:` prefix.

### 5.5 Remap

`--remap OLD=NEW`, repeatable, longest `OLD` wins. Paths are compared by component (`/a/b` does not match `/a/bc`). For a project with real path `p` under `OLD`: `p' = NEW + p.strip_prefix(OLD)`, `dir' = encode(p')`. A project with an unknown path can only be remapped by its encoded dir: `--remap-dir OLDENC=NEWENC`.

---

## 6. Discovery and indexing

### 6.1 Walk

- `jwalk` (parallel `readdir`) with `follow_links(false)`. `projects/` is walked in parallel per project dir, everything else sequentially.
- Metadata comes from `DirEntry::metadata()`. On macOS that is one `lstat` per entry; it is batched across the rayon pool.
- Output: an `Inventory` with `meta: None`. This is fast enough (target < 150 ms for 10k files) to run before every command.

### 6.2 Index (titles, counts, timestamps)

The index runs on demand: `list` builds it while writing the manifest at backup time, and `browse`, `doctor` and `export` build it for live data.

Algorithm per transcript, in parallel over files with rayon:

```
reader = BufReader::with_capacity(1 MiB, file)
for line in split on b'\n' (memchr), handling lines larger than the buffer by growing it:
    lines += 1
    if line is empty → continue
    // fast reject: only deserialize when one of the interesting keys can be present
    rec: Probe = serde_json::from_slice(line)  // #[derive(Deserialize)] struct with only the needed fields, all Option, #[serde(borrow)] for &str/Cow
              .unwrap_or_default()             // malformed line → count it, continue
    match rec.type:
        "user"       → user_msgs += 1 unless rec.is_tool_result; first_prompt.get_or_insert(text excerpt ≤ 120 chars)
        "assistant"  → assistant_msgs += 1; tool_uses += count(content[type=="tool_use"])
        "ai-title"   → ai_title = rec.aiTitle      (last wins)
        "custom-title"→ custom_title = rec.customTitle (last wins)
        "continued-in"/"derived-from" → lineage
        _            → ignore (unknown types are fine)
    first_ts = first non-null timestamp; last_ts = last non-null timestamp
    cwd/git_branch/version: first non-null (cwd), last non-null (branch, version)
title = custom_title ?? ai_title ?? first_prompt
```

Performance notes:
- `Probe` uses `serde::de::IgnoredAny` for everything else, so serde_json skips values without allocating. Content blocks are only deserialized for `assistant` and `user` records, as `Vec<BlockProbe { r#type: &str }>` for assistant tool-use counting and a bounded text excerpt for the first prompt.
- If profiling shows the JSON skip dominates (long tool results), switch to `sonic-rs` lazy field access behind a feature flag. The decision is made with the M0 bench.
- Huge lines are not copied: the probe borrows from the line buffer.

### 6.3 Incremental index cache (P1)

`$CACHE/ccb/index-v1.bin` (bincode or postcard) maps `(dev, ino, path)` to `{size, mtime, parsed_upto: u64, tail_hash: [u8;16] of bytes[parsed_upto-4096..parsed_upto], meta}`.

- If size and mtime are unchanged, use the cached meta.
- If the file grew and `tail_hash` still matches, it was appended to: parse only `[parsed_upto..size)` and merge the aggregates.
- Otherwise reparse in full.

This makes `browse` and `doctor` start in O(new bytes).

---

## 7. Consistent snapshot of live files

### 7.1 Threat

A running session appends to its transcript while backup reads it. Claude Code may also rewrite files, either by write-to-temp-then-rename or (unconfirmed) by truncating and rewriting in place (PRD Q3).

### 7.2 Algorithm: fd-pinned, length-pinned read

```
fn snapshot(path, kind) -> Snap:
  for attempt in 1..=3:
    f   = open(path)                              // fd pins the inode: a rename-replace leaves us reading a consistent old version
    st0 = fstat(f)
    L   = st0.size
    if kind is JSONL and L > 0:
        L = last_newline_end(f, L)                // pread backwards in 64 KiB blocks until b'\n' found; L = pos+1; if none → L = 0
        // bytes (L..st0.size] are an in-flight partial record → excluded, recorded as tail_trimmed
    data = stream exactly L bytes via pread(f, off) → tee(BLAKE3, compressor)
    if short read (EOF before L) → in-place truncation detected → discard output, retry
    st1 = fstat(f)
    if st1.size < L → truncated during read → discard, retry
    if kind is not JSONL and (st1.mtime != st0.mtime or st1.size != st0.size) → modified during read → discard, retry
    return Snap{ len: L, blake3, tail_trimmed: st0.size - L, mtime: st0.mtime, mode }
  → after 3 attempts: Skipped{reason: Unstable}  (backup continues; exit code 5)
```

- JSONL that only grows needs no retry: the prefix `[0, L)` cannot change, and data written after `fstat` is ignored by design.
- **Discard** is cheap because each file becomes its own zstd frame(s) in a worker buffer (§9). Dropping the buffer is the whole rollback.
- Small non-JSONL files (memory `.md`, todos, meta JSON) use the mtime/size double-check.
- Partial-line exclusion means every archived JSONL ends with `\n` (or is empty). Verify enforces this.

### 7.3 Why not copy-on-write clones?

`clonefile` (APFS) and `FICLONE` (Btrfs/XFS) would give instant snapshots, but they are not available everywhere and still need a consistency rule for partial lines. Possible later optimization (P3); not needed to meet the targets.

---

## 8. Archive format v1

### 8.1 Container

**A standard `tar` stream (PAX headers) compressed as a sequence of independent zstd frames.** Every decompressor reads it as one normal `.tar.zst`, so `tar --zstd -xf x.tar.zst` works. Inside, ccb controls frame boundaries so that:

- **Frame 0** contains exactly one tar entry, `manifest.json`. `list` decompresses only frame 0, which is tiny, so it costs O(manifest).
- **Payload frames** each contain whole tar entries (header + data + padding). A large file is split across consecutive frames of ≤ 8 MiB *uncompressed* each. Small files (< 256 KiB) are batched into shared frames of up to about 4 MiB.
- **Last frame** contains the tar end-of-archive marker (two zero blocks).
- Every frame has the zstd content checksum flag on.

Since frames are independent, the archive is **seekable through the manifest's frame index**: scoped restore and export decompress only the frames they need, and verify can decompress frames in parallel.

### 8.2 Naming

```
ccb-claude-<host>-<YYYYMMDD-HHMMSS>.tar.zst            kind=full
ccb-claude-<host>-<YYYYMMDD-HHMMSS>-partial.tar.zst    kind=partial (--project / --session / --since / --only)
pre-restore-<YYYYMMDD-HHMMSS>.tar.zst                  kind=pre-restore
prune-<YYYYMMDD-HHMMSS>.tar.zst                        kind=prune
<archive>.sha256                                       "<sha256>  <basename>\n" (shasum-compatible)

Grok archives keep 1.x names: ccb-<host>-<ts>.zip, pre-restore-<ts>.zip, ccb-clean-<ts>-<hash8>.zip (§4.5.3).
Default location: ~/ccb-backups/claude/ and ~/ccb-backups/grok/ (§16).
```

`<host>` is sanitized to `[A-Za-z0-9-]`. Timestamps are local time, in the name only. The manifest uses UTC.

### 8.3 Member layout

```
manifest.json
claude/<path relative to claude_root>          e.g. claude/projects/-Users-alice-app/<sid>.jsonl
app-state/claude.json                          only with --with-app-state (redacted unless --no-redact)
```

### 8.4 Frame index

Each manifest file entry carries `frame: { off, clen, uoff }`:
- `off`: byte offset of the first frame holding this entry, **relative to the start of the payload** (the first byte after frame 0), so the manifest never has to know its own size.
- `clen`: total compressed length of the frames spanning this entry.
- `uoff`: offset of this entry's tar header inside the decompressed first frame (non-zero only for batched small files).

Reader: `payload_start = zstd_find_frame_compressed_size(file[0..])`, then `seek(payload_start + off)`, read `clen` bytes, decompress, skip `uoff`, parse one tar entry.

### 8.5 `manifest.json` schema (v1)

```json
{
  "format": "ccb-archive",
  "format_version": 1,
  "kind": "full | partial | pre-restore | prune",
  "tool": { "name": "ccb", "version": "1.0.0" },
  "created_at": "2026-12-09T10:00:00Z",
  "host": { "hostname": "alice-mbp", "os": "macos", "arch": "aarch64", "home": "/Users/alice" },
  "source": {
    "type": "claude-code",
    "root": "/Users/alice/.claude", "root_source": "default",
    "app_state_path": "/Users/alice/.claude.json",
    "claude_code_version": "2.3.1", "claude_code_version_source": "transcript | cli | unknown",
    "cleanup_period_days": 30
  },
  "selection": {
    "tiers": ["context"], "projects": null, "only": null, "since": null,
    "include": [], "exclude": [], "app_state_redacted": true
  },
  "compression": { "codec": "zstd", "level": 3, "max_frame_bytes": 8388608 },
  "totals": { "files": 5123, "bytes": 1040000000, "projects": 31, "sessions": 412 },
  "projects": [{
    "encoded": "-Users-alice-src-app",
    "path": "/Users/alice/src/app", "path_source": "cwd", "path_existed": true,
    "bytes": 51200000, "last_activity": "2026-12-08T17:03:11Z",
    "sessions": [{
      "id": "0f9c…", "title": "Fix flaky login test", "title_source": "ai",
      "first_ts": "…", "last_ts": "…", "lines": 1234,
      "user_msgs": 40, "assistant_msgs": 120, "tool_uses": 88, "subagents": 3,
      "git_branch": "main", "cc_version": "2.3.1",
      "continued_in": null, "derived_from": null
    }]
  }],
  "files": [{
    "path": "claude/projects/-Users-alice-src-app/0f9c….jsonl",
    "kind": "transcript", "project": "-Users-alice-src-app", "session": "0f9c…",
    "size": 2562714, "blake3": "…64 hex…", "mtime": "2026-12-08T17:03:11.123456789Z", "mode": 420,
    "jsonl": { "lines": 1234, "tail_trimmed": 0 },
    "frame": { "off": 0, "clen": 301877, "uoff": 0 }
  }],
  "skipped": [{ "path": "claude/projects/…/x.jsonl", "reason": "unstable | symlink | permission | live-excluded", "detail": "…" }],
  "unknown_top_level": ["newthing/"],
  "restore": null
}
```

- `restore` is set only for `kind = pre-restore`: `{ "of_archive_sha256": "…", "target_root": "…", "created_paths": ["claude/…"], "journal_id": "…" }`. `created_paths` lists files the restore will *create*, so undo can delete them.
- Compatibility: readers accept `format_version ≤ SUPPORTED`. Unknown fields are ignored (serde `#[serde(default)]`, no `deny_unknown_fields`). Adding fields is a minor change; changing meaning bumps `format_version`.
- The JSON Schema is generated from the Rust types with `schemars` and checked in as `schemas/manifest-v1.json`.

### 8.6 Determinism

- Entries are sorted by `(tier order, rel path bytes)`.
- Tar header: `uid = gid = 0`, `uname = gname = ""`, `mode` from source & 0o777 (0o644/0o755 normalized), `mtime` from source (seconds; nanoseconds kept in the manifest), PAX for long paths. The tar `mtime` header is the only place source time appears besides the manifest.
- Manifest: struct field order is fixed, map keys sorted, pretty-printed with 2 spaces.
- Frame splitting depends only on content sizes and constants.

---

## 9. Backup pipeline

### 9.1 Stages

```
 ┌──────────┐   ┌────────────┐   ┌──────────────────────────┐   ┌──────────────┐   ┌───────────┐
 │ 1 scan   │──▶│ 2 plan     │──▶│ 3 pack (rayon workers)   │──▶│ 4 spool      │──▶│ 5 finalize│
 │ Inventory│   │ filter,    │   │ snapshot → tar entry →   │   │ single writer│   │ manifest  │
 │          │   │ since, size│   │ zstd frames + BLAKE3     │   │ reorder buf, │   │ + spool + │
 │          │   │ confirm    │   │ (bounded in-flight bytes)│   │ offsets      │   │ EOF, sha  │
 └──────────┘   └────────────┘   └──────────────────────────┘   └──────────────┘   └───────────┘
                                                                                       │
                                                                          6 quick verify + rename + sidecar + rotate
```

1. **Scan** (§6.1). Index metadata for the manifest runs *concurrently* with packing: it re-reads transcripts from the page cache in a separate rayon scope. Alternatively, it is fused into the pack worker for JSONL. **Decision: fuse it.** The pack worker already streams every byte, so it feeds a `LineProbe` sink as well. One read serves the copy, hash, compress and index.
2. **Plan.** Apply `--project`, `--only`, `--include/--exclude` (globset) and `--since` (file mtime ≥ cutoff; for transcripts, the whole session with its side and linked files is included if *any* of its files changed). Estimate size. Check free space on the output filesystem (need about `estimated_compressed × 1.1` plus spool, where `estimated_compressed = bytes / 6` conservatively). Print the plan, then prompt (`[y/N]`; `-y` skips). `--dry-run` stops here.
3. **Pack.** `rayon::scope` over the sorted tasks. A byte-budget semaphore limits how much uncompressed data is in flight (default 256 MiB, `--mem`). Each task:
   - `snapshot()` (§7) streams into `TarEntryEncoder`, which emits the header, data and padding into a `FrameEncoder` (zstd level N, checksum on, new frame every 8 MiB uncompressed). Small files go into a per-worker batch buffer that is flushed at about 4 MiB.
   - The result is `Packed { seq, frames: Vec<Bytes> | SpillFile, entries: Vec<EntryMeta{rel, size, blake3, uoff, jsonl, meta}> }`.
   - On retry or discard (§7.2), the worker drops its buffers.
4. **Spool.** A single writer thread receives `Packed` over a bounded crossbeam channel, puts results back in `seq` order with a `BTreeMap`, appends the frames to `<out>/.<name>.spool` and records `off` and `clen` per entry.
5. **Finalize.** Build the manifest from the entry metas, inventory and index. Then:
   - Write `<out>/<name>.partial`: frame 0 (manifest tar entry), then a stream copy of the spool (using `copy_file_range` or `fcopyfile` where available), then the EOF frame. SHA-256 is computed over everything as it is written.
   - `fsync(partial)`, then `rename(partial → final)`, then `fsync(dir)`. Write the `.sha256` sidecar the same way. Delete the spool.
6. **Quick verify** (default on; `--no-verify` skips it). Re-read frame 0 and parse the manifest. Then decompress every payload frame **in parallel**, checking the zstd frame checksums and that the frame boundaries match the index. Full BLAKE3 re-verification is `ccb verify` (§10). Then rotate per `--keep` (§9.3).

Cancellation (Ctrl-C) stops workers at the next chunk, removes `.partial` and `.spool`, and exits with code 4.

### 9.2 Progress

`Event::Progress { bytes_read, bytes_total, items_done, items_total }`. The bar is byte-weighted, as in ccb 1.x. It shows the current item label (`project/session` short form), MB/s (input) and output ratio. Updates are throttled to about 10 Hz. No bar is drawn without a TTY or with `--quiet`; `--json` prints only the final document.

### 9.3 Rotation (`--keep`)

`--keep 10` keeps the 10 newest; `--keep 30d` keeps the last 30 days; both can be combined: `--keep 10,30d` keeps an archive if either rule keeps it. Only archives in the output dir that match ccb's naming, have kind `full` or `partial` and have `source.root` equal to this root are considered. Rotation reads each candidate's manifest, which is cheap thanks to frame 0. Deletion is logged, and `--dry-run` shows it. An exclusive lock on `<out>/.ccb.lock` is held for the whole backup and rotation.

---

## 10. Verify

```
verify(archive):
  1. open; read frame 0 → tar entry must be "manifest.json"; parse; check format/version     → else Fail(Format)
  2. sidecar present? stream SHA-256 of whole file in parallel with step 3; compare           → Fail(Sidecar)
  3. for frame groups in parallel (bounded):
       decompress (zstd checksum validates) → parse tar entries → for each entry:
         - must exist in manifest.files (by path), size equal
         - BLAKE3 of content equals manifest
         - if kind is JSONL: content empty or ends with '\n'; every line parses as JSON (serde_json::from_slice::<IgnoredAny>)
         - frame.off/clen/uoff consistent with where it was found
  4. every manifest.files entry seen exactly once; no extra members; EOF marker present
  5. report: ok | list of failures (path, check, detail); exit 3 on any failure
```

`--fast` skips step 3's JSON line parse. `--json` emits `{ok, checks:[{name, ok, detail}], failures:[…]}`.

---

## 11. Restore

### 11.1 Inputs

`restore <archive|dir> [--to ROOT] [--mode merge|overwrite|mirror] [--project SEL]… [--session ID]… [--only TIER|KIND]… [--remap OLD=NEW]… [--rewrite-cwd] [--strict] [--preserve-mtime|--touch] [--no-safety] [-y] [--dry-run]`

For a directory, pick the newest archive with `kind ∈ {full}` (`--any-kind` widens this). P2: `--chain` applies the newest full archive and then every later partial in time order. That is safe because merge is idempotent.

### 11.2 Planning (pure function, unit-tested)

```rust
fn plan(manifest: &Manifest, live: &LiveView, opts: &RestoreOpts) -> RestorePlan
```

For each manifest file in scope, compute `target_rel` (after remap), stat the live target and classify:

| Live state | Archive vs live | merge | overwrite | mirror |
|---|---|---|---|---|
| missing | — | **Add** | Add | Add |
| present | same size and BLAKE3 | Identical (skip) | Identical | Identical |
| present, JSONL | live is a strict prefix of archive | **Extend** (write archive version) | Extend | Extend |
| present, JSONL | archive is a strict prefix of live | KeepLive (skip) | **Overwrite** | Overwrite |
| present | otherwise different | **Conflict** (skip, report) | Overwrite | Overwrite |
| present, not in archive (in scope) | — | — | — | **Delete** |
| session is live | any write or delete | SkipLive (or abort with `--strict`) | same | same |

- Prefix test: if `live.size < arch.size`, compare `BLAKE3(live)` with BLAKE3 of the first `live.size` bytes of the archive entry, decompressed by seeking through the frame index. This is cheap because only the needed frames are decoded.
- **Mirror scope** is the set of project dirs and linked session paths covered by the selection. Mirror never deletes outside it. With no filters, the scope is the archive's tiers, which is why it needs a confirmation that ignores `-y`.
- `history.jsonl` uses a special **line-union merge**: lines in live are kept in order, and archive lines not present (by exact bytes) are inserted, ordered by `timestamp`. Implemented as a streaming merge of two timestamp-sorted sequences. If either side is not sorted, it falls back to Conflict.
- Conflicts can be resolved with `--on-conflict skip|keep-both|overwrite`. `keep-both` writes the archive version as `<name>.ccb-<ts>.jsonl`, which Claude Code ignores as an unknown session id. It is reported so the user can inspect it.

### 11.3 Plan output

```
Restore plan  (merge)  ccb-alice-mbp-20261209-100000.tar.zst → /Users/bob/.claude
  remap: /Users/alice → /Users/bob
  add 812 · extend 37 · identical 4,105 · keep-live 3 · conflict 1 · skip-live 2
  writes 1.2 GB · safety archive covers 37 files (88 MB)
  ! 2 sessions are live in a running Claude Code; they will be skipped
  ! 120 sessions are older than cleanupPeriodDays=30 → see --touch (§11.7)
Proceed? [y/N]
```

### 11.4 Remap and `--rewrite-cwd`

Remap changes only *target paths* (§5.5). `--rewrite-cwd` additionally changes the content of restored JSONL. It works as a **byte-level, JSON-escape-aware, field-anchored replacement**:

```
needle = b"\"cwd\":" + json_escape_quoted(OLD)[..-1]   // e.g. "cwd":"/Users/alice   (without closing quote)
on match, require next byte ∈ { '"', '/' } (component boundary) → replace OLD part with json_escape(NEW)
```

Also handled: optional whitespace after the colon (scan for `"cwd"` followed by `\s*:\s*"`). No other fields are touched; paths inside tool inputs and outputs are history and stay as they were. Rewritten files get a new BLAKE3, which is recorded in the journal; the post-verify compares against the *transformed* hash. Known limitation, which is documented: file-history snapshots refer to the old absolute paths, so rewind after a remap may not find them.

### 11.5 Safety archive

Unless `--no-safety` (which needs a confirmation that ignores `-y`): before any write, pack the live versions of every file classified **Extend / Overwrite / Delete** into `pre-restore-<ts>.tar.zst` with the backup engine (an explicit file list, the same snapshot rules). Set `restore.created_paths` to every **Add** target. The prompt is `[Y/n]`, as in ccb 1.x. Because the archive covers only touched files (L3), it is typically small.

### 11.6 Apply, journal, rollback

The journal lives at `$STATE/ccb/journal/<id>.jsonl` and is append-only. Every line is fsynced.

```
{"j":"begin","id":…,"archive":…,"target_root":…,"safety":…,"ops":N}
{"j":"op","i":0,"action":"add","rel":…,"tmp":…}            // written before the op
{"j":"done","i":0,"blake3":…}                               // written after rename + dir fsync
…
{"j":"verified"} | {"j":"rolled_back"} | {"j":"commit"}
```

Per op:

```
Add/Extend/Overwrite: create parent dirs (record created dirs in journal) →
    write to "<dir>/.<name>.ccb-tmp-<rand>" streaming from archive (seek via frame index),
    hashing as we write → fsync(tmp) → set mtime (§11.7) → rename(tmp, target) → fsync(dir)
Delete: rename(target, "<dir>/.<name>.ccb-del-<rand>") (reversible until commit) → fsync(dir)
```

After all ops:
- **Post-verify:** re-hash each written target and compare with the expected BLAKE3.
- **Commit:** remove the `ccb-del-*` files, then write `{"j":"commit"}`.

**Rollback** (any error, or Cancel), processing `done` ops in reverse:
- Add → delete target, then delete created dirs if empty.
- Extend/Overwrite → restore from the safety archive using the same atomic write.
- Delete → rename `ccb-del-*` back.

Write `rolled_back`. If rollback itself fails, stop and print the exact manual recovery command, which is `ccb recover <journal-id>`.

**Crash recovery:** every command that mutates (restore, prune) first checks `$STATE/ccb/journal/` for journals without `commit` or `rolled_back`. If it finds one, it refuses to continue and suggests `ccb recover [--rollback|--resume] <id>`. `doctor` reports open journals too.

### 11.7 Timestamps and retention (PRD R13)

Restoring transcripts with their original mtime may make Claude Code's retention cleanup delete them on its next start, if cleanup is mtime-based (PRD Q9). The policy:

- Default (`--mtime auto`): set the original mtime, **unless** `now - mtime > cleanupPeriodDays - 1d`, in which case set mtime to now and count it as "refreshed".
- `--preserve-mtime` always uses the original. `--touch` always uses now.
- The plan output warns about at-risk sessions. If Q9 shows that cleanup uses timestamps inside the files, `auto` cannot help. In that case restore prompts the user to raise `cleanupPeriodDays` first (P2: `doctor --fix-retention`).

### 11.8 App state restore (P2)

Only with `--with-app-state`. It requires no Claude Code process to be running, because Claude Code rewrites `.claude.json` often. The steps:

1. Read the live JSON.
2. For each archived `projects[path]` entry (remapped): add it if missing; if it exists, merge `allowedTools` (union) and keep the live values for everything else.
3. Never restore redacted fields.
4. Back up the live file into the safety archive.
5. Write atomically, preserving key order (`serde_json` with the `preserve_order` feature).

---

## 12. Prune

```
prune [--missing-only] [--older-than DUR] [--larger-than SIZE] [--project SEL]… [--any]
      [--sessions] [--backup-first|--no-backup-first] [-y] [--dry-run]
```

- **Unit:** a project (default), or with `--sessions` individual sessions inside the selected projects, chosen by the same criteria applied per session.
- **Criteria:**
  - `missing`: `path_exists == Some(false)`. Unknown paths never count as missing.
  - `older-than`: `last_activity < now - DUR`, where last activity is the max mtime over the transcripts and linked files.
  - `larger-than`: the unit's size.
  - Criteria are ANDed; `--any` ORs them. At least one criterion is required.
- **Exclusions:** units with live sessions. The project that matches the current working directory is excluded unless it is named explicitly.
- **Flow:**
  1. Print a table of candidates (path, sessions, size, last activity, reason).
  2. Confirm.
  3. Back up first: **one** `prune-<ts>.tar.zst` for the whole batch, `kind = prune`. Unlike 1.x's per-item zips, one archive per batch is faster and easier to restore.
  4. Journaled deletes (rename to `ccb-del-*`, then commit), as in §11.6.
- `--no-backup-first` requires a confirmation that ignores `-y` (`--force` is needed in non-interactive mode).
- Never touches anything outside `projects/<enc>/`, `file-history/<sid>/`, `todos/<sid>*` and `session-env/<sid>/`. P2: `--forget-app-state` removes `.claude.json` project entries for missing paths, under the §11.8 rules.

---

## 13. Doctor, live-session detection, retention

### 13.1 Live detection (`core::live`)

```
LiveSet = {}
for f in <root>/sessions/*.json:
    r = parse {pid, sessionId, cwd, procStart?, status?}  (tolerant)
    if process_alive(pid) and start_time_matches(pid, procStart):   // guards PID reuse
        LiveSet.add(sessionId, cwd)
if LiveSet is empty and process_scan_finds_claude():               // fallback: sysinfo, exe name "claude" or node cmdline containing "claude"
    LiveSet.unknown = true   → treat transcripts with mtime within 15 min as live
```

- `process_alive`: `kill(pid, 0)` on Unix (`ESRCH` means dead); `OpenProcess` plus `GetExitCodeProcess` on Windows, through `sysinfo`.
- `start_time_matches`: compare against the `sysinfo` process start time with ±2 s tolerance, if `procStart` can be parsed; otherwise skip the check.
- Backup does not *need* live detection (§7) but reports it. Restore and prune use it to avoid writing to live sessions.

### 13.2 Claude Code version

Taken from the `version` field of the newest transcript line: free, with no subprocess. Fallback: `claude --version` with a 2 s timeout, only in `doctor`.

### 13.3 Doctor report

Sections: Root (paths, sources), Sizes per tier/kind, Projects (count, missing-path count, unknown-path count), **Retention** (`cleanupPeriodDays` effective value; sessions that will be deleted within 1, 7 and 30 days; last cleanup time from `.last-cleanup`), Backups (newest archive in the output dir and its age; red if older than half the retention period), Live sessions, Open journals, Unknown top-level entries, Disk (free space against the estimated full backup). Exit code 10 if any warning, 0 if healthy.

---

## 14. Browse TUI (`ccb-tui`)

**[TUI.md](TUI.md) is the authoritative spec**: information architecture, screens, keymap, components, theming, performance budget, acceptance tests. This section records only the engineering decisions the rest of the TRD depends on.

- **Stack:** `ratatui` + `crossterm` (alternate screen, raw mode, mouse capture, bracketed paste, focus events, keyboard enhancement flags where the terminal supports them). A panic hook and a `Drop` guard always restore the terminal.
- **Architecture:** Elm-style. `App` state, `Msg`, `update(&mut App, Msg) -> Vec<Cmd>`, a pure `view(&App, &mut Frame)`. Commands run on a worker pool (std threads + `crossbeam_channel`; no async runtime). Results come back as `Msg`s through one `select!` that also carries terminal events, a file-watcher channel (`notify`), and a render tick that only fires while animations or jobs are active.
- **Data:** the TUI talks only to the `Source` trait (§4.4) and the source-specific read APIs (`claude::index`, `claude::transcript`). It never touches the filesystem directly. Mutations always go through the same plan → confirm → journaled apply path as the CLI, so TUI and CLI behave the same.
- **Virtualization:** every list renders only visible rows from an index vector, and fuzzy matching (`nucleo`) runs off the UI thread with incremental results. The transcript viewer uses `claude::transcript`'s line-offset index and decodes and lays out only the records in view, plus a small margin.
- **Non-TTY:** if stdin or stdout is not a TTY, print a TSV table and exit 0, with a hint on stderr (1.x behavior).
- **Testing:** `TestBackend` + `insta` snapshots, scripted key sequences (port of 1.x `SimulateUpdates`), property-based random key fuzzing with invariants, and render benches (TUI.md §11).

---

## 15. CLI specification

### 15.1 Command tree (clap derive)

```
ccb [GLOBAL] <COMMAND>                                   # source = Claude Code unless config default_source = "grok"
  backup     [--project SEL]… [--session ID]… [--only KIND]… [--since DUR|DATE|last] [--with-config]
             [--with-app-state [--no-redact]] [--include GLOB]… [--exclude GLOB]… [--level 1-19] [--threads N]
             [--mem SIZE] [--keep N|DUR[,…]] [--no-verify] [--reveal|--no-reveal] [--name STEM]
  restore    <ARCHIVE|DIR> [--source claude|grok]        # source auto-detected from the archive (§4.5.6)
             Claude: [--to ROOT] [--mode merge|overwrite|mirror] [--project SEL]… [--session ID]… [--only KIND]…
                     [--remap OLD=NEW]… [--remap-dir OLDENC=NEWENC]… [--rewrite-cwd] [--on-conflict skip|keep-both|overwrite]
                     [--mtime auto|preserve|touch] [--no-safety] [--strict] [--any-kind]
             Grok:   [--user-dir DIR] [--global-only] [-w/--workspace SEL] [--no-auto-close]   (1.x flags, accepted here)
  list       <ARCHIVE|DIR> [--sessions] [--files]        # any source
  verify     <ARCHIVE> [--fast]                          # any source
  browse     [--source claude|grok] [--archive PATH] [--missing-only] [--project SEL]
  prune      [--missing-only] [--older-than DUR] [--larger-than SIZE] [--project SEL]… [--any] [--sessions]
             [--backup-first|--no-backup-first]
  clean      → alias of prune (prints a one-line note)
  doctor     [--source claude|grok|all] [--fix-retention DAYS]          (fix: 2.1)
  schedule   install|status|remove [--every daily|hourly|CRON] [--source claude|grok] [-- BACKUP-FLAGS]
  export     <SESSION-ID|ARCHIVE:SESSION-ID> [--format md|json] [--tools full|summary|none] [--thinking] [-o FILE]
  recover    [<JOURNAL-ID>] [--rollback|--resume]
  claude     <command> …                                 # explicit Claude namespace (same as unprefixed when default_source = claude)
  grok       <backup|restore|list|verify|clean|prune|browse|doctor> …   # alias: cursor
             backup  [--user-dir DIR] [--global-only] [-w/--workspace SEL] [--reveal|--no-reveal]
             restore <ZIP|DIR> [--user-dir DIR] [--global-only] [-w SEL] [--no-auto-close]
             clean   --older-than 3m|6m|12m|Nd [--missing-only] [--backup-first|--no-backup-first] [--user-dir DIR]
             prune   (AND semantics, like Claude prune)
             browse  [--missing-only] [--user-dir DIR]
  about | version [--json] | completions <bash|zsh|fish|powershell|elvish> | man [--out DIR]
  extract    <ARCHIVE> <DEST> [filters]                  (2.1)
  search     <QUERY> [...]                               (2.1)

GLOBAL: --claude-dir PATH  -o/--output DIR  -y/--yes  --force  --dry-run  -v/--verbose (repeatable)  -q/--quiet
        --json  --no-color  --config PATH  --log-file PATH
```

**1.x flag guard (PRD S3).** On an unprefixed command whose effective source is Claude, the flags `--global-only`, `-w/--workspace`, `--user-dir` and `--no-auto-close` are parsed by a hidden compatibility layer. They are not accepted. ccb exits with code 2 and prints, for example: `--global-only is a Grok/Cursor option. Did you mean: ccb grok backup --global-only -y -o ~/backups ?` The suggestion repeats the user's own arguments.

**First-run notice.** When a 1.x user upgrades (Grok or Cursor data exists, no ccb 2 config exists, `default_source` is unset), the first interactive unprefixed command prints a three-line notice once: "ccb 2.0 now targets Claude Code by default; for Grok/Cursor use `ccb grok …` or set `default_source`". It records that the notice was shown in `$STATE/ccb/notices.json`. The notice is never printed with `--json` or without a TTY.

### 15.2 Environment variables

| Var | Effect |
|---|---|
| `CLAUDE_CONFIG_DIR` | Claude root (§3.1) |
| `CCB_OUTPUT_DIR` | Default output directory (per-source subfolders are appended) |
| `CCB_DEFAULT_SOURCE` | `claude` (default) or `grok`, for unprefixed commands |
| `CCB_CONFIG` | Config file path |
| `CCB_LOG` | `tracing` filter (for example `ccb_claude=debug`) |
| `NO_COLOR`, `TERM=dumb` | Disable color |

Precedence: flag > env > config file > built-in default.

### 15.3 Exit codes

`0` ok · `1` error · `2` usage, ambiguous selector, or 1.x flag on a Claude command · `3` verify failed · `4` cancelled (user, Ctrl-C, or a required confirm without a TTY) · `5` partial success (items skipped: unstable, live, conflict) · `10` doctor warnings.

### 15.4 JSON output

With `--json`, stdout carries exactly one document:
```json
{ "schema": 1, "command": "backup", "source": "claude", "ok": true, "exit_code": 0,
  "result": { "archive": "/…/ccb-claude-…tar.zst", "sha256": "…", "files": 5123, "bytes_in": …, "bytes_out": …, "duration_ms": 2710,
              "skipped": [], "rotated": [] },
  "warnings": [ { "code": "live_session", "message": "…", "path": "…" } ] }
```
There is one result schema per command and source (`schemas/output-<cmd>-v1.json`, generated with `schemars`). Errors also produce a document, with `ok: false` and `error: {code, message}`.

### 15.5 Man page and completions

`clap_mangen` and `clap_complete` generate the man page and completions from the same clap tree, at release time (via `xtask`, shipped in the release tarball for the Homebrew formula) and at runtime (`ccb completions <shell>`, `ccb man`). Dynamic completion of archive paths, session ids and project selectors is a 2.1 item (`clap_complete` dynamic engine).

---

## 16. Configuration, paths, locking

ccb uses **XDG-style paths on both macOS and Linux**. This is predictable for Homebrew users, easy to document, and the same on every machine. macOS-native locations are not used.

| Purpose | Path (env override) |
|---|---|
| Config | `$XDG_CONFIG_HOME/ccb/config.toml` → `~/.config/ccb/config.toml` (`CCB_CONFIG`, `--config`) |
| Default output | `~/ccb-backups/claude/`, `~/ccb-backups/grok/` (`CCB_OUTPUT_DIR`, `-o`). Created with mode 0700. |
| State (journals, notices, last-run) | `$XDG_STATE_HOME/ccb` → `~/.local/state/ccb` |
| Cache (index cache) | `$XDG_CACHE_HOME/ccb` → `~/.cache/ccb` |

```toml
# ~/.config/ccb/config.toml
default_source = "claude"          # or "grok" to keep 1.x behaviour for unprefixed commands
output_dir     = "~/ccb-backups"   # per-source subfolders are appended

[claude]
level = 3
keep = "14,30d"
with_config = true
exclude = ["projects/*/*/tool-results/*.png"]
[claude.remap]                     # applied by default on restore when the archive host differs
"/Users/alice" = "/home/alice"

[grok]
user_dir = ""                      # empty = auto-detect (Grok, then Cursor)

[tui]
theme = "auto"                     # auto | dark | light | high-contrast | mono
keymap = "default"                 # default | vim | emacs ; per-key overrides in [tui.keys]
mouse = true
[tui.keys]
delete = "d"
```

**Locks** (`fs4` advisory, non-blocking; a held lock gives exit 1 with a "another ccb is running (pid N)" message): `<output>/.ccb.lock` for backup and rotation, and `$STATE/ccb/mutate.lock` for restore, prune and recover, across both sources. The TUI takes the mutate lock only while a mutating job runs.

---

## 17. Errors, logging, output

- `ccb-core` uses `thiserror`:
  ```rust
  pub enum Error {
      Usage(String), Ambiguous{ query: String, matches: Vec<String> }, NotFound(PathBuf),
      Io{ path: PathBuf, op: &'static str, source: io::Error },
      Format{ archive: PathBuf, detail: String }, UnsupportedVersion{ found: u32, max: u32 },
      Verify(VerifyReport), Cancelled, Locked(PathBuf), OpenJournal(String),
      LiveSession{ id: String }, Rollback{ cause: Box<Error>, rollback: Option<Box<Error>> },
  }
  impl Error { pub fn exit_code(&self) -> u8 { … } }
  ```
  Every I/O error carries the path and the operation (`fs-err` style).
- The CLI uses `anyhow` only at the edge, for context chains. Error messages follow the pattern "what failed, why, try X".
- **Logging:** `tracing`. `-v` shows info, `-vv` debug and `-vvv` trace, on stderr. `--log-file` adds a JSON-lines file sink. No log file is written by default (L10).
- **Streams:** human-facing progress and plans go to stderr; the final summary goes to stdout. `--json` replaces the stdout summary and silences decorative stderr output, except warnings when `-v` is set.

---

## 18. Platform notes

| Concern | macOS | Linux | Windows (2.x, not in 2.0.0) |
|---|---|---|---|
| Root | `~/.claude` | `~/.claude` | `%USERPROFILE%\.claude` |
| Path encoding | as §3.3 | as §3.3 | `C:\Users\a\x` → `C--Users-a-x` (to verify when Windows is picked up) |
| Created time | `Metadata::created()` (birthtime) | `created()` via statx; may be `Err` on old kernels or some filesystems, then fall back to `None` | `created()` |
| Durable rename | `rename` + `fsync(dir)`; `F_FULLFSYNC` optional via `--paranoid` | `rename` + `fsync(dir)` | `MoveFileExW(REPLACE_EXISTING \| WRITE_THROUGH)`; no dir fsync |
| Fast copy (spool → final) | `fcopyfile`/`std::io::copy` | `copy_file_range` (std uses it) | `std::io::copy` |
| Live detection | sessions registry + `kill(pid,0)` | same | sessions registry + `sysinfo` |
| Reveal | `open -R` | `xdg-open <dir>` (P2) | `explorer /select,` (P2) |
| Schedule | launchd agent `~/Library/LaunchAgents/com.nikitay.ccb.backup.plist`, or `brew services start ccb` | systemd `--user` timer, `brew services` (systemd under the hood), or cron line | Task Scheduler `schtasks` (P3) |
| Grok `User` dir | `~/Library/Application Support/{Grok,Cursor}/User` | `~/.config/{Grok,Cursor}/User` | `%APPDATA%\{Grok,Cursor}\User` |
| Grok app version | `Info.plist` via `plist` crate | `grok`/`cursor --version` | — |
| Homebrew | primary channel (arm64, x86_64) | primary channel (x86_64, arm64; static musl binary) | — (scoop/winget later) |
| Sharing violations | — | — | retry with backoff (5 × 100 ms) when Claude Code holds a file open |

---

## 19. Dependencies

Pin versions in `Cargo.lock`. The choice of crate is what matters; exact versions are taken at implementation time.

| Crate | Purpose | Notes |
|---|---|---|
| `clap` (derive, env, wrap_help, color), `clap_complete` | CLI, completions | |
| `serde`, `serde_json` (+`preserve_order` for app state only), `toml` | Data | `sonic-rs` as an optional fast path for the index (§6.2) |
| `schemars` | JSON Schemas for manifest and outputs | |
| `rayon`, `crossbeam-channel` | Parallelism, pipelines | |
| `jwalk` | Parallel directory walk | |
| `globset` | include/exclude | |
| `memchr` | Line splitting, needle search | |
| `blake3` | Per-file hashing | SIMD; `rayon` feature for huge files |
| `sha2` (asm) | Archive SHA-256 (sidecar compatibility) | |
| `zstd` / `zstd-safe` | Frame-level compression | Static lib; `zstdmt` not required (parallel across files) |
| `tar` | Entry encode/decode (PAX) | Header building is driven by hand for determinism |
| `tempfile`, `fs-err`, `filetime`, `fs4` | FS helpers, mtime, locks | |
| `directories`, `gethostname` | Platform paths, host | |
| `jiff` (or `time`), `humantime` | Timestamps, `30d`/`6m` parsing | `jiff` handles calendar months correctly for `6m` |
| `bytesize` | Size parse and print | Single formatter (L16) |
| `sysinfo` (minimal features), `nix` (unix) | Processes, `kill(0)`, statvfs | |
| `indicatif`, `anstream`, `owo-colors` | Progress, color with NO_COLOR | |
| `ratatui`, `crossterm`, `unicode-width`, `unicode-segmentation` | TUI core | See TUI.md §10 |
| `nucleo` | Fuzzy matching (Helix's matcher), incremental and multithreaded | TUI filter, command palette |
| `syntect` (default-fancy, bundled defaults) + `pulldown-cmark` | Syntax-highlighted code and markdown in the transcript viewer and `export` | About +3 MB binary; behind the default-on `highlight` feature (PRD Q10) |
| `notify` | Live refresh of the TUI when transcripts change | Debounced 250 ms |
| `terminal-colorsaurus` (or equivalent) | Detect a light or dark terminal background for `theme = auto` | Falls back to dark |
| `rusqlite` (`bundled`) | Grok SQLite snapshot and validation | Static SQLite; no system lib |
| `zip`, `flate2` (`zlib-rs`) | Grok 1.x-compatible zip archives | Deflate only, for 1.x readers |
| `plist` | Grok/Cursor app version on macOS | Replaces `defaults read` subprocess |
| `clap_mangen` | Man page | Generated at release (xtask) |
| `thiserror`, `anyhow`, `tracing`, `tracing-subscriber` | Errors, logs | |
| `ctrlc` | Cancel | |
| `age` (P2, optional feature) | Archive encryption | |
| dev: `assert_cmd`, `assert_fs`, `predicates`, `insta`, `proptest`, `criterion`, `jsonschema`, `fail` (failpoints) | Tests | |

Supply chain: `cargo deny` (licenses: MIT/Apache/BSD/ISC/Zlib/Unicode only; advisories; no duplicate majors where avoidable) and `cargo audit` in CI.

---

## 20. Performance engineering

### 20.1 Budget for 1 GB / 5k files (8 cores, NVMe, warm cache)

| Stage | Work | Estimate |
|---|---|---|
| Scan | 5k `lstat` | ≈ 20–50 ms |
| Pack | read 1 GB + BLAKE3 + zstd-3 + index probe, 8 workers | zstd-3 ≈ 250–400 MB/s/core, so ≈ 0.4–0.6 s; JSON probe ≈ 0.3–0.6 s of CPU spread across workers |
| Spool → final | copy ≈ 100–150 MB compressed + SHA-256 | ≈ 0.1–0.2 s |
| Quick verify | parallel decompress ≈ 1.5 GB/s/core | ≈ 0.1–0.2 s |
| **Total** | | **≈ 1–2 s** (target ≤ 4 s, leaving headroom for cold cache and slower disks) |

### 20.2 Techniques

- One read per byte (copy, hash, compress and index fused).
- Parallelism across files. Large files are split into frames whose compression can be farmed out with `rayon::join` on chunk boundaries.
- Bounded in-flight bytes (semaphore) keep RSS flat. Compressed frames over 32 MiB spill to the spool directly.
- `BufReader` of 1 MiB with `pread`. On Linux, `posix_fadvise(SEQUENTIAL)`; on macOS, `F_RDAHEAD`.
- Hot loops avoid allocation: buffers are reused per worker, and probe structs borrow from the line.
- `--since last` touches only the inventory and changed files (the incremental index cache avoids reparsing).
- Release profile: `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`. Optional PGO in the release pipeline once benches are stable.

### 20.3 Benchmarks (CI)

- `xtask gen-fixture --bytes 1G --projects 30 --sessions 5000 --seed 42` builds a deterministic synthetic root (§21.2).
- `criterion`: `encode`, `probe_line` (small, huge, malformed), `last_newline_end`, frame encoder throughput.
- `hyperfine` macro benches: `backup`, `backup --since last`, `list`, `verify`, `restore` into an empty root, `browse` first frame (headless), `grok backup` on a 2 GB fixture DB (against the 1.1.2 binary as a baseline). TUI render benches are listed in TUI.md §11. Results are stored as JSON artifacts. A run fails if it is more than 15% slower than the moving baseline on the same runner class.

---

## 21. Testing strategy

### 21.1 Guardrails

- Every test uses a temp root via `--claude-dir` / `CLAUDE_CONFIG_DIR` and `--user-dir` for Grok. Under `cfg(test)` and in debug builds, `root::resolve` **panics** if the resolved root canonicalizes to the real `~/.claude` and `CCB_ALLOW_REAL_ROOT` is not set. The same applies to the real Grok and Cursor `User` dirs. This copies the "tests never touch your live storage" guarantee from ccb 1.x.

### 21.2 Fixture generator (`xtask gen-fixture`)

Produces a synthetic Claude root with:
- Projects with tricky paths: spaces, dots, unicode, near-collisions (`/a-b/c` vs `/a/b-c`), a missing path, an unknown path.
- Transcripts mixing all Appendix A record types. Some lines are huge (5 MB tool results), and one malformed line is included.
- Subagents, tool-results (txt, json, png), memory, file-history versions, todos, `history.jsonl`, paste-cache, config tier files, a `.claude.json` with secrets in `mcpServers.*.env` (to test redaction), a `.credentials.json` (to test the deny list), `sessions/<pid>.json` pointing at the test's own pid (to test live detection), and an unknown top-level dir.

There are also small handwritten fixtures per Claude Code version under `fixtures/` (synthetic content, real shapes).

### 21.3 Test matrix

| Layer | Tests |
|---|---|
| Unit | `encode` (proptest: output ⊆ `[A-Za-z0-9-]`, length preserved), selector matching and ambiguity, remap math, classification table, `last_newline_end` (block boundaries, no newline, CRLF), probe extraction per record type, duration and size parsing, restore **plan matrix** (every cell of §11.2), history line-union merge, cwd rewrite (escaping, boundaries, whitespace variants) |
| Integration | Round-trip: backup, wipe, restore, then a **byte-for-byte and mtime-equal** tree compare (mirror mode, `--mtime preserve`). Merge idempotency (restore twice gives no second-run changes). Partial `--since` chain. Remap and migration (`/Users/a` → `/home/a`, then the encoded dirs match `encode(new)`). Deny list (credentials never present in any archive, checked by scanning the tar). Redaction. Live-session skip. Verify detects bit-flips (corrupt one byte in each region: frame 0, payload, EOF), missing or extra members, wrong sidecar. |
| Concurrency | An appender thread writes lines (random sizes, including > 1 MiB) to fixture transcripts during backup. Every archived JSONL must be a prefix of the final file and end in `\n`. A rewriter thread does rename-replace and in-place truncate+rewrite; backup must retry, or skip with exit 5, and never archive a torn file. |
| Crash / fault injection | `fail` failpoints after each journal phase (tmp written, renamed, dir fsynced, pre-commit), plus forced ENOSPC on the spool: assert live data is unchanged or fully restored, and that `recover --rollback` / `--resume` converge. Also kill -9 subprocess tests on Linux CI. |
| Format compatibility | Golden archives for every `format_version` are checked in (≤ 100 KB each). The current reader must `list`, `verify` and `restore` them. Determinism test: the same fixture twice gives identical bytes apart from the `created_at` region (compare with `created_at` fixed via `CCB_FIXED_TIME`). |
| CLI e2e | `assert_cmd`: help, version, completions, every command against a fixture. `--json` validated against `schemas/*.json`. Exit codes. Missing-arg hints. `NO_COLOR` output has no ESC bytes. Non-TTY browse table. |
| TUI | `TestBackend` and `insta` snapshots, key-sequence simulations (delete with backup-first, dry-run, filter, sort stability on refresh), layout invariants at small sizes. |
| Grok parity | The ccb 1.x e2e suite (`test/e2e/cli_test.go`), ported command by command to `ccb grok …`. Golden zips produced by **ccb 1.1.2** from fixtures, checked in: 2.0 must `list`, `verify` and `restore` them. **Reverse compatibility:** CI downloads the v1.1.2 release binary and runs `ccb list`, `verify` and `restore` against zips written by 2.0. WAL-sidecar restore case (L19). Schema fail-loud cases ported from `internal/schema/schema_test.go`. |
| Migration UX | 1.x flag guard: every 1.x flag on an unprefixed command gives exit 2 and the exact suggestion. `default_source = "grok"` makes unprefixed commands behave like 1.x. The first-run notice is shown once and never with `--json` or without a TTY. |
| Packaging | `brew install --build-from-source` of the generated formula in CI (macOS + Linux containers), `brew test ccb`, `brew audit --strict --online` on the tap formula, completions and man page present after install (see DISTRIBUTION.md §6). |
| Platform | CI matrix: macOS arm64, macOS x86_64, Ubuntu x86_64 (glibc), Alpine (musl), Ubuntu arm64. Windows is not in 2.0.0. |

---

## 22. Build, release, distribution

[DISTRIBUTION.md](DISTRIBUTION.md) has the full plan. The key decisions:

- **Toolchain:** stable Rust. MSRV is pinned (`rust-toolchain.toml`, `rust-version`). `rustfmt` and `clippy -D warnings` (pedantic on core) run in CI.
- **Version source:** `[workspace.package] version` in `Cargo.toml`. It replaces 1.x's `VERSION` file, the ldflags injection and `scripts/bump-version.sh`; `cargo set-version` or `cargo release` bump it. The archive `format_version` values are versioned separately (§8.5, §4.5.3).
- **Release:** `cargo-dist`. A `v*` tag builds `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl`. It publishes a GitHub Release (tarballs containing the binary, completions, man page, README, LICENSE and CHANGELOG, plus `SHA256SUMS`) and **pushes the generated formula to `nikitaycs50/homebrew-tap`**. That replaces the manual `print-brew-formula.sh` flow.
- **Formula extras:** completions and man page installed from the tarball, a `service` block for scheduled backups, `caveats` explaining the 2.0 source change, and a `test` block. `ccb@1` stays available for pinning 1.x.
- **Artifacts:** stripped binary ≤ 15 MB. `ccb version --json` includes the git SHA, target, enabled features and build profile.
- macOS codesigning and notarization are optional, because Homebrew installs avoid Gatekeeper quarantine. Revisit for direct downloads.

---

## 23. Security and privacy

- No network code, and `cargo deny` bans network crates in `ccb-core`. No telemetry.
- **Credentials are never archived.** Hard deny list (§5.2) plus a test that scans archives. Content-based secret detection is *not* attempted; the docs say clearly that transcripts can contain secrets that were pasted or printed by tools.
- **App state redaction** (default on): `mcpServers.*.env` values → `"<redacted>"`, `mcpServers.*.headers` → redacted, `oauthAccount` → removed, `userID` and `machineID` → removed. The manifest records `app_state_redacted: true`. Restore never writes redacted placeholders back.
- **Archive permissions:** files 0600, directories 0700.
- **Extraction safety:** every archive path must be a normalized `RelPath` under `claude/` or `app-state/` with no `..`, no absolute path, no NUL, and must be present in the manifest. Symlink and hardlink tar entries are rejected. Targets are computed by joining onto the resolved root, then re-checked with `starts_with(root)` after canonicalizing the parent dir.
- **Privacy in the manifest:** titles and first-prompt excerpts are user content. `--no-titles` leaves them out of the manifest (titles are then computed on demand from the payload). `session-owner` records (account and organization UUIDs) stay inside transcripts as-is; ccb never copies them into the manifest.
- **Encryption (2.1+):** `--encrypt-to <age-recipient>` / `--passphrase` wraps the *whole* file, giving `*.tar.zst.age`. `list` decrypts only the first chunks needed for frame 0 (age STREAM is chunked at 64 KiB). Frame-index seeks need decrypt-from-start or a chunk-aligned design, so the first encrypted format restores by streaming. A chunk-aligned design is tracked for a later format version.

---

## 24. Implementation plan

The milestones match the PRD (§14). No code is written until this document set is approved.

| Milestone | Tasks | Definition of done |
|---|---|---|
| **M0 Spike** (1 wk) | `v2` branch; Cargo workspace skeleton (5 crates), CI (fmt, clippy, test, deny), `xtask`. Claude: `root`, `layout`, `encode`, `snapshot` + `last_newline_end`, frame-indexed writer (spool, finalize), manifest types + schemars, `gen-fixture`, first bench. TUI: ratatui shell with virtualized list of 100k fake rows and the `nucleo` filter. **Answer PRD Q2** (Grok paths and process), **Q3** (rewrite behavior), **Q4** (`.claude.json` location), **Q9** (cleanup signal) using scratch roots. | 1 GB fixture ≤ 4 s; archive extracts with GNU tar and bsdtar; 100k-row scroll ≤ 16 ms/frame; format reviewed |
| **M1 Claude core** (3 wk) | backup (plan, pack, spool, finalize, quick verify, progress, lock, rotation), list, verify, restore (plan matrix, merge/overwrite/mirror, scope filters, safety archive, journal, rollback, post-verify, mtime policy), `recover`, live detection, `--json`, exit codes, completions, man page | Round-trip, concurrency and fault-injection suites green on macOS and Linux |
| **M2 Grok parity** (1.5 wk) | `ccb-grok`: detection, `VACUUM INTO` snapshot, schema validation, 1.x zip writer/reader (manifest last), backup/restore/list/verify/clean/prune, archive sniffing, 1.x flag guard, `default_source`; reproduce and fix L19 | Ported 1.x e2e green; 1.1.2 golden zips restore; v1.1.2 binary restores 2.0 zips |
| **M3 Manage** (2 wk) | prune (projects, sessions), doctor, `--since`, remap / remap-dir / rewrite-cwd, `--with-config`, `--with-app-state` (backup + redaction), config file, index cache, schedule (launchd, systemd), export (md, json) | Migration e2e green; doctor flags retention risk on fixture |
| **M4 TUI** (3 wk) | Everything in [TUI.md](TUI.md): screens, viewer, archives browser with restore plan, jobs, palette, themes, keymaps, mouse, live refresh, undo | TUI.md §12 acceptance scenarios + snapshot/fuzz suites green; terminal matrix pass |
| **M5 Release** (1 wk) | cargo-dist, tap automation, formula extras, `ccb@1`, beta channel, docs rewrite (PRD §16), release notes | `brew install nikitaycs50/tap/ccb` gives 2.0.0 on all four targets; `brew upgrade` from 1.1.2 verified |
| **Later (2.1+)** | `search`, `extract`, `doctor --fix-retention`, app-state restore merge, `age` encryption, HTML export, dynamic completions, Grok pigz-style deflate, dedup repository mode, CoW clones, Windows | — |

---

## Appendix A: transcript record types observed

Observed on one machine across 67 top-level transcripts (counts are indicative only). Field meanings are **inferred** from names and are not used for correctness.

| `type` | Notable fields | Used by ccb |
|---|---|---|
| `user` | `message`, `uuid`, `parentUuid`, `cwd`, `gitBranch`, `version`, `timestamp`, `toolUseResult`, `isSidechain` | counts, first prompt, cwd, ts |
| `assistant` | `message.content[]` (text, thinking, tool_use), `requestId`, model fields | counts, tool uses, ts |
| `attachment` | `attachment`, envelope | ts |
| `system` | envelope | ts |
| `ai-title` | `aiTitle` | title |
| `custom-title` | `customTitle` | title (wins) |
| `last-prompt` | `lastPrompt`, `leafUuid` | (fallback title, P2) |
| `file-history-snapshot` / `file-history-delta` | `snapshot.trackedFileBackups`, `messageId` | — (bytes only) |
| `continued-in` / `derived-from` | session link | lineage |
| `agent-name`, `tools-used`, `mode`, `permission-mode`, `queue-operation`, `cost-state` | session UI state | — |
| `session-owner` | `accountUuid`, `organizationUuid` | — (never copied to manifest) |
| `api-request`, `api-request-blob`, `api-request-shape`, `api-request-route`, `data-flow-records`, `atis-latch` | internal bookkeeping | — |

Other formats seen: `history.jsonl` lines `{display, pastedContents, project, sessionId, timestamp}`; subagent `*.meta.json` `{agentType, description, model, toolUseId, spawnDepth, finished, isBuiltIn, …}`; `sessions/<pid>.json` `{pid, sessionId, cwd, startedAt, procStart, status, version, kind, entrypoint, …}`; file-history entries `<16-hex>@v<N>`.

## Appendix B: `~/.claude.json` keys relevant to ccb

| Key | Use | Sensitivity |
|---|---|---|
| `projects.<abs path>` | Path resolution fallback (§3.3); P2 app-state restore | Medium: `mcpServers` may hold secrets |
| `projects.*.allowedTools`, `hasTrustDialogAccepted`, `enabledMcpjsonServers`, `disabledMcpjsonServers`, `mcpServers` | Restorable per-project state (P2) | `mcpServers.*.env`/`headers` redacted |
| `projects.*.lastSessionId`, `last*` stats | Informational only | Low |
| `oauthAccount`, `userID`, `machineID` | Never restored | High: removed on backup |
| Everything else (caches, feature flags, tips, counters) | Ignored | — |

## Appendix C: glossary

- **Claude root:** the directory holding Claude Code's local state (`~/.claude` or `$CLAUDE_CONFIG_DIR`).
- **Encoded dir:** a project folder name under `projects/`, made by the lossy `encode(path)`.
- **Session:** one conversation, identified by `sessionId` and stored in `<sid>.jsonl`, plus its side and linked data.
- **Live session:** a session whose Claude Code process is running now.
- **Frame index:** per-file offsets into the zstd frame sequence, stored in the manifest, which allows seeking.
- **Safety archive:** the `pre-restore` archive holding exactly the live files a restore will change.
- **Journal:** the durable, append-only log of a mutating operation, used for rollback and crash recovery.
