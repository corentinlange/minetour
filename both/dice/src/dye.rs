//! Dyeing a die in a crafting grid: where a dye sits against the die decides
//! what it colours. A dye on a **side** of the die (left or right of it) colours
//! its **body**; one **above or below** colours its **pips**. A die keeps the
//! colour nothing touches. Pure: the server reads the grid into cells.
use crate::colors::Paint;

/// What is in a slot of the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Empty,
    /// A die, with its colours.
    Die(Paint),
    /// A dye, 0 to 15.
    Dye(u8),
    /// Anything else.
    Other,
}

/// What a grid `width` slots wide makes of a die and its dyes: the die's new
/// colours. None when the grid is not a dyeing: not one die, no dye, something
/// else in it, a dye not touching the die (diagonally or further), or the
/// dyes on the sides (or above and below) of different colours.
pub fn plan(cells: &[Slot], width: usize) -> Option<Paint> {
    if width == 0 {
        return None;
    }
    let mut die = None;
    for (i, cell) in cells.iter().enumerate() {
        match cell {
            Slot::Die(paint) if die.is_none() => die = Some((i, *paint)),
            Slot::Die(_) | Slot::Other => return None,
            _ => {}
        }
    }
    let (at, mut paint) = die?;
    let (row, col) = ((at / width) as i64, (at % width) as i64);
    let (mut body, mut pips): (Option<u8>, Option<u8>) = (None, None);
    let mut dyes = 0;
    for (i, cell) in cells.iter().enumerate() {
        let Slot::Dye(dye) = cell else {
            continue;
        };
        dyes += 1;
        let (r, c) = ((i / width) as i64, (i % width) as i64);
        let (target, same) = match (r - row, c - col) {
            (0, 1) | (0, -1) => (&mut body, *dye),
            (1, 0) | (-1, 0) => (&mut pips, *dye),
            _ => return None,
        };
        match target {
            Some(other) if *other != same => return None,
            _ => *target = Some(same),
        }
    }
    if dyes == 0 {
        return None;
    }
    if let Some(dye) = body {
        paint.back = dye;
    }
    if let Some(dye) = pips {
        paint.pips = dye;
    }
    Some(paint)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Slot::{Dye, Empty, Other};

    const PLAIN: Paint = Paint {
        back: crate::colors::PLAIN,
        pips: crate::colors::PLAIN,
    };
    const DIE: Slot = Slot::Die(PLAIN);

    #[test]
    fn a_dye_at_the_side_colours_the_body() {
        // The table: the die in the middle, a red dye (14) to its left.
        let grid = [
            Empty,
            Empty,
            Empty,
            Dye(14),
            DIE,
            Empty,
            Empty,
            Empty,
            Empty,
        ];
        assert_eq!(
            plan(&grid, 3),
            Some(Paint {
                back: 14,
                pips: PLAIN.pips
            })
        );
        let right = [
            Empty,
            Empty,
            Empty,
            Empty,
            DIE,
            Dye(14),
            Empty,
            Empty,
            Empty,
        ];
        assert_eq!(plan(&right, 3), plan(&grid, 3));
    }

    #[test]
    fn a_dye_above_or_below_colours_the_pips() {
        let above = [Empty, Dye(4), Empty, Empty, DIE, Empty, Empty, Empty, Empty];
        assert_eq!(
            plan(&above, 3),
            Some(Paint {
                back: PLAIN.back,
                pips: 4
            })
        );
        let below = [Empty, Empty, Empty, Empty, DIE, Empty, Empty, Dye(4), Empty];
        assert_eq!(plan(&below, 3), plan(&above, 3));
    }

    #[test]
    fn both_at_once_and_the_same_dye_on_both_sides() {
        let grid = [
            Empty,
            Dye(11),
            Empty,
            Dye(14),
            DIE,
            Dye(14),
            Empty,
            Dye(11),
            Empty,
        ];
        assert_eq!(plan(&grid, 3), Some(Paint { back: 14, pips: 11 }));
        // The inventory's grid, two wide: a die and a dye beside it, and one under it.
        let small = [DIE, Dye(1), Dye(2), Empty];
        assert_eq!(plan(&small, 2), Some(Paint { back: 1, pips: 2 }));
    }

    #[test]
    fn a_painted_die_keeps_what_nothing_touches() {
        let painted = Slot::Die(Paint { back: 3, pips: 7 });
        let grid = [
            Empty,
            Empty,
            Empty,
            Empty,
            painted,
            Dye(0),
            Empty,
            Empty,
            Empty,
        ];
        assert_eq!(plan(&grid, 3), Some(Paint { back: 0, pips: 7 }));
        let grid = [
            Empty,
            Dye(0),
            Empty,
            Empty,
            painted,
            Empty,
            Empty,
            Empty,
            Empty,
        ];
        assert_eq!(plan(&grid, 3), Some(Paint { back: 3, pips: 0 }));
    }

    #[test]
    fn no_dyeing_without_a_clear_meaning() {
        // A dye on a corner: neither a side nor above or below.
        let corner = [
            Dye(14),
            Empty,
            Empty,
            Empty,
            DIE,
            Empty,
            Empty,
            Empty,
            Empty,
        ];
        assert_eq!(plan(&corner, 3), None);
        // Not touching.
        let far = [
            Empty,
            Empty,
            Empty,
            Empty,
            DIE,
            Empty,
            Empty,
            Empty,
            Dye(14),
        ];
        assert_eq!(plan(&far, 3), None);
        // Two different dyes for the same part.
        let clash = [
            Empty,
            Empty,
            Empty,
            Dye(1),
            DIE,
            Dye(2),
            Empty,
            Empty,
            Empty,
        ];
        assert_eq!(plan(&clash, 3), None);
        // No dye, two dice, no die, something else in the grid.
        assert_eq!(plan(&[Empty, DIE, Empty, Empty], 2), None);
        assert_eq!(plan(&[DIE, DIE, Dye(1), Empty], 2), None);
        assert_eq!(plan(&[Dye(1), Dye(2), Empty, Empty], 2), None);
        assert_eq!(plan(&[DIE, Dye(1), Other, Empty], 2), None);
        assert_eq!(plan(&[DIE, Dye(1)], 0), None);
    }

    #[test]
    fn the_side_is_the_same_row_and_does_not_wrap_round_the_grid() {
        // The die at the end of a row, the dye at the start of the next: not beside it.
        let grid = [Empty, Empty, DIE, Dye(5), Empty, Empty, Empty, Empty, Empty];
        assert_eq!(plan(&grid, 3), None);
    }
}
