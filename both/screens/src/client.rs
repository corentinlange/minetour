//! A player's side: draws screens on their blocks' fronts, and the menu a
//! right click opens, which sends the chosen settings to the server.

use crate::layout::{self, Item};
use crate::plane::{Dir, Facing};
use crate::proto::{Open, SAVE, Save};
use crate::screen::{
    Block, MAX_LINE, MAX_LINES, MAX_TITLE, Settings, Show, colour_name, next_colour,
};
use mod_api::client::widgets::{Button, Outcome, TextField, WidgetId, Widgets};
use mod_api::{
    BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent, BlockState, ClientHost, DrawContext,
    PayloadBytes, PayloadId, Text,
};

/// The mod's own screen, the menu.
pub const ID: &str = "screens";
/// Sky and block light both at 15, as `BlockEntityDrawContext::light` packs them.
const FULL_BRIGHT: u32 = 0xF0 | 0xF0 << 8;
/// A plain white texture, tinted for each rectangle; a game one if it is missing.
const WHITE: &str = "screens:block/white";
const WHITE_FALLBACK: &str = "block/white_concrete";

/// Property `key` of a block state as the game writes it:
/// `screens:screen[facing=east,top=north]` has `east` for `facing`.
fn property<'a>(state: &'a str, key: &str) -> Option<&'a str> {
    let (_, properties) = state.split_once('[')?;
    properties
        .trim_end_matches(']')
        .split(',')
        .filter_map(|p| p.split_once('='))
        .find_map(|(k, v)| (k == key).then_some(v))
}

fn facing_of(host: &dyn ClientHost, state: BlockState) -> Option<Facing> {
    let state = host.block_state_string(state)?;
    let front = Dir::parse(property(&state, "facing")?)?;
    let top = property(&state, "top").and_then(Dir::parse);
    Some(Facing::new(front, top.unwrap_or(Dir::North)))
}

/// Draws a whole screen, from its top-left block: the others draw nothing.
pub fn submit(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let block = Block::read(&event.entity.nbt);
    if !block.is_origin() {
        return;
    }
    let Some(facing) = facing_of(host, event.state) else {
        return;
    };
    let clock = (block.settings.show == Show::Clock).then(|| {
        let time = host
            .level(host.dimension())
            .and_then(|level| level.day_time(host));
        layout::clock(time.unwrap_or(0))
    });
    let draw = &mut *event.draw;
    let items = {
        let measure = |s: &str| draw.text_width(&Text::literal(s)).unwrap_or(0.0);
        layout::layout(&block, clock.as_ref(), &measure)
    };
    draw.push();
    // Drawn as if facing south: x right, y up, the front at z = 1. The
    // screen's top-left corner is this block's, (0, 1).
    let (yaw, pitch) = facing.turns();
    if yaw != 0.0 {
        draw.rotate_about([0.0, 1.0, 0.0], yaw, [0.5; 3]);
    }
    if pitch != 0.0 {
        draw.rotate_about([1.0, 0.0, 0.0], pitch, [0.5; 3]);
    }
    // Lit from within: as bright by night as by day.
    draw.set_light(FULL_BRIGHT);
    for item in &items {
        match item {
            Item::Rect {
                x,
                y,
                w,
                h,
                rgb,
                layer,
            } => {
                // Each layer a little nearer, so none flickers through another.
                let z = 1.0 + 0.002 * (f32::from(*layer) + 1.0);
                let (left, right, top, bottom) = (*x, x + w, 1.0 - y, 1.0 - y - h);
                let corners = [
                    [left, top, z],
                    [left, bottom, z],
                    [right, bottom, z],
                    [right, top, z],
                ];
                let uv = [4.0, 4.0, 12.0, 12.0];
                if !draw.quad(WHITE, corners, uv, *rgb) {
                    draw.quad(WHITE_FALLBACK, corners, uv, *rgb);
                }
            }
            Item::Label {
                x,
                y,
                size,
                text,
                rgb,
            } => {
                draw.push();
                draw.translate([*x, 1.0 - y, 1.0 + 0.002 * 5.0]);
                draw.scale([*size, -*size, *size]);
                let _ = draw.text(&Text::literal(text.as_str()), [0.0, 0.0], *rgb, true, None);
                draw.pop();
            }
        }
    }
    draw.pop();
    // Kept until the server sends something new; a clock moves by itself.
    if block.settings.show != Show::Clock {
        draw.keep();
    }
}

/// The whole screen counts for culling, not only its top-left block.
pub fn bounds(host: &dyn ClientHost, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
    let block = Block::read(&event.entity.nbt);
    if !block.is_origin() || (block.width, block.height) == (1, 1) {
        return;
    }
    let Some(facing) = facing_of(host, event.state) else {
        return;
    };
    let ours = facing.bounds(block.width, block.height);
    for i in 0..3 {
        event.bounds[i] = event.bounds[i].min(ours[i]);
        event.bounds[i + 3] = event.bounds[i + 3].max(ours[i + 3]);
    }
}

#[derive(Default)]
pub struct Client {
    to_open: Option<Open>,
    editor: Option<Editor>,
}

impl Client {
    /// The server opens a screen's menu.
    pub fn received(&mut self, open: Open) {
        self.to_open = Some(open);
    }

    pub fn tick(&mut self, host: &mut dyn ClientHost) {
        if let Some(open) = self.to_open.take()
            && host.mod_screen_open(ID)
        {
            self.editor = Some(Editor::new(open));
        }
        let Some(editor) = &mut self.editor else {
            return;
        };
        match editor.done.take() {
            None if host.mod_screen() == Some(ID) => return,
            None => {}
            Some(save) => {
                if let Some(save) = save {
                    let id = PayloadId(SAVE.into());
                    if let Err(e) = host.send_payload_to_server(&id, PayloadBytes(save.write())) {
                        log::warn!("screens: sending the settings: {e:?}");
                    }
                }
                host.mod_screen_close(ID);
            }
        }
        self.editor = None;
    }

    pub fn disconnected(&mut self) {
        *self = Client::default();
    }

    pub fn editor(&mut self) -> Option<&mut Editor> {
        self.editor.as_mut()
    }
}

/// The menu's size, in GUI pixels.
const WIDTH: f32 = 300.0;
const HEIGHT: f32 = 226.0;
const HALF: f32 = 141.0;

/// The menu of one screen.
pub struct Editor {
    open: Open,
    settings: Settings,
    widgets: Widgets,
    ui: Option<Ui>,
    /// Closed: with the settings to send, or none.
    done: Option<Option<Save>>,
}

/// The widgets, as laid out for a GUI of `size`.
struct Ui {
    size: [f32; 2],
    corner: [f32; 2],
    shows: Vec<WidgetId>,
    board: Option<WidgetId>,
    title: WidgetId,
    lines: Vec<WidgetId>,
    background: WidgetId,
    ink: WidgetId,
    save: WidgetId,
    cancel: WidgetId,
}

impl Editor {
    fn new(open: Open) -> Editor {
        Editor {
            settings: open.settings.clone(),
            open,
            widgets: Widgets::new(),
            ui: None,
            done: None,
        }
    }

    fn board_title(&self) -> &str {
        let board = &self.settings.board;
        self.open
            .boards
            .iter()
            .find(|(id, _)| id == board)
            .map_or("à choisir", |(_, title)| title)
    }

    /// Takes what is typed in the fields into the settings.
    fn sync(&mut self) {
        let Some(ui) = &self.ui else {
            return;
        };
        let value = |id| {
            self.widgets
                .text_field(id)
                .map(|f| f.value().to_owned())
                .unwrap_or_default()
        };
        self.settings.title = value(ui.title);
        if !ui.lines.is_empty() {
            self.settings.lines = ui.lines.iter().map(|id| value(*id)).collect();
        }
    }

    fn build(&mut self, size: [f32; 2]) {
        self.sync();
        let x = ((size[0] - WIDTH) / 2.0).floor();
        let y = ((size[1] - HEIGHT) / 2.0).floor();
        let mut w = Widgets::new();
        let s = &self.settings;
        let shows = Show::ALL
            .iter()
            .enumerate()
            .map(|(i, show)| {
                let mut b = Button::new(
                    [x + 6.0 + i as f32 * 73.0, y + 22.0, 70.0, 20.0],
                    Text::literal(show.label()),
                );
                // The one shown now can't be chosen again: greyed.
                b.active = *show != s.show;
                w.add_button(b)
            })
            .collect();
        let field = |w: &mut Widgets, row: f32, max: usize, value: &str, hint: &str| {
            let mut f = TextField::new([x + 6.0, y + row, WIDTH - 12.0, 20.0], max);
            f.set_value(value);
            f.message = hint.to_owned();
            w.add_text_field(f)
        };
        let mut board = None;
        let mut lines = Vec::new();
        let title = match s.show {
            Show::Board => {
                let label = format!("Classement : {}", self.board_title());
                let rect = [x + 6.0, y + 48.0, WIDTH - 12.0, 20.0];
                board = Some(w.add_button(Button::new(rect, Text::literal(label))));
                field(
                    &mut w,
                    72.0,
                    MAX_TITLE,
                    &s.title,
                    "Titre (sinon celui du classement)",
                )
            }
            Show::Text => {
                let title = field(&mut w, 48.0, MAX_TITLE, &s.title, "Titre");
                for i in 0..MAX_LINES {
                    let line = s.lines.get(i).map_or("", String::as_str);
                    let hint = format!("Ligne {}", i + 1);
                    lines.push(field(&mut w, 74.0 + i as f32 * 24.0, MAX_LINE, line, &hint));
                }
                title
            }
            Show::Players | Show::Clock => {
                field(&mut w, 48.0, MAX_TITLE, &s.title, "Titre (facultatif)")
            }
        };
        let button = |w: &mut Widgets, col: f32, row: f32, label: String| {
            let rect = [x + 6.0 + col * (HALF + 6.0), y + row, HALF, 20.0];
            w.add_button(Button::new(rect, Text::literal(label)))
        };
        let background = button(&mut w, 0.0, 172.0, colour_label("Fond", s.background));
        let ink = button(&mut w, 1.0, 172.0, colour_label("Texte", s.ink));
        let save = button(&mut w, 0.0, 200.0, "Enregistrer".to_owned());
        let cancel = button(&mut w, 1.0, 200.0, "Annuler".to_owned());
        self.widgets = w;
        self.ui = Some(Ui {
            size,
            corner: [x, y],
            shows,
            board,
            title,
            lines,
            background,
            ink,
            save,
            cancel,
        });
    }

    pub fn draw(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        let size = draw.size();
        if self.ui.as_ref().is_none_or(|ui| ui.size != size) {
            self.build(size);
        }
        let Some(ui) = &self.ui else {
            return;
        };
        let [x, y] = ui.corner;
        draw.fill([x - 2.0, y - 2.0, WIDTH + 4.0, HEIGHT + 4.0], 0xFF0B_0D12);
        draw.fill([x, y, WIDTH, HEIGHT], 0xF020_2632);
        let heading = format!("Écran {} × {}", self.open.width, self.open.height);
        let at = [x + (WIDTH - draw.text_width(&heading)) / 2.0, y + 7.0];
        draw.text(&heading, at, 0xFFFF_FFFF, true);
        let (background, ink) = (ui.background, ui.ink);
        // What a field is for, until something is typed in it.
        for &id in ui.lines.iter().chain([&ui.title]) {
            if let Some(f) = self.widgets.text_field_mut(id) {
                f.suggestion = f.value().is_empty().then(|| f.message.clone());
            }
        }
        let _ = self.widgets.draw(draw, host, mouse);
        // A sample of each colour, at the end of its button.
        for (id, rgb) in [
            (background, self.settings.background),
            (ink, self.settings.ink),
        ] {
            if let Some(b) = self.widgets.button(id) {
                let [bx, by, bw, _] = b.rect;
                draw.fill([bx + bw - 17.0, by + 4.0, 12.0, 12.0], 0xFF00_0000);
                draw.fill([bx + bw - 16.0, by + 5.0, 10.0, 10.0], 0xFF00_0000 | rgb);
            }
        }
    }

    /// A widget's answer to a press, a key or a character.
    pub fn outcome(&mut self, outcome: Outcome) -> bool {
        match outcome {
            Outcome::Pressed(id) => self.pressed(id),
            Outcome::Submitted(_) => self.finish(true),
            _ => {}
        }
        outcome.handled()
    }

    fn pressed(&mut self, id: WidgetId) {
        let Some(ui) = &self.ui else {
            return;
        };
        if let Some(i) = ui.shows.iter().position(|s| *s == id) {
            self.sync();
            self.settings.show = Show::ALL[i];
            // A new screen's title means nothing over a leaderboard.
            if self.settings.title == Settings::default().title {
                self.settings.title.clear();
            }
            // Laid out again for it before it is drawn next.
            self.ui.as_mut().unwrap().size = [-1.0, -1.0];
        } else if Some(id) == ui.board {
            let boards = &self.open.boards;
            let now = boards.iter().position(|(b, _)| *b == self.settings.board);
            if let Some((next, _)) = boards.get(now.map_or(0, |i| (i + 1) % boards.len())) {
                self.settings.board = next.clone();
            }
            let label = format!("Classement : {}", self.board_title());
            self.relabel(id, label);
        } else if id == ui.background {
            self.settings.background = next_colour(self.settings.background);
            self.relabel(id, colour_label("Fond", self.settings.background));
        } else if id == ui.ink {
            self.settings.ink = next_colour(self.settings.ink);
            self.relabel(id, colour_label("Texte", self.settings.ink));
        } else if id == ui.save {
            self.finish(true);
        } else if id == ui.cancel {
            self.finish(false);
        }
    }

    fn relabel(&mut self, id: WidgetId, label: String) {
        if let Some(b) = self.widgets.button_mut(id) {
            b.label = Text::literal(label);
        }
    }

    fn finish(&mut self, save: bool) {
        self.sync();
        let save = save.then(|| Save {
            pos: self.open.pos,
            settings: self.settings.clone().tidy(),
        });
        self.done = Some(save);
    }

    pub fn widgets(&mut self) -> &mut Widgets {
        &mut self.widgets
    }
}

fn colour_label(what: &str, rgb: u32) -> String {
    format!("{what} : {}", colour_name(rgb))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::COLOURS;

    #[test]
    fn properties_are_read_from_the_state() {
        let state = "screens:screen[facing=east,top=south]";
        assert_eq!(property(state, "facing"), Some("east"));
        assert_eq!(property(state, "top"), Some("south"));
        assert_eq!(property(state, "lit"), None);
        assert_eq!(property("screens:screen", "facing"), None);
    }

    #[test]
    fn full_bright_is_15_and_15() {
        // 16 times sky light in bits 0..8, 16 times block light in 8..16.
        assert_eq!(FULL_BRIGHT & 0xFF, 15 * 16);
        assert_eq!(FULL_BRIGHT >> 8, 15 * 16);
    }

    fn open() -> Open {
        Open {
            pos: [1, 2, 3],
            width: 2,
            height: 1,
            settings: Settings::default(),
            boards: vec![
                ("minecraft:play_time".into(), "Temps de jeu".into()),
                ("minecraft:deaths".into(), "Morts".into()),
            ],
        }
    }

    #[test]
    fn the_menu_switches_what_it_shows_and_keeps_what_was_typed() {
        let mut e = Editor::new(open());
        e.build([480.0, 270.0]);
        let ui = e.ui.as_ref().unwrap();
        let (title, board_show) = (ui.title, ui.shows[0]);
        e.widgets
            .text_field_mut(title)
            .unwrap()
            .set_value("Records");
        e.pressed(board_show);
        assert_eq!(e.settings.show, Show::Board);
        assert_eq!(e.settings.title, "Records");
        e.build([480.0, 270.0]);
        let board = e.ui.as_ref().unwrap().board.unwrap();
        e.pressed(board);
        assert_eq!(e.settings.board, "minecraft:play_time");
        e.pressed(board);
        assert_eq!(e.settings.board, "minecraft:deaths");
        e.pressed(board);
        assert_eq!(e.settings.board, "minecraft:play_time");
        let save = e.ui.as_ref().unwrap().save;
        e.pressed(save);
        let sent = e.done.clone().unwrap().unwrap();
        assert_eq!(sent.pos, [1, 2, 3]);
        assert_eq!(sent.settings.title, "Records");
        assert_eq!(sent.settings.show, Show::Board);
    }

    #[test]
    fn colours_change_on_their_buttons() {
        let mut e = Editor::new(open());
        e.build([480.0, 270.0]);
        let background = e.ui.as_ref().unwrap().background;
        e.pressed(background);
        assert_eq!(e.settings.background, COLOURS[1].1);
        let label = &e.widgets.button(background).unwrap().label;
        assert_eq!(*label, Text::literal("Fond : Blanc"));
        let cancel = e.ui.as_ref().unwrap().cancel;
        e.pressed(cancel);
        assert_eq!(e.done, Some(None));
    }
}
