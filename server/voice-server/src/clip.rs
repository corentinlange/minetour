//! Recorded voice played back for other mods (the smartphone's voice
//! messages): Opus frames, as [`record`](crate::record) keeps them, sent in
//! real time from a [`Source`] and heard by everyone in voice range, on a
//! channel of the owner's apart from their voice and their music.
//!
//! ```ignore
//! let frames = voice_server::record::stop(alex);
//! voice_server::clip::play(alex, frames, voice_server::Source::Player(alex));
//! voice_server::clip::stop(alex);
//! ```
use crate::sound::{self, Pace};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Instant;

pub use crate::sound::Source;

/// Plays `frames` (20 ms of Opus each; an empty one is 20 ms of silence) from
/// `source`, in place of the clip `owner` was playing. Returns at once.
pub fn play(owner: u128, frames: Vec<Vec<u8>>, source: Source) {
    if frames.is_empty() || !sound::attached() {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    if let Some(old) = CLIPS.lock().unwrap().insert(owner, stop.clone()) {
        old.store(true, Ordering::Relaxed);
    }
    let channel = channel_of(owner);
    let thread = std::thread::Builder::new()
        .name("voice_server-clip".into())
        .spawn({
            let stop = stop.clone();
            move || {
                play_frames(&frames, &stop, |frame| sound::send(&source, channel, frame));
                sound::end(&source, channel);
                finished(owner, &stop);
            }
        });
    if let Err(e) = thread {
        log::warn!("voice server: clip thread: {e}");
        finished(owner, &stop);
    }
}

/// Stops `owner`'s clip.
pub fn stop(owner: u128) {
    if let Some(stop) = CLIPS.lock().unwrap().remove(&owner) {
        stop.store(true, Ordering::Relaxed);
    }
}

/// Whether `owner`'s clip is playing.
pub fn playing(owner: u128) -> bool {
    CLIPS.lock().unwrap().contains_key(&owner)
}

/// Stops every clip, when the server stops.
pub fn stop_all() {
    for (_, stop) in CLIPS.lock().unwrap().drain() {
        stop.store(true, Ordering::Relaxed);
    }
}

/// The channel an owner's clips play on: neither their voice nor their music.
pub fn channel_of(owner: u128) -> u128 {
    owner ^ 0x636c_6970_0000_0000_636c_6970_0000_0000
}

/// Each owner's playing clip, by the flag that stops it.
static CLIPS: LazyLock<Mutex<HashMap<u128, Arc<AtomicBool>>>> = LazyLock::new(Mutex::default);

/// A clip ended by itself: forget it, unless another replaced it.
fn finished(owner: u128, stop: &Arc<AtomicBool>) {
    let mut clips = CLIPS.lock().unwrap();
    if clips.get(&owner).is_some_and(|s| Arc::ptr_eq(s, stop)) {
        clips.remove(&owner);
    }
}

/// Sends `frames` to `send` one every 20 ms, until the last or `stop`. An
/// empty frame is a silence: nothing is sent for it.
fn play_frames(frames: &[Vec<u8>], stop: &AtomicBool, mut send: impl FnMut(&[u8])) {
    let mut pace = Pace::new(Instant::now());
    for frame in frames {
        std::thread::sleep(pace.wait(Instant::now()));
        if stop.load(Ordering::Relaxed) {
            return;
        }
        if !frame.is_empty() {
            send(frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn frames_go_out_in_order_in_real_time() {
        let frames = vec![vec![1], vec![2], Vec::new(), vec![4], vec![5]];
        let started = Instant::now();
        let mut sent = Vec::new();
        play_frames(&frames, &AtomicBool::new(false), |f| {
            sent.push((f[0], started.elapsed()));
        });
        let order: Vec<u8> = sent.iter().map(|(f, _)| *f).collect();
        assert_eq!(order, [1, 2, 4, 5], "the silence is skipped");
        assert!(sent[0].1 < Duration::from_millis(15));
        // The fifth frame is due 80 ms after the first.
        assert!(sent[3].1 >= Duration::from_millis(80));
    }

    #[test]
    fn a_stopped_clip_sends_no_more() {
        let stop = AtomicBool::new(false);
        let mut sent = 0;
        play_frames(&vec![vec![9]; 100], &stop, |_| {
            sent += 1;
            stop.store(true, Ordering::Relaxed);
        });
        assert_eq!(sent, 1);
    }

    #[test]
    fn the_clip_channel_is_neither_the_voice_nor_the_music() {
        assert_eq!(channel_of(7), channel_of(7));
        assert_ne!(channel_of(7), 7);
        assert_ne!(channel_of(7), crate::music::channel_of(7));
        assert_ne!(channel_of(7), channel_of(8));
    }
}
