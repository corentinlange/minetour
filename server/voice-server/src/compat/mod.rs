//! The server against the Voice Chat client's own protocol code.

// Only part of the client is exercised here.
#![allow(dead_code)]

mod client;

use crate::hub::{Hub, Place};
use crate::proto as server;
use crate::sound::Source;
use client::proto::{self, In, Link, Out, Secret, SoundKind};
use mod_api::DimensionKey;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

const ALEX: u128 = 0xA1;
const STEVE: u128 = 0x5E;

fn addr(port: u16) -> SocketAddr {
    SocketAddr::from(([192, 168, 0, 9], port))
}

fn at(x: f64, dimension: DimensionKey) -> Option<Place> {
    Some(Place {
        dimension,
        pos: [x, 64.0, 0.0],
    })
}

/// A client that asked in `compat` and parsed the secret the server wrote.
fn join(hub: &mut Hub, uuid: u128, name: &str, compat: i32) -> Link {
    let secret = hub.open(uuid, name, compat);
    Link::new(Secret::parse(&secret.write()).unwrap())
}

/// The client's handshake, as its network thread runs it.
fn connect(hub: &mut Hub, link: &Link, from: SocketAddr) {
    let now = Instant::now();
    let replies = hub.receive(&link.write(&Out::Authenticate), from, now);
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].0, from);
    let Some(In::AuthenticateAck { nonce }) = link.read(&replies[0].1).unwrap() else {
        panic!("no authentication ack");
    };
    assert_eq!(nonce.is_some(), link.secret.compat == proto::COMPAT_27);
    *link.nonce.lock().unwrap() = nonce;
    let replies = hub.receive(&link.write(&Out::ConnectionCheck), from, now);
    assert_eq!(
        link.read(&replies[0].1).unwrap(),
        Some(In::ConnectionCheckAck)
    );
}

fn speak(
    hub: &mut Hub,
    link: &Link,
    from: SocketAddr,
    whispering: bool,
) -> Vec<(SocketAddr, Vec<u8>)> {
    let mic = Out::Mic {
        data: vec![1, 2, 3],
        sequence: 9,
        whispering,
    };
    hub.receive(&link.write(&mic), from, Instant::now())
}

#[test]
fn the_client_reads_secrets_of_both_versions() {
    let mut hub = Hub::default();
    for compat in [proto::COMPAT_26, proto::COMPAT_27] {
        let written = hub.open(ALEX, "Alex", compat);
        let read = Secret::parse(&written.write()).unwrap();
        assert_eq!(read.compat, compat);
        assert_eq!(read.key, written.key);
        assert_eq!(read.player, ALEX);
        assert_eq!(read.port, 24454);
        assert_eq!(read.distance, 48.0);
        assert_eq!(read.header_id(), written.header_id());
        assert_eq!(
            read.voice_address("203.0.113.7"),
            ("203.0.113.7".into(), 24454)
        );
    }
}

#[test]
fn the_client_reads_states_of_both_versions() {
    let mut hub = Hub::default();
    hub.open(ALEX, "Alex", proto::COMPAT_27);
    hub.set_flags(ALEX, true, false);
    for compat in [proto::COMPAT_26, proto::COMPAT_27] {
        let states =
            proto::PlayerState::parse_all(&server::write_states(&hub.states(), compat), compat)
                .unwrap();
        assert_eq!(states.len(), 1);
        let alex = &states[0];
        assert_eq!((alex.uuid, alex.name.as_str()), (ALEX, "Alex"));
        assert!(alex.disconnected && !alex.disabled && alex.group.is_none());
        assert_eq!(alex.muted, compat == proto::COMPAT_27);
        let one = proto::PlayerState::parse(&hub.states()[0].write(compat), compat).unwrap();
        assert_eq!(&one, alex);
    }
    assert_eq!(
        proto::parse_uuid(&server::write_remove_state(ALEX)).unwrap(),
        ALEX
    );
}

#[test]
fn the_server_reads_what_the_client_reports() {
    let (channel, data) = proto::update_state(proto::COMPAT_26, true, true);
    assert_eq!(
        server::parse_client_state(channel, &data).unwrap(),
        (false, true)
    );
    let (channel, data) = proto::update_state(proto::COMPAT_27, true, false);
    assert_eq!(
        server::parse_client_state(channel, &data).unwrap(),
        (true, false)
    );
    let (_, data) = proto::request_secret(proto::COMPAT_27);
    assert_eq!(
        server::parse_request_secret(&data).unwrap(),
        proto::COMPAT_27
    );
}

#[test]
fn players_close_by_hear_each_other_in_either_version() {
    for (a, b) in [
        (proto::COMPAT_26, proto::COMPAT_27),
        (proto::COMPAT_27, proto::COMPAT_26),
    ] {
        let mut hub = Hub::default();
        let alex = join(&mut hub, ALEX, "Alex", a);
        let steve = join(&mut hub, STEVE, "Steve", b);
        hub.set_place(ALEX, at(0.0, DimensionKey::OVERWORLD));
        hub.set_place(STEVE, at(30.0, DimensionKey::OVERWORLD));
        connect(&mut hub, &alex, addr(1));
        connect(&mut hub, &steve, addr(2));
        let updates = hub.take_updates();
        assert!(updates.states.iter().all(|s| !s.disconnected));

        let heard = speak(&mut hub, &alex, addr(1), false);
        assert_eq!(heard.len(), 1);
        assert_eq!(heard[0].0, addr(2));
        let Some(In::Sound(sound)) = steve.read(&heard[0].1).unwrap() else {
            panic!("no sound");
        };
        assert_eq!(
            (sound.channel, sound.sender, sound.sequence),
            (ALEX, ALEX, 9)
        );
        assert_eq!(sound.data, [1, 2, 3]);
        assert_eq!(
            sound.kind,
            SoundKind::Entity {
                distance: 48.0,
                whispering: false
            }
        );
    }
}

#[test]
fn voices_stop_at_their_range_and_at_dimensions() {
    let mut hub = Hub::default();
    let alex = join(&mut hub, ALEX, "Alex", proto::COMPAT_27);
    let steve = join(&mut hub, STEVE, "Steve", proto::COMPAT_27);
    connect(&mut hub, &alex, addr(1));
    connect(&mut hub, &steve, addr(2));
    hub.set_place(ALEX, at(0.0, DimensionKey::OVERWORLD));

    hub.set_place(STEVE, at(30.0, DimensionKey::OVERWORLD));
    assert!(
        speak(&mut hub, &alex, addr(1), true).is_empty(),
        "a whisper carries 24 blocks"
    );
    hub.set_place(STEVE, at(20.0, DimensionKey::OVERWORLD));
    let heard = speak(&mut hub, &alex, addr(1), true);
    let Some(In::Sound(sound)) = steve.read(&heard[0].1).unwrap() else {
        panic!("no sound");
    };
    assert_eq!(
        sound.kind,
        SoundKind::Entity {
            distance: 24.0,
            whispering: true
        }
    );
    hub.set_place(STEVE, at(60.0, DimensionKey::OVERWORLD));
    assert!(speak(&mut hub, &alex, addr(1), false).is_empty());
    hub.set_place(STEVE, at(0.0, DimensionKey::NETHER));
    assert!(speak(&mut hub, &alex, addr(1), false).is_empty());
    hub.set_place(STEVE, at(0.0, DimensionKey::OVERWORLD));
    hub.set_flags(STEVE, false, true);
    assert!(
        speak(&mut hub, &alex, addr(1), false).is_empty(),
        "voice chat turned off"
    );
}

#[test]
fn strangers_and_other_addresses_are_ignored() {
    let mut hub = Hub::default();
    let alex = join(&mut hub, ALEX, "Alex", proto::COMPAT_27);
    // Before authentication a microphone packet goes nowhere.
    assert!(speak(&mut hub, &alex, addr(1), false).is_empty());
    connect(&mut hub, &alex, addr(1));
    // Sealed with another key.
    let mut stranger = Hub::default();
    let other = join(&mut stranger, ALEX, "Alex", proto::COMPAT_27);
    assert!(
        hub.receive(&other.write(&Out::ConnectionCheck), addr(1), Instant::now())
            .is_empty()
    );
    // The right key from another address.
    assert!(
        hub.receive(&alex.write(&Out::ConnectionCheck), addr(7), Instant::now())
            .is_empty()
    );
}

#[test]
fn keep_alives_reach_the_client_and_silence_ends_the_connection() {
    let mut hub = Hub::default();
    let alex = join(&mut hub, ALEX, "Alex", proto::COMPAT_26);
    connect(&mut hub, &alex, addr(1));
    hub.take_updates();
    let now = Instant::now();
    let sent = hub.keep_alive(now);
    assert_eq!(alex.read(&sent[0].1).unwrap(), Some(In::KeepAlive));
    assert!(hub.keep_alive(now + Duration::from_secs(11)).is_empty());
    let updates = hub.take_updates();
    assert!(updates.states[0].disconnected);
}

#[test]
fn a_player_who_leaves_is_removed_for_everyone() {
    let mut hub = Hub::default();
    join(&mut hub, ALEX, "Alex", proto::COMPAT_27);
    join(&mut hub, STEVE, "Steve", proto::COMPAT_26);
    hub.take_updates();
    hub.remove(ALEX);
    let updates = hub.take_updates();
    assert_eq!(updates.removed, [ALEX]);
    assert_eq!(updates.recipients, [(STEVE, proto::COMPAT_26)]);
}

#[test]
fn callers_hear_each_other_anywhere_and_the_others_nearby_as_usual() {
    let calls = Box::leak(Box::new(crate::calls::Calls::new()));
    let mut hub = Hub::with_calls(calls);
    let alex = join(&mut hub, ALEX, "Alex", proto::COMPAT_27);
    let steve = join(&mut hub, STEVE, "Steve", proto::COMPAT_26);
    let sam = join(&mut hub, 0x5A, "Sam", proto::COMPAT_27);
    connect(&mut hub, &alex, addr(1));
    connect(&mut hub, &steve, addr(2));
    connect(&mut hub, &sam, addr(3));
    hub.set_place(ALEX, at(0.0, DimensionKey::OVERWORLD));
    hub.set_place(STEVE, at(5000.0, DimensionKey::NETHER));
    hub.set_place(0x5A, at(10.0, DimensionKey::OVERWORLD));

    let heard = speak(&mut hub, &alex, addr(1), false);
    assert_eq!(heard.len(), 1, "only Sam is close enough");
    assert_eq!(heard[0].0, addr(3));

    assert!(calls.start(ALEX, STEVE));
    let mut heard = speak(&mut hub, &alex, addr(1), true);
    heard.sort_by_key(|(to, _)| to.port());
    assert_eq!(heard.len(), 2);
    let Some(In::Sound(call)) = steve.read(&heard[0].1).unwrap() else {
        panic!("Steve hears no call");
    };
    assert_eq!((call.channel, call.sender, call.sequence), (ALEX, ALEX, 9));
    assert_eq!((call.data, call.kind), (vec![1, 2, 3], SoundKind::Group));
    let Some(In::Sound(near)) = sam.read(&heard[1].1).unwrap() else {
        panic!("Sam hears nothing");
    };
    assert!(matches!(near.kind, SoundKind::Entity { .. }));

    // Close by, the other end still hears the call, once.
    hub.set_place(STEVE, at(2.0, DimensionKey::OVERWORLD));
    let heard = speak(&mut hub, &alex, addr(1), false);
    let to_steve: Vec<_> = heard.iter().filter(|(to, _)| *to == addr(2)).collect();
    assert_eq!(to_steve.len(), 1);
    let Some(In::Sound(call)) = steve.read(&to_steve[0].1).unwrap() else {
        panic!("no call");
    };
    assert_eq!(call.kind, SoundKind::Group);

    // Both ways, and a player without a place yet still reaches the call.
    hub.set_place(STEVE, None);
    let heard = speak(&mut hub, &steve, addr(2), false);
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].0, addr(1));

    assert_eq!(calls.end(STEVE), vec![ALEX]);
    hub.set_place(STEVE, at(5000.0, DimensionKey::NETHER));
    let heard = speak(&mut hub, &alex, addr(1), false);
    assert_eq!(heard.len(), 1, "after hanging up, only Sam");
    assert_eq!(heard[0].0, addr(3));
}

#[test]
fn everyone_in_a_group_call_hears_everyone_else_once() {
    let calls = Box::leak(Box::new(crate::calls::Calls::new()));
    let mut hub = Hub::with_calls(calls);
    let alex = join(&mut hub, ALEX, "Alex", proto::COMPAT_27);
    let steve = join(&mut hub, STEVE, "Steve", proto::COMPAT_26);
    let sam = join(&mut hub, 0x5A, "Sam", proto::COMPAT_27);
    let kai = join(&mut hub, 0x4B, "Kai", proto::COMPAT_27);
    for (link, port) in [(&alex, 1), (&steve, 2), (&sam, 3), (&kai, 4)] {
        connect(&mut hub, link, addr(port));
    }
    hub.set_place(ALEX, at(0.0, DimensionKey::OVERWORLD));
    hub.set_place(STEVE, at(5000.0, DimensionKey::NETHER));
    hub.set_place(0x5A, at(3.0, DimensionKey::OVERWORLD));
    hub.set_place(0x4B, at(6.0, DimensionKey::OVERWORLD));

    assert!(calls.start(ALEX, STEVE));
    assert!(calls.add(STEVE, 0x5A));
    let mut heard = speak(&mut hub, &alex, addr(1), false);
    heard.sort_by_key(|(to, _)| to.port());
    let to: Vec<u16> = heard.iter().map(|(to, _)| to.port()).collect();
    assert_eq!(
        to,
        vec![2, 3, 4],
        "Steve and Sam by phone, Kai nearby, once each"
    );
    let kind = |link: &Link, bytes: &[u8]| match link.read(bytes).unwrap() {
        Some(In::Sound(s)) => s.kind,
        other => panic!("no sound: {other:?}"),
    };
    assert_eq!(kind(&steve, &heard[0].1), SoundKind::Group);
    assert_eq!(kind(&sam, &heard[1].1), SoundKind::Group);
    assert!(matches!(kind(&kai, &heard[2].1), SoundKind::Entity { .. }));

    // Steve leaves: Alex and Sam go on, Steve hears Alex no more.
    calls.leave(STEVE);
    let heard = speak(&mut hub, &alex, addr(1), false);
    assert!(heard.iter().all(|(to, _)| *to != addr(2)));
    assert_eq!(heard.len(), 2);
}

#[test]
fn music_plays_where_the_player_stands_on_its_own_channel() {
    let mut hub = Hub::with_calls(Box::leak(Box::new(crate::calls::Calls::new())));
    let alex = join(&mut hub, ALEX, "Alex", proto::COMPAT_27);
    let steve = join(&mut hub, STEVE, "Steve", proto::COMPAT_26);
    let sam = join(&mut hub, 0x5A, "Sam", proto::COMPAT_27);
    connect(&mut hub, &alex, addr(1));
    connect(&mut hub, &steve, addr(2));
    connect(&mut hub, &sam, addr(3));
    hub.set_place(ALEX, at(100.0, DimensionKey::OVERWORLD));
    hub.set_place(STEVE, at(108.0, DimensionKey::OVERWORLD));
    hub.set_place(0x5A, at(100.0, DimensionKey::NETHER));

    let source = crate::music::channel_of(ALEX);
    let alex_place = Source::Player(ALEX);
    let mut heard = hub.location(&alex_place, source, &[7, 7, 7], 41);
    heard.sort_by_key(|(to, _)| to.port());
    assert_eq!(heard.len(), 2, "Alex and Steve; Sam is in the Nether");
    let Some(In::Sound(own)) = alex.read(&heard[0].1).unwrap() else {
        panic!("Alex hears no music");
    };
    assert_eq!(
        (own.channel, own.sender, own.sequence),
        (source, source, 41)
    );
    assert_eq!(own.data, vec![7, 7, 7]);
    assert_eq!(
        own.kind,
        SoundKind::Location {
            at: [100.0, 64.0, 0.0],
            distance: 10.0
        }
    );
    assert!(steve.read(&heard[1].1).unwrap().is_some());

    hub.set_place(ALEX, None);
    assert!(
        hub.location(&alex_place, source, &[7], 42).is_empty(),
        "no place, no music"
    );
}

#[test]
fn a_sound_plays_where_the_phone_lies_once_its_dimension_is_known() {
    let mut hub = Hub::with_calls(Box::leak(Box::new(crate::calls::Calls::new())));
    let alex = join(&mut hub, ALEX, "Alex", proto::COMPAT_27);
    let steve = join(&mut hub, STEVE, "Steve", proto::COMPAT_26);
    connect(&mut hub, &alex, addr(1));
    connect(&mut hub, &steve, addr(2));
    hub.set_place(ALEX, at(0.0, DimensionKey::OVERWORLD));
    hub.set_place(STEVE, at(200.0, DimensionKey::NETHER));

    // Alex dropped the phone in the Nether, by Steve.
    let channel = crate::music::channel_of(ALEX);
    let phone = Source::At {
        dimension: "minecraft:the_nether".into(),
        pos: [190.0, 64.0, 0.0],
    };
    let heard = hub.location(&phone, channel, &[5], 1);
    assert_eq!(heard.len(), 1, "Steve, not Alex");
    assert_eq!(heard[0].0, addr(2));
    let Some(In::Sound(sound)) = steve.read(&heard[0].1).unwrap() else {
        panic!("Steve hears nothing");
    };
    assert_eq!(
        sound.kind,
        SoundKind::Location {
            at: [190.0, 64.0, 0.0],
            distance: 10.0
        }
    );

    // A dimension of a mod: silent until the tick tells the hub its key.
    let elsewhere = Source::At {
        dimension: "example:moon".into(),
        pos: [0.0, 64.0, 0.0],
    };
    assert!(hub.location(&elsewhere, channel, &[5], 2).is_empty());
    assert!(hub.location(&elsewhere, channel, &[5], 3).is_empty());
    assert_eq!(hub.take_wanted_dimensions(), ["example:moon"]);
    assert!(hub.take_wanted_dimensions().is_empty());
    hub.learn_dimension("example:moon".into(), DimensionKey::OVERWORLD);
    let heard = hub.location(&elsewhere, channel, &[5], 4);
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].0, addr(1));
    let Some(In::Sound(sound)) = alex.read(&heard[0].1).unwrap() else {
        panic!("Alex hears nothing");
    };
    assert_eq!((sound.channel, sound.sequence), (channel, 4));
}

#[test]
fn a_recording_keeps_what_the_client_sends() {
    const KAI: u128 = 0x4B1;
    let mut hub = Hub::with_calls(Box::leak(Box::new(crate::calls::Calls::new())));
    let kai = join(&mut hub, KAI, "Kai", proto::COMPAT_27);
    connect(&mut hub, &kai, addr(1));
    speak(&mut hub, &kai, addr(1), false);
    crate::record::start(KAI);
    speak(&mut hub, &kai, addr(1), false);
    speak(&mut hub, &kai, addr(1), true);
    // The end of a sentence, as the client marks it.
    let end = Out::Mic {
        data: Vec::new(),
        sequence: 10,
        whispering: false,
    };
    hub.receive(&kai.write(&end), addr(1), Instant::now());
    assert_eq!(crate::record::stop(KAI), [[1, 2, 3], [1, 2, 3]]);
    assert!(crate::record::stop(KAI).is_empty());
}

/// Through a real UDP socket: a clip recorded from a voice reaches the
/// clients near its source, every frame in order, then its end.
#[test]
fn a_clip_plays_through_the_voice_port() {
    const OWNER: u128 = 0xC1;
    const NEAR: u128 = 0xC2;
    let clip_frames = vec![vec![1], vec![2], vec![3]];
    crate::clip::play(OWNER, clip_frames.clone(), Source::Player(OWNER));
    assert!(!crate::clip::playing(OWNER), "no voice port yet");

    let server = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let client = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let hub = std::sync::Arc::new(std::sync::Mutex::new(Hub::with_calls(Box::leak(Box::new(
        crate::calls::Calls::new(),
    )))));
    let near = {
        let mut hub = hub.lock().unwrap();
        let near = join(&mut hub, NEAR, "Near", proto::COMPAT_27);
        connect(&mut hub, &near, client.local_addr().unwrap());
        // Far from where the other tests play music.
        hub.set_place(NEAR, at(-9000.0, DimensionKey::END));
        near
    };
    crate::sound::attach(hub.clone(), server);
    let source = Source::At {
        dimension: "minecraft:the_end".into(),
        pos: [-9010.0, 64.0, 0.0],
    };
    crate::clip::play(OWNER, clip_frames, source);
    assert!(crate::clip::playing(OWNER));

    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    while got.last().is_none_or(|data: &Vec<u8>| !data.is_empty()) {
        let (n, _) = client.recv_from(&mut buf).expect("a frame");
        let Some(In::Sound(sound)) = near.read(&buf[..n]).unwrap() else {
            continue;
        };
        assert_eq!(sound.channel, crate::clip::channel_of(OWNER));
        got.push(sound.data);
    }
    assert_eq!(got, [vec![1], vec![2], vec![3], vec![]]);
    crate::sound::detach();
    assert!(!crate::clip::playing(OWNER));
}
