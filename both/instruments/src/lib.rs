//! A brass band's instruments: trumpet, trombone, euphonium, sousaphone,
//! alto sax, snare drum and bass drum, tenor and baritone sax, mellophone,
//! flute, clarinet and marimba, each in five qualities.
//!
//! In hand, the number keys play the notes of a scale (or a drum's hits)
//! and the use key plays the last one again; everyone around hears them,
//! from where the player stands. Sneaking, they start one of the band's
//! tunes, each instrument playing its own part; starting one close to
//! someone already playing joins them, in time (`session`). The attack key
//! hits with the instrument: each has its own weight and reach, and wears
//! out ("poqué") until it is mended at an anvil.
//!
//! Players who play for a while draw an audience (`audience`), who may toss
//! them bottle caps; a hat passed round asks them for more (`hat`), a box on
//! the ground gathers some (`tip_box`). Ear defenders quiet the instruments
//! for who wears them (`earmuffs`).
//!
//! Installed on the server and on every client (`side = "both"`): the
//! items, sounds, enchantments and the audience's people are the mod's, the
//! server keeps the sessions and the first instrument given to each player,
//! and each client plays what it hears.
mod audience;
mod bursts;
mod client;
mod config;
mod crowd;
#[cfg(feature = "animations")]
mod dancing;
#[cfg(test)]
mod demo;
mod earmuffs;
mod hat;
mod instrument;
mod looks;
mod panel;
mod people;
mod percussion;
mod play;
mod poses;
mod proto;
mod records;
mod repertoire;
mod server;
mod session;
mod settings;
mod spatial;
mod spot;
mod stats;
mod teuf;
mod tip_box;
mod tunefile;
mod tunes;

pub use instrument::{ACCESSORY_HITS, Instrument, Rarity, Wear};
pub use looks::{Person, draw_person, person_arms};
pub use percussion::{Accessory, Slot, accessories};
pub use stats::PlayerStats;

/// A band playing, for other mods: its tune, its teuf (from 0, no top) and its
/// players' UUIDs.
#[derive(Clone, Debug, PartialEq)]
pub struct BandTeuf {
    /// The tune's name.
    pub tune: String,
    pub teuf: u32,
    pub players: Vec<u128>,
}

use client::Client;
use mod_api::{AnvilUpdateEvent, GrindstonePlaceEvent, GrindstoneTakeEvent};
use mod_api::{
    ArmPoseTransformEvent, ClientDisconnectingEvent, ClientHost, ClientSetupEvent,
    ClientTickPreEvent, Command, CommandArgumentValue, CommandEvent, CommandSource,
    CriticalHitEvent, DamageItemEvent, DataLoadContext, EntityInteractEvent, EntityJoinLevelEvent,
    EntityRenderLayer, EquipmentRenderPart, EquipmentRenderSlot, FireworkExplodeEvent, Flow,
    GetArmPoseEvent, HighlightTipEvent, Hooks, HostSide, IPayloadContext, IPayloadHandler,
    Identifier, InteractionResult, ItemPart, ItemStack, ItemTooltipEvent, KeyMappingPreEvent,
    KeyRegistration, LayerTarget, LevelRandomHost, LevelTickPostEvent, LivingDropsEvent,
    LivingEntityUseItemFinishEvent, LivingExperienceDropEvent, LivingIncomingDamageEvent,
    LoopContext, LootTableLoadEvent, ModelBakingCompletedEvent, PayloadBytes, PayloadHandleError,
    PayloadId, PlaySoundEvent, PlayerLoggedInEvent, PlayerLoggedOutEvent, PlayerModel, PlayerRef,
    PlayerTurnEvent, RegisterClientCommandsEvent, RegisterCommandsEvent, RegisterEntityLayersEvent,
    RegisterEntityRenderersEvent, Registrar, RegistrationContext, RenderFramePostEvent,
    RenderFramePreEvent, RenderGuiPostEvent, RenderHandEvent, RenderWornEquipmentEvent,
    RightClickItemEvent, RunModCommandEvent, ScreenClosingEvent, ScreenMouseButtonPressedPreEvent,
    ScreenRenderPostEvent, ServerHost, ServerStartedEvent, ServerStoppingEvent, ServerTickEvent,
    ServerTickPhase, SettingSpec, StandaloneModelsEvent,
};
use mod_api::{BreakBlockEvent, RightClickBlockEvent};
use server::{Blow, Server};
use stats::Measure;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

static SERVER: LazyLock<Mutex<Server>> = LazyLock::new(Default::default);
static CLIENT: LazyLock<Mutex<Client>> = LazyLock::new(Default::default);

fn server() -> MutexGuard<'static, Server> {
    SERVER.lock().unwrap_or_else(|e| e.into_inner())
}

fn client() -> MutexGuard<'static, Client> {
    CLIENT.lock().unwrap_or_else(|e| e.into_inner())
}

/// An instrument as an item, for other mods (the phone's shop): `kind` one
/// of `trumpet`, `trombone`, `bass_drum`, `snare_drum`, `euphonium`,
/// `sousaphone`, `alto_sax`, `tenor_sax`, `baritone_sax`, `mellophone`,
/// `flute`, `clarinet`, `marimba`, or a hand percussion: `tambourine`,
/// `maracas`, `triangle`, `claves`, `guiro`; `rarity` 0 (Normal) to 4 (Légendaire); `wear`
/// 0 (new), 1 ("poqué") or 2 ("très poqué"), never out of order.
pub fn instrument_stack(
    host: &dyn ServerHost,
    kind: &str,
    rarity: u8,
    wear: u8,
) -> Option<ItemStack> {
    let instrument = Instrument::from_id(kind)?;
    let rarity = Rarity::from_index(rarity)?;
    let wear = match wear {
        0 => 0.0,
        1 => 0.6,
        _ => server::STARTER_WEAR,
    };
    server::instrument_stack(host, instrument, rarity, wear)
}

/// The instruments' ids, as `instrument_stack` takes them.
pub fn instrument_kinds() -> Vec<&'static str> {
    Instrument::ALL.iter().map(|i| i.id()).collect()
}

/// Bottle caps (`instruments:bottle_cap`) in `player`'s inventory.
pub fn count_caps(host: &dyn ServerHost, player: PlayerRef) -> u32 {
    server::count_caps(host, player)
}

/// Takes `count` bottle caps from `player`: all of them, or none (false)
/// when they have fewer.
pub fn take_caps(host: &mut dyn ServerHost, player: PlayerRef, count: u32) -> bool {
    server::take_caps(host, player, count)
}

/// Gives `player` `count` bottle caps.
pub fn give_caps(host: &mut dyn ServerHost, player: PlayerRef, count: u32) -> bool {
    server::give_caps(host, player, count)
}

/// Every player's stats (time played, by instrument, notes, best teuf,
/// beers drunk), the most played first; empty on a client.
pub fn player_stats(_: &dyn ServerHost) -> Vec<PlayerStats> {
    server().stats.all()
}

/// A score of each tune `player` doesn't know on the instrument in their
/// hand, with the tune's id; `None` without an instrument. Since 0.1.33.
pub fn scores_for(host: &dyn ServerHost, player: PlayerRef) -> Option<Vec<(String, ItemStack)>> {
    server().scores_for(host, player)
}

/// Counts one more arrest of `player` in the stats. Since 0.1.30.
pub fn arrested(host: &dyn ServerHost, player: PlayerRef) {
    server().arrested(host, player);
}

/// Each tune's record: its name, the teuf and the players who made it.
pub fn tune_records(_: &dyn ServerHost) -> Vec<(String, u32, Vec<String>)> {
    server().stats.tune_records()
}

/// The bands playing on the server, with their teuf.
pub fn bands(host: &dyn ServerHost) -> Vec<BandTeuf> {
    let players = host.players().server_players();
    server().bands(|entity| {
        players
            .iter()
            .find(|p| p.entity().id() == entity)
            .map(|p| p.uuid())
    })
}

/// A player playing, for other mods: where, their band's teuf (0 playing
/// alone or freely) and the beat they keep.
#[derive(Clone, Debug, PartialEq)]
pub struct Playing {
    pub player: u128,
    pub dimension: String,
    pub at: [f64; 3],
    pub teuf: u32,
    /// The beat in ticks and a game tick on it (120 a minute in free play).
    pub beat: (i64, i64),
    /// The band they play a tune in, the same from its first note to its
    /// last (as `start_band` numbers them); None in free play. Since 0.1.26.
    pub band: Option<u32>,
}

/// The players who played a note in the last two seconds or play a tune.
pub fn playing(host: &dyn ServerHost) -> Vec<Playing> {
    server().playing(host)
}

/// Other mods' people dancing now, where they stand: they count as dancers
/// in the teuf of the bands around them. `source` names the mod; each call
/// replaces its list, which counts for 3 seconds.
pub fn set_dancers(source: &str, dancers: Vec<[f64; 3]>) {
    server::set_dancers(source, dancers);
}

/// On a client: the teuf (from 0, no top) of the band it hears that plays
/// closest to `at`, within 32 blocks; None when none plays there.
pub fn teuf_near(host: &dyn ClientHost, at: [f64; 3]) -> Option<u32> {
    client().teuf_near(host, at)
}

/// Starts a band of other mods' people (a mod's mobs, `musicians`: their
/// entity ids and instruments, as `instrument_kinds` names them) playing the
/// tune `tune` (its id: a built-in one, or one of the server's) from where
/// they stand, a little after now. Each plays their instrument's part as a
/// player with a Légendaire instrument would, every octave and accessory
/// unlocked; those whose instrument has no part in the tune stay out. When
/// the tune has several parts for an instrument, its musicians take them in
/// order (the first the part 1, the next the part 2…), or the one a
/// musician names: `trumpet_2` instead of `trumpet` (`tune_part_names`).
/// Everyone around hears it as any band, and players nearby may join it
/// (N). It ends with the tune (a looping one goes round until stopped), when
/// all its people are dead or gone, or with `stop_band`. Its id, or why not.
pub fn start_band(
    host: &mut dyn ServerHost,
    tune: &str,
    musicians: &[(u32, &str)],
) -> Result<u32, String> {
    let musicians: Vec<(u32, Instrument, Option<u8>)> = musicians
        .iter()
        .filter_map(|&(entity, kind)| {
            let (instrument, voice) = tunes::read_part_name(kind)?;
            Some((entity, instrument, voice))
        })
        .collect();
    server().start_band(host, tune, &musicians)
}

/// Band `id` (from `start_band`) stops at once, for everyone playing in it,
/// players who joined too: every client around stops its notes.
pub fn stop_band(host: &mut dyn ServerHost, id: u32) {
    server().stop_band(host, id);
}

/// Whether band `id` (from `start_band`) still plays.
pub fn band_playing(id: u32) -> bool {
    server().band_playing(id)
}

/// The instruments with a part in the server's tune `tune` (its id), as
/// `instrument_kinds` names them; None when there is no such tune.
pub fn tune_parts(tune: &str) -> Option<Vec<&'static str>> {
    let server = server();
    let (_, music) = server.tunes.find(tune)?;
    let parts = Instrument::ALL
        .iter()
        .filter(|i| music.has_part(**i))
        .map(|i| i.id())
        .collect();
    Some(parts)
}

/// Each part of the server's tune `tune` (its id) that plays, as a tune
/// file names it: `trumpet`, `trumpet_2`… (`start_band` takes these names);
/// None when there is no such tune.
pub fn tune_part_names(tune: &str) -> Option<Vec<String>> {
    let server = server();
    let (_, music) = server.tunes.find(tune)?;
    Some(music.part_names())
}

/// The name the players see of the server's tune `tune` (its id): "Les
/// Saints" for `saints`; None when there is no such tune.
pub fn tune_name(tune: &str) -> Option<String> {
    let server = server();
    let (_, music) = server.tunes.find(tune)?;
    Some(music.name.clone())
}

/// How another mod's person plays in a band this client hears, for its
/// drawing (`Person`) and its moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandPlay {
    /// 1 as a note starts, down to 0 after it.
    pub beat: f32,
    /// That note was the right hand's (a drum's sticks take turns).
    pub right_hand: bool,
    /// The tune's beats since the band started, to move in time.
    pub beats: f32,
}

/// On a client: how entity `entity` plays in a band it hears, `partial`
/// ticks after this tick (0 to 1); None when it plays in none.
pub fn band_play(entity: u32, partial: f32) -> Option<BandPlay> {
    let (start, beat) = client().band_of(entity)?;
    Some(looks::band_play(entity, start, beat, partial))
}

#[derive(Default)]
struct Instruments;

#[mod_api::horizon_mod]
impl Hooks for Instruments {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        for (id, key) in [
            (client::SHARP_KEY, "key.keyboard.left.alt"),
            (client::OCTAVE_DOWN_KEY, "key.keyboard.down"),
            (client::OCTAVE_UP_KEY, "key.keyboard.up"),
            (client::OCTAVE_DOWN_PAGE_KEY, "key.keyboard.page.down"),
            (client::OCTAVE_UP_PAGE_KEY, "key.keyboard.page.up"),
            (client::TUNES_KEY, "key.keyboard.n"),
            (client::PANEL_KEY, "key.keyboard.u"),
        ] {
            r.register_key_mapping(
                KeyRegistration::new(id, key)
                    .label(&format!("key.instruments.{id}"))
                    .category("key.category.instruments"),
            );
        }
        // How the others' notes are heard: soft (`spatial`) or where they are.
        let spatial = client::SPATIAL_SETTING;
        let setting = SettingSpec::choice(
            spatial,
            format!("setting.instruments.{spatial}"),
            ["douce", "realiste"].map(|o| format!("setting.instruments.{spatial}.{o}")),
            0,
        )
        .tooltip(format!("setting.instruments.{spatial}.tooltip"));
        if let Err(e) = r.register_setting(setting) {
            log::warn!("instruments: setting {spatial}: {e}");
        }
        let mut items = Vec::new();
        for instrument in Instrument::ALL {
            for rarity in Rarity::ALL {
                let key = r.item_key(&format!(
                    "instruments:{}",
                    instrument::item_path(instrument, rarity)
                ));
                items.push((key, instrument, rarity));
                r.item_part(key, InstrumentItem);
            }
        }
        server::set_items(items);
        bursts::set_particles(
            r.particle_key("minecraft:note"),
            r.particle_key("minecraft:firework"),
        );
        percussion::register(r);
        looks::register(r);
        tip_box::register(r);
        let mut events = r.payload_handlers();
        let mut channels = events.registrar("1");
        for id in [
            proto::NOTE,
            proto::ASK,
            proto::CHOOSE,
            proto::WRITE,
            proto::SCALE,
            proto::PANEL,
        ] {
            channels.play_to_server(PayloadId(id.into()), Arc::new(ToServer(id)));
        }
        for id in [
            proto::HEARD,
            proto::SESSION,
            proto::STARTER,
            proto::TUNE,
            proto::KNOWN,
            proto::MINE,
            audience::DANCE,
            audience::TOSS,
        ] {
            channels.play_to_client(PayloadId(id.into()), Some(Arc::new(ToClient(id))));
        }
    }

    // ---- Server ----

    fn register_entity_renderers(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterEntityRenderersEvent<'_>,
    ) {
        for (n, kind) in audience::KINDS.iter().enumerate() {
            let sprite = format!("instruments:entity/listener_{}", n + 1);
            let listener = people::Listener::new(sprite);
            event
                .renderers
                .register(kind.to_string(), Arc::new(listener));
        }
    }

    fn server_started(&self, _: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        let here = std::env::current_dir().unwrap_or_default();
        let config = config::Config::load(&here).unwrap_or_else(|e| {
            log::error!("instruments: {e}; using the defaults");
            config::Config::default()
        });
        server().start(&here.join("instruments"), config);
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        server().stop(host);
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            server().level_ticked(host, event.level);
        }
    }

    /// A firework above a band: more teuf. One with no star bursts nothing.
    fn firework_explode(&self, _: &mut dyn ServerHost, event: &mut FireworkExplodeEvent) {
        if event.bursts > 0 {
            server().firework(event.pos);
        }
    }

    /// One of the audience from an old save (they are never saved, but a
    /// crash may leave one) stays out of the world.
    fn entity_join_level(
        &self,
        _: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        if event.loaded_from_disk && audience::KINDS.contains(&event.kind) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// The audience drops nothing...
    fn living_drops(&self, _: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        if audience::KINDS.contains(&event.kind) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// ...nor experience...
    fn living_experience_drop(
        &self,
        _: &mut dyn ServerHost,
        event: &mut LivingExperienceDropEvent<'_>,
    ) -> Flow {
        if audience::KINDS.contains(&event.kind) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// ...and doesn't trade or get tied up: only the hat gets an answer.
    fn entity_interact(
        &self,
        host: HostSide,
        event: &mut EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        if !audience::KINDS.contains(&event.kind) {
            return None;
        }
        // Success on both sides, so that the other hand isn't tried too.
        let hat = match host {
            HostSide::Server(host) => {
                let hat = event.stack.is_some_and(|s| server::is_hat(&*host, s));
                if hat && let Some(player) = host.players().acting_player() {
                    server().pass_hat(host, player, event.entity);
                }
                hat
            }
            HostSide::Client(host) => event.stack.is_some_and(|s| server::is_hat(&*host, s)),
        };
        Some(if hat {
            InteractionResult::Success
        } else {
            InteractionResult::Fail
        })
    }

    /// Caps in the tip box, or out of it.
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        if !tip_box::clicked(host, event.click) {
            return Flow::Continue;
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        tip_box::breaks(host, event.pos)
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            server().tick(host);
        }
    }

    /// A beer or two, sometimes, in village houses' chests; an old score in
    /// some of the villages mod's (`server::extra_loot`).
    fn loot_table_load(&self, _: &dyn DataLoadContext, event: &mut LootTableLoadEvent<'_>) {
        let Some(pool) = server::extra_loot(event.id) else {
            return;
        };
        if let Some(pools) = event.table.get_mut("pools").and_then(|p| p.as_array_mut()) {
            pools.push(pool);
        }
    }

    fn player_logged_in(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        server().joined(event.player);
    }

    /// A beer drunk, for the stats.
    fn living_entity_use_item_finish(
        &self,
        host: HostSide,
        event: &mut LivingEntityUseItemFinishEvent<'_>,
    ) {
        let HostSide::Server(host) = host else {
            return;
        };
        let tags = host.tags();
        let beer = Identifier::parse(server::BEERS)
            .ok()
            .and_then(|id| tags.key(&id))
            .is_some_and(|beers| tags.is_in_tag(event.stack.item(), beers) == Some(true));
        if event.entity.is_some() || !beer {
            return;
        }
        if let Some(player) = host.players().acting_player() {
            server().drank(host, player);
        }
    }

    fn player_logged_out(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        server().left(event.player);
    }

    /// A drum and an accessory at the anvil: the accessory mounted.
    fn anvil_update(&self, _: HostSide, event: &mut AnvilUpdateEvent<'_>) -> Flow {
        percussion::anvil(event.update);
        Flow::Continue
    }

    /// A drum alone in the grindstone: its last accessory comes off.
    fn grindstone_place(
        &self,
        _: &mut dyn ServerHost,
        event: &mut GrindstonePlaceEvent<'_>,
    ) -> Flow {
        percussion::grindstone_place(event.place);
        Flow::Continue
    }

    fn grindstone_take(&self, _: &mut dyn ServerHost, event: &mut GrindstoneTakeEvent<'_>) -> Flow {
        percussion::grindstone_take(event.take);
        Flow::Continue
    }

    /// A hit with an instrument: a bonk, and none at all with one out of
    /// order. The audience is never hurt.
    fn living_incoming_damage(
        &self,
        _: &mut dyn LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        if audience::KINDS.contains(&event.kind) {
            return Flow::Cancel;
        }
        let melee = event.source.causing > 0 && event.source.causing == event.source.direct;
        let Some(weapon) = event.weapon.filter(|_| melee) else {
            return Flow::Continue;
        };
        let Some((instrument, rarity)) = server::identify(weapon) else {
            return Flow::Continue;
        };
        let broken = Wear::of(weapon.damage(), rarity.durability()) == Wear::Broken;
        server().blow(Blow {
            victim: event.entity as u32,
            instrument,
            broken,
        });
        if broken { Flow::Cancel } else { Flow::Continue }
    }

    /// The saxophones' critical hits hurt more.
    fn critical_hit(&self, host: &mut dyn ServerHost, event: &mut CriticalHitEvent<'_>) {
        let sax = host
            .players()
            .acting_player()
            .and_then(|p| server::holding(&*host, p))
            .is_some_and(|(i, _, _)| matches!(i, Instrument::AltoSax | Instrument::TenorSax));
        if sax && event.critical {
            event.damage_multiplier = event.damage_multiplier.max(1.8);
        }
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::new("instruments starter"));
        event
            .commands
            .push(Command::op("instruments starter reset <player:player>", 2));
        // The rankings: open to everyone, they only read.
        event.commands.push(Command::new("instruments classement"));
        event
            .commands
            .push(Command::new("instruments classement <what:word>"));
        event
            .commands
            .push(Command::new("instruments classement <what:word> <of:word>"));
        event.commands.push(Command::op("instruments stats", 2));
        event
            .commands
            .push(Command::op("instruments stats <player:word>", 2));
        event.commands.push(Command::op(
            "instruments partition <player:player> <tune:word> <instrument:word>",
            2,
        ));
        event.commands.push(Command::op("instruments recharger", 2));
        event.commands.push(Command::op("instruments regler", 2));
        event
            .commands
            .push(Command::op("instruments regler <cle:word>", 2));
        event.commands.push(Command::op(
            "instruments regler <cle:word> <valeur:text>",
            2,
        ));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let words: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        if words.first() != Some(&"instruments") {
            return Flow::Continue;
        }
        let me = match event.source {
            CommandSource::Player { player, .. } => Some(*player),
            _ => None,
        };
        let answer = if words.get(1) == Some(&"partition") {
            let word = |name| match event.command.argument(name) {
                Some(CommandArgumentValue::String(s)) => s.clone(),
                _ => String::new(),
            };
            match event.command.argument("player") {
                Some(CommandArgumentValue::Player(p)) => {
                    let p = *p;
                    server().give_scores(host, p, &word("tune"), &word("instrument"))
                }
                _ => "Nomme le joueur.".to_owned(),
            }
        } else if words.get(1) == Some(&"regler") {
            regler(host, event)
        } else if words.get(1) == Some(&"recharger") {
            let config = config::Config::load(&std::env::current_dir().unwrap_or_default());
            if let Err(e) = &config {
                log::error!("instruments: {e}; the tunes everyone knows stay as they were");
            }
            server().reload_tunes(host, config.ok().map(|c| c.known_tunes))
        } else if words.get(1) == Some(&"classement") {
            let word = |name| match event.command.argument(name) {
                Some(CommandArgumentValue::String(s)) => Some(s.as_str()),
                _ => None,
            };
            // Names as they are now: the stats note them once a minute.
            for p in host.players().server_players() {
                if let Some(name) = p.name(&*host) {
                    server().stats.seen(p.uuid(), name);
                }
            }
            ranking_answer(me.map(|p| p.uuid()), word("what"), word("of"))
        } else if words.get(1) == Some(&"stats") {
            stats_answer(&*host, me, event.command.argument("player"))
        } else if words.get(2) == Some(&"reset") {
            match event.command.argument("player") {
                Some(CommandArgumentValue::Player(p)) => {
                    let p = *p;
                    if server().reset_starter(p.uuid()) {
                        server().offer_starter(host, p);
                        "Il pourra choisir un nouvel instrument.".to_owned()
                    } else {
                        "Il n'avait pas encore choisi d'instrument.".to_owned()
                    }
                }
                _ => "Nomme le joueur.".to_owned(),
            }
        } else {
            match me {
                Some(p) if server().offer_starter(host, p) => return Flow::Cancel,
                Some(_) => "Tu as déjà reçu ton premier instrument.".to_owned(),
                None => "Seul un joueur choisit son instrument.".to_owned(),
            }
        };
        match me {
            Some(p) => server::tell(host, p, &answer),
            None => log::info!("instruments: {answer}"),
        }
        Flow::Cancel
    }

    // ---- Client ----

    fn register_client_commands(
        &self,
        _: &mut dyn ClientHost,
        event: &mut RegisterClientCommandsEvent<'_>,
    ) {
        event.commands.push(Command::new(NOTES_LOG));
    }

    /// `/instruments-notes`: logs each note particle, or stops.
    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        if event.command.trim() != NOTES_LOG {
            return Flow::Continue;
        }
        let line = if looks::toggle_debug() {
            "Notes : chaque particule est écrite dans le journal du jeu."
        } else {
            "Notes : journal arrêté."
        };
        let _ = host.show_action_bar(mod_api::Text::literal(line));
        Flow::Cancel
    }

    fn client_setup(&self, host: &mut dyn ClientHost, _: &mut ClientSetupEvent) {
        // The audience bends and dances the animations library's dances, so
        // do the players standing by a band with the teuf, and a player's
        // arms stay on the instrument they wear.
        mod_api::if_installed!(host, animations, {
            people::animate();
            looks::animate();
            dancing::animate();
        });
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        picker_tick(host);
        earmuffs::tick(host);
        client().tick(host);
        looks::show_notes(host);
    }

    /// The instruments quieter under the ear defenders (`earmuffs`), as
    /// they start and while they sound.
    fn play_sound(&self, _: &dyn LoopContext, event: &mut PlaySoundEvent<'_>) {
        if let Some(sound) = event.sound {
            sound.effects.gain = earmuffs::heard(&sound.identifier, sound.effects.gain);
        }
    }

    fn client_disconnecting(&self, _: &dyn ClientHost, _: &mut ClientDisconnectingEvent) {
        client().disconnected();
    }

    fn key_mapping_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut KeyMappingPreEvent<'_>,
    ) -> Flow {
        if client().key(host, event.mapping, event.pressed) && event.pressed {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn render_frame_pre(&self, _: &mut dyn ClientHost, _: &mut RenderFramePreEvent) {
        client::set_in_frame(true);
    }

    fn render_frame_post(&self, _: &mut dyn ClientHost, _: &mut RenderFramePostEvent) {
        client::set_in_frame(false);
    }

    /// The arrows choose the octave: with an instrument in hand they don't
    /// turn the view. The mouse still does.
    fn player_turn(&self, host: &dyn ClientHost, _: &mut PlayerTurnEvent) -> Flow {
        if client::arrows_turn(host) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        client::tooltip(host, event.stack, event.lines);
    }

    /// The teuf, or the band close by to join.
    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        panel::hud(&client(), host, &mut *event.draw, event.corners);
    }

    /// A score, used: its tune learned (on the server). An old score:
    /// deciphered into a score.
    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let click = event.click;
        let used = match host {
            HostSide::Server(host) => {
                let score = server::score_of(&*host, click.stack).is_some();
                let old = server::is_old_score(&*host, click.stack);
                (score && server().use_score(host, click.player, click.hand))
                    || (old && server().use_old_score(host, click.player, click.hand))
            }
            HostSide::Client(host) => {
                server::score_of(&*host, click.stack).is_some()
                    || server::is_old_score(&*host, click.stack)
            }
        };
        if !used {
            return Flow::Continue;
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    fn get_arm_pose(
        &self,
        _: &dyn ClientHost,
        event: &mut GetArmPoseEvent<'_>,
    ) -> Option<mod_api::ArmPose> {
        let playing = client().playing(event.entity_id);
        looks::arm_pose(
            event.entity_id,
            event.hand,
            event.stack,
            event.humanoid,
            playing,
        )
    }

    fn arm_pose_transform(&self, _: &dyn ClientHost, event: &mut ArmPoseTransformEvent<'_>) {
        looks::arm_angles(event);
    }

    fn render_worn_equipment(&self, _: &dyn ClientHost, event: &mut RenderWornEquipmentEvent<'_>) {
        let entity = event.entity;
        let player = entity.kind == "minecraft:player";
        let [main, off] = looks::seen(
            entity.id,
            entity.body_yaw,
            entity.head_yaw,
            entity.pitch,
            player,
        );
        for (hide, slot) in [
            (main, EquipmentRenderSlot::MainHand),
            (off, EquipmentRenderSlot::OffHand),
        ] {
            if hide {
                event.equipment.hide(slot, EquipmentRenderPart::Base);
            }
        }
    }

    fn render_hand(&self, _: &dyn ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
        if looks::hand(event.render, event.draw) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn register_entity_layers(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterEntityLayersEvent<'_>,
    ) {
        let layer: Arc<dyn EntityRenderLayer> = Arc::new(looks::Layer);
        for model in [PlayerModel::Wide, PlayerModel::Slim] {
            if let Err(e) = event.layers.add(LayerTarget::Player(model), layer.clone()) {
                log::warn!("instruments: no layer on the players: {e:?}");
            }
        }
    }

    fn standalone_models(&self, _: &RegistrationContext, event: &mut StandaloneModelsEvent<'_>) {
        looks::standalone_models(event.models);
        percussion::standalone_models(event.models);
    }

    fn model_baking_completed(&self, host: &mut dyn ClientHost, _: &mut ModelBakingCompletedEvent) {
        looks::baked(&*host);
        percussion::baked(&*host);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.mod_screen() == Some(client::ID) {
            client().draw(&mut *event.draw, host, event.screen.mouse);
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(client::ID) || event.button != 0 {
            return Flow::Continue;
        }
        let size = [event.screen.rect[2], event.screen.rect[3]];
        let mut picks = PICKS.lock().unwrap_or_else(|e| e.into_inner());
        picks.push((size, event.screen.mouse));
        Flow::Cancel
    }

    fn screen_closing(&self, _: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
        // A pick closes the picker from inside `client()`: waiting on the lock
        // here would freeze the game, and that close isn't a "closed without a pick".
        if event.screen.id == "mod" && CLIENT.try_lock().is_ok_and(|c| c.on_screen()) {
            CLOSED.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// The client command that logs the note particles.
const NOTES_LOG: &str = "instruments-notes";

/// What `/instruments stats [player]` says: someone's stats, by the name
/// they were last seen with, or the one asking's own.
fn stats_answer(
    host: &dyn ServerHost,
    me: Option<PlayerRef>,
    name: Option<&CommandArgumentValue>,
) -> String {
    let server = server();
    let (found, who) = match (name, me) {
        (Some(CommandArgumentValue::String(name)), _) => (server.stats.named(name), name.clone()),
        (_, Some(me)) => (
            server.stats.of(me.uuid()),
            me.name(host).unwrap_or_default(),
        ),
        _ => return "Nomme le joueur.".to_owned(),
    };
    match found {
        Some(mut stats) => {
            if stats.name.is_empty() {
                stats.name = who;
            }
            stats::describe(&stats)
        }
        None => format!("{who} n'a encore ni joué ni bu."),
    }
}

/// `regler`: the settings, or one, or a new value, in use at once.
fn regler(host: &mut dyn ServerHost, event: &RunModCommandEvent<'_>) -> String {
    let word = |name| match event.command.argument(name) {
        Some(CommandArgumentValue::String(s)) => Some(s.trim()),
        _ => None,
    };
    let here = std::env::current_dir().unwrap_or_default();
    let check = |text: &str| config::Config::parse(text).map(|_| ());
    let (file, default) = (here.join(config::FILE), config::DEFAULT);
    let said = settings::answer(&file, default, check, word("cle"), word("valeur"));
    match config::Config::load(&here) {
        Ok(config) => server().set_config(host, config),
        Err(e) => return e,
    }
    said.unwrap_or_else(|e| e)
}

/// `/instruments classement [teuf|notes|temps] [instrument|morceau]`.
fn ranking_answer(me: Option<u128>, what: Option<&str>, of: Option<&str>) -> String {
    let measure = match what.map(str::to_lowercase).as_deref() {
        None | Some("teuf") => Measure::Teuf,
        Some("notes") => Measure::Notes,
        Some("temps") => Measure::Time,
        Some(_) => {
            return "Classement : teuf, notes ou temps, puis un instrument ou un morceau."
                .to_owned();
        }
    };
    let server = server();
    let Some(of) = of else {
        return stats::ranking_text(&server.stats, measure, None, me);
    };
    let wanted = of.to_lowercase().replace('-', "_");
    let instrument = Instrument::ALL
        .into_iter()
        .find(|i| i.id() == wanted || i.name().to_lowercase().replace(' ', "_") == wanted);
    if let Some(instrument) = instrument {
        return stats::ranking_text(&server.stats, measure, Some(instrument), me);
    }
    let tune = server.tunes.find(of).map(|(_, t)| t.name.clone());
    if tune.is_none() && server.stats.tune_record(of).is_none() {
        return format!("Je ne connais ni l'instrument ni le morceau « {of} ».");
    }
    if measure != Measure::Teuf {
        return "Par morceau, seul le record de teuf compte.".to_owned();
    }
    stats::tune_record_text(&server.stats, of).unwrap_or_else(|| {
        let name = tune.unwrap_or_else(|| of.to_owned());
        format!("Pas encore de record sur « {name} ».")
    })
}

/// Clicks in the picker, acted on at the next tick (the screen hooks can't
/// send or close).
static PICKS: Mutex<Vec<([f32; 2], [f32; 2])>> = Mutex::new(Vec::new());
/// The picker was closed without a pick.
static CLOSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Runs what the screen hooks left for the tick.
fn picker_tick(host: &mut dyn ClientHost) {
    let picks = std::mem::take(&mut *PICKS.lock().unwrap_or_else(|e| e.into_inner()));
    let mut client = client();
    for (size, mouse) in picks {
        client.click(host, size, mouse);
    }
    if CLOSED.swap(false, std::sync::atomic::Ordering::Relaxed)
        && host.mod_screen() != Some(client::ID)
    {
        client.screen_closed(host);
    }
}

/// What the instruments' items do besides the game's own: they never break,
/// and their name keeps their quality's colour.
struct InstrumentItem;

#[mod_api::horizon_part]
impl ItemPart for InstrumentItem {
    /// Worn down to its last point, it stays "out of order" instead of breaking.
    fn damage_item(&self, _: &mut dyn ServerHost, event: &mut DamageItemEvent<'_>) -> Flow {
        if let Some((_, rarity)) = server::identify(event.stack) {
            let left = (rarity.durability() - 1).saturating_sub(event.stack.damage());
            event.amount = event.amount.min(left as i32);
            event.break_now = false;
        }
        Flow::Continue
    }

    fn highlight_tip(&self, _: &dyn ClientHost, event: &mut HighlightTipEvent<'_>) {
        client::highlight(event.stack, event.name);
    }
}

/// What a client sends.
struct ToServer(&'static str);

impl IPayloadHandler for ToServer {
    fn handle(
        &self,
        payload: PayloadBytes,
        cx: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else {
            return Ok(());
        };
        let Ok(host) = cx.server_host() else {
            return Ok(());
        };
        let bytes = &payload.0;
        // A malformed message is ignored: failing would end the player's session.
        match self.0 {
            proto::NOTE => {
                if let Some((seq, sound, on)) = proto::read_note(bytes) {
                    server().note(host, player, seq, sound, on);
                }
            }
            proto::ASK => {
                if let [a, b, toggle] = bytes[..] {
                    let tune = usize::from(u16::from_le_bytes([a, b]));
                    server().ask(host, player, tune, toggle != 0);
                }
            }
            proto::WRITE => {
                if let [a, b] = bytes[..] {
                    let tune = usize::from(u16::from_le_bytes([a, b]));
                    server().write_score(host, player, tune);
                }
            }
            proto::SCALE => {
                let scale = match bytes[..] {
                    [tonic, mode] => instrument::Mode::from_index(mode)
                        .and_then(|mode| instrument::Scale::new(tonic, mode)),
                    _ => None,
                };
                if let Some(scale) = scale {
                    server().set_scale(host, player, scale);
                }
            }
            proto::PANEL => server().send_mine(host, player),
            _ => {
                if let Some(instrument) = bytes.first().and_then(|i| Instrument::from_index(*i)) {
                    server().choose(host, player, instrument);
                }
            }
        }
        Ok(())
    }
}

/// What the server sends.
struct ToClient(&'static str);

impl IPayloadHandler for ToClient {
    fn handle(
        &self,
        payload: PayloadBytes,
        cx: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let Ok(host) = cx.client_host() else {
            return Ok(());
        };
        let bytes = &payload.0;
        match self.0 {
            proto::HEARD => {
                if let Some(note) = proto::read_heard(bytes) {
                    client().heard(host, note);
                }
            }
            proto::SESSION => {
                let mut client = client();
                match proto::read_session(bytes, &client.tunes) {
                    Some(session) => client.session(host, session),
                    None => {
                        if let Some(id) = proto::session_id(bytes) {
                            client.forget(id);
                        }
                    }
                }
            }
            proto::TUNE => {
                if let Some((n, tune)) = proto::read_tune(bytes) {
                    client().tune(n, tune);
                }
            }
            proto::KNOWN => client().known(bytes),
            proto::MINE => client().mine(bytes),
            audience::DANCE => {
                people::dancers(bytes);
            }
            audience::TOSS => {
                people::tossed(bytes);
            }
            _ => client().offer_starter(host),
        }
        Ok(())
    }
}
