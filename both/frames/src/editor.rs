//! The menu a right click on a display opens, and the smaller panel of a
//! remote. The menu changes the settings, sent when saved; their video
//! buttons act at once.

use crate::display::{
    Kind, MAX_DISTANCE, MAX_OFFSET, MAX_RANGE, MAX_URL, MIN_BRIGHTNESS, Settings, blocks, step_size,
};
use crate::proto::{self, Action, Control, Open, Save, State};
use crate::server::progress;
use mod_api::client::widgets::{Button, Outcome, TextField, WidgetId, Widgets};
use mod_api::{ClientHost, DrawContext, Text};

/// The mod's own screen.
pub const ID: &str = "frames";

/// What a pair of - and + buttons changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Width,
    Height,
    Offset(usize),
    Brightness,
    Volume,
    Range,
    Distance,
}

impl Field {
    /// `s` with this field one step up or down.
    fn step(self, s: &mut Settings, kind: Kind, up: bool) {
        let sign = if up { 1 } else { -1 };
        match self {
            Field::Width => s.width = step_size(s.width, up, kind),
            Field::Height => s.height = step_size(s.height, up, kind),
            Field::Offset(i) => {
                s.offset[i] = (s.offset[i] + 2 * sign).clamp(-MAX_OFFSET, MAX_OFFSET);
            }
            Field::Brightness => {
                s.brightness =
                    (i16::from(s.brightness) + 10 * sign).clamp(MIN_BRIGHTNESS.into(), 100) as u8;
            }
            Field::Volume => s.volume = (i16::from(s.volume) + 10 * sign).clamp(0, 100) as u8,
            Field::Range => {
                s.range = (i16::from(s.range) + 2 * sign).clamp(1, MAX_RANGE.into()) as u8
            }
            Field::Distance => {
                s.distance = (i16::from(s.distance) + sign).clamp(0, MAX_DISTANCE.into()) as u8;
            }
        }
    }

    fn value(self, s: &Settings) -> String {
        match self {
            Field::Width => blocks(s.width.into()),
            Field::Height => blocks(s.height.into()),
            Field::Offset(i) => blocks(s.offset[i].into()),
            Field::Brightness => format!("{} %", s.brightness),
            Field::Volume => format!("{} %", s.volume),
            Field::Range => s.range.to_string(),
            Field::Distance if s.distance == 0 => "auto".into(),
            Field::Distance => s.distance.to_string(),
        }
    }
}

/// A switch: its button shows its state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Switch {
    Rotation,
    Mirror,
    Loop,
    Lit,
}

impl Switch {
    fn flip(self, s: &mut Settings) {
        match self {
            Switch::Rotation => s.rotation = (s.rotation + 1) % 4,
            Switch::Mirror => s.mirror = !s.mirror,
            Switch::Loop => s.looped = !s.looped,
            Switch::Lit => s.lit = !s.lit,
        }
    }

    fn label(self, s: &Settings) -> String {
        let yes = |b: bool| if b { "oui" } else { "non" };
        match self {
            Switch::Rotation => format!("Rotation : {}°", u16::from(s.rotation) * 90),
            Switch::Mirror => format!("Miroir : {}", yes(s.mirror)),
            Switch::Loop => format!("Boucle : {}", yes(s.looped)),
            Switch::Lit => format!("Éclairé : {}", yes(s.lit)),
        }
    }
}

/// The widgets, as laid out for a GUI of `size`.
struct Ui {
    size: [f32; 2],
    corner: [f32; 2],
    url: Option<WidgetId>,
    /// Each value's label, where it is drawn, and its buttons.
    steps: Vec<(Field, &'static str, [f32; 2], WidgetId, WidgetId)>,
    switches: Vec<(Switch, WidgetId)>,
    controls: Vec<(Action, WidgetId)>,
    save: Option<WidgetId>,
    close: WidgetId,
}

/// A display's menu, or its remote's panel.
pub struct Editor {
    open: Open,
    settings: Settings,
    state: State,
    widgets: Widgets,
    ui: Option<Ui>,
    /// Messages for the server, sent on the next tick.
    pub outbox: Vec<(&'static str, Vec<u8>)>,
    pub done: bool,
}

const MENU: [f32; 2] = [340.0, 222.0];
const REMOTE: [f32; 2] = [220.0, 84.0];

impl Editor {
    pub fn new(open: Open) -> Editor {
        Editor {
            settings: open.settings.clone(),
            state: open.state.clone(),
            open,
            widgets: Widgets::new(),
            ui: None,
            outbox: Vec::new(),
            done: false,
        }
    }

    fn pos(&self) -> [i32; 3] {
        self.open.state.pos
    }

    pub fn state(&mut self, state: State) {
        if state.pos == self.pos() {
            self.state = state;
            self.relabel_controls();
        }
    }

    fn size(&self) -> [f32; 2] {
        if self.open.remote { REMOTE } else { MENU }
    }

    /// Takes the link typed into the settings.
    fn sync(&mut self) {
        let Some(url) = self.ui.as_ref().and_then(|ui| ui.url) else {
            return;
        };
        if let Some(field) = self.widgets.text_field(url) {
            self.settings.url = field.value().to_owned();
        }
    }

    fn build(&mut self, screen: [f32; 2]) {
        self.sync();
        let [width, height] = self.size();
        let x = ((screen[0] - width) / 2.0).floor();
        let y = ((screen[1] - height) / 2.0).floor();
        let mut w = Widgets::new();
        let mut button = |rect: [f32; 4], label: String| {
            w.add_button(Button::new(
                [x + rect[0], y + rect[1], rect[2], rect[3]],
                Text::literal(label),
            ))
        };
        let mut controls = Vec::new();
        let mut steps = Vec::new();
        let mut switches = Vec::new();
        let mut url = None;
        let mut save = None;
        let close;
        if self.open.remote {
            let row = [
                (Action::Toggle, 64.0),
                (Action::Restart, 44.0),
                (Action::Seek(-10), 44.0),
                (Action::Seek(10), 44.0),
            ];
            let mut left = 8.0;
            for (action, wide) in row {
                controls.push((action, button([left, 30.0, wide, 20.0], String::new())));
                left += wide + 4.0;
            }
            controls.push((
                Action::Volume(-10),
                button([8.0, 56.0, 64.0, 20.0], "Volume -".into()),
            ));
            controls.push((
                Action::Volume(10),
                button([76.0, 56.0, 64.0, 20.0], "Volume +".into()),
            ));
            close = button([144.0, 56.0, 68.0, 20.0], "Fermer".into());
        } else {
            let row = [
                (Action::Toggle, 62.0),
                (Action::Restart, 44.0),
                (Action::Seek(-10), 44.0),
                (Action::Seek(10), 44.0),
                (Action::Reload, 70.0),
            ];
            let mut left = 8.0;
            for (action, wide) in row {
                controls.push((action, button([left, 46.0, wide, 20.0], String::new())));
                left += wide + 4.0;
            }
            // The values, two to a row (three for the offset).
            let mut at = |col: f32, row: f32, field: Field, label: &'static str, wide: f32| {
                let (left, top) = (8.0 + col, 74.0 + row * 24.0);
                let minus = button([left + wide, top, 16.0, 20.0], "-".into());
                let plus = button([left + wide + 52.0, top, 16.0, 20.0], "+".into());
                steps.push((field, label, [x + left, y + top + 6.0], minus, plus));
            };
            at(0.0, 0.0, Field::Width, "Largeur", 70.0);
            at(166.0, 0.0, Field::Height, "Hauteur", 70.0);
            at(0.0, 1.0, Field::Offset(0), "Décalage x", 12.0 + 58.0);
            at(150.0, 1.0, Field::Offset(1), "y", 12.0);
            at(234.0, 1.0, Field::Offset(2), "z", 12.0);
            at(0.0, 2.0, Field::Brightness, "Luminosité", 70.0);
            at(166.0, 2.0, Field::Volume, "Volume", 70.0);
            at(0.0, 3.0, Field::Range, "Portée son", 70.0);
            if self.open.kind == Kind::Projector {
                at(166.0, 3.0, Field::Distance, "Distance", 70.0);
            }
            let row = [Switch::Rotation, Switch::Mirror, Switch::Loop, Switch::Lit];
            for (i, switch) in row.into_iter().enumerate() {
                let rect = [8.0 + i as f32 * 82.0, 170.0, 78.0, 20.0];
                switches.push((switch, button(rect, switch.label(&self.settings))));
            }
            save = Some(button([8.0, 196.0, 160.0, 20.0], "Enregistrer".into()));
            close = button([172.0, 196.0, 160.0, 20.0], "Annuler".into());
            let mut field = TextField::new([x + 8.0, y + 20.0, width - 16.0, 20.0], MAX_URL);
            field.set_value(&self.settings.url);
            let hint = "Lien d'une image ou d'une vidéo (YouTube, .mp4, .gif…)";
            field.suggestion = Some(hint.into());
            field.message = hint.into();
            url = Some(w.add_text_field(field));
        }
        self.widgets = w;
        self.ui = Some(Ui {
            size: screen,
            corner: [x, y],
            url,
            steps,
            switches,
            controls,
            save,
            close,
        });
        self.relabel_controls();
    }

    /// The video buttons say what they do now.
    fn relabel_controls(&mut self) {
        let Some(ui) = &self.ui else {
            return;
        };
        // A link not saved yet has no video to control.
        let saved = self.settings.url == self.open.settings.url && !self.settings.url.is_empty();
        let paused = self.state.paused;
        for (action, id) in ui.controls.clone() {
            let label = match action {
                Action::Toggle if paused => "Lecture",
                Action::Toggle => "Pause",
                Action::Restart => "Début",
                Action::Seek(s) if s < 0 => "-10 s",
                Action::Seek(_) => "+10 s",
                Action::Reload => "Recharger",
                Action::Volume(_) => continue,
            };
            if let Some(b) = self.widgets.button_mut(id) {
                b.label = Text::literal(label);
                b.active = saved || self.open.remote;
            }
        }
    }

    pub fn draw(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        let screen = draw.size();
        if self.ui.as_ref().is_none_or(|ui| ui.size != screen) {
            self.build(screen);
        }
        let Some(ui) = &self.ui else {
            return;
        };
        let [x, y] = ui.corner;
        let [width, height] = self.size();
        draw.fill([x - 2.0, y - 2.0, width + 4.0, height + 4.0], 0xFF0B_0D12);
        draw.fill([x, y, width, height], 0xF020_2632);
        let heading = if self.open.remote {
            format!("Télécommande · {}", self.open.kind.label())
        } else {
            self.open.kind.label().to_owned()
        };
        draw.text(&heading, [x + 8.0, y + 7.0], 0xFFFF_FFFF, true);
        let line = progress(&self.state);
        let line = if self.open.remote {
            format!("{line} · volume {} %", self.settings.volume)
        } else {
            line
        };
        let at = [x + width - 8.0 - draw.text_width(&line), y + 7.0];
        let at = if self.open.remote {
            [x + 8.0, y + 18.0]
        } else {
            at
        };
        draw.text(&line, at, 0xFFB8_C0CC, false);
        for (field, label, [lx, ly], minus, _) in &ui.steps {
            draw.text(label, [*lx, *ly], 0xFFE0_E4EA, false);
            if let Some(b) = self.widgets.button(*minus) {
                let value = field.value(&self.settings);
                let centre = b.rect[0] + b.rect[2] + 18.0;
                let at = [centre - draw.text_width(&value) / 2.0, *ly];
                draw.text(&value, at, 0xFFFF_FFFF, false);
            }
        }
        let _ = self.widgets.draw(draw, host, mouse);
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
        self.sync();
        let Some(ui) = &self.ui else {
            return;
        };
        let kind = self.open.kind;
        if let Some((field, ..)) = ui.steps.iter().find(|s| s.3 == id || s.4 == id) {
            let up = ui.steps.iter().any(|s| s.4 == id);
            field.step(&mut self.settings, kind, up);
        } else if let Some(&(switch, _)) = ui.switches.iter().find(|s| s.1 == id) {
            switch.flip(&mut self.settings);
            let label = switch.label(&self.settings);
            if let Some(b) = self.widgets.button_mut(id) {
                b.label = Text::literal(label);
            }
        } else if let Some(&(action, _)) = ui.controls.iter().find(|c| c.1 == id) {
            self.control(action);
        } else if Some(id) == ui.save {
            self.finish(true);
        } else if id == ui.close {
            self.finish(false);
        }
    }

    fn control(&mut self, action: Action) {
        let control = Control {
            pos: self.pos(),
            action,
        };
        self.outbox.push((proto::CONTROL, control.write()));
        // Shown at once; the server says the rest.
        match action {
            Action::Toggle => self.state.paused = !self.state.paused,
            Action::Volume(step) => {
                let volume = i16::from(self.settings.volume) + i16::from(step);
                self.settings.volume = volume.clamp(0, 100) as u8;
            }
            _ => {}
        }
        self.relabel_controls();
    }

    fn finish(&mut self, save: bool) {
        self.sync();
        if save && !self.open.remote {
            let save = Save {
                pos: self.pos(),
                settings: self.settings.clone().tidy(self.open.kind),
            };
            self.outbox.push((proto::SAVE, save.write()));
        }
        self.done = true;
    }

    pub fn widgets(&mut self) -> &mut Widgets {
        &mut self.widgets
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(kind: Kind, remote: bool) -> Open {
        Open {
            kind,
            remote,
            settings: kind.defaults(),
            state: State {
                pos: [4, 5, 6],
                ..State::default()
            },
        }
    }

    fn press(e: &mut Editor, find: impl Fn(&Ui) -> WidgetId) {
        let id = find(e.ui.as_ref().unwrap());
        e.pressed(id);
    }

    #[test]
    fn the_menu_changes_the_settings_and_saves_them() {
        let mut e = Editor::new(open(Kind::Tv, false));
        e.build([480.0, 270.0]);
        let url = e.ui.as_ref().unwrap().url.unwrap();
        e.widgets
            .text_field_mut(url)
            .unwrap()
            .set_value(" https://example.com/film.mp4 ");
        let step = |field: Field, up: bool| {
            move |ui: &Ui| {
                let s = ui.steps.iter().find(|s| s.0 == field).unwrap();
                if up { s.4 } else { s.3 }
            }
        };
        press(&mut e, step(Field::Width, true));
        press(&mut e, step(Field::Offset(1), false));
        press(&mut e, step(Field::Volume, true));
        press(&mut e, |ui| ui.switches[0].1);
        press(&mut e, |ui| ui.switches[2].1);
        assert_eq!(
            e.widgets
                .button(e.ui.as_ref().unwrap().switches[0].1)
                .unwrap()
                .label,
            Text::literal("Rotation : 90°")
        );
        press(&mut e, |ui| ui.save.unwrap());
        assert!(e.done);
        let (id, bytes) = e.outbox.pop().unwrap();
        assert_eq!(id, proto::SAVE);
        let save = Save::read(&bytes).unwrap();
        assert_eq!(save.pos, [4, 5, 6]);
        let s = save.settings;
        assert_eq!(s.url, "https://example.com/film.mp4");
        assert_eq!((s.width, s.height), (36, 18));
        assert_eq!(s.offset, [0, -2, 0]);
        assert_eq!((s.volume, s.rotation, s.looped), (60, 1, true));
    }

    #[test]
    fn video_buttons_act_at_once_on_a_saved_link() {
        let mut o = open(Kind::Projector, false);
        o.settings.url = "https://youtu.be/abc".into();
        let mut e = Editor::new(o);
        e.build([480.0, 270.0]);
        let toggle = e.ui.as_ref().unwrap().controls[0].1;
        assert!(e.widgets.button(toggle).unwrap().active);
        assert_eq!(
            e.widgets.button(toggle).unwrap().label,
            Text::literal("Pause")
        );
        e.pressed(toggle);
        assert_eq!(
            e.widgets.button(toggle).unwrap().label,
            Text::literal("Lecture")
        );
        let (id, bytes) = e.outbox.pop().unwrap();
        assert_eq!(id, proto::CONTROL);
        assert_eq!(Control::read(&bytes).unwrap().action, Action::Toggle);
        assert!(!e.done, "the menu stays open");
        // A projector has its distance; the others don't.
        assert!(
            e.ui.as_ref()
                .unwrap()
                .steps
                .iter()
                .any(|s| s.0 == Field::Distance)
        );
        // Cancelled: nothing saved.
        press(&mut e, |ui| ui.close);
        assert!(e.outbox.is_empty() && e.done);
    }

    #[test]
    fn the_remote_controls_and_saves_nothing() {
        let mut e = Editor::new(open(Kind::Tv, true));
        e.build([480.0, 270.0]);
        let ui = e.ui.as_ref().unwrap();
        assert!(ui.url.is_none() && ui.save.is_none());
        let louder = ui
            .controls
            .iter()
            .find(|c| c.0 == Action::Volume(10))
            .unwrap()
            .1;
        e.pressed(louder);
        assert_eq!(e.settings.volume, 60);
        press(&mut e, |ui| ui.close);
        assert_eq!(e.outbox.len(), 1);
        assert_eq!(e.outbox[0].0, proto::CONTROL);
    }

    #[test]
    fn values_read_as_the_menu_shows_them() {
        let mut s = Kind::Projector.defaults();
        assert_eq!(Field::Width.value(&s), "4");
        assert_eq!(Field::Distance.value(&s), "auto");
        Field::Distance.step(&mut s, Kind::Projector, true);
        assert_eq!(Field::Distance.value(&s), "1");
        Field::Brightness.step(&mut s, Kind::Projector, true);
        assert_eq!(s.brightness, 100);
        for _ in 0..20 {
            Field::Brightness.step(&mut s, Kind::Projector, false);
        }
        assert_eq!(s.brightness, MIN_BRIGHTNESS);
        Field::Offset(0).step(&mut s, Kind::Projector, false);
        assert_eq!(Field::Offset(0).value(&s), "-0,125");
    }
}
