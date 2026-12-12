//! Voice recording for other mods (the smartphone's voice messages): the
//! Opus frames a player's Voice Chat client sends, kept as the voice port
//! receives them, 20 ms each, up to 60 seconds.
//!
//! ```ignore
//! voice_server::record::start(alex);
//! // … Alex talks …
//! let frames = voice_server::record::stop(alex);
//! voice_server::clip::play(alex, frames, voice_server::Source::Player(alex));
//! ```
//!
//! Only what the client sends is kept: with voice activation or push to
//! talk, the silences between sentences are not in the recording.
use std::collections::HashMap;
use std::sync::Mutex;

/// 60 seconds of 20 ms frames.
pub const MAX_FRAMES: usize = 3000;

static RECORDS: Records = Records::new();

/// Starts keeping `player`'s voice, dropping what an earlier `start` kept.
pub fn start(player: u128) {
    RECORDS.start(player);
}

/// Stops recording `player` and gives the frames kept, oldest first; empty
/// if they said nothing or weren't recorded.
pub fn stop(player: u128) -> Vec<Vec<u8>> {
    RECORDS.stop(player)
}

/// Whether `player` is being recorded.
pub fn recording(player: u128) -> bool {
    RECORDS.recording(player)
}

/// A frame `player`'s client sent, from the voice port.
pub(crate) fn keep(player: u128, frame: &[u8]) {
    RECORDS.keep(player, frame);
}

/// The recordings under way, each player's frames so far.
struct Records(Mutex<Option<HashMap<u128, Vec<Vec<u8>>>>>);

impl Records {
    const fn new() -> Self {
        Self(Mutex::new(None))
    }

    fn start(&self, player: u128) {
        let mut records = self.0.lock().unwrap();
        records.get_or_insert_default().insert(player, Vec::new());
    }

    fn stop(&self, player: u128) -> Vec<Vec<u8>> {
        let mut records = self.0.lock().unwrap();
        records
            .as_mut()
            .and_then(|r| r.remove(&player))
            .unwrap_or_default()
    }

    fn recording(&self, player: u128) -> bool {
        let records = self.0.lock().unwrap();
        records.as_ref().is_some_and(|r| r.contains_key(&player))
    }

    fn keep(&self, player: u128, frame: &[u8]) {
        // An empty frame only marks the end of a sentence.
        if frame.is_empty() {
            return;
        }
        let mut records = self.0.lock().unwrap();
        if let Some(frames) = records.as_mut().and_then(|r| r.get_mut(&player))
            && frames.len() < MAX_FRAMES
        {
            frames.push(frame.to_vec());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_players_frames_between_start_and_stop() {
        let records = Records::new();
        records.keep(1, &[9]);
        assert!(!records.recording(1));
        records.start(1);
        assert!(records.recording(1));
        records.keep(1, &[1, 2]);
        records.keep(2, &[7]);
        records.keep(1, &[]);
        records.keep(1, &[3]);
        assert_eq!(records.stop(1), vec![vec![1, 2], vec![3]]);
        assert!(!records.recording(1));
        assert!(records.stop(1).is_empty());
        assert!(records.stop(2).is_empty(), "never recorded");
    }

    #[test]
    fn a_new_start_drops_the_old_frames_and_a_minute_is_the_most() {
        let records = Records::new();
        records.start(1);
        records.keep(1, &[1]);
        records.start(1);
        for _ in 0..MAX_FRAMES + 50 {
            records.keep(1, &[5]);
        }
        let frames = records.stop(1);
        assert_eq!(frames.len(), MAX_FRAMES);
        assert!(frames.iter().all(|f| f == &[5]));
    }
}
