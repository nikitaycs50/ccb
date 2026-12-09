# Archive formats

ccb writes two kinds of archive:

| Source | Format | Name |
|---|---|---|
| Claude Code | `.tar.zst` (this page, §1) | `ccb-claude-<host>-<YYYYMMDD-HHMMSS>[-partial].tar.zst` |
| Grok / Cursor | `.zip`, compatible with ccb 1.x (§2) | `ccb-<host>-<YYYYMMDD-HHMMSS>.zip` |

Both are readable without ccb, and both carry a `manifest.json` describing their contents. Full design: [TRD §8](v2/TRD.md#8-archive-format-v1).

## 1. Claude Code archives (`.tar.zst`)

### 1.1 Names

```
ccb-claude-<host>-<YYYYMMDD-HHMMSS>.tar.zst            full backup
ccb-claude-<host>-<YYYYMMDD-HHMMSS>-partial.tar.zst    scoped (-p, -s, --since, --only)
pre-restore-<YYYYMMDD-HHMMSS>.tar.zst                  safety archive written by restore
prune-<YYYYMMDD-HHMMSS>.tar.zst                        written by prune before deleting
<archive>.sha256                                       "<sha256>  <file name>" (shasum -a 256 -c)
```

`<host>` keeps only `[A-Za-z0-9-]`. The time in the name is local; times inside the manifest are UTC.

### 1.2 Container

A standard POSIX tar stream (PAX headers for long paths) compressed as a **sequence of independent zstd frames**. Any zstd tool reads it as one ordinary `.tar.zst`:

```bash
tar --zstd -tvf ccb-claude-mbp-20261209-101500.tar.zst
tar --zstd -xf  ccb-claude-mbp-20261209-101500.tar.zst -C /tmp/x
zstd -dc ccb-claude-….tar.zst | tar -x       # older tar
```

Frame layout, which ccb uses to read only what it needs:

- **Frame 0** holds exactly one tar entry, `manifest.json`. Listing an archive decompresses only this frame.
- **Payload frames** hold whole tar entries. Large files are split into consecutive frames of at most 8 MiB uncompressed; files under 256 KiB are batched into shared frames of up to 4 MiB.
- **The last frame** holds the tar end-of-archive marker.
- Every frame has the zstd content checksum enabled.

### 1.3 Members

```
manifest.json
claude/<path relative to the Claude directory>     e.g. claude/projects/-Users-alice-src-app/<session>.jsonl
app-state/claude.json                              only with --with-app-state (redacted unless --no-redact)
```

Tar headers use `uid = gid = 0`, empty user and group names, the source mode (`& 0o777`) and the source modification time in seconds. Nanosecond times are in the manifest. Entries are sorted by tier, then path, so the same input produces the same archive.

### 1.4 Frame index

Each file entry in the manifest has `frame: { off, clen, uoff }`:

- `off`: byte offset of the first frame holding the entry, counted from the end of frame 0;
- `clen`: compressed length of all frames spanning the entry;
- `uoff`: offset of the entry's tar header inside the first frame once decompressed (non-zero only for batched small files).

To read one file: find the end of frame 0, seek to `end + off`, read `clen` bytes, decompress, skip `uoff` bytes and parse one tar entry.

### 1.5 `manifest.json` (format_version 1)

```json
{
  "format": "ccb-archive",
  "format_version": 1,
  "kind": "full | partial | pre-restore | prune",
  "tool": { "name": "ccb", "version": "2.0.0" },
  "created_at": "2026-12-09T10:15:00Z",
  "host": { "hostname": "alice-mbp", "os": "macos", "arch": "aarch64", "home": "/Users/alice" },
  "source": {
    "type": "claude-code",
    "root": "/Users/alice/.claude", "root_source": "default | env | flag",
    "app_state_path": "/Users/alice/.claude.json",
    "claude_code_version": "2.3.1", "claude_code_version_source": "transcript | unknown",
    "cleanup_period_days": 30
  },
  "selection": {
    "tiers": ["context"], "projects": null, "sessions": null, "only": null, "since": null,
    "include": [], "exclude": [], "app_state_redacted": false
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
      "git_branch": "main", "cc_version": "2.3.1", "bytes": 2562714
    }]
  }],
  "files": [{
    "path": "claude/projects/-Users-alice-src-app/0f9c….jsonl",
    "kind": "transcript", "project": "-Users-alice-src-app", "session": "0f9c…",
    "size": 2562714, "blake3": "<64 hex>", "mtime": "2026-12-08T17:03:11.123456789Z", "mode": 420,
    "jsonl": { "lines": 1234, "tail_trimmed": 0 },
    "frame": { "off": 0, "clen": 301877, "uoff": 0 }
  }],
  "skipped": [{ "path": "claude/…", "reason": "unstable | symlink | permission", "detail": "…" }],
  "unknown_top_level": ["newthing/"],
  "restore": null
}
```

- `kind` values for files: `transcript`, `subagent-transcript`, `subagent-meta`, `tool-result`, `session-other`, `memory`, `project-other`, `file-history`, `todo`, `plan`, `history`, `paste-cache`, `session-env`, `config`, `app-state`.
- `jsonl.tail_trimmed`: bytes of an unfinished last line that were left out because Claude Code was writing it (see [SAFETY.md](SAFETY.md#2-consistent-backups-while-claude-code-is-running)).
- `restore` is set only on `pre-restore` archives: `{ "of_archive", "target_root", "created_paths", "journal_id" }`. `created_paths` lists the files the restore added, so undoing it can remove them.

**Compatibility.** Readers accept any `format_version` up to the one they support and ignore unknown fields. Adding fields is a minor change; changing the meaning of a field bumps `format_version`.

## 2. Grok / Cursor archives (`.zip`)

Unchanged from ccb 1.x, so 1.x and 2.0 can read each other's zips.

```
ccb-<host>-<YYYYMMDD-HHMMSS>.zip          backup
pre-restore-<YYYYMMDD-HHMMSS>.zip         safety archive (only the databases a restore replaces)
ccb-clean-<YYYYMMDD-HHMMSS>-<hash8>.zip   one per workspace removed by `ccb grok clean`
prune-<YYYYMMDD-HHMMSS>.zip               written by `ccb grok prune` before deleting
```

Members:

```
global/state.vscdb
workspaces/<hash>/state.vscdb
workspaces/<hash>/workspace.json
manifest.json                       written last, found by name
```

`manifest.json`:

```json
{
  "tool_version": "2.0.0",
  "created_at": "2026-12-09T10:15:00Z",
  "hostname": "alice-mbp",
  "os": "darwin",
  "cursor_version": "…",
  "global": { "size_bytes": 123456, "sha256": "…" },
  "workspaces": [{ "hash": "…", "project_path": "/Users/alice/src/app", "size_bytes": 4096, "sha256": "…" }],

  "format": "ccb-archive", "format_version": 1,
  "source": "grok", "app_name": "Grok", "app_version": "…", "kind": "full | pre-restore | clean | prune"
}
```

The first block is the 1.x schema. The last line's fields are added by 2.0; 1.x ignores them, and their absence marks a 1.x archive. Databases are consistent SQLite snapshots (`VACUUM INTO`), and each one's SHA-256 is checked by `ccb verify` and before every restore.
