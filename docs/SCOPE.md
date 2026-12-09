# Scope: what ccb backs up

## Claude Code

Root: `--claude-dir`, otherwise `$CLAUDE_CONFIG_DIR`, otherwise `~/.claude`. Paths below are relative to it.

### Context (always, unless narrowed with `-p`, `-s`, `--since`, `--only`)

| Path | Kind (`--only`) | What it is |
|---|---|---|
| `projects/<encoded>/<session>.jsonl` | `transcripts` | Session transcripts |
| `projects/<encoded>/<session>/subagents/*.jsonl`, `*.meta.json` | `transcripts` | Subagent transcripts |
| `projects/<encoded>/<session>/tool-results/…` | `transcripts` | Large tool outputs stored beside the transcript |
| `projects/<encoded>/<session>/…` (other) | `transcripts` | Other per-session files |
| `projects/<encoded>/memory/…` | `memory` | Project memory |
| `projects/<encoded>/*` (other files) | — | Other per-project files (included with the project unless `--only` is used) |
| `file-history/<session>/…` | `file-history` (or `checkpoints`) | Checkpoints for rewind |
| `history.jsonl` | `history` | Prompt history |
| `todos/*.json` | `todos` | Todo lists |
| `plans/…` | `plans` | Plans |
| `paste-cache/…` | `paste-cache` | Pasted content |
| `session-env/<session>/…` | `session-env` | Per-session environment |

`<encoded>` is the project path with every character outside `[A-Za-z0-9]` replaced by `-` (for example `/Users/alice/src/app` → `-Users-alice-src-app`). Claude Code uses the same encoding.

### Config (opt-in: `--with-config` or `--only config`)

`settings.json`, `CLAUDE.md`, `keybindings.json`, `statusline.sh`, and the `agents/`, `commands/`, `skills/`, `output-styles/` and `hooks/` folders. From `plugins/`, only the `*.json` files (installed plugins and marketplaces), not the downloaded plugin code.

### App state (opt-in: `--with-app-state`)

`~/.claude.json` (outside `~/.claude`), stored as `app-state/claude.json`. **Redacted by default:** `oauthAccount`, `userID`, `machineID`, `primaryApiKey`, `customApiKeyResponses`, and the `env` and `headers` of every MCP server (global and per project) are removed. `--no-redact` keeps them and asks you to confirm.

### Never backed up

| What | Why |
|---|---|
| Any file named `.credentials.json`, `*.key`, `*.pem`, or whose name contains `credential` or `token` | Secrets. This can't be overridden, not even with `--include` |
| `sessions/` | Running-session registry (pids); meaningless on restore |
| `statsig/`, `telemetry/`, `cache/`, `debug/`, `shell-snapshots/`, `ide/`, `daemon/`, `downloads/`, `backups/`, `jobs/`, `state/`, `feedback/` | Caches, logs and runtime state |
| `stats-cache.json`, `.last-cleanup`, `.last-update-result.json`, `mcp-needs-auth-cache.json` | Caches |
| `plugins/cache/`, `plugins/marketplaces/`, `plugins/repos/` | Downloaded code; reinstall from the marketplace |
| `.DS_Store`, ccb's own temporary files | Noise |
| Symlinks | Recorded as skipped in the manifest, not followed |

**Unknown top-level entries** (something a newer Claude Code added) are not backed up, but `backup` and `doctor` list them, and the manifest records them under `unknown_top_level`. Add them with `--include GLOB`. `--exclude GLOB` removes anything matched (paths relative to the Claude directory).

### Live sessions

Transcripts of running sessions are backed up up to their last complete line. Nothing under `~/.claude` is modified by `backup`, `list`, `verify`, `doctor`, `export` or `browse` (unless you act in the TUI).

## Grok / Cursor

Unchanged from 1.x. In the `User` directory (see [HOW-TO](HOW-TO.md#grok-and-cursor)):

| Path | Backed up |
|---|---|
| `globalStorage/state.vscdb` | Yes (as a consistent SQLite snapshot) |
| `workspaceStorage/<hash>/state.vscdb` | Yes |
| `workspaceStorage/<hash>/workspace.json` | Yes (it maps the workspace to its project folder) |
| `-wal` / `-shm` files, other files in `workspaceStorage/<hash>/` | No |
| Settings, extensions, keybindings, snippets | No (use the app's settings sync) |

## Not in scope

- Claude Desktop, the Claude web app, or any server-side data.
- Your project source code (`file-history` holds Claude Code's checkpoints of edited files, not your repository).
- Encryption. Archives aren't encrypted; see [SECURITY.md](../SECURITY.md).
