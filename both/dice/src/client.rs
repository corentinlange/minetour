//! The client: the left click held with a cup in hand charges a throw
//! (the cup is drawn back, like a bow) and let go sends it; and what the renderer
//! needs to draw the dice (their colours and how they turn).
use crate::colors::Paint;
use crate::orient::Quat;
use crate::physics::CHARGE_TICKS;
use crate::proto;
use crate::server::{KIND, custom_data};
use crate::state::STATE;
use crate::{cup, items};
use mod_api::{
    ClientHost, EntityRef, Hand, Holder, ItemStack, LivingRef, PayloadBytes, PayloadId, Text,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

/// How far around the player dice are followed, in blocks.
const NEAR: f64 = 48.0;

/// How a die is drawn: its colours, and its turn at the last two ticks.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub paint: Paint,
    before: Quat,
    after: Quat,
    /// Where the die was at the last two ticks, as the server says.
    was: [f64; 3],
    is: [f64; 3],
    /// Where the screen had its entity at the last two ticks: the game draws
    /// the die from between the two.
    entity_was: [f64; 3],
    entity: [f64; 3],
}

impl Look {
    /// Its turn between the last two ticks, `partial` (0 to 1) of the way.
    pub fn rot(&self, partial: f32) -> Quat {
        self.before
            .slerp(self.after, f64::from(partial.clamp(0.0, 1.0)))
    }

    /// From where the game draws it to where the die is, `partial` of the
    /// way between the last two ticks, in blocks.
    pub fn offset(&self, partial: f32) -> [f32; 3] {
        let t = f64::from(partial.clamp(0.0, 1.0));
        let lerp = |a: f64, b: f64| a + (b - a) * t;
        [0, 1, 2].map(|i| {
            (lerp(self.was[i], self.is[i]) - lerp(self.entity_was[i], self.entity[i])) as f32
        })
    }
}

static LOOKS: Mutex<Option<HashMap<u32, Look>>> = Mutex::new(None);

fn looks() -> MutexGuard<'static, Option<HashMap<u32, Look>>> {
    LOOKS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The look of die `id`, if it is near.
pub fn look(id: u32) -> Option<Look> {
    looks().as_ref()?.get(&id).copied()
}

/// How far the throw is charged, 0 to 100, for the cup's model and the view.
static CHARGE: AtomicU32 = AtomicU32::new(0);

/// The charge as 0 (none) to 1 (full).
pub fn charge() -> f32 {
    CHARGE.load(Ordering::Relaxed) as f32 / 100.0
}

fn set_charge(held: Option<u32>) {
    let value = held.map_or(0, |h| h.min(CHARGE_TICKS) * 100 / CHARGE_TICKS);
    CHARGE.store(value, Ordering::Relaxed);
}

#[derive(Default)]
pub struct Client {
    /// Ticks the left click has been held with a cup in hand.
    charging: Option<u32>,
    /// Whether the left click was held at the last tick.
    was_down: bool,
}

impl Client {
    /// The left click is about to act (hit, dig): not with dice to throw.
    pub fn attack(&self, host: &dyn ClientHost) -> bool {
        self.charging.is_some() || cup_dice(host).is_some_and(|n| n > 0)
    }

    pub fn tick(&mut self, host: &mut dyn ClientHost) {
        let down = host.playing()
            && host
                .mapping("key.attack")
                .ok()
                .flatten()
                .is_some_and(|m| m.down);
        let dice = cup_dice(&*host).unwrap_or(0);
        match self.charging {
            None => {
                if down && !self.was_down && dice > 0 {
                    self.charging = Some(0);
                }
            }
            Some(held) if down && dice > 0 => self.charging = Some(held + 1),
            Some(held) => {
                self.charging = None;
                // Let go with the cup still in hand: the throw.
                if dice > 0 && host.playing() {
                    send(host, proto::THROW, proto::write_throw(held));
                }
            }
        }
        self.was_down = down;
        set_charge(self.charging);
        follow(host);
    }

    pub fn disconnected(&mut self) {
        self.charging = None;
        self.was_down = false;
        set_charge(None);
        *looks() = None;
    }
}

/// How many dice the cup in the main hand holds; None without a cup.
fn cup_dice(host: &dyn ClientHost) -> Option<usize> {
    let player = host.local_player()?;
    let stack = LivingRef::new(player.entity()).hand_item(host, Hand::Main)?;
    if stack.item() != items()?.cup {
        return None;
    }
    Some(cup::dice(custom_data(&stack).as_ref()).len())
}

/// The dice around: their looks for the renderer.
fn follow(host: &mut dyn ClientHost) {
    let Some(me) = host.local_player().map(|p| p.entity()) else {
        return;
    };
    let (Some(level), Some(here)) = (me.level(&*host), me.position(&*host)) else {
        return;
    };
    let min = [here[0] - NEAR, here[1] - NEAR, here[2] - NEAR];
    let max = [here[0] + NEAR, here[1] + NEAR, here[2] + NEAR];
    let near = level.entities_in(&*host, min, max).unwrap_or_default();
    let mut before = looks().take().unwrap_or_default();
    let mut found = HashMap::new();
    for e in near {
        if !is_die(host, e) {
            continue;
        }
        let Some(state) = STATE
            .get_existing(host, Holder::Entity(e.id()))
            .ok()
            .flatten()
        else {
            continue;
        };
        let rot = Quat::unpack(state.rot.pack());
        let Some(entity) = e.position(&*host) else {
            continue;
        };
        let at = state.at.unwrap_or(entity);
        let look = match before.remove(&e.id()) {
            Some(old) => Look {
                paint: state.paint,
                before: old.after,
                after: rot,
                was: old.is,
                is: at,
                entity_was: old.entity,
                entity,
            },
            None => Look {
                paint: state.paint,
                before: rot,
                after: rot,
                was: at,
                is: at,
                entity_was: entity,
                entity,
            },
        };
        found.insert(e.id(), look);
    }
    *looks() = Some(found);
}

fn is_die(host: &dyn ClientHost, entity: EntityRef) -> bool {
    entity.kind(host).is_some_and(|kind| kind.id(host) == KIND)
}

fn send(host: &mut dyn ClientHost, id: &str, bytes: Vec<u8>) {
    if let Err(e) = host.send_payload_to_server(&PayloadId(id.into()), PayloadBytes(bytes)) {
        log::warn!("dice: sending {id}: {e:?}");
    }
}

/// The cup's and the dice's tooltips.
pub fn tooltip(stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
    let Some(items) = items() else {
        return;
    };
    let line = |text: &str, color: &str| {
        let mut line = Text::literal(text);
        line.style.color = Some(color.to_owned());
        (line, u32::MAX)
    };
    if stack.item() == items.cup {
        let n = cup::dice(custom_data(stack).as_ref()).len();
        lines.push(line(
            &format!("Dés : {n}/{}", cup::CAPACITY),
            if n == 0 { "dark_gray" } else { "gray" },
        ));
        lines.push(line("Clic gauche maintenu : lancer les dés", "dark_gray"));
        lines.push(line("Clic droit : sortir le dernier dé", "dark_gray"));
        lines.push(line("Clic droit sur un dé : le ramasser", "dark_gray"));
    } else if stack.item() == items.die {
        lines.push(line("Dans un gobelet, pour le lancer", "dark_gray"));
        lines.push(line("Table de craft : teinture à côté = fond", "dark_gray"));
        lines.push(line(
            "Teinture au-dessus ou en dessous = points",
            "dark_gray",
        ));
    }
}
