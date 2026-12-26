//! The market's screen: what is where, and what each place does when
//! clicked. A plain list made from the screen's state, so that drawing and
//! clicking always agree.
use crate::market::Sort;
use crate::proto::{Body, MAX_ROWS, Row, Tab, View};
use crate::server::caps;

/// `[x, y, width, height]` in GUI pixels.
pub type Rect = [f32; 4];

const BACK: u32 = 0xc010_0c08;
const BOX: u32 = 0xe020_1810;
const TITLE: u32 = 0xffff_d36b;
const TEXT: u32 = 0xffff_ffff;
const GREY: u32 = 0xffb8_b0a0;
const GOOD: u32 = 0xff9a_d88a;
const BAD: u32 = 0xffff_8070;
const LINE: u32 = 0x60ff_d36b;
const SLOT: u32 = 0xc010_0c08;
const CHOSEN: u32 = 0xff8a_6a2a;

const ROW: f32 = 20.0;
/// Above the rows (title, tabs, a line of buttons), and below them.
const HEAD: f32 = 54.0;
const FOOT: f32 = 20.0;
const CELL: f32 = 18.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// Behind the question asked: nothing.
    Nothing,
    Show(Tab, u16),
    /// Ask before buying this listing, then buy it or not.
    Want(u64),
    Buy(u64),
    Leave,
    Withdraw(u64),
    Collect,
    Choose(u8),
    Focus(Focus),
    More(Focus, i32),
    All,
    Put,
}

/// The number the keys write.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    Count,
    #[default]
    Price,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Centre,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Fill(u32),
    /// Cut to its place.
    Text(String, u32, Align),
    /// Lit under the mouse when it can be clicked.
    Button {
        label: String,
        chosen: bool,
    },
    /// The view's `n`th stack; with its count, or without.
    Item(usize, bool),
    Cap,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub rect: Rect,
    pub paint: Paint,
    pub click: Option<Click>,
}

/// All the screen shows.
pub struct Screen<'a> {
    pub view: &'a View,
    /// The name and count of each of the view's stacks, in order.
    pub stacks: Vec<(&'a str, u32)>,
    pub wanted: Option<u64>,
    pub chosen: Option<u8>,
    pub count: &'a str,
    pub price: &'a str,
    pub focus: Focus,
    /// The caret shows.
    pub blink: bool,
}

pub fn inside([x, y, w, h]: Rect, [mx, my]: [f32; 2]) -> bool {
    mx >= x && mx < x + w && my >= y && my < y + h
}

pub fn click_at(widgets: &[Widget], mouse: [f32; 2]) -> Option<Click> {
    let mut under = widgets.iter().rev().filter(|w| inside(w.rect, mouse));
    under.find_map(|w| w.click)
}

fn frame([w, h]: [f32; 2]) -> Rect {
    let (width, height) = ((w - 8.0).min(400.0), (h - 8.0).min(238.0));
    let left = ((w - width) / 2.0).round();
    [left, ((h - height) / 2.0).round(), width, height]
}

/// How many rows a page has on a screen of this size.
pub fn rows(size: [f32; 2]) -> u8 {
    let room = frame(size)[3] - HEAD - FOOT;
    ((room / ROW) as u8).clamp(1, MAX_ROWS)
}

pub fn tab_of(view: &View) -> Tab {
    match view.body {
        Body::Rows { tab, .. } => tab,
        _ => Tab::Sell,
    }
}

struct Builder(Vec<Widget>);

impl Builder {
    fn push(&mut self, rect: Rect, paint: Paint, click: Option<Click>) {
        self.0.push(Widget { rect, paint, click });
    }

    fn fill(&mut self, rect: Rect, colour: u32) {
        self.push(rect, Paint::Fill(colour), None);
    }

    fn text(&mut self, rect: Rect, text: impl Into<String>, colour: u32, align: Align) {
        self.push(rect, Paint::Text(text.into(), colour, align), None);
    }

    fn button(&mut self, rect: Rect, label: &str, chosen: bool, click: Option<Click>) {
        let label = label.to_owned();
        self.push(rect, Paint::Button { label, chosen }, click);
    }

    /// `n` and a cap, ending at `right`.
    fn price(&mut self, right: f32, y: f32, n: u32, colour: u32) {
        self.push([right - 11.0, y - 2.0, 11.0, 11.0], Paint::Cap, None);
        let rect = [right - 53.0, y, 40.0, 9.0];
        self.text(rect, n.to_string(), colour, Align::Right);
    }
}

pub fn build(s: &Screen, size: [f32; 2]) -> Vec<Widget> {
    let mut b = Builder(Vec::new());
    let [x, y, w, h] = frame(size);
    b.fill([0.0, 0.0, size[0], size[1]], BACK);
    b.fill([x, y, w, h], BOX);
    b.fill([x, y + 34.0, w, 1.0], LINE);
    b.text(
        [x + 6.0, y + 5.0, w - 100.0, 9.0],
        "Hôtel de ville : le marché",
        TITLE,
        Align::Left,
    );
    b.price(x + w - 6.0, y + 5.0, s.view.caps, TEXT);
    tabs(&mut b, s, [x + 6.0, y + 19.0, w - 12.0]);
    let body = [x + 6.0, y + 38.0, w - 12.0, h - 38.0 - FOOT];
    match &s.view.body {
        Body::Rows {
            tab,
            page,
            pages,
            rows,
        } => {
            match tab {
                Tab::Buy(sort) => sorts(&mut b, body, *sort),
                _ => earnings(&mut b, body, s.view),
            }
            list(&mut b, s, [body[0], y + HEAD, body[2]], rows);
            pager(&mut b, [x + w - 6.0, y + h - 17.0], *tab, *page, *pages);
        }
        Body::Inventory { slots, .. } => {
            let held: Vec<_> = slots.iter().map(|s| (s.slot, s.sells)).collect();
            selling(&mut b, s, body, &held);
        }
        Body::Over => {}
    }
    if let Some((good, line)) = &s.view.note {
        let colour = if *good { GOOD } else { BAD };
        let rect = [x + 6.0, y + h - 14.0, w - 80.0, 9.0];
        b.text(rect, line, colour, Align::Left);
    }
    if let Body::Rows { rows, .. } = &s.view.body
        && let Some(n) = rows.iter().position(|r| Some(r.id) == s.wanted)
    {
        question(&mut b, s, size, n, &rows[n]);
    }
    b.0
}

fn tabs(b: &mut Builder, s: &Screen, [x, y, w]: [f32; 3]) {
    let now = tab_of(s.view);
    let mine = match s.view.owed {
        0 => "Mes ventes",
        _ => "Mes ventes !",
    };
    let wide = (w / 3.0).min(100.0);
    let all = [
        (Tab::Buy(Sort::Newest), "Acheter"),
        (Tab::Sell, "Vendre"),
        (Tab::Mine, mine),
    ];
    for (n, (tab, label)) in all.into_iter().enumerate() {
        let same = std::mem::discriminant(&tab) == std::mem::discriminant(&now);
        let rect = [x + n as f32 * wide, y, wide - 3.0, 13.0];
        b.button(rect, label, same, Some(Click::Show(tab, 0)));
    }
}

fn sorts(b: &mut Builder, [x, y, w, _]: Rect, now: Sort) {
    let wide = (w / 3.0).min(84.0);
    let all = [
        (Sort::Newest, "Récentes"),
        (Sort::Cheapest, "Moins chères"),
        (Sort::Dearest, "Plus chères"),
    ];
    for (n, (sort, label)) in all.into_iter().enumerate() {
        let rect = [x + n as f32 * wide, y, wide - 3.0, 12.0];
        b.button(
            rect,
            label,
            sort == now,
            Some(Click::Show(Tab::Buy(sort), 0)),
        );
    }
}

fn earnings(b: &mut Builder, [x, y, w, _]: Rect, view: &View) {
    let (line, colour) = match view.owed {
        0 => ("Rien à retirer pour l'instant.".to_owned(), GREY),
        n => (format!("À retirer : {}", caps(n)), TITLE),
    };
    b.text([x, y + 2.0, w - 150.0, 9.0], line, colour, Align::Left);
    let said = format!("Ventes : {}/{}", view.selling, view.most);
    b.text(
        [x + w - 148.0, y + 2.0, 88.0, 9.0],
        said,
        GREY,
        Align::Right,
    );
    let click = (view.owed > 0).then_some(Click::Collect);
    b.button([x + w - 54.0, y, 54.0, 12.0], "Retirer", false, click);
}

fn list(b: &mut Builder, s: &Screen, [x, y, w]: [f32; 3], rows: &[Row]) {
    let mine = tab_of(s.view) == Tab::Mine;
    if rows.is_empty() {
        let said = if mine {
            "Tu ne vends rien : l'onglet « Vendre » est là pour ça."
        } else {
            "Rien en vente pour le moment."
        };
        b.text([x, y + 20.0, w, 9.0], said, GREY, Align::Centre);
    }
    for (n, (row, (name, count))) in rows.iter().zip(&s.stacks).enumerate() {
        let y = y + n as f32 * ROW;
        let line = y + 5.0;
        b.fill([x, y, w, ROW - 2.0], SLOT);
        b.push([x + 1.0, y + 1.0, 16.0, 16.0], Paint::Item(n, true), None);
        let seller = if mine {
            0.0
        } else {
            ((w - 142.0) * 0.36).round()
        };
        let room = w - 142.0 - seller;
        let said = match count {
            1 => (*name).to_owned(),
            n => format!("{n} × {name}"),
        };
        b.text([x + 22.0, line, room - 4.0, 9.0], said, TEXT, Align::Left);
        if !mine {
            let rect = [x + 22.0 + room, line, seller, 9.0];
            b.text(rect, &row.seller, GREY, Align::Left);
        }
        let short = !row.own && row.price > s.view.caps;
        let colour = if short { BAD } else { TITLE };
        b.price(x + w - 66.0, line, row.price, colour);
        let (label, click) = if mine {
            ("Reprendre", Some(Click::Withdraw(row.id)))
        } else if row.own {
            ("À toi", None)
        } else if short {
            ("Trop cher", None)
        } else {
            ("Acheter", Some(Click::Want(row.id)))
        };
        b.button([x + w - 62.0, y + 2.0, 60.0, 14.0], label, false, click);
    }
}

fn pager(b: &mut Builder, [right, y]: [f32; 2], tab: Tab, page: u16, pages: u16) {
    if pages < 2 {
        return;
    }
    let back = page.checked_sub(1).map(|p| Click::Show(tab, p));
    let on = (page + 1 < pages).then_some(Click::Show(tab, page + 1));
    b.button([right - 66.0, y, 14.0, 14.0], "<", false, back);
    let said = format!("{}/{pages}", page + 1);
    b.text(
        [right - 51.0, y + 3.0, 36.0, 9.0],
        said,
        TEXT,
        Align::Centre,
    );
    b.button([right - 14.0, y, 14.0, 14.0], ">", false, on);
}

/// The inventory as the game lays it out: the hotbar last.
fn cell([x, y]: [f32; 2], slot: u8) -> Rect {
    let (column, row) = (f32::from(slot % 9), slot / 9);
    let down = match row {
        0 => 3.0 * CELL + 4.0,
        n => f32::from(n - 1) * CELL,
    };
    [x + column * CELL, y + down, CELL - 1.0, CELL - 1.0]
}

fn selling(b: &mut Builder, s: &Screen, [x, y, w, _]: Rect, held: &[(u8, bool)]) {
    for slot in 0..36 {
        let rect = cell([x, y], slot);
        let chosen = s.chosen == Some(slot);
        b.fill(rect, if chosen { CHOSEN } else { SLOT });
        if let Some(n) = held.iter().position(|(at, _)| *at == slot) {
            let click = held[n].1.then_some(Click::Choose(slot));
            let item = [rect[0] + 0.5, rect[1] + 0.5, 16.0, 16.0];
            b.push(item, Paint::Item(n, true), click);
            if click.is_none() {
                b.fill(rect, 0xa010_0c08);
            }
        }
    }
    let grid = 9.0 * CELL;
    let said = format!("Ventes : {}/{}", s.view.selling, s.view.most);
    b.text([x, y + 82.0, grid, 9.0], said, GREY, Align::Left);
    let (x, w) = (x + grid + 10.0, w - grid - 10.0);
    let n = held.iter().position(|(at, _)| Some(*at) == s.chosen);
    let Some((n, (name, most))) = n.and_then(|n| Some((n, *s.stacks.get(n)?))) else {
        b.text([x, y + 4.0, w, 9.0], "Choisis une pile", TEXT, Align::Left);
        b.text(
            [x, y + 16.0, w, 9.0],
            "de ton inventaire.",
            TEXT,
            Align::Left,
        );
        return;
    };
    b.push([x, y, 16.0, 16.0], Paint::Item(n, false), None);
    b.text([x + 20.0, y + 4.0, w - 20.0, 9.0], name, TITLE, Align::Left);
    b.text([x, y + 20.0, w, 9.0], "Quantité", GREY, Align::Left);
    number(b, s, [x, y + 30.0], Focus::Count);
    if most > 1 {
        b.button(
            [x + 74.0, y + 30.0, 30.0, 13.0],
            "Tout",
            false,
            Some(Click::All),
        );
    }
    b.text([x, y + 48.0, w, 9.0], "Prix du lot", GREY, Align::Left);
    number(b, s, [x, y + 58.0], Focus::Price);
    b.push([x + 75.0, y + 59.0, 11.0, 11.0], Paint::Cap, None);
    let price = s.price.parse().unwrap_or(0);
    let count = s.count.parse().unwrap_or(0);
    let (label, ready) = if s.view.selling >= s.view.most {
        ("Trop de ventes", false)
    } else if price > s.view.max_price {
        ("Trop cher", false)
    } else {
        ("Mettre en vente", price > 0 && (1..=most).contains(&count))
    };
    let rect = [x, y + 78.0, w.min(104.0), 16.0];
    b.button(rect, label, false, ready.then_some(Click::Put));
}

fn number(b: &mut Builder, s: &Screen, [x, y]: [f32; 2], which: Focus) {
    let value = match which {
        Focus::Count => s.count,
        Focus::Price => s.price,
    };
    let active = s.focus == which;
    b.button([x, y, 13.0, 13.0], "-", false, Some(Click::More(which, -1)));
    b.button(
        [x + 57.0, y, 13.0, 13.0],
        "+",
        false,
        Some(Click::More(which, 1)),
    );
    let field = [x + 15.0, y, 40.0, 13.0];
    b.push(field, Paint::Fill(SLOT), Some(Click::Focus(which)));
    if active {
        b.fill([field[0], y + 12.0, field[2], 1.0], TITLE);
    }
    let caret = if active && s.blink { "_" } else { "" };
    b.text(
        [field[0] + 4.0, y + 2.5, 34.0, 9.0],
        format!("{value}{caret}"),
        TEXT,
        Align::Left,
    );
}

/// "Buy this?", over everything else.
fn question(b: &mut Builder, s: &Screen, [w, h]: [f32; 2], n: usize, row: &Row) {
    let Some((name, count)) = s.stacks.get(n) else {
        return;
    };
    b.push(
        [0.0, 0.0, w, h],
        Paint::Fill(0x9000_0000),
        Some(Click::Nothing),
    );
    let wide = 220f32.min(w - 16.0);
    let [x, y] = [((w - wide) / 2.0).round(), ((h - 70.0) / 2.0).round()];
    b.fill([x - 1.0, y - 1.0, wide + 2.0, 72.0], TITLE);
    b.fill([x, y, wide, 70.0], 0xff20_1810);
    b.push([x + 8.0, y + 10.0, 16.0, 16.0], Paint::Item(n, false), None);
    let line = [x + 30.0, y + 9.0, wide - 36.0, 9.0];
    b.text(line, format!("{count} × {name}"), TEXT, Align::Left);
    let said = format!("à {}, pour {}", row.seller, caps(row.price));
    b.text([line[0], y + 21.0, line[2], 9.0], said, TITLE, Align::Left);
    let half = (wide - 24.0) / 2.0;
    let buy = Some(Click::Buy(row.id));
    b.button([x + 8.0, y + 44.0, half, 16.0], "Acheter", true, buy);
    let no = [x + 16.0 + half, y + 44.0, half, 16.0];
    b.button(no, "Annuler", false, Some(Click::Leave));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Slot;

    const SIZES: [[f32; 2]; 4] = [
        [457.0, 257.0],
        [320.0, 180.0],
        [427.0, 240.0],
        [960.0, 540.0],
    ];

    fn row(id: u64, price: u32, own: bool) -> Row {
        Row {
            id,
            price,
            seller: "Zoé".into(),
            own,
            item: Vec::new(),
        }
    }

    fn view(body: Body) -> View {
        View {
            open: false,
            caps: 10,
            owed: 12,
            selling: 1,
            most: 20,
            max_price: 2304,
            note: Some((true, "Acheté.".into())),
            body,
        }
    }

    fn listed(tab: Tab, rows: Vec<Row>) -> View {
        let (page, pages) = (1, 3);
        view(Body::Rows {
            tab,
            page,
            pages,
            rows,
        })
    }

    fn screen(view: &View, stacks: usize) -> Screen<'_> {
        Screen {
            view,
            stacks: vec![("Fer", 16); stacks],
            wanted: None,
            chosen: None,
            count: "16",
            price: "12",
            focus: Focus::Price,
            blink: true,
        }
    }

    fn clicks(widgets: &[Widget]) -> Vec<Click> {
        widgets.iter().filter_map(|w| w.click).collect()
    }

    #[test]
    fn everything_stays_in_the_box_at_every_size() {
        for size in SIZES {
            let n = rows(size);
            let list = listed(
                Tab::Buy(Sort::Newest),
                (0..n.into()).map(|i| row(i, 5, false)).collect(),
            );
            let slots = (0..36).map(|slot| Slot {
                slot,
                sells: true,
                item: Vec::new(),
            });
            let inventory = view(Body::Inventory {
                view: 1,
                slots: slots.collect(),
            });
            let mut selling = screen(&inventory, 36);
            selling.chosen = Some(4);
            let [x, y, w, h] = frame(size);
            for widgets in [build(&screen(&list, n.into()), size), build(&selling, size)] {
                for widget in &widgets[1..] {
                    let r = widget.rect;
                    assert!(
                        r[0] >= x && r[1] >= y && r[0] + r[2] <= x + w && r[1] + r[3] <= y + h,
                        "{size:?} {widget:?}"
                    );
                }
            }
        }
        assert_eq!((rows(SIZES[0]), rows(SIZES[1])), (8, 4));
    }

    #[test]
    fn one_buys_what_one_can_pay_and_after_a_question() {
        let rows = vec![row(1, 10, false), row(2, 11, false), row(3, 1, true)];
        let list = listed(Tab::Buy(Sort::Newest), rows);
        let mut s = screen(&list, 3);
        let widgets = build(&s, SIZES[0]);
        let wants = |c: &Click| matches!(c, Click::Want(_));
        let wanted: Vec<_> = clicks(&widgets).into_iter().filter(wants).collect();
        assert_eq!(wanted, [Click::Want(1)]);
        assert!(!clicks(&widgets).contains(&Click::Buy(1)));

        s.wanted = Some(1);
        let widgets = build(&s, SIZES[0]);
        let at = |click| {
            let found = widgets.iter().find(|w| w.click == Some(click)).unwrap();
            [found.rect[0] + 1.0, found.rect[1] + 1.0]
        };
        assert_eq!(click_at(&widgets, at(Click::Buy(1))), Some(Click::Buy(1)));
        // The page behind doesn't answer.
        let behind = at(Click::Show(Tab::Sell, 0));
        assert_eq!(click_at(&widgets, behind), Some(Click::Nothing));
        // Sold meanwhile: no question.
        s.wanted = Some(9);
        assert!(!clicks(&build(&s, SIZES[0])).contains(&Click::Buy(9)));
    }

    #[test]
    fn ones_own_sales_are_taken_back_and_paid() {
        let list = listed(Tab::Mine, vec![row(3, 1, true)]);
        let all = clicks(&build(&screen(&list, 1), SIZES[1]));
        assert!(all.contains(&Click::Withdraw(3)) && all.contains(&Click::Collect));
        assert!(
            all.contains(&Click::Show(Tab::Mine, 0)) && all.contains(&Click::Show(Tab::Mine, 2))
        );
    }

    #[test]
    fn only_a_whole_offer_is_put_up() {
        let slots = vec![
            Slot {
                slot: 0,
                sells: true,
                item: Vec::new(),
            },
            Slot {
                slot: 9,
                sells: false,
                item: Vec::new(),
            },
        ];
        let inventory = view(Body::Inventory { view: 1, slots });
        let mut s = screen(&inventory, 2);
        let all = clicks(&build(&s, SIZES[1]));
        assert!(all.contains(&Click::Choose(0)) && !all.contains(&Click::Choose(9)));
        assert!(!all.contains(&Click::Put));
        s.chosen = Some(0);
        let ready = |s: &Screen| clicks(&build(s, SIZES[1])).contains(&Click::Put);
        assert!(ready(&s));
        for (count, price) in [("0", "1"), ("17", "1"), ("", "1"), ("1", ""), ("1", "2305")] {
            (s.count, s.price) = (count, price);
            assert!(!ready(&s), "{count} {price}");
        }
    }
}
