//! What the barmen and the cashiers of the supérettes sell, for bottle
//! caps. The items are the bar and instruments mods', by name: without
//! those mods the offers aren't there.
use crate::plan::Kind;
use mod_api::{Identifier, ItemCost, ItemStack, MerchantOffer, MerchantRef, ServerHost};

const CAP: &str = "instruments:bottle_cap";
/// Sixty-four caps, for what costs more than two stacks.
const BAG: &str = "bar:cap_bag";
/// How many times a day each offer can be taken.
const TIMES: i32 = 64;

/// What is asked, one stack or two, and what is given.
pub struct Offer {
    price: &'static [(u32, &'static str)],
    sells: (u32, &'static str),
}

const fn offer(price: &'static [(u32, &'static str)], count: u32, item: &'static str) -> Offer {
    Offer {
        price,
        sells: (count, item),
    }
}

const BAR: &[Offer] = &[
    offer(&[(4, CAP)], 1, "bar:pint"),
    offer(&[(4, CAP)], 1, "bar:kombucha"),
    offer(&[(3, CAP)], 1, "instruments:beer"),
    offer(&[(1, CAP)], 1, "bar:schmeg"),
    offer(&[(16, CAP)], 1, "bar:schmeg_pack"),
];

/// Never under a cap a beer: each one gives its cap back.
const SUPERETTE: &[Offer] = &[
    offer(&[(3, CAP)], 1, "instruments:beer"),
    offer(&[(16, CAP)], 1, "bar:pack_6"),
    offer(&[(30, CAP)], 1, "bar:pack_12"),
    offer(&[(56, CAP)], 1, "bar:pack_24"),
    offer(&[(64, CAP), (44, CAP)], 1, "bar:pack_48"),
    offer(&[(4, BAG), (32, CAP)], 1, "bar:pack_144"),
    offer(&[(64, CAP)], 1, BAG),
];

/// What is sold in a building of this kind.
pub fn goods(kind: Kind) -> Option<&'static [Offer]> {
    match kind {
        Kind::Bar => Some(BAR),
        Kind::Superette => Some(SUPERETTE),
        _ => None,
    }
}

fn stack(host: &dyn ServerHost, (count, item): (u32, &str)) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(item).ok()?)?;
    ItemStack::new(key, count)
}

/// Fresh offers, those whose items exist here.
pub fn stock(host: &mut dyn ServerHost, merchant: MerchantRef, goods: &[Offer]) {
    let old = merchant.offers(&*host).map_or(0, |o| o.len());
    for index in (0..old as u32).rev() {
        merchant.remove_offer(host, index);
    }
    for o in goods {
        let price: Option<Vec<ItemStack>> = o.price.iter().map(|p| stack(&*host, *p)).collect();
        let (Some(price), Some(sells)) = (price, stack(&*host, o.sells)) else {
            continue;
        };
        let mut price = price.into_iter().map(ItemCost::new);
        let Some(first) = price.next() else {
            continue;
        };
        let mut offer = MerchantOffer::new(first, price.next(), sells, TIMES, 0, 0.0);
        offer.reward_exp = false;
        if let Err(e) = merchant.add_offer(host, offer) {
            log::warn!("villages: can't sell {}: {e:?}", o.sells.1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps(offer: &Offer) -> u32 {
        let worth = |item: &str| if item == BAG { 64 } else { 1 };
        offer.price.iter().map(|(n, item)| n * worth(item)).sum()
    }

    #[test]
    fn a_bigger_pack_costs_more_and_less_a_beer() {
        let packs: Vec<(u32, u32)> = SUPERETTE
            .iter()
            .filter_map(|o| {
                let size = match o.sells.1 {
                    "instruments:beer" => 1,
                    item => item.strip_prefix("bar:pack_")?.parse().ok()?,
                };
                Some((size, caps(o)))
            })
            .collect();
        assert_eq!(packs.len(), 6);
        for pair in packs.windows(2) {
            let [(a, price_a), (b, price_b)] = [pair[0], pair[1]];
            assert!(a < b && price_a < price_b, "{pair:?}");
            assert!(price_b * a < price_a * b, "{pair:?}: dearer by the beer");
        }
        // A beer gives its cap back: no pack may pay for itself.
        assert!(packs.iter().all(|(size, price)| price > size));
    }

    #[test]
    fn prices_fit_in_a_shop() {
        for o in BAR.iter().chain(SUPERETTE) {
            assert!((1..=2).contains(&o.price.len()));
            assert!(o.price.iter().all(|(n, _)| (1..=64).contains(n)));
        }
        assert!(goods(Kind::Bakery).is_none() && goods(Kind::Shop).is_none());
    }
}
