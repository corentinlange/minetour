//! Police officers who come when called: a few officers appear about 30
//! blocks from the caller, walk up to them, stay around them for two minutes,
//! then walk away and vanish. They carry a baton: hit one, and its patrol and
//! the officers nearby chase the attacker and strike back for a while. They
//! can be killed, and can't be led or traded with. A few blows of theirs in a
//! row, and the player wakes up in a cell of the hub's police station
//! (`arrest`; with the hub mod).
//!
//! Other mods call them with [`dispatch`]; `/police` calls them for testing.
//! [`dial`] also answers for more services: a delivery courier who brings
//! the caller a little something, and a brass band that comes and plays for
//! them.
//!
//! Every week or so a band passes through a town where a player is, and plays
//! one of the instruments mod's tunes on its instruments (`passing`, `tour`);
//! the server's owner adds bands with a file each (`fanfares`).
//!
//! Players who play the instruments mod's instruments at night by the world
//! spawn get a patrol too, after a neighbor's warning (`noise`). Whoever keeps
//! hitting officers gets waves of reinforcements (`waves`).
//!
//! Officers who can't catch someone throw a smoke canister at them, and
//! stones at who they can't get to (`throwing`, `missiles`).
//!
//! The Fanfareball, a brass ball to throw, catches one of these bands and lets
//! it out again where it is thrown (`balls`).
//!
//! Installed on the server and on every client (`side = "both"`): officers,
//! courier and musicians are entity types of this mod (`police:officer_1`
//! to `_4`, `police:courier`, `police:musician_1` to `_4`,
//! `police:happening_trumpet`..., copies of the wandering trader's class),
//! and the client draws them as people.
mod anger;
mod arrest;
mod ball;
mod ball_look;
mod balls;
mod client;
mod config;
mod fanfares;
mod happening;
mod loot;
mod missile_look;
mod missiles;
mod noise;
mod passing;
mod patrol;
mod server;
mod settings;
mod spot;
mod throwing;
mod tour;
mod tune;
mod vans;
mod visit;
mod visitors;
mod waves;

use config::Config;
use mod_api::{
    ClientHost, ClientSetupEvent, Command, CommandArgumentValue, CommandSource,
    ComputeFogColorEvent, EntityInteractEvent, EntityJoinLevelEvent, Flow, Hand,
    HearsProjectileImpactsEvent, Hooks, HostSide, IPayloadContext, IPayloadHandler, Identifier,
    InteractionResult, ItemDrop, ItemStack, ItemTooltipEvent, LevelRandomHost, LevelTickPostEvent,
    LivingDamagePostEvent, LivingDeathEvent, LivingDropsEvent, LivingExperienceDropEvent,
    LivingIncomingDamageEvent, PayloadBytes, PayloadHandleError, PayloadId, ProjectileImpactEvent,
    RegisterCommandsEvent, RegisterEntityRenderersEvent, Registrar, RegistrationContext,
    RightClickItemEvent, RunModCommandEvent, ServerHost, ServerStartedEvent, ServerStoppingEvent,
    ServerTickEvent, ServerTickPhase, Text,
};
use server::Police;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

/// Damage they don't take: from where they appear, and from crowding.
const HARMLESS: [&str; 3] = ["minecraft:fall", "minecraft:in_wall", "minecraft:cramming"];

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

/// The number to dial for the police (`police_number` in `config/police.toml`).
pub fn number() -> String {
    police().config.police_number.clone()
}

/// `caller` (a player's UUID) dials `number`: None when it is no service's
/// number. Else the service's name, for the call screen ("Police",
/// "Livraison", "Fanfare"), and Ok with a sentence saying who is coming, or
/// Err with why nobody is (both in French). The police goes as with
/// [`dispatch`]; the others have cooldowns of their own.
pub fn dial(caller: u128, number: &str) -> Option<(String, Result<String, String>)> {
    police().dial(caller, number)
}

/// Whether `number` is one of the services' numbers; nothing else happens.
pub fn is_service_number(number: &str) -> bool {
    police().is_service_number(number)
}

#[derive(Default)]
struct PoliceMod;

#[mod_api::horizon_mod]
impl Hooks for PoliceMod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        balls::set_keys(balls::Keys {
            item: r.item_key(balls::BALL),
            dust: r.particle_key("minecraft:dust"),
            end_rod: r.particle_key("minecraft:end_rod"),
            note: r.particle_key("minecraft:note"),
        });
        missiles::set_keys(missiles::Keys {
            puff: r.particle_key("police:fumes"),
            trail: r.particle_key("minecraft:campfire_cosy_smoke"),
            blindness: r.effect_key("minecraft:blindness"),
            slowness: r.effect_key("minecraft:slowness"),
        });
        let mut events = r.payload_handlers();
        let mut channels = events.registrar("1");
        channels.play_to_client(PayloadId(server::SWING.into()), Some(Arc::new(Swing)));
        channels.play_to_client(PayloadId(server::THROW.into()), Some(Arc::new(Throw)));
        channels.play_to_client(PayloadId(missiles::SMOKED.into()), Some(Arc::new(Smoked)));
        channels.play_to_client(PayloadId(server::CLOTHES.into()), Some(Arc::new(Clothes)));
    }

    fn register_entity_renderers(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterEntityRenderersEvent<'_>,
    ) {
        use client::{Hold, Person};
        for (n, kind) in server::KINDS.iter().enumerate() {
            let sprite = format!("police:entity/officer_{}", n + 1);
            let officer = Person::new(sprite, Hold::Baton, false, false);
            event
                .renderers
                .register(kind.to_string(), Arc::new(officer));
        }
        for (n, kind) in server::RIOT.iter().enumerate() {
            let sprite = format!("police:entity/riot_{}", n + 1);
            let officer = Person::new(sprite, Hold::Riot, false, false);
            event
                .renderers
                .register(kind.to_string(), Arc::new(officer));
        }
        event
            .renderers
            .register(vans::VAN.into(), Arc::new(client::Van::new()));
        let courier = Person::new("police:entity/courier".into(), Hold::Nothing, true, false);
        event
            .renderers
            .register(visitors::COURIER.into(), Arc::new(courier));
        for (n, kind) in visitors::MUSICIANS.iter().enumerate() {
            let sprite = format!("police:entity/musician_{}", n + 1);
            let hold = if n == 3 { Hold::Drum } else { Hold::Horn };
            let musician = Person::new(sprite, hold, false, true);
            event
                .renderers
                .register(kind.to_string(), Arc::new(musician));
        }
        // The passing bands' musicians: a type per instrument.
        let outfits: Vec<String> = (1..=client::HAPPENING_OUTFITS)
            .map(|n| format!("police:entity/happening_{n}"))
            .collect();
        for (part, kind, _) in happening::PARTS {
            let musician = Person::happening(outfits.clone(), part);
            event
                .renderers
                .register(kind.to_string(), Arc::new(musician));
        }
        event
            .renderers
            .register(balls::BALL.into(), Arc::new(ball_look::Flying));
        event
            .renderers
            .register(balls::LANDED.into(), Arc::new(ball_look::Landed));
        use missile_look::{Look, Missile};
        for (kind, look) in [
            (missiles::SMOKE, Look::Canister),
            (missiles::SMOKE_LANDED, Look::Lying),
            (missiles::STONE, Look::Stone),
        ] {
            event
                .renderers
                .register(kind.into(), Arc::new(Missile(look)));
        }
    }

    fn client_setup(&self, host: &mut dyn ClientHost, _: &mut ClientSetupEvent) {
        // People bend and walk the animations library's way, the band marches.
        mod_api::if_installed!(host, animations, {
            client::animate();
        });
        // The band plays the instruments mod's instruments, as players do.
        mod_api::if_installed!(host, instruments, {
            client::with_instruments();
        });
    }

    fn server_started(&self, host: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        let dir = std::env::current_dir().unwrap_or_default();
        let config = Config::load(&dir).unwrap_or_else(|e| {
            log::error!("police: {e}; using the defaults");
            Config::default()
        });
        let mut police = police();
        police.config = config;
        police.balls.load(host.world_dir());
        police.passing.load(host.world_dir(), &dir);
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

    /// One of them from an old save (they are never saved, but a crash may
    /// leave one) stays out of the world.
    fn entity_join_level(
        &self,
        _: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        if event.loaded_from_disk && (is_ours(event.kind) || missiles::is_kind(event.kind)) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// A hit on one of them: none from falling or being squeezed, and the
    /// others hear of who hit them.
    fn living_incoming_damage(
        &self,
        _: &mut dyn LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        if !is_ours(event.kind) {
            return Flow::Continue;
        }
        if event.kind == vans::VAN || HARMLESS.contains(&event.source.damage_type) {
            return Flow::Cancel;
        }
        if event.source.causing > 0 && event.entity > 0 {
            server::hit(event.entity as u32, event.source.causing as u32);
        }
        // A Fanfareball's musicians are hit for show: back into the ball.
        if event.entity > 0 && balls::guarded(event.entity as u32) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// A blow that took health from an officer counts for reinforcements...
    fn living_damage_post(
        &self,
        _: &mut dyn LevelRandomHost,
        event: &mut LivingDamagePostEvent<'_>,
    ) {
        if event.container.health_damage() > 0.0 && server::is_officer(event.kind) {
            server::struck(event.source.causing, 1);
        }
    }

    /// ...and one that killed them for more.
    fn living_death(&self, _: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
        if server::is_officer(event.kind) {
            server::struck(event.source.causing, waves::KILL);
        }
        Flow::Continue
    }

    /// Only an officer a player killed drops anything (`loot`)...
    fn living_drops(&self, host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        if !is_ours(event.kind) {
            return Flow::Continue;
        }
        event.drops.clear();
        let at = host.entity(event.entity).and_then(|e| e.position(&*host));
        let Some(at) = at.filter(|_| event.recently_hit && server::is_officer(event.kind)) else {
            return Flow::Cancel;
        };
        let riot = server::RIOT.contains(&event.kind);
        let mut dice = loot::Dice::new(event.entity);
        for item in loot::draw(riot, || dice.roll()) {
            let key = Identifier::parse(item)
                .ok()
                .and_then(|id| host.item_key(&id));
            if let Some(stack) = key.and_then(|key| ItemStack::new(key, 1)) {
                let at = [at[0], at[1] + 0.5, at[2]];
                event
                    .drops
                    .push(ItemDrop::new(stack, at, [0.0, 0.2, 0.0], 10));
            }
        }
        Flow::Continue
    }

    /// ...nor experience.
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

    /// No trading with them, nor tying them up. A right click on a musician
    /// let out of a Fanfareball calls the band back, if it is the clicker's;
    /// on another with a Fanfareball in hand, throws it.
    fn entity_interact(
        &self,
        host: HostSide,
        event: &mut EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        if !is_ours(event.kind) {
            return None;
        }
        let id = event.entity.max(0) as u32;
        let throws = event.stack.is_some_and(balls::is_ball) && !balls::guarded(id);
        if let HostSide::Server(host) = host
            && event.hand == Hand::Main
            && let Some(player) = host.players().acting_player()
        {
            if throws {
                police().throw(host, player, Hand::Main);
            } else {
                balls::recall(id, player.uuid());
            }
        }
        Some(if throws {
            InteractionResult::Success
        } else {
            InteractionResult::Fail
        })
    }

    /// The Fanfareballs and what officers throw are the only projectiles
    /// this mod looks at.
    fn hears_projectile_impacts(
        &self,
        _: &dyn mod_api::Host,
        event: &mut HearsProjectileImpactsEvent,
    ) {
        event.hears = true;
    }

    fn projectile_impact(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ProjectileImpactEvent<'_>,
    ) -> Flow {
        if missiles::is_kind(event.kind) {
            return missiles::impact(host, event);
        }
        balls::impact(host, event)
    }

    /// In the smoke, the fog is the smoke's.
    fn compute_fog_color(&self, host: &dyn ClientHost, event: &mut ComputeFogColorEvent<'_>) {
        missile_look::fog(host, event.rgb);
    }

    /// A right click with a Fanfareball throws it.
    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let click = event.click;
        throw(
            host,
            click.stack,
            click.player,
            click.hand,
            event.cancellation_result,
        )
    }

    fn item_tooltip(&self, _: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        ball_look::tooltip(event.stack, event.lines);
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event
            .commands
            .push(Command::op("police [player:player]", 2));
        event.commands.push(Command::op("police regler", 2));
        event
            .commands
            .push(Command::op("police regler <cle:word>", 2));
        event
            .commands
            .push(Command::op("police regler <cle:word> <valeur:text>", 2));
        for line in [
            "fanfare venir [nom:word]",
            "fanfare prochaine",
            "fanfare recharger",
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
        if words.first() == Some(&"fanfare") {
            let me = match event.source {
                CommandSource::Player { player, .. } => Some(*player),
                _ => None,
            };
            let name = match event.command.argument("nom") {
                Some(CommandArgumentValue::String(name)) => Some(name.as_str()),
                _ => None,
            };
            let lines = match words.get(1) {
                Some(&"venir") => vec![police().invite(host, me, name)],
                Some(&"prochaine") => vec![police().next_band(&*host)],
                _ => police().reload_bands(&*host),
            };
            for line in lines {
                match me {
                    Some(me) => server::tell(host, me, &line),
                    None => log::info!("police: {line}"),
                }
            }
            return Flow::Cancel;
        }
        if words.first() != Some(&"police") {
            return Flow::Continue;
        }
        if event.command.literals.get(1).map(String::as_str) == Some("regler") {
            let said = regler(event);
            match event.source {
                CommandSource::Player { player, .. } => {
                    let _ = player.tell(host, Text::literal(said));
                }
                _ => log::info!("police: {said}"),
            }
            return Flow::Cancel;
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

/// `regler`: the settings, or one, or a new value, in use at once.
fn regler(event: &RunModCommandEvent<'_>) -> String {
    let word = |name| match event.command.argument(name) {
        Some(CommandArgumentValue::String(s)) => Some(s.trim()),
        _ => None,
    };
    let here = std::env::current_dir().unwrap_or_default();
    let check = |text: &str| Config::parse(text).map(|_| ());
    let (file, default) = (here.join(config::FILE), config::DEFAULT);
    let said = settings::answer(&file, default, check, word("cle"), word("valeur"));
    match Config::load(&here) {
        Ok(config) => police().config = config,
        Err(e) => return e,
    }
    said.unwrap_or_else(|e| e)
}

/// A right click with `stack`: a Fanfareball is thrown (by the server; the
/// client swings its arm).
fn throw(
    host: HostSide,
    stack: &ItemStack,
    player: u128,
    hand: Hand,
    result: &mut InteractionResult,
) -> Flow {
    if !balls::is_ball(stack) {
        return Flow::Continue;
    }
    if let HostSide::Server(host) = host
        && let Some(player) = host.player(player)
    {
        police().throw(host, player, hand);
    }
    *result = InteractionResult::Success;
    Flow::Cancel
}

/// Whether `kind` is one of this mod's people.
fn is_ours(kind: &str) -> bool {
    server::is_officer(kind)
        || kind == vans::VAN
        || kind == visitors::COURIER
        || visitors::MUSICIANS.contains(&kind)
        || happening::is_kind(kind)
}

/// The client hears who moves their arm: entity ids.
struct Swing;

impl IPayloadHandler for Swing {
    fn handle(
        &self,
        payload: PayloadBytes,
        _: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        for id in ids(server::SWING, &payload.0)? {
            client::swung(id);
        }
        Ok(())
    }
}

/// The client hears who raises an arm to throw something: entity ids.
struct Throw;

impl IPayloadHandler for Throw {
    fn handle(
        &self,
        payload: PayloadBytes,
        _: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        for id in ids(server::THROW, &payload.0)? {
            client::throws(id);
        }
        Ok(())
    }
}

/// The entity ids `payload` is made of.
fn ids(payload: &str, bytes: &[u8]) -> Result<Vec<u32>, PayloadHandleError> {
    let (ids, rest) = bytes.as_chunks::<4>();
    if ids.is_empty() || !rest.is_empty() {
        let error = format!("{payload}: {} bytes", bytes.len());
        return Err(PayloadHandleError::Failed(error));
    }
    Ok(ids.iter().map(|id| u32::from_le_bytes(*id)).collect())
}

/// The client hears that its player is in the smoke.
struct Smoked;

impl IPayloadHandler for Smoked {
    fn handle(
        &self,
        _: PayloadBytes,
        _: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        missile_look::smoked();
        Ok(())
    }
}

/// The client hears what a band's musicians wear: entity ids, outfits and
/// jackets.
struct Clothes;

impl IPayloadHandler for Clothes {
    fn handle(
        &self,
        payload: PayloadBytes,
        _: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let bytes = &payload.0;
        let (each, rest) = bytes.as_chunks::<8>();
        if !rest.is_empty() {
            let error = format!("{}: {} bytes", server::CLOTHES, bytes.len());
            return Err(PayloadHandleError::Failed(error));
        }
        for &[i, j, k, l, outfit, r, g, b] in each {
            let jacket = u32::from_be_bytes([0, r, g, b]);
            client::wears(u32::from_le_bytes([i, j, k, l]), outfit, jacket);
        }
        Ok(())
    }
}
