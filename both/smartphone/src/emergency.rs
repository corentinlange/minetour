//! What the optional `police` mod does for the phone: its number, and a
//! patrol sent to whoever dials it. Without it, the number is just
//! unassigned.
use mod_api::ServerHost;

/// The police's number, when the server has the mod.
pub fn number(host: &dyn ServerHost) -> Option<String> {
    #[allow(unused_mut)]
    let mut number = None;
    mod_api::if_installed!(host, police, {
        number = Some(with::number());
    });
    number
}

/// Sends a patrol to `caller`. Err with a sentence to show them.
#[cfg_attr(not(feature = "police"), allow(unused_variables))]
pub fn dispatch(host: &dyn ServerHost, caller: u128) -> Result<(), String> {
    #[allow(unused_mut)]
    let mut result = Err("Numéro non attribué".to_owned());
    mod_api::if_installed!(host, police, {
        result = with::dispatch(caller);
    });
    result
}

#[cfg(feature = "police")]
mod with {
    pub fn number() -> String {
        police::number()
    }

    pub fn dispatch(caller: u128) -> Result<(), String> {
        police::dispatch(caller)
    }
}
