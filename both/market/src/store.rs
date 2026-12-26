//! `<world>/market.dat`: the whole market, as the game writes its own data
//! (NBT), after a line that names it and a sum that tells a damaged one.
use crate::market::{Account, Listing, Market, Op, Sale};
use mod_api::{Compound, Tag};
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::sync::Arc;

pub const FILE: &str = "market.dat";
const MAGIC: &[u8] = b"minetour market 1\n";

/// FNV-1a.
fn sum(bytes: &[u8]) -> [u8; 8] {
    let start = 0xcbf2_9ce4_8422_2325u64;
    let step = |h: u64, b: &u8| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3);
    bytes.iter().fold(start, step).to_le_bytes()
}

pub fn encode(market: &Market) -> Result<Vec<u8>, String> {
    let body = write(market)
        .to_network_bytes()
        .map_err(|e| e.to_string())?;
    Ok([MAGIC, &sum(&body), &body].concat())
}

pub fn decode(bytes: &[u8]) -> Result<Market, String> {
    let rest = bytes.strip_prefix(MAGIC).ok_or("not a market's file")?;
    let (check, body) = rest.split_at_checked(8).ok_or("cut short")?;
    if sum(body) != check {
        return Err("damaged".into());
    }
    let (tag, read) = Tag::from_network_bytes(body, Some(u64::MAX)).map_err(|e| e.to_string())?;
    if read != body.len() {
        return Err("more than a market".into());
    }
    Fields::of(&tag)
        .and_then(|f| market(&f))
        .ok_or_else(|| "not a market".into())
}

/// The market in `file`, an empty one when there is no such file.
pub fn load(file: &Path) -> Result<Market, String> {
    match std::fs::read(file) {
        Ok(bytes) => decode(&bytes),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Market::default()),
        Err(e) => Err(e.to_string()),
    }
}

/// Writes `file` whole or not at all, on the disk when this returns.
pub fn save(file: &Path, market: &Market) -> Result<(), String> {
    let bytes = encode(market)?;
    let temporary = file.with_extension("dat.tmp");
    let write = || {
        let mut f = std::fs::File::create(&temporary)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        std::fs::rename(&temporary, file)
    };
    write().map_err(|e: std::io::Error| format!("{}: {e}", file.display()))?;
    // The new name itself. Too late to refuse the trade: it is written.
    #[cfg(unix)]
    if let Some(dir) = file.parent()
        && let Err(e) = std::fs::File::open(dir).and_then(|d| d.sync_all())
    {
        log::warn!("market: {}: {e}", dir.display());
    }
    Ok(())
}

// ---- Market to NBT ----

fn text(s: &str) -> Tag {
    Tag::String(s.into())
}

fn compound<const N: usize>(fields: [(&str, Tag); N]) -> Tag {
    let fields = fields.into_iter().map(|(k, v)| (k.into(), v));
    Tag::Compound(fields.collect())
}

fn write(market: &Market) -> Tag {
    let listings = market.listings.values().map(|l| {
        compound([
            ("id", Tag::Long(l.id as i64)),
            ("seller", text(&uuid(l.seller))),
            ("name", text(&l.name)),
            ("price", Tag::Int(l.price as i32)),
            ("item", Tag::Compound(l.item.clone())),
        ])
    });
    let accounts = market.accounts.iter().map(|(who, a)| {
        compound([
            ("player", text(&uuid(*who))),
            ("owed", Tag::Long(a.owed as i64)),
            ("last", Tag::Long(a.last as i64)),
            ("saved", Tag::Long(a.saved as i64)),
            (
                "unseen",
                Tag::List(a.unseen.iter().map(write_sale).collect()),
            ),
            (
                "ops",
                Tag::List(a.ops.iter().map(|op| write_op(op)).collect()),
            ),
        ])
    });
    compound([
        ("last", Tag::Long(market.last as i64)),
        ("listings", Tag::List(listings.collect())),
        ("accounts", Tag::List(accounts.collect())),
    ])
}

fn write_sale(sale: &Sale) -> Tag {
    compound([
        ("count", Tag::Int(sale.count as i32)),
        ("item", sale.item.clone()),
        ("buyer", text(&sale.buyer)),
        ("price", Tag::Int(sale.price as i32)),
    ])
}

fn write_op(op: &Op) -> Tag {
    let mut fields = Compound::from([
        ("seq".into(), Tag::Long(op.seq as i64)),
        ("caps".into(), Tag::Int(op.caps as i32)),
    ]);
    for (key, item) in [("out", &op.out), ("into", &op.into)] {
        if let Some(item) = item {
            fields.insert(key.into(), Tag::Compound(item.clone()));
        }
    }
    Tag::Compound(fields)
}

fn uuid(who: u128) -> String {
    format!("{who:032x}")
}

// ---- NBT to market: anything odd refuses the whole file ----

struct Fields<'a>(&'a Compound);

impl<'a> Fields<'a> {
    fn of(tag: &'a Tag) -> Option<Self> {
        match tag {
            Tag::Compound(c) => Some(Self(c)),
            _ => None,
        }
    }

    fn get(&self, key: &str) -> Option<&'a Tag> {
        self.0.get(&key.into())
    }

    fn long(&self, key: &str) -> Option<u64> {
        match self.get(key)? {
            Tag::Long(n) => u64::try_from(*n).ok(),
            _ => None,
        }
    }

    fn int(&self, key: &str) -> Option<u32> {
        match self.get(key)? {
            Tag::Int(n) => u32::try_from(*n).ok(),
            _ => None,
        }
    }

    fn text(&self, key: &str) -> Option<String> {
        match self.get(key)? {
            Tag::String(s) => Some(s.to_string_lossy()),
            _ => None,
        }
    }

    fn uuid(&self, key: &str) -> Option<u128> {
        u128::from_str_radix(&self.text(key)?, 16).ok()
    }

    fn item(&self, key: &str) -> Option<Compound> {
        Some(Fields::of(self.get(key)?)?.0.clone())
    }

    fn list<T>(&self, key: &str, read: impl Fn(&Fields) -> Option<T>) -> Option<Vec<T>> {
        match self.get(key)? {
            Tag::List(list) => list.iter().map(|tag| read(&Fields::of(tag)?)).collect(),
            _ => None,
        }
    }
}

fn market(f: &Fields) -> Option<Market> {
    let listings = f.list("listings", |f| {
        let listing = Listing {
            id: f.long("id")?,
            seller: f.uuid("seller")?,
            name: f.text("name")?,
            price: f.int("price")?,
            item: f.item("item")?,
        };
        Some((listing.id, Arc::new(listing)))
    })?;
    let accounts = f.list("accounts", |f| {
        let account = Account {
            owed: f.long("owed")?,
            unseen: f.list("unseen", sale)?,
            last: f.long("last")?,
            saved: f.long("saved")?,
            ops: f.list("ops", |f| op(f).map(Arc::new))?,
        };
        Some((f.uuid("player")?, account))
    })?;
    Some(Market {
        last: f.long("last")?,
        listings: listings.into_iter().collect(),
        accounts: accounts.into_iter().collect(),
    })
}

fn sale(f: &Fields) -> Option<Sale> {
    Some(Sale {
        count: f.int("count")?,
        item: f.get("item")?.clone(),
        buyer: f.text("buyer")?,
        price: f.int("price")?,
    })
}

fn op(f: &Fields) -> Option<Op> {
    let item = |key| match f.get(key) {
        None => Some(None),
        Some(_) => f.item(key).map(Some),
    };
    Some(Op {
        seq: f.long("seq")?,
        caps: f.int("caps")?,
        out: item("out")?,
        into: item("into")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::market::tests::{ANNA, BOB, stack};
    use std::path::PathBuf;

    /// A stack with a bit of everything in it, from a mod that isn't there.
    fn odd() -> Compound {
        let mut item = stack("gone:box", 3);
        let inside = Compound::from([
            ("slot".into(), Tag::Int(4)),
            ("item".into(), Tag::Compound(stack("minecraft:stone", 64))),
        ]);
        let components = Compound::from([
            (
                "minecraft:container".into(),
                Tag::List(vec![Tag::Compound(inside)]),
            ),
            ("minecraft:custom_name".into(), text("Boîte à “trucs” 🎺")),
            ("!minecraft:lore".into(), Tag::Compound(Compound::new())),
            (
                "minecraft:custom_data".into(),
                Tag::Compound(Compound::from([
                    ("b".into(), Tag::Byte(-1)),
                    ("f".into(), Tag::Float(f32::NAN.to_bits())),
                    ("d".into(), Tag::Double(0.1f64.to_bits())),
                    ("l".into(), Tag::LongArray(vec![i64::MIN, 7])),
                    ("i".into(), Tag::IntArray(vec![])),
                    ("a".into(), Tag::ByteArray(vec![0, 255])),
                    ("e".into(), Tag::List(vec![])),
                ])),
            ),
        ]);
        item.insert("components".into(), Tag::Compound(components));
        item.insert("horizon:provenance".into(), Tag::LongArray(vec![42]));
        item
    }

    fn some_market() -> Market {
        let mut m = Market::default();
        let config = Config::default();
        for price in [7, 8] {
            m.put((ANNA, "Anna"), odd(), price, &config).unwrap();
        }
        m.buy((BOB, "Bob"), 1, 7, text("Boîte"), false).unwrap();
        m.collect(ANNA, 3).unwrap();
        m
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("market-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn everything_comes_back_exactly() {
        let file = folder("round").join(FILE);
        assert_eq!(load(&file), Ok(Market::default()));
        let m = some_market();
        save(&file, &m).unwrap();
        let back = load(&file).unwrap();
        assert_eq!(back, m);
        assert_eq!(back.listings[&2].item, odd());
        assert!(!file.with_extension("dat.tmp").exists());
    }

    #[test]
    fn a_damaged_file_is_refused() {
        let good = encode(&some_market()).unwrap();
        assert!(decode(&good[..good.len() - 1]).is_err());
        assert!(decode(&[good.clone(), vec![0]].concat()).is_err());
        assert!(decode(b"").is_err());
        assert!(decode(MAGIC).is_err());
        for at in [0, MAGIC.len(), MAGIC.len() + 20, good.len() - 2] {
            let mut bad = good.clone();
            bad[at] ^= 1;
            assert!(decode(&bad).is_err(), "{at}");
        }
        // Whole, but not a market.
        let body = compound([("last", Tag::Int(1))])
            .to_network_bytes()
            .unwrap();
        assert!(decode(&[MAGIC, &sum(&body), &body].concat()).is_err());
    }

    #[test]
    fn a_file_that_cannot_be_written_says_so() {
        let file = folder("nowhere").join("missing").join(FILE);
        assert!(save(&file, &Market::default()).is_err());
    }
}
