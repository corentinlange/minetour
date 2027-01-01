//! What a player wears, for the mod to draw on the limbs it moves: the game
//! would draw it where it posed the parts itself.
//!
//! A piece is read from its item's `equippable` component and the equipment
//! file it names (`assets/<ns>/equipment/<name>.json`), as the game does: any
//! armour with such a file is drawn, dyed, trimmed and glinting. One whose
//! textures aren't in the atlas is left to the game.
use crate::model::Armor;
use mod_api::serde_json::{Value, from_slice};
use mod_api::{
    BlockEntityDrawContext, ClientHost, ComponentId, EntityRef, EquipmentRenderSlot, EquipmentSlot,
    Identifier, ItemResource, ItemStack, PackType, Tag,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// The armour slots, from head to feet: the slot, the same for drawing, its
/// name in `equippable`, and the layer of its model.
pub const SLOTS: [(EquipmentSlot, EquipmentRenderSlot, &str, &str); 4] = [
    (
        EquipmentSlot::Head,
        EquipmentRenderSlot::Head,
        "head",
        "helmet",
    ),
    (
        EquipmentSlot::Chest,
        EquipmentRenderSlot::Chest,
        "chest",
        "chestplate",
    ),
    (
        EquipmentSlot::Legs,
        EquipmentRenderSlot::Legs,
        "legs",
        "leggings",
    ),
    (
        EquipmentSlot::Feet,
        EquipmentRenderSlot::Feet,
        "feet",
        "boots",
    ),
];
/// The stacks read are forgotten past this many.
const KEPT: usize = 512;

#[derive(Clone, Debug, PartialEq)]
struct Layer {
    sprite: String,
    /// `0xRRGGBB`.
    tint: u32,
    glint: bool,
}

/// An armour piece: its layers, the trim last.
#[derive(Debug, PartialEq)]
pub struct Piece {
    layers: Vec<Layer>,
}

/// What a slot holds, as it is drawn.
#[derive(Clone, Debug)]
pub enum Worn {
    Nothing,
    /// Armour the mod can draw.
    Piece(Arc<Piece>),
    /// Something the game hangs on the part: an elytra, a pumpkin, a head.
    Item,
    /// Armour only the game can draw.
    Foreign,
}

#[derive(Default)]
struct Wardrobe {
    models: Option<[Armor; 4]>,
    /// What each entity's slots held last, and how it is drawn.
    read: HashMap<(u32, usize), (ItemStack, Worn)>,
}

static WARDROBE: Mutex<Option<Wardrobe>> = Mutex::new(None);

fn wardrobe() -> MutexGuard<'static, Option<Wardrobe>> {
    WARDROBE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Reads the armour's models, when the resources are loaded or reloaded.
pub fn load(host: &dyn ClientHost) {
    let models = SLOTS.map(|(.., layer)| host.bake_layer(&format!("minecraft:player#{layer}")));
    let models = match models {
        [Some(a), Some(b), Some(c), Some(d)] => Some([&a, &b, &c, &d].map(Armor::new)),
        _ => None,
    };
    *wardrobe() = Some(Wardrobe {
        models,
        read: HashMap::new(),
    });
}

/// What someone wears and holds, by `EquipmentSlot`. From what the client
/// draws them with: a `LivingRef` answers for the window's own player only.
pub type Equipment = [Option<ItemStack>; 8];

pub fn equipment(host: &dyn ClientHost, entity: Option<EntityRef>) -> Equipment {
    entity
        .and_then(|e| host.client_living_snapshot(e))
        .and_then(|s| s.equipment)
        .unwrap_or_default()
}

/// How what `entity` wears is drawn, from head to feet.
pub fn worn(host: &dyn ClientHost, entity: u32, equipment: &Equipment) -> [Worn; 4] {
    std::array::from_fn(|i| {
        let Some(stack) = &equipment[SLOTS[i].0 as usize] else {
            return Worn::Nothing;
        };
        if let Some(w) = &*wardrobe()
            && let Some((last, worn)) = w.read.get(&(entity, i))
            && last.is_stackable_with(stack)
        {
            return worn.clone();
        }
        let worn = read(host, i, stack);
        if let Some(w) = &mut *wardrobe() {
            if w.read.len() >= KEPT {
                w.read.clear();
            }
            w.read.insert((entity, i), (stack.clone(), worn.clone()));
        }
        worn
    })
}

/// Draws the pieces on a person posed by `bones`, in the model's frame.
pub fn draw(
    draw: &mut dyn BlockEntityDrawContext,
    pieces: &[Option<Arc<Piece>>; 4],
    bones: &[crate::BonePose; 8],
    slim: bool,
) {
    let wardrobe = wardrobe();
    let Some(models) = wardrobe.as_ref().and_then(|w| w.models.as_ref()) else {
        return;
    };
    for (piece, model) in pieces.iter().zip(models) {
        let Some(piece) = piece else {
            continue;
        };
        let posed = model.posed(bones, slim);
        for layer in &piece.layers {
            draw.set_glint(layer.glint);
            draw.model_part(&posed, &layer.sprite, layer.tint);
        }
    }
    draw.set_glint(false);
}

/// How `stack` is drawn in slot `i`.
fn read(host: &dyn ClientHost, i: usize, stack: &ItemStack) -> Worn {
    let (.., slot, _) = SLOTS[i];
    // The head shows any item; elsewhere, one that isn't worn there doesn't.
    let unworn = if i == 0 { Worn::Item } else { Worn::Nothing };
    let item = ItemResource::of(stack);
    let value = |id| ComponentId::new(id).and_then(|id| item.value(host, &id));
    let Some(equippable) = value("minecraft:equippable") else {
        return unworn;
    };
    let text = |tag: &Tag, key| tag.get(key).and_then(string);
    let asset = text(&equippable, "asset_id").and_then(|a| Identifier::parse(&a).ok());
    let Some(asset) = asset.filter(|_| text(&equippable, "slot").as_deref() == Some(slot)) else {
        return unworn;
    };
    let file = format!("{}:equipment/{}.json", asset.namespace(), asset.path());
    let file: Option<Value> = Identifier::parse(&file)
        .ok()
        .and_then(|f| host.resource(PackType::ClientResources, &f))
        .and_then(|bytes| from_slice(&bytes).ok());
    let Some(file) = file else {
        return unworn;
    };
    let kind = if i == 2 {
        "humanoid_leggings"
    } else {
        "humanoid"
    };
    let has = |kind| {
        file["layers"][kind]
            .as_array()
            .is_some_and(|l| !l.is_empty())
    };
    if !has(kind) {
        return if has("wings") { Worn::Item } else { unworn };
    }
    let dye = value("minecraft:dyed_color").and_then(|d| color(&d));
    let trim = value("minecraft:trim")
        .and_then(|t| Some((text(&t, "material")?, text(&t, "pattern")?)))
        .map(|(material, pattern)| trim_sprite(&file, kind, &material, &pattern));
    let layers = layers(&file, kind, dye, trim, item.foil(host));
    let known = |sprite: &str| {
        let name = if sprite.contains(':') {
            sprite.to_owned()
        } else {
            format!("minecraft:{sprite}")
        };
        Identifier::parse(&name).is_ok_and(|s| host.gui_sprite(&s).is_some())
    };
    let models = wardrobe().as_ref().is_some_and(|w| w.models.is_some());
    // (A trim's sprite is made the frame after it is first seen.)
    let armour = layers.iter().filter(|l| !l.sprite.starts_with(TRIM));
    if !models || !armour.clone().all(|l| known(&l.sprite)) {
        return Worn::Foreign;
    }
    Worn::Piece(Arc::new(Piece { layers }))
}

fn string(tag: &Tag) -> Option<String> {
    match tag {
        Tag::String(s) => s.to_string().ok(),
        _ => None,
    }
}

/// A `dyed_color`, as `0xRRGGBB`.
fn color(tag: &Tag) -> Option<u32> {
    match tag {
        Tag::Int(rgb) => Some(*rgb as u32 & 0xFF_FFFF),
        _ => color(tag.get("rgb")?),
    }
}

/// `id` with its namespace.
fn full(id: &str) -> String {
    if id.contains(':') {
        id.to_owned()
    } else {
        format!("minecraft:{id}")
    }
}

/// The layers of an equipment file for `kind`, as `EquipmentLayerRenderer`
/// draws them: dyed where they can be, the glint on the trim, or on the first
/// layer without one.
fn layers(
    file: &Value,
    kind: &str,
    dye: Option<u32>,
    trim: Option<String>,
    foil: bool,
) -> Vec<Layer> {
    let mut out = Vec::new();
    for layer in file["layers"][kind].as_array().into_iter().flatten() {
        let Some(texture) = layer["texture"].as_str() else {
            continue;
        };
        let sprite = match texture.split_once(':') {
            Some((namespace, name)) if namespace != "minecraft" => {
                format!("{namespace}:entity/equipment/{kind}/{name}")
            }
            Some((_, name)) => format!("entity/equipment/{kind}/{name}"),
            None => format!("entity/equipment/{kind}/{texture}"),
        };
        let dyeable = &layer["dyeable"];
        let tint = if dyeable.is_null() {
            Some(0xFF_FFFF)
        } else {
            let undyed = dyeable["color_when_undyed"].as_i64();
            dye.or(undyed.map(|c| c as u32 & 0xFF_FFFF))
        };
        // A layer with no colour shows only when dyed.
        if let Some(tint) = tint {
            let glint = foil && trim.is_none() && out.is_empty();
            out.push(Layer {
                sprite,
                tint,
                glint,
            });
        }
    }
    if let Some(sprite) = trim {
        out.push(Layer {
            sprite,
            tint: 0xFF_FFFF,
            glint: foil,
        });
    }
    out
}

/// What the sprites the game makes for trims start with.
const TRIM: &str = "horizon/trim/";

/// The sprite the game makes for a trim. A client can't read the trim
/// registries: the pattern's texture and the material's palette are taken to
/// have their names, as the game's own all do.
fn trim_sprite(file: &Value, kind: &str, material: &str, pattern: &str) -> String {
    let (material, pattern) = (full(material), full(pattern));
    let named = |v: &Value, key: &str| v[key].as_str().map(full);
    let palette = |id: &str| match id.split_once(':') {
        Some((namespace, name)) => format!("{namespace}:trim/{name}"),
        None => id.to_owned(),
    };
    let over = file["trim_overrides"].as_array().into_iter().flatten();
    let over = over.into_iter().find(|o| {
        let when = &o["when"];
        when.is_object()
            && named(when, "material").is_none_or(|m| m == material)
            && named(when, "pattern").is_none_or(|p| p == pattern)
    });
    let (texture, palette) = match over {
        Some(o) => (
            named(o, "texture").unwrap_or(pattern),
            named(o, "palette").unwrap_or("-".into()),
        ),
        None => (pattern, palette(&material)),
    };
    let (namespace, name) = texture.split_once(':').unwrap_or(("minecraft", &texture));
    format!("{TRIM}{namespace}:trims/entity/{kind}/{name}/{palette}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEATHER: &str = r#"{"layers": {"humanoid": [
        {"texture": "minecraft:leather", "dyeable": {"color_when_undyed": -6265536}},
        {"texture": "minecraft:leather_overlay"},
        {"texture": "other:badge", "dyeable": {}}
    ]}}"#;
    const GOLD: &str = r#"{"layers": {"humanoid": [{"texture": "minecraft:gold"}]},
        "trim_overrides": [{"palette": "minecraft:trim/gold_darker", "when": {"material": "minecraft:gold"}}]}"#;

    fn file(json: &str) -> Value {
        from_slice(json.as_bytes()).unwrap()
    }

    #[test]
    fn leather_takes_its_dye_and_its_overlay_doesnt() {
        let read = |dye| layers(&file(LEATHER), "humanoid", dye, None, true);
        let plain = read(None);
        assert_eq!(plain.len(), 2);
        assert_eq!(plain[0].sprite, "entity/equipment/humanoid/leather");
        assert_eq!(plain[0].tint, 0xA0_6540);
        assert!(plain[0].glint && !plain[1].glint);
        let dyed = read(Some(0x12_3456));
        assert_eq!(dyed[0].tint, 0x12_3456);
        assert_eq!(dyed[1].tint, 0xFF_FFFF);
        assert_eq!(dyed[2].sprite, "other:entity/equipment/humanoid/badge");
    }

    #[test]
    fn a_trim_comes_last_with_the_glint() {
        let gold = file(GOLD);
        let on = |material| trim_sprite(&gold, "humanoid", material, "coast");
        assert_eq!(
            on("lapis"),
            "horizon/trim/minecraft:trims/entity/humanoid/coast/minecraft:trim/lapis"
        );
        // Gold on gold is darker.
        assert!(on("minecraft:gold").ends_with("/minecraft:trim/gold_darker"));
        let read = layers(&gold, "humanoid", None, Some(on("gold")), true);
        assert!(!read[0].glint && read[1].glint);
    }
}
