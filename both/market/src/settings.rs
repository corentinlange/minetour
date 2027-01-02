//! Settings changed while the server runs: `regler <key> <value>` checks the
//! value and writes it to the config file, its comments kept.
use std::path::Path;

fn entry(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once('=')?;
    (!line.trim_start().starts_with('#')).then(|| (key.trim(), value.trim()))
}

/// What `text` sets `key` to: its last line counts.
fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let mut set = text.lines().filter_map(entry).filter(|(k, _)| *k == key);
    set.next_back().map(|(_, v)| v)
}

/// `text` with `key` set to `value`, on its line or a new one.
fn with(text: &str, key: &str, value: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let line = format!("{key} = {value}");
    match lines
        .iter()
        .rposition(|l| entry(l).is_some_and(|(k, _)| k == key))
    {
        Some(at) => lines[at] = line,
        None => lines.push(line),
    }
    lines.join("\n") + "\n"
}

/// `text` with `key` set to `new`, in quotes if it takes them, when `check`
/// reads it.
fn changed(
    text: &str,
    key: &str,
    new: &str,
    check: impl Fn(&str) -> Result<(), String>,
) -> Result<String, String> {
    let plain = with(text, key, new);
    let Err(e) = check(&plain) else {
        return Ok(plain);
    };
    let quoted = with(text, key, &format!("\"{}\"", new.trim_matches('"')));
    check(&quoted).map(|()| quoted).map_err(|_| e)
}

/// Answers `regler [key] [new]` on `file`, whose settings are all in
/// `default`: lists them, shows one, or changes it.
pub fn answer(
    file: &Path,
    default: &str,
    check: impl Fn(&str) -> Result<(), String>,
    key: Option<&str>,
    new: Option<&str>,
) -> Result<String, String> {
    let read = |e: std::io::Error| format!("{} : {e}", file.display());
    let text = std::fs::read_to_string(file).map_err(read)?;
    let now = |key: &str| value(&text, key).or_else(|| value(default, key));
    let Some(key) = key else {
        let keys = default.lines().filter_map(entry).map(|(k, _)| k);
        let all: Vec<String> = keys
            .filter_map(|k| Some(format!("{k} = {}", now(k)?)))
            .collect();
        return Ok(all.join("\n"));
    };
    let before = now(key).ok_or_else(|| format!("Réglage inconnu : {key}."))?;
    let Some(new) = new else {
        return Ok(format!("{key} = {before}"));
    };
    let fresh = changed(&text, key, new, check)?;
    // Whole or not at all, if the server stops here.
    let draft = file.with_extension("toml.new");
    std::fs::write(&draft, &fresh)
        .and_then(|()| std::fs::rename(&draft, file))
        .map_err(read)?;
    let after = value(&fresh, key).unwrap_or(new);
    Ok(format!("{key} = {after} (avant : {before})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# wait = 1\nwait = 20\nname = \"17\"\n";

    fn check(text: &str) -> Result<(), String> {
        let wait = value(text, "wait").and_then(|v| v.parse::<u32>().ok());
        let name = value(text, "name").is_some_and(|v| v.starts_with('"'));
        wait.filter(|w| *w <= 60).ok_or("wait: 0 to 60")?;
        name.then_some(()).ok_or_else(|| "name: quoted".to_owned())
    }

    #[test]
    fn a_change_keeps_the_rest_of_the_file() {
        let fresh = changed(TEXT, "wait", "5", check).unwrap();
        assert_eq!(fresh, "# wait = 1\nwait = 5\nname = \"17\"\n");
        let fresh = changed(TEXT, "name", "18", check).unwrap();
        assert_eq!(value(&fresh, "name"), Some("\"18\""));
        assert_eq!(
            changed(TEXT, "wait", "99", check),
            Err("wait: 0 to 60".into())
        );
    }

    #[test]
    fn a_setting_missing_from_an_old_file_is_added() {
        let dir = std::env::temp_dir().join(format!("settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.toml");
        std::fs::write(&file, "name = \"17\"\n").unwrap();
        let ask = |key, new| answer(&file, TEXT, check, key, new);
        assert_eq!(ask(Some("wait"), None).unwrap(), "wait = 20");
        assert_eq!(
            ask(Some("wait"), Some("7")).unwrap(),
            "wait = 7 (avant : 20)"
        );
        assert_eq!(ask(None, None).unwrap(), "wait = 7\nname = \"17\"");
        assert!(ask(Some("rien"), Some("1")).is_err());
        assert!(ask(Some("wait"), Some("99")).is_err());
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text, "name = \"17\"\nwait = 7\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
