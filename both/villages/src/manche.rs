//! A place "manchée": every concert played in a village or a town adds,
//! for each player playing in it, the concert's highest teuf (`PEAK` at
//! most) to that player's total there. At `GOAL` the place is theirs for
//! good. Pure; the server keeps the ledger in the world's folder (`FILE`).
use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex, MutexGuard};

/// The teuf a place asks of a player, and the most a concert brings.
pub const GOAL: u32 = 500;
pub const PEAK: u32 = 100;
/// Where the ledger is kept, in the world's folder.
pub const FILE: &str = "villages/manche.txt";

static LEDGER: LazyLock<Mutex<Ledger>> = LazyLock::new(Default::default);

/// Apart from the villages: the screens' board reads it too.
pub fn ledger() -> MutexGuard<'static, Ledger> {
    LEDGER.lock().unwrap_or_else(|e| e.into_inner())
}

/// A place: its world, and the middle of its square.
pub type Place = (String, [i32; 3]);

/// Someone playing a tune in a band, in a place, now.
#[derive(Clone, Debug)]
pub struct Busker {
    pub player: u128,
    pub name: String,
    pub band: u32,
    pub place: Place,
    pub place_name: String,
    pub teuf: u32,
}

/// A concert going on, as one of its players sees it.
#[derive(Clone, Debug)]
struct Concert {
    band: u32,
    place: Place,
    peak: u32,
}

/// A player's place, made theirs just now.
#[derive(Clone, Debug, PartialEq)]
pub struct Manched {
    pub player: u128,
    pub name: String,
    pub place: Place,
    pub place_name: String,
}

#[derive(Default)]
pub struct Ledger {
    /// Each place's name, and each player's total there.
    places: BTreeMap<Place, (String, BTreeMap<u128, u32>)>,
    /// The players' names, for the board.
    names: BTreeMap<u128, String>,
    concerts: HashMap<u128, Concert>,
    /// Changed since it was last written.
    pub dirty: bool,
}

impl Ledger {
    /// Once a second, everyone playing in a band in a place. A concert is
    /// over for a player who stopped, plays in another band or left the
    /// place: its peak counts then.
    pub fn hear(&mut self, buskers: &[Busker]) -> Vec<Manched> {
        for b in buskers {
            self.names.insert(b.player, b.name.clone());
            self.places
                .entry(b.place.clone())
                .or_insert_with(|| (b.place_name.clone(), BTreeMap::new()));
        }
        let over: Vec<u128> = self
            .concerts
            .iter()
            .filter(|(player, c)| {
                !buskers
                    .iter()
                    .any(|b| b.player == **player && b.band == c.band && b.place == c.place)
            })
            .map(|(player, _)| *player)
            .collect();
        let mut done = Vec::new();
        for player in over {
            if let Some(c) = self.concerts.remove(&player) {
                done.extend(self.add(player, &c.place, c.peak));
            }
        }
        for b in buskers {
            let c = self.concerts.entry(b.player).or_insert_with(|| Concert {
                band: b.band,
                place: b.place.clone(),
                peak: 0,
            });
            c.peak = c.peak.max(b.teuf.min(PEAK));
        }
        done
    }

    /// Every concert counted as it stands: the server stops.
    pub fn close(&mut self) -> Vec<Manched> {
        let all: Vec<(u128, Concert)> = self.concerts.drain().collect();
        all.into_iter()
            .filter_map(|(player, c)| self.add(player, &c.place, c.peak))
            .collect()
    }

    /// A concert's peak to a player's total; the place when it makes it theirs.
    fn add(&mut self, player: u128, place: &Place, peak: u32) -> Option<Manched> {
        if peak == 0 {
            return None;
        }
        let (place_name, totals) = self.places.get_mut(place)?;
        let total = totals.entry(player).or_default();
        let before = *total;
        *total = total.saturating_add(peak);
        self.dirty = true;
        (before < GOAL && *total >= GOAL).then(|| Manched {
            player,
            name: self.names.get(&player).cloned().unwrap_or_default(),
            place: place.clone(),
            place_name: place_name.clone(),
        })
    }

    pub fn total(&self, place: &Place, player: u128) -> u32 {
        self.places
            .get(place)
            .and_then(|(_, t)| t.get(&player))
            .copied()
            .unwrap_or(0)
    }

    pub fn manched(&self, place: &Place, player: u128) -> bool {
        self.total(place, player) >= GOAL
    }

    /// How many places each player has manchées: (name, count), those
    /// with none left out.
    pub fn board(&self) -> Vec<(String, u64)> {
        let mut counts: BTreeMap<u128, u64> = BTreeMap::new();
        for (_, totals) in self.places.values() {
            for (player, total) in totals {
                if *total >= GOAL {
                    *counts.entry(*player).or_default() += 1;
                }
            }
        }
        counts
            .into_iter()
            .map(|(p, n)| (self.names.get(&p).cloned().unwrap_or_default(), n))
            .collect()
    }

    /// A line for each player and place: world, square, player, total,
    /// player's name, place's name.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for ((dimension, [x, y, z]), (place_name, totals)) in &self.places {
            for (player, total) in totals {
                let name = self.names.get(player).map_or("?", String::as_str);
                out.push_str(&format!(
                    "{dimension} {x} {y} {z} {player:032x} {total} {name} {place_name}\n"
                ));
            }
        }
        out
    }

    /// The ledger written by `to_text`; lines it can't read are left out.
    pub fn from_text(text: &str) -> Ledger {
        let mut ledger = Ledger::default();
        for line in text.lines() {
            let w: Vec<&str> = line.splitn(8, ' ').collect();
            let [dimension, x, y, z, player, total, name, place_name] = w[..] else {
                continue;
            };
            let (Ok(x), Ok(y), Ok(z), Ok(player), Ok(total)) = (
                x.parse(),
                y.parse(),
                z.parse(),
                u128::from_str_radix(player, 16),
                total.parse::<u32>(),
            ) else {
                continue;
            };
            ledger.names.insert(player, name.to_owned());
            let (_, totals) = ledger
                .places
                .entry((dimension.to_owned(), [x, y, z]))
                .or_insert_with(|| (place_name.to_owned(), BTreeMap::new()));
            totals.insert(player, total);
        }
        ledger
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(x: i32) -> Place {
        ("minecraft:overworld".into(), [x, 70, -40])
    }

    fn busker(player: u128, band: u32, x: i32, teuf: u32) -> Busker {
        Busker {
            player,
            name: format!("joueur{player}"),
            band,
            place: place(x),
            place_name: format!("Roquebrune-{x}"),
            teuf,
        }
    }

    /// A tune whose teuf rises to `teuf`, then silence.
    fn concert(l: &mut Ledger, players: &[u128], band: u32, x: i32, teuf: u32) -> Vec<Manched> {
        for t in [teuf / 3, teuf, teuf / 2] {
            let now: Vec<Busker> = players.iter().map(|p| busker(*p, band, x, t)).collect();
            assert!(l.hear(&now).is_empty());
        }
        l.hear(&[])
    }

    #[test]
    fn five_concerts_at_100_make_a_place_yours() {
        let mut l = Ledger::default();
        for band in 0..4 {
            assert!(concert(&mut l, &[1, 2], band, 0, 140).is_empty());
        }
        // Each counts its peak, 100 at most, for each of its players.
        assert_eq!(l.total(&place(0), 1), 400);
        assert_eq!(l.total(&place(0), 2), 400);
        let done = concert(&mut l, &[1, 2], 9, 0, 100);
        assert_eq!(done.len(), 2);
        assert_eq!(done[0].place_name, "Roquebrune-0");
        assert!(l.manched(&place(0), 1));
        // Once: more teuf there makes nothing new.
        assert!(concert(&mut l, &[1], 10, 0, 100).is_empty());
        assert_eq!(l.total(&place(0), 1), 600);
        // Elsewhere, it starts again.
        assert!(!l.manched(&place(800), 1));
        assert_eq!(
            l.board(),
            vec![("joueur1".into(), 1), ("joueur2".into(), 1)]
        );
    }

    #[test]
    fn a_new_tune_or_another_place_is_another_concert() {
        let mut l = Ledger::default();
        l.hear(&[busker(1, 3, 0, 80)]);
        // The next tune: the first counts.
        l.hear(&[busker(1, 4, 0, 30)]);
        assert_eq!(l.total(&place(0), 1), 80);
        // Walking out to another place, still playing.
        l.hear(&[busker(1, 4, 900, 50)]);
        assert_eq!(l.total(&place(0), 1), 110);
        l.close();
        assert_eq!(l.total(&place(900), 1), 50);
        // Free play and silence bring nothing.
        l.hear(&[busker(1, 5, 0, 0)]);
        l.hear(&[]);
        assert_eq!(l.total(&place(0), 1), 110);
    }

    #[test]
    fn the_ledger_comes_back_from_its_file() {
        let mut l = Ledger::default();
        concert(&mut l, &[u128::MAX - 3, 7], 1, 0, 100);
        concert(&mut l, &[7], 2, -500, 60);
        let text = l.to_text();
        let back = Ledger::from_text(&format!("{text}une ligne de trop\n"));
        assert_eq!(back.to_text(), text);
        assert_eq!(back.total(&place(-500), 7), 60);
        assert_eq!(back.total(&place(0), u128::MAX - 3), 100);
    }
}
