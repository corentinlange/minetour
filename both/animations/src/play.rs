//! What the server tells the players around: who plays which animation since
//! which game tick, and when one stops. Each client times it on its own copy
//! of the game time, which the game keeps in step with the server's.
use crate::clip::{Clip, Repeat};

pub const PLAY: &str = "animations:play";
pub const STOP: &str = "animations:stop";
/// The players nobody should see drawn (invisible, spectating): a client
/// can't tell for another player.
pub const HIDDEN: &str = "animations:hidden";

#[derive(Clone, Debug, PartialEq)]
pub struct Play {
    pub entity: u32,
    pub clip: String,
    /// The game tick it started on.
    pub start: i64,
    pub mirror: bool,
    /// Ticks to fade in from the game's pose, and back to it.
    pub fade_in: u8,
    pub fade_out: u8,
}

pub fn write_plays(plays: &[&Play]) -> Vec<u8> {
    let mut out = Vec::new();
    for p in plays {
        out.extend(p.entity.to_le_bytes());
        out.extend(p.start.to_le_bytes());
        out.extend([u8::from(p.mirror), p.fade_in, p.fade_out]);
        let name = &p.clip.as_bytes()[..p.clip.len().min(255)];
        out.push(name.len() as u8);
        out.extend(name);
    }
    out
}

pub fn read_plays(mut bytes: &[u8]) -> Option<Vec<Play>> {
    let mut plays = Vec::new();
    while !bytes.is_empty() {
        let (head, rest) = bytes.split_first_chunk::<16>()?;
        let len = usize::from(head[15]);
        let name = rest.get(..len)?;
        plays.push(Play {
            entity: u32::from_le_bytes(head[0..4].try_into().ok()?),
            start: i64::from_le_bytes(head[4..12].try_into().ok()?),
            mirror: head[12] != 0,
            fade_in: head[13],
            fade_out: head[14],
            clip: String::from_utf8(name.to_vec()).ok()?,
        });
        bytes = &rest[len..];
    }
    Some(plays)
}

/// `entity` stopped on game tick `at`.
pub fn write_stop(entity: u32, at: i64) -> Vec<u8> {
    let mut out = entity.to_le_bytes().to_vec();
    out.extend(at.to_le_bytes());
    out
}

pub fn read_stop(bytes: &[u8]) -> Option<(u32, i64)> {
    let bytes: &[u8; 12] = bytes.try_into().ok()?;
    let entity = u32::from_le_bytes(bytes[0..4].try_into().ok()?);
    Some((entity, i64::from_le_bytes(bytes[4..12].try_into().ok()?)))
}

pub fn write_ids(ids: &[u32]) -> Vec<u8> {
    ids.iter().flat_map(|id| id.to_le_bytes()).collect()
}

pub fn read_ids(bytes: &[u8]) -> Vec<u32> {
    let (ids, _) = bytes.as_chunks::<4>();
    ids.iter().map(|id| u32::from_le_bytes(*id)).collect()
}

/// Whether a clip played once is over, `ticks` after it started.
pub fn over(clip: &Clip, ticks: f32) -> bool {
    clip.repeat == Repeat::Once && ticks >= clip.length * 20.0
}

/// How much of the animation shows, 0 to 1, `ticks` after it started:
/// fading in, fading out before a clip played once ends, and after a stop
/// (`stopped`, in ticks after the start).
pub fn weight(play: &Play, clip: &Clip, ticks: f32, stopped: Option<f32>) -> f32 {
    let fade = |t: f32, over: u8| {
        if over == 0 {
            return if t >= 0.0 { 1.0 } else { 0.0 };
        }
        let x = (t / f32::from(over)).clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    let mut w = fade(ticks, play.fade_in);
    if clip.repeat == Repeat::Once {
        w = w.min(fade(clip.length * 20.0 - ticks, play.fade_out));
    }
    if let Some(at) = stopped {
        w = w.min(fade(at + f32::from(play.fade_out) - ticks, play.fade_out));
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip;

    fn play() -> Play {
        Play {
            entity: 42,
            clip: "animations:marche".into(),
            start: 1_000_000,
            mirror: true,
            fade_in: 4,
            fade_out: 6,
        }
    }

    #[test]
    fn ids_go_and_come_back() {
        assert_eq!(read_ids(&write_ids(&[7, 1 << 20])), [7, 1 << 20]);
    }

    #[test]
    fn plays_and_stops_read_back() {
        let a = play();
        let mut b = play();
        b.entity = 7;
        b.clip = "x:y".into();
        let bytes = write_plays(&[&a, &b]);
        assert_eq!(read_plays(&bytes), Some(vec![a, b]));
        assert_eq!(read_plays(&bytes[..bytes.len() - 1]), None);
        assert_eq!(read_plays(&[]), Some(vec![]));
        assert_eq!(read_stop(&write_stop(9, -3)), Some((9, -3)));
        assert_eq!(read_stop(&[0; 11]), None);
    }

    #[test]
    fn fades_in_out_and_after_a_stop() {
        let json = r#"{"animations": {"a": {"animation_length": 2.0, "bones": {}},
                                       "b": {"loop": true, "animation_length": 1.0, "bones": {}}}}"#;
        let clips = clip::read("t", json).unwrap();
        let (once, looped) = (&clips[0], &clips[1]);
        let p = play();
        assert_eq!(weight(&p, once, 0.0, None), 0.0);
        assert_eq!(weight(&p, once, 2.0, None), 0.5);
        assert_eq!(weight(&p, once, 10.0, None), 1.0);
        assert_eq!(weight(&p, once, 37.0, None), 0.5);
        assert!(over(once, 40.0) && !over(looped, 400.0));
        assert_eq!(weight(&p, looped, 400.0, None), 1.0);
        assert_eq!(weight(&p, looped, 403.0, Some(400.0)), 0.5);
        assert_eq!(weight(&p, looped, 406.0, Some(400.0)), 0.0);
    }
}
