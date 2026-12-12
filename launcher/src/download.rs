//! Downloads with a progress line and their SHA-256, from a URL or a local file (tests).

use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::Duration;

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .max_redirects(10)
        .build()
        .into()
}

/// `url`'s bytes and their length when known. A missing file says "(404)".
pub fn open(url: &str) -> Result<(Box<dyn Read>, Option<u64>), String> {
    if url.starts_with("https://") || url.starts_with("http://") {
        let response = agent()
            .get(url)
            .header("User-Agent", "minetour-launcher")
            .call()
            .map_err(|e| match e {
                ureq::Error::StatusCode(404) => format!("{url} : introuvable (404)"),
                e => format!("Téléchargement impossible ({e}) : connexion ?"),
            })?;
        let size = response.body().content_length();
        return Ok((Box::new(response.into_body().into_reader()), size));
    }
    let path = url.strip_prefix("file://").unwrap_or(url);
    let file = fs::File::open(path).map_err(|e| format!("{path} : introuvable (404) ({e})"))?;
    let size = file.metadata().ok().map(|m| m.len());
    Ok((Box::new(file), size))
}

/// Saves `url` to `path` and returns its SHA-256; `progress` gets "`what` : 120 / 380 Mo (31 %)".
pub fn save(url: &str, path: &Path, what: &str, progress: &mut dyn FnMut(String)) -> Result<String, String> {
    let (mut reader, size) = open(url)?;
    let mut file = fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    let (mut done, mut shown) = (0u64, 0u64);
    loop {
        let n = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("Téléchargement interrompu ({e}) : réessaie.")),
        };
        hash.update(&buffer[..n]);
        file.write_all(&buffer[..n])
            .map_err(|e| format!("{}: {e}", path.display()))?;
        done += n as u64;
        // A line every 5 % (every 25 MB when the size is unknown), and the last one.
        let step = size.map_or(25_000_000, |s| (s / 20).max(1));
        if done / step > shown / step || Some(done) == size {
            shown = done;
            progress(megabytes(what, done, size));
        }
    }
    file.sync_all().map_err(|e| e.to_string())?;
    Ok(format!("{:x}", hash.finalize()))
}

fn megabytes(what: &str, done: u64, size: Option<u64>) -> String {
    let mb = |n: u64| (n + 500_000) / 1_000_000;
    match size {
        Some(size) if size > 0 => format!(
            "{what} : {} / {} Mo ({} %)",
            mb(done),
            mb(size),
            done * 100 / size
        ),
        _ => format!("{what} : {} Mo", mb(done)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_lines() {
        assert_eq!(
            megabytes("Téléchargement d'Horizon", 120_000_000, Some(380_000_000)),
            "Téléchargement d'Horizon : 120 / 380 Mo (31 %)"
        );
        assert_eq!(megabytes("Launcher", 25_000_000, None), "Launcher : 25 Mo");
    }
}
