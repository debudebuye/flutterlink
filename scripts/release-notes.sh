#!/bin/sh
# Prints the CHANGELOG.md entry of one version as release notes.
# Usage: scripts/release-notes.sh 0.4.3
#
# Wrapped lines are joined, because GitHub shows every line break in release notes.
set -eu
version=${1:?give a version, such as 0.4.3}
cd "$(dirname "$0")/.."
notes=$(tr -d '\r' < CHANGELOG.md | awk -v version="$version" '
  /^## / { wanted = ($2 == version); next }
  !wanted { next }
  /^  [^ ]/ { sub(/^ +/, ""); line = line " " $0; next }
  { if (started) print line; line = $0; started = 1 }
  END { if (started) print line }
')
if [ -z "$notes" ]; then
  echo "CHANGELOG.md has no entry for $version" >&2
  exit 1
fi
printf '%s\n' "$notes" | sed '/./,$!d'
