#!/usr/bin/env bash
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
cd "$ROOT"

read_pin() {
    python3 -c 'import tomllib; print(tomllib.load(open("horizon-mod.toml", "rb"))["native"]["horizon"])'
}

read_version() {
    python3 -c 'import tomllib; print(tomllib.load(open("horizon-mod.toml", "rb"))["version"])'
}

request=${SDK_REQUEST:-nightly}
pin_file="$ROOT/.horizon/sdk-pin-$request"
metadata_file="$ROOT/.horizon/sdk-release-$request.json"
if [[ ! -f "$pin_file" || ! -f "$metadata_file" ]]; then
    resolution=$(python3 scripts/ci/resolve_sdk.py "$request" --metadata)
    pin=$(python3 -c 'import json, sys; print(json.load(sys.stdin)["sha"])' <<<"$resolution")
    mkdir -p "$ROOT/.horizon"
    printf '%s\n' "$pin" > "$pin_file"
    printf '%s\n' "$resolution" > "$metadata_file"
fi
pin=$(<"$pin_file")
metadata_value() {
    python3 -c 'import json, sys; print(json.load(open(sys.argv[1], encoding="utf-8"))[sys.argv[2]])' \
        "$metadata_file" "$1"
}

repo=${VOICE_CHAT_REPO:-JKearnsl/voice-chat}
github=${VOICE_CHAT_GIT:-https://github.com/JKearnsl/voice-chat.git}
branch=${NIGHTLY_BRANCH:-compat/nightly}
git config user.name "${GIT_AUTHOR_NAME:-voice-chat-ci}"
git config user.email "${GIT_AUTHOR_EMAIL:-voice-chat-ci@localhost}"
gh auth setup-git --hostname github.com

git fetch "$github" main
main_commit=$(git rev-parse FETCH_HEAD)
if git ls-remote --exit-code --heads "$github" "$branch" >/dev/null 2>&1; then
    git fetch "$github" "$branch"
    git switch -C "$branch" FETCH_HEAD
    git merge --no-edit "$main_commit"
else
    git switch -C "$branch" "$main_commit"
fi

nightly_release_exists() {
    local body
    body=$(gh release view "v$1" --repo "$repo" --json body --jq .body 2>/dev/null) || return 1
    [[ "$body" == *"<!-- voice-chat:nightly-sdk -->"* && "$body" == *"$2"* ]]
}

old=$(read_pin)
version=$(read_version)
if [[ "$old" == "$pin" ]] && nightly_release_exists "$version" "$pin"; then
    printf 'Voice Chat %s already targets and is released for %s\n' "$version" "$pin"
    exit 0
fi

updated=false
new=$old
if [[ "$old" != "$pin" ]]; then
    python3 scripts/ci/resolve_sdk.py "$pin" --base "$old" >/dev/null
    cargo horizon-mod update --horizon "$pin"
    new=$(read_pin)
    version=$(python3 scripts/bump_patch.py)
    updated=true
fi
while
    gh release view "v$version" --repo "$repo" >/dev/null 2>&1 \
        || git ls-remote --exit-code --tags "$github" "v$version" >/dev/null 2>&1
do
    version=$(python3 scripts/bump_patch.py)
    updated=true
done

scripts/ci/verify.sh
short=${new:0:7}
release_version=$(metadata_value version)
release_name=$(metadata_value release_name)
release_url=$(metadata_value release_url)
channel=$(metadata_value channel)
channel_title=${channel^}
title="fix: update Horizon $channel_title to $release_version ($short)"

if [[ "$updated" == true ]]; then
    git add Cargo.toml Cargo.lock horizon-mod.toml
    git commit -m "$title"
fi
git push -u "$github" "$branch"
head=$(git rev-parse HEAD)

body=$(mktemp)
notes=$(mktemp)
trap 'rm -f "$body" "$notes"' EXIT
cat > "$body" <<EOF
## Nightly compatibility

This rolling PR accumulates daily Horizon Nightly compatibility updates. Each verified update is preserved as an immutable Voice Chat release.

- Channel: **$channel_title**.
- Release: [$release_name]($release_url).
- Horizon commit: \`$new\`.
- Voice Chat version: \`$version\`.

## Verification

- Engine and Opus tests pass.
- Clippy passes with warnings denied.
- Package validation passes.
- The built \`.hmod\` is attached to the GitLab CI job.

No native Launcher build, live server test, or audio E2E test was performed. Complete those checks before merging.
EOF

if [[ "$updated" == true ]]; then
    pr=$(gh pr list --repo "$repo" --state open --head "$branch" --json url --jq '.[0].url // empty')
    if [[ -n "$pr" ]]; then
        gh pr edit "$pr" --title "$title" --body-file "$body"
    else
        gh pr create --repo "$repo" --draft --base main --head "$branch" \
            --title "$title" --body-file "$body"
    fi
fi

artifact="target/horizon-mod/voice_chat-$version.hmod"
cp target/horizon-mod/voice_chat.hmod "$artifact"
sha256=$(sha256sum "$artifact" | cut -d' ' -f1)
cat > "$notes" <<EOF
<!-- voice-chat:nightly-sdk -->

Automated Horizon Nightly compatibility build.

- Horizon release: [$release_name]($release_url)
- Horizon commit: \`$new\`
- Voice Chat version: \`$version\`
- Package SHA-256: \`$sha256\`

Verified with engine and Opus tests, Clippy, and package validation. No native Launcher build, live server test, or audio E2E test was performed.
EOF

gh release create "v$version" "$artifact" \
    --repo "$repo" --target "$head" --prerelease \
    --title "Voice Chat $version — Horizon $channel_title $release_version ($short)" \
    --notes-file "$notes"
