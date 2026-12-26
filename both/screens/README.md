# Screens

Screen blocks that join into big screens, and show a leaderboard of the players' stats, a
title and a few lines of text, who is online or the time of day. Installed on the server and on
each player's game (`side = "both"`): the server joins the blocks into screens, works out what
they show and keeps their settings in the blocks; each game draws them and shows their menu.

## In the game

- **Écran**, in the creative tab *Écrans*, or crafted: 2 screens from 4 iron nuggets, 4 glass
  panes and a redstone dust (`IGI / GRG / IGI`). It breaks by hand and drops itself.
- Placed against a wall, it faces the player; looking down (more than 50°) it lies on the floor,
  looking up it hangs from the ceiling, its top away from the player. Placed beside another
  screen, on the same wall, it faces the same way.
- Screens side by side on the same wall (or floor, or ceiling), facing the same way, join into
  one rectangle, up to 8 blocks wide and 6 high. An L or a bigger wall is cut into rectangles
  from the top left: the widest row first, then as many rows under it as are whole. Breaking a
  block cuts its screen again the same way. A joined screen keeps the settings most of its
  blocks had (new blocks don't count).
- **Right click** (empty hand or any item but a dye or a screen) opens the menu, for everybody:
  - *Classement*: a leaderboard, chosen with the *Classement : …* button (each click the next
    one), with an optional title (else the board's own). The ten best, highest first, with a
    bar each as long as their value; gold, silver and bronze ranks.
  - *Texte*: a title and up to 4 lines (32 and 40 characters).
  - *Joueurs*: who is online, with an optional title.
  - *Heure*: the world's time (`14:05`), the day (`Jour 12`) and an optional title.
  - *Fond* and *Texte*: the background and the text's colour, each click the next of the 16 dyes'
    colours (and the screen's own dark blue).
  - *Enregistrer* sends it to the server, which changes every block of the screen; *Annuler* or
    Escape closes the menu.
- **A dye**: right click colours the background; sneak and right click colours the text.
- Sneaking with anything but a dye does what it does anywhere (place a block against the screen).
- The screen is lit from within: as bright at night as by day. Text is drawn by the game's font,
  as signs are, so it is sharp at any size; it grows with the screen (a letter about two thirds of
  a block high at most). Big screens are drawn from 128 blocks away.

Built-in leaderboards (the game's own stats): *Temps de jeu*, *Morts*, *Monstres tués*,
*Sauts*, *Distance à pied*. The game knows the stats of the players online only, so the last
ones seen of everybody are kept in `screens/scores.tsv` in the server's folder (written every
5 minutes and when it stops), and the boards rank those who left too.

With the `instruments` mod (0.1.24 or later) installed, screens adds its boards: *Temps de
musique* (all instruments together), one per instrument (*Trompette*, *Trombone*, *Euphonium*,
*Soubassophone*, *Saxophone alto*, *Caisse claire*, *Grosse caisse*, and from `instruments` 0.1.18
*Saxophone ténor*, *Saxophone baryton*, *Mellophone*, *Flûte*, *Clarinette*, *Marimba*), *Bières
bues*, *Record de teuf* (each player's best) and *Records par morceau* (each tune's best teuf and
who made it).
Players with none of it are left out.

**Trying it out**: `/screens essai` (operators) adds three trial boards with made-up players
whose values grow every second, *Temps de musique (essai)*, *Trompette (essai)* and *Bières
bues (essai)*; again takes them away.

## For other mods

A mod gives a leaderboard with one call, on the server, from `server_started` or later:

```rust
/// One row per player, as (name, value, text), in any order.
pub type Rows = fn(&dyn ServerHost) -> Vec<(String, u64, String)>;

pub fn register_board(id: &str, title: &str, rows: Rows);
pub fn remove_board(id: &str);
/// "45 s", "12 min", "3 h 05": a time as the boards show it.
pub fn format_duration(seconds: u64) -> String;
```

- `id` is the board's identity, saved in the screens that show it: `mymod:something`. A second
  call with the same id replaces the board.
- `title` is what the menu and the screen call it, in French.
- `rows` is called on the server about once a second for each screen showing the board (not at
  all when none does). It returns a row for each player: `name`, `value` (what ranks them,
  highest first) and `text` (what the screen writes, `"2 h 15"`). The screen keeps the ten best;
  ties go by name. Leave out the players with nothing.

As an optional dependency, in the other mod's `horizon-mod.toml` and `Cargo.toml`:

```toml
[dependencies]
screens = { version = "^0.1", optional = true }
```

```toml
[lints.rust]
unexpected_cfgs = { level = "warn", check-cfg = ['cfg(feature, values("screens"))'] }
```

```rust
fn server_started(&self, host: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
    mod_api::if_installed!(host, screens, {
        screens::register_board("mymod:fish", "Poissons pêchés", fish);
    });
}

fn fish(host: &dyn ServerHost) -> Vec<(String, u64, String)> { ... }
```

The instruments' boards go the other way: screens depends on `instruments` (optional,
`^0.1.24`) and reads `instruments::player_stats(host)` and `tune_records(host)` (`src/instruments.rs`), so instruments
needs nothing of screens.

## How it works

- `src/plane.rs`: the geometry. A block's `facing` (6 ways) and `top` (for the floor and
  ceiling) give the screen's right and up; the blocks of one wall are cut into rectangles there.
- `src/screen.rs`: what a block keeps in its block entity: the screen's size, the block's
  column and row in it, the settings, and what the top-left block shows (a leaderboard's rows,
  the names online).
- `src/server.rs`: joins the blocks again at the end of the level's tick after a screen block is
  placed or broken; the top-left block of a live screen works out what it shows once a second
  and sends it only when it changed.
- `src/layout.rs`: the screen's rectangles and lines of text, in blocks, the text as big as fits.
- `src/client.rs`: draws them on the top-left block's front for the whole screen, and the menu.
- `src/proto.rs`: the menu's two messages, `screens:open` (server to client) and
  `screens:save` (client to server; the server takes it only for the screen whose menu it last
  opened for that player, in their dimension).

Hooks and calls used, as the pinned SDK documents them (`horizon-mod-vocab`):

| What | Where |
|---|---|
| Drawing on the block: `BlockEntityPart::block_entity_submit`, and its `BlockEntityDrawContext`: `rotate_about`, `translate`, `scale`, `set_light`, `quad` (a sprite of the block atlas, tinted), `text` and `text_width` (the game's font in the world, as a sign), `keep` (the geometry kept until the block entity changes) | `src/hooks/block_entity_submit.rs`, `src/host/draw.rs` |
| The whole screen culled as one: `block_entity_render_bounding_box`, `block_entity_view_distance` | `src/hooks/block_entity_render_bounding_box.rs`, `src/hooks/block_entity_view_distance.rs` |
| The block's data to clients: `block_entity_update_tag` (the client merges it into its copy, so every key is always written), `BlockEntityRef::replace_data`, `block_entity_sync` (sent at the start of the next tick) | `src/hooks/block_entity_update_tag.rs`, `src/host/block_entities.rs` |
| Live screens: `block_entity_ticks`, `block_entity_tick` with `BlockEntityTickReply::Unchanged` when nothing changed | `src/hooks/block_entity_tick.rs`, `src/block/types.rs` |
| Joining: `on_block_state_change` (placed or broken, read-only level), then `level_tick_post` (where blocks can be written), `LevelRef::block` and `block_property` | `src/hooks/on_block_state_change.rs`, `src/hooks/level_tick_post.rs` |
| Placement: `state_for_placement` (`PlacementContext`: `hit_pos`, `yaw`, `pitch`) | `src/hooks/state_for_placement.rs`, `src/world/snapshots.rs` |
| The click: `right_click_block`, on both sides, cancelled with `InteractionResult::Success` | `src/hooks/right_click_block.rs` |
| The menu: `mod_screen_open`, `screen_render_post` and the `screen_*_pre` input hooks, `client::widgets` | `src/host/screens.rs` |
| Messages: `payload_handlers`, `PlayerRef::send_payload`, `send_payload_to_server` | |
| Stats: `PlayerRef::stat(host, StatType::Custom, "minecraft:play_time")`; the clock: `LevelRef::day_time` on the client | |
| The block itself: `data/screens/horizon/block/screen.json` (a template, two declared state properties `facing` and `top`), as `docs/modding/src/how-to/content-mods.md` describes | |

## Files

- `assets/screens/textures/block/`: the front, the sides and a plain white (tinted for each
  rectangle), drawn by `scripts/dessiner-ecrans.py`.
- `assets/screens/blockstates/screen.json`: the 24 states turn one model, `orientable` with
  the front on the north face.

```sh
scripts/sdk.sh both/screens
cd both/screens && cargo test
```

## Limits

- One screen is at most 8 × 6; a bigger wall is several screens, each with its own settings.
- A screen lies flat on one face of its blocks: no curved or corner screens. Pistons can't
  move screen blocks.
- The built-in boards rank only players seen online since the mod was installed.
- A leaderboard shows 10 rows at most, fewer on a low screen (3 on a screen 1 high).
- The text is the game's font: a player's name or a line too long is drawn smaller, never cut.
