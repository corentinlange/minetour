"""The marimba's 3D model, texture and pose (see both/instruments/MODELES.md,
and snare_drum.py, whose sticks its mallets follow).

A carried marimba, 14 texels wide (77 cm): a keyboard of rosewood bars
lying flat in front of the belly, the naturals near the player and the
sharps behind them, a little higher, the low notes on the player's left
(+x); under them the metal resonators, and the whole on a carrier against
the belly hung from the shoulders. Its two yarn mallets are moving parts
that follow the arms: each is modelled in its hand with the arm ready to
play (UP), so that the head lands on its bar when the arm comes down.
"""
import random

import commun
from snare_drum import apply, between
from tubes import grip, reach, rounded, tube

NAME = "marimba"
READY = True

# The keyboard: the naturals' top and the middle of their row (z), the
# sharps' (higher, behind), and the bars' thickness.
NAT_TOP, NAT_Z = -2.0, 15.0
SHARP_TOP, SHARP_Z = -1.6, 18.1
BAR = 0.5
# The naturals from the player's left (low) to their right (high): x of
# each bar's left edge (seen from the player: +x), width, gap.
WIDTH, GAP = 1.35, 0.38
LEFT_EDGE = 14.9
# Each natural's length (z), low to high; the sharps after which natural.
NAT_LENGTHS = [3.7, 3.55, 3.4, 3.25, 3.1, 2.95, 2.8, 2.65]
SHARPS = (0, 1, 3, 4, 5)
SHARP_LENGTHS = [2.7, 2.6, 2.4, 2.3, 2.2]

# The arms (pitch, yaw, roll, degrees): not playing they hold the mallets
# low (REST); playing they are UP, the mallets over the bars, and a note
# brings an arm down by BEAT, its mallet's head on its bar.
REST = {"right": [-28, -6, 0], "left": [-28, 6, 0]}
BEAT = [16, 0, 0]
# Where each fist is, ready to play, and the bar each mallet lands on.
FIST = {"right": (3.0, 1.0, 13.5), "left": (13.0, 1.0, 13.5)}
LANDS = {"right": 5, "left": 2}
UP = {side: reach(side, FIST[side])[0] for side in ("right", "left")}
HEAD = 1.0


def natural_x(k):
    """The middle of the natural k (0 the lowest, on the player's left)."""
    return LEFT_EDGE - WIDTH / 2 - k * (WIDTH + GAP)


def sharp_x(k):
    """The middle of the sharp after the natural k."""
    return natural_x(k) - (WIDTH + GAP) / 2


def lands(side):
    """Where the mallet's head sits on its bar when it strikes."""
    return (natural_x(LANDS[side]), NAT_TOP + HEAD / 2, NAT_Z + 0.3)


# ---- Painting ----

def bar_face(t, rect, direction):
    """A rosewood bar: its top lit on the left, its grain in darker
    streaks, its sides in shadow."""
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            if direction == "up":
                edge = x in (0, w - 1) or y in (0, h - 1)
                level = 1 if edge and (x == w - 1 or y == h - 1) else 3 if x == 0 or y == 0 else 2
                if not edge and (x + 2 * y) % 5 == 0:
                    level = 1
            else:
                level = 1 if direction in ("east", "down") else 2
            t.put(x0 + x, y0 + y, "wood", level)


def yarn(t, rect, direction):
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            t.put(x0 + x, y0 + y, "cap_red", 3 if direction == "up" or (x == 0 and y == 0) else 2)


# ---- The model ----

def mallet(m, side):
    """A mallet in the hand, the arm UP: through the fist, its head where it
    lands on its bar once the arm has come down for a note."""
    struck = [a + b for a, b in zip(UP[side], BEAT)]
    g_struck = grip(side, struck)
    head = lands(side)
    u = [p - q for p, q in zip(head, g_struck)]
    length = sum(c * c for c in u) ** 0.5
    u = [c / length for c in u]
    # Back to the arm UP: undo the note's turn about the shoulder.
    u = apply(between(struck, UP[side]), u)
    g = grip(side, UP[side])
    tip = [a + b * length for a, b in zip(g, u)]
    neck = [a + b * (length - HEAD / 2) for a, b in zip(g, u)]
    back = [a - b * 1.4 for a, b in zip(g, u)]
    part = f"mallet_{side}"
    tube(m, back, neck, 0.35, "wood", extend=0, part=part)
    tube(m, neck, [a + b * HEAD / 2 for a, b in zip(tip, u)], HEAD, "cap_red", extend=0, part=part, paint=yarn)


def build(m):
    # The naturals, then the sharps behind them.
    for k, length in enumerate(NAT_LENGTHS):
        x = natural_x(k)
        m.box((x - WIDTH / 2, NAT_TOP - BAR, NAT_Z - length / 2), (x + WIDTH / 2, NAT_TOP, NAT_Z + length / 2),
              "wood", paint=bar_face)
    for k, length in zip(SHARPS, SHARP_LENGTHS):
        x = sharp_x(k)
        m.box((x - WIDTH / 2, SHARP_TOP - BAR, SHARP_Z - length / 2), (x + WIDTH / 2, SHARP_TOP, SHARP_Z + length / 2),
              "wood", paint=bar_face)
    # The rails under each row, and the frame's ends.
    x0, x1 = 0.9, 15.1
    for y, z in ((NAT_TOP - BAR, NAT_Z - 1.0), (NAT_TOP - BAR, NAT_Z + 1.0),
                 (SHARP_TOP - BAR, SHARP_Z - 0.7), (SHARP_TOP - BAR, SHARP_Z + 0.7)):
        m.bar("x", (y - 0.2, z), x0, x1, 0.4, "black")
    for x in (x0 - 0.3, x1 + 0.3):
        m.box((x - 0.3, NAT_TOP - 1.6, NAT_Z - 2.0), (x + 0.3, SHARP_TOP - BAR + 0.1, SHARP_Z + 1.4), "black")
    # The resonators under the rows: longer toward the low notes.
    for n, k in enumerate((0.5, 2.5, 4.5, 6.5)):
        x = natural_x(0) - k * (WIDTH + GAP)
        m.bar("y", (x, NAT_Z), NAT_TOP - BAR - 4.2 + n * 0.7, NAT_TOP - BAR - 0.4, 1.3, "silver")
    for n, k in enumerate((0, 3, 5)):
        m.bar("y", (sharp_x(k), SHARP_Z), SHARP_TOP - BAR - 3.0 + n * 0.6, SHARP_TOP - BAR - 0.4, 1.1, "silver")
    # The carrier against the belly under the keyboard, and the straps over
    # the shoulders: drawn only while it is worn, following the body.
    m.box((5.5, NAT_TOP - 1.5, 8.0), (10.5, NAT_TOP - 0.9, NAT_Z - 1.2), "silver", part="harness")
    m.box((6.2, NAT_TOP - 0.9, 8.0), (9.8, 4.0, 8.35), "silver", part="harness")
    for x in (4.8, 10.0):
        m.box((x, 4.0, 8.0), (x + 1.2, 8.0, 8.4), "black", part="harness")
        m.box((x, 0.5, 3.6), (x + 1.2, 8.0, 4.0), "black", part="harness")
    mallet(m, "right")
    mallet(m, "left")
    rounded(m)


def wear(t, heavy, seed):
    """The resonators' dents, then pale marks on the bars where the mallets
    land, more of them very worn."""
    c = commun.wear(t, heavy, seed)
    rand = random.Random(seed + "-bars")
    tops = [(x, y) for y in range(c.size) for x in range(c.size) if c.mat[y][x] == "wood" and c.lvl[y][x] == 2]
    for _ in range(len(tops) // (6 if heavy else 16)):
        x, y = rand.choice(tops)
        c.lvl[y][x] = 3 if rand.random() < 0.7 else 0
    return c


# Held by a mob or in the off hand: hung from the hand by its frame, smaller.
DISPLAY = {
    "thirdperson_righthand": {"rotation": [90, 0, 0], "translation": [0, 1, 4], "scale": [0.55, 0.55, 0.55]},
    "firstperson_righthand": {"rotation": [35, 180, 0], "translation": [-9, 3, 1], "scale": [1, 1, 1]},
}
# Played, in the first person: the keyboard raised into view and seen from
# above, the mallets over it.
DISPLAY_PLAYING = {
    "firstperson_righthand": {"rotation": [35, 180, 0], "translation": [-9, 4, 2], "scale": [1, 1, 1]},
}

# Worn whenever held. The arms hold the mallets over the bars; a note
# brings the arm down, its mallet's head on its bar: the right on the
# higher half, the left on the lower.
POSE = {
    "anchor": "body",
    "notes_from": [[round(v, 2) for v in lands("right")], [round(v, 2) for v in lands("left")]],
    "place": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
    "follow_head": False,
    "worn_when_held": True,
    "arms": {
        side: {"rest": REST[side], "playing": [b - a for a, b in zip(REST[side], UP[side])], f"beat_{side}": BEAT}
        for side in ("right", "left")
    },
    "parts": {
        "harness": {"follows": "body"},
        "mallet_right": {"follows": "right_arm", "modelled_at": UP["right"]},
        "mallet_left": {"follows": "left_arm", "modelled_at": UP["left"]},
    },
}
