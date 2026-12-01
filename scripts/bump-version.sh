#!/usr/bin/env bash
# Bump Server_AH version everywhere. Usage: ./scripts/bump-version.sh 0.2.0
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
NEW="${1:-}"
if [[ ! "$NEW" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "usage: $0 MAJOR.MINOR.PATCH   e.g. $0 0.2.0" >&2
  exit 1
fi

echo "$NEW" > "$ROOT/VERSION"
# Cargo workspace
sed -i -E "s/^version = \"[0-9]+\.[0-9]+\.[0-9]+\"/version = \"$NEW\"/" "$ROOT/backend/Cargo.toml"
# Console
sed -i -E "s/(\"version\": \")[0-9]+\.[0-9]+\.[0-9]+(\")/\1$NEW\2/" "$ROOT/console/package.json"
# README badge line
sed -i -E "s/\*\*Version:\*\* \`[0-9]+\.[0-9]+\.[0-9]+\`/**Version:** \`$NEW\`/" "$ROOT/README.md"

echo "Bumped to $NEW"
echo "Next:"
echo "  1. Edit CHANGELOG.md (move Unreleased → [$NEW])"
echo "  2. git add -A && git commit -m \"Release v$NEW\""
echo "  3. git tag -a v$NEW -m \"Server_AH v$NEW\""
echo "  4. git push && git push --tags"
