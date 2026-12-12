//! Simple Voice Chat's packets as the server writes and reads them.
//!
//! Compatibility version 20 is 2.6.x, 21 is 2.7 (a connection id apart from
//! the player's UUID, a nonce in the connection check, muted states). A
//! client asks with one version at a time and the server answers in it.
use crate::buf::{Reader, Result, Writer};
use crate::crypt::Crypt;

pub const COMPAT_26: i32 = 20;
pub const COMPAT_27: i32 = 21;

pub const MAGIC: u8 = 0xFF;
pub const MAX_PACKET: usize = 2048;
pub const MAX_OPUS: usize = 1275;

pub const REQUEST_SECRET: &str = "voicechat:request_secret";
pub const SECRET: &str = "voicechat:secret";
pub const STATES: &str = "voicechat:states";
pub const STATE: &str = "voicechat:state";
pub const REMOVE_STATE: &str = "voicechat:remove_state";
pub const UPDATE_STATE: &str = "voicechat:update_state";
pub const CLIENT_STATE: &str = "voicechat:client_state";

/// What `voicechat:secret` carries: everything the client needs to open
/// its UDP connection.
#[derive(Clone, Debug, PartialEq)]
pub struct Secret {
    pub compat: i32,
    pub key: [u8; 16],
    pub connection_id: u128,
    pub port: u16,
    pub player: u128,
    pub mtu: i32,
    pub distance: f64,
    pub keep_alive_ms: i32,
    pub voice_host: String,
}

impl Secret {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.raw(&self.key);
        if self.compat >= COMPAT_27 {
            w.uuid(self.connection_id);
        }
        w.i32(self.port.into())
            .uuid(self.player)
            .u8(0) // codec: VOIP
            .i32(self.mtu)
            .f64(self.distance)
            .i32(self.keep_alive_ms)
            .bool(false) // groups: not yet
            .utf(&self.voice_host)
            .bool(false); // recording
        w.finish()
    }

    /// The UUID the client puts in front of every UDP packet.
    pub fn header_id(&self) -> u128 {
        if self.compat >= COMPAT_27 {
            self.connection_id
        } else {
            self.player
        }
    }
}

pub fn parse_request_secret(data: &[u8]) -> Result<i32> {
    Reader::new(data).i32()
}

/// The muted and disabled flags a client reports about itself.
pub fn parse_client_state(channel: &str, data: &[u8]) -> Result<(bool, bool)> {
    let mut r = Reader::new(data);
    if channel == CLIENT_STATE {
        Ok((r.bool()?, r.bool()?))
    } else {
        Ok((false, r.bool()?))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerState {
    pub uuid: u128,
    pub name: String,
    pub muted: bool,
    pub disabled: bool,
    pub disconnected: bool,
}

impl PlayerState {
    fn write_to(&self, w: &mut Writer, compat: i32) {
        if compat >= COMPAT_27 {
            let mut flags = 0u8;
            if self.muted {
                flags |= 0b1;
            }
            if self.disabled {
                flags |= 0b100;
            }
            if self.disconnected {
                flags |= 0b1_0000;
            }
            w.u8(flags).uuid(self.uuid).utf(&self.name);
        } else {
            w.bool(self.disabled)
                .bool(self.disconnected)
                .uuid(self.uuid)
                .utf(&self.name)
                .bool(false); // no group
        }
    }

    pub fn write(&self, compat: i32) -> Vec<u8> {
        let mut w = Writer::new();
        self.write_to(&mut w, compat);
        w.finish()
    }
}

pub fn write_states(states: &[PlayerState], compat: i32) -> Vec<u8> {
    let mut w = Writer::new();
    w.i32(states.len() as i32);
    for state in states {
        state.write_to(&mut w, compat);
    }
    w.finish()
}

pub fn write_remove_state(uuid: u128) -> Vec<u8> {
    Writer::new().uuid(uuid).finish()
}

/// What a client sends over UDP, once opened with its secret.
#[derive(Clone, Debug, PartialEq)]
pub enum In {
    Mic {
        data: Vec<u8>,
        sequence: i64,
        whispering: bool,
    },
    /// 2.6 repeats the player and the secret inside; 2.7 sends nothing.
    Authenticate {
        player: u128,
        key: [u8; 16],
    },
    Authenticate27,
    /// 2.7 echoes the nonce of the authentication ack.
    ConnectionCheck {
        nonce: Option<[u8; 16]>,
    },
    KeepAlive,
    Ping,
}

/// What the server sends over UDP.
#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    /// A player's voice, heard where they are (`PlayerSoundPacket`).
    Sound {
        sender: u128,
        data: Vec<u8>,
        sequence: i64,
        distance: f32,
        whispering: bool,
    },
    /// A caller's voice, heard as if beside the player (`GroupSoundPacket`).
    CallSound {
        sender: u128,
        data: Vec<u8>,
        sequence: i64,
    },
    /// Music played at a place (`LocationSoundPacket`), from `source`: a
    /// channel of its own, apart from the player's voice.
    LocationSound {
        source: u128,
        at: [f64; 3],
        data: Vec<u8>,
        sequence: i64,
        distance: f32,
    },
    AuthenticateAck {
        nonce: Option<[u8; 16]>,
    },
    ConnectionCheckAck,
    KeepAlive,
}

/// The header of a client datagram: the connection it names, and the sealed
/// body still to open with that connection's key.
pub fn read_header(datagram: &[u8]) -> Result<(u128, &[u8])> {
    let mut r = Reader::new(datagram);
    if r.u8()? != MAGIC {
        return Err("not a voice chat packet");
    }
    let id = r.uuid()?;
    let sealed = r.byte_array(MAX_PACKET)?;
    Ok((id, sealed))
}

/// Ok(None) for a packet the server ignores.
pub fn read(crypt: &Crypt, sealed: &[u8]) -> Result<Option<In>> {
    let plain = crypt.decrypt(sealed).ok_or("not sealed with this secret")?;
    let mut r = Reader::new(&plain);
    let packet = match r.u8()? {
        0x1 => In::Mic {
            data: r.byte_array(MAX_OPUS)?.to_vec(),
            sequence: r.i64()?,
            whispering: r.bool()?,
        },
        0x5 if r.remaining() == 0 => In::Authenticate27,
        0x5 => In::Authenticate {
            player: r.uuid()?,
            key: r.bytes(16)?.try_into().expect("16 bytes"),
        },
        0x7 => In::Ping,
        0x8 => In::KeepAlive,
        0x9 => In::ConnectionCheck {
            nonce: if r.remaining() >= 16 {
                Some(r.bytes(16)?.try_into().expect("16 bytes"))
            } else {
                None
            },
        },
        _ => return Ok(None),
    };
    Ok(Some(packet))
}

pub fn write(crypt: &Crypt, packet: &Out) -> Vec<u8> {
    let mut body = Writer::new();
    match packet {
        Out::Sound {
            sender,
            data,
            sequence,
            distance,
            whispering,
        } => {
            body.u8(0x2)
                .uuid(*sender) // the channel: one per speaker
                .uuid(*sender)
                .byte_array(data)
                .i64(*sequence)
                .f32(*distance)
                .u8(u8::from(*whispering));
        }
        Out::CallSound {
            sender,
            data,
            sequence,
        } => {
            body.u8(0x3)
                .uuid(*sender) // the same channel as their voice nearby
                .uuid(*sender)
                .byte_array(data)
                .i64(*sequence)
                .u8(0);
        }
        Out::LocationSound {
            source,
            at,
            data,
            sequence,
            distance,
        } => {
            body.u8(0x4).uuid(*source).uuid(*source);
            for v in at {
                body.f64(*v);
            }
            body.byte_array(data).i64(*sequence).f32(*distance).u8(0);
        }
        Out::AuthenticateAck { nonce } => {
            body.u8(0x6);
            if let Some(nonce) = nonce {
                body.raw(nonce);
            }
        }
        Out::ConnectionCheckAck => {
            body.u8(0xA);
        }
        Out::KeepAlive => {
            body.u8(0x8);
        }
    }
    let sealed = crypt.encrypt(&body.finish());
    Writer::new().u8(MAGIC).byte_array(&sealed).finish()
}
