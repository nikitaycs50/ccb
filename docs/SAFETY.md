# Safety model

ccb works on your only copy of your Claude Code (and Grok/Cursor) context. These are the rules it follows.

## 1. Reading never changes anything

`backup`, `list`, `verify`, `doctor`, `export` and `browse` (until you act in it) only read. Backups never modify, lock or touch files under `~/.claude`.

## 2. Consistent backups while Claude Code is running

- Each file is opened once and read through that handle, so a file replaced by rename during the read is still captured consistently.
- Transcripts (`.jsonl`) are captured up to their **last complete line**. A line being written at that moment is left out and counted as `tail_trimmed` in the manifest. Every archived transcript therefore ends with a newline, and `verify` checks this.
- Other files are checked for changes (size and modification time) after reading. If one changed, it is read again, up to three times. A file that never holds still is listed under `skipped` in the manifest and the command exits `5`.
- Grok/Cursor databases are captured with SQLite `VACUUM INTO`, which is consistent while the app is running.

## 3. Archives are verified

Every file is hashed (BLAKE3) while it is written. After the archive is finished, ccb reads it back and checks every hash unless you pass `--no-verify`. Archives are written to a temporary name and renamed when complete, so a crash never leaves a half-written archive with a real name. A `.sha256` sidecar lets you check the archive with standard tools.

`ccb verify` checks: every zstd frame, every file's hash against the manifest, that the manifest matches the tar contents, and (unless `--fast`) that every transcript line is valid JSON. For Grok zips: CRC, SHA-256 from the manifest, `PRAGMA integrity_check` and the expected tables.

## 4. Live sessions are never modified

ccb detects running Claude Code sessions from Claude Code's own registry (`~/.claude/sessions/<pid>.json`). It checks that the process is alive and is the same process, not a reused pid, by comparing start times.

- **Restore** skips files of running sessions and reports them (exit `5`). `--strict` makes this an error.
- **Prune** never selects running sessions or their projects.
- **The TUI** marks them `● live` and refuses to delete them.

## 5. Destructive changes ask first and back up first

| Operation | Before changing anything |
|---|---|
| `restore` | Shows the full plan. Writes `pre-restore-<time>.tar.zst` with every live file it will replace or delete, plus the list of files it will add |
| `prune` / `clean` | Shows the candidates. Writes `prune-<time>.tar.zst` with everything it will delete |
| `ccb grok restore` | Verifies every database in the zip first. Writes `pre-restore-<time>.zip` with only the databases it will replace |
| `ccb grok clean` | One `ccb-clean-<time>-<hash>.zip` per workspace removed (1.x behaviour) |

Skipping the backup (`--no-safety`, `--no-backup-first`, `D` in the TUI) needs an explicit confirmation.

**Confirmations.** Normal prompts accept `-y`. Destructive prompts (overwrite, mirror deletes, deleting without a backup) need you to type `yes`, or `--force` in scripts. Without a terminal, ccb never waits: it exits `2` and names the flag it needs.

## 6. Journaled changes with rollback

Every write to live data goes through a journal in `~/.local/state/ccb/journal/`:

1. New content is written to a temporary file next to the target and renamed into place.
2. Files that are replaced or deleted are first moved aside (hidden, next to the original) and recorded.
3. Only when every step has succeeded is the journal committed and the set-aside copies removed.

If a step fails, or you press Ctrl-C, ccb puts everything back automatically: replaced files return, added files and newly created folders are removed. If the process is killed or the machine loses power, the journal stays open; the next mutating ccb command refuses to run until you run `ccb recover` (roll back, the default) or `ccb recover <id> --resume`.

Only one mutating operation runs at a time (a lock in the state directory).

## 7. Merge never loses data

The default restore mode only adds:

- missing files are added;
- a transcript is **extended** only if the live copy is an exact prefix of the archived one;
- if the live copy is longer (newer) it is kept;
- if both changed, the live copy is kept and the conflict is reported (or `--on-conflict keep-both` writes the archived copy beside it).

`--mode overwrite` replaces differing files; `--mode mirror` also deletes files that aren't in the archive, within the restored scope only. Both are destructive and covered by the safety archive.

## 8. Undo

- A Claude restore is undone by restoring its safety archive: `ccb restore <pre-restore-…tar.zst>`. ccb recognizes it and puts back the replaced files and removes the files the restore added.
- A prune is undone by restoring its `prune-…` archive.
- In the TUI, `u` undoes the last delete or restore.
- Grok: `ccb grok restore <pre-restore-…zip>`.

## 9. Claude Code's own cleanup

Claude Code deletes transcripts older than `cleanupPeriodDays` (default 30). ccb can't stop that, but:

- `ccb doctor` and the TUI (`⏳ 4d`) show what will be deleted soon and whether it's backed up;
- restore gives old restored transcripts a fresh modification time by default (`--mtime auto`) so they aren't deleted again at Claude Code's next start;
- `brew services start ccb` or `ccb schedule install` keeps daily backups.

## 10. Grok / Cursor specifics

- Restore offers to quit the app first. If the app is running and has unsaved changes in its write-ahead log, restore refuses unless you pass `--force`.
- Stale `-wal`/`-shm` files next to a replaced database are removed (through the journal) so SQLite can't replay old changes onto the restored database.
- A failed restore rolls back completely, including workspace folders the restore created.

## 11. What ccb does not protect against

- Archives aren't encrypted. Store them like the data they contain (see [SECURITY.md](../SECURITY.md)).
- A backup on the same disk doesn't survive that disk failing. Point `-o` at another drive, or sync `~/ccb-backups` elsewhere.
- Changes Claude Code makes between your last backup and a loss.
