//! What the optional `police` mod does for the phone: the numbers only
//! those who know them call (the police, a brass band...). Without it, every
//! number that isn't a player's is unassigned.
use mod_api::ServerHost;

/// Who a number dialed reaches. A service comes first: its number is never
/// a player's, but if one ever had it, the service still answers.
#[derive(Debug, PartialEq)]
pub enum Route {
    /// A service, its name and what it says: Ok when it comes, Err with
    /// why not.
    Service(String, Result<String, String>),
    Player(u128),
    Nobody,
}

/// Where `number` goes, from what the service said (asked first) and
/// whose player number it is.
pub fn route(
    number: &str,
    service: Option<(String, Result<String, String>)>,
    owner: impl Fn(u16) -> Option<u128>,
) -> Route {
    if let Some((name, said)) = service {
        return Route::Service(name, said);
    }
    let player = number.parse().ok().filter(|_| number.len() == 4);
    match player.and_then(owner) {
        Some(who) => Route::Player(who),
        None => Route::Nobody,
    }
}

/// Whether `number` (four digits, `0042`) is a service's: never given to a
/// player.
#[cfg_attr(not(feature = "police"), allow(unused_variables))]
pub fn is_service_number(host: &dyn ServerHost, number: &str) -> bool {
    #[allow(unused_mut)]
    let mut service = false;
    mod_api::if_installed!(host, police, {
        service = police::is_service_number(number);
    });
    service
}

/// Who answers `number` dialed by `caller`, and what they say: Ok when
/// they come, Err with why not. None for a number nobody has.
#[cfg_attr(not(feature = "police"), allow(unused_variables))]
pub fn dial(
    host: &dyn ServerHost,
    caller: u128,
    number: &str,
) -> Option<(String, Result<String, String>)> {
    #[allow(unused_mut)]
    let mut answer = None;
    mod_api::if_installed!(host, police, {
        answer = police::dial(caller, number);
    });
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake service: 6139 is a brass band.
    fn band(number: &str) -> Option<(String, Result<String, String>)> {
        (number == "6139").then(|| ("Fanfare".to_owned(), Ok("Elle arrive".to_owned())))
    }

    #[test]
    fn services_answer_before_players() {
        // Even if a player had the band's number, the band answers.
        let everyone = |_: u16| Some(7);
        let band_route = Route::Service("Fanfare".into(), Ok("Elle arrive".into()));
        assert_eq!(route("6139", band("6139"), everyone), band_route);
        assert_eq!(route("0042", band("0042"), everyone), Route::Player(7));
        let only_42 = |n: u16| (n == 42).then_some(7);
        assert_eq!(route("0042", band("0042"), only_42), Route::Player(7));
        assert_eq!(route("0043", band("0043"), only_42), Route::Nobody);
        // Not four digits: never a player.
        assert_eq!(route("42", band("42"), everyone), Route::Nobody);
        // A service on 0000, zeros and all: it answers, not player 0.
        let happening =
            |n: &str| (n == "0000").then(|| ("Happening".to_owned(), Ok(String::new())));
        let only_0 = |n: u16| (n == 0).then_some(7);
        let answer = Route::Service("Happening".into(), Ok(String::new()));
        assert_eq!(route("0000", happening("0000"), only_0), answer);
        assert_eq!(route("000", happening("000"), only_0), Route::Nobody);
    }
}
