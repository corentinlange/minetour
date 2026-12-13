//! Animations as Blockbench exports them for Player Animation Library (Bedrock
//! animation JSON, `assets/<ns>/player_animations/*.json`), read into poses of
//! the player's bones.
//!
//! Blockbench's axes are the Bedrock model's: +x the player's right, +y up.
//! The game's model has +x its left and +y down, a half turn about z, so x
//! and y change sign for rotations and offsets alike.
use crate::pose::{Bone, BonePose, Bones};
use mod_api::serde_json::{Map, Value};

/// A bone by its name in Player Animation Library's files: `body` moves the
/// whole player, `torso` is the body part, and `waist` (ours) turns the upper
/// body about the hips.
fn bone_named(name: &str) -> Option<Bone> {
    Some(match name {
        "head" => Bone::Head,
        "torso" => Bone::Body,
        "right_arm" | "rightArm" => Bone::RightArm,
        "left_arm" | "leftArm" => Bone::LeftArm,
        "right_leg" | "rightLeg" => Bone::RightLeg,
        "left_leg" | "leftLeg" => Bone::LeftLeg,
        "waist" => Bone::Torso,
        "body" => Bone::Root,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Repeat {
    Once,
    Loop,
    Hold,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ease {
    Linear,
    Smooth,
    Step,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    time: f32,
    pre: [f32; 3],
    post: [f32; 3],
    ease: Ease,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Track {
    rotation: Vec<Key>,
    position: Vec<Key>,
    bend: Vec<Key>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub name: String,
    /// In seconds.
    pub length: f32,
    pub repeat: Repeat,
    tracks: Vec<(Bone, Track)>,
}

/// Every animation of a file, named `<namespace>:<name>`.
pub fn read(namespace: &str, json: &str) -> Result<Vec<Clip>, String> {
    let file: Value = mod_api::serde_json::from_str(json).map_err(|e| e.to_string())?;
    let animations = file
        .get("animations")
        .and_then(Value::as_object)
        .ok_or("no \"animations\"")?;
    animations
        .iter()
        .map(|(name, a)| {
            clip(&format!("{namespace}:{name}"), a).map_err(|e| format!("{name}: {e}"))
        })
        .collect()
}

fn clip(name: &str, a: &Value) -> Result<Clip, String> {
    let repeat = match a.get("loop") {
        Some(Value::Bool(true)) => Repeat::Loop,
        Some(Value::String(s)) if s == "hold_on_last_frame" => Repeat::Hold,
        _ => Repeat::Once,
    };
    let mut tracks = Vec::new();
    let mut last = 0.0f32;
    if let Some(bones) = a.get("bones").and_then(Value::as_object) {
        for (bone, channels) in bones {
            let Some(bone) = bone_named(bone) else {
                continue;
            };
            let read = |key| channels.get(key).map(channel).transpose();
            let track = Track {
                rotation: read("rotation")?.unwrap_or_default(),
                position: read("position")?.unwrap_or_default(),
                bend: read("bend")?.unwrap_or_default(),
            };
            for keys in [&track.rotation, &track.position, &track.bend] {
                last = keys.iter().fold(last, |t, k| t.max(k.time));
            }
            tracks.push((bone, track));
        }
    }
    let length = a
        .get("animation_length")
        .and_then(Value::as_f64)
        .map_or(last, |l| l as f32);
    Ok(Clip {
        name: name.to_owned(),
        length,
        repeat,
        tracks,
    })
}

/// A channel: one value, or values by time (`"0.5": [..]`, or
/// `{"pre": .., "post": .., "lerp_mode": ..}`).
fn channel(v: &Value) -> Result<Vec<Key>, String> {
    let Value::Object(times) = v else {
        let v = vector(v)?;
        return Ok(vec![Key {
            time: 0.0,
            pre: v,
            post: v,
            ease: Ease::Linear,
        }]);
    };
    // `{"vector": ..}`, and a bend written as `{"rotation": .., "pivot": ..}`.
    if let Some(v) = times.get("vector").or_else(|| times.get("rotation")) {
        return channel(v);
    }
    let mut keys = times
        .iter()
        .map(|(t, v)| key(t, v))
        .collect::<Result<Vec<_>, _>>()?;
    keys.sort_by(|a, b| a.time.total_cmp(&b.time));
    Ok(keys)
}

fn key(time: &str, v: &Value) -> Result<Key, String> {
    let time = time.parse().map_err(|_| format!("bad time {time:?}"))?;
    let Value::Object(k) = v else {
        let v = vector(v)?;
        return Ok(Key {
            time,
            pre: v,
            post: v,
            ease: Ease::Linear,
        });
    };
    let post = value(k, "post")
        .or_else(|| value(k, "pre"))
        .or_else(|| value(k, "vector"))
        .ok_or("no value")??;
    let pre = value(k, "pre").transpose()?.unwrap_or(post);
    let ease = match k.get("lerp_mode").and_then(Value::as_str) {
        Some("catmullrom") => Ease::Smooth,
        Some("step") => Ease::Step,
        _ => Ease::Linear,
    };
    Ok(Key {
        time,
        pre,
        post,
        ease,
    })
}

fn value(k: &Map<String, Value>, name: &str) -> Option<Result<[f32; 3], String>> {
    k.get(name).map(vector)
}

fn vector(v: &Value) -> Result<[f32; 3], String> {
    let number = |v: &Value| match v {
        Value::Number(n) => n.as_f64().map(|n| n as f32).ok_or("bad number".to_owned()),
        Value::String(s) => s
            .trim()
            .parse()
            .map_err(|_| format!("Molang isn't read yet: {s:?}")),
        _ => Err("not a number".to_owned()),
    };
    match v {
        Value::Array(a) if a.len() == 3 => Ok([number(&a[0])?, number(&a[1])?, number(&a[2])?]),
        Value::Array(a) if a.len() == 1 => Ok([number(&a[0])?, 0.0, 0.0]),
        // A bend of one number turns about x.
        Value::Number(_) | Value::String(_) => Ok([number(v)?, 0.0, 0.0]),
        Value::Object(k) => k.get("value").ok_or("no value".to_owned()).and_then(vector),
        _ => Err("not a vector".to_owned()),
    }
}

/// The value of a channel at `t`. In a loop whose keys run from 0 to its
/// `length`, the curve goes on through the seam as through any key, without
/// changing speed.
fn sample(keys: &[Key], t: f32, length: Option<f32>) -> Option<[f32; 3]> {
    let first = keys.first()?;
    let last = keys.last()?;
    if t <= first.time {
        return Some(first.pre);
    }
    if t >= last.time {
        return Some(last.post);
    }
    let i = keys.iter().rposition(|k| k.time <= t)?;
    let (a, b) = (keys[i], keys[i + 1]);
    let f = (t - a.time) / (b.time - a.time);
    // (A turn all the way round ends where it started, its values apart:
    // no going through the seam for it.)
    let looped =
        keys.len() > 2 && first.time == 0.0 && length == Some(last.time) && first.post == last.pre;
    // The keys before and after, across the seam in a loop (where the last
    // key is the first again).
    let seam = keys.len() - 1;
    let before = match i {
        0 if looped => Some(keys[seam - 1]),
        0 => None,
        _ => Some(keys[i - 1]),
    };
    let after = match keys.get(i + 2) {
        Some(k) => Some(*k),
        None if looped => Some(keys[1]),
        None => None,
    };
    Some(match (a.ease, b.ease) {
        (Ease::Step, _) => a.post,
        (Ease::Smooth, _) | (_, Ease::Smooth) => {
            let p0 = before.map_or(a.post, |k| k.post);
            let p3 = after.map_or(b.pre, |k| k.pre);
            std::array::from_fn(|c| catmull_rom(p0[c], a.post[c], b.pre[c], p3[c], f))
        }
        _ => std::array::from_fn(|c| a.post[c] + (b.pre[c] - a.post[c]) * f),
    })
}

fn catmull_rom(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let (t2, t3) = (t * t, t * t * t);
    0.5 * (2.0 * p1
        + (p2 - p0) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3)
}

impl Clip {
    /// Where in the clip `seconds` after it started falls.
    pub fn time(&self, seconds: f32) -> f32 {
        match self.repeat {
            Repeat::Loop if self.length > 0.0 => seconds.rem_euclid(self.length),
            _ => seconds.clamp(0.0, self.length),
        }
    }

    /// The pose of each bone it moves at `t` seconds into the clip.
    pub fn pose(&self, t: f32, mirror: bool) -> Bones {
        let mut out = Bones::default();
        let length = (self.repeat == Repeat::Loop).then_some(self.length);
        for (bone, track) in &self.tracks {
            let r = sample(&track.rotation, t, length).unwrap_or_default();
            let p = sample(&track.position, t, length).unwrap_or_default();
            let b = sample(&track.bend, t, length).unwrap_or_default();
            let mut pose = BonePose {
                rotation: [-r[0], -r[1], r[2]].map(f32::to_radians),
                offset: [-p[0], -p[1], p[2]],
                bend: -b[0].to_radians(),
            };
            let mut bone = *bone;
            if mirror {
                pose.rotation[1] = -pose.rotation[1];
                pose.rotation[2] = -pose.rotation[2];
                pose.offset[0] = -pose.offset[0];
                bone = bone.mirrored();
            }
            out.set(bone, pose);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAVE: &str = r#"{
        "format_version": "1.8.0",
        "animations": {
            "wave": {
                "loop": true,
                "animation_length": 1.0,
                "bones": {
                    "right_arm": {
                        "rotation": {
                            "0.0": [0, 0, 0],
                            "0.5": {"post": [0, 0, 150], "lerp_mode": "catmullrom"},
                            "1.0": [0, 0, 0]
                        }
                    },
                    "rightLeg": { "bend": 30 },
                    "body": { "position": {"vector": [1, 2, 3]} },
                    "head": { "rotation": {"0.0": {"vector": [0, 0, 0]}} },
                    "cape": { "rotation": [10, 0, 0] }
                }
            }
        }
    }"#;

    #[test]
    fn reads_bones_keys_and_loops() {
        let clips = read("test", WAVE).unwrap();
        let wave = &clips[0];
        assert_eq!(wave.name, "test:wave");
        assert_eq!(wave.repeat, Repeat::Loop);
        let moved = |p: &Bones| Bone::ALL.iter().filter(|b| p.get(**b).is_some()).count();
        assert_eq!(moved(&wave.pose(0.0, false)), 4);
        assert!((wave.time(2.25) - 0.25).abs() < 1e-6);
        let pose = wave.pose(0.5, false);
        let arm = pose.get(Bone::RightArm).unwrap();
        assert!((arm.rotation[2] - 150f32.to_radians()).abs() < 1e-5);
        let leg = pose.get(Bone::RightLeg).unwrap();
        assert!((leg.bend + 30f32.to_radians()).abs() < 1e-5);
        // `body` is the whole player.
        assert_eq!(pose.get(Bone::Root).unwrap().offset, [-1.0, -2.0, 3.0]);
    }

    #[test]
    fn mirror_swaps_sides_and_turns() {
        let wave = &read("test", WAVE).unwrap()[0];
        let pose = wave.pose(0.5, true);
        let arm = pose.get(Bone::LeftArm).unwrap();
        assert!((arm.rotation[2] + 150f32.to_radians()).abs() < 1e-5);
        assert!(pose.get(Bone::LeftLeg).is_some());
    }

    #[test]
    fn eases_between_keys() {
        let k = |time, v, ease| Key {
            time,
            pre: [v; 3],
            post: [v; 3],
            ease,
        };
        let linear = [k(0.0, 0.0, Ease::Linear), k(1.0, 10.0, Ease::Linear)];
        assert_eq!(sample(&linear, 0.25, None), Some([2.5; 3]));
        assert_eq!(sample(&linear, 5.0, None), Some([10.0; 3]));
        let step = [k(0.0, 0.0, Ease::Step), k(1.0, 10.0, Ease::Linear)];
        assert_eq!(sample(&step, 0.9, None), Some([0.0; 3]));
        let smooth = [k(0.0, 0.0, Ease::Smooth), k(1.0, 10.0, Ease::Smooth)];
        let mid = sample(&smooth, 0.5, None).unwrap()[0];
        assert!((mid - 5.0).abs() < 1e-4);
    }

    #[test]
    fn a_loop_goes_through_its_seam_at_speed() {
        // A wave: 0, up, 0, down, 0 again at the end of a 4-second loop.
        let k = |time, v| Key {
            time,
            pre: [v; 3],
            post: [v; 3],
            ease: Ease::Smooth,
        };
        let wave = [
            k(0.0, 0.0),
            k(1.0, 10.0),
            k(2.0, 0.0),
            k(3.0, -10.0),
            k(4.0, 0.0),
        ];
        let speed = |t: f32| {
            let at = |t| sample(&wave, t, Some(4.0)).unwrap()[0];
            (at(t + 0.001) - at(t - 0.001)) / 0.002
        };
        // Rising through 0 at the seam as at 2 seconds it falls through it.
        assert!((speed(3.999) - speed(0.001)).abs() < 0.1);
        assert!((speed(0.001) + speed(2.0)).abs() < 0.1);
    }

    #[test]
    fn molang_is_refused_by_name() {
        let json = r#"{"animations": {"a": {"bones": {"head": {"rotation": ["math.sin(q.anim_time)", 0, 0]}}}}}"#;
        let err = read("test", json).unwrap_err();
        assert!(err.contains("Molang"), "{err}");
    }
}
