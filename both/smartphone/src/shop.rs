//! leboncoin: second-hand instruments for bottle caps. The same few
//! offers for everyone, new ones every ten minutes; the first to pay gets
//! it, and the others see « Vendu » until the next ones. Every number is in
//! `smartphone/le-bon-plan.json`, written with the defaults on the first
//! start.
use crate::json::Json;
use std::collections::BTreeMap;

/// The instruments mod's rarities, in its order (0 is Normal).
pub const RARITIES: [&str; 5] = ["Normal", "Peu commun", "Rare", "Épique", "Légendaire"];
/// Their colours: white, green, aqua, light purple, gold.
pub const RARITY_COLOURS: [u32; 5] = [
    0xffff_ffff,
    0xff55_ff55,
    0xff55_ffff,
    0xffff_55ff,
    0xffff_aa00,
];
/// Its wear levels, in its order (0 is new).
pub const CONDITIONS: [&str; 3] = ["neuf", "poqué", "très poqué"];

/// The rarities' prices and weights a first start wrote before 0.8.16.
const OLD_RARITIES: ([f64; 5], [f64; 5]) =
    ([1.0, 3.0, 9.0, 27.0, 81.0], [50.0, 28.0, 15.0, 6.0, 1.0]);
/// The instruments there were at first.
const OLD_KINDS: [(&str, f64); 7] = [
    ("snare_drum", 8.0),
    ("trumpet", 10.0),
    ("alto_sax", 14.0),
    ("trombone", 12.0),
    ("euphonium", 16.0),
    ("bass_drum", 15.0),
    ("sousaphone", 22.0),
];
/// No offer starts above this: an inventory holds 2304 caps.
const MOST: u32 = 2000;

/// An instrument that can be for sale: its id for the instruments mod,
/// its French name, and its price before rarity and wear.
#[derive(Clone, Debug, PartialEq)]
pub struct Kind {
    pub id: String,
    pub name: String,
    pub price: f64,
}

/// Where caps come from (see `caps.rs`).
#[derive(Clone, Debug, PartialEq)]
pub struct Caps {
    /// A mob killed by a player drops one this often (0 to 1)...
    pub mob_chance: f64,
    /// ...when its loot table is one of these.
    pub mobs: Vec<String>,
    /// A chest filled for the first time has some this often...
    pub chest_chance: f64,
    /// ...from 1 to this many...
    pub chest_most: u32,
    /// ...when its loot table starts with one of these.
    pub chests: Vec<String>,
}

impl Caps {
    /// Caps a mob drops, from its loot table, whether a player killed it,
    /// and a roll.
    pub fn mob_drop(&self, table: &str, by_player: bool, roll: f64) -> u32 {
        let listed = self.mobs.iter().any(|m| m == table);
        u32::from(by_player && listed && roll < self.mob_chance)
    }

    /// Caps in a chest filled from `table`, from two rolls.
    pub fn in_chest(&self, table: &str, roll: f64, how_many: f64) -> u32 {
        let listed = self.chests.iter().any(|c| table.starts_with(c.as_str()));
        if !listed || roll >= self.chest_chance {
            return 0;
        }
        let most = self.chest_most.max(1);
        1 + ((how_many * f64::from(most)) as u32).min(most - 1)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// How many offers at a time.
    pub offers: usize,
    /// Seconds between two sets of offers.
    pub refresh: i64,
    pub kinds: Vec<Kind>,
    /// What each rarity multiplies the price by, and how often it comes.
    pub rarity_price: [f64; 5],
    pub rarity_weight: [f64; 5],
    /// The same for the wear.
    pub wear_price: [f64; 3],
    pub wear_weight: [f64; 3],
    pub caps: Caps,
    /// Haggling: the chance of each attempt in turn, the least it gets
    /// to after them, and how much the price moves each time (0.1: 10 %).
    pub haggle_chances: Vec<f64>,
    pub haggle_floor: f64,
    pub haggle_step: f64,
}

impl Default for Config {
    fn default() -> Config {
        let kind = |id: &str, name: &str, price: f64| Kind {
            id: id.into(),
            name: name.into(),
            price,
        };
        let strings = |list: &[&str]| list.iter().map(|s| s.to_string()).collect();
        Config {
            offers: 3,
            refresh: 600,
            kinds: vec![
                kind("snare_drum", "Caisse claire", 8.0),
                kind("trumpet", "Trompette", 10.0),
                kind("alto_sax", "Saxophone alto", 14.0),
                kind("trombone", "Trombone", 12.0),
                kind("euphonium", "Euphonium", 16.0),
                kind("bass_drum", "Grosse caisse", 15.0),
                kind("sousaphone", "Soubassophone", 22.0),
                kind("flute", "Flûte", 12.0),
                kind("clarinet", "Clarinette", 12.0),
                kind("mellophone", "Mellophone", 14.0),
                kind("tenor_sax", "Saxophone ténor", 17.0),
                kind("marimba", "Marimba", 20.0),
                kind("baritone_sax", "Saxophone baryton", 24.0),
            ],
            rarity_price: [1.0, 3.0, 9.0, 40.0, 200.0],
            rarity_weight: [60.0, 30.0, 9.5, 0.45, 0.05],
            wear_price: [1.0, 0.6, 0.35],
            wear_weight: [30.0, 45.0, 25.0],
            caps: Caps {
                mob_chance: 0.02,
                mobs: strings(&[
                    "minecraft:entities/zombie",
                    "minecraft:entities/husk",
                    "minecraft:entities/drowned",
                    "minecraft:entities/zombie_villager",
                    "minecraft:entities/skeleton",
                    "minecraft:entities/stray",
                    "minecraft:entities/piglin",
                    "minecraft:entities/zombified_piglin",
                ]),
                chest_chance: 0.3,
                chest_most: 2,
                chests: strings(&[
                    "minecraft:chests/village/",
                    "minecraft:chests/simple_dungeon",
                ]),
            },
            haggle_chances: vec![0.5, 0.35, 0.25, 0.15, 0.1],
            haggle_floor: 0.05,
            haggle_step: 0.1,
        }
    }
}

impl Config {
    /// The file's values, the defaults for what it lacks or gets wrong.
    pub fn read(json: &Json) -> Config {
        let mut config = Config::default();
        let number = |key: &str| json.get(key).and_then(Json::number);
        if let Some(n) = number("offers").filter(|n| (1.0..=6.0).contains(n)) {
            config.offers = n as usize;
        }
        if let Some(n) = number("refresh_minutes").filter(|n| *n >= 1.0) {
            config.refresh = (n * 60.0).round() as i64;
        }
        let kinds: Vec<Kind> = json
            .get("instruments")
            .map_or(&[][..], Json::array)
            .iter()
            .filter_map(|k| {
                Some(Kind {
                    id: k.get("id")?.str()?.to_owned(),
                    name: k.get("name")?.str()?.to_owned(),
                    price: k.get("price")?.number().filter(|p| *p > 0.0)?,
                })
            })
            .collect();
        if !kinds.is_empty() {
            config.kinds = kinds;
        }
        let table = |key: &str, prices: &mut [f64], weights: &mut [f64]| {
            let rows = json.get(key).map_or(&[][..], Json::array);
            if rows.len() != prices.len() {
                return;
            }
            for (i, row) in rows.iter().enumerate() {
                let field = |k: &str| row.get(k).and_then(Json::number).filter(|n| *n >= 0.0);
                if let Some(p) = field("price") {
                    prices[i] = p;
                }
                if let Some(w) = field("weight") {
                    weights[i] = w;
                }
            }
        };
        table(
            "rarities",
            &mut config.rarity_price,
            &mut config.rarity_weight,
        );
        table(
            "conditions",
            &mut config.wear_price,
            &mut config.wear_weight,
        );
        if let Some(caps) = json.get("caps") {
            let c = &mut config.caps;
            let chance = |key: &str| {
                caps.get(key)
                    .and_then(Json::number)
                    .filter(|n| (0.0..=1.0).contains(n))
            };
            let strings = |key: &str| {
                caps.get(key).map(|list| {
                    list.array()
                        .iter()
                        .filter_map(Json::str)
                        .map(String::from)
                        .collect()
                })
            };
            if let Some(n) = chance("mob_chance") {
                c.mob_chance = n;
            }
            if let Some(list) = strings("mobs") {
                c.mobs = list;
            }
            if let Some(n) = chance("chest_chance") {
                c.chest_chance = n;
            }
            if let Some(n) = caps
                .get("chest_most")
                .and_then(Json::number)
                .filter(|n| *n >= 1.0)
            {
                c.chest_most = n as u32;
            }
            if let Some(list) = strings("chests") {
                c.chests = list;
            }
        }
        if let Some(haggle) = json.get("haggle") {
            let chance = |n: &Json| n.number().filter(|n| (0.0..=1.0).contains(n));
            let chances: Option<Vec<f64>> = haggle
                .get("chances")
                .map(|list| list.array().iter().map(chance).collect::<Option<_>>())
                .and_then(|list| list);
            if let Some(chances) = chances {
                config.haggle_chances = chances;
            }
            if let Some(n) = haggle.get("floor").and_then(chance) {
                config.haggle_floor = n;
            }
            let step = haggle.get("step").and_then(Json::number);
            if let Some(n) = step.filter(|n| *n > 0.0 && *n < 1.0) {
                config.haggle_step = n;
            }
        }
        config
    }

    /// Takes the new rarities and instruments where the file still has those
    /// a first start wrote, unchanged; true when it did.
    pub fn renew(&mut self) -> bool {
        let fresh = Config::default();
        let rarities = (self.rarity_price, self.rarity_weight) == OLD_RARITIES;
        if rarities {
            self.rarity_price = fresh.rarity_price;
            self.rarity_weight = fresh.rarity_weight;
        }
        let kinds = self.kinds.iter().map(|k| (k.id.as_str(), k.price));
        let kinds = kinds.eq(OLD_KINDS);
        if kinds {
            self.kinds = fresh.kinds;
        }
        rarities || kinds
    }

    /// The chance an attempt to haggle works, after `tries` before it.
    pub fn haggle_chance(&self, tries: u32) -> f64 {
        let listed = self.haggle_chances.get(tries as usize).copied();
        listed.unwrap_or(self.haggle_floor).max(self.haggle_floor)
    }

    /// The price after a haggle: `step` less when it worked, more when not,
    /// rounded; it moves by a cap at least, and never below 1.
    pub fn haggled(&self, price: u32, won: bool) -> u32 {
        let factor = if won {
            1.0 - self.haggle_step
        } else {
            1.0 + self.haggle_step
        };
        let next = (f64::from(price) * factor).round() as u32;
        let next = if won {
            next.min(price.saturating_sub(1))
        } else {
            next.max(price + 1)
        };
        next.max(1)
    }

    pub fn write(&self) -> Json {
        let number = Json::Number;
        let string = |s: &str| Json::String(s.into());
        let rows = |names: &[&str], prices: &[f64], weights: &[f64]| {
            let rows = names.iter().zip(prices).zip(weights);
            Json::Array(
                rows.map(|((name, price), weight)| {
                    Json::Object(vec![
                        ("name".into(), string(name)),
                        ("price".into(), number(*price)),
                        ("weight".into(), number(*weight)),
                    ])
                })
                .collect(),
            )
        };
        let strings = |list: &[String]| Json::Array(list.iter().map(|s| string(s)).collect());
        let c = &self.caps;
        Json::Object(vec![
            ("offers".into(), number(self.offers as f64)),
            ("refresh_minutes".into(), number(self.refresh as f64 / 60.0)),
            (
                "instruments".into(),
                Json::Array(
                    self.kinds
                        .iter()
                        .map(|k| {
                            Json::Object(vec![
                                ("id".into(), string(&k.id)),
                                ("name".into(), string(&k.name)),
                                ("price".into(), number(k.price)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "rarities".into(),
                rows(&RARITIES, &self.rarity_price, &self.rarity_weight),
            ),
            (
                "conditions".into(),
                rows(&CONDITIONS, &self.wear_price, &self.wear_weight),
            ),
            (
                "caps".into(),
                Json::Object(vec![
                    ("mob_chance".into(), number(c.mob_chance)),
                    ("mobs".into(), strings(&c.mobs)),
                    ("chest_chance".into(), number(c.chest_chance)),
                    ("chest_most".into(), number(f64::from(c.chest_most))),
                    ("chests".into(), strings(&c.chests)),
                ]),
            ),
            (
                "haggle".into(),
                Json::Object(vec![
                    (
                        "chances".into(),
                        Json::Array(self.haggle_chances.iter().map(|c| number(*c)).collect()),
                    ),
                    ("floor".into(), number(self.haggle_floor)),
                    ("step".into(), number(self.haggle_step)),
                ]),
            ),
        ])
    }

    /// In caps: the instrument's price, times its rarity's, times its
    /// wear's, rounded; never free, nor more than `MOST`.
    pub fn price(&self, base: f64, rarity: u8, wear: u8) -> u32 {
        let price =
            base * self.rarity_price[usize::from(rarity)] * self.wear_price[usize::from(wear)];
        (price.round() as u32).clamp(1, MOST)
    }
}

/// Draws: xorshift, seeded from the clock in the game and fixed in tests.
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(seed | 1)
    }

    /// From 0 to 1, 1 left out.
    pub fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    /// From 0 to `n`, `n` left out.
    pub fn below(&mut self, n: usize) -> usize {
        ((self.roll() * n as f64) as usize).min(n.saturating_sub(1))
    }
}

/// Which of the weights a roll (0 to 1) falls on.
pub fn weighted(weights: &[f64], roll: f64) -> usize {
    let total: f64 = weights.iter().sum();
    let mut left = roll * total;
    for (i, w) in weights.iter().enumerate() {
        if left < *w {
            return i;
        }
        left -= w;
    }
    weights.iter().rposition(|w| *w > 0.0).unwrap_or(0)
}

const SELLERS: [&str; 16] = [
    "Jean-Mi 56",
    "Mamie Josette",
    "Kevin_du_13",
    "Bernard (pas d'échange)",
    "Sandrine.L",
    "Dédé la Fanfare",
    "Momo",
    "Gégé38",
    "Le grenier de Lulu",
    "Patou",
    "Titi 33",
    "Chantal (répond vite)",
    "Fifi du Nord",
    "Jojo Brocante",
    "Nanard",
    "Steph_pro_du_vide_grenier",
];

/// Ads, by wear; `{}` is the instrument, as it would be written at the
/// start of a sentence.
const NEW: [&str; 5] = [
    "{} jamais servi, cadeau de Noël en trop",
    "{} encore sous plastique, mon fils préfère la console",
    "{} neuf, ma femme veut plus de bruit dans la maison",
    "{} acheté pour le carnaval, joué zéro fois",
    "{} neuf, gagné à la tombola, je sais pas en jouer",
];
const WORN: [&str; 5] = [
    "{} de mon oncle, quelques bosses, sonne encore",
    "{} cause déménagement, petites rayures, pas sérieux s'abstenir",
    "{} de fanfare, a fait trois 14 juillet, bon état général",
    "{} un peu cabossé, le chat a fait tomber, joue très bien",
    "{} sentant un peu la cave, rien de grave",
];
const VERY_WORN: [&str; 5] = [
    "{} retrouvé au grenier, il manque peut-être une pièce",
    "{} tombé du camion de la fanfare, sonne faux mais avec cœur",
    "{} pour bricoleur, a servi de pot de fleurs",
    "{} très usé, vendu en l'état, pas de retour",
    "{} ayant vécu, odeur de bière offerte",
];

/// One offer: what, how much, from whom, and whether it went.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub id: u32,
    /// The instrument's id for the instruments mod, and its name.
    pub kind: String,
    pub name: String,
    pub rarity: u8,
    pub wear: u8,
    pub seller: String,
    pub text: String,
    pub price: u32,
    /// Who bought it.
    pub buyer: Option<u128>,
}

/// Why an offer couldn't be bought.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// It isn't for sale any more: new offers came.
    Gone,
    Sold,
    /// The caps missing.
    Short(u32),
    /// The game couldn't take the caps or make the instrument.
    Failed,
}

/// What a purchase needs from the game: the buyer's caps, and the
/// instrument handed over.
pub trait Till {
    fn caps(&self) -> u32;
    /// Takes `n` caps: all or none.
    fn take(&mut self, n: u32) -> bool;
    /// Gives the instrument: false when the game couldn't make it.
    fn give(&mut self, offer: &Offer) -> bool;
    /// Gives `n` caps back.
    fn refund(&mut self, n: u32);
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Market {
    pub offers: Vec<Offer>,
    /// Unix time the next offers come.
    pub renew_at: i64,
    next: u32,
    /// What each player haggled, by offer and player.
    deals: BTreeMap<(u32, u128), Deal>,
}

/// A player's haggling over an offer: how many attempts, the price they
/// got to, and what the seller said last.
#[derive(Clone, Debug, PartialEq)]
pub struct Deal {
    pub tries: u32,
    pub price: u32,
    pub reply: String,
}

/// What the seller says when it works, and when it doesn't (with the
/// step's percentage in place of 10 %).
const YES: [&str; 6] = [
    "Allez, parce que c'est toi… −10 %",
    "Bon, t'as une bonne tête. −10 %",
    "Ma femme va me tuer, mais d'accord : −10 %",
    "Vendu… enfin presque. −10 %",
    "C'est bien parce que j'ai besoin de place : −10 %",
    "Tu négocies comme mon beau-frère. −10 %",
];
const NO: [&str; 6] = [
    "Ah non, là tu me vexes, c'est +10 %",
    "Tu rigoles ? Pour la peine : +10 %",
    "C'est un instrument de famille, monsieur. +10 %",
    "Encore un mot et c'est le double. +10 %",
    "J'ai d'autres acheteurs, tu sais. +10 %",
    "Même pas en rêve. Allez, +10 %",
];

/// How a haggle went.
#[derive(Clone, Debug, PartialEq)]
pub struct Haggle {
    pub won: bool,
    pub price: u32,
    pub reply: String,
}

impl Market {
    /// New offers when it is time: true then.
    pub fn tick(&mut self, now: i64, config: &Config, dice: &mut Dice) -> bool {
        if now < self.renew_at && !self.offers.is_empty() {
            return false;
        }
        self.offers = self.draw(config, dice);
        self.renew_at = now + config.refresh;
        self.deals.clear();
        true
    }

    /// What offer `id` costs `who`: its price, or what they haggled.
    pub fn price_for(&self, offer: &Offer, who: u128) -> u32 {
        self.deal(offer.id, who).map_or(offer.price, |d| d.price)
    }

    pub fn deal(&self, id: u32, who: u128) -> Option<&Deal> {
        self.deals.get(&(id, who))
    }

    /// `who` haggles over offer `id`: `roll` (0 to 1) under the attempt's
    /// chance wins; `pick` (0 to 1) picks what the seller says.
    pub fn haggle(
        &mut self,
        id: u32,
        who: u128,
        config: &Config,
        roll: f64,
        pick: f64,
    ) -> Result<Haggle, Refusal> {
        let offer = self
            .offers
            .iter()
            .find(|o| o.id == id)
            .ok_or(Refusal::Gone)?;
        if offer.buyer.is_some() {
            return Err(Refusal::Sold);
        }
        let deal = self.deals.entry((id, who)).or_insert(Deal {
            tries: 0,
            price: offer.price,
            reply: String::new(),
        });
        let won = roll < config.haggle_chance(deal.tries);
        let replies = if won { &YES } else { &NO };
        let reply = replies[((pick * replies.len() as f64) as usize).min(replies.len() - 1)];
        deal.tries += 1;
        deal.price = config.haggled(deal.price, won);
        // The replies say 10 %: the step, whatever it is.
        let percent = format!("{} %", (config.haggle_step * 100.0).round());
        deal.reply = reply.replace("10 %", &percent);
        Ok(Haggle {
            won,
            price: deal.price,
            reply: deal.reply.clone(),
        })
    }

    fn draw(&mut self, config: &Config, dice: &mut Dice) -> Vec<Offer> {
        // Different instruments as far as there are enough.
        let mut kinds: Vec<usize> = (0..config.kinds.len()).collect();
        let mut offers = Vec::new();
        for _ in 0..config.offers {
            if kinds.is_empty() {
                kinds = (0..config.kinds.len()).collect();
            }
            let kind = &config.kinds[kinds.remove(dice.below(kinds.len()))];
            let rarity = weighted(&config.rarity_weight, dice.roll()) as u8;
            let wear = weighted(&config.wear_weight, dice.roll()) as u8;
            let ads: &[&str] = match wear {
                0 => &NEW,
                1 => &WORN,
                _ => &VERY_WORN,
            };
            self.next += 1;
            offers.push(Offer {
                id: self.next,
                kind: kind.id.clone(),
                name: kind.name.clone(),
                rarity,
                wear,
                seller: SELLERS[dice.below(SELLERS.len())].into(),
                text: ads[dice.below(ads.len())].replace("{}", &kind.name),
                price: config.price(kind.price, rarity, wear),
                buyer: None,
            });
        }
        offers
    }

    /// `who` buys offer `id`: the caps go, the instrument comes, and it is
    /// sold; or nothing happens.
    pub fn buy(&mut self, id: u32, who: u128, till: &mut dyn Till) -> Result<Offer, Refusal> {
        let offer = self
            .offers
            .iter_mut()
            .find(|o| o.id == id)
            .ok_or(Refusal::Gone)?;
        if offer.buyer.is_some() {
            return Err(Refusal::Sold);
        }
        let price = self.deals.get(&(id, who)).map_or(offer.price, |d| d.price);
        let caps = till.caps();
        if caps < price {
            return Err(Refusal::Short(price - caps));
        }
        if !till.take(price) {
            return Err(Refusal::Failed);
        }
        if !till.give(offer) {
            till.refund(price);
            return Err(Refusal::Failed);
        }
        offer.buyer = Some(who);
        // What was paid.
        Ok(Offer {
            price,
            ..offer.clone()
        })
    }

    pub fn write(&self) -> Json {
        let offers = self.offers.iter().map(|o| {
            let mut fields = vec![
                ("id".into(), Json::Number(f64::from(o.id))),
                ("kind".into(), Json::String(o.kind.clone())),
                ("name".into(), Json::String(o.name.clone())),
                ("rarity".into(), Json::Number(f64::from(o.rarity))),
                ("wear".into(), Json::Number(f64::from(o.wear))),
                ("seller".into(), Json::String(o.seller.clone())),
                ("text".into(), Json::String(o.text.clone())),
                ("price".into(), Json::Number(f64::from(o.price))),
            ];
            if let Some(buyer) = o.buyer {
                fields.push(("buyer".into(), Json::String(format!("{buyer:032x}"))));
            }
            Json::Object(fields)
        });
        let deals = self.deals.iter().map(|(&(id, who), deal)| {
            Json::Object(vec![
                ("offer".into(), Json::Number(f64::from(id))),
                ("player".into(), Json::String(format!("{who:032x}"))),
                ("tries".into(), Json::Number(f64::from(deal.tries))),
                ("price".into(), Json::Number(f64::from(deal.price))),
                ("reply".into(), Json::String(deal.reply.clone())),
            ])
        });
        Json::Object(vec![
            ("renew_at".into(), Json::Number(self.renew_at as f64)),
            ("next".into(), Json::Number(f64::from(self.next))),
            ("offers".into(), Json::Array(offers.collect())),
            ("deals".into(), Json::Array(deals.collect())),
        ])
    }

    pub fn read(json: &Json) -> Market {
        let offers = json.get("offers").map_or(&[][..], Json::array).iter();
        let offers = offers.filter_map(|o| {
            let text = |k: &str| o.get(k).and_then(Json::str).map(String::from);
            let number = |k: &str| o.get(k).and_then(Json::number);
            Some(Offer {
                id: number("id")? as u32,
                kind: text("kind")?,
                name: text("name")?,
                rarity: (number("rarity")? as u8).min(4),
                wear: (number("wear")? as u8).min(2),
                seller: text("seller")?,
                text: text("text")?,
                price: number("price")? as u32,
                buyer: text("buyer").and_then(|b| u128::from_str_radix(&b, 16).ok()),
            })
        });
        let deals = json.get("deals").map_or(&[][..], Json::array).iter();
        let deals = deals.filter_map(|d| {
            let number = |k: &str| d.get(k).and_then(Json::number);
            let who = u128::from_str_radix(d.get("player")?.str()?, 16).ok()?;
            let deal = Deal {
                tries: number("tries")? as u32,
                price: (number("price")? as u32).max(1),
                reply: d.get("reply").and_then(Json::str).unwrap_or("").to_owned(),
            };
            Some(((number("offer")? as u32, who), deal))
        });
        Market {
            offers: offers.collect(),
            renew_at: json.get("renew_at").and_then(Json::number).unwrap_or(0.0) as i64,
            next: json.get("next").and_then(Json::number).unwrap_or(0.0) as u32,
            deals: deals.collect(),
        }
    }
}

/// `7:42`.
pub fn countdown(secs: i64) -> String {
    let secs = secs.max(0);
    format!("{}:{:02}", secs / 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_climb_with_rarity_and_fall_with_wear() {
        let config = Config::default();
        // A trumpet: 10.
        assert_eq!(config.price(10.0, 0, 0), 10);
        assert_eq!(config.price(10.0, 1, 0), 30);
        assert_eq!(config.price(10.0, 2, 0), 90);
        assert_eq!(config.price(10.0, 3, 0), 400);
        assert_eq!(config.price(10.0, 4, 0), 2000);
        assert_eq!(config.price(10.0, 0, 1), 6);
        assert_eq!(config.price(10.0, 0, 2), 4);
        // A legendary sousaphone, battered: 22 x 200 x 0.35.
        assert_eq!(config.price(22.0, 4, 2), 1540);
        // New, no more than one can carry.
        assert_eq!(config.price(22.0, 4, 0), MOST);
        // A battered snare is cheap, never free.
        assert_eq!(config.price(8.0, 0, 2), 3);
        assert_eq!(config.price(1.0, 0, 2), 1);
    }

    #[test]
    fn an_old_file_takes_the_new_prices_unless_it_was_changed() {
        let mut old = Config::default();
        (old.rarity_price, old.rarity_weight) = OLD_RARITIES;
        let first = |(id, price): (&str, f64)| Kind {
            id: id.into(),
            name: id.into(),
            price,
        };
        old.kinds = OLD_KINDS.map(first).into();
        old.offers = 4;
        let mut read = Config::read(&Json::parse(&old.write().write()).unwrap());
        assert!(read.renew() && !read.renew());
        let fresh = Config {
            offers: 4,
            ..Config::default()
        };
        assert_eq!(read, fresh);
        // Someone's own weights and instruments stay.
        old.rarity_weight[4] = 2.0;
        old.kinds.pop();
        let mut own = old.clone();
        assert!(!own.renew());
        assert_eq!(own, old);
    }

    #[test]
    fn rarities_come_as_often_as_their_weights() {
        let weights = Config::default().rarity_weight;
        assert_eq!(weighted(&weights, 0.0), 0);
        assert_eq!(weighted(&weights, 0.599), 0);
        assert_eq!(weighted(&weights, 0.601), 1);
        assert_eq!(weighted(&weights, 0.901), 2);
        assert_eq!(weighted(&weights, 0.996), 3);
        assert_eq!(weighted(&weights, 0.999_6), 4);
        assert_eq!(weighted(&weights, 0.999_999), 4);
        let mut dice = Dice::new(42);
        let mut counts = [0u32; 5];
        let draws = 200_000;
        for _ in 0..draws {
            counts[weighted(&weights, dice.roll())] += 1;
        }
        for (count, weight) in counts.iter().zip(weights) {
            let share = f64::from(*count) / f64::from(draws) * 100.0;
            assert!((share - weight).abs() < 0.5, "{share} for {weight}");
        }
    }

    #[test]
    fn offers_change_every_ten_minutes_and_not_before() {
        let config = Config::default();
        let mut dice = Dice::new(7);
        let mut market = Market::default();
        assert!(market.tick(1_000, &config, &mut dice));
        assert_eq!(market.offers.len(), 3);
        assert_eq!(market.renew_at, 1_600);
        let first = market.offers.clone();
        assert!(!market.tick(1_599, &config, &mut dice));
        assert_eq!(market.offers, first);
        assert!(market.tick(1_600, &config, &mut dice));
        assert_eq!(market.renew_at, 2_200);
        assert_ne!(market.offers[0].id, first[0].id);
        // Long after (the server was off): new ones at once, then ten
        // minutes again.
        assert!(market.tick(50_000, &config, &mut dice));
        assert_eq!(market.renew_at, 50_600);
        assert_eq!(countdown(462), "7:42");
        assert_eq!(countdown(-3), "0:00");
    }

    #[test]
    fn three_different_instruments_with_their_price() {
        let config = Config::default();
        let mut market = Market::default();
        market.tick(0, &config, &mut Dice::new(3));
        let kinds: std::collections::BTreeSet<&str> =
            market.offers.iter().map(|o| o.kind.as_str()).collect();
        assert_eq!(kinds.len(), 3);
        for offer in &market.offers {
            let kind = config.kinds.iter().find(|k| k.id == offer.kind).unwrap();
            assert_eq!(
                offer.price,
                config.price(kind.price, offer.rarity, offer.wear)
            );
            assert!(offer.text.contains(&kind.name));
            assert!(!offer.text.contains("{}"));
        }
    }

    #[test]
    fn each_haggle_is_less_likely_to_work() {
        let config = Config::default();
        let chances: Vec<f64> = (0..8).map(|t| config.haggle_chance(t)).collect();
        assert_eq!(chances, [0.5, 0.35, 0.25, 0.15, 0.1, 0.05, 0.05, 0.05]);
    }

    #[test]
    fn haggled_prices_compound_and_round_and_never_reach_zero() {
        let config = Config::default();
        assert_eq!(config.haggled(120, true), 108);
        assert_eq!(config.haggled(108, true), 97);
        assert_eq!(config.haggled(97, false), 107);
        assert_eq!(config.haggled(624, false), 686);
        // Rounding alone wouldn't move a small price: it moves by one.
        assert_eq!(config.haggled(3, true), 2);
        assert_eq!(config.haggled(3, false), 4);
        assert_eq!(config.haggled(1, true), 1);
    }

    #[test]
    fn haggling_is_each_players_own_until_new_offers() {
        let config = Config::default();
        let mut dice = Dice::new(9);
        let mut market = Market::default();
        market.tick(0, &config, &mut dice);
        let offer = market.offers[0].clone();
        let base = offer.price;
        // The first attempt, 50 %: a roll of 0.4 wins, 0.6 loses.
        let won = market.haggle(offer.id, 1, &config, 0.4, 0.0).unwrap();
        assert!(won.won && won.reply.contains("−10 %"));
        assert_eq!(won.price, config.haggled(base, true));
        // The second, 35 %: 0.4 loses now.
        let lost = market.haggle(offer.id, 1, &config, 0.4, 0.99).unwrap();
        assert!(!lost.won && lost.reply.contains("+10 %"));
        assert_eq!(lost.price, config.haggled(won.price, false));
        assert_eq!(market.deal(offer.id, 1).unwrap().tries, 2);
        // Another player still has the price, and their own first chance.
        assert_eq!(market.price_for(&offer, 2), base);
        assert!(market.haggle(offer.id, 2, &config, 0.4, 0.0).unwrap().won);
        // Buying pays one's own price.
        let mut buyer = pocket(10_000);
        let paid = market.buy(offer.id, 1, &mut buyer).unwrap();
        assert_eq!(paid.price, lost.price);
        assert_eq!(buyer.caps, 10_000 - lost.price);
        // Sold: no more haggling.
        let sold = market.haggle(offer.id, 2, &config, 0.0, 0.0);
        assert_eq!(sold, Err(Refusal::Sold));
        // Kept through a restart, gone with the new offers.
        let again = Market::read(&Json::parse(&market.write().write()).unwrap());
        assert_eq!(again, market);
        market.tick(config.refresh, &config, &mut dice);
        assert!(market.deals.is_empty());
        let new = market.offers[0].clone();
        assert_eq!(market.price_for(&new, 1), new.price);
    }

    #[test]
    fn caps_come_from_some_mobs_and_some_chests() {
        let caps = Config::default().caps;
        let zombie = "minecraft:entities/zombie";
        assert_eq!(caps.mob_drop(zombie, true, 0.01), 1);
        assert_eq!(caps.mob_drop(zombie, true, 0.05), 0);
        assert_eq!(caps.mob_drop(zombie, false, 0.01), 0);
        assert_eq!(caps.mob_drop("minecraft:entities/cow", true, 0.0), 0);
        let house = "minecraft:chests/village/village_plains_house";
        assert_eq!(caps.in_chest(house, 0.2, 0.0), 1);
        assert_eq!(caps.in_chest(house, 0.2, 0.999), 2);
        assert_eq!(caps.in_chest(house, 0.3, 0.0), 0);
        assert_eq!(
            caps.in_chest("minecraft:chests/simple_dungeon", 0.1, 0.6),
            2
        );
        assert_eq!(
            caps.in_chest("minecraft:chests/end_city_treasure", 0.0, 0.0),
            0
        );
    }

    /// A buyer's pocket.
    struct Pocket {
        caps: u32,
        got: Vec<String>,
        can_make: bool,
    }

    impl Till for Pocket {
        fn caps(&self) -> u32 {
            self.caps
        }
        fn take(&mut self, n: u32) -> bool {
            if self.caps < n {
                return false;
            }
            self.caps -= n;
            true
        }
        fn give(&mut self, offer: &Offer) -> bool {
            if self.can_make {
                self.got.push(offer.kind.clone());
            }
            self.can_make
        }
        fn refund(&mut self, n: u32) {
            self.caps += n;
        }
    }

    fn pocket(caps: u32) -> Pocket {
        Pocket {
            caps,
            got: Vec::new(),
            can_make: true,
        }
    }

    #[test]
    fn paying_is_all_or_nothing_and_the_first_buyer_wins() {
        let config = Config::default();
        let mut market = Market::default();
        market.tick(0, &config, &mut Dice::new(11));
        let offer = market.offers[0].clone();

        let mut poor = pocket(offer.price - 1);
        assert_eq!(market.buy(offer.id, 1, &mut poor), Err(Refusal::Short(1)));
        assert_eq!(poor.caps, offer.price - 1);
        assert!(poor.got.is_empty());

        // The instrument can't be made: the caps come back.
        let mut unlucky = pocket(offer.price);
        unlucky.can_make = false;
        assert_eq!(market.buy(offer.id, 2, &mut unlucky), Err(Refusal::Failed));
        assert_eq!(unlucky.caps, offer.price);
        assert_eq!(market.offers[0].buyer, None);

        let mut rich = pocket(offer.price + 5);
        let bought = market.buy(offer.id, 3, &mut rich).unwrap();
        assert_eq!(bought.buyer, Some(3));
        assert_eq!(rich.caps, 5);
        assert_eq!(rich.got, std::slice::from_ref(&offer.kind));

        let mut late = pocket(10_000);
        assert_eq!(market.buy(offer.id, 4, &mut late), Err(Refusal::Sold));
        assert_eq!(late.caps, 10_000);
        assert_eq!(market.buy(9_999, 4, &mut late), Err(Refusal::Gone));
    }

    #[test]
    fn offers_and_config_survive_a_restart() {
        let config = Config::default();
        let mut market = Market::default();
        market.tick(100, &config, &mut Dice::new(5));
        market
            .buy(market.offers[1].id, 0xabc, &mut pocket(100_000))
            .unwrap();
        let again = Market::read(&Json::parse(&market.write().write()).unwrap());
        assert_eq!(again, market);
        let config_again = Config::read(&Json::parse(&config.write().write()).unwrap());
        assert_eq!(config_again, config);
        // A file with less in it keeps the defaults for the rest.
        let partial = Json::parse(r#"{"refresh_minutes": 5, "offers": 2}"#).unwrap();
        let partial = Config::read(&partial);
        assert_eq!((partial.refresh, partial.offers), (300, 2));
        assert_eq!(partial.kinds, config.kinds);
    }
}
