//! The server's half: the square set down with `/hub poser`, and its
//! shopkeepers, in the world while someone is near. They are never saved:
//! `<world>/hub.txt` says where the square is.
use crate::cell::{self, Inmates};
use crate::ground::{self, Square, Top};
use crate::prices::PRICES;
use crate::shops::{self, Offer, Place, Stack};

use mod_api::{
    BlockEdit, BlockRun, BlockState, Compound, EntityRef, Heightmap, HostBlockStates, Identifier,
    ItemCost, ItemStack, MerchantOffer, MerchantRef, PlayerRef, ServerHost, Tag, Text,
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
/// On the ground, the rim taken away: this far in from the square's edges,
/// these blocks on its ground.
const RIM: i32 = 8;
const RIM_BLOCKS: [&str; 4] = ["diorite_wall", "andesite_wall", "calcite", "iron_bars"];
const KEPT_GOALS: [&str; 1] = ["look_at_player"];

struct Body {
    entity: EntityRef,
    merchant: MerchantRef,
    /// How many of its offers, the last ones, are scores for one customer.
    scores: usize,
    /// The day its offers are of.
    day: i64,
    /// What each of its offers is called in `sold`, the scores aside.
    keys: Vec<String>,
    /// The prices were read again since.
    stale: bool,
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
    /// What each shopkeeper sold on `sold_day`: kept when they go and when
    /// the server restarts, or walking away would fill their shop again.
    sold: HashMap<String, i32>,
    sold_day: i64,
    /// A square to set down once its ground is loaded, since when, and
    /// whether on the ground (`sol`) rather than in the air.
    building: Option<([i32; 3], i64, bool)>,
    inmates: Inmates,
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
        if let Some(text) = self
            .sold_file()
            .and_then(|f| std::fs::read_to_string(f).ok())
        {
            (self.sold_day, self.sold) = shops::read_sold(&text);
        }
        self.read_prices();
    }

    fn sold_file(&self) -> Option<PathBuf> {
        self.file.as_ref().map(|f| f.with_file_name("hub_sold.txt"))
    }

    /// Notes what `who` sold since the last time, written when it changed.
    fn count(&mut self, host: &dyn ServerHost, who: &str) {
        let Some(body) = self.bodies.get(who).filter(|b| b.day == self.sold_day) else {
            return;
        };
        let Some(offers) = body.merchant.offers(host) else {
            return;
        };
        let mut changed = false;
        for (key, offer) in body.keys.iter().zip(&offers) {
            if offer.uses > self.sold.get(key).copied().unwrap_or(0) {
                self.sold.insert(key.clone(), offer.uses);
                changed = true;
            }
        }
        if changed && let Some(file) = self.sold_file() {
            let text = shops::write_sold(self.sold_day, &self.sold);
            if let Err(e) = std::fs::write(&file, text) {
                log::error!("hub: {}: {e}", file.display());
            }
        }
    }

    /// Another day: nothing sold yet.
    fn turn(&mut self, day: i64) {
        if day != self.sold_day {
            self.sold_day = day;
            self.sold.clear();
        }
    }

    /// Reads `config/hub.txt`, written the first time; the lines that don't
    /// read.
    fn read_prices(&mut self) -> Vec<String> {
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
        for line in &wrong {
            log::warn!("hub: config/hub.txt, {line}");
        }
        self.offers = offers;
        wrong
    }

    /// The prices read again, the server running: each shopkeeper has them
    /// from their next customer on.
    pub fn reload(&mut self) -> String {
        let wrong = self.read_prices();
        for body in self.bodies.values_mut() {
            body.stale = true;
        }
        let mut said = format!("Boutiques relues : {} offres.", self.offers.len());
        if !wrong.is_empty() {
            said += &format!(" Illisibles : {}.", wrong.join(" ; "));
        }
        said
    }

    pub fn stop(&mut self, host: &mut dyn ServerHost) {
        self.dismiss(host);
    }

    fn dismiss(&mut self, host: &mut dyn ServerHost) {
        for place in shops::places() {
            self.count(&*host, place.who);
        }
        for (_, body) in self.bodies.drain() {
            body.entity.discard(host);
        }
    }

    /// `/hub poser`: a square around `middle`, the block people stand in at
    /// the middle, as soon as the ground there is loaded. On the ground
    /// (`sol`), the land around comes to its level and its lane goes on.
    pub fn place(
        &mut self,
        host: &mut dyn ServerHost,
        middle: [i32; 3],
        on_ground: bool,
    ) -> String {
        let corner = [0, 1, 2].map(|i| middle[i] - MIDDLE[i]);
        host.commands()
            .run_command(&forceload("add", area(corner, on_ground)));
        self.building = Some((corner, self.now, on_ground));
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

    /// The block someone put in the cell stands in.
    fn cell_spot(&self) -> Option<[i32; 3]> {
        Some(self.cell()?.0.map(|c| c.floor() as i32))
    }

    /// Whether the overworld's block at `pos` is the cell's.
    pub fn in_cell(&self, pos: [i32; 3]) -> bool {
        self.cell_spot()
            .is_some_and(|spot| cell::guarded(spot, pos))
    }

    /// Whether `pos` is the cell's inner button, and `player` still has time
    /// to do.
    pub fn must_wait(&self, player: u128, pos: [i32; 3]) -> bool {
        self.cell_spot()
            .is_some_and(|spot| cell::is_button_inside(spot, pos))
            && !self.inmates.done(player, self.now)
    }

    /// The square's middle, when `at` is on it.
    pub fn square_at(&self, at: [f64; 3]) -> Option<[f64; 3]> {
        let corner = self.corner?;
        let on = (0..3).all(|i| {
            let from = f64::from(corner[i]);
            (from..from + f64::from(SIZE[i])).contains(&at[i])
        });
        on.then(|| [0, 1, 2].map(|i| f64::from(corner[i] + MIDDLE[i]) + [0.5, 0.0, 0.5][i]))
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
        if let Some(spot) = self.cell_spot() {
            self.inmates.tick(host, level, spot, &players, self.now);
        }
        self.turn(day);
        for place in shops::places() {
            self.count(&*host, place.who);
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
        let Some((corner, since, on_ground)) = self.building else {
            return;
        };
        let Some(level) = host.level(WORLD) else {
            return;
        };
        let ([x0, z0], [x1, z1]) = area(corner, on_ground);
        let loaded = (x0..=x1).step_by(16).chain([x1]).all(|x| {
            (z0..=z1)
                .step_by(16)
                .chain([z1])
                .all(|z| level.is_loaded(&*host, [x, corner[1], z]))
        });
        let forceload_area = area(corner, on_ground);
        if !loaded {
            if self.now - since > PATIENCE {
                log::error!("hub: the ground at {corner:?} didn't load");
                host.commands()
                    .run_command(&forceload("remove", forceload_area));
                self.building = None;
            }
            return;
        }
        self.building = None;
        self.dismiss(host);
        let [x, y, z] = corner;
        let (ex, ez) = (x + SIZE[0] - 1, z + SIZE[2] - 1);
        // Read before anything changes: the land around, as it is.
        let columns = on_ground.then(|| ground_columns(host, corner));
        // Three layers at a time: `/fill` stops at 32,768 blocks. On the
        // ground, earth under the square and air above it.
        for low in (0..SIZE[1]).step_by(3) {
            for n in low..(low + 3).min(SIZE[1]) {
                let block = match n - (MIDDLE[1] - 1) {
                    _ if !on_ground => "air",
                    ..-3 => "stone",
                    -3..0 => "dirt",
                    0 => "grass_block",
                    _ => "air",
                };
                let from = y + n;
                host.commands().run_command(&format!(
                    "fill {x} {from} {z} {ex} {from} {ez} {block} strict"
                ));
            }
        }
        let placed = host.commands().run_command(&format!(
            "place template hub:place {x} {y} {z} none none 1.0 0 strict"
        ));
        if let Some(columns) = columns {
            set_columns(host, &columns);
            // The rock's rim, a wall over the cliffs, would shut the square in.
            let top = y + MIDDLE[1];
            for (a, b, c, d) in [
                (x, z, ex, z + RIM),
                (x, ez - RIM, ex, ez),
                (x, z, x + RIM, ez),
                (ex - RIM, z, ex, ez),
            ] {
                for block in RIM_BLOCKS {
                    host.commands().run_command(&format!(
                        "fill {a} {top} {b} {c} {top} {d} air replace {block}"
                    ));
                }
            }
        }
        host.commands()
            .run_command(&forceload("remove", forceload_area));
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
        let keys = self.stock(host, place.who, merchant);
        self.bodies.insert(
            keeper.who,
            Body {
                scores: 0,
                entity,
                merchant,
                day,
                keys,
                stale: false,
            },
        );
    }

    /// The day's offers, those whose items exist here, less what was sold.
    /// Their names in `sold`.
    fn stock(&self, host: &mut dyn ServerHost, who: &str, merchant: MerchantRef) -> Vec<String> {
        let old = merchant.offers(&*host).map_or(0, |o| o.len());
        for index in (0..old as u32).rev() {
            merchant.remove_offer(host, index);
        }
        let mut keys = Vec::new();
        for o in self.offers.iter().filter(|o| o.who == who) {
            let sold = self.sold.get(&o.key()).copied().unwrap_or(0);
            if let Some(sells) = stack(&*host, &o.sells)
                && add_offer(host, merchant, o, sells, sold)
            {
                keys.push(o.key());
            }
        }
        keys
    }

    /// The scores `who` sells to `player`, after their other offers: of the
    /// tunes they don't know on the instrument in their hand. `before` were
    /// for the last customer. How many, or none without an instrument.
    fn stock_scores(
        &self,
        host: &mut dyn ServerHost,
        who: &str,
        merchant: MerchantRef,
        player: PlayerRef,
        before: usize,
    ) -> Option<usize> {
        let all = merchant.offers(&*host).map_or(0, |o| o.len());
        for index in (all.saturating_sub(before)..all).rev() {
            merchant.remove_offer(host, index as u32);
        }
        let mut count = 0;
        for (tune, score) in scores_for(host, player)? {
            let sold = |name: &str| {
                let mut offers = self.offers.iter();
                offers.find(|o| o.who == who && o.score() == Some(name))
            };
            if let Some(o) = sold(&tune).or_else(|| sold(shops::ANY_TUNE))
                && add_offer(host, merchant, o, score, 0)
            {
                count += 1;
            }
        }
        Some(count)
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
        let Some(body) = self.bodies.get(who) else {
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
        if body.day != day || body.stale {
            self.count(&*host, who);
            self.turn(day);
            let keys = self.stock(host, who, merchant);
            if let Some(body) = self.bodies.get_mut(who) {
                body.day = day;
                body.scores = 0;
                body.keys = keys;
                body.stale = false;
            }
        }
        let sells_scores = self
            .offers
            .iter()
            .any(|o| o.who == who && o.score().is_some());
        let mut no_instrument = false;
        if sells_scores {
            let before = self.bodies.get(who).map_or(0, |b| b.scores);
            let scores = self.stock_scores(host, who, merchant, player, before);
            no_instrument = scores.is_none();
            if let Some(body) = self.bodies.get_mut(who) {
                body.scores = scores.unwrap_or(0);
            }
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
        if no_instrument {
            let line = "Pour les partitions, reviens me voir ton instrument en main.";
            let _ = player.tell(host, speech(who, line));
        }
        true
    }
}

/// One more offer for `merchant`, at `o`'s price; false when something in
/// it doesn't exist here.
fn add_offer(
    host: &mut dyn ServerHost,
    merchant: MerchantRef,
    o: &Offer,
    sells: ItemStack,
    sold: i32,
) -> bool {
    let Some(price) = stack(&*host, &o.price) else {
        return false;
    };
    let also = match &o.also {
        Some(also) => match stack(&*host, also) {
            Some(also) => Some(ItemCost::new(also)),
            None => return false,
        },
        None => None,
    };
    let mut offer = MerchantOffer::new(ItemCost::new(price), also, sells, o.times, 0, 0.0);
    offer.reward_exp = false;
    offer.uses = sold.min(o.times);
    match merchant.add_offer(host, offer) {
        Ok(_) => true,
        Err(e) => {
            log::warn!("hub: {} can't sell {}: {e:?}", o.who, o.sells.item);
            false
        }
    }
}

/// The scores the instruments mod has for the instrument in `player`'s
/// hand, each with its tune's id; none without one, or without the mod.
fn scores_for(host: &dyn ServerHost, player: PlayerRef) -> Option<Vec<(String, ItemStack)>> {
    // Only set where the mod can be there: the plain build never changes it.
    #[allow(unused_mut)]
    let mut scores = None;
    mod_api::if_installed!(host, instruments, {
        scores = instruments::scores_for(host, player);
    });
    #[cfg(not(feature = "instruments"))]
    let _ = (host, player);
    scores
}

/// `player` is at the clerk's counter: the market mod's screen opens.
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
        let line = "Ah, le marché est fermé aujourd'hui. Repasse un autre jour.";
        let _ = player.tell(host, speech(shops::CLERK, line));
    }
}

/// The columns a square at `corner` takes: its own, and the land it
/// changes around when on the ground.
fn area(corner: [i32; 3], on_ground: bool) -> ([i32; 2], [i32; 2]) {
    let [x, _, z] = corner;
    if on_ground {
        square(corner).area()
    } else {
        ([x, z], [x + SIZE[0] - 1, z + SIZE[2] - 1])
    }
}

fn square(corner: [i32; 3]) -> Square {
    Square {
        corner: [corner[0], corner[2]],
        size: [SIZE[0], SIZE[2]],
        lane: MIDDLE[0],
        ground: corner[1] + MIDDLE[1] - 1,
    }
}

fn forceload(what: &str, ([x0, z0], [x1, z1]): ([i32; 2], [i32; 2])) -> String {
    format!("forceload {what} {x0} {z0} {x1} {z1}")
}

/// The land around a square on the ground, worked out from its heights.
fn ground_columns(host: &dyn ServerHost, corner: [i32; 3]) -> Vec<ground::Column> {
    let square = square(corner);
    let ([x0, z0], [x1, z1]) = square.area();
    // Two more all around: the ground is smoothed over 5 × 5.
    let (x0, z0, x1, z1) = (x0 - 2, z0 - 2, x1 + 2, z1 + 2);
    let wanted: Vec<(i32, i32)> = (x0..=x1)
        .flat_map(|x| (z0..=z1).map(move |z| (x, z)))
        .collect();
    let heights = match host.surface_heights(WORLD, &wanted, Heightmap::OceanFloor) {
        Ok(h) => h,
        Err(e) => {
            log::error!("hub: the land around couldn't be read: {e}");
            return Vec::new();
        }
    };
    let width = z1 - z0 + 1;
    // The top block: one under the height.
    let natural = |x: i32, z: i32| {
        if !(x0..=x1).contains(&x) || !(z0..=z1).contains(&z) {
            return None;
        }
        heights[((x - x0) * width + (z - z0)) as usize].map(|h| h - 1)
    };
    square.columns(&natural)
}

/// Each column: earth up to its new top, grass or path on it, air above.
fn set_columns(host: &mut dyn ServerHost, columns: &[ground::Column]) {
    let states = host.block_states();
    let state = |name: &str| {
        host.block_key(name)
            .and_then(|k| BlockState::of(&states, k, &[]).ok())
    };
    let palette =
        ["air", "dirt", "grass_block", "dirt_path"].map(|n| state(&format!("minecraft:{n}")));
    let Some(palette) = palette.into_iter().collect::<Option<Vec<_>>>() else {
        log::error!("hub: no earth to shape the land with");
        return;
    };
    let run = |x, z, y, height: i32, block| BlockRun {
        x,
        z,
        y,
        height: height.max(0) as u32,
        surface: None,
        block,
        only: None,
    };
    let mut runs = Vec::new();
    for c in columns {
        runs.push(run(c.x, c.z, c.top + 1, ground::CLEARED, 0));
        runs.push(run(c.x, c.z, c.from, c.top - c.from, 1));
        let top = if c.kind == Top::Path { 3 } else { 2 };
        runs.push(run(c.x, c.z, c.top, 1, top));
    }
    let edit = BlockEdit {
        palette,
        filters: Vec::new(),
        runs,
    };
    match host.edit_blocks(WORLD, &edit) {
        Ok(n) => log::info!("hub: {n} blocks of land shaped around the square"),
        Err(e) => log::error!("hub: the land around couldn't be shaped: {e}"),
    }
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
        assert_eq!(hub.square_at([100.0, 100.0, -180.0]), None);
        hub.corner = Some([100, 90, -200]);
        let (at, yaw) = hub.cell().unwrap();
        let cell = shops::cell().unwrap();
        assert_eq!(at[0], f64::from(100 + cell.at[0]) + 0.5);
        assert_eq!(at[1], f64::from(90 + cell.at[1]));
        assert_eq!(at[2], f64::from(cell.at[2] - 200) + 0.5);
        assert_eq!(yaw, cell.yaw);
        let middle = Some([148.5, 104.0, -151.5]);
        assert_eq!(hub.square_at(at), middle);
        assert_eq!(hub.square_at([196.9, 104.0, -103.1]), middle);
        assert_eq!(hub.square_at([197.0, 104.0, -103.1]), None);
    }
}
