//! People's names: common French first names and family names; places'
//! names, made of the pieces French towns are named with.
use crate::plan::Plan;
use crate::rng::{self, Rng};

const FIRST: [&str; 64] = [
    "Margaux",
    "Lucie",
    "Camille",
    "Chloé",
    "Léa",
    "Manon",
    "Inès",
    "Juliette",
    "Sarah",
    "Emma",
    "Louise",
    "Jeanne",
    "Alice",
    "Rose",
    "Zoé",
    "Anaïs",
    "Clara",
    "Pauline",
    "Élodie",
    "Nadia",
    "Fatou",
    "Agathe",
    "Mathilde",
    "Odile",
    "Yvette",
    "Simone",
    "Colette",
    "Nina",
    "Maëlle",
    "Salomé",
    "Bérénice",
    "Gisèle",
    "Lucas",
    "Hugo",
    "Louis",
    "Gabriel",
    "Arthur",
    "Jules",
    "Nathan",
    "Théo",
    "Raphaël",
    "Paul",
    "Tom",
    "Léo",
    "Victor",
    "Antoine",
    "Maxime",
    "Bastien",
    "Karim",
    "Yanis",
    "Mamadou",
    "Rémi",
    "Julien",
    "Thierry",
    "Gérard",
    "Michel",
    "Bernard",
    "Patrick",
    "Didier",
    "Jean-Luc",
    "Kevin",
    "Mathis",
    "Noé",
    "Sacha",
];

const LAST: [&str; 64] = [
    "Martin",
    "Bernard",
    "Dubois",
    "Thomas",
    "Robert",
    "Richard",
    "Petit",
    "Durand",
    "Leroy",
    "Moreau",
    "Simon",
    "Laurent",
    "Lefèvre",
    "Michel",
    "Garcia",
    "David",
    "Bertrand",
    "Roux",
    "Vincent",
    "Fournier",
    "Morel",
    "Girard",
    "André",
    "Mercier",
    "Dupont",
    "Lambert",
    "Bonnet",
    "François",
    "Martinez",
    "Legrand",
    "Garnier",
    "Faure",
    "Rousseau",
    "Blanc",
    "Guérin",
    "Muller",
    "Henry",
    "Roussel",
    "Nicolas",
    "Perrin",
    "Morin",
    "Mathieu",
    "Clément",
    "Gauthier",
    "Dumont",
    "Lopez",
    "Fontaine",
    "Chevalier",
    "Robin",
    "Masson",
    "Sanchez",
    "Gérard",
    "Nguyen",
    "Boyer",
    "Denis",
    "Lemaire",
    "Duval",
    "Joly",
    "Gautier",
    "Roger",
    "Roche",
    "Diallo",
    "Benali",
    "Le Gall",
];

/// A name from `rng`: a first name and a family name.
#[cfg(test)]
pub fn name(rng: &mut Rng) -> String {
    format!("{} {}", rng.pick(&FIRST), rng.pick(&LAST))
}

/// A family name, shared by those who live together.
pub fn family(rng: &mut Rng) -> &'static str {
    rng.pick(&LAST)
}

pub fn first(rng: &mut Rng) -> &'static str {
    rng.pick(&FIRST)
}

const STARTS: [&str; 16] = [
    "Castel", "Mont", "Roque", "Ville", "Beau", "Font", "Val", "Bel", "Puy", "Sauve", "Mira",
    "Clair", "Pierre", "Bourg", "Château", "Fleur",
];
const ENDS: [&str; 16] = [
    "franche", "fort", "brune", "lieu", "nau", "mont", "vieille", "neuve", "rouge", "sec", "vert",
    "cassel", "lac", "vallon", "pré", "sol",
];
const SAINTS: [&str; 12] = [
    "Saint-Rémy",
    "Saint-Martin",
    "Saint-Julien",
    "Saint-Paul",
    "Sainte-Croix",
    "Sainte-Maxime",
    "Saint-Gilles",
    "Sainte-Cécile",
    "Saint-Florent",
    "Saint-Cyr",
    "Saint-Didier",
    "Sainte-Marie",
];
const RIVERS: [&str; 16] = [
    "Dordogne", "Lot", "Tarn", "Garonne", "Loire", "Rhône", "Durance", "Vienne", "Corrèze", "Aude",
    "Orb", "Hérault", "Gard", "Sorgue", "Marne", "Saône",
];
const LANDS: [&str; 8] = [
    "Provence",
    "Quercy",
    "Limousin",
    "Périgord",
    "Velay",
    "Vercors",
    "Luberon",
    "Bresse",
];
const SURNAMES: [&str; 6] = [
    "la-Gaillarde",
    "les-Bains",
    "la-Romaine",
    "le-Vieux",
    "le-Château",
    "les-Pins",
];

/// A place's name: « Roquebrune », « Saint-Cyr-sur-Loire »,
/// « Castelnau-la-Gaillarde ». A town's more often has a second part.
pub fn place(rng: &mut Rng, town: bool) -> String {
    let mut name = if rng.chance(0.25) {
        rng.pick(&SAINTS).to_string()
    } else {
        let start = *rng.pick(&STARTS);
        let mut end = *rng.pick(&ENDS);
        if start.eq_ignore_ascii_case(end) {
            end = ENDS[0];
        }
        format!("{start}{end}")
    };
    if rng.chance(if town { 0.7 } else { 0.35 }) {
        let second = match rng.below(3) {
            0 => format!("sur-{}", rng.pick(&RIVERS)),
            1 => format!("en-{}", rng.pick(&LANDS)),
            _ => rng.pick(&SURNAMES).to_string(),
        };
        name = format!("{name}-{second}");
    }
    name
}

/// The name of the village of `plan`, the same each time.
pub fn of_place(plan: &Plan) -> String {
    place(
        &mut Rng::new(rng::hash(&[plan.seed, 0x6E6F6D])),
        plan.is_town(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_two_words_and_repeat_with_the_seed() {
        let a = name(&mut Rng::new(3));
        assert_eq!(a, name(&mut Rng::new(3)));
        assert!(a.contains(' '));
    }

    #[test]
    fn places_have_names_of_their_own() {
        let names: Vec<String> = (0..200).map(|s| place(&mut Rng::new(s), true)).collect();
        assert_eq!(names[7], place(&mut Rng::new(7), true));
        let mut different = names.clone();
        different.sort();
        different.dedup();
        assert!(different.len() > 150, "{}", different.len());
        for n in &names {
            assert!(n.chars().next().is_some_and(char::is_uppercase), "{n}");
            assert!(!n.contains(' ') && !n.contains("--"), "{n}");
        }
        assert!(names.iter().any(|n| n.contains("-sur-")));
        assert!(names.iter().any(|n| n.starts_with("Saint")));
    }
}
