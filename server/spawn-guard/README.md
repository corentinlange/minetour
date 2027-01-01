# Spawn Guard

Nobody breaks, places or blows up blocks at the world spawn. Installed on the server only
(`side = "server"`): players need nothing.

- A square around the spawn, to the block: 48 blocks each way by default, the size of the hub's
  square. The next block out is free to build on.
- Breaking, placing, buckets, fire, bone meal, item frames and paintings, tools that change a block,
  endermen and withers: refused, and a player is told why.
- Explosions break nothing there, wherever they start. Players and mobs are hurt as usual.
- Doors, buttons, chests and shopkeepers work as usual. A tent thrown there still folds.
- A player in creative builds as they like.
- It follows `/setworldspawn`.

## Settings

`config/spawn_guard.toml`, beside `server.properties`, written with the defaults on the first start:
`radius` (48; 0 turns it off) and `depth` (14, how far below the spawn block; everything above is
guarded).
