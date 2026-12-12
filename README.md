# Minetour

## Download the launcher

Download it once, it never needs updating (details in [Play](#play)):

- **Windows**: [minetour-launcher-windows.exe](https://github.com/corentinlange/minetour/releases/latest/download/minetour-launcher-windows.exe). First launch: SmartScreen, **More info > Run anyway**.
- **macOS**: [minetour-launcher-macos.zip](https://github.com/corentinlange/minetour/releases/latest/download/minetour-launcher-macos.zip), unzip and move **Minetour** to Applications. First launch: **Done**, then **System Settings > Privacy & Security > Open Anyway**.
- **Linux**: [minetour-launcher-linux](https://github.com/corentinlange/minetour/releases/latest/download/minetour-launcher-linux), then `chmod +x minetour-launcher-linux`.

The mods we play with on our [Horizon](https://playhorizon.dev) server (Minecraft Java 26.3 in Rust):
proximity voice chat in game and a smartphone to take real screenshots and send them to friends.

## Play

You need the [Horizon launcher](https://playhorizon.dev) and a Minecraft Java account.

### With the Minetour launcher

A small app that does it all with one button, **Jouer**: it finds the Horizon launcher, has you sign
in to Microsoft there if needed, makes a "Minetour" instance, installs every mod of this repository
(new ones too), builds them and joins our server. Your Microsoft sign-in stays in Horizon's launcher.

You download it once and never update it: at every **Jouer** it reads again from this repository
what may change (the mods, the Horizon version they are made for, and `launcher/minetour.json`).

1. Download it once ([links above](#download-the-launcher), always the latest release):
   - macOS: `minetour-launcher-macos.zip`, unzip it and move **Minetour** to Applications.
   - Windows: `minetour-launcher-windows.exe`, put it anywhere (your Desktop is fine).
   - Linux: `minetour-launcher-linux`, then `chmod +x minetour-launcher-linux`.
2. Open it. The apps aren't signed, so the first time:
   - macOS says it can't check the app: click **Done**, then open **System Settings > Privacy &
     Security**, scroll down to "Minetour was blocked" and click **Open Anyway**.
   - Windows SmartScreen says it protected your PC: click **More info**, then **Run anyway**.
3. Accept the native-code notice, then **Jouer**. On macOS, allow the microphone when asked, for
   voice chat.

If GitHub can't be reached (or limits requests), the app says so and offers to retry, or to play
with the mods already installed. Nothing needs administrator rights; its few settings are kept in
your user folder.

`launcher/minetour.json` is read from the `main` branch: `server` (`host` or `host:port`; without
the file, `minetour.mamahub.fr`), optional `horizon_version` (forces `native-build --version`) and
optional `message` (a notice shown to players, in French). Other fields are ignored, so new ones
can be added without breaking the launchers already downloaded.

Options: `--dry-run` prints the Horizon launcher commands that would change something instead of
running them, `--no-play` stops before starting the game, `--headless` runs without a window,
`--installed-only` skips fetching the mods. For maintainers' tests: `MINETOUR_SERVER` replaces the
server; a locally built Horizon is set with `--version` and the developer SDK in **Réglages >
Avancé**, or `MINETOUR_HORIZON_VERSION` and `HORIZON_LAUNCHER_DEVELOPER_SDK`. The app is built in
`launcher/` (`scripts/macos-app.sh` makes the macOS one).

### By hand

1. In the Horizon launcher, open **Mods**, pick the **Mods** type and a Horizon instance.
2. Under the search, in **Add a native mod from GitHub**, paste
   `https://github.com/corentinlange/minetour` and install all its mods.
3. Join the server. Updates: **Check for updates** on the same page, then rejoin (it doesn't add
   mods that were added to the repository later: install from the link again for those).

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
| `both/police` | Police: officers who walk up to whoever calls them, stay two minutes, then leave, and hit back with their batons; also a delivery courier and a brass band | both |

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
