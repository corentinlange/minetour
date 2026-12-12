#!/bin/sh
# Builds Minetour.app (Apple silicon and Intel in one program), signed ad hoc, and zips it
# into dist/minetour-launcher-macos.zip. MINETOUR_TARGETS builds other targets (one is enough
# for a quick try).
set -eu
cd "$(dirname "$0")/.."
# The release tag CI builds from (src/update.rs), else Cargo.toml's version.
version=${MINETOUR_LAUNCHER_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)}
version=${version#v}
targets=${MINETOUR_TARGETS:-aarch64-apple-darwin x86_64-apple-darwin}

programs=
for target in $targets; do
  if command -v rustup >/dev/null; then rustup target add "$target" >/dev/null; fi
  cargo build --release --locked --target "$target"
  programs="$programs target/$target/release/minetour-launcher"
done

app=target/Minetour.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
# shellcheck disable=SC2086 # one word per program
lipo -create -output "$app/Contents/MacOS/minetour-launcher" $programs
sed "s/@VERSION@/$version/g" macos/Info.plist > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist" >/dev/null
codesign --force --sign - "$app"

mkdir -p dist
rm -f dist/minetour-launcher-macos.zip
ditto -c -k --norsrc --noextattr --keepParent "$app" dist/minetour-launcher-macos.zip
echo "dist/minetour-launcher-macos.zip ($version)"
