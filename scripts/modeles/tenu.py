"""What the hand percussions share (see both/instruments/MODELES.md): each is
held in the hands, so the whole of it is made of parts that follow an arm,
each built where its hand is while played (`modelled_at`). Worn whenever
held: the arms low at rest, raised in front of the chest to play.
"""
import math

from snare_drum import apply, arm

# The shoulders' pivots, and the fist from the shoulder with the arm down.
SHOULDER = {"right": (3, 6, 6), "left": (13, 6, 6)}
FIST = {"right": (-1, -9, 0), "left": (1, -9, 0)}

# Held by a mob or in the off hand: the parts as built, a little smaller,
# about the hand. In the first person, seen from a little above the chest.
DISPLAY = {
    "thirdperson_righthand": {"rotation": [0, 0, 0], "translation": [0, 4, -10], "scale": [0.7, 0.7, 0.7]},
    "firstperson_righthand": {"rotation": [10, 180, 0], "translation": [-9, 9, 5], "scale": [1, 1, 1]},
}
DISPLAY_PLAYING = {
    "firstperson_righthand": {"rotation": [10, 180, 0], "translation": [-9, 10, 6], "scale": [1, 1, 1]},
}


def grip(side, angles):
    """Where the fist is, in the model's texels, with the arm at `angles`."""
    return [round(s + g, 3) for s, g in zip(SHOULDER[side], apply(arm(angles), FIST[side]))]


def arms(rest, play, beats):
    """The arms' poses: at `rest`, raised to `play` while played, and moved
    by `beats[side]` at each of their notes (`beat_right`, `beat_left`)."""
    return {
        side: {"rest": rest[side], "playing": [b - a for a, b in zip(rest[side], play[side])],
               **({f"beat_{side}": beats[side]} if side in beats else {})}
        for side in ("right", "left")
    }


def rod(m, a, b, size, mat, part, paint=None):
    """A square rod `size` thick from the point a to the point b."""
    u = [q - p for p, q in zip(a, b)]
    length = math.sqrt(sum(c * c for c in u))
    x = -math.degrees(math.asin(u[1] / length))
    y = math.degrees(math.atan2(u[0], u[2]))
    h = size / 2
    turn = {"origin": [round(v, 3) for v in a], "x": round(x, 2), "y": round(y, 2), "z": 0}
    ax, ay, az = a
    return m.box((ax - h, ay - h, az), (ax + h, ay + h, az + length), mat, rotation=turn, part=part, paint=paint)


def octagon(m, centre, size, depth, axis, mat, part, paint=None):
    """Something round, `size` across, `depth` thick along `axis`: three
    crossed boxes (as the bass drum's shell), each a little thinner than
    the last so that their faces don't fight."""
    i = "xyz".index(axis)
    a, b = [j for j in range(3) if j != i]
    h = size / 2
    for n, (ha, hb) in enumerate(((0.45 * h, h), (h, 0.45 * h), (0.8 * h, 0.8 * h))):
        d = depth / 2 - 0.02 * n
        frm, to = list(centre), list(centre)
        frm[i], to[i] = centre[i] - d, centre[i] + d
        frm[a], to[a] = centre[a] - ha, centre[a] + ha
        frm[b], to[b] = centre[b] - hb, centre[b] + hb
        m.box(frm, to, mat, part=part, paint=paint)
