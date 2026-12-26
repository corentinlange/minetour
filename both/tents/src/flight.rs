//! What a thrown bag does when it hits something, and what it keeps on the way.
use crate::bag;
use mod_api::{AttachmentCodec, AttachmentError, AttachmentType, Compound, Tag};

/// Kept on the bag in the air, saved with it and told to the screens that
/// see it. The bag itself is the item the projectile flies as.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Throw {
    pub thrower: u128,
    /// The way its thrower looked: the back of the tent will point there.
    pub yaw: f32,
    pub colour: u32,
}

impl Throw {
    fn to_nbt(self) -> Compound {
        Compound::from([
            ("thrower".into(), bag::uuid_tag(self.thrower)),
            ("yaw".into(), Tag::Float(self.yaw.to_bits())),
            ("colour".into(), Tag::Int(self.colour as i32)),
        ])
    }

    fn from_nbt(data: &Compound) -> Option<Throw> {
        let (Some(Tag::Float(yaw)), Some(Tag::Int(colour))) =
            (data.get(&"yaw".into()), data.get(&"colour".into()))
        else {
            return None;
        };
        Some(Throw {
            thrower: bag::uuid(data.get(&"thrower".into())?)?,
            yaw: Some(f32::from_bits(*yaw)).filter(|yaw| yaw.is_finite())?,
            colour: *colour as u32,
        })
    }
}

pub static THROW: AttachmentType<Throw> = AttachmentType {
    namespace: "tents",
    name: "throw",
    default: || Throw {
        thrower: 0,
        yaw: 0.0,
        colour: bag::GREEN,
    },
    codec: Some(AttachmentCodec {
        encode: |throw| Ok(throw.to_nbt()),
        decode: |data| Throw::from_nbt(data).ok_or(AttachmentError::Decode),
    }),
    copy_on_death: false,
    sync: true,
};

/// What it keeps of its speed off a wall or a ceiling.
const BACK: f64 = 0.35;
const ALONG: f64 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    /// It lies on the ground: the tent opens there if it can.
    Ground,
    /// Off a wall or a ceiling, with this speed.
    Bounce([f64; 3]),
}

/// A bag flying at `velocity` meets the side of a block that `face` points out of.
pub fn hit(velocity: [f64; 3], face: [i32; 3]) -> Hit {
    if face[1] > 0 {
        return Hit::Ground;
    }
    Hit::Bounce([0, 1, 2].map(|i| {
        if face[i] == 0 {
            velocity[i] * ALONG
        } else {
            f64::from(face[i]) * velocity[i].abs() * BACK
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flies a bag as the game does a snowball, in a world of boxes given by
    /// `solid`, until it lies on the ground or falls below `bottom`.
    fn fly(
        mut at: [f64; 3],
        mut velocity: [f64; 3],
        solid: impl Fn([i32; 3]) -> bool,
        bottom: f64,
    ) -> Option<[f64; 3]> {
        for _ in 0..2000 {
            for i in 0..3 {
                let mut to = at;
                to[i] += velocity[i];
                if !solid(to.map(|c| c.floor() as i32)) {
                    at = to;
                    continue;
                }
                let mut face = [0; 3];
                face[i] = if velocity[i] > 0.0 { -1 } else { 1 };
                match hit(velocity, face) {
                    Hit::Ground => return Some(at),
                    Hit::Bounce(back) => velocity = back,
                }
                break;
            }
            if at[1] < bottom {
                return None;
            }
            velocity = velocity.map(|v| v * 0.99);
            velocity[1] -= 0.03;
        }
        panic!("still flying at {at:?}");
    }

    #[test]
    fn it_lands_on_flat_ground_ahead() {
        let landed = fly([0.5, 65.6, 0.5], [0.0, 0.2, 0.9], |c| c[1] < 64, 0.0);
        let at = landed.expect("on the ground");
        assert!(at[2] > 4.0 && (at[1] - 64.0) < 1.5, "{at:?}");
    }

    #[test]
    fn against_a_wall_it_falls_at_its_foot() {
        let solid = |c: [i32; 3]| c[1] < 64 || c[2] >= 3;
        let at = fly([0.5, 65.6, 0.5], [0.0, 0.1, 1.5], solid, 0.0).expect("on the ground");
        assert!(at[2] < 3.0 && at[1] < 66.0, "{at:?}");
    }

    #[test]
    fn under_a_ceiling_it_comes_back_down() {
        let solid = |c: [i32; 3]| c[1] < 64 || c[1] >= 67;
        assert!(fly([0.5, 65.6, 0.5], [0.0, 1.5, 0.0], solid, 0.0).is_some());
    }

    #[test]
    fn over_the_void_it_falls_below_the_world() {
        assert_eq!(
            fly([0.5, 65.6, 0.5], [0.3, 0.2, 0.9], |_| false, -64.0),
            None
        );
    }

    #[test]
    fn a_bounce_leaves_the_wall_slower() {
        let Hit::Bounce(back) = hit([0.4, -0.1, 1.5], [0, 0, -1]) else {
            panic!("a wall isn't the ground");
        };
        assert!(back[2] < 0.0 && back[2].abs() < 1.5 && back[0] > 0.0);
        assert_eq!(hit([0.4, -0.1, 1.5], [0, 1, 0]), Hit::Ground);
    }

    #[test]
    fn a_throw_is_saved_whole() {
        let throw = Throw {
            thrower: u128::MAX - 12,
            yaw: -132.5,
            colour: 0xB0_2E26,
        };
        assert_eq!(Throw::from_nbt(&throw.to_nbt()), Some(throw));
        assert_eq!(Throw::from_nbt(&Compound::new()), None);
    }
}
