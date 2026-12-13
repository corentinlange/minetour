//! Voices to the speakers: each channel's decoded frames wait in a short
//! buffer, then play mixed at 48 kHz, panned and faded by distance as
//! Simple Voice Chat's OpenAL sources are (linear distance model, reference
//! distance 0).
//!
//! Videos and music (sounds played from a place, or with a plugin category)
//! are mixed on a bus of their own: their volume, and turning voices off,
//! leave each other alone. They fade and pan as a loudspeaker does, not as a
//! mouth.
use crate::opus::FRAME;
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

/// Frames a voice holds back before it plays: 60 ms against jitter.
const PREBUFFER: usize = 3;
/// More than this waiting means the voice fell behind: drop the oldest.
const MAX_QUEUED: usize = 16;
const IDLE: Duration = Duration::from_secs(30);

/// One 20 ms mono frame with its left and right gains.
pub struct Frame {
    pub pcm: Vec<f32>,
    pub gain: [f32; 2],
    /// A video's or music's, not a voice's.
    pub media: bool,
}

struct Voice {
    /// A video's or music's: mixed at their volume, not the voices'.
    media: bool,
    frames: VecDeque<Frame>,
    playing: bool,
    /// The sender stopped: play out what is left without waiting.
    ended: bool,
    used: Instant,
}

impl Voice {
    fn new(now: Instant) -> Self {
        Self {
            media: false,
            frames: VecDeque::new(),
            playing: false,
            ended: false,
            used: now,
        }
    }
}

pub struct Mixer {
    voices: HashMap<u128, Voice>,
    /// The voices' volume and the videos' and music's, 1.0 as sent.
    voice_volume: f32,
    media_volume: f32,
    /// Mixed 48 kHz stereo not yet played.
    out: VecDeque<[f32; 2]>,
    /// The resampler: the last two source samples and the position between.
    prev: [f32; 2],
    next: [f32; 2],
    phase: f64,
}

impl Default for Mixer {
    fn default() -> Self {
        Self {
            voices: HashMap::new(),
            voice_volume: 1.0,
            media_volume: 1.0,
            out: VecDeque::new(),
            prev: [0.0; 2],
            next: [0.0; 2],
            phase: 0.0,
        }
    }
}

impl Mixer {
    pub fn set_volumes(&mut self, voices: f32, media: f32) {
        self.voice_volume = voices;
        self.media_volume = media;
    }

    pub fn push(&mut self, channel: u128, frame: Frame) {
        let now = Instant::now();
        let v = self
            .voices
            .entry(channel)
            .or_insert_with(|| Voice::new(now));
        v.media = frame.media;
        v.ended = false;
        v.used = now;
        v.frames.push_back(frame);
        while v.frames.len() > MAX_QUEUED {
            v.frames.pop_front();
        }
    }

    pub fn end(&mut self, channel: u128) {
        if let Some(v) = self.voices.get_mut(&channel) {
            v.ended = true;
            v.used = Instant::now();
        }
    }

    pub fn clear(&mut self) {
        self.voices.clear();
        self.out.clear();
    }

    /// Drops the voices waiting to play; videos and music go on.
    pub fn clear_voices(&mut self) {
        self.voices.retain(|_, v| v.media);
    }

    /// Mixes the next 20 ms of every voice that is ready.
    fn render(&mut self) {
        let now = Instant::now();
        let mut block = vec![[0f32; 2]; FRAME];
        let (voice_volume, media_volume) = (self.voice_volume, self.media_volume);
        self.voices.retain(|_, v| {
            if !v.playing && (v.frames.len() >= PREBUFFER || (v.ended && !v.frames.is_empty())) {
                v.playing = true;
            }
            if v.playing {
                match v.frames.pop_front() {
                    Some(f) => {
                        let volume = if v.media { media_volume } else { voice_volume };
                        let gain = f.gain.map(|g| g * volume);
                        for (o, s) in block.iter_mut().zip(&f.pcm) {
                            o[0] += s * gain[0];
                            o[1] += s * gain[1];
                        }
                    }
                    // Ran dry: wait for the buffer to fill again.
                    None => v.playing = false,
                }
            }
            !(v.ended && v.frames.is_empty())
                && (!v.frames.is_empty() || v.playing || now - v.used < IDLE)
        });
        // Only a guard on the sum: below 0.9 (a video alone is sent at half
        // scale) nothing is touched, voice or music.
        self.out
            .extend(block.into_iter().map(|[l, r]| [soft_clip(l), soft_clip(r)]));
    }

    fn source(&mut self) -> [f32; 2] {
        if self.out.is_empty() {
            self.render();
        }
        self.out.pop_front().unwrap_or_default()
    }

    /// The next stereo sample at the device's `rate`.
    pub fn sample(&mut self, rate: u32) -> [f32; 2] {
        if rate == crate::opus::SAMPLE_RATE {
            return self.source();
        }
        self.phase += f64::from(crate::opus::SAMPLE_RATE) / f64::from(rate);
        while self.phase >= 1.0 {
            self.phase -= 1.0;
            self.prev = self.next;
            self.next = self.source();
        }
        let t = self.phase as f32;
        [
            self.prev[0] + (self.next[0] - self.prev[0]) * t,
            self.prev[1] + (self.next[1] - self.prev[1]) * t,
        ]
    }

    #[cfg(test)]
    pub fn voices(&self) -> usize {
        self.voices.len()
    }
}

fn soft_clip(x: f32) -> f32 {
    if x.abs() <= 0.9 {
        x
    } else {
        x.signum() * (0.9 + (x.abs() - 0.9).tanh() * 0.1)
    }
}

/// Converts any rate to 48 kHz, for the microphone.
pub struct Resampler {
    rate: u32,
    phase: f64,
    prev: f32,
}

impl Resampler {
    pub fn new(rate: u32) -> Self {
        Self {
            rate,
            phase: 0.0,
            prev: 0.0,
        }
    }

    pub fn push(&mut self, sample: f32, out: &mut impl Extend<f32>) {
        if self.rate == crate::opus::SAMPLE_RATE {
            out.extend([sample]);
            return;
        }
        let step = f64::from(self.rate) / f64::from(crate::opus::SAMPLE_RATE);
        while self.phase < 1.0 {
            let t = self.phase as f32;
            out.extend([self.prev + (sample - self.prev) * t]);
            self.phase += step;
        }
        self.phase -= 1.0;
        self.prev = sample;
    }
}

/// Where the player hears from: the eyes and the way they look.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Listener {
    pub eye: [f64; 3],
    /// Degrees; 0 faces south (+Z), 90 west.
    pub yaw: f32,
}

/// How far a voice may lean to one ear (1: all of it).
const VOICE_PAN: f32 = 0.6;

/// How far a video or music may lean to one ear: less than a voice, as a
/// loudspeaker fills the room it plays in.
pub const SPEAKER_PAN: f32 = 0.4;

/// The part of its range a video or music is heard at full volume, before it
/// starts to fade: a third.
pub const SPEAKER_FULL: f32 = 1.0 / 3.0;

/// Left and right gains for a voice at `at`, heard up to `max_distance`:
/// none past it, full at the listener, linear between, and panned with equal
/// power by the side it comes from. None when out of reach.
pub fn spatial(listener: &Listener, at: [f64; 3], max_distance: f32) -> Option<[f32; 2]> {
    let (distance, pan) = place(listener, at, max_distance)?;
    let gain = (1.0 - distance / max_distance.max(0.001)).clamp(0.0, 1.0);
    Some(pan_gains(gain, pan, VOICE_PAN))
}

/// As [`spatial`], for a video or music: full up to [`SPEAKER_FULL`] of the
/// range, then linear to nothing at its end (louder than a voice anywhere
/// between), and panned by [`SPEAKER_PAN`].
pub fn speaker(listener: &Listener, at: [f64; 3], max_distance: f32) -> Option<[f32; 2]> {
    let (distance, pan) = place(listener, at, max_distance)?;
    let near = max_distance * SPEAKER_FULL;
    let gain = (1.0 - (distance - near) / (max_distance - near).max(0.001)).clamp(0.0, 1.0);
    Some(pan_gains(gain, pan, SPEAKER_PAN))
}

/// How far `at` is from the listener, and from which side (-1 left, 1
/// right). None when out of reach.
fn place(listener: &Listener, at: [f64; 3], max_distance: f32) -> Option<(f32, f32)> {
    let d = [
        at[0] - listener.eye[0],
        at[1] - listener.eye[1],
        at[2] - listener.eye[2],
    ];
    let distance = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() as f32;
    if distance > max_distance + 1.0 {
        return None;
    }
    let yaw = listener.yaw.to_radians();
    // Facing south, the right hand points west (-X).
    let right = [-yaw.cos() as f64, -yaw.sin() as f64];
    let flat = (d[0] * d[0] + d[2] * d[2]).sqrt();
    let pan = if flat < 1e-6 {
        0.0
    } else {
        ((d[0] * right[0] + d[2] * right[1]) / flat) as f32
    };
    Some((distance, pan.clamp(-1.0, 1.0)))
}

/// Equal power panning, never fully on one side, as in the game: at
/// `max_pan` 0.6 the far ear keeps about a third, so a sound on the left is
/// still heard with only a right earbud or through a mono Bluetooth headset.
/// A source straight ahead sounds as loud as one heard without panning.
fn pan_gains(gain: f32, pan: f32, max_pan: f32) -> [f32; 2] {
    let angle = (pan * max_pan + 1.0) * std::f32::consts::FRAC_PI_4;
    let norm = std::f32::consts::SQRT_2;
    [gain * angle.cos() * norm, gain * angle.sin() * norm]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(v: f32) -> Frame {
        Frame {
            pcm: vec![v; FRAME],
            gain: [1.0, 1.0],
            media: false,
        }
    }

    fn media(v: f32) -> Frame {
        Frame {
            media: true,
            ..frame(v)
        }
    }

    /// Plays a voice of 0.1 on channel 1 and a video of 0.2 on channel 2,
    /// and returns the first sample out.
    fn voice_and_video(m: &mut Mixer) -> [f32; 2] {
        for _ in 0..PREBUFFER {
            m.push(1, frame(0.1));
            m.push(2, media(0.2));
        }
        m.sample(48_000)
    }

    fn close(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
    }

    #[test]
    fn waits_for_the_buffer_then_plays() {
        let mut m = Mixer::default();
        m.push(1, frame(0.5));
        assert_eq!(m.sample(48_000), [0.0, 0.0]);
        for _ in 0..FRAME - 1 {
            m.sample(48_000);
        }
        m.push(1, frame(0.5));
        m.push(1, frame(0.5));
        assert_eq!(m.sample(48_000), [0.5, 0.5]);
    }

    #[test]
    fn an_ended_voice_plays_out_and_goes() {
        let mut m = Mixer::default();
        m.push(1, frame(0.25));
        m.end(1);
        assert_eq!(m.sample(48_000), [0.25, 0.25]);
        assert_eq!(m.voices(), 0);
    }

    #[test]
    fn an_idle_voice_expires_without_an_end_packet() {
        let mut m = Mixer::default();
        for _ in 0..PREBUFFER {
            m.push(1, frame(0.25));
        }
        for _ in 0..PREBUFFER * FRAME {
            m.sample(48_000);
        }
        m.voices.get_mut(&1).unwrap().used = Instant::now() - IDLE - Duration::from_secs(1);
        m.sample(48_000);
        assert_eq!(m.voices(), 0);
    }

    #[test]
    fn distance_fades_linearly_and_pans_by_side() {
        let l = Listener {
            eye: [0.0, 64.0, 0.0],
            yaw: 0.0,
        };
        let ahead = spatial(&l, [0.0, 64.0, 24.0], 48.0).unwrap();
        assert!((ahead[0] - 0.5).abs() < 1e-4 && (ahead[1] - 0.5).abs() < 1e-4);
        // Facing south, west (-X) is on the right.
        let west = spatial(&l, [-10.0, 64.0, 0.0], 48.0).unwrap();
        assert!(west[1] > 0.9 && west[0] > 0.25 && west[0] < west[1] / 2.5);
        assert!(spatial(&l, [0.0, 64.0, 60.0], 48.0).is_none());
        let close = spatial(&l, [0.0, 64.0, 0.0], 48.0).unwrap();
        assert!((close[0] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn the_media_volume_only_changes_videos_and_music() {
        let mut m = Mixer::default();
        m.set_volumes(1.0, 0.5);
        assert!(close(voice_and_video(&mut m), [0.2, 0.2]));
        let mut m = Mixer::default();
        m.set_volumes(1.0, 0.0);
        assert!(close(voice_and_video(&mut m), [0.1, 0.1]));
    }

    #[test]
    fn voices_off_leave_videos_and_music_alone() {
        let mut m = Mixer::default();
        m.set_volumes(0.0, 1.0);
        assert!(close(voice_and_video(&mut m), [0.2, 0.2]));
        // Turning voice chat off drops the voices waiting, not the video.
        let mut m = Mixer::default();
        for _ in 0..PREBUFFER {
            m.push(1, frame(0.1));
            m.push(2, media(0.2));
        }
        m.clear_voices();
        assert_eq!(m.voices(), 1);
        assert!(close(m.sample(48_000), [0.2, 0.2]));
    }

    #[test]
    fn a_speaker_stays_full_for_a_third_then_fades() {
        let l = Listener {
            eye: [0.0, 64.0, 0.0],
            yaw: 0.0,
        };
        let at = |z: f64| speaker(&l, [0.0, 64.0, z], 30.0).unwrap()[0];
        // Straight ahead, both ears get the gain.
        assert!((at(0.0) - 1.0).abs() < 1e-4);
        assert!((at(9.9) - 1.0).abs() < 1e-4);
        // Halfway through the fade: half, as a voice is at its own middle.
        assert!((at(20.0) - 0.5).abs() < 1e-4);
        // Louder than a voice at the same place, everywhere in range.
        for z in [5.0, 12.0, 20.0, 28.0] {
            let voice = spatial(&l, [0.0, 64.0, z], 30.0).unwrap()[0];
            assert!(at(z) > voice, "{z}: {} vs {voice}", at(z));
        }
        // Barely down just past the full zone, nothing at the end.
        assert!((at(11.0) - 0.95).abs() < 1e-4);
        assert!(at(30.0).abs() < 1e-4);
        assert!(speaker(&l, [0.0, 64.0, 32.0], 30.0).is_none());
    }

    #[test]
    fn a_speaker_pans_more_gently_than_a_voice() {
        let l = Listener {
            eye: [0.0, 64.0, 0.0],
            yaw: 0.0,
        };
        // Facing south, west (-X) is on the right.
        let voice = spatial(&l, [-3.0, 64.0, 0.0], 48.0).unwrap();
        let video = speaker(&l, [-3.0, 64.0, 0.0], 48.0).unwrap();
        assert!(video[1] > video[0]);
        let ratio = |g: [f32; 2]| g[0] / g[1];
        assert!(ratio(video) > ratio(voice));
        // At 0.4 the far ear keeps about half of the near one's.
        assert!(
            ratio(video) > 0.5 && ratio(video) < 0.55,
            "{}",
            ratio(video)
        );
        // The same power as unpanned: only the balance changes.
        let power = |g: [f32; 2]| g[0] * g[0] + g[1] * g[1];
        assert!((power(video) - 2.0).abs() < 1e-3);
    }

    #[test]
    fn resamples_to_48k() {
        let mut r = Resampler::new(44_100);
        let mut out = Vec::new();
        for _ in 0..44_100 {
            r.push(0.1, &mut out);
        }
        assert!((out.len() as i64 - 48_000).abs() <= 2, "{}", out.len());
    }
}
