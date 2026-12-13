//! What a vehicle keeps: on its entity, saved and sent to the players who
//! see it (an attachment), and on its item and keys (`minecraft:custom_data`).
use crate::kind::Kind;
use crate::quality;
use mod_api::{AttachmentCodec, AttachmentError, AttachmentType, Compound, Tag};

/// A vehicle, as saved with its entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vehicle {
    pub kind: Kind,
    /// 1 to 5 stars; 0 on an item never placed yet.
    pub quality: u8,
    /// The number its keys carry.
    pub key: u64,
    pub locked: bool,
    /// A dye, 0 to 15.
    pub color: u8,
    pub engine: bool,
    /// Its open doors, a bit each, in the order of its `doors`.
    pub doors: u8,
    /// The driver brakes: the tail lights light up. Saved only because the
    /// attachment reaches the clients the way it is saved.
    pub brake: bool,
    /// It boosts: flames at the exhaust. Saved for the same reason.
    pub boost: bool,
}

/// On each vehicle entity: saved with it, and sent to the players who see it
/// so they draw its colour and lights and hear its engine.
pub static STATE: AttachmentType<Vehicle> = AttachmentType {
    namespace: "vehicles",
    name: "vehicle",
    default: || Vehicle::new(Kind::Car, 0, 0),
    codec: Some(AttachmentCodec {
        encode: |v| Ok(v.to_nbt()),
        decode: |nbt| Vehicle::from_nbt(nbt).ok_or(AttachmentError::Decode),
    }),
    copy_on_death: false,
    sync: true,
};

fn byte(data: &Compound, key: &str) -> Option<u8> {
    match data.get(&key.into()) {
        Some(Tag::Byte(n)) => u8::try_from(*n).ok(),
        _ => None,
    }
}

fn long(data: &Compound, key: &str) -> Option<u64> {
    match data.get(&key.into()) {
        Some(Tag::Long(n)) => Some(*n as u64),
        _ => None,
    }
}

fn string(data: &Compound, key: &str) -> Option<String> {
    match data.get(&key.into()) {
        Some(Tag::String(s)) => s.to_string().ok(),
        _ => None,
    }
}

impl Vehicle {
    /// A new vehicle, unlocked, engine off, in its usual colour.
    pub fn new(kind: Kind, quality: u8, key: u64) -> Vehicle {
        Vehicle {
            kind,
            quality,
            key,
            locked: false,
            color: kind.spec().color,
            engine: false,
            doors: 0,
            brake: false,
            boost: false,
        }
    }

    pub fn to_nbt(self) -> Compound {
        Compound::from([
            ("kind".into(), Tag::String(self.kind.path().into())),
            ("quality".into(), Tag::Byte(self.quality as i8)),
            ("key".into(), Tag::Long(self.key as i64)),
            ("locked".into(), Tag::Byte(i8::from(self.locked))),
            ("color".into(), Tag::Byte(self.color as i8)),
            ("engine".into(), Tag::Byte(i8::from(self.engine))),
            ("doors".into(), Tag::Byte(self.doors as i8)),
            ("brake".into(), Tag::Byte(i8::from(self.brake))),
            ("boost".into(), Tag::Byte(i8::from(self.boost))),
        ])
    }

    pub fn from_nbt(data: &Compound) -> Option<Vehicle> {
        Some(Vehicle {
            kind: Kind::from_path(&string(data, "kind")?)?,
            quality: byte(data, "quality")?.min(quality::BEST),
            key: long(data, "key")?,
            locked: byte(data, "locked")? != 0,
            color: byte(data, "color")?.min(15),
            engine: byte(data, "engine")? != 0,
            // Not there before 0.1.1.
            doors: byte(data, "doors").unwrap_or(0),
            brake: byte(data, "brake").unwrap_or(0) != 0,
            // Not there before 0.2.0.
            boost: byte(data, "boost").unwrap_or(0) != 0,
        })
    }

    /// What its item keeps once picked up: its kind is the item's.
    pub fn item_data(&self) -> Compound {
        Compound::from([
            ("quality".into(), Tag::Byte(self.quality as i8)),
            ("key".into(), Tag::Long(self.key as i64)),
            ("color".into(), Tag::Byte(self.color as i8)),
        ])
    }

    /// The vehicle a picked-up item holds; None for a new one.
    pub fn from_item(kind: Kind, data: &Compound) -> Option<Vehicle> {
        let key = long(data, "key").filter(|k| *k != 0)?;
        let mut v = Vehicle::new(kind, byte(data, "quality")?.clamp(1, quality::BEST), key);
        v.color = byte(data, "color").unwrap_or(v.color).min(15);
        Some(v)
    }

    /// "Voiture rouge".
    pub fn title(&self) -> String {
        let spec = self.kind.spec();
        format!("{} {}", spec.name, color_name(self.color, spec.feminine))
    }

    pub fn door_open(&self, door: usize) -> bool {
        self.doors & (1 << door) != 0
    }

    pub fn set_door(&mut self, door: usize, open: bool) {
        if open {
            self.doors |= 1 << door;
        } else {
            self.doors &= !(1 << door);
        }
    }

    /// What its keys say they open.
    pub fn key(&self) -> Key {
        Key {
            key: self.key,
            kind: self.kind,
            color: self.color,
        }
    }
}

/// A key: the number of the vehicle it opens, and what to call that one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub key: u64,
    pub kind: Kind,
    pub color: u8,
}

impl Key {
    pub fn to_nbt(self) -> Compound {
        Compound::from([
            ("opens".into(), Tag::Long(self.key as i64)),
            ("kind".into(), Tag::String(self.kind.path().into())),
            ("color".into(), Tag::Byte(self.color as i8)),
        ])
    }

    pub fn from_nbt(data: &Compound) -> Option<Key> {
        Some(Key {
            key: long(data, "opens").filter(|k| *k != 0)?,
            kind: Kind::from_path(&string(data, "kind")?)?,
            color: byte(data, "color").unwrap_or(0).min(15),
        })
    }

    /// "Voiture rouge · KX-482".
    pub fn describe(&self) -> String {
        let spec = self.kind.spec();
        format!(
            "{} {} · {}",
            spec.name,
            color_name(self.color, spec.feminine),
            plate(self.key)
        )
    }
}

/// The plate a key's number reads as: two letters and three digits.
pub fn plate(key: u64) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHJKLMNPRSTVWXYZ";
    let n = LETTERS.len() as u64;
    let a = LETTERS[(key % n) as usize] as char;
    let b = LETTERS[(key / n % n) as usize] as char;
    format!("{a}{b}-{:03}", key / (n * n) % 1000)
}

/// The dyes, in the game's order: their id, their French name (masculine,
/// feminine) and their colour, as `DyeColor.getTextureDiffuseColor`.
pub const DYES: [(&str, &str, &str, u32); 16] = [
    ("white", "blanc", "blanche", 0xF9FFFE),
    ("orange", "orange", "orange", 0xF9801D),
    ("magenta", "magenta", "magenta", 0xC74EBD),
    ("light_blue", "bleu clair", "bleu clair", 0x3AB3DA),
    ("yellow", "jaune", "jaune", 0xFED83D),
    ("lime", "vert clair", "vert clair", 0x80C71F),
    ("pink", "rose", "rose", 0xF38BAA),
    ("gray", "gris", "grise", 0x474F52),
    ("light_gray", "gris clair", "gris clair", 0x9D9D97),
    ("cyan", "cyan", "cyan", 0x169C9C),
    ("purple", "violet", "violette", 0x8932B8),
    ("blue", "bleu", "bleue", 0x3C44AA),
    ("brown", "marron", "marron", 0x835432),
    ("green", "vert", "verte", 0x5E7C16),
    ("red", "rouge", "rouge", 0xB02E26),
    ("black", "noir", "noire", 0x1D1D21),
];

pub fn color_name(color: u8, feminine: bool) -> &'static str {
    let (_, m, f, _) = DYES[usize::from(color.min(15))];
    if feminine { f } else { m }
}

pub fn color_rgb(color: u8) -> u32 {
    DYES[usize::from(color.min(15))].3
}

/// The dye an item id is (`minecraft:red_dye` is 14).
pub fn dye(item: &str) -> Option<u8> {
    let name = item.strip_prefix("minecraft:")?.strip_suffix("_dye")?;
    DYES.iter().position(|d| d.0 == name).map(|i| i as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vehicle_saves_and_loads() {
        let mut v = Vehicle::new(Kind::Minibus, 4, u64::MAX - 7);
        v.locked = true;
        v.engine = true;
        v.boost = true;
        v.color = 11;
        v.set_door(2, true);
        v.set_door(3, true);
        v.set_door(3, false);
        assert!(v.door_open(2) && !v.door_open(3));
        assert_eq!(Vehicle::from_nbt(&v.to_nbt()), Some(v));
        // As 0.1.0 saved it: doors shut.
        let mut old = v.to_nbt();
        old.remove(&"doors".into());
        old.remove(&"brake".into());
        old.remove(&"boost".into());
        assert_eq!(
            Vehicle::from_nbt(&old).map(|o| (o.doors, o.boost)),
            Some((0, false))
        );
        assert_eq!((STATE.codec.as_ref().unwrap().decode)(&v.to_nbt()), Ok(v));
        let mut broken = v.to_nbt();
        broken.insert("kind".into(), Tag::String("tank".into()));
        assert_eq!(Vehicle::from_nbt(&broken), None);
        assert_eq!(Vehicle::from_nbt(&Compound::new()), None);
    }

    #[test]
    fn its_item_keeps_its_quality_key_and_colour() {
        let mut v = Vehicle::new(Kind::Car, 2, 99);
        v.color = 3;
        v.locked = true;
        v.engine = true;
        let back = Vehicle::from_item(Kind::Car, &v.item_data()).unwrap();
        assert_eq!((back.quality, back.key, back.color), (2, 99, 3));
        assert!(!back.locked && !back.engine);
        // A new item holds nothing yet.
        assert_eq!(Vehicle::from_item(Kind::Car, &Compound::new()), None);
    }

    #[test]
    fn keys_name_their_vehicle() {
        let mut v = Vehicle::new(Kind::Car, 3, 123_456_789);
        v.color = 15;
        let key = v.key();
        assert_eq!(Key::from_nbt(&key.to_nbt()), Some(key));
        assert_eq!(
            key.describe(),
            format!("Voiture noire · {}", plate(123_456_789))
        );
        assert_eq!(Vehicle::new(Kind::Minibus, 1, 1).title(), "Minibus blanc");
        assert_eq!(Key::from_nbt(&Compound::new()), None);
    }

    #[test]
    fn plates_read_well() {
        let p = plate(123_456_789);
        assert_eq!(p.len(), 6);
        assert!(p.as_bytes()[..2].iter().all(u8::is_ascii_uppercase));
        assert_eq!(&p[2..3], "-");
        assert!(p[3..].bytes().all(|b| b.is_ascii_digit()));
        assert_ne!(plate(1), plate(2));
    }

    #[test]
    fn dyes_are_found_by_item() {
        assert_eq!(dye("minecraft:red_dye"), Some(14));
        assert_eq!(dye("minecraft:light_blue_dye"), Some(3));
        assert_eq!(dye("minecraft:white_wool"), None);
        assert_eq!(dye("other:red_dye"), None);
        assert_eq!(color_name(7, true), "grise");
        assert_eq!(color_rgb(15), 0x1D1D21);
    }
}
