# Roadmap

Planned and proposed work for **Cursor Context Backup (`ccb`)**.

Shipped features are recorded in [CHANGELOG.md](../CHANGELOG.md). Locked v1 scope and decisions live in [PRD.md](PRD.md).

To suggest an idea: open a GitHub issue or add a **Later** item here via pull request.

---

## Now

Bugfixes and improvements based on initial tool publication. 

---

## Next

_(Nothing queued — see [CHANGELOG](../CHANGELOG.md) v1.1.0 for the interactive workspace browser.)_

---

## Later

### Distribution

- Submit to homebrew-core (after tap usage / popularity)
- macOS code signing / notarization if Gatekeeper blocks unsigned binaries
- npm / Bun wrapper (deferred; Go CLI stays primary)

### CLI ergonomics

- `ccb list` / `ccb verify`: default to `./ccb-backups` when no path argument (or latest zip for `verify`)
- Post-restore “Reveal in Finder” (macOS), same as backup `--reveal`

### Backup / restore

- Config file or `CCB_OUTPUT_DIR` env var for personal default output directory
- Optional encryption at rest for archives (age/gpg) — design carefully with SECURITY.md

---

## Non-goals

Same as [README](../README.md#non-goals-v1): no Windows/npm, no cloud sync, no context parsing/search, no merge-restore, no incremental backups in v1.

---

## How items move

1. **Later → Next** — agreed, scoped, ready to implement  
2. **Next → Now** — actively being built  
3. **Done** — remove from this file; add to CHANGELOG under the release version; update HOW-TO if user-facing
