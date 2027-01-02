//! The tip box (`instruments:tip_box`): a little case open on the ground,
//! for anyone to drop bottle caps in and for whoever put it down to empty.
//! While a band plays close to it, the audience drops some too (`audience`).
//!
//! The caps are a number in its block entity: its item never holds any, and
//! no hopper sees them. `fill`, in the block's state, is only how full it
//! looks.
use crate::server::{BOTTLE_CAP, action_bar, give_caps};
use mod_api::{
    BlockClick, BlockEntityPart, BlockEntityRef, BlockKey, BlockPart, BlockState, BlockUpdateFlags,
    CanEntityDestroyEvent, Compound, Flow, Hand, Host, HostBlockStates, HostSide, HostTransaction,
    ItemKey, ItemStack, LevelHost, LevelRandomHost, LevelRef, LivingRef, PlayerRef,
    PreRemoveSideEffectsEvent, Registrar, ServerHost, SetPlacedByEvent, SoundSource,
    StateForPlacementEvent, Tag,
};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};

pub const ID: &str = "instruments:tip_box";
/// As many caps as an inventory holds.
const MOST: u32 = 36 * 64;
/// A click this soon after one that did the opposite is the same click,
/// held: caps just dropped aren't taken back, nor the other way round.
const HELD: i64 = 10;
/// Boxes are looked for this far at most (the game lists 64 chunks at once).
const FARTHEST: f64 = 56.0;

struct Keys {
    block: BlockKey,
    cap: ItemKey,
}

static KEYS: OnceLock<Keys> = OnceLock::new();
/// Each player's last click: whether it put caps in, and when.
static CLICKS: Mutex<Option<HashMap<u128, (bool, i64)>>> = Mutex::new(None);

pub fn register(r: &mut dyn Registrar) {
    let _ = KEYS.set(Keys {
        block: r.block_key(ID),
        cap: r.item_key(BOTTLE_CAP),
    });
    let kind = r.block_entity_type("tip_box").blocks(&[ID]).build();
    r.block_entity_part(&kind, Down)
        .expect("instruments: the part attaches to the mod's own type");
}

/// What a box remembers.
#[derive(Clone, Debug, Default, PartialEq)]
struct TipBox {
    /// Nobody's when a command put it there.
    owner: Option<u128>,
    name: String,
    caps: u32,
}

impl TipBox {
    fn read(data: &Compound) -> Self {
        let text = |key: &str| match data.get(&key.into()) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => String::new(),
        };
        let caps = match data.get(&"caps".into()) {
            Some(Tag::Int(n)) => u32::try_from(*n).unwrap_or(0),
            _ => 0,
        };
        Self {
            owner: u128::from_str_radix(&text("owner"), 16).ok(),
            name: text("name"),
            caps,
        }
    }

    fn data(&self) -> Compound {
        let owner = self.owner.map_or(String::new(), |id| format!("{id:032x}"));
        Compound::from([
            ("owner".into(), Tag::String(owner.as_str().into())),
            ("name".into(), Tag::String(self.name.as_str().into())),
            ("caps".into(), Tag::Int(self.caps as i32)),
        ])
    }

    fn title(&self) -> String {
        match self.name.as_str() {
            "" => "Boîte à manche".to_owned(),
            name => format!("Boîte à manche ({name})"),
        }
    }
}

/// How full a box of `caps` looks, 0 to 3.
fn fill(caps: u32) -> &'static str {
    match caps {
        0 => "0",
        1..=16 => "1",
        17..=64 => "2",
        _ => "3",
    }
}

fn count(caps: u32) -> String {
    let s = if caps > 1 { "s" } else { "" };
    format!("{caps} capsule{s}")
}

/// Whether this click is the last one, held, now that the hand is empty or
/// full again.
fn held(last: Option<(bool, i64)>, puts: bool, now: i64) -> bool {
    last.is_some_and(|(put, at)| put != puts && (0..HELD).contains(&(now - at)))
}

fn is_box(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    KEYS.get()
        .is_some_and(|keys| level.block(host, pos) == Some(keys.block))
}

fn at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(BlockEntityRef, TipBox)> {
    if !is_box(host, level, pos) {
        return None;
    }
    let entity = host.block_entity(level, pos)?;
    Some((entity, TipBox::read(&entity.data(host)?)))
}

fn save(host: &mut dyn ServerHost, entity: BlockEntityRef, tip_box: &TipBox) -> Result<(), ()> {
    match entity.replace_data(host, tip_box.data()) {
        Ok(true) => Ok(()),
        _ => Err(()),
    }
}

/// The box at `pos` looks as full as it is.
fn show(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], caps: u32) {
    let Some(state) = level.block_state(&*host, pos) else {
        return;
    };
    let full = state.with(&host.block_states(), "fill", fill(caps));
    if let Ok(full) = full
        && full != state
    {
        let _ = level.set_block(host, pos, full, BlockUpdateFlags::CLIENTS);
    }
}

fn sound(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], sound: &str, pitch: f32) {
    let at = pos.map(|c| f64::from(c) + 0.5);
    level.play_sound(host, sound, at, SoundSource::Blocks, 0.7, pitch);
}

fn rattle(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let name = "minecraft:block.metal_pressure_plate.click_on";
    sound(host, level, pos, name, 1.8);
}

/// Its owner, or an operator in creative mode.
fn may_empty(host: &dyn Host, player: PlayerRef, tip_box: &TipBox) -> bool {
    tip_box.owner == Some(player.uuid())
        || (player.is_creative(host) == Some(true)
            && player
                .permission_level(host)
                .is_some_and(|level| level >= 2))
}

/// A right click: true when it was for a box. The client only swings the arm.
pub fn clicked(host: HostSide, click: &BlockClick<'_>) -> bool {
    // With caps in hand, or nothing: anything else is used as ever.
    let puts = click.stack.is_some();
    let ours = |host: &dyn Host| {
        let level = host.level(click.dimension.key().id())?;
        let hand = match click.stack {
            Some(stack) => stack.item() == KEYS.get()?.cap,
            None => click.hand == Hand::Main,
        };
        let player = host.player(click.player)?;
        let here = hand && is_box(host, level, click.pos);
        (here && player.is_spectator(host) == Some(false)).then_some((level, player))
    };
    let host = match host {
        HostSide::Client(host) => return ours(&*host).is_some(),
        HostSide::Server(host) => host,
    };
    let Some((level, player)) = ours(&*host) else {
        return false;
    };
    let now = level.game_time(&*host).unwrap_or(0);
    let same = {
        let mut clicks = CLICKS.lock().unwrap_or_else(PoisonError::into_inner);
        let clicks = clicks.get_or_insert_default();
        let same = held(clicks.get(&player.uuid()).copied(), puts, now);
        // Held on, it stays what it was.
        clicks.insert(player.uuid(), (puts != same, now));
        same
    };
    if !same {
        if puts {
            put(host, level, click.pos, player, click.hand);
        } else {
            open(host, level, click.pos, player);
        }
    }
    true
}

/// A cap from the player's hand, or all of them sneaking.
fn put(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: PlayerRef, hand: Hand) {
    let living = LivingRef::new(player.entity());
    let (Some((entity, mut tip_box)), Some(stack)) =
        (at(&*host, level, pos), living.hand_item(&*host, hand))
    else {
        return;
    };
    if KEYS.get().is_none_or(|keys| stack.item() != keys.cap) {
        return;
    }
    let all = player.entity().is_shift_key_down(&*host) == Some(true);
    let caps = if all { stack.count() } else { 1 };
    let caps = caps.min(MOST.saturating_sub(tip_box.caps));
    if caps == 0 {
        return action_bar(host, player, "La boîte est pleine.");
    }
    tip_box.caps += caps;
    let moved = host.transaction(|host, _| {
        save(host, entity, &tip_box)?;
        // Last: a hand isn't put back when the transaction fails.
        match living.set_hand_item(host, hand, stack.shrink(caps)) {
            Ok(true) => Ok(()),
            _ => Err(()),
        }
    });
    if moved.is_ok() {
        show(host, level, pos, tip_box.caps);
        rattle(host, level, pos);
        let line = format!("Merci ! {} dans la boîte.", count(tip_box.caps));
        action_bar(host, player, &line);
    }
}

/// An empty hand: the owner takes everything, the others see what is in it.
fn open(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: PlayerRef) {
    let Some((entity, tip_box)) = at(&*host, level, pos) else {
        return;
    };
    let line = if tip_box.caps == 0 {
        format!("{} : vide.", tip_box.title())
    } else if !may_empty(&*host, player, &tip_box) {
        format!("{} : {}.", tip_box.title(), count(tip_box.caps))
    } else if empty(host, level, pos, player, entity, &tip_box) {
        format!("{} pour toi !", count(tip_box.caps))
    } else {
        return;
    };
    action_bar(host, player, &line);
}

/// Everything in the box to `player`, what doesn't fit at their feet.
fn empty(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    player: PlayerRef,
    entity: BlockEntityRef,
    tip_box: &TipBox,
) -> bool {
    let left = TipBox {
        caps: 0,
        ..tip_box.clone()
    };
    let given = host.transaction(|host, _| {
        save(host, entity, &left)?;
        give_caps(host, player, tip_box.caps)
            .then_some(())
            .ok_or(())
    });
    if given.is_ok() {
        show(host, level, pos, 0);
        sound(host, level, pos, "minecraft:item.bundle.drop_contents", 1.0);
    }
    given.is_ok()
}

/// A player breaks the block at `pos`: a box only for who may empty it, and
/// they get its caps first.
pub fn breaks(host: &mut dyn ServerHost, pos: [i32; 3]) -> Flow {
    let Some(player) = host.players().acting_player() else {
        return Flow::Continue;
    };
    let found = player
        .level(&*host)
        .and_then(|level| Some((level, at(&*host, level, pos)?)));
    let Some((level, (entity, tip_box))) = found else {
        return Flow::Continue;
    };
    if !may_empty(&*host, player, &tip_box) {
        let line = format!("{} : pas touche !", tip_box.title());
        action_bar(host, player, &line);
        return Flow::Cancel;
    }
    if tip_box.caps > 0 {
        empty(host, level, pos, player, entity, &tip_box);
    }
    Flow::Continue
}

/// The box closest to `middle`, within `distance` blocks, unless it is full.
pub fn near(
    host: &dyn ServerHost,
    level: LevelRef,
    middle: [f64; 3],
    distance: f64,
) -> Option<[i32; 3]> {
    let reach = distance.min(FARTHEST);
    let min = middle.map(|v| (v - reach).floor() as i32);
    let max = middle.map(|v| (v + reach).floor() as i32 + 1);
    let boxes = level.block_entities(host, min, max)?;
    let boxes = boxes.into_iter().filter(|e| e.id == ID).map(|e| e.pos);
    let pos = nearest(boxes, middle, reach)?;
    let (_, tip_box) = at(host, level, pos)?;
    (tip_box.caps < MOST).then_some(pos)
}

fn nearest(
    boxes: impl Iterator<Item = [i32; 3]>,
    middle: [f64; 3],
    reach: f64,
) -> Option<[i32; 3]> {
    boxes
        .map(|pos| {
            let at = pos.map(|c| f64::from(c) + 0.5);
            (crate::session::distance(at, middle), pos)
        })
        .filter(|(d, _)| *d <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, pos)| pos)
}

/// One more cap in the box, from the audience.
pub fn tip(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some((entity, mut tip_box)) = at(&*host, level, pos) else {
        return false;
    };
    tip_box.caps += 1;
    if tip_box.caps > MOST || save(host, entity, &tip_box).is_err() {
        return false;
    }
    show(host, level, pos, tip_box.caps);
    rattle(host, level, pos);
    true
}

/// A box on the ground.
struct Down;

#[mod_api::horizon_part]
impl BlockPart for Down {
    /// Open towards who puts it down.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let front = front(event.context.yaw);
        Some(Some(level.state_with_property(
            event.state,
            "facing",
            front,
        )?))
    }

    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let player = event
            .placer
            .and_then(|placer| LivingRef::new(placer).player(&*host));
        let Some(entity) = host.block_entity(event.level, event.pos) else {
            return;
        };
        let tip_box = TipBox {
            owner: player.map(|p| p.uuid()),
            name: player.and_then(|p| p.name(&*host)).unwrap_or_default(),
            caps: 0,
        };
        if save(host, entity, &tip_box).is_err() {
            log::error!("instruments: the tip box at {:?} has no owner", event.pos);
        }
    }

    /// The wither and the dragon leave it alone. Explosions do by its
    /// resistance, pistons by its push reaction.
    fn can_entity_destroy(&self, _: &dyn Host, _: &mut CanEntityDestroyEvent) -> Option<bool> {
        Some(false)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Down {
    /// Gone some other way than its owner's hand (`/setblock … destroy`): its
    /// caps are on the ground.
    fn pre_remove_side_effects(
        &self,
        _: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        if let Some(keys) = KEYS.get() {
            let caps = TipBox::read(&event.entity.nbt).caps;
            event.drops.extend(stacks(keys.cap, caps));
        }
    }
}

fn stacks(cap: ItemKey, caps: u32) -> impl Iterator<Item = ItemStack> {
    (0..caps.div_ceil(64)).filter_map(move |n| ItemStack::new(cap, (caps - n * 64).min(64)))
}

/// The side that looks at a player turned `yaw`.
fn front(yaw: f32) -> &'static str {
    let turns = (yaw / 90.0).round().rem_euclid(4.0) as usize;
    ["north", "east", "south", "west"][turns % 4]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_saved_whole() {
        let tip_box = TipBox {
            owner: Some(0x59ec_5a3b_0000_0000_0000_0000_0000_0001),
            name: "Zoé".to_owned(),
            caps: 2304,
        };
        assert_eq!(TipBox::read(&tip_box.data()), tip_box);
        // `/setblock`: nobody's, and empty.
        assert_eq!(TipBox::read(&Compound::new()), TipBox::default());
        let nobody = TipBox::default();
        assert_eq!(TipBox::read(&nobody.data()), nobody);
    }

    #[test]
    fn a_held_click_does_one_thing() {
        assert!(!held(None, true, 100));
        assert!(!held(Some((true, 96)), true, 100), "cap after cap");
        assert!(held(Some((true, 96)), false, 100), "the last cap is in");
        assert!(held(Some((false, 96)), true, 100), "the caps are in hand");
        assert!(!held(Some((true, 90)), false, 100));
        assert!(
            !held(Some((true, 500)), false, 100),
            "another world's clock"
        );
    }

    #[test]
    fn the_closest_box_counts_alone() {
        let boxes = [[10, 64, 0], [-4, 64, 0], [0, 90, 0]];
        let near = |reach| nearest(boxes.into_iter(), [0.5, 64.5, 0.5], reach);
        assert_eq!(near(16.0), Some([-4, 64, 0]));
        assert_eq!(near(3.0), None);
    }

    #[test]
    fn it_fills_up() {
        assert_eq!(
            [0, 1, 16, 17, 64, 65, MOST].map(fill),
            ["0", "1", "1", "2", "2", "3", "3"]
        );
    }

    /// The files `scripts/dessiner-boite.py` made.
    #[test]
    fn every_fill_has_its_state() {
        let root = env!("CARGO_MANIFEST_DIR");
        let read = |path: &str| std::fs::read_to_string(format!("{root}/{path}")).unwrap();
        let states = read("assets/instruments/blockstates/tip_box.json");
        for facing in ["north", "east", "south", "west"] {
            for fill in ["0", "1", "2", "3"] {
                assert!(states.contains(&format!("\"facing={facing},fill={fill}\"")));
            }
        }
        let block = read("data/instruments/horizon/block/tip_box.json");
        assert!(block.contains("\"IMMOVEABLE\""));
        let loot = read("data/instruments/loot_table/blocks/tip_box.json");
        assert!(loot.contains(ID) && !loot.contains("components"));
    }
}
