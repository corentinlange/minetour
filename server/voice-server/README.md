# Voice Server

The server side of [Simple Voice Chat](https://modrinth.com/plugin/simple-voice-chat) for a Horizon
dedicated server. Players with the [Voice Chat](https://github.com/JKearnsl/voice-chat) client mod
hear each other by proximity, as on a Paper or Fabric server running the original plugin.

- Speaks both protocol versions the client knows: 2.6 (compatibility 20) and 2.7 (21).
- Proximity voice in the same dimension, 48 blocks by default, 24 when whispering.
- Player states: who has voice chat, who turned it off, who muted their microphone.
- No groups yet: the client's group menu stays empty.

It is a server-only native mod (`side = "server"`): players install only the client mod.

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
