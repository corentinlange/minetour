#!/bin/sh
# Zips resourcepacks/mamapack into OUT, byte-identical when nothing changed
# (fixed dates, sorted names), so its SHA-1 only moves when the pack does.
# Usage: scripts/pack.sh OUT.zip
set -eu
out=$(cd "$(dirname "$1")" 2>/dev/null && pwd || { mkdir -p "$(dirname "$1")" && cd "$(dirname "$1")" && pwd; })/$(basename "$1")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cp -R "$(dirname "$0")/../resourcepacks/mamapack/." "$tmp/"
find "$tmp" -exec touch -t 202601010000 {} +
rm -f "$out"
(cd "$tmp" && find . -type f ! -name .DS_Store | LC_ALL=C sort | zip -q -X -D "$out" -@)
echo "$out"
