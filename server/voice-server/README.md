# Voice Server

The server side of [Simple Voice Chat](https://modrinth.com/plugin/simple-voice-chat) for a Horizon
dedicated server. Players with the [Voice Chat](https://github.com/JKearnsl/voice-chat) client mod
hear each other by proximity, as on a Paper or Fabric server running the original plugin.

- Speaks both protocol versions the client knows: 2.6 (compatibility 20) and 2.7 (21).
- Proximity voice in the same dimension, 48 blocks by default, 24 when whispering.
- Player states: who has voice chat, who turned it off, who muted their microphone.
- Phone calls for other mods, two players or more: they hear each other wherever they are (below).
- Music for other mods: a YouTube link or search played where a player stands (below).
- No groups yet: the client's group menu stays empty.

It is a server-only native mod (`side = "server"`): players install only the client mod.

## Phone calls

Another mod starts and changes calls; while one lasts, its members hear each other at full
volume, non-positional, at any distance and across dimensions, and the players around them as
usual (a member standing close by hears a voice once, by phone). Each gets the others' voices as
group sounds (`GroupSoundPacket`), which the client plays beside the listener without any group
being set up. A player who hangs up or logs out leaves the call; the others go on while two remain.

```rust
voice_server::calls::start(caller, callee); // false if either is already in a call
voice_server::calls::add(callee, friend);   // false if friend is in a call
voice_server::calls::members(friend);       // [caller, callee, friend]
voice_server::calls::leave(caller);         // callee and friend go on
voice_server::calls::end(callee);           // leaves too, returns [friend]; alone, the call ends
voice_server::calls::in_call(friend);       // someone else in the call, if any
```

Player ids are the `u128` UUIDs of `mod_api`. Declare the dependency in `horizon-mod.toml` as
optional, and guard the calls, so the mod still builds and runs where this one isn't installed:

```toml
[dependencies]
voice_server = { version = "^0.3", optional = true }
```

```rust
mod_api::if_installed!(host, voice_server, {
    voice_server::calls::start(caller, callee);
});
```

## Music

Another mod plays music for a player: a YouTube link, or the first result of a search. It plays
where the player stands, following them, heard by them and by everyone within `distance` as a
sound at that place (`LocationSoundPacket`), on a channel of its own beside the player's voice.
It is not sent through calls. A track stops after 15 minutes, on `stop`, on a new `play` and when
the player logs out.

```rust
voice_server::music::search("daft punk")?;      // up to 8 Track { title, url, seconds }
voice_server::music::play(player, "https://youtu.be/…")?; // or words to search for
voice_server::music::now_playing(player);       // Some(track) while it plays
voice_server::music::stop(player);
```

`search` and `play` wait for yt-dlp, a second or more: call them from a thread of your own, not
from a tick. The server needs **[yt-dlp](https://github.com/yt-dlp/yt-dlp)** and **ffmpeg**: yt-dlp
finds the track and streams its audio, ffmpeg decodes it to 48 kHz mono, and the mod encodes it to
Opus 20 ms at a time. Without them, `search` and `play` return an error saying which is missing.
yt-dlp runs with `--no-cache-dir` and nothing is written to disk.

## Configuration

`config/voice_server.toml`, beside `server.properties`, written on first start:

```toml
port = 24454              # UDP, open it to the players
distance = 48.0
whisper_distance = 24.0
voice_host = ""           # empty: the address players joined the game with
yt_dlp = "yt-dlp"         # the programs music needs, by name on the PATH or full path
ffmpeg = "ffmpeg"
music_volume = 0.5        # 0.0 to 1.0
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
by the tests, come from JKearnsl's Voice Chat (MIT, `LICENSE-voice-chat`). The Opus encoder under
`src/opus-rs/` is opus-rs, a pure-Rust port of libopus (BSD-3-Clause, `COPYING.OPUS`).
