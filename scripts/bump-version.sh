#!/usr/bin/env bash
# Bump the workspace version in Cargo.toml (the version source for 2.x) and
# mirror it into VERSION. Usage: bump-version.sh patch|minor|major
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CARGO="$ROOT/Cargo.toml"

kind="${1:-}"
if [[ "$kind" != "patch" && "$kind" != "minor" && "$kind" != "major" ]]; then
  echo "usage: bump-version.sh patch|minor|major" >&2
  exit 1
fi

current="$(awk -F'"' '/^\[workspace.package\]/{p=1} p && /^version *=/{print $2; exit}' "$CARGO")"
if [[ ! "$current" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]]; then
  echo "invalid workspace version: $current (expected major.minor.patch)" >&2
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
# Only the first `version = ` after [workspace.package].
awk -v new="$new" '
  /^\[workspace.package\]/ { p = 1 }
  p && !done && /^version *=/ { print "version = \"" new "\""; done = 1; next }
  { print }
' "$CARGO" > "$CARGO.tmp" && mv "$CARGO.tmp" "$CARGO"
printf '%s\n' "$new" > "$ROOT/VERSION"
(cd "$ROOT" && cargo update --workspace --quiet)

echo "bumped: ${current} -> ${new}"
echo "next: update CHANGELOG.md, then git add Cargo.toml Cargo.lock VERSION"
