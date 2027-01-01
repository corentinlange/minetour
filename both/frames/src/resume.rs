//! What a display does when its video stops or its link doesn't load: at
//! the video's end it starts again or waits at its start; cut before, it
//! goes on from where it was, trying again less and less often; a video
//! gone for good is said so, and left alone.

use crate::display::{Display, MediaKind};
use crate::fetch::Failure;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long each new try waits, in seconds; the last, from then on.
const WAITS: [u64; 5] = [2, 5, 15, 60, 60];
/// Played this long (milliseconds), a video cut again starts over at the
/// first wait.
const STEADY: u64 = 60_000;
/// How long a display no longer seen keeps its tries.
const KEPT: Duration = Duration::from_secs(3600);
pub const RESUMING: &str = "Reprise…";

type Key = (String, [i32; 3]);

struct Retry {
    /// What failed ([`crate::media::media_id`]).
    id: u64,
    tries: usize,
    /// None: it won't pass, nothing is tried until a player asks.
    next: Option<Instant>,
    /// Its link must be loaded again first.
    reload: bool,
    /// It failed from its file in the cache, not from the network.
    file: bool,
    at: Instant,
}

/// The displays whose video or link failed.
#[derive(Default)]
pub struct Retries(HashMap<Key, Retry>);

impl Retries {
    fn of(&self, key: &Key, id: u64) -> Option<&Retry> {
        self.0.get(key).filter(|r| r.id == id)
    }

    /// Whether `id` may be tried now on the display `key`.
    pub fn due(&self, key: &Key, id: u64) -> bool {
        self.of(key, id)
            .is_none_or(|r| r.next.is_some_and(|at| at <= Instant::now()))
    }

    /// Whether `id` failed there and is tried again.
    pub fn resuming(&self, key: &Key, id: u64) -> bool {
        self.of(key, id).is_some_and(|r| r.next.is_some())
    }

    /// Whether `id` failed from the network there, and waits: it may go on
    /// from the cache as soon as it is there.
    pub fn wants_file(&self, key: &Key, id: u64) -> bool {
        self.of(key, id)
            .is_some_and(|r| !r.file && r.next.is_some())
    }

    /// Whether `id` failed there over and over, a while not in between.
    pub fn insists(&self, key: &Key, id: u64) -> bool {
        self.of(key, id).is_some_and(|r| r.tries >= 3)
    }

    /// Whether `id`'s link must be loaded again there.
    pub fn reloads(&self, key: &Key, id: u64) -> bool {
        self.of(key, id).is_some_and(|r| r.reload)
    }

    /// `id`'s link was loaded there.
    pub fn loaded(&mut self, key: &Key) {
        if let Some(retry) = self.0.get_mut(key) {
            retry.reload = false;
        }
    }

    /// Forgets what failed on `key`: it may be tried at once. True when it
    /// was given up.
    pub fn forget(&mut self, key: &Key) -> bool {
        self.0.remove(key).is_some_and(|r| r.next.is_none())
    }

    pub fn prune(&mut self, seen: impl Fn(&Key) -> bool) {
        self.0.retain(|k, r| seen(k) || r.at.elapsed() < KEPT);
    }

    /// `display`'s link or video failed: when it is tried again, and what
    /// the display says meanwhile. `reload`: from its link; `file`: it came
    /// from the cache.
    pub fn failed(
        &mut self,
        key: &Key,
        display: &mut Display,
        why: &Failure,
        reload: bool,
        file: bool,
    ) {
        let id = display.media.id;
        let tries = self.of(key, id).map_or(0, |r| r.tries);
        let passing = matches!(why, Failure::Passing(_));
        let wait = Duration::from_secs(WAITS[tries.min(WAITS.len() - 1)]);
        let now = Instant::now();
        let retry = Retry {
            id,
            tries: tries + 1,
            next: passing.then(|| now + wait),
            reload,
            file,
            at: now,
        };
        self.0.insert(key.clone(), retry);
        // The reason, once it lasts.
        display.media.status = if passing && tries + 1 < WAITS.len() {
            RESUMING.into()
        } else {
            why.message()
        };
        display.media.kind = MediaKind::None;
    }

    /// The video of `display`, which played `played` milliseconds up to
    /// `position`, was cut: it goes on from there. A `live` goes on from now,
    /// or is over: its link says.
    pub fn cut(
        &mut self,
        key: &Key,
        display: &mut Display,
        position: u64,
        played: u64,
        live: bool,
        file: bool,
    ) {
        if played >= STEADY {
            self.0.remove(key);
        }
        display.position = if live { 0 } else { position };
        let why = Failure::Passing("La vidéo ne se lit pas".into());
        self.failed(key, display, &why, live, file);
    }

    /// The video of `display` is over: again, or waiting at its start.
    pub fn over(&mut self, key: &Key, display: &mut Display) {
        self.0.remove(key);
        display.position = 0;
        display.paused = !display.settings.looped;
        playing(display);
    }
}

/// `display`'s video shows, or will.
pub fn playing(display: &mut Display) {
    display.media.kind = MediaKind::Video;
    display.media.status.clear();
}

/// Whether `position` is the end of a video `duration` long (0: unknown),
/// played up to `longest`, all in milliseconds: a few seconds short, as its
/// picture may be shorter than it says.
pub fn at_end(position: u64, duration: u64, longest: u64) -> bool {
    let end = duration.min(longest);
    end > 0 && position + (end / 10).min(5000) >= end
}

/// A display an older version left paused, its video said unreadable: it
/// plays again. This version never pauses one for that.
pub fn stuck(display: &Display) -> bool {
    display.paused && display.media.kind == MediaKind::Video && !display.media.status.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::{Input, NoStart, Play, Player, tests::script};
    use crate::display::Kind;

    const HOUR: u64 = 3_600_000;

    fn key() -> Key {
        ("minecraft:overworld".into(), [1, 2, 3])
    }

    fn tv(duration: u64) -> Display {
        let mut display = Display::new(Kind::Tv);
        display.media.id = 7;
        display.media.duration = duration;
        playing(&mut display);
        display
    }

    fn wait_of(retries: &Retries) -> u64 {
        let next = retries.0[&key()].next.expect("tried again");
        (next - Instant::now()).as_secs_f64().round() as u64
    }

    #[test]
    fn the_end_is_told_from_a_cut() {
        assert!(at_end(212_000, 212_000, 3 * HOUR));
        assert!(at_end(208_000, 212_000, 3 * HOUR), "a little short");
        assert!(!at_end(200_000, 212_000, 3 * HOUR));
        assert!(!at_end(0, 212_000, 3 * HOUR));
        assert!(!at_end(1000, 3000, 3 * HOUR), "a short video");
        assert!(!at_end(HOUR, 0, 3 * HOUR), "a live has no end");
        assert!(at_end(3 * HOUR, 5 * HOUR, 3 * HOUR), "as long as it may");
    }

    #[test]
    fn tries_are_spaced_and_end_up_saying_why() {
        let (mut retries, mut display) = (Retries::default(), tv(HOUR));
        assert!(retries.due(&key(), 7));
        let why = Failure::Passing("YouTube ne répond pas".into());
        for (wait, says) in [
            (2, RESUMING),
            (5, RESUMING),
            (15, RESUMING),
            (60, RESUMING),
            (60, "YouTube ne répond pas"),
            (60, "YouTube ne répond pas"),
        ] {
            retries.failed(&key(), &mut display, &why, false, false);
            assert_eq!(wait_of(&retries), wait);
            assert_eq!(display.media.status, says);
            assert!(!display.paused && !retries.due(&key(), 7));
            assert_eq!(retries.insists(&key(), 7), wait >= 15);
        }
        assert!(retries.due(&key(), 8), "another link isn't held back");
        // It played a while: the next cut is a new one.
        retries.cut(&key(), &mut display, 2 * STEADY, STEADY, false, false);
        assert_eq!(wait_of(&retries), 2);
        assert_eq!(display.position, 2 * STEADY);
        retries.cut(&key(), &mut display, 2 * STEADY + 10, 10, false, false);
        assert_eq!(wait_of(&retries), 5);
        assert!(retries.wants_file(&key(), 7));
        retries.cut(&key(), &mut display, 2 * STEADY + 20, 10, false, true);
        assert!(!retries.wants_file(&key(), 7), "its file fails");
    }

    #[test]
    fn a_video_gone_is_said_so_and_left_alone() {
        let (mut retries, mut display) = (Retries::default(), tv(HOUR));
        let why = Failure::Final("Vidéo privée".into());
        retries.failed(&key(), &mut display, &why, false, false);
        assert_eq!(display.media.status, "Vidéo privée");
        assert!(!retries.due(&key(), 7) && !retries.resuming(&key(), 7));
        assert!(!stuck(&display));
        assert!(retries.forget(&key()), "a player asks again");
        assert!(retries.due(&key(), 7));
    }

    #[test]
    fn a_live_cut_loads_its_link_again() {
        let (mut retries, mut display) = (Retries::default(), tv(0));
        retries.cut(&key(), &mut display, 9000, 9000, true, false);
        assert_eq!(display.position, 0);
        assert!(retries.reloads(&key(), 7));
        retries.loaded(&key());
        assert!(!retries.reloads(&key(), 7) && retries.resuming(&key(), 7));
    }

    #[test]
    fn a_display_stuck_by_an_older_version_is_known() {
        let mut display = tv(HOUR);
        display.paused = true;
        assert!(!stuck(&display), "a player paused it");
        display.media.status = "La vidéo ne se lit pas".into();
        assert!(stuck(&display));
    }

    /// Plays `display` with `ffmpeg` as the server does, without the waits,
    /// until it pauses or started `starts` times: where each start was, and
    /// how it went.
    fn play(ffmpeg: &str, display: &mut Display, starts: usize) -> Vec<(u64, &'static str)> {
        let mut retries = Retries::default();
        let mut went = Vec::new();
        while went.len() < starts && !display.paused {
            let from = display.position;
            let play = Play {
                input: Input::File("/srv/v.bin".into()),
                start: from as f64 / 1000.0,
                size: [4, 2],
                fps: 20,
                max_seconds: 60,
                repeat: false,
            };
            match Player::start(ffmpeg, &play, vec![[4, 2]]) {
                Ok(player) => {
                    while player.ended().is_none() {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    let position = player.position();
                    if player.ended() == Some(None)
                        || at_end(position, display.media.duration, HOUR)
                    {
                        retries.over(&key(), display);
                        went.push((from, "over"));
                    } else {
                        retries.cut(&key(), display, position, player.played(), false, true);
                        went.push((from, "cut"));
                    }
                }
                Err(NoStart::Over) => {
                    retries.over(&key(), display);
                    went.push((from, "nothing left"));
                }
                Err(NoStart::Failed(why)) => {
                    retries.failed(&key(), display, &why, false, false);
                    went.push((from, "failed"));
                }
            }
        }
        went
    }

    /// A stand-in for `ffmpeg` that does one thing after the other: `frames`
    /// frames of 4 x 2, then the exit given.
    fn steps(name: &str, steps: &[(usize, &str)]) -> String {
        let runs = std::env::temp_dir().join(format!("frames-{name}-{}", std::process::id()));
        let _ = std::fs::remove_file(&runs);
        let mut text = format!(
            "#!/bin/sh\necho x >> '{0}'\ncase $(wc -l < '{0}' | tr -d ' ') in\n",
            runs.display()
        );
        for (i, (frames, exit)) in steps.iter().enumerate() {
            let bytes = frames * 4 * 2 * 3;
            text.push_str(&format!("{}) head -c {bytes} /dev/zero; {exit};;\n", i + 1));
        }
        text.push_str("esac\n");
        script(name, &text)
    }

    #[test]
    fn a_video_cut_goes_on_from_there_to_its_end() {
        let ffmpeg = steps(
            "cut",
            &[
                (4, "kill -9 $$"),
                (0, "echo 'https://a.example/v?key=1: 403' >&2; exit 1"),
                (4, "exit 1"),
                (12, "exit 0"),
            ],
        );
        let mut display = tv(1000);
        let went = play(&ffmpeg, &mut display, 9);
        // 20 frames a second: 4 are 200 ms.
        let expected = [(0, "cut"), (200, "failed"), (200, "cut"), (400, "over")];
        assert_eq!(went, expected);
        assert!(display.paused && display.position == 0);
        assert_eq!(display.media.status, "");
    }

    #[test]
    fn a_video_in_a_loop_starts_again_at_its_end_only() {
        let ffmpeg = steps(
            "loop",
            &[
                (6, "exit 0"),
                (2, "kill -9 $$"),
                (0, "exit 0"),
                (6, "exit 0"),
            ],
        );
        let mut display = tv(300);
        display.settings.looped = true;
        let went = play(&ffmpeg, &mut display, 4);
        let expected = [(0, "over"), (0, "cut"), (100, "nothing left"), (0, "over")];
        assert_eq!(went, expected);
        assert!(!display.paused);
    }
}
