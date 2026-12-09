# ccb 2.0 planning docs

This folder prepares **ccb 2.0.0**: a full Rust rewrite, focused on Claude Code, that keeps the 1.x Cursor feature set for Grok (Cursor's new name). No 2.0 code has been written yet. These docs are the plan to review before work starts.

| Doc | What it covers |
|---|---|
| [PRD.md](PRD.md) | Product: goals, personas, scope, every command's requirements, 2.0.0 vs 2.1+ scope, milestones, open questions |
| [TRD.md](TRD.md) | Technical design: 1.x code analysis and lessons, Claude Code storage research, crate architecture, Grok adapter, archive format, backup/restore/prune algorithms, CLI spec, testing, performance |
| [TUI.md](TUI.md) | `ccb browse`: information architecture, screens, keymap, safety UX, themes, performance budget, acceptance scenarios |
| [DISTRIBUTION.md](DISTRIBUTION.md) | Homebrew on macOS and Linux, cargo-dist release pipeline, formula, `ccb@1`, versioning, repository transition |
| [MIGRATION.md](MIGRATION.md) | Draft of the user-facing 1.x → 2.0 upgrade guide |

## Decision log

| # | Decision | Why | Where |
|---|---|---|---|
| D1 | Same app, repo, binary and formula (`ccb`), version **2.0.0** | Keeps users, the tap, and muscle memory | PRD §1 |
| D2 | The acronym now stands for **"Coding Context Backup"** (proposal) | Covers both sources; no third-party trademark in the product name | PRD Q1 |
| D3 | **Claude Code is the default source**; Grok lives under `ccb grok` (alias `cursor`) | Claude-first focus; retention cleanup makes Claude the higher-risk store | PRD §7.1 |
| D4 | Archive commands auto-detect the source; 1.x flags on Claude commands fail with an exact hint; `default_source` config | Backward compatibility without ambiguity | PRD S2–S4, TRD §15.1 |
| D5 | Claude archives are **frame-indexed `.tar.zst`**, manifest first | Single-pass hash and compress, instant `list`, seekable selective restore, standard tools can still open them | TRD §8 |
| D6 | Grok archives keep the **1.x zip format**, manifest written last, additive fields only | 1.x ↔ 2.0 compatible in both directions, with single-pass hashing | TRD §4.5.3 |
| D7 | Claude restore is **merge by default** (prefix-aware for JSONL); overwrite and mirror are opt-in | Sessions are independent append-only files | PRD R2, TRD §11.2 |
| D8 | Journaled, reversible mutations; safety archives cover only touched files | Fixes 1.x rollback and safety-scope gaps | TRD §11.5–11.6 |
| D9 | Five-crate workspace: core / claude / grok / tui / cli | Isolation, compile times, optional features | TRD §4.1 |
| D10 | TUI built on ratatui, Elm-style, no async runtime; nucleo, syntect, notify | Performance and predictability | TUI.md, TRD §14 |
| D11 | XDG-style paths on both macOS and Linux; backups in `~/ccb-backups/<source>/` | Predictable; fixes the cwd-relative 1.x default | TRD §16 |
| D12 | cargo-dist builds; our own template renders the formula (completions, man, service, caveats) | Needs formula features beyond the generated default | DISTRIBUTION §3–4 |
| D13 | `ccb@1` versioned formula for 12 months; `release/1.x` branch for fixes | Safe opt-out for users who can't switch yet | DISTRIBUTION §4.1, §7 |
| D14 | Windows, encryption, full-text search and a dedup repository are **2.1+** | Keeps 2.0.0 focused; the design doesn't block them | PRD §13 |

## Open questions to settle before or in M0

| # | Question | Doc |
|---|---|---|
| Q1 | Product name and meaning of "ccb" | PRD §15 |
| Q2 | Grok's data dir, process name, app bundle, `state.vscdb` layout | PRD §15, TRD §4.5.1 |
| Q3 | Does Claude Code ever rewrite transcripts in place? | PRD §15, TRD §7 |
| Q4 | `.claude.json` location when `CLAUDE_CONFIG_DIR` is set | TRD §3.1 |
| Q9 | Is Claude Code's retention cleanup mtime-based or based on timestamps inside the file? | TRD §11.7 |
| L19 | Confirm the 1.x stale-WAL restore issue; backport the fix to 1.x if real | TRD §2.3, §4.5.4 |
