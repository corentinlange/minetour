//! The client's half: the menu, the choreographies heard of, the dances
//! learned by watching, and what the HUD says of it all.
use crate::gestures::GESTURES;
use crate::proto::{self, Ask, Group, NONE};
use crate::server::{JOIN_RANGE, STAY_RANGE, distance};
use crate::stage::{self, Dance};
use mod_api::{CameraType, ClientHost, DrawContext, PayloadBytes, PayloadId};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Instant;

pub const ID: &str = "emotes";
/// Into the choreography close by, or the menu.
pub const KEY: &str = "menu";

/// A dancer is watched from this close, in front of the player's eyes, for
/// this many ticks.
const WATCH_RANGE: f64 = 13.0;
const WATCH_TICKS: u32 = 60;
/// The cosine of how far from the middle of the view.
const IN_VIEW: f64 = 0.8;
/// How long « Nouvelle emote » shows, in seconds.
const NEWS: f32 = 5.0;

const BACK: u32 = 0xc010_0c08;
const BOX: u32 = 0xe020_1810;
const TITLE: u32 = 0xffff_d36b;
const TEXT: u32 = 0xffff_ffff;
const GREY: u32 = 0xffb8_b0a0;
const DARK: u32 = 0xff70_685c;
const BUTTON: u32 = 0xc02a_2218;
const HOVER: u32 = 0xe05a_4428;
const SHADE: u32 = 0x9010_0c08;

const COLUMNS: usize = 4;
const CELL: [f32; 2] = [84.0, 15.0];
const GAP: f32 = 3.0;
const HEAD: f32 = 14.0;

static CLIENT: LazyLock<Mutex<Client>> = LazyLock::new(Default::default);

pub fn client() -> MutexGuard<'static, Client> {
    CLIENT.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
pub struct Client {
    dances: Vec<Dance>,
    /// The dances known, a bit each.
    known: u32,
    groups: Vec<Group>,
    now: i64,
    ticked: Option<Instant>,
    watched: Option<Watched>,
    /// The dance just learned, and when.
    news: Option<(usize, Instant)>,
    /// Our own emote, for the camera.
    acting: Option<Acting>,
}

/// Someone dancing a dance we don't know, and for how long we watched.
struct Watched {
    dancer: u32,
    dance: usize,
    ticks: u32,
}

struct Acting {
    at: [f64; 3],
    /// The tick it ends on by itself.
    until: Option<i64>,
    /// We left the first person for it.
    turned: bool,
}

/// What `entity` dances with others: the dance, the beats into it, and
/// whose takes.
#[cfg_attr(not(feature = "animations"), allow(dead_code))]
pub fn choreography(entity: u32) -> Option<(usize, f32, u32)> {
    let c = client();
    let g = c.groups.iter().find(|g| g.members.contains(&entity))?;
    let since = c
        .ticked
        .map_or(0.0, |t| (t.elapsed().as_secs_f64() * 20.0).min(1.0));
    let beats = ((c.now - g.start) as f64 + since) / f64::from(g.beat);
    Some((usize::from(g.dance), beats as f32, g.leader))
}

impl Client {
    pub fn known(&mut self, bytes: &[u8]) {
        if let Some((known, new)) = proto::read_known(bytes) {
            self.known = known;
            if new != NONE {
                self.watched = None;
                self.news = Some((usize::from(new), Instant::now()));
            }
        }
    }

    pub fn groups(&mut self, bytes: &[u8]) {
        if let Some(groups) = proto::read_groups(bytes) {
            self.groups = groups;
        }
    }

    pub fn disconnected(&mut self) {
        *self = Self::default();
    }

    fn knows(&self, dance: usize) -> bool {
        dance < 32 && self.known & 1 << dance != 0
    }

    fn title(&self, dance: usize) -> &'static str {
        self.dances.get(dance).map_or("?", |d| d.title)
    }

    /// The closest choreography we could join, and our own if in one.
    fn near(&self, host: &dyn ClientHost) -> (Option<&Group>, Option<&Group>) {
        let Some(me) = host.local_player().map(|p| p.entity()) else {
            return (None, None);
        };
        if let Some(own) = self.groups.iter().find(|g| g.members.contains(&me.id())) {
            return (None, Some(own));
        }
        let Some(at) = me.position(host) else {
            return (None, None);
        };
        let away = |g: &Group| {
            let members = g.members.iter().filter_map(|m| host.entity(*m));
            members
                .filter_map(|m| m.position(host))
                .map(|p| distance(p, at))
                .min_by(f64::total_cmp)
        };
        let near = self
            .groups
            .iter()
            .filter_map(|g| Some((g, away(g)?)))
            .filter(|(_, d)| *d <= JOIN_RANGE)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        (near.map(|(g, _)| g), None)
    }

    /// The one we watch: a dancer of a dance we don't know, in front of us.
    fn dancer_in_view(
        &self,
        host: &dyn ClientHost,
        people: &[(u32, usize)],
    ) -> Option<(u32, usize)> {
        let me = host.local_player()?.entity();
        let eyes = me.eye_position(host)?;
        let [yaw, pitch] = me.rotation(host)?.map(|a| f64::from(a).to_radians());
        let look = [
            -yaw.sin() * pitch.cos(),
            -pitch.sin(),
            yaw.cos() * pitch.cos(),
        ];
        people
            .iter()
            .filter(|(_, dance)| !self.knows(*dance))
            .filter_map(|(id, dance)| {
                let at = host.entity(*id)?.position(host)?;
                let to = [at[0], at[1] + 1.0, at[2]];
                Some(((*id, *dance), in_view(eyes, look, to)?))
            })
            // The one already watched, first.
            .min_by(|a, b| {
                let last = |id| self.watched.as_ref().is_none_or(|w| w.dancer != id);
                (last(a.0.0), a.1)
                    .partial_cmp(&(last(b.0.0), b.1))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(who, _)| who)
    }
}

/// How far `at` is, if it is near and near the middle of the view.
fn in_view(eyes: [f64; 3], look: [f64; 3], at: [f64; 3]) -> Option<f64> {
    let away = distance(eyes, at);
    if away > WATCH_RANGE {
        return None;
    }
    let along: f64 = (0..3).map(|i| (at[i] - eyes[i]) * look[i]).sum();
    (along >= IN_VIEW * away).then_some(away)
}

/// Every tick of the client.
pub fn tick(host: &mut dyn ClientHost, clicks: Vec<([f32; 2], [f32; 2])>) {
    let people = stage::people_dancing(host);
    let mut asked = None;
    let mut learned = None;
    {
        let mut c = client();
        if c.dances.is_empty() {
            c.dances = stage::dances(host);
        }
        c.now = host.clock().map_or(c.now + 1, |clock| clock.game_time);
        c.ticked = Some(Instant::now());
        match c.dancer_in_view(host, &people) {
            Some((dancer, dance)) => {
                let ticks = match &c.watched {
                    Some(w) if w.dance == dance => w.ticks + 1,
                    _ => 0,
                };
                // Said again every second until the server answers.
                if ticks >= WATCH_TICKS && (ticks - WATCH_TICKS).is_multiple_of(20) {
                    learned = Some((dance, dancer));
                }
                c.watched = Some(Watched {
                    dancer,
                    dance,
                    ticks,
                });
            }
            None => c.watched = None,
        }
        for (size, mouse) in clicks {
            asked = c.clicked(size, mouse).or(asked);
        }
    }
    if let Some((dance, dancer)) = learned {
        let bytes = proto::write_seen(dance as u8, dancer);
        send(host, proto::SEEN, bytes);
    }
    if asked.is_some() {
        host.close_screen();
    }
    if host.consume_click(ID, KEY) && host.mod_screen().is_none() {
        let me = host.local_player().map(|p| p.entity());
        let sneaking = me.and_then(|me| me.is_shift_key_down(&*host)) == Some(true);
        let joins = {
            let c = client();
            matches!(c.near(host), (Some(g), _) if c.knows(usize::from(g.dance)))
        };
        if joins && !sneaking {
            asked = Some(Ask::Join);
        } else {
            host.mod_screen_open(ID);
        }
    }
    if let Some(ask) = asked {
        send(host, proto::ASK, ask.write());
    }
    film(host, asked);
}

/// Shows the player to themselves while their emote lasts, then goes back
/// to the first person.
fn film(host: &mut dyn ClientHost, asked: Option<Ask>) {
    let Some(me) = host.local_player().map(|p| p.entity()) else {
        return;
    };
    let Some(at) = me.position(host) else {
        return;
    };
    let mut c = client();
    let dancing = c.groups.iter().any(|g| g.members.contains(&me.id()));
    if dancing && c.acting.is_none() {
        c.acting = Some(Acting::new(host, at, None));
    }
    if let Some(Ask::Gesture(n)) = asked {
        let seconds = GESTURES.get(usize::from(n)).and_then(|g| g.seconds);
        let until = seconds.map(|s| c.now + (s * 20.0) as i64);
        let turned = c.acting.as_ref().is_some_and(|a| a.turned);
        let mut acting = Acting::new(host, at, until);
        acting.turned |= turned;
        c.acting = Some(acting);
    }
    let over = c.acting.as_ref().is_some_and(|a| {
        distance(a.at, at) > STAY_RANGE
            || a.until.is_some_and(|t| c.now >= t)
            || asked == Some(Ask::Stop)
    });
    if over
        && let Some(acting) = c.acting.take()
        && acting.turned
        && host.camera_type() == CameraType::ThirdPersonBack
    {
        host.set_camera_type(CameraType::FirstPerson);
    }
    if over && !matches!(asked, Some(Ask::Gesture(_))) {
        // Until the server says so.
        let id = me.id();
        for g in &mut c.groups {
            g.members.retain(|m| *m != id);
        }
    }
}

impl Acting {
    fn new(host: &dyn ClientHost, at: [f64; 3], until: Option<i64>) -> Self {
        let turned = host.camera_type() == CameraType::FirstPerson;
        if turned {
            host.set_camera_type(CameraType::ThirdPersonBack);
        }
        Self { at, until, turned }
    }
}

fn send(host: &mut dyn ClientHost, id: &str, bytes: Vec<u8>) {
    let _ = host.send_payload_to_server(&PayloadId(id.into()), PayloadBytes(bytes));
}

/// "B": the key a mapping of the mod is on.
fn key_name(host: &dyn ClientHost, id: &str) -> String {
    let key = host.mod_key(ID, id).map(|(k, _)| k).unwrap_or_default();
    match key.rsplit('.').next().unwrap_or_default() {
        "" | "unknown" => "?".to_owned(),
        name => name.to_uppercase(),
    }
}

// ---- The menu ----

/// Where each gesture then each dance is on a screen of `size`.
struct Layout {
    frame: [f32; 4],
    gestures: Vec<[f32; 4]>,
    dances: Vec<[f32; 4]>,
}

fn layout([w, h]: [f32; 2], dances: usize) -> Layout {
    let rows = |n: usize| n.div_ceil(COLUMNS) as f32 * (CELL[1] + GAP);
    let width = CELL[0].min((w - 20.0) / COLUMNS as f32 - GAP);
    let across = COLUMNS as f32 * (width + GAP) - GAP;
    let height = 2.0 * HEAD + rows(GESTURES.len()) + rows(dances) + HEAD;
    let (left, top) = ((w - across) / 2.0, ((h - height) / 2.0).max(2.0));
    let cells = |top: f32, n: usize| {
        (0..n)
            .map(|i| {
                let x = left + (i % COLUMNS) as f32 * (width + GAP);
                let y = top + (i / COLUMNS) as f32 * (CELL[1] + GAP);
                [x, y, width, CELL[1]]
            })
            .collect()
    };
    let gestures = top + HEAD;
    Layout {
        frame: [left - 6.0, top - 4.0, across + 12.0, height + 6.0],
        gestures: cells(gestures, GESTURES.len()),
        dances: cells(gestures + rows(GESTURES.len()) + HEAD, dances),
    }
}

fn inside([x, y, w, h]: [f32; 4], [mx, my]: [f32; 2]) -> bool {
    mx >= x && mx < x + w && my >= y && my < y + h
}

impl Client {
    fn clicked(&self, size: [f32; 2], mouse: [f32; 2]) -> Option<Ask> {
        let l = layout(size, self.dances.len());
        let hit = |cells: &[[f32; 4]]| cells.iter().position(|c| inside(*c, mouse));
        if let Some(n) = hit(&l.gestures) {
            return Some(Ask::Gesture(n as u8));
        }
        let n = hit(&l.dances)?;
        self.knows(n).then_some(Ask::Dance(n as u8))
    }

    pub fn draw_menu(&self, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        let [w, h] = draw.size();
        let l = layout([w, h], self.dances.len());
        draw.fill([0.0, 0.0, w, h], SHADE);
        draw.fill(l.frame, BOX);
        let left = l.gestures[0][0];
        draw.text("Gestes", [left, l.gestures[0][1] - HEAD + 3.0], TITLE, true);
        for (cell, gesture) in l.gestures.iter().zip(&GESTURES) {
            button(draw, *cell, gesture.title, TEXT, inside(*cell, mouse));
        }
        let Some(first) = l.dances.first() else {
            return;
        };
        let count = (0..self.dances.len()).filter(|n| self.knows(*n)).count();
        let title = format!("Danses  {count}/{}", self.dances.len());
        draw.text(&title, [left, first[1] - HEAD + 3.0], TITLE, true);
        for (n, (cell, dance)) in l.dances.iter().zip(&self.dances).enumerate() {
            if self.knows(n) {
                button(draw, *cell, dance.title, TEXT, inside(*cell, mouse));
            } else {
                button(draw, *cell, "???", DARK, false);
            }
        }
        let hint = "Regarde un PNJ danser pour apprendre sa danse.";
        let y = l.frame[1] + l.frame[3] - 12.0;
        centred(draw, hint, w / 2.0, y, GREY);
    }

    // ---- The HUD ----

    pub fn draw_hud(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext) {
        let [w, h] = draw.size();
        let middle = w / 2.0;
        if let Some((dance, at)) = self.news
            && at.elapsed().as_secs_f32() < NEWS
        {
            let name = self.title(dance);
            let hint = format!("{} pour la danser", key_name(host, KEY));
            let wide = [name, "Nouvelle emote !", &hint]
                .map(|t| draw.text_width(t))
                .into_iter()
                .fold(0.0, f32::max)
                + 24.0;
            // It slides in from the top.
            let slide = (at.elapsed().as_secs_f32() / 0.25).min(1.0);
            let y = -44.0 + 52.0 * slide;
            draw.fill([middle - wide / 2.0, y, wide, 40.0], BACK);
            draw.fill([middle - wide / 2.0, y, wide, 1.0], TITLE);
            centred(draw, "Nouvelle emote !", middle, y + 5.0, TITLE);
            centred(draw, name, middle, y + 16.0, TEXT);
            centred(draw, &hint, middle, y + 28.0, GREY);
        }
        let y = h - 76.0;
        if let Some(watched) = &self.watched
            && watched.ticks > 10
        {
            let line = "Tu observes une danse inconnue…";
            centred(draw, line, middle, y, TEXT);
            let done = (watched.ticks as f32 / WATCH_TICKS as f32).min(1.0);
            draw.fill([middle - 40.0, y + 11.0, 80.0, 3.0], BACK);
            draw.fill([middle - 40.0, y + 11.0, 80.0 * done, 3.0], TITLE);
            return;
        }
        let key = key_name(host, KEY);
        let line = match self.near(host) {
            (_, Some(own)) if own.members.len() > 1 => {
                format!(
                    "Vous êtes {} à danser, bouge pour arrêter",
                    own.members.len()
                )
            }
            (_, Some(_)) => "Bouge pour arrêter de danser".to_owned(),
            (Some(g), _) if self.knows(usize::from(g.dance)) => {
                let title = self.title(usize::from(g.dance));
                format!("{key} : rejoindre « {title} » ({})", g.members.len())
            }
            (Some(_), _) => "Une chorégraphie que tu ne connais pas encore".to_owned(),
            _ => return,
        };
        let wide = draw.text_width(&line) + 8.0;
        draw.fill([middle - wide / 2.0, y - 3.0, wide, 13.0], 0x7800_0000);
        centred(draw, &line, middle, y, TEXT);
    }
}

fn button(draw: &mut dyn DrawContext, cell: [f32; 4], label: &str, color: u32, hovered: bool) {
    draw.fill(cell, if hovered { HOVER } else { BUTTON });
    centred(draw, label, cell[0] + cell[2] / 2.0, cell[1] + 4.0, color);
}

fn centred(draw: &mut dyn DrawContext, text: &str, x: f32, y: f32, color: u32) {
    let left = x - draw.text_width(text) / 2.0;
    draw.text(text, [left, y], color, true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_fits_and_its_buttons_answer() {
        let mut c = Client {
            dances: vec![
                Dance {
                    id: "a",
                    title: "A"
                };
                17
            ],
            known: 0b10,
            ..Client::default()
        };
        for size in [[457.0, 257.0], [427.0, 240.0], [320.0, 180.0]] {
            let l = layout(size, 17);
            for [x, y, w, h] in l.gestures.iter().chain(&l.dances) {
                assert!(*x >= 0.0 && x + w <= size[0] && *y >= 0.0 && y + h <= size[1]);
            }
            let middle = |[x, y, w, h]: [f32; 4]| [x + w / 2.0, y + h / 2.0];
            assert_eq!(
                c.clicked(size, middle(l.gestures[3])),
                Some(Ask::Gesture(3))
            );
            assert_eq!(c.clicked(size, middle(l.dances[1])), Some(Ask::Dance(1)));
            assert_eq!(c.clicked(size, middle(l.dances[2])), None);
            assert_eq!(c.clicked(size, [0.0, 0.0]), None);
        }
        c.known(&proto::write_known(0b110, 2));
        assert!(c.knows(2) && !c.knows(3));
        assert_eq!(c.news.map(|n| n.0), Some(2));
    }

    #[test]
    fn only_what_is_close_and_ahead_is_watched() {
        let (eyes, south) = ([0.0, 65.6, 0.0], [0.0, 0.0, 1.0]);
        assert!(in_view(eyes, south, [1.0, 65.0, 6.0]).is_some());
        assert!(in_view(eyes, south, [0.0, 65.0, 14.0]).is_none());
        assert!(in_view(eyes, south, [0.0, 65.0, -6.0]).is_none());
        assert!(in_view(eyes, south, [6.0, 65.0, 2.0]).is_none());
    }
}
