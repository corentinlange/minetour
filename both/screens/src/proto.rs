//! What the server and a player's game say to each other about a screen's
//! menu. Numbers are big-endian, strings a u16 length then UTF-8.

use crate::screen::{MAX_LINES, Settings, Show};

/// Server to client: open the menu of a screen ([`Open`]).
pub const OPEN: &str = "screens:open";
/// Client to server: the settings chosen in it ([`Save`]).
pub const SAVE: &str = "screens:save";

/// The menu of the screen at `pos`: its size, its settings and the
/// leaderboards there are (id, title).
#[derive(Clone, Debug, PartialEq)]
pub struct Open {
    pub pos: [i32; 3],
    pub width: u8,
    pub height: u8,
    pub settings: Settings,
    pub boards: Vec<(String, String)>,
}

/// New settings for the screen at `pos`.
#[derive(Clone, Debug, PartialEq)]
pub struct Save {
    pub pos: [i32; 3],
    pub settings: Settings,
}

impl Open {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.pos(self.pos);
        w.0.push(self.width);
        w.0.push(self.height);
        w.settings(&self.settings);
        w.u16(self.boards.len().min(500) as u16);
        for (id, title) in self.boards.iter().take(500) {
            w.str(id);
            w.str(title);
        }
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Open> {
        let mut r = Reader(bytes);
        let pos = r.pos()?;
        let width = r.u8()?;
        let height = r.u8()?;
        let settings = r.settings()?;
        let mut boards = Vec::new();
        for _ in 0..r.u16()? {
            boards.push((r.str()?, r.str()?));
        }
        r.end(Open {
            pos,
            width,
            height,
            settings,
            boards,
        })
    }
}

impl Save {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.pos(self.pos);
        w.settings(&self.settings);
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Save> {
        let mut r = Reader(bytes);
        let pos = r.pos()?;
        let settings = r.settings()?;
        r.end(Save { pos, settings })
    }
}

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn u16(&mut self, n: u16) {
        self.0.extend_from_slice(&n.to_be_bytes());
    }

    fn u32(&mut self, n: u32) {
        self.0.extend_from_slice(&n.to_be_bytes());
    }

    fn pos(&mut self, pos: [i32; 3]) {
        for n in pos {
            self.0.extend_from_slice(&n.to_be_bytes());
        }
    }

    fn str(&mut self, s: &str) {
        // Far more than any string here holds, and under u16::MAX bytes.
        let s: String = s.chars().take(4000).collect();
        self.u16(s.len() as u16);
        self.0.extend_from_slice(s.as_bytes());
    }

    fn settings(&mut self, s: &Settings) {
        let show = Show::ALL.iter().position(|x| *x == s.show).unwrap_or(0);
        self.0.push(show as u8);
        self.str(&s.board);
        self.str(&s.title);
        self.0.push(s.lines.len().min(MAX_LINES) as u8);
        for line in s.lines.iter().take(MAX_LINES) {
            self.str(line);
        }
        self.u32(s.background);
        self.u32(s.ink);
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        if self.0.len() < n {
            return None;
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }

    fn pos(&mut self) -> Option<[i32; 3]> {
        let mut pos = [0; 3];
        for n in &mut pos {
            *n = i32::from_be_bytes(self.take(4)?.try_into().ok()?);
        }
        Some(pos)
    }

    fn str(&mut self) -> Option<String> {
        let n = self.u16()? as usize;
        String::from_utf8(self.take(n)?.to_vec()).ok()
    }

    fn settings(&mut self) -> Option<Settings> {
        let show = *Show::ALL.get(self.u8()? as usize)?;
        let board = self.str()?;
        let title = self.str()?;
        let count = self.u8()? as usize;
        if count > MAX_LINES {
            return None;
        }
        let mut lines = Vec::new();
        for _ in 0..count {
            lines.push(self.str()?);
        }
        Some(Settings {
            show,
            board,
            title,
            lines,
            background: self.u32()?,
            ink: self.u32()?,
        })
    }

    /// `value` when everything was read, none when bytes are left.
    fn end<T>(self, value: T) -> Option<T> {
        self.0.is_empty().then_some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings {
            show: Show::Board,
            board: "minecraft:deaths".into(),
            title: "Les plus maladroits".into(),
            lines: vec!["é".into(), "".into()],
            background: 0x10_1828,
            ink: 0xFE_D83D,
        }
    }

    #[test]
    fn open_reads_back() {
        let open = Open {
            pos: [-12, 70, 300_000],
            width: 3,
            height: 2,
            settings: settings(),
            boards: vec![("minecraft:play_time".into(), "Temps de jeu".into())],
        };
        assert_eq!(Open::read(&open.write()), Some(open));
    }

    #[test]
    fn save_reads_back_and_refuses_junk() {
        let save = Save {
            pos: [1, -2, 3],
            settings: settings(),
        };
        let bytes = save.write();
        assert_eq!(Save::read(&bytes), Some(save));
        assert_eq!(Save::read(&bytes[..bytes.len() - 1]), None);
        let mut longer = bytes.clone();
        longer.push(0);
        assert_eq!(Save::read(&longer), None);
        assert_eq!(Save::read(&[]), None);
    }
}
