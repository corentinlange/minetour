//! Police officers who come when called: a few officers appear about 30
//! blocks from the caller, walk up to them, stay around them for two minutes,
//! then walk away and vanish. They attack no one and can't be hurt, led or
//! traded with.
//!
//! The smartphone calls them with [`dispatch`] when its player dials
//! [`number`] (17 by default); `/police` calls them for testing.
//!
//! Installed on the server and on every client (`side = "both"`): the
//! officers are entity types of this mod (`police:officer_1` to `_4`, copies
//! of the wandering trader's class), and the client draws them as people
//! with the police skins.
mod client;
mod config;
mod patrol;
mod server;
mod spot;

use config::Config;
use mod_api::{
    Command, CommandArgumentValue, CommandSource, EntityInteractEvent, EntityJoinLevelEvent, Flow,
    Hooks, HostSide, InteractionResult, LevelTickPostEvent, RegisterCommandsEvent,
    RegisterEntityRenderersEvent, RegistrationContext, RunModCommandEvent, ServerHost,
    ServerStartedEvent, ServerStoppingEvent, ServerTickEvent, ServerTickPhase, Text,
};
use server::Police;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

static POLICE: LazyLock<Mutex<Police>> = LazyLock::new(Default::default);

fn police() -> MutexGuard<'static, Police> {
    POLICE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Sends a patrol to `caller` (a player's UUID), where they stand when it
/// goes out, on the next server tick. Err, with a sentence to show the
/// caller (in French), when they already have one on the way or around, when
/// they called too recently (`cooldown_seconds`, counted from the last
/// patrol's leaving), or before the server started. A caller who leaves
/// before it goes out is forgotten.
pub fn dispatch(caller: u128) -> Result<(), String> {
    police().call(caller)
}

/// The number to dial for the police (`number` in `config/police.toml`): "17".
pub fn number() -> String {
    police().config.number.clone()
}

#[derive(Default)]
struct PoliceMod;

#[mod_api::horizon_mod]
impl Hooks for PoliceMod {
    fn register_entity_renderers(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterEntityRenderersEvent<'_>,
    ) {
        let model = client::player_model();
        for (n, kind) in server::KINDS.iter().enumerate() {
            let officer = client::Officer {
                sprite: format!("police:entity/officer_{}", n + 1),
                model: model.clone(),
            };
            event
                .renderers
                .register(kind.to_string(), Arc::new(officer));
        }
    }

    fn server_started(&self, _: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        let dir = std::env::current_dir().unwrap_or_default();
        let config = Config::load(&dir).unwrap_or_else(|e| {
            log::error!("police: {e}; using the defaults");
            Config::default()
        });
        let mut police = police();
        police.config = config;
        police.running = true;
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        police().stop(host);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            police().tick(host);
        }
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            police().level_ticked(host, event.level);
        }
    }

    /// An officer from an old save (they are never saved, but a crash may
    /// leave one) stays out of the world.
    fn entity_join_level(
        &self,
        _: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        if event.loaded_from_disk && is_officer(event.kind) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// No trading with an officer, nor tying them up.
    fn entity_interact(
        &self,
        _: HostSide,
        event: &mut EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        is_officer(event.kind).then_some(InteractionResult::Fail)
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event
            .commands
            .push(Command::op("police [player:player]", 2));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        if event.command.literals.first().map(String::as_str) != Some("police") {
            return Flow::Continue;
        }
        let named = event.command.argument("player").and_then(|v| match v {
            CommandArgumentValue::Player(p) => Some(*p),
            _ => None,
        });
        let me = match event.source {
            CommandSource::Player { player, .. } => Some(*player),
            _ => None,
        };
        let Some(caller) = named.or(me) else {
            log::info!("police: name the player to send a patrol to");
            return Flow::Cancel;
        };
        let answer = match dispatch(caller.uuid()) {
            Ok(()) => "Patrouille envoyée.".to_owned(),
            Err(e) => e,
        };
        match me {
            Some(me) => {
                let _ = me.tell(host, Text::literal(answer));
            }
            None => log::info!("police: {answer}"),
        }
        Flow::Cancel
    }
}

fn is_officer(kind: &str) -> bool {
    server::KINDS.contains(&kind)
}
