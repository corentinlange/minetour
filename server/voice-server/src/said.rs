//! What a program (`yt-dlp`, `ffmpeg`) says of its failure, for the log.
use std::io::{BufRead, BufReader, Read};
use std::process::ExitStatus;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The last line a program printed on its stderr.
#[derive(Clone, Default)]
pub struct Said(Arc<Mutex<(String, bool)>>);

impl Said {
    /// Reads `stderr` to its end on a thread of its own (a full pipe would
    /// stop the program), each line given to `each` too.
    pub fn listen(
        stderr: Option<impl Read + Send + 'static>,
        mut each: impl FnMut(&str) + Send + 'static,
    ) -> Said {
        let said = Said::default();
        let Some(stderr) = stderr else {
            return said;
        };
        let last = said.clone();
        let spawned = std::thread::Builder::new()
            .name("voice_server-stderr".into())
            .spawn(move || {
                for line in BufReader::new(stderr).split(b'\n') {
                    let Ok(line) = line else { break };
                    let line = String::from_utf8_lossy(&line);
                    each(&line);
                    if !line.trim().is_empty() {
                        last.0.lock().unwrap().0 = hide_addresses(line.trim());
                    }
                }
                last.0.lock().unwrap().1 = true;
            });
        if let Err(e) = spawned {
            log::warn!("voice server: no thread to read a program: {e}");
        }
        said
    }

    /// Why the program ended with `status`: its last words, or the status.
    pub fn why(&self, status: ExitStatus) -> String {
        let deadline = Instant::now() + Duration::from_secs(1);
        while !self.0.lock().unwrap().1 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        match self.0.lock().unwrap().0.as_str() {
            "" => status.to_string(),
            line => format!("{line} ({status})"),
        }
    }
}

/// `line` with its addresses cut after the site: a stream's is long, and
/// opens it to whoever reads the log.
fn hide_addresses(line: &str) -> String {
    let words = line.split(' ').map(|word| {
        let Some((scheme, rest)) = word.split_once("://") else {
            return word.to_owned();
        };
        let site = rest.split(['/', '?', ':']).next().unwrap_or_default();
        format!("{scheme}://{site}/…")
    });
    words
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(300)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_cut_after_the_site() {
        assert_eq!(
            hide_addresses("Error opening https://rr1.example.com/v?sig=abc: 403 Forbidden"),
            "Error opening https://rr1.example.com/… 403 Forbidden"
        );
        assert_eq!(hide_addresses("End of file"), "End of file");
    }
}
