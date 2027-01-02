//! What the other mods do for this one: the animations mod moves the
//! players and knows the dances, the instruments mod gives the beat.
//! Without them, no dances and no beat.
#![cfg_attr(
    not(all(feature = "animations", feature = "instruments")),
    allow(unused_variables, unused_mut)
)]
use mod_api::{ClientHost, Host, PlayerRef, ServerHost};

/// Bands further than this don't give their beat.
#[cfg(feature = "instruments")]
const HEARD: f64 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dance {
    /// The name it is saved under.
    pub id: &'static str,
    pub title: &'static str,
}

/// The dances, in an order that never changes: a dance's number is its
/// place here.
pub fn dances(host: &dyn Host) -> Vec<Dance> {
    let mut all = Vec::new();
    mod_api::if_installed!(host, animations, {
        all = animations::DANCES
            .iter()
            .map(|name| Dance {
                id: name.trim_start_matches("animations:"),
                title: animations::dance_title(name).unwrap_or(name),
            })
            .collect();
    });
    all
}

/// Both sides: the gestures.
pub fn add_clips(host: &dyn Host) {
    mod_api::if_installed!(host, animations, {
        if let Err(e) = animations::add_clips("emotes", crate::gestures::CLIPS) {
            log::error!("emotes: {e}");
        }
    });
}

/// Whether it plays. `mirror` swaps left and right.
pub fn play(host: &mut dyn ServerHost, player: PlayerRef, clip: &str, mirror: bool) -> bool {
    let mut plays = false;
    mod_api::if_installed!(host, animations, {
        match animations::play(host, player, clip, mirror) {
            Ok(()) => plays = true,
            Err(e) => log::warn!("emotes: {e}"),
        }
    });
    plays
}

pub fn stop(host: &mut dyn ServerHost, player: PlayerRef) {
    mod_api::if_installed!(host, animations, {
        animations::stop(host, player);
    });
}

/// The beat of the music around `at`: its length in ticks, and the tick
/// its tune started on.
pub fn music(host: &dyn ServerHost, dimension: &str, at: [f64; 3]) -> Option<(i64, i64)> {
    let mut beat = None;
    mod_api::if_installed!(host, instruments, {
        beat = instruments::playing(host)
            .into_iter()
            .filter(|p| p.dimension == dimension)
            .map(|p| (crate::server::distance(p.at, at), p.beat))
            .filter(|(d, _)| *d <= HEARD)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, beat)| beat);
    });
    beat
}

/// Client: the people drawn dancing, and which dance.
pub fn people_dancing(host: &dyn ClientHost) -> Vec<(u32, usize)> {
    let mut people = Vec::new();
    mod_api::if_installed!(host, animations, {
        people = animations::people_dancing();
    });
    people
}

/// Client: the players in a choreography dance it.
pub fn show_choreographies(host: &dyn ClientHost) {
    mod_api::if_installed!(host, animations, {
        animations::set_choreography_source(|_, entity| {
            let (dance, beats, leader) = crate::client::choreography(entity)?;
            Some(animations::Choreography {
                dance,
                beats,
                leader,
            })
        });
    });
}
