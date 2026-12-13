//! Lays a screen out: rectangles and lines of text, in blocks from the
//! screen's top-left corner (x right, y down), the text as big as fits.
//! Text is measured in font pixels (a letter is 8 high); `size` is how
//! many blocks a font pixel is.

use crate::screen::{Block, Row, Show};

/// A letter's height, in font pixels.
const LETTER: f32 = 8.0;
/// The frame round the screen's face, in blocks.
pub const FRAME: f32 = 1.0 / 16.0;
const PADDING: f32 = 0.08;
/// The biggest text: a letter about two thirds of a block high.
const MAX_SIZE: f32 = 1.0 / 12.0;
const FRAME_COLOUR: u32 = 0x0B_0D12;
const MEDALS: [u32; 3] = [0xFF_D54A, 0xC9_D1D9, 0xD0_8C4A];

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// A filled rectangle; drawn in `layer` order, nearer the reader as it grows.
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rgb: u32,
        layer: u8,
    },
    /// A line of text, its top-left at `x`, `y`.
    Label {
        x: f32,
        y: f32,
        size: f32,
        text: String,
        rgb: u32,
    },
}

/// The time of day, for a clock: "14:05" and "Jour 12".
pub struct Clock {
    pub time: String,
    pub day: String,
}

/// "14:05" and "Jour 12" from the world's time of day, in ticks (0 is
/// 6 in the morning of the first day).
pub fn clock(day_time: i64) -> Clock {
    let t = day_time.rem_euclid(24_000);
    let minutes = (t * 60 / 1000 + 6 * 60) % (24 * 60);
    Clock {
        time: format!("{:02}:{:02}", minutes / 60, minutes % 60),
        day: format!("Jour {}", day_time.div_euclid(24_000) + 1),
    }
}

/// `a` towards `b` by `t` (0 to 1), each of red, green and blue.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let c = |shift: u32| {
        let a = ((a >> shift) & 255) as f32;
        let b = ((b >> shift) & 255) as f32;
        ((a + (b - a) * t).round() as u32).min(255) << shift
    };
    c(16) | c(8) | c(0)
}

/// How many rows of a leaderboard or names fit on a screen `height` high.
pub fn max_rows(height: i32) -> usize {
    (4 * height - 1).clamp(1, 10) as usize
}

/// Everything to draw on the screen of `block`, its top-left block's data.
/// `width` measures a line in font pixels; `clock` is for a clock.
pub fn layout(block: &Block, clock: Option<&Clock>, width: &dyn Fn(&str) -> f32) -> Vec<Item> {
    let (w, h) = (block.width as f32, block.height as f32);
    let s = &block.settings;
    let mut items = vec![
        Item::Rect {
            x: 0.0,
            y: 0.0,
            w,
            h,
            rgb: FRAME_COLOUR,
            layer: 0,
        },
        Item::Rect {
            x: FRAME,
            y: FRAME,
            w: w - 2.0 * FRAME,
            h: h - 2.0 * FRAME,
            rgb: s.background,
            layer: 1,
        },
    ];
    let inset = FRAME + PADDING;
    let area = Area {
        x: inset,
        y: inset,
        w: w - 2.0 * inset,
        h: h - 2.0 * inset,
    };
    let empty = crate::screen::View::default();
    let view = block.view.as_ref().unwrap_or(&empty);
    match s.show {
        Show::Board => {
            let title = if s.title.is_empty() {
                &view.title
            } else {
                &s.title
            };
            let rows: Vec<&Row> = view.rows.iter().take(max_rows(block.height)).collect();
            if rows.is_empty() {
                let line = if block.view.is_none() {
                    "…"
                } else if title.is_empty() {
                    "Choisis un classement"
                } else {
                    "Personne pour l'instant"
                };
                stack(
                    &mut items,
                    area,
                    s.ink,
                    title,
                    1.4,
                    &[line.to_owned()],
                    width,
                );
            } else {
                board(&mut items, area, s.background, s.ink, title, &rows, width);
            }
        }
        Show::Text => stack(&mut items, area, s.ink, &s.title, 1.5, &s.lines, width),
        Show::Players => {
            let title = if s.title.is_empty() {
                "Joueurs en ligne"
            } else {
                &s.title
            };
            let title = format!("{title} ({})", view.rows.len());
            let fit = max_rows(block.height);
            let mut names: Vec<String> = view.rows.iter().map(|r| r.name.clone()).collect();
            if names.len() > fit {
                let more = names.len() - (fit - 1);
                names.truncate(fit - 1);
                names.push(format!("et {more} autres"));
            } else if names.is_empty() {
                names.push("Personne".to_owned());
            }
            stack(&mut items, area, s.ink, &title, 1.3, &names, width);
        }
        Show::Clock => {
            if let Some(clock) = clock {
                let mut lines = Vec::new();
                if !s.title.is_empty() {
                    lines.push(s.title.clone());
                }
                lines.push(clock.day.clone());
                stack(&mut items, area, s.ink, &clock.time, 3.0, &lines, width);
            }
        }
    }
    items
}

#[derive(Clone, Copy)]
struct Area {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

/// A title `scale` times bigger than the lines under it, all centred.
fn stack(
    items: &mut Vec<Item>,
    area: Area,
    ink: u32,
    title: &str,
    scale: f32,
    lines: &[String],
    width: &dyn Fn(&str) -> f32,
) {
    const LINE: f32 = 10.0;
    let has_title = !title.is_empty();
    let mut height = lines.len() as f32 * LINE;
    if !lines.is_empty() {
        height -= LINE - LETTER;
    }
    if has_title {
        height += LETTER * scale + if lines.is_empty() { 0.0 } else { 6.0 };
    }
    let mut wide = lines.iter().map(|l| width(l)).fold(0.0, f32::max);
    if has_title {
        wide = wide.max(width(title) * scale);
    }
    if height <= 0.0 || wide <= 0.0 {
        return;
    }
    let size = fit(area, wide, height);
    let mut y = area.y + (area.h - height * size) / 2.0;
    let mut centred = |text: &str, size: f32, y: f32, rgb: u32| {
        items.push(Item::Label {
            x: area.x + (area.w - width(text) * size) / 2.0,
            y,
            size,
            text: text.to_owned(),
            rgb,
        });
    };
    if has_title {
        centred(title, size * scale, y, ink);
        y += (LETTER * scale + 6.0) * size;
    }
    for line in lines {
        centred(line, size, y, ink);
        y += LINE * size;
    }
}

/// A leaderboard: the title, a line under it, then a row a player with
/// their rank, name and value, over a bar as long as their value.
fn board(
    items: &mut Vec<Item>,
    area: Area,
    background: u32,
    ink: u32,
    title: &str,
    rows: &[&Row],
    width: &dyn Fn(&str) -> f32,
) {
    const TITLE: f32 = 1.25;
    const ROW: f32 = 11.0;
    const HEADER: f32 = LETTER * TITLE + 6.0;
    let ranks: Vec<String> = (1..=rows.len()).map(|i| format!("{i}.")).collect();
    let rank_w = ranks.iter().map(|r| width(r)).fold(0.0, f32::max);
    let name_w = rows.iter().map(|r| width(&r.name)).fold(0.0, f32::max);
    let text_w = rows.iter().map(|r| width(&r.text)).fold(0.0, f32::max);
    let wide = (rank_w + 4.0 + name_w + 10.0 + text_w).max(width(title) * TITLE);
    let height = HEADER + rows.len() as f32 * ROW - (ROW - LETTER);
    let size = fit(area, wide, height);
    let top = area.y + (area.h - height * size) / 2.0;
    items.push(Item::Label {
        x: area.x + (area.w - width(title) * TITLE * size) / 2.0,
        y: top,
        size: size * TITLE,
        text: title.to_owned(),
        rgb: ink,
    });
    items.push(Item::Rect {
        x: area.x,
        y: top + (LETTER * TITLE + 2.0) * size,
        w: area.w,
        h: (0.8 * size).max(0.008),
        rgb: mix(background, ink, 0.5),
        layer: 2,
    });
    let best = rows.iter().map(|r| r.value).max().unwrap_or(0);
    let bar = mix(background, ink, 0.16);
    let dim = mix(background, ink, 0.65);
    for (i, row) in rows.iter().enumerate() {
        let y = top + (HEADER + i as f32 * ROW) * size;
        if best > 0 && row.value > 0 {
            items.push(Item::Rect {
                x: area.x,
                y: y - 1.5 * size,
                w: area.w * (row.value as f32 / best as f32),
                h: (ROW - 1.0) * size,
                rgb: bar,
                layer: 2,
            });
        }
        let rank_rgb = MEDALS.get(i).copied().unwrap_or(dim);
        items.push(Item::Label {
            x: area.x + (rank_w - width(&ranks[i])) * size,
            y,
            size,
            text: ranks[i].clone(),
            rgb: rank_rgb,
        });
        items.push(Item::Label {
            x: area.x + (rank_w + 4.0) * size,
            y,
            size,
            text: row.name.clone(),
            rgb: ink,
        });
        items.push(Item::Label {
            x: area.x + area.w - width(&row.text) * size,
            y,
            size,
            text: row.text.clone(),
            rgb: ink,
        });
    }
}

/// The size that fits `wide` by `high` font pixels in `area`.
fn fit(area: Area, wide: f32, high: f32) -> f32 {
    (area.w / wide).min(area.h / high).min(MAX_SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{Settings, View};

    /// The game's font is about 6 pixels a letter.
    fn width(text: &str) -> f32 {
        text.chars().count() as f32 * 6.0
    }

    fn block(width: i32, height: i32, settings: Settings, view: Option<View>) -> Block {
        Block {
            width,
            height,
            col: 0,
            row: 0,
            settings,
            view,
        }
    }

    fn rows(n: usize) -> View {
        View {
            title: "Temps de jeu".into(),
            rows: (0..n)
                .map(|i| Row {
                    name: format!("Joueur{i}"),
                    text: format!("{} h", 40 - i),
                    value: (40 - i) as u64,
                })
                .collect(),
        }
    }

    /// Every rectangle and line of text inside the screen.
    fn inside(items: &[Item], w: f32, h: f32) {
        let eps = 1e-4;
        for item in items {
            let (x, y, iw, ih) = match item {
                Item::Rect { x, y, w, h, .. } => (*x, *y, *w, *h),
                Item::Label {
                    x, y, size, text, ..
                } => (*x, *y, width(text) * size, LETTER * size),
            };
            assert!(
                x >= -eps && y >= -eps && x + iw <= w + eps && y + ih <= h + eps,
                "{item:?} out of {w}x{h}"
            );
        }
    }

    fn labels(items: &[Item]) -> Vec<&str> {
        items
            .iter()
            .filter_map(|i| match i {
                Item::Label { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn everything_fits_at_every_size() {
        let shows = [
            (Show::Board, Some(rows(10))),
            (Show::Board, Some(rows(0))),
            (Show::Board, None),
            (Show::Text, None),
            (Show::Players, Some(rows(30))),
            (Show::Clock, None),
        ];
        let clock = clock(13_000);
        for (show, view) in shows {
            for (w, h) in [(1, 1), (2, 1), (1, 3), (3, 2), (8, 6), (8, 1)] {
                let settings = Settings {
                    show,
                    title: "Un titre assez long pour serrer".into(),
                    ..Settings::default()
                };
                let b = block(w, h, settings, view.clone());
                let items = layout(&b, Some(&clock), &width);
                inside(&items, w as f32, h as f32);
                assert!(!labels(&items).is_empty(), "{show:?} {w}x{h} shows nothing");
            }
        }
    }

    #[test]
    fn a_board_shows_as_many_rows_as_its_height_allows() {
        let settings = Settings {
            show: Show::Board,
            title: String::new(),
            ..Settings::default()
        };
        let small = layout(&block(2, 1, settings.clone(), Some(rows(10))), None, &width);
        // The title, then rank, name and value for 3 rows.
        assert_eq!(labels(&small).len(), 1 + 3 * 3);
        assert_eq!(labels(&small)[0], "Temps de jeu");
        let big = layout(&block(4, 3, settings, Some(rows(10))), None, &width);
        assert_eq!(labels(&big).len(), 1 + 10 * 3);
    }

    #[test]
    fn bars_follow_the_values() {
        let settings = Settings {
            show: Show::Board,
            ..Settings::default()
        };
        let items = layout(&block(4, 2, settings, Some(rows(4))), None, &width);
        let bars: Vec<f32> = items
            .iter()
            .filter_map(|i| match i {
                Item::Rect { w, layer: 2, .. } => Some(*w),
                _ => None,
            })
            // The line under the title first.
            .skip(1)
            .collect();
        assert_eq!(bars.len(), 4);
        // 40, 39, 38, 37 of the best's 40.
        assert!((bars[3] / bars[0] - 37.0 / 40.0).abs() < 1e-4);
    }

    #[test]
    fn many_players_end_with_how_many_more() {
        let settings = Settings {
            show: Show::Players,
            title: String::new(),
            ..Settings::default()
        };
        let items = layout(&block(2, 1, settings, Some(rows(12))), None, &width);
        let l = labels(&items);
        assert_eq!(l[0], "Joueurs en ligne (12)");
        assert_eq!(l.last(), Some(&"et 10 autres"));
        assert_eq!(l.len(), 1 + max_rows(1));
    }

    #[test]
    fn text_is_bigger_on_a_bigger_screen_but_not_huge() {
        let size = |w, h| {
            let items = layout(&block(w, h, Settings::default(), None), None, &width);
            items
                .iter()
                .find_map(|i| match i {
                    Item::Label { size, .. } => Some(*size),
                    _ => None,
                })
                .unwrap()
        };
        assert!(size(3, 2) > size(1, 1));
        assert!(size(8, 6) <= MAX_SIZE * 1.5 + 1e-6);
    }

    #[test]
    fn the_clock_reads_the_time_of_day() {
        let c = clock(0);
        assert_eq!((c.time.as_str(), c.day.as_str()), ("06:00", "Jour 1"));
        assert_eq!(clock(6000).time, "12:00");
        assert_eq!(clock(18_000).time, "00:00");
        assert_eq!(clock(13_250).time, "19:15");
        assert_eq!(clock(24_000 * 3 + 500).day, "Jour 4");
    }

    #[test]
    fn mixing_goes_from_one_colour_to_the_other() {
        assert_eq!(mix(0x000000, 0xFFFFFF, 0.0), 0x000000);
        assert_eq!(mix(0x000000, 0xFFFFFF, 1.0), 0xFFFFFF);
        assert_eq!(mix(0x102030, 0x203040, 0.5), 0x182838);
    }
}
