# Roadmap

Planned and proposed work for **`ccb` — Claude Context Backup** (Claude Code, Grok, Cursor; 1.x: Cursor Context Backup).

Shipped features are recorded in [CHANGELOG.md](../CHANGELOG.md). Locked v1 scope and decisions live in [PRD.md](PRD.md).

To suggest an idea: open a GitHub issue or add a **Later** item here via pull request.

---

## Now

**ccb 2.0.0 — Claude Context Backup**: a Rust rewrite focused on Claude Code, keeping Grok and Cursor at 1.x feature level. Implemented on the `v2` branch (M0–M4 scope, release tooling for M5); see [v2/README.md](v2/README.md#implementation-status-200-dev) for status and follow-ups.

- Settle the remaining open questions in [v2/README.md](v2/README.md#open-questions-to-settle-before-or-in-m0) (Grok paths, Claude Code storage behaviors)
- Move the Go 1.x tree to `release/1.x`, run CI on Linux, cut `v2.0.0-beta.1` (beta formula)
- Confirm the possible 1.x restore issue with stale SQLite `-wal`/`-shm` files ([v2/TRD.md](v2/TRD.md) L19); if real, ship a 1.1.x fix

---

## Next

ccb 2.0.0 milestones ([v2/PRD.md §14](v2/PRD.md#14-milestones)):

1. **M0 Spike:** Cargo workspace, Claude snapshot and archive format, TUI virtualization spike
2. **M1 Claude core:** backup, list, verify, restore (merge, journal, rollback)
3. **M2 Grok parity:** `ccb grok …` with 1.x archive compatibility
4. **M3 Manage:** prune, doctor, remap, schedule, export
5. **M4 TUI:** full `ccb browse` ([v2/TUI.md](v2/TUI.md))
6. **M5 Release:** cargo-dist + Homebrew (macOS and Linux), `ccb@1`, docs rewrite

---

## Later

### Distribution

- Submit to homebrew-core (after tap usage / popularity)
- macOS code signing / notarization if Gatekeeper blocks unsigned binaries
- npm / Bun wrapper (deferred; Go CLI stays primary)

### CLI ergonomics

- `ccb list` / `ccb verify`: default to the output dir when no path argument is given (or the latest archive for `verify`). Folded into 2.0.
- Post-restore “Reveal in Finder” (macOS), same as backup `--reveal`

### Backup / restore

- Config file or `CCB_OUTPUT_DIR` env var for personal default output directory. **Planned in 2.0** ([v2/TRD.md §16](v2/TRD.md)).
- Optional encryption at rest for archives (age/gpg), designed carefully with SECURITY.md. Planned for 2.1+.

---

## Non-goals

1.x: same as [README](../README.md#non-goals-v1): no Windows/npm, no cloud sync, no context parsing/search, no merge-restore, no incremental backups.

2.0 changes some of these for Claude Code: merge-restore, `--since` partial backups and light parsing (titles, transcript viewer, export) are in scope. See [v2/PRD.md §3](v2/PRD.md#3-goals-and-non-goals-200).

---

## How items move

1. **Later → Next** — agreed, scoped, ready to implement  
2. **Next → Now** — actively being built  
3. **Done** — remove from this file; add to CHANGELOG under the release version; update HOW-TO if user-facing
