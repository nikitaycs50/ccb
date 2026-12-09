# Roadmap

Planned and proposed work for **`ccb` — Claude Context Backup** (Claude Code, Grok, Cursor; 1.x: Cursor Context Backup).

Shipped features are recorded in [CHANGELOG.md](../CHANGELOG.md). 2.0 scope and decisions live in [v2/PRD.md](v2/PRD.md) and [v2/README.md](v2/README.md).

To suggest an idea: open a GitHub issue or add a **Later** item here via pull request.

---

## Now

**ccb 2.0.0 — Claude Context Backup**: a Rust rewrite focused on Claude Code that keeps Grok and Cursor at 1.x feature level. Implemented (M0–M5); release in progress. Status and follow-ups: [v2/README.md](v2/README.md#implementation-status-200-dev).

- Run CI on Linux, tag `v2.0.0-rc.1` (publishes `ccb-beta`), then `v2.0.0`
- Verify the `brew upgrade` path from 1.1.2 on macOS and Linux
- Settle the remaining open questions in [v2/README.md](v2/README.md#open-questions-to-settle-before-or-in-m0) on real installs (Grok paths, Claude Code storage behaviours)

ccb 1.x (Go) is no longer maintained; `ccb@1` is a frozen pin.

---

## Next (2.x)

Follow-ups deferred from 2.0.0 (details in [v2/README.md](v2/README.md#implementation-status-200-dev)):

1. **TUI:** live refresh when files change, subagent transcripts, lazy loading for very large sessions, range selection, palette arguments, richer filters (`>100mb`, `<7d`, `branch:`), syntax highlighting with `syntect`
2. **Restore:** `--chain` (newest full backup plus later partials), remap editor in the TUI plan
3. **Release tooling:** benchmarks (criterion / hyperfine), JSON Schema for the manifest, cargo-dist if it covers our formula extras
4. **Grok/Cursor:** confirm Grok's real data paths once it ships

---

## Later

### Distribution

- Submit to homebrew-core (after tap usage / popularity)
- macOS code signing / notarization if Gatekeeper blocks unsigned binaries
- npm / Bun wrapper (deferred; the native binary stays primary)

### CLI ergonomics

- `ccb list` / `ccb verify`: default to the output dir when no path argument is given (or the latest archive for `verify`). Folded into 2.0.
- Post-restore “Reveal in Finder” (macOS), same as backup `--reveal`

### Backup / restore

- Config file or `CCB_OUTPUT_DIR` env var for personal default output directory. **Planned in 2.0** ([v2/TRD.md §16](v2/TRD.md)).
- Optional encryption at rest for archives (age/gpg), designed carefully with SECURITY.md. Planned for 2.1+.

---

## Non-goals

No Windows build, no cloud sync or hosted storage, and no talking to Claude, Grok or Cursor services: ccb works on local files only. Full list: [v2/PRD.md §3](v2/PRD.md#3-goals-and-non-goals-200).

---

## How items move

1. **Later → Next** — agreed, scoped, ready to implement  
2. **Next → Now** — actively being built  
3. **Done** — remove from this file; add to CHANGELOG under the release version; update HOW-TO if user-facing
