#!/usr/bin/env python3
"""Writes the instruments' 3D models, their textures and their poses from
the modules in scripts/modeles/ (one an instrument): see
both/instruments/MODELES.md.

    python3 scripts/modeles-instruments.py [INSTRUMENT ...]

Without a name, all eighteen, the drums' accessories, the hat and
the ear defenders.
"""
import importlib
import sys
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent / "modeles"))
import commun  # noqa: E402

INSTRUMENTS = ["trumpet", "trombone", "euphonium", "sousaphone", "alto_sax", "snare_drum", "bass_drum",
               "tambourine", "maracas", "triangle", "claves", "guiro",
               "tenor_sax", "baritone_sax", "mellophone", "flute", "clarinet", "marimba"]


def main():
    names = sys.argv[1:] or INSTRUMENTS
    for name in names:
        if name not in INSTRUMENTS:
            sys.exit(f"unknown instrument {name!r}: one of {', '.join(INSTRUMENTS)}")
        commun.write(importlib.import_module(name))
    if not sys.argv[1:]:
        importlib.import_module("accessoires").write()
        importlib.import_module("chapeau").write()
        importlib.import_module("casque").write()
    write_rust_poses()


def write_rust_poses():
    """src/poses.rs: the poses as Rust strings, in Instrument::ALL's order.
    Horizon's build copies a mod's .rs files only, so include_str! of the
    JSON files would not compile there."""
    lines = [
        "// Written by scripts/modeles-instruments.py from src/poses/*.json: don't edit.",
        "",
        f"pub static FILES: [&str; {len(INSTRUMENTS)}] = [",
    ]
    for name in INSTRUMENTS:
        text = (commun.POSES / f"{name}.json").read_text().strip()
        lines.append(f'    r##"{text}"##,')
    lines.append("];")
    (commun.MOD / "src" / "poses.rs").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
