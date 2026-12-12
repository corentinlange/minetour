# Minetour

The mods we play with on our [Horizon](https://playhorizon.dev) server (Minecraft Java 26.3 in Rust):
proximity voice chat in game and a smartphone to take real screenshots and send them to friends.

## Play

You need the Horizon launcher and a Minecraft Java account.

1. In the launcher, open **Mods**, pick the **Mods** type and a Horizon instance.
2. Under the search, in **Add a native mod from GitHub**, paste
   `https://github.com/corentinlange/minetour` and install all its mods.
3. Join the server. Updates: **Check for updates** on the same page, then rejoin.

Or from a terminal:

```sh
horizon-launcher mods add-github https://github.com/corentinlange/minetour --all --trust-native-code
```

These are native mods: they run with full access to your computer, like any native mod. Read the
source first if you don't know us.

## Mods

| Folder | Mod | Side |
|---|---|---|
| `client/voice-chat` | [Voice Chat](https://github.com/JKearnsl/voice-chat) by JKearnsl, proximity voice chat (Simple Voice Chat protocol) | client |
| `server/voice-server` | Voice Server: the server side of that voice chat | server |
| `server/fast-leaf-decay` | Fast Leaf Decay: leaves fall within a second or two once their tree's trunk is cut | server |
| `both/smartphone` | Smartphone: photos, messages, video messages, video calls, music and videos | both |
| `both/police` | Police: officers who walk up to whoever dials 17 on the phone (or `/police`), stay two minutes, then leave | both |

`both` mods are checked when you join: a player without the server's version is refused, with the
mod's name. `resourcepacks/mamapack` is the resource pack the server offers on join.

## Develop

Each mod pins the Horizon build it is made for (`[native]` in `horizon-mod.toml`). CI fetches that
build's public mod SDK (`scripts/sdk.sh`) and runs rustfmt, clippy and the tests of every mod.
A tag `vX.Y.Z` publishes a release, which players' launchers follow.

```sh
scripts/sdk.sh both/smartphone            # SDK into both/smartphone/.horizon/sdk
cd both/smartphone && cargo test
```

A server or `both` mod's `Cargo.lock` must use the versions of the prebuilt server engine, or the
launcher's `native-build` refuses it ("moved or changed its dependency graph"). Commit the lock
`native-build` leaves, not one rewritten by a plain `cargo` run.

## Licence

MIT, see each mod's `LICENSE`. Voice Chat is JKearnsl's work under MIT, vendored with its own
licence and Opus's (`COPYING.OPUS`).
