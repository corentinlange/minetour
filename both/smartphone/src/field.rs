//! A text field on the phone: what is typed, where the caret is, and
//! whether it takes the keys. The same for every field (a message, a
//! search, a photo's caption): clicked, it takes the keys; clicked
//! elsewhere or Escape, it lets them go, and its text stays.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Field {
    text: String,
    /// In characters, from the start.
    caret: usize,
    pub active: bool,
}

impl Field {
    /// A field holding `text`, without the keys.
    #[cfg(test)]
    pub fn filled(text: &str) -> Field {
        Field {
            text: text.to_owned(),
            caret: text.chars().count(),
            active: false,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Empties it; it keeps the keys if it had them.
    pub fn clear(&mut self) {
        self.text.clear();
        self.caret = 0;
    }

    /// Takes the keys, the caret at the end.
    pub fn activate(&mut self) {
        self.active = true;
        self.caret = self.text.chars().count();
    }

    /// Writes `c` at the caret, while the text has fewer than `max`
    /// characters. False when it didn't take the keys.
    pub fn typed(&mut self, c: char, max: usize) -> bool {
        if !self.active {
            return false;
        }
        if !c.is_control() && self.text.chars().count() < max {
            let at = self.byte(self.caret);
            self.text.insert(at, c);
            self.caret += 1;
        }
        true
    }

    /// The editing keys: Backspace, Delete, the arrows left and right,
    /// Home and End. False for any other key, or when it doesn't have them.
    pub fn key(&mut self, key: &str) -> bool {
        if !self.active {
            return false;
        }
        let len = self.text.chars().count();
        match key {
            "key.keyboard.backspace" if self.caret > 0 => {
                self.caret -= 1;
                let at = self.byte(self.caret);
                self.text.remove(at);
            }
            "key.keyboard.delete" if self.caret < len => {
                let at = self.byte(self.caret);
                self.text.remove(at);
            }
            "key.keyboard.left" => self.caret = self.caret.saturating_sub(1),
            "key.keyboard.right" => self.caret = (self.caret + 1).min(len),
            "key.keyboard.home" => self.caret = 0,
            "key.keyboard.end" => self.caret = len,
            "key.keyboard.backspace" | "key.keyboard.delete" => {}
            _ => return false,
        }
        true
    }

    /// The byte where character `chars` starts.
    fn byte(&self, chars: usize) -> usize {
        self.text
            .char_indices()
            .nth(chars)
            .map_or(self.text.len(), |(i, _)| i)
    }
}

/// `text` cut in lines of at most `room` characters, between words where
/// it can: each line as its first and last character, end excluded. Every
/// character is in a line (spaces stay at the end of theirs), so a caret
/// is always in one.
pub fn lines(text: &str, room: usize) -> Vec<(usize, usize)> {
    let room = room.max(1);
    let chars: Vec<char> = text.chars().collect();
    let mut lines = Vec::new();
    let mut start = 0;
    while chars.len() - start > room {
        let end = start + room;
        // After the last space that fits, or cut the word.
        let cut = (start + 1..=end)
            .rev()
            .find(|&i| chars[i - 1] == ' ')
            .unwrap_or(end);
        lines.push((start, cut));
        start = cut;
    }
    lines.push((start, chars.len()));
    lines
}

/// The line the caret is on, and how far into it.
pub fn caret_at(lines: &[(usize, usize)], caret: usize) -> (usize, usize) {
    for (i, &(start, end)) in lines.iter().enumerate() {
        let last = i + 1 == lines.len();
        if caret < end || (last && caret <= end) {
            return (i, caret.saturating_sub(start));
        }
    }
    (0, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(field: &mut Field, text: &str) {
        for c in text.chars() {
            field.typed(c, 20);
        }
    }

    #[test]
    fn writes_only_once_clicked() {
        let mut field = Field::default();
        assert!(!field.typed('a', 20));
        assert!(field.is_empty());
        field.activate();
        typed(&mut field, "salut");
        assert_eq!(field.text(), "salut");
        // Let go and taken again: the text stays, the caret at its end.
        field.active = false;
        assert!(!field.key("key.keyboard.backspace"));
        field.activate();
        typed(&mut field, " toi");
        assert_eq!(field.text(), "salut toi");
    }

    #[test]
    fn the_caret_moves_and_edits_where_it_is() {
        let mut field = Field::default();
        field.activate();
        typed(&mut field, "élan");
        field.key("key.keyboard.home");
        field.key("key.keyboard.right");
        typed(&mut field, "c");
        assert_eq!(field.text(), "éclan");
        field.key("key.keyboard.backspace");
        field.key("key.keyboard.delete");
        assert_eq!(field.text(), "éan");
        assert_eq!(field.caret(), 1);
        field.key("key.keyboard.end");
        field.key("key.keyboard.right");
        assert_eq!(field.caret(), 3);
        assert!(!field.key("key.keyboard.up"));
    }

    #[test]
    fn stops_at_the_most_it_takes() {
        let mut field = Field::default();
        field.activate();
        for _ in 0..30 {
            field.typed('x', 20);
        }
        assert_eq!(field.text().len(), 20);
        field.key("key.keyboard.backspace");
        assert!(field.typed('\n', 20));
        assert_eq!(field.text().len(), 19);
    }

    #[test]
    fn lines_keep_every_character() {
        let text = "un deux trois quatre";
        let cut = lines(text, 8);
        assert_eq!(cut, vec![(0, 8), (8, 14), (14, 20)]);
        let chars: Vec<char> = text.chars().collect();
        let first: String = chars[0..8].iter().collect();
        assert_eq!(first, "un deux ");
        // A word longer than a line is cut.
        assert_eq!(lines("abcdefghij", 4), vec![(0, 4), (4, 8), (8, 10)]);
        assert_eq!(lines("", 4), vec![(0, 0)]);
        assert_eq!(caret_at(&cut, 8), (1, 0));
        assert_eq!(caret_at(&cut, 20), (2, 6));
        assert_eq!(caret_at(&lines("", 4), 0), (0, 0));
    }
}
