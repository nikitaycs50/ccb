# Contributing

Thanks for your interest in **ccb — Claude Context Backup**.

## Requirements

- Rust stable (rustup installs it from `rust-toolchain.toml`), with `rustfmt` and `clippy`
- macOS or Linux
- Optional: `cargo-deny` (`cargo install cargo-deny`) for the dependency check, and Homebrew to test the formula

Tests use synthetic `~/.claude` folders and fake Grok/Cursor `User` folders in temporary directories. They never touch your real data.

## Build and test

```bash
make build        # debug build → target/debug/ccb
make test         # cargo test --workspace
make lint         # cargo fmt --check + clippy -D warnings
make test-e2e     # end-to-end: Claude backup/restore/prune, Grok compatibility, TUI
```

Before a pull request: `make lint && make test`.

**1.x compatibility tests.** Some tests check that ccb 1.x and 2.x read each other's Grok zips. They run only when `CCB1_BIN` points at a 1.x binary:

```bash
curl -LO https://github.com/nikitaycs50/ccb/releases/download/v1.1.2/ccb-darwin-arm64   # or ccb-linux-amd64, …
chmod +x ccb-darwin-arm64
CCB1_BIN=$PWD/ccb-darwin-arm64 make test-e2e
```

**Try it on fake data:**

```bash
make fixture OUT=/tmp/claude-fixture           # synthetic ~/.claude: projects, sessions, memory, …
cargo run -p ccb-cli -- --claude-dir /tmp/claude-fixture doctor
cargo run -p ccb-cli -- --claude-dir /tmp/claude-fixture browse
```

`cargo xtask gen-fixture --out DIR --projects 40 --sessions 25 --lines 400 --seed 7` makes a bigger one for performance work.

## Project layout

| Path | What |
|---|---|
| `crates/ccb-core` | Shared: archive format (tar + zstd frames), hashing, consistent snapshots, journal, lock, config, paths, events |
| `crates/ccb-claude` | Claude Code: scan, index, backup, restore, verify, prune, doctor, export, live-session detection |
| `crates/ccb-grok` | Grok / Cursor: detection, SQLite snapshots, 1.x-compatible zips, restore, clean, prune |
| `crates/ccb-tui` | `ccb browse` (ratatui + crossterm) |
| `crates/ccb-cli` | The `ccb` binary: arguments (clap), output, prompts |
| `xtask` | Dev tasks: completions and man pages, Homebrew formula rendering, fixtures |
| `packaging/homebrew` | Formula template and the frozen `ccb@1` formula |
| `docs/` | User docs; `docs/v2/` design docs; `docs/v1/` archived 1.x docs |

Design and rationale: [docs/v2/TRD.md](docs/v2/TRD.md). TUI behaviour: [docs/v2/TUI.md](docs/v2/TUI.md).

## Guidelines

- Library crates return `ccb_core::Error`, which maps to the documented exit codes, and never print. Output belongs to `ccb-cli` and `ccb-tui`, which listen to progress events.
- Anything that changes live data goes through `ccb_core::journal`, so it can roll back, and holds the mutate lock.
- Never write to files of running Claude Code sessions.
- The TUI is tested headlessly with ratatui's `TestBackend` (`crates/ccb-tui/src/tests.rs`). Add a test when you change a screen or a key.
- When behaviour or flags change, update `docs/HOW-TO.md` and the clap help text; man pages and completions are generated from it.
- Don't commit archives, `ccb-backups/`, `dist/` or `target/`.

## Releases

See [docs/VERSIONING.md](docs/VERSIONING.md).

## License

By contributing, you agree that your contributions are licensed under the [MIT License](LICENSE).
