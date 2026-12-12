//! Voice in the browser, for players without the mod. One TCP port serves
//! the page and a WebSocket per player: their microphone comes in, the
//! voices close enough to hear go out, and ten times a second where
//! everyone stands, so the page can place each voice around the listener.
//!
//! Audio is relayed as the page sends it (16 kHz, 16-bit mono, 20 ms a
//! frame), prefixed with the speaker's UUID. Browser voices and the mod's
//! voices don't hear each other: that would need Opus on the server.
use crate::hub::Place;
use crate::page::PAGE;
use crate::tokens::Tokens;
use crate::ws::{self, Message};
use std::collections::HashMap;
use std::io::{self, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Larger than any frame the page sends (640 bytes).
const MAX_FRAME: usize = 4096;
const POSITIONS_EVERY: Duration = Duration::from_millis(100);
/// A page that can't take a frame this fast is dropped; it reconnects.
const WRITE_TIMEOUT: Duration = Duration::from_millis(500);

/// A player in the game, as the last tick saw them.
pub struct Seen {
    pub name: String,
    pub place: Place,
    /// Yaw and pitch in degrees, as the game gives them.
    pub rotation: [f32; 2],
}

type Conn = Arc<Mutex<TcpStream>>;

struct Client {
    conn: Conn,
    serial: u64,
}

#[derive(Default)]
struct State {
    distance: f64,
    tokens: Tokens,
    clients: HashMap<u128, Client>,
    seen: HashMap<u128, Seen>,
    serial: u64,
}

#[derive(Default)]
pub struct Web {
    state: Mutex<State>,
}

impl Web {
    /// The player's own address for the page.
    pub fn link(&self, url: &str, uuid: u128) -> String {
        let token = self.state.lock().unwrap().tokens.of(uuid);
        format!("{url}#{token}")
    }

    /// Whether any page is open, so the game can skip gathering positions.
    pub fn in_use(&self) -> bool {
        !self.state.lock().unwrap().clients.is_empty()
    }

    pub fn set_seen(&self, seen: HashMap<u128, Seen>) {
        self.state.lock().unwrap().seen = seen;
    }

    fn join(&self, uuid: u128, conn: Conn) -> u64 {
        let mut state = self.state.lock().unwrap();
        state.serial += 1;
        let serial = state.serial;
        // A second page for the same player replaces the first.
        if let Some(old) = state.clients.insert(uuid, Client { conn, serial }) {
            close(&old.conn);
        }
        serial
    }

    fn leave(&self, uuid: u128, serial: u64) {
        let mut state = self.state.lock().unwrap();
        if state.clients.get(&uuid).is_some_and(|c| c.serial == serial) {
            state.clients.remove(&uuid);
        }
    }

    fn relay(&self, sender: u128, pcm: &[u8]) {
        let conns: Vec<Conn> = {
            let state = self.state.lock().unwrap();
            state
                .hearers(sender)
                .iter()
                .map(|id| state.clients[id].conn.clone())
                .collect()
        };
        if conns.is_empty() {
            return;
        }
        let mut data = sender.to_be_bytes().to_vec();
        data.extend_from_slice(pcm);
        let frame = ws::frame(ws::BINARY, &data);
        for conn in conns {
            send(&conn, &frame);
        }
    }

    fn send_positions(&self) {
        let out: Vec<(Conn, Vec<u8>)> = {
            let state = self.state.lock().unwrap();
            state
                .clients
                .iter()
                .map(|(id, c)| {
                    (
                        c.conn.clone(),
                        ws::frame(ws::TEXT, state.positions(*id).as_bytes()),
                    )
                })
                .collect()
        };
        for (conn, frame) in out {
            send(&conn, &frame);
        }
    }

    fn close_all(&self) {
        for (_, c) in self.state.lock().unwrap().clients.drain() {
            close(&c.conn);
        }
    }
}

impl State {
    /// The other open pages close enough to hear `sender`.
    fn hearers(&self, sender: u128) -> Vec<u128> {
        let Some(at) = self.seen.get(&sender) else {
            return Vec::new();
        };
        self.clients
            .keys()
            .filter(|id| **id != sender)
            .filter(|id| {
                let there = self.seen.get(id);
                there.is_some_and(|s| s.place.within(&at.place, self.distance))
            })
            .copied()
            .collect()
    }

    /// What one page is told: where its player looks from, and who is near.
    fn positions(&self, uuid: u128) -> String {
        let Some(me) = self.seen.get(&uuid) else {
            return r#"{"me":null}"#.into();
        };
        let near: Vec<String> = self
            .seen
            .iter()
            .filter(|(id, s)| **id != uuid && s.place.within(&me.place, self.distance))
            .map(|(id, s)| {
                format!(
                    r#"{{"id":"{id:032x}","name":{},"pos":{},"voice":{}}}"#,
                    json_string(&s.name),
                    json_pos(s.place.pos),
                    self.clients.contains_key(id)
                )
            })
            .collect();
        format!(
            r#"{{"me":{{"name":{},"pos":{},"yaw":{:.1},"pitch":{:.1}}},"distance":{:.1},"near":[{}]}}"#,
            json_string(&me.name),
            json_pos(me.place.pos),
            me.rotation[0],
            me.rotation[1],
            self.distance,
            near.join(",")
        )
    }
}

fn json_pos(pos: [f64; 3]) -> String {
    format!("[{:.2},{:.2},{:.2}]", pos[0], pos[1], pos[2])
}

fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// One frame to one page; a page that fails is closed, its thread then ends.
fn send(conn: &Conn, frame: &[u8]) {
    let mut stream = conn.lock().unwrap();
    if stream.write_all(frame).is_err() {
        let _ = stream.shutdown(Shutdown::Both);
    }
}

fn close(conn: &Conn) {
    let _ = conn.lock().unwrap().shutdown(Shutdown::Both);
}

/// The listening thread: accepts connections, each on its own thread, and
/// sends positions on time.
pub struct Server {
    web: Arc<Web>,
    quit: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Server {
    pub fn start(web: Arc<Web>, dir: &Path, port: u16, distance: f64) -> io::Result<Self> {
        {
            let mut state = web.state.lock().unwrap();
            state.tokens = Tokens::load(dir);
            state.distance = distance;
        }
        let listener = TcpListener::bind(("0.0.0.0", port))?;
        listener.set_nonblocking(true)?;
        let quit = Arc::new(AtomicBool::new(false));
        let (stop, shared) = (quit.clone(), web.clone());
        let thread = std::thread::Builder::new()
            .name("voice_server-web".into())
            .spawn(move || run(&listener, &shared, &stop))?;
        Ok(Self { web, quit, thread })
    }

    pub fn stop(self) {
        self.quit.store(true, Ordering::Relaxed);
        let _ = self.thread.join();
        self.web.close_all();
    }
}

fn run(listener: &TcpListener, web: &Arc<Web>, quit: &AtomicBool) {
    let mut last_positions = Instant::now();
    while !quit.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let web = web.clone();
                let _ = std::thread::Builder::new()
                    .name("voice_server-page".into())
                    .spawn(move || {
                        if let Err(e) = serve(&web, stream) {
                            log::debug!("voice page: {e}");
                        }
                    });
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20))
            }
            Err(e) => log::warn!("voice page: {e}"),
        }
        if last_positions.elapsed() >= POSITIONS_EVERY {
            last_positions = Instant::now();
            web.send_positions();
        }
    }
}

/// One connection: the page itself, or a player's socket.
fn serve(web: &Web, mut stream: TcpStream) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let request = ws::read_request(&mut stream)?;
    match request.path.as_str() {
        "/ws" if request.is_upgrade() => {}
        "/" | "/index.html" => {
            return respond(&mut stream, "200 OK", "text/html; charset=utf-8", PAGE);
        }
        _ => return respond(&mut stream, "404 Not Found", "text/plain", "not found\n"),
    }
    stream.write_all(&ws::accept(&request)?)?;

    // The page's first message is the token from its link.
    let Message::Text(token) = ws::read_message(&mut stream)? else {
        return Ok(());
    };
    let player = web.state.lock().unwrap().tokens.player(token.trim());
    let Some(uuid) = player else {
        ws::write_frame(&mut stream, ws::TEXT, br#"{"error":"unknown link"}"#)?;
        return ws::write_frame(&mut stream, ws::CLOSE, &[]);
    };
    stream.set_read_timeout(None)?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    let conn = Arc::new(Mutex::new(stream.try_clone()?));
    let serial = web.join(uuid, conn.clone());
    let result = listen(web, uuid, &mut stream, &conn);
    web.leave(uuid, serial);
    close(&conn);
    result
}

fn listen(web: &Web, uuid: u128, stream: &mut TcpStream, conn: &Conn) -> io::Result<()> {
    loop {
        match ws::read_message(stream)? {
            Message::Binary(pcm) if pcm.len() <= MAX_FRAME => web.relay(uuid, &pcm),
            Message::Ping(data) => send(conn, &ws::frame(ws::PONG, &data)),
            Message::Close => {
                send(conn, &ws::frame(ws::CLOSE, &[]));
                return Ok(());
            }
            _ => {}
        }
    }
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &str) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
         Cache-Control: no-cache\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::DimensionKey;

    fn seen(name: &str, x: f64, dimension: DimensionKey) -> Seen {
        Seen {
            name: name.into(),
            place: Place {
                dimension,
                pos: [x, 64.0, 0.0],
            },
            rotation: [90.0, 0.0],
        }
    }

    /// A state with pages open for 1 and 2, and 1, 2, 3 and 4 in the game.
    fn state() -> State {
        let mut state = State {
            distance: 48.0,
            ..State::default()
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        for id in [1, 2] {
            let stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let conn = Arc::new(Mutex::new(stream));
            state.clients.insert(
                id,
                Client {
                    conn,
                    serial: id as u64,
                },
            );
        }
        state
            .seen
            .insert(1, seen("Alex", 0.0, DimensionKey::OVERWORLD));
        state
            .seen
            .insert(2, seen("Steve", 30.0, DimensionKey::OVERWORLD));
        state
            .seen
            .insert(3, seen("Far\"away", 300.0, DimensionKey::OVERWORLD));
        state
            .seen
            .insert(4, seen("Nether", 0.0, DimensionKey::NETHER));
        state
    }

    #[test]
    fn voices_reach_open_pages_in_range() {
        let mut state = state();
        assert_eq!(state.hearers(1), vec![2]);
        assert_eq!(state.hearers(3), Vec::<u128>::new());
        state.seen.get_mut(&2).unwrap().place.pos[0] = 60.0;
        assert_eq!(state.hearers(1), Vec::<u128>::new());
        // Not in the game: heard by no one.
        assert_eq!(state.hearers(9), Vec::<u128>::new());
    }

    /// A browser's side of the socket: masked frames out, frames in.
    fn open(port: u16, token: &str) -> TcpStream {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let upgrade = "GET /ws HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\n\
                       Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n";
        stream.write_all(upgrade.as_bytes()).unwrap();
        let mut answer = Vec::new();
        let mut byte = [0u8; 1];
        while !answer.ends_with(b"\r\n\r\n") {
            std::io::Read::read_exact(&mut stream, &mut byte).unwrap();
            answer.push(byte[0]);
        }
        assert!(answer.starts_with(b"HTTP/1.1 101"));
        write_masked(&mut stream, ws::TEXT, token.as_bytes());
        stream
    }

    fn write_masked(stream: &mut TcpStream, opcode: u8, data: &[u8]) {
        let mut out = ws::frame(opcode, data);
        out.truncate(out.len() - data.len());
        out[1] |= 0x80;
        out.extend([0, 0, 0, 0]);
        out.extend_from_slice(data);
        stream.write_all(&out).unwrap();
    }

    /// The next frame's payload, skipping position updates when asked.
    fn next(stream: &mut TcpStream, binary: bool) -> Vec<u8> {
        use std::io::Read;
        loop {
            let mut head = [0u8; 2];
            stream.read_exact(&mut head).unwrap();
            let len = match head[1] {
                126 => {
                    let mut n = [0u8; 2];
                    stream.read_exact(&mut n).unwrap();
                    u16::from_be_bytes(n) as usize
                }
                n => n as usize,
            };
            let mut data = vec![0u8; len];
            stream.read_exact(&mut data).unwrap();
            if !binary || head[0] & 0x0F == ws::BINARY {
                return data;
            }
        }
    }

    #[test]
    fn two_pages_hear_each_other() {
        let dir = std::env::temp_dir().join(format!("voice-web-{}", std::process::id()));
        let web = Arc::new(Web::default());
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let server = Server::start(web.clone(), &dir, port, 48.0).unwrap();
        let link = |uuid| {
            web.link("https://v/", uuid)
                .split_once('#')
                .unwrap()
                .1
                .to_owned()
        };
        let (alex, steve) = (link(1), link(2));
        let mut seen_now = HashMap::new();
        seen_now.insert(1, seen("Alex", 0.0, DimensionKey::OVERWORLD));
        seen_now.insert(2, seen("Steve", 10.0, DimensionKey::OVERWORLD));
        web.set_seen(seen_now);

        let mut page = TcpStream::connect(("127.0.0.1", port)).unwrap();
        page.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        let mut body = String::new();
        std::io::Read::read_to_string(&mut page, &mut body).unwrap();
        assert!(body.starts_with("HTTP/1.1 200") && body.contains("Voix de proximit"));

        let mut stranger = open(port, "nope");
        assert_eq!(next(&mut stranger, false), br#"{"error":"unknown link"}"#);

        let mut a = open(port, &alex);
        let mut b = open(port, &steve);
        let text = String::from_utf8(next(&mut a, false)).unwrap();
        assert!(text.contains(r#""name":"Alex""#), "{text}");
        // Wait until both pages are in, then Alex speaks.
        while !web.state.lock().unwrap().clients.contains_key(&2) {
            std::thread::sleep(Duration::from_millis(10));
        }
        write_masked(&mut a, ws::BINARY, &[7; 640]);
        let heard = next(&mut b, true);
        assert_eq!(&heard[..16], &1u128.to_be_bytes());
        assert_eq!(&heard[16..], &[7; 640]);

        server.stop();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn positions_list_who_is_near() {
        let state = state();
        let text = state.positions(1);
        assert!(text.starts_with(r#"{"me":{"name":"Alex","pos":[0.00,64.00,0.00],"yaw":90.0"#));
        assert!(text.contains(r#""name":"Steve","pos":[30.00,64.00,0.00],"voice":true"#));
        assert!(!text.contains("Nether") && !text.contains("Far"));
        assert_eq!(state.positions(9), r#"{"me":null}"#);
        assert_eq!(json_string("a\"b\\\n"), r#""a\"b\\\u000a""#);
    }
}
