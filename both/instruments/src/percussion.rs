//! The drums' accessories, and the hand percussions' hits.
//!
//! A snare drum or a bass drum carries up to five accessories: a cowbell,
//! cymbals, a hi-hat… It has one slot, and one more for each level of the
//! Panoplie enchantment. An accessory is mounted at the anvil (the drum on
//! the left, the accessory on the right) and taken off at the grindstone
//! (the drum alone: its last accessory comes off and stays in the
//! grindstone). Alt + 1 to 5 plays the accessory in that slot, with Shift
//! the hi-hat open. The accessories mounted are kept, in their slots'
//! order, in the item's `minecraft:custom_data` under `ACCESSORIES_KEY`.
use crate::instrument::{ACCESSORY_HITS, Hit, Instrument, Sound};
use mod_api::item::item_stack::Component;
use mod_api::item::menu::{AnvilUpdate, GrindstonePlace, GrindstoneTake};
use mod_api::serde_json::Value;
use mod_api::{
    BlockEntityDrawContext, ClientHost, Compound, Hand, Host, ItemKey, ItemStack, LivingRef,
    ModelRef, PlayerRef, Registrar, Tag, Text,
};
use std::sync::{LazyLock, Mutex, OnceLock};

/// The most accessories a drum carries.
pub const SLOTS: usize = 5;
/// The enchantment that opens a slot a level, I to IV.
pub const PANOPLIE: &str = "instruments:panoplie";
/// Where the accessories are kept in the item's `minecraft:custom_data`.
pub const ACCESSORIES_KEY: &str = "instruments:accessories";

/// Something to mount on a drum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Accessory {
    Cowbell,
    Crash,
    Ride,
    HiHat,
    Splash,
    Woodblock,
    Tambourine,
    Agogo,
}

impl Accessory {
    pub const ALL: [Accessory; 8] = [
        Accessory::Cowbell,
        Accessory::Crash,
        Accessory::Ride,
        Accessory::HiHat,
        Accessory::Splash,
        Accessory::Woodblock,
        Accessory::Tambourine,
        Accessory::Agogo,
    ];

    /// Its id, kept on the drum: its first hit's in `ACCESSORY_HITS`.
    pub fn id(self) -> &'static str {
        self.hits()[0]
    }

    /// Its hits, as `ACCESSORY_HITS` and the tunes name them: the hi-hat
    /// closed, then open.
    pub fn hits(self) -> &'static [&'static str] {
        match self {
            Accessory::Cowbell => &["cloche"],
            Accessory::Crash => &["crash"],
            Accessory::Ride => &["ride"],
            Accessory::HiHat => &["charleston", "charleston_ouvert"],
            Accessory::Splash => &["splash"],
            Accessory::Woodblock => &["woodblock"],
            Accessory::Tambourine => &["tambourin"],
            Accessory::Agogo => &["agogo"],
        }
    }

    /// Its item's path: `instruments:<item>`.
    pub fn item(self) -> &'static str {
        match self {
            Accessory::Cowbell => "cowbell",
            Accessory::Crash => "crash_cymbal",
            Accessory::Ride => "ride_cymbal",
            Accessory::HiHat => "hi_hat",
            Accessory::Splash => "splash_cymbal",
            Accessory::Woodblock => "woodblock",
            Accessory::Tambourine => "jingle_ring",
            Accessory::Agogo => "agogo",
        }
    }

    /// Its name, in French.
    pub fn name(self) -> &'static str {
        match self {
            Accessory::Cowbell => "Cloche",
            Accessory::Crash => "Cymbale crash",
            Accessory::Ride => "Cymbale ride",
            Accessory::HiHat => "Charleston",
            Accessory::Splash => "Cymbale splash",
            Accessory::Woodblock => "Wood-block",
            Accessory::Tambourine => "Tambourin de batterie",
            Accessory::Agogo => "Agogo",
        }
    }

    pub fn from_id(id: &str) -> Option<Accessory> {
        Accessory::ALL.into_iter().find(|a| a.id() == id)
    }
}

/// The number of hit `id` in `ACCESSORY_HITS`, as `Sound::Extra` carries it.
pub fn hit_number(id: &str) -> Option<u8> {
    ACCESSORY_HITS
        .iter()
        .position(|h| *h == id)
        .map(|n| n as u8)
}

// ---- What a drum carries ----

/// A drum's slot, as the instrument's panel shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Mounted(Accessory),
    /// Open, empty.
    Free,
    /// Needs one more level of Panoplie.
    Locked,
}

/// The five slots of the drum `stack`, in order (Alt + 1 to 5); empty for
/// anything else.
pub fn accessories(stack: &ItemStack) -> Vec<Slot> {
    if !takes_accessories(stack) {
        return Vec::new();
    }
    slots(&mounted(stack), open_slots(stack))
}

/// Five slots: those `on` the drum, then free ones up to `open`, then locked.
fn slots(on: &[Accessory], open: usize) -> Vec<Slot> {
    (0..SLOTS)
        .map(|n| match on.get(n) {
            Some(a) => Slot::Mounted(*a),
            None if n < open => Slot::Free,
            None => Slot::Locked,
        })
        .collect()
}

/// "Panoplie II": the level that opens slot `number` (2 to 5).
pub fn opened_by(number: usize) -> &'static str {
    ["Panoplie I", "Panoplie II", "Panoplie III", "Panoplie IV"][number.clamp(2, 5) - 2]
}

/// The slots open on `stack`: one, and one a level of Panoplie.
pub fn open_slots(stack: &ItemStack) -> usize {
    1 + usize::from(crate::server::enchantment_level(stack, PANOPLIE).min(4))
}

/// The accessories mounted on `stack`, slot 1 first.
pub fn mounted(stack: &ItemStack) -> Vec<Accessory> {
    let Some(data) = stack.get(&CustomData) else {
        return Vec::new();
    };
    let Some((_, Tag::List(ids))) = data
        .iter()
        .find(|(k, _)| k.to_string_lossy() == ACCESSORIES_KEY)
    else {
        return Vec::new();
    };
    ids.iter()
        .filter_map(|t| match t {
            Tag::String(id) => Accessory::from_id(&id.to_string_lossy()),
            _ => None,
        })
        .take(SLOTS)
        .collect()
}

/// The hits `stack` can play, a bit each by their number in
/// `ACCESSORY_HITS` (as `Quality::accessories` carries them).
pub fn hits_mask(stack: &ItemStack) -> u16 {
    let mut mask = 0;
    for accessory in mounted(stack) {
        for hit in accessory.hits() {
            if let Some(n) = hit_number(hit) {
                mask |= 1 << n;
            }
        }
    }
    mask
}

/// Whether the drum `stack` has the accessory that plays hit number `n`.
pub fn has_hit(stack: &ItemStack, n: u8) -> bool {
    n < 16 && hits_mask(stack) & (1 << n) != 0
}

/// Whether `player` holds a drum with the accessory of hit number `n`.
pub fn held_has(host: &dyn Host, player: PlayerRef, n: u8) -> bool {
    LivingRef::new(player.entity())
        .hand_item(host, Hand::Main)
        .is_some_and(|stack| has_hit(&stack, n))
}

/// `stack` with `accessories` mounted instead of what it had.
pub fn with_mounted(stack: &ItemStack, accessories: &[Accessory]) -> ItemStack {
    let mut stack = stack.clone();
    let mut data = stack.get(&CustomData).unwrap_or_default();
    data.retain(|k, _| k.to_string_lossy() != ACCESSORIES_KEY);
    if !accessories.is_empty() {
        let ids = accessories
            .iter()
            .map(|a| Tag::String(a.id().into()))
            .collect();
        data.insert(ACCESSORIES_KEY.into(), Tag::List(ids));
    }
    if data.is_empty() {
        stack.remove(&CustomData);
    } else {
        let _ = stack.set(&CustomData, data);
    }
    stack
}

fn takes_accessories(stack: &ItemStack) -> bool {
    crate::server::identify(stack).is_some_and(|(i, _)| i.takes_accessories())
}

/// `minecraft:custom_data`, read and written whole.
struct CustomData;

impl Component for CustomData {
    type Value = Compound;

    fn id(&self) -> &str {
        "minecraft:custom_data"
    }

    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value {
            Tag::Compound(c) => Some(c.clone()),
            _ => None,
        }
    }

    fn encode(&self, value: Compound) -> Tag {
        Tag::Compound(value)
    }
}

// ---- Playing ----

/// What Alt + `number` plays on the drum `stack`: the first hit of the
/// accessory in that slot, its second (the hi-hat open) with `shift`; or
/// why nothing, in French.
pub fn slot_hit(stack: &ItemStack, number: usize, shift: bool) -> Result<Sound, String> {
    slot_sound(&accessories(stack), number, shift)
}

fn slot_sound(slots: &[Slot], number: usize, shift: bool) -> Result<Sound, String> {
    match slots.get(number.wrapping_sub(1)) {
        Some(Slot::Mounted(a)) => {
            let hits = a.hits();
            let hit = if shift { hits[hits.len() - 1] } else { hits[0] };
            hit_number(hit)
                .map(Sound::Extra)
                .ok_or_else(|| format!("{} : pas de son.", a.name()))
        }
        Some(Slot::Free) => Err(format!(
            "Emplacement {number} vide : monte un accessoire à l'enclume."
        )),
        Some(Slot::Locked) => Err(format!(
            "Emplacement {number} fermé : il faut {}.",
            opened_by(number)
        )),
        None => Err("Les accessoires vont sur Alt + 1 à 5.".to_owned()),
    }
}

/// The hand percussions' hits as a tune writes them, one letter each.
pub const HAND_TOKENS: [(Instrument, &str, Hit); 19] = [
    (Instrument::Tambourine, "T", Hit::TambourineStrike),
    (Instrument::Tambourine, "t", Hit::TambourineTap),
    (Instrument::Tambourine, "s", Hit::TambourineShake),
    (Instrument::Tambourine, "r", Hit::TambourineRoll),
    (Instrument::Maracas, "M", Hit::MaracasDown),
    (Instrument::Maracas, "m", Hit::MaracasUp),
    (Instrument::Maracas, "d", Hit::MaracasDouble),
    (Instrument::Maracas, "r", Hit::MaracasRoll),
    (Instrument::Triangle, "O", Hit::TriangleOpen),
    (Instrument::Triangle, "o", Hit::TriangleSoft),
    (Instrument::Triangle, "x", Hit::TriangleMuted),
    (Instrument::Triangle, "r", Hit::TriangleRoll),
    (Instrument::Claves, "C", Hit::ClavesStrike),
    (Instrument::Claves, "c", Hit::ClavesSoft),
    (Instrument::Claves, "H", Hit::ClavesHigh),
    (Instrument::Guiro, "L", Hit::GuiroLong),
    (Instrument::Guiro, "s", Hit::GuiroShort),
    (Instrument::Guiro, "F", Hit::GuiroFast),
    (Instrument::Guiro, "g", Hit::GuiroScratch),
];

/// The hand percussion `instrument`'s hit written `token` in a tune.
pub fn hand_hit(instrument: Instrument, token: &str) -> Option<Hit> {
    HAND_TOKENS
        .iter()
        .find(|(i, t, _)| *i == instrument && *t == token)
        .map(|(_, _, hit)| *hit)
}

/// A hand percussion's wrong hit: its softest one.
pub fn missed(instrument: Instrument) -> Hit {
    match instrument {
        Instrument::Maracas => Hit::MaracasUp,
        Instrument::Triangle => Hit::TriangleMuted,
        Instrument::Claves => Hit::ClavesSoft,
        Instrument::Guiro => Hit::GuiroShort,
        _ => Hit::TambourineTap,
    }
}

// ---- Mounting and taking off ----

/// The accessories' items, found at registration.
static ITEMS: OnceLock<Vec<(ItemKey, Accessory)>> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let items = Accessory::ALL
        .into_iter()
        .map(|a| (r.item_key(&format!("instruments:{}", a.item())), a))
        .collect();
    let _ = ITEMS.set(items);
}

fn accessory_item(stack: &ItemStack) -> Option<Accessory> {
    ITEMS
        .get()?
        .iter()
        .find(|(key, _)| *key == stack.item())
        .map(|(_, a)| *a)
}

/// What the anvil makes of a drum and an accessory: the drum with it in
/// its next slot, if one is open and it doesn't have that one yet.
pub fn mount(drum: &ItemStack, accessory: Accessory) -> Option<ItemStack> {
    if !takes_accessories(drum) {
        return None;
    }
    let mut on = mounted(drum);
    if on.len() >= open_slots(drum) || on.contains(&accessory) {
        return None;
    }
    on.push(accessory);
    Some(with_mounted(drum, &on))
}

/// `anvil_update`: a drum on the left, an accessory on the right, for a
/// level; the accessory is used up.
pub fn anvil(update: &mut AnvilUpdate) {
    let Some(accessory) = update.right.as_ref().and_then(accessory_item) else {
        return;
    };
    let Some(drum) = mount(&update.left, accessory) else {
        return;
    };
    update.output = Some(drum);
    update.xp_cost = 1;
    update.material_cost = 1;
}

/// The drum alone in the grindstone, and which input it is in (true: the
/// top one), if it carries an accessory.
fn in_grindstone(top: Option<&ItemStack>, bottom: Option<&ItemStack>) -> Option<(ItemStack, bool)> {
    let (stack, is_top) = match (top, bottom) {
        (Some(s), None) => (s, true),
        (None, Some(s)) => (s, false),
        _ => return None,
    };
    (takes_accessories(stack) && !mounted(stack).is_empty()).then(|| (stack.clone(), is_top))
}

/// `grindstone_place`: a drum alone loses its last accessory, and nothing
/// else (its enchantments stay).
pub fn grindstone_place(place: &mut GrindstonePlace) {
    let Some((drum, _)) = in_grindstone(place.top.as_ref(), place.bottom.as_ref()) else {
        return;
    };
    let mut on = mounted(&drum);
    on.pop();
    place.output = Some(with_mounted(&drum, &on));
    place.xp = 0;
}

/// `grindstone_take`: the accessory taken off stays where the drum was.
pub fn grindstone_take(take: &mut GrindstoneTake) {
    let Some((drum, is_top)) = in_grindstone(take.top.as_ref(), take.bottom.as_ref()) else {
        return;
    };
    let Some(last) = mounted(&drum).pop() else {
        return;
    };
    let key = ITEMS
        .get()
        .and_then(|items| items.iter().find(|(_, a)| *a == last))
        .map(|(key, _)| *key);
    let Some(stack) = key.and_then(|k| ItemStack::new(k, 1)) else {
        return;
    };
    take.xp = 0;
    if is_top {
        take.new_top = Some(stack);
    } else {
        take.new_bottom = Some(stack);
    }
}

// ---- What a player sees ----

/// The tooltip's line for a drum (its accessories and its slots) or for
/// an accessory (where it goes).
pub fn tooltip(stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
    let gray = |text: &str| {
        let mut line = Text::literal(text);
        line.style.color = Some("gray".to_owned());
        (line, u32::MAX)
    };
    if accessory_item(stack).is_some() {
        lines.push(gray("Se monte à l'enclume sur une caisse claire"));
        lines.push(gray("ou une grosse caisse ; s'ôte à la meule."));
        return;
    }
    let slots = accessories(stack);
    if slots.is_empty() {
        return;
    }
    let names: Vec<&str> = mounted(stack).iter().map(|a| a.name()).collect();
    let free = slots.iter().filter(|s| **s == Slot::Free).count();
    let mut text = if names.is_empty() {
        "Accessoires : aucun".to_owned()
    } else {
        format!("Accessoires : {}", names.join(", "))
    };
    if free > 0 {
        let s = if free > 1 { "s" } else { "" };
        text += &format!(" ({free} emplacement{s} libre{s})");
    }
    lines.push(gray(&text));
}

/// Where the accessories go on a drum, in its model's texels: the point
/// an accessory's model has at (8, 8, 8), and its turns (degrees, x, then
/// y, then z). From the drum's pose (`mounts`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Mount {
    at: [f32; 3],
    rotation: [f32; 3],
}

static MOUNTS: LazyLock<Vec<Vec<Mount>>> = LazyLock::new(|| {
    crate::poses::FILES
        .iter()
        .map(|text| {
            let pose: Value = mod_api::serde_json::from_str(text).unwrap_or_default();
            pose["mounts"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|m| {
                    Some(Mount {
                        at: three(&m["at"])?,
                        rotation: three(&m["rotation"]).unwrap_or_default(),
                    })
                })
                .collect()
        })
        .collect()
});

fn three(v: &Value) -> Option<[f32; 3]> {
    let a = v.as_array().filter(|a| a.len() == 3)?;
    Some([0, 1, 2].map(|i| a[i].as_f64().unwrap_or(0.0) as f32))
}

/// The accessories' models, after each resource reload.
static MODELS: Mutex<Vec<(Accessory, ModelRef)>> = Mutex::new(Vec::new());

fn model_id(accessory: Accessory) -> String {
    format!("instruments:item/accessory_{}", accessory.id())
}

/// `standalone_models`: the accessories, drawn on the drums.
pub fn standalone_models(models: &mut Vec<String>) {
    models.extend(Accessory::ALL.map(model_id));
}

/// `model_baking_completed`: the accessories' models again.
pub fn baked(host: &dyn ClientHost) {
    let mut found = Vec::new();
    for accessory in Accessory::ALL {
        let id = model_id(accessory);
        let model = mod_api::Identifier::parse(&id)
            .ok()
            .and_then(|id| host.render_assets().model(&id).ok());
        match model {
            Some(model) => found.push((accessory, model)),
            None => log::warn!("instruments: no model {id}"),
        }
    }
    *MODELS.lock().unwrap_or_else(|e| e.into_inner()) = found;
}

/// Draws the accessories mounted on the drum `stack`, from the drum's
/// model's corner (texels / 16, as its parts are drawn).
pub fn draw_mounted(
    draw: &mut dyn BlockEntityDrawContext,
    instrument: Instrument,
    stack: &ItemStack,
) {
    if !instrument.takes_accessories() {
        return;
    }
    let on = mounted(stack);
    if on.is_empty() {
        return;
    }
    let models = MODELS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(mounts) = MOUNTS.get(usize::from(instrument.index())) else {
        return;
    };
    for (accessory, mount) in on.iter().zip(mounts) {
        let Some((_, model)) = models.iter().find(|(a, _)| a == accessory) else {
            continue;
        };
        draw.push();
        draw.translate(mount.at.map(|v| v / 16.0));
        for (axis, degrees) in mount.rotation.into_iter().enumerate() {
            if degrees != 0.0 {
                let mut a = [0.0; 3];
                a[axis] = 1.0;
                draw.rotate_about(a, degrees, [0.0; 3]);
            }
        }
        draw.translate([-0.5; 3]);
        let _ = draw.model(*model, 0xFFFF_FFFF);
        draw.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_accessory_hit_belongs_to_one_accessory() {
        for (n, id) in ACCESSORY_HITS.iter().enumerate() {
            let owners: Vec<_> = Accessory::ALL
                .into_iter()
                .filter(|a| a.hits().contains(id))
                .collect();
            assert_eq!(owners.len(), 1, "{id}");
            assert_eq!(hit_number(id), Some(n as u8));
        }
        for accessory in Accessory::ALL {
            assert_eq!(Accessory::from_id(accessory.id()), Some(accessory));
        }
        assert_eq!(hit_number("cymbale"), None);
    }

    #[test]
    fn hand_tokens_are_the_instruments_hits() {
        for instrument in Instrument::ALL {
            let tokens: Vec<Hit> = HAND_TOKENS
                .iter()
                .filter(|(i, _, _)| *i == instrument)
                .map(|(_, _, h)| *h)
                .collect();
            if !instrument.is_hand() {
                assert!(tokens.is_empty());
            } else {
                assert_eq!(tokens, instrument.hits(), "{instrument:?}");
                assert!(instrument.hits().contains(&missed(instrument)));
            }
        }
        assert_eq!(hand_hit(Instrument::Guiro, "L"), Some(Hit::GuiroLong));
        assert_eq!(hand_hit(Instrument::Guiro, "T"), None);
    }

    #[test]
    fn slots_open_with_panoplie_and_play_what_is_on_them() {
        use Accessory::*;
        // No Panoplie: one slot.
        let bare = slots(&[], 1);
        assert_eq!(bare[0], Slot::Free);
        assert!(bare[1..].iter().all(|s| *s == Slot::Locked));
        // Panoplie II, a cowbell and a hi-hat on.
        let kit = slots(&[Cowbell, HiHat], 3);
        assert_eq!(
            kit,
            [
                Slot::Mounted(Cowbell),
                Slot::Mounted(HiHat),
                Slot::Free,
                Slot::Locked,
                Slot::Locked
            ]
        );
        assert_eq!(slot_sound(&kit, 1, false), Ok(Sound::Extra(0)));
        // The hi-hat: closed, open with Shift.
        assert_eq!(slot_sound(&kit, 2, false), Ok(Sound::Extra(3)));
        assert_eq!(slot_sound(&kit, 2, true), Ok(Sound::Extra(4)));
        assert_eq!(slot_sound(&kit, 1, true), Ok(Sound::Extra(0)));
        assert!(slot_sound(&kit, 3, false).unwrap_err().contains("vide"));
        assert!(
            slot_sound(&kit, 4, false)
                .unwrap_err()
                .contains("Panoplie III")
        );
        assert!(
            slot_sound(&kit, 5, false)
                .unwrap_err()
                .contains("Panoplie IV")
        );
        assert!(slot_sound(&kit, 6, false).is_err());
        assert!(slot_sound(&[], 1, false).is_err());
    }

    #[test]
    fn the_drums_say_where_their_accessories_go() {
        for instrument in Instrument::ALL {
            let mounts = &MOUNTS[usize::from(instrument.index())];
            if instrument.takes_accessories() {
                assert_eq!(mounts.len(), SLOTS, "{instrument:?}");
            } else {
                assert!(mounts.is_empty());
            }
        }
    }
}
