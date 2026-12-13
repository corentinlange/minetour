//! The way in and out of buildings: the game's paths stop at a closed door,
//! so people go to the doorstep first, have the door opened, and go on.
use crate::plan::Plan;

/// Closer than this to a door, it opens for them.
pub const DOOR_OPENS: f64 = 3.0;
/// Closer than this to a waypoint, they have reached it.
pub const REACHED: f64 = 1.5;

/// The middle of a block, standing on it.
pub fn standing(spot: [i32; 3]) -> [f64; 3] {
    [
        f64::from(spot[0]) + 0.5,
        f64::from(spot[1]),
        f64::from(spot[2]) + 0.5,
    ]
}

pub fn flat(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The building (with a roof) whose walls hold `at`.
pub fn inside(plan: &Plan, at: [f64; 3]) -> Option<usize> {
    let (x, z) = (at[0].floor() as i32, at[2].floor() as i32);
    plan.buildings
        .iter()
        .position(|b| b.has_roof() && b.covers(x, z) && (at[1] - f64::from(b.y)).abs() < 4.0)
}

/// Where someone at `at` heads for on their way to `to`, and the building
/// whose door to open for them, if any.
pub fn next(plan: &Plan, at: [f64; 3], to: [f64; 3]) -> ([f64; 3], Option<usize>) {
    let from = inside(plan, at);
    let into = inside(plan, to);
    if from == into {
        return (to, None);
    }
    // Out of where they are first, then into where they go.
    if let Some(b) = from {
        let building = &plan.buildings[b];
        let step = standing(building.doorstep());
        let near = flat(at, standing(building.door())) <= DOOR_OPENS;
        return (step, near.then_some(b));
    }
    let b = into.unwrap_or_default();
    let building = &plan.buildings[b];
    let step = standing(building.doorstep());
    if flat(at, step) > REACHED {
        return (step, None);
    }
    (to, Some(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Kind, Style};

    fn plan() -> Plan {
        let mut flat = |_: i32, _: i32| Some(64);
        Plan::generate(3, 2, Style::Plains, [0, 0], &mut flat).unwrap()
    }

    #[test]
    fn going_home_passes_the_door() {
        let p = plan();
        let n = p.first(Kind::House).unwrap();
        let house = p.buildings[n];
        let bed = standing(house.inside());
        let square = [0.5, 65.0, 0.5];
        // From the square: to the doorstep, no door yet.
        let (go, door) = next(&p, square, bed);
        assert_eq!((go, door), (standing(house.doorstep()), None));
        // On the doorstep: the door opens, on inside.
        let (go, door) = next(&p, standing(house.doorstep()), bed);
        assert_eq!((go, door), (bed, Some(n)));
        // Inside, to another spot inside: straight there.
        assert_eq!(
            next(&p, bed, standing(house.lamp())),
            (standing(house.lamp()), None)
        );
    }

    #[test]
    fn going_out_opens_the_door_from_inside() {
        let p = plan();
        let n = p.first(Kind::Bar).unwrap();
        let bar = p.buildings[n];
        let square = [0.5, 65.0, 0.5];
        let (go, door) = next(&p, standing(bar.inside()), square);
        assert_eq!((go, door), (standing(bar.doorstep()), Some(n)));
        // Deep inside, far from the door: toward it, the door shut.
        let far = standing(bar.work_spots()[0]);
        assert_eq!(next(&p, far, square).1, None);
        assert_eq!(inside(&p, far), Some(n));
        assert_eq!(inside(&p, square), None);
    }
}
