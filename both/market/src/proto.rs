//! What the screen asks the server, and what the server shows it.
use crate::market::{Kind, Sort};

pub const ASK: &str = "market:ask";
pub const VIEW: &str = "market:view";

/// The most rows of a page.
pub const MAX_ROWS: u8 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Buy(Kind, Sort),
    Sell,
    Mine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The screen closed.
    Close,
    /// Show this, `rows` to a page.
    Show {
        tab: Tab,
        page: u16,
        rows: u8,
    },
    Buy {
        id: u64,
        price: u32,
    },
    /// Put up `count` of what the inventory numbered `view` had in `slot`.
    Put {
        view: u32,
        slot: u8,
        count: u8,
        price: u32,
    },
    Withdraw(u64),
    Collect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// The first of a visit: the screen opens on it.
    pub open: bool,
    pub caps: u32,
    pub owed: u32,
    /// How many listings the player has, of how many at most.
    pub selling: u16,
    pub most: u16,
    pub max_price: u32,
    /// What the last click did, and whether it went well.
    pub note: Option<(bool, String)>,
    pub body: Body,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    Rows {
        tab: Tab,
        page: u16,
        pages: u16,
        rows: Vec<Row>,
    },
    Inventory {
        view: u32,
        slots: Vec<Slot>,
    },
    /// The visit is over: the screen closes.
    Over,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: u64,
    pub price: u32,
    pub seller: String,
    pub own: bool,
    /// The stack, NBT.
    pub item: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub slot: u8,
    /// Light enough to be sold, and not caps.
    pub sells: bool,
    pub item: Vec<u8>,
}

fn tab_code(tab: Tab) -> u8 {
    match tab {
        Tab::Sell => 0,
        Tab::Mine => 1,
        Tab::Buy(kind, sort) => 2 + kind as u8 * 3 + sort as u8,
    }
}

fn tab_of(code: u8) -> Option<Tab> {
    let Some(buy) = code.checked_sub(2) else {
        return Some(if code == 0 { Tab::Sell } else { Tab::Mine });
    };
    let kind = *Kind::ALL.get(usize::from(buy / 3))?;
    let sort = [Sort::Newest, Sort::Cheapest, Sort::Dearest][usize::from(buy % 3)];
    Some(Tab::Buy(kind, sort))
}

pub fn write_ask(ask: Ask) -> Vec<u8> {
    let mut w = Writer::default();
    match ask {
        Ask::Close => w.u8(0),
        Ask::Show { tab, page, rows } => {
            w.u8(1);
            w.u8(tab_code(tab));
            w.u16(page);
            w.u8(rows);
        }
        Ask::Buy { id, price } => {
            w.u8(2);
            w.u64(id);
            w.u32(price);
        }
        Ask::Put {
            view,
            slot,
            count,
            price,
        } => {
            w.u8(3);
            w.u32(view);
            w.u8(slot);
            w.u8(count);
            w.u32(price);
        }
        Ask::Withdraw(id) => {
            w.u8(4);
            w.u64(id);
        }
        Ask::Collect => w.u8(5),
    }
    w.0
}

pub fn read_ask(bytes: &[u8]) -> Option<Ask> {
    let mut r = Reader(bytes);
    let ask = match r.u8()? {
        0 => Ask::Close,
        1 => Ask::Show {
            tab: tab_of(r.u8()?)?,
            page: r.u16()?,
            rows: r.u8().filter(|n| (1..=MAX_ROWS).contains(n))?,
        },
        2 => Ask::Buy {
            id: r.u64()?,
            price: r.u32()?,
        },
        3 => Ask::Put {
            view: r.u32()?,
            slot: r.u8()?,
            count: r.u8()?,
            price: r.u32()?,
        },
        4 => Ask::Withdraw(r.u64()?),
        5 => Ask::Collect,
        _ => return None,
    };
    r.0.is_empty().then_some(ask)
}

pub fn write_view(view: &View) -> Vec<u8> {
    let mut w = Writer::default();
    w.u8(view.open.into());
    w.u32(view.caps);
    w.u32(view.owed);
    w.u16(view.selling);
    w.u16(view.most);
    w.u32(view.max_price);
    match &view.note {
        None => w.u8(0),
        Some((good, line)) => {
            w.u8(1 + u8::from(*good));
            w.bytes(line.as_bytes());
        }
    }
    match &view.body {
        Body::Rows {
            tab,
            page,
            pages,
            rows,
        } => {
            w.u8(0);
            w.u8(tab_code(*tab));
            w.u16(*page);
            w.u16(*pages);
            w.u8(rows.len() as u8);
            for row in rows {
                w.u64(row.id);
                w.u32(row.price);
                w.bytes(row.seller.as_bytes());
                w.u8(row.own.into());
                w.bytes(&row.item);
            }
        }
        Body::Inventory { view, slots } => {
            w.u8(1);
            w.u32(*view);
            w.u8(slots.len() as u8);
            for slot in slots {
                w.u8(slot.slot);
                w.u8(slot.sells.into());
                w.bytes(&slot.item);
            }
        }
        Body::Over => w.u8(2),
    }
    w.0
}

pub fn read_view(bytes: &[u8]) -> Option<View> {
    let mut r = Reader(bytes);
    Some(View {
        open: r.u8()? != 0,
        caps: r.u32()?,
        owed: r.u32()?,
        selling: r.u16()?,
        most: r.u16()?,
        max_price: r.u32()?,
        note: match r.u8()? {
            0 => None,
            n => Some((n == 2, r.text()?)),
        },
        body: match r.u8()? {
            0 => {
                let (tab, page, pages) = (tab_of(r.u8()?)?, r.u16()?, r.u16()?);
                let row = |r: &mut Reader| {
                    Some(Row {
                        id: r.u64()?,
                        price: r.u32()?,
                        seller: r.text()?,
                        own: r.u8()? != 0,
                        item: r.bytes()?.to_vec(),
                    })
                };
                let rows = (0..r.u8()?).map(|_| row(&mut r)).collect::<Option<_>>()?;
                Body::Rows {
                    tab,
                    page,
                    pages,
                    rows,
                }
            }
            1 => {
                let view = r.u32()?;
                let slot = |r: &mut Reader| {
                    Some(Slot {
                        slot: r.u8()?,
                        sells: r.u8()? != 0,
                        item: r.bytes()?.to_vec(),
                    })
                };
                let slots = (0..r.u8()?).map(|_| slot(&mut r)).collect::<Option<_>>()?;
                Body::Inventory { view, slots }
            }
            _ => Body::Over,
        },
    })
}

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, n: u8) {
        self.0.push(n);
    }
    fn u16(&mut self, n: u16) {
        self.0.extend(n.to_le_bytes());
    }
    fn u32(&mut self, n: u32) {
        self.0.extend(n.to_le_bytes());
    }
    fn u64(&mut self, n: u64) {
        self.0.extend(n.to_le_bytes());
    }
    fn bytes(&mut self, bytes: &[u8]) {
        self.u32(bytes.len() as u32);
        self.0.extend(bytes);
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(taken)
    }
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }
    fn u8(&mut self) -> Option<u8> {
        self.array().map(u8::from_le_bytes)
    }
    fn u16(&mut self) -> Option<u16> {
        self.array().map(u16::from_le_bytes)
    }
    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }
    fn u64(&mut self) -> Option<u64> {
        self.array().map(u64::from_le_bytes)
    }
    fn bytes(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()?;
        self.take(n as usize)
    }
    fn text(&mut self) -> Option<String> {
        String::from_utf8(self.bytes()?.to_vec()).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_go_through_and_odd_ones_are_refused() {
        let show = |tab, rows| Ask::Show { tab, page: 3, rows };
        let put = Ask::Put {
            view: 9,
            slot: 35,
            count: 64,
            price: 2304,
        };
        for ask in [
            Ask::Close,
            show(Tab::Buy(Kind::All, Sort::Newest), 8),
            show(Tab::Buy(Kind::Scores, Sort::Cheapest), 8),
            show(Tab::Buy(Kind::Others, Sort::Dearest), 8),
            show(Tab::Sell, 1),
            show(Tab::Mine, 10),
            Ask::Buy { id: 7, price: 12 },
            put,
            Ask::Withdraw(u64::MAX),
            Ask::Collect,
        ] {
            let bytes = write_ask(ask);
            assert_eq!(read_ask(&bytes), Some(ask));
            assert_eq!(read_ask(&bytes[..bytes.len() - 1]), None);
            assert_eq!(read_ask(&[bytes, vec![0]].concat()), None);
        }
        assert_eq!(read_ask(&write_ask(show(Tab::Mine, 0))), None);
        assert_eq!(read_ask(&write_ask(show(Tab::Mine, 11))), None);
        assert_eq!(read_ask(&[9]), None);
        assert_eq!(tab_of(2 + 5 * 3), None);
    }

    #[test]
    fn views_go_through() {
        let rows = Body::Rows {
            tab: Tab::Buy(Kind::Resources, Sort::Dearest),
            page: 1,
            pages: 4,
            rows: vec![Row {
                id: 5,
                price: 12,
                seller: "Zoé".into(),
                own: true,
                item: vec![1, 2, 3],
            }],
        };
        let inventory = Body::Inventory {
            view: 2,
            slots: vec![Slot {
                slot: 8,
                sells: false,
                item: vec![],
            }],
        };
        for (body, note) in [
            (rows, None),
            (inventory, Some((true, "Vendu !".to_owned()))),
            (Body::Over, Some((false, "Trop tard".to_owned()))),
        ] {
            let view = View {
                open: true,
                caps: 34,
                owed: 12,
                selling: 3,
                most: 20,
                max_price: 2304,
                note,
                body,
            };
            assert_eq!(read_view(&write_view(&view)), Some(view));
        }
        assert_eq!(read_view(&[1, 2]), None);
    }
}
