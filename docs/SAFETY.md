# Safety Model

> **Applies to ccb 1.x (Cursor).** ccb 2.0, a Rust rewrite focused on Claude Code that keeps Cursor (now Grok) support, is being planned in [docs/v2/](v2/README.md). This page will be rewritten for 2.0 at release.

`ccb` operates on your only copy of Cursor **context storage**. This document explains safeguards.

## WAL and consistent copies

Cursor uses SQLite **WAL mode** (`state.vscdb-wal`, `state.vscdb-shm`). A naive file copy of `state.vscdb` alone can capture a **torn or stale** snapshot while Cursor is running.

`ccb` never raw-copies live DB files. Instead it uses SQLite **`VACUUM INTO`** on a read-only connection to produce a single consistent `.vscdb` file, then hashes and zips that snapshot.

**Recommendation**: close Cursor before backup/restore when possible. Backup proceeds with a warning if Cursor is running; restore offers to quit automatically.

## Never mutates source on read paths

| Command | Touches live Cursor storage? |
|---------|------------------------------|
| `backup` | Read-only (SQLite snapshot) |
| `list` | Read-only (zip manifest) |
| `verify` | Read-only (extract to temp) |
| `restore` | **Writes** (with safety net) |
| `clean` | **Deletes** workspace dirs (with backup-first default) |
| `browse` | Read-only until delete; then **Deletes** selected workspace dirs (same safeguards as `clean`) |

## Schema fail-loud

Before writing any backup, `ccb` validates:

- **Global:** `ItemTable` + `cursorDiskKV` with `key`/`value` columns; when non-empty, at least one known context key prefix
- **Workspace:** `ItemTable` only — `cursorDiskKV` is optional (many old/idle workspaces never created it)

If **global** validation fails: clear error, non-zero exit, nothing written.

If a **workspace** fails validation during a full backup: that workspace is **skipped with a warning**; backup continues with global + remaining workspaces.

Optional newer tables (`composerHeaders`) are not required but are included in whole-file backup automatically.

## Restore safety net

Every restore:

1. Prints full overwrite summary
2. **Offers** a safety backup of current live state (default Yes) → `pre-restore-<timestamp>.zip` (best-effort; skips missing files). Declining requires an explicit second confirmation. With `-y`, the default Yes is taken.
3. Validates extracted DBs before replacing live files
4. Confirms again before overwriting live files
5. Runs `PRAGMA integrity_check` after write
6. On any failure → attempts rollback from safety zip (when a safety backup was created)

Use `--dry-run` to preview without writing.

## Clean / browse safeguards

- **Never touches `globalStorage`**
- `--backup-first` is **on by default**
- `--no-backup-first` requires **explicit confirmation even with `-y`** (CLI `clean`; TUI `browse` shows a warning in the confirm dialog)
- `clean` lists every candidate with project path, last-used date, and size before delete
- `browse` shows stats and files for the focused workspace; delete requires TUI confirmation (unless `-y`)

## Threat model

| Concern | Mitigation |
|---------|------------|
| Corrupt backup | SQLite snapshot + integrity_check + zip CRC + manifest SHA-256 |
| Bad restore | Pre-restore safety zip + rollback |
| Accidental delete | Confirm prompts; clean backup-first default |
| Schema drift | Global fail-loud; incomplete workspaces skipped with a warning on full backup |
| Data exfiltration | No network, no telemetry |

## Privacy

Backup zips contain **full context data** as opaque SQLite BLOBs. Treat archives like sensitive credentials:

- Encrypt at rest if storing off-machine
- Do not commit to git or share casually
- `ccb` does not redact secrets from stored context

## Manual recovery

If automated rollback fails:

```bash
# Find safety backup
ls -lt ./ccb-backups/pre-restore-*.zip | head -1

# Restore it
ccb restore ./ccb-backups/pre-restore-<timestamp>.zip -y
```

Cursor's own `state.vscdb.backup` file (if present) may be stale — prefer `ccb` archives with verified manifests.
