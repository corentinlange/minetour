//! What a display block keeps in its block entity: which kind it is, the
//! settings players chose in its menu, where its video is, and what the
//! server found at its link. The server alone writes it; clients get it
//! whole (`block_entity_update_tag`) and draw from it.
//!
//! Sizes and offsets are whole sixteenths of a block, so what a menu sends
//! is exactly what is kept.

use mod_api::{Compound, Tag};

/// The three display blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A picture frame on a wall, a floor or a ceiling.
    Frame,
    /// A flat television, on its stand or on a wall.
    Tv,
    /// A projector: the picture shows on what it points at.
    Projector,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Frame, Kind::Tv, Kind::Projector];

    pub fn id(self) -> &'static str {
        match self {
            Kind::Frame => "frame",
            Kind::Tv => "tv",
            Kind::Projector => "projector",
        }
    }

    /// The block's id, `frames:tv`.
    pub fn block(self) -> &'static str {
        match self {
            Kind::Frame => "frames:frame",
            Kind::Tv => "frames:tv",
            Kind::Projector => "frames:projector",
        }
    }

    pub fn of_block(block: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.block() == block)
    }

    pub fn parse(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id() == id)
    }

    /// Its name, as players read it.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Frame => "Cadre",
            Kind::Tv => "Télé",
            Kind::Projector => "Projecteur",
        }
    }

    /// The smallest and the largest picture, in sixteenths of a block; a
    /// projector's zoom ([`Display::projected`]).
    pub fn sizes(self) -> (u16, u16) {
        match self {
            Kind::Projector => (MIN_ZOOM, MAX_ZOOM),
            _ => (MIN_SIDE, 16 * 16),
        }
    }

    /// A new block's settings.
    pub fn defaults(self) -> Settings {
        let base = Settings {
            url: String::new(),
            size: 16,
            offset: [0; 3],
            rotation: 0,
            mirror: false,
            volume: 50,
            range: 16,
            looped: false,
            brightness: 100,
            lit: true,
        };
        match self {
            Kind::Frame => Settings {
                lit: false,
                range: 8,
                ..base
            },
            // Two blocks wide.
            Kind::Tv => Settings { size: 32, ..base },
            // Zoom 1: four blocks wide on a wall six blocks away.
            Kind::Projector => Settings {
                size: ZOOM_ONE,
                range: 24,
                ..base
            },
        }
    }
}

/// The longest link kept.
pub const MAX_URL: usize = 1000;
/// The smallest picture side, a quarter of a block.
pub const MIN_SIDE: u16 = 4;
/// How far a picture may be moved off its block, in sixteenths.
pub const MAX_OFFSET: i16 = 16 * 16;
/// How far a projector's picture may be moved on its wall, in sixteenths,
/// and its step: half a block.
pub const MAX_SHIFT: i16 = 8 * 16;
pub const SHIFT_STEP: i16 = 8;
pub const MAX_RANGE: u8 = 48;
pub const MIN_BRIGHTNESS: u8 = 10;
/// How far a projector reaches, in blocks: past it, its beam is lost.
pub const MAX_DISTANCE: u8 = 48;
/// A projector's zoom is kept in `size`: its picture's longest side on a
/// wall [`ZOOM_WALL`] blocks away, in sixteenths. 64 is zoom 1, four blocks.
pub const ZOOM_ONE: u16 = 64;
pub const MIN_ZOOM: u16 = 32;
pub const MAX_ZOOM: u16 = 192;
pub const ZOOM_STEP: u16 = 16;
pub const ZOOM_WALL: f32 = 6.0;

/// What players choose in a display's menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// What it shows: a picture's or a video's link; empty for nothing.
    pub url: String,
    /// The picture's longest side, in sixteenths of a block: its shape is
    /// the picture's own, never stretched. A projector's zoom.
    pub size: u16,
    /// Moved right, up and out from where it would be, in sixteenths. A
    /// projector's picture moves on its wall, by half blocks: never out.
    pub offset: [i16; 3],
    /// Quarter turns clockwise of what shows in the picture, 0 to 3.
    pub rotation: u8,
    /// Shown as in a mirror, left for right.
    pub mirror: bool,
    /// The sound's volume, 0 to 100.
    pub volume: u8,
    /// How far the sound is heard, in blocks.
    pub range: u8,
    /// A video starts again at its end.
    pub looped: bool,
    /// 10 to 100: how bright the picture is.
    pub brightness: u8,
    /// Lit from within, as bright at night; else lit as the block is.
    pub lit: bool,
}

impl Settings {
    /// Cuts what a player sent to what `kind` keeps.
    pub fn tidy(mut self, kind: Kind) -> Settings {
        self.url = clean_url(&self.url);
        let (min, max) = kind.sizes();
        self.size = self.size.clamp(min, max);
        let most = if kind == Kind::Projector {
            MAX_SHIFT
        } else {
            MAX_OFFSET
        };
        for o in &mut self.offset {
            *o = (*o).clamp(-most, most);
        }
        if kind == Kind::Projector {
            self.offset[2] = 0;
        }
        self.rotation %= 4;
        self.volume = self.volume.min(100);
        self.range = self.range.clamp(1, MAX_RANGE);
        self.brightness = self.brightness.clamp(MIN_BRIGHTNESS, 100);
        self
    }
}

/// A link as players typed it: trimmed, without control characters, at
/// most [`MAX_URL`] characters.
pub fn clean_url(url: &str) -> String {
    url.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_URL)
        .collect()
}

/// The step a size button takes from `value` (sixteenths): a quarter of a
/// block up to four blocks, then a whole block.
pub fn size_step(value: u16, up: bool) -> u16 {
    let big = if up { value >= 64 } else { value > 64 };
    if big { 16 } else { 4 }
}

/// `value` one size step up or down, within `kind`'s sizes. A size off
/// the steps comes back onto them. A projector's zoom goes by quarters.
pub fn step_size(value: u16, up: bool, kind: Kind) -> u16 {
    let step = if kind == Kind::Projector {
        ZOOM_STEP
    } else {
        size_step(value, up)
    };
    let next = if up {
        (value / step + 1) * step
    } else {
        value.div_ceil(step).saturating_sub(1) * step
    };
    let (min, max) = kind.sizes();
    next.clamp(min, max)
}

/// A projector's shift one half block up or down, within its limits. A
/// shift off the halves comes back onto them.
pub fn step_shift(value: i16, up: bool) -> i16 {
    let next = if up {
        value.div_euclid(SHIFT_STEP) + 1
    } else {
        (value + SHIFT_STEP - 1).div_euclid(SHIFT_STEP) - 1
    };
    (next * SHIFT_STEP).clamp(-MAX_SHIFT, MAX_SHIFT)
}

/// What the server found at a display's link.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MediaKind {
    /// Nothing yet, nothing there, or refused: the status says which.
    #[default]
    None,
    /// A still picture, which clients ask for once.
    Picture,
    /// Moving pictures the server sends while it plays: a video, or an
    /// animated GIF.
    Video,
}

impl MediaKind {
    fn id(self) -> u8 {
        match self {
            MediaKind::None => 0,
            MediaKind::Picture => 1,
            MediaKind::Video => 2,
        }
    }

    fn from_id(id: u8) -> MediaKind {
        match id {
            1 => MediaKind::Picture,
            2 => MediaKind::Video,
            _ => MediaKind::None,
        }
    }
}

/// What the server found at the link, for clients to draw.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Media {
    /// Names what was found, so clients know when to ask again: the link's
    /// hash and how many times it was loaded again.
    pub id: u64,
    pub kind: MediaKind,
    /// The picture's or the video's own size, in pixels: its shape.
    pub size: [u16; 2],
    /// A video's length, in milliseconds; 0 when unknown.
    pub duration: u64,
    /// Whether a video has sound.
    pub sound: bool,
    /// What players read on the display instead: « Chargement… », or why
    /// nothing shows. Empty when it shows.
    pub status: String,
}

/// A display block's data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Display {
    pub kind: Kind,
    pub settings: Settings,
    pub media: Media,
    /// A video waits where it was.
    pub paused: bool,
    /// Where the video is, in milliseconds (the server keeps it as it plays).
    pub position: u64,
    /// How many times its link was loaded again (« Recharger »).
    pub reload: u32,
    /// The level it is in, once the server wrote it: its block entity's
    /// tick doesn't say.
    pub dimension: String,
    /// How many blocks ahead the first block a projector meets is (1 for
    /// the block right in front); 0 while it met none. The server's guess,
    /// for the sound and who is near; each game finds its wall itself.
    pub reach: u8,
}

impl Display {
    pub fn new(kind: Kind) -> Display {
        Display {
            kind,
            settings: kind.defaults(),
            media: Media::default(),
            paused: false,
            position: 0,
            reload: 0,
            dimension: String::new(),
            reach: 0,
        }
    }

    /// About how far a projector's picture is from its front, in blocks:
    /// on the first block it meets, three blocks while it meets none.
    pub fn projection(&self) -> f32 {
        match self.reach {
            0 => 3.0,
            reach => f32::from(reach - 1),
        }
    }

    /// A projector's picture on a wall `depth` blocks from its lens: the
    /// farther, the larger, as its zoom says ([`ZOOM_WALL`]).
    pub fn projected(&self, depth: f32) -> [f32; 2] {
        let longest = depth * f32::from(self.settings.size) / 16.0 / ZOOM_WALL;
        self.sized(longest.clamp(f32::from(MIN_SIDE) / 16.0, 32.0))
    }

    /// The shape of what it shows, width and height in any unit: the
    /// picture's or the video's own, or the usual one of `kind` until the
    /// server says.
    pub fn shape(&self) -> [u16; 2] {
        match self.media.size {
            [w, h] if w > 0 && h > 0 => [w, h],
            _ if self.kind == Kind::Frame => [1, 1],
            _ => [16, 9],
        }
    }

    /// The picture's width and height as it shows, in blocks: its shape,
    /// turned, its longest side the size chosen. A television's screen
    /// stays 16:9: a picture of another shape shows whole within it.
    pub fn picture(&self) -> [f32; 2] {
        if self.kind == Kind::Projector {
            return self.projected(self.projection());
        }
        self.sized(f32::from(self.settings.size) / 16.0)
    }

    /// Its shape, turned, its longest side `longest` blocks.
    fn sized(&self, longest: f32) -> [f32; 2] {
        let shape = if self.kind == Kind::Tv {
            [16, 9]
        } else {
            self.shape()
        };
        let [mut w, mut h] = shape.map(f32::from);
        if self.settings.rotation % 2 == 1 {
            (w, h) = (h, w);
        }
        if w >= h {
            [longest, longest * h / w]
        } else {
            [longest * w / h, longest]
        }
    }

    /// From a block entity's data; `kind` when it says none.
    pub fn read(nbt: &Compound, kind: Kind) -> Display {
        let Some(Tag::Compound(c)) = nbt.get(&KEY.into()) else {
            return Display::new(kind);
        };
        let kind = string(c, "kind")
            .and_then(|k| Kind::parse(&k))
            .unwrap_or(kind);
        let d = Settings {
            url: string(c, "url").unwrap_or_default(),
            ..kind.defaults()
        };
        let num = |key: &str, default: i32| int(c, key).unwrap_or(default);
        let settings = Settings {
            // Blocks of 0.1.0 kept a width and a height: their longest side.
            size: int(c, "size")
                .or_else(|| Some(int(c, "width")?.max(int(c, "height")?)))
                .unwrap_or(d.size.into())
                .clamp(0, 0xFFFF) as u16,
            offset: ["ox", "oy", "oz"].map(|k| num(k, 0).clamp(-0x8000, 0x7FFF) as i16),
            rotation: num("rotation", 0).clamp(0, 3) as u8,
            mirror: num("mirror", 0) != 0,
            volume: num("volume", d.volume.into()).clamp(0, 255) as u8,
            range: num("range", d.range.into()).clamp(0, 255) as u8,
            looped: num("loop", 0) != 0,
            brightness: num("brightness", d.brightness.into()).clamp(0, 255) as u8,
            lit: num("lit", i32::from(d.lit)) != 0,
            ..d
        }
        .tidy(kind);
        let media = Media {
            id: long(c, "media") as u64,
            kind: MediaKind::from_id(num("media_kind", 0).clamp(0, 255) as u8),
            size: [
                num("media_width", 0).clamp(0, 0xFFFF) as u16,
                num("media_height", 0).clamp(0, 0xFFFF) as u16,
            ],
            duration: long(c, "duration").max(0) as u64,
            sound: num("sound", 0) != 0,
            status: string(c, "status").unwrap_or_default(),
        };
        Display {
            kind,
            settings,
            media,
            paused: num("paused", 0) != 0,
            position: long(c, "position").max(0) as u64,
            reload: num("reload", 0).max(0) as u32,
            dimension: string(c, "dimension").unwrap_or_default(),
            reach: num("reach", 0).clamp(0, 255) as u8,
        }
    }

    /// The block entity's data. Every key, every time: a client merges
    /// what it gets into what it has.
    pub fn write(&self) -> Compound {
        let s = &self.settings;
        let m = &self.media;
        let mut c = Compound::new();
        let mut put = |key: &str, tag: Tag| {
            c.insert(key.into(), tag);
        };
        put("kind", text(self.kind.id()));
        put("url", text(&s.url));
        put("size", Tag::Int(s.size.into()));
        for (key, o) in ["ox", "oy", "oz"].into_iter().zip(s.offset) {
            put(key, Tag::Int(o.into()));
        }
        put("rotation", Tag::Int(s.rotation.into()));
        put("mirror", Tag::Int(s.mirror.into()));
        put("volume", Tag::Int(s.volume.into()));
        put("range", Tag::Int(s.range.into()));
        put("loop", Tag::Int(s.looped.into()));
        put("brightness", Tag::Int(s.brightness.into()));
        put("lit", Tag::Int(s.lit.into()));
        put("media", Tag::Long(m.id as i64));
        put("media_kind", Tag::Int(m.kind.id().into()));
        put("media_width", Tag::Int(m.size[0].into()));
        put("media_height", Tag::Int(m.size[1].into()));
        put(
            "duration",
            Tag::Long(m.duration.min(i64::MAX as u64) as i64),
        );
        put("sound", Tag::Int(m.sound.into()));
        put("status", text(&m.status));
        put("paused", Tag::Int(self.paused.into()));
        put(
            "position",
            Tag::Long(self.position.min(i64::MAX as u64) as i64),
        );
        put("reload", Tag::Int(self.reload.min(i32::MAX as u32) as i32));
        put("dimension", text(&self.dimension));
        put("reach", Tag::Int(self.reach.into()));
        Compound::from([(KEY.into(), Tag::Compound(c))])
    }
}

const KEY: &str = "display";

/// `12:05` for 725 000 ms, `1:02:05` past an hour.
pub fn clock(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// `2,25` blocks for 36 sixteenths: as the menu writes a size.
pub fn blocks(sixteenths: i32) -> String {
    let whole = sixteenths.abs() / 16;
    let part = sixteenths.abs() % 16;
    let sign = if sixteenths < 0 { "-" } else { "" };
    if part == 0 {
        return format!("{sign}{whole}");
    }
    let decimals = format!("{:.4}", f64::from(part) / 16.0);
    let decimals = decimals.trim_start_matches('0').trim_end_matches('0');
    format!("{sign}{whole}{}", decimals.replace('.', ","))
}

fn text(s: &str) -> Tag {
    Tag::String(s.into())
}

fn string(c: &Compound, key: &str) -> Option<String> {
    match c.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

fn int(c: &Compound, key: &str) -> Option<i32> {
    match c.get(&key.into()) {
        Some(Tag::Int(n)) => Some(*n),
        _ => None,
    }
}

fn long(c: &Compound, key: &str) -> i64 {
    match c.get(&key.into()) {
        Some(Tag::Long(n)) => *n,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_display_reads_back_as_written() {
        let display = Display {
            kind: Kind::Projector,
            settings: Settings {
                url: "https://example.com/film.mp4".into(),
                size: 160,
                offset: [-8, 32, 0],
                rotation: 3,
                mirror: true,
                volume: 70,
                range: 30,
                looped: true,
                brightness: 60,
                lit: false,
            },
            media: Media {
                id: u64::MAX - 7,
                kind: MediaKind::Video,
                size: [1920, 1080],
                duration: 5_400_000,
                sound: true,
                status: "Chargement…".into(),
            },
            paused: true,
            position: 61_500,
            reload: 2,
            dimension: "minecraft:the_nether".into(),
            reach: 9,
        };
        assert_eq!(Display::read(&display.write(), Kind::Frame), display);
    }

    #[test]
    fn a_new_block_has_its_kind_s_settings() {
        let empty = Compound::new();
        let tv = Display::read(&empty, Kind::Tv);
        assert_eq!(tv, Display::new(Kind::Tv));
        assert_eq!(tv.settings.size, 32);
        assert!(tv.settings.lit);
        assert!(
            !Display::new(Kind::Frame).settings.lit,
            "a frame is lit as a painting"
        );
        // A block saved without a key it has now gets the default.
        let frame = Display::new(Kind::Frame).write();
        assert_eq!(
            Display::read(&frame, Kind::Frame).settings,
            Kind::Frame.defaults()
        );
    }

    #[test]
    fn what_a_player_sends_is_cut_to_what_a_display_keeps() {
        let wild = Settings {
            url: format!("  https://example.com/{}\n", "a".repeat(2000)),
            size: 9000,
            offset: [i16::MIN, 300, -5],
            rotation: 6,
            mirror: false,
            volume: 255,
            range: 0,
            looped: false,
            brightness: 0,
            lit: true,
        };
        let s = wild.clone().tidy(Kind::Tv);
        assert!(s.url.starts_with("https://") && s.url.chars().count() == MAX_URL);
        assert_eq!(s.size, 256);
        let small = Settings {
            size: 0,
            ..wild.clone()
        }
        .tidy(Kind::Frame);
        assert_eq!(small.size, MIN_SIDE);
        assert_eq!(s.offset, [-MAX_OFFSET, MAX_OFFSET, -5]);
        assert_eq!((s.rotation, s.volume, s.range), (2, 100, 1));
        assert_eq!(s.brightness, MIN_BRIGHTNESS);
        // A projector's zoom, and its picture stays on its wall.
        let p = wild.tidy(Kind::Projector);
        assert_eq!(p.size, MAX_ZOOM);
        assert_eq!(p.offset, [-MAX_SHIFT, MAX_SHIFT, 0]);
    }

    #[test]
    fn a_picture_keeps_its_own_shape() {
        let mut projector = Display::new(Kind::Projector);
        assert_eq!(
            projector.projected(6.0),
            [4.0, 2.25],
            "16:9 until the server says"
        );
        projector.media.size = [1080, 1920];
        assert_eq!(
            projector.projected(6.0),
            [2.25, 4.0],
            "a phone's video, upright"
        );
        projector.settings.rotation = 1;
        assert_eq!(projector.projected(6.0), [4.0, 2.25], "turned a quarter");
        // A television keeps its screen.
        let mut tv = Display::new(Kind::Tv);
        tv.media.size = [1080, 1920];
        assert_eq!(tv.picture(), [2.0, 1.125]);
        let mut frame = Display::new(Kind::Frame);
        assert_eq!(frame.picture(), [1.0, 1.0]);
        frame.media.size = [400, 100];
        frame.settings.size = 64;
        assert_eq!(frame.picture(), [4.0, 1.0]);
    }

    #[test]
    fn a_block_of_0_1_0_keeps_its_longest_side() {
        let mut old = Compound::new();
        old.insert("width".into(), Tag::Int(48));
        old.insert("height".into(), Tag::Int(27));
        let nbt = Compound::from([(KEY.into(), Tag::Compound(old))]);
        assert_eq!(Display::read(&nbt, Kind::Tv).settings.size, 48);
    }

    #[test]
    fn sizes_go_by_quarters_then_by_blocks() {
        let up = |v| step_size(v, true, Kind::Tv);
        let down = |v| step_size(v, false, Kind::Tv);
        assert_eq!(up(16), 20);
        assert_eq!(up(18), 20, "off the steps: onto the next");
        assert_eq!(down(18), 16);
        assert_eq!(up(60), 64);
        assert_eq!(up(64), 80);
        assert_eq!(down(80), 64);
        assert_eq!(down(64), 60);
        assert_eq!(down(4), MIN_SIDE);
        assert_eq!(up(256), 256);
    }

    #[test]
    fn a_projector_zooms_by_quarters_and_moves_by_half_blocks() {
        let zoom = |v, up| step_size(v, up, Kind::Projector);
        assert_eq!(zoom(ZOOM_ONE, true), 80);
        assert_eq!(zoom(70, false), 64, "off the steps: onto the one below");
        assert_eq!(zoom(MIN_ZOOM, false), MIN_ZOOM);
        assert_eq!(zoom(MAX_ZOOM, true), MAX_ZOOM);
        assert_eq!(step_shift(0, true), 8);
        assert_eq!(step_shift(0, false), -8);
        assert_eq!(step_shift(8, false), 0);
        // A shift of 0.1.1, by eighths, comes onto the halves.
        assert_eq!(step_shift(3, true), 8);
        assert_eq!(step_shift(3, false), 0);
        assert_eq!(step_shift(-3, true), 0);
        assert_eq!(step_shift(-3, false), -8);
        assert_eq!(step_shift(MAX_SHIFT, true), MAX_SHIFT);
        assert_eq!(step_shift(-MAX_SHIFT, false), -MAX_SHIFT);
    }

    #[test]
    fn times_and_sizes_read_as_in_the_menu() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(725_000), "12:05");
        assert_eq!(clock(3_725_999), "1:02:05");
        assert_eq!(blocks(32), "2");
        assert_eq!(blocks(18), "1,125");
        assert_eq!(blocks(36), "2,25");
        assert_eq!(blocks(-8), "-0,5");
        assert_eq!(blocks(0), "0");
    }

    #[test]
    fn a_projector_s_picture_grows_with_its_wall_s_distance() {
        let mut p = Display::new(Kind::Projector);
        assert_eq!(p.projection(), 3.0);
        p.reach = 7;
        assert_eq!(p.projection(), 6.0, "on the near face of the 7th block");
        p.reach = 1;
        assert_eq!(p.projection(), 0.0);
        assert_eq!(p.projected(3.0), [2.0, 1.125]);
        assert_eq!(p.projected(12.0), [8.0, 4.5]);
        p.settings.size = 2 * ZOOM_ONE;
        assert_eq!(p.projected(12.0), [16.0, 9.0], "zoom 2");
        // Never smaller than a quarter of a block, nor larger than 32.
        assert_eq!(p.projected(0.0)[0], 0.25);
        p.settings.size = MAX_ZOOM;
        assert_eq!(p.projected(48.0)[0], 32.0);
    }
}
