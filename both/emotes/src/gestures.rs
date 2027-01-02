//! The gestures everyone knows: clips of
//! `assets/emotes/player_animations/gestes.json`, written by
//! `scripts/emotes-gestes.py`.

#[cfg_attr(not(feature = "animations"), allow(dead_code))]
pub const CLIPS: &str = include_str!("../assets/emotes/player_animations/gestes.json");

pub struct Gesture {
    pub clip: &'static str,
    pub title: &'static str,
    /// Seconds it lasts; None for one that goes on until the player moves.
    pub seconds: Option<f32>,
}

const fn once(clip: &'static str, title: &'static str, seconds: f32) -> Gesture {
    Gesture {
        clip,
        title,
        seconds: Some(seconds),
    }
}

const fn kept(clip: &'static str, title: &'static str) -> Gesture {
    Gesture {
        clip,
        title,
        seconds: None,
    }
}

pub const GESTURES: [Gesture; 10] = [
    once("emotes:coucou", "Coucou", 2.6),
    kept("emotes:applaudir", "Applaudir"),
    once("emotes:montrer", "Montrer", 2.0),
    once("emotes:epaules", "Bof", 1.8),
    once("emotes:facepalm", "Facepalm", 2.8),
    once("emotes:reverence", "Révérence", 2.6),
    once("emotes:victoire", "Victoire", 2.4),
    once("emotes:dab", "Dab", 1.8),
    kept("emotes:assis", "S'asseoir"),
    kept("emotes:pensif", "Réfléchir"),
];

/// The dab a player does in passing (`crate::dab`): shorter, its legs left
/// alone. Not in the menu.
pub const QUICK_DAB: &str = "emotes:dab_vif";

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::{self, Value};

    #[test]
    fn each_gesture_has_its_clip() {
        let file: Value = serde_json::from_str(CLIPS).unwrap();
        let clips = file["animations"].as_object().unwrap();
        assert_eq!(clips.len(), GESTURES.len() + 1);
        for g in &GESTURES {
            let clip = &clips[g.clip.strip_prefix("emotes:").unwrap()];
            assert_eq!(clip["loop"].as_bool(), Some(g.seconds.is_none()));
            if let Some(seconds) = g.seconds {
                let length = clip["animation_length"].as_f64().unwrap();
                assert!((length - f64::from(seconds)).abs() < 1e-3, "{}", g.clip);
            }
        }
    }

    #[test]
    fn one_walks_through_a_quick_dab() {
        let file: Value = serde_json::from_str(CLIPS).unwrap();
        let clip = &file["animations"][QUICK_DAB.strip_prefix("emotes:").unwrap()];
        assert_eq!(clip["loop"].as_bool(), Some(false));
        let bones = clip["bones"].as_object().unwrap();
        assert!(bones.contains_key("left_arm") && bones.contains_key("right_arm"));
        for bone in ["body", "left_leg", "right_leg"] {
            assert!(!bones.contains_key(bone), "{bone}");
        }
    }
}
