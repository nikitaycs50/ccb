# Security

## Sensitive data

ccb reads and writes local coding-agent context: Claude Code transcripts, memory, checkpoints and prompt history, and Grok/Cursor SQLite storage. Archives contain that context in full: your prompts, the agent's answers, tool output, and copies of files the agent edited. **Treat archives like the source code and secrets they may contain:**

- Encrypt them at rest when you store them off the machine (an encrypted volume, `age`, `gpg`, or an encrypted backup service).
- Don't commit archives to git or share them casually.
- ccb does **not** redact secrets that appear inside transcripts or tool output.

What ccb keeps out of archives:

- Credential files (`.credentials.json`, `*.key`, `*.pem`, and names containing `credential` or `token`) are never backed up.
- `~/.claude.json` is included only with `--with-app-state`, and then with OAuth account details, API keys, user and machine ids, and MCP server `env`/`headers` removed (unless `--no-redact`).
- Claude Code config (`--with-config`: settings, CLAUDE.md, agents, commands, skills, hooks) is opt-in.

Claude archives and their `.sha256` files are created with mode `0600` (readable only by you).

The full include/exclude list is in [docs/SCOPE.md](docs/SCOPE.md).

## Network and telemetry

ccb makes **no network calls** and sends **no telemetry**. Everything is local.

## Reporting issues

If you find a security vulnerability or a data-loss bug:

1. Open a [GitHub issue](https://github.com/nikitaycs50/ccb/issues) with reproduction steps, or
2. Contact the maintainer via [nikitay.com](https://nikitay.com) for anything that shouldn't be public.

Please don't post archives, transcripts or context excerpts in public issues.

## Safe usage

- Run `ccb verify` before relying on an archive, and `ccb doctor` to check that backups are recent.
- Keep `pre-restore-*` and `prune-*` safety archives until you've confirmed the result.
- Keep a copy of your backups on another disk.

The full safety model is in [docs/SAFETY.md](docs/SAFETY.md).

## Supported versions

The latest 2.x release. ccb 1.x is no longer maintained.
