# Archive Format

> **Applies to ccb 1.x (Cursor).** ccb 2.0, a Rust rewrite focused on Claude Code that keeps Cursor (now Grok) support, is being planned in [docs/v2/](v2/README.md). This page will be rewritten for 2.0 at release.

`ccb` backups are single zip files containing whole SQLite snapshots of Cursor **context storage**. See [SCOPE.md](SCOPE.md) for what is included.

With this layout:

```
ccb-<hostname>-<YYYYMMDD-HHMMSS>.zip
├── manifest.json
├── global/
│   └── state.vscdb
└── workspaces/
    ├── <hash>/
    │   ├── state.vscdb
    │   └── workspace.json
    └── ...
```

Pre-restore and clean backups use the same internal format; clean batches may produce multiple zips named `ccb-clean-<timestamp>-<hash8>.zip`.

## manifest.json

```json
{
  "tool_version": "1.0.0",
  "created_at": "2026-08-03T14:22:00Z",
  "hostname": "my-macbook",
  "os": "darwin",
  "cursor_version": "2.4.28",
  "global": {
    "size_bytes": 7420000000,
    "sha256": "abc123..."
  },
  "workspaces": [
    {
      "hash": "a3f9c2e1...",
      "project_path": "/Users/me/project/foo",
      "size_bytes": 307200,
      "sha256": "def456..."
    }
  ]
}
```

| Field | Description |
|-------|-------------|
| `tool_version` | `ccb` version that created the archive |
| `created_at` | UTC ISO 8601 timestamp |
| `hostname` | Source machine hostname |
| `os` | `darwin` or `linux` |
| `cursor_version` | Detected Cursor version, or omitted if unknown |
| `global` | Present when global DB was backed up |
| `workspaces` | Array of workspace entries (may be empty) |

SHA-256 values are computed on the **snapshotted** database files (post `VACUUM INTO`), not the live WAL-split files.

## Versioning

- Manifest schema is versioned implicitly via `tool_version`
- Newer Cursor tables (e.g. `composerHeaders`) are included automatically because backup is whole-file
- Restore validates required tables (`ItemTable`, `cursorDiskKV`) and fails loudly on unexpected schema

## Integrity

After creation, `ccb backup` runs zip CRC verification and prints the zip file SHA-256.

`ccb verify` re-checks:
1. Zip CRC for every member
2. Each `state.vscdb` opens and passes `PRAGMA integrity_check`
3. Schema validation (tables + known key prefixes for global DB)
