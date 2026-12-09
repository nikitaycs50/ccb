# Versioning

> **Archived 1.x documentation.** ccb 1.x (Go, Cursor only) is no longer maintained. Current docs: [README](../../README.md). Upgrading: [MIGRATION.md](../MIGRATION.md).

`ccb` uses [Semantic Versioning](https://semver.org/) (`MAJOR.MINOR.PATCH`).

## Source of truth

| File | Role |
|------|------|
| [`VERSION`](https://github.com/nikitaycs50/ccb/blob/v1.1.2/VERSION) | **Canonical version** — read by Makefile and CI |
| [`internal/version/version.go`](https://github.com/nikitaycs50/ccb/blob/v1.1.2/internal/version/version.go) | Fallback for `go run` / `go test`; kept in sync by bump script |
| Build (`make build`) | Injects `VERSION` into the binary via `-ldflags` |

Runtime version (what users see):

```bash
ccb version
# ccb 1.0.0
# Copyright (c) 2026 NikitaY (https://nikitay.com)
```

Backup archives record `tool_version` in `manifest.json` from the same value.

## When to bump

| Bump | Example | Use when |
|------|---------|----------|
| **patch** | 1.0.0 → 1.0.1 | Bug fixes, docs, internal refactors — no behavior change |
| **minor** | 1.0.0 → 1.1.0 | New flags/commands, safer defaults, notable improvements — backward compatible |
| **major** | 1.0.0 → 2.0.0 | Breaking CLI changes, archive format breaks, dropped OS support |

## How to bump

```bash
# Patch release (default for fixes)
make bump-patch

# Minor release (new features)
make bump-minor

# Major release (breaking changes)
make bump-major

# Show current version
make version
```

Or run the script directly:

```bash
chmod +x scripts/bump-version.sh   # once
./scripts/bump-version.sh patch
```

The script updates:

1. `VERSION`
2. `internal/version/version.go` (`var Version = "…"`)

Then rebuild and commit:

```bash
make build
git add VERSION internal/version/version.go
git commit -m "chore: bump version to $(cat VERSION)"
```

## Release checklist

1. `make test`
2. `make bump-patch` (or minor/major); commit `VERSION` + `internal/version/version.go`
3. Append a section to [`CHANGELOG.md`](../../CHANGELOG.md); optional `docs/RELEASE-vX.Y.Z.md`
4. Tag and push (CI publishes binaries):

   ```bash
   git tag "v$(cat VERSION)"
   git push origin main "v$(cat VERSION)"
   ```

   Local dry-run only: `make release-dry` (builds `dist/` + `SHA256SUMS`, no upload).

5. Wait for [`.github/workflows/release.yml`](https://github.com/nikitaycs50/ccb/blob/v1.1.2/.github/workflows/release.yml) to attach:
   - `ccb-darwin-arm64`, `ccb-darwin-amd64`
   - `ccb-linux-arm64`, `ccb-linux-amd64`
   - `SHA256SUMS`

6. Update the Homebrew tap formula:

   ```bash
   make release-dry   # if you need local SHA256SUMS
   ./scripts/print-brew-formula.sh > /path/to/homebrew-tap/Formula/ccb.rb
   # commit + push nikitaycs50/homebrew-tap
   ```

7. Smoke-test:

   ```bash
   brew update && brew upgrade ccb   # or: brew reinstall nikitaycs50/tap/ccb
   ccb version
   brew test nikitaycs50/tap/ccb
   ```

## Homebrew tap

Install path for users: `brew install nikitaycs50/tap/ccb`.

After each release, bump `version`, four `url`s, and four `sha256`s in [`nikitaycs50/homebrew-tap`](https://github.com/nikitaycs50/homebrew-tap) `Formula/ccb.rb`. Use `./scripts/print-brew-formula.sh` (needs `dist/SHA256SUMS`) to regenerate the file.

A checked-in draft lives at [`packaging/homebrew/ccb.rb`](https://github.com/nikitaycs50/ccb/blob/v1.1.2/packaging/homebrew/ccb.rb) for copy/paste into the tap.

## CI

- [`.github/workflows/ci.yml`](https://github.com/nikitaycs50/ccb/blob/v1.1.2/.github/workflows/ci.yml) — test + cross-compile matrix on push/PR
- [`.github/workflows/release.yml`](https://github.com/nikitaycs50/ccb/blob/v1.1.2/.github/workflows/release.yml) — on `v*` tags: test, `make cross`, checksums, GitHub Release assets
