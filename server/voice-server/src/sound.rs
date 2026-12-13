//! Sounds other mods play at a place: music and voice clips. Each goes out
//! through the voice port as a `LocationSoundPacket` on a channel of its own,
//! heard by every player in voice range of where it plays.
use crate::hub::Hub;
use std::collections::HashMap;
use std::net::UdpSocket;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

/// How long one Opus frame plays.
pub const FRAME_TIME: Duration = Duration::from_millis(20);

/// Where a sound plays from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// Where this player stands, following them.
    Player(u128),
    /// A place in a dimension named as the game names it
    /// (`minecraft:overworld`), such as a dropped item's position.
    At { dimension: String, pos: [f64; 3] },
}

struct Output {
    hub: Arc<Mutex<Hub>>,
    socket: UdpSocket,
}

static OUTPUT: Mutex<Option<Arc<Output>>> = Mutex::new(None);

/// Each channel's next frame number. The client drops a frame whose number is
/// not past the last it played on that channel, and fills a small gap with
/// lost frames, so every channel counts on by one across tracks and clips.
static SEQUENCES: LazyLock<Mutex<HashMap<u128, i64>>> = LazyLock::new(Mutex::default);

/// Set up by the mod when the voice port opens, so sounds can go out.
pub fn attach(hub: Arc<Mutex<Hub>>, socket: UdpSocket) {
    *OUTPUT.lock().unwrap() = Some(Arc::new(Output { hub, socket }));
}

/// When the server stops: sounds go nowhere.
pub fn detach() {
    *OUTPUT.lock().unwrap() = None;
}

pub fn attached() -> bool {
    OUTPUT.lock().unwrap().is_some()
}

/// One Opus frame from `source` on `channel`. An empty frame tells the
/// clients the sound stopped.
pub fn send(source: &Source, channel: u128, data: &[u8]) {
    send_within(source, channel, data, None);
}

/// As [`send`], heard within `range` blocks when one is given, else within
/// `phone_distance`.
pub fn send_within(source: &Source, channel: u128, data: &[u8], range: Option<f64>) {
    let Some(out) = OUTPUT.lock().unwrap().clone() else {
        return;
    };
    let sequence = next_sequence(channel);
    let datagrams = out
        .hub
        .lock()
        .unwrap()
        .location_within(source, channel, data, sequence, range);
    for (to, bytes) in datagrams {
        let _ = out.socket.send_to(&bytes, to);
    }
}

/// Tells the clients the sound on `channel` stopped, so the next one starts
/// clean rather than as the end of this one.
pub fn end(source: &Source, channel: u128) {
    send(source, channel, &[]);
}

/// As [`end`], for a sound heard within `range`.
pub fn end_within(source: &Source, channel: u128, range: Option<f64>) {
    send_within(source, channel, &[], range);
}

fn next_sequence(channel: u128) -> i64 {
    let mut sequences = SEQUENCES.lock().unwrap();
    let next = sequences.entry(channel).or_default();
    *next += 1;
    *next - 1
}

/// One frame every 20 ms from the start, without drift: a late frame is
/// sent at once and the next ones catch up.
pub struct Pace {
    start: Instant,
    sent: u32,
}

impl Pace {
    pub fn new(start: Instant) -> Self {
        Self { start, sent: 0 }
    }

    /// How long to wait before sending the next frame.
    pub fn wait(&mut self, now: Instant) -> Duration {
        let due = self.start + FRAME_TIME * self.sent;
        self.sent += 1;
        due.saturating_duration_since(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_leave_every_20_ms_without_drift() {
        let start = Instant::now();
        let mut pace = Pace::new(start);
        assert_eq!(pace.wait(start), Duration::ZERO);
        assert_eq!(pace.wait(start), Duration::from_millis(20));
        // At 70 ms, frames 2 and 3 (due at 40 and 60 ms) go at once, frame 4 waits.
        let late = start + Duration::from_millis(70);
        assert_eq!(pace.wait(late), Duration::ZERO);
        assert_eq!(pace.wait(late), Duration::ZERO);
        assert_eq!(pace.wait(late), Duration::from_millis(10));
    }

    #[test]
    fn each_channel_counts_on_by_one() {
        let (a, b) = (0x50_0001, 0x50_0002);
        assert_eq!(next_sequence(a), 0);
        assert_eq!(next_sequence(a), 1);
        assert_eq!(next_sequence(b), 0);
        assert_eq!(next_sequence(a), 2);
    }
}
