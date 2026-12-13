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
- A jump: one leg up and bent, the arms out a little, more while falling.
- Operators can try the clips: `/animer` lists them, `/animer <name>` plays one on themselves,
  `/animer stop` stops it. `marche` and `salut` ship as examples.

### What stays the game's

The mod draws the parts it moves itself, with the player's skin, in place of the game's. The game
still draws armour, held items, the cape and the elytra where it posed the parts, so a part that
carries one of them is left to the game, never hidden:

| The player has | The game draws |
|---|---|
| a helmet, a pumpkin or a head | the head |
| a chestplate or an elytra | the body and both arms |
| leggings | the body and both legs |
| boots | both legs |
| something in a hand | that arm |
| a cape | the body |
| a hand swinging (hitting, digging) | the body and both arms, for the swing |

The bounce, the lean and the turn lean move the whole body, so they show only when every part is the
mod's: on a player without armour, cape or anything in hand. The other parts still walk.

The game alone poses a player who is dying, asleep, swimming, crawling, gliding or riding, and an
invisible or spectating player (the server tells every client who they are: a client can't tell
for another player). The first-person view is unchanged.

## The library

Two kinds of animation stack on the game's pose, every frame, for every player drawn:

- **Layers**: a function a mod gives, asked each frame with how the person moves (`State`), that
  poses the bones it likes. Walking and running (`src/locomotion.rs`) is one, added through this
  same API.
- **Clips**: Blockbench animations (Bedrock animation JSON, as exported for Player Animation
  Library) the server starts on a player and every client around plays in time.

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

Version 0.1 (`animations = "^0.1"`): additions bump the minor version, changes the major one.

| | |
|---|---|
| `add_layer(Layer { id, priority, bones, pose })` | client: adds a layer, in place of one with the same `id`. `pose: fn(&State, &mut Bones) -> f32` sets bones and answers its weight |
| `State` | what a layer knows: `entity`, `player`, `ticks`, `speed` (blocks a tick: 0.22 walking, 0.28 sprinting), `accel`, `turn`, `step` (the walk's phase, a turn every `stride(speed)` blocks), `on_ground`, `air`, `rise`, `crouching`, `riding`, `holding` (right, left), `look` |
| `add_clips(namespace, json) -> Result<usize, String>` | both sides: the clips of a Blockbench file, named `namespace:name` |
| `play(host, player, name, mirror)`, `stop(host, player)` | server: starts and stops a clip on a player for everyone within 64 blocks |
| `person_pose(&EntityRenderState) -> Option<[BonePose; 8]>` | client: the layers' bones for a mod's own person, for its renderer |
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

### For the mods to come

- Instruments: a layer at 50 on the arms and torso keeps the walk on the legs. An arm holding the
  instrument stays the game's (see above), so the holding pose remains the mod's `get_arm_pose`
  until Horizon lets the library pose the game's own parts.
- Vehicles: the seated pose at the wheel, as above (riding players are otherwise the game's).
- Police and passers-by: their renderer asks `person_pose` each frame and turns its parts by it.
- Dice: a throwing clip played when the cup is thrown.
- Emotes and dances: clips, played by a command or a menu of the mod that offers them.

## Inspiration and licences

The look follows [Smooth Player Animations](https://modrinth.com/mod/smoothplayeranimations)
(all rights reserved) first, then [Fresh Animations](https://modrinth.com/resourcepack/fresh-animations)
(FreshLX's own terms): from their videos only. None of their code, models, animations or textures
is used, and neither is the code of Player Animation Library or playerAnimator; the clip format is
the Bedrock animation JSON Blockbench writes. The two clips shipped here are ours.

MIT, as the rest of this repository.
