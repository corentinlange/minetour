# Animations

Players who move like people: they walk, run, sneak and breathe with knees and elbows that bend, a
bounce in each step, shoulders that swing against the hips and a lean into a run. Nothing to type:
it's on for everyone who has the mod. And a library other mods add their own animations to.
Installed on the server and on each player's game (`side = "both"`).

## What players see

- Standing: a slow breath in the arms and chest.
- Walking: the legs swing with the distance really walked (the feet don't slide), the knee folds
  as a leg passes forward, the body dips as the legs part and rises as they pass, the shoulders
  turn against the hips while the head keeps looking ahead, the arms swing with a bent elbow.
- Running: longer strides, higher knees, arms bent and pumping, the upper body leaning in.
- Starting leans forward, stopping leans back and the legs settle over a few ticks; a turn leans
  the whole body in.
- Sneaking: the game's crouch, with shorter steps and bent knees.
- A jump: one leg up and bent, the arms out a little, more while falling; the knees take the
  landing.
- Seventeen dances, for the people of other mods (the instruments' audience dances them to the
  band) and for players standing still when a mod says so (below):
  - `balancement` (swaying from foot to foot, hips first, loose arms; snapping fingers up high),
    `claquements` (claps in front of the face, stepping side to side; a double clap now and then),
    `sauts` (small hops on the beat, knees bending to take off and to land, a fist pumping up in
    turn; a big tucked jump), `chasses` (side steps there and back, the arms sweeping the way),
    `disco` (one finger pointing up and down across, the other hand on the hip; arms rolling),
    `robot` (stiff poses snapped into a little past and held: jerky on purpose), `vagues` (both
    arms up, swaying, the body rolling under them);
  - `fanfare`: a street band's dance, a carnival's rather than a parade's: a bounce on each beat on
    soft knees, swaying, side steps then crossed steps, the chest thrown back for the big notes,
    a little tucked jump or a turn all the way round. Most of it is in the legs, hips, chest and
    head, so that a musician playing keeps it (`WITHOUT_ARMS`, below);
  - for fun: `moulinets` (big circles of the arms, hips swinging wide, a pause arms up as if it
    were over), `nouille` (a wet noodle: knees giving way, everything wobbling, almost collapsing),
    `guitare` (an imaginary guitar, legs wide, head banging, a windmill strum, a last chord leaning
    back);
  - known ones, cartoon-like: `twerk` (squatting wide, hands on the knees, the hips bouncing on
    every half beat, twice as fast now and then, a look over the shoulder), `gabber` (hakken:
    feet kicking forward in turn, heel and toe, fists pumping: made for 180 beats a minute, a
    kick a beat), `shuffle` (running man, then T-step gliding sideways), `six_seven` (« Six
    seven »: both hands out in front going up and down in turn like scales that can't decide, a
    shrug), `floss` (hips one way, straight arms the other, in front and behind) and `canards`
    (the ducks' dance: beaks, wings, tail down low, four claps).

  They bounce on the beat, bend knees and elbows, move hips and shoulders; the head and the
  forearms follow a little late and overshoot a bit, the feet stay where they're put down, and
  the arms keep out of the body. Each round of eight beats a dancer does one of the dance's two
  takes (most have two), one way round or the other, picked from the dancer and the round so
  that everyone around sees the same, the next coming in over the round's last beat. The moves
  are written in `scripts/animations-danses.py`, which writes their file.
- Operators can try them: `/animer` lists the clips, `/animer <name>` plays one on themselves
  (a dance at 120 BPM), `/animer stop` stops it. `/animer pnj <dance> [bpm]` makes the mods' people
  within 16 blocks dance (`toutes`: each their own), in place of the last such dance wherever it
  was, `/animer pnj stop` stops them. A dance comes in, goes, and gives way to the next over half
  a second. `/animer moi <dance> [bpm]` makes the operator dance whenever they stand still, as a
  mod's dance source would (`/animer moi stop`).

### What stays the game's

The mod draws the parts it moves itself, with the player's skin and the armour on them, in place of
the game's. The armour bends with the limb under it: any material, leather with its dye, trims, the
glint, and other mods' armour that has an equipment file (`assets/<ns>/equipment/`). The game still
draws the rest where it posed the parts, so a part that carries it is left to the game, its armour
following it:

| The player has | The game draws |
|---|---|
| a pumpkin, a head or another item on the head | the head |
| an elytra or a cape | the body |
| something in a hand | that arm |
| a hand swinging (hitting, digging) | the body and both arms, for the swing |
| armour whose textures the mod can't find | the parts under it, and that armour |

The bounce, the lean and the turn lean move the whole body, so they show only when every part is the
mod's: on a player without any of these. The other parts still walk.

A client can't read the trims' registries: a data pack's trim shows if its pattern's texture and its
material's palette have their names, as the game's own do.

The game alone poses a player who is dying, asleep, swimming, crawling, gliding or riding, and an
invisible or spectating player (the server tells every client who they are: a client can't tell
for another player). The first-person view is unchanged.

## The library

Two kinds of animation stack on the game's pose, every frame, for every player drawn:

- **Layers**: a function a mod gives, asked each frame with how the person moves (`State`), that
  poses the bones it likes. Walking and running (`src/locomotion.rs`) is one, added through this
  same API.
- **Clips**: Blockbench animations (Bedrock animation JSON, as exported for Player Animation
  Library) the server starts on a player and every client around plays in time, or a layer
  plays its own way (`clip_pose`): that's how a mod's people dance.

Layers stack by priority, the highest last; each one only sets the bones it lists. A layer's
weight (0 to 1) eases in and out over about a tenth of a second. Clips play over every layer
(`CLIP_PRIORITY`, 100) and fade in and out over a few ticks. By convention: 0 for whole-body
motion (walking), 50 for poses of what a player does (holding an instrument, sitting at a wheel).

### The skeleton

`Bone`: the six parts (`Head`, `Body`, `RightArm`, `LeftArm`, `RightLeg`, `LeftLeg`), `Torso`
(the upper body, turned about the hips; the head keeps looking where it did) and `Root` (the whole
player, about the feet). A `BonePose` is a turn in radians (x, then y, then z, as the game's model
parts), an offset in texels from where the part stands at rest (`rest`), and a bend in radians
that folds an arm or a leg at its middle: positive takes the lower half back (a knee), negative
forward (an elbow). Axes are the game model's: +x the player's left, +y down, -z the front; a
negative x turn takes an arm or a leg forward, a positive one leans the torso forward.

### API

Version 0.2 (`animations = "^0.2"`): additions bump the minor version, changes the major one.
0.2 added `clip_pose`, the dances, `part_poses` and `person_model`; clips of a namespace now
replace only those of the same name. 0.2.4 added `set_dance_source` and `drawn_parts`, within
0.2 so that the mods depending on `^0.2` keep it. 0.2.5 added nine dances at the end of `DANCES`
(an index keeps its dance; the array is longer), `dance_title` and `WITHOUT_ARMS`.

| | |
|---|---|
| `add_layer(Layer { id, priority, bones, pose })` | client: adds a layer, in place of one with the same `id`. `pose: fn(&State, &mut Bones) -> f32` sets bones and answers its weight |
| `State` | what a layer knows: `entity`, `player`, `ticks`, `speed` (blocks a tick: 0.22 walking, 0.28 sprinting), `accel`, `turn`, `step` (the walk's phase, a turn every `stride(speed)` blocks), `on_ground`, `air`, `rise`, `crouching`, `riding`, `holding` (right, left), `look` |
| `add_clips(namespace, json) -> Result<usize, String>` | both sides: the clips of a Blockbench file, named `namespace:name` |
| `play(host, player, name, mirror)`, `stop(host, player)` | server: starts and stops a clip on a player for everyone within 64 blocks |
| `clip_pose(name, seconds, mirror) -> Option<Bones>` | both: a clip's bones at a time, looped or held |
| `DANCES`, `DANCE_BEAT`, `own_dance(entity)` | the dances' names (new ones added at the end), a beat in clip seconds (0.5: they're written at 120 BPM), and the dance, lag (within a tenth of a beat) and side a person picks from its id, among all of `DANCES` |
| `dance_title(name) -> Option<&str>` | the name to show of a dance, with its namespace or not: `six_seven` is « Six seven » |
| `dance_pose(name, &State, beats) -> Option<Bones>` | client: a dance (or the person's own with `None`) `beats` into the music, the head still looking where it does; each round of eight beats one of its takes, as everyone around sees it |
| `WITHOUT_ARMS` | the bones of a dance to take for someone whose arms are busy (an instrument): head, body, legs, waist and root. A layer that dances a musician sets `bones: &animations::WITHOUT_ARMS` and lets the instrument's layer pose the arms; the waist turns the arms with it, so the instrument leans and sways with the dance. A player's own dance (`set_dance_source`) sits at priority 60: a layer above it posing the arms (an instrument's, at 90) keeps them |
| `person_pose(&EntityRenderState) -> Option<[BonePose; 8]>` | client: the layers' bones for a mod's own person, for its renderer; an operator's `/animer pnj` dance on top |
| `person_model(&[BonePose; 8]) -> ModelPart` | client: a person's model posed by them, arms and legs bending, on a 64x64 player skin: draw it with the person's sprite |
| `part_poses(&[BonePose; 8]) -> [PartPose; 6]` | client: where each part stands, waist and root folded in: to hang what a person carries, or pose a model of one's own |
| `set_dance_source(fn(&dyn ClientHost, u32) -> Option<Dancing>)` | client: what a player (by entity id) dances when standing still; asked each frame for each player drawn, the window's own too. `Dancing { dance, beats }`: an index into `DANCES` and the beats into the music now, with the fraction (from a tempo alone, `seconds * bpm / 60`). The dance fades in over half a second on a player standing on the ground, not sneaking, riding or using an item, and out as soon as they move; the head keeps looking around. The last source set is the one asked |
| `set_choreography_source(fn(&dyn ClientHost, u32) -> Option<Choreography>)` | client: a dance several players do together (the emotes mod's), asked before the dance source and shown the same way. `Choreography { dance, beats, leader }`: everyone with the same `leader` dances the same takes, the same way round |
| `people_dancing() -> Vec<(u32, usize)>` | client: the mods' people drawn dancing in the last instant, by entity id, and which of `DANCES` |
| `drawn_parts(entity_id: u32) -> Option<DrawnPose>` | client: the pose a player (the window's own included, in the first person too, its body turned toward where it walks and never more than 50° from where it looks, as the game turns it) or a mod's person was drawn in at the last frame, None after a second without. `DrawnPose { parts: [DrawnPart; 6], bones, slim }`, parts in `Bone::PARTS`' order; `DrawnPart { from, size, bend, joint, to_world }`: the box from its pivot (texels), the fold of its lower half about x at `joint` (height and depth from the pivot), and the 3x4 matrix from the part's frame to the world (blocks); `point([x, y, z])` gives where a point of the box was drawn, a corner bent as the model bent it. A part the game drew itself (an item in hand) is where the game posed it |
| `Bone`, `BonePose`, `Bones`, `rest`, `stride`, `CLIP_PRIORITY` | the types above |

### Adding an animation from another mod

Depend on the library optionally, so the mod works without it, in `horizon-mod.toml`:

```toml
[dependencies]
animations = { version = "^0.1", optional = true }
```

The launcher adds the crate and a feature `animations` when it is installed; don't add them to
`Cargo.toml`. Only let a plain `cargo clippy` know the feature, as `both/smartphone` does:

```toml
[lints.rust]
unexpected_cfgs = { level = "warn", check-cfg = ['cfg(feature, values("animations"))'] }
```

A layer: a driver's hands on the wheel, for the players the mod knows are driving.

```rust
#[cfg(feature = "animations")]
fn at_the_wheel(s: &animations::State, out: &mut animations::Bones) -> f32 {
    use animations::{Bone, BonePose};
    if !s.riding || !drivers().contains(&s.entity) {
        return 0.0;
    }
    for (bone, side) in [(Bone::RightArm, 1.0), (Bone::LeftArm, -1.0)] {
        let arm = BonePose::turned(-1.1, 0.0, -0.15 * side);
        out.set(bone, BonePose { bend: -0.6, ..arm });
    }
    1.0
}

fn client_setup(&self, host: &mut dyn ClientHost, _: &mut ClientSetupEvent) {
    mod_api::if_installed!(host, animations, {
        animations::add_layer(animations::Layer {
            id: "vehicles:wheel",
            priority: 50,
            bones: &[animations::Bone::RightArm, animations::Bone::LeftArm],
            pose: at_the_wheel,
        });
    });
}
```

A clip: draw it in Blockbench (an animation for Player Animation Library's player model), export
the JSON to `assets/<mod>/player_animations/`, add it on both sides and play it from the server.

```rust
const THROW: &str = include_str!("../assets/dice/player_animations/throw.json");

fn client_setup(&self, host: &mut dyn ClientHost, _: &mut ClientSetupEvent) {
    mod_api::if_installed!(host, animations, {
        let _ = animations::add_clips("dice", THROW);
    });
}

fn server_about_to_start(&self, host: &mut dyn ServerHost, _: &mut ServerAboutToStartEvent) {
    mod_api::if_installed!(host, animations, {
        let _ = animations::add_clips("dice", THROW);
    });
}

// When a player throws:
mod_api::if_installed!(host, animations, {
    let _ = animations::play(host, player, "dice:throw", false);
});
```

Clips read: `loop` (`true`, `false`, `"hold_on_last_frame"`), `animation_length`, and for each bone
`rotation`, `position` and `bend`, as one value or keys by time (linear, `catmullrom`, `step`).
Bones: `head`, `torso` (the body part), `right_arm`, `left_arm`, `right_leg`, `left_leg`, `body`
(the whole player) and `waist` (ours: the upper body about the hips). Molang isn't read: a file
that uses it is refused with the reason.

In those files, rotations are in degrees: x positive takes an arm or a leg forward and up, z
positive takes a hanging right arm out (a raised one in), the left one the other way; `waist`
x negative leans forward. Positions are in pixels, y up. `bend` negative folds a knee back,
positive an elbow forward. The dances (`danses.json`) are loops of eight beats at 120 BPM with a
key every quarter beat: open them in Blockbench to touch them up.

### For the mods to come

- Instruments: a layer at 50 on the arms and torso keeps the walk on the legs. An arm holding the
  instrument stays the game's (see above), so the holding pose remains the mod's `get_arm_pose`
  until Horizon lets the library pose the game's own parts.
- Vehicles: the seated pose at the wheel, as above (riding players are otherwise the game's).
- Police and the instruments' audience: done (see their READMEs). Their renderer asks
  `person_pose` each frame and draws `person_model`; what they carry hangs on `part_poses`; an arm
  that holds something keeps the mod's own pose, straight. A layer of theirs makes them dance:

  ```rust
  #[cfg(feature = "animations")]
  fn dance(s: &animations::State, out: &mut animations::Bones) -> f32 {
      let Some(beats) = beats_into_the_music(s.entity) else {
          return 0.0;
      };
      match animations::dance_pose(None, s, beats) {
          Some(bones) => {
              *out = bones;
              1.0
          }
          None => 0.0,
      }
  }
  ```

- Dice: a throwing clip played when the cup is thrown.
- Emotes: a wheel that plays the dances (and other clips) on the player, with `play`.
- Music: people who dance when a speaker or a phone plays music near them need the phone mod to
  tell the server what plays where, and how fast if it knows.
- A party: players standing still near a band dance (`set_dance_source`), the dance and tempo
  from the band, for the instruments mod to say:

  ```rust
  #[cfg(feature = "animations")]
  fn dancing(host: &dyn ClientHost, player: u32) -> Option<animations::Dancing> {
      let (dance, beats) = band_near(host, player)?;
      Some(animations::Dancing { dance, beats })
  }

  // In client_setup:
  mod_api::if_installed!(host, animations, {
      animations::set_dance_source(dancing);
  });
  ```

- A shadow or a reflection of people: `drawn_parts` gives each part as drawn; its box's eight
  corners are `part.point([x, y, z])` for x in `from[0]` and `from[0] + size[0]`, and so on (an
  arm or a leg bent: the halves above and below `joint[0]`).

## Previewing

To judge an animation without starting the game:

```sh
scripts/animations-gifs.sh OUT
```

From the repository's root, with cargo and python3 (and ffmpeg, if there, for an MP4 of each
scene). An ignored test (`src/preview.rs`) plays each scene through the mod's own code, as a client
sees another player (walking at 4.3 blocks a second, running at 5.6, sneaking, jumping, standing,
each dance for two rounds at 120 BPM, the fanfare as a musician dances it, a player dancing still
then walking off), and writes the poses of each frame, 30 a second, to `OUT/poses.json`.
`scripts/animations-gifs.py` then draws, with a plain skin of its own:

- `OUT/<scene>.gif`: the scene from three-quarters front and from the side, on a floor of
  half-block squares that follows the player, the feet leaving a print where they touch it;
- `OUT/danses.gif`: the eight dances side by side, the beat lit above each;
- `OUT/animations.html`: a page that plays them all, to turn around, zoom, pause, step frame by
  frame, slow down and show each part's axes, on a computer or a phone.

It also prints, for each scene, how fast a foot on the floor slides, how far the arms go into the
body or the head (from the shoulder's pivot down), the largest turn between two frames and at the
loop, how fast a bone turns at most and how fast that changes (a jerk shows as a sharp change of
speed), and, for a dance, where it is lowest against the beat.

The dances are written in `scripts/animations-danses.py` (`python3 scripts/animations-danses.py`
rewrites `assets/animations/player_animations/danses.json`): each a function of the beat giving
where the hips and feet are and how the waist, head and arms turn; the legs worked out to reach
the feet, the head and forearms on springs, the arms moved out of the body where they would go
in, and each channel written with as few keys as keep it within a degree.

## Inspiration and licences

The look follows [Smooth Player Animations](https://modrinth.com/mod/smoothplayeranimations)
(all rights reserved) first, then [Fresh Animations](https://modrinth.com/resourcepack/fresh-animations)
(FreshLX's own terms): from their videos only. None of their code, models, animations or textures
is used, and neither is the code of Player Animation Library or playerAnimator; the clip format is
the Bedrock animation JSON Blockbench writes. The clips shipped here are ours: the walk and the
dances, written from scratch by `scripts/animations-danses.py`; the known dances (twerk, gabber,
shuffle, floss, six seven, the ducks') are drawn from how people dance them, no emote's file or
animation is used.

MIT, as the rest of this repository.
