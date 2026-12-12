//! The Voice Chat client's protocol code: `buf.rs`, `crypt.rs` and
//! `proto.rs` from github.com/JKearnsl/voice-chat (MIT) at eb390a8, with
//! `crate::` paths made `super::` and nothing else changed. Refresh them
//! when the client changes its protocol.
pub mod buf;
pub mod crypt;
pub mod proto;

pub mod opus {
    pub const APPLICATION_VOIP: i32 = 2048;
    pub const APPLICATION_AUDIO: i32 = 2049;
    pub const APPLICATION_RESTRICTED_LOWDELAY: i32 = 2051;
}
