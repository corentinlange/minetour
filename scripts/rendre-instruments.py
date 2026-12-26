#!/usr/bin/env python3
"""Renders a score with the sounds of the instruments mod, the way Minecraft
plays them, to hear an arrangement without starting the game.

    python3 scripts/rendre-instruments.py score.json out.wav

Writes a stereo WAV and an OGG next to it. The score:

    {"title": "...", "notes": [{"tick": 0, "event": "trumpet.g4.67",
      "pitch": 1.0, "length": 8, "volume": 1.0, "pan": 0.0}, ...]}

tick: 1/20 s. event: a key of sounds.json. pitch: Minecraft pitch, played by
resampling (faster and higher together), clamped to 0.5..2 like the game.
length: ticks before the note is released, then faded out over 3 ticks; null
lets the sound ring out. A note held longer than its sample starts it again
before it runs out, crossfading, as the game does (`renew_after` in
src/play.rs). pan: -1 (left) to 1 (right), for the demo only.
Needs ffmpeg, and oggenc unless ffmpeg has libvorbis.
"""
import array
import json
import math
import shutil
import subprocess
import sys
import wave
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "both/instruments/assets/instruments"
RATE = 44100
TICK = RATE // 20
FADE_TICKS = 3
# A held sample starts again after renew_after(pitch) ticks, fading in from
# RENEW_FROM over RENEW_OVERLAP ticks as the last one fades out (src/play.rs).
RENEW_HELD = 33
RENEW_OVERLAP = 8
RENEW_FROM = 0.05


def renew_after(pitch):
    return max(int(RENEW_HELD / pitch) - RENEW_OVERLAP, RENEW_OVERLAP)


def segments(length, pitch):
    """The samples a note plays: each one's start and the next one's, in
    ticks from the note's start (None for the last)."""
    starts = [0]
    if length is not None:
        every = renew_after(pitch)
        while length - (starts[-1] + every) > RENEW_OVERLAP:
            starts.append(starts[-1] + every)
    return list(zip(starts, starts[1:] + [None]))


def decode(path):
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", str(path), "-ac", "1", "-ar", str(RATE),
                          "-f", "s16le", "-"], capture_output=True, check=True).stdout
    return [x / 32768 for x in array.array("h", raw)]


def main():
    score_path, out = Path(sys.argv[1]), Path(sys.argv[2])
    score = json.loads(score_path.read_text())
    events = json.loads((ASSETS / "sounds.json").read_text())
    cache = {}

    def sound(event):
        if event not in cache:
            name = events[event]["sounds"][0]["name"].split(":", 1)[1]
            cache[event] = decode(ASSETS / "sounds" / f"{name}.ogg")
        return cache[event]

    notes = score["notes"]
    end = 0
    for note in notes:
        pitch = min(max(note.get("pitch", 1.0), 0.5), 2.0)
        last = segments(note.get("length"), pitch)[-1][0]
        end = max(end, (note["tick"] + last) * TICK + int(len(sound(note["event"])) / pitch) + 1)
    left = array.array("d", bytes(8 * end))
    right = array.array("d", bytes(8 * end))

    for note in notes:
        src = sound(note["event"])
        pitch = min(max(note.get("pitch", 1.0), 0.5), 2.0)
        volume = min(max(note.get("volume", 1.0), 0.0), 1.0)
        angle = (note.get("pan", 0.0) + 1) * math.pi / 4
        gain_l, gain_r = volume * math.cos(angle), volume * math.sin(angle)
        length = note.get("length")
        overlap = RENEW_OVERLAP * TICK
        for at, following in segments(length, pitch):
            n = int((len(src) - 1) / pitch)
            if following is not None:
                release, fade = (following - at) * TICK, overlap
            elif length is not None:
                release, fade = (length - at) * TICK, FADE_TICKS * TICK
            else:
                release = fade = None
            if release is not None:
                n = min(n, release + fade)
            start = (note["tick"] + at) * TICK
            for i in range(n):
                pos = i * pitch
                j = int(pos)
                x = src[j] + (src[j + 1] - src[j]) * (pos - j)
                if at > 0 and i < overlap:
                    x *= RENEW_FROM + (1 - RENEW_FROM) * i / overlap
                if release is not None and i >= release:
                    x *= 1 - (i - release) / fade
                left[start + i] += x * gain_l
                right[start + i] += x * gain_r

    peak = max(max(map(abs, left)), max(map(abs, right)), 1e-9)
    scale = 10 ** (-1 / 20) / peak * 32767
    pcm = array.array("h", bytes(4 * end))
    pcm[0::2] = array.array("h", (round(x * scale) for x in left))
    pcm[1::2] = array.array("h", (round(x * scale) for x in right))
    with wave.open(str(out), "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(pcm.tobytes())
    ogg = out.with_suffix(".ogg")
    if shutil.which("oggenc"):
        subprocess.run(["oggenc", "-Q", "-q", "5", "-o", str(ogg), str(out)], check=True)
    else:
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", str(out), "-c:a", "libvorbis", "-q:a", "5",
                        str(ogg)], check=True)
    print(f"{score.get('title', score_path.stem)}: {end / RATE:.1f} s, {len(notes)} notes -> {out}")


if __name__ == "__main__":
    main()
