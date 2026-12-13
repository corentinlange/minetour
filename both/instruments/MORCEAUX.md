# A server's own tunes

Besides the five built in, a server plays the tunes it finds in `instruments/tunes/*.toml` in its
folder (beside `instruments/stats.json`), read when it starts: to change them, restart it. It
compiles each one and sends it to the players as they join; the clients never read the notation.
Nobody knows these tunes at first: they are learned from their scores or by reading them with a
band (README, "Knowing a tune").

A file that is wrong is left out, and the log says which and why (with the part and the bar), for
example:

```text
instruments: tunes/my_tune.toml left out: trumpet, bar 12: 14 steps, the meter says 16
instruments: tune my_tune (My Tune), 64 bars from tunes/my_tune.toml
```

`scripts/morceaux/au_clair_de_la_lune.toml` (at the top of the repository: the mod's folder takes only its own files) is a whole one.

## Format 1

```toml
format = 1                  # no other value is read
id = "my_tune"              # [a-z0-9_]{1,32}, unique (not one of the built-in ids)
name = "My Tune"            # shown to the players, at most 40 characters
looping = false             # true: it starts over until the players stop
tempo = [[1, 180]]          # [bar, quarter notes a minute] from bar 1 on, 40 to 300
meter = [[1, 16]]           # [bar, steps (sixteenths) in a bar] from bar 1 on, 1 to 64
[parts]                     # a part absent or "" rests: that instrument is silent
trumpet = """
| Bb4:2 C5 D5:4 -:8 | @f F5:4~ F5:4 -:8 |
"""
alto_sax = "..."
trombone = "..."
euphonium = "..."
sousaphone = "..."
snare_drum = "..."
bass_drum = "..."
tambourine = "..."          # the hand percussions too
maracas = "..."
triangle = "..."
claves = "..."
guiro = "..."
```

All of `format`, `id`, `name`, `looping`, `tempo` and `meter` are needed; an unknown key, or one
given twice, is refused. `tempo` and `meter` start at bar 1, their bars going up, at most 256
changes each; a change takes effect at the start of its bar. The TOML is a subset: strings
(`"…"`, `'…'`, `"""…"""`, `'''…'''`), whole numbers, `true` and `false`, arrays, comments after
`#`, and the one table `[parts]`.

## Parts

The notation of `src/tunes.rs`, a token at a time between spaces or new lines:

- `Bb4:2`: a note (`C4` is middle C; `b` flat, `#` sharp) and its length in steps (sixteenth
  notes). A missing length is the last one given: `C5:2 D5 E5` are three eighths.
- `-:4`: a rest.
- `~` after a note ties it to the next one, which must be the same note: `F5:4~ F5:4` is one note
  of 8 steps. A tie can cross a bar line, not a rest nor the end.
- Drums: bass drum `B` forte, `b` piano, `m` muted, `c` cymbal, `X` forte and cymbal; snare drum
  `S` stroke, `A` accent, `g` ghost, `R` rimshot, `k` rim click, `f` flam, `z` roll.
- Hand percussions (`HAND_TOKENS` in `src/percussion.rs`), each its own letters:

  | Part | Hits |
  | --- | --- |
  | `tambourine` | `T` strike, `t` tap, `s` shake, `r` roll |
  | `maracas` | `M` down, `m` up, `d` double, `r` roll |
  | `triangle` | `O` open, `o` soft, `x` muted, `r` roll |
  | `claves` | `C` strike, `c` soft, `H` high |
  | `guiro` | `L` long, `s` short, `F` fast, `g` scratch |

  A letter of another instrument (`S` on the guiro) is refused.
- `+cloche:2`: on the snare or the bass drum, a hit on an accessory: `cloche`, `crash`, `ride`,
  `charleston`, `charleston_ouvert`, `splash`, `woodblock`, `tambourin`, `agogo` (`ACCESSORY_HITS`
  in `src/instrument.rs`). It sounds only from a drum that has the accessory mounted: the server
  sends what each drum carries with the band, so every player hears the same. An unknown id, or an
  accessory on another instrument, is refused.
- `@pp`, `@p`, `@mp`, `@mf`, `@f`, `@ff`: how loud the notes after it are, until the next one
  (`@mf` until then). Kept with the notes; the sound doesn't use them yet.
- `|`: a bar line. Every bar is between two: the part starts and ends with one. Each bar must add
  up to the meter's steps at that bar, or the file is refused, with the part and the bar. Bar lines
  one after the other (with only spaces or new lines between them, as at the ends of lines that
  each start and end with `|`) are one bar line: a bar is never empty.

Every part that plays has the same number of bars. Its notes must be in the instrument's whole
range, the farthest octaves included (concert pitch, as it sounds):

| Instrument | Range |
| --- | --- |
| trumpet, alto_sax | B♭2 to B6 |
| trombone, euphonium | B♭1 to B5 |
| sousaphone | B♭0 to B4 |

A player plays the notes their instrument's Octave enchantment unlocks; the others in the nearest
octave it does (README, "Octaves"): write the tune as it should sound, not for an instrument
without the enchantment.

Limits: 256 KiB a file, 20 000 notes a part, 2 000 bars, an hour long, and 900 000 bytes once
compiled (what is sent to each player).

## Time

Each note's start is its exact time along the tempo map (a step is 300 / tempo ticks), rounded to
the nearest tick (halves up); its length the rounded end less the rounded start, at least a tick.
Each bar's start is rounded the same way, for the players joining on the next bar. A looping tune
goes round every rounded length. At 180 to the quarter, a sixteenth is 5/3 of a tick: the notes
fall 1 or 2 ticks apart, and five minutes are exactly 6 000 ticks.
