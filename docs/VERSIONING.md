# Versioning

`ccb` uses [Semantic Versioning](https://semver.org/) (`MAJOR.MINOR.PATCH`).

## Source of truth

| File | Role |
|------|------|
| [`VERSION`](../VERSION) | **Canonical version** — read by Makefile and CI |
| [`internal/version/version.go`](../internal/version/version.go) | Fallback for `go run` / `go test`; kept in sync by bump script |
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
2. `make bump-patch` (or minor/major)
3. `make cross` — artifacts in `dist/`
4. Add `docs/RELEASE-vX.Y.Z.md` with changes
5. Tag: `git tag v$(cat VERSION)`
6. Append a brief entry to [`CHANGELOG.md`](../CHANGELOG.md)
7. Push tag and publish GitHub Release binaries

## CI

[`.github/workflows/ci.yml`](../.github/workflows/ci.yml) reads `VERSION` when cross-compiling — no hardcoded version in CI.
