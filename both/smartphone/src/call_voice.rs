//! Where a call's voice is switched on and off, on the server: the voice
//! server (an optional dependency) lets the two players hear each other
//! wherever they are. Without it, calls ring and connect, silently.
use mod_api::ServerHost;

/// `a` and `b` picked up: they hear each other.
pub fn started(host: &dyn ServerHost, a: u128, b: u128) {
    log::info!("smartphone: call between {a:032x} and {b:032x}");
    mod_api::if_installed!(host, voice_server, {
        if !voice_server::calls::start(a, b) {
            log::warn!("smartphone: the voice server refused a call: one of them is in another");
        }
    });
}

/// Their call ended.
pub fn ended(host: &dyn ServerHost, a: u128) {
    log::info!("smartphone: call of {a:032x} ended");
    mod_api::if_installed!(host, voice_server, {
        voice_server::calls::end(a);
    });
}
