#!/usr/bin/env bash
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
cd "$ROOT"

repo=${VOICE_CHAT_REPO:-JKearnsl/voice-chat}
upstream=${REGISTRY_UPSTREAM:-horizon-rust/horizon-mods}
fork=${REGISTRY_FORK:-JKearnsl/horizon-mods}
upstream_git=${REGISTRY_UPSTREAM_GIT:-https://github.com/$upstream.git}
fork_git=${REGISTRY_FORK_GIT:-https://github.com/$fork.git}
fork_owner=${fork%%/*}
batch=${REGISTRY_BATCH:-$(date -u +%F)}
branch="voice-chat-nightly-$batch"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
gh auth setup-git --hostname github.com
git clone --depth 1 "$upstream_git" "$work/registry"
entry="$work/registry/mods/voice_chat.toml"
if [[ ! -f "$entry" ]]; then
    printf 'Registry entry mods/voice_chat.toml must exist before running nightly updates\n' >&2
    exit 1
fi

gh api "repos/$repo/releases?per_page=100" > "$work/releases.json"
python3 scripts/ci/registry_update.py plan "$entry" "$work/releases.json" > "$work/plan.json"
count=$(python3 -c 'import json, sys; print(len(json.load(open(sys.argv[1]))))' "$work/plan.json")
if [[ "$count" == 0 ]]; then
    printf 'No unpublished Voice Chat Nightly releases found\n'
    exit 0
fi

gh pr list --repo "$upstream" --state open --limit 100 \
    --json headRefName,headRepositoryOwner,url > "$work/prs.json"
same=$(python3 - "$work/prs.json" "$fork_owner" "$branch" <<'PY'
import json
import sys
pulls = json.load(open(sys.argv[1]))
for pull in pulls:
    if pull["headRepositoryOwner"]["login"] == sys.argv[2] and pull["headRefName"] == sys.argv[3]:
        print(pull["url"])
PY
)
if [[ -n "$same" ]]; then
    printf 'Registry batch already exists: %s\n' "$same"
    exit 0
fi
other=$(python3 - "$work/prs.json" "$fork_owner" <<'PY'
import json
import sys
pulls = json.load(open(sys.argv[1]))
for pull in pulls:
    if pull["headRepositoryOwner"]["login"] == sys.argv[2] and pull["headRefName"].startswith("voice-chat-nightly-"):
        print(pull["url"])
        break
PY
)
if [[ -n "$other" ]]; then
    printf 'Merge or close the previous Nightly registry PR first: %s\n' "$other" >&2
    exit 1
fi
if git ls-remote --exit-code --heads "$fork_git" "$branch" >/dev/null 2>&1; then
    printf 'Branch %s already exists without an open PR; refusing to overwrite it\n' "$branch" >&2
    exit 1
fi

while IFS=$'\t' read -r tag version asset; do
    mkdir -p "$work/downloads/$version"
    gh release download "$tag" --repo "$repo" --pattern "$asset" --dir "$work/downloads/$version"
done < <(python3 -c 'import json, sys; [print("{}\t{}\t{}".format(r["tag"], r["version"], r["asset"])) for r in json.load(open(sys.argv[1]))]' "$work/plan.json")

python3 scripts/ci/registry_update.py insert "$entry" "$work/plan.json" "$work/downloads" "$work/body.md"
git -C "$work/registry" diff --check
if [[ $(git -C "$work/registry" status --short) != " M mods/voice_chat.toml" ]]; then
    printf 'Unexpected registry changes detected\n' >&2
    git -C "$work/registry" status --short >&2
    exit 1
fi

git -C "$work/registry" config user.name "${GIT_AUTHOR_NAME:-voice-chat-ci}"
git -C "$work/registry" config user.email "${GIT_AUTHOR_EMAIL:-voice-chat-ci@localhost}"
git -C "$work/registry" switch -c "$branch"
git -C "$work/registry" add mods/voice_chat.toml
git -C "$work/registry" commit -m "Add Voice Chat Nightly builds $batch"
git -C "$work/registry" remote add fork "$fork_git"
git -C "$work/registry" push -u fork "$branch"

gh pr create --repo "$upstream" --base main --head "$fork_owner:$branch" \
    --title "Voice Chat Nightly builds $batch" --body-file "$work/body.md"
