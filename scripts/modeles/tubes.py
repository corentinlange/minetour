"""What the tenor and baritone saxes, the mellophone, the flute, the
clarinet and the marimba share (see both/instruments/MODELES.md): tubes
from point to point, a sax drawn upright then laid on the player, and the
arms' angles that put a hand on a point of the instrument.
"""
import math

from alto_sax import angles, apply, mul, rx, ry, rz
from snare_drum import arm
from sousaphone import path, tube

__all__ = ["tube", "path", "Upright", "reach", "grip", "rounded", "rim"]

# The shoulders' pivots in a body instrument's texels, and the fist from the
# shoulder with the arm hanging. A head instrument's are 2 lower and 2
# nearer (its anchor, the mouth, is 2 above and 2 ahead of the chest's).
SHOULDER = {"right": (3, 6, 6), "left": (13, 6, 6)}
FIST = {"right": (-1, -9, 0), "left": (1, -9, 0)}
HEAD_SHIFT = (0, -2, -2)


def shoulder(side, anchor="body"):
    d = HEAD_SHIFT if anchor == "head" else (0, 0, 0)
    return [a + b for a, b in zip(SHOULDER[side], d)]


def grip(side, angles_, anchor="body"):
    """Where the fist is, in the model's texels, with the arm at `angles_`
    (degrees: pitch, yaw, roll)."""
    return [round(s + g, 3) for s, g in zip(shoulder(side, anchor), apply(arm(angles_), FIST[side]))]


def reach(side, target, anchor="body", roll=0.0):
    """The arm's pitch and yaw (degrees, whole) that bring its fist nearest
    to `target`, and how far it stays from it."""
    def miss(p, y):
        return math.dist(grip(side, (p, y, roll), anchor), target)
    best = min(((p, y) for p in range(-180, 61, 4) for y in range(-90, 91, 4)), key=lambda a: miss(*a))
    for step in (2, 1, 0.5):
        p0, y0 = best
        best = min(((p0 + i * step, y0 + j * step) for i in (-2, -1, 0, 1, 2) for j in (-2, -1, 0, 1, 2)),
                   key=lambda a: miss(*a))
    return [round(best[0]), round(best[1]), roll], round(miss(*best), 2)


def rounded(m):
    """Short numbers in the files."""
    for b in m.boxes:
        b.frm = [round(v, 3) for v in b.frm]
        b.to = [round(v, 3) for v in b.to]


class Upright:
    """A sax drawn upright (its body down -y from its top at the origin,
    the bell toward +z, the neck toward -z), then turned by `tilt` (degrees:
    x, its top ahead; z, its bottom to the player's right; y, the bell toward
    the right) and moved so that the upright point `tip` (the mouthpiece's)
    lands on `mouth`, as alto_sax.py lays the alto."""

    def __init__(self, tilt, tip, mouth):
        self.turn = mul(ry(math.radians(tilt[2])), mul(rz(math.radians(tilt[1])), rx(math.radians(tilt[0]))))
        self.shift = [a - b for a, b in zip(mouth, apply(self.turn, tip))]

    def laid(self, p):
        """An upright point, where it is on the player."""
        return [a + b for a, b in zip(apply(self.turn, p), self.shift)]

    def vector(self, v):
        return [round(c, 3) for c in apply(self.turn, v)]

    def box(self, m, frm, to, mat, turn=None, **kw):
        """A box given upright, laid. `turn` is its own turn upright:
        (axis, degrees, origin)."""
        own = [[1, 0, 0], [0, 1, 0], [0, 0, 1]]
        origin = [(a + b) / 2 for a, b in zip(frm, to)]
        if turn:
            axis, degrees, origin = turn
            own = {"x": rx, "y": ry, "z": rz}[axis](math.radians(degrees))
        d = [a - b for a, b in zip(self.laid(origin), origin)]
        frm = [round(a + b, 3) for a, b in zip(frm, d)]
        to = [round(a + b, 3) for a, b in zip(to, d)]
        x, y, z = angles(mul(self.turn, own))
        rotation = {"origin": [round(a + b, 3) for a, b in zip(origin, d)], "x": x, "y": y, "z": z}
        return m.box(frm, to, mat, rotation=rotation, **kw)

    def bar(self, m, axis, center, start, end, size, mat, turn=None, **kw):
        """As Model.bar, upright."""
        i = "xyz".index(axis)
        a, b = (size, size) if isinstance(size, (int, float)) else size
        frm, to = [0.0] * 3, [0.0] * 3
        frm[i], to[i] = start, end
        for j, c, s in zip([j for j in range(3) if j != i], center, (a, b)):
            frm[j], to[j] = c - s / 2, c + s / 2
        return self.box(m, frm, to, mat, turn, **kw)


def rim(m, centre, front, half, depth=0.9):
    """A round brass bell's rim facing +z, as the sousaphone's: an octagon
    of eight bars `half` from its axis (x, y) = `centre`, its front at z =
    `front`, the dark inside behind it."""
    from sousaphone import bell_inside, rim_face
    cx, cy = centre
    z0, z1 = front - depth, front
    hole, lip = 0.7 * half, max(0.6, 0.2 * half)
    side = 2 * half * math.tan(math.pi / 8)
    for k in range(8):
        a = k * math.pi / 4
        thick = half - hole + 0.05 if k % 2 == 0 else lip
        r = half - thick / 2
        c = (cx + r * math.cos(a), cy + r * math.sin(a))
        d = (-math.sin(a), math.cos(a))
        p = [c[0] - d[0] * side / 2, c[1] - d[1] * side / 2, (z0 + z1) / 2]
        q = [c[0] + d[0] * side / 2, c[1] + d[1] * side / 2, (z0 + z1) / 2]
        tube(m, p, q, (thick, depth), up=(0, 0, 1), extend=0.15 if k % 2 == 0 else 0.0, paint=rim_face)
    m.box((cx - hole, cy - hole, front - depth + 0.1), (cx + hole, cy + hole, front - depth + 0.2), "hole",
          skip=("down", "up", "north", "east", "west"), paint=bell_inside)
