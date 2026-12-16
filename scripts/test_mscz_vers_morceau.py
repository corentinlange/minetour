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
        cls.text, cls.report = morceau.convert(path)
        cls.tune = tomllib.loads(cls.text)
        cls.out = Path(cls.dir.name) / "essai.toml"
        cls.out.write_text(cls.text)

    @classmethod
    def tearDownClass(cls):
        cls.dir.cleanup()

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
        text, _ = morceau.convert(Path(self.dir.name) / "essai.mscx", accessories=True)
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
        tune, report = self.convert()
        self.assertEqual(tune["tempo"], [[1, 75]])
        sax = bars_of(tune["parts"]["alto_sax"])
        # The triplet loses a note, the swing is lost.
        self.assertEqual(sax[0], "C5:4 C5 C5 C5:1 E5 -:2")
        self.assertEqual(sax[1], "E5:1 F5 G5:2 C5:4 A4:8")
        self.assertIn("played straight, --finesse 3 keeps it", report)
        self.assertIn("« Marimba » (Marimba / Marimba) -> left out", report)

    def test_in_thirds_of_a_sixteenth(self):
        tune, report = self.convert(finesse=3)
        # The first bar's three first beats stay in sixteenths at 75, for the
        # dancers; the rest of the tune is in thirds of a sixteenth, at 225.
        self.assertEqual(tune["tempo"], [[1, 75], [2, 225]])
        self.assertEqual(tune["meter"], [[1, 12], [3, 48]])
        sax = bars_of(tune["parts"]["alto_sax"])
        self.assertEqual(sax[:2], ["C5:4 C5 C5", "C5:2 D5 E5 -:6"])
        # Swung: long and short sixteenths; the grace note just before C5.
        self.assertEqual(sax[2], "E5:4 F5:2 G5:5 D5:1 C5:12 A4:24")
        self.assertIn("the first bar split after 3 beats", report)

    def test_named_keys_cymbals_and_mallets(self):
        tune, report = self.convert(finesse=3, choices=["Marimba=trumpet"], measures=["Marimba=2"],
                                    transposes=["Marimba=-12"])
        # The rim shot by its name, the visual stroke silent.
        self.assertEqual(bars_of(tune["parts"]["snare_drum"])[0], "R:4 -:8")
        self.assertIn("key 60 left out", report)
        self.assertEqual(bars_of(tune["parts"]["bass_drum"])[0], "c:4 -:8")
        # Only the second measure of the marimba, an octave down, short.
        trumpet = bars_of(tune["parts"]["trumpet"])
        self.assertEqual(trumpet[0], "-:12")
        self.assertEqual(trumpet[2], "F4:3 -:45")

    def test_glissando(self):
        first, last = morceau.Note(0, 12, 65), morceau.Note(12, 24, 58)
        notes = [first]
        morceau.slide(first, last, notes, Counter())
        self.assertEqual([(n.start, n.end, n.what) for n in notes],
                         [(0, 6, 65), (6, 7, 64), (7, 8, 63), (8, 9, 62), (9, 10, 61), (10, 11, 60),
                          (11, 12, 59)])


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
    def problems(self, parts, meter="[[1, 4]]"):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "t.toml"
            path.write_text(f'format = 1\nid = "t"\nname = "T"\nlooping = false\n'
                            f"tempo = [[1, 120]]\nmeter = {meter}\n[parts]\n{parts}\n")
            return morceau.check(path)[0]

    def test_good(self):
        self.assertEqual(self.problems('trumpet = "| Bb4:2 C5~ | C5:2 @p -:2 |"\nbass_drum = "| X:4 | B:2 c |"'), [])
        self.assertEqual(self.problems('trumpet = "| C5:4 | C5:2 C5 C5 C5 |"', "[[1, 4], [2, 8]]"), [])
        # Bar lines one after the other are one, as the mod reads them.
        self.assertEqual(self.problems('trumpet = "| C5:4 | | C5:4 |"'), [])
        self.assertEqual(self.problems('snare_drum = "| S:2 +charleston_ouvert |"\nguiro = "| L:2 g |"'), [])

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
        ]:
            with self.subTest(part):
                self.assertTrue(any(why in p for p in self.problems(part)), self.problems(part))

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
