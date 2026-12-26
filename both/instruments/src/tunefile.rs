//! The server's own tunes: `instruments/tunes/*.toml` in the server's
//! folder, read when it starts. Their format is in MORCEAUX.md. A file that
//! is wrong is left out, with what is wrong in the log.
use crate::tunes::{self, Source, Tune};
use std::path::Path;

/// The biggest file read.
pub const MAX_BYTES: u64 = 256 * 1024;
/// The format this mod reads.
const FORMAT: i64 = 1;

/// The tunes of `dir`, by file name; Err for each file left out.
pub fn load_dir(dir: &Path) -> Vec<(String, Result<Tune, String>)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|path| {
            let name = path
                .file_name()
                .map_or(String::new(), |n| n.to_string_lossy().into_owned());
            (name, load_file(&path))
        })
        .collect()
}

fn load_file(path: &Path) -> Result<Tune, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err(format!("{size} bytes, at most {MAX_BYTES}"));
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    read(&text)
}

/// Reads and compiles one file.
pub fn read(text: &str) -> Result<Tune, String> {
    tunes::compile(&source(text)?)
}

/// The tune a file writes, not compiled yet.
pub fn source(text: &str) -> Result<Source, String> {
    let mut source = Source {
        grid: 4,
        ..Source::default()
    };
    let mut seen: Vec<String> = Vec::new();
    for entry in parse(text)? {
        let Entry {
            table,
            key,
            value,
            line,
        } = entry;
        let at = |what: &str| format!("line {line}: {what}");
        // `trumpet_1` is `trumpet`.
        let key = match tunes::read_part_name(&key) {
            Some((instrument, Some(0))) if table.as_deref() == Some("parts") => {
                instrument.id().to_owned()
            }
            _ => key,
        };
        let full = match &table {
            Some(t) => format!("{t}.{key}"),
            None => key.clone(),
        };
        if seen.contains(&full) {
            return Err(at(&format!("{full} given twice")));
        }
        seen.push(full.clone());
        match (table.as_deref(), key.as_str()) {
            (None, "format") => match value {
                Value::Int(FORMAT) => {}
                _ => return Err(at(&format!("format = {FORMAT} is the only one read"))),
            },
            (None, "id") => source.id = string(value).ok_or_else(|| at("id is a string"))?,
            (None, "name") => source.name = string(value).ok_or_else(|| at("name is a string"))?,
            (None, "looping") => match value {
                Value::Bool(b) => source.looping = b,
                _ => return Err(at("looping is true or false")),
            },
            (None, "tempo") => {
                source.tempo = pairs(value).ok_or_else(|| at("tempo = [[bar, tempo], …]"))?
            }
            (None, "meter") => {
                source.meter = pairs(value).ok_or_else(|| at("meter = [[bar, steps], …]"))?
            }
            (None, "grid") => match value {
                Value::Int(n) if tunes::GRIDS.iter().any(|g| i64::from(*g) == n) => {
                    source.grid = n as u32
                }
                _ => return Err(at(&format!("grid is one of {:?}", tunes::GRIDS))),
            },
            (Some("parts"), name) => {
                let (instrument, voice) = tunes::read_part_name(name)
                    .ok_or_else(|| at(&format!("no instrument {name}")))?;
                let voice = usize::from(voice.unwrap_or(0));
                let parts = &mut source.parts[usize::from(instrument.index())];
                if parts.len() <= voice {
                    parts.resize(voice + 1, String::new());
                }
                parts[voice] = string(value).ok_or_else(|| at("a part is a string"))?;
            }
            _ => return Err(at(&format!("unknown key {full}"))),
        }
    }
    for key in ["format", "id", "name", "looping", "tempo", "meter"] {
        if !seen.iter().any(|s| s == key) {
            return Err(format!("{key} is missing"));
        }
    }
    Ok(source)
}

fn string(value: Value) -> Option<String> {
    match value {
        Value::Str(s) => Some(s),
        _ => None,
    }
}

/// `[[1, 180], [33, 160]]`.
fn pairs(value: Value) -> Option<Vec<(u32, u32)>> {
    let Value::Array(list) = value else {
        return None;
    };
    list.into_iter()
        .map(|pair| match pair {
            Value::Array(p) => match p[..] {
                [Value::Int(a), Value::Int(b)] => {
                    Some((u32::try_from(a).ok()?, u32::try_from(b).ok()?))
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

// ---- The little TOML it takes ----

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Str(String),
    Int(i64),
    Bool(bool),
    Array(Vec<Value>),
}

struct Entry {
    table: Option<String>,
    key: String,
    value: Value,
    line: usize,
}

/// `key = value` lines and `[table]` headers; strings (basic, literal and
/// their multi-line kinds), integers, booleans and arrays. Floats, dates,
/// dotted keys and inline tables are refused.
fn parse(text: &str) -> Result<Vec<Entry>, String> {
    let mut p = Parser {
        chars: text.chars().collect(),
        at: 0,
        line: 1,
    };
    let mut table = None;
    let mut entries = Vec::new();
    loop {
        p.blank(true);
        let Some(c) = p.peek() else {
            return Ok(entries);
        };
        let line = p.line;
        if c == '[' {
            p.at += 1;
            p.spaces();
            let name = p.key()?;
            p.spaces();
            p.expect(']')?;
            table = Some(name);
        } else {
            let key = p.key()?;
            p.spaces();
            p.expect('=')?;
            p.spaces();
            let value = p.value()?;
            entries.push(Entry {
                table: table.clone(),
                key,
                value,
                line,
            });
        }
        p.spaces();
        p.comment();
        match p.peek() {
            None => {}
            Some('\n') => {}
            Some('\r') if p.chars.get(p.at + 1) == Some(&'\n') => {}
            Some(c) => return Err(p.error(&format!("unexpected {c:?}"))),
        }
    }
}

struct Parser {
    chars: Vec<char>,
    at: usize,
    line: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn starts(&self, s: &str) -> bool {
        s.chars()
            .enumerate()
            .all(|(n, c)| self.chars.get(self.at + n) == Some(&c))
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += 1;
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }

    fn error(&self, what: &str) -> String {
        format!("line {}: {what}", self.line)
    }

    fn expect(&mut self, c: char) -> Result<(), String> {
        if self.peek() == Some(c) {
            self.at += 1;
            Ok(())
        } else {
            Err(self.error(&format!("{c:?} expected")))
        }
    }

    fn spaces(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.at += 1;
        }
    }

    fn comment(&mut self) {
        if self.peek() == Some('#') {
            while !matches!(self.peek(), None | Some('\n')) {
                self.at += 1;
            }
        }
    }

    /// Spaces and comments, and new lines with `lines`.
    fn blank(&mut self, lines: bool) {
        loop {
            self.spaces();
            self.comment();
            match self.peek() {
                Some('\n' | '\r') if lines => {
                    self.bump();
                }
                _ => return,
            }
        }
    }

    fn key(&mut self) -> Result<String, String> {
        let mut key = String::new();
        while let Some(c) = self
            .peek()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        {
            key.push(c);
            self.at += 1;
        }
        if key.is_empty() {
            return Err(self.error("a key expected"));
        }
        Ok(key)
    }

    fn value(&mut self) -> Result<Value, String> {
        match self.peek() {
            Some('"') if self.starts("\"\"\"") => self.long_string('"'),
            Some('\'') if self.starts("'''") => self.long_string('\''),
            Some('"') => self.string('"'),
            Some('\'') => self.string('\''),
            Some('[') => {
                self.at += 1;
                let mut list = Vec::new();
                loop {
                    self.blank(true);
                    if self.peek() == Some(']') {
                        self.at += 1;
                        return Ok(Value::Array(list));
                    }
                    list.push(self.value()?);
                    self.blank(true);
                    match self.bump() {
                        Some(',') => {}
                        Some(']') => return Ok(Value::Array(list)),
                        _ => return Err(self.error("',' or ']' expected")),
                    }
                }
            }
            Some('t') if self.starts("true") => {
                self.at += 4;
                Ok(Value::Bool(true))
            }
            Some('f') if self.starts("false") => {
                self.at += 5;
                Ok(Value::Bool(false))
            }
            Some(c) if c.is_ascii_digit() || c == '-' || c == '+' => {
                let mut number = String::new();
                while let Some(c) = self
                    .peek()
                    .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '+' | '_' | '.'))
                {
                    number.push(c);
                    self.at += 1;
                }
                number
                    .replace('_', "")
                    .parse()
                    .map(Value::Int)
                    .map_err(|_| self.error(&format!("{number}: whole numbers only")))
            }
            _ => Err(self.error("a value expected")),
        }
    }

    /// `"…"` with its escapes, or `'…'` as it is.
    fn string(&mut self, quote: char) -> Result<Value, String> {
        self.at += 1;
        let mut out = String::new();
        loop {
            match self.bump() {
                None | Some('\n') => return Err(self.error("unclosed string")),
                Some(c) if c == quote => return Ok(Value::Str(out)),
                Some('\\') if quote == '"' => out.push(self.escape()?),
                Some(c) => out.push(c),
            }
        }
    }

    /// `"""…"""` or `'''…'''`, the new line just after the opening left out.
    fn long_string(&mut self, quote: char) -> Result<Value, String> {
        self.at += 3;
        if self.starts("\r\n") {
            self.at += 1;
        }
        if self.peek() == Some('\n') {
            self.bump();
        }
        let end: String = std::iter::repeat_n(quote, 3).collect();
        let mut out = String::new();
        loop {
            if self.starts(&end) {
                self.at += 3;
                return Ok(Value::Str(out));
            }
            match self.bump() {
                None => return Err(self.error("unclosed string")),
                Some('\\') if quote == '"' => {
                    if matches!(self.peek(), Some('\n' | '\r' | ' ' | '\t')) {
                        // A line ending backslash: the blanks after it go.
                        while matches!(self.peek(), Some('\n' | '\r' | ' ' | '\t')) {
                            self.bump();
                        }
                    } else {
                        out.push(self.escape()?);
                    }
                }
                Some(c) => out.push(c),
            }
        }
    }

    fn escape(&mut self) -> Result<char, String> {
        match self.bump() {
            Some('"') => Ok('"'),
            Some('\\') => Ok('\\'),
            Some('n') => Ok('\n'),
            Some('t') => Ok('\t'),
            Some('r') => Ok('\r'),
            _ => Err(self.error("unknown escape")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument::Instrument;

    const EXAMPLE: &str = include_str!("../../../scripts/morceaux/au_clair_de_la_lune.toml");

    #[test]
    fn the_example_reads_and_compiles() {
        let tune = read(EXAMPLE).unwrap();
        assert_eq!(tune.id, "au_clair_de_la_lune");
        assert_eq!(tune.name, "Au clair de la lune");
        assert!(!tune.part(Instrument::Trumpet, 0).is_empty());
        assert!(tune.bar_count() >= 8);
    }

    #[test]
    fn a_file_in_the_given_format() {
        let text = r#"
format = 1                  # refuse any other value
id = "test_tune"
name = "Essai"
looping = false
tempo = [[1, 180]]
meter = [
  [1, 16],   # four quarters
]
[parts]
trumpet = """
| Bb4:2 C5 D5:4 -:8 | @f F5:4~ F5:4 -:8 |
"""
trombone = ""
snare_drum = '| S:4 S S S | S:16 |'
"#;
        let source = source(text).unwrap();
        assert_eq!(source.tempo, [(1, 180)]);
        assert_eq!(source.meter, [(1, 16)]);
        assert!(source.parts[0][0].contains("@f F5:4~"));
        let tune = tunes::compile(&source).unwrap();
        assert!(tune.part(Instrument::Trombone, 0).is_empty());
        assert_eq!(tune.voices(Instrument::Trombone), 0);
        assert_eq!(tune.part(Instrument::Trumpet, 0).len(), 4);
        assert_eq!(tune.bar_count(), 2);
    }

    #[test]
    fn numbered_parts_and_a_grid() {
        let text = "format = 1\nid = \"a\"\nname = \"A\"\nlooping = true\n\
                    tempo = [[1, 120]]\nmeter = [[1, 24]]\ngrid = 6\n[parts]\n\
                    trumpet = \"| C5:24 |\"\ntrumpet_2 = \"| A4:12 A4 |\"\n\
                    snare_drum_2 = \"| S:24 |\"\nmarimba = \"| C6:2 D6 E6 F6:18 |\"\n";
        let tune = read(text).unwrap();
        assert_eq!(tune.voices(Instrument::Trumpet), 2);
        assert_eq!(tune.part(Instrument::Trumpet, 1).len(), 2);
        assert_eq!(tune.voices(Instrument::SnareDrum), 2);
        assert!(tune.part(Instrument::SnareDrum, 0).is_empty());
        assert_eq!(tune.part(Instrument::Marimba, 0).len(), 4);
        // 120 to the quarter: a bar of 4 quarters is 40 ticks, whatever the grid.
        assert_eq!(tune.bars, [0, 40]);
        let twice = text.replace("trumpet_2", "trumpet_1");
        assert!(
            read(&twice)
                .unwrap_err()
                .contains("parts.trumpet given twice")
        );
        assert!(read(&text.replace("grid = 6", "grid = 7")).is_err());
        assert!(read(&text.replace("trumpet_2", "trumpet_9")).is_err());
    }

    #[test]
    fn mistakes_are_named() {
        let good = "format = 1\nid = \"a\"\nname = \"A\"\nlooping = true\n\
                    tempo = [[1, 120]]\nmeter = [[1, 16]]\n[parts]\ntrumpet = \"| C5:16 |\"\n";
        assert!(read(good).is_ok());
        let broken = [
            (good.replace("format = 1", "format = 2"), "format"),
            (good.replace("looping = true\n", ""), "looping is missing"),
            (good.replace("120", "120.5"), "whole numbers"),
            (good.replace("trumpet", "kazoo"), "no instrument"),
            (good.replace("C5:16", "C5:12"), "trumpet, bar 1: 12 steps"),
            (good.replace("C5:16", "C9:16"), "range"),
            (format!("{good}id = \"b\"\n"), "no instrument id"),
            (
                good.replace("[parts]", "[voices]"),
                "unknown key voices.trumpet",
            ),
            (good.replace("name = \"A\"", "name = \"A"), "unclosed"),
            (good.replace("[[1, 120]]", "[[1, 500]]"), "40 to 300"),
            (format!("{good}trumpet = \"| C5:16 |\"\n"), "twice"),
        ];
        for (text, said) in broken {
            let e = read(&text).unwrap_err();
            assert!(e.contains(said), "{said}: {e}");
        }
    }

    #[test]
    fn files_are_read_from_a_folder() {
        let dir = std::env::temp_dir().join(format!("instruments-tunes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.toml"), EXAMPLE).unwrap();
        std::fs::write(dir.join("b.toml"), "format = 1").unwrap();
        std::fs::write(dir.join("c.txt"), "nothing").unwrap();
        let loaded = load_dir(&dir);
        assert_eq!(loaded.len(), 2);
        assert!(loaded[0].1.is_ok() && loaded[1].1.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
