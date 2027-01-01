#!/usr/bin/env python3
"""A copy of what Horizon publishes for one commit, for the systems players use.

Horizon keeps the compiled slices of its SDK for its latest Nightlies only: a player who sets up
an older commit finds the game but nothing to compile the mods against. This copies, while they
are still there, the commit's Nightly and SDK slices for Windows x64, Linux x64 and Apple Macs,
each checked against the SHA-256 of Horizon's signed list, and that list itself, unchanged: the
Minetour launcher checks its signature and the files against it as it does for Horizon's own
(launcher/src/official.rs, `mirrored`).

    python3 scripts/horizon-mirror.py COMMIT OUT    # OUT/releases.json and the files
"""

import base64
import hashlib
import json
import sys
import urllib.request
from pathlib import Path

RELEASES = "https://dl.playhorizon.dev/dist/releases.json"
NIGHTLIES = ["horizon-windows-x64.zip", "horizon-linux-x86_64.tar.gz", "horizon-macos-arm64.zip"]
TARGETS = ["x86_64-pc-windows-gnu", "x86_64-unknown-linux-gnu", "aarch64-apple-darwin"]
SLICES = ["runtime", "api", "engine"]


def open_url(url):
    # dl.playhorizon.dev refuses urllib's default User-Agent.
    request = urllib.request.Request(url, headers={"User-Agent": "minetour-horizon-mirror"})
    return urllib.request.urlopen(request, timeout=60)


def main():
    commit, out = sys.argv[1], Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    signed = open_url(RELEASES).read()
    payload = json.loads(base64.b64decode(json.loads(signed)["payload"]))
    tags = {t["tag"]: {f["name"]: f["sha256"].lower() for f in t.get("files", [])} for t in payload["tags"]}

    nightly = next((t for t in tags if t.startswith("nightly-") and t.endswith("-" + commit[:7])), None)
    sdk = "sdk-" + commit
    wanted = [(nightly, name) for name in NIGHTLIES]
    wanted += [(sdk, f"{slice}-{target}.tar.xz") for slice in SLICES for target in TARGETS]
    missing = [name for tag, name in wanted if name not in tags.get(tag, {})]
    if nightly is None or missing:
        sys.exit(f"Horizon no longer publishes all of {commit[:7]}: {', '.join(missing) or 'its Nightly'}")

    for tag, name in wanted:
        url = payload["bases"][0].replace("{tag}", tag).replace("{file}", name)
        print("+", url, flush=True)
        hash = hashlib.sha256()
        with open_url(url) as got, open(out / name, "wb") as file:
            while chunk := got.read(1 << 20):
                hash.update(chunk)
                file.write(chunk)
        if hash.hexdigest() != tags[tag][name]:
            sys.exit(f"{name}: not the file Horizon signed")
    (out / "releases.json").write_bytes(signed)


if __name__ == "__main__":
    main()
