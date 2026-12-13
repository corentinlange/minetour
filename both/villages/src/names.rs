//! People's names: common French first names and family names.
use crate::rng::Rng;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_two_words_and_repeat_with_the_seed() {
        let a = name(&mut Rng::new(3));
        assert_eq!(a, name(&mut Rng::new(3)));
        assert!(a.contains(' '));
    }
}
