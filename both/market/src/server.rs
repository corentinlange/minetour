//! The server's half: who has the market open, what they ask, and what that
//! does to the market's file and their inventory.
//!
//! A trade is tried on copies first. Then, in one transaction, the inventory
//! is written, the player's mark (`DONE`) set to the trade's number, and the
//! market's file saved: if anything refuses, all of it is put back. The file
//! is on the disk before the inventory is, never the other way round, and
//! `recover` does again what a crash kept out of the inventory.
use crate::config::Config;
use crate::market::{self, CAP, Kind, Market, Op, Sale};
use crate::proto::{self, Ask, Body, Row, Slot, Tab, View};
use crate::slots::{Change, Lack, Slots};
use crate::store;
use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, Compound, Holder, HostTransaction,
    Identifier, ItemKey, ItemResource, ItemStack, LevelRef, PayloadBytes, PayloadId, PlayerRef,
    ServerHost, SoundSource, StackedResource, Tag, Text,
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// How far from where they opened it a player may go, in blocks.
const REACH: f64 = 8.0;
/// Trades of a player are at least this far apart, in ticks: each one waits
/// for the disk.
const TRADE_EVERY: u64 = 4;
/// How long after a login the player is told, in ticks: once the game shows.
const SETTLE: u64 = 60;
/// More sales than this are told as a number.
const TOLD: usize = 5;
const SLOTS: usize = 36;

/// The number of the player's last trade, in their own file beside their
/// inventory: the two are always saved together.
static DONE: AttachmentType<u64> = AttachmentType {
    namespace: "market",
    name: "done",
    default: || 0,
    codec: Some(AttachmentCodec {
        encode: |n| Ok([("seq".into(), Tag::Long(*n as i64))].into()),
        decode: |saved| match saved.get(&"seq".into()) {
            Some(Tag::Long(n)) => Ok(*n as u64),
            _ => Err(AttachmentError::Decode),
        },
    }),
    copy_on_death: true,
    sync: false,
};

/// Someone with the market open.
struct Visit {
    level: LevelRef,
    at: [f64; 3],
    tab: Tab,
    page: u16,
    rows: u8,
    /// The inventory last shown, and its number.
    held: Vec<(u32, ItemStack)>,
    view: u32,
    note: Option<(bool, String)>,
    /// Something to show them.
    stale: bool,
    /// The screen isn't open yet.
    new: bool,
    next_trade: u64,
}

#[derive(Default)]
pub struct Server {
    pub config: Config,
    file: PathBuf,
    /// None when its file can't be read: nothing is traded then.
    market: Option<Market>,
    cap: Option<ItemKey>,
    visits: HashMap<u128, Visit>,
    /// Who logged in, and when to see to them.
    arrivals: HashMap<u128, u64>,
    /// Those already told why their last trades wait.
    waiting: HashSet<u128>,
    /// Each player's last trade at the last two starts of a save.
    marks: HashMap<u128, [u64; 2]>,
    now: u64,
}

pub fn caps(n: impl Into<u64>) -> String {
    match n.into() {
        1 => "1 capsule".to_owned(),
        n => format!("{n} capsules"),
    }
}

fn stack_kind(stack: &ItemStack) -> (ItemStack, u32) {
    let mut kind = stack.clone();
    let _ = kind.set_count(1);
    (kind, stack.count())
}

fn slots_of(held: &[(u32, ItemStack)]) -> Slots<ItemStack> {
    let mut slots = vec![None; SLOTS];
    for (slot, stack) in held {
        slots[*slot as usize] = Some(stack_kind(stack));
    }
    Slots(slots)
}

/// The main inventory: neither the armour nor the off hand.
fn inventory(host: &dyn ServerHost, player: PlayerRef) -> Option<Vec<(u32, ItemStack)>> {
    let mut held = player.inventory_slots(host)?;
    held.retain(|(slot, _)| (*slot as usize) < SLOTS);
    Some(held)
}

/// `item` as the screen reads it.
fn shown(item: &Compound) -> Vec<u8> {
    let mut item = item.clone();
    item.retain(|key, _| !key.to_string_lossy().starts_with("horizon:"));
    Tag::Compound(item).to_network_bytes().unwrap_or_default()
}

fn tell(host: &mut dyn ServerHost, player: PlayerRef, line: Text) {
    if let Err(e) = player.tell(host, line) {
        log::warn!("market: a message was not sent: {e}");
    }
}

fn chime(host: &mut dyn ServerHost, player: PlayerRef) {
    let sound = "minecraft:entity.experience_orb.pickup";
    player.play_sound(host, sound, SoundSource::Players, 0.6, 1.0);
}

fn online(host: &dyn ServerHost, who: u128) -> Option<PlayerRef> {
    let players = host.players().server_players();
    players.into_iter().find(|p| p.uuid() == who)
}

/// "Vendu : 16 × Fer à Bob pour 12 capsules."
fn sold(host: &dyn ServerHost, start: &str, sale: &Sale) -> Text {
    let item = host.text_from_nbt(&sale.item).ok().flatten();
    let (buyer, price) = (&sale.buyer, caps(sale.price));
    Text::literal(format!("§e{start}§r : {} × ", sale.count))
        .append(item.unwrap_or_else(|| Text::literal("objet")))
        .append(Text::literal(format!(" à {buyer} pour {price}.")))
}

/// The name of `stack`, to keep with its sale.
fn name_tag(host: &dyn ServerHost, stack: &ItemStack) -> Tag {
    let name = host.hover_name_text(stack).ok();
    let tag = name.and_then(|name| host.text_to_nbt(&name).ok());
    // A name made by a command may be as long as a book.
    tag.filter(|tag| tag.to_network_bytes().is_ok_and(|b| b.len() < 1024))
        .unwrap_or_else(|| Tag::String(stack.item().id(host).as_str().into()))
}

impl Server {
    pub fn start(&mut self, host: &dyn ServerHost, dir: &Path) {
        *self = Server::default();
        self.config = Config::load(dir).unwrap_or_else(|e| {
            log::error!("market: {e}; using the defaults");
            Config::default()
        });
        self.cap = Identifier::parse(CAP)
            .ok()
            .and_then(|id| host.item_key(&id));
        if self.cap.is_none() {
            log::error!("market: no {CAP}: the market stays closed");
        }
        let Some(world) = host.world_dir() else {
            log::error!("market: no world folder: the market stays closed");
            return;
        };
        self.file = world.join(store::FILE);
        match store::load(&self.file) {
            Ok(market) => {
                log::info!("market: {} listings", market.listings.len());
                self.market = Some(market);
            }
            Err(e) => log::error!(
                "market: {}: {e}. The market stays closed and the file untouched: \
                 put a good copy back and restart",
                self.file.display()
            ),
        }
    }

    pub fn stop(&mut self) {
        *self = Server::default();
    }

    // ---- Saves of the world ----

    /// Players are saved now, but told to be so later, maybe during the next
    /// save: only the trades before the save before this one are sure to be
    /// in the file `player_saved` hears of.
    pub fn world_saving(&mut self) {
        let Some(market) = &self.market else {
            return;
        };
        for (who, account) in &market.accounts {
            let marks = self.marks.entry(*who).or_default();
            *marks = [marks[1], account.last];
        }
    }

    /// `who`'s file was written. The market's follows at its next trade.
    pub fn player_saved(&mut self, who: u128) {
        if let (Some(market), Some([sure, _])) = (&mut self.market, self.marks.get(&who)) {
            market.saved(who, *sure);
        }
    }

    // ---- Players come and go ----

    pub fn joined(&mut self, who: u128) {
        self.arrivals.insert(who, self.now + SETTLE);
    }

    pub fn left(&mut self, who: u128) {
        self.arrivals.remove(&who);
        self.waiting.remove(&who);
        self.visits.remove(&who);
    }

    /// Opens the market's screen for `player`.
    pub fn open(&mut self, host: &mut dyn ServerHost, player: PlayerRef) -> bool {
        let who = player.uuid();
        let closed = if self.market.is_none() || self.cap.is_none() {
            Some("Le marché est fermé pour le moment.")
        } else if self.arrivals.contains_key(&who) {
            Some("Un instant, on cherche ton dossier...")
        } else {
            None
        };
        if let Some(line) = closed {
            tell(host, player, Text::literal(line));
            return false;
        }
        let (Some(level), Some(at)) = (player.level(&*host), player.entity().position(&*host))
        else {
            return false;
        };
        if !present(&*host, player) {
            return false;
        }
        let visit = Visit {
            level,
            at,
            tab: Tab::Buy(Default::default(), Default::default()),
            page: 0,
            rows: 6,
            held: Vec::new(),
            view: 0,
            note: None,
            stale: true,
            new: true,
            next_trade: 0,
        };
        self.visits.insert(who, visit);
        self.show(host, player);
        true
    }

    pub fn tick(&mut self, host: &mut dyn ServerHost) {
        self.now += 1;
        if self.now.is_multiple_of(10) {
            self.see_to_arrivals(host);
        }
        let look = self.now.is_multiple_of(5);
        for who in self.visits.keys().copied().collect::<Vec<_>>() {
            let player = online(&*host, who);
            let Some(player) = player.filter(|p| self.is_here(&*host, *p)) else {
                self.visits.remove(&who);
                if let Some(player) = player {
                    send(host, player, &self.view(who, 0, Body::Over));
                }
                continue;
            };
            let Some(visit) = self.visits.get_mut(&who) else {
                continue;
            };
            if look && !visit.stale {
                visit.stale = inventory(&*host, player).is_some_and(|held| held != visit.held);
            }
            if visit.stale {
                self.show(host, player);
            }
        }
    }

    /// Alive, and still where the visit began.
    fn is_here(&self, host: &dyn ServerHost, player: PlayerRef) -> bool {
        let Some(visit) = self.visits.get(&player.uuid()) else {
            return false;
        };
        let near = |at: [f64; 3]| {
            let square: f64 = (0..3).map(|i| (at[i] - visit.at[i]).powi(2)).sum();
            square <= REACH * REACH
        };
        present(host, player)
            && player.level(host) == Some(visit.level)
            && player.entity().position(host).is_some_and(near)
    }

    // ---- What they see ----

    fn view(&self, who: u128, caps: u32, body: Body) -> View {
        let market = self.market.as_ref();
        let visit = self.visits.get(&who);
        View {
            open: visit.is_some_and(|v| v.new),
            caps,
            owed: market.map_or(0, |m| m.owed(who)).min(u32::MAX.into()) as u32,
            selling: market.map_or(0, |m| m.of(who).count()) as u16,
            most: self.config.max_listings as u16,
            max_price: self.config.max_price,
            note: visit.and_then(|v| v.note.clone()),
            body,
        }
    }

    fn show(&mut self, host: &mut dyn ServerHost, player: PlayerRef) {
        let who = player.uuid();
        let Some(held) = inventory(&*host, player) else {
            return;
        };
        let (Some(market), Some(visit)) = (&self.market, self.visits.get_mut(&who)) else {
            return;
        };
        let body = match visit.tab {
            Tab::Sell => {
                visit.view += 1;
                Body::Inventory {
                    view: visit.view,
                    slots: held
                        .iter()
                        .map(|(slot, stack)| slot_row(&*host, *slot, stack))
                        .collect(),
                }
            }
            tab => {
                let listings: Vec<_> = match tab {
                    // Those of a mod that is gone wait, unseen, for its return.
                    Tab::Buy(kind, sort) => market
                        .sorted(sort)
                        .into_iter()
                        .filter(|l| kind_of(host, &l.item).is_some_and(|k| kind.has(k)))
                        .collect(),
                    _ => market.of(who).collect(),
                };
                let rows = usize::from(visit.rows);
                let pages = listings.len().div_ceil(rows).max(1);
                visit.page = visit.page.min(pages as u16 - 1);
                let first = usize::from(visit.page) * rows;
                let page = listings.into_iter().skip(first).take(rows);
                Body::Rows {
                    tab,
                    page: visit.page,
                    pages: pages as u16,
                    rows: page
                        .map(|l| Row {
                            id: l.id,
                            price: l.price,
                            seller: l.name.clone(),
                            own: l.seller == who,
                            item: shown(&l.item),
                        })
                        .collect(),
                }
            }
        };
        let is_cap = |s: &ItemStack| Some(s.item()) == self.cap;
        let caps = slots_of(&held).count(is_cap);
        visit.held = held;
        let view = self.view(who, caps, body);
        send(host, player, &view);
        if let Some(visit) = self.visits.get_mut(&who) {
            visit.note = None;
            visit.stale = false;
            visit.new = false;
        }
    }

    // ---- What they ask ----

    pub fn asked(&mut self, host: &mut dyn ServerHost, player: PlayerRef, ask: Ask) {
        let who = player.uuid();
        // `tick` ends the visit of someone gone away, and tells them.
        if !self.is_here(&*host, player) {
            return;
        }
        let Some(visit) = self.visits.get_mut(&who) else {
            return;
        };
        visit.stale = true;
        let done = match ask {
            Ask::Close => {
                self.visits.remove(&who);
                return;
            }
            Ask::Show { tab, page, rows } => {
                (visit.tab, visit.page, visit.rows) = (tab, page, rows);
                return;
            }
            _ if self.now < visit.next_trade => Err("Un instant...".to_owned()),
            // Creative makes and unmakes items on its own side: caps from
            // nowhere would buy real things.
            _ if player.has_infinite_materials(&*host) != Some(false) => {
                Err("Pas de commerce en mode créatif.".to_owned())
            }
            _ => {
                visit.next_trade = self.now + TRADE_EVERY;
                self.trade(host, player, ask)
            }
        };
        // Everyone looking sees what changed.
        if done.is_ok() {
            for visit in self.visits.values_mut() {
                visit.stale = true;
            }
        }
        if let Some(visit) = self.visits.get_mut(&who) {
            visit.note = Some(match done {
                Ok(line) => (true, line),
                Err(line) => (false, line),
            });
        }
    }

    /// Does the trade asked for, whole, or says why not.
    fn trade(
        &mut self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        ask: Ask,
    ) -> Result<String, String> {
        let who = player.uuid();
        let name = player.name(&*host).unwrap_or_default();
        let held = inventory(&*host, player).ok_or("Ton inventaire n'est pas lisible.")?;
        let before = slots_of(&held);
        let mut next = self.market.clone().ok_or("Le marché est fermé.")?;
        let refused = |r: market::Refusal| r.said().to_owned();
        match ask {
            Ask::Buy { id, price } => {
                let listing = next.listings.get(&id).cloned();
                let listing = listing.ok_or_else(|| refused(market::Refusal::Gone))?;
                let stack = ItemStack::from_saved_nbt(&*host, &listing.item)
                    .ok_or("Cet objet n'existe plus ici pour l'instant.")?;
                let seller = online(&*host, listing.seller);
                let item = name_tag(&*host, &stack);
                next.buy((who, &name), id, price, item.clone(), seller.is_some())
                    .map_err(refused)?;
                let after = self.after(host, &next, who, &before)?;
                self.commit(host, player, next, &before, &after)?;
                if let Some(seller) = seller {
                    let sale = Sale {
                        count: stack.count(),
                        item,
                        buyer: name,
                        price,
                    };
                    let line = sold(&*host, "Vendu", &sale)
                        .append(Text::literal(" À retirer au kiosque, chez Mireille."));
                    tell(host, seller, line);
                    chime(host, seller);
                }
                Ok(format!("Acheté pour {}.", caps(price)))
            }
            Ask::Put {
                view,
                slot,
                count,
                price,
            } => {
                let (slot, count) = (u32::from(slot), u32::from(count));
                let in_slot =
                    |held: &[(u32, ItemStack)]| held.iter().find(|(s, _)| *s == slot).cloned();
                let visit = self.visits.get(&who).filter(|v| v.view == view);
                let (_, mut stack) = visit
                    .and_then(|v| in_slot(&v.held))
                    .filter(|seen| in_slot(&held).as_ref() == Some(seen))
                    .ok_or("Ton inventaire a changé : choisis de nouveau.")?;
                let mut after = before.clone();
                if !after.take_at(slot as usize, count) || stack.set_count(count).is_err() {
                    return Err("Tu n'en as pas autant.".into());
                }
                let item = stack
                    .to_saved_nbt(&*host)
                    .ok_or("Cet objet ne peut pas être vendu.")?;
                // What the file will give back is what goes in it.
                if ItemStack::from_saved_nbt(&*host, &item).as_ref() != Some(&stack) {
                    return Err("Cet objet ne peut pas être vendu.".into());
                }
                next.put((who, &name), item, price, &self.config)
                    .map_err(refused)?;
                self.commit(host, player, next, &before, &after)?;
                Ok(format!("Mis en vente pour {}.", caps(price)))
            }
            Ask::Withdraw(id) => {
                next.withdraw(who, id).map_err(refused)?;
                let after = self.after(host, &next, who, &before)?;
                self.commit(host, player, next, &before, &after)?;
                Ok("Vente retirée, l'objet est dans ton inventaire.".into())
            }
            Ask::Collect => {
                let cap = self.cap.and_then(|cap| ItemStack::new(cap, 1));
                let cap = cap.ok_or("Le marché est fermé.")?;
                let room = before.room(&cap, most(host, &cap));
                if room == 0 && next.owed(who) > 0 {
                    return Err("Ton inventaire est plein : fais de la place.".into());
                }
                let n = next.collect(who, room).map_err(refused)?;
                let left = next.owed(who);
                let after = self.after(host, &next, who, &before)?;
                self.commit(host, player, next, &before, &after)?;
                Ok(match left {
                    0 => format!("{} dans ta poche.", caps(n)),
                    _ => format!("{} dans ta poche, {} t'attendent encore.", caps(n), left),
                })
            }
            Ask::Close | Ask::Show { .. } => Err(String::new()),
        }
    }

    /// `before`, once `who`'s last trade in `next` is done to it.
    fn after(
        &self,
        host: &mut dyn ServerHost,
        next: &Market,
        who: u128,
        before: &Slots<ItemStack>,
    ) -> Result<Slots<ItemStack>, String> {
        let op = next.last_op(who).ok_or("Rien à faire.")?;
        let change = change(host, &op)
            .ok_or("Cet objet n'existe plus ici pour l'instant : il est gardé.")?;
        let is_cap = |s: &ItemStack| Some(s.item()) == self.cap;
        before.trade(&change, is_cap).map_err(|lack| {
            match lack {
                Lack::Caps => "Tu n'as pas assez de capsules.",
                Lack::Item => "Tu n'as plus cet objet.",
                Lack::Room => "Ton inventaire est plein : fais de la place.",
            }
            .into()
        })
    }

    /// Makes the trade real: `next` in the file and `after` in the inventory,
    /// or neither.
    fn commit(
        &mut self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        next: Market,
        before: &Slots<ItemStack>,
        after: &Slots<ItemStack>,
    ) -> Result<(), String> {
        let who = player.uuid();
        let seq = next.last_op(who).map_or(0, |op| op.seq);
        let done = DONE
            .get_existing(host, Holder::Player(who))
            .map_err(|e| format!("Dossier illisible : {e:?}"))?;
        let file = &self.file;
        let written = host.transaction(|host, _| {
            write(host, player, before, after)?;
            DONE.set(host, Holder::Player(who), seq)
                .map_err(|e| format!("{e:?}"))?;
            store::save(file, &next)
        });
        if let Err(e) = written {
            let name = player.name(&*host).unwrap_or_default();
            log::error!("market: a trade of {name} was undone: {e}");
            let _ = match done {
                Some(seq) => DONE.set(host, Holder::Player(who), seq),
                None => DONE.remove(host, Holder::Player(who)).map(drop),
            };
            return Err("L'échange n'a pas pu se faire, rien n'a bougé.".into());
        }
        self.market = Some(next);
        Ok(())
    }

    // ---- After a login ----

    fn see_to_arrivals(&mut self, host: &mut dyn ServerHost) {
        let now = self.now;
        let due = self.arrivals.iter().filter(|(_, at)| **at <= now);
        for who in due.map(|(who, _)| *who).collect::<Vec<_>>() {
            let Some(player) = online(&*host, who) else {
                self.arrivals.remove(&who);
                continue;
            };
            // Dead or without room: later.
            if self.market.is_some() && !self.recover(host, player) {
                self.arrivals.insert(who, now + SETTLE);
                continue;
            }
            self.arrivals.remove(&who);
            self.greet(host, player);
        }
    }

    /// Does again the trades a crash kept out of `player`'s file. False when
    /// some are left to do.
    fn recover(&mut self, host: &mut dyn ServerHost, player: PlayerRef) -> bool {
        let who = player.uuid();
        let Some(market) = &mut self.market else {
            return true;
        };
        let done = match DONE.get_existing(host, Holder::Player(who)) {
            Ok(done) => done,
            Err(e) => {
                if self.waiting.insert(who) {
                    log::error!("market: {who:032x}'s last trade can't be read: {e:?}");
                }
                return false;
            }
        };
        let missed = market.missed(who, done);
        let last = market.accounts.get(&who).map_or(0, |a| a.last);
        if missed.is_empty() {
            // A file put back by hand, theirs or the market's: they start
            // again from here.
            if done.unwrap_or(0) != last {
                return DONE.set(host, Holder::Player(who), last).is_ok();
            }
            market.saved(who, done.unwrap_or(0));
            return true;
        }
        for op in missed {
            if player.entity().is_alive(&*host) != Some(true) {
                return false;
            }
            let name = player.name(&*host).unwrap_or_default();
            let Some(change) = change(host, &op) else {
                if self.waiting.insert(who) {
                    log::error!("market: trade {} of {name} waits for its item", op.seq);
                }
                return false;
            };
            let Some(before) = inventory(&*host, player).map(|held| slots_of(&held)) else {
                return false;
            };
            let is_cap = |s: &ItemStack| Some(s.item()) == self.cap;
            let Ok(after) = before.after(&change, is_cap) else {
                if self.waiting.insert(who) {
                    let line = "Un échange au marché attend de la place dans ton inventaire.";
                    tell(host, player, Text::literal(line));
                }
                return false;
            };
            if let Some(lack) = after.lack {
                log::warn!(
                    "market: trade {} of {name}, done again: {lack:?} missing",
                    op.seq
                );
            }
            let written = host.transaction(|host, _| {
                write(host, player, &before, &after.slots)?;
                DONE.set(host, Holder::Player(who), op.seq)
                    .map_err(|e| format!("{e:?}"))
            });
            if let Err(e) = written {
                if self.waiting.insert(who) {
                    log::error!("market: trade {} of {name}, not done again: {e}", op.seq);
                }
                return false;
            }
            log::info!("market: trade {} of {name} done again", op.seq);
        }
        true
    }

    /// What sold while they were away, and what waits for them.
    fn greet(&mut self, host: &mut dyn ServerHost, player: PlayerRef) {
        let who = player.uuid();
        let Some(market) = &mut self.market else {
            return;
        };
        let owed = market.owed(who);
        let sales = market.announce(who);
        if !sales.is_empty()
            && let Err(e) = store::save(&self.file, market)
        {
            log::error!("market: {e}");
        }
        if owed == 0 && sales.is_empty() {
            return;
        }
        if sales.len() > TOLD {
            let line = format!(
                "§e{} de tes ventes§r sont parties en ton absence.",
                sales.len()
            );
            tell(host, player, Text::literal(line));
        } else {
            for sale in &sales {
                let line = sold(&*host, "Vendu en ton absence", sale);
                tell(host, player, line);
            }
        }
        if owed > 0 {
            let line = format!(
                "Tu as §e{}§r à retirer au kiosque, chez Mireille.",
                caps(owed)
            );
            tell(host, player, Text::literal(line));
        }
        if !sales.is_empty() {
            chime(host, player);
        }
    }
}

/// In the world to trade: neither dead nor watching.
fn present(host: &dyn ServerHost, player: PlayerRef) -> bool {
    player.is_spectator(host) == Some(false) && player.entity().is_alive(host) == Some(true)
}

/// None when the item isn't in the game any more.
fn kind_of(host: &mut dyn ServerHost, item: &Compound) -> Option<Kind> {
    let stack = ItemStack::from_saved_nbt(&*host, item)?;
    Some(Kind::of(&market::id_of(item), most(host, &stack) == 1))
}

/// How many of `stack` a slot takes.
fn most(host: &mut dyn ServerHost, stack: &ItemStack) -> u32 {
    ItemResource::of(stack).limit(host, 99).max(1)
}

/// `op` with the game's stacks; None when an item isn't in the game any more.
fn change(host: &mut dyn ServerHost, op: &Op) -> Option<Change<ItemStack>> {
    let read = |host: &dyn ServerHost, item: &Compound| {
        ItemStack::from_saved_nbt(host, item).map(|stack| stack_kind(&stack))
    };
    let out = match &op.out {
        Some(item) => Some(read(&*host, item)?),
        None => None,
    };
    let into = match &op.into {
        Some(item) => {
            let (kind, n) = read(&*host, item)?;
            let most = most(host, &kind);
            Some((kind, n, most))
        }
        None => None,
    };
    let caps = op.caps;
    Some(Change { caps, out, into })
}

/// Writes the slots that changed.
fn write(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    before: &Slots<ItemStack>,
    after: &Slots<ItemStack>,
) -> Result<(), String> {
    for (slot, (old, new)) in before.0.iter().zip(&after.0).enumerate() {
        if old == new {
            continue;
        }
        let stack = new.as_ref().map(|(kind, n)| {
            let mut stack = kind.clone();
            stack.set_count(*n).map(|()| stack)
        });
        let stack = stack.transpose().map_err(|e| e.to_string())?;
        player
            .set_inventory_slot(host, slot as u32, stack)
            .map_err(|e| format!("slot {slot}: {e:?}"))?;
    }
    Ok(())
}

fn slot_row(host: &dyn ServerHost, slot: u32, stack: &ItemStack) -> Slot {
    let item = stack.to_nbt(host).unwrap_or_default();
    let light = market::weight(&item) < market::MAX_ITEM - 1024;
    let bare = |mut item: Compound| {
        item.remove(&"components".into());
        item
    };
    Slot {
        slot: slot as u8,
        sells: light && !market::has_caps(&item),
        item: shown(&if light { item } else { bare(item) }),
    }
}

fn send(host: &mut dyn ServerHost, player: PlayerRef, view: &View) {
    let bytes = PayloadBytes(proto::write_view(view));
    let sent = host.send_payload_to_players(&[player], &PayloadId(proto::VIEW.into()), bytes);
    for e in sent.into_iter().filter_map(Result::err) {
        log::warn!("market: a page was not sent: {e:?}");
    }
}
