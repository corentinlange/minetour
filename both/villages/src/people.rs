//! Who lives in a village, from its plan: one person per bed at home, a
//! family name per house, and who works where. Pure and deterministic:
//! the same village has the same people every time it is loaded.
use crate::names;
use crate::plan::{Kind, Plan};
use crate::rng::{self, Rng};

/// Houses are this full, in shares of their beds.
pub const OCCUPIED: f64 = 0.85;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    None,
    /// Behind the counter of the bar at this building.
    Bar(usize),
    Shop(usize),
    /// At the station (None: the village has none, the square is the beat).
    Police(Option<usize>),
    Field(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Resident {
    pub name: String,
    /// The building they live in, and their bed among the plan's.
    pub home: usize,
    pub bed: usize,
    pub job: Job,
    /// Up late: 0 to 1, the highest go to bed last and stay at the bar.
    pub night_owl: f64,
    /// Likes company: 0 to 1, the highest go to the square more.
    pub sociable: f64,
    /// Of the police, keeps watch at night.
    pub night_watch: bool,
    pub seed: u64,
}

impl Resident {
    pub fn is_officer(&self) -> bool {
        matches!(self.job, Job::Police(_))
    }

    /// Where they work, when somewhere.
    pub fn workplace(&self) -> Option<usize> {
        match self.job {
            Job::Bar(b) | Job::Shop(b) | Job::Field(b) => Some(b),
            Job::Police(b) => b,
            Job::None => None,
        }
    }
}

/// Everyone of the village of `plan`.
pub fn residents(plan: &Plan) -> Vec<Resident> {
    let mut rng = Rng::new(rng::hash(&[plan.seed, 0x7065_6F70]));
    let beds = plan.beds();
    let mut out = Vec::new();
    for (home, b) in plan.buildings.iter().enumerate() {
        if !b.kind.is_home() {
            continue;
        }
        let family = names::family(&mut rng);
        let mut first_in = true;
        for (bed, _) in beds.iter().enumerate().filter(|(_, (n, _, _))| *n == home) {
            // Each house has someone; the others' beds may stay free.
            if !first_in && !rng.chance(OCCUPIED) {
                continue;
            }
            first_in = false;
            let name = format!("{} {}", names::first(&mut rng), family);
            out.push(Resident {
                seed: rng::of_text(&name) ^ rng.next(),
                name,
                home,
                bed,
                job: Job::None,
                night_owl: rng.unit(),
                sociable: rng.unit(),
                night_watch: false,
            });
        }
    }
    // Jobs, to those picked in the seed's order.
    let mut order: Vec<usize> = (0..out.len()).collect();
    order.sort_by_key(|&i| rng::hash(&[out[i].seed, 0x6A6F62]));
    let mut free = order.into_iter();
    let mut hire = |job: Job, out: &mut Vec<Resident>| {
        if let Some(i) = free.next() {
            out[i].job = job;
        }
    };
    let station = plan.first(Kind::Police);
    let officers = if station.is_some() { 2 } else { 1 };
    for _ in 0..officers {
        hire(Job::Police(station), &mut out);
    }
    for (n, b) in plan.buildings.iter().enumerate() {
        match b.kind {
            Kind::Bar => {
                hire(Job::Bar(n), &mut out);
                hire(Job::Bar(n), &mut out);
            }
            // A stall each.
            Kind::Halles => {
                hire(Job::Shop(n), &mut out);
                hire(Job::Shop(n), &mut out);
            }
            Kind::Shop | Kind::Superette | Kind::Bakery => hire(Job::Shop(n), &mut out),
            Kind::Field => hire(Job::Field(n), &mut out),
            _ => {}
        }
    }
    if let Some(first) = out.iter_mut().find(|r| r.is_officer()) {
        first.night_watch = true;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::Style;

    fn plan(seed: u64, size: u8) -> Plan {
        let mut flat = |_: i32, _: i32| Some(64);
        Plan::generate(seed, size, Style::Plains, [0, 0], &mut flat).unwrap()
    }

    #[test]
    fn one_bed_each_in_their_own_home() {
        for seed in 0..20 {
            let p = plan(seed, 3);
            let people = residents(&p);
            let beds = p.beds();
            let mut used: Vec<usize> = people.iter().map(|r| r.bed).collect();
            used.sort();
            used.dedup();
            assert_eq!(used.len(), people.len(), "two in a bed");
            for r in &people {
                assert_eq!(beds[r.bed].0, r.home);
                assert!(matches!(
                    p.buildings[r.home].kind,
                    Kind::House | Kind::BigHouse
                ));
            }
            // Every house has someone.
            for (n, b) in p.buildings.iter().enumerate() {
                if matches!(b.kind, Kind::House | Kind::BigHouse) {
                    assert!(people.iter().any(|r| r.home == n));
                }
            }
            assert!(people.len() > 20, "{}", people.len());
        }
    }

    #[test]
    fn the_bar_has_a_barman_and_the_police_a_night_watch() {
        let p = plan(4, 2);
        let people = residents(&p);
        let bar = p.first(Kind::Bar).unwrap();
        assert!(people.iter().any(|r| r.job == Job::Bar(bar)));
        let officers: Vec<_> = people.iter().filter(|r| r.is_officer()).collect();
        assert_eq!(officers.len(), 2);
        assert_eq!(officers.iter().filter(|r| r.night_watch).count(), 1);
        // A small village has a lone officer, with no station.
        let small = residents(&plan(4, 1));
        let lone: Vec<_> = small.iter().filter(|r| r.is_officer()).collect();
        assert_eq!(lone.len(), 1);
        assert_eq!(lone[0].job, Job::Police(None));
        assert_eq!(residents(&p), people);
    }

    #[test]
    fn a_town_lives_in_its_townhouses_and_works_in_its_shops() {
        let mut flat = |_: i32, _: i32| Some(64);
        let p = Plan::generate(6, 5, Style::French, [0, 0], &mut flat).unwrap();
        let people = residents(&p);
        assert!(people.len() > 150, "{}", people.len());
        let townhouse = |r: &&Resident| p.buildings[r.home].kind == Kind::Townhouse;
        assert!(people.iter().filter(townhouse).count() > 30);
        // Two barmen in every bar, two at the halles, one in each shop.
        for (n, b) in p.buildings.iter().enumerate() {
            let workers = people.iter().filter(|r| r.workplace() == Some(n)).count();
            let wanted = match b.kind {
                Kind::Bar | Kind::Halles | Kind::Police => 2,
                Kind::Shop | Kind::Superette | Kind::Bakery => 1,
                _ => 0,
            };
            assert_eq!(workers, wanted, "{b:?}");
        }
    }
}
