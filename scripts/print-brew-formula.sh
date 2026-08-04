#!/usr/bin/env bash
# Emit Formula/ccb.rb from VERSION + dist/SHA256SUMS for pasting into nikitaycs50/homebrew-tap.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="$(cat "$ROOT/VERSION")"
SUMS="$ROOT/dist/SHA256SUMS"
OWNER="${HOMEBREW_TAP_OWNER:-nikitaycs50}"
REPO_URL="https://github.com/${OWNER}/ccb"
BASE="https://github.com/${OWNER}/ccb/releases/download/v${VERSION}"

if [[ ! -f "$SUMS" ]]; then
  echo "missing $SUMS — run: make release-dry" >&2
  exit 1
fi

sha() {
  local name="$1"
  awk -v f="$name" '$2 == f { print $1; found=1 } END { if (!found) exit 1 }' "$SUMS"
}

DARWIN_ARM64="$(sha ccb-darwin-arm64)"
DARWIN_AMD64="$(sha ccb-darwin-amd64)"
LINUX_ARM64="$(sha ccb-linux-arm64)"
LINUX_AMD64="$(sha ccb-linux-amd64)"

cat <<EOF
class Ccb < Formula
  desc "Backup and restore Cursor context storage"
  homepage "${REPO_URL}"
  version "${VERSION}"
  license "MIT"

  on_macos do
    on_arm do
      url "${BASE}/ccb-darwin-arm64"
      sha256 "${DARWIN_ARM64}"
    end
    on_intel do
      url "${BASE}/ccb-darwin-amd64"
      sha256 "${DARWIN_AMD64}"
    end
  end

  on_linux do
    on_arm do
      url "${BASE}/ccb-linux-arm64"
      sha256 "${LINUX_ARM64}"
    end
    on_intel do
      url "${BASE}/ccb-linux-amd64"
      sha256 "${LINUX_AMD64}"
    end
  end

  def install
    bin.install Dir["ccb-*"].first => "ccb"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/ccb version")
  end
end
EOF
