//! The market itself, apart from the game: the listings, each player's
//! account, and the trades not yet known to be in their saved inventory.
//!
//! Every trade changes two things saved at different times: the market's
//! file, at once, and the inventory of the one player it is with, at the next
//! save of the world. So each trade is also kept as an `Op`, numbered. The
//! player's own file holds the number of the last one done (`server`): after
//! a crash, those their inventory missed are done again.
use crate::config::Config;
use mod_api::{Compound, Tag};
use std::collections::BTreeMap;
use std::sync::Arc;

pub const CAP: &str = "instruments:bottle_cap";
/// The most a stack may weigh, saved. A page of the screen stays well under
/// the megabyte a message may be.
pub const MAX_ITEM: usize = 24 * 1024;
/// How many trades may wait for the player's file, and their weight.
const MAX_OPS: usize = 200;
const MAX_OPS_WEIGHT: usize = 1 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Listing {
    pub id: u64,
    pub seller: u128,
    pub name: String,
    pub price: u32,
    /// The stack, as the game saves it: kept as it is, even when the mod it
    /// comes from is gone.
    pub item: Compound,
}

/// Something sold while its seller was away.
#[derive(Clone, Debug, PartialEq)]
pub struct Sale {
    pub count: u32,
    /// The item's name, a text component.
    pub item: Tag,
    pub buyer: String,
    pub price: u32,
}

/// What a trade does to the player's inventory.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Op {
    pub seq: u64,
    pub caps: u32,
    pub out: Option<Compound>,
    pub into: Option<Compound>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Account {
    /// Caps earned, until collected.
    pub owed: u64,
    pub unseen: Vec<Sale>,
    /// The number of their last trade, and of the last one known to be in
    /// their saved inventory.
    pub last: u64,
    pub saved: u64,
    pub ops: Vec<Arc<Op>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Gone,
    Changed,
    Own,
    TooMany,
    Price,
    Heavy,
    Caps,
    Nothing,
    Busy,
}

impl Refusal {
    pub fn said(self) -> &'static str {
        match self {
            Refusal::Gone => "Trop tard : cette vente n'est plus là.",
            Refusal::Changed => "Le prix de cette vente a changé.",
            Refusal::Own => "C'est ta propre vente.",
            Refusal::TooMany => "Tu as déjà le maximum de ventes en cours.",
            Refusal::Price => "Ce prix n'est pas permis.",
            Refusal::Heavy => "Cet objet contient trop de choses pour être vendu d'un bloc.",
            Refusal::Caps => "Les capsules ne se vendent pas, même rangées dans une boîte.",
            Refusal::Nothing => "Tu n'as pas de capsules à retirer.",
            Refusal::Busy => "Trop d'échanges à la suite : reviens dans quelques minutes.",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Newest,
    Cheapest,
    Dearest,
}

/// What a listing sells, to look through them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    All,
    /// With what goes on them or carries them.
    Instruments,
    Scores,
    Resources,
    Others,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::All,
        Kind::Instruments,
        Kind::Scores,
        Kind::Resources,
        Kind::Others,
    ];

    /// The item's, `single` when a slot takes one only.
    pub fn of(id: &str, single: bool) -> Kind {
        match id.split_once(':') {
            Some(("instruments", "score" | "blank_score" | "old_score")) => Kind::Scores,
            Some(("instruments", "beer" | "hat" | "earmuffs")) => Kind::Others,
            Some(("instruments" | "cases", _)) => Kind::Instruments,
            // Not tools, armour, potions…
            Some(("minecraft", _)) if !single => Kind::Resources,
            _ => Kind::Others,
        }
    }

    pub fn has(self, other: Kind) -> bool {
        self == Kind::All || self == other
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Market {
    pub last: u64,
    pub listings: BTreeMap<u64, Arc<Listing>>,
    pub accounts: BTreeMap<u128, Account>,
}

pub fn count_of(item: &Compound) -> u32 {
    match item.get(&"count".into()) {
        Some(Tag::Int(n)) => u32::try_from(*n).unwrap_or(0),
        _ => 1,
    }
}

pub fn id_of(item: &Compound) -> String {
    match item.get(&"id".into()) {
        Some(Tag::String(id)) => id.to_string_lossy(),
        _ => String::new(),
    }
}

pub fn weight(item: &Compound) -> usize {
    let bytes = Tag::Compound(item.clone()).to_network_bytes();
    bytes.map_or(usize::MAX, |b| b.len())
}

/// Whether `item` is caps, or has some in it (a shulker box, a bundle, a box
/// in a box).
pub fn has_caps(item: &Compound) -> bool {
    let bytes = Tag::Compound(item.clone()).to_network_bytes();
    bytes.is_ok_and(|b| b.windows(CAP.len()).any(|w| w == CAP.as_bytes()))
}

fn caps_stack(n: u32) -> Compound {
    [
        ("id".into(), Tag::String(CAP.into())),
        ("count".into(), Tag::Int(n as i32)),
    ]
    .into()
}

impl Market {
    /// `seller` puts `item` up for `price`.
    pub fn put(
        &mut self,
        (seller, name): (u128, &str),
        item: Compound,
        price: u32,
        config: &Config,
    ) -> Result<(), Refusal> {
        if self.of(seller).count() >= config.max_listings {
            return Err(Refusal::TooMany);
        }
        if !(1..=config.max_price).contains(&price) {
            return Err(Refusal::Price);
        }
        if has_caps(&item) {
            return Err(Refusal::Caps);
        }
        if weight(&item) > MAX_ITEM {
            return Err(Refusal::Heavy);
        }
        self.record(
            seller,
            Op {
                out: Some(item.clone()),
                ..Op::default()
            },
        )?;
        self.last += 1;
        let listing = Listing {
            id: self.last,
            seller,
            name: name.to_owned(),
            price,
            item,
        };
        self.listings.insert(self.last, Arc::new(listing));
        Ok(())
    }

    /// `buyer` takes listing `id`, seen at `price`. The seller is told at
    /// their next login, unless they are `online`.
    pub fn buy(
        &mut self,
        (buyer, name): (u128, &str),
        id: u64,
        price: u32,
        item: Tag,
        online: bool,
    ) -> Result<(), Refusal> {
        let listing = self.listings.get(&id).ok_or(Refusal::Gone)?.clone();
        if listing.price != price {
            return Err(Refusal::Changed);
        }
        if listing.seller == buyer {
            return Err(Refusal::Own);
        }
        self.record(
            buyer,
            Op {
                caps: price,
                into: Some(listing.item.clone()),
                ..Op::default()
            },
        )?;
        self.listings.remove(&id);
        let account = self.accounts.entry(listing.seller).or_default();
        account.owed += u64::from(price);
        if !online {
            account.unseen.push(Sale {
                count: count_of(&listing.item),
                item,
                buyer: name.to_owned(),
                price,
            });
        }
        Ok(())
    }

    /// `seller` takes their listing `id` back.
    pub fn withdraw(&mut self, seller: u128, id: u64) -> Result<(), Refusal> {
        let listing = self.listings.get(&id).filter(|l| l.seller == seller);
        let item = listing.ok_or(Refusal::Gone)?.item.clone();
        self.record(
            seller,
            Op {
                into: Some(item),
                ..Op::default()
            },
        )?;
        self.listings.remove(&id);
        Ok(())
    }

    /// `seller` collects what they earned, up to the `room` they have for it.
    pub fn collect(&mut self, seller: u128, room: u32) -> Result<u32, Refusal> {
        let owed = self.owed(seller);
        let n = u32::try_from(owed).unwrap_or(u32::MAX).min(room);
        if n == 0 {
            return Err(Refusal::Nothing);
        }
        self.record(
            seller,
            Op {
                into: Some(caps_stack(n)),
                ..Op::default()
            },
        )?;
        self.accounts.entry(seller).or_default().owed -= u64::from(n);
        Ok(n)
    }

    fn record(&mut self, player: u128, mut op: Op) -> Result<(), Refusal> {
        let account = self.accounts.entry(player).or_default();
        let weigh = |op: &Op| -> usize {
            let items = op.out.iter().chain(&op.into);
            items.map(weight).sum()
        };
        let waiting: usize = account.ops.iter().map(|op| weigh(op)).sum();
        if account.ops.len() >= MAX_OPS || waiting + weigh(&op) > MAX_OPS_WEIGHT {
            return Err(Refusal::Busy);
        }
        account.last += 1;
        op.seq = account.last;
        account.ops.push(Arc::new(op));
        Ok(())
    }

    pub fn owed(&self, player: u128) -> u64 {
        self.accounts.get(&player).map_or(0, |a| a.owed)
    }

    /// The sales to tell `player` about, once.
    pub fn announce(&mut self, player: u128) -> Vec<Sale> {
        let account = self.accounts.get_mut(&player);
        account.map_or(Vec::new(), |a| std::mem::take(&mut a.unseen))
    }

    /// `player`'s last trade.
    pub fn last_op(&self, player: u128) -> Option<Arc<Op>> {
        self.accounts.get(&player)?.ops.last().cloned()
    }

    /// The trades to do again for `player`, whose file says `done` was the
    /// last one. None are when the file is older than one known to be saved:
    /// someone put it back or removed it, and what it lacks isn't ours to say.
    pub fn missed(&self, player: u128, done: Option<u64>) -> Vec<Arc<Op>> {
        let done = done.unwrap_or(0);
        let Some(account) = self.accounts.get(&player).filter(|a| a.saved <= done) else {
            return Vec::new();
        };
        let ops = account.ops.iter().filter(|op| op.seq > done);
        ops.cloned().collect()
    }

    /// `player`'s saved file has every trade up to `seq`.
    pub fn saved(&mut self, player: u128, seq: u64) {
        if let Some(account) = self.accounts.get_mut(&player) {
            account.saved = account.saved.max(seq.min(account.last));
            account.ops.retain(|op| op.seq > account.saved);
        }
    }

    pub fn of(&self, player: u128) -> impl Iterator<Item = &Arc<Listing>> {
        self.listings.values().filter(move |l| l.seller == player)
    }

    pub fn sorted(&self, sort: Sort) -> Vec<&Arc<Listing>> {
        let mut all: Vec<_> = self.listings.values().rev().collect();
        match sort {
            Sort::Newest => {}
            Sort::Cheapest => all.sort_by_key(|l| l.price),
            Sort::Dearest => all.sort_by_key(|l| std::cmp::Reverse(l.price)),
        }
        all
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::slots::{Change, Lack, Slots};

    pub const ANNA: u128 = 1;
    pub const BOB: u128 = 2;
    const CLEO: u128 = 3;

    pub fn stack(id: &str, count: i32) -> Compound {
        [
            ("id".into(), Tag::String(id.into())),
            ("count".into(), Tag::Int(count)),
        ]
        .into()
    }

    fn kind(item: &Compound) -> Compound {
        let mut kind = item.clone();
        kind.remove(&"count".into());
        kind
    }

    fn is_cap(what: &Compound) -> bool {
        id_of(what) == CAP
    }

    /// A player as the server sees them: an inventory, and the last trade
    /// their file has.
    #[derive(Clone, Debug)]
    struct Player {
        who: u128,
        slots: Slots<Compound>,
        done: Option<u64>,
    }

    impl Player {
        fn new(who: u128, held: &[(&str, u32)], size: usize) -> Player {
            let mut slots = Slots(vec![None; size]);
            for (id, n) in held {
                assert!(slots.put(&kind(&stack(id, 1)), *n, 64));
            }
            let done = None;
            Player { who, slots, done }
        }

        fn has(&self, id: &str) -> u32 {
            self.slots.count(|what| id_of(what) == id)
        }

        /// Does what `trade` does, to both the market and the inventory, or
        /// to neither.
        fn does(
            &mut self,
            market: &mut Market,
            trade: impl FnOnce(&mut Market) -> Result<(), Refusal>,
        ) -> Result<(), String> {
            let mut next = market.clone();
            trade(&mut next).map_err(|r| format!("{r:?}"))?;
            let op = next.last_op(self.who).unwrap();
            let slots = self.slots.trade(&change(&op), is_cap);
            self.slots = slots.map_err(|l| format!("{l:?}"))?;
            self.done = Some(op.seq);
            *market = next;
            Ok(())
        }

        /// Logs in after a crash.
        fn recovers(&mut self, market: &Market) {
            for op in market.missed(self.who, self.done) {
                self.slots = self.slots.after(&change(&op), is_cap).ok().unwrap().slots;
                self.done = Some(op.seq);
            }
        }
    }

    fn change(op: &Op) -> Change<Compound> {
        let pile = |item: &Compound| (kind(item), count_of(item));
        Change {
            caps: op.caps,
            out: op.out.as_ref().map(pile),
            into: op.into.as_ref().map(|item| {
                let (kind, n) = pile(item);
                (kind, n, 64)
            }),
        }
    }

    fn sells(p: &mut Player, m: &mut Market, id: &str, n: i32, price: u32) -> Result<(), String> {
        let who = p.who;
        let put = |m: &mut Market| m.put((who, "Anna"), stack(id, n), price, &Config::default());
        p.does(m, put)
    }

    fn buys(p: &mut Player, m: &mut Market, id: u64, price: u32) -> Result<(), String> {
        let who = p.who;
        p.does(m, |m| {
            m.buy((who, "Bob"), id, price, Tag::String("Iron".into()), false)
        })
    }

    fn setup() -> (Market, Player, Player) {
        let anna = Player::new(ANNA, &[("iron", 64)], 4);
        let bob = Player::new(BOB, &[(CAP, 20)], 4);
        (Market::default(), anna, bob)
    }

    #[test]
    fn a_sale_moves_the_item_and_keeps_the_caps_for_the_seller() {
        let (mut m, mut anna, mut bob) = setup();
        sells(&mut anna, &mut m, "iron", 16, 12).unwrap();
        assert_eq!((anna.has("iron"), m.listings.len()), (48, 1));
        buys(&mut bob, &mut m, 1, 12).unwrap();
        assert_eq!((bob.has("iron"), bob.has(CAP)), (16, 8));
        assert!(m.listings.is_empty());
        assert_eq!((m.owed(ANNA), anna.has(CAP)), (12, 0));
        anna.does(&mut m, |m| m.collect(ANNA, 1000).map(drop))
            .unwrap();
        assert_eq!((m.owed(ANNA), anna.has(CAP)), (0, 12));
    }

    #[test]
    fn the_second_buyer_gets_nothing_and_pays_nothing() {
        let (mut m, mut anna, mut bob) = setup();
        let mut cleo = Player::new(CLEO, &[(CAP, 20)], 4);
        sells(&mut anna, &mut m, "iron", 1, 5).unwrap();
        buys(&mut bob, &mut m, 1, 5).unwrap();
        assert_eq!(buys(&mut cleo, &mut m, 1, 5), Err("Gone".into()));
        assert_eq!((cleo.has(CAP), cleo.has("iron")), (20, 0));
        assert_eq!(m.owed(ANNA), 5);
    }

    #[test]
    fn a_refused_purchase_changes_nothing() {
        let (mut m, mut anna, mut bob) = setup();
        sells(&mut anna, &mut m, "iron", 1, 21).unwrap();
        sells(&mut anna, &mut m, "iron", 1, 5).unwrap();
        let before = m.clone();
        assert_eq!(buys(&mut bob, &mut m, 1, 21), Err("Caps".into()));
        assert_eq!(buys(&mut bob, &mut m, 2, 4), Err("Changed".into()));
        let mut full = Player::new(CLEO, &[(CAP, 20), ("dirt", 192)], 4);
        assert_eq!(buys(&mut full, &mut m, 2, 5), Err("Room".into()));
        assert_eq!((full.has(CAP), bob.has(CAP)), (20, 20));
        assert_eq!(m, before);
        let own = anna.does(&mut m, |m| {
            m.buy((ANNA, "Anna"), 2, 5, Tag::String("Iron".into()), true)
        });
        assert_eq!(own, Err("Own".into()));
    }

    #[test]
    fn only_the_seller_withdraws_and_once() {
        let (mut m, mut anna, mut bob) = setup();
        sells(&mut anna, &mut m, "iron", 16, 12).unwrap();
        assert!(bob.does(&mut m, |m| m.withdraw(BOB, 1)).is_err());
        anna.does(&mut m, |m| m.withdraw(ANNA, 1)).unwrap();
        assert_eq!(anna.has("iron"), 64);
        assert!(anna.does(&mut m, |m| m.withdraw(ANNA, 1)).is_err());
        assert_eq!(anna.has("iron"), 64);
    }

    #[test]
    fn a_full_inventory_leaves_the_listing_there() {
        let (mut m, mut anna, _) = setup();
        sells(&mut anna, &mut m, "iron", 16, 12).unwrap();
        anna.slots = Slots(vec![Some((stack("dirt", 1), 64)); 4]);
        let back = anna.does(&mut m, |m| m.withdraw(ANNA, 1));
        assert_eq!(back, Err(format!("{:?}", Lack::Room)));
        assert_eq!(m.listings.len(), 1);
    }

    #[test]
    fn a_sale_while_away_is_told_once() {
        let (mut m, mut anna, mut bob) = setup();
        sells(&mut anna, &mut m, "iron", 16, 12).unwrap();
        buys(&mut bob, &mut m, 1, 12).unwrap();
        let mut m = crate::store::decode(&crate::store::encode(&m).unwrap()).unwrap();
        let told = m.announce(ANNA);
        assert_eq!(told.len(), 1);
        assert_eq!((told[0].count, told[0].price), (16, 12));
        assert_eq!(told[0].buyer, "Bob");
        let mut m = crate::store::decode(&crate::store::encode(&m).unwrap()).unwrap();
        assert!(m.announce(ANNA).is_empty());
        assert_eq!(m.owed(ANNA), 12);
    }

    #[test]
    fn a_sale_seen_live_is_not_told_again() {
        let (mut m, mut anna, _) = setup();
        sells(&mut anna, &mut m, "iron", 1, 3).unwrap();
        m.buy((BOB, "Bob"), 1, 3, Tag::String("Iron".into()), true)
            .unwrap();
        assert!(m.announce(ANNA).is_empty());
        assert_eq!(m.owed(ANNA), 3);
    }

    #[test]
    fn caps_are_collected_once_and_never_lost() {
        let (mut m, mut anna, _) = setup();
        m.accounts.entry(ANNA).or_default().owed = 100;
        // No room at all, then room for some of them.
        assert_eq!(m.clone().collect(ANNA, 0), Err(Refusal::Nothing));
        anna.does(&mut m, |m| m.collect(ANNA, 64).map(drop))
            .unwrap();
        assert_eq!((anna.has(CAP), m.owed(ANNA)), (64, 36));
        // The room was wrong: nothing moves.
        let mut full = anna.clone();
        full.slots = Slots(vec![Some((stack("dirt", 1), 64)); 4]);
        assert!(
            full.does(&mut m, |m| m.collect(ANNA, 36).map(drop))
                .is_err()
        );
        assert_eq!(m.owed(ANNA), 36);
        anna.does(&mut m, |m| m.collect(ANNA, 64).map(drop))
            .unwrap();
        let again = anna.does(&mut m, |m| m.collect(ANNA, 64).map(drop));
        assert_eq!(again, Err("Nothing".into()));
        assert_eq!((anna.has(CAP), m.owed(ANNA)), (100, 0));
    }

    #[test]
    fn listings_have_limits() {
        let config = Config {
            max_listings: 2,
            max_price: 100,
        };
        let mut m = Market::default();
        let anna = (ANNA, "Anna");
        let mut put = |item: Compound, price| m.put(anna, item, price, &config);
        assert_eq!(put(stack("iron", 1), 0), Err(Refusal::Price));
        assert_eq!(put(stack("iron", 1), 101), Err(Refusal::Price));
        assert_eq!(put(stack(CAP, 1), 1), Err(Refusal::Caps));
        let mut full = stack("box", 1);
        full.insert("components".into(), Tag::Compound(stack(CAP, 64)));
        assert_eq!(put(full, 1), Err(Refusal::Caps));
        let mut heavy = stack("box", 1);
        heavy.insert("components".into(), Tag::ByteArray(vec![0; MAX_ITEM]));
        assert_eq!(put(heavy, 1), Err(Refusal::Heavy));
        put(stack("iron", 1), 100).unwrap();
        put(stack("iron", 1), 1).unwrap();
        assert_eq!(put(stack("iron", 1), 1), Err(Refusal::TooMany));
    }

    #[test]
    fn sorts_by_age_and_price() {
        let mut m = Market::default();
        for price in [5, 1, 9, 1] {
            m.put((ANNA, "Anna"), stack("iron", 1), price, &Config::default())
                .unwrap();
        }
        let kind = |id, single| Kind::of(id, single);
        assert_eq!(kind("instruments:trumpet_epic", true), Kind::Instruments);
        assert_eq!(kind("cases:small_case", true), Kind::Instruments);
        assert_eq!(kind("instruments:old_score", true), Kind::Scores);
        assert_eq!(kind("instruments:beer", false), Kind::Others);
        assert_eq!(kind("minecraft:iron_ingot", false), Kind::Resources);
        assert_eq!(kind("minecraft:diamond_sword", true), Kind::Others);
        assert_eq!(kind("vehicles:van", false), Kind::Others);
        assert!(Kind::All.has(Kind::Scores) && !Kind::Scores.has(Kind::Others));
        let ids = |sort| m.sorted(sort).iter().map(|l| l.id).collect::<Vec<_>>();
        assert_eq!(ids(Sort::Newest), [4, 3, 2, 1]);
        assert_eq!(ids(Sort::Cheapest), [4, 2, 1, 3]);
        assert_eq!(ids(Sort::Dearest), [3, 1, 4, 2]);
    }

    #[test]
    fn a_crash_before_the_players_are_saved_changes_nothing_in_the_end() {
        let (mut m, mut anna, mut bob) = setup();
        let (old_anna, old_bob) = (anna.clone(), bob.clone());
        sells(&mut anna, &mut m, "iron", 16, 12).unwrap();
        buys(&mut bob, &mut m, 1, 12).unwrap();
        anna.does(&mut m, |m| m.collect(ANNA, 64).map(drop))
            .unwrap();
        // Their files are older than the market's.
        let (mut anna2, mut bob2) = (old_anna, old_bob);
        anna2.recovers(&m);
        bob2.recovers(&m);
        for (now, then) in [(&anna2, &anna), (&bob2, &bob)] {
            for id in ["iron", CAP] {
                assert_eq!(now.has(id), then.has(id));
            }
        }
        // Logging in again does nothing more.
        anna2.recovers(&m);
        assert_eq!(anna2.has(CAP), 12);
        assert!(m.missed(CLEO, None).is_empty());
    }

    #[test]
    fn trades_known_to_be_saved_are_forgotten() {
        let (mut m, mut anna, _) = setup();
        for _ in 0..3 {
            sells(&mut anna, &mut m, "iron", 1, 1).unwrap();
        }
        m.saved(ANNA, 2);
        assert_eq!(m.accounts[&ANNA].ops.len(), 1);
        assert_eq!(m.missed(ANNA, Some(2)).len(), 1);
        // A file older than that was put back by hand.
        assert!(m.missed(ANNA, Some(1)).is_empty());
        assert!(m.missed(ANNA, None).is_empty());
        m.saved(ANNA, 99);
        assert_eq!(m.accounts[&ANNA].saved, 3);
    }

    #[test]
    fn trades_waiting_to_be_saved_are_bounded() {
        let mut m = Market::default();
        for _ in 0..MAX_OPS / 2 {
            m.put((ANNA, "Anna"), stack("iron", 1), 1, &Config::default())
                .unwrap();
            m.withdraw(ANNA, m.last).unwrap();
        }
        let put = m.put((ANNA, "Anna"), stack("iron", 1), 1, &Config::default());
        assert_eq!(put, Err(Refusal::Busy));
        m.saved(ANNA, u64::MAX);
        assert!(
            m.put((ANNA, "Anna"), stack("iron", 1), 1, &Config::default())
                .is_ok()
        );
    }
}
