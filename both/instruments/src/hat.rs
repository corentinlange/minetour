//! The hat (`instruments:hat`): passed round the audience, a right click on
//! one of them asks for bottle caps, once for each player and each of them.
//! Held out long enough in the same place ([`Wait`]), it brings someone with
//! a cap.
use crate::crowd::Purse;

pub const ITEM: &str = "instruments:hat";
/// Whoever passes the hat, or their band, played this lately, in ticks.
pub const LATELY: i64 = 60 * 20;

/// Whoever holds the hat out stays within this many blocks of where they
/// started.
pub const STILL: f64 = 4.0;

/// Someone who holds the hat out, standing there.
#[derive(Clone, Copy, Debug)]
pub struct Wait {
    at: [f64; 3],
    /// When someone comes.
    pub next: i64,
}

impl Wait {
    /// From `now`, at `at`: `mean` seconds, give or take a third of them,
    /// with `roll` (0 to 1).
    pub fn new(at: [f64; 3], now: i64, mean: u32, roll: f64) -> Self {
        let ticks = f64::from(mean) * 20.0 * (2.0 + 2.0 * roll) / 3.0;
        Self {
            at,
            next: now + ticks as i64,
        }
    }

    pub fn still(&self, at: [f64; 3]) -> bool {
        (at[0] - self.at[0]).hypot(at[2] - self.at[2]) <= STILL
    }
}

/// What asking one of the audience gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Already asked by this player.
    Already,
    /// Nobody played lately: it doesn't count as asking.
    PlayFirst,
    /// Nothing, also for a player who had their caps of the hour.
    No,
    /// This many caps.
    Caps(u32),
}

/// A last note: whose, when, where.
#[derive(Clone, Copy, Debug)]
pub struct Heard<L> {
    pub player: u128,
    pub at_tick: i64,
    pub level: L,
    pub at: [f64; 3],
}

/// Whether `player`, or someone within `group_distance` of `at` (their band),
/// played in the last `LATELY` ticks.
pub fn played_lately<'a, L: PartialEq + 'a>(
    heard: impl IntoIterator<Item = &'a Heard<L>>,
    player: u128,
    level: &L,
    at: [f64; 3],
    group_distance: f64,
    now: i64,
) -> bool {
    heard.into_iter().any(|h| {
        let near = h.level == *level && (h.at[0] - at[0]).hypot(h.at[2] - at[2]) <= group_distance;
        now - h.at_tick <= LATELY && (h.player == player || near)
    })
}

/// The caps drawn with `roll` (0 to 1): two with a chance of `two`, one with
/// a chance of `one`, else none.
pub fn draw(roll: f64, one: f64, two: f64) -> u32 {
    if roll < two {
        2
    } else if roll < two + one {
        1
    } else {
        0
    }
}

/// `player` asks someone who was already asked by `asked`. The caps given
/// are counted in their `purse`, under `max` an hour.
#[allow(clippy::too_many_arguments)]
pub fn ask(
    asked: &mut Vec<u128>,
    player: u128,
    played: bool,
    purse: &mut Purse,
    max: u32,
    now: i64,
    (one, two): (f64, f64),
    roll: f64,
) -> Answer {
    if asked.contains(&player) {
        return Answer::Already;
    }
    if !played {
        return Answer::PlayFirst;
    }
    asked.push(player);
    let caps = (0..draw(roll, one, two))
        .filter(|_| purse.take(now, max))
        .count() as u32;
    if caps == 0 {
        Answer::No
    } else {
        Answer::Caps(caps)
    }
}

const ONE: [&str; 6] = [
    "Tiens, une capsule. Ne dépense pas tout au même endroit.",
    "Allez, une capsule. C'est ma tournée, mais en petit.",
    "Prends celle-là, elle me faisait un trou dans la poche.",
    "Bravo ! Une capsule, encore tiède de ma dernière Kro.",
    "Pour le solo. Enfin, je crois que c'était un solo.",
    "Une capsule. Tu diras à ta mère que tu as un métier.",
];
const TWO: [&str; 6] = [
    "Deux capsules ! Ne le dis à personne, ils en voudraient aussi.",
    "Tiens, deux ! J'ai pleuré pendant le refrain.",
    "Deux capsules. Achète-toi un accordeur, et garde la monnaie.",
    "Allez, deux : une pour la musique, une pour le courage.",
    "Deux d'un coup ! Je ne sais pas ce qui me prend.",
    "Voilà deux capsules. Maintenant on est presque mécènes.",
];
const NO: [&str; 7] = [
    "Ah, désolé, j'ai laissé mes capsules dans l'autre pantalon.",
    "Je paie en applaudissements. Clap. Clap. Voilà.",
    "Moi je suis venu pour le chien, pas pour la fanfare.",
    "Tu prends la carte ? Non ? Dommage.",
    "J'ai déjà donné à un trombone ce matin.",
    "Joli chapeau ! Il te va bien, vide aussi.",
    "Mes capsules et moi, on a une relation très fusionnelle.",
];
/// Said by someone who comes by with a cap.
const ALMS: [&str; 6] = [
    "Tenez, mon brave. Ça ira mieux demain.",
    "Une capsule pour le chapeau. Il a l'air d'avoir faim.",
    "Je passais, j'ai vu le chapeau, j'ai craqué.",
    "Tiens, pour t'acheter un pain au chocolat. Enfin, un bout.",
    "Courage ! Moi aussi, j'ai fait le conservatoire.",
    "Une capsule contre la promesse de ne pas jouer de flûte.",
];
const ALREADY: [&str; 1] = ["Tu m'as déjà demandé !"];
const PLAY_FIRST: [&str; 3] = [
    "Joue d'abord quelque chose !",
    "Le chapeau avant la musique ? Joue d'abord !",
    "Je ne paie pas le silence. Joue d'abord quelque chose !",
];

pub fn alms(roll: u64) -> &'static str {
    ALMS[(roll % ALMS.len() as u64) as usize]
}

/// What they say for `answer`, picked with `roll`.
pub fn line(answer: Answer, roll: u64) -> &'static str {
    let lines: &[&str] = match answer {
        Answer::Already => &ALREADY,
        Answer::PlayFirst => &PLAY_FIRST,
        Answer::No => &NO,
        Answer::Caps(1) => &ONE,
        Answer::Caps(_) => &TWO,
    };
    lines[(roll % lines.len() as u64) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_in_ten_one_cap_one_in_twenty_two() {
        let count = |n| {
            (0..1000)
                .filter(|i| draw((f64::from(*i) + 0.5) / 1000.0, 0.1, 0.05) == n)
                .count()
        };
        assert_eq!((count(2), count(1), count(0)), (50, 100, 850));
        assert_eq!(draw(0.999, 1.0, 0.0), 1);
        assert_eq!(draw(0.999, 0.0, 1.0), 2);
        assert_eq!(draw(0.0, 0.0, 0.0), 0);
    }

    #[test]
    fn each_player_asks_each_person_once() {
        let mut purse = Purse::default();
        let mut asked = Vec::new();
        let mut ask = |player, played, roll| {
            super::ask(
                &mut asked,
                player,
                played,
                &mut purse,
                60,
                0,
                (0.1, 0.05),
                roll,
            )
        };
        assert_eq!(ask(1, false, 0.0), Answer::PlayFirst);
        assert_eq!(ask(1, true, 0.0), Answer::Caps(2));
        assert_eq!(ask(1, true, 0.0), Answer::Already);
        assert_eq!(ask(1, false, 0.0), Answer::Already);
        assert_eq!(ask(2, true, 0.9), Answer::No);
        assert_eq!(ask(2, true, 0.0), Answer::Already);
        assert_eq!(ask(3, true, 0.1), Answer::Caps(1));
    }

    #[test]
    fn no_more_than_the_hourly_cap() {
        let mut purse = Purse::default();
        let mut ask = || super::ask(&mut Vec::new(), 1, true, &mut purse, 3, 0, (0.0, 1.0), 0.5);
        assert_eq!(ask(), Answer::Caps(2));
        assert_eq!(ask(), Answer::Caps(1));
        assert_eq!(ask(), Answer::No);
    }

    #[test]
    fn someone_of_the_band_played_in_the_last_minute() {
        let heard = [Heard {
            player: 1,
            at_tick: 100,
            level: 0,
            at: [0.0; 3],
        }];
        let lately =
            |player, level, x, now| played_lately(&heard, player, &level, [x, 0.0, 0.0], 16.0, now);
        assert!(lately(1, 0, 100.0, 100 + LATELY));
        assert!(!lately(1, 0, 0.0, 101 + LATELY));
        assert!(lately(2, 0, 10.0, 200));
        assert!(!lately(2, 0, 20.0, 200));
        assert!(!lately(2, 1, 0.0, 200));
    }

    #[test]
    fn a_hat_held_out_waits_around_the_mean() {
        let at = [10.5, 64.0, -3.5];
        assert_eq!(Wait::new(at, 100, 240, 0.0).next, 100 + 3200);
        assert_eq!(Wait::new(at, 100, 240, 0.5).next, 100 + 4800);
        let wait = Wait::new(at, 0, 240, 1.0);
        assert!(wait.still([13.5, 70.0, -3.5]));
        assert!(!wait.still([13.5, 64.0, -7.5]));
    }

    #[test]
    fn six_lines_for_each_draw() {
        for answer in [Answer::No, Answer::Caps(1), Answer::Caps(2)] {
            let mut lines: Vec<&str> = (0..100).map(|n| line(answer, n)).collect();
            lines.sort();
            lines.dedup();
            assert!(lines.len() >= 6, "{answer:?}");
        }
    }
}
