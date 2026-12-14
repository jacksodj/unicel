#!/usr/bin/env bash
# Prints the section of docs/CHANGELOG.md for one version (the lines under
# "## [X.Y.Z]" up to the next "## " heading, without the heading itself).
# Fails if the changelog has no section for that version, or it is empty.
# Read-only. Used by the release workflow (release notes) and by
# scripts/check-release.sh.
#
#   scripts/release-notes.sh 0.6.0
set -euo pipefail

version="${1:?usage: scripts/release-notes.sh X.Y.Z}"
root="$(cd "$(dirname "$0")/.." && pwd)"
changelog="${CHANGELOG:-$root/docs/CHANGELOG.md}"

notes="$(awk -v heading="## [$version]" '
  index($0, heading) == 1 { found = 1; next }
  found && /^## / { exit }
  found { print }
' "$changelog")"

# Drop leading and trailing blank lines.
notes="$(printf '%s\n' "$notes" | sed -e '/./,$!d' | awk '
  { lines[NR] = $0 } /./ { last = NR }
  END { for (i = 1; i <= last; i++) print lines[i] }
')"

if [ -z "$notes" ]; then
  echo "error: $changelog has no '## [$version]' section (or it is empty)" >&2
  exit 1
fi
printf '%s\n' "$notes"
