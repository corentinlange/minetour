//! A voice message: what the player said into the voice chat, as the
//! voice server hands it over (Opus, 48 kHz mono, 20 ms a frame), with the
//! silences between phrases put back as empty frames.
//!
//! The file is `SMVOICE1\n`, then the frames: a u32 count, each a u16
//! length and its bytes. Numbers are big-endian.

const MAGIC: &[u8] = b"SMVOICE1\n";
/// The longest voice message, in seconds.
pub const MAX_SECONDS: u32 = 60;
pub const FRAMES_PER_SECOND: u32 = 50;
pub const MAX_FRAMES: usize = (MAX_SECONDS * FRAMES_PER_SECOND) as usize;
/// The most a voice message's frames weigh: it goes to a phone in one
/// message, under vanilla's 1 MiB for what a server sends.
pub const MAX_BYTES: usize = 512 * 1024;
/// Samples a second, and in a frame.
pub const RATE: u32 = 48_000;
pub const FRAME: usize = 960;
/// The bars of a voice message's waveform.
pub const BARS: usize = 24;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Memo {
    /// 20 ms each; an empty one is a silence.
    pub frames: Vec<Vec<u8>>,
}

impl Memo {
    /// How long it lasts, in whole seconds, at least 1.
    pub fn seconds(&self) -> u16 {
        let per = FRAMES_PER_SECOND as usize;
        self.frames.len().div_ceil(per).max(1) as u16
    }

    pub fn write(&self) -> Vec<u8> {
        let mut file = MAGIC.to_vec();
        file.extend((self.frames.len() as u32).to_be_bytes());
        for frame in &self.frames {
            file.extend((frame.len() as u16).to_be_bytes());
            file.extend(frame);
        }
        file
    }

    pub fn read(file: &[u8]) -> Option<Memo> {
        let mut rest = file.strip_prefix(MAGIC)?;
        let mut take = |n: usize| {
            let (head, tail) = rest.split_at_checked(n)?;
            rest = tail;
            Some(head)
        };
        let count = u32::from_be_bytes(take(4)?.try_into().ok()?) as usize;
        if count > MAX_FRAMES {
            return None;
        }
        let mut frames = Vec::with_capacity(count);
        for _ in 0..count {
            let len = u16::from_be_bytes(take(2)?.try_into().ok()?) as usize;
            frames.push(take(len)?.to_vec());
        }
        Some(Memo { frames })
    }

    /// Its sound, 16-bit samples at [`RATE`].
    pub fn decode(&self) -> Vec<i16> {
        let mut decoder = Decoder::new();
        let mut samples = Vec::with_capacity(self.frames.len() * FRAME);
        for frame in &self.frames {
            decoder.frame(frame, &mut samples);
        }
        samples
    }
}

/// Opus frames to samples, one after the other.
pub struct Decoder(Option<rusty_opus::OpusDecoder>);

impl Decoder {
    pub fn new() -> Decoder {
        Decoder(rusty_opus::OpusDecoder::new(RATE as i32, 1).ok())
    }

    /// Adds a frame's 960 samples to `samples`: silence for an empty frame
    /// or one that doesn't decode.
    pub fn frame(&mut self, frame: &[u8], samples: &mut Vec<i16>) {
        let start = samples.len();
        samples.resize(start + FRAME, 0);
        if frame.is_empty() {
            return;
        }
        let Some(decoder) = &mut self.0 else {
            return;
        };
        let mut out = [0.0f32; FRAME];
        if let Ok(n) = decoder.decode(frame, FRAME, &mut out) {
            for (to, from) in samples[start..].iter_mut().zip(&out[..n.min(FRAME)]) {
                *to = (f64::from(*from).clamp(-1.0, 1.0) * 32767.0) as i16;
            }
        }
    }
}

impl Default for Decoder {
    fn default() -> Self {
        Decoder::new()
    }
}

/// A voice message being recorded on the server. The voice server gives
/// the frames only when asked to stop: the server takes them every tick
/// and records on (`voice::recorded`, then `voice::record`), so the phone
/// sees how loud the voice is as it comes. The voice chat sends nothing
/// between phrases; a tick with no frame, once the recording is behind the
/// clock, is a silence.
#[derive(Default)]
pub struct Recorder {
    frames: Vec<Vec<u8>>,
    bytes: usize,
    levels: Vec<u8>,
    decoder: Decoder,
    loudest: u8,
}

/// Frames may come this late (200 ms) before the time without them is
/// taken for a silence.
const LATE: usize = 10;

impl Recorder {
    /// The frames that came since last time, `elapsed` since it started.
    pub fn take(&mut self, new: Vec<Vec<u8>>, elapsed: std::time::Duration) {
        if new.is_empty() {
            let due = (elapsed.as_millis() / 20) as usize;
            while self.frames.len() + LATE < due.min(MAX_FRAMES + LATE) && self.push(Vec::new()) {}
        }
        for frame in new {
            self.push(frame);
        }
    }

    /// False once it is full: a minute, or [`MAX_BYTES`].
    fn push(&mut self, frame: Vec<u8>) -> bool {
        if self.full() || self.bytes + frame.len() + 2 > MAX_BYTES {
            return false;
        }
        let level = if frame.is_empty() {
            0
        } else {
            let mut samples = Vec::with_capacity(FRAME);
            self.decoder.frame(&frame, &mut samples);
            loudness(&samples)
        };
        self.loudest = self.loudest.max(level);
        self.levels.push(level);
        self.bytes += frame.len() + 2;
        self.frames.push(frame);
        true
    }

    pub fn full(&self) -> bool {
        self.frames.len() >= MAX_FRAMES
    }

    /// The loudest frame since last asked.
    pub fn loudest(&mut self) -> u8 {
        std::mem::take(&mut self.loudest)
    }

    /// The voice message and its waveform, without the silence at its
    /// end; None when the player said nothing.
    pub fn finish(mut self) -> Option<(Memo, Vec<u8>)> {
        while self.frames.last().is_some_and(Vec::is_empty) {
            self.frames.pop();
            self.levels.pop();
        }
        if self.frames.is_empty() {
            return None;
        }
        let wave = wave(&self.levels);
        Some((
            Memo {
                frames: self.frames,
            },
            wave,
        ))
    }
}

/// How loud `samples` are, 0 (silence, or under -50 dB) to 255 (full).
pub fn loudness(samples: &[i16]) -> u8 {
    if samples.is_empty() {
        return 0;
    }
    let sum: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    let rms = (sum / samples.len() as f64).sqrt() / 32768.0;
    if rms <= 0.0 {
        return 0;
    }
    let db = 20.0 * rms.log10();
    (((db + 50.0) / 50.0).clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The waveform drawn in a voice message's bubble: [`BARS`] bars, each
/// the loudest of its frames.
pub fn wave(levels: &[u8]) -> Vec<u8> {
    if levels.is_empty() {
        return vec![0; BARS];
    }
    (0..BARS)
        .map(|bar| {
            let from = bar * levels.len() / BARS;
            let to = ((bar + 1) * levels.len() / BARS).max(from + 1);
            levels[from..to.min(levels.len())]
                .iter()
                .copied()
                .max()
                .unwrap_or(0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty_opus::{Application, OpusEncoder};

    /// `n` frames of a tone, encoded as a voice chat client does.
    fn tone(n: usize, volume: f64) -> Vec<Vec<u8>> {
        let mut encoder = OpusEncoder::new(RATE as i32, 1, Application::Voip).unwrap();
        (0..n)
            .map(|i| {
                let input: Vec<f32> = (0..FRAME)
                    .map(|s| {
                        let t = (i * FRAME + s) as f64 / f64::from(RATE);
                        ((t * 440.0 * std::f64::consts::TAU).sin() * volume) as f32
                    })
                    .collect();
                let mut out = [0u8; 1500];
                let len = encoder.encode(&input, FRAME, &mut out).unwrap();
                out[..len].to_vec()
            })
            .collect()
    }

    #[test]
    fn memos_round_trip() {
        let memo = Memo {
            frames: vec![vec![1, 2, 3], vec![], vec![4]],
        };
        let file = memo.write();
        assert_eq!(Memo::read(&file), Some(memo.clone()));
        assert_eq!(Memo::read(&file[..file.len() - 1]), None);
        assert_eq!(Memo::read(b"SMCLIP1\n"), None);
        assert_eq!(memo.seconds(), 1);
        let long = Memo {
            frames: vec![vec![]; 51],
        };
        assert_eq!(long.seconds(), 2);
    }

    #[test]
    fn decodes_what_the_voice_chat_sends_with_its_silences() {
        let mut frames = tone(25, 0.5);
        frames.extend(vec![Vec::new(); 25]);
        let samples = Memo { frames }.decode();
        assert_eq!(samples.len(), 50 * FRAME);
        let (said, silence) = samples.split_at(25 * FRAME);
        assert!(loudness(&said[5 * FRAME..]) > 200);
        assert_eq!(loudness(silence), 0);
    }

    #[test]
    fn a_frame_that_does_not_decode_is_a_silence() {
        let mut samples = Vec::new();
        Decoder::new().frame(&[0xff; 3], &mut samples);
        assert_eq!(samples, vec![0; FRAME]);
    }

    #[test]
    fn a_recording_puts_back_the_silences_and_ends_with_the_voice() {
        use std::time::Duration;
        let said = tone(10, 0.5);
        let mut recorder = Recorder::default();
        // Nothing for a second: a silence, the last 200 ms aside.
        recorder.take(Vec::new(), Duration::from_millis(1000));
        assert_eq!(recorder.frames.len(), 50 - LATE);
        assert_eq!(recorder.loudest(), 0);
        recorder.take(said.clone(), Duration::from_millis(1050));
        assert_eq!(recorder.frames.len(), 50);
        assert!(recorder.loudest() > 200);
        assert_eq!(recorder.loudest(), 0, "told once");
        // Frames on their way are not a silence yet.
        recorder.take(Vec::new(), Duration::from_millis(1100));
        assert_eq!(recorder.frames.len(), 50);
        recorder.take(Vec::new(), Duration::from_millis(2000));
        let (memo, wave) = recorder.finish().unwrap();
        assert_eq!(memo.frames.len(), 50, "no silence at the end");
        assert_eq!(&memo.frames[40..], &said[..]);
        assert_eq!(wave.len(), BARS);
        assert_eq!(wave[0], 0);
        assert!(wave[BARS - 1] > 200);
    }

    #[test]
    fn a_recording_stops_at_a_minute_and_needs_a_voice() {
        use std::time::Duration;
        let mut recorder = Recorder::default();
        recorder.take(Vec::new(), Duration::from_secs(90));
        assert!(recorder.full());
        assert_eq!(recorder.frames.len(), MAX_FRAMES);
        assert!(recorder.finish().is_none(), "only silence");
        let mut recorder = Recorder::default();
        recorder.take(vec![vec![9; 600]; 1000], Duration::ZERO);
        assert!(recorder.bytes <= MAX_BYTES);
        assert!(recorder.frames.len() < 1000);
    }

    #[test]
    fn louder_reads_louder() {
        assert_eq!(loudness(&[]), 0);
        assert_eq!(loudness(&[0; 100]), 0);
        assert_eq!(loudness(&[i16::MAX, i16::MIN].repeat(50)), 255);
        let quiet = loudness(&[300, -300].repeat(50));
        let loud = loudness(&[9000, -9000].repeat(50));
        assert!(0 < quiet && quiet < loud && loud < 255);
    }

    #[test]
    fn the_wave_has_its_bars_whatever_the_length() {
        assert_eq!(wave(&[]), vec![0; BARS]);
        assert_eq!(wave(&[7]), vec![7; BARS]);
        let levels: Vec<u8> = (0..240).map(|i| (i / 10) as u8).collect();
        let bars = wave(&levels);
        assert_eq!(bars.len(), BARS);
        assert_eq!(bars[0], 0);
        assert_eq!(bars[BARS - 1], 23);
        assert!(bars.windows(2).all(|w| w[0] <= w[1]));
    }
}
