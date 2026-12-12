#!/bin/sh
# Fetches the Horizon mod SDK a mod is pinned to (its `[native] horizon` commit) into
# MOD/.horizon/sdk, as `cargo horizon-mod check` does, from Horizon's public file host.
# The archive is checked against the SHA-256 listed in the SDK's sdk.json.
# Usage: scripts/sdk.sh MOD_DIR
set -eu
mod=$1
commit=$(sed -n 's/^horizon *= *"\([0-9a-f]\{40\}\)".*/\1/p' "$mod/horizon-mod.toml")
[ -n "$commit" ] || { echo "$mod: no [native] horizon commit" >&2; exit 1; }
base=https://dl.playhorizon.dev/sdk-$commit
cache=${HORIZON_SDK_CACHE:-$HOME/.cache/horizon-sdk}/$commit
sdk=$mod/.horizon/sdk

if [ ! -f "$cache/api-source.tar.xz" ]; then
  mkdir -p "$cache"
  curl -fsSL -o "$cache/sdk.json" "$base/sdk.json"
  curl -fsSL -o "$cache/api-source.tar.xz.part" "$base/api-source.tar.xz"
  want=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["assets"]["api-source.tar.xz"]["sha256"])' "$cache/sdk.json")
  got=$(sha256sum "$cache/api-source.tar.xz.part" 2>/dev/null || shasum -a 256 "$cache/api-source.tar.xz.part")
  [ "${got%% *}" = "$want" ] || { echo "api-source.tar.xz: checksum mismatch" >&2; exit 1; }
  mv "$cache/api-source.tar.xz.part" "$cache/api-source.tar.xz"
fi

rm -rf "$sdk"
mkdir -p "$sdk/api"
cp "$cache/sdk.json" "$sdk/"
printf %s "$commit" > "$sdk/build"
tar -xJf "$cache/api-source.tar.xz" -C "$sdk/api"
python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["toolchain"]["rust"])' "$sdk/sdk.json"
