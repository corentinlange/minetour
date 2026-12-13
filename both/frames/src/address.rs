//! Links players type, checked before the server fetches anything: the
//! server sits on a home network, and a link must never make it reach a
//! machine there (its router's page, another server) or itself.
//!
//! A link is `http` or `https`, on port 80, 443, 8080 or 8443, with no
//! name and password in it, to a public name or address. A name must not
//! be one of a local network (`localhost`, `nas.local`, `box.lan`...), and
//! every address it stands for, looked up just before fetching, must be
//! public ([`public`]); the fetch then goes to the address checked, and
//! only there ([`crate::fetch`]), and each redirect is checked the same way.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Http,
    Https,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Host {
    Name(String),
    Ip(IpAddr),
}

/// A link that passed every check a link alone can pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    pub scheme: Scheme,
    pub host: Host,
    pub port: u16,
    /// The path and the query, from its `/`; the fragment is left out.
    pub path: String,
}

/// Why a link is refused, said to players in French.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotALink,
    Scheme,
    Credentials,
    Port,
    BadHost,
    LocalName,
    Private,
    Unknown,
    Blocked,
}

impl Refusal {
    pub fn message(self) -> &'static str {
        match self {
            Refusal::NotALink => "Ce n'est pas un lien (http:// ou https://)",
            Refusal::Scheme => "Seuls les liens http:// et https:// sont lus",
            Refusal::Credentials => "Pas de nom ni de mot de passe dans le lien",
            Refusal::Port => "Port refusé (80, 443, 8080 ou 8443 seulement)",
            Refusal::BadHost => "Adresse du site illisible",
            Refusal::LocalName => "Adresse refusée : réseau local",
            Refusal::Private => "Adresse refusée : réseau privé",
            Refusal::Unknown => "Site introuvable",
            Refusal::Blocked => "Ce site est bloqué sur ce serveur",
        }
    }
}

/// The ports a link may name.
const PORTS: [u16; 4] = [80, 443, 8080, 8443];
/// Names of machines on a local network, never on the internet.
const LOCAL_SUFFIXES: [&str; 11] = [
    "localhost",
    "local",
    "lan",
    "home",
    "internal",
    "intranet",
    "corp",
    "private",
    "localdomain",
    "arpa",
    "invalid",
];
/// YouTube's names, whose links `yt-dlp` reads (the voice server's own list).
const YOUTUBE: [&str; 4] = [
    "youtube.com",
    "m.youtube.com",
    "music.youtube.com",
    "youtu.be",
];

impl Url {
    pub fn parse(text: &str) -> Result<Url, Refusal> {
        let text = text.trim();
        if text.chars().any(char::is_control) {
            return Err(Refusal::NotALink);
        }
        let (scheme, rest) = text.split_once("://").ok_or(Refusal::NotALink)?;
        let scheme = match scheme.to_ascii_lowercase().as_str() {
            "http" => Scheme::Http,
            "https" => Scheme::Https,
            s if s
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) =>
            {
                return Err(Refusal::Scheme);
            }
            _ => return Err(Refusal::NotALink),
        };
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(end);
        if authority.contains('@') {
            return Err(Refusal::Credentials);
        }
        let (host, port) = split_port(authority)?;
        let port = match port {
            None => match scheme {
                Scheme::Http => 80,
                Scheme::Https => 443,
            },
            Some(p) => p.parse::<u16>().map_err(|_| Refusal::Port)?,
        };
        if !PORTS.contains(&port) {
            return Err(Refusal::Port);
        }
        let host = parse_host(host)?;
        let tail = tail.split('#').next().unwrap_or_default();
        let path = if tail.starts_with('/') {
            escape(tail)
        } else {
            format!("/{}", escape(tail))
        };
        Ok(Url {
            scheme,
            host,
            port,
            path,
        })
    }

    /// The host as a link writes it: a name, an IPv4 address or an IPv6
    /// one in brackets.
    pub fn host_text(&self) -> String {
        match &self.host {
            Host::Name(name) => name.clone(),
            Host::Ip(IpAddr::V4(ip)) => ip.to_string(),
            Host::Ip(IpAddr::V6(ip)) => format!("[{ip}]"),
        }
    }

    /// The link again, as it is fetched.
    pub fn text(&self) -> String {
        let scheme = match self.scheme {
            Scheme::Http => "http",
            Scheme::Https => "https",
        };
        let default = match self.scheme {
            Scheme::Http => 80,
            Scheme::Https => 443,
        };
        let port = if self.port == default {
            String::new()
        } else {
            format!(":{}", self.port)
        };
        format!("{scheme}://{}{port}{}", self.host_text(), self.path)
    }

    /// A YouTube video's page, which `yt-dlp` reads.
    pub fn is_youtube(&self) -> bool {
        let Host::Name(name) = &self.host else {
            return false;
        };
        let name = name.strip_prefix("www.").unwrap_or(name);
        YOUTUBE.contains(&name)
    }

    /// Where a redirect from this link goes (its `Location`), checked as
    /// any link.
    pub fn join(&self, location: &str) -> Result<Url, Refusal> {
        let location = location.trim();
        let lower = location.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            return Url::parse(location);
        }
        if location.contains("://") {
            return Err(Refusal::Scheme);
        }
        let scheme = match self.scheme {
            Scheme::Http => "http",
            Scheme::Https => "https",
        };
        if let Some(rest) = location.strip_prefix("//") {
            return Url::parse(&format!("{scheme}://{rest}"));
        }
        let base = format!("{scheme}://{}:{}", self.host_text(), self.port);
        if location.starts_with('/') {
            return Url::parse(&format!("{base}{location}"));
        }
        // Beside the current page: its path up to the last `/`.
        let path = self.path.split('?').next().unwrap_or("/");
        let dir = &path[..path.rfind('/').map_or(0, |i| i + 1)];
        let dir = if dir.is_empty() { "/" } else { dir };
        Url::parse(&format!("{base}{dir}{location}"))
    }
}

/// `host` and the port after it, if any: `[::1]:8080`, `example.com:443`.
fn split_port(authority: &str) -> Result<(&str, Option<&str>), Refusal> {
    if let Some(rest) = authority.strip_prefix('[') {
        let (inside, after) = rest.split_once(']').ok_or(Refusal::BadHost)?;
        return match after {
            "" => Ok((inside, None)),
            _ => match after.strip_prefix(':') {
                Some(port) => Ok((inside, Some(port))),
                None => Err(Refusal::BadHost),
            },
        };
    }
    match authority.split_once(':') {
        Some((_, port)) if port.contains(':') => Err(Refusal::BadHost),
        Some((host, port)) => Ok((host, Some(port))),
        None => Ok((authority, None)),
    }
}

/// A host: an address, or a name that looks like one of the internet's.
fn parse_host(host: &str) -> Result<Host, Refusal> {
    if let Ok(ip) = host.parse::<Ipv6Addr>() {
        return Ok(Host::Ip(IpAddr::V6(ip)));
    }
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return Ok(Host::Ip(IpAddr::V4(ip)));
    }
    let name = host.to_ascii_lowercase();
    let name = name.strip_suffix('.').unwrap_or(&name);
    let labels: Vec<&str> = name.split('.').collect();
    let well_formed = !name.is_empty()
        && name.len() <= 253
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        });
    if !well_formed {
        return Err(Refusal::BadHost);
    }
    let last = labels[labels.len() - 1];
    // `2130706433`, `127.1`, `0x7f.0.0.1`: addresses written otherwise.
    if last.chars().all(|c| c.is_ascii_digit()) {
        return Err(Refusal::BadHost);
    }
    if labels.len() < 2 || LOCAL_SUFFIXES.contains(&last) {
        return Err(Refusal::LocalName);
    }
    Ok(Host::Name(name.to_owned()))
}

/// The path with what a link can't hold raw (spaces, accents) escaped.
fn escape(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for c in path.chars() {
        if c.is_ascii_graphic() {
            out.push(c);
        } else {
            let mut bytes = [0; 4];
            for b in c.encode_utf8(&mut bytes).bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

/// Whether `ip` is an address of the internet: none of a local network,
/// of the machine itself, reserved, for documentation or multicast.
pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => public_v6(v6),
    }
}

fn public_v4(ip: Ipv4Addr) -> bool {
    let n = u32::from(ip);
    // (network, prefix length)
    const NOT_PUBLIC: [(u32, u32); 15] = [
        (0x0000_0000, 8),  // "this" network
        (0x0A00_0000, 8),  // 10/8, private
        (0x6440_0000, 10), // 100.64/10, the operator's NAT
        (0x7F00_0000, 8),  // loopback
        (0xA9FE_0000, 16), // link-local
        (0xAC10_0000, 12), // 172.16/12, private
        (0xC000_0000, 24), // IETF protocol assignments
        (0xC000_0200, 24), // documentation
        (0xC058_6300, 24), // 6to4 relays
        (0xC0A8_0000, 16), // 192.168/16, private
        (0xC612_0000, 15), // benchmarks
        (0xC633_6400, 24), // documentation
        (0xCB00_7100, 24), // documentation
        (0xE000_0000, 4),  // multicast
        (0xF000_0000, 4),  // reserved, broadcast
    ];
    !NOT_PUBLIC
        .iter()
        .any(|&(net, len)| n >> (32 - len) == net >> (32 - len))
}

fn public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return public_v4(v4);
    }
    let s = ip.segments();
    // Only global unicast, 2000::/3.
    if s[0] & 0xE000 != 0x2000 {
        return false;
    }
    match s[0] {
        // Teredo (2001::/32) and documentation (2001:db8::/32).
        0x2001 if s[1] == 0 || s[1] == 0x0DB8 => false,
        // 6to4: the IPv4 address it carries.
        0x2002 => public_v4(Ipv4Addr::new(
            (s[1] >> 8) as u8,
            s[1] as u8,
            (s[2] >> 8) as u8,
            s[2] as u8,
        )),
        _ => true,
    }
}

/// The address to fetch `url` from, out of those its name stands for:
/// the first, once every one is known to be public (a name standing for
/// a public and a private address is refused whole).
pub fn pick(url: &Url, addresses: &[IpAddr]) -> Result<IpAddr, Refusal> {
    let addresses: Vec<IpAddr> = match &url.host {
        Host::Ip(ip) => vec![*ip],
        Host::Name(_) => addresses.to_vec(),
    };
    let first = *addresses.first().ok_or(Refusal::Unknown)?;
    if addresses.iter().all(|ip| public(*ip)) {
        Ok(first)
    } else {
        Err(Refusal::Private)
    }
}

/// Whether the server's own list (`blocked` in its configuration: names,
/// with their subdomains, or addresses) refuses `url` or `ip`.
pub fn blocked(blocked: &[String], url: &Url, ip: Option<IpAddr>) -> bool {
    blocked.iter().any(|b| {
        let b = b.trim().to_ascii_lowercase();
        let b = b.trim_end_matches('.');
        if b.is_empty() {
            return false;
        }
        if let Ok(blocked_ip) = b.trim_matches(['[', ']']).parse::<IpAddr>() {
            return ip == Some(blocked_ip) || url.host == Host::Ip(blocked_ip);
        }
        match &url.host {
            Host::Name(name) => name == b || name.ends_with(&format!(".{b}")),
            Host::Ip(_) => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn plain_links_are_read() {
        let url = Url::parse(" https://Example.COM/a/b.png?x=1#top ").unwrap();
        assert_eq!(url.scheme, Scheme::Https);
        assert_eq!(url.host, Host::Name("example.com".into()));
        assert_eq!((url.port, url.path.as_str()), (443, "/a/b.png?x=1"));
        assert_eq!(url.text(), "https://example.com/a/b.png?x=1");
        let url = Url::parse("http://example.com:8080").unwrap();
        assert_eq!((url.port, url.path.as_str()), (8080, "/"));
        assert_eq!(url.text(), "http://example.com:8080/");
        let url = Url::parse("https://example.com?q=1").unwrap();
        assert_eq!(url.path, "/?q=1");
        // Accents and spaces are escaped, as a browser sends them.
        let url = Url::parse("https://example.com/été 1.png").unwrap();
        assert_eq!(url.path, "/%C3%A9t%C3%A9%201.png");
        let url = Url::parse("https://[2a00:1450:4007:80f::200e]:8443/x").unwrap();
        assert_eq!(url.host, Host::Ip(ip("2a00:1450:4007:80f::200e")));
        assert_eq!(url.text(), "https://[2a00:1450:4007:80f::200e]:8443/x");
    }

    #[test]
    fn what_is_not_a_web_link_is_refused() {
        let refused = |s: &str| Url::parse(s).unwrap_err();
        assert_eq!(refused("bonjour"), Refusal::NotALink);
        assert_eq!(refused("example.com/a.png"), Refusal::NotALink);
        assert_eq!(refused("file:///etc/passwd"), Refusal::Scheme);
        assert_eq!(refused("ftp://example.com/a"), Refusal::Scheme);
        assert_eq!(refused("gopher://example.com/"), Refusal::Scheme);
        assert_eq!(
            refused("https://user:pass@example.com/"),
            Refusal::Credentials
        );
        assert_eq!(
            refused("https://example.com@127.0.0.1/"),
            Refusal::Credentials
        );
        assert_eq!(refused("https://example.com:22/"), Refusal::Port);
        assert_eq!(refused("https://example.com:6379/"), Refusal::Port);
        assert_eq!(refused("https://example.com:99999/"), Refusal::Port);
        assert_eq!(refused("https://example.com:/"), Refusal::Port);
        assert_eq!(refused("https:///a.png"), Refusal::BadHost);
        assert_eq!(refused("https://exa mple.com/"), Refusal::BadHost);
        assert_eq!(refused("https://exa_mple.com/"), Refusal::BadHost);
        assert_eq!(refused("https://-a.com/"), Refusal::BadHost);
        assert_eq!(refused("https://[::1/"), Refusal::BadHost);
        assert_eq!(refused("https://a:b:c/"), Refusal::BadHost);
        assert_eq!(refused("https://example.com/\nx"), Refusal::NotALink);
    }

    #[test]
    fn local_names_are_refused() {
        for link in [
            "http://localhost/",
            "http://LOCALHOST:8080/",
            "http://localhost./",
            "http://app.localhost/",
            "http://nas.local/",
            "http://box.lan/",
            "http://box.home/",
            "http://grafana.internal/",
            "http://1.0.0.127.in-addr.arpa/",
            "http://server/",
            "http://router.localdomain/",
        ] {
            assert_eq!(Url::parse(link).unwrap_err(), Refusal::LocalName, "{link}");
        }
        // Addresses written as numbers in other ways.
        for link in [
            "http://2130706433/",
            "http://127.1/",
            "http://0x7f.0.0.1/",
            "http://0177.0.0.1/",
            "http://127.000.000.001/",
        ] {
            assert_eq!(Url::parse(link).unwrap_err(), Refusal::BadHost, "{link}");
        }
    }

    #[test]
    fn private_addresses_are_not_public() {
        for private in [
            "127.0.0.1",
            "127.255.255.254",
            "0.0.0.0",
            "10.0.0.1",
            "10.255.255.255",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.254",
            "100.64.0.1",
            "169.254.169.254",
            "192.0.0.8",
            "192.0.2.1",
            "198.18.0.1",
            "198.51.100.7",
            "203.0.113.9",
            "224.0.0.1",
            "239.255.255.250",
            "240.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::ffff:192.168.0.1",
            "::ffff:127.0.0.1",
            "::127.0.0.1",
            "fe80::1",
            "fc00::1",
            "fd12:3456:789a::1",
            "fec0::1",
            "ff02::1",
            "64:ff9b::a00:1",
            "2001:db8::1",
            "2001:0:4136:e378::1",
            "2002:c0a8:0101::1",
            "100::1",
        ] {
            assert!(!public(ip(private)), "{private}");
        }
        for open in [
            "1.1.1.1",
            "8.8.8.8",
            "93.184.216.34",
            "172.15.255.255",
            "172.32.0.0",
            "192.169.0.1",
            "100.63.255.255",
            "100.128.0.0",
            "2a00:1450:4007:80f::200e",
            "2606:4700::6810:84e5",
            "::ffff:8.8.8.8",
            "2002:0808:0808::1",
        ] {
            assert!(public(ip(open)), "{open}");
        }
    }

    #[test]
    fn a_name_must_stand_only_for_public_addresses() {
        let url = Url::parse("https://example.com/a.png").unwrap();
        assert_eq!(pick(&url, &[ip("93.184.216.34")]), Ok(ip("93.184.216.34")));
        assert_eq!(pick(&url, &[]), Err(Refusal::Unknown));
        // A name that also stands for a private address is refused whole.
        assert_eq!(
            pick(&url, &[ip("93.184.216.34"), ip("192.168.1.1")]),
            Err(Refusal::Private)
        );
        assert_eq!(pick(&url, &[ip("::1")]), Err(Refusal::Private));
        // An address in the link is checked itself, whatever was looked up.
        let url = Url::parse("http://192.168.1.1/").unwrap();
        assert_eq!(pick(&url, &[ip("8.8.8.8")]), Err(Refusal::Private));
        let url = Url::parse("http://[::ffff:10.0.0.1]/").unwrap();
        assert_eq!(pick(&url, &[]), Err(Refusal::Private));
        let url = Url::parse("http://8.8.8.8/").unwrap();
        assert_eq!(pick(&url, &[]), Ok(ip("8.8.8.8")));
    }

    #[test]
    fn redirects_are_links_like_any() {
        let base = Url::parse("https://example.com/images/cat.png?s=1").unwrap();
        let go = |l: &str| base.join(l).map(|u| u.text());
        assert_eq!(
            go("https://cdn.example.net/c.png").unwrap(),
            "https://cdn.example.net/c.png"
        );
        assert_eq!(
            go("//cdn.example.net/c.png").unwrap(),
            "https://cdn.example.net/c.png"
        );
        assert_eq!(go("/other.png").unwrap(), "https://example.com/other.png");
        assert_eq!(go("dog.png").unwrap(), "https://example.com/images/dog.png");
        assert_eq!(go("http://localhost/").unwrap_err(), Refusal::LocalName);
        assert_eq!(go("file:///etc/passwd").unwrap_err(), Refusal::Scheme);
        assert_eq!(
            go("http://192.168.0.1:8080/").map(|_| ()),
            Ok(()),
            "checked when looked up"
        );
        let base = Url::parse("http://example.com:8080").unwrap();
        assert_eq!(
            base.join("a.png").unwrap().text(),
            "http://example.com:8080/a.png"
        );
    }

    #[test]
    fn youtube_links_are_known() {
        for link in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://m.youtube.com/shorts/abc",
            "http://music.youtube.com/watch?v=x",
        ] {
            assert!(Url::parse(link).unwrap().is_youtube(), "{link}");
        }
        for link in [
            "https://youtube.com.evil.example/x",
            "https://example.com/youtube.com",
        ] {
            assert!(!Url::parse(link).unwrap().is_youtube(), "{link}");
        }
    }

    #[test]
    fn the_server_may_block_more() {
        let list = vec![
            "minetour.example".to_owned(),
            "203.0.114.5".into(),
            " ".into(),
        ];
        let url = Url::parse("https://minetour.example/a.png").unwrap();
        assert!(blocked(&list, &url, None));
        let url = Url::parse("https://map.minetour.example/").unwrap();
        assert!(blocked(&list, &url, None));
        let url = Url::parse("https://notminetour.example/").unwrap();
        assert!(!blocked(&list, &url, None));
        assert!(blocked(&list, &url, Some(ip("203.0.114.5"))));
        assert!(!blocked(&list, &url, Some(ip("203.0.114.6"))));
        assert!(!blocked(&[], &url, None));
    }
}
