//! What each shopkeeper sells, read from the server's
//! `config/hub.txt` (`prices` at first), and what they say.

use crate::place::PLACES;
#[cfg(test)]
use crate::prices::PRICES;
use std::collections::HashMap;

const CAP: &str = "instruments:bottle_cap";
/// How many times a day an offer can be taken, when its line doesn't say.
const TIMES: i32 = 64;

/// What an offer of a tune's score sells, before the tune's id.
const SCORE: &str = "partition:";
/// The tunes with no offer of their own.
pub const ANY_TUNE: &str = "tout";

/// The holding cell's name among the places.
const CELL: &str = "cellule";

/// Where a shopkeeper stands in the structure, and the way they look.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub who: &'static str,
    pub at: [i32; 3],
    pub yaw: f32,
}

/// Where the shopkeepers stand.
pub fn places() -> Vec<Place> {
    spots().filter(|p| p.who != CELL).collect()
}

/// Where someone put in the police station's cell stands.
pub fn cell() -> Option<Place> {
    spots().find(|p| p.who == CELL)
}

fn spots() -> impl Iterator<Item = Place> {
    PLACES.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        let who = words.next()?;
        let mut number = || words.next()?.parse::<i32>().ok();
        Some(Place {
            who,
            at: [number()?, number()?, number()?],
            yaw: number()? as f32,
        })
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    pub item: String,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub who: String,
    pub price: Stack,
    pub also: Option<Stack>,
    pub sells: Stack,
    pub times: i32,
}

impl Offer {
    /// Its name in the file of what was sold.
    pub fn key(&self) -> String {
        let (price, sells) = (&self.price, &self.sells);
        format!(
            "{} {} {} {} {}",
            self.who, price.count, price.item, sells.count, sells.item
        )
    }

    /// The tune whose score it sells, or [`ANY_TUNE`].
    pub fn score(&self) -> Option<&str> {
        self.sells.item.strip_prefix(SCORE)
    }
}

fn stack(text: &str) -> Option<Stack> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let (count, item) = match words[..] {
        [item] => (1, item),
        [count, item] => (count.parse().ok()?, item),
        _ => return None,
    };
    let item = if item == "capsule" { CAP } else { item };
    ((1..=64).contains(&count) && item.contains(':')).then(|| Stack {
        item: item.to_owned(),
        count,
    })
}

fn offer(who: &str, line: &str) -> Option<Offer> {
    let (prices, sells) = line.split_once("->")?;
    let (sells, times) = match sells.rsplit_once(" x") {
        Some((sells, times)) => (sells, times.trim().parse().ok().filter(|t| *t > 0)?),
        None => (sells, TIMES),
    };
    let (price, also) = match prices.split_once('+') {
        Some((price, also)) => (price, Some(stack(also)?)),
        None => (prices, None),
    };
    let sells = match sells.trim().strip_prefix("partition ") {
        Some(tune) => Stack {
            item: format!("{SCORE}{}", tune.trim()),
            count: 1,
        },
        None => stack(sells)?,
    };
    Some(Offer {
        who: who.to_owned(),
        price: stack(price)?,
        also,
        sells,
        times,
    })
}

/// Every offer of `text`, and the lines that don't read.
pub fn read(text: &str) -> (Vec<Offer>, Vec<String>) {
    let (mut offers, mut wrong, mut who) = (Vec::new(), Vec::new(), "");
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            who = name;
        } else if let Some(offer) = offer(who, line) {
            offers.push(offer);
        } else {
            wrong.push(format!("line {}: {line}", n + 1));
        }
    }
    (offers, wrong)
}

/// What was sold on a day: the day, then a line for each offer.
pub fn write_sold(day: i64, sold: &HashMap<String, i32>) -> String {
    let mut lines: Vec<String> = sold.iter().map(|(key, n)| format!("{n} {key}\n")).collect();
    lines.sort();
    format!("{day}\n{}", lines.concat())
}

pub fn read_sold(text: &str) -> (i64, HashMap<String, i32>) {
    let mut lines = text.lines();
    let day = lines.next().and_then(|l| l.parse().ok()).unwrap_or(0);
    let sold = lines.filter_map(|l| {
        let (n, key) = l.split_once(' ')?;
        Some((key.to_owned(), n.parse().ok()?))
    });
    (day, sold.collect())
}

/// Someone of the square: their name, what they call out to who comes by,
/// and what they tell their customers, one line after the other.
pub struct Keeper {
    pub who: &'static str,
    pub name: &'static str,
    pub call: &'static str,
    pub lines: [&'static str; 3],
}

/// The clerk at the bandstand, who sells nothing: they open the market mod's counter.
pub const CLERK: &str = "mairie";

pub const KEEPERS: [Keeper; 13] = [
    Keeper {
        who: CLERK,
        name: "Mireille, au kiosque",
        call: "Approche, approche ! Pour vendre ou acheter, c'est au kiosque.",
        lines: [
            "Dépose ce que tu veux vendre, fixe ton prix en capsules, et va te promener.",
            "Ton objet part pendant ton absence ? Je te garde les capsules ici.",
            "Tu peux jouer à côté, ça attire les clients. Juste ou faux, on s'en fiche.",
        ],
    },
    Keeper {
        who: "luthier",
        name: "Léonce, luthier",
        call: "Entre, entre ! Et ne touche pas au sousa, il est susceptible.",
        lines: [
            "Un cuivre, ça se choisit à l'oreille. Touches 1 à 8 pour les notes, et souffle !",
            "Touche N, tu as les morceaux. À plusieurs, vous jouez en mesure : le public adore.",
            "Poqué ? Du cuivre et une enclume, et il repart comme en quarante.",
        ],
    },
    Keeper {
        who: "telephone",
        name: "Nadia, du Combiné",
        call: "Bonjour ! Un souci d'écran ? Je ne juge pas.",
        lines: [
            "Touche P, et le monde est dans ta poche : photos, messages, appels en visio.",
            "Ramène-moi un téléphone fêlé, je te le change pour trois fois rien.",
            "Tes photos s'impriment avec du papier. Accroche-les, ça habille un mur.",
        ],
    },
    Keeper {
        who: "garagiste",
        name: "Gégé, garagiste",
        call: "Attention où tu marches, y a de l'huile !",
        lines: [
            "Touche I pour démarrer. Si ça tousse, insiste. Si ça fume, éloigne-toi.",
            "Perds pas la clé. Un double, c'est la clé et un lingot de fer.",
            "Contrôle à gauche pour le coup de boost. T'as rien entendu de ma part.",
        ],
    },
    Keeper {
        who: "cinema",
        name: "Ariane, projectionniste",
        call: "Chut... la séance va commencer.",
        lines: [
            "Un clic droit sur la télé, tu colles un lien, et tout le monde voit la même chose.",
            "Le projecteur, plus le mur est loin, plus l'image est grande. La magie du cinéma !",
            "Les écrans se collent entre eux : classement, heure, annonces, à toi de choisir.",
        ],
    },
    Keeper {
        who: "croupier",
        name: "Lazare, croupier",
        call: "Faites vos jeux... Toi, là, tu as une tête à faire un double six.",
        lines: [
            "Cinq dés dans le cornet, pas un de plus. Garde le clic appuyé pour lancer fort.",
            "Une teinture à l'établi et le dé change de couleur. Pas de chance, hélas.",
            "La maison ne triche jamais. La maison n'en a pas besoin.",
        ],
    },
    Keeper {
        who: "barman",
        name: "Marcel, patron du bar",
        call: "Approche ! Elle est fraîche, et la capsule est à toi.",
        lines: [
            "Garde tes capsules : ici, c'est la monnaie de tout le Cours.",
            "Joue un air devant du public, on te laissera des capsules en pourboire.",
            "Une bière, ça va. Trois bières, tu vas chanter. Je préviens, c'est tout.",
        ],
    },
    Keeper {
        who: "gendarme",
        name: "Brigadier Poulain",
        call: "Circulez, il n'y a rien à... Ah, bonjour.",
        lines: [
            "Une urgence ? Le 17, depuis ton téléphone. Une vraie urgence, hein.",
            "On ne frappe pas un agent. Ses collègues ont de bonnes jambes et une matraque.",
            "La Fanfareball ? Saisie lors d'un tapage. Ça attrape les fanfares, il paraît.",
        ],
    },
    Keeper {
        who: "danse",
        name: "Yolanda, prof de danse",
        call: "Et cinq, six, sept, huit ! Allez, on entre en rythme !",
        lines: [
            "Quand la fanfare chauffe, tes pieds bougent tout seuls. Laisse-toi faire.",
            "Plie les genoux ! Regarde comme on marche bien, ici.",
            "Un juke-box, trois amis, et tu as un bal.",
        ],
    },
    Keeper {
        who: "guide",
        name: "Basile, guide",
        call: "Bienvenue ! Première visite sur le Cours ?",
        lines: [
            "Cherche les bourgs, dehors : une place, un bar, des gens qui vivent à l'heure.",
            "Ne joue pas la nuit près des maisons. D'abord on râle, ensuite viennent les gendarmes.",
            "Prends une boussole et des torches. On me remercie toujours après.",
        ],
    },
    Keeper {
        who: "crieur",
        name: "Fanny, à l'antenne",
        call: "Un, deux... un, deux... Tu m'entends, là-bas ?",
        lines: [
            "Ici, on se parle pour de vrai : ta voix porte à quarante-huit blocs.",
            "Chuchote, et on ne t'entend plus qu'à vingt-quatre. Pratique pour les ragots.",
            "Vérifie ton micro avant de crier. Les voisins te diront merci.",
        ],
    },
    Keeper {
        who: "bucheron",
        name: "Colette, bûcheronne",
        call: "Attention, ça tombe ! ... Je plaisante. Entre.",
        lines: [
            "Coupe le tronc, les feuilles tombent toutes seules en une seconde ou deux.",
            "Un arbre coupé, un arbre planté. C'est la règle de la maison.",
            "Le bois, ça parle. Surtout le cerisier. Un vrai bavard.",
        ],
    },
    Keeper {
        who: "changeur",
        name: "Isidore, changeur",
        call: "Émeraudes, or, diamants... Je change tout contre de belles capsules !",
        lines: [
            "Ma caisse se remplit chaque matin. Reviens demain si elle est vide.",
            "Une capsule, c'est une capsule. Même un peu tordue.",
            "Tous les commerçants du Cours prennent mes capsules. Tous.",
        ],
    },
];

pub fn keeper(who: &str) -> Option<&'static Keeper> {
    KEEPERS.iter().find(|k| k.who == who)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyone_has_a_place_and_something_to_sell() {
        let (offers, wrong) = read(PRICES);
        assert_eq!(wrong, Vec::<String>::new());
        let places = places();
        assert_eq!(places.len(), KEEPERS.len());
        for k in &KEEPERS {
            assert!(places.iter().any(|p| p.who == k.who), "{}", k.who);
            let sells = offers.iter().any(|o| o.who == k.who);
            assert_eq!(sells, k.who != CLERK, "{}", k.who);
        }
        assert!(offers.iter().all(|o| keeper(&o.who).is_some()));
    }

    #[test]
    fn a_line_reads_as_written() {
        let (offers, wrong) = read("[a]\n4 capsule + x:b -> 2 y:c x3\n0 capsule -> y:c\nrien");
        assert_eq!(wrong.len(), 2);
        let o = &offers[0];
        assert_eq!((o.price.item.as_str(), o.price.count), (CAP, 4));
        assert_eq!(o.also.as_ref().unwrap().item, "x:b");
        assert_eq!((o.sells.count, o.times), (2, 3));
    }

    #[test]
    fn what_was_sold_is_found_again() {
        let (offers, _) = read(PRICES);
        let emerald = offers.iter().find(|o| o.price.item.ends_with("emerald"));
        let emerald = emerald.unwrap();
        assert_eq!((emerald.sells.count, emerald.times), (1, 10));
        let sold = HashMap::from([(emerald.key(), 7), (offers[0].key(), 1)]);
        assert_eq!(read_sold(&write_sold(42, &sold)), (42, sold));
        assert_eq!(read_sold(""), (0, HashMap::new()));
        let keys: std::collections::HashSet<String> = offers.iter().map(Offer::key).collect();
        assert_eq!(keys.len(), offers.len());
    }

    #[test]
    fn a_score_reads_as_its_tune() {
        let (offers, wrong) = read("[a]\n9 capsule -> partition le_lion x2\n5 capsule -> a:b");
        assert!(wrong.is_empty());
        assert_eq!((offers[0].score(), offers[0].times), (Some("le_lion"), 2));
        assert_eq!(offers[1].score(), None);
        let (offers, _) = read(PRICES);
        assert!(offers.iter().any(|o| o.score() == Some(ANY_TUNE)));
    }

    /// Changing back and forth never makes caps out of nothing.
    #[test]
    fn the_changer_makes_no_money_machine() {
        let (offers, _) = read(PRICES);
        for buy in offers.iter().filter(|o| o.price.item == CAP) {
            for sell in offers.iter().filter(|o| o.sells.item == CAP) {
                if sell.price.item == buy.sells.item {
                    let spent = buy.price.count * sell.price.count;
                    let earned = sell.sells.count * buy.sells.count;
                    assert!(spent >= earned, "{buy:?} {sell:?}");
                }
            }
        }
    }
}
