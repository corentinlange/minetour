# Spawn Guard

Explosions break nothing around the world spawn. Installed on the server only
(`side = "server"`): players need nothing.

- TNT, creepers, beds, end crystals: whatever explodes, and wherever it stands, the blocks within
  the radius stay, at any height. Nothing catches fire from the blast there either.
- Item frames, paintings and armor stands stay too.
- Players and mobs are hurt and pushed as usual.
- It follows `/setworldspawn`.

## Settings

`config/spawn_guard.toml`, beside `server.properties`, written with the defaults on the first start:
`radius` (80), how many blocks to the north, south, east and west of the spawn are guarded; 0 turns it
off.
