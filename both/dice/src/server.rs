//! The server: it throws the dice a cup holds, moves each die on the ground
//! a tick at a time (`physics`), lets a cup pick a die up, a dye colour it,
//! and keeps their colours and how they lie in the entity's attachment.
//!
//! A die is an entity of its own type (`dice:die`, a general entity: no AI,
//! no health, no gravity of the game's): the server sets its position each
//! tick, and the game sends that to the players who see it.
use crate::colors::Paint;
use crate::cup;
use crate::dye::{self, Slot};
use crate::orient;
use crate::orient::Quat;
use crate::physics::{self, Aabb, Boxes, Die, HALF, Rng};
use crate::state::{DieState, STATE};
use mod_api::{
    Compound, EntityRef, Hand, Holder, Host, ItemStack, LevelRef, LivingRef, PlayerRef, ServerHost,
    SoundSource, Tag, Text,
};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, MutexGuard};

/// The die's entity type.
pub const KIND: &str = "dice:die";
/// Ticks a player waits between two throws.
const THROW_GAP: u64 = 8;
/// Ticks between two looks at whether a die at rest still has its floor.
const WAKE_CHECK: u64 = 10;
/// Below this height a die is lost to the void.
const VOID: f64 = -80.0;
/// Vanilla's level event for lava putting something out: a hiss and smoke.
const LAVA_FIZZ: i32 = 1501;
/// Further than this from its entity, in blocks, a die at rest has its entity
/// brought to it (a teleport the screen draws as a jump, so only then).
const LEASH: f64 = 16.0;
/// A hit at least this hard is heard (blocks a second).
const HEARD: f64 = 1.2;

/// One of our entities in a loaded level.
#[derive(Clone)]
struct Tracked {
    level: LevelRef,
}

/// Our entities in the loaded levels, as `entity_join_level` and
/// `entity_leave_level` tell them. Only ever locked for a moment, never
/// across a call to the game: summoning or removing one calls them back.
static TRACKED: Mutex<BTreeMap<u32, Tracked>> = Mutex::new(BTreeMap::new());

fn tracked() -> MutexGuard<'static, BTreeMap<u32, Tracked>> {
    TRACKED.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn joined(host: &dyn ServerHost, id: u32, kind: &str, dimension: &str) {
    if kind != KIND {
        return;
    }
    if let Some(level) = host.level(dimension) {
        tracked().insert(id, Tracked { level });
    }
}

pub fn left(id: u32) {
    tracked().remove(&id);
}

/// What the server keeps of a die between ticks.
struct Runtime {
    body: Die,
    paint: Paint,
    asleep: bool,
    /// The packed turn and the place last sent, to send only what changed.
    sent: ([i16; 4], [f64; 3]),
}

impl Runtime {
    /// The middle of its bottom.
    fn bottom(&self) -> [f64; 3] {
        [self.body.pos[0], self.body.pos[1] - HALF, self.body.pos[2]]
    }
}

/// The world's boxes as the physics asks for them; remembers a read of
/// a part that isn't loaded.
struct LevelBoxes<'a> {
    host: &'a dyn Host,
    level: LevelRef,
    unloaded: Cell<bool>,
}

impl Boxes for LevelBoxes<'_> {
    fn boxes(&self, region: Aabb) -> Vec<Aabb> {
        match self.level.collision_boxes(self.host, region) {
            Some(boxes) => boxes,
            None => {
                self.unloaded.set(true);
                Vec::new()
            }
        }
    }

    fn fluid(&self, cell: [i32; 3]) -> Option<physics::Fluid> {
        let items = items()?;
        let state = self.level.fluid_state(self.host, cell)?;
        if state.is_empty() {
            return None;
        }
        let medium = if items.water.contains(&state.fluid) {
            physics::Medium::Water
        } else if items.lava.contains(&state.fluid) {
            physics::Medium::Lava
        } else {
            return None;
        };
        let height = f64::from(self.level.fluid_height(self.host, cell)?);
        let flow = self
            .level
            .fluid_flow(self.host, cell)
            .map_or([0.0; 3], |f| [f.x, f.y, f.z]);
        Some(physics::Fluid {
            medium,
            height,
            flow,
        })
    }
}

#[derive(Default)]
pub struct Server {
    now: u64,
    dice: HashMap<u32, Runtime>,
    /// Throws asked for: who, and how long they held the click.
    throws: Vec<(u128, u32)>,
    last_throw: HashMap<u128, u64>,
    rng: Option<Rng>,
}

impl Server {
    pub fn tick(&mut self) {
        self.now += 1;
    }

    /// A player let go of the left click, having held it `ticks`.
    pub fn throw_asked(&mut self, player: u128, ticks: u32) {
        if self.throws.len() < 256 {
            self.throws.push((player, ticks));
        }
    }

    fn rng(&mut self) -> &mut Rng {
        let seed = self.now.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        self.rng.get_or_insert(Rng(seed))
    }

    /// After `level` ticked: throws asked for there go out, its dice move.
    pub fn level_ticked(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        let asked = std::mem::take(&mut self.throws);
        for (uuid, ticks) in asked {
            match host.player(uuid) {
                Some(player) if player.entity().level(&*host) == Some(level) => {
                    self.throw(host, player, level, ticks);
                }
                Some(_) => self.throws.push((uuid, ticks)),
                None => {}
            }
        }

        let ours: Vec<(u32, Tracked)> = tracked()
            .iter()
            .filter(|(_, t)| t.level == level)
            .map(|(id, t)| (*id, t.clone()))
            .collect();
        self.dice.retain(|id, _| tracked().contains_key(id));
        if ours.is_empty() {
            return;
        }
        for (id, _) in &ours {
            if !self.dice.contains_key(id)
                && let Some(rt) = load(host, *id)
            {
                self.dice.insert(*id, rt);
            }
        }
        let mut group: Vec<(u32, Runtime)> = ours
            .iter()
            .filter_map(|(id, _)| self.dice.remove(id).map(|rt| (*id, rt)))
            .collect();
        let mut hits: Vec<([f64; 3], f64)> = Vec::new();
        let mut splashes: Vec<([f64; 3], f64)> = Vec::new();
        let mut lost: Vec<u32> = Vec::new();
        let mut burnt: Vec<[f64; 3]> = Vec::new();
        {
            let world = LevelBoxes {
                host: &*host,
                level,
                unloaded: Cell::new(false),
            };
            let now = self.now;
            let mut rng = self.rng().clone();
            for (_, rt) in group.iter_mut() {
                if rt.asleep {
                    if now.is_multiple_of(WAKE_CHECK) && !physics::stable(&world, rt.body.pos) {
                        rt.asleep = false;
                        rt.body.still = 0;
                        rt.body.age = 0;
                        rt.body.on_ground = true;
                    }
                    continue;
                }
                let before = rt.body.clone();
                world.unloaded.set(false);
                let report = physics::step(&mut rt.body, &world, &mut rng);
                if world.unloaded.get() {
                    // Its surroundings aren't loaded: it waits.
                    rt.body = before;
                    continue;
                }
                if report.impact > HEARD && !rt.body.wet {
                    hits.push((rt.body.pos, report.impact));
                }
                if let Some(speed) = report.splash {
                    splashes.push((rt.body.pos, speed));
                }
                if report.burnt {
                    burnt.push(rt.body.pos);
                }
                if report.rested {
                    rt.asleep = true;
                }
            }
            // Dice meeting: the ones awake push the others.
            for i in 0..group.len() {
                for j in i + 1..group.len() {
                    let (a, b) = group.split_at_mut(j);
                    let (a, b) = (&mut a[i].1, &mut b[0].1);
                    if a.asleep && b.asleep {
                        continue;
                    }
                    let near = (a.body.pos[0] - b.body.pos[0]).abs() < 0.4
                        && (a.body.pos[1] - b.body.pos[1]).abs() < 0.4
                        && (a.body.pos[2] - b.body.pos[2]).abs() < 0.4;
                    if near && physics::collide(&mut a.body, &mut b.body) {
                        a.asleep = false;
                        b.asleep = false;
                        a.body.still = 0;
                        b.body.still = 0;
                    }
                }
            }
            self.rng = Some(rng);
        }
        for (id, rt) in &group {
            if rt.body.pos[1] < VOID || burnt.contains(&rt.body.pos) {
                lost.push(*id);
            }
        }
        for (id, mut rt) in group {
            if lost.contains(&id) {
                if let Some(entity) = host.entity(id) {
                    entity.discard(host);
                }
                continue;
            }
            publish(host, id, &mut rt);
            self.dice.insert(id, rt);
        }
        for (at, impact) in hits.into_iter().take(6) {
            let volume = (impact / 6.0).clamp(0.15, 0.9) as f32;
            let pitch = 1.3 + (impact as f32 * 0.07).fract();
            let _ = level.play_sound(
                host,
                "minecraft:block.bone_block.hit",
                at,
                SoundSource::Neutral,
                volume,
                pitch,
            );
        }
        // Into lava: it fizzes and smokes, and is gone.
        for at in burnt.into_iter().take(6) {
            let cell = at.map(|c| c.floor() as i32);
            let _ = level.level_event(host, LAVA_FIZZ, cell, 0);
        }
        // A small thing falling in: a light, high splash.
        for (at, speed) in splashes.into_iter().take(6) {
            let volume = (speed / 12.0).clamp(0.05, 0.35) as f32;
            let _ = level.play_sound(
                host,
                "minecraft:entity.generic.splash",
                at,
                SoundSource::Neutral,
                volume,
                1.8,
            );
        }
    }

    /// The cup in `player`'s hand throws its dice the way they look.
    fn throw(&mut self, host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, ticks: u32) {
        let uuid = player.uuid();
        if self
            .last_throw
            .get(&uuid)
            .is_some_and(|at| self.now.saturating_sub(*at) < THROW_GAP)
        {
            return;
        }
        let Some((hand, stack)) = cup_in_hands(host, player) else {
            return;
        };
        let inside = cup::dice(custom_data(&stack).as_ref());
        if inside.is_empty() {
            return;
        }
        let entity = player.entity();
        let (Some(eye), Some([yaw, pitch])) =
            (entity.eye_position(&*host), entity.rotation(&*host))
        else {
            return;
        };
        let Some(dimension) = dimension_of(host, level) else {
            return;
        };
        self.last_throw.insert(uuid, self.now);
        let dir = physics::look(f64::from(yaw), f64::from(pitch));
        let speed = physics::throw_speed(ticks);
        let right = [
            f64::from(yaw).to_radians().cos(),
            0.0,
            f64::from(yaw).to_radians().sin(),
        ];
        let count = inside.len();
        let mut thrown = 0;
        for (i, paint) in inside.iter().enumerate() {
            let side = (i as f64 - (count as f64 - 1.0) / 2.0) * 0.2;
            // Abreast, out of the hand: the first look is from the eye itself when blocked.
            let mut start = [
                eye[0] + dir[0] * 0.3 + right[0] * side,
                eye[1] + dir[1] * 0.3 - 0.1,
                eye[2] + dir[2] * 0.3 + right[2] * side,
            ];
            let region = [
                start[0] - HALF,
                start[1] - HALF,
                start[2] - HALF,
                start[0] + HALF,
                start[1] + HALF,
                start[2] + HALF,
            ];
            if level.has_collisions(&*host, region).unwrap_or(false) {
                start = eye;
            }
            // Never faster than the hardest throw: the range stays under six blocks.
            let k = 0.9 + 0.1 * self.rng().unit();
            let lateral = [
                self.rng().signed() * 0.1,
                self.rng().signed() * 0.05,
                self.rng().signed() * 0.1,
            ];
            let vel = [
                dir[0] * speed * k + lateral[0],
                dir[1] * speed * k + lateral[1],
                dir[2] * speed * k + lateral[2],
            ];
            let body = Die::thrown(start, vel, self.rng());
            let bottom = [start[0], start[1] - HALF, start[2]];
            let nbt = Compound::from([
                ("NoGravity".into(), Tag::Byte(1)),
                ("Silent".into(), Tag::Byte(1)),
                ("Invulnerable".into(), Tag::Byte(1)),
            ]);
            let Some(id) = host.summon(&dimension, KIND, bottom, nbt) else {
                continue;
            };
            let state = DieState {
                paint: *paint,
                rot: body.rot,
                at: Some(bottom),
            };
            let _ = STATE.set(host, Holder::Entity(id), state);
            self.dice.insert(
                id,
                Runtime {
                    body,
                    paint: *paint,
                    asleep: false,
                    sent: (state.rot.pack(), bottom),
                },
            );
            thrown += 1;
        }
        if thrown == 0 {
            return;
        }
        let rest: Vec<Paint> = inside.into_iter().skip(thrown).collect();
        set_cup(host, player, hand, stack, &rest);
        let _ = level.play_sound(
            host,
            "minecraft:entity.egg.throw",
            eye,
            SoundSource::Neutral,
            0.5,
            1.5 - ticks as f32 * 0.01,
        );
    }

    /// A right click on a die: a cup picks it up.
    pub fn clicked(&mut self, host: &mut dyn ServerHost, player: PlayerRef, die: EntityRef) {
        let Some(at) = self
            .dice
            .get(&die.id())
            .map(Runtime::bottom)
            .or_else(|| die.position(&*host))
        else {
            return;
        };
        let Some((hand, stack)) = cup_in_hands(host, player) else {
            return;
        };
        let mut inside = cup::dice(custom_data(&stack).as_ref());
        let paint = STATE
            .get_existing(host, Holder::Entity(die.id()))
            .ok()
            .flatten()
            .map_or_else(Paint::default, |s| s.paint);
        if !cup::add(&mut inside, paint) {
            bar(host, player, "Le gobelet est plein : 5 dés au plus.");
            return;
        }
        die.discard(host);
        self.dice.remove(&die.id());
        tracked().remove(&die.id());
        set_cup(host, player, hand, stack, &inside);
        if let Some(level) = die.level(&*host) {
            let _ = level.play_sound(
                host,
                "minecraft:item.armor.equip_leather",
                at,
                SoundSource::Neutral,
                0.5,
                1.4,
            );
        }
    }

    /// A right click with the cup: the die aimed at goes in, else the last one comes out.
    pub fn right_clicked(&mut self, host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) {
        let dice: Vec<(u32, [f64; 3])> = self
            .dice
            .iter()
            .map(|(id, rt)| (*id, rt.bottom()))
            .collect();
        match aimed_die(&*host, player, &dice) {
            Some(die) => self.clicked(host, player, die),
            None => self.take_out(host, player, hand),
        }
    }

    /// The cup's last die comes out, into the inventory.
    fn take_out(&mut self, host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) {
        let Some(stack) = LivingRef::new(player.entity()).hand_item(&*host, hand) else {
            return;
        };
        let mut inside = cup::dice(custom_data(&stack).as_ref());
        let Some(paint) = cup::take_last(&mut inside) else {
            bar(host, player, "Le gobelet est vide.");
            return;
        };
        set_cup(host, player, hand, stack, &inside);
        if let Some(die) = die_stack(paint, 1)
            && let Err(e) = player.give_stack(host, die.clone())
        {
            log::debug!("dice: the inventory is full ({e:?}): the die drops");
            if let (Some(level), Some(at)) = (
                player.entity().level(&*host),
                player.entity().position(&*host),
            ) {
                let _ = level.spawn_item(host, at[0], at[1] + 0.5, at[2], die, 10);
            }
        }
    }
}

/// How far a player reaches for a die, in blocks.
const REACH: f64 = 4.5;

/// The die `player` looks at within reach, the nearest, among `dice` (their
/// ids and where they are).
fn aimed_die(
    host: &dyn ServerHost,
    player: PlayerRef,
    dice: &[(u32, [f64; 3])],
) -> Option<EntityRef> {
    let me = player.entity();
    let eye = me.eye_position(host)?;
    let [yaw, pitch] = me.rotation(host)?;
    let level = me.level(host)?;
    let dir = physics::look(f64::from(yaw), f64::from(pitch));
    let mut best: Option<(f64, u32)> = None;
    for &(id, at) in dice {
        if tracked().get(&id).is_none_or(|t| t.level != level) {
            continue;
        }
        // Its box, from its bottom centre, a little wider to be easy to point at.
        let grow = HALF + 0.05;
        let min = [at[0] - grow, at[1] - 0.05, at[2] - grow];
        let max = [at[0] + grow, at[1] + 2.0 * HALF + 0.05, at[2] + grow];
        if let Some(t) = physics::ray_box(eye, dir, min, max)
            && t <= REACH
            && best.is_none_or(|(b, _)| t < b)
        {
            best = Some((t, id));
        }
    }
    host.entity(best?.1)
}

/// A die that was already there (loaded with its chunk): at rest as it was saved.
fn load(host: &mut dyn ServerHost, id: u32) -> Option<Runtime> {
    let entity = host.entity(id)?;
    let at = entity.position(&*host)?;
    let state = STATE
        .get_existing(host, Holder::Entity(id))
        .ok()
        .flatten()
        .unwrap_or_else(|| DieState::new(Paint::default()));
    let at = state.at.unwrap_or(at);
    let mut body = Die::at([at[0], at[1] + HALF, at[2]]);
    body.rot = orient::settled(state.rot);
    body.on_ground = true;
    Some(Runtime {
        body,
        paint: state.paint,
        asleep: true,
        sent: (state.rot.pack(), at),
    })
}

/// Tells the players where the die is and how it turned. Its entity stays
/// put (see `state.rs`), unless the die rests far from it.
fn publish(host: &mut dyn ServerHost, id: u32, rt: &mut Runtime) {
    let Some(entity) = host.entity(id) else {
        return;
    };
    let bottom = rt.bottom();
    if rt.asleep
        && let Some(p) = entity.position(&*host)
        && (0..3).map(|i| (p[i] - bottom[i]).powi(2)).sum::<f64>() > LEASH * LEASH
    {
        entity.teleport_to(host, bottom, None);
    }
    let packed = rt.body.rot.pack();
    if (packed, bottom) != rt.sent {
        rt.sent = (packed, bottom);
        let _ = STATE.set(
            host,
            Holder::Entity(id),
            DieState {
                paint: rt.paint,
                rot: Quat::unpack(packed),
                at: Some(bottom),
            },
        );
    }
}

fn dimension_of(host: &dyn ServerHost, level: LevelRef) -> Option<String> {
    level.dimension().id(host)
}

pub fn custom_data(stack: &ItemStack) -> Option<Compound> {
    let patch = stack.components()?.as_nbt();
    match patch.get(&"minecraft:custom_data".into()) {
        Some(Tag::Compound(data)) => Some(data.clone()),
        _ => None,
    }
}

/// The stack with `patch` of components applied.
fn with(mut stack: ItemStack, patch: Compound) -> Option<ItemStack> {
    stack.apply_components(&patch).ok()?;
    Some(stack)
}

/// A die item: its colours kept (the icon reads them, see `lib.rs`).
pub fn die_stack(paint: Paint, count: u32) -> Option<ItemStack> {
    let stack = ItemStack::new(items()?.die, count)?;
    let patch = Compound::from([(
        "minecraft:custom_data".into(),
        Tag::Compound(cup::die_data(paint)),
    )]);
    with(stack, patch)
}

/// `stack`, a cup, holding `dice`.
pub fn cup_with(stack: ItemStack, dice: &[Paint]) -> Option<ItemStack> {
    let patch = Compound::from([(
        "minecraft:custom_data".into(),
        Tag::Compound(cup::cup_data(dice)),
    )]);
    with(stack, patch)
}

fn items() -> Option<&'static crate::Items> {
    crate::items()
}

fn set_cup(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    stack: ItemStack,
    dice: &[Paint],
) {
    if let Some(new) = cup_with(stack, dice) {
        let _ = LivingRef::new(player.entity()).set_hand_item(host, hand, Some(new));
    }
}

/// The hand that holds a cup, main first, and its stack.
fn cup_in_hands(host: &dyn ServerHost, player: PlayerRef) -> Option<(Hand, ItemStack)> {
    let cup = items()?.cup;
    [Hand::Main, Hand::Off].into_iter().find_map(|hand| {
        let stack = LivingRef::new(player.entity()).hand_item(host, hand)?;
        (stack.item() == cup).then_some((hand, stack))
    })
}

fn bar(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.action_bar(host, Text::literal(line));
}

/// A stack of dice dropped on a cup, or a cup on a stack of dice, in the
/// inventory: the dice go into the cup, as many as fit. True when something moved.
pub fn stacked(click: &mut mod_api::StackedOnOther<'_>) -> bool {
    let Some(items) = items() else {
        return false;
    };
    let Some(carried) = click.carried.get().cloned() else {
        return false;
    };
    let Some(slot) = click.clicked.item() else {
        return false;
    };
    // The cup is one of the two, the dice the other.
    let (cup_stack, dice_stack, cup_on_cursor) =
        if carried.item() == items.cup && slot.item() == items.die {
            (carried, slot, true)
        } else if carried.item() == items.die && slot.item() == items.cup {
            (slot, carried, false)
        } else {
            return false;
        };
    let mut inside = cup::dice(custom_data(&cup_stack).as_ref());
    let paint = cup::die_paint(custom_data(&dice_stack).as_ref());
    let mut moved = 0;
    while moved < dice_stack.count() && cup::add(&mut inside, paint) {
        moved += 1;
    }
    if moved == 0 {
        return false;
    }
    let Some(new_cup) = cup_with(cup_stack, &inside) else {
        return false;
    };
    let mut rest = dice_stack;
    let left = rest.count() - moved;
    let rest = if left == 0 {
        None
    } else {
        rest.set_count(left).ok().map(|()| rest)
    };
    if cup_on_cursor {
        // The cup in the cursor took the dice from the slot.
        click.carried.set(Some(new_cup));
        replace_clicked(click, rest);
    } else {
        // The dice from the cursor went into the cup in the slot.
        click.carried.set(rest);
        replace_clicked(click, Some(new_cup));
    }
    true
}

/// What is in the clicked slot, swapped for `stack`.
fn replace_clicked(click: &mut mod_api::StackedOnOther<'_>, stack: Option<ItemStack>) {
    if let Some(old) = click.clicked.item() {
        let _ = click.clicked.safe_take(old.count(), old.count());
    }
    if let Some(stack) = stack {
        let count = stack.count();
        let _ = click.clicked.safe_insert(Some(stack), count);
    }
}

/// The dyeing of a die in a crafting grid, a crafting recipe of the mod's
/// (`dice:dye`): matches a die with dyes laid out as `dye::plan` reads them.
pub struct DyeRecipe;

impl mod_api::CraftingRecipeKind for DyeRecipe {
    type Value = bool;

    fn codec(&self) -> Option<mod_api::CraftingRecipeCodec<bool>> {
        Some(mod_api::CraftingRecipeCodec::wire())
    }

    fn decode(&self, _: &str) -> Result<bool, String> {
        Ok(true)
    }

    fn write(&self, _: &bool) -> Result<String, String> {
        Ok("{}".to_owned())
    }

    fn matches(&self, _: &bool, grid: mod_api::CraftingGrid) -> bool {
        grid_paint(&grid).is_some()
    }

    fn assemble(&self, _: &bool, grid: mod_api::CraftingGrid) -> Option<ItemStack> {
        die_stack(grid_paint(&grid)?, 1)
    }
}

/// The die's new colours, if `grid` is a dyeing.
fn grid_paint(grid: &mod_api::CraftingGrid) -> Option<Paint> {
    let items = items()?;
    let cells: Vec<Slot> = grid
        .cells
        .iter()
        .map(|cell| match cell {
            None => Slot::Empty,
            Some(stack) if stack.item() == items.die => {
                Slot::Die(cup::die_paint(custom_data(stack).as_ref()))
            }
            Some(stack) => match items.dyes.iter().position(|d| *d == stack.item()) {
                Some(dye) => Slot::Dye(dye as u8),
                None => Slot::Other,
            },
        })
        .collect();
    dye::plan(&cells, grid.width as usize)
}
