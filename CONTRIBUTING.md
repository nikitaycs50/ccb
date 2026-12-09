# Contributing

> **Heads-up:** ccb 2.0 will be a Rust rewrite (Cargo workspace, `cargo nextest`, cargo-dist). See [docs/v2/TRD.md](docs/v2/TRD.md). Until the `v2` branch lands, the Go instructions below apply.

Thanks for your interest in **Cursor Context Backup (`ccb`)**.

## Requirements

- Go 1.22+
- macOS or Linux (tests use fake Cursor `User` directories — they never touch your live Cursor storage)

## Build and test

```bash
make build      # produces bin/ccb
make test       # unit + integration tests
make test-e2e   # CLI smoke tests (requires build)
```

Run the full suite before opening a pull request:

```bash
make test && make test-e2e
```

## Project layout

- `cmd/ccb/` — CLI entrypoint (Cobra)
- `internal/` — backup, restore, browse, workspaces, schema, archive, UI, etc.
- `docs/` — user and safety documentation
- `test/e2e/` — end-to-end CLI tests

TUI (`ccb browse`) uses [bubbletea](https://github.com/charmbracelet/bubbletea). Test via model unit tests and non-TTY e2e smoke — no interactive terminal in CI.

## Versioning and releases

See [docs/VERSIONING.md](docs/VERSIONING.md) for semver bumps (`make bump-patch|minor|major`).

## Pull requests

- Keep changes focused; match existing Go style and error-handling patterns
- Update docs when behavior or flags change
- Do not commit backup zips, logs, or local `ccb-backups/` output

## License

By contributing, you agree that your contributions are licensed under the [MIT License](LICENSE).
