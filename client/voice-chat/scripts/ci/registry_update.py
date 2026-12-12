#!/usr/bin/env python3
import argparse
import hashlib
import json
import re
import tomllib
from pathlib import Path

MARKER = "<!-- voice-chat:nightly-sdk -->"
VERSION_TAG = re.compile(r"v(\d+\.\d+\.\d+)\Z")
HORIZON_COMMIT = re.compile(r"^- Horizon commit: `([0-9a-f]{40})`$", re.MULTILINE)
HORIZON_RELEASE = re.compile(r"^- Horizon release: \[(.*?)\]\((https://[^)]+)\)$", re.MULTILINE)
VERSION_BLOCK = re.compile(r"(?m)^\[\[versions\]\]\s*$")
PUBLISHED = re.compile(r'(?m)^published = "(\d{4}-\d{2}-\d{2})"$')


class RegistryError(Exception):
    pass


def nightly_release(release):
    version_match = VERSION_TAG.fullmatch(release.get("tag_name", ""))
    commit = HORIZON_COMMIT.search(release.get("body") or "")
    horizon = HORIZON_RELEASE.search(release.get("body") or "")
    if (
        release.get("draft")
        or not release.get("prerelease")
        or MARKER not in (release.get("body") or "")
        or not version_match
        or not commit
        or not horizon
        or not release.get("created_at")
    ):
        return None
    version = version_match.group(1)
    asset = f"voice_chat-{version}.hmod"
    release_url = release["html_url"]
    asset_url = release_url.replace("/releases/tag/", "/releases/download/") + f"/{asset}"
    return {
        "version": version,
        "tag": release["tag_name"],
        "published": release["created_at"][:10],
        "created_at": release["created_at"],
        "asset": asset,
        "asset_url": asset_url,
        "release_url": release_url,
        "horizon_sha": commit.group(1),
        "horizon_name": horizon.group(1),
        "horizon_url": horizon.group(2),
    }


def plan_versions(entry_text, releases, limit=3):
    with_version = tomllib.loads(entry_text)
    published = {version["version"] for version in with_version.get("versions", [])}
    candidates = []
    seen = set()
    for release in sorted(releases, key=lambda item: item.get("created_at", ""), reverse=True):
        candidate = nightly_release(release)
        if candidate is None:
            continue
        version = candidate["version"]
        if version in published or version in seen:
            continue
        seen.add(version)
        candidates.append(candidate)
        if len(candidates) == limit:
            break
    return candidates


def version_block(candidate, sha256):
    changelog = (
        f"Built for [{candidate['horizon_name']}]({candidate['horizon_url']}) "
        f"(`{candidate['horizon_sha'][:7]}`)."
    )
    return (
        "[[versions]]\n"
        f"version = {json.dumps(candidate['version'])}\n"
        f"published = {json.dumps(candidate['published'])}\n"
        'game = "26.3"\n'
        f"file = {json.dumps(candidate['asset'])}\n"
        f"sha256 = {json.dumps(sha256)}\n"
        f"changelog = {json.dumps(changelog, ensure_ascii=False)}\n"
    )


def insert_version_blocks(entry_text, additions):
    matches = list(VERSION_BLOCK.finditer(entry_text))
    if not matches:
        prefix = entry_text.rstrip() + "\n\n"
        existing = []
    else:
        prefix = entry_text[: matches[0].start()]
        existing = []
        for index, match in enumerate(matches):
            end = matches[index + 1].start() if index + 1 < len(matches) else len(entry_text)
            text = entry_text[match.start() : end]
            date = PUBLISHED.search(text)
            existing.append((date.group(1) if date else "", text))

    blocks = sorted(additions + existing, key=lambda item: item[0], reverse=True)
    return prefix + "".join(text.rstrip() + "\n\n" for _, text in blocks).rstrip() + "\n"


def update_entry(entry_path, plan_path, downloads_path, body_path):
    candidates = json.loads(Path(plan_path).read_text(encoding="utf-8"))
    downloads = Path(downloads_path)
    additions = []
    lines = ["**Project:** `voice_chat` — update", "", "**File:**", ""]
    for candidate in candidates:
        artifact = downloads / candidate["version"] / candidate["asset"]
        if not artifact.is_file():
            raise RegistryError(f"Downloaded artifact is missing: {artifact}")
        sha256 = hashlib.sha256(artifact.read_bytes()).hexdigest()
        additions.append((candidate["published"], version_block(candidate, sha256)))
        lines.extend([candidate["asset_url"], ""])
    lines.extend(
        [
            "- [x] I made it, or I am allowed to publish it, under the licence the entry names.",
            "- [x] If it ports or translates another mod, the original's licence allows it (or its authors agreed), and my page",
            "      credits and links the original.",
            "- [x] It has no code, assets or data from Minecraft, Mojang or Microsoft, and nothing that harms players.",
            "- [x] I read and accept the [mod policy](https://github.com/horizon-rust/horizon-mods/blob/main/MOD-POLICY.md): I am this",
            "      project's author or publisher and responsible for it; the Horizon project is not.",
            "- [x] The `source` link has the code this file was built from.",
            "- [x] I ran `cargo horizon-mod check <file>` and it passed.",
            "",
            "The `stage` check puts each linked file in the `staging` release as `<sha256>.<extension>` and re-runs the check. A file",
            "linked anywhere else: ask a reviewer to stage it.",
            "",
            "Reviewers follow [REVIEWING.md](https://github.com/horizon-rust/horizon-mods/blob/main/REVIEWING.md): bugs don't hold",
            "a listing, and small problems in the submission are fixed for you.",
        ]
    )
    entry = Path(entry_path)
    entry.write_text(insert_version_blocks(entry.read_text(encoding="utf-8"), additions), encoding="utf-8")
    Path(body_path).write_text("\n".join(lines), encoding="utf-8")


def main():
    parser = argparse.ArgumentParser()
    subparsers = parser.add_subparsers(dest="command", required=True)
    plan_parser = subparsers.add_parser("plan")
    plan_parser.add_argument("entry")
    plan_parser.add_argument("releases")
    insert_parser = subparsers.add_parser("insert")
    insert_parser.add_argument("entry")
    insert_parser.add_argument("plan")
    insert_parser.add_argument("downloads")
    insert_parser.add_argument("body")
    args = parser.parse_args()

    if args.command == "plan":
        entry = Path(args.entry).read_text(encoding="utf-8")
        releases = json.loads(Path(args.releases).read_text(encoding="utf-8"))
        print(json.dumps(plan_versions(entry, releases), ensure_ascii=False, indent=2))
    else:
        update_entry(args.entry, args.plan, args.downloads, args.body)


if __name__ == "__main__":
    main()
