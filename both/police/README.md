# Police

Police officers who come when a player calls them. Installed on the server and on each player's
game (`side = "both"`): the officers are entity types of this mod, drawn by the client as people
in uniform.

- Dialing **17** on the smartphone (or `/police [player]`, for operators) sends a patrol: four
  officers appear about 30 blocks away, on solid ground (no water, lava or fire; closer when
  nothing fits that far), and walk to the caller.
- They stand around the caller for two minutes, looking at them, follow if the caller walks
  away, then walk back where they came from and vanish. A caller who leaves the game or the
  dimension sends them away at once.
- They attack no one, can't be hurt (outside creative), led on a lead, put in a boat or traded
  with. They are never saved with the world: a restart leaves none behind.
- One patrol per player at a time; once it has left, the player waits a minute before calling
  again.
- Four officers, each with a skin of their own: `assets/police/textures/entity/officer_1.png` to
  `_4`, drawn by `scripts/dessiner-policiers.py`.

## Settings

`config/police.toml`, beside `server.properties`, written with the defaults on the first start:
`number` (`"17"`), `officers` (1 to 8), `distance` (blocks), `stay_seconds`, `cooldown_seconds`.

## For other mods

```rust
police::dispatch(player_uuid)?; // Err: a sentence for the player, in French
police::number();               // "17", what the phone dials
```

## How it works

Each officer type (`data/police/horizon/entity_type/officer_N.json`) copies the wandering trader's
class: a mob with vanilla navigation. The mod takes away its goals but floating and looking at
players, and walks it with `move_to`. The client draws it with a player's model and the type's skin
(a registered entity renderer), its arms and legs swinging with its walk as a player's do.
