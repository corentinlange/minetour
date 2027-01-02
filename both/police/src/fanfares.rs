//! The server's own bands, one per file of `police/fanfares/` in its folder:
//!
//! ```toml
//! name = "Meute"
//! tunes = ["you_and_me", "saints"]
//! jacket = "#1E3C96"
//! musicians = 12
//! parts = ["trumpet", "trumpet_2", "snare_drum"]
//! ```
//!
//! Read when the server starts and again with `/fanfare recharger`. A file
//! that is wrong is named, in French for the operator, and changes nothing:
//! its band stays as it was.
use std::path::Path;

pub const DIR: &str = "police/fanfares";
const MAX_BYTES: u64 = 64 * 1024;
/// The most musicians a band may ask for.
const MOST: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Band {
    /// Its file's name, without `.toml`; empty for the one of the settings.
    pub id: String,
    /// The name the players see.
    pub name: Option<String>,
    /// It plays one of these (ids of the instruments mod's tunes).
    pub tunes: Vec<String>,
    /// Its jackets, 0xRRGGBB; red when none is given.
    pub jacket: Option<u32>,
    /// The most musicians it brings; None for one per part.
    pub most: Option<usize>,
    /// The parts of the tune it brings a musician for; every one when empty.
    pub parts: Vec<String>,
}

impl Band {
    /// The band of a server without files.
    pub fn playing(tune: &str) -> Self {
        Self {
            id: String::new(),
            name: None,
            tunes: vec![tune.to_owned()],
            jacket: None,
            most: None,
            parts: Vec::new(),
        }
    }

    /// Those of a tune's `parts` it plays; all of them when the tune has
    /// none it asks for.
    pub fn of(&self, parts: Vec<String>) -> Vec<String> {
        let mine = |p: &&String| self.parts.contains(p);
        let asked: Vec<String> = parts.iter().filter(mine).cloned().collect();
        if asked.is_empty() { parts } else { asked }
    }

    pub fn label(&self) -> &str {
        self.name.as_deref().unwrap_or("la fanfare")
    }
}

/// Reads the bands of `dir` again into `bands`: what to tell the operator,
/// a line for all then one per file that is wrong.
pub fn reload(bands: &mut Vec<Band>, dir: &Path) -> Vec<String> {
    let mut paths = Vec::new();
    match std::fs::read_dir(dir) {
        Ok(entries) => {
            for entry in entries {
                match entry {
                    Ok(entry) => paths.push(entry.path()),
                    Err(e) => return vec![format!("{DIR} : {e} ; rien n'a changé.")],
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return vec![format!("{DIR} : {e} ; rien n'a changé.")],
    }
    paths.retain(|p| p.extension().is_some_and(|e| e == "toml"));
    paths.sort();
    let (mut read, mut wrong) = (Vec::new(), Vec::new());
    for path in paths {
        let id = path
            .file_stem()
            .map_or(String::new(), |n| n.to_string_lossy().into_owned());
        match load(&id, &path) {
            Ok(band) => read.push(band),
            Err(e) => {
                let old = bands.iter().find(|b| b.id == id);
                let then = match old {
                    Some(_) => "l'ancienne version reste",
                    None => "fanfare ignorée",
                };
                wrong.push(format!("{id}.toml, {e} ; {then}."));
                read.extend(old.cloned());
            }
        }
    }
    *bands = read;
    let ids: Vec<&str> = bands.iter().map(|b| b.id.as_str()).collect();
    let mut lines = vec![if ids.is_empty() {
        format!("Aucune fanfare dans {DIR} : celle de happening_tune passera.")
    } else {
        format!("Fanfares relues : {} ({}).", ids.len(), ids.join(", "))
    }];
    lines.append(&mut wrong);
    lines
}

fn load(id: &str, path: &Path) -> Result<Band, String> {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-';
    if !(1..=32).contains(&id.len()) || !id.chars().all(plain) {
        return Err("nom de fichier : 32 caractères au plus parmi a-z, 0-9, _ et -".into());
    }
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err(format!("{size} octets, {MAX_BYTES} au plus"));
    }
    parse(
        id,
        &std::fs::read_to_string(path).map_err(|e| e.to_string())?,
    )
}

/// Whether `id` can be a tune's.
pub fn is_tune_id(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    (1..=32).contains(&id.len()) && id.chars().all(plain)
}

/// One file: `key = value` lines, a value a string, a number or an array of
/// strings, over several lines if need be.
pub fn parse(id: &str, text: &str) -> Result<Band, String> {
    let mut band = Band::playing("");
    band.id = id.to_owned();
    band.tunes.clear();
    let mut seen: Vec<String> = Vec::new();
    let mut lines = text.trim_start_matches('\u{feff}').lines().zip(1..);
    while let Some((line, n)) = lines.next() {
        let bad = |what: &str| format!("ligne {n} : {what}");
        let mut line = uncommented(line).trim().to_owned();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            return Err(bad("pas de [section] dans ce fichier"));
        }
        let (key, value) = line.split_once('=').ok_or_else(|| bad("clé = valeur"))?;
        let key = key.trim().to_owned();
        if value.trim_start().starts_with('[') {
            while !line.ends_with(']') {
                let (more, _) = lines.next().ok_or_else(|| bad("il manque un ]"))?;
                line += " ";
                line += uncommented(more).trim();
                line.truncate(line.trim_end().len());
            }
        }
        let value = line.split_once('=').map_or("", |(_, v)| v.trim());
        if seen.contains(&key) {
            return Err(bad(&format!("{key} est donné deux fois")));
        }
        match key.as_str() {
            "name" => {
                let name = string(value)
                    .map(|s| s.trim().to_owned())
                    .filter(|s| (1..=40).contains(&s.chars().count()))
                    .filter(|s| !s.chars().any(|c| c.is_control() || c == '§'))
                    .ok_or_else(|| bad("name : un nom entre guillemets, 40 caractères au plus"))?;
                band.name = Some(name);
            }
            "tunes" => {
                band.tunes = strings(value)
                    .filter(|t| !t.is_empty() && t.iter().all(|t| is_tune_id(t)))
                    .ok_or_else(|| {
                        bad("tunes : des identifiants de morceaux, [\"saints\", \"you_and_me\"]")
                    })?;
            }
            "jacket" => {
                let jacket = string(value)
                    .and_then(|s| s.strip_prefix('#').map(str::to_owned))
                    .filter(|s| s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit()))
                    .and_then(|s| u32::from_str_radix(&s, 16).ok())
                    .ok_or_else(|| bad("jacket : une couleur comme \"#1E3C96\""))?;
                band.jacket = Some(jacket);
            }
            "musicians" => {
                let most = value
                    .parse()
                    .ok()
                    .filter(|n| (1..=MOST).contains(n))
                    .ok_or_else(|| bad(&format!("musicians : de 1 à {MOST}")))?;
                band.most = Some(most);
            }
            "parts" => {
                band.parts = strings(value)
                    .filter(|p| !p.is_empty() && p.iter().all(|p| is_tune_id(p)))
                    .ok_or_else(|| bad("parts : des parties, [\"trumpet\", \"trumpet_2\"]"))?;
            }
            other => {
                return Err(bad(&format!(
                    "{other} inconnu (name, tunes, jacket, musicians, parts)"
                )));
            }
        }
        seen.push(key);
    }
    for key in ["name", "tunes"] {
        if !seen.iter().any(|k| k == key) {
            return Err(format!("il manque {key}"));
        }
    }
    Ok(band)
}

/// `line` without its comment: a `#` outside of quotes.
fn uncommented(line: &str) -> &str {
    let (mut quoted, mut escaped) = (false, false);
    for (i, c) in line.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '#' if !quoted => return &line[..i],
            _ => {}
        }
    }
    line
}

/// A quoted string, all of `value`.
fn string(value: &str) -> Option<String> {
    let (text, rest) = quoted(value)?;
    rest.is_empty().then_some(text)
}

/// The quoted string `value` starts with, and what follows it.
fn quoted(value: &str) -> Option<(String, &str)> {
    let inner = value.strip_prefix('"')?;
    let (mut text, mut escaped) = (String::new(), false);
    for (i, c) in inner.char_indices() {
        match c {
            '"' | '\\' if escaped => {
                text.push(c);
                escaped = false;
            }
            _ if escaped => return None,
            '\\' => escaped = true,
            '"' => return Some((text, inner[i + 1..].trim_start())),
            _ => text.push(c),
        }
    }
    None
}

/// An array of quoted strings, a comma allowed after the last.
fn strings(value: &str) -> Option<Vec<String>> {
    let mut rest = value.strip_prefix('[')?.strip_suffix(']')?.trim();
    let mut all = Vec::new();
    while !rest.is_empty() {
        let (text, after) = quoted(rest)?;
        all.push(text);
        rest = match after.strip_prefix(',') {
            Some(after) => after.trim_start(),
            None if after.is_empty() => after,
            None => return None,
        };
    }
    Some(all)
}

/// The band that comes, of `bands`: any but the `last` one, when there are
/// others.
pub fn choose<'a>(bands: &[&'a Band], last: &str, roll: u64) -> Option<&'a Band> {
    let others: Vec<&Band> = bands.iter().copied().filter(|b| b.id != last).collect();
    let from = if others.is_empty() { bands } else { &others };
    let n = roll.checked_rem(from.len() as u64)?;
    Some(from[n as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEUTE: &str = "\
# Une fanfare de Hambourg
name = \"Meute\" # le nom affiché
tunes = [
  \"you_and_me\", # le tube
  \"saints\",
]
jacket = \"#1e3C96\"
musicians = 12
";

    #[test]
    fn a_band_and_its_defaults() {
        let meute = parse("meute", MEUTE).unwrap();
        assert_eq!(meute.name.as_deref(), Some("Meute"));
        assert_eq!(meute.tunes, ["you_and_me", "saints"]);
        assert_eq!((meute.jacket, meute.most), (Some(0x1e3c96), Some(12)));
        let text = "\u{feff}name = \"Les \\\"#1\\\"\"\r\ntunes = [\"saints\"]\r\n";
        let plain = parse("plain", text).unwrap();
        assert_eq!(plain.name.as_deref(), Some("Les \"#1\""));
        assert_eq!((plain.jacket, plain.most), (None, None));
    }

    #[test]
    fn a_band_brings_the_parts_it_asks_for() {
        let text = "name = \"Trio\"\ntunes = [\"a\"]\nparts = [\"tenor_sax\", \"snare_drum\"]";
        let trio = parse("trio", text).unwrap();
        let of = |parts: &[&str]| trio.of(parts.iter().map(|p| p.to_string()).collect());
        let tune = ["trumpet", "tenor_sax", "tenor_sax_2", "snare_drum"];
        assert_eq!(of(&tune), ["tenor_sax", "snare_drum"]);
        // A tune with none of them: everyone rather than no one.
        assert_eq!(of(&["trumpet", "trombone"]), ["trumpet", "trombone"]);
        let all = parse("meute", MEUTE).unwrap();
        assert_eq!(all.of(vec!["trumpet".into()]), ["trumpet"]);
    }

    #[test]
    fn mistakes_are_named() {
        let wrong = |text: &str| parse("x", text).unwrap_err();
        assert_eq!(wrong("tunes = [\"saints\"]"), "il manque name");
        assert_eq!(wrong("name = \"X\""), "il manque tunes");
        for (line, what) in [
            ("name = X", "ligne 2 : name"),
            ("name = \"\"", "ligne 2 : name"),
            ("name = \"X\" \"Y\"", "ligne 2 : name"),
            ("tunes = []", "ligne 2 : tunes"),
            ("tunes = \"saints\"", "ligne 2 : tunes"),
            ("tunes = [\"a\" \"b\"]", "ligne 2 : tunes"),
            ("tunes = [\"Les Saints\"]", "ligne 2 : tunes"),
            ("tunes = [\"a\",", "ligne 2 : il manque un ]"),
            ("jacket = \"bleu\"", "ligne 2 : jacket"),
            ("jacket = \"#+12345\"", "ligne 2 : jacket"),
            ("musicians = 0", "ligne 2 : musicians"),
            ("parts = [\"Trompette 1\"]", "ligne 2 : parts"),
            ("color = 3", "ligne 2 : color inconnu"),
            ("meute", "ligne 2 : clé = valeur"),
            ("[band]", "ligne 2 : pas de [section]"),
        ] {
            let e = wrong(&format!("# x\n{line}"));
            assert!(e.starts_with(what), "{line}: {e}");
        }
        assert!(wrong("name = \"X\"\nname = \"Y\"").contains("deux fois"));
    }

    #[test]
    fn reloading_never_breaks_what_worked() {
        let dir = std::env::temp_dir().join(format!("police-fanfares-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut bands = Vec::new();
        // No folder: the settings' band.
        assert!(reload(&mut bands, &dir)[0].contains("happening_tune"));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
        write("meute.toml", MEUTE);
        write("notes.txt", "not a band");
        write("Été.toml", MEUTE);
        let lines = reload(&mut bands, &dir);
        assert_eq!(lines[0], "Fanfares relues : 1 (meute).");
        assert!(
            lines[1].starts_with("Été.toml, nom de fichier"),
            "{lines:?}"
        );
        // Broken, it stays as it was; a new one comes beside it.
        write("meute.toml", "name = Meute");
        write("autre.toml", "name = \"Autre\"\ntunes = [\"saints\"]");
        write("raté.toml", "");
        std::fs::remove_file(dir.join("Été.toml")).unwrap();
        std::fs::remove_file(dir.join("raté.toml")).unwrap();
        write("rate.toml", "");
        let lines = reload(&mut bands, &dir);
        assert_eq!(lines[0], "Fanfares relues : 2 (autre, meute).");
        assert!(lines[1].contains("l'ancienne version reste"), "{lines:?}");
        assert!(lines[2].contains("fanfare ignorée"), "{lines:?}");
        assert_eq!(bands[1], parse("meute", MEUTE).unwrap());
        // Taken away, it is gone.
        std::fs::remove_file(dir.join("meute.toml")).unwrap();
        reload(&mut bands, &dir);
        assert_eq!(bands.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn never_the_same_band_twice_when_there_are_others() {
        let bands = ["a", "b", "c"].map(|id| parse(id, MEUTE).unwrap());
        let all: Vec<&Band> = bands.iter().collect();
        let mut last = String::new();
        for roll in 0..50 {
            let next = choose(&all, &last, roll * 7).unwrap();
            assert_ne!(next.id, last);
            last = next.id.clone();
        }
        assert_eq!(choose(&all[..1], "a", 3).unwrap().id, "a");
        assert!(choose(&[], "", 3).is_none());
    }
}
