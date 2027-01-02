# Minetour

## Download the launcher

Download it once, it updates itself (details in [Play](#play)):

- **Windows**: [minetour-launcher-windows.exe](https://github.com/corentinlange/minetour/releases/latest/download/minetour-launcher-windows.exe). First launch: SmartScreen, **More info > Run anyway**.
- **macOS**: [minetour-launcher-macos.zip](https://github.com/corentinlange/minetour/releases/latest/download/minetour-launcher-macos.zip), unzip and move **Minetour** to Applications. First launch: **Done**, then **System Settings > Privacy & Security > Open Anyway**.
- **Linux**: [minetour-launcher-linux](https://github.com/corentinlange/minetour/releases/latest/download/minetour-launcher-linux), then `chmod +x minetour-launcher-linux`.

The mods we play with on our [Horizon](https://playhorizon.dev) server (Minecraft Java 26.4.1 in Rust):
proximity voice chat in game and a smartphone to take real screenshots and send them to friends.

## Play

You need a Minecraft Java account and the [Horizon launcher](https://playhorizon.dev), which the
Minetour launcher installs for you if it's missing.

### With the Minetour launcher

A small app that does it all with one button, **Jouer**: it finds the Horizon launcher (or installs
it, see below), has you sign
in to Microsoft there if needed, makes a "Minetour" instance, installs every mod of this repository
(new ones too), builds them and joins our server. Your Microsoft sign-in stays in Horizon's launcher.

You download it once: at every **Jouer** it reads again from this repository what may change (the
mods, the Horizon version they are made for, and `launcher/minetour.json`), and when a newer
release of the app itself is out, it replaces itself with it and restarts, without asking ("Mise à
jour du launcher…"). Each release file's SHA-256 is published beside it (`<file>.sha256`) and
checked first. On macOS the app isn't signed, so after such an update macOS may ask again for the
microphone.

While its window stays open (minimized is fine), it also looks for new mods and a new launcher by
itself: every 2 minutes for the test version, every 10 minutes otherwise. It never uses GitHub's
API for that (60 requests an hour per address, shared by a household): the test version's commit
comes from git's list of refs (about 3 kB), the latest release from the redirect of its page, at
most every 10 minutes; when GitHub limits requests or can't be reached, it waits longer, up to an
hour. Mods the app installed before are updated and built at once when the game isn't running, so
**Jouer** is ready with the latest. During a game nothing is replaced: the window says "Nouvelle
version des mods : relance le jeu" (with a notification on macOS and Linux, a bouncing or flashing
icon everywhere), and updates them as soon as the game ends. If the server refused the game for
having other mods, it says so, updates them and offers **Rejouer**. A new launcher is put in place
at once and restarts when nothing runs. Closed, it does nothing: the next start catches up.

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

**Microsoft account**: the first **Jouer** signs you in, once, with the Horizon launcher's code: the
app shows the code in big letters (already copied, paste it), opens Microsoft's page and goes on
by itself once you have signed in there. If the code expires or the sign-in fails, it says why in
French, with **Nouveau code**. Top right, the window shows the account the game plays as
("Connecté : name") and its head, as the Horizon launcher does, or "Pas connecté". It reads only names, UUIDs
and skin links from the Horizon launcher's `accounts.json` (the tokens are in the system keychain,
never read). The head is the face of the skin from `textures.minecraft.net` (or the one Mojang's
session server lists), kept in the app's folder (`heads/`) so it shows offline; without one, the
player's default skin from the game files Horizon prepared. With several accounts, **Changer de
compte** picks the one that plays (`horizon-launcher account select`).

**Multiplayer list**: before the game starts, the server is added to the instance's Multiplayer
list ("Minetour", or "Minetour (test)" for the test version) if it isn't there, so a player who
lost the connection joins again from the game. The Horizon launcher writes it (`multiplayer add`,
at the end of the list); an entry of that name with an older address is replaced, the other
servers are left alone, and a `servers.dat` that doesn't read is not touched.

**Shader pack**: the first time an instance is played, the app installs
[Softlight](https://playhorizon.dev/mods/softlight) (a light Horizon shader pack by liqttt,
adapted from TheCMK's Mellow, MIT or Apache-2.0) from Horizon's registry, which the Horizon
launcher checks against the registry's SHA-256 (`mods install softlight --source horizon`), and
turns it on unless another shader pack already runs. After that it is only updated (`mods
update`): a player who turns it off, picks another pack or removes it keeps that choice. The
instances that got it once are listed in `shader.json` in the app's folder. On a weak GPU, set
its **Bloom** to 0 (Options > Video Settings > Shaders > Shader Packs > Softlight).

**Horizon version**: the app sets up itself the Horizon the mods are made for, rather than leaving
the choice to the Horizon launcher, which refuses SDKs newer than itself. Once per Horizon version
(about 350 MB to download, then about 2.5 GB on disk), it takes from Horizon's own site that
commit's Nightly for this computer and the compiled slices (`runtime`, `api`, `engine`) of its mod
SDK, checks each file against Horizon's signed release list (Ed25519, then each file's SHA-256),
installs the Nightly in the Horizon launcher as a local developer build and keeps the SDK in the
app's folder (`horizon-official/<commit>`), which `native-build` then compiles the mods against
(`HORIZON_LAUNCHER_DEVELOPER_SDK`). Horizon publishes that SDK for Windows x64, Linux x64 and Apple
silicon Macs (M1 and later): on an Intel Mac or a Windows ARM PC the app says the mods can't be
built there. The Horizon launcher still reads the mods' content itself: content fields newer than
it are refused, and the app says so. It runs with `HORIZON_LAUNCHER_NO_SELF_UPDATE=1`.

**Macs**: when Horizon publishes no macOS game or SDK of the Horizon version the mods are made for
(11cd443), the app downloads ours once per Horizon version (about 350 MB, then about 1.5 GB on
disk), from this repository's `horizon-macos-<commit>` release, and installs it in the same way.

**Disk space**: after each successful build, the app removes the builds it had made that are no
longer used, and shows the space freed. Each instance keeps the build it plays and the one before.
Once no installed version uses a Horizon version the app had set up, its developer build, its SDK,
its source and what was compiled for it go too; what the next update builds with stays. The app
only removes its own: the builds it recorded in `builds.json` in its folder, or, for older ones,
those made of exactly Minetour's mods on a Horizon it installed. Versions go through
`horizon-launcher remove`, which refuses one in use. Nothing is removed while a game or a build
runs; what can't be removed is written in the log and tried again after the next build. With
`--dry-run` the app only lists what would go.

**No Horizon launcher**: the app downloads the latest one from Horizon's own site
(`dl.playhorizon.dev`), checks it against Horizon's signed release list (Ed25519) and installs it
for you alone, without administrator rights: `~/Applications/Horizon.app` on macOS,
`~/.local/bin/horizon-launcher` on Linux, Horizon's installer (`setup --quiet`) on Windows, into
`%LOCALAPPDATA%\Programs\Horizon Launcher`. Then you sign in to Microsoft as usual.

**Test version**: above **Jouer**, **Version** switches between **Minetour** and **Minetour
(test)**, and the app remembers the choice. The test version plays the mods of the `dev`
prerelease (main's latest commit, see [Develop](#develop)) on the test server, in its own Horizon
instance, "Minetour (test)": its mods, options and worlds never mix with Minetour's, and back on
**Minetour** you play exactly the release's mods. Every click reads which commit `dev` is at, so a
new one is picked up at once, and the open window looks for it every 2 minutes. Both instance
names can be changed in **Réglages**.

If GitHub can't be reached (or limits requests), the app says so and offers to retry, or to play
with the mods already installed. The Horizon versions a release's (or a commit's) mods are made
for never change, so they are read once and kept (`pins.json`): when nothing changed, "Vérification
des mises à jour…" takes a fraction of a second. Nothing needs administrator rights; its few settings are kept in
your user folder.

`launcher/minetour.json` is read from the `main` branch: `server` (`host` or `host:port`; without
the file, `minetour.fr:25566`), `test_server`, the test version's (without it,
`dev.minetour.fr:25567`; Horizon reads no SRV records, so give the port), optional
`horizon_version` (forces `native-build --version`), optional `message` (a notice shown to
players, in French) and optional `theme`, the window's look:

```json
"theme": {
  "accent": "#7cb36b", "background": "#1d2b1f", "text": "#f2efe6", "secondary": "#b9c4b0",
  "logo": "https://…/logo.png", "background_image": "https://…/background.png",
  "title": "Minetour", "subtitle": "…", "news": "…"
}
```

Every field is optional; colors are `#rrggbb`, pictures are HTTPS links to PNGs (4 MB and
4096×4096 at most, kept on disk by link). A value that doesn't read is ignored and the default
(Minetour's dark green) stays. The theme is read at start and at every **Jouer**. Other fields are
ignored, so new ones can be added without breaking the launchers already downloaded.

Options: `--dry-run` prints the Horizon launcher commands that would change something instead of
running them, `--no-play` stops before starting the game (and doesn't check the Microsoft
account, which only playing needs, unless no Minecraft is installed to prepare from), `--headless`
runs without a window,
`--installed-only` skips fetching the mods. For maintainers' tests: `MINETOUR_SERVER` replaces the
server; `MINETOUR_LAUNCHER_HOME` replaces the app's own folder (settings, downloads);
`MINETOUR_HORIZON_MACOS_URL` replaces the URL (or path) of the macOS Horizon build;
`MINETOUR_HORIZON_INSTALL_DIR` is where a missing Horizon launcher is installed;
`MINETOUR_NO_SELF_UPDATE=1` turns the self-update off (builds without a release tag, "dev", never
update); `MINETOUR_UPDATE_URL` is a folder or URL to update from instead of the latest release
(`latest` holding a tag, then `<tag>/<file>` and `<tag>/<file>.sha256`); `MINETOUR_REFS_FILE` is a
file read instead of the repository's list of refs (lines `<sha> refs/tags/dev`), to move `dev` by
hand; `--version` prints the app's version. A locally built Horizon is set with `--version` and
the developer SDK in **Réglages > Avancé**, or `MINETOUR_HORIZON_VERSION` and
`HORIZON_LAUNCHER_DEVELOPER_SDK`. The app is built in `launcher/` (`scripts/macos-app.sh` makes the
macOS one).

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
| `client/fast-chunks` | Fast Chunks: the world loads around you as fast as before Horizon 7ec3f5b (the client asks the server for 64 chunks a tick again) | client |
| `server/voice-server` | Voice Server: the server side of that voice chat | server |
| `server/fast-leaf-decay` | Fast Leaf Decay: leaves fall within a second or two once their tree's trunk is cut | server |
| `server/spawn-guard` | Spawn Guard: explosions break nothing at the world spawn | server |
| `both/smartphone` | Smartphone: photos, messages, a chat with everyone, video messages, video calls, music and videos, a map of the land seen | both |
| `both/police` | Police: officers who walk up to whoever calls them, stay two minutes, then leave, and hit back with their batons, up to vans of riot police for whoever keeps hitting them; also a delivery courier, a brass band, and bands that pass through the towns every week or so and play the instruments mod's tunes, which a thrown Fanfareball catches and lets out again elsewhere | both |
| `both/instruments` | Instruments: a brass band's seven instruments to play alone or together in time, in five qualities, for an audience that dances and tips in bottle caps; they also make fine clubs | both |
| `both/screens` | Screens: screen blocks that join into big screens on a wall or a floor, showing a leaderboard of the players' stats (and the instruments' ones), a title and lines of text, who is online or the time, in colours chosen with a right click | both |
| `both/vehicles` | Vehicles: a five-seat car and a nine-seat minibus to drive together, off-road (they climb a block or two), with keys to lock, unlock and start them, a horn, a boot to keep things in (a chest in the car, a double chest in the minibus), and an engine that may cough on a bad day, more often the worse the vehicle (one to five stars) | both |
| `both/emotes` | Emotes: gestures for everyone (waving, clapping, sitting down...) and dances, learned by watching the people of the other mods dance them, then danced together, in step with the band | both |
| `both/dice` | Dice: a cup holds up to five dice, thrown the way you look (hold the left click to throw harder, never past six blocks); they roll and bounce on the terrain, bounce off walls and run down stairs; a cup picks them up, dyes colour them | both |
| `both/tents` | Pop-up tents: throw the round bag, it springs open where it lands; two people sleep in it as in beds (the respawn point stays put), and it folds back into the bag; sixteen dyes and their mixes | both |
| `both/cases` | Cases: instrument cases in four sizes, 9 to 36 slots, for whatever you like: open one in your hand or in your inventory, or put it down for everyone to open; broken, it keeps what is in it | both |
| `both/beto` | Beto: an orange concrete mixer, two blocks a side, full of Jacqueline (white wine and grenadine) that fills ecocups, crafted and dyed any colour; each Jacqueline drunk adds a level and twenty seconds of nausea, and the view sways more | both |
| `both/frames` | Frames: picture frames, televisions and projectors that show a picture or a video (YouTube or a direct link) for every player, sized, moved, turned and lit from their menu, with a remote; the sound through the voice chat. Inspired by WaterFrames, none of its code or assets | both |
| `both/animations` | Animations: players walk, run, sneak and breathe with bending knees and elbows, a bounce in each step and a lean into a run, in the style of Smooth Player Animations and Fresh Animations (none of their code or files); eight dances the police band and the instruments' audience dance to the music; and a library other mods add their own animations to, procedural or made in Blockbench | both |
| `both/hub` | Hub: a floating square after Marseille's cours Julien, set down by one command, with a shop for each mod, kept by people who greet you, tell you how their mod works and sell its things for bottle caps | both |
| `both/market` | Market: players sell each other stacks for bottle caps at the bandstand: put up, browse, buy, and collect what sold, even while away; needs the instruments mod | both |
| `both/villages` | Villages: villages bigger than the game's, some of them French with a church, a PMU and a supérette, whose people work, chat, go home and sleep by the clock, dance to the instruments' music, and call the police on it at night | both |
| `both/bar` | Bar: pints of beer and kombucha, packs of 6 to 144 Kro to put down and empty one by one, schmegs to smoke, and toasts that end in dabs and fireworks; sold in the French villages for the instruments mod's bottle caps | both |

`both` mods are checked when you join: a player without the server's version is refused, with the
mod's name. `resourcepacks/mamapack` is the resource pack the server offers on join.

## Develop

Each mod pins the Horizon build it is made for (`[native]` in `horizon-mod.toml`). CI fetches that
build's public mod SDK (`scripts/sdk.sh`) and runs rustfmt, clippy and the tests of every mod.
A tag `vX.Y.Z` publishes a release, which players' launchers follow; the launchers built for it
carry that tag as their version, and update themselves to it.

Each push to `main` that passes CI also moves the prerelease `dev` to its commit, with that
commit's resource pack (job `dev` in `ci.yml`): the launcher's test version. It is never "latest",
so neither the launchers' self-update nor "Add from GitHub" ever follow it. By hand:
`https://github.com/corentinlange/minetour/releases/tag/dev`.

Horizon publishes no macOS game or SDK for some commits. When a mod's pin changes on `main`,
`.github/workflows/horizon-macos.yml` builds both on a Mac with `scripts/horizon-macos.py` (about
an hour or two) and publishes them as the prerelease `horizon-macos-<commit>`, the Horizon source
it was built from included (LGPL); the Minetour launcher installs them on Macs. Release the mods
once that build is published, or Mac players are told to retry later.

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
