//! A video message as the server keeps it: its frames ([`crate::video`])
//! and the sound recorded with them (20 ms Opus frames), in one file.
//!
//! `SMCLIP1\n`, the frames a second (u8), the frames (a u32 count, each a
//! u32 length and its bytes), then the voice (a u32 count, each a u16
//! length and its bytes). Numbers are big-endian.

use std::time::Duration;

const MAGIC: &[u8] = b"SMCLIP1\n";
/// How long a camera's frame takes to reach the server, about: read off
/// the GPU, compressed, sent. The sound of that moment came before it.
const LAG: Duration = Duration::from_millis(150);
/// The longest video message, in seconds.
pub const MAX_SECONDS: u32 = 20;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Movie {
    pub fps: u8,
    pub frames: Vec<Vec<u8>>,
    pub voice: Vec<Vec<u8>>,
}

/// `frames`, each with when it came since the recording started, as `fps`
/// even ones from its start to `end`: a movie keeps no times, and a game
/// that films slower than it should would play too fast for its sound.
pub fn even(frames: &[(Duration, Vec<u8>)], fps: u32, end: Duration) -> Vec<Vec<u8>> {
    let count = (end.as_secs_f32() * fps as f32).round() as u32;
    let count = count.clamp(1, MAX_SECONDS * fps);
    (0..count)
        .filter_map(|i| {
            // Half a frame's margin: one barely late is still its turn's.
            let due = LAG + Duration::from_secs(1) * (2 * i + 1) / (2 * fps);
            let next = frames.partition_point(|(at, _)| *at <= due);
            Some(frames.get(next.saturating_sub(1))?.1.clone())
        })
        .collect()
}

impl Movie {
    /// How long it lasts, in whole seconds, at least 1.
    pub fn seconds(&self) -> u16 {
        let fps = usize::from(self.fps.max(1));
        self.frames.len().div_ceil(fps).max(1) as u16
    }

    /// The frame shown before it plays: the middle one, as the first ones
    /// may be dark while the camera starts.
    pub fn poster(&self) -> Option<&[u8]> {
        self.frames.get(self.frames.len() / 2).map(Vec::as_slice)
    }

    pub fn write(&self) -> Vec<u8> {
        let mut file = MAGIC.to_vec();
        file.push(self.fps);
        file.extend((self.frames.len() as u32).to_be_bytes());
        for frame in &self.frames {
            file.extend((frame.len() as u32).to_be_bytes());
            file.extend(frame);
        }
        file.extend((self.voice.len() as u32).to_be_bytes());
        for packet in &self.voice {
            file.extend((packet.len() as u16).to_be_bytes());
            file.extend(packet);
        }
        file
    }

    pub fn read(file: &[u8]) -> Option<Movie> {
        let mut rest = file.strip_prefix(MAGIC)?;
        let mut take = |n: usize| {
            let (head, tail) = rest.split_at_checked(n)?;
            rest = tail;
            Some(head)
        };
        let fps = take(1)?[0];
        let mut frames = Vec::new();
        for _ in 0..u32::from_be_bytes(take(4)?.try_into().ok()?) {
            let len = u32::from_be_bytes(take(4)?.try_into().ok()?) as usize;
            frames.push(take(len)?.to_vec());
        }
        let mut voice = Vec::new();
        for _ in 0..u32::from_be_bytes(take(4)?.try_into().ok()?) {
            let len = u16::from_be_bytes(take(2)?.try_into().ok()?) as usize;
            voice.push(take(len)?.to_vec());
        }
        (fps > 0).then_some(Movie { fps, frames, voice })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_play_when_they_were_filmed() {
        let ms = Duration::from_millis;
        // Filmed at 4 a second, from 400 ms on.
        let frames: Vec<_> = (0..8u8)
            .map(|i| (ms(400 + 250 * u64::from(i)), vec![i]))
            .collect();
        let even = even(&frames, 8, ms(2500));
        assert_eq!(even.len(), 20);
        let shown: Vec<u8> = even.iter().map(|f| f[0]).collect();
        assert_eq!(shown[..8], [0, 0, 0, 0, 1, 1, 2, 2]);
        assert_eq!(shown[19], 7);
        assert!(super::even(&[], 8, ms(1000)).is_empty());
        assert_eq!(super::even(&frames, 8, ms(60_000)).len(), 160);
    }

    #[test]
    fn movies_round_trip() {
        let movie = Movie {
            fps: 8,
            frames: vec![vec![1, 2], vec![], vec![3]],
            voice: vec![vec![9; 40]],
        };
        let file = movie.write();
        assert_eq!(Movie::read(&file), Some(movie.clone()));
        assert_eq!(Movie::read(&file[..file.len() - 1]), None);
        assert_eq!(movie.seconds(), 1);
        assert_eq!(movie.poster(), Some(&[][..]));
        let long = Movie {
            fps: 8,
            frames: vec![vec![]; 17],
            voice: vec![],
        };
        assert_eq!(long.seconds(), 3);
    }
}
