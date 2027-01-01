# Frames

Picture frames, televisions and projectors that show a picture or a video from a link, the same
for every player, kept across restarts. Installed on the server and on each player's game
(`side = "both"`): the server fetches the links, keeps each display's settings in its block and
plays the videos; each game draws them and shows their menu.

Inspired by [WaterFrames](https://www.curseforge.com/minecraft/mc-mods/waterframes) by
SrRapero720, whose code and assets are all rights reserved: nothing of it is reused here (no
code, texture, model, sound or translation). Everything was written from scratch, from what the
mod does as its page describes it.

> inspiré de WaterFrames (SrRapero720), aucun code ni asset repris

## In the game

Three blocks and an item, in the creative tab *Cadres et télés*:

| | Crafted from | Placed |
|---|---|---|
| **Cadre** | 2 from 8 sticks around a glass pane (`SSS / SGS / SSS`) | flat against the face clicked, wall, floor or ceiling; on a floor its top is away from the player |
| **Télé** | 5 iron ingots, a glass pane, a redstone dust (`III / IGI / _R_`) | on a wall clicked: hung there; anywhere else: on its stand, facing the player |
| **Projecteur** | 6 iron ingots, a glass pane, a glowstone block, a redstone dust (`III / GLR / III`) | pointing where the player looks (ahead, or the floor or the ceiling past 50°) |
| **Télécommande** | a stone button, a redstone dust, an iron nugget, one above the other | |

A display shows a picture (PNG, JPEG, GIF, WebP, BMP), an animated GIF or WebP (played in a
loop), or a video: a YouTube link (`youtube.com/watch`, `youtu.be`, `shorts`, `live`) or a
direct link to a file (MP4, MOV, WebM, MKV, Ogg, AVI).

A projector projects, as a real one does:

- its picture lands on the first block straight ahead of the lens (moved as its *Décalage* and
  *Élévation* say), up to 48 blocks away. With no block there, there is no picture: only the
  beam, fading out after 8 blocks;
- the farther the wall, the larger the picture (a fixed angle): on a wall 6 blocks away, zoom 1
  makes it 4 blocks wide. Its *Zoom* changes that angle;
- it lies on the plane of the block it met, and shows only on the blocks flush with that plane:
  past the wall's edge, on a doorway or a window's hole, it stops cleanly;
- while it shows something, it is lit: its lens glows, it gives off light (10), a faint beam
  goes from it to its picture, and whoever stands in the beam casts their own shadow on the
  picture, seen from the lens: head, body, arms and legs as they were drawn this frame (a raised
  arm, a stride, a crouch, a dance with the animations mod, side on or facing), larger nearer
  the lens, with their skin's outer layer, slim arms and cape, and what they hold (a sousaphone,
  a bass or snare drum by its own model's shape; anything else, a small cube in the hand). Its
  edge is a little soft. Each player's game finds the wall and draws the shadows itself.

An operator tries a display without a link: `/cadres test grille` (or `barres`, `blanc`) shows
a test card on the display looked at, made by the server; its corners (red at the top left,
green at the top right) and its F tell the picture's way up and its sides.

**Right click** a display (empty hand or anything but a display block or a remote; sneak to
place a block against it) opens its menu, for everybody:

- the field: a link (Ctrl+V pastes), or words to look for on YouTube (*Chercher* or Enter): the
  first six videos found are listed with their length, and the one clicked is saved and shown at
  once. The field's hint shows only while it is empty and not being typed in; the field being
  typed in is framed in blue, with its caret;
- *Lecture/Pause*, *Début*, *-10 s*, *+10 s*, *Recharger* (fetched again): they act at once, on
  the link saved;
- *Taille*: the picture's longest side, a quarter of a block at a time up to 4 blocks, then a
  whole block (16 blocks at most). The other side follows the picture's own shape: nothing is
  ever stretched. A television's screen stays 16:9 and shows a picture of another shape whole
  within it. A projector has its *Zoom* instead, ×0,5 to ×3 by quarters;
- *Décalage x, y, z*: moved right, up and out, by eighths of a block (16 blocks at most). A
  projector's picture moves on its wall only: *Décalage* (right) and *Élévation* (up), by half
  blocks, 8 blocks at most;
- *Rotation* (quarter turns), *Miroir*, *Boucle* (a video starts again at its end), *Éclairé*
  (as bright by night as by day; a frame isn't by default);
- *Luminosité* (10 to 100 %), *Volume* (0 to 100 %), *Portée son* (1 to 48 blocks);
- *Enregistrer* sends it all to the server; *Annuler* or Escape closes the menu.

**The remote**: right click a display with it to link it. Used in the air, within 48 blocks of
its display, it opens a small panel: play/pause, start, ±10 s, volume.

A video plays while a player is within 64 blocks of it, and holds where it was otherwise; its
position is kept in the block every 5 seconds, so a restart picks it up there. Its sound plays
from the picture (a projector's from the projector), through the voice chat, as far as the display's range (needs `voice_server`
0.4.7 or later on the server and `voice-chat` on the players' games; without them videos are
silent).

A video cut before its end (YouTube closed it, a program stopped) goes on by itself from where it
was, picture and sound together: after 2, 5, 15, then every 60 seconds while somebody is near, or
as soon as its file is in the cache. The display says « Reprise… » meanwhile, then why when it
lasts. A link that doesn't load is tried again the same way. A video gone for good (deleted,
private, blocked in the country) says so and is left alone until somebody presses play/pause or
*Recharger*, or the server restarts. Each failure is logged with what `ffmpeg` or `yt-dlp` said.

## On the server

The server needs `curl`, `ffmpeg` and, for YouTube, `yt-dlp` (the same ones the voice server
uses). `frames/config.toml`, beside the world, is written with the defaults the first time:

| Key | Default | |
|---|---|---|
| `curl`, `ffmpeg`, `yt_dlp` | on the `PATH` | the programs |
| `picture_mb`, `video_mb` | 20, 300 | the largest picture and video downloaded |
| `download_seconds` | 120 | how long a download may take |
| `cache_mb` | 2000 | what the files kept in `frames/cache/` may weigh; the ones used longest ago go first |
| `video_minutes`, `fps` | 180, 10 | the longest a video plays, its frames a second |
| `blocked` | none | sites never fetched, comma separated (`example.com` and its subdomains, or an address) |

What a link may reach, checked by the server before anything is fetched (`src/address.rs`,
`src/fetch.rs`):

- `http://` and `https://` only, on ports 80, 443, 8080 or 8443, without a name or password;
- never the server itself or the home network: names like `localhost`, `*.local`, `*.lan`,
  `*.home`, `*.internal`, single-label names; addresses that are private, loopback, link-local,
  shared (CGNAT), multicast, reserved or documentation, in IPv4 and IPv6 (and IPv4 inside IPv6);
  a name must point at public addresses only;
- `curl` connects to the address checked and no other (`--resolve`), follows no redirect itself
  (each one is checked the same way, 5 at most), uses no proxy and no `.curlrc`, and stops past
  the size and the time;
- what comes is refused at once unless its first bytes are a picture's or a video's (a web
  page, an archive, a script are dropped), or when it passes its size;
- a failure that may pass (a timeout, a server error, a 429) is tried again after 2 then
  6 seconds; a 404 is not;
- `ffmpeg` reads only the file downloaded (`-protocol_whitelist file`), or for YouTube only the
  address `yt-dlp` gave; `yt-dlp` is given YouTube links only;
- a player changes a link at most once every 3 seconds, and only on the display whose menu they
  opened, in their own dimension.

## Limits

- **Textures.** Frames makes its textures once, 4 MiB of pixels in all: 2 large ones of 512 × 512
  and 9 small ones of 320 × 180. The displays that look largest on screen (their longest side
  over their distance) get the large ones, the others the small ones; past 11 displays in view
  the farthest show a dark screen until one goes. A display keeps its slot while it can, so
  nothing is sent again as the player walks about; out of sight, it keeps it until another
  display needs it, so its picture is there at once for a selfie.
- **Resolution.** A still picture: 512 pixels on its longest side (320 × 180 at most in a small
  slot). A video: its own shape, as many pixels as 384 × 216 (192 × 108 in a small slot),
  10 frames a second, in 16-bit colour. Each player is sent the size their slot shows, only for
  the videos they see: about 0.5 to 1 MB/s for a video in a large slot.
- Videos are decoded on the server, once, whoever watches: about one core's tenth each.
- Every YouTube video shown is downloaded whole into the voice server's cache, up to
  `video_minutes`; it plays from YouTube until then, and goes on from the file once it is there.
  A live, or any video without `voice_server`, only streams. A YouTube video is taken as 16:9: a vertical
  short shows within a 16:9 picture.
- Searching on YouTube needs `voice_server` (its `music::search`, as the phone's): without it the
  menu says the server can't. Four searches at most run at once, one per player.
- Pistons can't move displays. A picture larger than its block hangs past it, but only its
  block can be clicked.

## How it works

- `src/display.rs`: what a block keeps (its settings, what its link gave, where its video is).
- `src/address.rs`, `src/fetch.rs`, `src/cache.rs`: links checked, downloaded with `curl`, kept.
- `src/media.rs`: the server's slow work, on its own threads: a link loaded (downloaded or found
  on YouTube, then decoded), a video started. `Content` and `Video` are what a display can show:
  the place to add a new source (see below).
- `src/decode.rs`: `ffmpeg` and `yt-dlp`: a picture, what a file holds, a video's frames.
- `src/resume.rs`: a video's end told from a cut, and when what failed is tried again.
- `src/picture.rs`: pictures and frames as they travel (zlib, 16-bit colour for frames).
- `src/server.rs`: at the end of each level's tick, what its displays need: a link to load, a
  video to start or stop, its frames to the players who show it, a menu's settings.
- `src/slots.rs`, `src/client.rs`: the textures and which display has which; the drawing.
- `src/geometry.rs`, `src/facing.rs`: where a picture lies, turned with its block.
- `src/editor.rs`: the menu, its search, and the remote's panel. `src/proto.rs`: the messages.
- `src/projection.rs`: where a projector's picture lands: the first block on its beam's middle
  line, and the blocks flush with it that take the picture (`LevelRef::collision_boxes`, twice
  a second for each projector in sight, and at once when it is turned, zoomed or moved).
- `src/light.rs`: a lit projector's beam and the shadows on its picture: each box of a person
  seen from the lens, filled together row by row, only where the picture shows; `client.rs`
  draws them in `render_level_stage`, after the translucent blocks.
- `src/body.rs`: a person's boxes: as the animations mod drew them, when it is installed
  (`animations::drawn_parts`: bent elbows and knees, dances, oneself in the first person
  too); otherwise from the parts the game posed (`render_living_post`), or standing, swinging
  arms and legs as they walk, their body trailing their look as the game turns it (a client
  isn't told a player's body yaw), when it didn't draw them (oneself in the first person); the skin's outer layer (`player_skin`); the instruments worn on the chest, by the
  elements of their item models, read from the game's resources (`resource`).
- `src/card.rs`: the test cards of `/cadres test`.
- `src/voice.rs`: the sound, through `voice_server` (`music::play_file`, `play_for`,
  `set_source`, `set_volume`, `set_distance`) and its cache, each display on a channel of its own; the
  search (`music::search`).

Messages (`proto.rs`): `frames:open`, `frames:state`, `frames:piece` (a still picture in pieces of
192 KB), `frames:frame`, `frames:found` (server to client); `frames:save`, `frames:control`,
`frames:want`, `frames:watch`, `frames:search` (client to server). The server takes a save or a button only for the display
whose menu or remote it last opened for that player.

Textures are drawn by `scripts/dessiner-cadres.py`.

```sh
scripts/sdk.sh both/frames
cd both/frames && cargo test
```

## Next: a phone's screen on a television

Not built yet. The plan, so the smartphone mod can stream its screen to a display:

- Frames gains a public API, on the server, which smartphone calls through `if_installed!`
  (frames an optional dependency of smartphone, `frames = { version = "^0.2", optional = true }`):

  ```rust
  pub mod feeds {
      /// `owner` starts showing their phone's screen; displays may choose it.
      pub fn publish(owner: u128, title: &str);
      /// A frame of it, RGB565 and zlib as smartphone already sends its video calls.
      pub fn frame(owner: u128, width: u16, height: u16, bytes: Vec<u8>);
      pub fn end(owner: u128);
  }
  ```

- A third kind of video, `Video::Feed(owner)` in `media.rs`, beside `File` and `YouTube`: its
  frames come from `feeds::frame` rather than from `ffmpeg`, and go to the players who show it
  exactly as a video's do (`server.rs`, `play`), scaled to their slot.
- In the menu, a *Téléphone* button lists the phones published nearby; the phone's owner says
  yes on their phone first, and can stop it there.
- The sound stays the phone's own (smartphone already plays it through `voice_server`), with the
  television as its source while it is shown there.
