//! Cours Jean-Jau: a Marseille square with a shop for each mod, kept by
//! people who sell its things for the instruments mod's bottle caps, and a
//! bandstand where players trade through the market mod.
//!
//! - `shops`: who they are, what they say and sell;
//! - `server`: the square set down, the shopkeepers in the world;
//! - `cell`: the police station's cell, its walls and its door;
//! - `client`: how they are drawn.
//!
//! The square itself is `data/hub/structure/place.nbt`, built by
//! `scripts/construire-place.py`. Installed on the server and on every
//! client (`side = "both"`).
mod cell;
mod client;
mod ground;
mod place;
mod prices;
mod server;
mod shops;

use mod_api::{
    BreakBlockEvent, ClientHost, ClientSetupEvent, Command, CommandArgumentValue, CommandSource,
    EntityInteractEvent, EntityJoinLevelEvent, Flow, Hand, Hooks, HostSide, Identifier,
    InteractionResult, LevelRandomHost, LivingIncomingDamageEvent, RegisterCommandsEvent,
    RegisterEntityRenderersEvent, RegistrationContext, RightClickBlockEvent, RunModCommandEvent,
    ServerHost, ServerStartedEvent, ServerStoppingEvent, ServerTickEvent, ServerTickPhase, Text,
    TriState,
};
use server::Hub;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

const OVERWORLD: &str = "minecraft:overworld";

static HUB: LazyLock<Mutex<Hub>> = LazyLock::new(Default::default);

fn hub() -> MutexGuard<'static, Hub> {
    HUB.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where to stand in the police station's cell, in the overworld, and the way
/// to look; None while no square is set down.
pub fn cell(_: &dyn ServerHost) -> Option<([f64; 3], f32)> {
    hub().cell()
}

/// The middle of the square, where people stand, when `at` (in the overworld)
/// is on it. For other mods, since 0.2.6.
pub fn square_at(at: [f64; 3]) -> Option<[f64; 3]> {
    hub().square_at(at)
}

fn is_ours(kind: &str) -> bool {
    kind.starts_with("hub:")
}

#[derive(Default)]
struct HubMod;

#[mod_api::horizon_mod]
impl Hooks for HubMod {
    fn register_entity_renderers(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterEntityRenderersEvent<'_>,
    ) {
        for keeper in &shops::KEEPERS {
            event.renderers.register(
                format!("hub:{}", keeper.who),
                Arc::new(client::Person::new(keeper.who)),
            );
        }
    }

    fn client_setup(&self, host: &mut dyn ClientHost, _: &mut ClientSetupEvent) {
        mod_api::if_installed!(host, animations, {
            client::animate();
        });
    }

    fn server_started(&self, host: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        hub().start(host);
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        hub().stop(host);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            hub().tick(host);
        }
    }

    /// Nobody breaks out of the cell.
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let Some(player) = host.players().acting_player() else {
            return Flow::Continue;
        };
        let here = player
            .level(&*host)
            .is_some_and(|l| Some(l) == host.level(OVERWORLD));
        if here && player.is_creative(&*host) != Some(true) && hub().in_cell(event.pos) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// Nothing is put on its walls, and its inner button waits like them.
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let click = event.click;
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        if click.dimension.key().id() != OVERWORLD || !hub().in_cell(click.pos) {
            return Flow::Continue;
        }
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        if player.is_creative(&*host) == Some(true) {
            return Flow::Continue;
        }
        if hub().must_wait(player.uuid(), click.pos) {
            *event.cancellation_result = InteractionResult::Fail;
            return Flow::Cancel;
        }
        *event.use_item = TriState::False;
        Flow::Continue
    }

    /// They are never saved, but a crash may leave some: they stay out.
    fn entity_join_level(
        &self,
        _: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        if event.loaded_from_disk && is_ours(event.kind) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn living_incoming_damage(
        &self,
        _: &mut dyn LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        if is_ours(event.kind) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// A word, then the game's own trading screen; at the bandstand, the
    /// market mod's.
    fn entity_interact(
        &self,
        host: HostSide,
        event: &mut EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        if !is_ours(event.kind) {
            return None;
        }
        if event.hand != Hand::Main {
            return Some(InteractionResult::Fail);
        }
        let clerk = event.kind.strip_prefix("hub:") == Some(shops::CLERK);
        if let HostSide::Server(host) = host {
            // No name tag nor lead on them: the game would use it first.
            let teased = ["minecraft:name_tag", "minecraft:lead"].iter().any(|id| {
                let key = Identifier::parse(id).ok().and_then(|id| host.item_key(&id));
                key.is_some() && event.stack.map(|s| s.item()) == key
            });
            let player = host.players().acting_player()?;
            if teased || !hub().talk(host, player, event.entity) {
                return Some(InteractionResult::Fail);
            }
            if clerk {
                server::open_market(host, player);
            }
        }
        clerk.then_some(InteractionResult::Success)
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for line in [
            "hub poser <pos:block_pos> [sol:word]",
            "hub fermer",
            "hub recharger",
        ] {
            event.commands.push(Command::op(line, 2));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let words: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        if words.first() != Some(&"hub") {
            return Flow::Continue;
        }
        let answer = match (words.get(1), event.command.argument("pos")) {
            (Some(&"poser"), Some(CommandArgumentValue::BlockPos(pos))) => {
                let on_ground = matches!(
                    event.command.argument("sol"),
                    Some(CommandArgumentValue::String(w)) if w == "sol"
                );
                hub().place(host, *pos, on_ground)
            }
            (Some(&"fermer"), _) => hub().close(host),
            (Some(&"recharger"), _) => hub().reload(),
            _ => "/hub poser <x y z> [sol] | fermer | recharger".into(),
        };
        match event.source {
            CommandSource::Player { player, .. } => {
                let _ = player.tell(host, Text::literal(answer));
            }
            _ => log::info!("hub: {answer}"),
        }
        Flow::Cancel
    }
}
