# Smartphone

A phone for every player, GTA style. Installed on the server and on each player's game
(`side = "both"`): a player without it, or with another version, is refused at join, by name.

- Every player gets a phone the first time they join; `/smartphone` gives one to a player who has none.
- Use key with the phone in hand, or the up arrow anywhere (Options > Controls > Smartphone),
  takes it out: it slides up at the bottom right, with the time, the new photos' badge and three apps.
- **Photo**: the phone goes away, a viewfinder shows and the HUD hides. Left click takes a real
  screenshot (no file in `screenshots/`), right click goes to the gallery, Escape leaves.
- **Galerie**: the player's photos, taken and received, newest first. A photo opens large; click it
  for full screen. Envoyer, Supprimer (only from one's own phone), arrows for the next ones.
- **Contacts**: the players online. Pick one, then a photo, and it lands in their gallery with a
  notice.
- The phone stays in the main hand: the swap-hands key doesn't move it.

## How it works

The client takes the screenshot, keeps the middle 16:9 of it at 640 x 360, and sends it as a PNG in
30 KB pieces (vanilla's limit for what a client sends). The server checks it reads as a picture and
keeps it beside the world, in `smartphone/`:

- `photos/<id>.png`, the photos, readable anywhere;
- `index.json`: each photo's author, date and recipients, each player's deleted and new photos.

Phones ask the server for the photos they show (one PNG per message) and turn them into textures:
thumbnails 128 x 72, the open photo 640 x 360.

## Files

- `src/lib.rs`: the hooks and the channels; `server.rs` and `client.rs`, each half.
- `src/ui.rs`: the phone's screen as a list of places to draw and click, testable without a game.
- `src/proto.rs`: the messages. `src/store.rs`: the galleries. `src/png.rs`, `src/image.rs`: pictures.
- `assets/`, `data/`: the item, its model and texture (`scripts/dessiner-smartphone.py` draws it).

`Cargo.lock` keeps the versions the prebuilt game uses (`miniz_oxide` 0.8.9 with `simd`): commit the
one `native-build` leaves, not one a `cargo` command on the Mac rewrites.
