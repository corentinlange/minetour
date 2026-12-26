//! The poses of a few scenes, frame by frame, to look at outside the game:
//! `ANIMATIONS_POSES=poses.json cargo test --release -- --ignored poses`
//! (`scripts/animations-gifs.sh` draws them as GIFs and a web page). With
//! `ANIMATIONS_CLIPS=file.json`, another mod's clips instead.
//!
//! Each scene is played tick by tick as a client sees another player: its
//! position moves as the game moves a player (speeding up, slowing down,
//! jumping, falling), `Motion` follows it, and each frame asks the layers
//! and mixes them as `render_player_pre` does. The dances are played as the
//! mods' people dance them, over their standing pose.
use crate::model::part_poses;
use crate::motion::Motion;
use crate::pose::{self, Laid};
use crate::{
    Bone, BonePose, Bones, DANCE_FADE, DANCES, FORCED_PRIORITY, State, WITHOUT_ARMS, dance_bones,
    eased, may_dance, own_dance_laid, toward,
};

/// Who dances the dances, for their rounds' takes.
const DANCER: u32 = 7;
use mod_api::serde_json::{Map, Value, json};
use std::f32::consts::TAU;

const FPS: u32 = 30;
/// Blocks a tick: walking at 4.3 blocks a second, sprinting at 5.6, sneaking
/// at 1.3.
const WALK: f64 = 4.3 / 20.0;
const RUN: f64 = 5.6 / 20.0;
const SNEAK: f64 = 1.3 / 20.0;
/// The tempo the dances are played at: the one they're written at.
const BPM: f32 = 120.0;

/// What the player does on a tick.
#[derive(Clone, Copy, Default)]
struct Input {
    speed: f64,
    jump: bool,
    sneak: bool,
}

/// A player moved as the game moves one: on the ground the speed reaches
/// the one wanted in a few ticks, in the air it barely changes, a jump
/// starts at 0.42 blocks a tick up (a sprint adds 0.2 forward).
#[derive(Default)]
struct Body {
    at: [f64; 3],
    speed: f64,
    rise: f64,
    air: bool,
}

impl Body {
    fn tick(&mut self, input: Input) {
        if self.air {
            let push = if input.speed > WALK { 0.026 } else { 0.02 };
            self.speed = self.speed * 0.91 + if input.speed > 0.0 { push } else { 0.0 };
        } else {
            self.speed = self.speed * 0.546 + input.speed * 0.454;
            if input.jump {
                self.rise = 0.42;
                self.air = true;
                if input.speed > WALK {
                    self.speed += 0.2;
                }
            }
        }
        self.at[2] += self.speed;
        if self.air {
            self.at[1] += self.rise;
            self.rise = (self.rise - 0.08) * 0.98;
            if self.at[1] <= 0.0 {
                self.at[1] = 0.0;
                self.rise = 0.0;
                self.air = false;
            }
        }
    }
}

/// When a scene ends: after so many seconds, or after at least so many
/// seconds on a whole walk cycle, so that it loops without a jump.
#[derive(Clone, Copy)]
enum Until {
    Seconds(f32),
    Cycle(f32),
}

struct Scene {
    name: &'static str,
    /// Ticks played before the first frame, to start in the scene's stride.
    warm: i64,
    until: Until,
    /// What the player does on tick `n`, counted from the first frame (the
    /// warm-up's are negative).
    input: fn(i64) -> Input,
    /// The dance a mod says the player does when standing still.
    dance: Option<&'static str>,
}

const SCENES: [Scene; 8] = [
    Scene {
        name: "repos",
        warm: 40,
        // One breath (`locomotion`: a sine of 0.075 a tick).
        until: Until::Seconds(TAU / 0.075 / 20.0),
        input: |_| Input::default(),
        dance: None,
    },
    Scene {
        name: "marche",
        warm: 60,
        until: Until::Cycle(2.5),
        input: |_| Input {
            speed: WALK,
            ..Input::default()
        },
        dance: None,
    },
    Scene {
        name: "course",
        warm: 60,
        until: Until::Cycle(2.5),
        input: |_| Input {
            speed: RUN,
            ..Input::default()
        },
        dance: None,
    },
    Scene {
        name: "accroupi",
        warm: 60,
        until: Until::Cycle(2.5),
        input: |_| Input {
            speed: SNEAK,
            sneak: true,
            ..Input::default()
        },
        dance: None,
    },
    Scene {
        name: "depart-arret",
        warm: 40,
        until: Until::Seconds(3.5),
        // Half a second standing, two walking, one stopped.
        input: |n| Input {
            speed: if (10..50).contains(&n) { WALK } else { 0.0 },
            ..Input::default()
        },
        dance: None,
    },
    Scene {
        name: "saut",
        warm: 40,
        until: Until::Seconds(2.0),
        input: |n| Input {
            jump: n == 8,
            ..Input::default()
        },
        dance: None,
    },
    Scene {
        name: "saut-course",
        warm: 60,
        until: Until::Cycle(2.0),
        input: |n| Input {
            speed: RUN,
            jump: n == 10,
            ..Input::default()
        },
        dance: None,
    },
    Scene {
        name: "teuf",
        warm: 40,
        until: Until::Seconds(4.0),
        // Dancing still for two seconds, then walking off.
        input: |n| Input {
            speed: if n >= 40 { WALK } else { 0.0 },
            ..Input::default()
        },
        dance: Some("animations:vagues"),
    },
];

/// A player another client sees, and how that client follows it.
struct Seen {
    body: Body,
    motion: Motion,
    /// Where it stood the tick before, to draw it between the two.
    last: [f64; 3],
}

impl Seen {
    fn tick(&mut self, input: Input) {
        // The client follows the player at the start of its tick, before
        // the world moves it: one tick behind where it's drawn.
        self.motion.on_ground = Some(!self.body.air);
        self.motion.tick(Some(self.body.at));
        self.last = self.body.at;
        self.body.tick(input);
    }
}

/// The scene's frames, each with where the player stands and its bones.
fn play(scene: &Scene) -> Vec<Value> {
    let mut seen = Seen {
        body: Body::default(),
        motion: Motion::new(),
        last: [0.0; 3],
    };
    for n in -scene.warm..0 {
        seen.tick((scene.input)(n));
    }
    // From where the first frame stands, and in the walk cycle.
    let origin = seen.last[2];
    let first = seen.motion.now(0.0).step;
    let mut frames = Vec::new();
    let mut ticks = 0;
    let mut turns = 0.0;
    // How much of the dance shows, as `fade` has it, starting in.
    let mut dancing = 1.0;
    for f in 0.. {
        let seconds = f as f32 / FPS as f32;
        let at_tick = seconds * 20.0;
        while ticks < at_tick.floor() as i64 {
            seen.tick((scene.input)(ticks));
            ticks += 1;
        }
        let partial = at_tick.fract();
        let now = seen.motion.now(partial);
        let turned = ((now.step - first) / TAU + 1e-4).floor();
        let done = match scene.until {
            Until::Seconds(s) => seconds >= s - 1e-4,
            // On the frame a new cycle starts: the first one again.
            Until::Cycle(s) => seconds >= s && turned > turns,
        };
        if done {
            break;
        }
        turns = turned;
        let state = State {
            entity: 1,
            player: true,
            ticks: (scene.warm + ticks) as f32 + partial,
            speed: now.speed,
            accel: now.accel,
            turn: now.turn,
            step: now.step,
            on_ground: !seen.body.air,
            air: now.air,
            rise: now.rise,
            crouching: (scene.input)(ticks - 1).sneak,
            ..State::default()
        };
        let mut laid = layered(&state);
        if let Some(name) = scene.dance {
            let to = if may_dance(&state, false) { 1.0 } else { 0.0 };
            dancing = toward(dancing, to, 1.0 / FPS as f32, DANCE_FADE);
            let beats = seconds * BPM / 60.0;
            laid.extend(own_dance_laid(name, 1, beats, eased(dancing)));
        }
        let (bones, _) = pose::mix([BonePose::default(); 8], laid);
        let (last, at) = (seen.last, seen.body.at);
        let mut at: [f64; 3] =
            std::array::from_fn(|i| last[i] + (at[i] - last[i]) * partial as f64);
        at[2] -= origin;
        let mut frame = frame(seconds, at, &bones);
        frame["state"] = json!({
            "speed": round(now.speed * 20.0),
            "step": round(now.step - first),
            "air": round(now.air),
            "on_ground": !seen.body.air,
        });
        frames.push(frame);
    }
    frames
}

/// Every layer's bones for `state`, at the weight it answers.
fn layered(state: &State) -> Vec<Laid<'static>> {
    pose::layers()
        .iter()
        .map(|l| {
            let mut pose = Bones::default();
            let weight = (l.pose)(state, &mut pose).clamp(0.0, 1.0);
            Laid {
                priority: l.priority,
                bones: l.bones,
                pose,
                weight,
                head_adds: false,
            }
        })
        .collect()
}

/// A dance at `BPM`, standing: eight beats.
/// Two rounds of dance `name`, each its own take; with `busy` arms, as a
/// musician dances it, the arms held out to an instrument.
fn dance(name: &str, busy: bool) -> Vec<Value> {
    let beat = 60.0 / BPM;
    let frames = (16.0 * beat * FPS as f32).round() as u32;
    (0..frames)
        .map(|f| {
            let seconds = f as f32 / FPS as f32;
            let beats = seconds / beat;
            let state = State {
                entity: 1,
                ticks: seconds * 20.0,
                on_ground: true,
                ..State::default()
            };
            let mut laid = layered(&state);
            laid.push(Laid {
                priority: FORCED_PRIORITY,
                bones: if busy { &WITHOUT_ARMS } else { &Bone::ALL },
                pose: dance_bones(name, DANCER, beats, false).unwrap(),
                weight: 1.0,
                head_adds: false,
            });
            if busy {
                let mut arms = Bones::default();
                for (bone, side) in [(Bone::RightArm, 1.0), (Bone::LeftArm, -1.0)] {
                    let mut arm = BonePose::turned(-1.25, -0.35 * side, 0.0);
                    arm.bend = -0.9;
                    arms.set(bone, arm);
                }
                laid.push(Laid {
                    priority: FORCED_PRIORITY + 30,
                    bones: &[Bone::RightArm, Bone::LeftArm],
                    pose: arms,
                    weight: 1.0,
                    head_adds: false,
                });
            }
            let (bones, _) = pose::mix([BonePose::default(); 8], laid);
            let mut frame = frame(seconds, [0.0; 3], &bones);
            frame["beat"] = json!(round(beats));
            frame
        })
        .collect()
}

/// Another mod's clip, standing: twice round if it loops.
fn clip_scene(clip: &crate::clip::Clip) -> Value {
    let rounds = if clip.repeat == crate::clip::Repeat::Loop {
        2.0
    } else {
        1.0
    };
    let count = (clip.length * rounds * FPS as f32).round() as u32;
    let frames: Vec<Value> = (0..count)
        .map(|f| {
            let seconds = f as f32 / FPS as f32;
            let state = State {
                entity: 1,
                ticks: seconds * 20.0,
                on_ground: true,
                ..State::default()
            };
            let mut laid = layered(&state);
            laid.push(Laid {
                priority: crate::CLIP_PRIORITY,
                bones: &Bone::ALL,
                pose: clip.pose(clip.time(seconds), false),
                weight: 1.0,
                head_adds: true,
            });
            let (bones, _) = pose::mix([BonePose::default(); 8], laid);
            frame(seconds, [0.0; 3], &bones)
        })
        .collect();
    json!({"name": clip.name.replace(':', "-"), "frames": frames})
}

const NAMES: [&str; 8] = [
    "head",
    "body",
    "right_arm",
    "left_arm",
    "right_leg",
    "left_leg",
    "torso",
    "root",
];

/// A frame: for each bone its own turn, offset and bend; for each of the six
/// parts its pivot and turn in the model, the waist's and root's folded in
/// (`part_poses`, as drawn).
fn frame(seconds: f32, at: [f64; 3], bones: &[BonePose; 8]) -> Value {
    let placed = part_poses(bones, false);
    let mut parts = Map::new();
    for (i, bone) in Bone::ALL.into_iter().enumerate() {
        let b = bones[bone as usize];
        let mut part = json!({
            "rotation": b.rotation.map(round),
            "offset": b.offset.map(round),
            "bend": round(b.bend),
        });
        if let Some(p) = placed.get(i) {
            part["pivot"] = json!([p.x, p.y, p.z].map(round));
            part["turn"] = json!([p.x_rot, p.y_rot, p.z_rot].map(round));
        }
        parts.insert(NAMES[i].into(), part);
    }
    json!({
        "t": round(seconds),
        "at": at.map(|v| round(v as f32)),
        "parts": parts,
    })
}

fn round(v: f32) -> f64 {
    (f64::from(v) * 1e4).round() / 1e4
}

#[test]
#[ignore]
fn poses() {
    crate::locomotion::add();
    crate::own_clips();
    let mut scenes = Vec::new();
    for scene in &SCENES {
        scenes.push(json!({"name": scene.name, "frames": play(scene)}));
    }
    for name in DANCES {
        let short = name.trim_start_matches("animations:");
        scenes
            .push(json!({"name": short, "dance": true, "bpm": BPM, "frames": dance(name, false)}));
    }
    let frames = dance("animations:fanfare", true);
    scenes.push(json!({"name": "fanfare-instrument", "dance": true, "bpm": BPM, "frames": frames}));
    if let Ok(path) = std::env::var("ANIMATIONS_CLIPS") {
        let json = std::fs::read_to_string(path).unwrap();
        scenes = crate::clip::read("clip", &json)
            .unwrap()
            .iter()
            .map(clip_scene)
            .collect();
    }
    let out = json!({
        "fps": FPS,
        "about": "Model frame: texels, +x the player's left, +y down, -z the front; turns in \
                  radians about z, then y, then x. `at`: where the player stands, in blocks, \
                  +y up, walking toward +z. Drawn at 15/16, feet at y 24.",
        "scenes": scenes,
    });
    let path = std::env::var("ANIMATIONS_POSES").unwrap_or("poses.json".into());
    std::fs::write(&path, out.to_string()).unwrap();
}
