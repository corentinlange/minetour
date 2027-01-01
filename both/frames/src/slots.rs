//! Where a client keeps what its displays show, and in what size.
//!
//! The game keeps all of a mod's own textures in one square of 1056 x 1056
//! texels, packed in rows (`create_dynamic_texture`), with 4 MiB of pixels
//! at most; a texture that finds no room is refused. Textures made and
//! freed in any sizes would soon leave no room large enough, so the mod
//! makes its textures once, in two sizes that fill the square exactly
//! ([`SLOTS`]): 2 large ones, 512 x 512, and 9 small ones, 320 x 180, one
//! per display at most. Each display that shows gets one, the nearest
//! and largest on screen the large ones; a picture or a frame goes in its
//! slot in its own size (an update in place, never a new texture). Past
//! 11 displays in view, the farthest show a dark screen until one goes.
//!
//! A video comes from the server in two sizes ([`video_sizes`]), the
//! larger only for the displays with a large slot.

use std::collections::HashMap;
use std::hash::Hash;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    Large,
    Small,
}

impl Class {
    /// The most a slot of this class holds.
    pub fn size(self) -> [u32; 2] {
        match self {
            Class::Large => [512, 512],
            Class::Small => [320, 180],
        }
    }

    /// Which of a video's sizes goes in it.
    pub fn level(self) -> u8 {
        match self {
            Class::Large => 0,
            Class::Small => 1,
        }
    }
}

/// The slots, in the order they are made (the large ones first, so they
/// find their room).
pub const SLOTS: [Class; 11] = [
    Class::Large,
    Class::Large,
    Class::Small,
    Class::Small,
    Class::Small,
    Class::Small,
    Class::Small,
    Class::Small,
    Class::Small,
    Class::Small,
    Class::Small,
];

/// A texture's name for slot `i`.
pub fn texture(i: usize) -> String {
    format!("frames:display/slot_{i}")
}

/// A display on screen no smaller than this (its longest side over its
/// distance, both in blocks) may have a large slot.
pub const LARGE_FROM: f32 = 0.25;
/// A display holding a large slot keeps it against one this much larger.
const KEEP: f32 = 1.25;

/// A display that wants a slot, and how large it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate<K> {
    pub key: K,
    /// Its longest side over its distance.
    pub apparent: f32,
}

/// Which slot each display gets: the largest on screen first, the
/// largest of those the large slots; a display keeps the slot it held
/// while it still gets one of that class. One out of sight (held, and no
/// candidate) keeps its slot until another needs it: its picture is there
/// at once when the player turns back to it. `usable` says which slots the
/// game gave room to.
pub fn assign<K: Copy + Eq + Hash + Ord>(
    candidates: &[Candidate<K>],
    held: &HashMap<K, usize>,
    usable: &[bool],
) -> HashMap<K, usize> {
    let class_of = |i: usize| SLOTS[i];
    let holds_large = |k: &K| held.get(k).is_some_and(|&i| class_of(i) == Class::Large);
    let score = |c: &Candidate<K>| {
        if holds_large(&c.key) {
            c.apparent * KEEP
        } else {
            c.apparent
        }
    };
    let mut order: Vec<&Candidate<K>> = candidates.iter().collect();
    order.sort_by(|a, b| score(b).total_cmp(&score(a)).then(a.key.cmp(&b.key)));
    let count = |class: Class| {
        (0..SLOTS.len())
            .filter(|&i| class_of(i) == class && usable.get(i) == Some(&true))
            .count()
    };
    let (large, small) = (count(Class::Large), count(Class::Small));
    let mut wanted: Vec<(K, Class)> = Vec::new();
    for c in order {
        let larges = wanted.iter().filter(|(_, k)| *k == Class::Large).count();
        let smalls = wanted.len() - larges;
        if larges < large && score(c) >= LARGE_FROM {
            wanted.push((c.key, Class::Large));
        } else if smalls < small {
            wanted.push((c.key, Class::Small));
        }
    }
    let mut given: HashMap<K, usize> = HashMap::new();
    let mut taken = vec![false; SLOTS.len()];
    for &(key, class) in &wanted {
        if let Some(&i) = held.get(&key)
            && class_of(i) == class
            && usable.get(i) == Some(&true)
        {
            given.insert(key, i);
            taken[i] = true;
        }
    }
    for &(key, class) in &wanted {
        if given.contains_key(&key) {
            continue;
        }
        let free = |i: &usize| !taken[*i] && class_of(*i) == class && usable.get(*i) == Some(&true);
        let unheld = |i: &usize| free(i) && !held.values().any(|h| h == i);
        let slots = 0..SLOTS.len();
        if let Some(i) = slots
            .clone()
            .find(unheld)
            .or_else(|| slots.clone().find(free))
        {
            given.insert(key, i);
            taken[i] = true;
        }
    }
    for (&key, &i) in held {
        if !taken[i] && !given.contains_key(&key) && usable.get(i) == Some(&true) {
            given.insert(key, i);
            taken[i] = true;
        }
    }
    given
}

/// The size of the frames of a video of `shape` (its own width and
/// height, in any unit): that shape, as many pixels as 384 x 216 at most,
/// no side past 384, in even numbers. A video shown turned keeps it: the
/// client turns the frame.
pub fn video_box(shape: [u16; 2]) -> [u32; 2] {
    let [w, h] = shape.map(|n| f64::from(n.max(1)));
    const MAX_SIDE: f64 = 384.0;
    const MAX_PIXELS: f64 = 384.0 * 216.0;
    let ratio = (w / h).clamp(1.0 / 8.0, 8.0);
    // As many pixels as allowed in this shape, then no side too long.
    let mut bw = (MAX_PIXELS * ratio).sqrt();
    let mut bh = bw / ratio;
    let longest = bw.max(bh);
    if longest > MAX_SIDE {
        bw *= MAX_SIDE / longest;
        bh *= MAX_SIDE / longest;
    }
    let even = |n: f64| ((n / 2.0).floor() as u32 * 2).max(2);
    [even(bw), even(bh)]
}

/// The sizes a video is sent in: its own, and half, within a small slot
/// (for those).
pub fn video_sizes(size: [u32; 2]) -> Vec<[u32; 2]> {
    let half = size.map(|n| (n / 2).max(1));
    vec![size, crate::picture::within(half, Class::Small.size())]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The game's room for a mod's textures, as Horizon packs it: a square
    /// of 1056 texels cut in rectangles, each image taking the smallest
    /// free one it fits with a texel more each way, cut across at its
    /// height, then along at its width.
    #[derive(Default)]
    struct Atlas(Vec<Room>);

    struct Room {
        at: [u32; 2],
        size: [u32; 2],
        cut: bool,
        free: bool,
    }

    impl Atlas {
        fn take(&mut self, size: [u32; 2]) -> Option<usize> {
            if self.0.is_empty() {
                self.room([0, 0], [1056, 1056]);
            }
            let [w, h] = size.map(|s| s + 1);
            let (mut i, room) = self
                .0
                .iter()
                .enumerate()
                .filter(|(_, r)| r.free && !r.cut && r.size[0] >= w && r.size[1] >= h)
                .min_by_key(|(_, r)| (r.size[0] * r.size[1], r.at[1], r.at[0]))?;
            let ([x, y], [width, height]) = (room.at, room.size);
            if height > h {
                self.0[i].cut = true;
                i = self.room([x, y], [width, h]);
                self.room([x, y + h], [width, height - h]);
            }
            if width > w {
                self.0[i].cut = true;
                i = self.room([x, y], [w, h]);
                self.room([x + w, y], [width - w, h]);
            }
            self.0[i].free = false;
            Some(i)
        }

        fn room(&mut self, at: [u32; 2], size: [u32; 2]) -> usize {
            self.0.push(Room {
                at,
                size,
                cut: false,
                free: true,
            });
            self.0.len() - 1
        }
    }

    #[test]
    fn every_slot_finds_room_within_the_budget() {
        let mut atlas = Atlas::default();
        for class in SLOTS {
            assert!(atlas.take(class.size()).is_some(), "{class:?}");
        }
        let pixels: u32 = SLOTS.iter().map(|c| c.size()[0] * c.size()[1]).sum();
        assert!(u64::from(pixels) * 4 <= 4 << 20, "4 MiB of pixels at most");
        // Nothing larger than a small slot is left: the square is full.
        assert!(atlas.take([320, 180]).is_none());
    }

    fn c(key: u32, apparent: f32) -> Candidate<u32> {
        Candidate { key, apparent }
    }

    fn all() -> Vec<bool> {
        vec![true; SLOTS.len()]
    }

    #[test]
    fn the_largest_on_screen_get_the_large_slots() {
        let candidates = [c(1, 0.1), c(2, 2.0), c(3, 0.5), c(4, 0.3)];
        let given = assign(&candidates, &HashMap::new(), &all());
        assert_eq!(SLOTS[given[&2]], Class::Large);
        assert_eq!(SLOTS[given[&3]], Class::Large);
        assert_eq!(SLOTS[given[&4]], Class::Small);
        // Small on screen: a small slot, even with large ones free.
        assert_eq!(SLOTS[given[&1]], Class::Small);
        let given = assign(&[c(1, 0.1)], &HashMap::new(), &all());
        assert_eq!(SLOTS[given[&1]], Class::Small);
    }

    #[test]
    fn past_eleven_the_smallest_go_without() {
        let candidates: Vec<_> = (0..15).map(|k| c(k, 1.0 / (k as f32 + 1.0))).collect();
        let given = assign(&candidates, &HashMap::new(), &all());
        assert_eq!(given.len(), 11);
        for k in 11..15 {
            assert!(!given.contains_key(&k));
        }
        let mut slots: Vec<usize> = given.values().copied().collect();
        slots.sort();
        slots.dedup();
        assert_eq!(slots.len(), 11, "one display a slot");
    }

    #[test]
    fn a_display_keeps_its_slot_while_it_can() {
        let first = assign(&[c(1, 1.0), c(2, 0.9), c(3, 0.2)], &HashMap::new(), &all());
        // A little larger than 1 now: it doesn't take 1's large slot.
        let then = assign(
            &[c(1, 1.0), c(2, 0.9), c(3, 0.2), c(4, 1.1)],
            &first,
            &all(),
        );
        assert_eq!(then[&1], first[&1]);
        assert_eq!(
            then[&3], first[&3],
            "the same small slot, nothing to upload"
        );
        assert_eq!(SLOTS[then[&4]], Class::Small);
        // Much larger: it does.
        let then = assign(&[c(1, 1.0), c(2, 0.9), c(4, 3.0)], &first, &all());
        assert_eq!(SLOTS[then[&4]], Class::Large);
    }

    #[test]
    fn a_display_out_of_sight_keeps_its_slot_until_another_needs_it() {
        let first = assign(&[c(1, 1.0), c(2, 0.1)], &HashMap::new(), &all());
        // Another one in sight takes an empty slot, not theirs.
        let then = assign(&[c(3, 1.0), c(4, 0.1)], &first, &all());
        assert_eq!((then[&1], then[&2]), (first[&1], first[&2]));
        assert_eq!(then.len(), 4);
        // Both large slots are needed: the one out of sight gives its up.
        let then = assign(&[c(3, 1.0), c(5, 1.0)], &then, &all());
        assert_eq!(SLOTS[then[&5]], Class::Large);
        assert!(!then.contains_key(&1) && then.contains_key(&2));
    }

    #[test]
    fn slots_without_room_are_not_given() {
        let mut usable = all();
        usable[0] = false;
        usable[1] = false;
        let given = assign(&[c(1, 5.0), c(2, 4.0)], &HashMap::new(), &usable);
        assert!(given.values().all(|&i| SLOTS[i] == Class::Small));
        assert!(assign(&[c(1, 5.0)], &HashMap::new(), &[false; 11]).is_empty());
    }

    #[test]
    fn a_video_keeps_its_own_shape() {
        assert_eq!(video_box([1920, 1080]), [384, 216]);
        assert_eq!(video_box([16, 16]), [288, 288]);
        assert_eq!(video_box([1080, 1920]), [216, 384]);
        let [w, h] = video_box([512, 4]);
        assert_eq!(w, 384);
        assert!(h >= 2 && h % 2 == 0);
        assert_eq!(video_sizes([384, 216]), [[384, 216], [192, 108]]);
        // Each size fits its slots.
        for shape in [[32, 18], [16, 16], [18, 32], [64, 9]] {
            let sizes = video_sizes(video_box(shape));
            let fits =
                |s: [u32; 2], class: Class| s[0] <= class.size()[0] && s[1] <= class.size()[1];
            assert!(fits(sizes[0], Class::Large) && fits(sizes[1], Class::Small));
        }
    }
}
