#!/usr/bin/env python3
"""Turns a MuseScore score into a tune for the instruments mod (format 1,
the TOML file the server reads), and checks such files.

    scripts/mscz-vers-morceau.py score.mscz -o tune.toml --id my_tune --nom "My tune"
    scripts/mscz-vers-morceau.py --verifier tune.toml

It reads the .mscx inside the .mscz (MuseScore 3 and 4) rather than a
MusicXML export: no MuseScore needed, and a note's <pitch> there is already
the sounding pitch, whatever the instrument's transposition.

What it does to the score:
- each part goes to an instrument of the mod, from its instrument id and its
  names (--pupitre "Name=instrument" to choose, "Name=-" to leave it out);
- repeats, voltas, D.C., D.S., coda and fine are played out;
- a chord keeps its highest note, its lowest on the instruments of
  --grave (sousaphone by default); voices that overlap are cut short;
- notes are rounded to the sixteenth, and brought into the instrument's
  range by whole octaves;
- drums: each General MIDI key becomes a hit (--frappe 51=c to change
  one); the kicks and the cymbals go to the bass drum, the rest to the
  snare drum; with --accessoires, the drum set's cymbals, hi-hats, cowbell,
  wood blocks, tambourine and agogo become hits on the drums' accessories
  (+ride, +crash, +charleston...) beside the drums' own hits;
- the tambourine, maracas, triangle, claves and guiro parts go to the hand
  percussions, each note one of their hits;
- dynamics become @pp to @ff, tempos and time signatures the tempo and
  meter lists, from the bar where they change.
A report says what was changed or lost, part by part.
"""
import argparse
import re
import sys
import tomllib
import xml.etree.ElementTree as ET
import zipfile
from collections import Counter
from fractions import Fraction
from pathlib import Path

# The mod's instruments, in the order the file lists them, and their range
# (lowest and highest MIDI key, Octave III included), as Instrument::range()
# in both/instruments/src/instrument.rs has it.
RANGES = {
    "trumpet": (46, 95),
    "alto_sax": (46, 95),
    "trombone": (34, 83),
    "euphonium": (34, 83),
    "sousaphone": (22, 71),
    "snare_drum": None,
    "bass_drum": None,
    "tambourine": None,
    "maracas": None,
    "triangle": None,
    "claves": None,
    "guiro": None,
}
BASS_HITS = "BbmcX"
SNARE_HITS = "SAgRkfz"
HAND = ["tambourine", "maracas", "triangle", "claves", "guiro"]
# Each percussion's hits, its letters as tunes.rs and percussion.rs read
# them (HAND_TOKENS), the strongest first: it wins when two fall on a step.
HITS = {
    "bass_drum": ["X", "B", "b", "m", "c"],
    "snare_drum": ["z", "A", "f", "R", "S", "g", "k"],
    "tambourine": ["r", "T", "s", "t"],
    "maracas": ["r", "d", "M", "m"],
    "triangle": ["r", "O", "o", "x"],
    "claves": ["C", "H", "c"],
    "guiro": ["L", "F", "s", "g"],
}
# The accessories' hits, on the snare and the bass drum only
# (ACCESSORY_HITS in both/instruments/src/instrument.rs).
ACCESSORY_HITS = ["cloche", "crash", "ride", "charleston", "charleston_ouvert",
                  "splash", "woodblock", "tambourin", "agogo"]
DYNAMICS = ["pp", "p", "mp", "mf", "f", "ff"]

# Words in a part's instrument id, else in its names, and the instrument it
# goes to: the first match wins.
NAMES = [
    ("tambourine", ["tambourine", "tambourin", "pandeiro"]),
    ("maracas", ["maracas", "shaker"]),
    ("triangle", ["triangle"]),
    ("claves", ["claves"]),
    ("guiro", ["guiro", "güiro"]),
    ("bass_drum", ["bass drum", "bass-drum", "bassdrum", "grosse caisse", "g.c."]),
    ("snare_drum", ["snare", "caisse claire", "drum", "batterie", "percussion"]),
    ("sousaphone", ["sousaphone", "souba", "tuba", "helicon", "contrebasse"]),
    ("euphonium", ["euphonium", "baritone", "baryton", "basse"]),
    ("trombone", ["trombone"]),
    ("alto_sax", ["sax"]),
    ("trumpet", ["trumpet", "trompette", "cornet", "bugle", "flugel"]),
]

# General MIDI drum keys and the hit each becomes. Hi-hats and rides keep
# time: rim clicks on the snare drum. Crashes go to the bass drum's cymbal.
DRUM_HITS = {
    35: "B", 36: "B",
    38: "S", 40: "S",
    37: "k", 39: "k",
    42: "k", 44: "k", 51: "k", 53: "k", 59: "k",
    46: "c", 49: "c", 52: "c", 55: "c", 57: "c",
    41: "S", 43: "S", 45: "S", 47: "S", 48: "S", 50: "S",
}
# --accessoires: the drum set's keys that become accessory hits, and the
# drum they go to.
KIT_ACCESSORIES = {
    42: "charleston", 44: "charleston", 46: "charleston_ouvert",
    49: "crash", 52: "crash", 57: "crash", 55: "splash",
    51: "ride", 53: "ride", 59: "ride",
    56: "cloche", 54: "tambourin", 67: "agogo", 68: "agogo", 76: "woodblock", 77: "woodblock",
}
ON_BASS_DRUM = {"crash", "splash"}
# The hand percussions' General MIDI keys and their hits; any other key is
# the first one. A ghost note is the soft hit, a tremolo the roll.
HAND_KEYS = {
    "tambourine": {54: "T"},
    "maracas": {70: "M"},
    "triangle": {81: "O", 80: "x"},
    "claves": {75: "C"},
    "guiro": {74: "L", 73: "s"},
}
HAND_SOFT = {"tambourine": "t", "maracas": "m", "triangle": "o", "claves": "c", "guiro": "g"}
HAND_ROLL = {"tambourine": "r", "maracas": "r", "triangle": "r", "guiro": "F"}

DURATIONS = {
    "long": Fraction(4), "breve": Fraction(2), "whole": Fraction(1),
    "half": Fraction(1, 2), "quarter": Fraction(1, 4), "eighth": Fraction(1, 8),
    "16th": Fraction(1, 16), "32nd": Fraction(1, 32), "64th": Fraction(1, 64),
    "128th": Fraction(1, 128),
}
GRACES = {"acciaccatura", "appoggiatura", "grace4", "grace16", "grace32",
          "grace8after", "grace16after", "grace32after"}
NOTE_NAMES = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"]

# The mod's limits (both/instruments/src/tunes.rs and tunefile.rs).
MAX_NOTES = 20_000
MAX_BARS = 2_000
MAX_BYTES = 256 * 1024
MAX_LENGTH = 1024
MAX_CHANGES = 256
TEMPOS = (40, 300)
METERS = (1, 64)


def is_drum(instrument):
    return RANGES[instrument] is None


# ---------------------------------------------------------------- reading


def load_score(path):
    """The <Score> element of a .mscz or .mscx file."""
    path = Path(path)
    if path.suffix == ".mscz":
        with zipfile.ZipFile(path) as z:
            name = None
            if "META-INF/container.xml" in z.namelist():
                container = ET.fromstring(z.read("META-INF/container.xml"))
                for rootfile in container.iter("rootfile"):
                    if rootfile.get("full-path", "").endswith(".mscx"):
                        name = rootfile.get("full-path")
                        break
            if name is None:
                name = next(n for n in z.namelist() if n.endswith(".mscx") and "/" not in n)
            root = ET.fromstring(z.read(name))
    else:
        root = ET.parse(path).getroot()
    score = root.find("Score")
    if score is None:
        raise SystemExit(f"{path}: no <Score> in it")
    return score


def duration(chord):
    kind = chord.findtext("durationType")
    if kind == "measure":
        return Fraction(chord.findtext("duration", "1"))
    base = DURATIONS[kind]
    dots = int(chord.findtext("dots", "0"))
    return base * (2 - Fraction(1, 2**dots))


def walk(voice):
    """(offset, element, length) for what a <voice> holds, in order; the
    offset is from the start of the measure, in whole notes."""
    at = Fraction(0)
    tuplets = []
    for e in voice:
        if e.tag == "location":
            at += Fraction(e.findtext("fractions", "0"))
        elif e.tag == "Tuplet" and e.find("actualNotes") is not None:
            tuplets.append(Fraction(int(e.findtext("normalNotes")), int(e.findtext("actualNotes"))))
        elif e.tag == "endTuplet":
            if tuplets:
                tuplets.pop()
        elif e.tag in ("Chord", "Rest"):
            if any(c.tag in GRACES for c in e):
                yield at, e, Fraction(0)
                continue
            length = duration(e)
            for ratio in tuplets:
                length *= ratio
            yield at, e, length
            at += length
        else:
            yield at, e, Fraction(0)


class Bar:
    """A measure of the score, as the repeats see it."""

    def __init__(self):
        self.length = Fraction(1)
        self.start_repeat = False
        self.end_repeat = 0
        self.endings = None
        self.last_ending = 0
        self.markers = set()
        self.jump = None
        self.tempos = []  # (offset, quarter notes a minute)


def read_bars(score):
    """The measures' lengths, repeats, jumps and tempos, from all the staves."""
    staves = score.findall("Staff")
    count = max(len(s.findall("Measure")) for s in staves)
    bars = [Bar() for _ in range(count)]
    for n, staff in enumerate(staves):
        signature = Fraction(1)
        for i, measure in enumerate(staff.findall("Measure")):
            bar = bars[i]
            for voice in measure.findall("voice"):
                for at, e, _ in walk(voice):
                    if e.tag == "TimeSig" and n == 0:
                        signature = Fraction(int(e.findtext("sigN")), int(e.findtext("sigD")))
                    elif e.tag == "Tempo" and e.findtext("tempo"):
                        tempo = (at, float(e.findtext("tempo")) * 60)
                        if tempo not in bar.tempos:
                            bar.tempos.append(tempo)
                    elif e.tag == "Spanner" and e.get("type") == "Volta" and e.find("Volta") is not None:
                        endings = {int(x) for x in re.findall(r"\d+", e.findtext("Volta/endings", ""))}
                        span = e.find("next/location/measures")
                        span = int(span.text) if span is not None else 1
                        for j in range(i, min(i + max(span, 1), count)):
                            bars[j].endings = endings
            if n == 0:
                bar.length = Fraction(measure.get("len")) if measure.get("len") else signature
            if measure.find("startRepeat") is not None:
                bar.start_repeat = True
            if measure.find("endRepeat") is not None:
                bar.end_repeat = max(bar.end_repeat, int(measure.findtext("endRepeat") or 2))
            for marker in measure.iter("Marker"):
                bar.markers.add(marker.findtext("label", ""))
            for jump in measure.iter("Jump"):
                bar.jump = (jump.findtext("jumpTo", "start"), jump.findtext("playUntil", "end"),
                            jump.findtext("continueAt", ""))
    # After a jump only the last ending of a volta is played.
    i = 0
    while i < count:
        j = i
        while j < count and bars[j].endings:
            j += 1
        if j > i:
            last = max(max(b.endings) for b in bars[i:j])
            for b in bars[i:j]:
                b.last_ending = last
            i = j
        else:
            i += 1
    return bars


def unroll(bars):
    """The measures in the order they are played: repeats, voltas, jumps."""
    order = []
    i = 0
    start = 0
    pass_no = 1
    back = False
    done = Counter()
    taken = set()
    jumped = False
    until = after = None

    def find(label):
        if label == "start":
            return 0
        return next((k for k, b in enumerate(bars) if label in b.markers), None)

    while i is not None and i < len(bars):
        if len(order) > 100 * len(bars):
            raise ValueError("the repeats never end")
        bar = bars[i]
        if bar.start_repeat and not back:
            start = i
            pass_no = 1
        back = False
        if bar.endings:
            wanted = bar.last_ending if jumped else pass_no
            if wanted not in bar.endings:
                i += 1
                continue
        order.append(i)
        if jumped and until in bar.markers:
            i = find(after) if after else None
            jumped = False
            continue
        if bar.end_repeat and not jumped:
            if done[i] < bar.end_repeat - 1:
                done[i] += 1
                pass_no = done[i] + 1
                i = start
                back = True
                continue
            start = i + 1
            pass_no = 1
        if bar.jump and i not in taken:
            taken.add(i)
            target, until, after = bar.jump
            jumped = True
            i = find(target)
            continue
        if bar.endings and (i + 1 >= len(bars) or not bars[i + 1].endings):
            start = i + 1
            pass_no = 1
        i += 1
    return order


class Source:
    """A part of the score and what it is played on."""

    def __init__(self, part, number):
        instrument = part.find("Instrument")
        self.number = number
        self.staves = [s.get("id") for s in part.findall("Staff")]
        self.ids = " ".join(x for x in (instrument.get("id"), instrument.findtext("instrumentId")) if x)
        self.names = [clean(part.findtext("trackName")), clean(text(instrument.find("longName"))),
                      clean(text(instrument.find("shortName")))]
        self.name = next((n for n in self.names if n), f"partie {number}")
        self.drums = instrument.findtext("useDrumset") == "1" or any(
            t.get("group") == "percussion" for t in part.iter("StaffType"))
        self.instrument = guess(self.ids, self.names)
        self.chords = {}  # measure -> [(offset, length, chord)]
        self.dynamics = []  # (measure, offset, dynamic)
        self.hairpins = 0


def text(element):
    return "".join(element.itertext()) if element is not None else ""


def clean(name):
    return " ".join((name or "").split())


def guess(ids, names):
    for texts in ([ids], names):
        for instrument, words in NAMES:
            if any(w in t.lower() for t in texts for w in words):
                return instrument
    return None


def read_sources(score):
    sources = [Source(part, n + 1) for n, part in enumerate(score.findall("Part"))]
    staves = {s.get("id"): s for s in score.findall("Staff")}
    for source in sources:
        for staff_id in source.staves:
            staff = staves.get(staff_id)
            if staff is None:
                continue
            for i, measure in enumerate(staff.findall("Measure")):
                for voice in measure.findall("voice"):
                    for at, e, length in walk(voice):
                        if e.tag == "Chord":
                            source.chords.setdefault(i, []).append((at, length, e))
                        elif e.tag == "Dynamic":
                            source.dynamics.append((i, at, e.findtext("subtype", "")))
                        elif e.tag == "Spanner" and e.get("type") == "HairPin" and e.find("HairPin") is not None:
                            source.hairpins += 1
    return sources


def score_title(score, path):
    for tag in score.findall("metaTag"):
        if tag.get("name") == "workTitle" and (tag.text or "").strip():
            return tag.text.strip()
    for box in score.iter("VBox"):
        for t in box.findall("Text"):
            if t.findtext("style", "").lower() == "title":
                return clean(text(t.find("text")))
    return Path(path).stem.replace("_", " ")


# ------------------------------------------------------------- converting


class Note:
    def __init__(self, start, end, what, spelling=None):
        self.start = start
        self.end = end
        self.what = what  # a MIDI key, or a hit letter
        self.spelling = spelling  # its letter and accidental in the score: Bb


def to_step(x):
    """Whole notes to the nearest sixteenth, half up."""
    return int(x * 16 + Fraction(1, 2))


def finer(*xs):
    """Whether any of these lengths is finer than a sixteenth."""
    return any((x * 16).denominator != 1 for x in xs)


def dynamic_name(subtype):
    if subtype in DYNAMICS:
        return subtype
    if subtype in ("ppp", "pppp", "ppppp", "pppppp"):
        return "pp"
    if subtype in ("fff", "ffff", "fffff", "ffffff"):
        return "ff"
    if subtype in ("fp", "sfp", "sfpp"):
        return "p"
    return None


def pitched_notes(source, timeline, lowest, report):
    """The source's notes, one at a time, tied notes joined, in steps."""
    notes = []
    tied = {}
    for measure, start in timeline:
        for at, length, chord in sorted(source.chords.get(measure, []), key=lambda c: c[0]):
            if length == 0:
                report["grace notes left out"] += 1
                continue
            keys = [(int(n.findtext("pitch")), ties_on(n), spelling(n.findtext("tpc")))
                    for n in chord.findall("Note")]
            if len(keys) > 1:
                report["chords reduced to one note"] += 1
            key, ties, spelled = min(keys) if lowest else max(keys)
            s = start + to_step(at)
            e = max(start + to_step(at + length), s + 1)
            if finer(at, length):
                report["notes rounded to the sixteenth"] += 1
            held = tied.pop(key, None)
            if held is not None and held.end == s:
                held.end = e
                note = held
            else:
                note = Note(s, e, key, spelled)
                notes.append(note)
            if ties:
                tied[key] = note
    return notes


def ties_on(note):
    """Whether a <Note> is tied to the next one."""
    for spanner in note.findall("Spanner"):
        if spanner.get("type") == "Tie" and spanner.find("next") is not None:
            return True
    return note.find("Tie") is not None and note.find("endSpanner") is None


def one_at_a_time(notes, lowest, report):
    """Keeps one note per step: the highest (or lowest) of those starting
    together; a note still sounding when the next starts is cut short."""
    notes.sort(key=lambda n: (n.start, n.what if lowest else -n.what))
    out = []
    for note in notes:
        if out and out[-1].start == note.start:
            report["notes played together left out"] += 1
            continue
        if out and out[-1].end > note.start:
            out[-1].end = note.start
            report["notes cut short by the next one"] += 1
        out.append(note)
    return out


def into_range(notes, instrument, report):
    low, high = RANGES[instrument]
    for note in notes:
        key = note.what
        while key > high:
            key -= 12
        while key < low:
            key += 12
        if key != note.what:
            report[f"{key_name(note.what)} brought into range as {key_name(key)}"] += 1
            note.what = key


def spelling(tpc):
    """The letter and accidental of a MuseScore tonal pitch class (14 is C,
    13 F, 12 Bb...), None for a double sharp or flat."""
    if tpc is None or not 6 <= int(tpc) <= 26:
        return None
    tpc = int(tpc)
    return "FCGDAEB"[(tpc + 1) % 7] + ["b", "", "#"][(tpc + 1) // 7 - 1]


def key_name(key, spelled=None):
    """C4 for 60, or as the score spells it (B#3), octave by the letter."""
    if spelled:
        base = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}[spelled[0]]
        base += {"b": -1, "#": 1}.get(spelled[1:], 0)
        if (key - base) % 12 == 0:
            return f"{spelled}{(key - base) // 12 - 1}"
    return f"{NOTE_NAMES[key % 12]}{key // 12 - 1}"


def drum_hits(source, timeline, hits_for, reports):
    """The source's hits: {"snare_drum": [...], "bass_drum": [...]}, in steps,
    each a (start, end, letter); what was changed goes in the report of the
    drum it lands on."""
    out = {"snare_drum": [], "bass_drum": []}
    for measure, start in timeline:
        flam = False
        for at, length, chord in sorted(source.chords.get(measure, []), key=lambda c: c[0]):
            if length == 0:
                flam = True
                continue
            s = start + to_step(at)
            e = max(start + to_step(at + length), s + 1)
            accent = any(re.search("accent|marcato", a.findtext("subtype", ""), re.I)
                         for a in chord.findall("Articulation"))
            roll = any(t.findtext("subtype", "").startswith(("r", "buzz")) for t in chord.findall("Tremolo"))
            for n in chord.findall("Note"):
                key = int(n.findtext("pitch"))
                hit = hits_for(source, key)
                if hit is None:
                    reports["snare_drum"][f"« {source.name} » key {key} left out"] += 1
                    continue
                ghost = n.findtext("ghost") == "1"
                if hit == "S":
                    hit = "z" if roll else "f" if flam else "A" if accent else "g" if ghost else "S"
                elif hit == "B" and ghost:
                    hit = "b"
                if hit.startswith("+"):
                    drum = "bass_drum" if hit[1:] in ON_BASS_DRUM else "snare_drum"
                else:
                    drum = "bass_drum" if hit in BASS_HITS else "snare_drum"
                out[drum].append((s, e, hit))
                reports[drum][f"« {source.name} » key {key} -> {hit}"] += 1
                if finer(at, length):
                    reports[drum]["hits rounded to the sixteenth"] += 1
            flam = False
    return out


def hand_hits(source, timeline, report):
    """A hand percussion part's hits, in steps, each a (start, end, letter)."""
    keys = HAND_KEYS[source.instrument]
    out = []
    for measure, start in timeline:
        for at, length, chord in sorted(source.chords.get(measure, []), key=lambda c: c[0]):
            if length == 0:
                report["grace notes left out"] += 1
                continue
            s = start + to_step(at)
            e = max(start + to_step(at + length), s + 1)
            roll = any(t.findtext("subtype", "").startswith(("r", "buzz")) for t in chord.findall("Tremolo"))
            for n in chord.findall("Note"):
                key = int(n.findtext("pitch"))
                hit = keys.get(key, next(iter(keys.values())))
                if roll and source.instrument in HAND_ROLL:
                    hit = HAND_ROLL[source.instrument]
                elif n.findtext("ghost") == "1":
                    hit = HAND_SOFT[source.instrument]
                out.append((s, e, hit))
                report[f"« {source.name} » key {key} -> {hit}"] += 1
            if finer(at, length):
                report["hits rounded to the sixteenth"] += 1
    return out


def merge_hits(hits, drum, report):
    """One hit per step: on the bass drum a kick and a cymbal (or a crash
    accessory) together make a crash (X), else the strongest wins, the
    drum's own hits before its accessories'."""
    by_step = {}
    for s, e, hit in hits:
        by_step.setdefault(s, []).append((hit, e))
    first = HITS[drum] + ["+" + a for a in ACCESSORY_HITS]
    notes = []
    for s in sorted(by_step):
        found = by_step[s]
        letters = {h for h, _ in found}
        if drum == "bass_drum" and letters & {"c", "+crash"} and letters & set("Bbm"):
            letters = {"X"}
        hit = min(letters, key=first.index)
        if len(found) > 1:
            report["hits on the same step merged"] += len(found) - 1
        end = max(e for _, e in found)
        if notes and notes[-1].end > s:
            notes[-1].end = s
        notes.append(Note(s, end, hit))
    return notes


def positional(events, measure, at_start=False):
    """The last of the (measure, offset, value) events, in the score's order,
    before `measure` (or at its very start too)."""
    value = None
    for m, at, v in events:
        if m < measure or (at_start and m == measure and at == 0):
            value = v
    return value


def dynamics_in_steps(events, timeline, report):
    """(step, dynamic) for a part: those of the score, where the played bar
    has them, and the one in force at each bar that is played again."""
    events = sorted(events, key=lambda e: (e[0], e[1]))
    out = []
    for measure, start in timeline:
        before = positional(events, measure)
        if before:
            out.append((start, before))
        for m, at, value in events:
            if m == measure:
                out.append((start + to_step(at), value))
    named = []
    for step, value in out:
        name = dynamic_name(value)
        if name is None:
            report[f"dynamic {value} left out"] += 1
        else:
            named.append((step, name))
    return named


def write_part(notes, bars, dynamics, drum):
    """The part in the mod's notation: '| bar | bar |', four bars a line."""
    lines = []
    line = []
    length = 4
    current = "mf"
    pending = sorted(dynamics, key=lambda d: d[0])
    notes = sorted(notes, key=lambda n: n.start)
    k = 0
    for number, (bar_start, steps) in enumerate(bars):
        end = bar_start + steps
        tokens = []
        pos = bar_start

        def emit(what, n, tie=False, carried=False):
            # The first length of a bar is written, the others when they change.
            nonlocal length, pos, current
            first = pos == bar_start
            if not carried:
                wanted = None
                while pending and pending[0][0] <= pos:
                    wanted = pending.pop(0)[1]
                if wanted and wanted != current:
                    tokens.append("@" + wanted)
                    current = wanted
            token = what if n == length and not first else f"{what}:{n}"
            tokens.append(token + ("~" if tie else ""))
            length = n
            pos += n

        while k < len(notes) and notes[k].end <= bar_start:
            k += 1
        j = k
        while j < len(notes) and notes[j].start < end:
            note = notes[j]
            s = max(note.start, bar_start)
            e = min(note.end, end)
            carried = note.start < bar_start
            if s > pos:
                emit("-", s - pos)
            if carried and drum and note.what != "z":
                emit("-", e - s)
            else:
                what = note.what if drum else key_name(note.what, note.spelling)
                tie = note.end > end and (not drum or note.what == "z")
                emit(what, e - s, tie, carried)
            j += 1
        if pos < end:
            emit("-", end - pos)
        line.append(" ".join(tokens))
        if len(line) == 4 or number == len(bars) - 1:
            text = " | ".join(line) + " |"
            lines.append(("| " if not lines else "") + text)
            line = []
    return "\n".join(lines)


def runs(values):
    """[[bar, value]] at each change, bars from 1."""
    out = []
    for n, v in enumerate(values):
        if not out or out[-1][1] != v:
            out.append([n + 1, v])
    return out


def toml_string(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def convert(path, tune_id=None, name=None, looping=False, choices=(), lowest=("sousaphone",), hits=(),
            accessories=False):
    """Returns (toml text, report lines)."""
    score = load_score(path)
    bars = read_bars(score)
    sources = read_sources(score)
    lines = []

    for choice in choices:
        who, _, instrument = choice.partition("=")
        instrument = instrument.strip()
        if instrument != "-" and instrument not in RANGES:
            raise SystemExit(f"--pupitre {choice}: unknown instrument (one of {', '.join(RANGES)})")
        who = who.strip()
        found = [s for s in sources if who.lower() in [n.lower() for n in s.names] or who == str(s.number)]
        if not found:
            raise SystemExit(f"--pupitre {choice}: no part named {who}")
        for s in found:
            s.instrument = None if instrument == "-" else instrument

    extra_hits = {}
    for h in hits:
        key, _, letter = h.partition("=")
        if letter != "-" and letter not in HITS["bass_drum"] + HITS["snare_drum"]:
            raise SystemExit(f"--frappe {h}: the hit is one of {BASS_HITS + SNARE_HITS}, or -")
        extra_hits[int(key)] = None if letter == "-" else letter

    def hits_for(source, key):
        if accessories and source.drums and source.instrument != "bass_drum" \
                and key in KIT_ACCESSORIES and key not in extra_hits:
            return "+" + KIT_ACCESSORIES[key]
        hit = extra_hits[key] if key in extra_hits else DRUM_HITS.get(key, "S" if source.drums else None)
        if source.instrument == "bass_drum" and hit is not None and hit not in BASS_HITS:
            hit = "B"  # a bass drum part plays its own drum
        if not source.drums:
            hit = "B" if source.instrument == "bass_drum" else "S"
        return hit

    order = unroll(bars)
    steps = []
    timeline = []
    at = 0
    odd_lengths = 0
    for i in order:
        n = bars[i].length * 16
        if n.denominator != 1:
            odd_lengths += 1
        n = max(1, round(n))
        timeline.append((i, at))
        steps.append(n)
        at += n
    bar_spans = list(zip([t for _, t in timeline], steps))

    # A bar plays at the tempo in force at its start: a change in mid-bar
    # waits for the next one.
    tempo_events = sorted((i, off, q) for i, b in enumerate(bars) for off, q in b.tempos)
    tempos = [positional(tempo_events, i, at_start=True) for i, _ in timeline]
    moved_tempos = sum(1 for i, _ in timeline for off, _ in bars[i].tempos if off > 0)
    first = next((q for q in tempos if q), None)
    if first is None:
        lines.append("no tempo in the score: 120 a minute")
        first = 120
    filled = []
    for q in tempos:
        filled.append(q if q else (filled[-1] if filled else first))
    clamped = [min(TEMPOS[1], max(TEMPOS[0], round(q))) for q in filled]
    if any(abs(c - q) >= 0.5 for c, q in zip(clamped, filled)):
        lines.append("tempo brought within 40 to 300 a minute")

    by_instrument = {}
    for s in sources:
        if s.instrument:
            by_instrument.setdefault(s.instrument, []).append(s)

    seconds = sum(n / 4 * 60 / t for n, t in zip(steps, clamped))
    lines.insert(0, f"{path}: {len(bars)} measures, {len(order)} bars played out, "
                    f"{int(seconds // 60)} min {round(seconds % 60):02d} s")
    if len(order) != len(bars):
        lines.append(f"repeats and jumps played out: measures {fold(order)}")
    if odd_lengths:
        lines.append(f"{odd_lengths} bars not a whole number of sixteenths, rounded")
    if moved_tempos:
        lines.append(f"{moved_tempos} tempo changes in mid-bar moved to the next bar")
    for s in sources:
        to = s.instrument or "left out"
        lines.append(f"part {s.number} « {s.name} » ({' / '.join(n for n in s.names if n)}) -> {to}")

    parts = {}
    drum_hits_by = {i: [] for i in RANGES if is_drum(i)}
    drum_dynamics = {i: [] for i in RANGES if is_drum(i)}
    reports = {i: Counter() for i in RANGES}
    for s in sources:
        if not s.instrument:
            continue
        if s.instrument in HAND:
            drum_hits_by[s.instrument] += hand_hits(s, timeline, reports[s.instrument])
            drum_dynamics[s.instrument].append((True, s))
        elif s.drums or is_drum(s.instrument):
            found = drum_hits(s, timeline, hits_for, reports)
            for drum, hs in found.items():
                drum_hits_by[drum] += hs
                if hs:
                    drum_dynamics[drum].append((s.instrument == drum, s))

    for instrument in RANGES:
        if instrument in HAND and instrument not in by_instrument:
            continue  # no part for it: it isn't written at all
        report = reports[instrument]
        if is_drum(instrument):
            notes = merge_hits(drum_hits_by[instrument], instrument, report)
            sources_here = sorted(drum_dynamics[instrument], key=lambda x: not x[0])
            chosen = next((s for _, s in sources_here if s.dynamics), None)
        else:
            here = by_instrument.get(instrument, [])
            here = [s for s in here if not s.drums]
            low = instrument in lowest
            notes = []
            for s in here:
                notes += pitched_notes(s, timeline, low, report)
            if len(here) > 1:
                report[f"{len(here)} parts merged"] += 1
            notes = one_at_a_time(notes, low, report)
            into_range(notes, instrument, report)
            chosen = next((s for s in here if s.dynamics), None)
        dynamics = []
        if chosen:
            dynamics = dynamics_in_steps(chosen.dynamics, timeline, report)
            if chosen.hairpins:
                report["crescendos and diminuendos left out"] += chosen.hairpins
        if not notes:
            parts[instrument] = ""
            lines.append(f"{instrument}: nothing to play")
            continue
        parts[instrument] = write_part(notes, bar_spans, dynamics, is_drum(instrument))
        played = Counter(n.what for n in notes)
        if is_drum(instrument):
            what = ", ".join(f"{h} {c}" for h, c in played.most_common())
        else:
            what = f"{key_name(min(played))} to {key_name(max(played))}"
        lines.append(f"{instrument}: {len(notes)} notes ({what})")
        for k, v in sorted(report.items()):
            lines.append(f"    {k}: {v}")

    tune_id = tune_id or re.sub(r"[^a-z0-9_]+", "_", Path(path).stem.lower()).strip("_")[:32]
    name = (name or score_title(score, path))[:40]
    out = [
        "format = 1",
        f"id = {toml_string(tune_id)}",
        f"name = {toml_string(name)}",
        f"looping = {'true' if looping else 'false'}",
        f"tempo = {runs(clamped)}",
        f"meter = {runs(steps)}",
        "",
        "[parts]",
    ]
    for instrument, part in parts.items():
        out.append(f'{instrument} = """\n{part}\n"""' if part else f'{instrument} = ""')
    return "\n".join(out) + "\n", lines


def fold(order):
    """1-5 9-12 5-8 for the measures played, numbered from 1."""
    spans = []
    for i in order:
        if spans and spans[-1][1] == i - 1:
            spans[-1][1] = i
        else:
            spans.append([i, i])
    return " ".join(f"{a + 1}-{b + 1}" if a != b else f"{a + 1}" for a, b in spans)


# --------------------------------------------------------------- checking


def read_key(what):
    """A note's MIDI key, as tunes.rs reads it, or None."""
    m = re.fullmatch(r"([A-G])([b#]?)(-?\d+)", what)
    if not m:
        return None
    key = 12 * (int(m[3]) + 1) + {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}[m[1]]
    key += {"b": -1, "#": 1, "": 0}[m[2]]
    return key if 0 <= key < 128 else None


def read_part(source, instrument, meter):
    """The notes of a part in format 1: (at, length, sound, dynamic), where
    sound is a MIDI key or a hit letter; and how many bars it has. Raises
    ValueError on the first thing wrong with it."""
    tokens = source.split()
    if not tokens:
        return [], 0
    if tokens[0] != "|" or tokens[-1] != "|":
        raise ValueError("a part starts and ends with |")
    notes = []
    at = bar_start = 0
    bar = 0
    length = 4
    tied = False
    dynamic = "mf"
    # Nothing since the last bar line: "| |" is one bar line.
    empty = True
    for token in tokens[1:]:
        if token == "|" and empty:
            continue
        empty = token == "|"
        if token == "|":
            want = steps_of(meter, bar + 1)
            if at - bar_start != want:
                raise ValueError(f"bar {bar + 1} has {at - bar_start} steps, not {want}")
            bar += 1
            if bar > MAX_BARS:
                raise ValueError(f"more than {MAX_BARS} bars")
            bar_start = at
            continue
        if token.startswith("@"):
            if token[1:] not in DYNAMICS:
                raise ValueError(f"bar {bar + 1}: unknown dynamic {token}")
            dynamic = token[1:]
            continue
        what, _, given = token.partition(":")
        ties = token.endswith("~")
        what = what.rstrip("~")
        if given:
            given = given.rstrip("~")
            if not given.isdigit() or not 1 <= int(given) <= MAX_LENGTH:
                raise ValueError(f"bar {bar + 1}: {token}: 1 to {MAX_LENGTH} steps")
            length = int(given)
        if what == "-":
            if tied:
                raise ValueError(f"bar {bar + 1}: {token}: a rest after a tie")
            if ties:
                raise ValueError(f"bar {bar + 1}: {token}: a tied rest")
        else:
            if is_drum(instrument):
                if what.startswith("+"):
                    if instrument not in ("snare_drum", "bass_drum") or what[1:] not in ACCESSORY_HITS:
                        raise ValueError(f"bar {bar + 1}: {token}: not an accessory of the {instrument}")
                elif what not in HITS[instrument]:
                    raise ValueError(f"bar {bar + 1}: {token}: not a hit of the {instrument}")
                sound = what
            else:
                sound = read_key(what)
                if sound is None:
                    raise ValueError(f"bar {bar + 1}: bad note {token}")
                low, high = RANGES[instrument]
                if not low <= sound <= high:
                    raise ValueError(f"bar {bar + 1}: {token} is out of the {instrument}'s range")
            if tied:
                if notes[-1][2] != sound:
                    raise ValueError(f"bar {bar + 1}: {token}: tied to another note")
                notes[-1][1] += length
            else:
                notes.append([at, length, sound, dynamic])
        tied = ties
        at += length
    if tied:
        raise ValueError("the part ends on a tie")
    if at != bar_start:
        raise ValueError(f"notes after the last |")
    if len(notes) > MAX_NOTES:
        raise ValueError(f"{len(notes)} notes, more than {MAX_NOTES}")
    return notes, bar


def steps_of(meter, bar):
    steps = None
    for b, n in meter:
        if b <= bar:
            steps = n
    return steps


def changes(value, what, bars, low, high):
    if not isinstance(value, list) or not value:
        raise ValueError(f"{what}: a list of [bar, value]")
    last = 0
    for item in value:
        if not (isinstance(item, list) and len(item) == 2 and all(type(x) is int for x in item)):
            raise ValueError(f"{what}: {item} is not [bar, value]")
        b, v = item
        if b <= last:
            raise ValueError(f"{what}: bars in order, from 1")
        if not low <= v <= high:
            raise ValueError(f"{what}: {v} is not within {low} to {high}")
        last = b
    if value[0][0] != 1:
        raise ValueError(f"{what}: starts at bar 1")
    if len(value) > MAX_CHANGES:
        raise ValueError(f"{what}: at most {MAX_CHANGES} changes")
    if bars and last > bars:
        raise ValueError(f"{what}: bar {last}, after the end")


def check(path):
    """Checks a tune file; returns the problems found (none if it is good),
    and the tune read."""
    data = Path(path).read_bytes()
    if len(data) > MAX_BYTES:
        return [f"{len(data)} bytes, more than {MAX_BYTES}"], None
    try:
        tune = tomllib.loads(data.decode("utf-8"))
    except (UnicodeDecodeError, tomllib.TOMLDecodeError) as e:
        return [f"not TOML: {e}"], None
    problems = []
    if tune.get("format") != 1:
        problems.append("format = 1 is missing")
    if not isinstance(tune.get("id"), str) or not re.fullmatch(r"[a-z0-9_]{1,32}", tune["id"]):
        problems.append("id: 1 to 32 of a-z, 0-9 and _")
    name = tune.get("name")
    controls = isinstance(name, str) and any(ord(c) < 32 or 127 <= ord(c) < 160 for c in name)
    if not isinstance(name, str) or not 0 < len(name) <= 40 or controls:
        problems.append("name: 1 to 40 characters")
    if not isinstance(tune.get("looping"), bool):
        problems.append("looping: true or false")
    for key in tune:
        if key not in ("format", "id", "name", "looping", "tempo", "meter", "parts"):
            problems.append(f"unknown key {key}")
    parts = tune.get("parts", {})
    if not isinstance(parts, dict):
        return problems + ["[parts] is not a table"], tune
    meter = tune.get("meter")
    try:
        changes(meter, "meter", None, *METERS)
    except ValueError as e:
        return problems + [str(e)], tune
    counts = {}
    for instrument, source in parts.items():
        if instrument not in RANGES:
            problems.append(f"unknown instrument {instrument}")
            continue
        if not isinstance(source, str):
            problems.append(f"{instrument}: not a string")
            continue
        try:
            _, counts[instrument] = read_part(source, instrument, meter)
        except ValueError as e:
            problems.append(f"{instrument}: {e}")
    bars = max(counts.values(), default=0)
    if not bars and not problems:
        problems.append("no part has any bar")
    for instrument, n in counts.items():
        if n and n != bars:
            problems.append(f"{instrument}: {n} bars, the longest part has {bars}")
    for what, (low, high) in (("tempo", TEMPOS), ("meter", METERS)):
        try:
            changes(tune.get(what), what, bars, low, high)
        except ValueError as e:
            problems.append(str(e))
    return problems, tune


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("partition", nargs="?", help=".mscz or .mscx")
    p.add_argument("-o", "--sortie", help="the tune file to write (else on stdout)")
    p.add_argument("--id", help="the tune's id (a-z, 0-9, _)")
    p.add_argument("--nom", help="its name, in French")
    p.add_argument("--boucle", action="store_true", help="it starts over at the end")
    p.add_argument("--pupitre", action="append", default=[], metavar="NOM=INSTRUMENT",
                   help="plays the part NOM (or its number) on INSTRUMENT, - to leave it out")
    p.add_argument("--grave", default="sousaphone", metavar="INSTRUMENTS",
                   help="instruments keeping a chord's lowest note (comma-separated)")
    p.add_argument("--frappe", action="append", default=[], metavar="TOUCHE=FRAPPE",
                   help="General MIDI drum key and the hit it becomes (51=c), - to leave it out")
    p.add_argument("--accessoires", action="store_true",
                   help="the drum set's cymbals, hi-hats and the like as accessory hits (+ride, +crash...)")
    p.add_argument("--verifier", metavar="FICHIER", help="checks a tune file and stops")
    args = p.parse_args()

    if args.verifier:
        problems, _ = check(args.verifier)
        for problem in problems:
            print(f"{args.verifier}: {problem}")
        if not problems:
            print(f"{args.verifier}: ok")
        sys.exit(1 if problems else 0)
    if not args.partition:
        p.error("a score, or --verifier")
    text, report = convert(args.partition, args.id, args.nom, args.boucle, args.pupitre,
                           [x.strip() for x in args.grave.split(",") if x.strip()], args.frappe,
                           args.accessoires)
    if args.sortie:
        Path(args.sortie).write_text(text)
        problems, _ = check(args.sortie)
        report += [f"check: {x}" for x in problems] or ["check: ok"]
    else:
        sys.stdout.write(text)
    print("\n".join(report), file=sys.stderr if not args.sortie else sys.stdout)


if __name__ == "__main__":
    main()
