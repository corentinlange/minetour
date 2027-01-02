//! The client's half: the screen, drawn from `ui`'s list. The screen's hooks
//! can't send anything: what they ask waits for the next tick.
use crate::proto::{self, Ask, Body, Tab, View};
use crate::ui::{self, Align, Click, Focus, Paint, Screen, Widget};
use mod_api::{
    ClientHost, DrawContext, Identifier, ItemResource, ItemStack, PayloadBytes, PayloadId,
    SoundPlay, SoundSource, Tag, Text, TooltipElement,
};
use std::time::{Duration, Instant};

/// The mod's screen, by the mod's id as the game wants it.
pub const ID: &str = "market";

const TEXT: u32 = 0xffff_ffff;
const OFF: u32 = 0xff80_7868;
const GREY: u32 = 0xffb8_b0a0;
const BUTTON: u32 = 0xc02a_2218;
const HOVER: u32 = 0xe05a_4428;
const CHOSEN: u32 = 0xff8a_6a2a;
/// How long the last click's answer stays.
const NOTE: Duration = Duration::from_secs(6);
/// How long the screen may wait for another one (the chat) to close, in ticks.
const PATIENCE: u32 = 20;

/// A stack of the page shown. None when this game doesn't have the item.
struct Shown {
    stack: Option<ItemStack>,
    name: String,
    count: u32,
    /// As it came: another stack isn't the one chosen.
    bytes: Vec<u8>,
}

#[derive(Default)]
pub struct Client {
    view: Option<View>,
    stacks: Vec<Shown>,
    asks: Vec<Ask>,
    /// The screen is to open, for this many ticks more.
    opening: u32,
    open: bool,
    closing: bool,
    noted: Option<Instant>,
    /// Rows to a page, as last asked.
    rows: u8,
    wanted: Option<u64>,
    chosen: Option<u8>,
    count: String,
    price: String,
    focus: Focus,
    /// The next digit starts the number over.
    fresh: bool,
}

fn read(host: &dyn ClientHost, bytes: &[u8]) -> Shown {
    let item = match Tag::from_network_bytes(bytes, None) {
        Ok((Tag::Compound(item), _)) => item,
        _ => Default::default(),
    };
    let stack = ItemStack::from_nbt(host, &item);
    let name = stack.as_ref().map(|s| host.hover_name(s));
    Shown {
        name: name.unwrap_or_else(|| "Objet inconnu ici (gardé)".into()),
        count: crate::market::count_of(&item),
        stack,
        bytes: bytes.to_vec(),
    }
}

/// `text` cut to `room`.
fn fit(draw: &dyn DrawContext, text: &str, room: f32) -> String {
    if draw.text_width(text) <= room {
        return text.to_owned();
    }
    let mut cut = text.to_owned();
    while cut.pop().is_some() {
        let short = format!("{}…", cut.trim_end());
        if draw.text_width(&short) <= room {
            return short;
        }
    }
    String::new()
}

/// `text` on lines no wider than `room`, `most` of them: the last is cut.
fn wrap(width: impl Fn(&str) -> f32, text: &str, room: f32, most: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let full = lines.len() == most;
        let Some(line) = lines.last_mut() else {
            break;
        };
        let longer = format!("{line} {word}");
        if line.is_empty() {
            word.clone_into(line);
        } else if full || width(&longer) <= room {
            *line = longer;
        } else {
            lines.push(word.to_owned());
        }
    }
    lines
}

fn tooltip(host: &dyn ClientHost, stack: &ItemStack) -> Vec<Text> {
    let lines = ItemResource::of(stack).tooltip(host, false, false);
    let line = |element| match element {
        TooltipElement::Text(text, u32::MAX) => Some(text),
        TooltipElement::Text(text, colour) => {
            // Packed as 0xAABBGGRR.
            let [r, g, b, _] = colour.to_le_bytes();
            let mut line = Text::literal("").append(text);
            line.style.color = Some(format!("#{r:02x}{g:02x}{b:02x}"));
            Some(line)
        }
        TooltipElement::Image(_) => None,
    };
    let lines = lines.unwrap_or_default();
    lines.into_iter().filter_map(line).collect()
}

pub fn tick_sound(host: &dyn ClientHost) {
    let mut play =
        SoundPlay::at("minecraft:ui.button.click", SoundSource::Master, [0.0; 3]).with_volume(0.25);
    play.relative = true;
    let _ = host.play_local_sound(&play, 0);
}

impl Client {
    pub fn receive(&mut self, host: &dyn ClientHost, view: View) {
        let stacks: Vec<&[u8]> = match &view.body {
            Body::Over => {
                self.closing = true;
                return;
            }
            Body::Rows { rows, .. } => rows.iter().map(|r| &*r.item).collect(),
            Body::Inventory { slots, .. } => slots.iter().map(|s| &*s.item).collect(),
        };
        let stacks = stacks.into_iter().map(|b| read(host, b)).collect();
        if view.open {
            let rows = self.rows;
            *self = Client {
                opening: PATIENCE,
                rows,
                ..Client::default()
            };
        } else if !self.open && self.opening == 0 {
            return;
        }
        let before = self.chosen_bytes().map(<[u8]>::to_vec);
        let note = view.note.is_some();
        // An answer stays a while over the pages that follow.
        let kept = self.view.take().and_then(|v| v.note);
        self.view = Some(View {
            note: view.note.clone().or(kept),
            ..view
        });
        self.stacks = stacks;
        if note {
            self.noted = Some(Instant::now());
        }
        if before.as_deref() != self.chosen_bytes() {
            self.chosen = None;
        }
    }

    fn chosen_bytes(&self) -> Option<&[u8]> {
        let n = self.chosen_stack()?;
        Some(&self.stacks[n].bytes)
    }

    fn chosen_stack(&self) -> Option<usize> {
        let Body::Inventory { slots, .. } = &self.view.as_ref()?.body else {
            return None;
        };
        slots.iter().position(|s| Some(s.slot) == self.chosen)
    }

    pub fn tick(&mut self, host: &mut dyn ClientHost) {
        if self.closing {
            host.mod_screen_close(ID);
            let rows = self.rows;
            *self = Client {
                rows,
                ..Client::default()
            };
            return;
        }
        if self.opening > 0 {
            self.opening -= 1;
            if host.mod_screen() == Some(ID) || host.mod_screen_open(ID) {
                self.opening = 0;
                self.open = true;
            } else if self.opening == 0 {
                self.asks = vec![Ask::Close];
            }
        } else if self.open && host.mod_screen() != Some(ID) {
            self.open = false;
            self.view = None;
            self.asks = vec![Ask::Close];
        }
        if self.noted.is_some_and(|at| at.elapsed() > NOTE) {
            self.noted = None;
            if let Some(view) = &mut self.view {
                view.note = None;
            }
        }
        for ask in std::mem::take(&mut self.asks) {
            let bytes = PayloadBytes(proto::write_ask(ask));
            if let Err(e) = host.send_payload_to_server(&PayloadId(proto::ASK.into()), bytes) {
                log::warn!("market: not sent: {e:?}");
            }
        }
    }

    // ---- What the player does ----

    fn widgets(&self, size: [f32; 2]) -> Vec<Widget> {
        let Some(view) = &self.view else {
            return Vec::new();
        };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let stacks = self.stacks.iter().map(|s| (&*s.name, s.count));
        let screen = Screen {
            view,
            stacks: stacks.collect(),
            wanted: self.wanted,
            chosen: self.chosen,
            count: &self.count,
            price: &self.price,
            focus: self.focus,
            blink: now.is_ok_and(|t| t.as_millis() / 500 % 2 == 0),
        };
        ui::build(&screen, size)
    }

    /// Whether it did something.
    pub fn clicked(&mut self, size: [f32; 2], mouse: [f32; 2]) -> bool {
        let Some(click) = ui::click_at(&self.widgets(size), mouse) else {
            return false;
        };
        self.does(click);
        click != Click::Nothing
    }

    fn does(&mut self, click: Click) {
        self.fresh = true;
        match click {
            Click::Nothing => {}
            Click::Show(tab, page) => {
                let rows = self.rows.max(1);
                self.asks.push(Ask::Show { tab, page, rows });
            }
            Click::Want(id) => self.wanted = Some(id),
            Click::Leave => self.wanted = None,
            Click::Buy(id) => {
                self.wanted = None;
                if let Some(Body::Rows { rows, .. }) = self.view.as_ref().map(|v| &v.body)
                    && let Some(row) = rows.iter().find(|r| r.id == id)
                {
                    let price = row.price;
                    self.asks.push(Ask::Buy { id, price });
                }
            }
            Click::Withdraw(id) => self.asks.push(Ask::Withdraw(id)),
            Click::Collect => self.asks.push(Ask::Collect),
            Click::Choose(slot) => {
                self.chosen = Some(slot);
                self.price.clear();
                self.focus = Focus::Price;
                self.does(Click::All);
            }
            Click::All => {
                let n = self.chosen_stack().map_or(0, |n| self.stacks[n].count);
                self.count = n.to_string();
            }
            Click::Focus(which) => self.focus = which,
            Click::More(which, by) => {
                self.focus = which;
                self.more(by);
            }
            Click::Put => self.put(),
        }
    }

    fn put(&mut self) {
        if let Some(Body::Inventory { view, .. }) = self.view.as_ref().map(|v| &v.body)
            && let (Some(slot), Ok(count), Ok(price)) =
                (self.chosen, self.count.parse(), self.price.parse())
        {
            let view = *view;
            self.asks.push(Ask::Put {
                view,
                slot,
                count,
                price,
            });
        }
    }

    /// The number the keys write, and the most it may be.
    fn number(&mut self) -> (&mut String, u32) {
        let most = match self.focus {
            Focus::Count => self.chosen_stack().map_or(1, |n| self.stacks[n].count),
            Focus::Price => self.view.as_ref().map_or(1, |v| v.max_price),
        };
        match self.focus {
            Focus::Count => (&mut self.count, most),
            Focus::Price => (&mut self.price, most),
        }
    }

    fn more(&mut self, by: i32) {
        let (number, most) = self.number();
        let now: u32 = number.parse().unwrap_or(0);
        *number = now.saturating_add_signed(by).clamp(1, most).to_string();
    }

    pub fn scrolled(&mut self, by: f64) -> bool {
        if self.wanted.is_some() || by == 0.0 {
            return true;
        }
        match self.view.as_ref().map(|v| &v.body) {
            Some(Body::Inventory { .. }) if self.chosen.is_some() => {
                self.more(if by > 0.0 { 1 } else { -1 });
            }
            Some(Body::Rows {
                tab, page, pages, ..
            }) => {
                let next = if by > 0.0 {
                    page.checked_sub(1)
                } else {
                    Some(page + 1).filter(|p| p < pages)
                };
                if let Some(page) = next {
                    self.does(Click::Show(*tab, page));
                }
            }
            _ => {}
        }
        true
    }

    pub fn typed(&mut self, c: char) -> bool {
        if self.chosen_stack().is_some() && c.is_ascii_digit() {
            let fresh = std::mem::take(&mut self.fresh);
            let (number, most) = self.number();
            if fresh {
                number.clear();
            }
            let next = format!("{number}{c}").trim_start_matches('0').to_owned();
            if let Ok(n) = next.parse::<u32>() {
                *number = n.min(most).to_string();
            }
        }
        true
    }

    pub fn key(&mut self, key: &str) -> bool {
        let enter = matches!(key, "key.keyboard.enter" | "key.keyboard.keypad.enter");
        if let Some(id) = self.wanted {
            // Escape answers the question rather than closing the screen.
            if key == "key.keyboard.escape" {
                self.wanted = None;
                return true;
            }
            if enter {
                self.does(Click::Buy(id));
                return true;
            }
        }
        if self.chosen_stack().is_none() {
            return false;
        }
        match key {
            "key.keyboard.backspace" => {
                self.fresh = false;
                self.number().0.pop();
            }
            "key.keyboard.tab" => {
                let other = match self.focus {
                    Focus::Count => Focus::Price,
                    Focus::Price => Focus::Count,
                };
                self.does(Click::Focus(other));
            }
            "key.keyboard.up" => self.more(1),
            "key.keyboard.down" => self.more(-1),
            _ => return false,
        }
        true
    }

    // ---- Drawing ----

    pub fn draw(&mut self, draw: &mut dyn DrawContext, host: &dyn ClientHost, mouse: [f32; 2]) {
        let size = draw.size();
        // The server cuts the pages to what this screen shows.
        let rows = ui::rows(size);
        if self.rows != rows || self.view.as_ref().is_some_and(|v| v.open) {
            self.rows = rows;
            if let Some(view) = &mut self.view {
                view.open = false;
                let tab = ui::tab_of(view);
                if tab != Tab::Sell {
                    self.does(Click::Show(tab, 0));
                }
            }
        }
        let widgets = self.widgets(size);
        let under = ui::click_at(&widgets, mouse);
        let question = widgets.iter().position(|w| w.click == Some(Click::Nothing));
        let mut hovered = None;
        for (n, widget) in widgets.iter().enumerate() {
            let over = ui::inside(widget.rect, mouse);
            let lit = over && widget.click.is_some() && widget.click == under;
            self.paint(draw, host, widget, lit);
            if let Paint::Item(item, _) | Paint::Name { n: item, .. } = widget.paint
                && over
                && question.is_none_or(|q| n > q)
            {
                hovered = Some(item);
            }
        }
        if let Some(stack) = hovered.and_then(|n| self.stacks.get(n)?.stack.as_ref()) {
            let _ = draw.gui_tooltip(&tooltip(host, stack), mouse);
        }
    }

    fn paint(&self, draw: &mut dyn DrawContext, host: &dyn ClientHost, w: &Widget, lit: bool) {
        let [x, y, width, height] = w.rect;
        match &w.paint {
            Paint::Fill(colour) => draw.fill(w.rect, *colour),
            Paint::Text(text, colour, align) => {
                let text = fit(draw, text, width);
                let spare = width - draw.text_width(&text);
                let x = match align {
                    Align::Left => x,
                    Align::Centre => x + spare / 2.0,
                    Align::Right => x + spare,
                };
                draw.text(&text, [x.round(), y.round()], *colour, false);
            }
            Paint::Name {
                name,
                colour,
                after,
                ..
            } => {
                let lines = wrap(|t| draw.text_width(t), name, width, 2);
                let mut end = 0.0;
                for (n, line) in lines.iter().enumerate() {
                    let line = fit(draw, line, width);
                    draw.text(&line, [x, y + 1.0 + 9.0 * n as f32], *colour, false);
                    end = draw.text_width(&line) + 6.0;
                }
                // Under a name on one line, else at the end of the second.
                let from = if lines.len() > 1 { end } else { 0.0 };
                let after = fit(draw, after, width - from);
                draw.text(&after, [x + from, y + 10.0], GREY, false);
            }
            Paint::Button { label, chosen } => {
                let back = match (chosen, lit) {
                    (_, true) => HOVER,
                    (true, _) => CHOSEN,
                    _ => BUTTON,
                };
                draw.fill(w.rect, back);
                let colour = if w.click.is_some() { TEXT } else { OFF };
                let label = fit(draw, label, width - 2.0);
                let x = x + (width - draw.text_width(&label)) / 2.0;
                let y = y + (height - 8.0) / 2.0;
                draw.text(&label, [x.round(), y.round()], colour, false);
            }
            Paint::Item(n, counted) => {
                let Some(shown) = self.stacks.get(*n) else {
                    return;
                };
                let drawn = shown.stack.as_ref();
                if !drawn.is_some_and(|stack| draw.item_stack(stack, [x, y], width)) {
                    draw.text("?", [x + 5.0, y + 4.0], OFF, false);
                }
                if *counted && shown.count > 1 {
                    let count = shown.count.to_string();
                    let x = x + width + 1.0 - draw.text_width(&count);
                    draw.text(&count, [x, y + height - 7.0], TEXT, true);
                }
            }
            Paint::Cap => {
                let cap = Identifier::parse(crate::market::CAP).ok();
                if let Some(cap) = cap.and_then(|id| host.item_key(&id)) {
                    draw.item(cap, [x, y], width);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Slot;

    fn selling() -> Client {
        let slot = Slot {
            slot: 3,
            sells: true,
            item: Vec::new(),
        };
        let view = View {
            open: false,
            caps: 0,
            owed: 0,
            selling: 0,
            most: 20,
            max_price: 2304,
            note: None,
            body: Body::Inventory {
                view: 7,
                slots: vec![slot],
            },
        };
        let stack = Shown {
            stack: None,
            name: "Fer".into(),
            count: 48,
            bytes: Vec::new(),
        };
        Client {
            view: Some(view),
            stacks: vec![stack],
            ..Client::default()
        }
    }

    fn type_in(c: &mut Client, digits: &str) {
        for digit in digits.chars() {
            c.typed(digit);
        }
    }

    #[test]
    fn a_long_name_goes_on_two_lines() {
        let width = |t: &str| t.chars().count() as f32;
        let lines = |text, room| wrap(width, text, room, 2);
        assert_eq!(lines("Lingot de fer", 13.0), ["Lingot de fer"]);
        assert_eq!(
            lines("Partition : You and Me (trompette)", 22.0),
            ["Partition : You and Me", "(trompette)"]
        );
        assert_eq!(lines("a bb cc dd", 4.0), ["a bb", "cc dd"]);
        assert_eq!(lines("a bb cc dd ee", 4.0), ["a bb", "cc dd ee"]);
        assert_eq!(lines("Anticonstitutionnel", 4.0).len(), 1);
    }

    #[test]
    fn a_stack_is_put_up_from_the_keyboard() {
        let mut c = selling();
        c.does(Click::Choose(3));
        assert_eq!((&*c.count, &*c.price), ("48", ""));
        type_in(&mut c, "012");
        c.key("key.keyboard.tab");
        type_in(&mut c, "16");
        c.does(Click::Put);
        let put = Ask::Put {
            view: 7,
            slot: 3,
            count: 16,
            price: 12,
        };
        assert_eq!(c.asks, [put]);
    }

    #[test]
    fn numbers_stay_in_their_bounds() {
        let mut c = selling();
        c.does(Click::Choose(3));
        type_in(&mut c, "99999");
        assert_eq!(c.price, "2304");
        c.key("key.keyboard.backspace");
        assert_eq!(c.price, "230");
        c.does(Click::More(Focus::Count, 1));
        assert_eq!(c.count, "48");
        c.scrolled(-1.0);
        assert_eq!(c.count, "47");
    }
}
