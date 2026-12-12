//! The leaves waiting to fall in one level: each falls a few ticks after it
//! was cut off, in a random order so a tree comes down as a shower rather
//! than all at once.
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// More leaves than this waiting in one level are left to vanilla's slow decay.
pub const MAX_QUEUED: usize = 65_536;

/// Leaves waiting in a level, each with the block state it had when queued:
/// one that changed since (a log put back beside it) stays.
pub struct Queue<S> {
    /// This level's ticks, counted since its first leaf was queued.
    now: u64,
    due: BinaryHeap<Reverse<(u64, [i32; 3])>>,
    queued: HashMap<[i32; 3], S>,
    seed: u64,
}

impl<S: Copy + Eq> Default for Queue<S> {
    fn default() -> Self {
        Self {
            now: 0,
            due: BinaryHeap::new(),
            queued: HashMap::new(),
            seed: 0x9e37_79b9_7f4a_7c15,
        }
    }
}

impl<S: Copy + Eq> Queue<S> {
    pub fn is_empty(&self) -> bool {
        self.queued.is_empty()
    }

    /// Queues the leaf at `pos`, now `state`, to fall in `delay` ticks (a
    /// random number in it). A leaf already waiting keeps its time and takes
    /// the new state. False when the queue is full.
    pub fn push(&mut self, pos: [i32; 3], state: S, delay: (u32, u32)) -> bool {
        if let Some(waiting) = self.queued.get_mut(&pos) {
            *waiting = state;
            return true;
        }
        if self.queued.len() >= MAX_QUEUED {
            return false;
        }
        let (min, max) = (delay.0.min(delay.1), delay.0.max(delay.1));
        let spread = u64::from(max - min) + 1;
        let wait = u64::from(min) + self.random(pos) % spread;
        self.queued.insert(pos, state);
        self.due.push(Reverse((self.now + wait, pos)));
        true
    }

    /// One more tick of the level.
    pub fn tick(&mut self) {
        self.now += 1;
    }

    /// A leaf whose time has come, with the state it was queued with.
    pub fn pop_due(&mut self) -> Option<([i32; 3], S)> {
        while let Some(&Reverse((at, pos))) = self.due.peek() {
            if at > self.now {
                return None;
            }
            self.due.pop();
            if let Some(state) = self.queued.remove(&pos) {
                return Some((pos, state));
            }
        }
        None
    }

    /// Splitmix64 over the position and a counter: no dependency for a dice roll.
    fn random(&mut self, pos: [i32; 3]) -> u64 {
        let [x, y, z] = pos.map(|c| u64::from(c as u32));
        self.seed = self.seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut v = self.seed ^ x ^ (y << 21) ^ (z << 42);
        v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        v ^ (v >> 31)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drain(q: &mut Queue<u8>) -> Vec<([i32; 3], u8)> {
        std::iter::from_fn(|| q.pop_due()).collect()
    }

    #[test]
    fn a_leaf_falls_within_its_delay() {
        let mut q = Queue::default();
        for x in 0..100 {
            assert!(q.push([x, 64, 0], 7, (3, 6)));
        }
        let mut fallen = 0;
        for tick in 1..=6 {
            q.tick();
            let now = drain(&mut q).len();
            if tick < 3 {
                assert_eq!(now, 0, "nothing falls before the shortest delay");
            }
            fallen += now;
        }
        assert_eq!(fallen, 100);
        assert!(q.is_empty());
    }

    #[test]
    fn the_delays_are_spread() {
        let mut q = Queue::default();
        for x in 0..200 {
            q.push([x, 70, -x], 0u8, (1, 10));
        }
        let mut per_tick = Vec::new();
        for _ in 0..10 {
            q.tick();
            per_tick.push(drain(&mut q).len());
        }
        assert_eq!(per_tick.iter().sum::<usize>(), 200);
        assert!(per_tick.iter().filter(|&&n| n > 0).count() >= 8);
    }

    #[test]
    fn a_leaf_queued_twice_falls_once_with_its_last_state() {
        let mut q = Queue::default();
        q.push([1, 2, 3], 1u8, (2, 2));
        q.tick();
        q.push([1, 2, 3], 2, (5, 5));
        assert_eq!(q.queued.len(), 1);
        q.tick();
        assert_eq!(drain(&mut q), vec![([1, 2, 3], 2)]);
        for _ in 0..10 {
            q.tick();
        }
        assert!(drain(&mut q).is_empty());
    }

    #[test]
    fn a_full_queue_refuses_more() {
        let mut q = Queue::default();
        for i in 0..MAX_QUEUED as i32 {
            assert!(q.push([i, 0, 0], 0u8, (1, 1)));
        }
        assert!(!q.push([-1, 0, 0], 0, (1, 1)));
        assert!(
            q.push([0, 0, 0], 1, (1, 1)),
            "one already queued is updated"
        );
    }
}
