//! People and the music: someone plays, those around stop, turn to them,
//! come closer and stand in a ring at a polite distance, then dance; when
//! the music stops they go back to what they were doing. The hotter the
//! teuf, the farther they come from.

/// How far people hear a player play, by the band's teuf (0 for a player
/// alone, playing freely).
pub fn reach(teuf: u32) -> f64 {
    16.0 + f64::from(teuf.min(150)) / 5.0
}

/// A sleeper this close to a player playing at night wakes up: a brass
/// band carries across a village square.
pub fn wakes(teuf: u32) -> f64 {
    20.0 + f64::from(teuf.min(100)) / 5.0
}

/// How long they stand still and listen before coming (ticks).
pub const STOP: i64 = 30;
/// Someone not in the ring this long after starting to come dances where they are.
pub const COME_AT_MOST: i64 = 300;
/// The music stopped this long ago (ticks): everyone goes back to their day.
pub const SILENCE: i64 = 80;
/// The ring's first row, and each row after it this much farther.
pub const RING: f64 = 3.5;
pub const ROW: f64 = 1.6;
/// Room for each in a row, along it.
pub const ELBOW: f64 = 1.3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    /// Stopped where they were, looking at the player.
    Stop,
    /// Coming to their place in the ring.
    Come,
    Dance,
}

/// What someone listening does at `now`, started at `since`, at `distance`
/// from their place in the ring.
pub fn phase(since: i64, now: i64, distance: f64, was: Phase) -> Phase {
    let t = now - since;
    match was {
        _ if t < STOP => Phase::Stop,
        Phase::Dance => Phase::Dance,
        _ if distance <= 1.0 || t > STOP + COME_AT_MOST => Phase::Dance,
        _ => Phase::Come,
    }
}

/// The places of `n` people around `center`, the rows filling from the
/// inside, the first place facing `angle` (radians, from +x toward +z).
pub fn ring(center: [f64; 3], n: usize, angle: f64) -> Vec<[f64; 3]> {
    let mut spots = Vec::with_capacity(n);
    let mut row = 0;
    while spots.len() < n {
        let r = RING + ROW * f64::from(row);
        let fits = ((std::f64::consts::TAU * r) / ELBOW).floor().max(1.0) as usize;
        let here = fits.min(n - spots.len());
        // Each row's places spread all round, shifted half a place from the last.
        let step = std::f64::consts::TAU / here as f64;
        let shift = if row % 2 == 1 { step / 2.0 } else { 0.0 };
        for k in 0..here {
            let a = angle + shift + step * k as f64;
            spots.push([center[0] + r * a.cos(), center[1], center[2] + r * a.sin()]);
        }
        row += 1;
    }
    spots
}

/// Who goes where: each of `people` (where they are now) gets a place of
/// `spots`, the closest first, so nobody walks across the ring.
pub fn assign(people: &[[f64; 3]], spots: &[[f64; 3]]) -> Vec<usize> {
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (p, at) in people.iter().enumerate() {
        for (s, spot) in spots.iter().enumerate() {
            pairs.push((flat(*at, *spot), p, s));
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut place = vec![usize::MAX; people.len()];
    let mut taken = vec![false; spots.len()];
    for (_, p, s) in pairs {
        if place[p] == usize::MAX && !taken[s] {
            place[p] = s;
            taken[s] = true;
        }
    }
    place
}

/// The dance to dance by the teuf: calm at first, then each their own,
/// then a lively one. Indexes into `LIVELY` beyond `CALM`.
pub fn dance_for(teuf: u32, who: u64) -> Option<usize> {
    match teuf {
        0..30 => None,
        30..100 => Some(who as usize % 3),
        _ => Some(3 + who as usize % 6),
    }
}

fn flat(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_stop_then_come_then_dance() {
        assert_eq!(phase(100, 110, 9.0, Phase::Stop), Phase::Stop);
        assert_eq!(phase(100, 100 + STOP, 9.0, Phase::Stop), Phase::Come);
        assert_eq!(phase(100, 200, 5.0, Phase::Come), Phase::Come);
        assert_eq!(phase(100, 200, 0.6, Phase::Come), Phase::Dance);
        // Stuck on the way: they dance where they are.
        assert_eq!(
            phase(100, 100 + STOP + COME_AT_MOST + 1, 5.0, Phase::Come),
            Phase::Dance
        );
        // Once dancing, they keep dancing, even pushed away.
        assert_eq!(phase(100, 300, 4.0, Phase::Dance), Phase::Dance);
    }

    #[test]
    fn the_ring_keeps_its_distance_and_room() {
        let center = [10.0, 64.0, -3.0];
        for n in [1, 5, 17, 40] {
            let spots = ring(center, n, 0.3);
            assert_eq!(spots.len(), n);
            for (i, a) in spots.iter().enumerate() {
                assert!(flat(*a, center) >= RING - 1e-9);
                assert_eq!(a[1], 64.0);
                for b in &spots[i + 1..] {
                    assert!(flat(*a, *b) > 1.0, "{n}: too close");
                }
            }
        }
        // A few stand in the first row.
        assert!(
            ring(center, 8, 0.0)
                .iter()
                .all(|s| (flat(*s, center) - RING).abs() < 1e-9)
        );
    }

    #[test]
    fn each_goes_to_the_place_on_their_side() {
        let center = [0.0, 0.0, 0.0];
        let spots = ring(center, 2, 0.0);
        // One east, one west: each keeps their side.
        let people = [[-20.0, 0.0, 0.0], [20.0, 0.0, 0.0]];
        let place = assign(&people, &spots);
        assert!(spots[place[0]][0] < 0.0 && spots[place[1]][0] > 0.0);
        let many = assign(&[[1.0, 0.0, 0.0]; 5], &spots);
        assert_eq!(many.iter().filter(|&&p| p != usize::MAX).count(), 2);
    }

    #[test]
    fn they_come_from_farther_for_a_hotter_teuf() {
        assert!(reach(0) >= 16.0);
        assert!(reach(100) > reach(20));
        assert_eq!(reach(1000), reach(150));
        assert!(wakes(50) > wakes(0));
        assert_eq!(dance_for(10, 4), None);
        assert!(dance_for(50, 4).unwrap() < 3);
        assert!(dance_for(200, 4).unwrap() >= 3);
    }
}
