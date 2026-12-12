#!/usr/bin/env python3
"""Horizon for Macs, for a Horizon commit Horizon publishes no macOS game or mod SDK for.

Builds, from a clean checkout of that commit, what the Minetour launcher installs on a Mac:

  base/  the game as a local developer base, as `horizon-launcher developer-install` installs it
         in versions/<tag>/ (the tag is the digest of this folder, computed the same way)
  sdk/   the prebuilt game native mods compile against (HORIZON_LAUNCHER_DEVELOPER_SDK),
         from `tools/prebuilt_game.py build`

    python3 scripts/horizon-macos.py pin                  # the Horizon commit the mods pin
    python3 scripts/horizon-macos.py build CHECKOUT OUT   # OUT/horizon-macos-arm64.tar.zst and .sha256

Needs the Rust of the checkout's tools/ci/rust-version (rustup), git and zstd.
"""

import argparse
import base64
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import urllib.request
from pathlib import Path

NAME = "horizon-macos-arm64"
SOURCE = "https://gitlab.com/horizon-rust/horizon"
RELEASES = "https://dl.playhorizon.dev/dist/releases.json"
DOWNLOADS = "https://dl.playhorizon.dev"
REPO = Path(__file__).resolve().parent.parent


def pins():
    found = set()
    for path in REPO.glob("*/*/horizon-mod.toml"):
        pin = tomllib.loads(path.read_text()).get("native", {}).get("horizon")
        if pin:
            found.add(pin)
    return found


def run(command, cwd, env=None):
    print("+", " ".join(command), flush=True)
    subprocess.run(command, cwd=cwd, env=env, check=True)


def git(checkout, *args):
    return subprocess.run(["git", *args], cwd=checkout, check=True, stdout=subprocess.PIPE).stdout


def digest(root):
    """developer_install.rs `digest_tree`: names and contents, sorted, without following links."""
    hash = hashlib.sha256()

    def walk(folder):
        for entry in sorted(os.scandir(folder), key=lambda e: os.fsencode(e.name)):
            name = os.fsencode(entry.name)
            hash.update(len(name).to_bytes(8, "little") + name)
            if entry.is_dir(follow_symlinks=False):
                hash.update(b"directory")
                walk(entry.path)
                hash.update(b"end")
            elif entry.is_file(follow_symlinks=False):
                hash.update(b"file" + entry.stat().st_size.to_bytes(8, "little"))
                with open(entry.path, "rb") as file:
                    while chunk := file.read(1 << 20):
                        hash.update(chunk)
            else:
                sys.exit(f"{entry.path}: only files and folders can be installed")

    walk(root)
    return hash.hexdigest()


def get(url):
    # dl.playhorizon.dev refuses urllib's default User-Agent.
    request = urllib.request.Request(url, headers={"User-Agent": "minetour-horizon-macos"})
    return urllib.request.urlopen(request, timeout=60)


def download(url, path):
    with get(url) as response, open(path, "wb") as file:
        shutil.copyfileobj(response, file)


def official_exporters(checkout, commit):
    """The Java exporters of the commit's Nightly (the same classes on every system), unless the
    checkout has its own (`horizon-prepare compile-exporters`, which needs Minecraft's jars)."""
    folder = checkout / "exporters"
    if not (folder / "manifest.json").is_file():
        with get(RELEASES) as response:
            payload = json.loads(base64.b64decode(json.load(response)["payload"]))
        nightly = next((t for t in payload["tags"] if t["tag"].startswith("nightly-")
                        and t["tag"].endswith("-" + commit[:7])), None)
        if nightly is None:
            sys.exit(f"No Horizon Nightly for {commit[:7]}: compile the exporters into {folder} first")
        file = next(f for f in nightly["files"] if f["name"] == "horizon-linux-x86_64.tar.gz")
        with tempfile.TemporaryDirectory() as temp:
            archive = Path(temp) / file["name"]
            print(f"exporters from {nightly['tag']}/{file['name']}", flush=True)
            download(f"{DOWNLOADS}/{nightly['tag']}/{file['name']}", archive)
            if hashlib.sha256(archive.read_bytes()).hexdigest() != file["sha256"]:
                sys.exit(f"{file['name']}: checksum mismatch")
            with tarfile.open(archive) as tar:
                members = [m for m in tar.getmembers() if m.isfile() and "/exporters/" in m.name]
                for member in members:
                    member.name = member.name.split("/exporters/", 1)[1]
                tar.extractall(folder, members=members, filter="data")
    manifest = json.loads((folder / "manifest.json").read_text())
    listed = set(manifest["classes"]) | {"manifest.json"}
    present = {str(p.relative_to(folder)) for p in folder.rglob("*") if p.is_file()}
    if listed != present:
        sys.exit(f"{folder}: files differ from its manifest: {sorted(listed ^ present)[:5]}")
    for name, sum in manifest["classes"].items():
        if hashlib.sha256((folder / name).read_bytes()).hexdigest() != sum:
            sys.exit(f"{folder / name}: not the class its manifest lists")


NOTICE = """Horizon {short} for macOS (Apple silicon), built by the Minetour launcher's CI
(https://github.com/corentinlange/minetour, .github/workflows/horizon-macos.yml) because Horizon
publishes no macOS build of this commit.

Horizon is the work of Ludovic Marie, the Horizon Team and its contributors, released under the
GNU Lesser General Public License, version 3 or later (LICENSE, and LICENSES/GPL-3.0.txt); code
merged before the move from MIT stays available under the MIT licence (LICENSES/MIT.txt).
Dependencies keep their own licences: THIRD_PARTY_NOTICES.md.

Built unmodified from commit {commit}:
  {source}/-/tree/{commit}
The complete source of that commit is also in base/developer-source.tar.

  base/  the game, as `horizon-launcher developer-install` installs it ({tag})
  sdk/   the prebuilt game native mods compile against (`python3 tools/prebuilt_game.py build`)
"""


def build(checkout, out):
    checkout, out = checkout.resolve(), out.resolve()
    commit = git(checkout, "rev-parse", "HEAD").decode().strip()
    if git(checkout, "status", "--porcelain", "--untracked-files=no"):
        sys.exit(f"{checkout} has uncommitted changes")
    env = dict(os.environ, RUSTUP_TOOLCHAIN=(checkout / "tools/ci/rust-version").read_text().strip())
    release = checkout / "target/release"

    # The game and what developer-install wants beside it (its --help and docs/modding, "Install a
    # local unsigned developer base").
    cargo = ["cargo", "build", "--release", "--locked"]
    run(cargo + ["-p", "horizon-client", "-p", "horizon-prepare", "-p", "horizon-server", "-p", "horizon-client-lib"],
        checkout, env)
    run(cargo + ["-p", "horizon-game", "--bin", "horizon-client"], checkout, env)
    run(["cargo", "run", "--release", "--locked", "-p", "cargo-horizon-mod", "--", "wasm-std",
         str(release / "horizon-wasm-std.wasm")], checkout, env)
    official_exporters(checkout, commit)

    # What developer-install does next, in the launcher's data folder.
    stage = out / NAME
    shutil.rmtree(stage, ignore_errors=True)
    base = stage / "base"
    run(["cargo", "run", "--locked", "-p", "xtask", "--", "package", str(release / "horizon-client"), str(base)],
        checkout, env)
    (base / "developer.json").write_text(json.dumps({"revision": commit}, separators=(",", ":")))
    (base / "developer-source.tar").write_bytes(
        git(checkout, "-c", "core.autocrlf=false", "-c", "core.eol=lf", "archive", "--format=tar", "HEAD"))
    tag = "developer-" + digest(base)
    print(f"base: {tag}", flush=True)

    run([sys.executable, "tools/prebuilt_game.py", "build", str(stage / "sdk")], checkout, env)

    for name in ["LICENSE", "THIRD_PARTY_NOTICES.md"]:
        shutil.copy(checkout / name, stage / name)
    shutil.copytree(checkout / "LICENSES", stage / "LICENSES")
    (stage / "NOTICE").write_text(NOTICE.format(short=commit[:7], commit=commit, source=SOURCE, tag=tag))
    rustc = subprocess.run(["rustc", "-V"], env=env, check=True, stdout=subprocess.PIPE, text=True).stdout.strip()
    (stage / "horizon-macos.json").write_text(json.dumps(
        {"commit": commit, "tag": tag, "target": "aarch64-apple-darwin", "rustc": rustc}, indent=2) + "\n")

    asset = out / f"{NAME}.tar.zst"
    print(f"packing {asset}", flush=True)
    with open(asset, "wb") as file:
        zstd = subprocess.Popen(["zstd", "-q", "-19", "-T0", "-c"], stdin=subprocess.PIPE, stdout=file)
        with tarfile.open(fileobj=zstd.stdin, mode="w|", format=tarfile.PAX_FORMAT) as tar:
            tar.add(stage, arcname=NAME, filter=owned_by_nobody)
        zstd.stdin.close()
        if zstd.wait():
            sys.exit("zstd failed")
    sum = hashlib.sha256()
    with open(asset, "rb") as file:
        while chunk := file.read(1 << 20):
            sum.update(chunk)
    Path(f"{asset}.sha256").write_text(f"{sum.hexdigest()}  {asset.name}\n")
    shutil.rmtree(stage)
    print(f"{asset}: {asset.stat().st_size / 1e6:.0f} MB, {tag}")


def owned_by_nobody(info):
    info.uid = info.gid = 0
    info.uname = info.gname = ""
    return info


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("pin")
    build_parser = commands.add_parser("build")
    build_parser.add_argument("checkout", type=Path)
    build_parser.add_argument("out", type=Path)
    args = parser.parse_args()
    if args.command == "pin":
        found = pins()
        if len(found) != 1:
            sys.exit(f"The mods pin {len(found)} Horizon commits: {sorted(found)}")
        print(found.pop())
    else:
        build(args.checkout, args.out)


if __name__ == "__main__":
    main()
