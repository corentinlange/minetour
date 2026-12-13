//! Downloads a link's file for the server, with `curl`, safely: every
//! address is checked first ([`crate::address`]) and `curl` is told to
//! connect to that one address and nowhere else (`--resolve`), to follow
//! no redirect by itself (each is checked here, five at most), to use no
//! proxy and no configuration file, and to stop past a size and a time.
//! What comes is written to a file as it comes, and refused at once when
//! it is neither a picture nor a video ([`sniff`]) or too large for what
//! it is. A failure that may pass (a timeout, a server error) is tried
//! again twice, after 2 and 6 seconds.

use crate::address::{self, Refusal, Url};
use std::fs::File;
use std::io::{self, Read, Write};
use std::net::{IpAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Redirects followed at most.
const MAX_REDIRECTS: usize = 5;
/// Waits before trying again, after a failure that may pass.
pub const RETRY_WAITS: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(6)];
const USER_AGENT: &str = "Mozilla/5.0 (compatible; Frames/0.1; Minecraft)";

/// What a file is, from its first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Png,
    Jpeg,
    Gif,
    Webp,
    Bmp,
    /// MP4, MOV and their kin (`ftyp`).
    Mp4,
    /// WebM, MKV.
    Matroska,
    Ogg,
    Avi,
}

impl FileKind {
    pub fn is_picture(self) -> bool {
        matches!(
            self,
            FileKind::Png | FileKind::Jpeg | FileKind::Gif | FileKind::Webp | FileKind::Bmp
        )
    }
}

/// The bytes [`sniff`] needs.
pub const SNIFF_BYTES: usize = 12;

/// What the file starting with `head` is; None for anything else (a web
/// page, an archive...).
pub fn sniff(head: &[u8]) -> Option<FileKind> {
    let at = |i: usize, bytes: &[u8]| head.get(i..i + bytes.len()) == Some(bytes);
    if at(0, b"\x89PNG\r\n\x1a\n") {
        Some(FileKind::Png)
    } else if at(0, &[0xFF, 0xD8, 0xFF]) {
        Some(FileKind::Jpeg)
    } else if at(0, b"GIF87a") || at(0, b"GIF89a") {
        Some(FileKind::Gif)
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        Some(FileKind::Webp)
    } else if at(0, b"RIFF") && at(8, b"AVI ") {
        Some(FileKind::Avi)
    } else if at(0, b"BM") && head.len() >= SNIFF_BYTES {
        Some(FileKind::Bmp)
    } else if at(4, b"ftyp") {
        Some(FileKind::Mp4)
    } else if at(0, &[0x1A, 0x45, 0xDF, 0xA3]) {
        Some(FileKind::Matroska)
    } else if at(0, b"OggS") {
        Some(FileKind::Ogg)
    } else {
        None
    }
}

/// How much a download may bring, and how long it may take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    pub picture_bytes: u64,
    pub video_bytes: u64,
    pub time: Duration,
}

/// Why a download failed, said to players in French.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Refused(Refusal),
    /// May pass: tried again.
    Passing(String),
    /// Won't pass by trying again.
    Final(String),
}

impl Failure {
    pub fn message(&self) -> String {
        match self {
            Failure::Refused(r) => r.message().to_owned(),
            Failure::Passing(m) | Failure::Final(m) => m.clone(),
        }
    }
}

/// Where a download is written: refuses what is not a picture or a video,
/// and what passes its limit.
pub struct Body {
    path: PathBuf,
    file: File,
    head: Vec<u8>,
    kind: Option<FileKind>,
    bytes: u64,
    limits: Limits,
    /// Why it refused more, once it did.
    refused: Option<Failure>,
}

impl Body {
    pub fn create(path: &Path, limits: Limits) -> io::Result<Body> {
        Ok(Body {
            path: path.to_owned(),
            file: File::create(path)?,
            head: Vec::new(),
            kind: None,
            bytes: 0,
            limits,
            refused: None,
        })
    }

    /// Empty again: what a redirect sent goes.
    fn restart(&mut self) -> io::Result<()> {
        self.file = File::create(&self.path)?;
        self.head.clear();
        self.kind = None;
        self.bytes = 0;
        self.refused = None;
        Ok(())
    }

    pub fn kind(&self) -> Option<FileKind> {
        self.kind
    }

    fn refuse(&mut self, why: &str) -> io::Error {
        self.refused = Some(Failure::Final(why.to_owned()));
        io::Error::other(why.to_owned())
    }
}

impl Write for Body {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.kind.is_none() {
            let want = SNIFF_BYTES - self.head.len();
            self.head.extend_from_slice(&buf[..buf.len().min(want)]);
            if self.head.len() >= SNIFF_BYTES {
                self.kind = sniff(&self.head);
                if self.kind.is_none() {
                    return Err(self.refuse("Ce lien n'est ni une image ni une vidéo"));
                }
            }
        }
        self.bytes += buf.len() as u64;
        let limit = match self.kind {
            Some(k) if k.is_picture() => self.limits.picture_bytes,
            _ => self.limits.video_bytes,
        };
        if self.bytes > limit {
            let mb = limit / 1_000_000;
            return Err(self.refuse(&format!("Fichier trop lourd (plus de {mb} Mo)")));
        }
        self.file.write_all(buf)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// What a server answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    /// Where a redirect goes.
    pub location: Option<String>,
}

/// Fetches one address: `curl`, or a stand-in in the tests.
pub trait Transport {
    /// GETs `url` from `ip` alone, its body into `body`.
    fn get(&mut self, url: &Url, ip: IpAddr, body: &mut Body) -> Result<Reply, Failure>;
}

/// The addresses a name stands for: the system's, or a stand-in.
pub trait Resolve {
    fn lookup(&mut self, name: &str, port: u16) -> Result<Vec<IpAddr>, Failure>;
}

/// The system's resolver.
pub struct System;

impl Resolve for System {
    fn lookup(&mut self, name: &str, port: u16) -> Result<Vec<IpAddr>, Failure> {
        match (name, port).to_socket_addrs() {
            Ok(addrs) => Ok(addrs.map(|a| a.ip()).collect()),
            Err(_) => Err(Failure::Refused(Refusal::Unknown)),
        }
    }
}

/// Downloads `url` into `body`, following redirects, each checked; tries
/// again after a failure that may pass, waiting with `sleep`. The link it
/// ended at.
pub fn download(
    url: &Url,
    blocked: &[String],
    resolve: &mut dyn Resolve,
    transport: &mut dyn Transport,
    body: &mut Body,
    sleep: &mut dyn FnMut(Duration),
) -> Result<Url, Failure> {
    let mut waits = RETRY_WAITS.iter();
    loop {
        match follow(url, blocked, resolve, transport, body) {
            Err(Failure::Passing(why)) => match waits.next() {
                Some(wait) => {
                    log::info!("frames: {} failed ({why}), again in {wait:?}", url.text());
                    sleep(*wait);
                    body.restart().map_err(|e| Failure::Final(e.to_string()))?;
                }
                None => return Err(Failure::Passing(why)),
            },
            other => return other,
        }
    }
}

/// One try: the link and its redirects.
fn follow(
    start: &Url,
    blocked: &[String],
    resolve: &mut dyn Resolve,
    transport: &mut dyn Transport,
    body: &mut Body,
) -> Result<Url, Failure> {
    let mut url = start.clone();
    for _ in 0..=MAX_REDIRECTS {
        if address::blocked(blocked, &url, None) {
            return Err(Failure::Refused(Refusal::Blocked));
        }
        let found = match &url.host {
            address::Host::Name(name) => resolve.lookup(name, url.port)?,
            address::Host::Ip(_) => Vec::new(),
        };
        let ip = address::pick(&url, &found).map_err(Failure::Refused)?;
        if address::blocked(blocked, &url, Some(ip)) {
            return Err(Failure::Refused(Refusal::Blocked));
        }
        let reply = transport.get(&url, ip, body)?;
        match reply.status {
            200 => {
                return match body.kind() {
                    Some(_) => Ok(url),
                    None => Err(Failure::Final(
                        "Ce lien n'est ni une image ni une vidéo".into(),
                    )),
                };
            }
            301 | 302 | 303 | 307 | 308 => {
                let location = reply
                    .location
                    .ok_or_else(|| Failure::Final("Redirection sans adresse".into()))?;
                url = url.join(&location).map_err(Failure::Refused)?;
                body.restart().map_err(|e| Failure::Final(e.to_string()))?;
            }
            408 | 425 | 429 | 500..=599 => {
                return Err(Failure::Passing(format!("Le site répond {}", reply.status)));
            }
            status => return Err(Failure::Final(format!("Le site répond {status}"))),
        }
    }
    Err(Failure::Final("Trop de redirections".into()))
}

/// `curl` on the server's `PATH`, or where its configuration says.
pub struct Curl {
    pub program: String,
    pub time: Duration,
}

/// What `curl` prints on stderr once done: the status and where a
/// redirect would go.
const REPORT: &str = "%{stderr}\nfetched %{http_code} %{redirect_url}\n";

/// `curl`'s arguments to GET `url` from `ip` alone.
pub fn curl_args(url: &Url, ip: IpAddr, time: Duration, max_bytes: u64) -> Vec<String> {
    let mut args: Vec<String> = [
        // No .curlrc: nothing there may change what follows.
        "-q",
        "--silent",
        "--show-error",
        "--proto",
        "=http,https",
        "--max-redirs",
        "0",
        "--noproxy",
        "*",
        "--connect-timeout",
        "10",
    ]
    .map(String::from)
    .to_vec();
    if let address::Host::Name(name) = &url.host {
        let ip = match ip {
            IpAddr::V4(v4) => v4.to_string(),
            IpAddr::V6(v6) => format!("[{v6}]"),
        };
        args.extend(["--resolve".into(), format!("{name}:{}:{ip}", url.port)]);
    }
    args.extend([
        "--max-time".into(),
        time.as_secs().max(1).to_string(),
        "--max-filesize".into(),
        max_bytes.to_string(),
        "--user-agent".into(),
        USER_AGENT.into(),
        "--output".into(),
        "-".into(),
        "--write-out".into(),
        REPORT.into(),
        "--".into(),
        url.text(),
    ]);
    args
}

/// The status and redirect `curl` reported on stderr.
pub fn read_report(stderr: &str) -> Option<Reply> {
    let line = stderr
        .lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix("fetched "))?;
    let (status, location) = line.split_once(' ').unwrap_or((line, ""));
    let location = location.trim();
    Some(Reply {
        status: status.trim().parse().ok()?,
        location: (!location.is_empty()).then(|| location.to_owned()),
    })
}

impl Transport for Curl {
    fn get(&mut self, url: &Url, ip: IpAddr, body: &mut Body) -> Result<Reply, Failure> {
        let max = body.limits.video_bytes.max(body.limits.picture_bytes);
        let mut child = Command::new(&self.program)
            .args(curl_args(url, ip, self.time, max))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    Failure::Final("curl n'est pas installé sur le serveur".into())
                } else {
                    Failure::Final(format!("curl : {e}"))
                }
            })?;
        let mut stderr = child.stderr.take().expect("piped");
        let said = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = stderr.read_to_string(&mut text);
            text
        });
        let mut stdout = child.stdout.take().expect("piped");
        let copied = io::copy(&mut stdout, body);
        drop(stdout);
        if copied.is_err() {
            let _ = child.kill();
        }
        let status = child.wait();
        let said = said.join().unwrap_or_default();
        if let Some(refused) = body.refused.clone() {
            return Err(refused);
        }
        if let Err(e) = copied {
            return Err(Failure::Final(format!("Écriture impossible : {e}")));
        }
        let code = status.ok().and_then(|s| s.code()).unwrap_or(-1);
        match code {
            0 => read_report(&said).ok_or_else(|| Failure::Final("Réponse illisible".into())),
            63 => Err(Failure::Final("Fichier trop lourd".into())),
            7 | 18 | 28 | 52 | 55 | 56 => Err(Failure::Passing(format!(
                "Le site ne répond pas (curl {code})"
            ))),
            _ => Err(Failure::Final(format!(
                "Téléchargement impossible (curl {code})"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    pub fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("frames-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    fn limits() -> Limits {
        Limits {
            picture_bytes: 1000,
            video_bytes: 5000,
            time: Duration::from_secs(30),
        }
    }

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    #[test]
    fn files_are_known_by_their_first_bytes() {
        assert_eq!(sniff(PNG), Some(FileKind::Png));
        assert_eq!(
            sniff(b"\xFF\xD8\xFF\xE0\0\x10JFIF\0\x01"),
            Some(FileKind::Jpeg)
        );
        assert_eq!(sniff(b"GIF89a\x10\0\x10\0\0\0"), Some(FileKind::Gif));
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some(FileKind::Webp));
        assert_eq!(sniff(b"\0\0\0\x20ftypisom"), Some(FileKind::Mp4));
        assert_eq!(
            sniff(b"\x1A\x45\xDF\xA3\x9f\x42\x86\x81\x01\x42\xf7\x81"),
            Some(FileKind::Matroska)
        );
        assert_eq!(sniff(b"<!DOCTYPE html>"), None);
        assert_eq!(sniff(b"PK\x03\x04"), None);
        assert!(FileKind::Gif.is_picture() && !FileKind::Mp4.is_picture());
    }

    #[test]
    fn a_body_refuses_what_is_neither_picture_nor_video() {
        let mut body = Body::create(&temp("page"), limits()).unwrap();
        assert!(body.write_all(b"<html><body>hello</body></html>").is_err());
        assert_eq!(
            body.refused,
            Some(Failure::Final(
                "Ce lien n'est ni une image ni une vidéo".into()
            ))
        );
    }

    #[test]
    fn a_body_stops_at_its_kind_s_limit() {
        let mut picture = Body::create(&temp("big.png"), limits()).unwrap();
        picture.write_all(PNG).unwrap();
        assert!(picture.write_all(&[0; 900]).is_ok());
        assert!(
            picture.write_all(&[0; 200]).is_err(),
            "a picture stops at 1000"
        );
        let mut video = Body::create(&temp("big.mp4"), limits()).unwrap();
        video.write_all(b"\0\0\0\x20ftypisom").unwrap();
        assert!(
            video.write_all(&[0; 3000]).is_ok(),
            "a video goes on to 5000"
        );
        assert_eq!(video.kind(), Some(FileKind::Mp4));
        // Bytes come a few at a time: the kind is known once enough came.
        let mut slow = Body::create(&temp("slow.png"), limits()).unwrap();
        for b in PNG {
            slow.write_all(&[*b]).unwrap();
        }
        assert_eq!(
            (slow.kind(), slow.bytes),
            (Some(FileKind::Png), PNG.len() as u64)
        );
        assert_eq!(std::fs::read(temp("slow.png")).unwrap(), PNG);
    }

    /// Names and their addresses.
    struct Names(HashMap<&'static str, Vec<IpAddr>>);

    impl Resolve for Names {
        fn lookup(&mut self, name: &str, _: u16) -> Result<Vec<IpAddr>, Failure> {
            self.0
                .get(name)
                .cloned()
                .ok_or(Failure::Refused(Refusal::Unknown))
        }
    }

    /// A status, where it redirects, and the body.
    type Answer = (u16, Option<&'static str>, &'static [u8]);

    /// Answers by link, and says which address each request went to.
    #[derive(Default)]
    struct Web {
        pages: HashMap<String, Vec<Answer>>,
        asked: Vec<(String, IpAddr)>,
    }

    impl Transport for Web {
        fn get(&mut self, url: &Url, ip: IpAddr, body: &mut Body) -> Result<Reply, Failure> {
            self.asked.push((url.text(), ip));
            let answers = self.pages.get_mut(&url.text()).expect("an unknown page");
            let (status, location, bytes) = if answers.len() > 1 {
                answers.remove(0)
            } else {
                answers[0]
            };
            if body.write_all(bytes).is_err() {
                return Err(body.refused.clone().unwrap());
            }
            Ok(Reply {
                status,
                location: location.map(String::from),
            })
        }
    }

    fn names() -> Names {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        Names(HashMap::from([
            ("img.example", vec![ip("93.184.216.34")]),
            ("cdn.example", vec![ip("2606:4700::1")]),
            ("evil.example", vec![ip("192.168.1.1")]),
            ("both.example", vec![ip("1.1.1.1"), ip("10.0.0.2")]),
        ]))
    }

    /// Downloads `link` from `web`: what came, the waits, and the file.
    fn get(web: &mut Web, link: &str) -> (Result<Url, Failure>, Vec<Duration>) {
        let (result, slept, _) = get_into(web, link);
        (result, slept)
    }

    fn get_into(web: &mut Web, link: &str) -> (Result<Url, Failure>, Vec<Duration>, PathBuf) {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = temp(&format!("get-{n}"));
        let mut slept = Vec::new();
        let mut body = Body::create(&path, limits()).unwrap();
        let result = download(
            &Url::parse(link).unwrap(),
            &["blocked.example".to_owned()],
            &mut names(),
            web,
            &mut body,
            &mut |d| slept.push(d),
        );
        (result, slept, path)
    }

    #[test]
    fn a_download_goes_to_the_address_checked() {
        let mut web = Web::default();
        web.pages
            .insert("https://img.example/cat.png".into(), vec![(200, None, PNG)]);
        let (result, slept) = get(&mut web, "https://img.example/cat.png");
        assert_eq!(result.unwrap().text(), "https://img.example/cat.png");
        assert!(slept.is_empty());
        assert_eq!(
            web.asked,
            [(
                "https://img.example/cat.png".into(),
                "93.184.216.34".parse().unwrap()
            )]
        );
    }

    #[test]
    fn private_and_blocked_addresses_are_never_asked() {
        let mut web = Web::default();
        for link in [
            "https://evil.example/a.png",
            "https://both.example/a.png",
            "http://127.0.0.1:8080/a.png",
            "https://blocked.example/a.png",
            "https://nowhere.example/a.png",
        ] {
            let (result, _) = get(&mut web, link);
            assert!(matches!(result, Err(Failure::Refused(_))), "{link}");
        }
        assert!(web.asked.is_empty());
    }

    #[test]
    fn each_redirect_is_checked_before_it_is_followed() {
        let mut web = Web::default();
        web.pages.insert(
            "https://img.example/a".into(),
            vec![(302, Some("https://cdn.example/b.png"), b"moved")],
        );
        web.pages
            .insert("https://cdn.example/b.png".into(), vec![(200, None, PNG)]);
        let (result, _, path) = get_into(&mut web, "https://img.example/a");
        assert_eq!(result.unwrap().text(), "https://cdn.example/b.png");
        assert_eq!(
            std::fs::read(path).unwrap(),
            PNG,
            "the redirect's body is gone"
        );
        // A redirect to the home network stops there.
        web.pages.insert(
            "https://img.example/sneaky".into(),
            vec![(301, Some("http://evil.example/"), b"")],
        );
        web.pages.insert(
            "https://img.example/local".into(),
            vec![(307, Some("http://localhost:8080/admin"), b"")],
        );
        web.asked.clear();
        let (result, _) = get(&mut web, "https://img.example/sneaky");
        assert_eq!(result.unwrap_err(), Failure::Refused(Refusal::Private));
        let (result, _) = get(&mut web, "https://img.example/local");
        assert_eq!(result.unwrap_err(), Failure::Refused(Refusal::LocalName));
        assert_eq!(web.asked.len(), 2, "only the first link of each");
        // Round and round: refused after five.
        web.pages.insert(
            "https://img.example/loop".into(),
            vec![(302, Some("/loop"), b"")],
        );
        let (result, _) = get(&mut web, "https://img.example/loop");
        assert_eq!(
            result.unwrap_err(),
            Failure::Final("Trop de redirections".into())
        );
    }

    #[test]
    fn a_failure_that_may_pass_is_tried_again_twice() {
        let mut web = Web::default();
        web.pages.insert(
            "https://img.example/busy.png".into(),
            vec![(503, None, b""), (200, None, PNG)],
        );
        let (result, slept) = get(&mut web, "https://img.example/busy.png");
        assert!(result.is_ok());
        assert_eq!(slept, [RETRY_WAITS[0]]);
        web.pages.insert(
            "https://img.example/down.png".into(),
            vec![(502, None, b"")],
        );
        let (result, slept) = get(&mut web, "https://img.example/down.png");
        assert_eq!(
            result.unwrap_err(),
            Failure::Passing("Le site répond 502".into())
        );
        assert_eq!(slept, RETRY_WAITS);
        // A missing page isn't asked again.
        web.pages.insert(
            "https://img.example/gone.png".into(),
            vec![(404, None, b"")],
        );
        let (result, slept) = get(&mut web, "https://img.example/gone.png");
        assert_eq!(
            result.unwrap_err(),
            Failure::Final("Le site répond 404".into())
        );
        assert!(slept.is_empty());
        // Nor a page that is no picture.
        web.pages.insert(
            "https://img.example/page".into(),
            vec![(200, None, b"<!DOCTYPE html><html>")],
        );
        let (result, _) = get(&mut web, "https://img.example/page");
        assert_eq!(
            result.unwrap_err().message(),
            "Ce lien n'est ni une image ni une vidéo"
        );
    }

    #[test]
    fn curl_goes_to_one_address_and_follows_nothing() {
        let url = Url::parse("https://img.example/a b.png").unwrap();
        let ip: IpAddr = "2606:4700::1".parse().unwrap();
        let args = curl_args(&url, ip, Duration::from_secs(30), 1000);
        let after = |a: &str| args[args.iter().position(|x| x == a).unwrap() + 1].as_str();
        assert_eq!(args[0], "-q", "no .curlrc, first");
        assert_eq!(after("--resolve"), "img.example:443:[2606:4700::1]");
        assert_eq!(after("--proto"), "=http,https");
        assert_eq!(after("--max-redirs"), "0");
        assert_eq!(after("--noproxy"), "*");
        assert_eq!(after("--max-filesize"), "1000");
        assert_eq!(after("--max-time"), "30");
        assert_eq!(args[args.len() - 2], "--");
        assert_eq!(args[args.len() - 1], "https://img.example/a%20b.png");
        // An address in the link needs no --resolve.
        let url = Url::parse("http://93.184.216.34/x").unwrap();
        let args = curl_args(&url, "93.184.216.34".parse().unwrap(), Duration::ZERO, 1);
        assert!(!args.contains(&"--resolve".to_owned()));
        assert_eq!(
            args[args.iter().position(|x| x == "--max-time").unwrap() + 1],
            "1"
        );
    }

    #[test]
    fn curl_s_report_is_read() {
        let said = "curl: something\nfetched 302 https://cdn.example/b.png\n";
        assert_eq!(
            read_report(said),
            Some(Reply {
                status: 302,
                location: Some("https://cdn.example/b.png".into())
            })
        );
        assert_eq!(
            read_report("\nfetched 200 \n"),
            Some(Reply {
                status: 200,
                location: None
            })
        );
        assert_eq!(read_report("nothing"), None);
    }
}
