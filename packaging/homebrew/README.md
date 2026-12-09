# packaging/homebrew

> **2.0 plan:** this manual flow is replaced by a CI-rendered formula (completions, man page, `brew services`, caveats) and a `ccb@1` formula for pinning 1.x. See [docs/v2/DISTRIBUTION.md](../../docs/v2/DISTRIBUTION.md).

Draft formula for the `nikitaycs50/homebrew-tap` repo (`brew install nikitaycs50/tap/ccb`).

Regenerate after `make release-dry` (or a CI release):

```bash
./scripts/print-brew-formula.sh > packaging/homebrew/ccb.rb
# then copy to homebrew-tap:
#   cp packaging/homebrew/ccb.rb ../homebrew-tap/Formula/ccb.rb
```

Do not install from this path with Homebrew directly — use the tap.
