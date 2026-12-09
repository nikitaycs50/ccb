# ccb 2.0 planning docs

This folder describes **ccb 2.0.0 — Claude Context Backup**: a full Rust rewrite, focused on Claude Code, that keeps the 1.x Cursor feature set for Grok (Cursor's new name). ccb supports **Claude Code**, **Grok** and **Cursor** (Grok's former name, still detected).

The 2.0 code is implemented on the `v2` branch (Cargo workspace at the repo root) and is unreleased. See [Implementation status](#implementation-status-200-dev) below for what is done, how it was verified, and where it deviates from these docs.

| Doc | What it covers |
|---|---|
| [PRD.md](PRD.md) | Product: goals, personas, scope, every command's requirements, 2.0.0 vs 2.1+ scope, milestones, open questions |
| [TRD.md](TRD.md) | Technical design: 1.x code analysis and lessons, Claude Code storage research, crate architecture, Grok adapter, archive format, backup/restore/prune algorithms, CLI spec, testing, performance |
| [TUI.md](TUI.md) | `ccb browse`: information architecture, screens, keymap, safety UX, themes, performance budget, acceptance scenarios |
| [DISTRIBUTION.md](DISTRIBUTION.md) | Homebrew on macOS and Linux, cargo-dist release pipeline, formula, `ccb@1`, versioning, repository transition |
| [MIGRATION.md](../MIGRATION.md) | Draft of the user-facing 1.x → 2.0 upgrade guide |

## Decision log

| # | Decision | Why | Where |
|---|---|---|---|
| D1 | Same app, repo, binary and formula (`ccb`), version **2.0.0** | Keeps users, the tap, and muscle memory | PRD §1 |
| D2 | The acronym now stands for **"Claude Context Backup"** (decided by the maintainer). Docs and `--help` still list every supported tool: Claude Code, Grok and Cursor | Claude Code is the primary source; the binary and formula stay `ccb` | PRD §1 |
| D3 | **Claude Code is the default source**; Grok lives under `ccb grok` (alias `cursor`) | Claude-first focus; retention cleanup makes Claude the higher-risk store | PRD §7.1 |
| D4 | Archive commands auto-detect the source; 1.x flags on Claude commands fail with an exact hint; `default_source` config | Backward compatibility without ambiguity | PRD S2–S4, TRD §15.1 |
| D5 | Claude archives are **frame-indexed `.tar.zst`**, manifest first | Single-pass hash and compress, instant `list`, seekable selective restore, standard tools can still open them | TRD §8 |
| D6 | Grok archives keep the **1.x zip format**, manifest written last, additive fields only | 1.x ↔ 2.0 compatible in both directions, with single-pass hashing | TRD §4.5.3 |
| D7 | Claude restore is **merge by default** (prefix-aware for JSONL); overwrite and mirror are opt-in | Sessions are independent append-only files | PRD R2, TRD §11.2 |
| D8 | Journaled, reversible mutations; safety archives cover only touched files | Fixes 1.x rollback and safety-scope gaps | TRD §11.5–11.6 |
| D9 | Five-crate workspace: core / claude / grok / tui / cli | Isolation, compile times, optional features | TRD §4.1 |
| D10 | TUI built on ratatui, Elm-style, no async runtime; nucleo, syntect, notify | Performance and predictability | TUI.md, TRD §14 |
| D11 | XDG-style paths on both macOS and Linux; backups in `~/ccb-backups/<source>/` | Predictable; fixes the cwd-relative 1.x default | TRD §16 |
| D12 | A hand-written GitHub Actions release workflow builds the 4 targets; our own template renders the formula (completions, man, service, caveats). cargo-dist was planned but not adopted for 2.0.0 (see Implementation status) | Needs formula features beyond the generated default | DISTRIBUTION §3–4 |
| D13 | 1.x is no longer maintained (no `release/1.x` branch, no 1.1.x releases). `ccb@1` stays as a frozen, deprecated pin to 1.1.2 until 2027-12-31 | Safe opt-out for users who can't switch yet, at no maintenance cost | DISTRIBUTION §4.1, §7 |
| D14 | Windows, encryption, full-text search and a dedup repository are **2.1+** | Keeps 2.0.0 focused; the design doesn't block them | PRD §13 |

## Open questions to settle before or in M0

| # | Question | Doc |
|---|---|---|
| Q2 | Grok's data dir, process name, app bundle, `state.vscdb` layout | PRD §15, TRD §4.5.1 |
| Q3 | Does Claude Code ever rewrite transcripts in place? | PRD §15, TRD §7 |
| Q4 | `.claude.json` location when `CLAUDE_CONFIG_DIR` is set | TRD §3.1 |
| Q9 | Is Claude Code's retention cleanup mtime-based or based on timestamps inside the file? | TRD §11.7 |
| L19 | Stale-WAL restore issue in 1.x: fixed in 2.0 (sidecars removed through the journal; restore refused while the app has an active WAL). Not backported: 1.x is unmaintained | TRD §2.3, §4.5.4 |

## Implementation status (2.0.0-dev)

On the `v2` branch, not yet released. Version source: `Cargo.toml` (`2.0.0`).

### What exists

| Area | Crate / file | Notes |
|---|---|---|
| Engine | `crates/ccb-core` | Frame-indexed `.tar.zst` writer/reader (own ustar/PAX encoder), snapshot of live files (cut at last newline), BLAKE3/SHA-256, journal with rollback/resume, locks, XDG paths, config |
| Claude Code | `crates/ccb-claude` | Discovery and classification of `~/.claude`, parallel index (titles, counts), live-session detection, backup (full, partial, `--since last`, rotation), verify, restore (merge / overwrite / mirror, remap, `rewrite-cwd`, history merge, safety archive, undo), prune, doctor, Markdown export |
| Grok / Cursor | `crates/ccb-grok` | 1.x-compatible zips (both directions), `VACUUM INTO` snapshots, restore with WAL/SHM fix (L19), clean (1.x OR semantics), prune (AND semantics) |
| TUI | `crates/ccb-tui` | Overview, Projects/Sessions/Details, transcript viewer (outline, search, thinking, expandable tool output, follow), Archives (contents with new/same/newer badges, restore plan with mode/conflict/remap toggles), Jobs (progress, cancel, log), Grok workspaces; palette, action menu, help, mouse, themes (dark, light, high-contrast, mono), ASCII fallback, responsive layouts, non-TTY TSV |
| CLI | `crates/ccb-cli` | Every command in PRD §7 (`backup`, `restore`, `list`, `verify`, `browse`, `prune`, `doctor`, `export`, `grok …`, `schedule`, `recover`, `version`, `about`, `completions`, `man`); 1.x flag guard; `default_source` routing; JSON output |
| Release | `xtask`, `.github/workflows/`, `packaging/homebrew/` | `cargo xtask dist-assets` (completions + per-command man pages), `brew-formula` (renders `ccb.rb.tmpl`, `--beta`), `gen-fixture`; CI (fmt, clippy, test on 4 runners, 1.x compat, e2e, packaging); release workflow (4 targets, legacy raw binaries, SHA256SUMS, tap push, smoke); `ccb@1.rb` |

### How it was verified (macOS arm64)

- `cargo test --workspace`: unit tests, archive round trip (readable by standard `tar --zstd`), Claude end-to-end (backup → verify → restore in all modes, remap, prune, corruption detection), Grok compatibility against the real 1.1.2 binary in both directions (set `CCB1_BIN`), and headless TUI tests (every screen at 39×11 to 200×50; keyboard flow: filter, viewer, backup job, delete with backup, undo, archive → restore plan, palette).
- The binary in a real pseudo-terminal: alternate screen and mouse capture are entered and restored, exit code 0.
- Read-only run against a real `~/.claude` (581 MB, 65 sessions): backup in 1.7 s (581 MB → 168 MB), verify in 0.7 s, merge-restore plan against live data = all identical, both running sessions detected as live.
- `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --check` are clean.
- Homebrew, locally: the release tarball (`make release-dry`) installed through the rendered `ccb-beta` formula from a local tap; `brew test`, `brew audit --strict` and `brew style` pass; completions (bash, zsh, fish) and man pages are linked. CI's `packaging` job repeats this on every push.
- **Not verified locally:** Linux builds and tests (no Docker daemon was available; CI covers Ubuntu x86_64/arm64), the release workflow and tap push (need a tag and the `HOMEBREW_TAP_TOKEN` secret), and `brew upgrade` from 1.1.2 (needs the published formula).

### Fixed while testing against real data

- Live detection compared `procStart` to `ps -o lstart` as strings, but Claude Code writes it in the C locale and not always in local time. It now parses both and accepts whole-hour offsets.
- Deleting the last project removed the top-level `projects/` folder. The journal no longer tidies the root or its top-level folders.

### Deviations from these docs

| Doc | Planned | Built | Why |
|---|---|---|---|
| DISTRIBUTION §3 | cargo-dist generates the workflow | Hand-written `release.yml` (same stages and artifacts, minus `ccb-installer.sh` / `dist-manifest.json`) | Fewer moving parts; no generated file to drift. Revisit if the installer script is wanted |
| TRD §4.1 | `Source` trait shared by Claude and Grok | Separate modules with parallel APIs | The two sources share little beyond archives; a trait added no value yet |
| TRD §15 | `export -o FILE` | `export -f/--file FILE` | `-o` is the global output-dir flag |
| TUI §3.3 | `syntect` highlighting, `pulldown-cmark` rendering | Built-in lightweight Markdown (headings, lists, quotes, inline code/bold, fenced blocks with diff colouring) | Keeps the binary at ~6 MB; syntect can be added behind a feature |
| TUI §3.6 | Mutating jobs queue | A second mutating job is refused with a message until the first finishes | Simpler; queue is a follow-up |

### Not yet implemented (follow-ups before or after 2.0.0)

- TUI: `notify` live refresh (use `r`), subagent transcript drill-in, lazy line-offset index for very large sessions (whole session is parsed on open), range selection (`v`, shift-click), scrollbar drag, palette arguments (`:backup --since last`), filter extras (`>100mb`, `<7d`, `branch:`), `:<n>` goto record, mtime-policy toggle and remap editor in the plan (toggle only), cached verify status, persisted settings, raw JSONL in `$EDITOR`, OSC 8 links, clipboard fallback to `pbcopy`/`wl-copy`.
- Benchmarks (criterion / hyperfine), JSON schema export, `cargo deny` run locally.
- Repository transition (DISTRIBUTION §7): done. The Go 1.x tree is removed (source stays at tag `v1.1.2`); 1.x docs are archived in `docs/v1/`; the user docs are rewritten for 2.0.
- Open questions Q2, Q3, Q4, Q9 still need checks on real installs (Grok paths, transcript rewrites, `.claude.json` with `CLAUDE_CONFIG_DIR`, retention signal).
