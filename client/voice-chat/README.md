<p align="center">
  <img src="icon.png" alt="Voice Chat microphone icon" width="128">
</p>

<h1 align="center">Voice Chat</h1>

<p align="center">
  An unofficial native client for the Simple Voice Chat protocol on Horizon.
</p>

## Minetour version

This copy comes from [JKearnsl/voice-chat](https://github.com/JKearnsl/voice-chat) (MIT), pinned to the
Horizon build our server runs. Changes from upstream, version 1.1.4:

- No heads of speaking players in the top-left corner.
- Voice activation by default instead of push-to-talk on Caps Lock. A saved setting is kept.
- When the system's default microphone is a Bluetooth headset or speaker, the built-in (or a USB)
  microphone opens instead: opening a Bluetooth microphone switches the device to hands-free and
  mutes the game. A microphone picked in the settings is always used; Bluetooth ones are marked there.
- The microphone thread waits for a whole 20 ms frame. Sound cards that hand over fewer samples at a
  time (512 on macOS) made it end the sentence between frames and restart Opus: the voice, and the
  phone's voice and video messages, crackled and stuttered.
- A sound is never panned all the way to one ear: the far ear keeps about a third, so a voice or a
  video on the left is still heard with a single earbud or a mono headset.
- Videos and music (sounds played from a place, such as a television or a phone, or sent under a
  plugin's category) are apart from the voices. They have their own volume, "Videos and music" in
  the settings (0 to 100 %, `media_volume` in `voice_chat-client.toml`). The voice volume, a
  player's volume, the microphone and push to talk do not change them, and they do not change the
  voices.
- Turning voice chat off turns off the voices and the microphone only. The connection to the voice
  server stays, and so do the speakers, for videos and music. The status on screen says so.
- A video or music is heard like a loudspeaker in a room, not like a mouth: at full volume up to a
  third of its range, then fading to nothing at the end (`SPEAKER_FULL` in `src/engine/mix.rs`), and
  panned less than a voice (`SPEAKER_PAN`, 0.4 against 0.6).

## Features

- Simple Voice Chat 2.6.x and 2.7.x protocol support.
- Proximity audio with distance attenuation and stereo positioning.
- Push-to-talk and voice activation with a live microphone meter.
- Password-protected groups, group types, and a group member roster.
- Per-player and per-source volume controls, including compatible modded audio sources.
- Speaking indicators, player heads, and group icons in the HUD.
- Interface localization in English, Russian, Ukrainian, German, Spanish, French, Brazilian Portuguese, Simplified Chinese, Polish, and Italian.

## Interface

Press **V** to open the voice controls

![Voice Chat main menu with a four-player group roster](docs/screenshots/main.png)

<details>
<summary><strong>Settings, groups, and volume controls</strong></summary>

**Settings** – select audio devices, adjust voice levels and the activation threshold, and review hotkeys.

![Audio settings and activation meter](docs/screenshots/settings.png)

**Groups** – see your current group, its members, and other available groups.

![Current and available voice groups](docs/screenshots/groups.png)

**Create group** – set a name, an optional password, and how the group interacts with nearby players.

![Group creation form](docs/screenshots/create-group.png)

**Player volumes** – search players and audio sources, then adjust each source with a slider.

![Per-player and audio-source volume sliders](docs/screenshots/player-volumes.png)

</details>

## Installation

1. Download the `.hmod` package from the project's releases.
2. Add it to the instance as a native mod in Horizon Launcher.
3. Rebuild the instance. The bundled icons are loaded from the mod's assets automatically.
4. Join a server running Simple Voice Chat and press **V** to open the menu.

The server's voice UDP port must be reachable. A server without Simple Voice Chat cannot provide voice connectivity.

## Privacy and local data

While voice chat is enabled, the microphone remains open for the live level meter, including in push-to-talk mode. In push-to-talk mode, audio is sent only while PTT or Whisper is held, plus a short release tail. Captured audio is not written to disk. Disable Voice Chat closes the microphone and clears queued microphone samples; the speakers stay open for videos and music.

Voice traffic uses client-server UDP only, with no peer-to-peer connections. The Simple Voice Chat server selects the voice host and port; an empty voice host falls back to the game server's address.

The local `voice_chat-client.toml` stores audio and interface preferences, selected device names, per-player/source UUID volume overrides, and the negotiated protocol version for each server address. It does not store audio, group passwords, or voice encryption secrets.

## Compatibility

- A server running Simple Voice Chat 2.6.x or 2.7.x is required. The protocol version is negotiated automatically for each server.
- The Simple Voice Chat client mod is not required.
- The native package must match the Horizon build used by the instance. The current target is declared in `horizon-mod.toml` and validated during the build.

CI checks Stable Horizon SDK updates and prepares a draft pull request after the test suite and package validation pass.

## Building from source

Run the engine checks:

```sh
cargo test --offline
cargo test --manifest-path src/opus-rs/Cargo.toml --offline
cargo horizon-mod check
```

From the project root, build the package:

```sh
cargo horizon-mod build
```

The resulting package is written to `target/horizon-mod/voice_chat.hmod`.

## Contributing

Open an issue before starting a change, then link it from the pull request.
See [CONTRIBUTING.md](CONTRIBUTING.md) for the contribution, verification,
and AI-assisted development rules.

## Licence

Project code and original assets are available under the [MIT Licence](LICENSE).

The vendored `opus-rs` code is covered by its BSD-3-Clause licence in `COPYING.OPUS`.

Simple Voice Chat is copyright Max Henkel and marked All Rights Reserved. This project is unofficial, is not affiliated with Max Henkel, and does not include Simple Voice Chat's original assets. The name is used only to describe protocol compatibility.
