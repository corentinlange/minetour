"""Fails when two crates of different mods share a package name.

A player installs every mod of this repository, and the launcher builds them in one
workspace, where two packages with the same name are refused."""
import pathlib
import sys
import tomllib

seen = {}
for path in sorted(pathlib.Path(".").glob("*/*/**/Cargo.toml")):
    if any(part in (".horizon", "target") for part in path.parts):
        continue
    name = tomllib.loads(path.read_text()).get("package", {}).get("name")
    if name:
        seen.setdefault(name, []).append(str(path))

clashes = {name: paths for name, paths in seen.items() if len(paths) > 1}
for name, paths in clashes.items():
    print(f"{name}: {', '.join(paths)}")
sys.exit(1 if clashes else 0)
