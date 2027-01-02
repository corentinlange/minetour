//! Instrument cases, in four sizes. Right click opens the one in your hand
//! or in your inventory; sneak and right click puts it down, where everyone
//! can open it. What is in a case follows it: in the stack's own
//! `minecraft:container` when it is an item, in the block's slots when it is
//! on the ground.
//!
//! Installed on the server and on every client (`side = "both"`): the server
//! moves every item; the clients lay out the screens and ask.
mod bag;
mod clicks;
mod client;
mod ground;

use mod_api::{
    BlockEntityPart, BlockPart, BlockState, CanFitInsideContainerItemsEvent, ClientHost,
    ContainerMouseInputPreEvent, Flow, Hand, Hooks, Host, HostSide, IPayloadContext,
    IPayloadHandler, InteractionResult, InventoryMoveItemEvent, ItemKey, ItemPart,
    ItemTooltipEvent, LevelHost, LevelRandomHost, LoopContext, MenuClickedEvent, MenuClosedEvent,
    MenuContainer, MenuPart, MenuScreenEvent, MenuSlotRulesEvent, ModContainer,
    ModContainerViewersEvent, PayloadBytes, PayloadHandleError, PayloadId,
    PreRemoveSideEffectsEvent, Registrar, RegistrationContext, Screen, ScreenEvent, ServerHost,
    ServerStartedEvent, SetPlacedByEvent, StateForPlacementEvent, UseItemEvent, UseOnEvent,
};
use std::sync::{Arc, OnceLock};

/// Each case's id, the same for the item, the block and the menu, and its
/// slots.
pub(crate) const SIZES: [(&str, usize); 4] = [
    ("cases:small_case", 9),
    ("cases:medium_case", 18),
    ("cases:large_case", 27),
    ("cases:huge_case", 36),
];
const DYES: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];
/// Asks the server to open the case in an inventory slot.
pub(crate) const OPEN: &str = "cases:open";

pub(crate) struct Keys {
    cases: [ItemKey; 4],
    shulker_boxes: Vec<ItemKey>,
}

impl Keys {
    fn new(mut key: impl FnMut(&str) -> ItemKey) -> Self {
        let mut shulker_boxes = vec![key("minecraft:shulker_box")];
        shulker_boxes.extend(DYES.map(|dye| key(&format!("minecraft:{dye}_shulker_box"))));
        Self {
            cases: SIZES.map(|(id, _)| key(id)),
            shulker_boxes,
        }
    }
}

static KEYS: OnceLock<Keys> = OnceLock::new();

/// Which of `SIZES` `item` is.
pub(crate) fn size_of(item: ItemKey) -> Option<usize> {
    KEYS.get()?.cases.iter().position(|case| *case == item)
}

pub(crate) fn item_of(size: usize) -> Option<ItemKey> {
    KEYS.get()?.cases.get(size).copied()
}

/// No case in a case, and no shulker box: contents don't nest without end.
pub(crate) fn may_hold(item: ItemKey) -> bool {
    size_of(item).is_none()
        && KEYS
            .get()
            .is_none_or(|keys| !keys.shulker_boxes.contains(&item))
}

/// The screen of a case, laid out as a chest of as many rows.
fn screen(id: &str) -> Option<Screen> {
    let (_, slots) = SIZES.into_iter().find(|(case, _)| *case == id)?;
    let rows = (slots / 9) as f32;
    let at = |n| [8.0 + 18.0 * (n % 9) as f32, 18.0 + 18.0 * (n / 9) as f32];
    Some(Screen {
        width: 176.0,
        height: 114.0 + 18.0 * rows,
        slots: (0..slots).map(|n| Some(at(n))).collect(),
        inventory_y: 31.0 + 18.0 * rows,
        inventory_x: 8.0,
        own_labels: false,
        own_background: false,
        recipe_book: None,
        recipe_book_toggle: None,
    })
}

#[derive(Default)]
struct Cases;

#[mod_api::horizon_mod]
impl Hooks for Cases {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let ids = SIZES.map(|(id, _)| id);
        let keys = KEYS.get_or_init(|| Keys::new(|id| r.item_key(id)));
        for (n, (id, slots)) in SIZES.into_iter().enumerate() {
            let block = r.block_key(id);
            r.item_part(keys.cases[n], Carried);
            r.item_container(&keys.cases[n], move |_: &dyn Host| Some(slots as u32));
            // No face: hoppers leave a case alone.
            r.block_container(
                &block,
                ModContainer {
                    slots,
                    menu: Some(id.to_owned()),
                    ..ModContainer::default()
                },
            );
            r.block_container_keeps_contents(&block);
            r.menu_part(id, Slots);
        }
        let kind = r.block_entity_type("case").blocks(&ids).build();
        r.block_entity_part(&kind, Down)
            .expect("cases: the part attaches to the mod's own type");
        r.place_provider(bag::PLACE, Arc::new(bag::Inventory));
        let mut events = r.payload_handlers();
        events
            .registrar("1")
            .play_to_server(PayloadId(OPEN.into()), Arc::new(Asked));
    }

    // ---- Server ----

    fn server_started(&self, host: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        ground::learn_ids(&*host);
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent) {
        clicks::clicked(host, event);
    }

    fn menu_closed(&self, _: &mut dyn ServerHost, event: &mut MenuClosedEvent) {
        bag::closed(event.uuid, event.window);
    }

    /// A hopper asks no one before it fills a shulker box: a case stays out.
    fn inventory_move_item(&self, host: &dyn Host, event: &mut InventoryMoveItemEvent<'_>) -> Flow {
        if SIZES.iter().any(|(id, _)| *id == event.item) && ground::into_shulker(host, event) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn mod_container_viewers(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ModContainerViewersEvent<'_>,
    ) {
        ground::viewers(host, event);
    }

    // ---- Client ----

    fn container_mouse_input_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ContainerMouseInputPreEvent,
    ) -> Flow {
        client::pressed(host, event)
    }

    fn item_tooltip(&self, _: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        client::tooltip(event);
    }
}

/// A player's click on a case in their inventory.
struct Asked;

impl IPayloadHandler for Asked {
    fn handle(
        &self,
        payload: PayloadBytes,
        cx: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        // A malformed message is ignored: failing would end the player's session.
        if let [slot] = payload.0[..]
            && let Some(slot) = bag::place_slot(slot.into())
            && let Ok(player) = cx.player()
            && let Ok(host) = cx.server_host()
        {
            bag::open(host, player, slot);
        }
        Ok(())
    }
}

/// The server opens it, and the client waits for the menu.
fn open_held(host: HostSide, player: u128, hand: Hand) -> InteractionResult {
    if let HostSide::Server(host) = host
        && let Some(player) = host.player(player)
    {
        bag::open_hand(host, player, hand);
    }
    InteractionResult::Consume
}

/// A case as an item.
struct Carried;

#[mod_api::horizon_part]
impl ItemPart for Carried {
    /// Standing, a click on a block opens the case as one in the air does.
    /// Sneaking, the game puts the block down.
    fn use_on(&self, mut host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let sneaking = {
            let host: &dyn Host = match &host {
                HostSide::Server(host) => &**host,
                HostSide::Client(host) => &**host,
            };
            let player = host.player(event.player)?;
            player.entity().is_shift_key_down(host) == Some(true)
        };
        (!sneaking).then(|| open_held(host.reborrow(), event.player, event.hand))
    }

    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        Some(open_held(host, event.player, event.hand))
    }

    /// Not in a shulker box, a bundle or another case.
    fn can_fit_inside_container_items(
        &self,
        _: &dyn LoopContext,
        event: &mut CanFitInsideContainerItemsEvent<'_>,
    ) {
        event.fits = false;
    }
}

/// A case on the ground.
struct Down;

#[mod_api::horizon_part]
impl BlockPart for Down {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let front = ground::front(event.context.yaw);
        Some(Some(level.state_with_property(
            event.state,
            "facing",
            front,
        )?))
    }

    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        if let Some(stack) = event.stack {
            ground::unpack(host, event.level, event.pos, stack);
        }
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Down {
    fn screen(&self, _: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        screen(event.block)
    }

    /// However it goes, it drops as an item, with what is in it.
    fn pre_remove_side_effects(
        &self,
        level: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        let case = level.state_block(event.state).unwrap_or_default();
        let (saved, slots) = (&event.entity.nbt, event.entity.items.clone());
        event.drops.extend(ground::packed(case, saved, slots));
    }
}

/// The menus: on the ground and in the inventory alike.
struct Slots;

#[mod_api::horizon_part]
impl MenuPart for Slots {
    fn menu_screen(&self, _: &dyn ClientHost, event: &mut MenuScreenEvent<'_>) -> Option<Screen> {
        screen(event.menu)
    }

    fn menu_slot_rules(&self, _: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container == MenuContainer::Main {
            event.may_place &= may_hold(event.stack.item());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The files `scripts/dessiner-etuis.py` made say the same sizes.
    #[test]
    fn every_size_has_its_files() {
        let root = env!("CARGO_MANIFEST_DIR");
        let read = |path: String| std::fs::read_to_string(format!("{root}/{path}")).unwrap();
        for (id, slots) in SIZES {
            let name = id.strip_prefix("cases:").unwrap();
            let menu = read(format!("data/cases/horizon/menu/{name}.json"));
            assert!(menu.contains(&format!("\"slots\": {slots}")), "{name}");
            let block = read(format!("data/cases/horizon/block/{name}.json"));
            assert!(block.contains("\"minecraft:max_stack_size\": 1"), "{name}");
            assert!(block.contains("\"IMMOVEABLE\""), "{name}");
            let loot = read(format!("data/cases/loot_table/blocks/{name}.json"));
            assert!(loot.contains("\"pools\": []"), "{name}: the part drops it");
            read(format!("data/cases/recipe/{name}.json"));
            for language in ["fr_fr", "en_us"] {
                let lang = read(format!("assets/cases/lang/{language}.json"));
                assert!(lang.contains(&format!("\"block.cases.{name}\"")), "{name}");
            }
        }
    }

    #[test]
    fn a_screen_has_every_slot_of_its_case() {
        for (id, slots) in SIZES {
            let screen = screen(id).unwrap();
            assert_eq!(screen.slots.len(), slots);
            let last = screen.slots[slots - 1].unwrap();
            assert!(last[1] + 18.0 < screen.inventory_y);
            assert!(screen.inventory_y + 58.0 + 18.0 < screen.height);
        }
        assert!(screen("minecraft:chest").is_none());
    }
}

/// What the tests of every module share: a fake world which has stone, a
/// bow, the shulker boxes and the cases.
#[cfg(test)]
mod fake {
    use super::*;
    use mod_api::__private::{ModPhase, PhaseOwner};
    use mod_api::testing::{FakeHost, with_mods};
    use mod_api::{Compound, Identifier, ItemStack, Tag};

    pub fn with_host<R>(test: impl FnOnce(&mut FakeHost) -> R) -> R {
        with_mods([].into(), || {
            let _world = PhaseOwner::scope(ModPhase::World);
            let mut host = FakeHost::new();
            let mut ids: Vec<String> = SIZES.map(|(id, _)| id.to_owned()).to_vec();
            ids.extend(["stone", "bow", "shulker_box"].map(|id| format!("minecraft:{id}")));
            ids.extend(DYES.map(|dye| format!("minecraft:{dye}_shulker_box")));
            let ids = ids.iter().map(|id| Identifier::parse(id).unwrap());
            host.registries.resolve_items(ids).unwrap();
            // The same for every test: each resolves the same items.
            KEYS.get_or_init(|| Keys::new(|id| item(&host, id, 1).item()));
            test(&mut host)
        })
    }

    pub fn item(host: &FakeHost, id: &str, count: u32) -> ItemStack {
        let host: &dyn Host = host;
        let key = host.item_key(&Identifier::parse(id).unwrap()).unwrap();
        ItemStack::new(key, count).unwrap()
    }

    /// A case with `held` in its slots, as the game writes it.
    pub fn case(host: &FakeHost, id: &str, held: &[(i32, &ItemStack)]) -> ItemStack {
        let entry = |(slot, stack): &(i32, &ItemStack)| {
            let item = stack.to_nbt(host).unwrap();
            let fields: Compound = [
                ("slot".into(), Tag::Int(*slot)),
                ("item".into(), Tag::Compound(item)),
            ]
            .into();
            Tag::Compound(fields)
        };
        let mut case = item(host, id, 1);
        if !held.is_empty() {
            let held = Tag::List(held.iter().map(entry).collect());
            case.set_components([("minecraft:container".into(), held)].into())
                .unwrap();
        }
        case
    }
}
