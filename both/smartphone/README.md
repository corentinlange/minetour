# Smartphone

A phone for every player, GTA style. Installed on the server and on each player's game
(`side = "both"`): a player without it, or with another version, is refused at join, by name.

- Every player gets a phone the first time they join; `/smartphone` gives one to a player who has none.
- Use key with the phone in hand, or the up arrow anywhere (Options > Controls > Smartphone),
  takes it out: it slides up at the bottom right, with the time, the player's number, unread badges
  and five apps.
- Every player has a phone number, four random digits, unique and kept with the world.
- **Photo**: the phone goes away, a viewfinder shows and the HUD hides. Left click takes a real
  screenshot (no file in `screenshots/`) and goes back to the gallery on the new photo; right click
  goes to the gallery, Escape leaves. The wheel zooms (up to x8, the game's field of view). R turns
  to the front camera (the game's front third-person view, held at arm's length): there the wheel
  adds a fisheye in 5 % steps, a field of view up to 35 degrees wider on screen (110 at most) and a
  gentle barrel distortion on the photo.
- **Galerie**: the player's photos, taken and received, newest first. A photo opens large; click it
  for full screen. Envoyer, Supprimer (only from one's own phone), arrows for the next ones.
- **Contacts**: added by number on a keypad (the owner's name shows once the four digits are in).
  A contact can be texted, called, sent a photo, or removed.
- **Messages**: the conversations, latest first, with unread counts; a conversation shows the
  bubbles and a field to type in (Enter sends, 200 characters at most).
- **Appel**: a keypad to call a number; ringing (Décrocher / Refuser), calling, and in call with
  its length. Nobody answering for 30 s ends it as a missed call; leaving the game hangs up.
- Texts, photos and missed calls reach players who are away when they come back. A notification
  (banner and sound) shows whether the phone is out or not; a call rings until answered.
- The phone stays in the main hand: the swap-hands key doesn't move it.

### Voice

The optional dependency `voice_server` (`horizon-mod.toml`): when that mod is installed on the
server, a call picked up lets both players hear each other wherever they are (`src/call_voice.rs`).
Without it calls ring and connect, silently.

## How it works

The client takes the screenshot, keeps the middle 16:9 of it at 640 x 360, and sends it as a PNG in
30 KB pieces (vanilla's limit for what a client sends). The server checks it reads as a picture and
keeps it beside the world, in `smartphone/`:

- `photos/<id>.png`, the photos, readable anywhere;
- `index.json`: each photo's author, date and recipients; each player's deleted and new photos,
  number, contacts and unread messages; the messages.

Phones ask the server for the photos they show (one PNG per message) and turn them into textures:
thumbnails 128 x 72, the open photo 640 x 360.

## Files

- `src/lib.rs`: the hooks and the channels; `server.rs` and `client.rs`, each half.
- `src/ui.rs`: the phone's screen as a list of places to draw and click, testable without a game.
- `src/proto.rs`: the messages between client and server. `src/store.rs`: galleries, numbers,
  contacts and texts. `src/calls.rs`: the calls' states. `src/call_voice.rs`: the voice of a call.
- `src/png.rs`, `src/image.rs`: pictures, and the fisheye.
- `assets/`, `data/`: the item, its model and texture (`scripts/dessiner-smartphone.py` draws it).

`Cargo.lock` keeps the versions the prebuilt game uses (`miniz_oxide` 0.8.9 with `simd`): commit the
one `native-build` leaves, not one a `cargo` command on the Mac rewrites.
