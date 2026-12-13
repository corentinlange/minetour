//! The client half: the keys that play, every note heard (ours, the
//! players' around, and the sessions' parts), the item's name and wear in
//! its tooltip, and the picker of a new player's first instrument.
use crate::instrument::{Instrument, Quality, Sound, Wear};
use crate::play::{self, Voice};
use crate::proto::{self, Note};
use crate::server::{describe, enchantment_level, material};
use crate::session::{self, Session};
use crate::tunes::TUNES;
use mod_api::{
    ClientHost, DrawContext, Hand, Identifier, ItemStack, LivingRef, PayloadBytes, PayloadId,
    SoundPlay, SoundRef, SoundSource, Text,
};

/// The mod id, for its keys and its screen.
pub const ID: &str = "instruments";
/// The key held to play a semitone up.
pub const SHARP_KEY: &str = "sharp";
/// The keys held to play an octave down or up.
pub const OCTAVE_DOWN_KEY: &str = "octave_down";
pub const OCTAVE_UP_KEY: &str = "octave_up";
/// The key held with a number to start a tune, or with the use key to join one.
pub const TUNES_KEY: &str = "tunes";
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

/// A note sounding: who plays it, and its samples.
struct Sounding {
    entity: u32,
    /// The note's number for free play; for a session, its id.
    seq: u32,
    session: bool,
    sounds: Vec<SoundRef>,
    started: i64,
}

/// A snare roll going on: a stroke every tick.
struct Roll {
    entity: u32,
    seq: u32,
    session: bool,
    instrument: Instrument,
    quality: Quality,
    luck: u64,
    strokes: u32,
    /// The tick it ends on, for a session's; free rolls end when let go.
    until: i64,
}

/// A session as the server last told it.
struct Known {
    session: Session,
    /// The last tick its notes were played up to.
    played: i64,
    heard: i64,
}

#[derive(Default)]
pub struct Client {
    now: i64,
    /// Keys held down that play a note: the mapping and the note's number.
    held: Vec<(String, u32, Sound)>,
    seq: u32,
    /// An octave asked without the enchantment was said, for this instrument.
    locked_said: bool,
    /// The last note played, which the use key plays again.
    last: Option<Sound>,
    /// The tune the use key starts when sneaking.
    tune: usize,
    holding: Option<Instrument>,
    sounding: Vec<Sounding>,
    rolls: Vec<Roll>,
    fades: Vec<(i64, SoundRef)>,
    sessions: Vec<Known>,
    /// The tick each player last played a note, for their arm.
    played: Vec<(u32, i64)>,
    /// The first instrument's picker is open.
    picking: bool,
    /// The row under the mouse in the picker.
    hovered: Option<usize>,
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
        let holding = held(&*host).map(|(i, _, _)| i);
        if holding != self.holding {
            self.release_all(host);
            self.holding = holding;
            if let Some(instrument) = holding {
                self.locked_said = false;
                self.last = None;
                let help = if instrument.is_drum() {
                    "1 à 7 : frappes"
                } else {
                    "1 à 8 : notes, ↑ ↓ Maj : octaves, Alt : dièse"
                };
                action_bar(
                    host,
                    &format!(
                        "{} — {help}, clic droit : rejouer, R + 1 à {} : airs",
                        instrument.name(),
                        TUNES.len()
                    ),
                );
            }
        }
        self.play_sessions(&*host);
        self.play_rolls(&*host);
        let fades = std::mem::take(&mut self.fades);
        for (at, sound) in fades {
            if at <= now {
                sound.fade(&*host, 0.0, RELEASE);
            } else {
                self.fades.push((at, sound));
            }
        }
        self.sounding.retain(|s| now - s.started < LONGEST);
        self.sessions.retain(|k| now - k.heard < FORGET);
        self.played.retain(|(_, at)| now - at < 40);
        let me = host.local_player().map(|p| p.entity().id());
        crate::looks::tick(now, me, me.is_some_and(|me| self.playing(me)));
    }

    fn play_sessions(&mut self, host: &dyn ClientHost) {
        let now = self.now;
        let mut starts = Vec::new();
        for known in &mut self.sessions {
            let after = known.played.max(now - 2);
            known.played = now;
            let session = &known.session;
            let step_ticks = i64::from(session.tune().ticks_per_step);
            for member in &session.members {
                for due in session::due(session, member, after, now) {
                    let luck = play::seed(&[
                        u64::from(session.id),
                        u64::from(member.entity),
                        u64::from(due.round),
                        due.index as u64,
                    ]);
                    let ticks = i64::from(due.note.length) * step_ticks;
                    starts.push((
                        member.entity,
                        session.id,
                        member.instrument,
                        member.quality,
                        due.note.sound,
                        luck,
                        ticks,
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
                .iter()
                .filter(|s| s.entity == entity && s.session && s.started == now)
            {
                for sound in &s.sounds {
                    self.fades.push((end, *sound));
                }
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
            let hit = play::roll_stroke(roll.strokes);
            let luck = play::seed(&[roll.luck, u64::from(roll.strokes)]);
            let voices = play::voices(roll.instrument, roll.quality, Sound::Hit(hit), luck);
            roll.strokes += 1;
            crate::looks::note(roll.entity, roll.instrument, Sound::Hit(hit), now);
            if let Some(at) = position(host, roll.entity) {
                for voice in &voices {
                    sound(host, voice, at);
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
        if what == Sound::Hit(crate::instrument::Hit::Roll) {
            self.rolls.push(Roll {
                entity,
                seq,
                session: in_session,
                instrument,
                quality,
                luck,
                strokes: 0,
                until: i64::MAX,
            });
            return;
        }
        let Some(at) = position(host, entity) else {
            return;
        };
        let mut sounds = Vec::new();
        for voice in play::voices(instrument, quality, what, luck) {
            let playing = sound(host, &voice, at);
            if voice.held {
                sounds.extend(playing);
            }
        }
        self.sounding.push(Sounding {
            entity,
            seq,
            session: in_session,
            sounds,
            started: self.now,
        });
    }

    /// Ends note `seq` of `entity`: its held samples fade, its roll stops.
    fn stop(&mut self, host: &dyn ClientHost, entity: u32, seq: u32) {
        for s in self
            .sounding
            .iter()
            .filter(|s| s.entity == entity && s.seq == seq && !s.session)
        {
            for sound in &s.sounds {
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
        if host.is_down(ID, TUNES_KEY) {
            let tune = match number {
                Some(n) if n <= TUNES.len() => Some(n - 1),
                Some(_) => return false,
                None => None,
            };
            self.ask_tune(host, tune);
            return true;
        }
        let what = match number {
            None => self.last.or_else(|| first_sound(instrument)),
            Some(n) if instrument.is_drum() => instrument.hits().get(n - 1).map(|h| Sound::Hit(*h)),
            Some(n) if n <= 8 => {
                let sharp = host.is_down(ID, SHARP_KEY);
                let octave = self.octave(host, instrument);
                instrument
                    .scale_note(n as u8 - 1, octave, sharp)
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
                    if instrument.feminine() { "la" } else { "le" },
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
        } else if host.is_down(ID, OCTAVE_UP_KEY) {
            1
        } else if host.is_down(ID, OCTAVE_DOWN_KEY) {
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

    /// The tunes key and the use key, or a number: start, join or stop a tune.
    fn ask_tune(&mut self, host: &mut dyn ClientHost, tune: Option<usize>) {
        let toggle = tune.is_none();
        if let Some(tune) = tune {
            self.tune = tune;
        }
        let bytes = vec![self.tune as u8, u8::from(toggle)];
        send(host, proto::ASK, bytes);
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
                    for sound in &s.sounds {
                        sound.fade(host, 0.0, RELEASE);
                    }
                }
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

    // ---- The first instrument ----

    pub fn offer_starter(&mut self, host: &mut dyn ClientHost) {
        if host.mod_screen_open(ID) {
            self.picking = true;
        }
    }

    pub fn screen_closed(&mut self, host: &mut dyn ClientHost) {
        if self.picking {
            self.picking = false;
            action_bar(
                host,
                "Tu choisiras ton instrument plus tard : /instruments starter",
            );
        }
    }

    pub fn picking(&self) -> bool {
        self.picking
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
        let [x, y, width, _] = rows[0];
        let title = "Choisis ton premier instrument";
        draw.text(
            title,
            [(w - draw.text_width(title)) / 2.0, y - 34.0],
            0xffff_d36b,
            true,
        );
        let note = "Il a déjà bien servi… à toi de le réparer et de le faire briller.";
        draw.text(
            note,
            [(w - draw.text_width(note)) / 2.0, y - 20.0],
            0xffc8_c0b0,
            false,
        );
        self.hovered = rows.iter().position(|r| inside(*r, mouse));
        for (n, (row, instrument)) in rows.iter().zip(Instrument::ALL).enumerate() {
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
                draw.item(key, [x + 6.0, row[1] + 6.0], 16.0);
            }
            draw.text(
                instrument.name(),
                [x + 30.0, row[1] + 5.0],
                0xffff_ffff,
                true,
            );
            draw.text(
                instrument.blurb(),
                [x + 30.0, row[1] + 16.0],
                0xffb8_b0a0,
                false,
            );
            let _ = width;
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
        let instrument = Instrument::ALL[n];
        send(host, proto::CHOOSE, vec![instrument.index()]);
        self.picking = false;
        host.mod_screen_close(ID);
        true
    }

    pub fn disconnected(&mut self) {
        *self = Client::default();
    }
}

/// The picker's rows, one per instrument, centred.
fn picker_rows([w, h]: [f32; 2]) -> Vec<[f32; 4]> {
    let width = 330f32.min(w - 20.0);
    let row = 30.0;
    let top = ((h - row * 7.0) / 2.0 + 16.0).max(44.0);
    (0..7)
        .map(|n| [(w - width) / 2.0, top + n as f32 * (row + 2.0), width, row])
        .collect()
}

fn inside([x, y, w, h]: [f32; 4], [mx, my]: [f32; 2]) -> bool {
    mx >= x && mx < x + w && my >= y && my < y + h
}

/// The use key's note before any number key: the tonic, or a drum's first hit.
fn first_sound(instrument: Instrument) -> Option<Sound> {
    if instrument.is_drum() {
        instrument.hits().first().map(|h| Sound::Hit(*h))
    } else {
        instrument.scale_note(0, 0, false).map(Sound::Note)
    }
}

/// `C4`, `Si♭2`: a key's name, the French way.
fn note_name(key: u8) -> String {
    const NAMES: [&str; 12] = [
        "do", "do♯", "ré", "mi♭", "mi", "fa", "fa♯", "sol", "la♭", "la", "si♭", "si",
    ];
    format!(
        "{}{}",
        NAMES[usize::from(key % 12)],
        i32::from(key / 12) - 1
    )
}

/// What the local player holds, if it is an instrument.
fn held(host: &dyn ClientHost) -> Option<(Instrument, Quality, Wear)> {
    describe(&held_stack(host)?)
}

fn held_stack(host: &dyn ClientHost) -> Option<ItemStack> {
    let player = host.local_player()?;
    LivingRef::new(player.entity()).hand_item(host, Hand::Main)
}

fn game_time(host: &dyn ClientHost) -> Option<i64> {
    host.local_player()?.entity().level(host)?.game_time(host)
}

/// Where player `entity`'s instrument sounds from: their head.
fn position(host: &dyn ClientHost, entity: u32) -> Option<[f64; 3]> {
    host.entity(entity)?.eye_position(host)
}

fn sound(host: &dyn ClientHost, voice: &Voice, at: [f64; 3]) -> Option<SoundRef> {
    let play = SoundPlay::at(&voice.event, SoundSource::Records, at)
        .with_volume(VOLUME * voice.volume)
        .with_pitch(voice.pitch);
    host.play_local_sound(&play, voice.delay)
}

fn mark(played: &mut Vec<(u32, i64)>, entity: u32, now: i64) {
    played.retain(|(e, _)| *e != entity);
    played.push((entity, now));
}

fn send(host: &mut dyn ClientHost, id: &str, bytes: Vec<u8>) {
    let _ = host.send_payload_to_server(&PayloadId(id.into()), PayloadBytes(bytes));
}

fn action_bar(host: &mut dyn ClientHost, line: &str) {
    let _ = host.show_action_bar(Text::literal(line));
}

/// The item's name in its quality's colour (also once renamed or
/// enchanted, which vanilla would recolour), and its wear under it.
pub fn tooltip(host: &dyn ClientHost, stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
    let _ = host;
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
        let low = instrument.octave_within(-2, level);
        let high = instrument.octave_within(2, level);
        let tonic = |o: i8| instrument.scale_note(0, o, false).unwrap_or(0);
        let mut line = Text::literal(format!(
            "{} octave{} : de {} à {}",
            level + 1,
            if level > 0 { "s" } else { "" },
            note_name(tonic(low)),
            note_name(tonic(high) + 12)
        ));
        line.style.color = Some("gray".to_owned());
        lines.push((line, u32::MAX));
    }
}

/// The name shown over the hotbar, in its quality's colour.
pub fn highlight(stack: &ItemStack, name: &mut Text) {
    if let Some((_, rarity)) = crate::server::identify(stack) {
        name.style.color = Some(rarity.color().to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_names_and_picker_rows() {
        assert_eq!(note_name(60), "do4");
        assert_eq!(note_name(58), "si♭3");
        let rows = picker_rows([480.0, 270.0]);
        assert_eq!(rows.len(), 7);
        assert!(rows.iter().all(|r| r[1] + r[3] <= 270.0));
        assert!(inside(rows[3], [rows[3][0] + 1.0, rows[3][1] + 1.0]));
    }
}
