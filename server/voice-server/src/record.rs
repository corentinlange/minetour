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
//!
//! A [`Scene`] is what a camera in the player's hand would hear (the
//! smartphone's video messages): their voice and the sounds played around
//! them (televisions, phones), as loud as they hear them, silences kept.
//! The other players' voices are not in it.
use crate::music::{self, FRAME};
use crate::sound::FRAME_TIME;
use opus_rs::OpusDecoder;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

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
    hear(player, player, 1.0, frame);
}

static SCENES: Mutex<Option<HashMap<u128, Scene>>> = Mutex::new(None);

/// Starts keeping what `player` says and hears, dropping what an earlier
/// `start_scene` kept.
pub fn start_scene(player: u128) {
    let mut scenes = SCENES.lock().unwrap();
    scenes.get_or_insert_default().insert(player, Scene::new());
}

/// Stops the recording [`start_scene`] started. [`Scene::mix`] makes one
/// sound of it.
pub fn stop_scene(player: u128) -> Option<Scene> {
    SCENES.lock().unwrap().as_mut()?.remove(&player)
}

/// The players whose scene is being recorded.
pub(crate) fn scenes() -> Vec<u128> {
    let scenes = SCENES.lock().unwrap();
    scenes.iter().flatten().map(|(player, _)| *player).collect()
}

/// A frame of `channel` that reaches `player` now, `gain` loud.
pub(crate) fn hear(player: u128, channel: u128, gain: f32, frame: &[u8]) {
    if let Some(scene) = SCENES
        .lock()
        .unwrap()
        .as_mut()
        .and_then(|s| s.get_mut(&player))
    {
        scene.hear(scene.since.elapsed(), channel, gain, frame);
    }
}

/// The most sounds at once in a scene.
const MAX_CHANNELS: usize = 16;
/// How far from its turn, in frames, one of a channel may come and still
/// follow the one before: the network and the threads aren't even.
const JITTER: usize = 8;

/// The Opus frames a player said and heard, each channel apart.
pub struct Scene {
    since: Instant,
    channels: HashMap<u128, Vec<Heard>>,
}

struct Heard {
    /// Which 20 ms of the scene it plays in.
    slot: usize,
    gain: f32,
    data: Vec<u8>,
}

impl Scene {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            channels: HashMap::new(),
        }
    }

    fn hear(&mut self, at: Duration, channel: u128, gain: f32, data: &[u8]) {
        let full = self.channels.len() >= MAX_CHANNELS && !self.channels.contains_key(&channel);
        if data.is_empty() || full {
            return;
        }
        let now = (at.as_millis() / FRAME_TIME.as_millis()) as usize;
        let frames = self.channels.entry(channel).or_default();
        let slot = match frames.last().map(|f| f.slot + 1) {
            Some(next) if next.abs_diff(now) <= JITTER => next,
            // Long behind its turn: dropped until the clock is there.
            Some(next) if next > now => return,
            _ => now,
        };
        if slot < MAX_FRAMES {
            frames.push(Heard {
                slot,
                gain,
                data: data.to_vec(),
            });
        }
    }

    /// The whole scene as 20 ms Opus frames for [`clip::play`](crate::clip::play),
    /// from its start; an empty one where nothing was heard. It decodes and
    /// encodes everything: not for the server's tick.
    pub fn mix(self) -> Vec<Vec<u8>> {
        let last = self.channels.values().flatten().map(|f| f.slot).max();
        let Some(last) = last else {
            return Vec::new();
        };
        let mut sum: Vec<Option<Box<[f32; FRAME]>>> = vec![None; last + 1];
        for frames in self.channels.into_values() {
            let mut decoder = None;
            let mut next = 0;
            for frame in frames {
                // After a silence, the sound starts anew.
                if frame.slot != next {
                    decoder = None;
                }
                next = frame.slot + 1;
                if decoder.is_none() {
                    decoder = OpusDecoder::new(48_000, 1).ok();
                }
                let mut pcm = [0.0; FRAME];
                let Some(Ok(_)) = decoder
                    .as_mut()
                    .map(|d| d.decode(&frame.data, FRAME, &mut pcm))
                else {
                    continue;
                };
                let sum = sum[frame.slot].get_or_insert_with(|| Box::new([0.0; FRAME]));
                for (sum, sample) in sum.iter_mut().zip(pcm) {
                    *sum += sample * frame.gain;
                }
            }
        }
        let Some(mut encoder) = music::encoder() else {
            return Vec::new();
        };
        sum.into_iter()
            .map(|sum| {
                let Some(sum) = sum else {
                    return Vec::new();
                };
                let pcm = sum.map(|s| (s * 32_768.0).clamp(-32_768.0, 32_767.0) as i16);
                music::encode_with(&mut encoder, &pcm).unwrap_or_default()
            })
            .collect()
    }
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

    /// 20 ms of a tone, as a channel sends it.
    fn tone(frame: usize, hz: f32) -> Vec<u8> {
        thread_local!(static E: std::cell::RefCell<Option<opus_rs::OpusEncoder>> =
            std::cell::RefCell::new(music::encoder()));
        let pcm = std::array::from_fn(|i| {
            let t = (frame * FRAME + i) as f32 / 48_000.0;
            ((t * hz * std::f32::consts::TAU).sin() * 8_000.0) as i16
        });
        E.with_borrow_mut(|e| music::encode_with(e.as_mut().unwrap(), &pcm).unwrap())
    }

    /// The loudest sample of each frame, decoded.
    fn peaks(frames: &[Vec<u8>]) -> Vec<f32> {
        let mut decoder = OpusDecoder::new(48_000, 1).unwrap();
        let peak = |f: &Vec<u8>| {
            let mut pcm = [0.0f32; FRAME];
            if !f.is_empty() {
                decoder.decode(f, FRAME, &mut pcm).unwrap();
            }
            pcm.iter().fold(0.0f32, |a, s| a.max(s.abs()))
        };
        frames.iter().map(peak).collect()
    }

    #[test]
    fn a_scene_keeps_each_sound_at_its_time_and_loudness() {
        let ms = Duration::from_millis;
        let mut scene = Scene::new();
        // A television from the start, half as loud, its frames a little
        // early or late; a voice that comes 2 s later, over it.
        for i in 0..150usize {
            let late = [0, 30, 10][i % 3];
            scene.hear(ms(i as u64 * 20 + late), 1, 0.5, &tone(i, 440.0));
        }
        for i in 0..25usize {
            scene.hear(ms(4000 + i as u64 * 20), 2, 1.0, &tone(i, 300.0));
        }
        scene.hear(ms(5000), 2, 1.0, &[]);
        let frames = scene.mix();
        assert_eq!(frames.len(), 225);
        let peaks = peaks(&frames);
        let near = |at: usize, want: f32| (peaks[at] - want).abs() < 0.05;
        assert!(near(100, 0.122), "the television: {}", peaks[100]);
        assert!(frames[160..199].iter().all(Vec::is_empty), "then silence");
        assert!(near(215, 0.244), "the voice: {}", peaks[215]);
    }

    #[test]
    fn only_a_recorded_player_hears() {
        let player = 0x5ce_0001;
        hear(player, 9, 1.0, &tone(0, 440.0));
        assert!(stop_scene(player).is_none());
        start_scene(player);
        assert!(scenes().contains(&player));
        hear(player, 9, 1.0, &tone(0, 440.0));
        keep(player, &tone(0, 440.0));
        assert_eq!(stop_scene(player).unwrap().channels.len(), 2);
        assert!(!scenes().contains(&player));
        assert!(Scene::new().mix().is_empty());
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
