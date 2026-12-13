//! A cracked screen. A player hit by something (a mob, another player, an
//! arrow) with a phone in a hand may crack its glass: the phone becomes
//! `smartphone:phone_cracked`, still the same phone (everything on it is
//! the player's, kept by the server), until a glass pane at a crafting table
//! mends it. Cracked, its screen shows the cracks over everything, and each
//! press of a button or a key does nothing half of the time: the screen
//! flickers and a dead click sounds. Escape, Backspace and Delete always
//! work, and so do the right click back and the key that puts the phone
//! away: no one is ever stuck.
use crate::ui::{Paint, Rect, Widget};
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::time::Instant;

/// One hit in this many cracks the screen, in percent.
pub const CRACK_CHANCE: u32 = 10;
/// One press in this many does nothing on a cracked screen, in percent.
pub const DEAD_CHANCE: u32 = 50;
/// The sound of the glass breaking, and of a press that does nothing.
pub const BREAK_SOUND: &str = "minecraft:block.glass.break";
pub const DEAD_SOUND: &str = "minecraft:block.dispenser.fail";
/// How long the screen flickers after a dead press, in seconds.
pub const GLITCH: f32 = 0.18;

/// A number drawn at random, 0 to 99.
pub fn roll() -> u32 {
    (RandomState::new().hash_one(Instant::now()) % 100) as u32
}

/// Whether a hit that drew `roll` (0 to 99) cracks the screen.
pub fn cracks(roll: u32) -> bool {
    roll < CRACK_CHANCE
}

/// Whether a press that drew `roll` does nothing on a cracked screen.
pub fn dead(roll: u32) -> bool {
    roll < DEAD_CHANCE
}

/// The keys a cracked screen may miss: the ones that do something (send,
/// move, page). Escape, Backspace and Delete always work: leaving and
/// erasing; typed letters go through [`dead`] one by one.
pub fn may_miss(key: &str) -> bool {
    matches!(
        key,
        "key.keyboard.enter"
            | "key.keyboard.keypad.enter"
            | "key.keyboard.left"
            | "key.keyboard.right"
            | "key.keyboard.up"
            | "key.keyboard.down"
            | "key.keyboard.home"
            | "key.keyboard.end"
    )
}

/// Of the hands holding a phone, intact (main, off), the one that cracks:
/// the main hand first.
pub fn hand(intact: [bool; 2]) -> Option<usize> {
    intact.iter().position(|i| *i)
}

/// The cracks, in fractions of the screen: lines from where the blow
/// landed, a little above the middle.
const LINES: [&[[f32; 2]]; 6] = [
    &[
        [0.62, 0.38],
        [0.45, 0.30],
        [0.30, 0.27],
        [0.12, 0.18],
        [0.0, 0.16],
    ],
    &[[0.62, 0.38], [0.74, 0.24], [0.80, 0.12], [0.92, 0.0]],
    &[[0.62, 0.38], [0.78, 0.46], [0.88, 0.58], [1.0, 0.63]],
    &[
        [0.62, 0.38],
        [0.52, 0.52],
        [0.44, 0.68],
        [0.30, 0.82],
        [0.22, 1.0],
    ],
    &[[0.52, 0.52], [0.66, 0.66], [0.72, 0.80]],
    &[[0.30, 0.27], [0.28, 0.40], [0.14, 0.48]],
];

/// The cracks over `screen`, a pixel at a time along each line: light
/// glass, a darker pixel beside it.
pub fn lines(screen: Rect) -> Vec<Widget> {
    let [x0, y0, w, h] = screen;
    let mut out = Vec::new();
    for line in LINES {
        for pair in line.windows(2) {
            let [a, b] = [pair[0], pair[1]].map(|p| [x0 + p[0] * w, y0 + p[1] * h]);
            let steps = (b[0] - a[0]).abs().max((b[1] - a[1]).abs()).ceil().max(1.0) as usize;
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let x = (a[0] + (b[0] - a[0]) * t).floor().clamp(x0, x0 + w - 2.0);
                let y = (a[1] + (b[1] - a[1]) * t).floor().clamp(y0, y0 + h - 1.0);
                out.push(fill([x + 1.0, y, 1.0, 1.0], 0x70_000000));
                out.push(fill([x, y, 1.0, 1.0], 0xd0_eef4ff));
            }
        }
    }
    out
}

/// The screen flickering, `t` seconds after a dead press: a light veil
/// and a few bands jumping across it.
pub fn glitch(screen: Rect, t: f32) -> Vec<(Rect, u32)> {
    if !(0.0..GLITCH).contains(&t) {
        return Vec::new();
    }
    let [x, y, w, h] = screen;
    let frame = (t * 60.0) as u32;
    let mut out = vec![(screen, 0x30_ffffff)];
    for n in 0..3u32 {
        let at = (frame.wrapping_mul(7919) ^ n.wrapping_mul(104_729)) % 97;
        let band = y + h * at as f32 / 97.0;
        let tall = 2.0 + (n % 2) as f32 * 3.0;
        out.push(([x, band.min(y + h - tall), w, tall], 0x90_101418));
    }
    out
}

fn fill(rect: Rect, colour: u32) -> Widget {
    Widget {
        rect,
        paint: Paint::Fill(colour),
        click: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hit_cracks_one_time_in_ten() {
        let cracked = (0..100).filter(|r| cracks(*r)).count();
        assert_eq!(cracked, 10);
        let dead_presses = (0..100).filter(|r| dead(*r)).count();
        assert_eq!(dead_presses, 50);
        assert!((0..50).all(|_| roll() < 100));
    }

    #[test]
    fn leaving_and_erasing_always_work() {
        for key in [
            "key.keyboard.escape",
            "key.keyboard.backspace",
            "key.keyboard.delete",
        ] {
            assert!(!may_miss(key));
        }
        assert!(may_miss("key.keyboard.enter"));
        assert!(may_miss("key.keyboard.left"));
    }

    #[test]
    fn a_glass_pane_mends_the_same_phone() {
        // A vanilla transmute: the result keeps the cracked phone's
        // components (its name...); the rest is the player's, on the server.
        let recipe = include_str!("../data/smartphone/recipe/repair.json");
        for line in [
            r#""type": "minecraft:crafting_transmute""#,
            r#""input": "smartphone:phone_cracked""#,
            r#""material": "minecraft:glass_pane""#,
            r#""id": "smartphone:smartphone""#,
        ] {
            assert!(recipe.contains(line), "{line}");
        }
    }

    #[test]
    fn the_main_hand_cracks_first() {
        assert_eq!(hand([true, true]), Some(0));
        assert_eq!(hand([false, true]), Some(1));
        assert_eq!(hand([false, false]), None);
    }

    #[test]
    fn the_cracks_stay_on_the_screen_and_click_nothing() {
        let screen = [10.0, 20.0, 100.0, 200.0];
        let cracks = lines(screen);
        assert!(cracks.len() > 300);
        for w in &cracks {
            let [x, y, cw, ch] = w.rect;
            assert!(x >= 10.0 && y >= 20.0 && x + cw <= 110.0 && y + ch <= 220.0);
            assert!(w.click.is_none());
        }
    }

    #[test]
    fn the_screen_flickers_a_moment() {
        let screen = [0.0, 0.0, 100.0, 200.0];
        assert!(glitch(screen, 0.05).len() > 1);
        assert_ne!(glitch(screen, 0.02), glitch(screen, 0.1));
        assert!(glitch(screen, GLITCH).is_empty());
    }
}
