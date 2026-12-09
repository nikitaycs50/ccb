# packaging/homebrew

Formulas for the `nikitaycs50/homebrew-tap` repository (`brew install nikitaycs50/tap/ccb`). The release workflow publishes them; there's no need to copy them by hand.

| File | What |
|---|---|
| `ccb.rb.tmpl` | Template for `ccb` (stable) and `ccb-beta` (release candidates). Installs the binary, bash/zsh/fish completions and man pages; includes a `brew services` daily backup and the upgrade notice |
| `ccb@1.rb` | ccb 1.1.2, frozen and deprecated (unmaintained). Copied into the tap on the first stable 2.x release if it isn't there yet |

## Rendering

```bash
cargo xtask brew-formula --version 2.0.0 --sums dist/SHA256SUMS --out ccb.rb
cargo xtask brew-formula --version 2.0.0-rc.1 --sums dist/SHA256SUMS --beta --out ccb-beta.rb
```

`SHA256SUMS` must list all four tarballs (`ccb-<version>-{aarch64,x86_64}-apple-darwin.tar.xz`, `ccb-<version>-{aarch64,x86_64}-unknown-linux-musl.tar.xz`). The version in the file names is how Homebrew learns the version, so the formula has no `version` line. Rendering fails if one is missing or a placeholder is left.

## Testing a formula locally

`brew style` only works on formulas inside a tap, so use a throwaway one:

```bash
make release-dry
brew tap-new --no-git local/ccbtest
# render with a file:// URL for the host tarball, then copy it into
#   $(brew --repository)/Library/Taps/local/homebrew-ccbtest/Formula/
brew style local/ccbtest/ccb-beta && brew audit --strict local/ccbtest/ccb-beta
brew install local/ccbtest/ccb-beta && brew test ccb-beta
brew uninstall ccb-beta && brew untap local/ccbtest
```

CI's `packaging` job does the same on every push (see `.github/workflows/ci.yml`).
