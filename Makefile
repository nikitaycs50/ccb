MODULE := github.com/nikitaycs50/ccb
BINARY := ccb
VERSION_FILE := VERSION
VERSION := $(shell cat $(VERSION_FILE))
LDFLAGS := -ldflags "-X github.com/nikitaycs50/ccb/internal/version.Version=$(VERSION)"

.PHONY: all build install test clean cross checksums release-dry version bump-patch bump-minor bump-major test-e2e

all: build

build:
	go build $(LDFLAGS) -o bin/$(BINARY) ./cmd/ccb

install:
	go install $(LDFLAGS) ./cmd/ccb

test:
	go test ./...

test-e2e: build
	go test ./test/e2e/... -v

clean:
	rm -rf bin/ dist/

cross:
	mkdir -p dist
	GOOS=darwin GOARCH=amd64 go build $(LDFLAGS) -o dist/$(BINARY)-darwin-amd64 ./cmd/ccb
	GOOS=darwin GOARCH=arm64 go build $(LDFLAGS) -o dist/$(BINARY)-darwin-arm64 ./cmd/ccb
	GOOS=linux GOARCH=amd64 go build $(LDFLAGS) -o dist/$(BINARY)-linux-amd64 ./cmd/ccb
	GOOS=linux GOARCH=arm64 go build $(LDFLAGS) -o dist/$(BINARY)-linux-arm64 ./cmd/ccb

# sha256 over release binaries in dist/ (Homebrew + GitHub Release)
checksums:
	@test -d dist || (echo "run make cross first" >&2; exit 1)
	cd dist && shasum -a 256 ccb-darwin-amd64 ccb-darwin-arm64 ccb-linux-amd64 ccb-linux-arm64 > SHA256SUMS
	@echo "Wrote dist/SHA256SUMS"
	@cat dist/SHA256SUMS

# Local dry-run: binaries + checksums only (no upload)
release-dry: clean cross checksums
	@echo "Release artifacts ready in dist/ for v$(VERSION)"

version:
	@echo $(VERSION)

bump-patch:
	@./scripts/bump-version.sh patch

bump-minor:
	@./scripts/bump-version.sh minor

bump-major:
	@./scripts/bump-version.sh major
