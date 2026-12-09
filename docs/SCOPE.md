# What `ccb` backs up (scope)

> **Applies to ccb 1.x (Cursor).** ccb 2.0, a Rust rewrite focused on Claude Code that keeps Cursor (now Grok) support, is being planned in [docs/v2/](v2/README.md). This page will be rewritten for 2.0 at release.

**Cursor Context Backup** operates on **context storage** — the composer/agent state Cursor persists in local SQLite files. Context is more than chat: it includes conversations, agent state, checkpoints, and related artifacts stored inside the database.

`ccb` takes **whole-file snapshots** (`VACUUM INTO`) of those databases. It moves opaque bytes; it does not parse, search, or export individual messages.

See [ARCHIVE-FORMAT.md](ARCHIVE-FORMAT.md) for zip layout and [HOW-TO.md](HOW-TO.md) for usage.

## What “context” means

| Store | Path | Role |
|-------|------|------|
| **Global context store** | `globalStorage/state.vscdb` | Bulk of context — often multi-GB (`composerData`, `bubbleId`, `checkpointId`, `agentKv`, …) |
| **Workspace index** | `workspaceStorage/<hash>/state.vscdb` | Per-project thread index — context won't appear in the UI without it |
| **Project mapping** | `workspaceStorage/<hash>/workspace.json` | Maps storage hash → project folder |

A full default backup includes global + all workspace stores. Both global and workspace DBs are needed for a usable restore.

## Included

Everything Cursor wrote into the snapshotted SQLite files:

- Composer threads and message bubbles
- Agent state and checkpoints (`agentKv`, `checkpointId`, …)
- Request context and in-thread code diffs (`messageRequestContext`, `codeBlockDiff`, …)
- Any other tables/keys in those DBs (e.g. `composerHeaders`) — whole-file backup, no parsing

Data embedded as BLOBs inside `state.vscdb` (including attachments stored in the database) is included automatically.

## Not included

`ccb` does **not** back up:

- Project source code, git state, terminals, or open editors
- `.cursor/rules`, skills, MCP config, or general editor settings (these live outside the snapshotted files)
- Other files under `globalStorage/` besides `state.vscdb`
- Other files in workspace folders besides `state.vscdb` and `workspace.json`
- Attachments stored as **separate on-disk files** outside the database

## Attachments

- **In the database** (BLOBs/refs in SQLite): included in backup.
- **Separate files on disk** (cache dirs, upload folders): **not** copied by `ccb` today.

After restore, attachments work only if Cursor can resolve them from what is in the DB or from paths that still exist on disk.
