//! What a die keeps: its colours, how it is turned and where it is, on its
//! entity, saved with it and sent to the players who see it every tick it
//! moves. The entity itself stays where the die was thrown from: the game
//! sends a thrown item's position to the screen only every 10 to 20 ticks,
//! and in between the screen's copy flies on alone and stops at the floor.
use crate::colors::Paint;
use crate::orient::{self, Quat};
use mod_api::{AttachmentCodec, AttachmentError, AttachmentType, Compound, Tag};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DieState {
    pub paint: Paint,
    pub rot: Quat,
    /// Where the die is, the middle of its bottom; None: where its entity is.
    pub at: Option<[f64; 3]>,
}

impl DieState {
    pub fn new(paint: Paint) -> DieState {
        DieState {
            paint,
            rot: orient::IDENTITY,
            at: None,
        }
    }

    pub fn to_nbt(self) -> Compound {
        let mut nbt = Compound::from([
            ("back".into(), Tag::Byte(self.paint.back as i8)),
            ("pips".into(), Tag::Byte(self.paint.pips as i8)),
            (
                "rot".into(),
                Tag::IntArray(self.rot.pack().iter().map(|c| i32::from(*c)).collect()),
            ),
        ]);
        if let Some(at) = self.at {
            let at = at.map(|c| Tag::Double(c.to_bits())).to_vec();
            nbt.insert("at".into(), Tag::List(at));
        }
        nbt
    }

    pub fn from_nbt(data: &Compound) -> Option<DieState> {
        let byte = |key: &str| match data.get(&key.into()) {
            Some(Tag::Byte(n)) => u8::try_from(*n).ok(),
            Some(Tag::Int(n)) => u8::try_from(*n).ok(),
            _ => None,
        };
        let paint = Paint::checked(byte("back")?, byte("pips")?);
        let Some(Tag::IntArray(rot)) = data.get(&"rot".into()) else {
            return None;
        };
        let rot: Vec<i16> = rot.iter().map(|c| *c as i16).collect();
        let rot = Quat::unpack(<[i16; 4]>::try_from(rot).ok()?);
        let at = match data.get(&"at".into()) {
            Some(Tag::List(at)) => {
                let at: Vec<f64> = at
                    .iter()
                    .filter_map(|c| match c {
                        Tag::Double(bits) => Some(f64::from_bits(*bits)),
                        _ => None,
                    })
                    .filter(|c| c.is_finite())
                    .collect();
                <[f64; 3]>::try_from(at).ok()
            }
            _ => None,
        };
        Some(DieState { paint, rot, at })
    }
}

/// On each die entity.
pub static STATE: AttachmentType<DieState> = AttachmentType {
    namespace: "dice",
    name: "die",
    default: || DieState::new(Paint::default()),
    codec: Some(AttachmentCodec {
        encode: |v| Ok(v.to_nbt()),
        decode: |nbt| DieState::from_nbt(nbt).ok_or(AttachmentError::Decode),
    }),
    copy_on_death: false,
    sync: true,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_die_state_survives_saving() {
        let s = DieState {
            paint: Paint { back: 14, pips: 4 },
            rot: orient::rests()[7],
            at: Some([12.5, 64.0, -3.25]),
        };
        let back = DieState::from_nbt(&s.to_nbt()).unwrap();
        assert_eq!(back.paint, s.paint);
        assert_eq!(back.at, s.at);
        assert_eq!(back.rot.top(), s.rot.top());
        assert!(back.rot.dot(s.rot).abs() > 1.0 - 1e-6);
    }

    #[test]
    fn a_broken_record_is_refused() {
        assert!(DieState::from_nbt(&Compound::default()).is_none());
        let mut bad = DieState::new(Paint::default()).to_nbt();
        bad.insert("rot".into(), Tag::IntArray(vec![1, 2]));
        assert!(DieState::from_nbt(&bad).is_none());
    }
}
