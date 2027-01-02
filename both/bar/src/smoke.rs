//! The schmegs: how many are left in a packet, how far one has burnt, the
//! cough. The drags taken are in the item's `minecraft:custom_model_data`,
//! which its model reads: shorter each time. Only for the look: smoking does
//! nothing else.
use crate::{give, item, now_playing};
use mod_api::{
    Compound, Hand, ItemKey, ItemStack, ParticleKey, ParticleOptions, PlayerRef, ServerHost,
    SoundSource, Tag, Text,
};
use std::collections::HashMap;
use std::sync::OnceLock;

/// A schmeg lasts this many drags.
pub const DRAGS: u32 = 8;
/// A packet holds this many.
pub const PACKET: u32 = 20;
/// A drag's length in ticks: the item's `consume_seconds`.
pub const DRAG_TICKS: i32 = 32;
/// Drags this close (ticks) to each other are a chain.
const CHAIN: i64 = 20 * 90;

pub static SMOKE: OnceLock<ParticleKey> = OnceLock::new();

pub fn register(r: &mut dyn mod_api::Registrar) {
    let _ = SMOKE.set(r.particle_key("minecraft:white_smoke"));
}

/// The drags taken so far; 0 for one not lit yet.
pub fn drags(stack: &ItemStack) -> u32 {
    let floats = stack.components().and_then(|c| {
        let Some(Tag::Compound(data)) = c.as_nbt().get(&"minecraft:custom_model_data".into())
        else {
            return None;
        };
        match data.get(&"floats".into()) {
            Some(Tag::List(floats)) => floats.first().cloned(),
            _ => None,
        }
    });
    match floats {
        Some(Tag::Float(bits)) => f32::from_bits(bits).clamp(0.0, DRAGS as f32) as u32,
        _ => 0,
    }
}

fn burnt(drags: u32) -> Compound {
    let floats = Tag::List(vec![Tag::Float((drags as f32).to_bits())]);
    Compound::from([(
        "minecraft:custom_model_data".into(),
        Tag::Compound(Compound::from([("floats".into(), floats)])),
    )])
}

/// The drags after one more; None once it is finished.
fn next(drags: u32) -> Option<u32> {
    Some(drags + 1).filter(|n| *n < DRAGS)
}

/// How many are left in a packet: full without a count.
pub fn left(packet: &ItemStack) -> u32 {
    let data = packet
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()).cloned());
    match data {
        Some(Tag::Compound(data)) => match data.get(&"left".into()) {
            Some(Tag::Int(n)) => (*n).clamp(0, PACKET as i32) as u32,
            _ => PACKET,
        },
        _ => PACKET,
    }
}

fn holding(left: u32) -> Compound {
    let data = Compound::from([("left".into(), Tag::Int(left as i32))]);
    Compound::from([("minecraft:custom_data".into(), Tag::Compound(data))])
}

/// One schmeg out of the packet in `hand`. The packet goes with the last.
pub fn open(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) {
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    let (Some(mut packet), Some(one)) =
        (living.hand_item(&*host, hand), item(&*host, "bar:schmeg"))
    else {
        return;
    };
    if Some(packet.item()) != item(&*host, "bar:schmeg_pack") || !now_playing(&*host, player) {
        return;
    }
    let after = left(&packet).saturating_sub(1);
    let rest = if after == 0 {
        None
    } else if packet.apply_components(&holding(after)).is_ok() {
        Some(packet)
    } else {
        return;
    };
    // Out of the packet first: never one too many.
    if living.set_hand_item(host, hand, rest) == Ok(true) {
        give(host, player, ItemStack::of(one));
        at_mouth(host, player, "minecraft:item.book.page_turn", 0.5, 1.6);
    }
}

/// How likely a cough is after a drag, `chain` of them close together.
fn cough_chance(chain: u32) -> f64 {
    (0.03 + 0.012 * f64::from(chain.saturating_sub(4))).min(0.35)
}

#[derive(Default)]
pub struct Smokers {
    /// By player: the drags in a row and the last one's time.
    chains: HashMap<u128, (u32, i64)>,
}

impl Smokers {
    /// One more drag at `now`: how many in a row that makes.
    fn drag(&mut self, player: u128, now: i64) -> u32 {
        self.chains
            .retain(|_, (_, last)| (0..=CHAIN).contains(&(now - *last)));
        let (count, last) = self.chains.entry(player).or_insert((0, now));
        *count += 1;
        *last = now;
        *count
    }
}

/// `player` starts a drag: the lighter, for a new one.
pub fn light(host: &mut dyn ServerHost, player: PlayerRef, stack: &ItemStack) {
    if drags(stack) == 0 {
        at_mouth(host, player, "minecraft:item.flintandsteel.use", 0.35, 1.5);
    }
}

/// What is left of `stack` after a drag, None once finished. The client
/// answers the same without waiting for the server.
pub fn rest(stack: &ItemStack) -> Option<ItemStack> {
    let mut rest = ItemStack::of(stack.item());
    rest.apply_components(&burnt(next(drags(stack))?)).ok()?;
    Some(rest)
}

/// `player` has taken a drag, the last one or not: what is heard and seen.
pub fn dragged(host: &mut dyn ServerHost, smokers: &mut Smokers, player: PlayerRef, last: bool) {
    at_mouth(host, player, "minecraft:entity.player.breath", 0.3, 0.8);
    puff(host, player, if last { 16 } else { 10 });
    let now = host
        .level("minecraft:overworld")
        .and_then(|l| l.game_time(&*host))
        .unwrap_or(0);
    let chain = smokers.drag(player.uuid(), now);
    if roll(player.uuid(), now) < cough_chance(chain) {
        at_mouth(host, player, "minecraft:entity.panda.sneeze", 0.5, 0.7);
        puff(host, player, 8);
        let _ = player.action_bar(host, Text::literal("« Kof ! Kof ! »"));
    }
    if last {
        at_mouth(host, player, "minecraft:block.candle.extinguish", 0.6, 1.0);
    }
}

/// 0 to 1, from who and when.
pub fn roll(player: u128, now: i64) -> f64 {
    let mut x = (player as u64) ^ (player >> 64) as u64 ^ (now as u64).wrapping_mul(0x9E37_79B9);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((x ^ (x >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

fn mouth(host: &dyn ServerHost, player: PlayerRef) -> Option<[f64; 3]> {
    let eyes = player.entity().eye_position(host)?;
    let ahead = player.entity().view_vector(host)?;
    Some([
        eyes[0] + ahead[0] * 0.4,
        eyes[1] + ahead[1] * 0.4 - 0.15,
        eyes[2] + ahead[2] * 0.4,
    ])
}

/// Smoke from the mouth: the game sends it to the players within 32 blocks.
fn puff(host: &mut dyn ServerHost, player: PlayerRef, count: i32) {
    if let (Some(level), Some(at), Some(smoke)) = (
        player.level(&*host),
        mouth(&*host, player),
        SMOKE.get().copied(),
    ) {
        let smoke = ParticleOptions::simple(smoke);
        level.send_particles(host, &smoke, None, at, [0.05, 0.04, 0.05], 0.012, count);
    }
}

fn at_mouth(host: &mut dyn ServerHost, player: PlayerRef, sound: &str, volume: f32, pitch: f32) {
    if let (Some(level), Some(at)) = (player.level(&*host), mouth(&*host, player)) {
        level.play_sound(host, sound, at, SoundSource::Players, volume, pitch);
    }
}

pub fn is_schmeg(stack: &ItemStack, schmeg: Option<ItemKey>) -> bool {
    Some(stack.item()) == schmeg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packet_gives_twenty_and_no_more() {
        let (mut left, mut taken) = (PACKET, 0);
        while left > 0 {
            left = left.saturating_sub(1);
            taken += 1;
        }
        assert_eq!(taken, 20);
    }

    #[test]
    fn one_burns_down_drag_by_drag() {
        let (mut drags, mut taken) = (Some(0), 0);
        while let Some(n) = drags {
            assert!(n < DRAGS);
            drags = next(n);
            taken += 1;
        }
        assert_eq!(taken, DRAGS);
    }

    /// The models `scripts/dessiner-bar.py` made: one a drag.
    #[test]
    fn every_stage_has_its_model() {
        let root = env!("CARGO_MANIFEST_DIR");
        for n in 1..DRAGS {
            let model = format!("{root}/assets/bar/models/item/schmeg_{n}.json");
            assert!(std::path::Path::new(&model).exists(), "{model}");
        }
        let item = format!("{root}/data/bar/horizon/item/schmeg.json");
        let item = std::fs::read_to_string(item).unwrap();
        let seconds = f64::from(DRAG_TICKS) / 20.0;
        assert!(item.contains(&format!("\"consume_seconds\": {seconds}")));
    }

    #[test]
    fn chain_smoking_brings_the_cough() {
        assert!(cough_chance(1) < 0.05);
        assert!(cough_chance(20) > 3.0 * cough_chance(1));
        assert!(cough_chance(1000) <= 0.35);
        let mut smokers = Smokers::default();
        assert_eq!(smokers.drag(1, 0), 1);
        assert_eq!(smokers.drag(1, 100), 2);
        assert_eq!(smokers.drag(2, 100), 1, "each their own");
        assert_eq!(smokers.drag(1, 101 + CHAIN), 1, "a rest");
    }

    #[test]
    fn rolls_are_spread_out() {
        let low = (0..2000).filter(|t| roll(7, *t) < 0.1).count();
        assert!((120..280).contains(&low), "{low}");
    }
}
