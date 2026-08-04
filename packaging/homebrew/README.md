# packaging/homebrew

Draft formula for the `nikitaycs50/homebrew-tap` repo (`brew install nikitaycs50/tap/ccb`).

Regenerate after `make release-dry` (or a CI release):

```bash
./scripts/print-brew-formula.sh > packaging/homebrew/ccb.rb
# then copy to homebrew-tap:
#   cp packaging/homebrew/ccb.rb ../homebrew-tap/Formula/ccb.rb
```

Do not install from this path with Homebrew directly — use the tap.
