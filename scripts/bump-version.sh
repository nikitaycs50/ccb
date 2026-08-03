#!/usr/bin/env bash
# Bump semver in VERSION and sync internal/version/version.go fallback.
# Usage: bump-version.sh patch|minor|major
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION_FILE="$ROOT/VERSION"
GO_VERSION_FILE="$ROOT/internal/version/version.go"

kind="${1:-}"
if [[ "$kind" != "patch" && "$kind" != "minor" && "$kind" != "major" ]]; then
  echo "usage: bump-version.sh patch|minor|major" >&2
  exit 1
fi

current="$(tr -d '[:space:]' < "$VERSION_FILE")"
if [[ ! "$current" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]]; then
  echo "invalid VERSION: $current (expected major.minor.patch)" >&2
  exit 1
fi

major="${BASH_REMATCH[1]}"
minor="${BASH_REMATCH[2]}"
patch="${BASH_REMATCH[3]}"

case "$kind" in
  patch) patch=$((patch + 1)) ;;
  minor) minor=$((minor + 1)); patch=0 ;;
  major) major=$((major + 1)); minor=0; patch=0 ;;
esac

new="${major}.${minor}.${patch}"
printf '%s\n' "$new" > "$VERSION_FILE"

# Keep go run / go test without ldflags in sync with VERSION.
sed -i '' "s/var Version = \".*\"/var Version = \"${new}\"/" "$GO_VERSION_FILE" 2>/dev/null || \
  sed -i "s/var Version = \".*\"/var Version = \"${new}\"/" "$GO_VERSION_FILE"

echo "bumped: ${current} -> ${new}"
echo "next: make build && git add VERSION internal/version/version.go"
