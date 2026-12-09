# Versioning and releases

## Semantic versioning

| Bump | Example | When |
|---|---|---|
| **patch** | 2.0.0 → 2.0.1 | Bug fixes, docs, packaging |
| **minor** | 2.0.1 → 2.1.0 | New commands or flags, new optional manifest fields, TUI features |
| **major** | 2.1.0 → 3.0.0 | Breaking CLI changes, archive `format_version` that older ccb can't read, dropped platforms |

Archives carry their own `format_version` (see [ARCHIVE-FORMAT.md](ARCHIVE-FORMAT.md)); it changes independently of the app version.

## Where the version lives

The single source is `version` under `[workspace.package]` in `Cargo.toml`. All crates inherit it; `ccb version`, the man pages and archive manifests read it at build time. `VERSION` at the repo root is a plain-text mirror for scripts.

```bash
make version        # print it
make bump-patch     # or bump-minor / bump-major: edits Cargo.toml, VERSION and Cargo.lock
```

## Release flow

1. Bump the version on `main`, add a `## [X.Y.Z]` section to `CHANGELOG.md`, and optionally write `docs/RELEASE-vX.Y.Z.md` (used as the GitHub release notes; otherwise the changelog is used).
2. Commit, then tag and push:
   ```bash
   git tag -a vX.Y.Z -m "ccb X.Y.Z"
   git push origin vX.Y.Z
   ```
3. `.github/workflows/release.yml` then:
   - checks that the tag matches `Cargo.toml`;
   - builds `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` (tests aren't re-run: tag a commit that passed CI on `main`, where all four platforms are tested);
   - packages `ccb-<version>-<target>.tar.xz` (binary, completions, man pages, README, LICENSE, CHANGELOG) plus the raw binaries under their 1.x names (`ccb-darwin-arm64`, …) and `SHA256SUMS`;
   - creates the GitHub Release;
   - renders `Formula/ccb.rb` from `packaging/homebrew/ccb.rb.tmpl`, lints it (`brew style`, `brew audit --strict`) and pushes it to `nikitaycs50/homebrew-tap`;
   - installs it with Homebrew on macOS (arm64 and Intel) and Linux (x86_64 and arm64) and runs `brew test`.

The tap push uses the `HOMEBREW_TAP_TOKEN` repository secret: a fine-grained GitHub token limited to `nikitaycs50/homebrew-tap` with **Contents: read and write**. Renew it before it expires.

## Release candidates

Tag `vX.Y.Z-rc.N` (or `-beta.N`) **without** changing `Cargo.toml`, as long as `Cargo.toml` says `X.Y.Z`. The workflow stamps the tag's version into the build, creates a GitHub **pre-release** and publishes `Formula/ccb-beta.rb` instead of `ccb.rb`, so stable users are unaffected:

```bash
git tag -a v2.1.0-rc.1 -m "ccb 2.1.0-rc.1" && git push origin v2.1.0-rc.1
brew install nikitaycs50/tap/ccb-beta      # conflicts with ccb: brew unlink ccb first
```

Release notes for an rc come from `docs/RELEASE-vX.Y.Z-rc.N.md`, then `docs/RELEASE-vX.Y.Z.md`, then the changelog.

## Local dry run

```bash
make release-dry                              # host tarball + SHA256SUMS in dist/
make formula SUMS=dist/SHA256SUMS             # render the formula (needs all four sums for a real release)
```

CI's `packaging` job installs a formula built from the local tarball through a throwaway tap on every push, so formula breakage shows up before a release. Pull requests test on macOS arm64 and Linux x86_64; pushes to `main` test on all four platforms.

## Homebrew formulas

| Formula | What |
|---|---|
| `ccb` | Current stable release |
| `ccb-beta` | Latest release candidate (when one exists) |
| `ccb@1` | ccb 1.1.2, frozen and unmaintained (deprecated; removed after 2027-12-31). For users who need 1.x behaviour |

## 1.x

ccb 1.x (Go) is no longer maintained. Its source is at tag `v1.1.2`, and its docs are archived in [docs/v1/](v1/README.md).
