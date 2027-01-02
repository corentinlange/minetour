//! The client half: the keys that play, every note heard (ours, the
//! players' around, and the sessions' parts), the item's name and wear in
//! its tooltip, the tunes the server plays and the ones the player knows,
//! and the picker of a new player's first instrument. The screens and the
//! HUD are drawn in `panel`.
use crate::instrument::{Instrument, Quality, Sound, Wear};
use crate::play::{self, Voice};
use crate::proto::{self, Mine, Note};
use crate::server::{
    describe, enchantment_level, is_old_score, material, scale_of, score_name, score_of,
};
use crate::session::{self, Session};
use crate::tunes::{Tune, Tunes};
use mod_api::{
    ClientHost, DrawContext, Hand, Identifier, ItemStack, LivingRef, PayloadBytes, PayloadId,
    SoundPlay, SoundRef, SoundSource, Text,
};
use std::sync::atomic::{AtomicBool, Ordering};

/// The mod id, for its keys and its screen.
pub const ID: &str = "instruments";
/// The key held to play a semitone up.
pub const SHARP_KEY: &str = "sharp";
/// The keys held to play an octave down or up.
pub const OCTAVE_DOWN_KEY: &str = "octave_down";
pub const OCTAVE_UP_KEY: &str = "octave_up";
/// The octaves on Page Up and Page Down too.
pub const OCTAVE_DOWN_PAGE_KEY: &str = "octave_down_page";
pub const OCTAVE_UP_PAGE_KEY: &str = "octave_up_page";
/// The key that starts, joins or stops a tune (the tunes' menu).
pub const TUNES_KEY: &str = "tune_menu";
/// The key that opens the instrument's panel.
pub const PANEL_KEY: &str = "panel";
/// The setting (Options > Mods) of how others' notes are placed: 0 soft
/// (`spatial`), 1 where they are.
pub const SPATIAL_SETTING: &str = "spatialisation";
/// The Octave enchantment, which unlocks the octaves around the tonic's.
pub const OCTAVE: &str = "instruments:octave";
/// Instruments carry this far: 16 blocks a unit of volume.
const VOLUME: f32 = 3.0;
/// Ticks a held note takes to fade out when it ends.
const RELEASE: u32 = 3;
/// A session not heard of for this long is forgotten (out of range).
const FORGET: i64 = 120;
/// A note held longer than this (or a roll) stops by itself.
const LONGEST: i64 = 200;
/// The arrow keys, which choose the octave with an instrument in hand.
const ARROWS: [&str; 4] = [
    "key.keyboard.up",
    "key.keyboard.down",
    "key.keyboard.left",
    "key.keyboard.right",
];

/// Between `render_frame_pre` and `render_frame_post`. Horizon turns the view
/// for the arrows before `render_frame_pre`, and for the mouse and a pad after
/// it: a turn outside the frame with an arrow down is the arrows'.
static IN_FRAME: AtomicBool = AtomicBool::new(false);

/// A note sounding: who plays it, and its samples.
struct Sounding {
    entity: u32,
    /// The note's number for free play; for a session, its id.
    seq: u32,
    session: bool,
    /// Its held samples, and what each plays, to start it again.
    sounds: Vec<(SoundRef, Voice)>,
    /// They play relative to the listener (`spatial`).
    relative: bool,
    started: i64,
    /// When its samples last started (`play::renew_after`).
    renewed: i64,
    /// A session's note: the tick it ends on. Free play's end when let go.
    until: Option<i64>,
}

/// A roll going on: a snare's stroke every tick, or a marimba's note held
/// struck again and again.
struct Roll {
    entity: u32,
    seq: u32,
    session: bool,
    instrument: Instrument,
    quality: Quality,
    /// `Hit::Roll` for a drum's, the note for the marimba's.
    sound: Sound,
    luck: u64,
    strokes: u32,
    /// The tick of its next stroke.
    next: i64,
    /// The tick it ends on, for a session's; free rolls end when let go.
    until: i64,
}

/// A session as the server last told it.
pub(crate) struct Known {
    pub(crate) session: Session,
    /// The last tick its notes were played up to.
    played: i64,
    heard: i64,
}

/// The mod's screen, when open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    None,
    /// The first instrument's picker.
    Picker,
    /// The tunes' menu.
    Tunes,
    /// The instrument's panel.
    Panel,
}

#[derive(Default)]
pub struct Client {
    pub(crate) now: i64,
    /// When the last tick was.
    ticked: Option<std::time::Instant>,
    /// Keys held down that play a note: the mapping and the note's number.
    held: Vec<(String, u32, Sound)>,
    seq: u32,
    /// An octave asked without the enchantment was said, for this instrument.
    locked_said: bool,
    /// The last note played, which the use key plays again.
    last: Option<Sound>,
    holding: Option<Instrument>,
    sounding: Vec<Sounding>,
    rolls: Vec<Roll>,
    pub(crate) sessions: Vec<Known>,
    /// The tick each player last played a note, for their arm.
    played: Vec<(u32, i64)>,
    pub(crate) screen: Screen,
    /// The row under the mouse in the picker.
    hovered: Option<usize>,
    /// The tunes the server plays: the built-in ones, then its own.
    pub(crate) tunes: Tunes,
    /// For each tune, a byte per instrument: `proto::KNOWN_BYTE` when the
    /// player knows it, else the times they read it through.
    pub(crate) known: Vec<[u8; Instrument::COUNT]>,
    pub(crate) reading: bool,
    /// The player's stats, for the panel, once the server sent them.
    pub(crate) mine: Option<[Mine; Instrument::COUNT]>,
    /// The server's record on the tune the player's band plays.
    pub(crate) record: Option<proto::TuneRecord>,
    /// The teuf the bar shows, following the band's.
    pub(crate) teuf: f64,
    /// It and the tick when they last played.
    hot: (f64, i64),
    /// Others' notes are heard in the soft spatialisation (`spatial`).
    soft: bool,
}

impl Client {
    // ---- Every tick ----

    pub fn tick(&mut self, host: &mut dyn ClientHost) {
        let Some(now) = game_time(&*host) else {
            return;
        };
        crate::people::tick(now);
        if now < self.now {
            // The server's time came back a little: don't play notes twice.
            return;
        }
        self.now = now;
        self.ticked = Some(std::time::Instant::now());
        self.soft = host.setting_choice(SPATIAL_SETTING) != Some(1);
        let holding = held(&*host).map(|(i, _, _)| i);
        if holding != self.holding {
            self.release_all(host);
            self.holding = holding;
            if let Some(instrument) = holding {
                self.locked_said = false;
                self.last = None;
                // Short enough for a small window: the rest is on the panel.
                let help = if instrument.is_drum() {
                    format!("1 à {} : frappes", instrument.hits().len())
                } else {
                    "1 à 8 : notes".to_owned()
                };
                let line = format!(
                    "{} — {help}, {} : morceaux, {} : aide",
                    instrument.name(),
                    key_name(&*host, TUNES_KEY),
                    key_name(&*host, PANEL_KEY),
                );
                action_bar(host, &line);
            }
        }
        while host.consume_click(ID, TUNES_KEY) {
            if holding.is_some() {
                self.tunes_key(host);
            }
        }
        while host.consume_click(ID, PANEL_KEY) {
            if holding.is_some() && host.mod_screen_open(ID) {
                self.screen = Screen::Panel;
                send(host, proto::PANEL, Vec::new());
            }
        }
        let me = host.local_player().map(|p| p.entity().id());
        let teuf = self
            .sessions
            .iter()
            .find(|k| me.is_some_and(|me| k.session.has(me)))
            .map(|k| k.session.teuf);
        match teuf {
            Some(teuf) => {
                self.teuf += (teuf - self.teuf) * 0.1;
                self.hot = (self.teuf, now);
            }
            None => self.teuf = crate::teuf::kept(self.hot.0, now - self.hot.1),
        }
        self.play_sessions(&*host);
        self.play_rolls(&*host);
        self.end_notes(&*host);
        self.renew_notes(&*host);
        self.follow_notes(&*host);
        self.sessions.retain(|k| now - k.heard < FORGET);
        self.played.retain(|(_, at)| now - at < 40);
        let bands: Vec<(u32, i64, u32)> = self
            .sessions
            .iter()
            .flat_map(|k| {
                let s = &k.session;
                s.members
                    .iter()
                    .filter(|m| m.joined <= now)
                    .map(|m| (m.entity, s.start, s.tune().beat))
            })
            .collect();
        crate::looks::tick(now, me, me.is_some_and(|me| self.playing(me)), &bands);
    }

    fn play_sessions(&mut self, host: &dyn ClientHost) {
        let now = self.now;
        let mut starts = Vec::new();
        for known in &mut self.sessions {
            let after = known.played.max(now - 2);
            known.played = now;
            let session = &known.session;
            for member in &session.members {
                for due in session::due(session, member, after, now) {
                    let luck = play::seed(&[
                        u64::from(session.id),
                        u64::from(member.entity),
                        u64::from(due.round),
                        due.index as u64,
                    ]);
                    // Out of the octaves their instrument unlocks, a note
                    // plays in the nearest one it does.
                    let sound = match due.note.sound {
                        Sound::Note(key) => Sound::Note(
                            member
                                .instrument
                                .in_unlocked_octave(key, member.quality.octave),
                        ),
                        other => other,
                    };
                    // An accessory's hit, only from a drum that carries it.
                    if !member.quality.sounds(sound) {
                        continue;
                    }
                    starts.push((
                        member.entity,
                        session.id,
                        member.instrument,
                        member.quality,
                        sound,
                        luck,
                        i64::from(due.note.length),
                    ));
                }
            }
        }
        for (entity, id, instrument, quality, sound, luck, ticks) in starts {
            self.start(host, entity, id, true, instrument, quality, sound, luck);
            // Held notes end a tick early, so that two of them don't run together.
            let end = now + (ticks - 1).max(1);
            for s in self
                .sounding
                .iter_mut()
                .filter(|s| s.entity == entity && s.session && s.started == now)
            {
                s.until = Some(end);
            }
            if let Some(roll) = self
                .rolls
                .iter_mut()
                .find(|r| r.entity == entity && r.session && r.until == i64::MAX)
            {
                roll.until = now + ticks;
            }
        }
    }

    fn play_rolls(&mut self, host: &dyn ClientHost) {
        let now = self.now;
        self.rolls
            .retain(|r| now < r.until && r.strokes < LONGEST as u32);
        for roll in &mut self.rolls {
            if now < roll.next {
                continue;
            }
            // A drum's strokes strong and soft in turn; a marimba's hands too.
            let (stroke, volume, gap) = match roll.sound {
                Sound::Note(_) if roll.strokes % 2 == 1 => (roll.sound, 0.8, play::ROLL_GAP),
                Sound::Note(_) => (roll.sound, 1.0, play::ROLL_GAP),
                _ => (Sound::Hit(play::roll_stroke(roll.strokes)), 1.0, 1),
            };
            roll.next = now + gap;
            let luck = play::seed(&[roll.luck, u64::from(roll.strokes)]);
            let voices = play::voices(roll.instrument, roll.quality, stroke, luck);
            roll.strokes += 1;
            crate::looks::note(roll.entity, roll.instrument, stroke, now);
            if let Some(at) = position(host, roll.entity, self.soft) {
                for voice in &voices {
                    let voice = Voice {
                        volume: voice.volume * volume,
                        ..voice.clone()
                    };
                    sound(host, &voice, at);
                }
            }
        }
        for roll in &self.rolls {
            mark(&mut self.played, roll.entity, now);
        }
    }

    /// Plays `sound` for player `entity`: their own note `seq`, or a
    /// session's note when `in_session`.
    #[allow(clippy::too_many_arguments)]
    fn start(
        &mut self,
        host: &dyn ClientHost,
        entity: u32,
        seq: u32,
        in_session: bool,
        instrument: Instrument,
        quality: Quality,
        what: Sound,
        luck: u64,
    ) {
        mark(&mut self.played, entity, self.now);
        crate::looks::note(entity, instrument, what, self.now);
        let roll = |sound, next| Roll {
            entity,
            seq,
            session: in_session,
            instrument,
            quality,
            sound,
            luck,
            strokes: 0,
            next,
            until: i64::MAX,
        };
        if what == Sound::Hit(crate::instrument::Hit::Roll) {
            self.rolls.push(roll(what, self.now));
            return;
        }
        // The marimba's note held (by hand) rolls after a moment.
        if instrument.is_struck() && !instrument.is_drum() && !in_session {
            let mut roll = roll(what, self.now + play::ROLL_AFTER);
            roll.strokes = 1;
            self.rolls.push(roll);
        }
        let Some(at) = position(host, entity, self.soft) else {
            return;
        };
        let mut sounds = Vec::new();
        for voice in play::voices(instrument, quality, what, luck) {
            let playing = sound(host, &voice, at);
            if voice.held {
                sounds.extend(playing.map(|p| (p, voice.clone())));
            }
        }
        self.sounding.push(Sounding {
            entity,
            seq,
            session: in_session,
            sounds,
            relative: at.relative,
            started: self.now,
            renewed: self.now,
            until: None,
        });
    }

    /// Session notes that end fade out; notes held too long are let go.
    fn end_notes(&mut self, host: &dyn ClientHost) {
        let now = self.now;
        self.sounding.retain(|s| {
            let over = s.until.is_some_and(|end| end <= now);
            if over {
                for (sound, _) in &s.sounds {
                    sound.fade(host, 0.0, RELEASE);
                }
            }
            !over && now - s.started < LONGEST
        });
    }

    /// Held samples about to run out start again, fading in as the last ones
    /// fade out: a held note lasts longer than its sample.
    fn renew_notes(&mut self, host: &dyn ClientHost) {
        let now = self.now;
        for s in &mut self.sounding {
            let Some((_, first)) = s.sounds.first() else {
                continue;
            };
            if now - s.renewed < play::renew_after(first.pitch) {
                continue;
            }
            // A note about to end plays out the sample it has.
            let overlap = i64::from(play::RENEW_OVERLAP);
            if s.until.is_some_and(|end| end - now <= overlap) {
                continue;
            }
            let Some(at) = position(host, s.entity, s.relative) else {
                continue;
            };
            s.renewed = now;
            s.relative = at.relative;
            for (playing, voice) in &mut s.sounds {
                let quiet = Voice {
                    volume: voice.volume * play::RENEW_FROM,
                    ..voice.clone()
                };
                let Some(again) = sound(host, &quiet, at) else {
                    continue;
                };
                again.fade(host, VOLUME * voice.volume, play::RENEW_OVERLAP);
                playing.fade(host, 0.0, play::RENEW_OVERLAP);
                *playing = again;
            }
        }
    }

    /// Held notes follow their player, and in the soft spatialisation the
    /// listener's head too (`spatial`): their place, each tick.
    fn follow_notes(&self, host: &dyn ClientHost) {
        for s in self.sounding.iter().filter(|s| !s.sounds.is_empty()) {
            let Some(at) = position(host, s.entity, s.relative) else {
                continue;
            };
            if at.relative != s.relative {
                // The camera went (no world drawn): it stays where it is.
                continue;
            }
            for (sound, _) in &s.sounds {
                sound.set_position(host, at.at);
            }
        }
    }

    /// Ends note `seq` of `entity`: its held samples fade, its roll stops.
    fn stop(&mut self, host: &dyn ClientHost, entity: u32, seq: u32) {
        for s in self
            .sounding
            .iter()
            .filter(|s| s.entity == entity && s.seq == seq && !s.session)
        {
            for (sound, _) in &s.sounds {
                sound.fade(host, 0.0, RELEASE);
            }
        }
        self.sounding
            .retain(|s| !(s.entity == entity && s.seq == seq && !s.session));
        self.rolls
            .retain(|r| !(r.entity == entity && r.seq == seq && !r.session));
    }

    fn release_all(&mut self, host: &mut dyn ClientHost) {
        for (_, seq, sound) in std::mem::take(&mut self.held) {
            self.note_off(host, seq, sound);
        }
    }

    // ---- Our own notes ----

    /// The keys, with an instrument in hand: true when the key was ours.
    pub fn key(&mut self, host: &mut dyn ClientHost, mapping: &str, pressed: bool) -> bool {
        if !pressed {
            if let Some(i) = self.held.iter().position(|(m, _, _)| m == mapping) {
                let (_, seq, sound) = self.held.remove(i);
                self.note_off(host, seq, sound);
                return true;
            }
            return false;
        }
        let Some((instrument, _, wear)) = held(&*host) else {
            return false;
        };
        let number = mapping
            .strip_prefix("key.hotbar.")
            .and_then(|n| n.parse::<usize>().ok());
        if mapping != "key.use" && number.is_none() {
            return false;
        }
        if self.held.iter().any(|(m, _, _)| m == mapping) {
            // The key's repeat while held.
            return true;
        }
        let scale = held_stack(&*host).map(|s| scale_of(&s)).unwrap_or_default();
        let what = match number {
            None => self.last.or_else(|| first_sound(instrument, scale)),
            // Alt + 1 to 5 on a drum: its accessories, the hi-hat open with Shift.
            Some(n) if instrument.takes_accessories() && host.is_down(ID, SHARP_KEY) => {
                let shift = host
                    .local_player()
                    .and_then(|p| p.entity().is_shift_key_down(&*host))
                    .unwrap_or(false);
                let hit = held_stack(&*host).map(|s| crate::percussion::slot_hit(&s, n, shift));
                match hit {
                    Some(Ok(sound)) => Some(sound),
                    Some(Err(line)) => {
                        action_bar(host, &line);
                        return true;
                    }
                    None => None,
                }
            }
            Some(n) if instrument.is_drum() => instrument.hits().get(n - 1).map(|h| Sound::Hit(*h)),
            Some(n) if n <= 8 => {
                let sharp = host.is_down(ID, SHARP_KEY);
                let octave = self.octave(host, instrument);
                instrument
                    .scale_note(scale, n as u8 - 1, octave, sharp)
                    .map(Sound::Note)
            }
            Some(_) => None,
        };
        let Some(what) = what else {
            return false;
        };
        if wear == Wear::Broken {
            action_bar(
                host,
                &format!(
                    "Hors d'usage : répare-{} à l'enclume avec {}.",
                    instrument.pronoun(),
                    material(instrument)
                ),
            );
            return true;
        }
        self.last = Some(what);
        let seq = self.note_on(host, what);
        self.held.push((mapping.to_owned(), seq, what));
        true
    }

    /// The octave the arrows and Shift ask for, within what the held
    /// instrument's enchantment unlocks; the first locked one asked says so.
    fn octave(&mut self, host: &mut dyn ClientHost, instrument: Instrument) -> i8 {
        let sneaking = host
            .local_player()
            .and_then(|p| p.entity().is_shift_key_down(&*host))
            .unwrap_or(false);
        let wanted = if sneaking {
            instrument.extreme()
        } else if host.is_down(ID, OCTAVE_UP_KEY) || host.is_down(ID, OCTAVE_UP_PAGE_KEY) {
            1
        } else if host.is_down(ID, OCTAVE_DOWN_KEY) || host.is_down(ID, OCTAVE_DOWN_PAGE_KEY) {
            -1
        } else {
            0
        };
        let level = held_stack(&*host).map_or(0, |s| enchantment_level(&s, OCTAVE));
        let octave = instrument.octave_within(wanted, level);
        if octave != wanted && !self.locked_said {
            self.locked_said = true;
            let needs = instrument.octave_level(wanted).unwrap_or(3);
            action_bar(
                host,
                &format!(
                    "Cette octave demande l'enchantement Octave {}.",
                    ["I", "II", "III"][usize::from(needs.clamp(1, 3) - 1)]
                ),
            );
        }
        octave
    }

    /// The tunes' key: stops the tune being played, joins the band close
    /// by, or opens the tunes' menu.
    fn tunes_key(&mut self, host: &mut dyn ClientHost) {
        if let Some(tune) = self.my_session(&*host).map(|s| s.tune) {
            self.ask(host, tune, true);
        } else if let Some(tune) = self.near_session(&*host).map(|s| s.tune) {
            self.ask(host, tune, false);
        } else if host.mod_screen_open(ID) {
            self.screen = Screen::Tunes;
        }
    }

    /// Asks the server to play tune number `tune`, or to stop with `toggle`.
    pub(crate) fn ask(&mut self, host: &mut dyn ClientHost, tune: usize, toggle: bool) {
        let mut bytes = (tune as u16).to_le_bytes().to_vec();
        bytes.push(u8::from(toggle));
        send(host, proto::ASK, bytes);
    }

    /// The session the local player plays in.
    pub(crate) fn my_session(&self, host: &dyn ClientHost) -> Option<&Session> {
        let me = host.local_player()?.entity().id();
        self.sessions.iter().map(|k| &k.session).find(|s| s.has(me))
    }

    /// A band close enough to join, still with a bar to play.
    pub(crate) fn near_session(&self, host: &dyn ClientHost) -> Option<&Session> {
        let me = host.local_player()?.entity();
        let at = me.position(host)?;
        self.sessions.iter().map(|k| &k.session).find(|s| {
            !s.has(me.id())
                && s.join_tick(self.now).is_some()
                && s.members.iter().any(|m| {
                    host.entity(m.entity)
                        .and_then(|e| e.position(host))
                        .is_some_and(|p| session::distance(p, at) <= session::JOIN_DISTANCE)
                })
        })
    }

    /// The teuf of the band playing closest to `at`, within 32 blocks.
    pub fn teuf_near(&self, host: &dyn ClientHost, at: [f64; 3]) -> Option<u32> {
        self.band_near(host, at).map(teuf_of)
    }

    /// The band playing closest to `at`, within 32 blocks.
    fn band_near(&self, host: &dyn ClientHost, at: [f64; 3]) -> Option<&Session> {
        self.sessions
            .iter()
            .filter_map(|k| {
                let closest = k
                    .session
                    .members
                    .iter()
                    .filter_map(|m| host.entity(m.entity)?.position(host))
                    .map(|p| session::distance(p, at))
                    .fold(f64::INFINITY, f64::min);
                (closest <= 32.0).then_some((closest, &k.session))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, session)| session)
    }

    /// Whether player `entity` dances by a band, standing still: the band's
    /// teuf and how many beats into its tune it is. Not while they play.
    #[cfg(feature = "animations")]
    pub(crate) fn dancing(&self, host: &dyn ClientHost, entity: u32) -> Option<(u32, f64)> {
        if self.playing(entity) {
            return None;
        }
        let at = host.entity(entity)?.position(host)?;
        let band = self.band_near(host, at)?;
        let teuf = teuf_of(band);
        if teuf < crate::teuf::DANCE_FROM {
            return None;
        }
        // The ticks since the tune started, with the time since the last one.
        let since = self
            .ticked
            .map_or(0.0, |t| (t.elapsed().as_secs_f64() * 20.0).min(1.0));
        let ticks = (self.now - band.start) as f64 + since;
        Some((teuf, ticks / f64::from(band.tune().beat.max(1))))
    }

    /// Whether the player knows tune number `tune` on `instrument`.
    pub(crate) fn knows(&self, tune: usize, instrument: Instrument) -> bool {
        self.known
            .get(tune)
            .is_some_and(|k| k[usize::from(instrument.index())] == proto::KNOWN_BYTE)
    }

    /// How much of a tune not known yet is learned, in percent.
    pub(crate) fn learned(&self, tune: usize, instrument: Instrument) -> u8 {
        self.known
            .get(tune)
            .map_or(0, |k| k[usize::from(instrument.index())])
    }

    pub fn tune(&mut self, n: usize, tune: Tune) {
        self.tunes.set(n, tune);
    }

    pub fn known(&mut self, bytes: &[u8]) {
        if let Some((reading, known)) = proto::read_known(bytes) {
            self.reading = reading;
            self.known = known;
        }
    }

    pub fn mine(&mut self, bytes: &[u8]) {
        if let Some((mine, record)) = proto::read_mine(bytes) {
            self.mine = Some(mine);
            self.record = record;
        }
    }

    /// A session whose tune isn't known here: it's over for us.
    pub fn forget(&mut self, id: u32) {
        self.sessions.retain(|k| k.session.id != id);
    }

    fn note_on(&mut self, host: &mut dyn ClientHost, what: Sound) -> u32 {
        self.seq = self.seq.wrapping_add(1);
        let seq = self.seq;
        let me = host.local_player().map(|p| p.entity().id());
        if let (Some(me), Some((instrument, quality, _))) = (me, held(&*host)) {
            let luck = play::seed(&[u64::from(me), u64::from(seq), u64::from(what.code())]);
            self.start(&*host, me, seq, false, instrument, quality, what, luck);
        }
        send(host, proto::NOTE, proto::write_note(seq, what, true));
        seq
    }

    fn note_off(&mut self, host: &mut dyn ClientHost, seq: u32, what: Sound) {
        if let Some(me) = host.local_player().map(|p| p.entity().id()) {
            self.stop(&*host, me, seq);
        }
        send(host, proto::NOTE, proto::write_note(seq, what, false));
    }

    // ---- What the server tells ----

    pub fn heard(&mut self, host: &dyn ClientHost, note: Note) {
        if note.on {
            let luck = play::seed(&[
                u64::from(note.entity),
                u64::from(note.seq),
                u64::from(note.sound.code()),
            ]);
            self.start(
                host,
                note.entity,
                note.seq,
                false,
                note.instrument,
                note.quality,
                note.sound,
                luck,
            );
        } else {
            self.stop(host, note.entity, note.seq);
        }
    }

    pub fn session(&mut self, host: &dyn ClientHost, session: Session) {
        let now = self.now;
        let before = self
            .sessions
            .iter()
            .position(|k| k.session.id == session.id);
        // Players who stopped (or a session that ended) go quiet.
        let staying: Vec<u32> = session.members.iter().map(|m| m.entity).collect();
        if let Some(i) = before {
            let gone: Vec<u32> = self.sessions[i]
                .session
                .members
                .iter()
                .map(|m| m.entity)
                .filter(|e| !staying.contains(e))
                .collect();
            for entity in gone {
                for s in self
                    .sounding
                    .iter()
                    .filter(|s| s.session && s.entity == entity)
                {
                    for (sound, _) in &s.sounds {
                        sound.fade(host, 0.0, RELEASE);
                    }
                }
                self.sounding.retain(|s| !(s.session && s.entity == entity));
                self.rolls.retain(|r| !(r.session && r.entity == entity));
            }
        }
        if session.members.is_empty() {
            if let Some(i) = before {
                self.sessions.remove(i);
            }
            return;
        }
        match before {
            Some(i) => {
                self.sessions[i].session = session;
                self.sessions[i].heard = now;
            }
            None => self.sessions.push(Known {
                session,
                played: now,
                heard: now,
            }),
        }
    }

    // ---- How players and items look ----

    /// Whether player `entity` plays: a note started lately, or a session.
    pub fn playing(&self, entity: u32) -> bool {
        self.played
            .iter()
            .any(|(e, at)| *e == entity && self.now - at < 30)
            || self.sessions.iter().any(|k| {
                k.session
                    .members
                    .iter()
                    .any(|m| m.entity == entity && m.joined <= self.now)
            })
    }

    /// The band `entity` plays in now, if this client hears one: its first
    /// tick and its beat, in ticks.
    pub fn band_of(&self, entity: u32) -> Option<(i64, u32)> {
        self.sessions
            .iter()
            .map(|k| &k.session)
            .find(|s| {
                s.members
                    .iter()
                    .any(|m| m.entity == entity && m.joined <= self.now)
            })
            .map(|s| (s.start, s.tune().beat))
    }

    // ---- The first instrument ----

    pub fn offer_starter(&mut self, host: &mut dyn ClientHost) {
        if host.mod_screen_open(ID) {
            self.screen = Screen::Picker;
        }
    }

    pub fn screen_closed(&mut self, host: &mut dyn ClientHost) {
        if self.screen == Screen::Picker {
            action_bar(
                host,
                "Tu choisiras ton instrument plus tard : /instruments starter",
            );
        }
        self.screen = Screen::None;
    }

    /// One of the mod's screens is open.
    pub fn on_screen(&self) -> bool {
        self.screen != Screen::None
    }

    /// Draws the mod's screen.
    pub fn draw(&mut self, draw: &mut dyn DrawContext, host: &dyn ClientHost, mouse: [f32; 2]) {
        match self.screen {
            Screen::Picker => self.draw_picker(draw, host, mouse),
            Screen::Tunes => crate::panel::draw_tunes(self, draw, host, mouse),
            Screen::Panel => crate::panel::draw_panel(self, draw, host, mouse),
            Screen::None => {}
        }
    }

    /// A click on the mod's screen.
    pub fn click(&mut self, host: &mut dyn ClientHost, size: [f32; 2], mouse: [f32; 2]) {
        match self.screen {
            Screen::Picker => {
                self.picker_click(host, size, mouse);
            }
            Screen::Tunes => crate::panel::tunes_click(self, host, size, mouse),
            Screen::Panel => crate::panel::panel_click(host, size, mouse),
            Screen::None => {}
        }
    }

    pub fn draw_picker(
        &mut self,
        draw: &mut dyn DrawContext,
        host: &dyn ClientHost,
        mouse: [f32; 2],
    ) {
        let [w, h] = draw.size();
        let rows = picker_rows([w, h]);
        draw.fill([0.0, 0.0, w, h], 0xc010_0c08);
        let top = rows[0][1] - PICKER_HEAD;
        let left = rows[0][0];
        let width = rows[1][0] + rows[1][2] - left;
        let title = "Choisis ton premier instrument";
        draw.text(
            title,
            [(w - draw.text_width(title)) / 2.0, top],
            0xffff_d36b,
            true,
        );
        let note = "Il a déjà bien servi… à toi de le réparer et de le faire briller.";
        for (n, line) in wrap(draw, note, w - 16.0).iter().take(2).enumerate() {
            let x = (w - draw.text_width(line)) / 2.0;
            draw.text(line, [x, top + 13.0 + n as f32 * 10.0], 0xffc8_c0b0, false);
        }
        self.hovered = rows.iter().position(|r| inside(*r, mouse));
        for (n, (row, instrument)) in rows.iter().zip(picked()).enumerate() {
            let back = if self.hovered == Some(n) {
                0xe05a_4428
            } else {
                0xc02a_2218
            };
            draw.fill(*row, back);
            if let Some(key) = Identifier::parse(&format!("instruments:{}", instrument.id()))
                .ok()
                .and_then(|id| host.item_key(&id))
            {
                draw.item(key, [row[0] + 3.0, row[1] + 3.0], 16.0);
            }
            draw.text(
                instrument.name(),
                [row[0] + 23.0, row[1] + 7.0],
                0xffff_ffff,
                true,
            );
        }
        // What the instrument under the mouse is like, under the rows.
        let below = rows.iter().map(|r| r[1] + r[3]).fold(0.0, f32::max) + 6.0;
        let (text, colour) = match self.hovered {
            Some(n) => (picked()[n].blurb(), 0xffe8_e0d0),
            None => ("Passe la souris sur un instrument.", 0xff90_8878),
        };
        for (n, line) in wrap(draw, text, width).iter().take(2).enumerate() {
            let x = (w - draw.text_width(line)) / 2.0;
            draw.text(line, [x, below + n as f32 * 10.0], colour, false);
        }
    }

    /// A click in the picker: true when it picked an instrument.
    pub fn picker_click(
        &mut self,
        host: &mut dyn ClientHost,
        size: [f32; 2],
        mouse: [f32; 2],
    ) -> bool {
        let Some(n) = picker_rows(size).iter().position(|r| inside(*r, mouse)) else {
            return false;
        };
        let instrument = picked()[n];
        send(host, proto::CHOOSE, vec![instrument.index()]);
        self.screen = Screen::None;
        host.mod_screen_close(ID);
        true
    }

    pub fn disconnected(&mut self) {
        *self = Client::default();
    }

    /// Closes the mod's screen.
    pub(crate) fn close(&mut self, host: &mut dyn ClientHost) {
        self.screen = Screen::None;
        host.mod_screen_close(ID);
    }
}

/// Above the picker's rows: its title and two lines of text.
const PICKER_HEAD: f32 = 38.0;
/// Below them: two lines about the instrument under the mouse.
const PICKER_FOOT: f32 = 26.0;

/// The picker's rows, one per instrument, in two columns. Clear of the
/// notices at the top right when there is room, centred otherwise: it fits
/// a 1280x720 window at any GUI scale up to 4 (320x180).
fn picker_rows([w, h]: [f32; 2]) -> Vec<[f32; 4]> {
    let (row, gap) = (22.0, 2.0);
    let count = picked().len();
    let per_column = count.div_ceil(2);
    let width = 150f32.min((w - 26.0) / 2.0);
    let left = (w - 2.0 * width - 6.0) / 2.0;
    let rows = per_column as f32 * (row + gap) - gap;
    let block = PICKER_HEAD + rows + PICKER_FOOT;
    let top = if h - block >= 2.0 * 34.0 {
        (h - block) / 2.0
    } else if h - block >= 34.0 {
        34.0
    } else {
        ((h - block) / 2.0).max(0.0)
    } + PICKER_HEAD;
    (0..count)
        .map(|n| {
            let (column, line) = (n / per_column, n % per_column);
            let x = left + column as f32 * (width + 6.0);
            [x, top + line as f32 * (row + gap), width, row]
        })
        .collect()
}

/// The picker's instruments: the band's first seven (the others are
/// crafted or bought).
fn picked() -> Vec<Instrument> {
    Instrument::ALL
        .into_iter()
        .filter(|i| i.starter())
        .collect()
}

/// `text` cut into lines no wider than `width`, at spaces.
fn wrap(draw: &dyn DrawContext, text: &str, width: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(line) if draw.text_width(&format!("{line} {word}")) <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

fn inside([x, y, w, h]: [f32; 4], [mx, my]: [f32; 2]) -> bool {
    mx >= x && mx < x + w && my >= y && my < y + h
}

/// The use key's note before any number key: the tonic, or a drum's first hit.
fn first_sound(instrument: Instrument, scale: crate::instrument::Scale) -> Option<Sound> {
    if instrument.is_drum() {
        instrument.hits().first().map(|h| Sound::Hit(*h))
    } else {
        instrument.scale_note(scale, 0, 0, false).map(Sound::Note)
    }
}

/// "M": the key a mapping of the mod is on, as the keyboard says it.
pub(crate) fn key_name(host: &dyn ClientHost, id: &str) -> String {
    let key = host.mod_key(ID, id).map(|(k, _)| k).unwrap_or_default();
    let name = key.rsplit('.').next().unwrap_or_default();
    match name {
        "" | "unknown" => "?".to_owned(),
        n if n.chars().count() == 1 => n.to_uppercase(),
        n => n.to_owned(),
    }
}

/// `do4`, `si♭2`: a key's name, the French way.
pub(crate) fn note_name(key: u8) -> String {
    const NAMES: [&str; 12] = [
        "do", "do♯", "ré", "mi♭", "mi", "fa", "fa♯", "sol", "la♭", "la", "si♭", "si",
    ];
    format!(
        "{}{}",
        NAMES[usize::from(key % 12)],
        i32::from(key / 12) - 1
    )
}

pub(crate) fn set_in_frame(in_frame: bool) {
    IN_FRAME.store(in_frame, Ordering::Relaxed);
}

/// Whether a turn of the view comes from the arrows with an instrument in
/// hand: the arrows then choose the octave and leave the view where it is.
pub(crate) fn arrows_turn(host: &dyn ClientHost) -> bool {
    !IN_FRAME.load(Ordering::Relaxed)
        && ARROWS.iter().any(|key| host.is_key_down(key))
        && held(host).is_some()
}

/// What the local player holds, if it is an instrument.
pub(crate) fn held(host: &dyn ClientHost) -> Option<(Instrument, Quality, Wear)> {
    describe(&held_stack(host)?)
}

pub(crate) fn held_stack(host: &dyn ClientHost) -> Option<ItemStack> {
    let player = host.local_player()?;
    LivingRef::new(player.entity()).hand_item(host, Hand::Main)
}

fn game_time(host: &dyn ClientHost) -> Option<i64> {
    host.local_player()?.entity().level(host)?.game_time(host)
}

/// Where a note is played from: a place in the world, or, `relative`, an
/// offset from the listener in its own axes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    at: [f64; 3],
    relative: bool,
}

/// Where player `entity`'s instrument sounds from: their head; when `soft`,
/// ahead of the camera, as far away (`spatial`), unless it is the player's
/// own instrument.
fn position(host: &dyn ClientHost, entity: u32, soft: bool) -> Option<Place> {
    let head = host.entity(entity)?.eye_position(host)?;
    let me = host.local_player().map(|p| p.entity().id());
    let offset = if soft && me != Some(entity) {
        host.camera()
            .and_then(|c| crate::spatial::soft(head, c.position, c.yaw, c.pitch))
    } else {
        None
    };
    Some(match offset {
        Some(at) => Place { at, relative: true },
        None => Place {
            at: head,
            relative: false,
        },
    })
}

fn sound(host: &dyn ClientHost, voice: &Voice, at: Place) -> Option<SoundRef> {
    let mut play = SoundPlay::at(&voice.event, SoundSource::Records, at.at)
        .with_volume(VOLUME * voice.volume)
        .with_pitch(voice.pitch);
    play.relative = at.relative;
    host.play_local_sound(&play, voice.delay)
}

fn mark(played: &mut Vec<(u32, i64)>, entity: u32, now: i64) {
    played.retain(|(e, _)| *e != entity);
    played.push((entity, now));
}

pub(crate) fn send(host: &mut dyn ClientHost, id: &str, bytes: Vec<u8>) {
    let _ = host.send_payload_to_server(&PayloadId(id.into()), PayloadBytes(bytes));
}

pub(crate) fn action_bar(host: &mut dyn ClientHost, line: &str) {
    let _ = host.show_action_bar(Text::literal(line));
}

/// The item's name in its quality's colour (also once renamed or
/// enchanted, which vanilla would recolour), and its wear under it.
pub fn tooltip(host: &dyn ClientHost, stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
    if let Some((instrument, id)) = score_of(host, stack) {
        score_tooltip(host, instrument, &id, lines);
        return;
    }
    if crate::server::is_hat(host, stack) {
        let mut line = Text::literal("Clic droit sur le public : faire la manche.");
        line.style.color = Some("gray".to_owned());
        lines.insert(1.min(lines.len()), (line, u32::MAX));
        return;
    }
    if crate::earmuffs::is_earmuffs(host, stack) {
        let mut line = Text::literal("Sur la tête : les instruments 75 % moins forts.");
        line.style.color = Some("gray".to_owned());
        lines.insert(1.min(lines.len()), (line, u32::MAX));
        return;
    }
    if is_old_score(host, stack) {
        let said = [
            ("Clic droit : la déchiffrer.", "yellow"),
            (
                "Pour l'instrument de l'autre main, sinon un au hasard.",
                "gray",
            ),
        ];
        for (n, (said, color)) in said.into_iter().enumerate() {
            let mut line = Text::literal(said);
            line.style.color = Some(color.to_owned());
            lines.insert((n + 1).min(lines.len()), (line, u32::MAX));
        }
        return;
    }
    crate::percussion::tooltip(stack, lines);
    let Some((_, rarity)) = crate::server::identify(stack) else {
        return;
    };
    if let Some((name, _)) = lines.first_mut() {
        name.style.color = Some(rarity.color().to_owned());
    }
    let wear = Wear::of(stack.damage(), rarity.durability());
    if let Some(label) = wear.label() {
        let color = match wear {
            Wear::Dented => "gold",
            Wear::VeryDented => "red",
            _ => "dark_red",
        };
        let mut line = Text::literal(label);
        line.style.color = Some(color.to_owned());
        lines.insert(1.min(lines.len()), (line, u32::MAX));
    }
    if let Some((instrument, _)) = crate::server::identify(stack).filter(|(i, _)| !i.is_drum()) {
        let level = enchantment_level(stack, OCTAVE).min(3);
        let (low, high) = playable(instrument, level);
        let mut line = Text::literal(format!(
            "{} octave{} : de {} à {}",
            level + 1,
            if level > 0 { "s" } else { "" },
            note_name(low),
            note_name(high)
        ));
        line.style.color = Some("gray".to_owned());
        lines.push((line, u32::MAX));
        let scale = scale_of(stack);
        let mut line = Text::literal(format!(
            "Gamme : {} ({})",
            scale.name(instrument.transposition()),
            instrument.in_key()
        ));
        line.style.color = Some("gray".to_owned());
        lines.push((line, u32::MAX));
    }
}

/// The lowest and highest notes the keys reach with Octave at `level`.
pub(crate) fn playable(instrument: Instrument, level: u8) -> (u8, u8) {
    let low = instrument.octave_within(-2, level);
    let high = instrument.octave_within(2, level);
    let tonic = i32::from(instrument.tonic());
    let key = |o: i8| (tonic + 12 * i32::from(o)).clamp(0, 127) as u8;
    (key(low), key(high) + 12)
}

/// A score's name, and whether the player knows its tune already.
fn score_tooltip(
    host: &dyn ClientHost,
    instrument: Instrument,
    id: &str,
    lines: &mut Vec<(Text, u32)>,
) {
    let _ = host;
    let client = crate::client();
    let found = client.tunes.find(id);
    let name = found.map_or(id.to_owned(), |(_, t)| t.name.clone());
    if let Some((text, _)) = lines.first_mut() {
        *text = Text::literal(score_name(&name, instrument));
    }
    let (said, color) = match found {
        None => ("Ce morceau n'est pas joué sur ce serveur.", "red"),
        Some((n, _)) if client.knows(n, instrument) => ("Tu connais déjà ce morceau.", "gray"),
        Some(_) => ("Clic droit : apprendre ce morceau.", "yellow"),
    };
    let mut line = Text::literal(said);
    line.style.color = Some(color.to_owned());
    lines.insert(1.min(lines.len()), (line, u32::MAX));
}

/// The name shown over the hotbar, in its quality's colour.
pub fn highlight(stack: &ItemStack, name: &mut Text) {
    if let Some((_, rarity)) = crate::server::identify(stack) {
        name.style.color = Some(rarity.color().to_owned());
    }
}

/// A band's teuf.
fn teuf_of(session: &Session) -> u32 {
    crate::teuf::whole(session.teuf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_names_and_picker_rows() {
        assert_eq!(note_name(60), "do4");
        assert_eq!(note_name(58), "si♭3");
        // 1280x720 at GUI scales 2, 3 (auto) and 4.
        for size in [[640.0, 360.0], [426.0, 240.0], [320.0, 180.0]] {
            let rows = picker_rows(size);
            assert_eq!(rows.len(), 7);
            let top = rows.iter().map(|r| r[1]).fold(f32::MAX, f32::min);
            let bottom = rows.iter().map(|r| r[1] + r[3]).fold(0.0, f32::max);
            assert!(
                top - PICKER_HEAD >= 0.0 && bottom + PICKER_FOOT <= size[1],
                "{size:?}"
            );
            assert!(rows.iter().all(|r| r[0] >= 0.0 && r[0] + r[2] <= size[0]));
            for (n, a) in rows.iter().enumerate() {
                for b in &rows[n + 1..] {
                    let apart = a[0] + a[2] <= b[0] || a[1] + a[3] <= b[1];
                    assert!(apart, "{a:?} {b:?}");
                }
            }
        }
        // Clear of the notices at the top right once there is room.
        assert!(picker_rows([426.0, 240.0])[0][1] - PICKER_HEAD >= 34.0);
        let rows = picker_rows([426.0, 240.0]);
        assert!(inside(rows[3], [rows[3][0] + 1.0, rows[3][1] + 1.0]));
    }
}
