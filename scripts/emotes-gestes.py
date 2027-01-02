#!/usr/bin/env python3
"""Writes the gestures of both/emotes
(assets/emotes/player_animations/gestes.json), with the poses and the springs
of animations-danses.py.

    python3 scripts/emotes-gestes.py

Each gesture is a function of the time gone, 0 to 1, giving a pose. One
played once starts and ends at rest; a loop runs until the player moves.
"""
import importlib.util
import json
import math
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = HERE.parent / "both/emotes/assets/emotes/player_animations/gestes.json"

spec = importlib.util.spec_from_file_location("danses", HERE / "animations-danses.py")
d = importlib.util.module_from_spec(spec)
spec.loader.exec_module(d)
Pose, arm, mix, put, reach, ease, RIGHT, LEFT = (
    d.Pose, d.arm, d.mix, d.put, d.reach, d.ease, d.RIGHT, d.LEFT)


def held(t, come=0.2, go=0.8):
    """0 to 1 by `come`, back to 0 from `go` on."""
    return ease(t / come) * ease((1 - t) / (1 - go))


def coucou(t):
    p = Pose()
    wave = math.sin(math.tau * 4 * t)
    arm(p, RIGHT, 165.0, 22.0 + 20.0 * wave, 25.0 + 18.0 * wave)
    p.waist = [0.0, 0.0, 4.0]
    p.head = [-4.0, 0.0, -8.0]
    return mix(Pose(), p, held(t))


def applaudir(t):
    p = Pose()
    u = (8 * t) % 1.0
    clapping = [d.through([c, v, w, v], u) for c, v, w in zip(d.CLAP, d.CLAP_VIA, d.CLAP_WIDE)]
    for side in (RIGHT, LEFT):
        p.arms[side] = list(clapping)
    p.waist = [3.0 + 1.5 * d.dip(8 * t), 0.0, 0.0]
    p.head = [3.0 * d.dip(8 * t), 0.0, 5.0 * math.sin(math.tau * t)]
    return p


def montrer(t):
    p = Pose()
    push = d.bump((t - 0.35) / 0.2)
    arm(p, RIGHT, 88.0, -4.0, 4.0 + 25.0 * push)
    p.waist = [4.0, 12.0, 0.0]
    p.head = [0.0, -8.0, 0.0]
    return mix(Pose(), p, held(t, 0.18, 0.78))


def epaules(t):
    p = Pose()
    for side in (RIGHT, LEFT):
        arm(p, side, 34.0, 38.0, 78.0, -35.0)
        p.shoulders[side] = 1.6
    p.waist = [-3.0, 0.0, 0.0]
    p.head = [2.0, 0.0, 14.0]
    return mix(Pose(), p, held(t, 0.25, 0.7))


def facepalm(t):
    p = Pose()
    shake = math.sin(math.tau * 3 * t) * d.bump((t - 0.35) / 0.45)
    p.waist = [9.0, 0.0, 0.0]
    p.head = [24.0, 9.0 * shake, 0.0]
    arm(p, RIGHT, 120.0, 0.0, 110.0)
    reach(p, RIGHT, [-0.5, -4.5, -6.6], twisting=True)
    return mix(Pose(), p, held(t, 0.22, 0.82))


def reverence(t):
    p = Pose()
    p.waist = [58.0, 0.0, 0.0]
    p.head = [14.0, 0.0, 0.0]
    p.hips = [0.0, -1.6, -2.6]
    put(p, RIGHT, 2.4, 0.0, -4.0)
    put(p, LEFT, -2.2, 0.0, 2.0)
    arm(p, RIGHT, 40.0, 55.0 - 40.0 * ease((t - 0.2) / 0.3), 60.0)
    arm(p, LEFT, -30.0, 30.0, 40.0)
    return mix(Pose(), p, held(t, 0.35, 0.68))


def victoire(t):
    p = Pose()
    up, air = d.hop(4 * t, 3.2, 1.8)
    p.hips = [0.0, up, 0.0]
    for side in (RIGHT, LEFT):
        put(p, side, 2.4 * side, max(0.0, up) + 1.2 * air)
        arm(p, side, 158.0, 28.0 + 6.0 * air, 30.0 - 24.0 * air)
    p.waist = [-6.0, 0.0, 0.0]
    p.head = [-12.0, 0.0, 0.0]
    return mix(Pose(), p, held(t, 0.15, 0.85))


def dab(t):
    p = Pose()
    p.waist = [8.0, 18.0, 6.0]
    p.head = [26.0, 24.0, 8.0]
    arm(p, LEFT, 125.0, 70.0, 0.0)
    arm(p, RIGHT, 118.0, -28.0, 95.0)
    p.hips = [-0.8, -1.4, 0.0]
    put(p, RIGHT, 2.8)
    put(p, LEFT, -2.8)
    return mix(Pose(), p, held(t, 0.16, 0.8))


def assis(t):
    p = Pose()
    breath = math.sin(math.tau * t)
    p.hips = [0.0, -9.6, -2.0]
    for side in (RIGHT, LEFT):
        put(p, side, 3.0 * side, 0.0, 7.5)
        arm(p, side, -28.0, 16.0, 8.0)
    p.waist = [-10.0 + breath, 0.0, 0.0]
    p.head = [8.0 - breath, 0.0, 2.0 * math.sin(math.tau * t)]
    return p


def pensif(t):
    p = Pose()
    tap = d.dip(4 * t, 3)
    p.waist = [5.0, 6.0, 0.0]
    p.head = [8.0 + 1.5 * tap, -6.0 + 5.0 * math.sin(math.tau * t), 7.0]
    arm(p, RIGHT, 95.0, 0.0, 125.0)
    reach(p, RIGHT, [-1.0, 0.6, -5.4], twisting=True)
    arm(p, LEFT, 48.0, 0.0, 88.0)
    reach(p, LEFT, [-3.0, 7.5, -4.6], twisting=True)
    return p


# Name, moves, seconds, whether it loops, and whether it leaves the legs alone.
GESTURES = [
    ("coucou", coucou, 2.6, False, True),
    ("applaudir", applaudir, 2.4, True, True),
    ("montrer", montrer, 2.0, False, True),
    ("epaules", epaules, 1.8, False, True),
    ("facepalm", facepalm, 2.8, False, True),
    ("reverence", reverence, 2.6, False, False),
    ("victoire", victoire, 2.4, False, False),
    ("dab", dab, 1.8, False, False),
    ("assis", assis, 4.0, True, False),
    ("pensif", pensif, 4.0, True, True),
    # For other mods (emotes::dab), not in the menu.
    ("dab_vif", dab, 1.4, False, True),
]
LEGS = ("body", "right_leg", "left_leg")


def gesture(moves, seconds, loop, upper):
    clip = d.clip(lambda b, _: moves(b / d.BEATS), 0, True, [d.usual_springs] if not loop else [])
    scale = seconds / clip["animation_length"]
    bones = {}
    for bone, channels in clip["bones"].items():
        if channels and not (upper and bone in LEGS):
            bones[bone] = {name: {f"{float(t) * scale:.4g}": key for t, key in keys.items()}
                           for name, keys in channels.items()}
    return {"loop": loop, "animation_length": seconds, "bones": bones}


def main():
    clips = {name: gesture(*rest) for name, *rest in GESTURES}
    lines = []
    for name, clip in clips.items():
        bones = ",\n".join(f'        "{bone}": {json.dumps(ch, separators=(",", ":"))}'
                           for bone, ch in clip["bones"].items())
        lines.append(f'    "{name}": {{\n      "loop": {json.dumps(clip["loop"])}, '
                     f'"animation_length": {clip["animation_length"]:g},\n'
                     f'      "bones": {{\n{bones}\n      }}\n    }}')
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text('{\n  "format_version": "1.8.0",\n  "animations": {\n' + ",\n".join(lines) + "\n  }\n}\n")
    print(f"{OUT}: {len(clips)} clips, {OUT.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
