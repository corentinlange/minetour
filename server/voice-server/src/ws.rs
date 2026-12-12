//! Just enough HTTP and WebSocket (RFC 6455) for the voice page: a request
//! head, the upgrade answer, and unfragmented frames. Browsers send small
//! messages in one frame; anything else closes the connection.
use sha1::{Digest, Sha1};
use std::io::{self, Read, Write};

const MAX_HEAD: usize = 8 * 1024;
/// Larger than any voice frame or position message.
pub const MAX_MESSAGE: usize = 64 * 1024;

pub struct Request {
    pub path: String,
    headers: Vec<(String, String)>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn is_upgrade(&self) -> bool {
        self.header("upgrade")
            .is_some_and(|v| v.eq_ignore_ascii_case("websocket"))
    }
}

/// Reads up to the blank line ending a request head.
pub fn read_request(stream: &mut impl Read) -> io::Result<Request> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() >= MAX_HEAD || stream.read(&mut byte)? == 0 {
            return Err(invalid("incomplete request"));
        }
        head.push(byte[0]);
    }
    parse_request(&head)
}

fn parse_request(head: &[u8]) -> io::Result<Request> {
    let text = std::str::from_utf8(head).map_err(|_| invalid("not text"))?;
    let mut lines = text.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    if first.next() != Some("GET") {
        return Err(invalid("only GET"));
    }
    let path = first.next().ok_or_else(|| invalid("no path"))?;
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned()))
        .collect();
    Ok(Request {
        path: path.split('?').next().unwrap_or("/").to_owned(),
        headers,
    })
}

/// The `101 Switching Protocols` answer to an upgrade request.
pub fn accept(request: &Request) -> io::Result<Vec<u8>> {
    let key = request
        .header("sec-websocket-key")
        .ok_or_else(|| invalid("no websocket key"))?;
    Ok(format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: {}\r\n\r\n",
        accept_key(key)
    )
    .into_bytes())
}

fn accept_key(key: &str) -> String {
    let mut sha = Sha1::new();
    sha.update(key.as_bytes());
    sha.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    base64(&sha.finalize())
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().fold(0u32, |n, &b| n << 8 | b as u32) << (8 * (3 - chunk.len()));
        for i in 0..=chunk.len() {
            out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
        for _ in chunk.len()..3 {
            out.push('=');
        }
    }
    out
}

#[derive(Debug, PartialEq)]
pub enum Message {
    Text(String),
    Binary(Vec<u8>),
    Ping(Vec<u8>),
    Close,
}

/// One message from the browser. Client frames are always masked.
pub fn read_message(stream: &mut impl Read) -> io::Result<Message> {
    let mut head = [0u8; 2];
    stream.read_exact(&mut head)?;
    let fin = head[0] & 0x80 != 0;
    let opcode = head[0] & 0x0F;
    if !fin || head[1] & 0x80 == 0 {
        return Err(invalid("fragmented or unmasked frame"));
    }
    let len = match head[1] & 0x7F {
        126 => {
            let mut n = [0u8; 2];
            stream.read_exact(&mut n)?;
            u16::from_be_bytes(n) as usize
        }
        127 => {
            let mut n = [0u8; 8];
            stream.read_exact(&mut n)?;
            usize::try_from(u64::from_be_bytes(n)).unwrap_or(usize::MAX)
        }
        n => n as usize,
    };
    if len > MAX_MESSAGE {
        return Err(invalid("message too large"));
    }
    let mut mask = [0u8; 4];
    stream.read_exact(&mut mask)?;
    let mut data = vec![0u8; len];
    stream.read_exact(&mut data)?;
    for (i, b) in data.iter_mut().enumerate() {
        *b ^= mask[i % 4];
    }
    match opcode {
        0x1 => String::from_utf8(data)
            .map(Message::Text)
            .map_err(|_| invalid("text not UTF-8")),
        0x2 => Ok(Message::Binary(data)),
        0x8 => Ok(Message::Close),
        0x9 => Ok(Message::Ping(data)),
        0xA => read_message(stream),
        _ => Err(invalid("unknown opcode")),
    }
}

/// A server frame: unmasked, in one piece.
pub fn frame(opcode: u8, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 10);
    out.push(0x80 | opcode);
    match data.len() {
        n if n < 126 => out.push(n as u8),
        n if n <= u16::MAX as usize => {
            out.push(126);
            out.extend((n as u16).to_be_bytes());
        }
        n => {
            out.push(127);
            out.extend((n as u64).to_be_bytes());
        }
    }
    out.extend_from_slice(data);
    out
}

pub fn write_frame(stream: &mut impl Write, opcode: u8, data: &[u8]) -> io::Result<()> {
    stream.write_all(&frame(opcode, data))
}

pub const TEXT: u8 = 0x1;
pub const BINARY: u8 = 0x2;
pub const CLOSE: u8 = 0x8;
pub const PONG: u8 = 0xA;

fn invalid(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_key_of_the_rfc_example() {
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(base64(b"a"), "YQ==");
    }

    #[test]
    fn reads_a_request_head() {
        let head = b"GET /ws?x=1 HTTP/1.1\r\nHost: a\r\nUpgrade: WebSocket\r\n\r\nrest";
        let request = read_request(&mut &head[..]).unwrap();
        assert_eq!(request.path, "/ws");
        assert!(request.is_upgrade());
        assert_eq!(request.header("HOST"), Some("a"));
        assert!(read_request(&mut &b"POST / HTTP/1.1\r\n\r\n"[..]).is_err());
        assert!(read_request(&mut &b"GET / HTTP/1.1\r\n"[..]).is_err());
    }

    fn masked(opcode: u8, data: &[u8]) -> Vec<u8> {
        let mask = [1, 2, 3, 4];
        let mut out = frame(opcode, data);
        let start = out.len() - data.len();
        out[1] |= 0x80;
        let body: Vec<u8> = data
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ mask[i % 4])
            .collect();
        out.truncate(start);
        out.extend(mask);
        out.extend(body);
        out
    }

    #[test]
    fn reads_masked_messages_of_every_length() {
        for len in [0, 5, 125, 126, 640, 70_000 / 2] {
            let data: Vec<u8> = (0..len).map(|i| i as u8).collect();
            let bytes = masked(BINARY, &data);
            assert_eq!(
                read_message(&mut &bytes[..]).unwrap(),
                Message::Binary(data)
            );
        }
        let bytes = masked(TEXT, "é".as_bytes());
        assert_eq!(
            read_message(&mut &bytes[..]).unwrap(),
            Message::Text("é".into())
        );
    }

    #[test]
    fn refuses_what_a_browser_never_sends() {
        let unmasked = frame(BINARY, b"abc");
        assert!(read_message(&mut &unmasked[..]).is_err());
        let mut fragment = masked(BINARY, b"abc");
        fragment[0] &= 0x7F;
        assert!(read_message(&mut &fragment[..]).is_err());
        let mut huge = vec![0x82, 0xFF];
        huge.extend((MAX_MESSAGE as u64 + 1).to_be_bytes());
        assert!(read_message(&mut &huge[..]).is_err());
    }
}
