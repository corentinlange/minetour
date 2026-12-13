//! Players dance by a band that has the teuf, as its audience does. The
//! animations mod makes a player dance while they stand still, on the
//! ground, not sneaking, riding or using an item; this says which dance and
//! how many beats into the tune it is (`set_dance_source`): calm while the
//! teuf is warm, each their own dance once it is hot, a lively one past
//! that. Every client hears the same bands and sees the same players, so
//! they all see the same dances. With the animations mod only.
use animations::{DANCES, Dancing};
use mod_api::ClientHost;

/// Up to this teuf, the calm dance.
const CALM: u32 = 30;
/// From this teuf on, a lively one.
const LIVELY: u32 = 100;
const CALM_DANCE: &str = "animations:balancement";
const LIVELY_DANCES: [&str; 3] = ["animations:sauts", "animations:disco", "animations:chasses"];

pub fn animate() {
    animations::set_dance_source(dance);
}

fn dance(host: &dyn ClientHost, entity: u32) -> Option<Dancing> {
    let (teuf, beats) = crate::client().dancing(host, entity)?;
    let name = match teuf {
        0..CALM => CALM_DANCE,
        CALM..LIVELY => animations::own_dance(entity).0,
        _ => LIVELY_DANCES[entity as usize % LIVELY_DANCES.len()],
    };
    let dance = DANCES.iter().position(|d| *d == name)?;
    Some(Dancing {
        dance,
        beats: beats as f32,
    })
}
