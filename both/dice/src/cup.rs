//! What the cup and the dice items keep, in their `minecraft:custom_data`.
use crate::colors::Paint;
use mod_api::{Compound, Tag};

/// The most dice a cup holds.
pub const CAPACITY: usize = 5;

/// A die item: its two colours.
pub fn die_data(paint: Paint) -> Compound {
    Compound::from([
        ("back".into(), Tag::Byte(paint.back as i8)),
        ("pips".into(), Tag::Byte(paint.pips as i8)),
    ])
}

fn byte(data: &Compound, key: &str) -> Option<u8> {
    match data.get(&key.into()) {
        Some(Tag::Byte(n)) => u8::try_from(*n).ok(),
        _ => None,
    }
}

/// The colours a die item keeps; plain when it keeps none.
pub fn die_paint(data: Option<&Compound>) -> Paint {
    match data {
        Some(d) => Paint::checked(
            byte(d, "back").unwrap_or(u8::MAX),
            byte(d, "pips").unwrap_or(u8::MAX),
        ),
        None => Paint::default(),
    }
}

/// A cup's dice, in the order they went in.
pub fn dice(data: Option<&Compound>) -> Vec<Paint> {
    let Some(Tag::ByteArray(bytes)) = data.and_then(|d| d.get(&"dice".into())) else {
        return Vec::new();
    };
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .take(CAPACITY)
        .map(|[back, pips]| Paint::checked(*back, *pips))
        .collect()
}

/// The data of a cup holding `dice` (the first `CAPACITY`).
pub fn cup_data(dice: &[Paint]) -> Compound {
    let bytes = dice
        .iter()
        .take(CAPACITY)
        .flat_map(|p| [p.back, p.pips])
        .collect();
    Compound::from([("dice".into(), Tag::ByteArray(bytes))])
}

/// Puts `die` in the cup's dice; false when it is full.
pub fn add(dice: &mut Vec<Paint>, die: Paint) -> bool {
    if dice.len() >= CAPACITY {
        return false;
    }
    dice.push(die);
    true
}

/// The last die that went in.
pub fn take_last(dice: &mut Vec<Paint>) -> Option<Paint> {
    dice.pop()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_die_keeps_its_colours() {
        let p = Paint { back: 14, pips: 4 };
        assert_eq!(die_paint(Some(&die_data(p))), p);
        assert_eq!(die_paint(None), Paint::default());
        assert_eq!(die_paint(Some(&Compound::default())), Paint::default());
    }

    #[test]
    fn a_cup_keeps_its_dice_in_order_up_to_five() {
        let mut inside = Vec::new();
        for n in 0..CAPACITY as u8 {
            assert!(add(
                &mut inside,
                Paint {
                    back: n,
                    pips: 15 - n
                }
            ));
        }
        assert!(!add(&mut inside, Paint::default()), "five is the most");
        let data = cup_data(&inside);
        assert_eq!(dice(Some(&data)), inside);
        let last = take_last(&mut inside).unwrap();
        assert_eq!(last, Paint { back: 4, pips: 11 });
        assert_eq!(inside.len(), 4);
    }

    #[test]
    fn a_bad_cup_is_read_as_far_as_it_goes() {
        let long = Compound::from([("dice".into(), Tag::ByteArray(vec![1; 40]))]);
        assert_eq!(dice(Some(&long)).len(), CAPACITY);
        let odd = Compound::from([("dice".into(), Tag::ByteArray(vec![1, 2, 3]))]);
        assert_eq!(dice(Some(&odd)), vec![Paint { back: 1, pips: 2 }]);
        assert!(dice(None).is_empty());
        let wrong = Compound::from([("dice".into(), Tag::Byte(3))]);
        assert!(dice(Some(&wrong)).is_empty());
    }
}
