# Smartphone

A phone for every player, GTA style. Installed on the server and on each player's game
(`side = "both"`): a player without it, or with another version, is refused at join, by name.

- Every player gets a phone the first time they join; `/smartphone` gives one to a player who has none.
- Use key with the phone in hand, or the up arrow anywhere (Options > Controls > Smartphone),
  takes it out: it slides up at the bottom right, with the time, the player's number, unread badges
  and seven apps. The world behind stays as it is: no grey veil, no blur. The home button under the
  screen (a little house in a light ring) lights up under the mouse.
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
  bubbles and a field to type in (Enter sends, 200 characters at most). Photos sent show in it as
  thumbnails, texts and photos in one thread; a click shows the photo full screen. Sending a photo
  opens the conversation.
- **Appel**: a keypad to call a number; ringing (OK / X), calling, and in call with its length.
  On a call, « + Ajouter » picks a contact whose phone rings in turn: up to 8 on a call, everyone
  listed, joined or ringing. Quitting leaves the others on the line; the call ends when one is
  left with nobody ringing. Nobody answering for 30 s is a missed call; leaving the game, or
  dropping the phone (Q, a chest, death: no phone on the player for a second), hangs up.
- **Localiser**: asks a contact to share their position. They get a notification and accept or
  refuse in the app (unanswered, the request goes after 2 minutes); either can stop at any time,
  and leaving the game stops it. While it lasts an arrow at the top of the screen points to them,
  with the distance (`Musos · 143 blocs`), or says which dimension they are in. Positions come
  twice a second, only for accepted pairs.
- **Musique**: a field for a YouTube link or words to look for, the results (title, length),
  what plays, and Stop. The server plays it where the player stands (the `voice_server` mod,
  through the voice chat): the player and everyone near hear it.
- Texts, photos and missed calls reach players who are away when they come back. Notifications
  slide in at the bottom right (beside the phone when it is out), three at most, with the app's
  icon, who, a line of text or the photo; a call rings until answered, as a card there, and a
  call going shows as a green pill with its length and who is on it. Something unread puts a red
  dot on the phone's icon, in the hotbar and the inventory.
- The phone stays in the main hand: the swap-hands key doesn't move it.

### Voice and music

The optional dependency `voice_server` 0.3 (`horizon-mod.toml`): when that mod is installed on the
server, everyone on a call hears the others wherever they are, and the music app plays
(`src/voice.rs`; its searches wait for `yt-dlp`, on a thread of their own). Without it calls ring
and connect silently, and the music app says the server can't play.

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
  contacts, texts and photos sent. `src/calls.rs`: the calls' states, any number on a call.
  `src/locate.rs`: who sees whom. `src/voice.rs`: the voice of calls, and music.
- `src/png.rs`, `src/image.rs`: pictures, and the fisheye.
- `assets/`, `data/`: the item, its model (body, raised screen, camera bump, buttons) and its 32 x 32
  texture (`scripts/dessiner-smartphone.py` draws it).

`Cargo.lock` keeps the versions the prebuilt game uses (`miniz_oxide` 0.8.9 with `simd`): commit the
one `native-build` leaves, not one a `cargo` command on the Mac rewrites.
