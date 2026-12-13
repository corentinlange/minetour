#!/bin/sh
# Draws the animations mod's poses without the game: a GIF per scene, the
# dances' board and a web page, in the folder given.
#
#     scripts/animations-gifs.sh OUT
#
# Needs cargo and python3; ffmpeg, if there, adds an MP4 per scene.
set -eu
[ $# -eq 1 ] || { echo "usage: $0 OUT" >&2; exit 2; }
mkdir -p "$1"
out=$(cd "$1" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
(cd "$here/../both/animations" && ANIMATIONS_POSES="$out/poses.json" cargo test --quiet -- --ignored --exact preview::poses)
python3 "$here/animations-gifs.py" "$out/poses.json" "$out"
