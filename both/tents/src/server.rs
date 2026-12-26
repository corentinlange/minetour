//! The server's side: throwing the bag, following it in the air, putting
//! the tent up where it lands and folding it again.
use crate::bag::{self, Owner};
use crate::flight::{self, Hit, THROW, Throw};
use crate::site::{self, Facing, Ground, Part, Side, Site};
use crate::tent::{self, Blocks, Folded};
use crate::{BLOCK, FLYING, ITEM, keys};
use mod_api::{
    BlockClick, BlockUpdateFlags, Compound, EntityRef, Hand, Holder, Host, HostBlockStates,
    Identifier, ItemStack, LevelRef, LivingRef, ParticleOptions, PlayerRef, ProjectileImpactEvent,
    ServerHost, SoundSource, Tag, Text,
};
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

/// A little under a snowball's.
const POWER: f32 = 0.9;
/// After folding a tent its bag can't be thrown for this many ticks: a right
/// click held a moment too long would open it again.
const REST: i32 = 12;

/// The bags in the air, by entity. As the game loads, saves and removes
/// them, `joined` and `left` tell; an empty map is all an idle server has.
static IN_THE_AIR: Mutex<BTreeMap<u32, LevelRef>> = Mutex::new(BTreeMap::new());
/// What they hit during the tick: seen to after it, when the world can change.
static HITS: Mutex<BTreeMap<u32, Impact>> = Mutex::new(BTreeMap::new());

/// A bag against a block: where, and which way the side it hit points.
struct Impact {
    at: [f64; 3],
    face: [i32; 3],
}

fn locked<T>(mutex: &'static Mutex<T>) -> MutexGuard<'static, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn joined(host: &dyn ServerHost, id: u32, dimension: &str) {
    if let Some(level) = host.level(dimension) {
        locked(&IN_THE_AIR).insert(id, level);
    }
}

pub fn left(id: u32) {
    locked(&IN_THE_AIR).remove(&id);
    locked(&HITS).remove(&id);
}

fn tell(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.action_bar(host, Text::literal(line));
}

fn sound(host: &mut dyn ServerHost, level: LevelRef, id: &str, at: [f64; 3], pitch: f32) {
    let _ = level.play_sound(host, id, at, SoundSource::Blocks, 0.8, pitch);
}

fn drop_at(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3], bag: ItemStack) {
    if !matches!(
        level.spawn_item(host, at[0], at[1], at[2], bag, 10),
        Ok(Some(_))
    ) {
        log::error!("tents: a bag could not be dropped at {at:?}");
    }
}

/// Into the inventory, or at the feet when it is full.
fn give(host: &mut dyn ServerHost, player: PlayerRef, bag: ItemStack) {
    if player.give_stack(host, bag.clone()).is_ok() {
        return;
    }
    let entity = player.entity();
    if let (Some(level), Some([x, y, z])) = (entity.level(&*host), entity.position(&*host)) {
        drop_at(host, level, [x, y + 0.5, z], bag);
    }
}

// ---- Throwing ----

/// `player` throws the bag in `hand` the way they look.
pub fn throw(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) {
    let entity = player.entity();
    let living = LivingRef::new(entity);
    let (Some(keys), Some(level), Some([yaw, _])) =
        (keys(), player.level(&*host), entity.rotation(&*host))
    else {
        return;
    };
    let Some(held) = living
        .hand_item(&*host, hand)
        .filter(|stack| stack.item() == keys.item)
    else {
        return;
    };
    let owner = Owner {
        uuid: player.uuid(),
        name: player.name(&*host).unwrap_or_default(),
    };
    let (Some(bag), Ok(kind)) = (bag::thrown(&held, &owner), Identifier::parse(FLYING)) else {
        return;
    };
    let Some(flying) = host.spawn_projectile_from_rotation(living, &kind, &bag, 0.0, POWER, 0.5)
    else {
        log::warn!("tents: a bag could not be thrown");
        return;
    };
    if !matches!(living.set_hand_item(host, hand, held.shrink(1)), Ok(true)) {
        // Never in the hand and in the air both.
        flying.entity().discard(host);
        return;
    }
    let throw = Throw {
        thrower: player.uuid(),
        yaw,
        colour: bag::colour(bag::patch(&bag)),
    };
    let id = flying.entity().id();
    locked(&IN_THE_AIR).insert(id, level);
    let _ = THROW.set(host, Holder::Entity(id), throw);
    if let Some(eye) = entity.eye_position(&*host) {
        sound(host, level, "minecraft:entity.snowball.throw", eye, 0.5);
    }
}

/// A bag in the air met something. It flies through people and animals.
pub fn impact(event: &ProjectileImpactEvent<'_>) {
    if event.entity.is_none() {
        locked(&HITS).entry(event.projectile).or_insert(Impact {
            at: event.at,
            face: event.face,
        });
    }
}

/// The bag the projectile `flying` is.
fn carried(host: &mut dyn ServerHost, flying: EntityRef) -> Option<ItemStack> {
    let nbt = flying.nbt(host)?;
    let Some(Tag::Compound(item)) = nbt.get(&"Item".into()) else {
        return None;
    };
    bag::read(keys()?.item, item)
}

fn throw_of(host: &mut dyn ServerHost, id: u32) -> Throw {
    let kept = THROW.get_existing(host, Holder::Entity(id)).ok().flatten();
    kept.unwrap_or_else(THROW.default)
}

/// After each of `level`'s ticks.
pub fn level_ticked(host: &mut dyn ServerHost, level: LevelRef) {
    let flying: Vec<u32> = locked(&IN_THE_AIR)
        .iter()
        .filter(|(_, l)| **l == level)
        .map(|(id, _)| *id)
        .collect();
    for id in flying {
        let Some(entity) = host.entity(id) else {
            left(id);
            continue;
        };
        let impact = locked(&HITS).remove(&id);
        match impact {
            Some(impact) => landed(host, level, entity, impact),
            None => in_the_air(host, level, entity),
        }
    }
}

/// Nothing hit yet: water, lava and the void are met without the game
/// calling it an impact.
fn in_the_air(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef) {
    let Some(at) = entity.position(&*host) else {
        return;
    };
    let below = level
        .height(&*host)
        .is_some_and(|(min, _)| at[1] < f64::from(min));
    if below {
        out_of_the_void(host, entity);
        return;
    }
    let fluid = level.fluid_state(&*host, at.map(|c| c.floor() as i32));
    if fluid.is_some_and(|fluid| !fluid.is_empty())
        && let Some(bag) = carried(host, entity)
    {
        let thrower = throw_of(host, entity.id()).thrower;
        entity.discard(host);
        drop_at(host, level, at, bag);
        if let Some(player) = host.player(thrower) {
            tell(
                host,
                player,
                "La tente ne s'ouvre ni dans l'eau ni dans la lave.",
            );
        }
    }
}

/// Back to its thrower. While they are away it hangs there, below the
/// world, saved with its chunk like anything else.
fn out_of_the_void(host: &mut dyn ServerHost, entity: EntityRef) {
    let thrower = throw_of(host, entity.id()).thrower;
    let Some(player) = host.player(thrower) else {
        // Just what gravity takes back each tick.
        entity.set_velocity(host, [0.0, 0.03, 0.0]);
        return;
    };
    let Some(bag) = carried(host, entity) else {
        return;
    };
    entity.discard(host);
    give(host, player, bag);
    tell(
        host,
        player,
        "Ta tente est tombée dans le vide : la revoilà.",
    );
}

fn landed(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef, impact: Impact) {
    let Impact { at, face } = impact;
    let (Some(bag), Some(velocity)) = (carried(host, entity), entity.velocity(&*host)) else {
        return;
    };
    let throw = throw_of(host, entity.id());
    entity.discard(host);
    if let Hit::Bounce(velocity) = flight::hit(velocity, face) {
        // The projectile already went on through the wall: another one takes over.
        let at = [0, 1, 2].map(|i| at[i] + f64::from(face[i]) * 0.2);
        if !fly_on(host, level, at, velocity, &bag, throw) {
            drop_at(host, level, at, bag);
        }
        sound(host, level, "minecraft:block.wool.hit", at, 0.8);
        return;
    }
    let thrower = host.player(throw.thrower);
    let facing = Facing::from_yaw(throw.yaw);
    let site = site::find(&Terrain { host, level }, at, facing);
    let up = site.is_some_and(|site| put_up(host, level, site, &bag));
    if !up {
        drop_at(host, level, [at[0], at[1] + 0.2, at[2]], bag);
        if let Some(player) = thrower {
            tell(host, player, "Pas la place d'ouvrir la tente ici.");
        }
    }
}

fn fly_on(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: [f64; 3],
    velocity: [f64; 3],
    bag: &ItemStack,
    throw: Throw,
) -> bool {
    let Some(item) = bag.to_nbt(&*host) else {
        return false;
    };
    let motion = velocity.map(|c| Tag::Double(c.to_bits())).to_vec();
    let nbt = Compound::from([
        ("Item".into(), Tag::Compound(item)),
        ("Motion".into(), Tag::List(motion)),
    ]);
    let Some(id) = host.summon(level.dimension_id(), FLYING, at, nbt) else {
        return false;
    };
    let _ = THROW.set(host, Holder::Entity(id), throw);
    true
}

// ---- Standing tents ----

/// The world as `site` looks at it.
struct Terrain<'a> {
    host: &'a dyn ServerHost,
    level: LevelRef,
}

fn boxes(host: &dyn Host, level: LevelRef, low: [f64; 3], high: [f64; 3]) -> Option<Vec<[f64; 6]>> {
    let region = [low[0], low[1], low[2], high[0], high[1], high[2]];
    level.collision_boxes(host, region)
}

impl Ground for Terrain<'_> {
    fn free(&self, cell: [i32; 3]) -> bool {
        let (host, level) = (self.host, self.level);
        let Some(state) = level.block_state(host, cell) else {
            return false;
        };
        let states = host.block_states();
        let flower = level
            .block(host, cell)
            .and_then(|block| host.block_in_tag(block, "minecraft:small_flowers"));
        if states.replaceable(state) != Some(true) && flower != Some(true) {
            return false;
        }
        let low = cell.map(|c| f64::from(c) + 0.05);
        level.fluid_state(host, cell).is_some_and(|f| f.is_empty())
            && boxes(host, level, low, low.map(|c| c + 0.9)).is_some_and(|b| b.is_empty())
    }

    /// Its top is flush with the block's, or a texel short as a path's is,
    /// under the middle of the cell.
    fn floor(&self, cell: [i32; 3]) -> bool {
        let [x, y, z] = cell.map(f64::from);
        let (low, high) = ([x + 0.4, y + 0.9, z + 0.4], [x + 0.6, y + 0.99, z + 0.6]);
        boxes(self.host, self.level, low, high)
            .is_some_and(|boxes| boxes.iter().any(|b| b[4] >= y + 0.93))
    }
}

/// The world as `tent` changes it.
struct Standing<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
}

impl Blocks for Standing<'_> {
    type Bag = ItemStack;

    fn cell(&self, pos: [i32; 3]) -> Option<(Facing, Part, Side)> {
        let host = &*self.host;
        if self.level.block(host, pos)? != keys()?.block {
            return None;
        }
        let property = |key| self.level.block_property(host, pos, key);
        Some((
            Facing::parse(&property("facing")?)?,
            Part::parse(&property("part")?)?,
            Side::parse(&property("side")?)?,
        ))
    }

    fn occupied(&self, head: [i32; 3]) -> bool {
        let occupied = self.level.block_property(&*self.host, head, "occupied");
        occupied.as_deref() == Some("true")
    }

    fn bag(&self, first: [i32; 3]) -> Option<ItemStack> {
        let entity = self.host.block_entity(self.level, first)?;
        bag_in(&entity.data(&*self.host)?)
    }

    fn put(&mut self, site: Site, part: Part, side: Side) -> bool {
        let name = format!(
            "{BLOCK}[facing={},part={},side={}]",
            site.facing.name(),
            part.name(),
            side.name()
        );
        let Some(state) = self.host.block_state_id(&name) else {
            return false;
        };
        let pos = site.cell(part, side);
        // The grass and flowers it is thrown on, both halves of the tall ones.
        for y in [1, 0] {
            let plant = [pos[0], pos[1] + y, pos[2]];
            let _ = self
                .level
                .destroy_block(self.host, plant, true, None, false);
        }
        // Its neighbours only hear of it once it is whole.
        let flags = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE;
        matches!(self.level.set_block(self.host, pos, state, flags), Ok(true))
    }

    fn keep(&mut self, first: [i32; 3], bag: &ItemStack) -> bool {
        let Some(item) = bag.to_nbt(&*self.host) else {
            return false;
        };
        let opened = self.level.game_time(&*self.host).unwrap_or(0);
        let data = Compound::from([
            ("item".into(), Tag::Compound(item)),
            ("opened".into(), Tag::Long(opened)),
        ]);
        let entity = self.host.block_entity(self.level, first);
        entity.is_some_and(|entity| entity.replace_data(self.host, data).is_ok())
    }

    fn clear(&mut self, pos: [i32; 3]) {
        let Some(air) = self.host.block_state_id("minecraft:air") else {
            return;
        };
        let flags = BlockUpdateFlags::CLIENTS
            | BlockUpdateFlags::KNOWN_SHAPE
            | BlockUpdateFlags::SUPPRESS_DROPS
            | BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS;
        if let Err(e) = self.level.set_block(self.host, pos, air, flags) {
            log::warn!("tents: clearing {pos:?}: {e:?}");
        }
    }
}

/// The bag a tent keeps, from its block entity's data.
pub fn bag_in(data: &Compound) -> Option<ItemStack> {
    match data.get(&"item".into()) {
        Some(Tag::Compound(item)) => bag::read(keys()?.item, item),
        _ => None,
    }
}

fn put_up(host: &mut dyn ServerHost, level: LevelRef, site: Site, bag: &ItemStack) -> bool {
    if !tent::put_up(&mut Standing { host, level }, site, bag) {
        return false;
    }
    let at = site.centre();
    sound(host, level, "minecraft:entity.phantom.flap", at, 1.4);
    sound(host, level, "minecraft:block.wool.place", at, 0.7);
    puff(host, level, at);
    true
}

fn puff(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3]) {
    if let Some(keys) = keys() {
        let dust = ParticleOptions::simple(keys.puff);
        let at = [at[0], at[1] + 0.2, at[2]];
        let _ = level.send_particles(host, &dust, None, at, [0.8, 0.1, 0.8], 0.02, 14);
    }
}

pub fn is_tent(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let block = level.block(host, pos);
    block.is_some() && block == keys().map(|k| k.block)
}

/// Anyone may fold any tent: `player` gets the bag.
pub fn fold(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: PlayerRef) {
    match tent::fold(&mut Standing { host, level }, pos) {
        Folded::Bag(bag) => {
            let at = pos.map(|c| f64::from(c) + 0.5);
            sound(host, level, "minecraft:item.armor.equip_leather", at, 0.8);
            puff(host, level, at);
            give(host, player, bag);
            player.set_item_cooldown(host, ITEM, REST);
        }
        Folded::Occupied => tell(host, player, "Quelqu'un dort dans cette tente."),
        Folded::Gone => {}
    }
}

/// A right click on a tent. True when it is seen to here; else the game
/// takes it for a bed's.
pub fn clicked(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let Some(level) = host.level(click.dimension.key().id()) else {
        return false;
    };
    let Some(player) = host.player(click.player) else {
        return false;
    };
    if !is_tent(&*host, level, click.pos) {
        return false;
    }
    let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
    if sneaking && click.stack.is_none() {
        if click.hand == Hand::Main {
            fold(host, level, click.pos, player);
        }
        return true;
    }
    // Where a bed blows up, a tent only refuses.
    let explodes = level
        .dimension_type(&*host)
        .is_some_and(|kind| kind.bed_destroy_on_use);
    if explodes && !sneaking {
        tell(host, player, "Impossible de dormir ici.");
        return true;
    }
    false
}
