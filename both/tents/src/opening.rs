//! The two seconds, or a little less, that a tent takes to spring open.

/// After this many ticks it stands still.
pub const TICKS: f32 = 18.0;
/// The folded bag lies there that long before it lets go.
pub const HELD: f32 = 2.0;
/// The bag against the open tent: across, and in height.
const FOLDED: [f32; 2] = [0.42, 0.08];

/// How much of its size and how turned the tent is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub across: f32,
    pub height: f32,
    /// Degrees still to unwind.
    pub turn: f32,
}

pub const OPEN: Pose = Pose {
    across: 1.0,
    height: 1.0,
    turn: 0.0,
};

/// A spring let go at 0 that settles on 1, going over it by less and less.
fn spring(t: f32, stiff: f32, damping: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    1.0 - (-damping * t).exp() * (stiff * t).cos()
}

/// The tent `age` ticks after it landed.
pub fn pose(age: f32) -> Pose {
    if !(0.0..TICKS).contains(&age) {
        return if age < 0.0 { pose(0.0) } else { OPEN };
    }
    let t = age - HELD;
    // The hoops push out first, the roof follows.
    let across = spring(t, 0.62, 0.55);
    let height = spring(t - 1.0, 0.75, 0.32);
    // Whatever is left of the bounce fades out at the end.
    let end = ((TICKS - age) / 4.0).min(1.0);
    let settle = |from: f32, x: f32| from + (1.0 - from) * (1.0 + (x - 1.0) * end);
    Pose {
        across: settle(FOLDED[0], across),
        height: settle(FOLDED[1], height),
        turn: -70.0 * (1.0 - t.max(0.0) / 6.0).max(0.0).powi(2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames() -> impl Iterator<Item = (f32, Pose)> {
        (0..=(TICKS as i32 * 20)).map(|i| {
            let age = i as f32 / 20.0;
            (age, pose(age))
        })
    }

    #[test]
    fn it_starts_as_a_flat_disc_and_ends_open() {
        let start = pose(0.0);
        assert!((start.across - FOLDED[0]).abs() < 1e-6);
        assert!((start.height - FOLDED[1]).abs() < 1e-6);
        assert_eq!(pose(TICKS), OPEN);
        assert_eq!(pose(1e9), OPEN);
        assert_eq!(pose(-5.0), start);
    }

    #[test]
    fn it_goes_over_its_height_but_stays_in_its_room() {
        let top = frames().map(|(_, p)| p.height).fold(0.0, f32::max);
        assert!((1.1..1.4).contains(&top), "{top}");
        for (age, p) in frames() {
            assert!(p.height >= FOLDED[1] - 1e-4, "{age}: {p:?}");
            assert!(
                (FOLDED[0] - 1e-4..=1.15).contains(&p.across),
                "{age}: {p:?}"
            );
        }
    }

    #[test]
    fn it_never_jumps() {
        let all: Vec<Pose> = frames().map(|(_, p)| p).collect();
        for pair in all.windows(2) {
            assert!((pair[0].height - pair[1].height).abs() < 0.08);
            assert!((pair[0].across - pair[1].across).abs() < 0.08);
            assert!((pair[0].turn - pair[1].turn).abs() < 3.0);
        }
    }
}
