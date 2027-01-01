# Spawn Guard

Explosions break nothing at the world spawn. Installed on the server only (`side = "server"`):
players need nothing.

- A square around the spawn, to the block: 48 blocks each way by default, the size of the hub's
  square.
- Blocks, item frames, paintings and armor stands stay, wherever the explosion starts. Players and
  mobs are hurt as usual.
- Players build and break there as anywhere else. The game has a guard of its own against that,
  `spawn-protection` in `server.properties` (16 blocks by default, 0 for none).
- It follows `/setworldspawn`.

## Settings

`config/spawn_guard.toml`, beside `server.properties`, written with the defaults on the first start:
`radius` (48; 0 turns it off) and `depth` (14, how far below the spawn block; everything above is
guarded).
