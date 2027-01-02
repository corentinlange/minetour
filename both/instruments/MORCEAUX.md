# A server's own tunes

Besides the five built in, a server plays the tunes it finds in `instruments/tunes/*.toml` in its
folder (beside `instruments/stats.json`), read when it starts and at each `/instruments recharger`
(operators, or the server's console): the new ones and those that changed go to the players at
once, nobody leaving the game. A band playing one that changed stops. One whose file is gone stays
until the server restarts. It
compiles each one and sends it to the players as they join; the clients never read the notation.
Nobody knows these tunes at first, but those the config's `known_tunes` names (read again too):
they are learned from their scores or by reading them with a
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
meter = [[1, 16]]           # [bar, steps in a bar] from bar 1 on, 1 to 16 quarters' worth
grid = 4                    # optional: steps in a quarter note, 4 (sixteenths, the default),
                            # 6, 8, 12, 16 or 24
[parts]                     # a part absent or "" rests: that instrument is silent
trumpet = """
| Bb4:2 C5 D5:4 -:8 | @f F5:4~ F5:4 -:8 |
"""
trumpet_2 = "..."           # a second trumpet part (up to trumpet_8)
alto_sax = "..."
tenor_sax = "..."
baritone_sax = "..."
mellophone = "..."
trombone = "..."
euphonium = "..."
sousaphone = "..."
flute = "..."
clarinet = "..."
marimba = "..."
snare_drum = "..."
bass_drum = "..."
tambourine = "..."          # the hand percussions too
maracas = "..."
triangle = "..."
claves = "..."
guiro = "..."
```

All of `format`, `id`, `name`, `looping`, `tempo` and `meter` are needed, `grid` is not; an
unknown key, or one given twice, is refused. `tempo` and `meter` start at bar 1, their bars going up, at most 256
changes each; a change takes effect at the start of its bar. The TOML is a subset: strings
(`"…"`, `'…'`, `"""…"""`, `'''…'''`), whole numbers, `true` and `false`, arrays, comments after
`#`, and the one table `[parts]`.

## Parts

An instrument may have up to eight parts: `trumpet` (or `trumpet_1`, the same one: not both) is the
first, `trumpet_2` the second, and so on to `trumpet_8`, the drums and hand percussions too
(`snare_drum_2`). A numbered part may be missing (`trumpet` and `trumpet_3`: no second part); a
part resting from start to end is none. Players with the same instrument in a band take its parts
in turn: the first one to join plays part 1, the next part 2…, each newcomer the part with the
fewest players. The menu says how many parts a tune has for the instrument in hand, the panel and
the chat which one the player plays (« Trompette 2 »). A tune with one part per instrument plays as
before: everyone on it.

The notation of `src/tunes.rs`, a token at a time between spaces or new lines:

- `Bb4:2`: a note (`C4` is middle C; `b` flat, `#` sharp) and its length in steps (sixteenth
  notes at the default grid). A missing length is the last one given: `C5:2 D5 E5` are three
  eighths. At `grid = 12` a quarter is 12 steps, so `C5:4 D5 E5` are a triplet of eighths.
- `-:4`: a rest.
- `~` after a note ties it to the next one, which must be the same note: `F5:4~ F5:4` is one note
  of 8 steps. A tie can cross a bar line, not a rest nor the end.
- `[F4 A4 C5 F5]:4`: a chord, on the marimba only (its four mallets): 1 to 4 different notes
  between brackets, struck together, the length after the `]` (or none: the last one given). A
  tie carries the whole chord on, to the same chord (`[F4 A4]:4~ [A4 F4]:4`; the notes in any
  order); not from a chord to a note, nor from a note to a chord. A chord on another instrument
  is refused ("only the marimba plays chords"): a wind plays one note at a time, give its other
  notes to its other parts (`trumpet_2`…). `[C5]` is `C5`. A bar line inside the brackets
  is refused.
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
| trumpet, alto_sax, mellophone, clarinet, marimba | B♭2 to B6 |
| trombone, euphonium, tenor_sax, baritone_sax | B♭1 to B5 |
| sousaphone | B♭0 to B4 |
| flute | B♭3 to B7 |

A player plays the notes their instrument's Octave enchantment unlocks; the others in the nearest
octave it does (README, "Octaves"): write the tune as it should sound, not for an instrument
without the enchantment.

Limits: 256 KiB a file, 20 000 notes a part (each note of a chord counted), 2 000 bars, an hour
long, and 900 000 bytes once compiled (what is sent to each player).

### Chords in game

A chord is compiled into its notes on the same tick, the highest first. Everyone who plays the part
plays them all: a player on the marimba in a band, a band of NPCs (`start_band`), and every client
hearing them, each note with its own chance of going wrong (a player reading the tune misses some
notes of a chord, not always the whole chord). The arms strike once and a single note particle
rises for the chord. In the stats and for the audience, each note of a chord counts as a note
played. The keys of free play are unchanged: one note a key.

## Time

`tempo` is always in quarter notes a minute, whatever the grid; `meter` counts steps of the grid
(`meter = [[1, 48]]` with `grid = 12` is a bar of 4/4, 6/8 is `[[1, 36]]`). A bar is at most 16
quarter notes long (64 steps at the default grid, 384 at `grid = 24`). Swing is written out:
`grid = 6` (sixteenth triplets) or `12` puts a swung eighth on 2 + 1 steps of a triplet.

Each note's start is its exact time along the tempo map (a step is 1200 / (tempo × grid) ticks:
300 / tempo at the default grid), rounded to the nearest tick (halves up); its length the rounded end less the rounded start, at least a tick.
Each bar's start is rounded the same way, for the players joining on the next bar. A looping tune
goes round every rounded length. At 180 to the quarter, a sixteenth is 5/3 of a tick: the notes
fall 1 or 2 ticks apart, and five minutes are exactly 6 000 ticks.
