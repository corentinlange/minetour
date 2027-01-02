//! Villages bigger than the game's, with people who live their day in them:
//! up in the morning, at work, on the square, at the bar, home in the
//! evening and asleep in their beds at night. A player who plays one of
//! the instruments mod's instruments draws them round to dance; at night,
//! the music wakes the neighbours, then brings the police.
//!
//! - `plan`: where the square, streets and buildings go, from a seed;
//!   `build`, `french`, `town` and `palette`: their blocks; `structure`:
//!   in new chunks, `spread` keeping them apart; `decor`: the mod's own
//!   blocks in a player's hands;
//!   `loot`: the houses' chests.
//! - `people`, `names`, `schedule`: who lives there and what they do when.
//! - `music`, `night`: how they take a player's music, by day and by night;
//!   `manche`: the teuf each player brought each place.
//! - `trade`: what the barman and the cashier sell.
//! - `server`: the people in the world, near the players only.
//! - `client`, `look`: how they are drawn.
//!
//! Installed on the server and on every client (`side = "both"`).
mod build;
mod client;
mod decor;
mod french;
mod look;
mod loot;
mod manche;
mod music;
mod names;
mod night;
mod palette;
mod people;
mod plan;
mod rng;
mod schedule;
mod server;
mod spread;
mod structure;
mod town;
mod trade;
mod walk;

use mod_api::{
    ChunkLoadEvent, ChunkUnloadEvent, ClientHost, ClientSetupEvent, ClientTickPreEvent, Command,
    CommandArgumentValue, CommandSource, EntityInteractEvent, EntityJoinLevelEvent, Flow, Hand,
    Hooks, HostSide, IPayloadContext, IPayloadHandler, Identifier, InteractionResult,
    LevelRandomHost, LivingDropsEvent, LivingExperienceDropEvent, LivingIncomingDamageEvent,
    PayloadBytes, PayloadHandleError, PayloadId, PlayerRef, RegisterCommandsEvent,
    RegisterEntityRenderersEvent, Registrar, RegistrationContext, RunModCommandEvent, ServerHost,
    ServerStartedEvent, ServerStoppingEvent, ServerTickEvent, ServerTickPhase, Text,
};
use plan::Style;
use server::Villages;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

/// Damage they don't take: from falling, walls, crowding.
const HARMLESS: [&str; 3] = ["minecraft:fall", "minecraft:in_wall", "minecraft:cramming"];

static VILLAGES: LazyLock<Mutex<Villages>> = LazyLock::new(Default::default);

fn villages() -> MutexGuard<'static, Villages> {
    VILLAGES.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether a village looks after the music at `at` at night: its own people
/// complain there, and its own police come. For other mods, since 0.1.7.
pub fn minds_music(dimension: &str, at: [f64; 3]) -> bool {
    villages().minding(dimension, at).is_some()
}

/// The square's middle of the French village or town `at` is in, while it is
/// loaded. For other mods, since 0.1.8.
pub fn town_at(dimension: &str, at: [f64; 3]) -> Option<[f64; 3]> {
    villages().town_at(dimension, at)
}

#[derive(Default)]
struct VillagesMod;

#[mod_api::horizon_mod]
impl Hooks for VillagesMod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let mut keys = HashMap::new();
        for name in palette::all_names() {
            keys.insert(name, r.block_key(name));
        }
        structure::set_keys(keys);
        decor::register(r);
        r.register_structure_type("bourg", structure::Bourg);
        if r.game_rule_category("villages:villages").is_ok()
            && let Ok(key) = r.game_rule_bool("night_police", "villages:villages", true)
        {
            let _ = server::NIGHT_POLICE.set(key);
        }
        let mut events = r.payload_handlers();
        let mut events = events.registrar("1");
        events.play_to_client(PayloadId(server::PEOPLE.into()), Some(Arc::new(People)));
        events.play_to_client(PayloadId(server::SWING.into()), Some(Arc::new(Swing)));
    }

    fn register_entity_renderers(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterEntityRenderersEvent<'_>,
    ) {
        let renderers = &mut event.renderers;
        renderers.register(
            server::RESIDENT.into(),
            Arc::new(client::Person::new(false)),
        );
        renderers.register(server::OFFICER.into(), Arc::new(client::Person::new(true)));
    }

    fn client_setup(&self, host: &mut dyn ClientHost, _: &mut ClientSetupEvent) {
        mod_api::if_installed!(host, animations, {
            client::animate();
        });
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        client::tick(host);
    }

    fn server_started(&self, host: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        villages().start(&*host);
        mod_api::if_installed!(host, screens, {
            screens::register_board("villages:manchees", "Villes manchées", manched);
        });
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        villages().stop(host);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            villages().tick(host);
        }
    }

    /// The people are never saved, but a crash may leave some: they stay out.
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

    fn chunk_load(&self, _: &mut dyn ServerHost, event: &mut ChunkLoadEvent<'_>) {
        server::chunk_loaded(event.dimension);
    }

    fn chunk_unload(&self, _: &mut dyn ServerHost, event: &mut ChunkUnloadEvent<'_>) {
        server::chunk_unloaded(event.dimension, event.chunk);
    }

    fn living_incoming_damage(
        &self,
        _: &mut dyn LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        if is_ours(event.kind) && HARMLESS.contains(&event.source.damage_type) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn living_drops(&self, _: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        if is_ours(event.kind) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn living_experience_drop(
        &self,
        _: &mut dyn ServerHost,
        event: &mut LivingExperienceDropEvent<'_>,
    ) -> Flow {
        if is_ours(event.kind) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// No trading with them but the barmen and cashiers, nor tying them up.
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
        if let HostSide::Server(host) = host {
            // No name tag nor lead on them: the game would use it first.
            let teased = ["minecraft:name_tag", "minecraft:lead"].iter().any(|id| {
                let key = Identifier::parse(id).ok().and_then(|id| host.item_key(&id));
                key.is_some() && event.stack.map(|s| s.item()) == key
            });
            let player = host.players().acting_player()?;
            if teased || !villages().trade(host, player, event.entity) {
                return Some(InteractionResult::Fail);
            }
        }
        None
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for line in [
            "village ici [taille:integer] [style:word]",
            "village poser <pos:block_pos> [taille:integer] [style:word]",
            "village heure <heure:integer>",
            "village debug",
            "village musique <secondes:integer> [teuf:integer]",
            "village police on",
            "village police off",
        ] {
            event.commands.push(Command::op(line, 2));
        }
        // Where am I, and how much teuf have I brought here: everyone's.
        event.commands.push(Command::new("village"));
        event.commands.push(Command::new("village info"));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let words: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        if words.first() != Some(&"village") {
            return Flow::Continue;
        }
        let me = match event.source {
            CommandSource::Player { player, .. } => Some(*player),
            _ => None,
        };
        let integer = |name: &str| match event.command.argument(name) {
            Some(CommandArgumentValue::Integer(n)) => Some(*n),
            _ => None,
        };
        let size = integer("taille").unwrap_or(2).clamp(1, 5) as u8;
        let style = match event.command.argument("style") {
            Some(CommandArgumentValue::String(name)) => Style::from_name(name),
            _ => None,
        };
        let lines = match words.get(1).copied() {
            None | Some("info") => match me.and_then(|p| Some((p, where_player(host, p)?))) {
                Some((p, (dimension, at))) => villages().info(&dimension, at, p.uuid()),
                None => vec!["Seul un joueur est quelque part.".into()],
            },
            Some("ici") => match me.and_then(|p| where_player(host, p)) {
                Some((dimension, at)) => {
                    let center = at.map(|c| c.floor() as i32);
                    let center = [center[0], center[1] - 1, center[2]];
                    vec![answer(
                        villages().place(host, &dimension, center, size, style),
                    )]
                }
                None => vec!["Seul un joueur peut poser un village ici.".into()],
            },
            Some("poser") => match event.command.argument("pos") {
                Some(CommandArgumentValue::BlockPos(pos)) => {
                    let dimension = me
                        .and_then(|p| where_player(host, p))
                        .map_or("minecraft:overworld".into(), |(d, _)| d);
                    vec![answer(
                        villages().place(host, &dimension, *pos, size, style),
                    )]
                }
                _ => vec!["Où ?".into()],
            },
            Some("heure") => {
                let hour = integer("heure").unwrap_or(12).rem_euclid(24);
                match host.level("minecraft:overworld") {
                    Some(level) => {
                        let day_time = (i64::from(hour) * 1000 + 18000) % 24000;
                        let now = level.day_time(&*host).unwrap_or(0);
                        let day = now - now.rem_euclid(24000);
                        level.set_clock_time(host, day + day_time);
                        vec![format!("Il est {hour}h.")]
                    }
                    None => vec!["Pas de monde.".into()],
                }
            }
            Some("debug") => {
                let mut v = villages();
                v.debug = !v.debug;
                let (dimension, at) = me
                    .and_then(|p| where_player(host, p))
                    .unwrap_or(("minecraft:overworld".into(), [0.0; 3]));
                let day_time = host
                    .level("minecraft:overworld")
                    .and_then(|l| l.day_time(&*host))
                    .unwrap_or(0);
                let mut lines = v.describe(&dimension, at, day_time);
                lines.push(if v.debug {
                    "Mode debug : chacun montre ce qu'il fait au-dessus de sa tête.".into()
                } else {
                    "Mode debug coupé.".into()
                });
                lines
            }
            Some("musique") => match me {
                Some(me) => {
                    let seconds = integer("secondes").unwrap_or(0).clamp(0, 600);
                    let teuf = integer("teuf").unwrap_or(30).clamp(0, 500) as u32;
                    villages().test_music(me, i64::from(seconds), teuf);
                    if seconds > 0 {
                        vec![format!(
                            "Musique de test pendant {seconds} s (teuf {teuf})."
                        )]
                    } else {
                        vec!["Musique de test arrêtée.".into()]
                    }
                }
                None => vec!["Seul un joueur peut jouer.".into()],
            },
            Some("police") => {
                let on = words.get(2) == Some(&"on");
                let set = host
                    .level("minecraft:overworld")
                    .zip(server::NIGHT_POLICE.get().copied())
                    .map(|(l, _)| {
                        l.set_game_rule(
                            host,
                            "villages:night_police",
                            mod_api::GameRuleValue::Bool(on),
                        )
                    });
                match set {
                    Some(true) if on => {
                        vec!["La police vient la nuit quand on fait du bruit.".into()]
                    }
                    Some(true) => vec!["La police ne vient plus la nuit.".into()],
                    _ => vec!["Impossible de changer la règle villages:night_police.".into()],
                }
            }
            _ => vec!["/village info|ici|poser|heure|debug|musique|police".into()],
        };
        for line in lines {
            match me {
                Some(me) => {
                    let _ = me.tell(host, Text::literal(line));
                }
                None => log::info!("villages: {line}"),
            }
        }
        Flow::Cancel
    }
}

/// The screens mod's board « Villes manchées »: how many places each
/// player made theirs.
#[cfg_attr(not(feature = "screens"), allow(dead_code))]
fn manched(_: &dyn ServerHost) -> Vec<(String, u64, String)> {
    manche::ledger()
        .board()
        .into_iter()
        .map(|(name, n)| (name, n, n.to_string()))
        .collect()
}

fn answer(result: Result<String, String>) -> String {
    match result {
        Ok(s) | Err(s) => s,
    }
}

fn where_player(host: &dyn ServerHost, player: PlayerRef) -> Option<(String, [f64; 3])> {
    Some((
        player.dimension(host)?.to_string(),
        player.entity().position(host)?,
    ))
}

/// Whether `kind` is one of this mod's people.
fn is_ours(kind: &str) -> bool {
    kind == server::RESIDENT || kind == server::OFFICER
}

/// The client hears who sits, chats, dances.
struct People;

impl IPayloadHandler for People {
    fn handle(
        &self,
        payload: PayloadBytes,
        _: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if client::people(&payload.0) {
            Ok(())
        } else {
            let error = format!("{}: {} bytes", server::PEOPLE, payload.0.len());
            Err(PayloadHandleError::Failed(error))
        }
    }
}

/// The client hears which officers strike.
struct Swing;

impl IPayloadHandler for Swing {
    fn handle(
        &self,
        payload: PayloadBytes,
        _: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if !payload.0.is_empty() && client::swung(&payload.0) {
            Ok(())
        } else {
            let error = format!("{}: {} bytes", server::SWING, payload.0.len());
            Err(PayloadHandleError::Failed(error))
        }
    }
}
