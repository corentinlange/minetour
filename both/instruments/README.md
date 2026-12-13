# Instruments

A brass band's instruments to play together: trumpet, trombone, euphonium, sousaphone, alto sax,
snare drum and bass drum. Everyone around hears them from where the player stands; started near
someone already playing, a tune joins theirs, in time, each instrument playing its own part.
They are melee weapons too, wear out ("poqué") as they hit, and come in five qualities.
Installed on the server and on each player's game (`side = "both"`).

## Playing

With an instrument in the main hand:

| Key | Brass and sax | Drums |
| --- | --- | --- |
| 1 to 8 | the notes of a B♭ major scale | the drum's hits (below) |
| Left Alt, held | the same notes a semitone up (♯) | |
| Down / Up arrow, held, + 1 to 8 | the scale an octave down / up (with Octave) | |
| Shift (sneak), held, + 1 to 8 | the scale in the instrument's farthest octave (Octave III) | |
| Right click | the last note again (hold it to hold the note) | the last hit again |
| R + 1 to 5 | start a tune, or join the one played nearby | same |
| R + right click | join the tune nearby, start the last one, or stop | same |
| Left click | hit with it | hit with it |

A note lasts as long as its key is held. While an instrument is held, the number keys don't change
the hotbar slot (the wheel still does). Left Alt, the arrows and R are under Controls,
"Instruments"; the arrows aren't bound to anything else by default. Shift wins over the arrows.

Everyone around sees the notes come out of the bell or the drum's head, as above a note block,
coloured by their pitch. `/instruments-notes` (a client command) writes each one to the game's log,
to check they show; again to stop.

Bass drum: 1 forte, 2 piano, 3 étouffé, 4 cymbale, 5 coup et cymbale. Snare drum: 1 coup,
2 accent, 3 fantôme, 4 rimshot, 5 cercle, 6 fla, 7 roulement (for as long as the key is held).

### Octaves

Without the **Octave** enchantment the keys play one octave, the instrument's usual one (from the
B flat below). Each level adds one, in the order that suits the instrument: Octave I the next one on
its side (up for the high ones, down for the low ones), Octave II the one on the other side, Octave
III its farthest (Shift). As sounding (concert) pitch, each octave from its B flat:

| Instrument | Keys alone | ↑ | ↓ | Shift | Octave I, II, III |
| --- | --- | --- | --- | --- | --- |
| Trompette | B♭3 | B♭4 | B♭2 | B♭5 | ↑, ↓, Shift |
| Saxophone alto | B♭3 | B♭4 | B♭2 | B♭5 | ↑, ↓, Shift |
| Trombone | B♭2 | B♭3 | B♭1 | B♭4 | ↑, ↓, Shift |
| Euphonium | B♭2 | B♭3 | B♭1 | B♭4 | ↑, ↓, Shift |
| Soubassophone | B♭2 | B♭3 | B♭1 | B♭0 | ↓, ↑, Shift |

Each octave plays B flat major from its B flat up to the next one (B with Alt). An octave the
enchantment doesn't unlock plays in the nearest one it does, and the first time says which level
it takes. The farthest octaves go past the instruments' real range (the trumpet's and the sax's
top, the low brass's pedal notes): their samples are pitched further and sound thinner. The drums
can't take it. The tunes play as written, enchanted or not.

## Tunes

Five tunes, each with a part for every instrument (`src/tunes.rs`, in a small text notation):

1. **Appel**: a fanfare call, three bars, once.
2. **Charge**: the traditional bugle charge, two bars, once.
3. **La Marche**: an original eight-bar march, looping.
4. **Les Saints**: "When the Saints Go Marching In" (traditional, public domain), sixteen bars,
   looping.
5. **Le Riff**: an original four-bar riff, looping.

Starting a tune within 16 blocks of a player already in one joins theirs, whatever number was
pressed: the newcomer starts on the next bar, at the same tempo and on the same beat, with their
own instrument's part. Up to 16 players per tune. A player leaves when they put the instrument away,
switch to another, stop (R + right click), or walk more than 32 blocks from everyone else in
it; a looping tune ends when its last player leaves, a call when it is over.

### How the band keeps time

The server keeps each tune's start as a game tick and who plays which part since which bar, and
sends that to the players within 64 blocks when it changes (and every 2 s). Each client then plays
every part from the score against its own copy of the game time, which the game keeps in step with
the server's. So everyone hears all the parts together, without a message per note.

- Notes fall on game ticks (1/20 s): at the tunes' tempos a step is 2 or 3 ticks.
- A listener hears a tune a little after the server starts it (their latency): everyone hears it in
  time with itself, not at the same wall-clock instant.
- When the game corrects a client's clock forward, the notes it skipped are not played twice; a
  correction backward waits for the time to catch up.
- Notes played by hand (keys 1 to 8) are sent to the server, which passes them to the players
  within 64 blocks (at most 30 notes a second per player); the player hears their own at once.

## Qualities

| Quality | Name colour | Wrong notes | Sound |
| --- | --- | --- | --- |
| Normal | white | 12 % | thin, a bit noisy, out of tune by up to 25 cents |
| Peu commun | yellow | 7 % | up to 12 cents |
| Rare | aqua | 3 % | up to 6 cents |
| Épique | light purple | 1 % | up to 2 cents |
| Légendaire | gold | none | clean, with a touch of reverb, in tune |

The quality only shows in the name's colour, which an anvil rename keeps. Each quality has its own
set of samples, so a better one sounds better. A wrong note is the next semitone or a "canard"
(a cracked note); a drum misses into a weaker hit. Whether a note goes wrong is decided from the
player, the note and (in a tune) its place in the tune, the same on every client, so everyone
hears the same mistakes.

Crafting makes a Normal instrument. The smithing table makes it better, keeping its name,
enchantments and wear (no template): Normal + gold block → Peu commun, + diamond → Rare,
+ netherite ingot → Épique, + nether star → Légendaire.

### Enchantments

Three of the mod's own, at the enchanting table, from books or at the anvil, and none of vanilla's:

- **Lustré** I to III: a better tone; III sounds like the next quality.
- **Justesse** I to III: 25, 50 or 75 % fewer wrong notes.
- **Octave** I to III: one more octave to play at each level (above); not on the drums.

## Wear

Hitting with an instrument wears it (playing doesn't). Worn past half it is **Poqué**, past four
fifths **Très poqué**: dented in its icon and its model, a line in its tooltip, a worse sound (a
quality's samples lower) and more wrong notes. It never breaks: at its last point it is **Hors
d'usage**, can't be played and does nothing in a fight, until it is mended at an anvil with copper
ingots (brass and sax) or leather (drums), or with a second instrument of the same kind; the quality
and the name stay.

## Fighting

| Instrument | Damage | Blows/s | Also |
| --- | --- | --- | --- |
| Trompette | 4 | 1.8 | one blow in four blinds and dizzies (1.5 s blind, 4 s nausea) |
| Trombone | 5.5 | 1.3 | one more block of reach |
| Euphonium | 5 | 1.5 | |
| Soubassophone | 8 | 0.7 | big knockback, stops a shield for 3 s, its carrier walks 10 % slower |
| Saxophone alto | 4 | 1.8 | critical hits do ×1.8 instead of ×1.5 |
| Caisse claire | 3 | 2.2 | |
| Grosse caisse | 7 | 0.8 | big knockback, stops a shield for 2 s, its carrier walks 5 % slower |

Each quality above Normal adds 0.5 damage and 0.05 blows a second, and lasts longer (250, 400, 700,
1100 and 1700 blows). None does more damage a second than a netherite sword, nor hits harder than
a netherite axe (`scripts/donnees-instruments.py` checks it). Every blow bonks.

## Recipes

C copper ingot, G gold ingot, N iron nugget, B copper block, L leather, P planks, S stick:

```
Trompette   Trombone   Euphonium   Soubassophone   Saxophone   Caisse claire   Grosse caisse
N . .       C C C      . G .       C C G           N . G       S . S           L L L
C C C       C . .      C C C       C . C           . C .       L L L           P . P
. . G       C C G      C B C       B C C           C C .       P N P           L L L
```

**Bière** (beer): 3 wheat, a sugar, a water bucket and 3 glass bottles make 3; found now and then
in village houses' chests. Drunk like honey, it gives a few seconds of nausea and of regeneration,
and leaves its **Capsule de bière** (bottle cap, stacks to 64).

## The audience

Play for a while and people come to listen (`src/audience.rs`, formulas in `src/crowd.rs`, every
number in `config/instruments.toml`, written with its defaults beside `server.properties` at the
first start).

- Every second, the players who played a note in the last 6 s (or are in a tune, instrument in
  hand) are gathered into groups: players within 16 blocks of a group's middle play in it.
- After 30 s of playing, people walk in from about 28 blocks away, on solid ground (no water, lava
  or fire), one at a time: **passers-by** walk past without stopping, **watchers** stop 3 to 6
  blocks away and look at the players for 20 to 60 s, **dancers** stay and dance (bobbing, arms
  up, swinging or turning round) on the beat of the tune played, or at 120 a minute to free play.
  With the `animations` mod installed (optional), they walk with bending knees and elbows and
  each dances one of its eight dances instead, a little off the others' beat, some the other way
  round, still on the tune's beat; the cap they toss still flies from their right hand.
- The better the show, the more of them, the more often, and the more who stay. Its interest,
  0 to 1, is the product of its size (1 − e^(−players / 3): 28 % alone, 74 % for four), its
  instruments (1 − mean chance of a wrong note / 0.2, at least 0.15: quality, Justesse and wear
  all count) and its slips (the wrong notes actually played in the last seconds, beyond what the
  instruments would give, cost up to half). Someone who comes stays with a chance of
  interest^1.5 (alone with a Normal instrument: 4 %; four players with Rare ones: 50 %), and then
  dances with a chance of the interest. At most 2 + 12 × interest of them at once, 12 in all.
- When the music stops they walk away and vanish out of sight (24 blocks from every player).
  They are never hurt, attack nobody, drop nothing, can't be traded with or led, and are never
  saved: a restart leaves none behind. Six people, each with a skin of their own
  (`assets/instruments/textures/entity/listener_1.png` to `_6`, drawn by
  `scripts/dessiner-public.py`).

### Tips

The audience is where bottle caps come from. Each second, every player of a group who played in
the last 5 s and still holds a working instrument earns a share of a cap; each whole one is tossed
to them by someone staying (a dancer three times as often as a watcher): a real cap flying from
their hand to the player's feet, which only that player can pick up. With nobody staying, up to
3 caps wait for someone who does.

| Players | Instruments | Caps an hour, each |
| --- | --- | --- |
| 1 | Normal, very worn | about 5 |
| 1 | Normal | about 8 |
| 1 | Rare | about 11 |
| 4 | Rare | about 47 |
| 4 | Légendaire | about 51 |

That is 80 × size^1.5 × instruments^0.5 × slips. On top of it, a player gets at most 60 caps in
any hour, and a place (a square of 32 blocks) played for more than an hour gives half as much for
each hour more, down to a tenth; it recovers at half the speed it was played (counted from the
server's start: a restart forgets it).

## The first instrument

A player's first time on the server, a screen asks them to choose their instrument among the seven,
each with a line about it. They get it at Normal quality and very worn ("très poqué", still
playable): theirs to mend and improve. Closing the screen without choosing asks again at the next
join; `/instruments starter` opens it again. Each player gets one once; the server keeps who did,
by UUID, in `instruments/starters.txt` in its folder. `/instruments starter reset <player>`
(operators) lets someone choose again.

## Stats

The server counts, for each player, the time they play (while they started a note in the last 30
ticks, or are in a session: not while they only hold the instrument), in all and by instrument,
and the beers they drink. It keeps them by UUID, with the last name it saw, in
`instruments/stats.json` in its folder, written whole (a temporary file renamed, readable by all)
at most once a minute when they changed, and when the server stops: a crash loses a minute at
most. Other programs read that file; its format stays as it is:

```json
{"updated": 1797150000,
 "players": [{"uuid": "59ec5a3b-…", "name": "JackMacGaloche", "play_seconds": 1234,
              "instruments": {"trumpet": 600, "trombone": 634}, "beers": 12}]}
```

`updated` is when it was written (Unix seconds); an instrument never played is left out.
`/instruments stats [player]` (operators) shows someone's stats in the chat, or one's own.

## For other mods

```rust
// kind: trumpet, trombone, bass_drum, snare_drum, euphonium, sousaphone, alto_sax;
// rarity: 0 (Normal) to 4 (Légendaire); wear: 0 new, 1 poqué, 2 très poqué.
pub fn instrument_stack(host: &dyn ServerHost, kind: &str, rarity: u8, wear: u8) -> Option<ItemStack>;
pub fn instrument_kinds() -> Vec<&'static str>;
pub fn count_caps(host: &dyn ServerHost, player: PlayerRef) -> u32;
pub fn take_caps(host: &mut dyn ServerHost, player: PlayerRef, count: u32) -> bool; // all or none
pub fn give_caps(host: &mut dyn ServerHost, player: PlayerRef, count: u32) -> bool;
// Every player's stats, the most played first (uuid, name, play_seconds,
// instruments: [(id, seconds)], beers).
pub fn player_stats(host: &dyn ServerHost) -> Vec<PlayerStats>;
```

## Files

- `assets/instruments/sounds/`: the samples, built by `scripts/sons-instruments.py` from CC0
  recordings (sources and processing in `CREDITS.md`). About 4.7 MiB: for each brass instrument
  and the sax, 8 to 10 recorded notes (a note plays the nearest one, pitched by at most 5
  semitones) in 5 qualities, short mono Vorbis; the drums' hits; a cracked note per instrument and
  a bonk each.
- `scripts/rendre-instruments.py`: renders a score to WAV and OGG with those samples, as the game
  plays them. `INSTRUMENTS_SCORES=dir cargo test -- --ignored write_scores` writes the tunes as
  such scores (and one tune at each quality in turn).
- `assets/instruments/textures/item/`: 32×32 icons drawn by `scripts/dessiner-instruments.py`.
- `data/` and the item definitions: written by `scripts/donnees-instruments.py` (the weapons'
  numbers are at its top).
- The 3D models in the hands and their poses while played (`src/poses/`, `src/looks.rs`): written by
  `scripts/modeles-instruments.py`, one module per instrument in `scripts/modeles/`, drawn
  without the game by `scripts/apercu-modeles.py`. See `MODELES.md`.

```sh
scripts/sdk.sh both/instruments
cd both/instruments && cargo test
```
