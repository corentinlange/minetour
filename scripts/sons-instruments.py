#!/usr/bin/env python3
"""Builds the sounds of the instruments mod from CC0 samples (sources and
processing are listed in both/instruments/CREDITS.md).

Needs ffmpeg, and oggenc (vorbis-tools: brew install vorbis-tools) unless
ffmpeg was built with libvorbis, which Homebrew's is not. The source WAVs are downloaded once into
$MINETOUR_SONS (default ~/.cache/minetour-sons). Writes
both/instruments/assets/instruments/sounds/ and sounds.json; running it again
gives the same files.

Every pitched instrument has several roots: the game plays a note from the
nearest one with pitch 2^((note - root) / 12), at most 5 semitones away in the
instrument's usual range; the octaves the Octave enchantment adds past it go
further (7 semitones at the bottom, up to 11 at the trumpet's, mellophone's and
flute's top, 10 at the tenor saxophone's bottom: the libraries have no lower or
higher notes). Each sound exists
in five quality grades, g0 (dull, noisy) to g4 (clean, warm, with a hall).
"""
import array
import json
import math
import os
import random
import shutil
import subprocess
import sys
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "both/instruments/assets/instruments"
SOUNDS = ASSETS / "sounds"
CACHE = Path(os.environ.get("MINETOUR_SONS", Path.home() / ".cache/minetour-sons"))
RATE = 44100

REPOS = {
    "vsco": ("VSCO-2-CE", "440300901dfe9275fd84e0b7763af1f8443ae62e"),
    "vcsl": ("VCSL", "c1ea7bcc3c7309650ab0da9d15c9cd1fbc4a4c7e"),
}


def trumpet(note, layer=3):
    return "vsco", f"Brass/Trumpet/sus/Sum_SHTrumpet_sus_{note}_v{layer}_rr1.wav"


def trombone(note):
    return "vsco", f"Brass/Tenor Trombone/sus/tenortbn_sus_{note}_v3_1.wav"


def horn(note, layer):
    return "vsco", f"Brass/F Horn/sus/MOHorn_sus_{note}_v{layer}_1.wav"


def tuba(note, layer=3):
    return "vsco", f"Brass/Tuba/sus/Tuba3_sus_{note}_v{layer}_rr1_Mid.wav"


def tenor_sax(note):
    return "vcsl", f"Aerophones/Reed Aerophones/Tenor Saxophone/Non-Vibrato/BrettTenor_NV_Main_{note}_vl3_rr1.wav"


def saxello(note):
    return "vcsl", f"Aerophones/Reed Aerophones/Saxello/Non-Vibrato/BrettSaxello_SusNV_MainSpirit_{note}_vl3_rr1.wav"


def flute(note):
    return "vsco", f"Woodwinds/Flute/susvib/LDFlute_susvib_{note}_v1_1.wav"


def clarinet(note):
    return "vsco", f"Woodwinds/Clarinet/susLong/DCClar_susLong_{note}_v3_rr1_sum.wav"


def marimba(note):
    return "vcsl", f"Idiophones/Struck Idiophones/Marimba/Marimba_hit_Outrigger_{note}_loud_01.wav"


def vsco_drum(path):
    return "vsco", "VSCO 1 Percussion/" + path


def vcsl_struck(path):
    return "vcsl", "Idiophones/Struck Idiophones/" + path


# Tone corrections so that roots taken from other instruments, or brighter
# recordings, blend in with their neighbours.
MELLOW = "lowpass=f=5000:p=1,equalizer=f=2500:t=o:w=1.5:g=-3"
EUPHONIUM_TUBA = MELLOW + ",bass=g=-2:f=120"
EUPHONIUM_TROMBONE = MELLOW + ",lowpass=f=1200"
TROMBONE_TRUMPET = "treble=g=-2:f=2500"
SAX_TENOR = "bass=g=-3:f=200"
SAX_SAXELLO = "bass=g=2:f=300,treble=g=-2:f=3000"
BARITONE = "bass=g=2:f=150,treble=g=-2:f=2500"
# The tenor saxophone's E3 file (it sounds E4) is darker than its neighbours.
SAX_E3 = "treble=g=5:f=1500"
# The horn brightened, the trumpet darkened: they meet at C4.
MELLOPHONE_HORN = "treble=g=6:f=1500"
MELLOPHONE_TRUMPET = "lowpass=f=3000,treble=g=-3:f=2000"

# Note names in the file names are one octave below concert pitch: the trumpet's
# "F2" sounds F3, MIDI 53.
PITCHED = {
    "trumpet": {
        "level": -19,
        "roots": {
            53: (trumpet("F2"), ""),
            57: (trumpet("A2"), ""),
            60: (trumpet("C3"), ""),
            63: (trumpet("D#3"), ""),
            67: (trumpet("G3"), ""),
            70: (trumpet("A#3"), ""),
            74: (trumpet("D4"), ""),
            77: (trumpet("F4"), ""),
            81: (trumpet("A4"), ""),
            84: (trumpet("C5"), ""),
        },
        "crack": 67,
    },
    "trombone": {
        "level": -18,
        "roots": {
            39: (trombone("D#1"), ""),
            41: (trombone("F1"), ""),
            46: (trombone("A#1"), ""),
            50: (trombone("D2"), ""),
            53: (trombone("F2"), ""),
            60: (trombone("C3"), ""),
            63: (trombone("D#3"), ""),
            65: (trombone("F3"), ""),
            74: (trumpet("D4", 1), TROMBONE_TRUMPET),
            77: (trumpet("F4", 1), TROMBONE_TRUMPET),
        },
        "crack": 53,
    },
    "euphonium": {
        "level": -18,
        "roots": {
            34: (tuba("A#0"), EUPHONIUM_TUBA),
            39: (tuba("D#1"), EUPHONIUM_TUBA),
            41: (tuba("F1"), EUPHONIUM_TUBA),
            46: (horn("A#1", 3), MELLOW),
            50: (horn("D2", 4), MELLOW),
            53: (horn("F2", 3), MELLOW),
            57: (horn("A2", 3), MELLOW),
            60: (horn("C3", 4), MELLOW),
            63: (trombone("D#3"), EUPHONIUM_TROMBONE),
            65: (trombone("F3"), EUPHONIUM_TROMBONE),
            74: (horn("D4", 1), MELLOW),
            77: (horn("F4", 1), MELLOW),
        },
        "crack": 53,
    },
    "sousaphone": {
        "level": -16,
        "roots": {
            29: (tuba("F0", 1), ""),
            34: (tuba("A#0"), ""),
            39: (tuba("D#1"), ""),
            41: (tuba("F1"), ""),
            46: (tuba("A#1"), ""),
            50: (tuba("D2"), ""),
            53: (tuba("F2"), "lowpass=f=2500"),
            58: (tuba("A#2"), ""),
            62: (tuba("D3", 1), ""),
        },
        "crack": 41,
    },
    "alto_sax": {
        "level": -18,
        "roots": {
            46: (tenor_sax("A#1"), SAX_TENOR),
            50: (tenor_sax("D2"), SAX_TENOR),
            54: (tenor_sax("F#2"), SAX_TENOR),
            58: (tenor_sax("A#2"), SAX_TENOR + ",treble=g=-5:f=1500"),
            62: (tenor_sax("D3"), SAX_TENOR),
            66: (saxello("F#3"), SAX_SAXELLO),
            70: (saxello("A#3"), SAX_SAXELLO),
            74: (saxello("D4"), SAX_SAXELLO),
            78: (saxello("F#4"), SAX_SAXELLO),
            88: (saxello("E5"), SAX_SAXELLO),
        },
        "crack": 62,
    },
    "tenor_sax": {
        "level": -18,
        "roots": {
            44: (tenor_sax("G#1"), ""),
            48: (tenor_sax("C2"), ""),
            52: (tenor_sax("E2"), ""),
            56: (tenor_sax("G#2"), ""),
            60: (tenor_sax("C3"), ""),
            64: (tenor_sax("E3"), SAX_E3),
            68: (tenor_sax("G#3"), ""),
            72: (tenor_sax("C4"), ""),
            76: (tenor_sax("E4"), ""),
            80: (tenor_sax("G#4"), ""),
        },
        "crack": 56,
    },
    # The tenor saxophone played a fifth lower: "pitch" slows the source down
    # before the note is cut, so the roots are the tenor's notes minus 7.
    "baritone_sax": {
        "level": -17,
        "pitch": 2 ** (-7 / 12),
        "roots": {
            37: (tenor_sax("G#1"), BARITONE),
            41: (tenor_sax("C2"), BARITONE),
            45: (tenor_sax("E2"), BARITONE),
            49: (tenor_sax("G#2"), BARITONE),
            53: (tenor_sax("C3"), BARITONE),
            57: (tenor_sax("E3"), SAX_E3 + "," + BARITONE),
            61: (tenor_sax("G#3"), BARITONE),
            65: (tenor_sax("C4"), BARITONE),
            69: (tenor_sax("E4"), BARITONE),
            73: (tenor_sax("G#4"), BARITONE),
        },
        "crack": 49,
    },
    "mellophone": {
        "level": -19,
        "roots": {
            50: (horn("D2", 3), MELLOPHONE_HORN),
            53: (horn("F2", 3), MELLOPHONE_HORN),
            57: (horn("A2", 3), MELLOPHONE_HORN),
            60: (trumpet("C3"), MELLOPHONE_TRUMPET),
            63: (trumpet("D#3"), MELLOPHONE_TRUMPET),
            67: (trumpet("G3"), MELLOPHONE_TRUMPET),
            70: (trumpet("A#3"), MELLOPHONE_TRUMPET),
            74: (trumpet("D4"), MELLOPHONE_TRUMPET),
            77: (trumpet("F4"), MELLOPHONE_TRUMPET),
            84: (trumpet("C5"), MELLOPHONE_TRUMPET),
        },
        "crack": 60,
    },
    "flute": {
        "level": -20,
        "roots": {
            60: (flute("C3"), ""),
            64: (flute("E3"), ""),
            69: (flute("A3"), ""),
            72: (flute("C4"), ""),
            76: (flute("E4"), ""),
            81: (flute("A4"), ""),
            84: (flute("C5"), ""),
            88: (flute("E5"), ""),
            96: (flute("C6"), ""),
        },
        "crack": 72,
    },
    # The file named F#5 sounds F6 (measured).
    "clarinet": {
        "level": -19,
        "roots": {
            50: (clarinet("D2"), ""),
            58: (clarinet("A#2"), ""),
            62: (clarinet("D3"), ""),
            65: (clarinet("F3"), ""),
            70: (clarinet("A#3"), ""),
            74: (clarinet("D4"), ""),
            77: (clarinet("F4"), ""),
            82: (clarinet("A#4"), ""),
            86: (clarinet("D5"), ""),
            89: (clarinet("F#5"), ""),
        },
        "crack": 65,
    },
    # Struck: each root rings out on its own (STRUCK_LENGTH), no breath noise;
    # its crack is a dead stroke.
    "marimba": {
        "level": -21,
        "struck": True,
        "roots": {
            48: (marimba("C2"), ""),
            55: (marimba("G2"), ""),
            59: (marimba("B2"), ""),
            65: (marimba("F3"), ""),
            72: (marimba("C4"), ""),
            79: (marimba("G4"), ""),
            83: (marimba("B4"), ""),
            89: (marimba("F5"), ""),
            96: (marimba("C6"), ""),
        },
        "crack": 65,
    },
}

NOTE_LENGTH = 2.0
NOTE_FADE = 0.35
STRUCK_LENGTH = 1.8
STRUCK_FADE = 0.5
# Cracks that squeak an octave up (reeds, flute) instead of a fifth (brass).
SQUEAKS = {"alto_sax", "tenor_sax", "baritone_sax", "flute", "clarinet"}

# hit: (source, RMS level over the first 0.3 s, length in seconds, fade out
# [, filters])
DRUMS = {
    "bass_drum": {
        "forte": (vsco_drum("drums/bass/bdrum_ff_1.wav"), -19, 1.2, 0.4),
        "piano": (vsco_drum("drums/bass/bdrum_p_1.wav"), -27, 1.2, 0.4),
        "muted": (vsco_drum("drums/bass/bdrum_muted_ff_1.wav"), -21, 0.8, 0.3),
        "cymbal": (vcsl_struck("Clash Cymbals 1/cymbal_crash1_mf2.wav"), -24, 2.0, 0.7),
    },
    "snare_drum": {
        "hit": (vsco_drum("drums/snare/drum3_marching/snare3_f_1.wav"), -22, 1.2, 0.15),
        "accent": (vsco_drum("drums/snare/drum3_marching/snare3_fff_1.wav"), -19, 0.7, 0.3),
        "ghost": (vsco_drum("drums/snare/drum3_marching/snare3_p_1.wav"), -31, 1.2, 0.15),
        "rimshot": (vsco_drum("drums/snare/drum3_marching/snare3_rimshot_ff_1.wav"), -22.5, 1.2, 0.15),
        "click": (vsco_drum("drums/snare/drum3_marching/snare3_click_1.wav"), -28, 1.2, 0.1),
    },
    # The accessories mounted on the drums (src/percussion.rs), by their ids.
    "kit": {
        "cloche": (vcsl_struck("Cowbells/Cowbell1_Normal_v3_rr1_Mid.wav"), -22, 0.8, 0.3),
        "crash": (vcsl_struck("Suspended Cymbal 1/susCymb1_hit_stick_f1.wav"), -24, 2.0, 0.7),
        "ride": (vcsl_struck("Suspended Cymbal 2/susCymb2_hit_stick_mp1.wav"), -25, 1.6, 0.6),
        "charleston": (vcsl_struck("Hi-Hat Cymbal/HiHat_HitC_v3_rr1_Mid.wav"), -24, 0.4, 0.15),
        "charleston_ouvert": (vcsl_struck("Hi-Hat Cymbal/HiHat_HitO_rr1_Mid.wav"), -24, 1.0, 0.4),
        # A clash cymbal, thinned and cut short.
        "splash": (vcsl_struck("Clash Cymbals 2/cymbal_crash2_mp1.wav"), -25, 0.9, 0.5, "highpass=f=900"),
        "woodblock": (vcsl_struck("Woodblock/wood_click_f_rr1.wav"), -22, 0.4, 0.1),
        "tambourin": (vcsl_struck("Tambourine 1/Tamb1_Hit_v2_rr1_Mid.wav"), -24, 0.6, 0.2),
        "agogo": (vcsl_struck("Agogo Bells/Agogo_High_v3_rr1_Mid.wav"), -24, 0.8, 0.3),
    },
    # The hand percussions.
    "tambourine": {
        "hit": (vcsl_struck("Tambourine 1/Tamb1_Hit_v2_rr1_Mid.wav"), -23, 0.7, 0.2),
        "soft": (vcsl_struck("Tambourine 1/Tamb1_Hit_v1_rr1_Mid.wav"), -29, 0.6, 0.2),
        "shake": (vcsl_struck("Tambourine 1/Tamb1_Shake_rr1_Mid.wav"), -24, 0.6, 0.2),
        "roll": (vcsl_struck("Tambourine 1/Tamb1_Roll_v2_rr1_Mid.wav"), -24, 1.5, 0.4),
    },
    "maracas": {
        "down": (vcsl_struck("Shaker, Small/Mid_ShakerHighFaster_Down_rr1.wav"), -24, 0.4, 0.1),
        "up": (vcsl_struck("Shaker, Small/Mid_ShakerHighFaster_Up_rr1.wav"), -27, 0.4, 0.1),
        "double": (vcsl_struck("Shaker, Small/Mid_ShakerDouble_Down_rr1.wav"), -24, 0.5, 0.1),
        "roll": (vcsl_struck("Shaker, Small/Mid_Shaker_Roll_Fast_rr1.wav"), -25, 1.2, 0.3),
    },
    "triangle": {
        "open": (vcsl_struck("Triangles/Triangle1_Hit_v2_rr1_Mid.wav"), -26, 2.0, 0.7),
        "soft": (vcsl_struck("Triangles/Triangle1_Hit_v1_rr1_Mid.wav"), -31, 1.6, 0.6),
        "muted": (vcsl_struck("Triangles/Triangle1_HitM_v1_rr2_Mid.wav"), -27, 0.4, 0.1),
        "roll": (vcsl_struck("Triangles/Triangle1_Roll_rr1_Mid.wav"), -27, 2.0, 0.6),
    },
    "claves": {
        "hit": (vcsl_struck("Claves/Claves1_Hit_v3_rr1_Mid.wav"), -26, 0.4, 0.1),
        "soft": (vcsl_struck("Claves/Claves1_Hit_v1_rr1_Mid.wav"), -31, 0.4, 0.1),
        "high": (vcsl_struck("Claves/Claves2_Hit_v3_rr1_Mid.wav"), -24, 0.4, 0.1),
    },
    "guiro": {
        "long": (vcsl_struck("Guiro/Guiro_Slow_rr2_Mid.wav"), -25, 1.0, 0.2),
        "short": (vcsl_struck("Guiro/Guiro_Hit_rr1_Mid.wav"), -24, 0.4, 0.1),
        "fast": (vcsl_struck("Guiro/Guiro_Fast_rr1_Mid.wav"), -24, 0.6, 0.15),
        "scratch": (vcsl_struck("Guiro/Guiro_Med_rr1_Mid.wav"), -24, 0.8, 0.2),
    },
}

# Two hits mixed: (source, level, pitch, filters).
BONKS = {
    "trumpet": [
        (vcsl_struck("Brake Drum/BrakeDrum1_Hammer_v3_rr1_Mid.wav"), -17, 0.75, "lowpass=f=3000"),
        (("vsco", "Brass/Trumpet/stac/Sum_SHTrumpet_stac_F2_v3_rr1.wav"), -21, 1, ""),
    ],
    "trombone": [
        (vcsl_struck("Anvil/Anvil_Hit2_v3_rr1_Mid.wav"), -17, 0.6, "lowpass=f=2500"),
        (("vsco", "Brass/Tenor Trombone/stac/tenortbn_stac_F1_v4_rr1.wav"), -20, 1, ""),
    ],
    "euphonium": [
        (vcsl_struck("Brake Drum/BrakeDrum1_Hammer_v3_rr1_Mid.wav"), -17, 0.55, "lowpass=f=2500"),
        (("vsco", "Brass/F Horn/stac/MOHorn_stac_A#1_v3_rr1.wav"), -20, 1, MELLOW),
    ],
    "sousaphone": [
        (vcsl_struck("Anvil/Anvil_Hit3_v3_rr1_Mid.wav"), -17, 0.45, "lowpass=f=2000"),
        (("vsco", "Brass/Tuba/stac/Tuba3_stac_A#0_v2_rr1_Sum.wav"), -18, 1, ""),
    ],
    "alto_sax": [
        (vcsl_struck("Brake Drum/BrakeDrum2_Hammer1_v2_rr1_Mid.wav"), -17, 0.8, "lowpass=f=3000"),
        (("vcsl", "Aerophones/Reed Aerophones/Tenor Saxophone/Staccato/BrettTenor_Staccato_Main_G#1_vl2_rr1.wav"), -20, 1, ""),
    ],
    "tenor_sax": [
        (vcsl_struck("Brake Drum/BrakeDrum2_Hammer3_v3_rr1_Mid.wav"), -17, 0.7, "lowpass=f=3000"),
        (("vcsl", "Aerophones/Reed Aerophones/Tenor Saxophone/Staccato/BrettTenor_Staccato_Main_C2_vl2_rr1.wav"), -20, 1, ""),
    ],
    "baritone_sax": [
        (vcsl_struck("Anvil/Anvil_Hit1_v3_rr1_Mid.wav"), -17, 0.55, "lowpass=f=2500"),
        (("vcsl", "Aerophones/Reed Aerophones/Tenor Saxophone/Staccato/BrettTenor_Staccato_Main_A#1_vl2_rr5.wav"),
         -19, 2 ** (-7 / 12), BARITONE),
    ],
    "mellophone": [
        (vcsl_struck("Brake Drum/BrakeDrum1_Hammer_v3_rr1_Mid.wav"), -17, 0.9, "lowpass=f=3500"),
        (("vsco", "Brass/F Horn/stac/MOHorn_stac_C3_v3_rr1.wav"), -20, 1, MELLOPHONE_HORN),
    ],
    "flute": [
        (vcsl_struck("Brake Drum/BrakeDrum2_Hammer1_v2_rr1_Mid.wav"), -18, 1.2, "lowpass=f=5000"),
        (("vsco", "Woodwinds/Flute/stac/LDFlute_stac_C4_v3_rr1.wav"), -21, 1, ""),
    ],
    "clarinet": [
        (vcsl_struck("Woodblock/wood_click_ff.wav"), -18, 0.6, ""),
        (("vsco", "Woodwinds/Clarinet/stac/DCClar_stac_D2_v3_rr1_sum.wav"), -20, 1, ""),
    ],
    "marimba": [
        (vcsl_struck("Woodblock/wood_click_f_rr2.wav"), -18, 0.5, ""),
        (marimba("C2"), -20, 1, ""),
    ],
    "bass_drum": [
        (vsco_drum("drums/bass/bdrum_muted_fff_1.wav"), -17, 1, "lowpass=f=4000"),
        (vcsl_struck("Slapstick/slapstick_rr2.wav"), -22, 1, ""),
    ],
    "snare_drum": [
        (vsco_drum("drums/snare/drum3_marching/snare3_rimshot_ff_1.wav"), -20, 1, ""),
        (vcsl_struck("Slapstick/slapstick_rr3.wav"), -20, 1, ""),
    ],
    "tambourine": [
        (vcsl_struck("Tambourine 1/Tamb1_Hit_v2_rr1_Mid.wav"), -18, 1, ""),
        (vcsl_struck("Slapstick/slapstick_rr2.wav"), -21, 1, ""),
    ],
    "maracas": [
        (vcsl_struck("Shaker, Small/Mid_Shaker_Slap_rr1.wav"), -18, 1, ""),
        (vcsl_struck("Woodblock/wood_click_ff.wav"), -21, 0.7, ""),
    ],
    "triangle": [
        (vcsl_struck("Triangles/Triangle1_Hit_v2_rr2_Mid.wav"), -19, 0.9, ""),
        (vcsl_struck("Brake Drum/BrakeDrum1_Hammer_v3_rr1_Mid.wav"), -19, 1.2, "lowpass=f=4000"),
    ],
    "claves": [
        (vcsl_struck("Claves/Claves2_Hit_v3_rr1_Mid.wav"), -18, 0.8, ""),
        (vcsl_struck("Slapstick/slapstick_rr1.wav"), -21, 1, ""),
    ],
    "guiro": [
        (vcsl_struck("Guiro/Guiro_Hit_rr2_Mid.wav"), -18, 1, ""),
        (vcsl_struck("Slapstick/slapstick_rr3.wav"), -21, 0.8, ""),
    ],
}
BONK_LENGTH = 0.55

# The five grades, worst to best. highpass: (Hz, Hz for the bass instruments, so
# that they stay audible); hiss: breath noise, dB under the note (not on drums);
# drive: dB pushed into a soft clipper.
GRADES = [
    {"highpass": (90, 60), "lowpass": 2200, "hiss": -32, "drive": 9, "eq": "equalizer=f=500:t=o:w=1:g=4", "reverb": None},
    {"highpass": (60, 35), "lowpass": 3500, "hiss": -40, "drive": 4, "eq": "equalizer=f=500:t=o:w=1:g=2", "reverb": None},
    {"highpass": (30, 25), "lowpass": 7000, "hiss": -58, "drive": 0, "eq": "", "reverb": None},
    {"highpass": (25, 20), "lowpass": None, "hiss": None, "drive": 0, "eq": "", "reverb": "room"},
    {"highpass": (25, 20), "lowpass": None, "hiss": None, "drive": 0,
     "eq": "bass=g=2.5:f=180,equalizer=f=3000:t=o:w=1.2:g=1.5", "reverb": "hall"},
]
LOW_INSTRUMENTS = {"euphonium", "sousaphone", "baritone_sax", "bass_drum"}
HISS_BAND = "highpass=f=800,lowpass=f=5000"

# name: (decay time RT60, dry, wet, extra length of the file)
REVERBS = {"room": (0.35, 0.92, 0.12, 0.2), "hall": (1.1, 0.85, 0.2, 0.5)}


def fetch(source):
    repo, path = source
    name, commit = REPOS[repo]
    local = CACHE / name / path
    if not local.exists():
        local.parent.mkdir(parents=True, exist_ok=True)
        url = f"https://raw.githubusercontent.com/sgossner/{name}/{commit}/{urllib.parse.quote(path)}"
        print("download", url)
        part = local.with_suffix(".part")
        urllib.request.urlretrieve(url, part)
        part.rename(local)
    return local


def ffmpeg(*args, data=None):
    result = subprocess.run(["ffmpeg", "-v", "error", "-nostdin", *args], input=data,
                            capture_output=True, check=False)
    if result.returncode != 0:
        sys.exit(result.stderr.decode())
    return result.stdout


def samples(raw):
    return array.array("f", raw)


def decode(path):
    return samples(ffmpeg("-i", str(path), "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"))


def db(x):
    return 20 * math.log10(max(x, 1e-9))


def rms_db(sound, start, seconds):
    part = sound[start:start + int(seconds * RATE)]
    return db(math.sqrt(sum(x * x for x in part) / max(len(part), 1)))


def peak_db(sound):
    return db(max(max(sound), -min(sound)))


class Source:
    """A downloaded sample: where its attack starts and how loud it is."""

    def __init__(self, source):
        self.path = fetch(source)
        sound = decode(self.path)
        peak = max(max(sound), -min(sound))
        first = next(i for i, x in enumerate(sound) if abs(x) > 0.05 * peak)
        start = max(first - int(0.002 * RATE), 0)
        self.onset = start / RATE
        self.length = (len(sound) - start) / RATE
        self.attack = sound[start:start + RATE]

    def level(self, window):
        """RMS level in dBFS of the first `window` seconds."""
        return rms_db(self.attack, 0, window)


def source_chain(src, window, length, level, filters="", fade=None, pitch=1):
    """The filter chain that cuts a source at its attack, sets its level and
    fades it out at the end. A pitch under 1 plays the source slower and lower."""
    gain = level - src.level(window * pitch)
    length = min(length, src.length / pitch)
    fade = min(fade or 0.1, length / 3)
    chain = (f"aformat=sample_rates={RATE}:channel_layouts=mono,"
             f"atrim=start={src.onset:.5f}:duration={length * pitch:.4f},asetpts=PTS-STARTPTS,"
             f"volume={gain:.3f}dB")
    if pitch != 1:
        chain += f",asetrate={RATE * pitch:.0f},aresample={RATE}"
    if filters:
        chain += "," + filters
    chain += f",afade=t=in:d=0.003,afade=t=out:st={length - fade:.4f}:d={fade:.4f}"
    return chain, length


def hiss(level, length, fade, seed):
    """Breath noise at about `level` dBFS, with the note's fades."""
    return (f"anoisesrc=r={RATE}:c=pink:seed={seed}:d={length:.4f}:a=1,"
            f"{HISS_BAND},volume={level - HISS_LEVEL:.3f}dB,"
            f"afade=t=in:d=0.02,afade=t=out:st={length - fade:.4f}:d={fade:.4f}")


def impulse(path, rt60, seed):
    """Writes a reverb impulse response: decaying noise that gets darker,
    with unit energy, as raw 32-bit floats."""
    rnd = random.Random(seed)
    predelay = int(0.012 * RATE)
    n = int(rt60 * 1.2 * RATE)
    ir = [0.0] * n
    low = 0.0
    for i in range(predelay, n):
        t = (i - predelay) / RATE
        white = rnd.gauss(0, 1)
        low += (0.12 + 0.5 * math.exp(-t / 0.15)) * (white - low)
        ir[i] = 10 ** (-3 * t / rt60) * low
    norm = math.sqrt(sum(x * x for x in ir))
    with open(path, "wb") as f:
        array.array("f", (x / norm for x in ir)).tofile(f)


def graded(chain, length, fade, level, grade, low, seed, noise=True):
    """Adds the grade's treatment to a sound. Returns the filter graph (input 0
    is the source, input 1 the impulse response)."""
    g = GRADES[grade]
    graph = f"[0:a]{chain},highpass=f={g['highpass'][1 if low else 0]}"
    if g["lowpass"]:
        graph += f",lowpass=f={g['lowpass']},lowpass=f={g['lowpass']}"
    if g["eq"]:
        graph += "," + g["eq"]
    graph += "[clean];"
    last = "clean"
    if noise and g["hiss"] is not None:
        graph += f"{hiss(level + g['hiss'], length, fade, seed)}[hiss];"
        graph += f"[{last}][hiss]amix=inputs=2:normalize=0[noisy];"
        last = "noisy"
    if g["drive"]:
        graph += f"[{last}]volume={g['drive']}dB,asoftclip=type=tanh,volume={-g['drive']}dB[driven];"
        last = "driven"
    if g["reverb"]:
        rt60, dry, wet, extra = REVERBS[g["reverb"]]
        total = length + extra
        graph += (f"[{last}]apad=pad_dur={extra:.3f},asplit[dry][wet];"
                  "[wet][1:a]afir=irnorm=-1:irgain=1[rev];"
                  f"[dry][rev]amix=inputs=2:weights='{dry} {wet}':normalize=0,"
                  f"atrim=duration={total:.4f},afade=t=out:st={total - 0.1:.4f}:d=0.1[wide];")
        last = "wide"
    return graph + f"[{last}]anull[out]"


def render(graph, src, reverb=None, extra_inputs=()):
    inputs = ["-i", str(src.path)]
    for other in extra_inputs:
        inputs += ["-i", str(other.path)]
    if reverb:
        inputs += ["-f", "f32le", "-ar", str(RATE), "-ac", "1", "-i", str(IMPULSES[reverb])]
    return samples(ffmpeg(*inputs, "-filter_complex", graph, "-map", "[out]",
                          "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"))


def write_ogg(sound, out, level, window):
    """Sets the RMS of the first `window` seconds to `level`, keeps the peak
    at -1 dBFS at most, and encodes the sound."""
    gain = level - rms_db(sound, 0, window)
    peak = peak_db(sound) + gain
    if peak > -1:
        WARNINGS.append(f"{out.relative_to(SOUNDS)}: peak {peak:.1f} dBFS, lowered")
        gain -= peak + 1
    out.parent.mkdir(parents=True, exist_ok=True)
    encode(sound, gain, out)


def encode(sound, gain, out):
    """Encodes to mono Ogg Vorbis, quality 3, with ffmpeg's libvorbis or else
    with oggenc (Homebrew's ffmpeg has no libvorbis)."""
    raw = ["-f", "f32le", "-ar", str(RATE), "-ac", "1", "-i", "-", "-af", f"volume={gain:.3f}dB"]
    if ENCODER == "ffmpeg":
        ffmpeg(*raw, "-c:a", "libvorbis", "-q:a", "3", "-fflags", "+bitexact", "-flags:a", "+bitexact",
               "-map_metadata", "-1", "-y", str(out), data=sound.tobytes())
        return
    pcm = ffmpeg(*raw, "-f", "s16le", "-", data=sound.tobytes())
    subprocess.run(["oggenc", "-Q", "-r", "-B", "16", "-C", "1", "-R", str(RATE), "-q", "3", "-s", "1",
                    "-o", str(out), "-"], input=pcm, check=True)


def find_encoder():
    if b"libvorbis" in ffmpeg("-hide_banner", "-encoders"):
        return "ffmpeg"
    if shutil.which("oggenc"):
        return "oggenc"
    sys.exit("No Vorbis encoder: needs ffmpeg built with libvorbis, or oggenc (vorbis-tools).")


def build_note(instrument, root, grade):
    spec = PITCHED[instrument]
    source, color = spec["roots"][root]
    src = SOURCES[source]
    struck = spec.get("struck", False)
    window, length, fade = (0.3, STRUCK_LENGTH, STRUCK_FADE) if struck else (0.8, NOTE_LENGTH, NOTE_FADE)
    chain, length = source_chain(src, window, length, spec["level"], color, fade, spec.get("pitch", 1))
    graph = graded(chain, length, fade, spec["level"], grade,
                   instrument in LOW_INSTRUMENTS, root * 10 + grade, noise=not struck)
    sound = render(graph, src, GRADES[grade]["reverb"])
    write_ogg(sound, SOUNDS / instrument / f"g{grade}" / f"{root}.ogg", spec["level"], window)


def build_hit(instrument, hit, grade):
    source, level, length, fade, *filters = DRUMS[instrument][hit]
    src = SOURCES[source]
    chain, length = source_chain(src, 0.3, length, level, "".join(filters), fade)
    graph = graded(chain, length, fade, level, grade, instrument in LOW_INSTRUMENTS, grade, noise=False)
    sound = render(graph, src, GRADES[grade]["reverb"])
    write_ogg(sound, SOUNDS / instrument / f"g{grade}" / f"{hit}.ogg", level, 0.3)


def build_crack(instrument):
    """A cracked note: the note, a wobbly jump up, then a sputtering fall."""
    spec = PITCHED[instrument]
    root = spec["crack"]
    source, color = spec["roots"][root]
    src = SOURCES[source]
    level = spec["level"]
    if spec.get("struck"):
        build_dead_stroke(instrument, src, color, level)
        return
    jump = 2.0 if instrument in SQUEAKS else 1.5
    pitch = spec.get("pitch", 1)
    base = (f"aformat=sample_rates={RATE}:channel_layouts=mono,"
            f"atrim=start={src.onset:.5f}:duration={0.8 * pitch:g},asetpts=PTS-STARTPTS,"
            f"volume={level - src.level(0.8 * pitch):.3f}dB")
    if pitch != 1:
        base += f",asetrate={RATE * pitch:.0f},aresample={RATE}"
    if color:
        base += "," + color
    graph = (f"[0:a]{base},asplit=3[a][b][c];"
             "[a]atrim=duration=0.1[start];"
             f"[b]atrim=start=0.08:duration=0.5,asetpts=PTS-STARTPTS,asetrate={RATE * jump:.0f},"
             f"aresample={RATE},vibrato=f=14:d=0.7,atrim=duration=0.17[squeal];"
             f"[c]atrim=start=0.25:duration=0.4,asetpts=PTS-STARTPTS,asetrate={RATE * 0.95:.0f},"
             f"aresample={RATE},tremolo=f=22:d=0.8,atrim=duration=0.22[sputter];"
             "[start][squeal]acrossfade=d=0.02:c1=tri:c2=tri[jump];"
             "[jump][sputter]acrossfade=d=0.02:c1=tri:c2=tri[note];"
             f"{hiss(level - 22, 0.45, 0.12, 99)}[hiss];"
             "[note][hiss]amix=inputs=2:normalize=0:duration=first,highpass=f=100,"
             "volume=8dB,asoftclip=type=atan,volume=-8dB,"
             "afade=t=in:d=0.003,afade=t=out:st=0.33:d=0.12[out]")
    write_ogg(render(graph, src), SOUNDS / instrument / "crack.ogg", level, 0.3)


def build_dead_stroke(instrument, src, color, level):
    """A dead stroke: the mallet stays on the bar, so the note is muffled and
    choked at once."""
    chain = (f"aformat=sample_rates={RATE}:channel_layouts=mono,"
             f"atrim=start={src.onset:.5f}:duration=0.25,asetpts=PTS-STARTPTS,"
             f"volume={level - src.level(0.1):.3f}dB")
    if color:
        chain += "," + color
    graph = (f"[0:a]{chain},lowpass=f=1500,lowpass=f=1500,highpass=f=60,"
             "afade=t=in:d=0.002,afade=t=out:st=0.01:d=0.2:curve=exp[out]")
    write_ogg(render(graph, src), SOUNDS / instrument / "crack.ogg", level, 0.1)


def build_bonk(instrument):
    """Two hits at once: a metal (or drum) hit and a short blat."""
    parts = BONKS[instrument]
    srcs = [SOURCES[source] for source, *_ in parts]
    graph = ""
    for i, ((source, level, pitch, filters), src) in enumerate(zip(parts, srcs)):
        graph += (f"[{i}:a]aformat=sample_rates={RATE}:channel_layouts=mono,"
                  f"atrim=start={src.onset:.5f}:duration=1,asetpts=PTS-STARTPTS,"
                  f"volume={level - src.level(0.15):.3f}dB")
        if pitch != 1:
            graph += f",asetrate={RATE * pitch:.0f},aresample={RATE}"
        if filters:
            graph += "," + filters
        graph += f",atrim=duration={BONK_LENGTH}[p{i}];"
    graph += (f"[p0][p1]amix=inputs=2:normalize=0:duration=longest,highpass=f=35,"
              f"afade=t=in:d=0.002,afade=t=out:st={BONK_LENGTH - 0.25}:d=0.25[out]")
    sound = render(graph, srcs[0], extra_inputs=srcs[1:])
    # -16 dB RMS, unless the peak (drum bonks are all attack) passes -1.5 dBFS.
    level = min(-16, rms_db(sound, 0, 0.3) - peak_db(sound) - 1.5)
    write_ogg(sound, SOUNDS / "bonk" / f"{instrument}.ogg", level, 0.3)


def sounds_json():
    events = {}

    def add(event, name, subtitle):
        events[event] = {"sounds": [{"name": f"instruments:{name}"}],
                         "subtitle": f"subtitles.instruments.{subtitle}"}

    for instrument, spec in PITCHED.items():
        for grade in range(5):
            for root in spec["roots"]:
                add(f"{instrument}.g{grade}.{root}", f"{instrument}/g{grade}/{root}", instrument)
        add(f"{instrument}.crack", f"{instrument}/crack", instrument)
    for instrument, hits in DRUMS.items():
        for grade in range(5):
            for hit in hits:
                add(f"{instrument}.g{grade}.{hit}", f"{instrument}/g{grade}/{hit}", instrument)
    for instrument in BONKS:
        add(f"bonk.{instrument}", f"bonk/{instrument}", "bonk")
    (ASSETS / "sounds.json").write_text(json.dumps(events, indent=2) + "\n")


def report():
    sizes = {}
    for path in SOUNDS.rglob("*.ogg"):
        key = path.relative_to(SOUNDS).parts[:2]
        key = key if key[1].startswith("g") else (key[0], "extra")
        sizes[key] = sizes.get(key, 0) + path.stat().st_size
    total = 0
    for instrument in sorted({k[0] for k in sizes}):
        row = {grade: size for (name, grade), size in sizes.items() if name == instrument}
        total += sum(row.values())
        cells = "  ".join(f"{grade} {size / 1024:5.0f}" for grade, size in sorted(row.items()))
        print(f"{instrument:11s} {sum(row.values()) / 1024:6.0f} KiB   {cells}")
    print(f"total       {total / 1024:6.0f} KiB")


def main():
    global ENCODER, SOURCES, IMPULSES, HISS_LEVEL, WARNINGS
    ENCODER = find_encoder()
    WARNINGS = []
    CACHE.mkdir(parents=True, exist_ok=True)
    noise = ffmpeg("-f", "lavfi", "-i", f"anoisesrc=r={RATE}:c=pink:seed=1:d=2:a=1,{HISS_BAND}",
                   "-f", "f32le", "-")
    HISS_LEVEL = rms_db(samples(noise), 0, 2)
    IMPULSES = {}
    for name, (rt60, *_) in REVERBS.items():
        IMPULSES[name] = CACHE / f"impulse-{name}.f32"
        impulse(IMPULSES[name], rt60, seed=len(name))

    wanted = set()
    for spec in PITCHED.values():
        wanted |= {source for source, _ in spec["roots"].values()}
    for hits in DRUMS.values():
        wanted |= {source for source, *_ in hits.values()}
    for parts in BONKS.values():
        wanted |= {source for source, *_ in parts}
    wanted = sorted(wanted)
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        SOURCES = dict(zip(wanted, pool.map(Source, wanted)))

    if SOUNDS.exists():
        shutil.rmtree(SOUNDS)
    jobs = []
    for instrument, spec in PITCHED.items():
        jobs += [(build_note, instrument, root, grade) for root in spec["roots"] for grade in range(5)]
        jobs.append((build_crack, instrument))
    for instrument, hits in DRUMS.items():
        jobs += [(build_hit, instrument, hit, grade) for hit in hits for grade in range(5)]
    jobs += [(build_bonk, instrument) for instrument in BONKS]
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        list(pool.map(lambda job: job[0](*job[1:]), jobs))

    sounds_json()
    for warning in sorted(WARNINGS):
        print("warning:", warning)
    report()


if __name__ == "__main__":
    main()
