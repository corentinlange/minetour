# Instruments

A brass band's instruments to play together: trumpet, trombone, euphonium, sousaphone, alto sax,
snare drum and bass drum; tenor and baritone sax, mellophone, flute, clarinet and marimba; and five
hand percussions for anyone to join in (tambourine, maracas, triangle, claves, guiro). Everyone around hears them from where the player stands; started near
someone already playing, a tune joins theirs, in time, each instrument playing its own part.
They are melee weapons too, wear out ("poqué") as they hit, and come in five qualities.
Installed on the server and on each player's game (`side = "both"`).

## Playing

With an instrument in the main hand:

| Key | Winds and marimba | Drums and percussions |
| --- | --- | --- |
| 1 to 8 | the notes of the instrument's scale (B♭ major unless chosen) | the instrument's hits (below) |
| Left Alt, held | the same notes a semitone up (♯) | |
| Left Alt, held, + 1 to 5 | | snare and bass drum: the accessory in that slot (below) |
| Left Alt + Shift, held, + 1 to 5 | | the hi-hat open |
| Down / Up arrow (or Page Down / Page Up), held, + 1 to 8 | the scale an octave down / up (with Octave) | |
| Shift (sneak), held, + 1 to 8 | the scale in the instrument's farthest octave (Octave III) | |
| Right click | the last note again (hold it to hold the note; the marimba rolls it) | the last hit again |
| N | stop the tune played; else join the band nearby; else the tunes' menu | same |
| U | the instrument's panel: scale, stats, tunes known | same |
| Left click | hit with it | hit with it |

A wind's note lasts as long as its key is held, longer than its sample: the sample starts again
under itself before it runs out, the two crossfading over 8 ticks (`renew_after` in `src/play.rs`).
The marimba is struck: a note rings out and dies away whatever the key does, and a note held more
than 6 ticks rolls, the two mallets striking it again every 2 ticks, one a little softer, until the
key is let go. While an instrument is held, the number keys don't change
the hotbar slot (the wheel still does), and the arrows don't turn the view (the mouse still does). Left Alt, the arrows, N and U are under Controls,
"Instruments"; none is bound to anything else by default (J, I and R, the obvious ones, are the
voice chat's mute, the vehicles' engine and the phone's selfie). Keys go by their place on a QWERTY
keyboard, so M was out (it is the comma on AZERTY); N and U sit at the same place on both. Shift wins
over the arrows.

### The instrument's panel (U)

The instrument held: its quality and wear (its damage out of its durability), what its
enchantments do (the notes it reaches, its rate of wrong notes, its tone), and for the winds and
the marimba its **scale**: a tonic (12) and a mode (major, natural minor, harmonic minor, major and
minor pentatonic, blues), clicked on the panel. The scale is shown twice: as it sounds (concert)
and as its player reads it, for the instrument in hand: a B♭ trumpet in "B♭ major" concert reads
"Do majeur", an E♭ alto sax "Sol majeur", as do the B♭ clarinet and tenor sax ("Do majeur", the
tenor an octave up), the E♭ baritone sax ("Sol majeur", an octave up) and the F mellophone ("Fa
majeur"); the trombone, euphonium, sousaphone, flute and marimba are in C. Each key's note follows, as it sounds and as written. The scale is kept on the item (its
custom data): it goes with the instrument. B♭ major by default. Alt still plays a semitone up, and
the octaves are the same (from the scale's tonic nearest the instrument's B♭, the arrows and Shift
moving it within what Octave unlocks). The tunes don't follow it: they play what is written.

For a drum or a hand percussion, the hits on each key; for the snare and the bass drum, their
five accessory slots (the accessory mounted, free, or closed and the Panoplie level that opens
it). Then the tunes with a part for that instrument, known or how far each one was read, the player's stats with it (time played,
notes, their teuf record with it and on all instruments: the server sends them when the panel
opens), the band they play in (tune, bar, players, teuf, and the server's teuf record on that
tune) and the keys.

Everyone around sees the notes come out of the bell or the drum's head, as above a note block,
coloured by their pitch. `/instruments-notes` (a client command) writes each one to the game's log,
to check they show; again to stop.

Bass drum: 1 forte, 2 piano, 3 étouffé, 4 cymbale, 5 coup et cymbale. Snare drum: 1 coup,
2 accent, 3 fantôme, 4 rimshot, 5 cercle, 6 fla, 7 roulement (for as long as the key is held).

## Percussion

### Accessories on the drums

The snare drum and the bass drum are bases: either takes any of eight accessories, crafted on
their own (`src/percussion.rs`). Each plays on Left Alt + the number of its slot.

| Accessory | Item | Its hit in a tune |
| --- | --- | --- |
| Cloche | `instruments:cowbell` | `+cloche` |
| Cymbale crash | `instruments:crash_cymbal` | `+crash` |
| Cymbale ride | `instruments:ride_cymbal` | `+ride` |
| Charleston | `instruments:hi_hat` | `+charleston` (closed), `+charleston_ouvert` (open, Alt + Shift) |
| Cymbale splash | `instruments:splash_cymbal` | `+splash` |
| Wood-block | `instruments:woodblock` | `+woodblock` |
| Tambourin de batterie | `instruments:jingle_ring` | `+tambourin` |
| Agogo | `instruments:agogo` | `+agogo` |

- **Mounting**: at the anvil, the drum on the left and the accessory on the right, for one level;
  it goes into the first free slot. The same accessory can't be on a drum twice.
- **Slots**: a drum has five, one open; the **Panoplie** enchantment (I to IV) opens one more a
  level, five with Panoplie IV. Alt + a slot's number says when it is empty or which level opens it.
- **Taking one off**: the drum alone in the grindstone gives back its last accessory (it stays in
  the grindstone, the drum comes out without it, enchantments kept). To grind away a drum's
  enchantments, take its accessories off first.
- They show on the drum: held, worn and in the first person, each on its place round the
  snare drum's top hoop or on top of the bass drum. The tooltip lists them and the free slots.
- An accessory hit played by hand goes through the server, which checks that the drum in the
  player's hand carries it. In a tune, a `+<id>` hit only sounds from a drum that carries it.
- Lustré, Justesse, the quality and the wear count for the accessories as for the drum's own
  hits: their samples' grade, and the wrong hits (a glancing hit, softer and a tick late).

### Hand percussions

Anyone can play them, beside the band; they're not offered as a first instrument. Hits on 1 to 4
(3 for the claves), and their letters in a tune's part:

| Instrument | 1 | 2 | 3 | 4 |
| --- | --- | --- | --- | --- |
| Tambourin (`tambourine`) | frappe `T` | effleuré `t` | secoué `s` | roulement `r` |
| Maracas (`maracas`) | bas `M` | haut `m` | double `d` | roulement `r` |
| Triangle (`triangle`) | ouvert `O` | doux `o` | étouffé `x` | roulement `r` |
| Claves (`claves`) | frappe `C` | douce `c` | aiguë `H` | |
| Guiro (`guiro`) | long `L` | court `s` | rapide `F` | gratté `g` |

The five tunes built in have no part for them: they rest, and the menu leaves those tunes out. A
server's tune can give them one (`MORCEAUX.md`). A miss is the instrument's softest hit.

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
| Saxophone ténor | B♭2 | B♭3 | B♭1 | B♭4 | ↑, ↓, Shift |
| Saxophone baryton | B♭2 | B♭3 | B♭1 | B♭4 | ↑, ↓, Shift |
| Mellophone | B♭3 | B♭4 | B♭2 | B♭5 | ↑, ↓, Shift |
| Clarinette | B♭3 | B♭4 | B♭2 | B♭5 | ↑, ↓, Shift |
| Flûte | B♭4 | B♭5 | B♭3 | B♭6 | ↑, ↓, Shift |
| Marimba | B♭3 | B♭4 | B♭2 | B♭5 | ↑, ↓, Shift |

Each octave plays B flat major from its B flat up to the next one (B with Alt). An octave the
enchantment doesn't unlock plays in the nearest one it does, and the first time says which level
it takes. The farthest octaves go past the instruments' real range (the trumpet's and the sax's
top, the low brass's pedal notes): their samples are pitched further and sound thinner. The real
ones, as they sound: tenor sax A♭2 to E5, baritone sax D♭2 to A♭4, mellophone F♯3 to C6, flute C4
to C7, clarinet D3 to B♭6, and a 4⅓-octave marimba A2 to C7 (the mod's goes from B♭2 to B6). The drums
can't take it.

The tunes follow the same rule: in a tune, a note in an octave the player's instrument doesn't
unlock plays in the nearest one it does (each player by their own instrument; the server sends each
one's Octave level with the band, so everyone hears the same). So a trumpet without Octave plays
La Marche's tune an octave down, and a sousaphone without it its bass an octave up. Not the
drums.

## Tunes

Five tunes are built in, each with a part for each of the band's first seven instruments
(`src/tunes.rs`, in a small text notation; the others rest in them, the menu leaving them out):

1. **Appel**: a fanfare call, three bars, once.
2. **Charge**: the traditional bugle charge, two bars, once.
3. **La Marche**: an original eight-bar march, looping.
4. **Les Saints**: "When the Saints Go Marching In" (traditional, public domain), sixteen bars,
   looping.
5. **Le Riff**: an original four-bar riff, looping.

A server adds its own: files in `instruments/tunes/*.toml` in its folder, read when it starts (and
again, the game going on, with `/instruments recharger`) and sent to the players as they join, compiled (`MORCEAUX.md` has their format, and
`scripts/morceaux/au_clair_de_la_lune.toml` one of them). Any tempo, meter and their changes, a
finer grid for triplets and swing, chords of up to four notes on the marimba, and up to eight
parts per instrument: players with the same instrument take them in turn (part 1, part 2…), the
menu, the panel and the chat saying which (« Trompette 2 »).

N with an instrument in hand: when playing, stops; else, within 16 blocks of a band with a bar
still to play, joins it; else opens the tunes' menu, where a click starts a tune. A newcomer starts
on the band's next bar, at the same tempo and on the same beat, with their own instrument's part.
Up to 32 musicians per tune, players and a band's NPCs together. A player leaves when they put the instrument away, switch to another,
stop (N), or walk more than 32 blocks from everyone else in it; a looping tune ends when its last
player leaves, one that doesn't loop when it is over. Close to a band, the HUD says "N : jouer avec
« La Marche »", "N : déchiffrer « La Marche »" or "Tu ne connais pas « La Marche »".

### Knowing a tune

A player plays only the tunes they know, instrument by instrument. Everyone knows the built-in five
(`known_tunes` in the config: a server can put its own instead); the others are learned. The menu
shows only the tunes known on the instrument in hand; the panel, those and the ones being read:

- from a **score** ("Partition : La Marche (trompette)"): right click, the tune is known for good on
  that instrument and the score is gone (one already known stays, and says so). The score's seal
  takes the tune's colour, its corner shows the instrument.
- from an **old score** ("Partition ancienne"), found in about two in seven of the villages mod's
  houses' chests (never two in one): right click deciphers it into the score of one of the server's
  tunes, but those everyone knows, for the instrument held in the other hand (else any instrument with a part in them),
  one the player doesn't know on it if there is one. A server with no other tune leaves it
  unread, and says so. The pool is added to `villages:chests/house` here (`server::extra_loot`).
- by **reading** it with a band: joining a band whose tune one doesn't know reads it ("déchiffrer"),
  with many more wrong notes (30 % of the notes that would have been right go wrong at first, fewer
  and fewer after). Each bar read in full counts for its length; six minutes of the tune
  (`reading_minutes`) and it is known. Each player of the band who knows it makes
  it a tenth faster, up to half as fast again. The panel and the line above the hotbar say how far
  one is ("déchiffré à 45 %"). `learn_by_reading = false` in the config turns
  reading off: then one can't join a band playing a tune one doesn't know.

Scores are written: a blank score (paper and an ink sac) in the inventory, the instrument in hand,
"Écrire" beside a tune known in the menu; the instrument isn't used up. `/instruments partition
<player> <tune|tout> <instrument|tout>` (operators) gives some (with `tout`, for the instruments
the tune has a part for). The server checks every time: who
knows what is in `instruments/repertoire.json` in its folder, by UUID (written at once when
someone learns, the reading's progress once a minute).

### The teuf

While a band plays, the server works out its **teuf** once a second, with no top, and sends it with
the band: its players see it with a little bar that fills up to the next of its eighteen levels, and
the level's name, from "calme" through "bonne ambiance" (30), "TEUF !" (100) and
"TEUF DE OUF !" (200) to "TEUF DU SIÈCLE !" (1000). It heads for

```text
10 × Σ musicians [ accuracy^1.5 × drunk ] × (1 + 0.1 × musicians) × (1 + 0.05 × dancers) × (0.85 + 0.05 × t) × (1 + 0.1 × fireworks) × (1 + 0.1 × others)
```

- `accuracy`, 0 to 1: the share of a musician's notes that came out right over the last 8 bars
  (until they played any, what their instrument gives). To the power 1.5, so precision pays.
- `drunk`: each beer is a level of drunkenness (8 at most, kept in memory). One to three help: ×1.25,
  ×1.4, ×1.2. From the fourth on they spoil it: ×0.9, ×0.7, ×0.5, ×0.35, ×0.25. From level 3 each
  level also adds 5 % of wrong notes, which the accuracy then feels. It lasts 5 minutes after one
  beer, one more for each, 10 at most, then they are sober at once. The drinker is told above their
  hotbar, and from the fourth is dizzy for 10 seconds more each time.
- `musicians`: the band's size, no limit.
- `dancers`: the players dancing by the band (standing still, hands free, within 16 blocks, once
  the teuf reaches 20), the audience's dancers and other mods' people dancing within 16 blocks
  (the villages' people, through `set_dancers`).
- `t`: the instruments' mean tone tier, 0 Normal to 4 Legendary.
- `fireworks`: those that burst within 32 blocks of the band, however high, in the last 20 s; five
  at most count. A rocket with no star doesn't.

- `others`: how many other tunes each musician played lately, 0 to 4, the band's mean: the tunes
  among the last four they played for 30 s at least, this one aside. The same tune again and again
  brings it back to nothing; 20 minutes without playing too.

When a band stops, its players keep their teuf for 10 seconds, shown on their screen: start the next
tune by then and it goes on from there, and doesn't fall for its first 10 seconds, time for the
others to join. After that it loses 20 % a second. What was brought makes no record: only what the
band on stage deserves does.

It moves 15 % of the way there each second. One perfect sober musician with a Rare instrument makes
11, four make 56, eight a little tipsy with ten dancers about 300. Every number is at the top of
`src/teuf.rs`. The best teuf of each player and each tune goes to `stats.json`.

**In the world.** The score springs up over the band's heads, with a sound and sparks, each time it
reaches a level (from 30), and when it beats the tune's record ("RECORD
BATTU !"), once each per tune played (`src/bursts.rs`).

**Dancing.** With the `animations` mod, players standing still by a band (within 32 blocks) whose
teuf reaches 20 dance, on the tune's beat: a calm sway up to 30, each their own dance up to 100, a
lively one past it (`src/dancing.rs`, through the animations mod's `set_dance_source`). Not while
they play.

### How the band keeps time

The server keeps each tune's start as a game tick and who plays which part since which bar, and
sends that to the players within 64 blocks when it changes (and every 2 s). Each client then plays
every part from the score against its own copy of the game time, which the game keeps in step with
the server's. So everyone hears all the parts together, without a message per note.

- Notes fall on game ticks (1/20 s). The server compiles each tune once: every note's start is
  its exact time along the tempo map, rounded to the nearest tick, and its length the rounded end
  less the rounded start (at least a tick); a looping tune's round is its rounded length. Nothing
  drifts, and the clients get those ticks, never the notation. The built-in tunes (150 and 100 to
  the quarter) fall on their steps exactly, as before.
- A listener hears a tune a little after the server starts it (their latency): everyone hears it in
  time with itself, not at the same wall-clock instant.
- When the game corrects a client's clock forward, the notes it skipped are not played twice; a
  correction backward waits for the time to catch up.
- Notes played by hand (keys 1 to 8) are sent to the server, which passes them to the players
  within 64 blocks (at most 30 notes a second per player); the player hears their own at once.

### How the band is heard

The game pans a sound as vanilla's OpenAL Soft does: directions ahead stretched by 1.5, so a note
60° off the view is in one ear only, and a note behind is quieter than one ahead (0.40 of it in
each ear against 0.60, 3.4 dB less). Turn the head and the whole band goes to one ear; turn away
and it drops. So by default (Options > Mods > Instruments, « Spatialisation des instruments » :
Douce), the notes of the other players and of the mobs' bands are played as far away as they are,
for the same fall with distance, but level with the view and ahead of it, turned to their side by
at most 18° (`src/spatial.rs`): a musician right beside the listener is heard 0.81 in that ear
and 0.36 in the other (39 % of the note to that side), one ahead or behind 0.60 in each, and
whatever the head does the band stays in both ears within 0.2 dB of its level ahead, each
musician a little on their own side. The notes are played relative to the listener, and a held
note's place follows the musician and the head each tick. Réaliste plays them where they are, as
the game places any sound (a held note following its musician). The player's own notes are at
their own head either way.

Limits: up and down, ahead and behind are not heard at all (the game's stereo can't tell ahead
from behind but by that drop); a held note's side changes once a tick, not each frame; a drum's or
the marimba's stroke keeps the side it started on while it rings.

## Qualities

| Quality | Name colour | Wrong notes | Sound |
| --- | --- | --- | --- |
| Normal | white | 12 % | thin, a bit noisy, out of tune by up to 25 cents |
| Peu commun | green | 7 % | up to 12 cents |
| Rare | aqua | 3 % | up to 6 cents |
| Épique | light purple | 1 % | up to 2 cents |
| Légendaire | gold | none | clean, with a touch of reverb, in tune |

The quality shows in the name (« Trompette épique ») and its colour; an anvil rename keeps the colour. Each quality has its own
set of samples, so a better one sounds better. A wrong note is the next semitone or a "canard"
(a cracked note); a drum misses into a weaker hit. Whether a note goes wrong is decided from the
player, the note and (in a tune) its place in the tune, the same on every client, so everyone
hears the same mistakes.

Crafting makes a Normal instrument. The smithing table makes it better, keeping its name,
enchantments and wear (no template): Normal + gold block → Peu commun, + diamond → Rare,
+ netherite ingot → Épique, + nether star → Légendaire.

### Enchantments

Four of the mod's own, at the enchanting table, from books or at the anvil, and none of vanilla's:

- **Lustré** I to III: a better tone; III sounds like the next quality.
- **Justesse** I to III: 25, 50 or 75 % fewer wrong notes.
- **Octave** I to III: one more octave to play at each level (above); winds and marimba only.
- **Panoplie** I to IV: one more slot for an accessory at each level; snare and bass drum only
  (the table gives up to III, the anvil IV).

## Wear

Hitting with an instrument wears it (playing doesn't). Worn past half it is **Poqué**, past four
fifths **Très poqué**: dented in its icon and its model, a line in its tooltip, a worse sound (a
quality's samples lower) and more wrong notes. It never breaks: at its last point it is **Hors
d'usage**, can't be played and does nothing in a fight, until it is mended at an anvil with copper
ingots (brass, saxes, mellophone), leather (drums, tambourine), iron ingots (flute, triangle) or
planks (clarinet, marimba, maracas, claves, guiro), or with a second instrument of the same kind; the quality and the name stay.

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
| Saxophone ténor | 4.5 | 1.6 | critical hits do ×1.8 instead of ×1.5 |
| Saxophone baryton | 6.5 | 1 | some knockback, its carrier walks 5 % slower |
| Mellophone | 4.5 | 1.6 | |
| Flûte | 3 | 2.3 | |
| Clarinette | 3 | 2.2 | |
| Marimba | 6 | 0.9 | knockback, stops a shield for 1.5 s, its carrier walks 8 % slower |
| Tambourin | 2.5 | 2 | |
| Maracas | 2 | 2.6 | |
| Triangle | 2.5 | 2.4 | |
| Claves | 2.5 | 2.5 | |
| Guiro | 3 | 1.9 | |

Each quality above Normal adds 0.5 damage and 0.05 blows a second, and lasts longer (250, 400, 700,
1100 and 1700 blows). None does more damage a second than a netherite sword, nor hits harder than
a netherite axe (`scripts/donnees-instruments.py` checks it). Every blow bonks.

## Recipes

C copper ingot, G gold ingot, N iron nugget, B copper block, L leather, P planks, S stick,
I iron ingot, W wheat seeds:

```
Trompette   Trombone   Euphonium   Soubassophone   Saxophone   Caisse claire   Grosse caisse
N . .       C C C      . G .       C C G           N . G       S . S           L L L
C C C       C . .      C C C       C . C           . C .       L L L           P . P
. . G       C C G      C B C       B C C           C C .       P N P           L L L

Saxophone ténor   Saxophone baryton   Mellophone   Flûte   Clarinette   Marimba
N . G             N C G               N . .        N . .   . N .        P P P
C C .             . C .               C C C        . I .   . P .        I I I
C C .             C C B               C G G        . . I   . P .        S . S

Tambourin   Maracas    Triangle    Claves          Guiro
N P N       P . P      . N .       S . S           P N P
P L P       W . W      I . I       S . S           P N P
N P N       S . S      I I I                       . S .

Cloche   Crash    Ride     Charleston   Splash   Wood-block   Tambourin de batterie   Agogo
N        C C C    C C C    C C C        C C      P S P        . N .                   I . I
I        . N .    C C C    . I .        N .      P P P        N . N                   I S I
I                 . N .    C C C                              . N .
```

**Kro** (`instruments:beer`): 3 bottle caps, 3 glass bottles, wheat, a sugar and a water bucket make 3: each
gives its cap back once drunk, so brewing makes no caps. Found now and then in village houses' chests. Drunk like honey, it gives a few seconds of nausea and of regeneration,
and leaves its **Capsule de bière** (bottle cap, stacks to 64). Any drink of the item tag
`c:beers` counts as one, the bar mod's pint among them.

**Partition vierge** (blank score): a paper and an ink sac. A tune known is written on it from the
tunes' menu (see Knowing a tune).

**Partition ancienne** (old score, `instruments:old_score`): not crafted, found in the villages
mod's houses; deciphered into a score (see Knowing a tune).

## The audience

Play for a while and people come to listen (`src/audience.rs`, formulas in `src/crowd.rs`, every
number in `config/instruments.toml`, written with its defaults beside `server.properties` at the
first start).

- Every second, the players who played a note in the last 6 s (or are in a tune, instrument in
  hand) are gathered into groups: players within 16 blocks of a group's middle play in it.
- After 12 s of playing, people walk up from about 28 blocks away, on solid ground (no water, lava
  or fire), one at a time, and stop to listen: the **curious** 6 to 8 blocks away for 10 to 20 s,
  **watchers** 3 to 6 blocks away for 30 to 90 s, **dancers** as long as the music goes on, dancing
  (bobbing, arms up, swinging or turning round) on the beat of the tune played, or at 120 a minute
  to free play. When their time is up they may be taken by the show and stay on, dancing or not,
  and about a third of the crowd always stays. They follow a group that walks.
  With the `animations` mod installed (optional), they walk with bending knees and elbows and
  each dances one of its eight dances instead, a little off the others' beat, some the other way
  round, still on the tune's beat; the cap they toss still flies from their right hand.
- The better the show, the more of them, the more often, and the more who stay. Its interest,
  0 to 1, is the product of its size (1 − e^(−players / 3): 28 % alone, 74 % for four), its
  instruments (1 − mean chance of a wrong note / 0.2, at least 0.3: quality, Justesse and wear
  all count) and its slips (the wrong notes actually played in the last seconds, beyond what the
  instruments would give, cost up to half). The band's teuf makes up for up to half of what it
  lacks, at 100: a party that gets going draws people by itself. Someone who comes is taken with a
  chance of the interest (alone with a Normal instrument: 11 %; four players with Rare ones: 63 %),
  and then dances with a chance of √interest; the others are the curious. At most 2 + 16 × interest
  of them at once, 16 in all, one every 4 s for the best of bands, 8 s for four beginners.
- When the music stops they wait 8 to 25 s for the next tune, then walk away and vanish out of sight (24 blocks from every player).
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

### Ear defenders

Three iron ingots over two leathers over two wools (`III`, `L L`, `W W`) make ear defenders
(`instruments:earmuffs`, `src/earmuffs.rs`), also sold by the hub's luthier for 3 caps. Worn on the
head (right click), they make every instrument 75 % quieter for who wears them only: their own,
other players', the bands', and the blow of an instrument used as a club. Voices, videos, note
blocks and the other sounds of the game are left as they are. A note already sounding follows when
they go on or off; how far an instrument is heard doesn't change.

### The hat

Five leathers, the other way up from the game's helmet (`L L` over `LLL`), make a hat
(`instruments:hat`, `src/hat.rs`). Held in the hand (never worn), a right click on one of the
audience asks them for caps: a chance of 1 in 10 of one, 1 in 20 of two (`hat_one`, `hat_two`),
else nothing, said in the chat to whoever asks. Each player can ask each person once. Only for
someone who played in the last minute, or stands within 16 blocks (`group_distance`) of someone
who did; otherwise it doesn't count as asking. The caps are tossed as the tips are and count in
`tips_max_per_hour`: at the limit they give none.

Whoever keeps the hat in a hand and stays there (within 4 blocks) gets a cap now and then, even
without music: about every four minutes (`hat_wait_seconds`, give or take a third; 0 for never)
someone walks up, tosses one with a word, and goes. These count in `tips_max_per_hour` too.

### The tip box

Four planks and a leather (`P P` over `PLP`) make a tip box (`instruments:tip_box`,
`src/tip_box.rs`), also sold by the hub's luthier for 5 caps: a little case that stands open on the
ground, facing who puts it down, and looks emptier or fuller (`scripts/dessiner-boite.py` draws it).

- A right click with caps in the hand drops one in; sneaking, all of them. It holds 2304 at most.
- Whoever put it down takes everything out with a right click, hand empty; the others see whose it
  is and how much is in it. Only its owner breaks it, and gets its caps with it: what doesn't fit in
  the inventory falls at their feet. Operators in creative mode can do both on any box.
- Explosions, the wither, pistons and hoppers leave it alone. Its item never holds caps.
  `/setblock … destroy` leaves them on the ground; without `destroy`, `/setblock` and `/fill` remove
  them with the box, as they do a chest's contents.
- While a band plays within 16 blocks of it (`group_distance`, from the group's middle), the audience
  drops in 20 % of what it tips (`box_bonus`; 0 for nothing), on top of the tips tossed to the
  players, which don't change. Only the closest box gets any. It is earned as the tips are, by each
  player who plays, with someone staying to listen and less in a place played for hours, and at
  most `box_bonus` × `tips_max_per_hour` caps an hour for each player: 12.

## The first instrument

A player's first time on the server, a screen asks them to choose their instrument among the
band's first seven (the others are crafted, or bought on the phone), each with a line about it. They get it at Normal quality and very worn ("très poqué", still
playable): theirs to mend and improve. Closing the screen without choosing asks again at the next
join; `/instruments starter` opens it again. Each player gets one once; the server keeps who did,
by UUID, in `instruments/starters.txt` in its folder. `/instruments starter reset <player>`
(operators) lets someone choose again.

## Stats

The server counts, for each player, the time they play (while they started a note in the last 30
ticks, or are in a session: not while they only hold the instrument), in all and by instrument,
the notes they play, the best teuf of a band they played in, the beers they drink, and the times the
police mod's officers took them in (`arrests`); and each
tune's best teuf, with its players. It keeps them by UUID, with the last name it saw, in
`instruments/stats.json` in its folder, written whole (a temporary file renamed, readable by all)
at most once a minute when they changed, and when the server stops: a crash loses a minute at
most. Other programs read that file; its fields stay as they are, new ones only added:

```json
{"updated": 1797150000,
 "players": [{"uuid": "59ec5a3b-…", "name": "JackMacGaloche", "play_seconds": 1234,
              "instruments": {"trumpet": 600, "trombone": 634}, "beers": 12, "arrests": 2,
              "notes": {"trumpet": 3400}, "best_teuf": 64,
              "best_teuf_by_instrument": {"trumpet": 64}}],
 "tunes": {"marche": {"name": "La Marche", "best_teuf": 64, "players": ["JackMacGaloche"]}}}
```

`updated` is when it was written (Unix seconds); an instrument never played is left out.
`/instruments stats [player]` (operators) shows someone's stats in the chat, or one's own.

`/instruments classement [teuf|notes|temps] [instrument|morceau]` (everyone) shows the first ten
in the chat, and one's own place below if lower: best teuf (by default), notes played or time
played, on all instruments or one (`trompette`, `caisse_claire`, `trumpet`…). With a tune's id,
its teuf record and who played it.

**Records.** While a band plays, the server notes the records it beats (from a teuf of 20): the
tune's record on the server, and each player's own best teuf. It tells them once per tune played,
when the tune ends or when the teuf falls 10 below its best: the tune's record to everyone, with
the musicians, otherwise each player's own record to them alone (`src/records.rs`).

## For other mods

```rust
// kind: trumpet, trombone, bass_drum, snare_drum, euphonium, sousaphone, alto_sax,
// tenor_sax, baritone_sax, mellophone, flute, clarinet, marimba,
// tambourine, maracas, triangle, claves, guiro;
// rarity: 0 (Normal) to 4 (Légendaire); wear: 0 new, 1 poqué, 2 très poqué.
pub fn instrument_stack(host: &dyn ServerHost, kind: &str, rarity: u8, wear: u8) -> Option<ItemStack>;
pub fn instrument_kinds() -> Vec<&'static str>;
pub fn count_caps(host: &dyn ServerHost, player: PlayerRef) -> u32;
pub fn take_caps(host: &mut dyn ServerHost, player: PlayerRef, count: u32) -> bool; // all or none
pub fn give_caps(host: &mut dyn ServerHost, player: PlayerRef, count: u32) -> bool;
// Every player's stats, the most played first (uuid, name, play_seconds,
// instruments: [(id, seconds)], beers, notes, best_teuf).
pub fn player_stats(host: &dyn ServerHost) -> Vec<PlayerStats>;
// Counts one more arrest of `player` in the stats.
pub fn arrested(host: &dyn ServerHost, player: PlayerRef);
// The bands playing: tune name, teuf (from 0, no top), players' UUIDs.
pub fn bands(host: &dyn ServerHost) -> Vec<BandTeuf>;
// On a client: the teuf of the band it hears closest to `at` (32 blocks at most).
pub fn teuf_near(host: &dyn ClientHost, at: [f64; 3]) -> Option<u32>;
// The players who played in the last 2 s or play a tune: uuid, dimension, where,
// their band's teuf (0 alone or in free play), the beat (ticks, a tick on it), and
// their band's id, the same for the whole tune (None in free play).
pub fn playing(host: &dyn ServerHost) -> Vec<Playing>;
// Another mod's people dancing now: they count as dancers in the teufs around them
// for 3 s; each call replaces the list of that `source`.
pub fn set_dancers(source: &str, dancers: Vec<[f64; 3]>);
// A snare or bass drum's five slots, in order: Mounted(Accessory), Free or Locked
// (needs Panoplie); empty for anything else.
pub fn accessories(stack: &ItemStack) -> Vec<Slot>;
// The accessories' hits in a tune (`+cloche`...), by their number in Sound::Extra.
pub const ACCESSORY_HITS: [&str; 9];
// A band of another mod's people (its mobs: entity ids and instrument ids, or part names:
// `trumpet_2`) starts the tune `tune` (an id) where they stand; Ok(band id). Those without a
// part stay out; several with the same instrument take its parts in turn.
pub fn start_band(host: &mut dyn ServerHost, tune: &str, musicians: &[(u32, &str)]) -> Result<u32, String>;
pub fn stop_band(host: &mut dyn ServerHost, id: u32); // at once, for everyone in it
pub fn band_playing(id: u32) -> bool;
pub fn tune_parts(tune: &str) -> Option<Vec<&'static str>>; // the instruments with a part
pub fn tune_part_names(tune: &str) -> Option<Vec<String>>; // each part: trumpet, trumpet_2…
pub fn tune_name(tune: &str) -> Option<String>; // the name the players see: "Les Saints"
// On a client: how a mob plays in a band it hears (its last note's beat and hand, the
// tune's beats since the start), for its renderer: with `Person`, `person_arms`, `draw_person`.
pub fn band_play(entity: u32, partial: f32) -> Option<BandPlay>;
```

### Other mods' bands

`start_band` makes a session of another mod's mobs (the `police` mod's happening): each plays its
instrument's part (the one it names, or the next one in turn) as a player would with a Légendaire
instrument, every octave and accessory unlocked, so the tune sounds as written. The clients play it as any session, from where each mob
stands (the notes, the particles, the samples, the timing); players nearby join it with N, and
dance by it. It ends with the tune (a looping one goes round until stopped), when its mobs are all
dead or gone, or with `stop_band`, which ends it for everyone at once, players who joined too: the
clients hear it end and stop its notes. Such a band counts for no stats or teuf record.

## Files

- `assets/instruments/sounds/`: the samples, built by `scripts/sons-instruments.py` from CC0
  recordings (sources and processing in `CREDITS.md`). About 12 MiB: for each wind and the
  marimba, 8 to 10 recorded notes (a note plays the nearest one, pitched, by at most 5 semitones
  over most of the range) in 5 qualities, short mono Vorbis; the drums', the accessories'
  (`kit/`) and the hand percussions' hits; a cracked note per instrument and a bonk each.
- `scripts/rendre-instruments.py`: renders a score to WAV and OGG with those samples, as the game
  plays them. `INSTRUMENTS_SCORES=dir cargo test -- --ignored write_scores` writes the tunes as
  such scores (and one tune at each quality in turn).
- `assets/instruments/textures/item/`: 32×32 icons drawn by `scripts/dessiner-instruments.py`.
- `data/` and the item definitions: written by `scripts/donnees-instruments.py` (the weapons'
  numbers are at its top).
- The 3D models in the hands and their poses while played (`src/poses/`, `src/looks.rs`): written by
  `scripts/modeles-instruments.py`, one module per instrument in `scripts/modeles/`, drawn
  without the game by `scripts/apercu-modeles.py` (`--percussions`: the accessories on both
  drums and the hand percussions). See `MODELES.md`.

```sh
scripts/sdk.sh both/instruments
cd both/instruments && cargo test
```
