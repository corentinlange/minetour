//! The server's half: the square set down with `/hub poser`, and its
//! shopkeepers, in the world while someone is near. They are never saved:
//! `<world>/hub.txt` says where the square is.
use crate::prices::PRICES;
use crate::shops::{self, Offer, Place, Stack};

use mod_api::{
    Compound, EntityRef, Identifier, ItemCost, ItemStack, MerchantOffer, MerchantRef, PlayerRef,
    ServerHost, Tag, Text,
};
use std::collections::HashMap;
use std::path::PathBuf;

const WORLD: &str = "minecraft:overworld";
/// The structure's size, and its middle at the level people walk on.
const SIZE: [i32; 3] = [97, 48, 97];
const MIDDLE: [i32; 3] = [48, 14, 48];
/// Shopkeepers come out this close to a player, and go this far from all.
const NEAR: f64 = 48.0;
const FAR: f64 = 64.0;
/// Someone this close is called out to, once in a while.
const HAIL: f64 = 6.5;
/// Their name shows this close: it would show through the walls.
const NAMED: f64 = 12.0;
/// Nobody this close: they stop looking at people.
const ALONE: f64 = 9.0;
const HAIL_EVERY: i64 = 20 * 180;
/// A shopkeeper pushed this far goes back to their place.
const PUSHED: f64 = 0.2;
/// How long the ground may take to load for `/hub poser`, in ticks.
const PATIENCE: i64 = 20 * 30;
const KEPT_GOALS: [&str; 1] = ["look_at_player"];

struct Body {
    entity: EntityRef,
    merchant: MerchantRef,
    /// The day its offers are of.
    day: i64,
}

#[derive(Default)]
pub struct Hub {
    file: Option<PathBuf>,
    /// The structure's lowest corner.
    corner: Option<[i32; 3]>,
    offers: Vec<Offer>,
    bodies: HashMap<&'static str, Body>,
    /// When each player was last called out to by each shopkeeper.
    hailed: HashMap<(u128, &'static str), i64>,
    /// How many times each player talked to each shopkeeper.
    talks: HashMap<(u128, &'static str), usize>,
    /// A square to set down once its ground is loaded, and since when.
    building: Option<([i32; 3], i64)>,
    now: i64,
}

fn standing(corner: [i32; 3], place: &Place) -> [f64; 3] {
    [
        f64::from(corner[0] + place.at[0]) + 0.5,
        f64::from(corner[1] + place.at[1]),
        f64::from(corner[2] + place.at[2]) + 0.5,
    ]
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

/// `name` in the shopkeepers' yellow, then what they say.
fn speech(who: &str, line: &str) -> Text {
    let name = shops::keeper(who).map_or(who, |k| k.name);
    Text::literal(format!("§e{name}§r : {line}"))
}

fn stack(host: &dyn ServerHost, s: &Stack) -> Option<ItemStack> {
    let item = host.item_key(&Identifier::parse(&s.item).ok()?)?;
    ItemStack::new(item, s.count)
}

impl Hub {
    pub fn start(&mut self, host: &mut dyn ServerHost) {
        *self = Hub::default();
        self.file = host.world_dir().map(|d| d.join("hub.txt"));
        self.corner = self
            .file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|text| {
                let n: Vec<i32> = text
                    .split_whitespace()
                    .filter_map(|w| w.parse().ok())
                    .collect();
                n.try_into().ok()
            });
        let prices = PathBuf::from("config/hub.txt");
        let text = std::fs::read_to_string(&prices).unwrap_or_else(|_| {
            let written =
                std::fs::create_dir_all("config").and_then(|()| std::fs::write(&prices, PRICES));
            if let Err(e) = written {
                log::warn!("hub: {}: {e}", prices.display());
            }
            PRICES.into()
        });
        let (offers, wrong) = shops::read(&text);
        for line in wrong {
            log::warn!("hub: config/hub.txt, {line}");
        }
        self.offers = offers;
    }

    pub fn stop(&mut self, host: &mut dyn ServerHost) {
        self.dismiss(host);
    }

    fn dismiss(&mut self, host: &mut dyn ServerHost) {
        for (_, body) in self.bodies.drain() {
            body.entity.discard(host);
        }
    }

    /// `/hub poser`: a square around `middle`, the block people stand in at
    /// the middle, as soon as the ground there is loaded.
    pub fn place(&mut self, host: &mut dyn ServerHost, middle: [i32; 3]) -> String {
        let corner = [0, 1, 2].map(|i| middle[i] - MIDDLE[i]);
        host.commands().run_command(&forceload("add", corner));
        self.building = Some((corner, self.now));
        format!(
            "La place arrive, autour de {} {} {}...",
            middle[0], middle[1], middle[2]
        )
    }

    /// Where someone in the police station's cell stands, and the way they
    /// look; None without a square.
    pub fn cell(&self) -> Option<([f64; 3], f32)> {
        let cell = shops::cell()?;
        Some((standing(self.corner?, &cell), cell.yaw))
    }

    /// `/hub fermer`: the shopkeepers leave for good; the blocks stay.
    pub fn close(&mut self, host: &mut dyn ServerHost) -> String {
        self.dismiss(host);
        self.corner = None;
        if let Some(file) = &self.file {
            let _ = std::fs::remove_file(file);
        }
        "Les commerçants sont partis. Les bâtiments restent.".into()
    }

    pub fn tick(&mut self, host: &mut dyn ServerHost) {
        let Some(level) = host.level(WORLD) else {
            return;
        };
        self.now = level.game_time(&*host).unwrap_or(0);
        if self.now % 10 != 0 {
            return;
        }
        self.build(host);
        let Some(corner) = self.corner else {
            return;
        };
        let day = level.day_time(&*host).unwrap_or(0).div_euclid(24000);
        let players: Vec<(PlayerRef, [f64; 3])> = host
            .players()
            .server_players()
            .into_iter()
            .filter(|p| p.level(&*host) == Some(level))
            .filter_map(|p| Some((p, p.entity().position(&*host)?)))
            .collect();
        for place in shops::places() {
            let at = standing(corner, &place);
            let nearest = players
                .iter()
                .map(|(_, p)| distance(*p, at))
                .fold(f64::INFINITY, f64::min);
            let Some(body) = self.bodies.get(place.who) else {
                if nearest < NEAR && level.is_loaded(&*host, at.map(|c| c.floor() as i32)) {
                    self.welcome(host, &place, at, day);
                }
                continue;
            };
            let entity = body.entity;
            if nearest > FAR || !host.entity_is_valid(entity) {
                entity.discard(host);
                self.bodies.remove(place.who);
                continue;
            }
            if entity
                .position(&*host)
                .is_some_and(|p| distance(p, at) > PUSHED)
            {
                entity.teleport_to(host, at, Some([place.yaw, 0.0]));
            }
            let _ = entity.set_custom_name_visible(host, nearest < NAMED);
            // Alone, they turn back to the door.
            if nearest > ALONE
                && let Some(mob) = host.mob(entity)
            {
                let (sin, cos) = f64::from(place.yaw).to_radians().sin_cos();
                mob.look_at(host, [at[0] - sin * 8.0, at[1] + 1.6, at[2] + cos * 8.0]);
            }
            for (player, p) in &players {
                if distance(*p, at) < HAIL && player.is_spectator(&*host) != Some(true) {
                    self.hail(host, *player, place.who);
                }
            }
        }
    }

    /// Sets down the square asked for, its ground loaded.
    fn build(&mut self, host: &mut dyn ServerHost) {
        let Some((corner, since)) = self.building else {
            return;
        };
        let Some(level) = host.level(WORLD) else {
            return;
        };
        let loaded = (0..SIZE[0]).step_by(16).chain([SIZE[0] - 1]).all(|x| {
            (0..SIZE[2])
                .step_by(16)
                .chain([SIZE[2] - 1])
                .all(|z| level.is_loaded(&*host, [corner[0] + x, corner[1], corner[2] + z]))
        });
        if !loaded {
            if self.now - since > PATIENCE {
                log::error!("hub: the ground at {corner:?} didn't load");
                host.commands().run_command(&forceload("remove", corner));
                self.building = None;
            }
            return;
        }
        self.building = None;
        self.dismiss(host);
        let [x, y, z] = corner;
        let (ex, ez) = (x + SIZE[0] - 1, z + SIZE[2] - 1);
        // Three layers at a time: `/fill` stops at 32,768 blocks.
        for low in (0..SIZE[1]).step_by(3) {
            let (from, to) = (y + low, y + (low + 2).min(SIZE[1] - 1));
            host.commands()
                .run_command(&format!("fill {x} {from} {z} {ex} {to} {ez} air strict"));
        }
        let placed = host.commands().run_command(&format!(
            "place template hub:place {x} {y} {z} none none 1.0 0 strict"
        ));
        host.commands().run_command(&forceload("remove", corner));
        if !placed {
            log::error!("hub: the square could not be placed at {corner:?}");
            return;
        }
        self.corner = Some(corner);
        if let Some(file) = &self.file
            && let Err(e) = std::fs::write(file, format!("{x} {y} {z}\n"))
        {
            log::error!("hub: {}: {e}", file.display());
        }
        log::info!("hub: the square is set down at {corner:?}");
    }

    /// The shopkeeper of `place` comes out.
    fn welcome(&mut self, host: &mut dyn ServerHost, place: &Place, at: [f64; 3], day: i64) {
        let Some(keeper) = shops::keeper(place.who) else {
            return;
        };
        let nbt = Compound::from([
            ("PersistenceRequired".into(), Tag::Byte(1)),
            ("CanPickUpLoot".into(), Tag::Byte(0)),
            // Offers of its own, none yet: the game rolls none.
            ("Offers".into(), Tag::Compound(Compound::new())),
        ]);
        let Some(entity) = host
            .summon(WORLD, &format!("hub:{}", place.who), at, nbt)
            .and_then(|id| host.entity(id))
        else {
            return;
        };
        let (Some(mob), Some(merchant)) = (host.mob(entity), host.merchant(entity)) else {
            entity.discard(host);
            return;
        };
        entity.set_saved(host, false);
        entity.set_targetable(host, false);
        for goal in mob.goals(&*host).unwrap_or_default() {
            if !KEPT_GOALS.contains(&goal.id) {
                mob.remove_goal(host, goal.id);
            }
        }
        for goal in mob.target_goals(&*host).unwrap_or_default() {
            mob.remove_target_goal(host, goal.id);
        }
        entity.set_rotation(host, place.yaw, 0.0);
        entity.set_head_yaw(host, place.yaw);
        let _ = entity.set_custom_name(host, Some(Text::literal(keeper.name)));
        self.stock(host, place.who, merchant);
        self.bodies.insert(
            keeper.who,
            Body {
                entity,
                merchant,
                day,
            },
        );
    }

    /// Fresh offers, those whose items exist here.
    fn stock(&self, host: &mut dyn ServerHost, who: &str, merchant: MerchantRef) {
        let old = merchant.offers(&*host).map_or(0, |o| o.len());
        for index in (0..old as u32).rev() {
            merchant.remove_offer(host, index);
        }
        for o in self.offers.iter().filter(|o| o.who == who) {
            let (Some(price), Some(sells)) = (stack(&*host, &o.price), stack(&*host, &o.sells))
            else {
                continue;
            };
            let also = match &o.also {
                Some(also) => match stack(&*host, also) {
                    Some(also) => Some(ItemCost::new(also)),
                    None => continue,
                },
                None => None,
            };
            let mut offer = MerchantOffer::new(ItemCost::new(price), also, sells, o.times, 0, 0.0);
            offer.reward_exp = false;
            if let Err(e) = merchant.add_offer(host, offer) {
                log::warn!("hub: {who} can't sell {}: {e:?}", o.sells.item);
            }
        }
    }

    fn hail(&mut self, host: &mut dyn ServerHost, player: PlayerRef, who: &'static str) {
        let key = (player.uuid(), who);
        if self
            .hailed
            .get(&key)
            .is_some_and(|t| (0..HAIL_EVERY).contains(&(self.now - t)))
        {
            return;
        }
        self.hailed.insert(key, self.now);
        if let Some(keeper) = shops::keeper(who) {
            let _ = player.action_bar(host, speech(who, keeper.call));
        }
    }

    /// Which shopkeeper the entity `entity` is.
    fn who(&self, entity: i32) -> Option<&'static str> {
        let mut bodies = self.bodies.iter();
        bodies
            .find(|(_, b)| b.entity.id() as i32 == entity)
            .map(|(who, _)| *who)
    }

    /// `player` clicks the shopkeeper `entity`: they say something, and the
    /// game opens their shop. False when they are busy with someone else.
    pub fn talk(&mut self, host: &mut dyn ServerHost, player: PlayerRef, entity: i32) -> bool {
        let Some(who) = self.who(entity) else {
            return false;
        };
        let Some(body) = self.bodies.get_mut(who) else {
            return false;
        };
        let merchant = body.merchant;
        if let Some(other) = merchant.trading_player(&*host)
            && other != player
        {
            let name = other.name(&*host).unwrap_or_default();
            let line = format!("Un instant, je m'occupe de {name}.");
            let _ = player.tell(host, speech(who, &line));
            return false;
        }
        let day_time = host
            .level(WORLD)
            .and_then(|l| l.day_time(&*host))
            .unwrap_or(0);
        let day = day_time.div_euclid(24000);
        if body.day != day {
            body.day = day;
            self.stock(host, who, merchant);
        }
        let Some(keeper) = shops::keeper(who) else {
            return true;
        };
        let talks = self.talks.entry((player.uuid(), who)).or_insert(0);
        let line = keeper.lines[*talks % keeper.lines.len()];
        let line = if *talks == 0 {
            let hello = if (12500..23500).contains(&day_time.rem_euclid(24000)) {
                "Bonsoir"
            } else {
                "Bonjour"
            };
            format!(
                "{hello} {} ! {line}",
                player.name(&*host).unwrap_or_default()
            )
        } else {
            line.to_owned()
        };
        *talks += 1;
        let _ = player.tell(host, speech(who, &line));
        true
    }
}

/// `player` is at the town hall's counter: the market mod's screen opens.
/// Called without the hub's lock, which the market's calls may need.
pub fn open_market(host: &mut dyn ServerHost, player: PlayerRef) {
    // Only set where the mod can be there: the plain build never changes it.
    #[allow(unused_mut)]
    let mut installed = false;
    mod_api::if_installed!(host, market, {
        installed = true;
        market::open(host, player);
    });
    if !installed {
        let line = "Ah, le guichet est fermé aujourd'hui. Repasse un autre jour.";
        let _ = player.tell(host, speech(shops::CLERK, line));
    }
}

fn forceload(what: &str, [x, _, z]: [i32; 3]) -> String {
    format!(
        "forceload {what} {x} {z} {} {}",
        x + SIZE[0] - 1,
        z + SIZE[2] - 1
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The structure's blocks: their names by position.
    fn blocks() -> HashMap<[i32; 3], String> {
        let file =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/hub/structure/place.nbt");
        let out = std::process::Command::new("gzip")
            .arg("-dc")
            .stdin(std::fs::File::open(file).unwrap())
            .output()
            .unwrap();
        let mut nbt = Nbt(&out.stdout[3..]);
        let (mut names, mut listed) = (Vec::new(), Vec::new());
        nbt.compound("", &mut names, &mut listed);
        listed
            .into_iter()
            .map(|(state, at)| (at, names[state].clone()))
            .collect()
    }

    /// Reads the few tags `construire-place.py` writes.
    struct Nbt<'a>(&'a [u8]);

    impl Nbt<'_> {
        fn take<const N: usize>(&mut self) -> [u8; N] {
            let (head, tail) = self.0.split_first_chunk().unwrap();
            self.0 = tail;
            *head
        }

        fn int(&mut self) -> i32 {
            i32::from_be_bytes(self.take())
        }

        fn text(&mut self) -> String {
            let len = u16::from_be_bytes(self.take()) as usize;
            let (text, tail) = self.0.split_at(len);
            self.0 = tail;
            String::from_utf8(text.to_vec()).unwrap()
        }

        fn compound(
            &mut self,
            path: &str,
            names: &mut Vec<String>,
            listed: &mut Vec<(usize, [i32; 3])>,
        ) {
            let (mut state, mut at) = (None, Vec::new());
            loop {
                let [kind] = self.take();
                if kind == 0 {
                    break;
                }
                let key = self.text();
                match kind {
                    1 => drop(self.take::<1>()),
                    3 => {
                        let n = self.int();
                        if key == "state" {
                            state = Some(n as usize);
                        }
                    }
                    8 => {
                        let text = self.text();
                        if path == "palette" && key == "Name" {
                            names.push(text);
                        }
                    }
                    9 => {
                        let [inner] = self.take();
                        for _ in 0..self.int() {
                            match inner {
                                3 => at.push(self.int()),
                                8 => drop(self.text()),
                                _ => self.compound(&key, names, listed),
                            }
                        }
                    }
                    _ => self.compound(&key, names, listed),
                }
            }
            if let (Some(state), Ok(at)) = (state, at.try_into()) {
                listed.push((state, at));
            }
        }
    }

    #[test]
    fn everyone_stands_on_something_with_room_for_their_head() {
        let blocks = blocks();
        let name = |at: [i32; 3]| blocks.get(&at).map_or("minecraft:air", String::as_str);
        let free = |at| matches!(name(at), "minecraft:air" | "minecraft:light");
        let cell = shops::cell().unwrap();
        for place in shops::places().iter().chain([&cell]) {
            let [x, y, z] = place.at;
            assert!(free([x, y, z]) && free([x, y + 1, z]), "{}", place.who);
            assert!(!free([x, y - 1, z]), "{}", place.who);
        }
        let [x, y, z] = MIDDLE;
        assert!(free([x, y, z]) && free([x, y + 1, z]) && !free([x, y - 1, z]));
        // The cell has a door, and a button inside that opens it.
        let [x, y, z] = cell.at;
        let around = |what: &str| {
            (-2..=2).any(|i| (-2..=2).any(|k| (0..2).any(|j| name([x + i, y + j, z + k]) == what)))
        };
        assert!(around("minecraft:iron_door") && around("minecraft:stone_button"));
    }

    #[test]
    fn the_cell_follows_the_square() {
        let mut hub = Hub::default();
        assert_eq!(hub.cell(), None);
        hub.corner = Some([100, 90, -200]);
        let (at, yaw) = hub.cell().unwrap();
        let cell = shops::cell().unwrap();
        assert_eq!(at[0], f64::from(100 + cell.at[0]) + 0.5);
        assert_eq!(at[1], f64::from(90 + cell.at[1]));
        assert_eq!(at[2], f64::from(cell.at[2] - 200) + 0.5);
        assert_eq!(yaw, cell.yaw);
    }
}
