//! What a screen block keeps: its place in its screen, the screen's
//! settings (every block of a screen has the same), and, on the top-left
//! block, what the server last worked out to show.
//!
//! All of it sits in one compound, `screen`, in the block entity's data,
//! and goes to clients as it is. A client merges what it gets into its
//! copy, so every key is written every time, and the rows are a list.

use mod_api::{Compound, Tag};

/// What a screen shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Show {
    /// A leaderboard of one stat.
    Board,
    /// A title and a few lines.
    #[default]
    Text,
    /// Who is online.
    Players,
    /// The time of day in the world.
    Clock,
}

impl Show {
    pub const ALL: [Show; 4] = [Show::Board, Show::Text, Show::Players, Show::Clock];

    pub fn id(self) -> &'static str {
        match self {
            Show::Board => "board",
            Show::Text => "text",
            Show::Players => "players",
            Show::Clock => "clock",
        }
    }

    pub fn parse(id: &str) -> Option<Show> {
        Show::ALL.into_iter().find(|s| s.id() == id)
    }

    /// Its name in the menu.
    pub fn label(self) -> &'static str {
        match self {
            Show::Board => "Classement",
            Show::Text => "Texte",
            Show::Players => "Joueurs",
            Show::Clock => "Heure",
        }
    }

    /// Whether the server works out what it shows (`View`).
    pub fn live(self) -> bool {
        matches!(self, Show::Board | Show::Players)
    }
}

pub const MAX_TITLE: usize = 32;
pub const MAX_LINE: usize = 40;
pub const MAX_LINES: usize = 4;
/// The most rows a leaderboard keeps.
pub const MAX_ROWS: usize = 10;

/// Colours a player can pick: a screen's own dark blue, then the 16 dyes
/// in the game's order (`DyeColor`), with their colours.
pub const COLOURS: [(&str, u32); 17] = [
    ("Écran", 0x10_1828),
    ("Blanc", 0xF9_FFFE),
    ("Orange", 0xF9_801D),
    ("Magenta", 0xC7_4EBD),
    ("Bleu clair", 0x3A_B3DA),
    ("Jaune", 0xFE_D83D),
    ("Vert clair", 0x80_C71F),
    ("Rose", 0xF3_8BAA),
    ("Gris", 0x47_4F52),
    ("Gris clair", 0x9D_9D97),
    ("Cyan", 0x16_9C9C),
    ("Violet", 0x89_32B8),
    ("Bleu", 0x3C_44AA),
    ("Marron", 0x83_5432),
    ("Vert", 0x5E_7C16),
    ("Rouge", 0xB0_2E26),
    ("Noir", 0x1D_1D21),
];

/// The dyes, in the same order as `COLOURS` after the first.
pub const DYES: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

pub const BACKGROUND: u32 = COLOURS[0].1;
pub const INK: u32 = COLOURS[1].1;

/// The name of a colour of `COLOURS`, or a plain one.
pub fn colour_name(rgb: u32) -> &'static str {
    COLOURS
        .iter()
        .find(|(_, c)| *c == rgb)
        .map_or("Autre", |(name, _)| name)
}

/// The colour after `rgb` in `COLOURS`.
pub fn next_colour(rgb: u32) -> u32 {
    let i = COLOURS.iter().position(|(_, c)| *c == rgb);
    COLOURS[i.map_or(0, |i| (i + 1) % COLOURS.len())].1
}

/// What a screen shows and how; every block of a screen keeps a copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub show: Show,
    /// The leaderboard's id (`Board`).
    pub board: String,
    /// The title; on a leaderboard, empty for the board's own.
    pub title: String,
    /// The text's lines (`Text`).
    pub lines: Vec<String>,
    pub background: u32,
    pub ink: u32,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            show: Show::Text,
            board: String::new(),
            title: "Écran".to_owned(),
            lines: vec![
                "Clic droit pour".to_owned(),
                "choisir quoi afficher".to_owned(),
            ],
            background: BACKGROUND,
            ink: INK,
        }
    }
}

impl Settings {
    /// Cuts what a player sent to what a screen keeps.
    pub fn tidy(mut self) -> Settings {
        self.board = clean(&self.board, 64);
        self.title = clean(&self.title, MAX_TITLE);
        self.lines.truncate(MAX_LINES);
        for line in &mut self.lines {
            *line = clean(line, MAX_LINE);
        }
        while self.lines.last().is_some_and(|l| l.trim().is_empty()) {
            self.lines.pop();
        }
        self.background &= 0xFF_FFFF;
        self.ink &= 0xFF_FFFF;
        self
    }
}

/// The settings a screen joined from blocks of other screens keeps: those
/// most of its blocks had, a new block's left aside; on a tie, the first
/// (from the top left).
pub fn vote<'a>(all: impl Iterator<Item = &'a Settings>) -> Settings {
    let fresh = Settings::default();
    let mut counts: Vec<(&Settings, usize)> = Vec::new();
    for s in all.filter(|s| **s != fresh) {
        match counts.iter_mut().find(|(c, _)| *c == s) {
            Some((_, n)) => *n += 1,
            None => counts.push((s, 1)),
        }
    }
    let mut best: Option<(&Settings, usize)> = None;
    for (s, n) in counts {
        if best.is_none_or(|(_, m)| n > m) {
            best = Some((s, n));
        }
    }
    best.map_or(fresh, |(s, _)| s.clone())
}

/// `text` without control characters or formatting codes (§), at most
/// `max` characters.
pub fn clean(text: &str, max: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control() && *c != '§')
        .take(max)
        .collect()
}

/// A leaderboard's row, or an online player: a name and what to show for
/// them; `value` sizes the row's bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub text: String,
    pub value: u64,
}

/// What the server worked out to show: a title and rows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub title: String,
    pub rows: Vec<Row>,
}

/// A screen block's data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub width: i32,
    pub height: i32,
    pub col: i32,
    pub row: i32,
    pub settings: Settings,
    /// On the top-left block of a live screen, once worked out.
    pub view: Option<View>,
}

impl Default for Block {
    /// A block alone: a screen of one.
    fn default() -> Block {
        Block {
            width: 1,
            height: 1,
            col: 0,
            row: 0,
            settings: Settings::default(),
            view: None,
        }
    }
}

const KEY: &str = "screen";

impl Block {
    pub fn is_origin(&self) -> bool {
        self.col == 0 && self.row == 0
    }

    /// From a block entity's data; a block without any is a screen of one.
    pub fn read(nbt: &Compound) -> Block {
        let Some(Tag::Compound(c)) = nbt.get(&KEY.into()) else {
            return Block::default();
        };
        let mut block = Block::default();
        let size = |key, max| int(c, key).filter(|n| (1..=max).contains(n));
        block.width = size("width", crate::plane::MAX_WIDTH).unwrap_or(1);
        block.height = size("height", crate::plane::MAX_HEIGHT).unwrap_or(1);
        block.col = int(c, "col").unwrap_or(0).clamp(0, block.width - 1);
        block.row = int(c, "row").unwrap_or(0).clamp(0, block.height - 1);
        let s = &mut block.settings;
        if let Some(show) = string(c, "show").and_then(|s| Show::parse(&s)) {
            s.show = show;
        }
        s.board = string(c, "board").unwrap_or_default();
        if let Some(title) = string(c, "title") {
            s.title = title;
        }
        if let Some(Tag::List(lines)) = c.get(&"lines".into()) {
            s.lines = lines.iter().filter_map(tag_string).collect();
        }
        s.background = int(c, "background").map_or(BACKGROUND, |n| n as u32);
        s.ink = int(c, "ink").map_or(INK, |n| n as u32);
        if matches!(c.get(&"has_view".into()), Some(Tag::Byte(1))) {
            let mut view = View {
                title: string(c, "view_title").unwrap_or_default(),
                rows: Vec::new(),
            };
            if let Some(Tag::List(rows)) = c.get(&"rows".into()) {
                for row in rows {
                    if let Tag::Compound(r) = row {
                        view.rows.push(Row {
                            name: string(r, "name").unwrap_or_default(),
                            text: string(r, "text").unwrap_or_default(),
                            value: match r.get(&"value".into()) {
                                Some(Tag::Long(n)) => (*n).max(0) as u64,
                                _ => 0,
                            },
                        });
                    }
                }
            }
            block.view = Some(view);
        }
        block
    }

    /// The block entity's data.
    pub fn write(&self) -> Compound {
        let s = &self.settings;
        let mut c = Compound::new();
        c.insert("width".into(), Tag::Int(self.width));
        c.insert("height".into(), Tag::Int(self.height));
        c.insert("col".into(), Tag::Int(self.col));
        c.insert("row".into(), Tag::Int(self.row));
        c.insert("show".into(), text(s.show.id()));
        c.insert("board".into(), text(&s.board));
        c.insert("title".into(), text(&s.title));
        let lines = s.lines.iter().map(|l| text(l)).collect();
        c.insert("lines".into(), Tag::List(lines));
        c.insert("background".into(), Tag::Int(s.background as i32));
        c.insert("ink".into(), Tag::Int(s.ink as i32));
        // Every key, every time: a client merges what it gets into what it has.
        let empty = View::default();
        let view = self.view.as_ref().unwrap_or(&empty);
        c.insert("has_view".into(), Tag::Byte(i8::from(self.view.is_some())));
        c.insert("view_title".into(), text(&view.title));
        let rows = view
            .rows
            .iter()
            .map(|r| {
                let mut row = Compound::new();
                row.insert("name".into(), text(&r.name));
                row.insert("text".into(), text(&r.text));
                row.insert(
                    "value".into(),
                    Tag::Long(r.value.min(i64::MAX as u64) as i64),
                );
                Tag::Compound(row)
            })
            .collect();
        c.insert("rows".into(), Tag::List(rows));
        Compound::from([(KEY.into(), Tag::Compound(c))])
    }
}

fn text(s: &str) -> Tag {
    Tag::String(s.into())
}

fn tag_string(tag: &Tag) -> Option<String> {
    match tag {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

fn string(c: &Compound, key: &str) -> Option<String> {
    c.get(&key.into()).and_then(tag_string)
}

fn int(c: &Compound, key: &str) -> Option<i32> {
    match c.get(&key.into()) {
        Some(Tag::Int(n)) => Some(*n),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_reads_back_as_written() {
        let block = Block {
            width: 3,
            height: 2,
            col: 1,
            row: 1,
            settings: Settings {
                show: Show::Board,
                board: "instruments:play_time".into(),
                title: "Les meilleurs".into(),
                lines: vec!["un".into(), "deux".into()],
                background: 0x3C_44AA,
                ink: 0xFE_D83D,
            },
            view: Some(View {
                title: "Temps de musique".into(),
                rows: vec![Row {
                    name: "Alice".into(),
                    text: "2 h 05".into(),
                    value: 7500,
                }],
            }),
        };
        assert_eq!(Block::read(&block.write()), block);
        // Without a view too: it is gone, not empty.
        let plain = Block {
            view: None,
            ..block
        };
        assert_eq!(Block::read(&plain.write()).view, None);
    }

    #[test]
    fn missing_or_odd_data_is_a_screen_of_one() {
        assert_eq!(Block::read(&Compound::new()), Block::default());
        let mut c = Compound::new();
        c.insert("width".into(), Tag::Int(99));
        c.insert("col".into(), Tag::Int(5));
        c.insert("show".into(), Tag::String("nonsense".into()));
        let nbt = Compound::from([("screen".into(), Tag::Compound(c))]);
        let block = Block::read(&nbt);
        assert_eq!((block.width, block.col), (1, 0));
        assert_eq!(block.settings.show, Show::Text);
    }

    #[test]
    fn tidy_cuts_what_a_player_sends() {
        let s = Settings {
            title: "§kTitre\u{7}".repeat(10),
            lines: vec![
                "a".repeat(100),
                "b".into(),
                " ".into(),
                "c".into(),
                "d".into(),
            ],
            background: 0xFF12_3456,
            ..Settings::default()
        }
        .tidy();
        assert_eq!(s.title.chars().count(), MAX_TITLE);
        assert!(!s.title.contains('§'));
        assert_eq!(s.lines.len(), MAX_LINES);
        assert_eq!(s.lines[0].len(), MAX_LINE);
        assert_eq!(s.background, 0x12_3456);
        // Blank lines at the end go.
        let s = Settings {
            lines: vec!["a".into(), " ".into()],
            ..Settings::default()
        }
        .tidy();
        assert_eq!(s.lines, vec!["a".to_owned()]);
    }

    #[test]
    fn a_joined_screen_keeps_what_most_of_it_showed() {
        let fresh = Settings::default();
        let red = Settings {
            background: 0xB0_2E26,
            ..Settings::default()
        };
        let blue = Settings {
            background: 0x3C_44AA,
            ..Settings::default()
        };
        // New blocks don't count, however many.
        let all = [&fresh, &fresh, &fresh, &blue, &red, &red];
        assert_eq!(vote(all.into_iter()), red);
        // A tie: the first.
        assert_eq!(vote([&blue, &red].into_iter()), blue);
        assert_eq!(vote([&fresh].into_iter()), fresh);
        assert_eq!(vote(std::iter::empty()), fresh);
    }

    #[test]
    fn colours_go_round() {
        assert_eq!(next_colour(BACKGROUND), INK);
        assert_eq!(next_colour(COLOURS[16].1), BACKGROUND);
        assert_eq!(next_colour(0x12_3456), BACKGROUND);
        assert_eq!(colour_name(0x3C_44AA), "Bleu");
        assert_eq!(DYES.len() + 1, COLOURS.len());
    }
}
