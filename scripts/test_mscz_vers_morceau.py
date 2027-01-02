#!/usr/bin/env python3
"""Tests of mscz-vers-morceau.py, on a small made-up score:
python3 scripts/test_mscz_vers_morceau.py"""
import importlib.util
import re
import sys
import tempfile
import tomllib
import unittest
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("morceau", HERE / "mscz-vers-morceau.py")
morceau = importlib.util.module_from_spec(spec)
spec.loader.exec_module(morceau)


def chord(kind, *notes, extra=""):
    """A <Chord>; a note is a pitch, or (pitch, tpc, 'tie'/'')."""
    out = f"<Chord><durationType>{kind}</durationType>{extra}"
    for n in notes:
        pitch, tpc, tie = n if isinstance(n, tuple) else (n, None, "")
        out += f"<Note><pitch>{pitch}</pitch>"
        if tpc is not None:
            out += f"<tpc>{tpc}</tpc>"
        if tie:
            out += '<Spanner type="Tie"><Tie/><next><location><measures>1</measures></location></next></Spanner>'
        out += "</Note>"
    return out + "</Chord>"


def rest(kind):
    return f"<Rest><durationType>{kind}</durationType></Rest>"


def measure(voice, extra=""):
    return f"<Measure>{extra}<voice>{voice}</voice></Measure>"


WHOLE_REST = "<Rest><durationType>measure</durationType><duration>4/4</duration></Rest>"

# A trumpet (written in B flat: <pitch> is what it sounds), a drum set and a
# bass drum. Measure 3 to 4 is repeated, 4 is volta 1, 5 volta 2 and in 3/4.
TRUMPET = [
    measure('<TimeSig><sigN>4</sigN><sigD>4</sigD></TimeSig><Tempo><tempo>2</tempo></Tempo>'
            '<Dynamic><subtype>f</subtype></Dynamic>'
            + chord("quarter", (70, 12, ""), (74, 16, "")) + rest("quarter")
            + chord("half", (72, 14, "tie"))),
    measure(chord("quarter", (72, 14, "")) + chord("32nd", (67, 15, "")) + chord("32nd", (69, 17, ""))
            + rest("16th") + chord("eighth", (61, 9, "")) + chord("half", (100, 18, ""))),
    measure(chord("quarter", 62) * 4, "<startRepeat/>"),
    measure('<Spanner type="Volta"><Volta><endings>1</endings></Volta>'
            '<next><location><measures>1</measures></location></next></Spanner>'
            + chord("whole", 64), "<endRepeat>2</endRepeat>"),
    measure('<TimeSig><sigN>3</sigN><sigD>4</sigD></TimeSig>'
            '<Spanner type="Volta"><Volta><endings>2</endings></Volta>'
            '<next><location><measures>1</measures></location></next></Spanner>'
            + chord("half", 65, extra="<dots>1</dots>")),
]
DRUMS = [
    measure(chord("eighth", 38, 49) + chord("eighth", 42)
            + chord("quarter", 38, extra="<Articulation><subtype>articAccentAbove</subtype></Articulation>")
            + rest("half")),
] + [measure(WHOLE_REST)] * 3 + [measure(rest("half") + rest("quarter"))]
BASS = [measure(chord("quarter", 35) + rest("quarter") + rest("half"))] + [measure(WHOLE_REST)] * 3 + [
    measure(rest("half") + rest("quarter"))]
# A tambourine: struck, a ghost note, a roll.
TAMBOURINE = [
    measure(chord("quarter", 54) + chord("quarter", 54).replace("<pitch>54</pitch>", "<pitch>54</pitch><ghost>1</ghost>")
            + chord("half", 54, extra="<Tremolo><subtype>r16</subtype></Tremolo>")),
] + [measure(WHOLE_REST)] * 3 + [measure(rest("half") + rest("quarter"))]


def part(staff, track, long_name, extra=""):
    return (f'<Part><Staff id="{staff}"/><trackName>{track}</trackName><Instrument>'
            f"<longName>{long_name}</longName><trackName>{track}</trackName>{extra}</Instrument></Part>")


SCORE = (
    '<?xml version="1.0"?><museScore version="3.01"><Score><Division>480</Division>'
    '<metaTag name="workTitle">Essai</metaTag>'
    + part(1, "Bb Trumpet", "Trompette", "<transposeChromatic>-2</transposeChromatic>")
    + part(2, "Drumset", "Batterie", "<useDrumset>1</useDrumset>")
    + part(3, "Bass Drum", "Grosse caisse", "<useDrumset>1</useDrumset>")
    + part(4, "Tambourine", "Tambourin", "<useDrumset>1</useDrumset>")
    + "".join(f'<Staff id="{n}">{"".join(ms)}</Staff>'
              for n, ms in ((1, TRUMPET), (2, DRUMS), (3, BASS), (4, TAMBOURINE)))
    + "</Score></museScore>"
)


def bars_of(part):
    return [b.strip() for b in part.split("|")[1:-1]]


class Convert(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.dir = tempfile.TemporaryDirectory()
        path = Path(cls.dir.name) / "essai.mscx"
        path.write_text(SCORE)
        # In sixteenths: the 32nds are rounded (Grids below lets it choose).
        cls.text, cls.report = morceau.convert(path, per_quarter=4)
        cls.tune = tomllib.loads(cls.text)
        cls.out = Path(cls.dir.name) / "essai.toml"
        cls.out.write_text(cls.text)

    @classmethod
    def tearDownClass(cls):
        cls.dir.cleanup()

    def test_silent_notes_are_left_out(self):
        text = "<Chord><Note><pitch>60</pitch></Note><Note><play>0</play><pitch>48</pitch></Note></Chord>"
        notes = morceau.sounding(morceau.ET.fromstring(text))
        self.assertEqual([n.findtext("pitch") for n in notes], ["60"])

    def test_header(self):
        self.assertEqual(self.tune["id"], "essai")
        self.assertEqual(self.tune["name"], "Essai")
        self.assertEqual(self.tune["tempo"], [[1, 120]])
        # 1 2 3 4 3 5: volta 2 is in 3/4.
        self.assertEqual(self.tune["meter"], [[1, 16], [6, 12]])

    def test_trumpet(self):
        bars = bars_of(self.tune["parts"]["trumpet"])
        self.assertEqual(len(bars), 6)
        # The chord keeps its highest note, the tie runs over the bar line.
        self.assertEqual(bars[0], "@f D5:4 - C5:8~")
        # The 32nds are rounded, E7 comes down to E6, C#4 is spelt Db4.
        self.assertEqual(bars[1], "C5:4 G4:1 A4 Db4:2 E6:8")
        self.assertEqual(bars[2:], ["D4:4 D4 D4 D4", "E4:16", "D4:4 D4 D4 D4", "F4:12"])
        report = "\n".join(self.report)
        self.assertIn("chords reduced to one note: 1", report)
        self.assertIn("E7 brought into range as E6: 1", report)
        self.assertIn("notes rounded to the sixteenth: 2", report)

    def test_drums(self):
        snare = bars_of(self.tune["parts"]["snare_drum"])
        bass = bars_of(self.tune["parts"]["bass_drum"])
        # Snare, hi-hat as a rim click, accented snare; the crash and the
        # bass drum part's kick together make X.
        self.assertEqual(snare[0], "S:2 k A:4 -:8")
        self.assertEqual(bass[0], "X:4 -:12")
        self.assertEqual(snare[5], "-:12")

    def test_hand_percussions(self):
        tambourine = bars_of(self.tune["parts"]["tambourine"])
        self.assertEqual(tambourine[0], "T:4 t r:8")
        # No part for the others: they aren't written.
        self.assertNotIn("maracas", self.tune["parts"])

    def test_cymbals_as_accessories(self):
        text, _ = morceau.convert(Path(self.dir.name) / "essai.mscx", accessories=True, per_quarter=4)
        parts = tomllib.loads(text)["parts"]
        # The hi-hat on the snare drum; the crash on the kick still makes X.
        self.assertEqual(bars_of(parts["snare_drum"])[0], "S:2 +charleston A:4 -:8")
        self.assertEqual(bars_of(parts["bass_drum"])[0], "X:4 -:12")

    def test_the_result_checks(self):
        self.assertEqual(morceau.check(self.out)[0], [])


# Finer steps: an alto sax in 75 a minute, a triplet in the first bar's last
# beat, then swung sixteenths and a grace note; a marching snare named in its
# own way, a cymbals part and a marimba.
TRIPLET = ('<Tuplet><normalNotes>2</normalNotes><actualNotes>3</actualNotes><baseNote>16th</baseNote></Tuplet>'
           + chord("16th", 72) + chord("16th", 74) + chord("16th", 76) + "<endTuplet/>")
FINE = (
    '<?xml version="1.0"?><museScore version="3.01"><Score><Division>480</Division>'
    '<metaTag name="workTitle">Fin</metaTag>'
    + part(1, "Alto Saxophone", "Sax")
    + part(2, "Marching Snare", "Caisse claire", '<useDrumset>1</useDrumset><Drum pitch="52"><name>Rim Shot</name>'
           '</Drum><Drum pitch="60"><name>Visual (BS)</name></Drum>')
    + part(3, "Cymbals", "Cymbales", "<instrumentId>metal.cymbal.crash</instrumentId><useDrumset>1</useDrumset>")
    + part(4, "Marimba", "Marimba", "<instrumentId>pitched-percussion.marimba</instrumentId>")
    + '<Staff id="1">'
    + measure('<TimeSig><sigN>4</sigN><sigD>4</sigD></TimeSig><Tempo><tempo>1.25</tempo></Tempo>'
              + chord("quarter", 72) * 3 + TRIPLET + rest("eighth"))
    + measure('<SystemText><swing unit="16th" ratio="67"/><text>Swing</text></SystemText>'
              + chord("16th", 76) + chord("16th", 77) + chord("eighth", 79)
              + chord("eighth", 74).replace("<Chord>", "<Chord><acciaccatura/>")
              + chord("quarter", 72) + chord("half", 69))
    + '</Staff><Staff id="2">'
    + measure(chord("quarter", 52) + chord("quarter", 60) + rest("half")) + measure(WHOLE_REST)
    + '</Staff><Staff id="3">'
    + measure(chord("quarter", 72) + rest("quarter") + rest("half")) + measure(WHOLE_REST)
    + '</Staff><Staff id="4">'
    + measure(chord("quarter", 72, 76) + rest("quarter") + rest("half"))
    + measure(chord("quarter", 74, 77) + rest("quarter") + rest("half"))
    + "</Staff></Score></museScore>"
)


class Fine(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.dir = tempfile.TemporaryDirectory()
        cls.path = Path(cls.dir.name) / "fin.mscx"
        cls.path.write_text(FINE)

    @classmethod
    def tearDownClass(cls):
        cls.dir.cleanup()

    def convert(self, **options):
        text, report = morceau.convert(self.path, **options)
        out = Path(self.dir.name) / "fin.toml"
        out.write_text(text)
        self.assertEqual(morceau.check(out)[0], [])
        return tomllib.loads(text), "\n".join(report)

    def test_in_sixteenths(self):
        tune, report = self.convert(per_quarter=4)
        self.assertNotIn("grid", tune)
        self.assertEqual(tune["tempo"], [[1, 75]])
        sax = bars_of(tune["parts"]["alto_sax"])
        # The triplet loses a note, the swing is lost.
        self.assertEqual(sax[0], "C5:4 C5 C5 C5:1 E5 -:2")
        self.assertEqual(sax[1], "E5:1 F5 G5:2 C5:4 A4:8")
        self.assertIn("swung notes played straight (a finer --grille keeps them)", report)
        # The marimba plays its chords, as long as written.
        self.assertIn("« Marimba » (Marimba / Marimba) -> marimba", report)
        self.assertEqual(bars_of(tune["parts"]["marimba"]), ["[C5 E5]:4 -:12", "[D5 F5]:4 -:12"])

    def test_in_sixteenth_triplets(self):
        # The triplet and the sixteenths swung 2:1 fall on sixteenth
        # triplets: 6 steps a quarter note. The tempo stays 75, a 4/4 bar is
        # 24 steps.
        tune, report = self.convert()
        self.assertEqual(tune["grid"], 6)
        self.assertEqual(tune["tempo"], [[1, 75]])
        self.assertEqual(tune["meter"], [[1, 24]])
        self.assertIn("grid = 6: steps of the sixteenth triplet", report)
        sax = bars_of(tune["parts"]["alto_sax"])
        self.assertEqual(sax[0], "C5:6 C5 C5 C5:1 D5 E5 -:3")
        # Swung: long and short sixteenths; the grace note just before D5.
        self.assertEqual(sax[1], "E5:2 F5:1 G5:2 D5:1 C5:6 A4:12")
        self.assertNotIn("played straight", report)
        self.assertNotIn("rounded", report)

    def test_in_thirty_second_triplets(self):
        tune, report = self.convert(per_quarter=12)
        self.assertEqual(tune["grid"], 12)
        self.assertEqual(tune["meter"], [[1, 48]])
        sax = bars_of(tune["parts"]["alto_sax"])
        self.assertEqual(sax[0], "C5:12 C5 C5 C5:2 D5 E5 -:6")
        self.assertEqual(sax[1], "E5:4 F5:2 G5:5 D5:1 C5:12 A4:24")
        self.assertIn("(--grille)", report)

    def test_named_keys_cymbals_and_mallets(self):
        tune, report = self.convert(per_quarter=12, choices=["Marimba=trumpet"], measures=["Marimba=2"],
                                    transposes=["Marimba=-12"])
        # The rim shot by its name, the visual stroke silent.
        self.assertEqual(bars_of(tune["parts"]["snare_drum"])[0], "R:12 -:36")
        self.assertIn("key 60 left out", report)
        self.assertEqual(bars_of(tune["parts"]["bass_drum"])[0], "c:12 -:36")
        # Only the second measure of the marimba, an octave down, short: a
        # struck bar isn't held on a wind instrument.
        trumpet = bars_of(tune["parts"]["trumpet"])
        self.assertEqual(trumpet, ["-:48", "F4:3 -:45"])
        self.assertNotIn("marimba", tune["parts"])

    def test_glissando(self):
        first, last = morceau.Note(0, 12, 65), morceau.Note(12, 24, 58)
        notes = [first]
        morceau.slide(first, last, notes, Counter())
        self.assertEqual([(n.start, n.end, n.what) for n in notes],
                         [(0, 6, 65), (6, 7, 64), (7, 8, 63), (8, 9, 62), (9, 10, 61), (10, 11, 60),
                          (11, 12, 59)])


def score_of(*parts, style=""):
    """A score of these parts, each (track name, long name, instrument
    extras, measures)."""
    return ('<?xml version="1.0"?><museScore version="4.20"><Score><Division>480</Division>' + style
            + "".join(part(n + 1, t, l, e) for n, (t, l, e, _) in enumerate(parts))
            + "".join(f'<Staff id="{n + 1}">{"".join(ms)}</Staff>' for n, (_, _, _, ms) in enumerate(parts))
            + "</Score></museScore>")


START = '<TimeSig><sigN>4</sigN><sigD>4</sigD></TimeSig><Tempo><tempo>2</tempo></Tempo>'
DRUMSET = ("Drumset", "Batterie", "<useDrumset>1</useDrumset>",
           [measure(START + chord("quarter", 38) + chord("quarter", 36) + rest("half")), measure(WHOLE_REST)])
BASS_DRUM = ("Bass Drum", "Grosse caisse", "<useDrumset>1</useDrumset>",
             [measure(chord("quarter", 35) + rest("quarter") + rest("half")), measure(WHOLE_REST)])
# A chord, then a note alone; then two voices.
TWO_VOICES = (f"<Measure><voice>{chord('whole', 72)}</voice>"
              f"<voice>{chord('quarter', 64) + chord('quarter', 65) + rest('half')}</voice></Measure>")
DIVIDED = ("Trumpet 1-2", "Trompettes", "",
           [measure(START + chord("half", 72, 64) + chord("quarter", 67) + rest("quarter")), TWO_VOICES])


# Five notes, then a chord tied over the bar line; then a G4 in two voices.
MARIMBA = ("Marimba", "Marimba", "<instrumentId>pitched-percussion.marimba</instrumentId>", [
    measure(START + chord("half", 53, 57, 60, 65, 69)
            + chord("half", (60, None, "tie"), (64, None, "tie"), 72)),
    f"<Measure><voice>{chord('half', 60, 64) + chord('half', 67)}</voice>"
    f"<voice>{rest('half') + chord('half', 67)}</voice></Measure>",
])


def trumpet(n, pitch):
    return (f"Trumpet {n}", f"Trompette {n}", "",
            [measure(START + chord("whole", pitch)), measure(chord("whole", pitch))])


class Names(unittest.TestCase):
    def test_instruments(self):
        for names, instrument in [
            ("Baritone Saxophone", "baritone_sax"),
            ("Saxophone baryton", "baritone_sax"),
            ("Bass Clarinet", "baritone_sax"),
            ("Clarinette basse", "baritone_sax"),
            ("Baritone", "euphonium"),
            ("Baritone Horn", "euphonium"),
            ("Tenor Saxophone", "tenor_sax"),
            ("Alto Saxophone", "alto_sax"),
            ("Soprano Saxophone", "alto_sax"),
            ("Alto Horn", "mellophone"),
            ("Tenor Horn", "mellophone"),
            ("Horn in F", "mellophone"),
            ("Cor en Fa", "mellophone"),
            ("Mellophone", "mellophone"),
            ("Flugelhorn", "trumpet"),
            ("Piccolo Trumpet", "trumpet"),
            ("Clarinet in B♭", "clarinet"),
            ("E♭ Clarinet", "clarinet"),
            ("Flute", "flute"),
            ("Piccolo", "flute"),
            ("Alto Flute", "flute"),
            ("Marimba", "marimba"),
            ("Vibraphone", "marimba"),
            ("Xylophone", "marimba"),
            ("Glockenspiel", "marimba"),
            ("Tuba", "sousaphone"),
            ("English Horn", None),
            ("Recorder", None),
        ]:
            with self.subTest(names):
                self.assertEqual(morceau.guess("", [names]), instrument)

    def test_ids(self):
        # MuseScore 3's instrument ids, then MuseScore 4's.
        for ids, instrument in [
            ("wind.reed.saxophone.tenor", "tenor_sax"),
            ("wind.reed.saxophone.baritone", "baritone_sax"),
            ("wind.reed.clarinet.bass", "baritone_sax"),
            ("brass.french-horn", "mellophone"),
            ("pitched-percussion.vibraphone", "marimba"),
            ("baritone-horn", "euphonium"),
            ("alto-horn", "mellophone"),
            ("piccolo", "flute"),
        ]:
            with self.subTest(ids):
                self.assertEqual(morceau.guess(ids, ["Something"]), instrument)


class Parts(unittest.TestCase):
    def convert(self, *parts, **options):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "parts.mscx"
            path.write_text(score_of(*parts))
            text, report = morceau.convert(path, **options)
            out = Path(d) / "parts.toml"
            out.write_text(text)
            self.assertEqual(morceau.check(out)[0], [])
        tune = tomllib.loads(text)
        return tune, {k: bars_of(v) for k, v in tune["parts"].items()}, "\n".join(report)

    def test_numbered_in_score_order(self):
        tune, parts, report = self.convert(trumpet(1, 72), trumpet(2, 64), DRUMSET, BASS_DRUM)
        self.assertNotIn("grid", tune)
        self.assertEqual(list(parts), ["trumpet", "trumpet_2", "snare_drum", "bass_drum"])
        self.assertEqual(parts["trumpet"], ["C5:16", "C5:16"])
        self.assertEqual(parts["trumpet_2"], ["E4:16", "E4:16"])
        self.assertNotIn("merged", report)
        # The drums are still one snare drum and one bass drum: the drum
        # set's kick with the bass drum's.
        self.assertEqual(parts["snare_drum"][0], "S:4 -:12")
        self.assertEqual(parts["bass_drum"][0], "B:4 B -:8")

    def test_chosen_numbers(self):
        _, parts, _ = self.convert(trumpet(1, 72), trumpet(2, 64), choices=["Trumpet 1=trumpet_2"])
        # Trumpet 2 takes the first part free.
        self.assertEqual(parts["trumpet"], ["E4:16", "E4:16"])
        self.assertEqual(parts["trumpet_2"], ["C5:16", "C5:16"])
        _, parts, report = self.convert(trumpet(1, 72), trumpet(2, 64),
                                        choices=["Trumpet 1=trumpet_3", "Trumpet 2=trumpet_3"])
        self.assertEqual(list(parts), ["trumpet_3"])
        self.assertIn("2 parts merged: 1", report)
        _, parts, _ = self.convert(trumpet(1, 72), choices=["Trumpet 1=clarinet_1"])
        self.assertEqual(list(parts), ["clarinet"])

    def test_numbered_drum(self):
        # A drum set taken as a second snare drum plays all its hits on it.
        _, parts, _ = self.convert(DRUMSET, BASS_DRUM, choices=["Drumset=snare_drum_2"])
        self.assertEqual(list(parts), ["snare_drum_2", "bass_drum"])
        self.assertEqual(parts["snare_drum_2"][0], "S:4 S -:8")
        self.assertEqual(parts["bass_drum"][0], "B:4 -:12")

    def test_divided(self):
        tune, parts, report = self.convert(DIVIDED, trumpet(3, 60), divisions=["Trumpet 1-2=2"])
        self.assertEqual(list(parts), ["trumpet", "trumpet_2", "trumpet_3"])
        # The chord's top note to the first, its lowest to the second; a
        # note alone to both. The second voice under the first's long note
        # goes to the second part.
        self.assertEqual(parts["trumpet"], ["C5:8 G4:4 -", "C5:16"])
        self.assertEqual(parts["trumpet_2"], ["E4:8 G4:4 -", "E4:4 F4 -:8"])
        self.assertEqual(parts["trumpet_3"], ["C4:16", "C4:16"])
        self.assertIn("trumpet, trumpet_2, divided", report)
        # Not divided: the top note, the voices cutting each other short.
        _, parts, _ = self.convert(DIVIDED)
        self.assertEqual(parts["trumpet"], ["C5:8 G4:4 -", "C5:4 F4 -:8"])

    def test_marimba_chords(self):
        _, parts, report = self.convert(MARIMBA, trumpet(1, 72))
        # The highest four of five, the tie carrying the chord over the bar
        # line, the G4 of both voices once.
        self.assertEqual(parts["marimba"], ["[A3 C4 F4 A4]:8 [C4 E4 C5]~", "[C4 E4 C5]:8 G4"])
        self.assertIn("marimba: 8 notes (A3 to C5)", report)
        self.assertIn("chords: 2", report)
        self.assertIn("notes of chords of more than 4 left out (the highest kept): 1", report)
        self.assertIn("notes doubled in a chord left out: 1", report)
        self.assertEqual(parts["trumpet"], ["C5:16", "C5:16"])
        # Played on another instrument, or divided, one note at a time.
        _, parts, report = self.convert(MARIMBA, choices=["Marimba=trumpet"])
        self.assertNotIn("[", parts["trumpet"][0])
        _, parts, _ = self.convert(MARIMBA, divisions=["Marimba=2"])
        self.assertEqual(list(parts), ["marimba", "marimba_2"])
        self.assertFalse(any("[" in bar for part in parts.values() for bar in part))

    def test_bad_choices(self):
        for options in [{"choices": ["Trumpet 1=trumpet_9"]}, {"choices": ["Trumpet 1=trumpet_01"]},
                        {"divisions": ["Drumset=2"]}, {"divisions": ["Trumpet 1=9"]},
                        {"choices": ["Trumpet 1=trumpet_8"], "divisions": ["Trumpet 1=2"]}]:
            with self.subTest(options), self.assertRaises(SystemExit):
                self.convert(trumpet(1, 72), DRUMSET, **options)


class Grids(unittest.TestCase):
    def convert(self, text, **options):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "grid.mscx"
            path.write_text(text)
            text, report = morceau.convert(path, **options)
        return tomllib.loads(text), "\n".join(report)

    def test_thirty_seconds(self):
        tune, report = self.convert(SCORE)
        self.assertEqual(tune["grid"], 8)
        self.assertEqual(tune["tempo"], [[1, 120]])
        self.assertEqual(tune["meter"], [[1, 32], [6, 24]])
        self.assertEqual(bars_of(tune["parts"]["trumpet"])[1], "C5:8 G4:1 A4 -:2 Db4:4 E6:16")
        self.assertNotIn("rounded", report)

    def test_swung_eighths(self):
        eighths = [measure(START + chord("eighth", 72) + chord("eighth", 74) + chord("eighth", 76)
                           + chord("eighth", 77) + rest("half"))]
        for ratio, grid, bar in [(67, 6, "C5:4 D5:2 E5:4 F5:2 -:12"), (60, 8, "C5:5 D5:3 E5:5 F5:3 -:16"),
                                 (75, 4, "C5:3 D5:1 E5:3 F5:1 -:8")]:
            with self.subTest(ratio):
                style = f"<Style><swingUnit>eighth</swingUnit><swingRatio>{ratio}</swingRatio></Style>"
                tune, _ = self.convert(score_of(("Trumpet", "Trompette", "", eighths), style=style))
                self.assertEqual(tune.get("grid", 4), grid)
                self.assertEqual(bars_of(tune["parts"]["trumpet"]), [bar])

    def test_bar_too_long(self):
        long = [measure(START + chord("whole", 72), "").replace("<Measure>", '<Measure len="17/4">')]
        with self.assertRaises(SystemExit):
            self.convert(score_of(("Trumpet", "Trompette", "", long)))


class Unroll(unittest.TestCase):
    def bars(self, n, **marks):
        bars = [morceau.Bar() for _ in range(n)]
        for key, values in marks.items():
            for i, value in values.items():
                setattr(bars[i], key, value)
        return bars

    def test_repeat_and_voltas(self):
        bars = self.bars(5, start_repeat={1: True}, end_repeat={2: 2},
                         endings={2: {1}, 3: {2}}, last_ending={2: 2, 3: 2})
        self.assertEqual(morceau.unroll(bars), [0, 1, 2, 1, 3, 4])

    def test_three_times(self):
        bars = self.bars(3, end_repeat={1: 3})
        self.assertEqual(morceau.unroll(bars), [0, 1, 0, 1, 0, 1, 2])

    def test_dal_segno_al_coda(self):
        # 0 segno, 1 "to coda", 2 D.S. al coda, 3 skipped, 4 coda.
        bars = self.bars(5, markers={0: {"segno"}, 1: {"coda"}, 4: {"codab"}},
                         jump={2: ("segno", "coda", "codab")})
        self.assertEqual(morceau.unroll(bars), [0, 1, 2, 0, 1, 4])

    def test_da_capo_al_fine(self):
        bars = self.bars(4, markers={1: {"fine"}}, jump={3: ("start", "fine", "")},
                         start_repeat={0: True}, end_repeat={1: 2})
        # The repeat is played once more only the first time through.
        self.assertEqual(morceau.unroll(bars), [0, 1, 0, 1, 2, 3, 0, 1])


class Check(unittest.TestCase):
    def problems(self, parts, meter="[[1, 4]]", head=""):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "t.toml"
            path.write_text(f'format = 1\nid = "t"\nname = "T"\nlooping = false\n{head}'
                            f"tempo = [[1, 120]]\nmeter = {meter}\n[parts]\n{parts}\n")
            return morceau.check(path)[0]

    def test_good(self):
        self.assertEqual(self.problems('trumpet = "| Bb4:2 C5~ | C5:2 @p -:2 |"\nbass_drum = "| X:4 | B:2 c |"'), [])
        self.assertEqual(self.problems('trumpet = "| C5:4 | C5:2 C5 C5 C5 |"', "[[1, 4], [2, 8]]"), [])
        # Bar lines one after the other are one, as the mod reads them.
        self.assertEqual(self.problems('trumpet = "| C5:4 | | C5:4 |"'), [])
        self.assertEqual(self.problems('snare_drum = "| S:2 +charleston_ouvert |"\nguiro = "| L:2 g |"'), [])
        # Chords on the marimba, tied to the same notes in any order.
        self.assertEqual(self.problems('marimba = """| [F4 A4 C5 F5]:2~ [F5\nC5 A4 F4]:2 | [C5] [E5 G5]~ | '
                                       '[G5 E5]:4 |"""'), [])

    def test_bad(self):
        for part, why in [
            ('trumpet = "| Bb4:2 C5:1 |"', "bar 1 has 3 steps"),
            ('trumpet = "Bb4:4 |"', "starts and ends with |"),
            ('trumpet = "| C5:2~ D5:2 |"', "tied to another note"),
            ('trumpet = "| C2:4 |"', "out of the trumpet's range"),
            ('trumpet = "| C5:4 | @f |"', "bar 2 has 0 steps"),
            ('snare_drum = "| B:4 |"', "not a hit"),
            ('snare_drum = "| :4 |"', "not a hit"),
            ('guiro = "| S:4 |"', "not a hit of the guiro"),
            ('snare_drum = "| +gong:4 |"', "not an accessory"),
            ('maracas = "| +cloche:4 |"', "not an accessory of the maracas"),
            ('trumpet = "| +cloche:4 |"', "bad note"),
            ('trumpet = "| @fff C5:4 |"', "unknown dynamic"),
            ('trumpet = "| C5:2000 |"', "1 to 1024 steps"),
            ('trumpet = "| C5:4~ |"', "ends on a tie"),
            ('tuba = "| C3:4 |"', "unknown instrument"),
            ('trumpet_9 = "| C5:4 |"', "unknown instrument trumpet_9"),
            ('trumpet_0 = "| C5:4 |"', "unknown instrument trumpet_0"),
            ('trumpet = "| C5:4 |"\ntrumpet_1 = "| C5:4 |"', "trumpet_1: given twice (trumpet)"),
            ('trumpet = "| C5:4 |"\ntrumpet_2 = "| C5:4 | C5:4 |"', "trumpet: 1 bars, the longest part has 2"),
            ('flute = "| C8:4 |"', "out of the flute's range"),
            ('baritone_sax = "| A1:4 |"', "out of the baritone_sax's range"),
            ('marimba = "| S:4 |"', "bad note"),
            ('snare_drum_2 = "| C5:4 |"', "not a hit of the snare_drum"),
            ('trumpet = "| [C5 E5]:4 |"', "only the marimba plays chords"),
            ('snare_drum = "| [S A]:4 |"', "only the marimba plays chords"),
            ('marimba = "| [C5 E5 G5 C6 E6]:4 |"', "1 to 4 notes"),
            ('marimba = "| []:4 |"', "1 to 4 notes"),
            ('marimba = "| [C5 C5]:4 |"', "a note twice"),
            ('marimba = "| [C5 E5:4 |"', "a chord ends with ]"),
            ('marimba = "| [C5 X5]:4 |"', "bad note"),
            ('marimba = "| [C5 E9]:4 |"', "out of the marimba's range"),
            ('marimba = "| [C5 E5]:2~ [C5 G5]:2 |"', "tied to another note"),
            ('marimba = "| [C5 E5]:2~ C5:2 |"', "tied to another note"),
        ]:
            with self.subTest(part):
                self.assertTrue(any(why in p for p in self.problems(part)), self.problems(part))

    def test_grid_and_numbered_parts(self):
        parts = "\n".join(f'{k} = "| {v}:48 |"' for k, v in [
            ("trumpet", "C5"), ("trumpet_2", "E4"), ("trumpet_8", "G4"), ("tenor_sax", "Bb1"),
            ("baritone_sax", "B5"), ("mellophone", "F4"), ("flute", "B7"), ("clarinet", "D4"),
            ("marimba", "C6"), ("snare_drum_2", "S"), ("tambourine_2", "T")])
        self.assertEqual(self.problems(parts, "[[1, 48]]", "grid = 12\n"), [])
        # A bar up to 16 quarter notes of the grid's steps.
        self.assertEqual(self.problems('trumpet = "| C5:192 |"', "[[1, 192]]", "grid = 12\n"), [])
        self.assertEqual(self.problems('trumpet = "| C5:64 |"', "[[1, 64]]"), [])
        for parts, meter, head, why in [
            ('trumpet = "| C5:193 |"', "[[1, 193]]", "grid = 12\n", "meter: 193 is not within 1 to 192"),
            ('trumpet = "| C5:65 |"', "[[1, 65]]", "", "meter: 65 is not within 1 to 64"),
            ('trumpet = "| C5:4 |"', "[[1, 4]]", "grid = 5\n", "grid: one of"),
            ('trumpet = "| C5:4 |"', "[[1, 4]]", "grid = 4.0\n", "grid: one of"),
            ('trumpet = "| C5:4 |"', "[[1, 4]]", 'grid = "8"\n', "grid: one of"),
        ]:
            with self.subTest(meter=meter, head=head):
                self.assertTrue(any(why in p for p in self.problems(parts, meter, head)),
                                self.problems(parts, meter, head))

    def test_ranges_are_the_mods(self):
        source = (HERE.parent / "both/instruments/src/instrument.rs").read_text()
        body = source[source.index("pub fn range(self)"):]
        body = body[:body.index("\n    }\n")]
        for name, low, high in re.findall(r"Instrument::(\w+) => \((\d+), (\d+)\)", body):
            if low == high == "0":
                continue  # the drums
            snake = re.sub(r"(?<!^)([A-Z])", r"_\1", name).lower()
            self.assertEqual(morceau.RANGES[snake], (int(low), int(high)), name)

    def test_hits_are_the_mods(self):
        src = HERE.parent / "both/instruments/src"
        tunes = (src / "tunes.rs").read_text()
        for name, letter in re.findall(r'\(Instrument::(\w+), "(\w)"\) => Hit::', tunes):
            snake = re.sub(r"(?<!^)([A-Z])", r"_\1", name).lower()
            self.assertIn(letter, morceau.HITS[snake], name)
        hand = (src / "percussion.rs").read_text()
        tokens = re.findall(r'\(Instrument::(\w+), "(\w)", Hit::', hand)
        self.assertEqual(len(tokens), 19)
        for name, letter in tokens:
            self.assertIn(letter, morceau.HITS[name.lower()], name)
        self.assertEqual(sum(len(morceau.HITS[i]) for i in morceau.HAND), len(tokens))
        accessories = (src / "instrument.rs").read_text()
        accessories = accessories[accessories.index("pub const ACCESSORY_HITS"):]
        accessories = accessories[:accessories.index("];")]
        self.assertEqual(re.findall(r'"(\w+)"', accessories), morceau.ACCESSORY_HITS)


if __name__ == "__main__":
    unittest.main()
