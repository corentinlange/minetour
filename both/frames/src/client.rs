//! A player's side: draws the displays, keeps what they show in the mod's
//! textures ([`crate::slots`]), asks the server for still pictures, tells
//! it which videos it shows, and runs the menus ([`crate::editor`]).

use crate::body::{self, Corners, Held, Part, Person, Placed, Skin, Solid};
use crate::display::{Display, Kind, MAX_DISTANCE, MediaKind, Settings};
use crate::editor::{self, Editor};
use crate::facing::{Dir, Facing};
use crate::geometry::{self, FRAME_DEPTH, FRAME_EDGE, Mount, TV_DEPTH, TV_EDGE};
use crate::light::{self, Beam};
use crate::picture::{self, Image};
use crate::projection::{self, Rect};
use crate::proto::{self, Open, Piece, State};
use crate::slots::{self, Candidate, Class, SLOTS};
use mod_api::{
    BlockEntityDrawContext, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent, BlockState,
    ClientHost, CubeFace, DynamicTextureError, EntityRef, Hand, HumanoidPart, Identifier, LevelRef,
    MobRender, PackType, PayloadBytes, PayloadId, PosedParts, Text, WorldDepth, WorldDrawContext,
    WorldQuad,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Sky and block light both at 15, as `BlockEntityDrawContext::light` packs them.
const FULL_BRIGHT: u32 = 0xF0 | 0xF0 << 8;
const WHITE: &str = "frames:block/white";
const WOOD: &str = "frames:block/frame_wood";
const BACK: &str = "frames:block/frame_back";
const CASE: &str = "frames:block/tv_case";
/// Still pictures kept decoded, at most.
const PICTURES: usize = 24;
/// The most pieces a picture comes in.
const MAX_PIECES: u16 = 32;
/// A beam not drawn for this long is gone: its projector is out of sight,
/// off or broken.
const BEAM_KEPT: Duration = Duration::from_millis(300);
/// A projector looks for its wall again this often, and at once when it
/// is turned, moved or zoomed.
const RECAST: Duration = Duration::from_millis(500);
/// How a person was last drawn counts for their shadow this long.
const DRAWN_KEPT: Duration = Duration::from_millis(250);
/// The people a beam casts shadows of, at most.
const PEOPLE: usize = 12;
/// Someone not in a beam for this long is no longer followed walking.
const WALK_KEPT: Duration = Duration::from_secs(1);

/// Property `key` of a block state as the game writes it:
/// `frames:tv[facing=east,mount=wall]` has `wall` for `mount`.
fn property<'a>(state: &'a str, key: &str) -> Option<&'a str> {
    let (_, properties) = state.split_once('[')?;
    properties
        .trim_end_matches(']')
        .split(',')
        .filter_map(|p| p.split_once('='))
        .find_map(|(k, v)| (k == key).then_some(v))
}

fn facing_of(host: &dyn ClientHost, state: BlockState) -> (Facing, Mount) {
    let state = host.block_state_string(state).unwrap_or_default();
    let dir = |key| property(&state, key).and_then(Dir::parse);
    let facing = Facing::new(
        dir("facing").unwrap_or(Dir::North),
        dir("top").unwrap_or(Dir::North),
    );
    (
        facing,
        Mount::parse(property(&state, "mount").unwrap_or_default()),
    )
}

/// What a slot holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Content {
    Picture(u64),
    /// The frames of the video `media`.
    Video(u64),
}

#[derive(Clone, Copy, Debug, Default)]
struct Slot {
    usable: bool,
    /// What it holds now, and in what size.
    shows: Option<(Content, [u32; 2])>,
}

/// Where a projector's picture lies, as this game found it: how far ahead
/// of its front its wall is, and the parts of the picture on blocks there.
#[derive(Clone, Debug, PartialEq)]
pub struct Wall {
    pub depth: f32,
    pub pieces: Vec<Rect>,
}

/// A projector's wall, and what it was found for: the projector's way, its
/// picture's shift, zoom, shape and turn.
struct Cast {
    key: (Facing, [i16; 3], u16, [u16; 2], u8),
    at: Instant,
    wall: Option<Wall>,
}

/// A person as the game last drew them.
struct Drawn {
    parts: [Part; 6],
    /// Which outer layers of their skin show.
    outer: [bool; 6],
    yaw: f32,
    scale: f32,
    at: Instant,
}

/// How someone walks, followed tick by tick as the game follows it, for
/// their shadow when the game doesn't draw them: this window's own player
/// in the first person.
#[derive(Default)]
struct Walk {
    last: Option<[f64; 3]>,
    speed: f32,
    phase: f32,
    /// Which way their body faces, in degrees, trailing their look.
    body: Option<f32>,
    asked: Option<Instant>,
}

/// A display drawn lately: what it wants and how large it looks.
struct Shown {
    content: Option<Content>,
    centre: [f64; 3],
    side: f32,
    at: Instant,
}

#[derive(Default)]
pub struct Client {
    to_open: Option<Open>,
    editor: Option<Editor>,
    ticks: u64,
    shown: HashMap<[i32; 3], Shown>,
    slots: Vec<Slot>,
    held: HashMap<[i32; 3], usize>,
    pictures: HashMap<u64, (Image, Instant)>,
    pieces: HashMap<u64, Vec<Option<Vec<u8>>>>,
    asked: HashMap<u64, Instant>,
    /// The latest frame each video sent, not shown yet.
    frames: HashMap<[i32; 3], Vec<u8>>,
    watched: Vec<([i32; 3], u8)>,
    watched_at: Option<Instant>,
    /// The beams of the lit projectors drawn lately.
    beams: HashMap<[i32; 3], (Beam, Instant)>,
    /// Where the projectors' pictures lie.
    casts: HashMap<[i32; 3], Cast>,
    /// The people drawn lately, while a beam is lit: their shadows' shape.
    drawn: HashMap<u32, Drawn>,
    /// The people in a beam lately, walking.
    walks: HashMap<u32, Walk>,
    /// The boxes of the instruments' models worn on the chest, by model;
    /// None for one not found.
    models: HashMap<&'static str, Option<Arc<Vec<Corners>>>>,
}

impl Client {
    pub fn received(&mut self, open: Open) {
        self.to_open = Some(open);
    }

    pub fn state(&mut self, state: State) {
        if let Some(editor) = &mut self.editor {
            editor.state(state);
        }
    }

    /// The lit projectors' beams, and the shadows of those who stand in
    /// them, over the world (after its translucent blocks).
    pub fn draw_light(&mut self, host: &dyn ClientHost, draw: &mut dyn WorldDrawContext) {
        self.beams.retain(|_, (_, at)| at.elapsed() < BEAM_KEPT);
        self.drawn.retain(|_, d| d.at.elapsed() < DRAWN_KEPT);
        if self.beams.is_empty() {
            return;
        }
        let level = local_level(host);
        let mut quads = Vec::new();
        let beams: Vec<Beam> = self.beams.values().map(|(b, _)| b.clone()).collect();
        for beam in &beams {
            for (side, colour) in beam.sides() {
                quads.push(WorldQuad::new(side, colour, WorldDepth::Tested));
            }
            if beam.wall.is_none() {
                continue;
            }
            let (min, max) = beam.bounds();
            let inside = level.and_then(|level| level.entities_in(host, min, max));
            let mut solids: Vec<Solid> = Vec::new();
            for entity in inside.unwrap_or_default().into_iter().take(PEOPLE) {
                solids.extend(self.solids(host, entity));
            }
            for (shadow, colour) in beam.shadow(&solids) {
                quads.push(WorldQuad::new(shadow, colour, WorldDepth::Tested));
            }
        }
        if let Err(e) = draw.quads(&quads) {
            log::debug!("frames: drawing the projectors' light: {e:?}");
        }
    }

    /// A living thing was drawn: a person's parts are kept, while a beam
    /// is lit, for the shape of their shadow.
    pub fn living_drawn(&mut self, entity: &MobRender<'_>, parts: Option<&PosedParts>) {
        if self.beams.is_empty() {
            return;
        }
        let Some(parts) = parts else {
            return;
        };
        let order = [
            HumanoidPart::Head,
            HumanoidPart::Body,
            HumanoidPart::RightArm,
            HumanoidPart::LeftArm,
            HumanoidPart::RightLeg,
            HumanoidPart::LeftLeg,
        ];
        let layers = [
            HumanoidPart::Hat,
            HumanoidPart::Jacket,
            HumanoidPart::RightSleeve,
            HumanoidPart::LeftSleeve,
            HumanoidPart::RightPants,
            HumanoidPart::LeftPants,
        ];
        let mut posed = [Part::default(); 6];
        let mut outer = [false; 6];
        for i in 0..6 {
            let Some(p) = parts.get(order[i]) else {
                return;
            };
            // A part hidden for a mod to draw it (the animations mod) hides
            // its layer with it: the layer counts as shown.
            let layer = parts.get(layers[i]).map(|l| l.visible);
            outer[i] = layer == Some(true) || (layer.is_some() && !p.visible);
            let p = p.pose;
            posed[i] = Part {
                at: [p.x, p.y, p.z],
                turn: [p.x_rot, p.y_rot, p.z_rot],
            };
        }
        let scale = body::PLAYER_SCALE * if entity.baby { 0.5 } else { 1.0 };
        let drawn = Drawn {
            parts: posed,
            outer,
            yaw: entity.body_yaw,
            scale,
            at: Instant::now(),
        };
        self.drawn.insert(entity.id, drawn);
    }

    /// The boxes `entity` casts a shadow with: a person's parts and what
    /// they hold, posed as they were last drawn, or standing, walking, when
    /// they weren't (this window's player in the first person); anything
    /// else, its box.
    fn solids(&mut self, host: &dyn ClientHost, entity: EntityRef) -> Vec<Solid> {
        let Some([low, high]) = entity.bounding_box(host) else {
            return Vec::new();
        };
        if low == high {
            return Vec::new();
        }
        let id = entity.id();
        let player = entity
            .kind(host)
            .is_some_and(|k| k.id(host) == "minecraft:player");
        let (width, height) = ((high[0] - low[0]).max(high[2] - low[2]), high[1] - low[1]);
        let upright = width <= 0.8 && height >= 2.4 * width;
        let mut outer = [true; 6];
        let placed = animated(host, id);
        let (parts, yaw, scale) = match (&placed, self.drawn.get(&id)) {
            (Some(_), drawn) => {
                outer = drawn.map_or(outer, |d| d.outer);
                (body::rest([0.0; 2], false), 0.0, body::PLAYER_SCALE)
            }
            (None, Some(d)) => {
                outer = d.outer;
                (d.parts, d.yaw, d.scale)
            }
            (None, None) if player || upright => {
                // A client knows no player's body yaw (`entity_body_yaw` is
                // None for them): it follows their look, as the game turns it.
                let [look, pitch] = entity.rotation(host).unwrap_or_default();
                let walk = self.walks.entry(id).or_default();
                walk.asked = Some(Instant::now());
                let yaw = entity.body_yaw(host).or(walk.body).unwrap_or(look);
                let turn = (entity.head_yaw(host).unwrap_or(look) - yaw + 180.0).rem_euclid(360.0);
                let head = [pitch.to_radians(), (turn - 180.0).to_radians()];
                let crouching = entity.is_crouching(host) == Some(true);
                let mut parts = body::rest(head, crouching);
                body::walking(&mut parts, walk.phase, walk.speed);
                (parts, yaw, body::PLAYER_SCALE)
            }
            (None, None) => return vec![box_corners(low, high)],
        };
        let skin = host.player_skin(entity);
        let living = host.living(entity);
        let mut held = Vec::new();
        for hand in [Hand::Main, Hand::Off] {
            let Some(stack) = living.and_then(|l| l.hand_item(host, hand)) else {
                continue;
            };
            let item = stack.item().id(host);
            let main = hand == Hand::Main;
            let worn = body::worn_model(&item, main).and_then(|m| self.model(host, m));
            held.push(worn.map_or_else(|| body::in_hand(&item, main), Held::Worn));
        }
        let person = Person {
            feet: [(low[0] + high[0]) / 2.0, low[1], (low[2] + high[2]) / 2.0],
            yaw,
            scale,
            parts,
            skin: Skin {
                slim: skin.as_ref().is_some_and(|s| s.slim),
                outer,
                cape: skin.is_some_and(|s| s.cape.is_some()),
            },
            held,
            placed,
        };
        person.solids()
    }

    /// The boxes of the model `model`, from the game's resources, read once.
    fn model(&mut self, host: &dyn ClientHost, model: &'static str) -> Option<Arc<Vec<Corners>>> {
        self.models
            .entry(model)
            .or_insert_with(|| {
                let id = Identifier::parse(model).ok()?;
                let bytes = host.resource(PackType::ClientResources, &id)?;
                let boxes = body::model_boxes(std::str::from_utf8(&bytes).ok()?);
                if boxes.is_empty() {
                    log::warn!("frames: no boxes in {model}");
                    return None;
                }
                Some(Arc::new(boxes))
            })
            .clone()
    }

    /// A tick: how far each person in a beam walked, as the game's
    /// `WalkAnimationState` counts it, and where their body turned.
    fn walk(&mut self, host: &dyn ClientHost) {
        self.walks
            .retain(|_, w| w.asked.is_some_and(|t| t.elapsed() < WALK_KEPT));
        for (id, walk) in &mut self.walks {
            let entity = host.entity(*id);
            let at = entity.and_then(|e| e.position(host));
            let moved = match (walk.last, at) {
                (Some(a), Some(b)) => ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt(),
                _ => 0.0,
            };
            walk.last = at;
            let to = (moved as f32 * 4.0).min(1.0);
            walk.speed += (to - walk.speed) * 0.4;
            walk.phase += walk.speed;
            if let Some([look, _]) = entity.and_then(|e| e.rotation(host)) {
                let body = walk.body.unwrap_or(look);
                walk.body = Some(body::body_follows(body, look, walk.speed > 0.1));
            }
        }
    }

    /// Where the picture of the projector at `pos` lies, found again when
    /// due; None with no wall ahead.
    fn wall(
        &mut self,
        host: &dyn ClientHost,
        pos: [i32; 3],
        facing: Facing,
        display: &Display,
    ) -> Option<Wall> {
        let s = &display.settings;
        let key = (facing, s.offset, s.size, display.media.size, s.rotation);
        if let Some(cast) = self.casts.get(&pos)
            && cast.key == key
            && cast.at.elapsed() < RECAST
        {
            return cast.wall.clone();
        }
        let wall = find_wall(host, pos, facing, display);
        let cast = Cast {
            key,
            at: Instant::now(),
            wall: wall.clone(),
        };
        self.casts.insert(pos, cast);
        wall
    }

    pub fn found(&mut self, found: proto::Found) {
        if let Some(editor) = &mut self.editor {
            editor.found(found);
        }
    }

    pub fn piece(&mut self, piece: Piece) {
        if piece.count > MAX_PIECES || !self.asked.contains_key(&piece.media) {
            return;
        }
        let pieces = self
            .pieces
            .entry(piece.media)
            .or_insert_with(|| vec![None; usize::from(piece.count)]);
        if pieces.len() != usize::from(piece.count) {
            *pieces = vec![None; usize::from(piece.count)];
        }
        pieces[usize::from(piece.index)] = Some(piece.bytes);
        if pieces.iter().any(Option::is_none) {
            return;
        }
        let bytes: Vec<u8> = pieces.drain(..).flatten().flatten().collect();
        self.pieces.remove(&piece.media);
        let Some(image) = picture::unpack(&bytes) else {
            log::warn!("frames: picture {:x} unreadable", piece.media);
            return;
        };
        self.pictures.insert(piece.media, (image, Instant::now()));
        while self.pictures.len() > PICTURES {
            let oldest = self
                .pictures
                .iter()
                .min_by_key(|(_, (_, t))| *t)
                .map(|(id, _)| *id);
            if let Some(id) = oldest {
                self.pictures.remove(&id);
            }
        }
    }

    pub fn frame(&mut self, frame: proto::Frame) {
        if self.held.contains_key(&frame.pos) {
            self.frames.insert(frame.pos, frame.bytes);
        }
    }

    pub fn disconnected(&mut self) {
        *self = Client::default();
    }

    pub fn editor(&mut self) -> Option<&mut Editor> {
        self.editor.as_mut()
    }

    pub fn tick(&mut self, host: &mut dyn ClientHost) {
        self.ticks += 1;
        self.casts
            .retain(|_, c| c.at.elapsed() < Duration::from_secs(10));
        self.walk(host);
        self.run_editor(host);
        let Some(camera) = host.camera() else {
            return;
        };
        if self.slots.is_empty() && self.ticks % 20 == 1 {
            self.make_slots(host);
        }
        if self.slots.is_empty() {
            return;
        }
        if self.ticks.is_multiple_of(5) {
            self.assign(camera.position);
        }
        self.upload(host);
        let watched = self.watched_now();
        let due = self
            .watched_at
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(3));
        if watched != self.watched || (due && !watched.is_empty()) {
            let watch = proto::Watch {
                displays: watched.clone(),
            };
            send(host, proto::WATCH, watch.write());
            self.watched = watched;
            self.watched_at = Some(Instant::now());
        }
    }

    fn run_editor(&mut self, host: &mut dyn ClientHost) {
        if let Some(open) = self.to_open.take()
            && host.mod_screen_open(editor::ID)
        {
            self.editor = Some(Editor::new(open));
        }
        let Some(editor) = &mut self.editor else {
            return;
        };
        for (id, bytes) in editor.outbox.drain(..) {
            send(host, id, bytes);
        }
        if !editor.done && host.mod_screen() == Some(editor::ID) {
            return;
        }
        if editor.done {
            host.mod_screen_close(editor::ID);
        }
        self.editor = None;
    }

    /// The mod's textures, made once, each in its largest size. A slot the
    /// game finds no room for is left out.
    fn make_slots(&mut self, host: &mut dyn ClientHost) {
        let mut slots = Vec::new();
        for (i, class) in SLOTS.iter().enumerate() {
            let [w, h] = class.size();
            let blank = Image::blank(w, h);
            let Ok(id) = Identifier::parse(&slots::texture(i)) else {
                return;
            };
            let made = match host.create_dynamic_texture(&id, w, h, &blank.rgba) {
                // Made in an earlier session: the game keeps them.
                Err(DynamicTextureError::NameTaken) => {
                    host.update_dynamic_texture(&id, w, h, &blank.rgba)
                }
                other => other,
            };
            match made {
                Ok(()) => slots.push(Slot {
                    usable: true,
                    shows: None,
                }),
                // No atlas yet: tried again later.
                Err(DynamicTextureError::Unavailable) => return,
                Err(e) => {
                    log::warn!("frames: texture {i} ({w} x {h}): {e:?}");
                    slots.push(Slot::default());
                }
            }
        }
        self.slots = slots;
    }

    /// Which display has which slot, the largest on screen first.
    fn assign(&mut self, camera: [f64; 3]) {
        self.shown
            .retain(|_, s| s.at.elapsed() < Duration::from_secs(2));
        let candidates: Vec<Candidate<[i32; 3]>> = self
            .shown
            .iter()
            .filter(|(_, s)| s.content.is_some() && s.at.elapsed() < Duration::from_secs(1))
            .map(|(pos, s)| {
                let d = (0..3)
                    .map(|i| (s.centre[i] - camera[i]).powi(2))
                    .sum::<f64>()
                    .sqrt()
                    .max(1.0);
                Candidate {
                    key: *pos,
                    apparent: s.side / d as f32,
                }
            })
            .collect();
        let usable: Vec<bool> = self.slots.iter().map(|s| s.usable).collect();
        let given = slots::assign(&candidates, &self.held, &usable);
        for (pos, i) in &given {
            if self.held.get(pos) != Some(i) {
                self.slots[*i].shows = None;
            }
        }
        self.held = given;
        self.frames.retain(|pos, _| self.held.contains_key(pos));
    }

    /// What each slot should show, put in it when it came.
    fn upload(&mut self, host: &mut dyn ClientHost) {
        let held: Vec<([i32; 3], usize)> = self.held.iter().map(|(p, i)| (*p, *i)).collect();
        for (pos, i) in held {
            let Some(want) = self.shown.get(&pos).and_then(|s| s.content) else {
                continue;
            };
            let class = SLOTS[i];
            let image = match want {
                Content::Picture(id) => {
                    if self.slots[i].shows.map(|(c, _)| c) == Some(want) {
                        continue;
                    }
                    match self.pictures.get_mut(&id) {
                        Some((image, used)) => {
                            *used = Instant::now();
                            image.clone()
                        }
                        None => {
                            self.ask(host, pos, id);
                            continue;
                        }
                    }
                }
                Content::Video(_) => {
                    let Some(bytes) = self.frames.remove(&pos) else {
                        continue;
                    };
                    let Some(image) = picture::decode_frame(&bytes) else {
                        continue;
                    };
                    image
                }
            };
            let image = fitted(image, class);
            let Ok(id) = Identifier::parse(&slots::texture(i)) else {
                continue;
            };
            match host.update_dynamic_texture(&id, image.width, image.height, &image.rgba) {
                Ok(()) => self.slots[i].shows = Some((want, [image.width, image.height])),
                Err(e) => log::debug!("frames: texture {i}: {e:?}"),
            }
        }
    }

    /// Asks the server for a still picture, again after 10 seconds.
    fn ask(&mut self, host: &mut dyn ClientHost, pos: [i32; 3], media: u64) {
        if self
            .asked
            .get(&media)
            .is_some_and(|t| t.elapsed() < Duration::from_secs(10))
        {
            return;
        }
        self.asked.insert(media, Instant::now());
        self.pieces.remove(&media);
        send(host, proto::WANT, proto::Want { pos, media }.write());
    }

    /// The videos shown now, each with the size of its slot.
    fn watched_now(&self) -> Vec<([i32; 3], u8)> {
        let mut list: Vec<([i32; 3], u8)> = self
            .held
            .iter()
            .filter(|(pos, _)| {
                let content = self.shown.get(*pos).and_then(|s| s.content);
                matches!(content, Some(Content::Video(_)))
            })
            .map(|(pos, i)| (*pos, SLOTS[*i].level()))
            .collect();
        list.sort();
        list.truncate(proto::MAX_WATCHED);
        list
    }

    /// A display is drawn: noted, and the texture to draw it with, if
    /// its slot holds what it shows (with that picture's size).
    fn shows(&mut self, pos: [i32; 3], shown: Shown) -> Option<(String, [u32; 2])> {
        let want = shown.content;
        self.shown.insert(pos, shown);
        let i = *self.held.get(&pos)?;
        let (content, size) = self.slots.get(i)?.shows?;
        (Some(content) == want).then(|| (slots::texture(i), size))
    }
}

/// `image` made small enough for a slot of `class`.
fn fitted(image: Image, class: Class) -> Image {
    let [w, h] = picture::within([image.width, image.height], class.size());
    if [w, h] == [image.width, image.height] {
        image
    } else {
        picture::scale(&image, w, h)
    }
}

/// The parts the animations mod drew `id` with at its last frame, in the
/// world, this window's own player in the first person too (slim arms and
/// bent elbows and knees as drawn); None without the mod, or for someone it
/// didn't draw: the game's own pose is used then.
#[cfg_attr(not(feature = "animations"), allow(unused_variables))]
fn animated(host: &dyn ClientHost, id: u32) -> Option<[Placed; 6]> {
    // Only set where the mod can be there: the plain build never changes it.
    #[allow(unused_mut)]
    let mut found = None;
    mod_api::if_installed!(host, animations, {
        found = animations::drawn_parts(id).map(|drawn| {
            drawn.parts.map(|p| Placed {
                from: p.from,
                size: p.size,
                bend: p.bend,
                joint: p.joint,
                to_world: p.to_world,
            })
        });
    });
    found
}

/// The level the player is in.
fn local_level(host: &dyn ClientHost) -> Option<LevelRef> {
    let dimension = host.local_player()?.dimension(host)?;
    host.level(&dimension.to_string())
}

/// A box's eight corners.
fn box_corners(low: [f64; 3], high: [f64; 3]) -> Solid {
    std::array::from_fn(|i| [0, 1, 2].map(|k| if i & (1 << k) == 0 { low[k] } else { high[k] }))
}

/// The way `v` of a drawing facing south, turned as `facing` says, as floats.
fn way(facing: Facing, v: [i32; 3]) -> [f64; 3] {
    facing.way(v).map(f64::from)
}

/// Point `p` of a drawing of the display at `pos` (facing south), in the
/// world.
fn in_world(pos: [i32; 3], facing: Facing, p: [f32; 3]) -> [f64; 3] {
    let p = facing.apply(p);
    [0, 1, 2].map(|i| f64::from(pos[i]) + f64::from(p[i]))
}

/// Where the middle of a projector's beam starts: its lens, moved as its
/// picture is on its wall (right, as seen from it, and up).
fn beam_start(display: &Display) -> [f32; 3] {
    let [x, y, _] = display.settings.offset.map(|o| f32::from(o) / 16.0);
    [0.5 - x, 0.5 + y, 1.0]
}

/// Where the picture of the projector at `pos` lies: on the first block
/// the middle of its beam meets, on the blocks flush with that one's face.
/// None with no block within reach (or none the game holds).
fn find_wall(
    host: &dyn ClientHost,
    pos: [i32; 3],
    facing: Facing,
    display: &Display,
) -> Option<Wall> {
    let level = local_level(host)?;
    let ahead = facing.way([0, 0, 1]);
    let (right, up) = (facing.way([-1, 0, 0]), facing.way([0, 1, 0]));
    let from = in_world(pos, facing, beam_start(display));
    let range = f64::from(MAX_DISTANCE);
    let boxes = level.collision_boxes(host, projection::line_box(from, ahead, range))?;
    let depth = projection::first_wall(&boxes, from, ahead, range)?;
    let size = display.projected(depth as f32).map(f64::from);
    let centre = [0, 1, 2].map(|i| from[i] + f64::from(ahead[i]) * depth);
    let behind = projection::wall_box(centre, right, up, ahead, size);
    let pieces = match level.collision_boxes(host, behind) {
        Some(boxes) => {
            let faces: Vec<Rect> = boxes
                .iter()
                .map(|b| projection::face(b, centre, right, up))
                .collect();
            projection::pieces(&faces, size)
        }
        // Not known: the picture whole.
        None => vec![[-size[0] / 2.0, -size[1] / 2.0, size[0] / 2.0, size[1] / 2.0]],
    };
    Some(Wall {
        depth: depth as f32,
        pieces,
    })
}

/// A lit projector's beam: to its picture on its wall, or fading out.
fn beam_of(pos: [i32; 3], facing: Facing, display: &Display, wall: Option<&Wall>) -> Beam {
    let (depth, pieces) = match wall {
        Some(w) => (w.depth, Some(w.pieces.clone())),
        None => (light::FADE as f32, None),
    };
    let place = geometry::place_at(display, Mount::Stand, depth);
    Beam {
        lens: in_world(pos, facing, [0.5, 0.5, 1.0]),
        centre: in_world(pos, facing, place.centre),
        right: way(facing, [-1, 0, 0]),
        up: way(facing, [0, 1, 0]),
        size: place.size.map(f64::from),
        wall: pieces,
    }
}

fn send(host: &mut dyn ClientHost, id: &str, bytes: Vec<u8>) {
    if let Err(e) = host.send_payload_to_server(&PayloadId(id.into()), PayloadBytes(bytes)) {
        log::debug!("frames: sending {id}: {e:?}");
    }
}

/// What a display shows, as its slot should hold it.
fn content_of(display: &Display) -> Option<Content> {
    let media = &display.media;
    match media.kind {
        MediaKind::Picture => Some(Content::Picture(media.id)),
        MediaKind::Video => Some(Content::Video(media.id)),
        MediaKind::None => None,
    }
}

/// Draws a display: its frame or case, and its picture, or what it says
/// instead.
pub fn submit(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(kind) = Kind::of_block(event.block) else {
        return;
    };
    let display = Display::read(&event.entity.nbt, kind);
    let (facing, mount) = facing_of(host, event.state);
    // A projector's picture lies on the wall this game found, and only on
    // the blocks there; with none, there is only its beam.
    let (place, pieces) = if kind == Kind::Projector {
        if display.settings.url.is_empty() {
            return;
        }
        let wall = crate::client().wall(host, event.pos, facing, &display);
        let state = host.block_state_string(event.state).unwrap_or_default();
        if property(&state, "lit") == Some("true") {
            let beam = beam_of(event.pos, facing, &display, wall.as_ref());
            crate::client()
                .beams
                .insert(event.pos, (beam, Instant::now()));
        }
        let Some(wall) = wall else {
            return;
        };
        let place = geometry::place_at(&display, mount, wall.depth);
        (place, Some(wall.pieces))
    } else {
        (geometry::place(&display, mount), None)
    };
    let centre = facing.apply(place.centre);
    let shown = Shown {
        content: content_of(&display),
        centre: [0, 1, 2].map(|i| f64::from(event.pos[i]) + f64::from(centre[i])),
        side: place.size[0].max(place.size[1]),
        at: Instant::now(),
    };
    let texture = crate::client().shows(event.pos, shown);
    let draw = &mut *event.draw;
    draw.push();
    let (yaw, pitch) = facing.turns();
    if yaw != 0.0 {
        draw.rotate_about([0.0, 1.0, 0.0], yaw, [0.5; 3]);
    }
    if pitch != 0.0 {
        draw.rotate_about([1.0, 0.0, 0.0], pitch, [0.5; 3]);
    }
    // From here, the picture's centre is at 0, its right +x, its top +y,
    // its front +z.
    draw.translate(place.centre);
    if kind == Kind::Projector {
        draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
    }
    let [w, h] = place.size;
    match kind {
        Kind::Frame => draw_frame(draw, w, h),
        Kind::Tv => draw_case(draw, w, h),
        Kind::Projector => {}
    }
    if display.settings.lit {
        draw.set_light(FULL_BRIGHT);
    }
    let grey = u32::from(display.settings.brightness.min(100)) * 255 / 100;
    let tint = grey << 16 | grey << 8 | grey;
    match texture {
        Some((name, size)) => {
            let s = &display.settings;
            let [fw, fh] = geometry::fit([w, h], size, s.rotation);
            let whole = [[-fw / 2.0, -fh / 2.0, fw / 2.0, fh / 2.0]];
            let pieces: Vec<[f32; 4]> = match &pieces {
                Some(pieces) => pieces.iter().map(|r| r.map(|n| n as f32)).collect(),
                None => whole.to_vec(),
            };
            if let Ok(id) = Identifier::parse(&name) {
                let picture = host.render_assets().entity_cutout(&id);
                for (corners, [u0, v0, u1, v1]) in picture_pieces([fw, fh], s, &pieces) {
                    let uv = [[u0, v0], [u0, v1], [u1, v1], [u1, v0]];
                    draw.textured_quad(picture, corners, uv, tint);
                }
            }
        }
        None => {
            let empty = display.settings.url.is_empty();
            let background = match kind {
                // A blank canvas, waiting for its picture.
                Kind::Frame if empty => Some(0xD8_CFB8),
                Kind::Projector => None,
                _ => Some(0x0C_0D10),
            };
            if let Some(rgb) = background {
                draw.quad(WHITE, rect(w, h, 0.0), [4.0, 4.0, 12.0, 12.0], rgb);
            }
            let line = match display.media.status.as_str() {
                "" if empty => "",
                "" if display.paused && display.media.kind == MediaKind::Video => "En pause",
                "" => "Chargement…",
                status => status,
            };
            if !line.is_empty() {
                label(draw, line, w);
            }
        }
    }
    draw.pop();
}

/// A rectangle `w` by `h` at the centre, at depth `z`, in a quad's order.
fn rect(w: f32, h: f32, z: f32) -> [[f32; 3]; 4] {
    let (x, y) = (w / 2.0, h / 2.0);
    [[-x, y, z], [-x, -y, z], [x, -y, z], [x, y, z]]
}

/// The quads that draw the parts `pieces` (left, bottom, right, top) of a
/// picture `size` large at the centre, turned and mirrored as `s` says:
/// each its corners and the part of the texture it shows.
fn picture_pieces(
    size: [f32; 2],
    s: &Settings,
    pieces: &[[f32; 4]],
) -> Vec<([[f32; 3]; 4], [f32; 4])> {
    let [w, h] = size.map(|n| n / 2.0);
    let corners = |r: [f32; 4]| {
        let quad = [
            [r[0], r[3], 0.0],
            [r[0], r[1], 0.0],
            [r[2], r[1], 0.0],
            [r[2], r[3], 0.0],
        ];
        geometry::turned(quad, s.rotation)
    };
    // The texture's top left is at the first corner of the whole picture,
    // its left side down to the second, its top to the fourth.
    let whole = corners([-w, -h, w, h]);
    let texel = |p: [f32; 3]| {
        let along = |to: [f32; 3]| {
            let d = [to[0] - whole[0][0], to[1] - whole[0][1]];
            let v = [p[0] - whole[0][0], p[1] - whole[0][1]];
            (v[0] * d[0] + v[1] * d[1]) / (d[0] * d[0] + d[1] * d[1])
        };
        let u = along(whole[3]);
        let u = if s.mirror { 1.0 - u } else { u };
        [u, along(whole[1])]
    };
    let mut out = Vec::new();
    for r in pieces {
        let r = [r[0].max(-w), r[1].max(-h), r[2].min(w), r[3].min(h)];
        if r[0] >= r[2] || r[1] >= r[3] {
            continue;
        }
        let quad = corners(r);
        let ([u0, v0], [u1, v1]) = (texel(quad[0]), texel(quad[2]));
        out.push((quad, [u0, v0, u1, v1]));
    }
    out
}

/// A line of text across the middle of a picture `width` wide.
fn label(draw: &mut dyn BlockEntityDrawContext, line: &str, width: f32) {
    let text = Text::literal(line);
    let line_width = draw.text_width(&text).unwrap_or(0.0).max(1.0);
    // Its width at most 90% of the picture's, its height at most a fifth of a block.
    let scale = (width * 0.9 / line_width).min(0.2 / 9.0);
    draw.push();
    draw.translate([-line_width * scale / 2.0, 4.5 * scale, 0.003]);
    draw.scale([scale, -scale, scale]);
    let _ = draw.text(&text, [0.0, 0.0], 0xE0_E0E0, false, None);
    draw.pop();
}

/// A box, in blocks, drawn with `sprite` on every face.
fn cube(draw: &mut dyn BlockEntityDrawContext, from: [f32; 3], to: [f32; 3], sprite: &str) {
    // The box's own coordinates would leave the sprite: its corner isn't at 0.
    let face = Some(CubeFace::new(sprite).with_uv([0.0, 0.0, 16.0, 16.0]));
    draw.cube(
        from.map(|n| n * 16.0),
        to.map(|n| n * 16.0),
        [face; 6],
        0xFF_FFFF,
    );
}

/// A frame's board behind the picture and its wooden edge.
fn draw_frame(draw: &mut dyn BlockEntityDrawContext, w: f32, h: f32) {
    let (x, y, e) = (w / 2.0, h / 2.0, FRAME_EDGE);
    let (back, front) = (-FRAME_DEPTH, 0.5 / 16.0);
    cube(draw, [-x, -y, back], [x, y, -0.002], BACK);
    cube(draw, [-x - e, y, back], [x + e, y + e, front], WOOD);
    cube(draw, [-x - e, -y - e, back], [x + e, -y, front], WOOD);
    cube(draw, [-x - e, -y, back], [-x, y, front], WOOD);
    cube(draw, [x, -y, back], [x + e, y, front], WOOD);
}

/// A television's case around the picture.
fn draw_case(draw: &mut dyn BlockEntityDrawContext, w: f32, h: f32) {
    let (x, y) = (w / 2.0 + TV_EDGE, h / 2.0 + TV_EDGE);
    cube(draw, [-x, -y, -TV_DEPTH], [x, y, -0.002], CASE);
    let (x, y) = (w / 2.0, h / 2.0);
    // The bezel, a little in front of the screen's glass.
    let t = TV_EDGE;
    cube(draw, [-x - t, y, -0.002], [x + t, y + t, 0.004], CASE);
    cube(draw, [-x - t, -y - t, -0.002], [x + t, -y, 0.004], CASE);
    cube(draw, [-x - t, -y, -0.002], [-x, y, 0.004], CASE);
    cube(draw, [x, -y, -0.002], [x + t, y, 0.004], CASE);
}

/// The whole picture counts for culling, not only its block.
pub fn bounds(host: &dyn ClientHost, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
    let Some(kind) = Kind::of_block(event.block) else {
        return;
    };
    let display = Display::read(&event.entity.nbt, kind);
    let (facing, mount) = facing_of(host, event.state);
    // A projector's picture where this game found its wall.
    let depth = if kind == Kind::Projector {
        let client = crate::client();
        client
            .casts
            .get(&event.pos)
            .and_then(|c| Some(c.wall.as_ref()?.depth))
    } else {
        None
    };
    let place = match depth {
        Some(depth) => geometry::place_at(&display, mount, depth),
        None => geometry::place(&display, mount),
    };
    let local = place.bounds(TV_EDGE.max(FRAME_EDGE));
    for x in [local[0], local[3]] {
        for y in [local[1], local[4]] {
            for z in [local[2], local[5]] {
                for (i, n) in facing.apply([x, y, z]).into_iter().enumerate() {
                    event.bounds[i] = event.bounds[i].min(n);
                    event.bounds[i + 3] = event.bounds[i + 3].max(n);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_are_read_from_the_state() {
        let state = "frames:tv[facing=east,mount=wall]";
        assert_eq!(property(state, "facing"), Some("east"));
        assert_eq!(property(state, "mount"), Some("wall"));
        assert_eq!(property(state, "top"), None);
        assert_eq!(property("frames:tv", "facing"), None);
    }

    #[test]
    fn a_picture_comes_in_pieces_and_only_when_asked() {
        let mut client = Client::default();
        let image = crate::picture::tests::plain(40, 30, [1, 2, 3, 255]);
        let packed = picture::pack(&image);
        let pieces: Vec<&[u8]> = packed.chunks(packed.len() / 3 + 1).collect();
        let piece = |i: usize| Piece {
            media: 9,
            index: i as u16,
            count: pieces.len() as u16,
            bytes: pieces[i].to_vec(),
        };
        client.piece(piece(0));
        assert!(client.pieces.is_empty(), "never asked for");
        client.asked.insert(9, Instant::now());
        client.piece(piece(2));
        client.piece(piece(0));
        assert!(client.pictures.is_empty());
        client.piece(piece(1));
        assert_eq!(client.pictures[&9].0, image);
        assert!(client.pieces.is_empty());
    }

    #[test]
    fn a_picture_s_pieces_show_their_part_of_it() {
        let mut s = Kind::Projector.defaults();
        let left = [[-2.0, -1.0, 0.0, 1.0]];
        let uv = |s: &Settings| picture_pieces([4.0, 2.0], s, &left)[0].1;
        assert_eq!(uv(&s), [0.0, 0.0, 0.5, 1.0]);
        // Its corners, top left first.
        let (corners, _) = picture_pieces([4.0, 2.0], &s, &left)[0];
        assert_eq!(corners[0], [-2.0, 1.0, 0.0]);
        assert_eq!(corners[2], [0.0, -1.0, 0.0]);
        s.mirror = true;
        assert_eq!(uv(&s), [1.0, 0.0, 0.5, 1.0]);
        // Turned half round, the left of the picture shows the right of
        // the texture.
        s.mirror = false;
        s.rotation = 2;
        assert_eq!(uv(&s), [0.5, 0.0, 1.0, 1.0]);
        // A piece past the picture is cut to it, one wholly past it left out.
        let out = picture_pieces(
            [4.0, 2.0],
            &s,
            &[[1.0, 0.0, 5.0, 3.0], [3.0, 0.0, 4.0, 1.0]],
        );
        assert_eq!(out.len(), 1);
        assert!(out[0].0.iter().all(|p| p[0] <= 2.0 && p[1] <= 1.0));
    }

    #[test]
    fn a_large_picture_shrinks_into_a_small_slot() {
        let image = crate::picture::tests::plain(512, 512, [9, 9, 9, 255]);
        let small = fitted(image.clone(), Class::Small);
        assert_eq!([small.width, small.height], [180, 180]);
        assert_eq!(fitted(image, Class::Large).width, 512);
    }

    #[test]
    fn a_display_draws_its_slot_only_once_it_holds_its_picture() {
        let mut client = Client {
            slots: vec![
                Slot {
                    usable: true,
                    shows: None
                };
                SLOTS.len()
            ],
            ..Client::default()
        };
        let shown = |content| Shown {
            content,
            centre: [0.5, 1.5, 0.5],
            side: 2.0,
            at: Instant::now(),
        };
        let pos = [0, 1, 0];
        assert_eq!(client.shows(pos, shown(Some(Content::Picture(5)))), None);
        client.assign([0.5, 1.5, 3.0]);
        let i = client.held[&pos];
        assert_eq!(SLOTS[i], Class::Large, "two blocks wide, three blocks away");
        assert_eq!(client.shows(pos, shown(Some(Content::Picture(5)))), None);
        client.slots[i].shows = Some((Content::Picture(5), [64, 32]));
        let drawn = client.shows(pos, shown(Some(Content::Picture(5))));
        assert_eq!(drawn, Some((slots::texture(i), [64, 32])));
        // Its link changed: the old picture isn't drawn any more.
        assert_eq!(client.shows(pos, shown(Some(Content::Picture(6)))), None);
        // A video is watched in its slot's size.
        client.shows(pos, shown(Some(Content::Video(7))));
        assert_eq!(client.watched_now(), [(pos, 0)]);
    }
}
