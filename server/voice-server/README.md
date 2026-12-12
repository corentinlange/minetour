# Voice Server

The server side of [Simple Voice Chat](https://modrinth.com/plugin/simple-voice-chat) for a Horizon
dedicated server. Players with the [Voice Chat](https://github.com/JKearnsl/voice-chat) client mod
hear each other by proximity, as on a Paper or Fabric server running the original plugin.

- Speaks both protocol versions the client knows: 2.6 (compatibility 20) and 2.7 (21).
- Proximity voice in the same dimension, 48 blocks by default, 24 when whispering.
- Player states: who has voice chat, who turned it off, who muted their microphone.
- Phone calls for other mods: the two players hear each other wherever they are (below).
- No groups yet: the client's group menu stays empty.

It is a server-only native mod (`side = "server"`): players install only the client mod.

## Phone calls

Another mod starts and ends calls; while one lasts, the two players hear each other at full volume,
non-positional, at any distance and across dimensions, and the players around them as usual. The
other end gets the voice as a group sound (`GroupSoundPacket`), which the client plays beside the
listener without any group being set up. A logout ends the player's call.

```rust
voice_server::calls::start(caller, callee); // false if either is already in a call
voice_server::calls::in_call(callee);       // Some(caller)
voice_server::calls::end(caller);           // Some(callee)
```

Player ids are the `u128` UUIDs of `mod_api`. Declare the dependency in `horizon-mod.toml` as
optional, and guard the calls, so the mod still builds and runs where this one isn't installed:

```toml
[dependencies]
voice_server = { version = "^0.2", optional = true }
```

```rust
mod_api::if_installed!(host, voice_server, {
    voice_server::calls::start(caller, callee);
});
```

## Configuration

`config/voice_server.toml`, beside `server.properties`, written on first start:

```toml
port = 24454              # UDP, open it to the players
distance = 48.0
whisper_distance = 24.0
voice_host = ""           # empty: the address players joined the game with
```

Restart the server after a change.

## Network

Voices go over **UDP 24454** (the `port` above), not the game's TCP port. On a LAN, allow that
UDP port on the server's firewall; nothing else is needed. Clients send their voice to the
address they joined the game with, unless `voice_host` says otherwise.

## Building

The pinned Horizon build is in `horizon-mod.toml` (`[native] horizon`).

```sh
cargo horizon-mod check     # fetches the pinned SDK into .horizon/sdk/
cargo test                  # the protocol, against the client's own code in src/compat/
cargo horizon-mod build     # target/horizon-mod/voice_server.hmod
```

A dedicated server runs native mods in an engine export, built on the machine that runs it
(Linux x86_64 here):

```sh
horizon-launcher native-build . --server-output /opt/horizon/engine-voice --trust-native-code
horizon-server --dir <server folder> config set engine.path=/opt/horizon/engine-voice/horizon-engine
horizon-server --dir <server folder> restart
```

## Licence

MIT. The packet buffer and encryption code, and the client code under `src/compat/client/` used
by the tests, come from JKearnsl's Voice Chat (MIT, `LICENSE-voice-chat`).
