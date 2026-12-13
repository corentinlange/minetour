//! The client: the left click held with a cup in hand charges a throw
//! (shown on the action bar) and let go sends it; and what the renderer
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
use std::sync::{Mutex, MutexGuard};

/// How far around the player dice are followed, in blocks.
const NEAR: f64 = 48.0;

/// How a die is drawn: its colours, and its turn at the last two ticks.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub paint: Paint,
    before: Quat,
    after: Quat,
}

impl Look {
    /// Its turn between the last two ticks, `partial` (0 to 1) of the way.
    pub fn rot(&self, partial: f32) -> Quat {
        self.before
            .slerp(self.after, f64::from(partial.clamp(0.0, 1.0)))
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

#[derive(Default)]
pub struct Client {
    /// Ticks the left click has been held with a cup in hand.
    charging: Option<u32>,
}

impl Client {
    /// The left click, pressed or let go: true when it was ours.
    pub fn key(&mut self, host: &mut dyn ClientHost, mapping: &str, pressed: bool) -> bool {
        if mapping != "key.attack" {
            return false;
        }
        if !pressed {
            let Some(held) = self.charging.take() else {
                return false;
            };
            send(host, proto::THROW, proto::write_throw(held));
            return true;
        }
        if self.charging.is_some() {
            // The key's repeat while held.
            return true;
        }
        if cup_dice(&*host).is_some_and(|n| n > 0) {
            self.charging = Some(0);
            return true;
        }
        false
    }

    pub fn tick(&mut self, host: &mut dyn ClientHost) {
        if let Some(held) = self.charging {
            match cup_dice(&*host) {
                Some(n) if n > 0 => {
                    let held = held + 1;
                    self.charging = Some(held);
                    let full = held.min(CHARGE_TICKS);
                    let filled = (full * 10 / CHARGE_TICKS) as usize;
                    let line = format!(
                        "Lancer {} dé{}  [{}{}]",
                        n,
                        if n > 1 { "s" } else { "" },
                        "█".repeat(filled),
                        "░".repeat(10 - filled)
                    );
                    let _ = host.show_action_bar(Text::literal(&line));
                }
                // The cup left the hand, or ran out: no throw.
                _ => self.charging = None,
            }
        }
        follow(host);
    }

    pub fn disconnected(&mut self) {
        self.charging = None;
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
        let look = match before.remove(&e.id()) {
            Some(old) => Look {
                paint: state.paint,
                before: old.after,
                after: rot,
            },
            None => Look {
                paint: state.paint,
                before: rot,
                after: rot,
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
