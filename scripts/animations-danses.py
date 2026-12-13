#!/usr/bin/env python3
"""Writes the dances of both/animations
(assets/animations/player_animations/danses.json) from the moves below.

    python3 scripts/animations-danses.py

Each dance is a function of the beat (0 to 8, a loop of eight beats) giving
a pose: where the hips and each foot are, how the waist, the head and the
arms turn. The legs are worked out to reach the feet, so a foot put down
stays where it is. The head and the forearms then follow the rest a little
late, overshooting a bit (a spring), an arm going into the body or the head
is moved out of it, and each channel is written with as few keys as its
curve needs. Some dances have a second take (`<name>_bis`),
which the mod plays some rounds instead of the first.

The file is Blockbench's (Bedrock animation JSON), written at 120 beats a
minute: a beat every half second.
"""
import bisect
import json
import math
from pathlib import Path

OUT = (Path(__file__).resolve().parent.parent
       / "both/animations/assets/animations/player_animations/danses.json")
BEATS = 8
SECONDS_PER_BEAT = 0.5
# Poses are worked out 24 times a beat.
SAMPLES = 24 * BEATS
RIGHT, LEFT = 1, -1


# ---- Shapes of time ----

def dip(b, sharp=1.0):
    """1 on each beat, 0 half way between, smoothly: how low a bounce is."""
    return ((1 + math.cos(math.tau * b)) / 2) ** sharp


def bump(f):
    """0 to 1 and back as f goes 0 to 1, leaving and coming back to 0
    gently."""
    return math.sin(math.pi * min(1.0, max(0.0, f))) ** 2


def ease(x):
    x = min(1.0, max(0.0, x))
    return x * x * x * (x * (6 * x - 15) + 10)


def window(b, start, end, ramp=0.5):
    """0 outside beats `start`..`end`, 1 inside, coming and going over
    `ramp` beats; through the loop's end too."""
    b = (b - start) % BEATS
    length = (end - start) % BEATS or BEATS
    return ease(b / ramp) * ease((length - b) / ramp)


def through(points, x):
    """A smooth loop through `points`, evenly spread over x from 0 to 1."""
    n = len(points)
    x = (x % 1.0) * n
    i = int(x)
    f = x - i
    p0, p1, p2, p3 = (points[(i + k) % n] for k in (-1, 0, 1, 2))
    return 0.5 * (2 * p1 + (p2 - p0) * f + (2 * p0 - 5 * p1 + 4 * p2 - p3) * f * f
                  + (3 * p1 - p0 - 3 * p2 + p3) * f ** 3)


def moves(b, start, steps):
    """A value moved step by step: from `start`, each (from beat, to beat,
    value) eases it there; and how far through a move it is (0 when still),
    for a foot to lift. Through the loop: the last value must be `start`."""
    value, moving = start, 0.0
    for t0, t1, to in steps:
        if b >= t1:
            value = to
        elif b > t0:
            f = (b - t0) / (t1 - t0)
            value = value + (to - value) * ease(f)
            moving = bump(f)
            break
        else:
            break
    return value, moving


# ---- A pose ----

class Pose:
    """Hips and feet in texels (right, up, forward), the feet from where they
    stand at rest; turns in degrees. `waist`: lean forward, turn left, tilt
    left. `head`: nod down, turn left, tilt left, from the upper body. Each
    arm: raised forward, out from the side, elbow folded, twist, and how
    much of it is Blockbench's own angles (`RAW`) rather than these.
    `spin`: the whole dancer turned left."""

    def __init__(self):
        self.hips = [0.0, -0.6, 0.0]
        self.spin = 0.0
        self.waist = [2.0, 0.0, 0.0]
        self.head = [0.0, 0.0, 0.0]
        self.neck = [0.0, 0.0, 0.0]
        self.arms = {RIGHT: [6.0, 8.0, 18.0, 0.0, 0.0], LEFT: [6.0, 8.0, 18.0, 0.0, 0.0]}
        self.shoulders = {RIGHT: 0.0, LEFT: 0.0}
        self.feet = {RIGHT: [0.4, 0.0, 0.0], LEFT: [0.4, 0.0, 0.0]}

    def values(self):
        out = self.hips + [self.spin] + self.waist + self.head + self.neck
        for side in (RIGHT, LEFT):
            out += self.arms[side] + [self.shoulders[side]] + self.feet[side]
        return out

    @staticmethod
    def of(values):
        p = Pose()
        v = list(values)
        p.hips, p.spin, p.waist, p.head, p.neck = v[0:3], v[3], v[4:7], v[7:10], v[10:13]
        at = 13
        for side in (RIGHT, LEFT):
            p.arms[side] = v[at:at + 5]
            p.shoulders[side] = v[at + 5]
            p.feet[side] = v[at + 6:at + 9]
            at += 9
        return p


def mix(a, b, t):
    """`t` of the way from pose `a` to pose `b`."""
    return Pose.of(x + (y - x) * t for x, y in zip(a.values(), b.values()))


# Where things are in `Pose.values()`: the head, each arm's forward and out
# turns, each elbow.
HEAD = [7, 8, 9]
ARMS = [13, 14, 22, 23]
ELBOWS = [15, 24]
AWAY = {RIGHT: 14, LEFT: 23}


def follow(series, index, speed, damping):
    """Makes value `index` of looped poses follow its own course late, as on
    a spring: `speed` its swings a beat, `damping` 1 without overshoot."""
    w = math.tau * speed
    dt = BEATS / SAMPLES / 8
    x = series[0][index]
    v = 0.0
    out = [0.0] * len(series)
    for lap in range(3):
        for i in range(len(series)):
            target = series[i][index]
            for _ in range(8):
                v += (w * w * (target - x) - 2 * damping * w * v) * dt
                x += v * dt
            if lap == 2:
                out[i] = x
    for i, x in enumerate(out):
        series[i][index] = x


# ---- Keeping the arms out of the body and the head ----

def turn(x, y, z):
    """`ModelPart`'s turn (radians): about z, then y, then x."""
    sx, cx, sy, cy, sz, cz = math.sin(x), math.cos(x), math.sin(y), math.cos(y), math.sin(z), math.cos(z)
    return [[cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
            [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
            [-sy, cy * sx, cy * cx]]


def apply(m, v):
    return [sum(m[i][k] * v[k] for k in range(3)) for i in range(3)]


def model_turn(rotation):
    """A Blockbench rotation (degrees) as the model's turn."""
    x, y, z = (math.radians(a) for a in rotation)
    return turn(-x, -y, z)


def depth(point, corner, size):
    """How deep a point is in a box, 0 outside."""
    return max(0.0, min(min(point[i] - corner[i], corner[i] + size[i] - point[i]) for i in range(3)))


def arm_in_body(pose, side):
    """How deep an arm goes into the body or the head, in texels; in the
    upper body's frame, where the body doesn't move."""
    channels = bones(pose)
    arm_ = channels["right_arm" if side == RIGHT else "left_arm"]
    own = model_turn(arm_["rotation"])
    fold = -math.radians(arm_["bend"])
    pivot = [-5.0 * side, 2.0 - pose.shoulders[side], 0.0]
    head = model_turn(channels["head"]["rotation"])
    waist = model_turn(channels["waist"]["rotation"])
    # The head's turn seen from the upper body: the waist's undone.
    head = [[sum(waist[k][i] * head[k][j] for k in range(3)) for j in range(3)] for i in range(3)]
    neck = [-pose.neck[0], -pose.neck[1], -pose.neck[2]]
    x0 = -3.0 if side == RIGHT else -1.0
    deepest = 0.0
    # From the shoulder's pivot down: above it, the arm's end goes into
    # the body as soon as it is raised, in the game's own model too.
    for y in (2.0, 4.0, 6.0, 8.0, 10.0):
        for x in (x0, x0 + 2.0, x0 + 4.0):
            for z in (-2.0, 0.0, 2.0):
                local = [x, y, z]
                if y >= 4.0:
                    angle = fold if y > 4.0 else fold / 2
                    c, s_ = math.cos(angle), math.sin(angle)
                    local = [x, 4.0 + (y - 4.0) * c - z * s_, (y - 4.0) * s_ + z * c]
                at = [a + b for a, b in zip(pivot, apply(own, local))]
                in_body = depth(at, [-4.0, 0.0, -2.0], [8.0, 12.0, 4.0])
                from_neck = [a - b for a, b in zip(at, neck)]
                in_head_ = depth([sum(head[k][i] * from_neck[k] for k in range(3)) for i in range(3)],
                                 [-4.0, -8.0, -4.0], [8.0, 8.0, 8.0])
                deepest = max(deepest, in_body, in_head_)
    return deepest


def arms_clear(series):
    """Moves each arm out from the body just enough where it goes in,
    the moves spread out over the frames around, so as not to jerk."""
    n = len(series)
    for side, out_index in AWAY.items():
        needed = [0.0] * n
        for i, values in enumerate(series):
            pose = Pose.of(values)
            extra = 0.0
            while arm_in_body(pose, side) > 0.1 and extra < 45.0:
                extra += 3.0
                pose.arms[side][1] += 3.0
            needed[i] = extra
        # The most needed near each frame, then smoothed.
        wide = [max(needed[(i + k) % n] for k in range(-3, 4)) for i in range(n)]
        weights = [math.exp(-k * k / 4.0) for k in range(-4, 5)]
        for i in range(n):
            smooth = sum(w * wide[(i + k - 4) % n] for k, w in enumerate(weights)) / sum(weights)
            series[i][out_index] += smooth


# ---- From a pose to the model's bones ----

def soft_abs(x):
    """|x|, rounded off near 0 so that what follows it doesn't jerk."""
    return math.sqrt(x * x + 0.0025) - 0.05


def leg(pose, side):
    """The leg reaching its foot: Blockbench rotation and bend. In the
    model's frame (+x left, +y down, +z back), the hip at its rest place
    moved with the hips, the foot's sole at its rest place moved by `feet`."""
    hx, hy, hz = pose.hips
    spin = math.radians(-pose.spin)
    # The hips' move, in the turned dancer's frame.
    ox, oy, oz = -hx, -hy, -hz
    ox, oz = ox * math.cos(spin) - oz * math.sin(spin), ox * math.sin(spin) + oz * math.cos(spin)
    out, lift, forward = pose.feet[side]
    rest_x = -1.9 * side
    lowest = 0.0
    for _ in range(3):
        d = [rest_x - out * side - (rest_x + ox), 12 - lift - lowest - oy, -forward - oz]
        length = math.sqrt(sum(c * c for c in d))
        # Never quite straight: a knee snapping straight jerks.
        reach = length if length < 11.0 else 11.0 + 0.95 * math.tanh((length - 11.0) / 0.95)
        fold = math.acos(max(-1.0, min(1.0, reach * reach / 72 - 1)))
        aim_x = math.asin(max(-1.0, min(1.0, d[2] / length)))
        aim_z = math.atan2(-d[0], d[1])
        # The foot's sole tilts with the shin: its lowest corner on the floor.
        shin = aim_x + fold / 2
        lowest = -2 * soft_abs(math.sin(shin)) - 2 * soft_abs(math.sin(aim_z))
    thigh = aim_x - fold / 2
    return [-math.degrees(thigh), 0.0, math.degrees(aim_z)], -math.degrees(fold)


def arm_rotation(side, values):
    """An arm's Blockbench rotation. Out from the side whichever way the arm
    points: the model turns about x, then y, then z, so an arm down goes
    out about z, one straight ahead about y, one up about z the other way."""
    forward, away, _, twist, raw = values
    up = math.radians(forward)
    mine = [forward, -side * (away * math.sin(up) - twist), side * away * math.cos(up)]
    theirs = [forward, twist * side, away * side]
    return [a + (b - a) * raw for a, b in zip(mine, theirs)]


def hand(pose, side, values=None):
    """Where a hand is, in the upper body's frame (the model's at rest)."""
    values = values or pose.arms[side]
    own = model_turn(arm_rotation(side, values))
    fold = -math.radians(values[2])
    local = [-1.0 * side, 4.0 + 6.0 * math.cos(fold), 6.0 * math.sin(fold)]
    pivot = [-5.0 * side, 2.0 - pose.shoulders[side], 0.0]
    return [a + b for a, b in zip(pivot, apply(own, local))]


def knee(pose, side):
    """Where a knee is, in the upper body's frame."""
    rotation, _ = leg(pose, side)
    k = apply(model_turn(rotation), [0.0, 6.0, 0.0])
    waist = model_turn(bones_waist(pose))
    from_hips = [-1.9 * side + k[0], k[1], k[2]]
    at = [sum(waist[j][i] * from_hips[j] for j in range(3)) for i in range(3)]
    return [at[0], at[1] + 12.0, at[2]]


def bones_waist(pose):
    lean, turn_, tilt = pose.waist
    return [-lean, turn_, tilt]


def reach(pose, side, target, prefer_out=None, twisting=False):
    """Turns an arm (forward, out, elbow, and its twist if `twisting`) to
    put its hand at `target`, in the upper body's frame, from the arm as the
    pose has it; keeping the elbow out near `prefer_out`, if given."""
    def cost(v):
        miss = math.dist(hand(pose, side, v), target)
        return miss + (0.0 if prefer_out is None else 0.02 * abs(v[1] - prefer_out))
    best = list(pose.arms[side])
    best[4] = 0.0
    least = cost(best)
    for step in (16.0, 8.0, 4.0, 2.0, 1.0, 0.5):
        better = True
        while better:
            better = False
            for i in (0, 1, 2, 3) if twisting else (0, 1, 2):
                for d in (-step, step):
                    v = list(best)
                    v[i] += d
                    v[2] = min(150.0, max(0.0, v[2]))
                    c = cost(v)
                    if c < least - 1e-6:
                        best, least, better = v, c, True
    pose.arms[side] = best


def bones(pose):
    """The Blockbench channels of a pose: {bone: {channel: value}}."""
    lean, turn, tilt = pose.waist
    nod, look, cant = pose.head
    out = {
        "body": {"position": [pose.hips[0], pose.hips[1], -pose.hips[2]],
                 "rotation": [0.0, pose.spin, 0.0]},
        "waist": {"rotation": [-lean, turn, tilt]},
        # The head turns from the hips: the waist's turn added.
        "head": {"rotation": [-lean - nod, turn + look, tilt + cant],
                 "position": [pose.neck[0], pose.neck[1], -pose.neck[2]]},
    }
    for side, name in ((RIGHT, "right"), (LEFT, "left")):
        out[f"{name}_arm"] = {"rotation": arm_rotation(side, pose.arms[side]),
                              "position": [0.0, pose.shoulders[side], 0.0],
                              "bend": pose.arms[side][2]}
        rotation, bend = leg(pose, side)
        out[f"{name}_leg"] = {"rotation": rotation, "bend": bend}
    return out


# ---- Keys ----

def read_back(times, values, t, smooth, looped):
    """The value at `t` of keys at `times` (the last at the loop's end), as
    the mod reads them: Catmull-Rom through them (taking each step between
    two keys as one), through the seam if the loop ends where it starts; or
    straight lines."""
    i = max(0, bisect.bisect_right(times, t) - 1)
    i = min(i, len(times) - 2)
    a, b = values[i], values[i + 1]
    f = (t - times[i]) / (times[i + 1] - times[i])
    if not smooth:
        return a + (b - a) * f
    last = len(times) - 1
    p0 = values[i - 1] if i > 0 else (values[last - 1] if looped else a)
    p3 = values[i + 2] if i + 2 <= last else (values[1] if looped else b)
    return 0.5 * (2 * a + (b - p0) * f + (2 * p0 - 5 * a + 4 * b - p3) * f * f
                  + (3 * a - p0 - 3 * b + p3) * f ** 3)


def channel(curves, smooth, tolerance, end=None):
    """Keys of a channel (one curve, or three): as few as keep each curve
    within `tolerance` of itself, taken out one by one where they aren't
    needed. The last key is at the loop's end, the first again (or `end`,
    for a turn all the way round)."""
    n = len(curves[0])
    closed = [c + [c[0] if end is None else e] for c, e in zip(curves, end or curves)]
    looped = end is None
    kept = list(range(n + 1))

    def fits(trial, low, high):
        for c in closed:
            values = [c[k] for k in trial]
            for t in range(low, high + 1):
                if abs(read_back(trial, values, t, smooth, looped) - c[t]) > tolerance:
                    return False
        return True
    removed = True
    while removed:
        removed = False
        j = 1
        while j < len(kept) - 1:
            trial = kept[:j] + kept[j + 1:]
            near_seam = j < 3 or j > len(kept) - 4
            low = 0 if near_seam else kept[j - 2]
            high = n if near_seam else kept[min(len(kept) - 1, j + 2)]
            if fits(trial, low, high):
                kept = trial
                removed = True
            j += 1
    mode = "catmullrom" if smooth else "linear"
    out = {}
    for k in kept:
        t = round(k * BEATS * SECONDS_PER_BEAT / n, 4)
        post = [round(c[k], 1) for c in closed]
        out[f"{t:g}"] = {"post": post if len(post) > 1 else post[0], "lerp_mode": mode}
    return out


def unwrapped(curve):
    """A turn as the dancer goes round: no jump of 360 between samples."""
    out = [curve[0]]
    for x in curve[1:]:
        out.append(x + 360 * round((out[-1] - x) / 360))
    return out


def usual_springs(series):
    """The head and the forearms follow a little late, overshooting a bit;
    the arms just behind the shoulders."""
    for i in HEAD:
        follow(series, i, 2.2, 0.45)
    for i in ELBOWS:
        follow(series, i, 2.6, 0.4)
    for i in ARMS:
        follow(series, i, 4.0, 0.7)


def clip(moves_of, take, smooth, springs):
    poses = [moves_of(i * BEATS / SAMPLES, take).values() for i in range(SAMPLES)]
    for spring in springs:
        spring(poses)
    arms_clear(poses)
    channels = [bones(Pose.of(p)) for p in poses]
    out = {}
    for bone, chans in channels[0].items():
        out[bone] = {}
        for name in chans:
            series = [c[bone][name] for c in channels]
            curves = [list(x) for x in zip(*series)] if isinstance(series[0], list) else [series]
            end = None
            if bone == "body" and name == "rotation":
                curves = [unwrapped(c) for c in curves]
                # Round to where it started, as many whole turns on.
                end = [c[0] + 360 * round((c[-1] - c[0]) / 360) for c in curves]
                if all(abs(e - c[0]) < 1e-6 for e, c in zip(end, curves)):
                    end = None
            if all(abs(x) < 0.01 for c in curves for x in c):
                continue
            tolerance = 0.06 if name == "position" else 0.8
            out[bone][name] = channel(curves, smooth, tolerance, end)
    return {"loop": True, "animation_length": BEATS * SECONDS_PER_BEAT, "bones": out}


# ---- Steps ----

def put(p, side, across, lift=0.0, forward=0.0):
    """Puts a foot `across` texels right of the dancer's middle."""
    p.feet[side] = [across * side - 1.9, lift, forward]


def step_touch(b, width=1.0, lift=1.6):
    """Stepping to one side, the other foot closing to it, then back: on
    the right on even beats. Each foot's place and lift, and the hips'."""
    b %= 2
    left, l_moving = moves(b, 1.9 + width - 3.4, [(0.0, 0.5, -1.9 - width), (1.5, 2.0, 1.9 + width - 3.4)])
    right, r_moving = moves(b, 1.9 + width, [(0.5, 1.0, -1.9 - width + 3.4), (1.0, 1.5, 1.9 + width)])
    return (right, lift * r_moving), (left, lift * l_moving), (right + left) / 2


def stepping(p, b, width=1.0, lift=1.6, sway=0.9):
    (r, rl), (l, ll), middle = step_touch(b, width, lift)
    put(p, RIGHT, r, rl)
    put(p, LEFT, l, ll)
    p.hips[0] = sway * middle
    return middle


def hop(b, height=3.0, crouch=2.0):
    """A hop on each beat, lowest landing on it: the hips' height, and how
    far into the air (0 to 1)."""
    u = b % 1.0
    up = through([-crouch, -0.55 * crouch, 0.4, 0.8 * height, height, 0.8 * height, 0.4, -0.6 * crouch], u)
    air = bump((u - 0.22) / 0.58)
    return up, air


def toward(arm_, to, t):
    """An arm `t` of the way to `to` (forward, out, elbow, twist)."""
    to = list(to) + [0.0] * (5 - len(to))
    return [a + (b - a) * t for a, b in zip(arm_, to)]


def arm(p, side, forward, away, elbow, twist=0.0):
    p.arms[side] = [forward, away, elbow, twist, 0.0]


# ---- The dances ----

def balancement(b, take):
    """Swaying from foot to foot, hips first, the shoulders against them,
    loose arms; the second take snaps its fingers up high."""
    p = Pose()
    sway = math.cos(math.pi * b)
    p.hips = [1.8 * sway, -0.9 - 1.3 * dip(b, 1.5), 0.0]
    put(p, RIGHT, 2.6, 0.9 * max(0.0, -sway) ** 2)
    put(p, LEFT, -2.6, 0.9 * max(0.0, sway) ** 2)
    p.waist = [4.0, 6.0 * math.sin(math.pi * b), 7.0 * sway]
    p.head = [3.0 * dip(b), -4.0 * math.sin(math.pi * b), -9.0 * sway]
    for side in (RIGHT, LEFT):
        arm(p, side, 12.0 - 20.0 * sway * side, 12.0, 40.0 + 30.0 * dip(b, 2))
    if take:
        snaps = window(b, 4, 8, 0.75)
        for side in (RIGHT, LEFT):
            up = [70.0 + 10.0 * sway * side, 25.0, 95.0 + 25.0 * dip(b + 0.5 * (side == LEFT), 3), 0.0]
            p.arms[side] = toward(p.arms[side], up, snaps)
    return p


# Found by a search that keeps the hands out of the head and of each other:
# Blockbench's own angles.
CLAP = [100.0, 38.0, 40.0, -4.0, 1.0]
CLAP_VIA = [100.0, 2.0, 30.0, -30.0, 1.0]
CLAP_WIDE = [144.0, -21.0, 30.0, -4.0, 1.0]


def claquements(b, take):
    """Stepping side to side, clapping in front of the face on each beat;
    the second take claps twice on the last beat."""
    p = Pose()
    stepping(p, b, 1.0, 1.4)
    p.hips[1] = -0.8 - 1.6 * dip(b, 1.5)
    u = b % 1.0
    if take and b >= 7:
        u = (2 * u) % 1.0
    clapping = [through([c, v, w, v], u) for c, v, w in zip(CLAP, CLAP_VIA, CLAP_WIDE)]
    for side in (RIGHT, LEFT):
        p.arms[side] = list(clapping)
    p.waist = [3.0, 0.0, -5.0 * math.cos(math.pi * b)]
    p.head = [-8.0 + 5.0 * dip(b, 2), 0.0, 6.0 * math.cos(math.pi * b)]
    return p


def sauts(b, take):
    """A small hop on each beat, knees bending to take off and to land,
    a fist pumping up in turn; the second take ends on a big tucked jump."""
    p = Pose()
    big = window(b, 6.0, 7.0, 0.5) if take else 0.0
    up, air = hop(b, 3.0 + 3.0 * big, 2.2 + 1.0 * big)
    p.hips = [0.0, up, 0.0]
    for side in (RIGHT, LEFT):
        put(p, side, 2.3 * side, max(0.0, up) + (1.5 + 3.5 * big) * air, 0.6 * air)
    p.waist = [8.0 - 4.0 * air - 8.0 * big * air, 0.0, 0.0]
    p.head = [4.0 * dip(b, 2) - 6.0 * air, 0.0, 0.0]
    beat = int(b) % 2
    for side in (RIGHT, LEFT):
        pumping = (beat == 0) == (side == RIGHT)
        reach = air if pumping else 0.0
        arm(p, side, 40.0 + 115.0 * reach + 80.0 * big, 18.0 + 8.0 * reach, 95.0 - 75.0 * reach - 40.0 * big)
    return p


def chasses(b, take):
    """Side steps (step, close, step) four beats to the right and four
    back, the arms sweeping the way it goes; the second take claps."""
    p = Pose()
    # Each foot's place right of the middle, beat by beat.
    right, r_moving = moves(b, 1.9, [(0, 0.5, 4.9), (1.5, 2, 7.9), (4.5, 5, 4.9), (6, 6.5, 1.9)])
    left, l_moving = moves(b, -1.9, [(0.5, 1, 1.4), (2, 2.5, 4.4), (4, 4.5, 1.4), (5.5, 6, -1.6), (7, 7.5, -1.9)])
    put(p, RIGHT, right, 1.8 * r_moving)
    put(p, LEFT, left, 1.8 * l_moving)
    p.hips = [0.5 * (right + left), -1.0 - 1.4 * dip(b, 1.5), 0.0]
    going = math.cos(math.pi * (b - 1) / 4)
    p.waist = [5.0, 10.0 * going, -4.0 * going]
    p.head = [0.0, -12.0 * going, 5.0 * going]
    for side in (RIGHT, LEFT):
        lead = going * side
        arm(p, side, 35.0 + 25.0 * dip(b, 2), 20.0 + 45.0 * max(0.0, lead), 50.0 - 30.0 * max(0.0, lead))
    if take:
        claps = window(b, 3.0, 4.0, 0.4) + window(b, 7.0, 8.0, 0.4)
        for side in (RIGHT, LEFT):
            p.arms[side] = toward(p.arms[side], CLAP, claps)
    return p


def disco(b, take):
    """One finger pointing up across and down across, the other hand on the
    hip, the hips popping; the second take rolls its arms on the last two."""
    p = Pose()
    side_pop = math.cos(math.pi * b)
    p.hips = [1.2 * side_pop, -1.2 - 1.2 * dip(b, 2), 0.0]
    put(p, RIGHT, 2.8, 1.0 * max(0.0, -side_pop) ** 2, 0.6)
    put(p, LEFT, -2.8, 1.0 * max(0.0, side_pop) ** 2, -0.6)
    up = (1 + side_pop) / 2
    arm(p, RIGHT, 32.0 + 135.0 * up, -6.0 + 34.0 * up, 6.0)
    # The other hand on the hip, elbow out.
    arm(p, LEFT, -10.0, 40.0, 100.0)
    reach(p, LEFT, [4.9, 10.0, 0.0], prefer_out=45.0, twisting=True)
    p.waist = [2.0 - 6.0 * up, 12.0 * (1 - up) - 6.0, 6.0 * side_pop]
    p.head = [26.0 * (1 - up) - 22.0 * up + 6.0, -10.0 + 8.0 * up, -4.0 * side_pop]
    if take:
        roll = window(b, 6.0, 8.0, 0.5)
        turn = math.tau * 2 * b
        for side in (RIGHT, LEFT):
            rolling = [70.0 + 18.0 * math.cos(turn + math.pi * (side == LEFT)), 14.0, 100.0, 0.0]
            p.arms[side] = toward(p.arms[side], rolling, roll)
    return p


# The robot's poses, one each half beat: right arm, left arm (forward, out,
# elbow), waist turn, head turn, knees down.
ROBOT = [
    ([90, 10, 90], [0, 8, 0], 0, 0, 0),
    ([90, 10, 90], [90, 10, 90], 0, 0, 1),
    ([90, 10, 0], [90, 10, 90], 0, 30, 0),
    ([90, 10, 0], [90, 10, 0], 0, 30, 1),
    ([90, 60, 90], [90, 10, 0], 20, 30, 0),
    ([90, 60, 90], [90, 60, 90], 20, -20, 1),
    ([0, 8, 90], [90, 60, 90], -20, -20, 0),
    ([0, 8, 90], [0, 8, 90], -20, 0, 2),
    ([160, 20, 0], [0, 8, 90], 0, 0, 0),
    ([160, 20, 0], [160, 20, 0], 0, 0, 2),
    ([90, 10, 90], [160, 20, 0], 0, 40, 0),
    ([90, 10, 90], [90, 10, 90], 0, 40, 1),
    ([60, 80, 0], [90, 10, 90], -25, 40, 0),
    ([60, 80, 0], [60, 80, 0], 25, 0, 1),
    ([20, 10, 100], [60, 80, 0], 0, 0, 0),
    ([0, 8, 0], [0, 8, 0], 0, 0, 0),
]


def robot(b, take):
    """Stiff poses, snapped into a little past and held: no easing, on
    purpose. The second take plays them in another order."""
    order = list(range(16)) if not take else [8, 9, 10, 11, 0, 1, 2, 3, 12, 13, 4, 5, 6, 7, 14, 15]
    half = b * 2
    i = int(half) % 16
    u = half - int(half)
    # Sampled each sixteenth of a beat and joined by straight lines: there
    # in a sixteenth, a little past, back.
    snap = [0.0, 1.12, 0.97, 1.0][min(3, int(u * 8 + 1e-6))]
    before, now = ROBOT[order[i - 1]], ROBOT[order[i]]

    def at(k):
        a, c = before[k], now[k]
        if isinstance(a, list):
            return [x + (y - x) * snap for x, y in zip(a, c)]
        return a + (c - a) * snap
    p = Pose()
    p.arms[RIGHT] = at(0) + [0.0, 0.0]
    p.arms[LEFT] = at(1) + [0.0, 0.0]
    p.waist = [0.0, at(2), 0.0]
    p.head = [0.0, at(3), 0.0]
    p.hips = [0.0, -0.3 - 1.2 * at(4), 0.0]
    put(p, RIGHT, 2.3)
    put(p, LEFT, -2.3)
    return p


def vagues(b, take):
    """Both arms up, swaying from side to side over the head, the body
    rolling under them, the hands waving; the second take waves forward."""
    p = Pose()
    sway = math.sin(math.pi * b)
    p.hips = [1.6 * sway, -0.9 - 1.0 * dip(b, 1.5), 0.0]
    put(p, RIGHT, 2.4)
    put(p, LEFT, -2.4)
    p.waist = [1.0, 4.0 * sway, -8.0 * sway]
    p.head = [-6.0, 0.0, -10.0 * sway]
    for side in (RIGHT, LEFT):
        arm(p, side, 162.0, 24.0 - 20.0 * sway * side, 15.0 + 25.0 * dip(b * 2, 2))
    if take:
        forward = window(b, 4.0, 8.0, 1.0)
        for side in (RIGHT, LEFT):
            front = [100.0 + 55.0 * (1 + math.cos(math.pi * (b - 4) + (side == LEFT) * math.pi / 2)) / 2,
                     18.0, 25.0, 0.0]
            p.arms[side] = toward(p.arms[side], front, forward)
    return p


def fanfare(b, take):
    """A street band's dance (a carnival's, not a parade's): a bounce on
    each beat on soft knees, swaying side to side, side steps then crossed
    steps, the chest thrown back for the big notes; then a little tucked
    jump, or (second take) a turn all the way round. The arms wave when
    free; most of it is in the legs, hips, chest and head, for a musician
    whose arms hold an instrument (`WITHOUT_ARMS`)."""
    p = Pose()
    sway = math.cos(math.pi * b)
    # Beats 0-4: side steps. 4-6: a foot crossing in front of the other,
    # each in turn. 6-8: the show.
    stepping(p, b % 4, 1.0, 1.8, 0.9)
    crossed = Pose.of(p.values())
    c = b - 4.0
    for side in (RIGHT, LEFT):
        start = 0.0 if side == RIGHT else 1.0
        over, moving = moves(c, 0.0, [(start, start + 0.5, 1.0), (start + 0.5, start + 1.0, 0.0)])
        rest = 2.9 if side == RIGHT else -0.5
        put(crossed, side, rest - side * 4.6 * over, 2.2 * moving, 3.4 * over)
    crossed.hips[0] = 0.45 * (2.9 - 0.5)
    p = mix(p, crossed, window(b, 4.0, 6.0, 0.25))
    p.hips[1] = -1.4 - 1.8 * dip(b, 1.6)
    # The chest thrown back on the big notes, the head up with it.
    proud = window(b, 2.5, 3.75, 0.5) + (window(b, 6.0, 7.5, 0.5) if not take else 0.0)
    p.waist = [5.0 - 22.0 * proud + 4.0 * dip(b, 2), 9.0 * math.sin(math.pi * b), 7.0 * sway]
    p.head = [5.0 * dip(b, 2) - 14.0 * proud, -6.0 * math.sin(math.pi * b), -12.0 * sway]
    if not take:
        # A little tucked jump at the end.
        jump = window(b, 7.0, 8.0, 0.35)
        up, air = hop(b, 3.5, 2.4)
        p.hips[1] += jump * (up - p.hips[1])
        for side in (RIGHT, LEFT):
            p.feet[side][1] += jump * (max(0.0, up) + 3.5 * air)
    elif b >= 6.0:
        # A turn all the way round, stepping on the spot.
        p.spin = 360.0 * ease((b - 6.0) / 1.5)
        turning = window(b, 6.0, 7.5, 0.25)
        for side in (RIGHT, LEFT):
            p.feet[side][1] += turning * 1.4 * bump((2 * (b - 6.0) + (side == LEFT) * 0.5) % 1.0)
    # Free arms: one waving a hat up high, the other swinging, in turn.
    for side in (RIGHT, LEFT):
        high = (1 + sway * side) / 2
        arm(p, side, 40.0 + 110.0 * high + 20.0 * proud, 25.0 + 15.0 * high, 70.0 - 40.0 * high + 20.0 * dip(b * 2))
    return p


def moulinets(b, take):
    """Big circles of the arms, one after the other, the hips swinging wide;
    a pause each round, arms up, as if it were over (it isn't)."""
    p = Pose()
    swing = math.cos(math.pi * b)
    p.hips = [2.6 * swing, -1.2 - 1.6 * dip(b, 1.5), 0.0]
    put(p, RIGHT, 3.0, 1.2 * max(0.0, -swing) ** 3)
    put(p, LEFT, -3.0, 1.2 * max(0.0, swing) ** 3)
    p.waist = [6.0, 12.0 * math.sin(math.pi * b), 11.0 * swing]
    p.head = [4.0 * dip(b, 2), -8.0 * math.sin(math.pi * b), -14.0 * swing]
    for side in (RIGHT, LEFT):
        turn = math.pi * b + (side == LEFT) * math.pi
        arm(p, side, 95.0 + 70.0 * math.cos(turn), 45.0 + 35.0 * math.sin(turn), 25.0)
    # The pause: the last beat (the third in the second take) arms up,
    # still, the head cocked to the audience.
    start = 6.75 if not take else 2.75
    still = window(b, start, start + 1.0, 0.3)
    tada = Pose()
    tada.hips = [0.0, -0.8, 0.0]
    put(tada, RIGHT, 3.0)
    put(tada, LEFT, -3.0)
    tada.waist = [-6.0, 0.0, 0.0]
    tada.head = [-10.0, 25.0, 14.0]
    for side in (RIGHT, LEFT):
        arm(tada, side, 150.0, 45.0, 10.0)
    return mix(p, tada, still)


def nouille(b, take):
    """A wet noodle: knees giving way in turn, the waist and the head
    wobbling after the hips, arms dangling; the first take collapses
    almost to the floor and springs back up."""
    p = Pose()
    sway = math.sin(math.pi * b)
    p.hips = [2.2 * sway, -1.8 - 1.4 * dip(b * 0.5 + 0.5, 1.0), 0.0]
    put(p, RIGHT, 2.2, 0.0, 1.0 * sway)
    put(p, LEFT, -2.2, 0.0, -1.0 * sway)
    p.waist = [8.0 + 6.0 * math.sin(math.pi * b * 0.5), 10.0 * math.sin(math.pi * (b - 0.3)), -16.0 * sway]
    p.head = [10.0 * math.sin(math.pi * b), 12.0 * math.sin(math.pi * (b - 0.6)), 22.0 * sway]
    for side in (RIGHT, LEFT):
        arm(p, side, 8.0 + 30.0 * math.sin(math.pi * (b - 0.4) + side), 14.0 + 22.0 * max(0.0, sway * side),
            20.0 + 40.0 * dip(b + 0.25 * side, 2))
    if not take:
        flop = window(b, 6.0, 7.25, 0.6)
        p.hips[1] -= 5.5 * flop
        p.waist[0] += 22.0 * flop
        p.head[0] += 25.0 * flop
        for side in (RIGHT, LEFT):
            p.arms[side][0] -= 10.0 * flop
            p.arms[side][1] += 10.0 * flop
            p.feet[side][0] += 1.5 * flop
    return p


def wobbly(series):
    """The noodle's whole body wobbles: hips, waist and arms on springs."""
    for i, speed, damping in [(1, 1.8, 0.3), (4, 1.6, 0.25), (6, 1.6, 0.25)] + [(i, 1.5, 0.2) for i in ARMS]:
        follow(series, i, speed, damping)


def guitare(b, take):
    """An imaginary guitar: legs wide apart, the left hand up its neck, the
    right strumming on each half beat, the head banging; the second take
    swings the right arm round like a windmill; each round ends leaning
    back, the arm up, for the last chord."""
    p = Pose()
    p.hips = [0.0, -3.2 - 1.2 * dip(b, 2), 0.0]
    put(p, RIGHT, 4.6, 0.0, -0.5)
    put(p, LEFT, -4.6, 0.0, 0.5)
    p.waist = [8.0 + 5.0 * dip(b, 2), -16.0, 0.0]
    p.head = [-6.0 + 20.0 * dip(b, 3), 10.0, 0.0]
    # The left hand up the neck, out to the side; the right strumming
    # across the belly.
    arm(p, LEFT, 50.0, 55.0, 35.0)
    strum = dip(2 * b, 4)
    arm(p, RIGHT, 18.0 + 22.0 * strum, -12.0, 80.0 - 25.0 * strum)
    if take:
        mill = window(b, 4.0, 6.0, 0.4)
        turn = math.tau * (b - 4.0)
        wind = [90.0 + 75.0 * math.cos(turn), 30.0 + 20.0 * math.sin(turn), 5.0, 0.0]
        p.arms[RIGHT] = toward(p.arms[RIGHT], wind, mill)
    chord = window(b, 7.0, 8.0, 0.35)
    p.waist[0] -= 30.0 * chord
    p.head[0] -= 30.0 * chord
    p.arms[RIGHT] = toward(p.arms[RIGHT], [170.0, 25.0, 0.0, 0.0], chord)
    return p


def twerk(b, take):
    """Squatting wide, hands on the knees, the chest forward, the hips
    bouncing on every half beat and twice as fast now and then; at the end
    of a round a look over the shoulder (or, second take, a wave)."""
    p = Pose()
    fast = window(b, 2.0, 4.0, 0.25) + window(b, 6.0, 7.0, 0.25)
    pulse = (1 - math.cos(math.tau * b * 2)) / 2
    quick = (1 - math.cos(math.tau * b * 4)) / 2
    bounce = pulse + (quick - pulse) * fast
    p.hips = [0.6 * math.sin(math.pi * b), -5.6 + 1.4 * bounce, -3.2 - 0.8 * bounce]
    put(p, RIGHT, 4.6, 0.0, 0.8)
    put(p, LEFT, -4.6, 0.0, 0.8)
    p.waist = [50.0 - 8.0 * bounce, 4.0 * math.sin(math.pi * b), 5.0 * math.sin(math.pi * b)]
    p.head = [-42.0 + 5.0 * bounce, 0.0, 0.0]
    # The hands on the knees, a little outside and above.
    for side in (RIGHT, LEFT):
        arm(p, side, 40.0, 10.0, 30.0)
        k = knee(p, side)
        reach(p, side, [k[0] - 1.5 * side, k[1] - 1.5, k[2] - 1.5], prefer_out=10.0)
    look = window(b, 7.0, 8.0, 0.3)
    if not take:
        p.head[1] += 55.0 * look
        p.head[0] -= 8.0 * look
    else:
        p.arms[RIGHT] = toward(p.arms[RIGHT], [150.0, 30.0, 30.0 + 40.0 * dip(b * 2, 2), 0.0], look)
        p.head[1] -= 30.0 * look
    return p


def gabber(b, take):
    """Hakken: feet kicking forward one after the other, heel and toe on
    the half beats, light on the toes, the chest straight, fists pumping
    down on each beat. Fast: at 180 beats a minute, a kick a beat."""
    p = Pose()
    p.hips = [0.0, -1.0 - 0.9 * dip(2 * b, 2), 0.0]
    u = b % 1.0
    kicking = RIGHT if int(b) % 2 == 0 else LEFT
    for side in (RIGHT, LEFT):
        if side == kicking:
            out = bump(u / 0.6)
            put(p, side, 1.9 * side, 4.5 * out, 7.5 * out)
        else:
            tap = bump((u - 0.5) / 0.5)
            put(p, side, 1.9 * side, 1.4 * tap, -1.2 * tap)
    p.waist = [-2.0, 6.0 * math.sin(math.pi * b), 0.0]
    p.head = [8.0 * dip(b, 3) - 2.0, 0.0, 0.0]
    for side in (RIGHT, LEFT):
        punch = dip(b + (0.5 if side == LEFT else 0.0), 3)
        arm(p, side, 55.0 - 30.0 * punch, 12.0, 120.0 - 55.0 * punch)
    if take:
        up = window(b, 6.0, 8.0, 0.4)
        p.arms[RIGHT] = toward(p.arms[RIGHT], [165.0, 15.0, 10.0 + 30.0 * dip(b, 3), 0.0], up)
    return p


def running_man(b):
    """A knee up while the other foot slides back, then down in front."""
    p = Pose()
    u = b % 1.0
    down = RIGHT if int(b) % 2 == 0 else LEFT
    for side in (RIGHT, LEFT):
        if side == down:
            put(p, side, 1.9, 0.0, 2.2 - 4.4 * ease(u))
        else:
            knee = bump(u)
            put(p, side, 1.9, 4.5 * knee, -2.2 + 4.4 * ease(u) + 1.5 * knee)
        swing = math.cos(math.pi * b) * side
        arm(p, side, 30.0 + 35.0 * swing, 14.0, 80.0 + 20.0 * swing)
    p.waist = [8.0, 0.0, 0.0]
    p.head = [3.0 * dip(b, 2), 0.0, 0.0]
    return p


def t_step(c, going):
    """Gliding `going` (right or left) on one foot, heel and toe turning,
    the other foot kicking out on each half beat."""
    p = Pose()
    travel = 6.0 * math.sin(math.pi * c / 4) ** 2
    heel = (1 + math.cos(math.tau * c)) / 2
    kick = (1 - math.cos(math.tau * 2 * c)) / 2
    put(p, -going, travel - 1.9 * going, 0.0, 0.8 * (heel - 0.5))
    put(p, going, travel + (3.2 + 2.6 * kick) * going, 0.6 + 2.2 * kick)
    p.hips[0] = travel
    p.waist = [6.0, -10.0 * going, 4.0 * going]
    p.head = [2.0, 8.0 * going, 0.0]
    for side in (RIGHT, LEFT):
        roll = math.sin(math.tau * c + (side == LEFT) * math.pi / 2)
        arm(p, side, 60.0 + 20.0 * roll, 30.0, 90.0 + 25.0 * roll)
    return p


def shuffle(b, take):
    """The Melbourne shuffle: four beats of running man, four of T-step
    (gliding right, then left)."""
    c = (b - 4.0) % BEATS
    steps = mix(t_step(c, RIGHT), t_step(c, LEFT), ease((c - 1.875) / 0.25))
    p = mix(running_man(b), steps, window(b, 4.0, 8.0, 0.25))
    p.hips[1] = -1.6 - 0.8 * dip(2 * b, 2)
    return p


def six_seven(b, take):
    """« Six seven »: both hands out in front, palms up, going up and down
    in turn like scales that can't decide, the head following, a shrug now
    and then, the legs loose."""
    p = Pose()
    p.hips = [0.5 * math.sin(math.pi * b), -0.9 - 0.8 * dip(b, 2), 0.0]
    put(p, RIGHT, 2.4)
    put(p, LEFT, -2.4)
    # Up and down twice a beat, sometimes faster, as one who hesitates.
    hurry = window(b, 3.0, 4.0, 0.3) * (0 if take else 1) + window(b, 5.0, 6.0, 0.3) * take
    phase = math.tau * (2 * b + 0.5 * hurry * math.sin(math.pi * b))
    scales = math.sin(phase) * (0.8 + 0.2 * math.sin(math.pi * b / 2))
    for side in (RIGHT, LEFT):
        arm(p, side, 16.0 + 8.0 * scales * side, 6.0, 74.0 + 26.0 * scales * side, -10.0)
    p.head = [8.0, 6.0 * math.sin(math.pi * b / 2), -9.0 * scales]
    p.waist = [3.0, 0.0, 3.0 * scales]
    shrug = window(b, 7.0, 8.0, 0.3) + window(b, 3.5, 4.0, 0.2) * take
    for side in (RIGHT, LEFT):
        p.shoulders[side] = 1.2 * shrug
        p.arms[side][1] += 10.0 * shrug
    p.neck = [0.0, -0.8 * shrug, 0.0]
    p.head[2] += 12.0 * shrug
    return p


def floss(b, take):
    """The floss: the hips swing one way as both straight arms swing the
    other, one in front of the body and one behind, then the other way."""
    p = Pose()
    hips = math.tanh(2.5 * math.cos(math.pi * b)) / math.tanh(2.5)
    p.hips = [2.0 * hips, -1.0 - 0.6 * dip(b, 2), 0.0]
    put(p, RIGHT, 2.2)
    put(p, LEFT, -2.2)
    front = math.sin(math.pi * b)
    for side in (RIGHT, LEFT):
        across = -hips * side
        arm(p, side, 26.0 * front * side + 6.0, 4.0 + 26.0 * across, 4.0)
    p.waist = [2.0, 0.0, -6.0 * hips]
    p.head = [0.0, 0.0, 6.0 * hips]
    return p


def canards(b, take):
    """The ducks' dance, two beats each: beaks snapping in front of the
    face, wings flapping (hands in the armpits, elbows out), tail wiggling
    down low, four claps."""
    p = Pose()
    part = int(b // 2)
    u = b % 2
    p.hips = [0.0, -1.0 - 0.8 * dip(b * 2, 2), 0.0]
    put(p, RIGHT, 2.4)
    put(p, LEFT, -2.4)
    snap = dip(2 * u, 3)
    beak = Pose.of(p.values())
    beak.head = [-4.0 + 10.0 * snap, 0.0, 0.0]
    for side in (RIGHT, LEFT):
        arm(beak, side, 80.0, 0.0, 40.0)
        reach(beak, side, [-1.2 * side, 1.0 + 1.5 * snap, -8.0])
    wings = Pose.of(p.values())
    flap = 1 - dip(2 * u, 2)
    for side in (RIGHT, LEFT):
        arm(wings, side, 10.0, 30.0, 140.0)
        reach(wings, side, [-4.6 * side, 3.0, -1.0], prefer_out=15.0 + 55.0 * flap, twisting=True)
    tail = Pose.of(wings.values())
    tail.hips[1] = -4.5 + 0.8 * dip(2 * u)
    tail.waist = [20.0, 0.0, 14.0 * math.sin(math.tau * u)]
    tail.head = [-14.0, 0.0, -10.0 * math.sin(math.tau * u)]
    for side in (RIGHT, LEFT):
        tail.feet[side][0] += 1.5
    claps = Pose.of(p.values())
    clap = dip(2 * u, 3)
    for side in (RIGHT, LEFT):
        arm(claps, side, 70.0, 10.0, 50.0)
        reach(claps, side, [(-1.1 - 3.5 * (1 - clap)) * side, 5.0, -7.0])
    parts = [beak, wings, tail, claps]
    now, nxt = parts[part], parts[(part + 1) % 4]
    return mix(now, nxt, ease((u - 1.75) / 0.25))


# ---- Writing ----

# Name, moves, whether it has a second take, and the springs it follows.
USUAL = [usual_springs]
DANCES = [
    ("balancement", balancement, True, USUAL),
    ("claquements", claquements, True, USUAL),
    ("sauts", sauts, True, USUAL),
    ("chasses", chasses, True, USUAL),
    ("disco", disco, True, USUAL),
    ("robot", robot, True, []),
    ("vagues", vagues, True, USUAL),
    ("fanfare", fanfare, True, USUAL),
    ("moulinets", moulinets, True, USUAL),
    ("nouille", nouille, True, [wobbly, usual_springs]),
    ("guitare", guitare, True, USUAL),
    ("twerk", twerk, True, USUAL),
    ("gabber", gabber, True, USUAL),
    ("shuffle", shuffle, False, USUAL),
    ("six_seven", six_seven, True, USUAL),
    ("floss", floss, False, USUAL),
    ("canards", canards, False, USUAL),
]


def write(animations):
    lines = ["{", '  "format_version": "1.8.0",', '  "animations": {']
    for n, (name, a) in enumerate(animations.items()):
        lines.append(f'    "{name}": {{')
        lines.append(f'      "loop": true, "animation_length": {a["animation_length"]:g},')
        lines.append('      "bones": {')
        bones_ = list(a["bones"].items())
        for i, (bone, chans) in enumerate(bones_):
            parts = [f'"{ch}": {json.dumps(keys_, separators=(",", ":"))}' for ch, keys_ in chans.items()]
            lines.append(f'        "{bone}": {{')
            lines.append(",\n".join(f"          {p}" for p in parts))
            lines.append("        }" + ("," if i + 1 < len(bones_) else ""))
        lines.append("      }")
        lines.append("    }" + ("," if n + 1 < len(animations) else ""))
    lines += ["  }", "}"]
    OUT.write_text("\n".join(lines) + "\n")


def main():
    animations = {}
    for name, moves_of, two_takes, springs in DANCES:
        smooth = name != "robot"
        animations[name] = clip(moves_of, 0, smooth, springs)
        if two_takes:
            animations[f"{name}_bis"] = clip(moves_of, 1, smooth, springs)
    write(animations)
    print(f"{OUT}: {len(animations)} clips, {OUT.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
