# Thin wrapper over cargo for 2.x (docs/v2/DISTRIBUTION.md §5). The 1.x Go
# targets live on the release/1.x branch.
BINARY := ccb
VERSION := $(shell awk -F'"' '/^\[workspace.package\]/{p=1} p && /^version *=/{print $$2; exit}' Cargo.toml)

.PHONY: all build release install test test-e2e lint fmt assets formula fixture clean release-dry version bump-patch bump-minor bump-major

all: build

build:
	cargo build -p ccb-cli

release:
	cargo build --release -p ccb-cli

install:
	cargo install --path crates/ccb-cli --locked

test:
	cargo test --workspace

# 1.x compatibility: CCB1_BIN=/path/to/ccb-1.1.2 make test-e2e
test-e2e:
	cargo test -p ccb-grok --test compat
	cargo test -p ccb-claude --test e2e
	cargo test -p ccb-tui

lint:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings

fmt:
	cargo fmt --all

# Completions + man pages into target/dist-assets
assets:
	cargo xtask dist-assets --out target/dist-assets

# Render the Homebrew formula: make formula SUMS=dist/SHA256SUMS
formula:
	cargo xtask brew-formula --version $(VERSION) --sums $(SUMS)

# Synthetic ~/.claude for manual testing: make fixture OUT=/tmp/claude-fixture
fixture:
	cargo xtask gen-fixture --out $(or $(OUT),target/fixture/claude)

clean:
	cargo clean
	rm -rf dist/

# Local dry run for the host target: release binary + assets + tarball + checksum
release-dry: release assets
	@set -e; T=$$(rustc -vV | awk '/^host/{print $$2}'); N=ccb-$$T; \
	rm -rf dist && mkdir -p dist/$$N; \
	cp target/release/$(BINARY) dist/$$N/; cp -R target/dist-assets/completions target/dist-assets/man dist/$$N/; \
	cp README.md LICENSE CHANGELOG.md dist/$$N/; tar -C dist -cJf dist/$$N.tar.xz $$N; \
	cd dist && shasum -a 256 $$N.tar.xz > SHA256SUMS && cat SHA256SUMS

version:
	@echo $(VERSION)

bump-patch:
	@./scripts/bump-version.sh patch

bump-minor:
	@./scripts/bump-version.sh minor

bump-major:
	@./scripts/bump-version.sh major
