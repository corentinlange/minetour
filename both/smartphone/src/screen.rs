//! The screen of the phone in the hand. In the first person it shows the
//! app the player left it on (the compass to whom they follow, the call,
//! the music, a conversation), or the lock screen with the time and what
//! came in. Seen from outside, a phone held shows a lit screen with the
//! time.
use crate::client::Client;
use crate::png::Image;
use mod_api::{
    BlockEntityDrawContext, EntityRenderLayer, EntityRenderState, HandRender, HumanoidPart,
    ItemDisplayContext, ItemStack, PartPose, PosedParts, Text,
};
use std::f32::consts::PI;
use std::sync::{Arc, Mutex};

/// A white texture, tinted for each flat colour on the screen.
pub const WHITE: &str = "smartphone:screen/white";

pub fn white() -> Image {
    Image {
        width: 4,
        height: 4,
        rgba: vec![255; 4 * 4 * 4],
    }
}

/// The screen in its own units: 96 across, from the top left, y down.
const WIDE: f32 = 96.0;
const HIGH: f32 = WIDE * 11.0 / 5.0;
/// The glass on the phone's model, in its pixels: left, bottom, right,
/// top, and its front.
const GLASS: [f32; 5] = [5.5, 2.5, 10.5, 13.5, 8.6];
/// How far in front of the glass each layer is drawn, in screen units.
const BACK: f32 = 0.3;
const SHAPES: f32 = 0.6;
const WORDS: f32 = 1.0;
/// Lit by itself: full block and sky light.
const BRIGHT: u32 = 0xF0F0;

/// The phone in the first person, from the arm: to the side of its hand,
/// lower than the game holds items, turned a little to the eyes and small
/// enough for all its screen to be seen (model pixels, degrees, scale).
const HAND_AT: [f32; 3] = [-2.0, 4.5, -1.0];
const HAND_TURN: f32 = -15.0;
const HAND_SCALE: f32 = 0.7;

const DARK: u32 = 0x10_1216;
const GREY: u32 = 0xB8_BCC8;
const WHITE_TEXT: u32 = 0xFF_FFFF;
const YELLOW: u32 = 0xFF_D54F;
const GREEN: u32 = 0x2E_7D32;
const RED: u32 = 0xE5_3935;

/// What the screen shows, read from the phone each frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screen {
    /// The world's time, `14:05`, and its day; empty when unknown.
    pub time: String,
    pub day: String,
    /// Where the player looks, in degrees as the game counts them.
    pub yaw: f32,
    /// A call going while the screen shows something else.
    pub call_bar: Option<String>,
    pub view: View,
}

#[derive(Clone, Debug, PartialEq)]
pub enum View {
    Lock {
        /// The notifications on the HUD, newest first: who, and what.
        notices: Vec<(String, String)>,
        unread: bool,
    },
    Ringing {
        name: String,
    },
    Call {
        name: String,
        time: String,
        /// The other's video: its texture and size.
        video: Option<(String, [f32; 2])>,
    },
    Compass {
        targets: Vec<Target>,
    },
    Music {
        title: String,
        at: u32,
        of: u32,
        paused: bool,
    },
    Chat {
        with: String,
        /// Mine or not, and the text; oldest first.
        lines: Vec<(bool, String)>,
    },
}

impl Default for View {
    fn default() -> Self {
        View::Lock {
            notices: Vec::new(),
            unread: false,
        }
    }
}

/// Someone the player sees on the map.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub name: String,
    /// The way to them; None in another dimension, named in `elsewhere`.
    pub way: Option<Way>,
    pub elsewhere: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    /// The yaw that looks towards them, in degrees.
    pub towards: f32,
    pub blocks: u32,
    /// How much higher they are, in blocks.
    pub rise: i32,
}

/// `seconds` as `2:05`, or `1:02:05` past the hour.
pub fn duration(seconds: u32) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// How far to turn from `yaw` to face `towards`, clockwise, -180 to 180.
pub fn turn(towards: f32, yaw: f32) -> f32 {
    let t = (towards - yaw).rem_euclid(360.0);
    if t > 180.0 { t - 360.0 } else { t }
}

/// `text` cut into lines no wider than `width`, as `measure` counts it; a
/// word too long for a line is cut too.
pub fn wrap(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let tried = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if measure(&tried) <= width {
            line = tried;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        for c in word.chars() {
            line.push(c);
            if measure(&line) > width && line.chars().count() > 1 {
                line.pop();
                lines.push(std::mem::take(&mut line));
                line.push(c);
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

// ---- In the hand ----

/// Draws the phone in the first-person hand (`render_hand`), on the left
/// or the right, with its screen.
pub fn in_hand(
    render: &HandRender<'_>,
    stack: &ItemStack,
    left: bool,
    draw: &mut dyn BlockEntityDrawContext,
    shown: &Screen,
) {
    let side = if left { -1.0 } else { 1.0 };
    let attack = render.swing;
    let root = attack.sqrt();
    draw.push();
    // As the game moves a held item: the arm's place, then its swing.
    draw.translate([
        side * (0.56 - 0.4 * (root * PI).sin()),
        -0.52 - render.equip * 0.6 + 0.2 * (root * 2.0 * PI).sin(),
        -0.72 - 0.2 * (attack * PI).sin(),
    ]);
    rotate(draw, 1, side * (45.0 - (attack * attack * PI).sin() * 20.0));
    rotate(draw, 2, side * (root * PI).sin() * -20.0);
    rotate(draw, 0, (root * PI).sin() * -80.0);
    rotate(draw, 1, side * -45.0);
    let [x, y, z] = HAND_AT;
    draw.translate([side * x / 16.0, y / 16.0, z / 16.0]);
    rotate(draw, 1, side * HAND_TURN);
    draw.scale([HAND_SCALE; 3]);
    draw.item(stack, ItemDisplayContext::None, None, 0);
    draw.translate([-0.5; 3]);
    on_glass(draw, |paint| paint.screen(shown));
    draw.pop();
}

/// Seen from outside: the players' phones held in a hand show a lit
/// screen with the time.
pub struct Layer(pub Arc<Mutex<Client>>);

impl EntityRenderLayer for Layer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        parts: Option<&PosedParts>,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let Some(parts) = parts else {
            return Ok(());
        };
        // Copied out: no lock is held while the game draws.
        let (arms, time) = {
            let client = self.0.lock().unwrap_or_else(|e| e.into_inner());
            (client.phones_out(entity.id), client.time())
        };
        for left in arms {
            let arm = if left {
                HumanoidPart::LeftArm
            } else {
                HumanoidPart::RightArm
            };
            let Some(posed) = parts.get(arm) else {
                continue;
            };
            draw.push();
            // From the layer's frame (feet, +y up) to the model's.
            draw.translate([0.0, 1.501, 0.0]);
            rotate(draw, 0, 180.0);
            // To the hand, as the game puts a held item there
            // (`ItemInHandLayer`), then the phone's own third-person place.
            part_pose(draw, &posed.pose);
            rotate(draw, 0, -90.0);
            rotate(draw, 1, 180.0);
            let side = if left { -1.0 } else { 1.0 };
            draw.translate([side / 16.0, 2.0 / 16.0, -10.0 / 16.0]);
            draw.translate([0.0, 3.0 / 16.0, 1.0 / 16.0]);
            draw.scale([0.55; 3]);
            draw.translate([-0.5; 3]);
            on_glass(draw, |paint| paint.outside(&time));
            draw.pop();
        }
        Ok(())
    }
}

fn rotate(draw: &mut dyn BlockEntityDrawContext, axis: usize, degrees: f32) {
    if degrees != 0.0 {
        let mut a = [0.0; 3];
        a[axis] = 1.0;
        draw.rotate_about(a, degrees, [0.0; 3]);
    }
}

/// `ModelPart.translateAndRotate`: to the pivot, turned z, y, then x.
fn part_pose(draw: &mut dyn BlockEntityDrawContext, pose: &PartPose) {
    draw.translate([pose.x / 16.0, pose.y / 16.0, pose.z / 16.0]);
    rotate(draw, 2, pose.z_rot.to_degrees());
    rotate(draw, 1, pose.y_rot.to_degrees());
    rotate(draw, 0, pose.x_rot.to_degrees());
    draw.scale([pose.x_scale, pose.y_scale, pose.z_scale]);
}

/// From the phone's model (its pixels over 16) to the screen's units, lit
/// by itself, for `paint`.
fn on_glass(draw: &mut dyn BlockEntityDrawContext, paint: impl FnOnce(&mut Paint<'_>)) {
    let [left, _, right, top, front] = GLASS;
    let light = draw.light();
    draw.push();
    draw.translate([left / 16.0, top / 16.0, front / 16.0]);
    draw.scale([(right - left) / 16.0 / WIDE; 3]);
    draw.set_light(BRIGHT);
    paint(&mut Paint { draw });
    draw.set_light(light);
    draw.pop();
}

/// Draws on the screen, in its units (y down).
struct Paint<'a> {
    draw: &'a mut dyn BlockEntityDrawContext,
}

impl Paint<'_> {
    fn rect(&mut self, [x, y, w, h]: [f32; 4], rgb: u32, z: f32) {
        let corners = [
            [x, -y, z],
            [x, -y - h, z],
            [x + w, -y - h, z],
            [x + w, -y, z],
        ];
        self.draw.quad(WHITE, corners, [0.0, 0.0, 16.0, 16.0], rgb);
    }

    fn triangle(&mut self, points: [[f32; 2]; 3], rgb: u32) {
        let [a, b, c] = points;
        // Counterclockwise as seen from the front (y up), as a face's corners.
        let cross = (b[0] - a[0]) * (a[1] - c[1]) - (a[1] - b[1]) * (c[0] - a[0]);
        let [b, c] = if cross >= 0.0 { [b, c] } else { [c, b] };
        let at = |p: [f32; 2]| [p[0], -p[1], SHAPES];
        let corners = [at(a), at(b), at(c), at(c)];
        self.draw.quad(WHITE, corners, [0.0, 0.0, 16.0, 16.0], rgb);
    }

    fn picture(&mut self, texture: &str, at: [f32; 4], size: [f32; 2]) {
        let [x, y, w, h] = crate::ui::letterbox(at, size);
        let z = SHAPES;
        let corners = [
            [x, -y, z],
            [x, -y - h, z],
            [x + w, -y - h, z],
            [x + w, -y, z],
        ];
        self.draw
            .quad(texture, corners, [0.0, 0.0, 16.0, 16.0], 0xFF_FFFF);
    }

    fn width(&self, text: &str, size: f32) -> f32 {
        self.draw.text_width(&Text::literal(text)).unwrap_or(0.0) * size
    }

    fn text(&mut self, text: &str, [x, y]: [f32; 2], rgb: u32, size: f32) {
        self.draw.push();
        self.draw.translate([x, -y, WORDS]);
        self.draw.scale([size, -size, size]);
        let _ = self
            .draw
            .text(&Text::literal(text), [0.0, 0.0], rgb, true, None);
        self.draw.pop();
    }

    fn centred(&mut self, text: &str, y: f32, rgb: u32, size: f32) {
        let x = ((WIDE - self.width(text, size)) / 2.0).max(2.0);
        self.text(text, [x, y], rgb, size);
    }

    /// `text` cut to fit `width`, with an ellipsis.
    fn fit(&self, text: &str, width: f32, size: f32) -> String {
        if self.width(text, size) <= width {
            return text.to_owned();
        }
        let mut short = text.to_owned();
        while !short.is_empty() && self.width(&format!("{short}…"), size) > width {
            short.pop();
        }
        format!("{short}…")
    }

    fn lines(&self, text: &str, width: f32, size: f32) -> Vec<String> {
        wrap(text, width, |t| self.width(t, size))
    }

    /// The top bar: the time, and the call going.
    fn bar(&mut self, shown: &Screen) {
        if let Some(call) = &shown.call_bar {
            self.rect([0.0, 0.0, WIDE, 12.0], GREEN, SHAPES);
            self.centred(call, 3.0, WHITE_TEXT, 0.75);
        } else {
            self.text(&shown.time, [4.0, 3.0], WHITE_TEXT, 0.75);
        }
    }

    fn screen(&mut self, shown: &Screen) {
        self.rect([0.0, 0.0, WIDE, HIGH], DARK, BACK);
        match &shown.view {
            View::Lock { notices, unread } => self.lock(shown, notices, *unread),
            View::Ringing { name } => self.ringing(name),
            View::Call { name, time, video } => self.call(name, time, video.as_ref()),
            View::Compass { targets } => self.compass(targets, shown.yaw),
            View::Music {
                title,
                at,
                of,
                paused,
            } => self.music(title, *at, *of, *paused),
            View::Chat { with, lines } => self.chat(with, lines),
        }
        // The lock screen and a ringing call show the time their own way.
        let own_time = matches!(shown.view, View::Lock { .. } | View::Ringing { .. });
        if shown.call_bar.is_some() || !own_time {
            self.bar(shown);
        }
    }

    /// A phone in someone else's hand: lit, with the time.
    fn outside(&mut self, time: &str) {
        self.wallpaper();
        self.centred(time, 40.0, WHITE_TEXT, 2.5);
    }

    fn wallpaper(&mut self) {
        // Night blue to dark, in bands.
        let bands = 8;
        for i in 0..bands {
            let k = i as f32 / (bands - 1) as f32;
            let mix = |a: u32, b: u32, shift: u32| {
                let (a, b) = ((a >> shift) & 0xFF, (b >> shift) & 0xFF);
                ((a as f32 + (b as f32 - a as f32) * k) as u32) << shift
            };
            let (top, bottom) = (0x2A_3B78, 0x0E_1020);
            let rgb = mix(top, bottom, 16) | mix(top, bottom, 8) | mix(top, bottom, 0);
            let h = HIGH / bands as f32;
            self.rect([0.0, h * i as f32, WIDE, h + 0.5], rgb, BACK);
        }
    }

    fn lock(&mut self, shown: &Screen, notices: &[(String, String)], unread: bool) {
        self.wallpaper();
        self.centred(&shown.time, 28.0, WHITE_TEXT, 3.0);
        self.centred(&shown.day, 58.0, GREY, 0.75);
        let mut y = 80.0;
        let mut cards: Vec<(String, String)> = notices.iter().take(4).cloned().collect();
        if cards.is_empty() && unread {
            cards.push(("Nouveau message".into(), "Ouvre le téléphone".into()));
        }
        for (title, text) in cards {
            self.rect([5.0, y, WIDE - 10.0, 26.0], 0x1C_1E24, SHAPES);
            let title = self.fit(&title, WIDE - 16.0, 0.75);
            self.text(&title, [8.0, y + 4.0], WHITE_TEXT, 0.75);
            let text = self.fit(&text, WIDE - 16.0, 0.75);
            self.text(&text, [8.0, y + 15.0], GREY, 0.75);
            y += 30.0;
        }
    }

    fn ringing(&mut self, name: &str) {
        self.rect([0.0, 0.0, WIDE, HIGH], 0x1B_3A20, BACK);
        self.centred("Appel entrant", 40.0, GREY, 0.75);
        let lines = self.lines(name, WIDE - 8.0, 1.25);
        for (i, line) in lines.iter().take(2).enumerate() {
            self.centred(line, 56.0 + 14.0 * i as f32, WHITE_TEXT, 1.25);
        }
        // A green button that beats as it rings.
        let beat = 1.0 + 0.15 * crate::client::pulse();
        let r = 14.0 * beat;
        self.disc([WIDE / 2.0, 150.0], r, 0x43_A047);
        self.centred("Flèche du haut", 175.0, GREY, 0.75);
        self.centred("pour répondre", 184.0, GREY, 0.75);
    }

    fn call(&mut self, name: &str, time: &str, video: Option<&(String, [f32; 2])>) {
        let mut y = 50.0;
        if let Some((texture, size)) = video {
            self.rect([0.0, 12.0, WIDE, 130.0], 0x00_0000, SHAPES - 0.1);
            self.picture(texture, [0.0, 12.0, WIDE, 130.0], *size);
            y = 150.0;
        } else {
            self.disc([WIDE / 2.0, 62.0], 22.0, 0x37_474F);
            let initial: String = name.chars().take(1).collect();
            let w = self.width(&initial, 2.0);
            self.text(&initial, [(WIDE - w) / 2.0, 54.0], WHITE_TEXT, 2.0);
            y += 46.0;
        }
        let name = self.fit(name, WIDE - 6.0, 1.25);
        self.centred(&name, y, WHITE_TEXT, 1.25);
        self.centred(time, y + 16.0, GREY, 1.0);
        self.disc([WIDE / 2.0, HIGH - 20.0], 10.0, RED);
    }

    fn disc(&mut self, centre: [f32; 2], r: f32, rgb: u32) {
        let steps = 20;
        for i in 0..steps {
            let a = i as f32 / steps as f32 * 2.0 * PI;
            let b = (i + 1) as f32 / steps as f32 * 2.0 * PI;
            let p = |t: f32| [centre[0] + r * t.sin(), centre[1] - r * t.cos()];
            self.triangle([centre, p(a), p(b)], rgb);
        }
    }

    /// A ring of `steps` pieces between radii `inner` and `outer`.
    fn ring(&mut self, centre: [f32; 2], inner: f32, outer: f32, rgb: u32) {
        let steps = 40;
        for i in 0..steps {
            let a = i as f32 / steps as f32 * 2.0 * PI;
            let b = (i + 1) as f32 / steps as f32 * 2.0 * PI;
            let p = |t: f32, r: f32| [centre[0] + r * t.sin(), centre[1] - r * t.cos()];
            self.triangle([p(a, inner), p(a, outer), p(b, outer)], rgb);
            self.triangle([p(a, inner), p(b, outer), p(b, inner)], rgb);
        }
    }

    /// An arrow from `centre`, `length` long, pointing `degrees` clockwise
    /// from up.
    fn needle(&mut self, centre: [f32; 2], length: f32, degrees: f32, rgb: u32) {
        let t = degrees.to_radians();
        let at = |along: f32, across: f32| {
            [
                centre[0] + along * t.sin() + across * t.cos(),
                centre[1] - along * t.cos() + across * t.sin(),
            ]
        };
        let tip = at(length, 0.0);
        let back = at(-length * 0.35, 0.0);
        let wide = length * 0.3;
        self.triangle([tip, at(0.0, -wide), back], rgb);
        self.triangle([tip, back, at(0.0, wide)], rgb);
    }

    fn compass(&mut self, targets: &[Target], yaw: f32) {
        let Some(first) = targets.first() else {
            self.centred("Localisation", 30.0, WHITE_TEXT, 1.0);
            for (i, line) in self
                .lines(
                    "Personne ne partage sa position avec toi.",
                    WIDE - 12.0,
                    0.75,
                )
                .iter()
                .enumerate()
            {
                self.centred(line, 60.0 + 10.0 * i as f32, GREY, 0.75);
            }
            return;
        };
        let name = self.fit(&first.name, WIDE - 6.0, 1.0);
        self.centred(&name, 18.0, WHITE_TEXT, 1.0);
        let centre = [WIDE / 2.0, 72.0];
        let r = 34.0;
        self.ring(centre, r - 2.5, r, 0x60_6878);
        // Straight ahead: a mark at the top.
        self.triangle(
            [
                [centre[0], centre[1] - r - 1.0],
                [centre[0] - 4.0, centre[1] - r - 7.0],
                [centre[0] + 4.0, centre[1] - r - 7.0],
            ],
            WHITE_TEXT,
        );
        // The cardinal points turn as the player does.
        for (letter, towards, rgb) in [
            ("N", 180.0, RED),
            ("E", -90.0, GREY),
            ("S", 0.0, GREY),
            ("O", 90.0, GREY),
        ] {
            let t = turn(towards, yaw).to_radians();
            let p = [
                centre[0] + (r - 9.0) * t.sin(),
                centre[1] - (r - 9.0) * t.cos(),
            ];
            let w = self.width(letter, 0.75);
            self.text(letter, [p[0] - w / 2.0, p[1] - 3.0], rgb, 0.75);
        }
        match first.way {
            Some(way) if way.blocks < crate::ui::BESIDE => {
                self.disc(centre, 5.0, YELLOW);
                self.centred("À côté de toi", 116.0, WHITE_TEXT, 1.0);
            }
            Some(way) => {
                self.needle(centre, 20.0, turn(way.towards, yaw), YELLOW);
                self.disc(centre, 2.5, DARK);
                let blocks = if way.blocks == 1 {
                    "1 bloc".to_owned()
                } else {
                    format!("{} blocs", way.blocks)
                };
                self.centred(&blocks, 114.0, WHITE_TEXT, 1.5);
                let rise = match way.rise {
                    0 => "à ta hauteur".to_owned(),
                    r if r > 0 => format!("{r} plus haut"),
                    r => format!("{} plus bas", -r),
                };
                self.centred(&rise, 130.0, GREY, 0.75);
            }
            None => {
                self.centred("!", 68.0, YELLOW, 1.5);
                let lines = self.lines(&first.elsewhere, WIDE - 8.0, 0.75);
                for (i, line) in lines.iter().take(2).enumerate() {
                    self.centred(line, 116.0 + 10.0 * i as f32, YELLOW, 0.75);
                }
            }
        }
        // The others, a line each.
        let mut y = 148.0;
        for other in targets.iter().skip(1).take(5) {
            self.rect([4.0, y - 2.0, WIDE - 8.0, 11.0], 0x1C_1E24, SHAPES - 0.1);
            let at = [11.0, y + 3.5];
            let line = match other.way {
                Some(way) => {
                    self.needle(at, 4.5, turn(way.towards, yaw), YELLOW);
                    format!("{} · {}", other.name, way.blocks)
                }
                None => format!("{} · {}", other.name, other.elsewhere),
            };
            let line = self.fit(&line, WIDE - 26.0, 0.75);
            self.text(&line, [19.0, y + 1.0], WHITE_TEXT, 0.75);
            y += 13.0;
        }
    }

    fn music(&mut self, title: &str, at: u32, of: u32, paused: bool) {
        self.centred("Musique", 20.0, GREY, 0.75);
        // A note, as a cover.
        self.rect([28.0, 36.0, 40.0, 40.0], 0x6A_1B9A, SHAPES - 0.1);
        self.centred("♪", 48.0, WHITE_TEXT, 2.0);
        let lines = self.lines(title, WIDE - 10.0, 1.0);
        let mut y = 88.0;
        for line in lines.iter().take(5) {
            self.centred(line, y, WHITE_TEXT, 1.0);
            y += 11.0;
        }
        let bar = [8.0, 160.0, WIDE - 16.0, 3.0];
        self.rect(bar, 0x40_4450, SHAPES - 0.1);
        if of > 0 {
            let done = (at as f32 / of as f32).clamp(0.0, 1.0);
            self.rect([bar[0], bar[1], bar[2] * done, bar[3]], WHITE_TEXT, SHAPES);
        }
        self.text(&duration(at), [8.0, 168.0], GREY, 0.75);
        if of > 0 {
            let end = duration(of);
            let w = self.width(&end, 0.75);
            self.text(&end, [WIDE - 8.0 - w, 168.0], GREY, 0.75);
        }
        if paused {
            self.centred("En pause", 186.0, YELLOW, 0.75);
        }
    }

    fn chat(&mut self, with: &str, lines: &[(bool, String)]) {
        self.rect([0.0, 12.0, WIDE, 14.0], 0x1C_1E24, SHAPES - 0.1);
        let name = self.fit(with, WIDE - 8.0, 1.0);
        self.centred(&name, 15.0, WHITE_TEXT, 1.0);
        // From the bottom up, the newest first.
        let mut bottom = HIGH - 4.0;
        for (mine, text) in lines.iter().rev() {
            let rows = self.lines(text, 62.0, 0.75);
            let rows: Vec<String> = rows.into_iter().take(6).collect();
            let width = rows.iter().map(|r| self.width(r, 0.75)).fold(0.0, f32::max);
            let height = rows.len() as f32 * 8.0 + 5.0;
            let top = bottom - height;
            if top < 30.0 {
                break;
            }
            let x = if *mine { WIDE - 6.0 - width - 6.0 } else { 4.0 };
            let colour = if *mine { 0x1E_63C8 } else { 0x3A_3D45 };
            self.rect([x, top, width + 6.0, height], colour, SHAPES - 0.1);
            for (i, row) in rows.iter().enumerate() {
                self.text(row, [x + 3.0, top + 3.0 + 8.0 * i as f32], WHITE_TEXT, 0.75);
            }
            bottom = top - 3.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_as_a_clock() {
        assert_eq!(duration(0), "0:00");
        assert_eq!(duration(125), "2:05");
        assert_eq!(duration(3725), "1:02:05");
    }

    #[test]
    fn the_needle_turns_the_short_way() {
        assert_eq!(turn(90.0, 0.0), 90.0);
        assert_eq!(turn(-170.0, 170.0), 20.0);
        assert_eq!(turn(170.0, -170.0), -20.0);
        // Facing what they look for, straight up.
        assert_eq!(turn(45.0, 405.0), 0.0);
    }

    #[test]
    fn long_lines_wrap_and_long_words_break() {
        let measure = |t: &str| t.chars().count() as f32;
        assert_eq!(wrap("un deux trois", 7.0, measure), ["un deux", "trois"]);
        assert_eq!(wrap("abcdefghij", 4.0, measure), ["abcd", "efgh", "ij"]);
        assert!(wrap("   ", 4.0, measure).is_empty());
    }

    #[test]
    fn the_glass_is_as_tall_as_the_model_says() {
        let [l, b, r, t, _] = GLASS;
        assert!(((t - b) / (r - l) - HIGH / WIDE).abs() < 1e-5);
    }
}
