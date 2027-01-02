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
  names (--pupitre "Name=instrument" to choose, "Name=-" to leave it out;
  --mesures "Name=1-16,33-40" takes only those measures of it, --transposer
  "Name=-12" moves it). Mallets (marimba, vibraphone, xylophone,
  glockenspiel...) go to the marimba, the bass clarinet to the baritone sax
  (the nearest range), the horns to the mellophone;
- several parts on the same instrument (Trumpet 1, Trumpet 2) are numbered
  parts of the tune, trumpet, trumpet_2..., in the score's order: in game the
  players with that instrument take them in turn. --pupitre "Name=trumpet_2"
  chooses the number ("Name=trumpet" takes the first one free; parts given
  the same number are merged). The drums are merged into one snare drum and
  one bass drum unless a part is given its number (snare_drum_2: all its
  hits on that drum);
- repeats, voltas, D.C., D.S., coda and fine are played out;
- a chord keeps its highest note, its lowest on the instruments of
  --grave (sousaphone by default); voices that overlap are cut short. The
  marimba keeps its chords (its four mallets): the notes starting together,
  voices too, are a chord of up to four notes, the highest kept;
  --diviser "Name=2" plays a part divided (chords or voices) on that many
  numbered parts instead: the highest note sounding to the first, the
  lowest to the last, a note alone to all of them;
- the tune's steps are as fine as the score needs: grid = 4 (sixteenths),
  6, 8, 12, 16 or 24 steps a quarter note, the coarsest that places every
  note (--grille to choose it); the tempo stays in quarter notes and a bar is
  so many steps of the grid. Notes are brought into the instrument's range
  by whole octaves;
- the swing of the score (staff and system texts, the style) moves the
  off-beat notes as MuseScore plays them, on the nearest step of the grid
  (a swing that falls between its steps picks a finer grid);
- when the steps are finer than a sixteenth, a grace note takes a
  thirty-second (or a step, if that is longer): an acciaccatura just before
  its note, as MuseScore plays it, the others the start of it; and a
  glissando that MuseScore plays is a chromatic run, a step a note, at the
  end of its first note;
- --staccato plays staccato notes half as long; mallets played on another
  instrument than the marimba play their notes a sixteenth long at most
  (the marimba's notes ring out by themselves: written lengths are kept);
- drums: each General MIDI key becomes a hit (--frappe 51=c to change
  one); the kicks and the cymbals go to the bass drum, the rest to the
  snare drum. A key the part names otherwise than General MIDI (marching
  kits: rim shot, rim click, buzz, Drum 1-5, Bass Drum 1-5...) goes by its
  name; a cymbals part plays the bass drum's cymbal. With --accessoires,
  the drum set's cymbals, hi-hats, cowbell, wood blocks, tambourine and
  agogo become hits on the drums' accessories (+ride, +crash,
  +charleston...) beside the drums' own hits;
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
from collections import Counter, defaultdict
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
    "tenor_sax": (34, 83),
    "baritone_sax": (34, 83),
    "mellophone": (46, 95),
    "flute": (58, 107),
    "clarinet": (46, 95),
    "marimba": (46, 95),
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

# Pitched percussions: the marimba plays them.
MALLETS = ["pitched-percussion", "marimba", "xylophone", "vibraphone", "glockenspiel", "celesta",
           "crotales", "tubular", "chimes", "steel drum", "steel pan"]

# Words in a part's instrument id, else in its names, and the instrument it
# goes to (None: none): the first match wins, so the longer names come
# before the words they hold ("baritone sax" before "baritone", "bass
# clarinet" before "clarinet"). A word between spaces is a whole word; "-"
# and "." in the ids count as spaces (wind.reed.saxophone.tenor).
NAMES = [
    ("marimba", MALLETS),
    ("tambourine", ["tambourine", "tambourin", "pandeiro"]),
    ("maracas", ["maracas", "shaker"]),
    ("triangle", ["triangle"]),
    ("claves", ["claves"]),
    ("guiro", ["guiro", "güiro"]),
    ("bass_drum", ["bass drum", "bass-drum", "bassdrum", "grosse caisse", "g.c.", "cymbal", "piatti"]),
    ("snare_drum", ["snare", "caisse claire", "drum", "batterie", "percussion"]),
    # The saxhorns are horns, not saxophones.
    ("euphonium", ["baritone horn", "baritone saxhorn", "saxhorn baryton", "bass saxhorn", "saxhorn basse"]),
    ("mellophone", ["saxhorn"]),
    # The bass and contrabass clarinets have the baritone sax's range.
    ("baritone_sax", ["baritone sax", "saxophone baritone", "bari sax", "sax baryton", "saxophone baryton",
                      "bass sax", "saxophone bass", "bass clarinet", "clarinet bass", "clarinette basse",
                      "contra alto clarinet", "clarinette contrebasse"]),
    ("tenor_sax", ["tenor sax", "saxophone tenor", "sax ténor", "saxophone ténor"]),
    ("alto_sax", ["sax"]),
    ("clarinet", ["clarinet", "clarinette", "basset"]),
    ("trumpet", ["piccolo trumpet", "trompette piccolo"]),
    ("flute", ["flute", "flûte", "piccolo", "fife", "fifre"]),
    ("sousaphone", ["sousaphone", "souba", "tuba", "helicon", "contrebasse"]),
    ("euphonium", ["euphonium", "baritone", "baryton", "basse"]),
    ("trombone", ["trombone"]),
    ("trumpet", ["trumpet", "trompette", "cornet", "bugle", "flugel", "flügel"]),
    (None, ["english horn", "cor anglais"]),
    ("mellophone", ["mellophone", "horn", " cor "]),
]
# A cymbals part (crash cymbals, as in a marching band): its hits are the
# bass drum's cymbal.
CYMBALS = ["cymbal", "cymbale", "piatti"]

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
# The General MIDI names of the keys above: a key a part names as something
# else (a marching kit's rim shot on 52) goes by its name instead.
GM_NAMES = {
    35: "acoustic bass drum", 36: "bass drum 1", 37: "side stick", 38: "acoustic snare",
    39: "hand clap", 40: "electric snare", 41: "low floor tom", 42: "closed hi-hat",
    43: "high floor tom", 44: "pedal hi-hat", 45: "low tom", 46: "open hi-hat",
    47: "low-mid tom", 48: "hi-mid tom", 49: "crash cymbal 1", 50: "high tom",
    51: "ride cymbal 1", 52: "chinese cymbal", 53: "ride bell", 54: "tambourine",
    55: "splash cymbal", 56: "cowbell", 57: "crash cymbal 2", 59: "ride cymbal 2",
    67: "high agogo", 68: "low agogo", 76: "hi wood block", 77: "low wood block",
}
# Words in a key's name, the first found wins: its hit (None: silent, as
# the "visual" strokes of marching kits) and its accessory with --accessoires.
NAMED_HITS = [
    (["visual"], None, None),
    (["rim shot", "rimshot", "stick shot"], "R", None),
    (["rim click", "rim knock", "cross stick", "cross-stick", "side stick", "stick click", "rim",
      "shell"], "k", None),
    (["hi-hat", "hi hat", "hihat", "high hat", "charleston"], "k", "charleston"),  # open: _ouvert
    (["ride"], "k", "ride"),
    (["splash"], "c", "splash"),
    (["crash", "cymbal", "smash", "sizzle", "zing", "choke"], "c", "crash"),
    (["bass drum", "kick", "grosse caisse"], "B", None),
    (["buzz", "roll"], "z", None),
    (["snare", "drum", "tom", "spock", "tenor", "caisse"], "S", None),
]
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
GRACES_AFTER = {"grace8after", "grace16after", "grace32after"}
NOTE_NAMES = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"]

# The mod's limits (both/instruments/src/tunes.rs and tunefile.rs).
MAX_NOTES = 20_000
MAX_CHORD = 4
MAX_BARS = 2_000
MAX_BYTES = 256 * 1024
MAX_LENGTH = 1024
MAX_CHANGES = 256
TEMPOS = (40, 300)
# The grids (steps a quarter note) and the longest bar, in quarter notes.
GRIDS = (4, 6, 8, 12, 16, 24)
METER_QUARTERS = 16
# Numbered parts: trumpet, trumpet_2... trumpet_8.
MAX_SEATS = 8


def is_drum(instrument):
    return RANGES[instrument] is None


def part_name(key):
    """(instrument, number) for a part's key, trumpet (1) or trumpet_2; None
    when it isn't one."""
    if key in RANGES:
        return key, 1
    base, _, n = key.rpartition("_")
    if base in RANGES and n.isdigit() and str(int(n)) == n and 1 <= int(n) <= MAX_SEATS:
        return base, int(n)
    return None


def part_key(instrument, n):
    return instrument if n == 1 else f"{instrument}_{n}"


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
    if score.find("Staff/Measure") is not None and score.find("Staff/Measure/voice") is None:
        raise SystemExit(f"{path}: MuseScore 2 or older: open it in a newer one and save it first")
    # The latest MuseScore 4 doesn't number the parts' staves: they are in the
    # score's order.
    for n, staff in enumerate(score.findall("Part/Staff"), 1):
        staff.set("id", staff.get("id") or str(n))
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
        self.swings = []  # (offset, staff id or None for all, swing or None)


def named_hit(name):
    """The hit and accessory a drum key's name says (NAMED_HITS), or None."""
    for words, hit, accessory in NAMED_HITS:
        if any(w in name for w in words):
            if accessory == "charleston" and ("open" in name or "ouvert" in name):
                accessory = "charleston_ouvert"
            return hit, accessory
    return None


def swing_of(unit, ratio):
    """(unit, ratio) from a <swing> or the style's: the unit in whole notes,
    the ratio in percent; None for straight."""
    unit = {"eighth": Fraction(1, 8), "16th": Fraction(1, 16)}.get(unit or "")
    ratio = int(ratio or 50)
    return (unit, ratio) if unit and ratio != 50 else None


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
                    elif e.tag in ("StaffText", "SystemText") and e.find("swing") is not None:
                        sw = e.find("swing")
                        who = None if e.tag == "SystemText" else staff.get("id")
                        bar.swings.append((at, who, swing_of(sw.get("unit"), sw.get("ratio"))))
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
        words = " ".join([self.ids] + self.names).lower()
        self.cymbals = self.drums and any(w in words for w in CYMBALS)
        self.mallets = any(w in words for w in MALLETS)
        self.seat = None  # its part's number, 1 to 8 (None: the first free)
        self.divided = 1  # with --diviser, how many parts it is shared out to
        self.parts = []  # the keys of its parts: trumpet, trumpet_2...
        # The drum set's own names for its keys.
        self.drum_names = {int(d.get("pitch")): clean(d.findtext("name")).lower()
                           for d in instrument.findall("Drum") if d.get("pitch")}
        self.chords = {}  # measure -> [Event]
        self.dynamics = []  # (measure, offset, dynamic)
        self.hairpins = 0
        self.measures = None  # with --mesures, the measures taken (from 0)
        self.transpose = 0
        self.graces_after = 0


class Event:
    """A chord of a part: where it is in its measure and how long it is (in
    whole notes), the grace notes before it, and how long the chords or
    rests before and after it in its voice are (None at the ends)."""

    def __init__(self, at, length, chord, graces, before):
        self.at = at
        self.length = length
        self.chord = chord
        self.graces = graces
        self.before = before
        self.after = None


def text(element):
    return "".join(element.itertext()) if element is not None else ""


def clean(name):
    return " ".join((name or "").split())


def guess(ids, names):
    for texts in ([ids], names):
        texts = [f" {t.lower()} " for t in texts]
        texts += [re.sub(r"[-._]", " ", t) for t in texts]
        for instrument, words in NAMES:
            if any(w in t for t in texts for w in words):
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
                    graces = []
                    last = None  # the last Event of the voice
                    before = None  # the length of the last chord or rest
                    for at, e, length in walk(voice):
                        if e.tag == "Chord" and length == 0:
                            if any(c.tag in GRACES_AFTER for c in e):
                                source.graces_after += 1
                            else:
                                graces.append(e)
                        elif e.tag in ("Chord", "Rest"):
                            if last is not None and last.after is None:
                                last.after = length
                            if e.tag == "Chord":
                                last = Event(at, length, e, graces, before)
                                source.chords.setdefault(i, []).append(last)
                            graces = []
                            before = length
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
        self.below = []  # a chord's other notes, (key, spelling), highest first


class Grid:
    """Where the chords of the score fall in the tune: in steps of a
    `per_quarter`-th of a quarter note, the swing in force moving the
    off-beat notes as MuseScore plays them."""

    def __init__(self, per_quarter=4, swings=(), swing=None, staccato=False):
        self.per_quarter = per_quarter
        # (measure, offset, staff id or None for all, swing), in order.
        self.swings = sorted(swings, key=lambda x: (x[0], x[1]))
        self.swing = swing  # the style's, before any text
        self.staccato = staccato

    def step(self, x):
        """Whole notes to the nearest step, half up."""
        return int(x * 4 * self.per_quarter + Fraction(1, 2))

    def finer(self, *xs):
        """Whether any of these lengths falls between two steps."""
        return any((x * 4 * self.per_quarter).denominator != 1 for x in xs)

    def name(self):
        return {4: "the sixteenth", 6: "the sixteenth triplet", 8: "the thirty-second",
                12: "the thirty-second triplet", 16: "the sixty-fourth",
                24: "the sixty-fourth triplet"}[self.per_quarter]

    def swing_at(self, staves, measure, at):
        """The swing in force on these staves at that point of a measure."""
        swing = self.swing
        for m, offset, staff, value in self.swings:
            if (m, offset) > (measure, at):
                break
            if staff is None or staff in staves:
                swing = value
        return swing

    def times(self, source, measure, event):
        """The event's start and end in its measure, in whole notes, as
        MuseScore plays them; and whether the start is swung."""
        at, end = event.at, event.at + event.length
        swing = self.swing_at(source.staves, measure, at)
        swung = False
        if swing:
            # As MuseScore: a note on the off-beat of the unit is late, one
            # ending there lasts as much longer; not when it or the one
            # before (after) it is shorter than the unit.
            unit, ratio = swing
            late = 2 * unit * Fraction(ratio - 50, 100)
            if event.length >= unit:
                if at % (2 * unit) == unit and (event.before is None or event.before >= unit):
                    at += late
                    swung = True
                if end % (2 * unit) == unit and (event.after is None or event.after >= unit):
                    end += late
        return at, end, swung

    def place(self, source, measure, start, event, report):
        """The event's start and end in steps, `start` the step its measure
        starts at."""
        at, end, swung = self.times(source, measure, event)
        s = start + self.step(at)
        e = max(start + self.step(end), s + 1)
        if swung and not self.finer(event.at) and self.step(at) == self.step(event.at):
            report["swung notes played straight (a finer --grille keeps them)"] += 1
        elif any(x == straight and self.finer(x) for x, straight in ((at, event.at), (end, event.at + event.length))):
            report[f"notes rounded to {self.name()}"] += 1
        return s, e


def is_staccato(chord):
    return any("staccat" in a.findtext("subtype", "").lower() for a in chord.findall("Articulation"))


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


def sounding(chord):
    """The chord's notes but the silent ones (MuseScore's "Play" off)."""
    return [n for n in chord.findall("Note") if n.findtext("play") != "0"]


def pitched_notes(source, timeline, lowest, grid, report, every=False):
    """The source's notes, tied notes joined, in steps: one a chord, or with
    `every` all of them."""
    notes = []
    tied = {}
    sliding = None  # the note a glissando starts from

    def top(chord):
        keys = [(int(n.findtext("pitch")) + source.transpose, ties_on(n), spelling(n.findtext("tpc")), n)
                for n in sounding(chord)]
        return keys, (min if lowest else max)(keys, key=lambda x: x[0])

    for measure, start in timeline:
        if source.measures is not None and measure not in source.measures:
            continue
        for event in sorted(source.chords.get(measure, []), key=lambda c: c.at):
            if not sounding(event.chord):
                continue
            keys, chosen = top(event.chord)
            if len(keys) > 1 and not every:
                report["chords reduced to one note"] += 1
            played = keys if every else [chosen]
            held_over = any(ties for _, ties, _, _ in played)
            s, e = grid.place(source, measure, start, event, report)
            graces = event.graces
            fine = grid.per_quarter > 4
            if graces and fine:
                # A thirty-second each (a step if the grid is coarser): an
                # acciaccatura just before the beat, as MuseScore plays it,
                # the others on the beat.
                width = max(1, grid.per_quarter // 8)
                taken = width * len(graces)
                before = all(any(c.tag == "acciaccatura" for c in g) for g in graces)
                if before and s - taken >= 0:
                    at = s - taken
                elif e - s > taken:
                    at = s
                    s += taken
                else:
                    at = None
                if at is None:
                    report["grace notes left out"] += len(graces)
                else:
                    for n, grace in enumerate(graces):
                        _, (g, _, g_spelled, _) = top(grace)
                        notes.append(Note(at + n * width, at + (n + 1) * width, g, g_spelled))
                    report["grace notes played on a step"] += len(graces)
            elif graces:
                report["grace notes left out"] += len(graces)
            if grid.staccato and not held_over and is_staccato(event.chord):
                e = s + max(1, (e - s) // 2)
                report["staccato notes played half as long"] += 1
            elif source.mallets and source.instrument != "marimba" and not held_over \
                    and e - s > max(1, grid.per_quarter // 4):
                # A struck bar rings short: not held on a wind instrument.
                e = s + max(1, grid.per_quarter // 4)
                report["mallet notes played a sixteenth long"] += 1
            gliding = None
            for key, ties, spelled, element in played:
                held = tied.pop(key, None)
                if held is not None and held.end == s:
                    held.end = e
                    note = held
                else:
                    note = Note(s, e, key, spelled)
                    if sliding is not None:
                        slide(sliding, note, notes, report)
                        sliding = None
                    notes.append(note)
                if glissando(element):
                    if fine:
                        gliding = note
                    else:
                        report["glissandos left out"] += 1
                if ties:
                    tied[key] = note
            sliding = gliding
    if source.graces_after:
        report["grace notes after a note left out"] += source.graces_after
    return notes


def glissando(note):
    """Whether a glissando that MuseScore plays starts from this <Note>."""
    for spanner in note.findall("Spanner"):
        g = spanner.find("Glissando")
        if spanner.get("type") == "Glissando" and g is not None and g.findtext("play", "1") != "0":
            return True
    return False


def slide(first, last, notes, report):
    """A glissando from `first` to `last`: the notes between, chromatic, a
    step each, at the end of `first` and in at most half of it."""
    between = list(range(first.what, last.what, 1 if last.what > first.what else -1))[1:]
    room = (first.end - first.start) // 2
    if not between or not room:
        report["glissandos left out"] += 1
        return
    if len(between) > room:
        between = [between[i * len(between) // room] for i in range(room)]
    at = first.end - len(between)
    first.end = at
    for n, key in enumerate(between):
        notes.append(Note(at + n, at + n + 1, key))
    report["glissandos played as chromatic runs"] += 1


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


def as_chords(notes, report):
    """The marimba's chords: the notes starting on the same step are one
    chord, its highest note and the others `below`, at most MAX_CHORD of them
    (the highest kept); a chord still sounding when the next starts is cut
    short."""
    by_start = defaultdict(list)
    for note in notes:
        by_start[note.start].append(note)
    out = []
    for start in sorted(by_start):
        kept = []
        for note in sorted(by_start[start], key=lambda n: -n.what):
            if any(n.what == note.what for n in kept):
                report["notes doubled in a chord left out"] += 1
            else:
                kept.append(note)
        if len(kept) > MAX_CHORD:
            report[f"notes of chords of more than {MAX_CHORD} left out (the highest kept)"] += len(kept) - MAX_CHORD
            kept = kept[:MAX_CHORD]
        if len(kept) > 1:
            report["chords"] += 1
        chord = Note(start, max(n.end for n in kept), kept[0].what, kept[0].spelling)
        chord.below = [(n.what, n.spelling) for n in kept[1:]]
        if out and out[-1].end > start:
            out[-1].end = start
            report["notes cut short by the next one"] += 1
        out.append(chord)
    return out


def divide(notes, count, report):
    """Shares a part's notes (chords, voices) out to `count` parts: of the
    notes sounding when one starts, highest first, the first parts take one
    each by rank and the last part the lowest; when fewer sound than there
    are parts, the lowest is doubled. Returns the parts' notes."""
    parts = [[] for _ in range(count)]
    notes = sorted(notes, key=lambda n: n.start)
    sounding = []
    i = 0
    while i < len(notes):
        start = notes[i].start
        new = []
        while i < len(notes) and notes[i].start == start:
            new.append(notes[i])
            i += 1
        sounding = sorted([n for n in sounding if n.end > start] + new, key=lambda n: -n.what)
        last = len(sounding) - 1
        taken = Counter()
        for p in range(count):
            note = sounding[min(p, last) if p < count - 1 else last]
            if any(note is n for n in new):
                parts[p].append(Note(note.start, note.end, note.what, note.spelling))
                taken[id(note)] += 1
        for note in new:
            if not taken[id(note)]:
                report["notes left out of the divided parts"] += 1
            elif taken[id(note)] > 1:
                report["notes played by several of the divided parts"] += 1
    return parts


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


def drum_hits(source, timeline, hits_for, grid, reports):
    """The source's hits: {"snare_drum": [...], "bass_drum": [...]}, in steps,
    each a (start, end, letter), or all on its own part when it is numbered
    (snare_drum_2); what was changed goes in the report of the part it lands
    on."""
    own = source.parts[0] if is_drum(source.instrument) and source.seat > 1 else None
    out = {own or "snare_drum": []}
    for measure, start in timeline:
        if source.measures is not None and measure not in source.measures:
            continue
        for event in sorted(source.chords.get(measure, []), key=lambda c: c.at):
            chord = event.chord
            placed = Counter()
            s, e = grid.place(source, measure, start, event, placed)
            flam = bool(event.graces)
            accent = any(re.search("accent|marcato", a.findtext("subtype", ""), re.I)
                         for a in chord.findall("Articulation"))
            roll = any(t.findtext("subtype", "").startswith(("r", "buzz")) for t in chord.findall("Tremolo"))
            drums = set()
            for n in sounding(chord):
                key = int(n.findtext("pitch"))
                hit = hits_for(source, key)
                if hit is None:
                    reports[own or "snare_drum"][f"« {source.name} » key {key} left out"] += 1
                    continue
                ghost = n.findtext("ghost") == "1"
                if hit == "S":
                    hit = "z" if roll else "f" if flam else "A" if accent else "g" if ghost else "S"
                elif hit == "B" and ghost:
                    hit = "b"
                if own:
                    drum = own
                elif hit.startswith("+"):
                    drum = "bass_drum" if hit[1:] in ON_BASS_DRUM else "snare_drum"
                else:
                    drum = "bass_drum" if hit in BASS_HITS else "snare_drum"
                out.setdefault(drum, []).append((s, e, hit))
                reports[drum][f"« {source.name} » key {key} -> {hit}"] += 1
                drums.add(drum)
            for drum in drums:
                reports[drum].update({k.replace("notes", "hits"): v for k, v in placed.items()})
    return out


def hand_hits(source, timeline, grid, report):
    """A hand percussion part's hits, in steps, each a (start, end, letter)."""
    keys = HAND_KEYS[source.instrument]
    out = []
    for measure, start in timeline:
        if source.measures is not None and measure not in source.measures:
            continue
        for event in sorted(source.chords.get(measure, []), key=lambda c: c.at):
            chord = event.chord
            if event.graces:
                report["grace notes left out"] += len(event.graces)
            s, e = grid.place(source, measure, start, event, report)
            roll = any(t.findtext("subtype", "").startswith(("r", "buzz")) for t in chord.findall("Tremolo"))
            for n in sounding(chord):
                key = int(n.findtext("pitch"))
                hit = keys.get(key, next(iter(keys.values())))
                if roll and source.instrument in HAND_ROLL:
                    hit = HAND_ROLL[source.instrument]
                elif n.findtext("ghost") == "1":
                    hit = HAND_SOFT[source.instrument]
                out.append((s, e, hit))
                report[f"« {source.name} » key {key} -> {hit}"] += 1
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


def dynamics_in_steps(events, timeline, grid, report):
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
                out.append((start + grid.step(at), value))
    named = []
    for step, value in out:
        name = dynamic_name(value)
        if name is None:
            report[f"dynamic {value} left out"] += 1
        else:
            named.append((step, name))
    return named


def write_part(notes, bars, dynamics, drum):
    """The part in the mod's notation: '| bar | bar |', four bars a line.
    `bars` are (start, steps)."""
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
            pos += n
            token = what if n == length and not first else f"{what}:{n}"
            tokens.append(token + ("~" if tie else ""))
            length = n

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
                if drum:
                    what = note.what
                elif note.below:
                    keys = [(note.what, note.spelling)] + note.below
                    what = "[" + " ".join(key_name(k, sp) for k, sp in reversed(keys)) + "]"
                else:
                    what = key_name(note.what, note.spelling)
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


def coarsest_grid(grid, sources, order, bars):
    """The coarsest of GRIDS that places every note of these sources (and
    every bar line): on a step, or within a quarter of a step when swung;
    the finest when none does."""
    measures = set(order)
    exact = {bars[i].length for i in measures}
    swung = set()
    for s in sources:
        for measure in measures:
            if s.measures is not None and measure not in s.measures:
                continue
            for event in s.chords.get(measure, []):
                at, end, _ = grid.times(s, measure, event)
                for x, straight in ((at, event.at), (end, event.at + event.length)):
                    (exact if x == straight else swung).add(x)
    for g in GRIDS:
        if all((x * 4 * g).denominator == 1 for x in exact) \
                and all(abs(x * 4 * g - round(x * 4 * g)) <= Fraction(1, 4) for x in swung):
            return g
    return GRIDS[-1]


def number_parts(sources):
    """Gives each played source the keys of its parts: a pitched
    instrument's parts take the first numbers free, in the score's order; a
    percussion's go to its first part unless numbered. Returns the sources
    that found no number free (merged into the last ones)."""
    used = {}
    for s in sources:
        if s.instrument and s.seat:
            used.setdefault(s.instrument, set()).update(range(s.seat, s.seat + s.divided))
    full = []
    for s in sources:
        if not s.instrument:
            continue
        if s.seat is None and (s.drums or is_drum(s.instrument)):
            s.seat = 1
        elif s.seat is None:
            taken = used.setdefault(s.instrument, set())
            s.seat = next((n for n in range(1, MAX_SEATS - s.divided + 2)
                           if not taken & set(range(n, n + s.divided))), None)
            if s.seat is None:
                s.seat = MAX_SEATS - s.divided + 1
                full.append(s)
            taken.update(range(s.seat, s.seat + s.divided))
        s.parts = [part_key(s.instrument, n) for n in range(s.seat, s.seat + s.divided)]
    return full


def convert(path, tune_id=None, name=None, looping=False, choices=(), lowest=("sousaphone",), hits=(),
            accessories=False, per_quarter=None, staccato=False, measures=(), transposes=(), divisions=()):
    """Returns (toml text, report lines). `per_quarter` is the grid, the
    steps a quarter note (None: the coarsest that places every note)."""
    score = load_score(path)
    bars = read_bars(score)
    sources = read_sources(score)
    lines = []

    def find(option, who):
        who = who.strip()
        found = [s for s in sources if who.lower() in [n.lower() for n in s.names] or who == str(s.number)]
        if not found:
            raise SystemExit(f"{option}: no part named {who}")
        return found

    for choice in choices:
        who, _, chosen = choice.partition("=")
        chosen = chosen.strip()
        found = part_name(chosen)
        if chosen != "-" and found is None:
            raise SystemExit(f"--pupitre {choice}: unknown instrument (one of {', '.join(RANGES)}, "
                             f"or a numbered part, as trumpet_2, up to _{MAX_SEATS})")
        for s in find(f"--pupitre {choice}", who):
            s.instrument = found[0] if found else None
            # trumpet: the first part free; trumpet_1, trumpet_2: that one.
            s.seat = found[1] if found and chosen != found[0] else None
    for choice in measures:
        who, _, spans = choice.rpartition("=")
        taken = set()
        for span in spans.split(","):
            a, _, b = span.strip().partition("-")
            if not a.isdigit() or (b and not b.isdigit()):
                raise SystemExit(f"--mesures {choice}: measures as 1-16,33-40")
            taken.update(range(int(a) - 1, int(b or a)))
        for s in find(f"--mesures {choice}", who):
            s.measures = taken
    for choice in transposes:
        who, _, by = choice.rpartition("=")
        try:
            by = int(by)
        except ValueError:
            raise SystemExit(f"--transposer {choice}: semitones, as -12")
        for s in find(f"--transposer {choice}", who):
            s.transpose = by
    for choice in divisions:
        who, _, count = choice.rpartition("=")
        if not count.strip().isdigit() or not 2 <= int(count) <= MAX_SEATS:
            raise SystemExit(f"--diviser {choice}: 2 to {MAX_SEATS} parts, as Name=2")
        for s in find(f"--diviser {choice}", who):
            s.divided = int(count)
    for s in sources:
        if s.instrument and s.divided > 1 and (s.drums or is_drum(s.instrument)):
            raise SystemExit(f"--diviser: « {s.name} » plays a percussion")
        if s.instrument and s.seat and s.seat + s.divided - 1 > MAX_SEATS:
            raise SystemExit(f"« {s.name} »: {s.divided} parts from {part_key(s.instrument, s.seat)} "
                             f"go past {s.instrument}_{MAX_SEATS}")
    full = number_parts(sources)

    extra_hits = {}
    for h in hits:
        key, _, letter = h.partition("=")
        if letter != "-" and letter not in HITS["bass_drum"] + HITS["snare_drum"]:
            raise SystemExit(f"--frappe {h}: the hit is one of {BASS_HITS + SNARE_HITS}, or -")
        extra_hits[int(key)] = None if letter == "-" else letter

    def hits_for(source, key):
        if key in extra_hits:
            hit = extra_hits[key]
        elif source.cymbals:
            if accessories:
                return "+crash"
            hit = "c"
        else:
            accessory = KIT_ACCESSORIES.get(key)
            hit = DRUM_HITS.get(key, "S" if source.drums else None)
            named = named_hit(source.drum_names.get(key, ""))
            if named and named != named_hit(GM_NAMES.get(key, "")):
                hit, accessory = named
            if accessories and source.drums and source.instrument != "bass_drum" and accessory:
                return "+" + accessory
        if source.instrument == "bass_drum" and hit is not None and hit not in BASS_HITS:
            hit = "B"  # a bass drum part plays its own drum
        if source.instrument == "snare_drum" and source.seat > 1 and hit is not None and hit not in SNARE_HITS:
            hit = "S"  # so does a numbered snare drum part
        if not source.drums and hit is not None:
            hit = "B" if source.instrument == "bass_drum" else "S"
        return hit

    style = score.find("Style")
    swings = [(i, off, who, value) for i, b in enumerate(bars) for off, who, value in b.swings]
    style_swing = swing_of(style.findtext("swingUnit"), style.findtext("swingRatio")) \
        if style is not None else None
    grid = Grid(per_quarter or 4, swings, style_swing, staccato)

    order = unroll(bars)
    forced = per_quarter is not None
    if not forced:
        grid.per_quarter = coarsest_grid(grid, [s for s in sources if s.instrument], order, bars)
    g = grid.per_quarter
    steps = []
    timeline = []
    at = 0
    odd_lengths = 0
    for i in order:
        n = bars[i].length * 4 * g
        if n.denominator != 1:
            odd_lengths += 1
        n = max(1, round(n))
        timeline.append((i, at))
        steps.append(n)
        at += n
    if max(steps) > METER_QUARTERS * g:
        raise SystemExit(f"a bar of {max(steps)} steps: at most {METER_QUARTERS} quarter notes "
                         f"({METER_QUARTERS * g} steps of grid {g})")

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

    seconds = sum(n / g * 60 / t for n, t in zip(steps, clamped))
    lines.insert(0, f"{path}: {len(bars)} measures, {len(order)} bars played out, "
                    f"{int(seconds // 60)} min {round(seconds % 60):02d} s")
    lines.append(f"grid = {g}: steps of {grid.name()}" + (" (--grille)" if forced else ""))
    if len(order) != len(bars):
        lines.append(f"repeats and jumps played out: measures {fold(order)}")
    if odd_lengths:
        lines.append(f"{odd_lengths} bars not a whole number of steps, rounded")
    if moved_tempos:
        lines.append(f"{moved_tempos} tempo changes in mid-bar moved to the next bar")
    staves = [st.get("id") for st in score.findall("Staff")]
    swung = sorted({i for i in order if grid.swing_at(staves, i, Fraction(0))
                    or any(value for _, _, value in bars[i].swings)})
    if swung:
        lines.append(f"swing in measures {fold(swung)}")
    for s in sources:
        to = ", ".join(s.parts) if s.instrument else "left out"
        extra = ""
        if s.instrument and s.divided > 1:
            extra += ", divided"
        if s.instrument and s.measures is not None:
            extra += f", measures {fold(sorted(s.measures))}"
        if s.instrument and s.transpose:
            extra += f", {s.transpose:+d} semitones"
        lines.append(f"part {s.number} « {s.name} » ({' / '.join(n for n in s.names if n)}) -> {to}{extra}")
    for s in full:
        lines.append(f"« {s.name} »: no {s.instrument} part free, merged into {', '.join(s.parts)}")

    # The parts, by their keys: trumpet, trumpet_2, snare_drum...
    reports = defaultdict(Counter)
    hit_lists = {}
    drum_sources = {}  # part -> [(whether it is the source's own part, source)]
    pitched = {}
    pitched_sources = {}
    for s in sources:
        if not s.instrument:
            continue
        if s.instrument in HAND:
            key = s.parts[0]
            hit_lists.setdefault(key, []).extend(hand_hits(s, timeline, grid, reports[key]))
            drum_sources.setdefault(key, []).append((True, s))
        elif s.drums or is_drum(s.instrument):
            for drum, hs in drum_hits(s, timeline, hits_for, grid, reports).items():
                hit_lists.setdefault(drum, []).extend(hs)
                if hs or drum == s.parts[0]:
                    drum_sources.setdefault(drum, []).append((drum == s.parts[0], s))
        else:
            low = s.instrument in lowest
            report = reports[s.parts[0]]
            if s.divided > 1:
                shares = divide(pitched_notes(s, timeline, low, grid, report, every=True), s.divided, report)
            else:
                # The marimba keeps all the notes of its chords.
                every = s.instrument == "marimba"
                shares = [pitched_notes(s, timeline, low, grid, report, every=every)]
            for key, notes in zip(s.parts, shares):
                pitched.setdefault(key, []).extend(notes)
                pitched_sources.setdefault(key, []).append(s)

    instruments = list(RANGES)
    keys = sorted(set(drum_sources) | set(pitched),
                  key=lambda k: (instruments.index(part_name(k)[0]), part_name(k)[1]))
    played = {}  # part -> (notes, dynamics)
    for key in keys:
        instrument = part_name(key)[0]
        report = reports[key]
        if is_drum(instrument):
            notes = merge_hits(hit_lists.get(key, []), instrument, report)
            here = [s for _, s in sorted(drum_sources[key], key=lambda x: not x[0])]
        else:
            here = pitched_sources[key]
            if len(here) > 1:
                report[f"{len(here)} parts merged"] += 1
            low = instrument in lowest
            if instrument == "marimba" and all(s.divided == 1 for s in here):
                notes = pitched[key]
                into_range(notes, instrument, report)
                notes = as_chords(notes, report)
            else:
                notes = one_at_a_time(pitched[key], low, report)
                into_range(notes, instrument, report)
        # The dynamics of the first part that has some; of each part in its
        # measures when some are taken from it (--mesures).
        if any(s.measures is not None for s in here):
            chosen = here
        else:
            chosen = [s for s in here if s.dynamics][:1]
        events = set()
        for s in chosen:
            events.update(e for e in s.dynamics if s.measures is None or e[0] in s.measures)
            if s.hairpins:
                report["crescendos and diminuendos left out"] += s.hairpins
        played[key] = (notes, dynamics_in_steps(list(events), timeline, grid, report))

    bar_spans = [(t, n) for (_, t), n in zip(timeline, steps)]
    parts = {}
    for key, (notes, dynamics) in played.items():
        report = reports[key]
        drum = is_drum(part_name(key)[0])
        if not notes:
            parts[key] = ""
            lines.append(f"{key}: nothing to play")
            continue
        parts[key] = write_part(notes, bar_spans, dynamics, drum)
        counts = Counter([n.what for n in notes] + [k for n in notes for k, _ in n.below])
        if drum:
            what = ", ".join(f"{h} {c}" for h, c in counts.most_common())
        else:
            what = f"{key_name(min(counts))} to {key_name(max(counts))}"
        lines.append(f"{key}: {counts.total()} notes ({what})")
        for k, v in sorted(report.items()):
            lines.append(f"    {k}: {v}")

    tune_id = tune_id or re.sub(r"[^a-z0-9_]+", "_", Path(path).stem.lower()).strip("_")[:32]
    name = (name or score_title(score, path))[:40]
    out = [
        "format = 1",
        f"id = {toml_string(tune_id)}",
        f"name = {toml_string(name)}",
        f"looping = {'true' if looping else 'false'}",
    ]
    if g != 4:
        out.append(f"grid = {g}")
    out += [
        f"tempo = {runs(clamped)}",
        f"meter = {runs(steps)}",
        "",
        "[parts]",
    ]
    for key, part in parts.items():
        out.append(f'{key} = """\n{part}\n"""' if part else f'{key} = ""')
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
    """The notes of a part in format 1: (at, length, sounds, dynamic), where
    sounds are MIDI keys (a chord's, the highest first) or a hit letter; and
    how many bars it has. Raises ValueError on the first thing wrong with it."""
    words = source.split()
    if not words:
        return [], 0
    if words[0] != "|" or words[-1] != "|":
        raise ValueError("a part starts and ends with |")
    # A chord's notes are between brackets, spaces and all (not a bar line).
    tokens = []
    for word in words:
        if tokens and tokens[-1].startswith("[") and "]" not in tokens[-1] and word != "|":
            tokens[-1] += " " + word
        else:
            tokens.append(word)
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
            if what.startswith("["):
                if instrument != "marimba":
                    raise ValueError(f"bar {bar + 1}: {token}: only the marimba plays chords")
                if not what.endswith("]"):
                    raise ValueError(f"bar {bar + 1}: {token}: a chord ends with ]")
                sounds = [read_key(k) for k in what[1:-1].split()]
                if not 1 <= len(sounds) <= MAX_CHORD:
                    raise ValueError(f"bar {bar + 1}: {token}: 1 to {MAX_CHORD} notes in a chord")
                if len(set(sounds)) != len(sounds):
                    raise ValueError(f"bar {bar + 1}: {token}: a note twice in a chord")
            elif is_drum(instrument):
                if what.startswith("+"):
                    if instrument not in ("snare_drum", "bass_drum") or what[1:] not in ACCESSORY_HITS:
                        raise ValueError(f"bar {bar + 1}: {token}: not an accessory of the {instrument}")
                elif what not in HITS[instrument]:
                    raise ValueError(f"bar {bar + 1}: {token}: not a hit of the {instrument}")
                sounds = [what]
            else:
                sounds = [read_key(what)]
            if not is_drum(instrument):
                if None in sounds:
                    raise ValueError(f"bar {bar + 1}: bad note {token}")
                low, high = RANGES[instrument]
                if not all(low <= k <= high for k in sounds):
                    raise ValueError(f"bar {bar + 1}: {token} is out of the {instrument}'s range")
                sounds.sort(reverse=True)
            if tied:
                if notes[-1][2] != sounds:
                    raise ValueError(f"bar {bar + 1}: {token}: tied to another note")
                notes[-1][1] += length
            else:
                notes.append([at, length, sounds, dynamic])
        tied = ties
        at += length
    if tied:
        raise ValueError("the part ends on a tie")
    if at != bar_start:
        raise ValueError(f"notes after the last |")
    count = sum(len(n[2]) for n in notes)
    if count > MAX_NOTES:
        raise ValueError(f"{count} notes, more than {MAX_NOTES}")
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
        if key not in ("format", "id", "name", "looping", "grid", "tempo", "meter", "parts"):
            problems.append(f"unknown key {key}")
    grid = tune.get("grid", 4)
    if type(grid) is not int or grid not in GRIDS:
        return problems + [f"grid: one of {', '.join(map(str, GRIDS))}"], tune
    meters = (1, METER_QUARTERS * grid)
    parts = tune.get("parts", {})
    if not isinstance(parts, dict):
        return problems + ["[parts] is not a table"], tune
    meter = tune.get("meter")
    try:
        changes(meter, "meter", None, *meters)
    except ValueError as e:
        return problems + [str(e)], tune
    counts = {}
    seen = {}
    for key, source in parts.items():
        found = part_name(key)
        if found is None:
            problems.append(f"unknown instrument {key}")
            continue
        if found in seen:
            problems.append(f"{key}: given twice ({seen[found]})")
            continue
        seen[found] = key
        if not isinstance(source, str):
            problems.append(f"{key}: not a string")
            continue
        try:
            _, counts[key] = read_part(source, found[0], meter)
        except ValueError as e:
            problems.append(f"{key}: {e}")
    bars = max(counts.values(), default=0)
    if not bars and not problems:
        problems.append("no part has any bar")
    for key, n in counts.items():
        if n and n != bars:
            problems.append(f"{key}: {n} bars, the longest part has {bars}")
    for what, (low, high) in (("tempo", TEMPOS), ("meter", meters)):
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
                   help="plays the part NOM (or its number) on INSTRUMENT, or on a numbered part of it "
                        "(trumpet_2), - to leave it out")
    p.add_argument("--grave", default="sousaphone", metavar="INSTRUMENTS",
                   help="instruments keeping a chord's lowest note (comma-separated)")
    p.add_argument("--frappe", action="append", default=[], metavar="TOUCHE=FRAPPE",
                   help="General MIDI drum key and the hit it becomes (51=c), - to leave it out")
    p.add_argument("--accessoires", action="store_true",
                   help="the drum set's cymbals, hi-hats and the like as accessory hits (+ride, +crash...)")
    p.add_argument("--mesures", action="append", default=[], metavar="NOM=MESURES",
                   help="takes only these measures of the part NOM (1-16,33-40), the others rest")
    p.add_argument("--transposer", action="append", default=[], metavar="NOM=DEMI-TONS",
                   help="moves the part NOM by so many semitones (-12: an octave down)")
    p.add_argument("--grille", type=int, choices=GRIDS,
                   help="steps a quarter note (else the coarsest that places every note): "
                        "4 sixteenths, 8 thirty-seconds, 6 or 12 triplets and swing")
    p.add_argument("--diviser", action="append", default=[], metavar="NOM=PARTIES",
                   help="shares the part NOM's chords and voices out to so many numbered parts, "
                        "the highest note to the first")
    p.add_argument("--staccato", action="store_true", help="staccato notes played half as long")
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
                           args.accessoires, args.grille, args.staccato, args.mesures, args.transposer,
                           args.diviser)
    if args.sortie:
        Path(args.sortie).write_text(text)
        problems, _ = check(args.sortie)
        report += [f"check: {x}" for x in problems] or ["check: ok"]
    else:
        sys.stdout.write(text)
    print("\n".join(report), file=sys.stderr if not args.sortie else sys.stdout)


if __name__ == "__main__":
    main()
