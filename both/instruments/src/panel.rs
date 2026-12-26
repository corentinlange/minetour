//! What the client draws besides the instruments: the tunes' menu, the
//! instrument's panel (its quality, enchantments, scale, keys, tunes and
//! the player's stats) and, on the HUD, the band's teuf or the band close
//! by to join.
use crate::client::{
    Client, PANEL_KEY, TUNES_KEY, action_bar, held, held_stack, key_name, note_name, playable, send,
};
use crate::instrument::{Instrument, Mode, NOTE_NAMES, Scale, Wear};
use crate::percussion::{Accessory, Slot, accessories, opened_by};
use crate::proto;
use crate::server::{enchantment_level, identify, scale_of};
use crate::session::Session;
use crate::teuf;
use crate::tunes::{Tune, part_label};
use mod_api::{ClientHost, Corner, Corners, DrawContext};

const BACK: u32 = 0xc010_0c08;
const BOX: u32 = 0xe020_1810;
const TITLE: u32 = 0xffff_d36b;
const TEXT: u32 = 0xffff_ffff;
const GREY: u32 = 0xffb8_b0a0;
const BUTTON: u32 = 0xc02a_2218;
const HOVER: u32 = 0xe05a_4428;
const CHOSEN: u32 = 0xff8a_6a2a;
const LINE: f32 = 10.0;
/// The teuf bar fills this much at a time.
const STEP: u32 = 50;
/// Its colours, step after step: blue, green, orange, red, pink, then gold.
const STEPS: [u32; 6] = [
    0xff6a_9bd8,
    0xff7a_d36b,
    0xffff_b030,
    0xffff_4040,
    0xffff_50c8,
    0xffff_e040,
];

fn inside([x, y, w, h]: [f32; 4], [mx, my]: [f32; 2]) -> bool {
    mx >= x && mx < x + w && my >= y && my < y + h
}

fn button(draw: &mut dyn DrawContext, rect: [f32; 4], label: &str, mouse: [f32; 2], chosen: bool) {
    let back = if chosen {
        CHOSEN
    } else if inside(rect, mouse) {
        HOVER
    } else {
        BUTTON
    };
    draw.fill(rect, back);
    let x = rect[0] + (rect[2] - draw.text_width(label)) / 2.0;
    draw.text(label, [x, rect[1] + (rect[3] - 8.0) / 2.0], TEXT, false);
}

fn centred(draw: &mut dyn DrawContext, text: &str, y: f32, color: u32) {
    let [w, _] = draw.size();
    draw.text(text, [(w - draw.text_width(text)) / 2.0, y], color, true);
}

// ---- The tunes' menu ----

/// Each tune's row, in as many columns as it takes.
fn tune_rows([w, h]: [f32; 2], count: usize) -> Vec<[f32; 4]> {
    let row = 18.0;
    let top = 48.0;
    let per_column = (((h - top - 24.0) / (row + 2.0)).floor() as usize).max(1);
    let columns = count.div_ceil(per_column).max(1);
    let width = 260f32.min((w - 20.0) / columns as f32 - 4.0);
    let left = (w - (width + 4.0) * columns as f32 + 4.0) / 2.0;
    (0..count)
        .map(|n| {
            let (c, r) = (n / per_column, n % per_column);
            [
                left + c as f32 * (width + 4.0),
                top + r as f32 * (row + 2.0),
                width,
                row,
            ]
        })
        .collect()
}

/// The "Écrire" button at the end of a row.
fn write_button(row: [f32; 4]) -> [f32; 4] {
    [row[0] + row[2] - 46.0, row[1] + 2.0, 44.0, row[3] - 4.0]
}

pub fn draw_tunes(
    c: &mut Client,
    draw: &mut dyn DrawContext,
    host: &dyn ClientHost,
    mouse: [f32; 2],
) {
    let [w, h] = draw.size();
    draw.fill([0.0, 0.0, w, h], BACK);
    let Some((instrument, _, _)) = held(host) else {
        centred(draw, "Prends un instrument en main.", h / 2.0, TEXT);
        return;
    };
    centred(
        draw,
        &format!("Morceaux {}", instrument.on_it()),
        14.0,
        TITLE,
    );
    centred(
        draw,
        "Clic : jouer. « Écrire » : sur une partition vierge, pour l'apprendre à d'autres.",
        28.0,
        GREY,
    );
    let rows = tune_rows([w, h], c.tunes.len());
    for (n, row) in rows.iter().enumerate() {
        let Some(tune) = c.tunes.get(n) else {
            continue;
        };
        let has_part = tune.has_part(instrument);
        let known = has_part && c.knows(n, instrument);
        draw.fill(
            *row,
            if known && inside(*row, mouse) {
                HOVER
            } else {
                BUTTON
            },
        );
        let color = if known { TEXT } else { GREY };
        draw.text(&tune.name, [row[0] + 6.0, row[1] + 5.0], color, known);
        // Several parts for the instrument: how many, after the name.
        let voices = tune.voices(instrument);
        if voices > 1 {
            let x = row[0] + 10.0 + draw.text_width(&tune.name);
            draw.text(&format!("{voices} parties"), [x, row[1] + 5.0], GREY, false);
        }
        if known {
            button(draw, write_button(*row), "Écrire", mouse, false);
        } else {
            let said = if has_part {
                reading_said(c, n, instrument)
            } else {
                "rien à jouer".to_owned()
            };
            let x = row[0] + row[2] - draw.text_width(&said) - 6.0;
            draw.text(&said, [x, row[1] + 5.0], GREY, false);
        }
    }
}

/// "déchiffré 1/3", or "à apprendre".
fn reading_said(c: &Client, tune: usize, instrument: Instrument) -> String {
    match c.read_through(tune, instrument) {
        0 => "à apprendre".to_owned(),
        n => format!("déchiffré {n}/{}", c.reading_times.max(1)),
    }
}

pub fn tunes_click(c: &mut Client, host: &mut dyn ClientHost, size: [f32; 2], mouse: [f32; 2]) {
    let Some((instrument, _, _)) = held(&*host) else {
        return;
    };
    let rows = tune_rows(size, c.tunes.len());
    let Some(n) = rows.iter().position(|r| inside(*r, mouse)) else {
        return;
    };
    let Some(tune) = c.tunes.get(n) else {
        return;
    };
    let name = tune.name.clone();
    if !tune.has_part(instrument) {
        let line = format!("« {name} » : rien à jouer {}.", instrument.on_it());
        action_bar(host, &line);
        return;
    }
    if !c.knows(n, instrument) {
        let how = if c.reading {
            "apprends-le sur sa partition, ou déchiffre-le avec une fanfare"
        } else {
            "apprends-le sur sa partition"
        };
        action_bar(host, &format!("Tu ne connais pas « {name} » : {how}."));
        return;
    }
    if inside(write_button(rows[n]), mouse) {
        send(host, proto::WRITE, (n as u16).to_le_bytes().to_vec());
        return;
    }
    c.ask(host, n, false);
    c.close(host);
}

// ---- The instrument's panel ----

/// Where things are on the panel: its box and its two columns.
struct Layout {
    left: f32,
    right: f32,
    top: f32,
    column: f32,
}

fn layout([w, h]: [f32; 2]) -> Layout {
    let width = (w - 16.0).min(440.0);
    let height = (h - 16.0).min(250.0);
    let x = (w - width) / 2.0;
    let column = (width - 24.0) / 2.0;
    Layout {
        left: x + 8.0,
        right: x + 16.0 + column,
        top: (h - height) / 2.0 + 8.0,
        column,
    }
}

/// The tonics' buttons (two rows of six) and the modes' (two of three),
/// from `y`.
fn scale_buttons(l: &Layout, y: f32) -> (Vec<[f32; 4]>, Vec<[f32; 4]>) {
    let tonic_w = l.column / 6.0;
    let tonics = (0..12)
        .map(|n| {
            let (c, r) = ((n % 6) as f32, (n / 6) as f32);
            [l.left + c * tonic_w, y + r * 13.0, tonic_w - 2.0, 12.0]
        })
        .collect();
    let mode_w = l.column / 3.0;
    let modes = (0..6)
        .map(|n| {
            let (c, r) = ((n % 3) as f32, (n / 3) as f32);
            [l.left + c * mode_w, y + 28.0 + r * 13.0, mode_w - 2.0, 12.0]
        })
        .collect();
    (tonics, modes)
}

/// Where the scale's buttons start: under the quality and the scale's names.
fn scale_top(l: &Layout) -> f32 {
    l.top + 9.0 * LINE
}

const MODE_NAMES: [&str; 6] = [
    "majeur",
    "mineur",
    "mineur harm.",
    "penta. maj.",
    "penta. min.",
    "blues",
];

pub fn draw_panel(
    c: &mut Client,
    draw: &mut dyn DrawContext,
    host: &dyn ClientHost,
    mouse: [f32; 2],
) {
    let [w, h] = draw.size();
    draw.fill([0.0, 0.0, w, h], BACK);
    let (Some(stack), Some((instrument, quality, wear))) = (held_stack(host), held(host)) else {
        centred(draw, "Prends un instrument en main.", h / 2.0, TEXT);
        return;
    };
    let Some((_, rarity)) = identify(&stack) else {
        return;
    };
    let l = layout([w, h]);
    draw.fill(
        [
            l.left - 8.0,
            l.top - 8.0,
            l.column * 2.0 + 24.0,
            (h - 16.0).min(250.0),
        ],
        BOX,
    );
    // The instrument: quality, wear, enchantments.
    let mut y = l.top;
    let mut line = |draw: &mut dyn DrawContext, text: &str, color: u32| {
        draw.text(text, [l.left, y], color, false);
        y += LINE;
    };
    line(
        draw,
        &format!("{} — {}", instrument.name(), rarity.name()),
        TITLE,
    );
    let max = rarity.durability();
    let used = stack.damage().min(max);
    let state = match wear {
        Wear::Fine => "en bon état",
        Wear::Dented => "poqué",
        Wear::VeryDented => "très poqué",
        Wear::Broken => "hors d'usage",
    };
    line(draw, &format!("Usure : {used} / {max}, {state}"), TEXT);
    let roman = |n: u8| ["", " I", " II", " III"][usize::from(n.min(3))];
    let shine = enchantment_level(&stack, "instruments:lustre");
    let accuracy = enchantment_level(&stack, "instruments:justesse");
    line(
        draw,
        &format!(
            "Son : niveau {} sur 5{}",
            quality.tier + 1,
            if shine > 0 {
                format!(" (Lustré{})", roman(shine))
            } else {
                String::new()
            }
        ),
        GREY,
    );
    line(
        draw,
        &format!(
            "Fausses notes : {:.0} %{}",
            quality.wrong * 100.0,
            if accuracy > 0 {
                format!(" (Justesse{})", roman(accuracy))
            } else {
                String::new()
            }
        ),
        GREY,
    );
    if instrument.is_drum() {
        line(draw, "", GREY);
        line(draw, "Touches :", TITLE);
        for (n, hit) in instrument.hits().iter().enumerate() {
            line(draw, &format!("{} : {}", n + 1, hit.name()), TEXT);
        }
        if instrument.takes_accessories() {
            line(draw, "Accessoires (Alt + 1 à 5) :", TITLE);
            for (n, slot) in accessories(&stack).into_iter().enumerate() {
                let (said, color) = match slot {
                    Slot::Mounted(Accessory::HiHat) => {
                        ("Charleston (Maj : ouvert)".to_owned(), TEXT)
                    }
                    Slot::Mounted(a) => (a.name().to_owned(), TEXT),
                    Slot::Free => ("libre".to_owned(), GREY),
                    Slot::Locked => (format!("fermé, {}", opened_by(n + 1)), GREY),
                };
                line(draw, &format!("{} : {said}", n + 1), color);
            }
        }
    } else {
        let (low, high) = playable(instrument, quality.octave);
        let octaves = if quality.octave > 0 {
            format!(" (Octave{})", roman(quality.octave))
        } else {
            String::new()
        };
        line(
            draw,
            &format!(
                "Tessiture : {} à {}{octaves}",
                note_name(low),
                note_name(high)
            ),
            GREY,
        );
        let scale = scale_of(&stack);
        let shift = instrument.transposition();
        line(draw, "", GREY);
        line(draw, &format!("Gamme : {} (concert)", scale.name(0)), TITLE);
        line(
            draw,
            &format!("= {} ({})", scale.name(shift), instrument.in_key()),
            TEXT,
        );
        let (tonics, modes) = scale_buttons(&l, scale_top(&l));
        for (n, rect) in tonics.iter().enumerate() {
            button(draw, *rect, NOTE_NAMES[n], mouse, scale.tonic as usize == n);
        }
        for (n, rect) in modes.iter().enumerate() {
            button(
                draw,
                *rect,
                MODE_NAMES[n],
                mouse,
                scale.mode.index() as usize == n,
            );
        }
        // The keys and their notes, as they sound and as written.
        let y = scale_top(&l) + 58.0;
        let width = l.column / 4.0;
        for degree in 0..8u8 {
            let Some(key) = instrument.scale_note(scale, degree, 0, false) else {
                continue;
            };
            let (c, r) = (f32::from(degree % 4), f32::from(degree / 4));
            let x = l.left + c * width;
            let top = y + r * 2.0 * LINE;
            draw.text(
                &format!("{} {}", degree + 1, note_name(key)),
                [x, top],
                TEXT,
                false,
            );
            if shift > 0 {
                let written = note_name(key + shift);
                draw.text(&format!("  {written}"), [x, top + LINE - 1.0], GREY, false);
            }
        }
        if shift > 0 {
            let said = "en blanc : le son ; en gris : l'écrit";
            draw.text(said, [l.left, y + 4.0 * LINE], GREY, false);
        }
    }

    // The tunes, the stats, the band, the keys.
    let mut y = l.top;
    let mut line = |draw: &mut dyn DrawContext, text: &str, color: u32| {
        draw.text(text, [l.right, y], color, false);
        y += LINE;
    };
    line(draw, &format!("Morceaux {} :", instrument.on_it()), TITLE);
    // Only the tunes with a part for it: the others it sits out.
    let parts: Vec<(usize, &Tune)> = c
        .tunes
        .iter()
        .enumerate()
        .filter(|(_, t)| t.has_part(instrument))
        .map(|(n, t)| (n, &**t))
        .collect();
    for (n, tune) in parts.iter().take(7) {
        let (said, color) = if c.knows(*n, instrument) {
            ("connu".to_owned(), TEXT)
        } else {
            (reading_said(c, *n, instrument), GREY)
        };
        line(draw, &format!("{} — {said}", tune.name), color);
    }
    if parts.is_empty() {
        line(draw, "aucun pour l'instant", GREY);
    } else if parts.len() > 7 {
        line(draw, &format!("… et {} autres", parts.len() - 7), GREY);
    }
    y += 4.0;
    let mut line = |draw: &mut dyn DrawContext, text: &str, color: u32| {
        draw.text(text, [l.right, y], color, false);
        y += LINE;
    };
    line(draw, &format!("Tes stats {} :", instrument.on_it()), TITLE);
    match c.mine.map(|m| m[usize::from(instrument.index())]) {
        Some(m) => {
            line(
                draw,
                &format!("{} de jeu, {} notes", duration(m.seconds), m.notes),
                TEXT,
            );
            let best = c
                .mine
                .iter()
                .flatten()
                .map(|m| m.best_teuf)
                .max()
                .unwrap_or(0);
            line(
                draw,
                &format!("Record de teuf : {} (tous : {best})", m.best_teuf),
                TEXT,
            );
        }
        None => line(draw, "…", GREY),
    }
    y += 4.0;
    let mut line = |draw: &mut dyn DrawContext, text: &str, color: u32| {
        draw.text(text, [l.right, y], color, false);
        y += LINE;
    };
    line(draw, "Fanfare :", TITLE);
    match c.my_session(host) {
        Some(session) => {
            let (bar, bars) = bar_of(session, c.now);
            line(
                draw,
                &format!("« {} », mesure {bar}/{bars}", session.tune().name),
                TEXT,
            );
            let teuf = teuf::whole(session.teuf);
            line(
                draw,
                &format!(
                    "{} musicien{}, teuf {teuf} ({})",
                    session.members.len(),
                    if session.members.len() > 1 { "s" } else { "" },
                    teuf::label(teuf)
                ),
                TEXT,
            );
            let me = host.local_player().map(|p| p.entity().id());
            if let Some(m) = session.members.iter().find(|m| Some(m.entity) == me) {
                let voices = session.tune().voices(m.instrument);
                if voices > 1 {
                    let part = part_label(m.instrument, m.voice, voices);
                    line(draw, &format!("Ta partie : {part}"), TEXT);
                }
            }
            let record = match &c.record {
                Some((teuf, players)) => {
                    format!("Record du serveur : {teuf}, {}", by_whom(players))
                }
                None => "Record du serveur : aucun encore".to_owned(),
            };
            line(draw, &record, GREY);
        }
        None => line(draw, "Tu ne joues pas de morceau.", GREY),
    }
    y += 4.0;
    let mut line = |draw: &mut dyn DrawContext, text: &str, color: u32| {
        draw.text(text, [l.right, y], color, false);
        y += LINE;
    };
    line(draw, "Touches :", TITLE);
    if instrument.is_drum() {
        let hits = instrument.hits().len();
        line(
            draw,
            &format!("1 à {hits} : frappes, clic droit : rejouer"),
            GREY,
        );
        if instrument.takes_accessories() {
            line(draw, "Alt + 1 à 5 : accessoires", GREY);
        }
    } else if instrument.is_struck() {
        line(draw, "1 à 8 : notes, clic droit : rejouer", GREY);
        line(draw, "note maintenue : roulement", GREY);
        line(draw, "Alt : dièse, ↑ ↓ ou Pg↑ Pg↓ : octave", GREY);
        line(draw, "Maj : l'octave la plus loin", GREY);
    } else {
        line(draw, "1 à 8 : notes, clic droit : rejouer", GREY);
        line(draw, "Alt : dièse, ↑ ↓ ou Pg↑ Pg↓ : octave", GREY);
        line(draw, "Maj : l'octave la plus loin", GREY);
    }
    line(
        draw,
        &format!(
            "{} : morceaux, {} : ce panneau",
            key_name(host, TUNES_KEY),
            key_name(host, PANEL_KEY)
        ),
        GREY,
    );
}

/// The bar a session is at, and how many it has.
fn bar_of(session: &Session, now: i64) -> (u32, u32) {
    let tune = session.tune();
    let length = i64::from(tune.ticks()).max(1);
    let since = (now - session.start).max(0);
    let offset = if tune.looping {
        since % length
    } else {
        since.min(length - 1)
    };
    let bar = tune.bars.partition_point(|b| i64::from(*b) <= offset) as u32;
    (bar.clamp(1, tune.bar_count().max(1)), tune.bar_count())
}

/// "45 s", "12 min", "3 h 05".
fn duration(seconds: u32) -> String {
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min", seconds / 60),
        _ => format!("{} h {:02}", seconds / 3600, seconds / 60 % 60),
    }
}

pub fn panel_click(host: &mut dyn ClientHost, size: [f32; 2], mouse: [f32; 2]) {
    let (Some(stack), Some((instrument, _, _))) = (held_stack(&*host), held(&*host)) else {
        return;
    };
    if instrument.is_drum() {
        return;
    }
    let l = layout(size);
    let scale = scale_of(&stack);
    let (tonics, modes) = scale_buttons(&l, scale_top(&l));
    let chosen = if let Some(n) = tonics.iter().position(|r| inside(*r, mouse)) {
        Scale::new(n as u8, scale.mode)
    } else if let Some(n) = modes.iter().position(|r| inside(*r, mouse)) {
        Mode::from_index(n as u8).map(|mode| Scale { mode, ..scale })
    } else {
        None
    };
    if let Some(chosen) = chosen.filter(|s| *s != scale) {
        send(host, proto::SCALE, vec![chosen.tonic, chosen.mode.index()]);
    }
}

// ---- The HUD ----

/// With an instrument in hand: the band's teuf while playing in one, or
/// the band close by and whether one can join it.
pub fn hud(c: &Client, host: &dyn ClientHost, draw: &mut dyn DrawContext, corners: &mut Corners) {
    let Some((instrument, _, _)) = held(host) else {
        return;
    };
    let me = host.local_player().map(|p| p.entity().id());
    if let Some(session) = c.my_session(host) {
        let reading = session
            .members
            .iter()
            .any(|m| Some(m.entity) == me && m.reading);
        let teuf = teuf::whole(c.teuf);
        let label = teuf::label(teuf);
        let value = format!("Teuf {teuf}");
        let width = 3.0 + draw.text_width(&value) + 50.0 + draw.text_width(label) + 4.0;
        let height = if reading { 24.0 } else { 14.0 };
        let (x, y) = corners.place(Corner::BottomRight, width, height);
        draw.fill([x, y, width, height], 0x7800_0000);
        draw.text(&value, [x + 3.0, y + 3.0], TITLE, true);
        // No top: the bar fills a step of `STEP` at a time, each step its
        // colour over the last one's.
        let bar = [x + 7.0 + draw.text_width(&value), y + 5.0, 40.0, 4.0];
        let step = (teuf / STEP) as usize;
        let back = match step {
            0 => 0xff30_3030,
            n => STEPS[(n - 1).min(STEPS.len() - 1)],
        };
        draw.fill(bar, back);
        let filled = (teuf % STEP) as f32 / STEP as f32;
        let color = STEPS[step.min(STEPS.len() - 1)];
        draw.fill([bar[0], bar[1], bar[2] * filled, bar[3]], color);
        draw.text(label, [bar[0] + bar[2] + 4.0, y + 3.0], TEXT, true);
        if reading {
            draw.text("tu déchiffres", [x + 3.0, y + 13.0], GREY, true);
        }
        return;
    }
    let Some(session) = c.near_session(host) else {
        return;
    };
    let name = &session.tune().name;
    let said = if c.knows(session.tune, instrument) {
        format!("{} : jouer avec « {name} »", key_name(host, TUNES_KEY))
    } else if c.reading {
        format!("{} : déchiffrer « {name} »", key_name(host, TUNES_KEY))
    } else {
        format!("Tu ne connais pas « {name} »")
    };
    let width = draw.text_width(&said) + 8.0;
    let (x, y) = corners.place(Corner::BottomRight, width, 13.0);
    draw.fill([x, y, width, 13.0], 0x7800_0000);
    draw.text(&said, [x + 4.0, y + 3.0], TEXT, true);
}

/// "Kero", "Kero et 3 autres": a record's players, short.
fn by_whom(players: &[String]) -> String {
    match players {
        [] => "personne".to_owned(),
        [one] => one.clone(),
        [first, rest @ ..] => {
            let s = if rest.len() > 1 { "s" } else { "" };
            format!("{first} et {} autre{s}", rest.len())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tunes::Tunes;

    #[test]
    fn rows_and_buttons_fit_and_are_found() {
        let rows = tune_rows([427.0, 240.0], 7);
        assert_eq!(rows.len(), 7);
        assert!(rows.iter().all(|r| r[1] + r[3] <= 240.0 && r[0] >= 0.0));
        let many = tune_rows([427.0, 240.0], 30);
        assert!(
            many.iter()
                .all(|r| r[1] + r[3] <= 240.0 && r[0] + r[2] <= 427.0)
        );
        let l = layout([427.0, 240.0]);
        let (tonics, modes) = scale_buttons(&l, scale_top(&l));
        assert_eq!((tonics.len(), modes.len()), (12, 6));
        assert!(modes.iter().all(|r| r[1] + r[3] < 240.0));
        assert!(inside(
            tonics[11],
            [tonics[11][0] + 1.0, tonics[11][1] + 1.0]
        ));
    }

    #[test]
    fn the_bar_a_band_is_at() {
        let tune = Tunes::default().get(2).unwrap().clone();
        let bar = i64::from(tune.bars[1]);
        let session = Session {
            id: 1,
            tune: 2,
            music: tune,
            start: 100,
            members: Vec::new(),
            teuf: 0.0,
        };
        assert_eq!(bar_of(&session, 100), (1, 8));
        assert_eq!(bar_of(&session, 100 + 3 * bar + 1), (4, 8));
        assert_eq!(bar_of(&session, 100 + 8 * bar), (1, 8));
    }
}
