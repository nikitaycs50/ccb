# Roadmap

Planned and proposed work for **Cursor Context Backup (`ccb`)**.

Shipped features are recorded in [CHANGELOG.md](../CHANGELOG.md). Locked v1 scope and decisions live in [PRD.md](PRD.md).

To suggest an idea: open a GitHub issue or add a **Later** item here via pull request.

---

## Now

Bugfixes and improvements based on initial tool publication. 

---

## Next

### Interactive workspace picker for `ccb clean`

**Problem:** `clean` today filters with `--older-than` (and optional `--missing-only`), lists every match, then deletes **all** candidates after one confirmation. There is no way to pick individual workspaces.

**Proposed UX:**

- List workspace storage folders (`workspaceStorage/<hash>/`) in a table:
  - **Project path** (from `workspace.json`, or `(missing)` / `(unknown)`)
  - **Size** — total bytes under the workspace dir
  - **Created** — directory creation time (or oldest file ctime/birthtime where the OS exposes it)
  - **Last used** — **max mtime of any file** under the workspace dir (not only `state.vscdb`)
- Let the user **select a subset** to delete (interactive checklist or numbered input, e.g. `1,3,5`)
- Keep existing safeguards: `--backup-first` on by default, `--dry-run` shows the table only, never touch `globalStorage`

**Implementation notes:**

- Today `paths.LastUsedTime()` uses `state.vscdb` mtime only; this feature needs something like `paths.MaxModTime(dir)` for accurate “last activity”
- May coexist with `--older-than` as a pre-filter, or a new mode e.g. `ccb clean --interactive` that skips age filter
- Align column output with colored help / tabwriter patterns used elsewhere

---

## Later

### Distribution

- Homebrew tap (`nikitaycs50/homebrew-tap`) + GitHub Releases with prebuilt binaries and SHA256SUMS
- `release.yml` CI on tag push (`make cross`, attach assets)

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
