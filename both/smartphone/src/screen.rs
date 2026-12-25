//! The screen of the phone in the hand. In the first person it shows the
//! phone's own screen, as it draws over the game when it is out: the same
//! pages from the same widgets (`ui::build`), open or put away, where it
//! was left. Its pictures and flat shapes are painted into an image
//! (`Canvas`), drawn as flat rectangles (the game draws no texture made by a
//! mod in the first person's hand), its words drawn over it in the game's
//! font, its item icons as items. Seen from outside, a phone held shows a lit screen with the
//! time.
use crate::client::Client;
use crate::png::Image;
use crate::ui::{Paint, Rect, Widget};
use mod_api::{
    BlockEntityDrawContext, EntityRenderLayer, EntityRenderState, HandRender, HumanoidPart,
    ItemDisplayContext, ItemStack, PartPose, PosedParts, Text,
};
use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::{Arc, Mutex};

/// A white texture, tinted for each flat colour drawn in the world.
const WHITE: &str = "smartphone:block/white";
/// The most rectangles a screen is drawn with: past it (a photo, a video),
/// it is drawn with larger pixels.
const MAX_PATCHES: usize = 8000;
/// The screens of the phones looked at: this many at most, painted as a
/// phone this small on a GUI of this size (102 pixels wide).
pub const OTHERS: usize = 4;
pub const OTHER_GUI: [f32; 2] = [480.0, 244.0];

/// The glass on the phone's model, in its pixels: left, bottom, right,
/// top, and its front.
const GLASS: [f32; 5] = [5.5, 2.5, 10.5, 13.5, 8.6];
/// How far in front of the glass each layer is, in the model's pixels:
/// apart enough that none flickers against another.
const PICTURE_Z: f32 = 0.08;
const ICON_Z: f32 = 0.14;
const SHADOW_Z: f32 = 0.2;
const WORD_Z: f32 = 0.26;
/// Lit by itself: full block and sky light.
const BRIGHT: u32 = 0xF0F0;

/// The phone in the first person, from the arm: to the side of its hand,
/// lower than the game holds items and small enough for all its screen to
/// be seen (model pixels, degrees, scale).
const HAND_AT: [f32; 3] = [-2.0, 5.5, -1.0];
const HAND_TURN: f32 = -15.0;
const HAND_SCALE: f32 = 0.8;
/// How far the screen faces up, at most, in degrees: the game shades a
/// face by where it faces, and one facing this far up is not darkened.
const FACE_UP: f32 = 40.0;

/// The phone's screen for the hand: its size, the rectangles it is painted
/// with, and what is drawn over them, in its pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub size: [u32; 2],
    pub patches: Arc<[Patch]>,
    pub words: Vec<Word>,
    pub icons: Vec<Icon>,
}

/// A rectangle of one colour: left, top, right, bottom, and 0xRRGGBB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    pub rect: [u32; 4],
    pub rgb: u32,
}

/// Words drawn over the screen; a caret's place when `colour` is 0.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub rect: Rect,
    pub colour: u32,
    pub centred: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    pub item: String,
    pub damage: Option<u32>,
    pub at: [f32; 2],
}

// ---- The pictures the phone shows ----

/// A copy of each texture the phone shows, to paint the hand's screen.
static PICTURES: Mutex<Option<HashMap<String, Arc<Image>>>> = Mutex::new(None);

/// `picture` was uploaded as texture `name`.
pub fn keep(name: &str, picture: &Image) {
    if name.starts_with("smartphone:frame/") {
        return;
    }
    let mut pictures = PICTURES.lock().unwrap_or_else(|e| e.into_inner());
    let pictures = pictures.get_or_insert_with(HashMap::new);
    pictures.insert(name.to_owned(), Arc::new(picture.clone()));
}

pub fn forget(name: &str) {
    let mut pictures = PICTURES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(pictures) = pictures.as_mut() {
        pictures.remove(name);
    }
}

fn picture(name: &str) -> Option<Arc<Image>> {
    let pictures = PICTURES.lock().unwrap_or_else(|e| e.into_inner());
    pictures.as_ref()?.get(name).cloned()
}

// ---- Painting the screen ----

/// The picture's height for a screen `width` pixels wide: the glass's shape.
pub fn glass_height(width: u32) -> u32 {
    let [left, bottom, right, top, _] = GLASS;
    (width as f32 * (top - bottom) / (right - left)).round() as u32
}

/// The phone's screen `screen` (in the widgets' pixels) as the hand shows
/// it: its picture, and what goes over it. The picture is the glass's
/// shape, the screen in its middle, black above and below.
pub fn lay_out(widgets: &[Widget], screen: Rect) -> Shown {
    let (image, mut shown) = paint(widgets, screen);
    shown.patches = (1..)
        .map(|step| patches(&image, step))
        .find(|p| p.len() <= MAX_PATCHES)
        .unwrap_or_default()
        .into();
    shown
}

/// `image` as rectangles of one colour each, in squares of `step` pixels.
fn patches(image: &Image, step: u32) -> Vec<Patch> {
    let (w, h) = (image.width.div_ceil(step), image.height.div_ceil(step));
    let colour = |x: u32, y: u32| {
        let i = ((y * step * image.width + x * step) * 4) as usize;
        let p = &image.rgba[i..i + 3];
        u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2])
    };
    let mut done = vec![false; (w * h) as usize];
    let mut out = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if done[(y * w + x) as usize] {
                continue;
            }
            let rgb = colour(x, y);
            let same =
                |x: u32, y: u32, done: &[bool]| !done[(y * w + x) as usize] && colour(x, y) == rgb;
            let right = (x..w).find(|&i| !same(i, y, &done)).unwrap_or(w);
            let bottom = (y..h)
                .find(|&j| !(x..right).all(|i| same(i, j, &done)))
                .unwrap_or(h);
            for j in y..bottom {
                done[(j * w + x) as usize..(j * w + right) as usize].fill(true);
            }
            let rect = [
                x * step,
                y * step,
                (right * step).min(image.width),
                (bottom * step).min(image.height),
            ];
            out.push(Patch { rect, rgb });
        }
    }
    out
}

fn paint(widgets: &[Widget], screen: Rect) -> (Image, Shown) {
    let width = screen[2].round().max(1.0) as u32;
    let height = glass_height(width);
    let down = ((height as f32 - screen[3]) / 2.0).floor();
    let to_glass = |r: Rect| [r[0] - screen[0], r[1] - screen[1] + down, r[2], r[3]];
    let whole = [0.0, down, screen[2], screen[3]];
    let mut canvas = Canvas::new(width, height);
    canvas.clip = whole;
    let mut shown = Shown {
        size: [width, height],
        ..Shown::default()
    };
    for widget in widgets {
        let rect = to_glass(widget.rect);
        match &widget.paint {
            Paint::Fill(0) => {}
            Paint::Fill(colour) => {
                canvas.fill(rect, *colour);
                if colour >> 24 == 0xFF {
                    shown.cover(rect, canvas.clip);
                }
            }
            Paint::Gradient(top, bottom) => {
                canvas.gradient(rect, *top, *bottom);
                if top >> 24 == 0xFF && bottom >> 24 == 0xFF {
                    shown.cover(rect, canvas.clip);
                }
            }
            Paint::Text {
                text,
                color,
                centred,
            } => {
                // Cut by the clip: whole lines only.
                let line = if *centred {
                    rect[1] + ((rect[3] - 8.0) / 2.0).floor()
                } else {
                    rect[1]
                };
                let clip = canvas.clip;
                if line >= clip[1] - 1.0 && line + 8.0 <= clip[1] + clip[3] + 1.0 {
                    shown.words.push(Word {
                        text: text.clone(),
                        rect,
                        colour: *color | 0x0100_0000,
                        centred: *centred,
                    });
                }
            }
            Paint::Sprite { name, .. } => {
                if let Some(image) = picture(name) {
                    canvas.picture(rect, &image);
                    shown.cover(rect, canvas.clip);
                }
            }
            Paint::Item(item) => shown.icon(item, None, rect, canvas.clip),
            Paint::Stack { item, damage } => shown.icon(item, Some(*damage), rect, canvas.clip),
            Paint::Arrow { degrees, colour } => {
                let centre = [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0];
                let size = rect[2].min(rect[3]) / 2.0;
                canvas.quad(arrow(centre, size, *degrees), 0xFF00_0000);
                canvas.quad(arrow(centre, size - 1.5, *degrees), *colour);
            }
            Paint::Ring(colour) | Paint::Disc(colour) => {
                let centre = [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0];
                let outer = rect[2].min(rect[3]) / 2.0;
                let inner = match widget.paint {
                    Paint::Ring(_) => outer - 2.0,
                    _ => 0.0,
                };
                for piece in ring(centre, inner, outer) {
                    canvas.quad(piece, *colour);
                }
            }
            Paint::Clip => canvas.clip = intersect(whole, rect),
            Paint::Unclip => canvas.clip = whole,
            Paint::Caret { before } => {
                // Its place along the line is known once drawn, in the font.
                shown.words.push(Word {
                    text: before.clone(),
                    rect,
                    colour: 0,
                    centred: false,
                });
            }
        }
    }
    (canvas.image, shown)
}

impl Shown {
    /// An opaque shape painted over `rect`: the words and icons drawn
    /// before under it are hidden, as on the phone.
    fn cover(&mut self, rect: Rect, clip: Rect) {
        let rect = intersect(rect, clip);
        let under = |at: [f32; 2]| inside(rect, at);
        self.words.retain(|w| {
            let centre = [w.rect[0] + w.rect[2] / 2.0, w.rect[1] + w.rect[3] / 2.0];
            w.colour == 0 || !under(centre)
        });
        self.icons
            .retain(|i| !under([i.at[0] + 8.0, i.at[1] + 8.0]));
    }

    fn icon(&mut self, item: &str, damage: Option<u32>, rect: Rect, clip: Rect) {
        if inside(clip, [rect[0] + 8.0, rect[1] + 8.0]) {
            self.icons.push(Icon {
                item: item.to_owned(),
                damage,
                at: [rect[0], rect[1]],
            });
        }
    }
}

fn inside(rect: Rect, at: [f32; 2]) -> bool {
    at[0] >= rect[0] && at[0] < rect[0] + rect[2] && at[1] >= rect[1] && at[1] < rect[1] + rect[3]
}

fn intersect(a: Rect, b: Rect) -> Rect {
    let x0 = a[0].max(b[0]);
    let y0 = a[1].max(b[1]);
    let x1 = (a[0] + a[2]).min(b[0] + b[2]);
    let y1 = (a[1] + a[3]).min(b[1] + b[3]);
    [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)]
}

/// The phone's arrow: a point and a notch, `size` from the middle, turned
/// `degrees` clockwise from up. Its corners in order round it.
pub fn arrow(centre: [f32; 2], size: f32, degrees: f32) -> [[f32; 2]; 4] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let point = |x: f32, y: f32| {
        let (x, y) = (x * size, y * size);
        [centre[0] + x * cos - y * sin, centre[1] + x * sin + y * cos]
    };
    [
        point(0.0, -1.0),
        point(0.75, 0.7),
        point(0.0, 0.3),
        point(-0.75, 0.7),
    ]
}

/// A ring between radii `inner` and `outer` (a disc from 0) as pieces of
/// four corners.
pub fn ring(centre: [f32; 2], inner: f32, outer: f32) -> Vec<[[f32; 2]; 4]> {
    let steps = 32;
    let at = |i: usize, r: f32| {
        let t = i as f32 / steps as f32 * 2.0 * PI;
        [centre[0] + r * t.sin(), centre[1] - r * t.cos()]
    };
    (0..steps)
        .map(|i| {
            [
                at(i, inner),
                at(i, outer),
                at(i + 1, outer),
                at(i + 1, inner),
            ]
        })
        .collect()
}

/// Pixels painted with alpha, as the GUI blends them, cut to `clip`.
struct Canvas {
    image: Image,
    clip: Rect,
}

impl Canvas {
    fn new(width: u32, height: u32) -> Canvas {
        // Opaque black.
        let rgba = [0, 0, 0, 255].repeat((width * height) as usize);
        Canvas {
            image: Image {
                width,
                height,
                rgba,
            },
            clip: [0.0, 0.0, width as f32, height as f32],
        }
    }

    /// The whole pixels of `rect` inside the clip and the picture.
    fn span(&self, rect: Rect) -> Option<[u32; 4]> {
        let r = intersect(rect, self.clip);
        let (w, h) = (self.image.width as f32, self.image.height as f32);
        let x0 = r[0].round().clamp(0.0, w) as u32;
        let y0 = r[1].round().clamp(0.0, h) as u32;
        let x1 = (r[0] + r[2]).round().clamp(0.0, w) as u32;
        let y1 = (r[1] + r[3]).round().clamp(0.0, h) as u32;
        (x1 > x0 && y1 > y0).then_some([x0, y0, x1, y1])
    }

    fn blend(&mut self, x: u32, y: u32, argb: u32) {
        let a = argb >> 24;
        if a == 0 {
            return;
        }
        let i = ((y * self.image.width + x) * 4) as usize;
        let pixel = &mut self.image.rgba[i..i + 3];
        for (c, shift) in pixel.iter_mut().zip([16, 8, 0]) {
            let src = (argb >> shift) & 0xFF;
            *c = ((src * a + u32::from(*c) * (255 - a)) / 255) as u8;
        }
    }

    fn fill(&mut self, rect: Rect, argb: u32) {
        let Some([x0, y0, x1, y1]) = self.span(rect) else {
            return;
        };
        for y in y0..y1 {
            for x in x0..x1 {
                self.blend(x, y, argb);
            }
        }
    }

    fn gradient(&mut self, rect: Rect, top: u32, bottom: u32) {
        let Some([x0, y0, x1, y1]) = self.span(rect) else {
            return;
        };
        for y in y0..y1 {
            let k = ((y as f32 + 0.5 - rect[1]) / rect[3].max(1.0)).clamp(0.0, 1.0);
            let mix = |shift: u32| {
                let (a, b) = ((top >> shift) & 0xFF, (bottom >> shift) & 0xFF);
                ((a as f32 + (b as f32 - a as f32) * k).round() as u32) << shift
            };
            let argb = mix(24) | mix(16) | mix(8) | mix(0);
            for x in x0..x1 {
                self.blend(x, y, argb);
            }
        }
    }

    /// `picture` stretched over `rect`.
    fn picture(&mut self, rect: Rect, picture: &Image) {
        let Some([x0, y0, x1, y1]) = self.span(rect) else {
            return;
        };
        let (pw, ph) = (picture.width, picture.height);
        if pw == 0 || ph == 0 || picture.rgba.len() < (pw * ph * 4) as usize {
            return;
        }
        for y in y0..y1 {
            let v = ((y as f32 + 0.5 - rect[1]) / rect[3] * ph as f32) as u32;
            for x in x0..x1 {
                let u = ((x as f32 + 0.5 - rect[0]) / rect[2] * pw as f32) as u32;
                let i = ((v.min(ph - 1) * pw + u.min(pw - 1)) * 4) as usize;
                let p = &picture.rgba[i..i + 4];
                let argb = u32::from(p[3]) << 24
                    | u32::from(p[0]) << 16
                    | u32::from(p[1]) << 8
                    | u32::from(p[2]);
                self.blend(x, y, argb);
            }
        }
    }

    /// A shape of four corners in order round it, as two triangles.
    fn quad(&mut self, corners: [[f32; 2]; 4], argb: u32) {
        let [a, b, c, d] = corners;
        self.triangle([a, b, c], argb);
        self.triangle([a, c, d], argb);
    }

    fn triangle(&mut self, [a, b, c]: [[f32; 2]; 3], argb: u32) {
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() < 1e-6 {
            return;
        }
        let xs = [a[0], b[0], c[0]];
        let ys = [a[1], b[1], c[1]];
        let low = |v: [f32; 3]| v.into_iter().fold(f32::MAX, f32::min);
        let high = |v: [f32; 3]| v.into_iter().fold(f32::MIN, f32::max);
        let bounds = [
            low(xs).floor(),
            low(ys).floor(),
            high(xs).ceil() - low(xs).floor(),
            high(ys).ceil() - low(ys).floor(),
        ];
        let Some([x0, y0, x1, y1]) = self.span(bounds) else {
            return;
        };
        let edge = |p: [f32; 2], q: [f32; 2], at: [f32; 2]| {
            ((q[0] - p[0]) * (at[1] - p[1]) - (q[1] - p[1]) * (at[0] - p[0])) / area
        };
        for y in y0..y1 {
            for x in x0..x1 {
                let at = [x as f32 + 0.5, y as f32 + 0.5];
                if edge(a, b, at) >= 0.0 && edge(b, c, at) >= 0.0 && edge(c, a, at) >= 0.0 {
                    self.blend(x, y, argb);
                }
            }
        }
    }
}

/// Item icons to draw over a screen, and where.
pub type Icons = Vec<(ItemStack, [f32; 2])>;

/// The item icons over a screen, as stacks to draw.
pub fn icon_stacks(host: &dyn mod_api::ClientHost, shown: &Shown) -> Icons {
    shown
        .icons
        .iter()
        .filter_map(|icon| {
            let key = crate::server::item(host, &icon.item)?;
            let mut stack = ItemStack::new(key, 1)?;
            if let Some(damage) = icon.damage {
                stack.set_damage(damage);
            }
            Some((stack, icon.at))
        })
        .collect()
}

// ---- In the hand ----

/// Draws the phone in the first-person hand (`render_hand`), on the left
/// or the right, with its screen (`shown`) and its item icons. The phone tilts up as the player looks ahead, so that
/// its screen faces up enough never to be shaded.
pub fn in_hand(
    render: &HandRender<'_>,
    stack: &ItemStack,
    left: bool,
    draw: &mut dyn BlockEntityDrawContext,
    shown: Option<&Shown>,
    icons: &[(ItemStack, [f32; 2])],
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
    // Looking down this far, the screen already faces up.
    let tilt = (FACE_UP - render.interpolated_pitch).clamp(0.0, 60.0);
    rotate(draw, 0, -tilt);
    draw.scale([HAND_SCALE; 3]);
    draw.item(stack, ItemDisplayContext::None, None, 0);
    draw.translate([-0.5; 3]);
    if let Some(shown) = shown {
        glass(draw, shown, icons);
    }
    draw.pop();
}

/// The screen on the glass: its picture, the icons, the words, each a
/// little in front of the one before.
fn glass(draw: &mut dyn BlockEntityDrawContext, shown: &Shown, icons: &[(ItemStack, [f32; 2])]) {
    let [left, _, right, top, front] = GLASS;
    // One of the screen's pixels, in the model's pixels.
    let pixel = (right - left) / shown.size[0].max(1) as f32;
    let light = draw.light();
    draw.set_light(BRIGHT);
    // From here on, in the screen's pixels: x right, y up, from its top.
    draw.push();
    draw.translate([left / 16.0, top / 16.0, front / 16.0]);
    draw.scale([pixel / 16.0; 3]);
    let lift = |l: f32| l / pixel;
    let z = lift(PICTURE_Z);
    for patch in shown.patches.iter() {
        let [x0, y0, x1, y1] = patch.rect.map(|n| n as f32);
        let corners = [[x0, -y0, z], [x0, -y1, z], [x1, -y1, z], [x1, -y0, z]];
        draw.quad(WHITE, corners, [0.0, 0.0, 16.0, 16.0], patch.rgb);
    }
    for (stack, [x, y]) in icons {
        draw.push();
        draw.translate([x + 8.0, -(y + 8.0), lift(ICON_Z)]);
        draw.scale([16.0, 16.0, 0.01]);
        draw.item(stack, ItemDisplayContext::Gui, None, 0);
        draw.pop();
    }
    let measure = |draw: &dyn BlockEntityDrawContext, text: &str| {
        draw.text_width(&Text::literal(text)).unwrap_or(0.0)
    };
    for word in &shown.words {
        let [x, y, w, h] = word.rect;
        if word.colour == 0 {
            // A caret, after these words.
            let after = x + measure(draw, &word.text);
            let z = lift(WORD_Z);
            let corners = [
                [after, 1.0 - y, z],
                [after, -(y + h), z],
                [after + 1.0, -(y + h), z],
                [after + 1.0, 1.0 - y, z],
            ];
            draw.quad(WHITE, corners, [0.0, 0.0, 16.0, 16.0], 0xFF_FFFF);
            continue;
        }
        let (x, y) = if word.centred {
            let width = measure(draw, &word.text);
            (
                x + ((w - width) / 2.0).floor(),
                y + ((h - 8.0) / 2.0).floor(),
            )
        } else {
            (x, y)
        };
        let text = Text::literal(&word.text);
        let rgb = word.colour & 0xFF_FFFF;
        // The GUI's shadow: a quarter as bright, a pixel down and right.
        let shadow = (rgb & 0xFC_FCFC) >> 2;
        for (at, colour, l) in [
            ([x + 1.0, y + 1.0], shadow, SHADOW_Z),
            ([x, y], rgb, WORD_Z),
        ] {
            draw.push();
            draw.translate([at[0], -at[1], lift(l)]);
            draw.scale([1.0, -1.0, 1.0]);
            let _ = draw.text(&text, [0.0, 0.0], colour, true, None);
            draw.pop();
        }
    }
    draw.pop();
    draw.set_light(light);
}

// ---- Seen from outside ----

/// The players' phones held in a hand, drawn here with their screen (the
/// game's own is hidden: both in one place, nothing between them). The
/// screen is what their phone shows when the server said it, as the phone
/// in the hand draws it; a lit screen with the time otherwise.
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
        let (arms, time, stack, screen) = {
            let client = self.0.lock().unwrap_or_else(|e| e.into_inner());
            (
                client.phones_out(entity.id),
                client.time(),
                client.phone_stack(),
                client.other_screen(entity.id),
            )
        };
        for (left, _) in arms {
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
            if let Some(stack) = &stack {
                draw.item(stack, ItemDisplayContext::None, None, 0);
            }
            draw.translate([-0.5; 3]);
            match &screen {
                Some((shown, icons)) => glass(draw, shown, icons),
                None => lit_screen(draw, &time),
            }
            draw.pop();
        }
        Ok(())
    }
}

/// Someone else's phone: night blue, and the time.
fn lit_screen(draw: &mut dyn BlockEntityDrawContext, time: &str) {
    let [left, bottom, right, top, front] = GLASS;
    let light = draw.light();
    draw.set_light(BRIGHT);
    let z = (front + PICTURE_Z) / 16.0;
    let corners = [
        [left / 16.0, top / 16.0, z],
        [left / 16.0, bottom / 16.0, z],
        [right / 16.0, bottom / 16.0, z],
        [right / 16.0, top / 16.0, z],
    ];
    draw.quad(WHITE, corners, [0.0, 0.0, 16.0, 16.0], 0x23_3366);
    // The time, across the top of the glass.
    let wide = 30.0;
    let pixel = (right - left) / wide;
    draw.push();
    draw.translate([left / 16.0, (top - 2.0) / 16.0, (front + WORD_Z) / 16.0]);
    draw.scale([pixel / 16.0, -pixel / 16.0, pixel / 16.0]);
    let text = Text::literal(time);
    let width = draw.text_width(&text).unwrap_or(0.0);
    let _ = draw.text(&text, [(wide - width) / 2.0, 0.0], 0xFF_FFFF, true, None);
    draw.pop();
    draw.set_light(light);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn at(image: &Image, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * image.width + x) * 4) as usize;
        image.rgba[i..i + 4].try_into().unwrap()
    }

    fn widget(rect: Rect, paint: Paint) -> Widget {
        Widget {
            rect,
            paint,
            click: None,
        }
    }

    #[test]
    fn the_glass_keeps_the_screen_in_its_middle() {
        let screen = [100.0, 50.0, 50.0, 90.0];
        let widgets = [widget([100.0, 50.0, 50.0, 90.0], Paint::Fill(0xFFFF_0000))];
        let (image, shown) = paint(&widgets, screen);
        assert_eq!(shown.size, [50, 110]);
        assert_eq!([image.width, image.height], [50, 110]);
        // Black above, the red screen in the middle.
        assert_eq!(at(&image, 25, 2), [0, 0, 0, 255]);
        assert_eq!(at(&image, 25, 55), [255, 0, 0, 255]);
    }

    #[test]
    fn patches_paint_the_same_picture() {
        let mut canvas = Canvas::new(21, 13);
        canvas.gradient([0.0, 0.0, 21.0, 13.0], 0xFF10_2030, 0xFFA0_B0C0);
        canvas.fill([3.0, 2.0, 7.0, 6.0], 0xFFFF_0000);
        canvas.fill([8.0, 5.0, 7.0, 6.0], 0xFF00_FF00);
        let mut again = Canvas::new(21, 13);
        let mut area = 0;
        for Patch { rect, rgb } in patches(&canvas.image, 1) {
            let [x0, y0, x1, y1] = rect;
            area += (x1 - x0) * (y1 - y0);
            let [x, y] = [x0 as f32, y0 as f32];
            again.fill(
                [x, y, (x1 - x0) as f32, (y1 - y0) as f32],
                0xFF00_0000 | rgb,
            );
        }
        assert_eq!(area, 21 * 13);
        assert_eq!(again.image.rgba, canvas.image.rgba);
        // Larger pixels still cover it all, and no more.
        let covered: u32 = patches(&canvas.image, 4)
            .iter()
            .map(|p| (p.rect[2] - p.rect[0]) * (p.rect[3] - p.rect[1]))
            .sum();
        assert_eq!(covered, 21 * 13);
    }

    #[test]
    fn a_screen_full_of_detail_is_drawn_with_larger_pixels() {
        let widgets: Vec<Widget> = (0..102 * 224u32)
            .map(|i| {
                let at = [(i % 102) as f32, (i / 102) as f32, 1.0, 1.0];
                widget(at, Paint::Fill(0xFF00_0000 | (i * 7919)))
            })
            .collect();
        let shown = lay_out(&widgets, [0.0, 0.0, 102.0, 224.0]);
        assert!(shown.patches.len() > 2000 && shown.patches.len() <= MAX_PATCHES);
    }

    #[test]
    fn see_through_fills_blend_and_clips_cut() {
        let screen = [0.0, 0.0, 20.0, 44.0];
        let widgets = [
            widget([0.0, 0.0, 20.0, 44.0], Paint::Fill(0xFF00_0000 | 200)),
            widget([0.0, 0.0, 20.0, 44.0], Paint::Fill(0x80FF_FFFF)),
            widget([0.0, 0.0, 10.0, 10.0], Paint::Clip),
            widget([0.0, 0.0, 20.0, 20.0], Paint::Fill(0xFF00_FF00)),
            widget([0.0, 0.0, 0.0, 0.0], Paint::Unclip),
        ];
        let (image, _) = paint(&widgets, screen);
        let mid = at(&image, 15, 20);
        assert!(mid[0] > 120 && mid[0] < 135 && mid[2] > 220, "{mid:?}");
        assert_eq!(at(&image, 5, 5), [0, 255, 0, 255]);
        assert_ne!(at(&image, 15, 5), [0, 255, 0, 255]);
    }

    #[test]
    fn words_under_a_later_shape_are_hidden() {
        let screen = [0.0, 0.0, 40.0, 88.0];
        let text = |t: &str| Paint::Text {
            text: t.into(),
            color: 0xFFFF_FFFF,
            centred: false,
        };
        let widgets = [
            widget([2.0, 10.0, 30.0, 9.0], text("dessous")),
            widget([2.0, 40.0, 30.0, 9.0], text("à côté")),
            widget([0.0, 5.0, 40.0, 20.0], Paint::Fill(0xFF20_2020)),
            widget([2.0, 12.0, 30.0, 9.0], text("dessus")),
        ];
        let shown = lay_out(&widgets, screen);
        let words: Vec<&str> = shown.words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(words, ["à côté", "dessus"]);
    }

    #[test]
    fn an_arrow_is_painted_where_it_points() {
        let mut canvas = Canvas::new(20, 20);
        canvas.quad(arrow([10.0, 10.0], 8.0, 0.0), 0xFFFF_FFFF);
        // The point up, the notch below the middle left empty.
        assert_eq!(at(&canvas.image, 10, 4), [255, 255, 255, 255]);
        assert_eq!(at(&canvas.image, 10, 15), [0, 0, 0, 255]);
        assert_eq!(at(&canvas.image, 7, 10), [255, 255, 255, 255]);
    }
}
