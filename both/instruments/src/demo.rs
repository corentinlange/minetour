//! Writes the tunes as scores for `scripts/rendre-instruments.py`, to hear
//! them without the game:
//!
//!     INSTRUMENTS_SCORES=out cargo test -- --ignored write_scores
//!
//! The notes are those the clients play: same parts, same wrong notes.
use crate::instrument::{Hit, Instrument, Quality, Rarity, Sound, Wear};
use crate::play::{self, Voice};
use crate::session::{self, Member, Session};
use crate::tunes::Tunes;
use std::fmt::Write;

/// Where each instrument sits, left to right.
fn pan(instrument: Instrument) -> f64 {
    match instrument {
        Instrument::Trumpet => -0.5,
        Instrument::Trombone => 0.5,
        Instrument::Euphonium => 0.25,
        Instrument::Sousaphone => 0.0,
        Instrument::AltoSax => -0.25,
        Instrument::SnareDrum => -0.7,
        Instrument::BassDrum => 0.7,
        Instrument::TenorSax => -0.15,
        Instrument::BaritoneSax => 0.15,
        Instrument::Mellophone => -0.35,
        Instrument::Flute => -0.6,
        Instrument::Clarinet => -0.4,
        Instrument::Marimba => 0.6,
        _ => 0.35,
    }
}

/// The whole band playing `tune` from tick `at`, for `bars` bars.
fn band(session_id: u32, tune: usize, rarity: Rarity, at: i64, bars: u32, out: &mut String) {
    let quality = Quality::of(rarity, 0, 0, Wear::Fine);
    let music = Tunes::default().get(tune).unwrap().clone();
    // A player on each part.
    let members = Instrument::ALL
        .iter()
        .flat_map(|i| (0..music.voices(*i)).map(move |v| (*i, v)))
        .enumerate()
        .map(|(n, (instrument, voice))| Member {
            entity: 100 + n as u32,
            instrument,
            voice,
            quality,
            joined: at,
            reading: None,
        })
        .collect();
    let upto = at + i64::from(music.bars[bars as usize]) - 1;
    let session = Session {
        id: session_id,
        tune,
        music,
        start: at,
        members,
        teuf: 0.0,
        earned: 0.0,
        held: 0,
    };
    for member in &session.members {
        for due in session::due(&session, member, at - 1, upto) {
            let luck = play::seed(&[
                u64::from(session.id),
                u64::from(member.entity),
                u64::from(due.round),
                due.index as u64,
            ]);
            let ticks = i64::from(due.note.length);
            let (i, q) = (member.instrument, member.quality);
            if due.note.sound == Sound::Hit(Hit::Roll) {
                for n in 0..ticks as u32 {
                    let luck = play::seed(&[luck, u64::from(n)]);
                    let stroke = Sound::Hit(play::roll_stroke(n));
                    for voice in play::voices(i, q, stroke, luck) {
                        note(out, due.tick + i64::from(n), &voice, None, pan(i));
                    }
                }
                continue;
            }
            for voice in play::voices(i, q, due.note.sound, luck) {
                let length = voice.held.then_some((ticks - 1).max(1));
                note(out, due.tick, &voice, length, pan(i));
            }
        }
    }
}

fn note(out: &mut String, tick: i64, voice: &Voice, length: Option<i64>, pan: f64) {
    let event = voice
        .event
        .strip_prefix("instruments:")
        .unwrap_or(&voice.event);
    let length = length.map_or("null".to_owned(), |l| l.to_string());
    let _ = write!(
        out,
        "{}{{\"tick\": {}, \"event\": \"{event}\", \"pitch\": {}, \"length\": {length}, \"volume\": {}, \"pan\": {pan}}}",
        if out.ends_with('[') { "" } else { ",\n" },
        tick + i64::from(voice.delay),
        voice.pitch,
        voice.volume,
    );
}

fn score(title: &str, notes: String) -> String {
    format!("{{\"title\": \"{title}\", \"notes\": [{notes}]}}\n")
}

#[test]
#[ignore]
fn write_scores() {
    let dir =
        std::path::PathBuf::from(std::env::var("INSTRUMENTS_SCORES").unwrap_or("scores".into()));
    std::fs::create_dir_all(&dir).unwrap();
    // Every tune, by a band of rare instruments.
    let tunes = Tunes::default();
    for (n, tune) in tunes.iter().enumerate() {
        let mut notes = String::from("[");
        band(n as u32, n, Rarity::Rare, 20, tune.bar_count(), &mut notes);
        let notes = notes.trim_start_matches('[').to_owned();
        std::fs::write(
            dir.join(format!("air-{}.json", n + 1)),
            score(&tune.name, notes),
        )
        .unwrap();
    }
    // The same four bars at each quality, Normal to Legendary, a bar apart.
    let saints = 3;
    let bar = i64::from(tunes.get(saints).unwrap().bars[1]);
    let mut notes = String::from("[");
    for (n, rarity) in Rarity::ALL.into_iter().enumerate() {
        band(
            10 + n as u32,
            saints,
            rarity,
            20 + n as i64 * 5 * bar,
            4,
            &mut notes,
        );
    }
    let notes = notes.trim_start_matches('[').to_owned();
    std::fs::write(
        dir.join("qualites.json"),
        score("Les Saints, de Normal à Légendaire", notes),
    )
    .unwrap();
}
