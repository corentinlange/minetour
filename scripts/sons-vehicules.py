#!/usr/bin/env python3
"""Builds the vehicles mod's sounds, synthesised from scratch (no samples):

    engine          the engine running, a one-second loop (the game raises
                    its pitch with the speed)
    engine_stop     the engine dying when it is turned off
    starter         the starter cranking, then the engine catching
    starter_fail    the starter cranking, the engine coughing and not catching
    horn_car        the car's horn, two high tones
    horn_minibus    the minibus's, lower
    lock, unlock    the remote's beeps and the locks' clunk
    locked          a locked door's handle
    door            a door shut
    door_open       a door opened

Needs oggenc (vorbis-tools: brew install vorbis-tools). Writes
both/vehicles/assets/vehicles/sounds/ and sounds.json; running it again gives
the same files.
"""
import array
import json
import math
import random
import subprocess
import tempfile
import wave
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "both/vehicles/assets/vehicles"
SOUNDS = ASSETS / "sounds"
RATE = 44100


def lowpass(xs, cutoff, passes=1):
    """A one-pole low-pass, `passes` times."""
    a = 1 - math.exp(-2 * math.pi * cutoff / RATE)
    for _ in range(passes):
        y = 0.0
        out = []
        for x in xs:
            y += a * (x - y)
            out.append(y)
        xs = out
    return xs


def highpass(xs, cutoff):
    low = lowpass(xs, cutoff)
    return [x - l for x, l in zip(xs, low)]


def normalise(xs, peak=0.8):
    top = max(abs(x) for x in xs) or 1.0
    return [x * peak / top for x in xs]


def fade(xs, start=0.005, end=0.02):
    n = len(xs)
    a, b = int(start * RATE), int(end * RATE)
    for i in range(min(a, n)):
        xs[i] *= i / a
    for i in range(min(b, n)):
        xs[n - 1 - i] *= i / b
    return xs


def silence(seconds):
    return [0.0] * int(seconds * RATE)


def mix(base, other, at):
    start = int(at * RATE)
    out = base + [0.0] * max(0, start + len(other) - len(base))
    for i, x in enumerate(other):
        out[start + i] += x
    return out


def firing(seconds, rate_at, seed, roughness=0.3):
    """An engine's firing: a pop of filtered noise at each stroke, the
    strokes `rate_at(t)` a second."""
    rng = random.Random(seed)
    n = int(seconds * RATE)
    noise = lowpass([rng.uniform(-1, 1) for _ in range(n)], 900)
    out = [0.0] * n
    phase = 0.0
    amp = 1.0
    for i in range(n):
        t = i / RATE
        before = phase
        phase += rate_at(t) / RATE
        if int(phase) != int(before):
            amp = 1.0 + rng.uniform(-roughness, roughness)
        frac = phase - int(phase)
        pop = math.exp(-frac * 6.0)
        out[i] = amp * pop * (0.55 * noise[i] + 0.45 * math.sin(2 * math.pi * frac))
    return lowpass(out, 700, 2)


def engine_loop():
    """One second, thirty strokes, each a little different: played twice
    through the filters, the second time kept, so its end meets its start."""
    rng = random.Random(7)
    period = RATE // 30
    one = []
    noise = [rng.uniform(-1, 1) for _ in range(RATE)]
    for c in range(30):
        amp = 1.0 + rng.uniform(-0.2, 0.2)
        for k in range(period):
            frac = k / period
            i = c * period + k
            one.append(amp * math.exp(-frac * 5.0) * (0.5 * noise[i] + 0.5 * math.sin(2 * math.pi * frac)))
    hum = [0.25 * math.sin(2 * math.pi * 60 * i / RATE) for i in range(RATE)]
    one = [a + b for a, b in zip(one, hum)]
    twice = lowpass(one + one, 600, 3)
    return normalise(twice[RATE:], 0.7)


def crank(seconds, seed, slowing=False):
    """The starter motor: a whine, slowed at each compression stroke."""
    rng = random.Random(seed)
    n = int(seconds * RATE)
    out = []
    phase = 0.0
    for i in range(n):
        t = i / RATE
        speed = 1.0 - (0.6 * t / seconds if slowing else 0.0)
        stroke = 0.5 + 0.5 * math.sin(2 * math.pi * 6.5 * speed * t)
        freq = (150 + 60 * stroke) * speed
        phase += freq / RATE
        saw = 2 * (phase - math.floor(phase + 0.5))
        out.append((0.35 + 0.65 * stroke) * saw + 0.15 * rng.uniform(-1, 1))
    return lowpass(out, 1800, 2)


def cough(seed):
    rng = random.Random(seed)
    n = int(0.18 * RATE)
    burst = [rng.uniform(-1, 1) * math.exp(-i / (0.03 * RATE)) for i in range(n)]
    thump = [math.sin(2 * math.pi * 55 * i / RATE) * math.exp(-i / (0.05 * RATE)) for i in range(n)]
    return [0.9 * b + 1.2 * t for b, t in zip(lowpass(burst, 500, 2), thump)]


def starter():
    out = crank(0.75, 1)
    catch = firing(0.6, lambda t: 8 + 40 * min(1.0, t / 0.25) - 12 * max(0.0, t - 0.25), 2)
    catch = [x * min(1.0, (i / RATE) / 0.05) * (1 - 0.5 * i / len(catch)) for i, x in enumerate(catch)]
    out = mix([x * 0.5 for x in out], [x * 1.4 for x in catch], 0.62)
    return fade(normalise(out))


def starter_fail():
    out = [x * 0.5 for x in crank(1.15, 3, slowing=True)]
    for at, seed in ((0.35, 4), (0.72, 5)):
        out = mix(out, cough(seed), at)
    return fade(normalise(out), end=0.15)


def engine_stop():
    out = firing(0.7, lambda t: 30 - 34 * t, 6)
    out = [x * (1 - i / len(out)) ** 1.5 for i, x in enumerate(out)]
    return fade(normalise(out, 0.7))


def horn(tones, seconds):
    n = int(seconds * RATE)
    out = []
    for i in range(n):
        t = i / RATE
        x = 0.0
        for f in tones:
            for h in (1, 3, 5, 7, 9):
                x += math.sin(2 * math.pi * f * h * t) / h
        out.append(x)
    out = lowpass(highpass(out, 250), 3500)
    return fade(normalise(out, 0.75), start=0.01, end=0.05)


def beep(freq, seconds):
    n = int(seconds * RATE)
    return fade([0.5 * math.sin(2 * math.pi * freq * i / RATE) for i in range(n)], 0.003, 0.01)


def clunk(seed, size=1.0):
    rng = random.Random(seed)
    n = int(0.25 * RATE)
    thump = [math.sin(2 * math.pi * 70 * i / RATE) * math.exp(-i / (0.04 * size * RATE)) for i in range(n)]
    click = lowpass([rng.uniform(-1, 1) * math.exp(-i / (0.006 * RATE)) for i in range(n)], 3000)
    return [size * t + 0.6 * c for t, c in zip(thump, click)]


def lock():
    out = mix(silence(0.4), beep(2200, 0.08), 0.0)
    return fade(normalise(mix(out, clunk(8), 0.12)))


def unlock():
    out = mix(silence(0.45), beep(2200, 0.05), 0.0)
    out = mix(out, beep(2200, 0.05), 0.11)
    return fade(normalise(mix(out, clunk(9, 0.7), 0.2)))


def locked():
    rng = random.Random(10)
    out = silence(0.3)
    for at in (0.0, 0.09):
        n = int(0.12 * RATE)
        ring = [
            (0.5 * math.sin(2 * math.pi * 900 * i / RATE) + 0.5 * rng.uniform(-1, 1) * math.exp(-i / (0.004 * RATE)))
            * math.exp(-i / (0.03 * RATE))
            for i in range(n)
        ]
        out = mix(out, ring, at)
    return fade(normalise(out, 0.6))


def door_open():
    """The latch, then the hinges' short creak."""
    rng = random.Random(13)
    n = int(0.3 * RATE)
    latch = lowpass([rng.uniform(-1, 1) * math.exp(-i / (0.004 * RATE)) for i in range(n)], 2500)
    creak = [
        math.sin(2 * math.pi * (300 + 120 * i / n) * i / RATE) * math.sin(math.pi * i / n) * 0.25
        * (1 + 0.5 * math.sin(2 * math.pi * 31 * i / RATE))
        for i in range(n)
    ]
    out = mix(latch, lowpass(creak, 1500), 0.05)
    return fade(normalise(out, 0.6))


def door():
    rng = random.Random(11)
    n = int(0.35 * RATE)
    body = lowpass([rng.uniform(-1, 1) * math.exp(-i / (0.05 * RATE)) for i in range(n)], 400, 2)
    out = [3 * b for b in body]
    out = mix(out, clunk(12, 1.2), 0.0)
    return fade(normalise(out))


def write(name, samples):
    SOUNDS.mkdir(parents=True, exist_ok=True)
    pcm = array.array("h", (int(max(-1.0, min(1.0, x)) * 32767) for x in samples))
    with tempfile.TemporaryDirectory() as tmp:
        wav = Path(tmp) / f"{name}.wav"
        with wave.open(str(wav), "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(RATE)
            w.writeframes(pcm.tobytes())
        subprocess.run(
            ["oggenc", "-Q", "-q", "4", "--serial", "1", "-o", str(SOUNDS / f"{name}.ogg"), str(wav)],
            check=True,
        )


SOUND_LIST = {
    "engine": (engine_loop, "engine"),
    "engine_stop": (engine_stop, "engine_stop"),
    "starter": (starter, "starter"),
    "starter_fail": (starter_fail, "starter"),
    "horn_car": (lambda: horn((420, 530), 0.5), "horn"),
    "horn_minibus": (lambda: horn((330, 415), 0.6), "horn"),
    "lock": (lock, "lock"),
    "unlock": (unlock, "unlock"),
    "locked": (locked, "locked"),
    "door": (door, "door"),
    "door_open": (door_open, "door_open"),
}


def main():
    events = {}
    for name, (make, subtitle) in SOUND_LIST.items():
        write(name, make())
        events[name.replace("_", ".")] = {
            "sounds": [{"name": f"vehicles:{name}"}],
            "subtitle": f"subtitles.vehicles.{subtitle}",
        }
    (ASSETS / "sounds.json").write_text(json.dumps(events, indent=2) + "\n")


if __name__ == "__main__":
    main()
