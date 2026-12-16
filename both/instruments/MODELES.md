# The instruments' 3D models

Each instrument has a 32×32 icon (`scripts/dessiner-instruments.py`) and a 3D model. The icon is
what the inventory, the ground, item frames and the phone's shop show; the model is what a player
holds, in the first and the third person, and what they play. The trumpet is the reference.

## How it works in the game

- **Which model.** `assets/instruments/items/<item>.json` (written by
  `scripts/donnees-instruments.py`) selects on `minecraft:display_context`: `gui`, `ground`,
  `fixed` and `on_shelf` take the icon, every other context `<x>_3d`. Each is a
  `minecraft:damage` dispatch over the three wears: `<x>…`, `<x>…_dented` past half,
  `<x>…_very_dented` past four fifths (the same thresholds as `Wear::of`).
- **Playing.** A player plays when they started a note in the last 30 ticks, or are in a
  session (`Client::playing`). That eases into the `playing` signal (0 to 1 over 3 ticks).
- **Players: the mod draws.** For a player holding an instrument in the main hand,
  `get_arm_pose` gives that hand the mod's pose `instruments:play`, `arm_pose_transform` sets
  both arms from the pose's angles (rest, then `playing`, the notes…), `render_worn_equipment`
  hides the item in their hand, and a layer on the player models (`looks::Layer`) draws it:
  in the hand at rest (the pose's `third_person` display, on the arm as vanilla would), at its
  anchor (the mouth or the chest, following the head or the body) while played, or whenever held
  with `worn_when_held`. Mobs holding one keep the vanilla item. With the `animations` mod, a
  layer of it (`instruments:worn`, over its walk and the dances) poses the head, body and both
  arms the same way while an instrument is worn: without it, the animations mod would draw the
  free arm its own way.
- **Other mods' people.** `instruments::person_arms` and `instruments::draw_person` give a
  person of another mod (the police band's musicians) an instrument's arms and draw it on its
  posed head, body and arms, playing or carried, as a player's.
- **First person.** `render_hand` cancels the game's item and draws it again from the pose's
  `first_person` display, going to `first_person_playing` with `playing`, with its parts: the
  parts that follow an arm move as that arm does in the third person (the sticks hit).
- **Parts.** The instrument itself is drawn as the item (`<x>_3d` and its wears, its glint); its
  parts are standalone models (`<x>_<part>`), resolved again after each resource reload. A part
  follows the instrument (valves, slide, keys), the head (a mouthpiece that stays at the lips),
  the body (a strap, drawn only while worn) or an arm (sticks, mallets).
- **Notes.** Each note a client hears (`looks::note`) also shows vanilla's note particle,
  coloured by its pitch as a note block's (F sharp 3 is green, round the hues every two
  octaves), coming out of the pose's `notes_from` (the bell, the drum's head; for the drums the
  right then the left point, as the sticks), 0.3 block above it, then rising as a note
  block's. At most one every 3 ticks per player; a held note shows one at its start. For the
  player's own notes in the first person, two blocks ahead, on the right of the crosshair. The
  client command `/instruments-notes` writes each one to the game's log (where, which colour,
  and whether the game took it), and stops at the second time.

Code: `src/looks.rs` (poses, signals, layer, first person, particles), the hooks in
`src/lib.rs`, the notes it hears from `src/client.rs` (`start`, `play_rolls`).

## Adding or changing an instrument

You write **`scripts/modeles/<x>.py`**. Then:

```sh
python3 scripts/modeles-instruments.py <x>      # writes the files below
python3 scripts/apercu-modeles.py <x>           # target/apercu/<x>.png, and each view in <x>/
python3 scripts/apercu-modeles.py --planche     # all eighteen side by side: planche.png
cd both/instruments && cargo test               # the pose is read by the mod (include_str!)
```

The script writes, and you never edit by hand:

- `both/instruments/assets/instruments/models/item/<x>_3d.json`, `<x>_3d_dented.json`,
  `<x>_3d_very_dented.json`: the body;
- `<x>_<part>.json` and its two wears, for each part;
- `both/instruments/assets/instruments/textures/item/<x>_3d.png`, `_dented`, `_very_dented`;
- `both/instruments/src/poses/<x>.json`, with the displays;
- `both/instruments/src/poses.rs`, every pose as a Rust string: Horizon's build copies a mod's
  `.rs` files only, so the mod can't `include_str!` the JSON files.

Shared files, to change with care (every instrument uses them): `scripts/modeles/commun.py`,
`scripts/modeles-instruments.py`, `scripts/apercu-modeles.py`, `scripts/donnees-instruments.py`,
`scripts/dessiner-instruments.py`, `assets/instruments/items/*.json`, the icons, `src/*.rs`.

A module defines, as `trumpet.py` does:

- `NAME`, `READY = True` (False keeps the icon in the hand);
- `build(m)`: the boxes, on a `commun.Model` (`m.box`, `m.bar`; see their docstrings). A box
  with `part="slide"` belongs to the part `slide`;
- `DISPLAY`: `thirdperson_righthand` (in the hand at rest) and `firstperson_righthand` (the left
  hands mirror them; `gui`, `ground`, `fixed` show the icon);
- `DISPLAY_PLAYING`: the first person's display while playing (only `firstperson_righthand`);
  `commun.seen_from(eye)` gives one that puts a point of the model under the eye;
- `POSE`: the pose (below);
- optionally its own painting (`paint=` on a box, as the trumpet's bell and buttons) or
  `wear(texture, heavy, seed)` to replace `commun.wear`.

## The model

- Texels, as a block model: 16 a block, elements within −16 to 32 on each axis.
- The point (8, 8, 8) is the anchor: the mouthpiece's rim at the lips, or for a body instrument
  the point it hangs from at the top of the chest's front (see `place` to move it). +z is the
  player's front, +y up, +x **the player's left**.
- Single-axis rotations at any angle, or `x`/`y`/`z` angles, as `elements[].rotation` takes them.
- Its `display` transforms are clamped by the game: translation ±80 texels, scale ±4.

## Art direction

- **Scale**: the player's arm is 12 texels, about 66 cm: **1 texel ≈ 5.5 cm**. Real sizes,
  roughly: trumpet 50 cm (9–10 texels, done), trombone 115 cm closed (~20, the slide out another
  ~10), euphonium 60 cm tall (~11, bell up), sousaphone around the torso with the bell above the
  head (bell ~12 wide), alto sax 65 cm (~12), snare drum 35 cm across and 15 deep (~6×3), bass drum
  65 cm across and 30 deep (~12×5), on the chest; tenor sax 80 cm (~15, the crook's hump), baritone
  sax 115 cm from the bow to its neck's loop (~20, worn whenever held at the right side), mellophone
  70 cm long (~13, bell 5.8 wide), flute 67 cm (~12, out to the right), clarinet 66 cm (~12, down
  ahead at 40°), marimba 14 wide (77 cm) and 7 deep, at the waist (worn whenever held, two
  mallets). Check them on the `--planche`.
- **Texel density** as vanilla's: one texture pixel a texel (the layout does it; faces under a
  texel get one pixel). Thinner bars (0.4 to 0.8) for small details only: pipes, keys, rods.
- **Colours**: only `PALETTES` (from the icons): `brass`, `silver`, `patina`, `hole`, `black`,
  `head`, `red`, `blue`, `wood`, `felt`, `tape`, `green`, `white`, `glass`, `cap_red`, five shades
  each (0 outline to 4 shine). `paint_face` lights from the top left: tops a shade lighter, big
  faces outlined (shade 1) and lit on their top and left edges, a glint on long thin metal.
- **Wear**: generated (`commun.wear`): dents in the metal; very worn, patina on the brass's
  shadows and scuffed drum heads. Check all three in the preview's first row.
- **Texture**: generated by the module, never drawn by hand. Its size follows from the faces
  (16 to 128): aim for 32 (trumpet, sax, snare drum) or 64 (trombone, euphonium, sousaphone, bass
  drum); the flute and the clarinet, thin, fit in 16.
- **Elements**: as few as read well: the trumpet has 15 and 6 in its parts; 20 to 40 for the
  bigger brass, 60 at most for the sousaphone. The later six: tenor sax 22 + 12 in its parts,
  baritone sax 25 + 12, mellophone 31 + 6, flute 8 + 7, clarinet 14 + 7, marimba 26 + 10.
- First person: playing, the instrument sits below the eyes, the crosshair clear, a few
  texels of it at most in the middle of the screen (the drums: their head and both sticks in
  sight); at rest, low on the right as a held item.

## The pose (`POSE`, written to `src/poses/<x>.json`)

```python
POSE = {
    "anchor": "head",            # "head" (at the mouth), "body" (on the chest) or "hand"
    "notes_from": [[8, 8, 19.5]],  # texels: where the notes' particles come out (the bell)
    "place": {"translation": [0, 0, 0], "rotation": [8, 0, 0], "scale": [1, 1, 1]},
    "follow_head": True,         # arms turn with the head (pitch at most ±1.2 rad, as the horn)
    "worn_when_held": False,     # at its anchor whenever held (sousaphone, drums), not only played
    "fingering": {               # brass: open notes (concert MIDI) and valves per semitone lowered
        "harmonics": [46, 58, 65, 70, 74, 77, 82],
        "valves": [[], [2], [1], [1, 2], [2, 3], [1, 3], [1, 2, 3]],
    },
    "arms": {                    # degrees: pitch (−90 raises the arm ahead), yaw, roll
        "right": {"rest": [-120, -33, 0], "beat": [4, 0, 0], "sway": [1.5, 0, 0]},
        "left": {"rest": [-106, 28, 0], "sway": [1.5, 0, 0]},
    },
    "parts": {                   # each part: what it follows, its pivot and moves per signal
        "valve1": {"pivot": [8, 8, 8], "valve1": {"translation": [0, -0.5, 0]}},
    },
}
```

The module doesn't write `display`: `modeles-instruments.py` adds it to the pose from `DISPLAY`
and `DISPLAY_PLAYING` (`third_person`, `first_person`, `first_person_playing`).

- `place`: from the anchor, as a `display` transform: translation in texels, then turns in
  degrees about x, then y, then z (+x the player's left, +y up, +z ahead), then scale. The mouth
  is 2 texels under the head's pivot (the neck) and 4 ahead; the chest's anchor is the top of the
  body's front.
- **Signals** (0 to 1 unless said): `beat` (1 at each note, gone in 4 ticks), `beat_right` and
  `beat_left` (the same, the notes alternating between them: sticks), `held` (1 while a note
  sounds, 8 ticks after it starts, then fading), `slide` (how far below its open note the note is,
  0 to 6 semitones as 0 to 1, from the `fingering`, eased over 2 ticks: the trombone's slide),
  `valve1` to `valve3` (`held` while the note's fingering uses it), `sway` (−1 to 1 over 2 s
  alone; in a band, over two beats of its tune, so the band sways together),
  `playing` (1 while the player plays, eased over 3 ticks: from the rest to the ready pose).
  An arm's angles and a part's moves are its rest plus each signal times its value. A drum's hit
  is a note: `beat`, `beat_right`/`beat_left` work, `held`, `slide` and the valves stay 0 (a
  roll hits every tick).
- **Arms**: the angles are the model's, absolute, as vanilla's `ModelPart.xRot`… for the right and
  the left arm (physical arms: a left-handed player is not mirrored). To put a hand on a point
  of the instrument, read the preview's close views from the front, the side and above.
- **Parts**: `translation` in texels, `rotation` in degrees about the `pivot`, x then y then z.
  Each part named in `parts` must have boxes with that `part=` and the reverse
  (`modeles-instruments.py` checks it). `follows`:
  - `instrument` (the default): moves with it;
  - `head`: modelled with the head straight, it turns with the head about the neck while
    played (`playing`), with the body otherwise (a mouthpiece, so that it stays at the lips
    when the player looks up or aside);
  - `body`: drawn only while the instrument is worn (a strap, a sling);
  - `right_arm`, `left_arm`: modelled with that arm at `modelled_at` (its angles, the arm's
    `rest` if left out), it follows the arm exactly as an item in that hand would (sticks,
    mallets); its moves still apply, in the instrument's frame.

  Besides the signals, a part may have a `rest` move, always applied.
- **`moves`** (optional): the instrument's own moves while worn, as a part's, about its
  `pivot` (texels): `{"pivot": [12, 9, 6], "sway": {"rotation": [0, 0, 2.5]}, "beat":
  {"translation": [0, 0.3, 0]}}` rocks the sousaphone on its shoulder and lifts it at each
  breath. The parts that follow the instrument move with it.
- **`notes_from`**: one point, or one for each hand (right, left) for the drums, in the model's
  texels: on the bell's mouth or the drum's head. The particle goes up by itself.
- **`mounts`** (snare and bass drum only): the five places of the accessories, slot 1 first,
  each `{"at": [x, y, z], "rotation": [x, y, z]}`: the point, in the drum's texels, where an
  accessory's model has its (8, 8, 8), and its turns in degrees (x, then y, then z).
  `src/percussion.rs` draws the accessories there, after the drum, wherever the drum is drawn.

### Hand percussions and accessories

The hand percussions (`tambourine.py`, `maracas.py`, `triangle.py`, `claves.py`, `guiro.py`,
helpers in `tenu.py`) have no body: every box is a part that follows an arm, modelled with that
arm at its playing angles (`modelled_at`), so that each piece stays in its hand. They are worn
whenever held, the arms low at rest and raised in front of the chest while played.

The accessories (`accessoires.py`) are one model each, `models/item/accessory_<id>.json`, with
their own texture, standing upright on a short rod from their clamp at (8, 8, 8). They are
written with the eighteen instruments when `modeles-instruments.py` runs without a name.

### The later six

`tubes.py` holds what they share: `tube` and `path` (the sousaphone's, point to point), `rim` (a
round bell's octagonal rim), `Upright` (a sax drawn upright then laid on the player so that its
mouthpiece's tip is at the mouth, as `alto_sax.py` does) and `reach` (the arm's pitch and yaw that
put its fist on a point of the instrument, from the shoulders' pivots: write the hand's place,
not its angles).

- `tenor_sax.py`: the alto's build, bigger, the neck with the tenor's crook; anchor `body`,
  hanging on its strap (a part following the body), the mouthpiece following the head, keys
  pressed by `valve1` to `valve3`.
- `baritone_sax.py`: upright at the player's right, the bow at the thigh, the bell ahead by the
  hip, the neck's loop by the cheek and the mouthpiece coming from the right; worn whenever held
  (the arms low at rest, on the keys while played), a harness following the body.
- `mellophone.py`: the trumpet's way (anchor `head`, `follow_head`, valves as parts), its wrap
  under the valves and a wide bell; the fingering of an F horn.
- `flute.py`: anchor `head`, out to the right, a little ahead and down; the fists under it (the
  flute shows on top of the arms), keys pressed by `valve1` to `valve3`; silver tarnished when
  very worn (the euphonium's wear).
- `clarinet.py`: anchor `head`, down ahead at 40°; the fists behind it, so that it shows in front
  of the hands; black wood scratched when worn, its silver keys dented.
- `marimba.py`: anchor `body`, worn whenever held: rosewood bars (naturals near the player,
  sharps behind and higher, the low notes on the left) over the resonators, on a carrier and
  straps following the body. Two yarn mallets follow the arms as the snare drum's sticks:
  modelled with the arm ready (`UP`), the head landing on its bar when `beat_right` or
  `beat_left` brings the arm down; `notes_from` the right, then the left.

## The preview

`scripts/apercu-modeles.py <x>` draws, from the files the game reads and with the game's
transforms (element rotations, display transforms and their clamps, the player model's parts,
the held item's place in the hand, the first-person hand with a 70° field of view, the layer's
anchors and the entity lighting): the icon; the model new, dented and very dented; held at rest
and played, from the front, the side and behind; close views from the front, the side and above;
a note, the next note (other hand), the lowest note, looking up and down 30°, the head turned;
very worn; the first person at rest, played, a note on each hand, the lowest note and in the off
hand. A note shows a red cube where its particle comes out. The sheet is `<x>.png`, each view
also in `<x>/NN-view.png`. `--planche` puts the eighteen side by side, played, from the side, and
held. `--percussions` draws the accessories alone, the snare and bass drums with five each (alone,
held, played, from the side, close and in the first person), and the hand percussions played,
close and in the first person. Pure Python, no packages; a few seconds.

## Limits

- The arms' angles are set once a tick (20 per second), not each frame: the notes' motion of
  the arms is a little stepped; the parts move each frame.
- Sneaking: the layer follows the posed head and body (the lean included); whether the model's
  drop of 0.125 block reaches the layer's frame is to check in the game. A head anchor's pitch
  stops at ±1.2 rad, as the arms' do. The note particles don't follow the lean.
- Not yet seen in the game: everything above was checked against Horizon's source and the
  preview, not in a running client.
- A left-handed player (main hand left) holds the instrument the same way.
- The mod's pose applies to the main hand: an instrument in the off hand is drawn as an item.
- The standalone parts are drawn with the block sprites: their texture shares the block array's
  size (the largest sprite), which only matters past 128 pixels.
