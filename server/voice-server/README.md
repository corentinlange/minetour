# Voice Server

The server side of [Simple Voice Chat](https://modrinth.com/plugin/simple-voice-chat) for a Horizon
dedicated server. Players with the [Voice Chat](https://github.com/JKearnsl/voice-chat) client mod
hear each other by proximity, as on a Paper or Fabric server running the original plugin.

- Speaks both protocol versions the client knows: 2.6 (compatibility 20) and 2.7 (21).
- Proximity voice in the same dimension, 48 blocks by default, 24 when whispering.
- Player states: who has voice chat, who turned it off, who muted their microphone.
- Phone calls for other mods, two players or more: they hear each other wherever they are (below).
- Music for other mods: a YouTube link or search played where a player or their phone is (below).
- Voice messages for other mods: a player's voice recorded, then played back from a place (below).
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
voice_server = { version = "^0.4", optional = true }
```

```rust
mod_api::if_installed!(host, voice_server, {
    voice_server::calls::start(caller, callee);
});
```

## Sources

Music and voice messages play from a `Source`, heard by everyone within `phone_distance` of it
(10 blocks by default, a phone's loudspeaker: the players' voices keep `distance`) in the same
dimension, as a sound at that place (`LocationSoundPacket`): full beside it, fading to nothing
there. Players who turned voice chat off still get these sounds (their Voice Chat client, from
1.1.4, keeps its speakers for videos and music), but no voices.

```rust
use voice_server::Source;
Source::Player(uuid);                    // where the player stands, following them
Source::At {                             // a place, such as a dropped phone
    dimension: "minecraft:overworld".into(),
    pos: [x, y, z],
};
```

A dimension other than the three vanilla ones is looked up on the next server tick: a sound
there starts up to one tick late.

## Music

Another mod plays music for a player: a YouTube link, or the first result of a search. It plays
from the player's source, by default the player themselves, on a channel of its own beside their
voice. It is not sent through calls. A track stops after 15 minutes, on `stop`, on a new `play`
and when the player logs out.

```rust
use voice_server::{music, Source};
music::search("daft punk")?;                 // up to 8 Track { title, url, seconds }
music::play(player, "https://youtu.be/…")?;  // or words to search for
music::play_at(player, "https://youtu.be/…", 83.5)?; // from 83.5 s in, to follow a video
music::play_for(player, "https://youtu.be/…", 0.0, 7200)?; // a film: 2 hours at most (4 at most)
music::play_file(player, &path, 12.0, 600)?; // a file on the server's disk, from 12 s in
music::now_playing(player);                  // Some(track) while it plays
music::pause(player);                        // paused(player) is then true
music::resume(player);
music::set_volume(player, 0.3);              // 0.0 to 1.0 (default) of music_volume
music::set_distance(player, 24.0);          // heard 24 blocks away (1 to 64; 0: phone_distance)
music::set_source(player, Source::At { dimension, pos }); // the phone was dropped
music::set_source(player, Source::Player(player));        // picked up again
music::wait(player, limit);                  // paused first: its first sound is ready
music::cut(player);                          // its last track stopped before its end
music::stop(player);
```

The volume, the distance and the source stay from one track to the next until the player logs
out. Set the source again as a dropped phone moves: each 20 ms frame goes out from the latest one.

`player` is any `u128`: the frames mod gives each television a channel of its own, its id never a
player's. `play_file` reads that one file and nothing else (`ffmpeg -protocol_whitelist file`):
the sound of a video another mod downloaded.

`search` and `play` wait for yt-dlp: call them from a thread of your own, not from a tick. `play`
starts a single yt-dlp, which says what it found and then streams the audio; `play` returns the
track as soon as it is known (a second or two) and the music starts while it downloads. The other
functions return at once. While paused, the download waits: after a long pause YouTube may have
closed it, and the track ends.

The server needs **[yt-dlp](https://github.com/yt-dlp/yt-dlp)** and **ffmpeg**: yt-dlp finds the
track and streams its audio, ffmpeg decodes it to 48 kHz mono, and the mod encodes it to Opus 20 ms
at a time. Without them, `search` and `play` return an error saying which is missing. yt-dlp runs
with `--no-cache-dir`; what it downloads goes to the media cache below.

The Opus is full band (20 kHz), in music mode (CELT), at 96 kbit/s, with no filter on the way. Each
listener in range receives about 19 KB/s per track playing: 12 KB/s of Opus, the rest headers.

## Media cache

The first time a YouTube video plays, the server also downloads it once, in the background: its
smallest decent video stream (240 lines at most, no sound) and its sound. They go to
`media-cache/`, beside `server.properties`, as `<id>.video`, `<id>.audio` and `<id>.txt` (length
and title), `<id>` being the video's id. The next times, for anyone, `play` reads the sound from
there: it starts at once and seeks. Words searched for again find the same video, without
searching (until the server restarts).

Files are written as `<name>.part` and renamed once whole: a file of those names is always
complete, and the `.part` left by a stopped server go at the next start. Two videos download at
once, the others wait. A download that fails is logged with what `yt-dlp` said, tried again after
30 seconds, 2 and 10 minutes, then left alone for half an hour. The cache keeps at most
`media_cache_mb`, forgets what wasn't played for `media_cache_days`, the least lately played
first, never what was played in the last 15 minutes. It skips live videos, and those longer than
`media_cache_longest` seconds unless `play_for` may play them whole or a mod asks (`fetch_up_to`).

Other mods use it for the picture:

```rust
use voice_server::cache;
let id = cache::video_id(url)?;          // youtu.be/…, watch?v=…, /shorts/…, /embed/…, /live/…
match cache::cached(&id) {               // Some only when whole; counts as played
    Some(files) => {}                    // files.video (Option: some have none), files.audio,
                                         // files.title, files.seconds
    None => cache::fetch(&id, &title, seconds), // on a thread of its own; nothing if too long
}
cache::fetch_up_to(&id, &title, seconds, 10800); // a film: up to 3 hours
cache::forget(&id);                      // its file is bad: it may be downloaded again
cache::watch_url(&id);                   // https://www.youtube.com/watch?v=<id>
```

`music::play` already calls `fetch` for what it plays: a mod showing the picture of a video whose
sound plays through `music` only asks `cached`, and plays the video from YouTube when it is not
there yet. Read the files with `ffmpeg -protocol_whitelist file`.

## Voice messages

Another mod records what a player says into their Voice Chat client, then plays it back: the
Opus frames the client sends, 20 ms each, as the voice port receives them. A recording keeps 60
seconds at most; silences the client doesn't send (voice activation, push to talk) are not in it.

```rust
use voice_server::{clip, record, Source};
record::start(player);                   // a new start drops what an earlier one kept
record::recording(player);               // true until stop
let frames: Vec<Vec<u8>> = record::stop(player); // empty if nothing was said
clip::play(owner, frames, Source::Player(owner)); // in real time, returns at once
clip::playing(owner);                    // true until the last frame
clip::stop(owner);
```

A scene is what a camera in the player's hand would hear: their voice and the sounds other mods
play around them (televisions, phones), as loud as they hear them, silences included, 60 seconds at
most. The other players' voices are not in it.

```rust
record::start_scene(player);
let scene = record::stop_scene(player);  // None if it wasn't recorded
let frames = scene.unwrap().mix();       // for clip::play; takes a while: on a thread, not in a tick
```

A clip plays on a channel of its owner's, apart from their voice and their music, and a new
`clip::play` replaces the owner's clip. Frames may be stored and played later: they are plain
Opus, 48 kHz mono; an empty frame plays as 20 ms of silence.

## Configuration

`config/voice_server.toml`, beside `server.properties`, written on first start:

```toml
port = 24454              # UDP, open it to the players
distance = 48.0
whisper_distance = 24.0
phone_distance = 10.0     # music and voice messages from a phone; missing: 10
voice_host = ""           # empty: the address players joined the game with
yt_dlp = "yt-dlp"         # the programs music needs, by name on the PATH or full path
ffmpeg = "ffmpeg"
music_volume = 0.5        # 0.0 to 1.0
media_cache_mb = 8192     # the YouTube cache's size at most
media_cache_days = 30     # forgotten after that long unplayed
media_cache_longest = 1200 # seconds: longer videos only stream, but for a screen's
```

Restart the server after a change. A file written by 0.4.6 or before says `media_cache_mb = 2048`:
raise it by hand.

The mod's log, and the other mods', goes to the server's own output (`logs/supervisor.log` with
`horizon-server`) when the game doesn't take it, as it doesn't on the prebuilt game.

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
