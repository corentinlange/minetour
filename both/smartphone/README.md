# Smartphone

A phone for every player, GTA style. Installed on the server and on each player's game
(`side = "both"`): a player without it, or with another version, is refused at join, by name.

- Every player gets a phone the first time they join; `/smartphone` gives one to a player who has none.
- Use key with the phone in hand (either hand), or P anywhere (« Ouvrir le téléphone », Options >
  Controls > Smartphone, rebindable), takes it out. P is also the game's own key for Social
  Interactions: while both are on the same key, the phone takes it and Social Interactions doesn't
  open (no setting is changed; give either another key in Controls to have both). No key of the
  mod is on an arrow. While a call rings, P opens the phone on the call, to answer or refuse with a
  click. Out, it it slides up at the bottom right, with the time, the world's time of day
  (`Minecraft : 14:32 · jour 12`, also in the status bar with a sun or a moon), the player's
  number, unread badges and nine apps. The phone draws at about three quarters of the game's
  GUI scale, rounded so its pixels stay whole on screen: smaller text, more on each page. Put away
  and taken out again, it opens where it was (app, conversation, photo, scroll), unless that page
  has nothing to show any more: a call that ended goes back to the page before it. The world behind stays as it is: no grey veil, no blur. The home button under the
  screen (a little house in a light ring) lights up under the mouse.
- Every player has a phone number, four random digits, unique and kept with the world, never one
  of the `police` mod's secret numbers (leading zeros count: `0000` is four digits). A player whose
  number a service took since (a number newly set in `config/police.toml`) gets a new one when they
  next join, and is told.
- **Photo**: the phone goes away, a viewfinder shows and the HUD hides; what the photo won't keep
  is dimmed. Left click takes a real screenshot (no file in `screenshots/`); right click goes to
  the gallery, Escape leaves. The wheel zooms (up to x8, the game's field of view). R turns to the
  front camera: the picture is taken from the phone in the hand held out, about 0.8 block from
  the face, to the side of the hand holding it (right or left) and a little below, turned to the
  face. The player's own phone isn't in it, but the arm holding it is: it points at the camera
  wherever the player looks and comes into the picture from below, on its side. There the wheel widens the view in 5 % steps (« grand angle »):
  the first steps mostly widen the field of view (up to 110 degrees), the last ones bend it
  more and more towards a fisheye, the middle swelling. The photo is always full: its corners
  are what the game drew there, never black, and a little darker at most. It is drawn over the
  game as the viewfinder shows it: the photo is what was on screen.
  Photos are 4:3 (640 x 480). O (Options > Controls > Smartphone) turns the camera upright or
  back: photos are then 3:4, video messages 9:16. G makes them square (1:1, 480 x 480), and 4:3
  again. The viewfinder dims what the photo won't keep and says the format
  (`4:3   O : portrait   G : carré`); the button beside « Reprendre » on the caption page
  changes it too, for the next photo. Once taken, the photo shows on the phone with a field for a caption (80
  characters at most): white letters on a dark band across the photo, as on Snapchat, moved with
  the mouse (click or drag on the photo) or the arrows up and down. « Enregistrer » (« Envoyer »
  from a conversation) keeps it, the caption written into the picture; « Reprendre » takes another;
  right click throws it away.
- **Galerie**: the player's photos, taken and received, newest first, each in its own shape
  (upright, square, or the 16:9 and 3:2 of earlier versions) on black, here as everywhere a photo
  shows: thumbnails, the photo opened, full screen, conversations, notifications. A photo opens large; click it
  for full screen. Envoyer, Supprimer (only from one's own phone), arrows for the next ones,
  and « Imprimer » (below).
- **Imprimer**: a photo printed is a « Photo encadrée » to hang on a wall, as a painting. The
  sizes, in blocks, keep its shape: 1:1 from 1 x 1 to 4 x 4, 4:3 at 4 x 3 or 8 x 6, 3:4 at 3 x 4 or
  6 x 8. A photo of another shape (from an earlier version) prints at the nearest one, its edges
  cut a little (« Bords un peu recadrés »). A sheet of paper a block (a 4 x 3 takes 12), taken from the main inventory; without enough, « Il te manque 4 feuilles de papier »
  and nothing is taken. The item says its size. Used on the side of a block, it hangs there,
  centred on the block clicked and going up from it: every block it covers must be free (air,
  grass...) with a full face of wall behind it, or « Pas assez de place sur ce mur. ». Each block
  of the picture shows its part of the photo in a thin wooden frame, to every player, lit as a
  painting; breaking any of them, or the wall behind, takes the whole picture down and drops the
  item. Pictures stay with the world.
- **Contacts**: added by number on a keypad (the owner's name shows once the four digits are in).
  A contact can be texted, called, sent a photo, or removed. Each contact shows whether they
  are on: a green dot « En ligne », or a grey one « Hors ligne · vu il y a 2 h » (when they last
  left, kept by the server), in the contacts (those online first), on their page, in the
  messages and on the keypad. Calling one who isn't on says « Hors ligne » instead of ringing.
  The server tells it only to players who have them as a contact, when they come and go.
  Someone who isn't a contact is added in a click: « Ajouter aux contacts » in their conversation
  and on their page, « + » beside their name on a call. « À ajouter (2) », in the contacts, lists
  those who wrote or were on a call with the player in the last 7 days, missed calls included.
- **Messages**: the conversations, latest first, with unread counts; a conversation shows the
  bubbles and a field to type in (Enter sends, 200 characters at most). Photos sent show in it as
  thumbnails, texts and photos in one thread; a click shows the photo full screen. Sending a photo
  opens the conversation. A photo sent is a message: unread in the conversation until read, in
  the gallery too but not counted twice. In a conversation, « Photo » opens the camera and sends
  the photo taken at once; « Vidéo » records a video message (20 s at most) with the player's
  voice and the sound of the televisions, projectors and phones around them (not the other
  players' voices): the selfie camera films their face from close (R: the back camera, what they see), left
  click sends, right click throws it away. A video message shows as a bubble with a frame of it,
  a play button and its length; a click plays it on the phone, the frame shown until it starts,
  its sound from the phone. « Vocal » (where « Envoyer » is while the field is empty) records a
  voice message while the mouse is held on it, a minute at most: a red bar shows how long and how
  loud; let go on the button, it goes, let go elsewhere (or Escape), it doesn't. It shows as a
  bubble with play / pause, its waveform (white as it plays) and its length. It plays on the phone
  for the player alone, not from where they stand, at the game's « Voix » volume. It needs the
  `voice_server` mod on the server and the voice chat on the player's game, the microphone on (with
  push to talk, the key held while recording).
  The wheel goes back up a conversation, to its last 100 messages.
- **Tout le monde**, always first in the messages: one chat for all the players of the server, no
  contact to add. Texts, photos, videos and voice messages as in any conversation, each under the
  name of who sent it; a photo goes there from the gallery too (« Envoyer », first of the list).
  A message makes no sound and no banner, only the unread badge goes up (the row, the app, the
  red dot), within a second. Its photos go in nobody's gallery. It keeps the last 100 messages,
  30 of them at most with a photo, a video or a voice; a player sends one a second at most. Who
  comes for the first time finds what was said before, already read.
- **Appel**: a keypad (« Composer ») to call a number: a player's four digits, or one of the
  secret numbers of the `police` mod, for those who know them; nothing on the phone shows them.
  The server decides what a number is: the service that answers says what happens, or why not;
  any other number is « Numéro non attribué ». Then ringing (OK / X), calling, and in call with
  its length.
  On a call, « + Ajouter » picks a contact whose phone rings in turn: up to 8 on a call, everyone
  listed, joined or ringing. Quitting leaves the others on the line; the call ends when one is
  left with nobody ringing. Nobody answering for 30 s is a missed call; leaving the game, or
  dropping the phone (Q, a chest, death: no phone on the player for a second), hangs up.
  Once connected, « Ma vue » or « Mon visage » (the selfie camera) sends the player's camera to
  the call, 8 frames a second: the others see it on their phone, and at the top right while the
  phone is away. « Mon visage » with the phone away sends the last picture of the face again
  (see below), and the player's view is their own.
- **Localiser**: asks a contact to share their position. They get a notification and accept or
  refuse in the app (unanswered, the request goes after 2 minutes); either can stop at any time,
  and leaving the game stops it; nothing else does, however close they get. While it lasts, the
  app shows a compass above the list: its letters turn as the player looks, its needle points to
  the nearest one, with the distance in blocks and how much higher or lower they are, and below it
  each one on a line; the phone in the hand shows it too (see below). Otherwise (the phone in the
  pocket, on another app, or in another view than the first person) an arrow at the top of the
  screen points to them, with the distance (`Musos · 143 blocs`;
  `Musos · à côté de toi · 6 blocs` within 8 blocks, a dot instead of the arrow under 3), or says
  which dimension they are in. Positions come twice a second, only for accepted pairs.
- **Text fields** (a message, the music's search, a caption) work alike: a click in one gives it the
  keys (a blue frame and a blinking caret), a click elsewhere or Escape lets them go, and its text
  stays. Empty and without the keys, it shows what to write, greyed; clicked, that goes. The arrows left and right, Home and End move the
  caret, Backspace and Delete erase; Enter sends.
- **Musique**: a field for a YouTube link or words to look for, the results (title, length),
  each to listen to or to watch (the red button), what plays with how far it is, Pause, Stop and
  the volume. The server fetches it, sound and picture (`yt-dlp`, `ffmpeg`), and the sound comes
  from the phone (the `voice_server` mod, through the voice chat): from the player, or from where
  the phone lies once thrown on the ground; picked up by someone else or gone, it stops. It is
  heard 10 blocks around, full beside the phone and fading fast (`phone_distance` of the voice
  server; the players' voices keep their 48 blocks). A video plays on the phone (« Écran »), 10
  frames a second, full screen with a click. For a link, the server looks for its sound and its
  picture at once; for words, the sound's search finds the video (one result), then its picture.
  The sound waits, paused, for the first frame. The first time a video plays, the voice server
  also keeps it on its disk (its media cache, 2 GB and 30 days by default, videos up to 20
  minutes): the next times, for anyone, picture and sound come from there and start at once.
  The game shows each frame 0.7 s after the server sent it, evenly, however the network brings
  them, and the server starts the sound 0.7 s after the picture, so they stay together. A search or a video that
  gets no answer in 75 seconds says « Le serveur ne répond pas : réessaie. », and a video that
  plays with no picture after 15 seconds says « L'image ne vient pas ». Each step is in the
  server's log (`smartphone: video for ...`, `video stream found in 1.4 s`, `first video frame
  decoded`, `video's first frame goes`) and the game's (`first video frame of 0`, `video
  smartphone:video/... shows`, or the texture refused).
- **leboncoin** (a white house outline on orange): second-hand instruments for bottle caps.
  Three offers at a time, the same for everyone, new ones every 10 minutes (« Nouvelles annonces dans 7:42 »).
  The list has one row per offer: the instrument's icon (worn as it is) on a square in its
  rarity's colour, its name, its condition (neuf, poqué, très poqué) and its price; the app shows
  the caps the player has. A row opens the ad, a chat with the seller: the ad is the first
  bubble, each « Marchander » adds the player's bubble and the seller's answer with the new price
  (kept until the next offers), with « Marchander » and « Acheter » at the bottom. The first to pay
  gets it: the caps leave the inventory, the instrument comes in (at the player's feet when it
  is full), and the others see « Vendu » until the next offers; without enough caps, « Il te
  manque 12 capsules ». « Marchander » is a gamble: the seller takes 10 % off, or, vexed, puts
  10 % on, and says so in the chat; each new try is less likely to work. The haggled price is the player's
  own (the others keep theirs), shown with the one before struck through, and is what they pay.
  The offers, and the haggling, outlive a restart; new offers start over.
- Texts, photos and missed calls reach players who are away when they come back. Notifications
  slide in at the bottom right (beside the phone when it is out), three at most, with the app's
  icon, who, a line of text or the photo; a call rings until answered, as a card there, and a
  call going shows as a green pill with its length and who is on it. Something unread puts a red
  dot on the phone's icon, in the hotbar and the inventory.
- The phone is held in either hand: in the off hand (the swap-hands key), the main hand stays free
  and the phone shows on the other side. In the first person, its screen in the hand is the
  phone's own screen, live: every app and page, the same as at the bottom right when it is out
  (scroll, mouse over, caret included), and the page it was left on once put away. The game has
  no way for a mod to draw its GUI into a texture, nor to draw a texture of its own in the hand:
  the same widgets (`ui::build`) are painted by the mod (`src/screen.rs`, 20 times a second) and
  drawn as flat rectangles (a photo or a video, with larger pixels), the words drawn over it in the
  game's font and the item icons as items (flat). Each layer is set a little in front of the
  one under it, and lit by itself; the phone tilts up as the player looks ahead, so that the
  game never shades its screen (the Nether's light may still dim it a little). Seen from
  outside, a phone in a hand is drawn by the mod, the phone and its screen together (the game's
  own held phone is hidden: one screen, on the phone): the screen of a player one looks at
  within 16 blocks shows what their phone shows, drawn by the same pages (`ui::glance`): their
  home screen, their music (title, how far) or their call (who, how long), the camera dark with
  its button; any other app only by its name with grey lines, nothing of theirs. Each phone tells
  the server its app when it changes (`Ask::Screen`, a few bytes), and the server tells each
  player twice a second what the phones they look at show, when it changed, and nothing while
  they look at none. Painted 4 times a second, 4 phones at most, 102 x 224 each. Others' phones
  the server says nothing of show a lit screen with the time. Drawn in the hand by the mod
  (`render_hand`), lower than the game holds items so that all its screen shows, on the side of
  the hand holding it: the server tells each player's game which is their main hand
  (the game doesn't say it to mods while in the first person).
- Everyone sees how a player holds the phone in their hand: across the chest, the screen turned up
  to the face, when it is only held; a little higher while the phone is out, the head bent over
  it and the other hand tapping on it, by fits and starts (on this player's own clicks and keys
  for them, now and then for the others); the arm held out in front of the face for a selfie (camera, video message or
  call; in the player's own selfie the arm points at the camera, following their eyes), both
  hands up at eye height to film or photograph what is in front; the arm comes up and
  goes down over three ticks. In a selfie the head turns to the lens: the mouse moves what the
  camera films, and the player's look is set towards the phone, so the picture shows them
  looking at it, and the others see them look at the phone held out. Each phone tells the server when its player's hold changes, the server
  tells the others, at most every 250 ms and only for that player (`src/pose.rs`). Only a phone
  held in a hand poses the arm (a phone taken out with P from the inventory doesn't); a phone in
  the off hand is held by that arm, the main one tapping. With the optional dependency
  `animations` 0.2, the tapping arm bends at the elbow and the head bends over the phone.
- Photos and videos show with their true colours: nothing lights up under the mouse over a
  picture (only buttons and rows do).
- A cracked screen: hit by something (a mob, a player, an arrow; not a fall, fire or drowning),
  a player with a phone in a hand cracks its glass one time in ten (the main hand's first): the
  glass breaks, « Ton écran s'est fissuré ! », and the phone becomes `smartphone:phone_cracked`,
  the same phone (all on it is the player's, on the server; the stack's name goes with it). It
  works, cracks drawn over its screen, but half the presses (clicks, keys, typed letters) do
  nothing: the screen flickers and a dead click sounds. Escape, Backspace, Delete, the right
  click back and putting it away always work. A glass pane mends it at a crafting table
  (`data/smartphone/recipe/repair.json`, a vanilla transmute that keeps the stack's components;
  in the recipe book once a cracked phone is in the inventory). `src/crack.rs`.

### Carte

- The map shows only the land this player has seen: the chunks within 8 of them, as they go. The
  rest is dark, dotted paper. Two players don't have the same map.
- It follows the player, a white arrow turned the way they look. Dragged with the mouse, it stays
  where it is put; the button with a cross goes back to the player, as does the phone put away in
  the hand. The wheel, or + and -, zooms from 1/8 to 4 pixels a block. Under it, the
  player's coordinates, or those of the place under the mouse and how far it is.
- Points: « + Point ici », or a right click on the map, then a name (24 characters) and one of
  eight colours. A point is clicked to rename it, change its colour, share or delete it. « Points »
  lists them, the nearest first, with how far and which way. 64 a player at most.
- A point is shared with a contact or the general chat: the message shows its name and how far it
  is, with « Ajouter à ma carte ». Only the point goes, not the land around it.
- The Nether has no map (« Pas de réseau ici. »), its roof would be all there is to see; nor has
  any dimension with a ceiling. Points work in each dimension that has one.

### leboncoin

The optional dependency `instruments` 0.1 (0.1.18 for the flute, clarinet, mellophone, tenor and
baritone sax and marimba) makes the instruments and the bottle caps
(`instruments:bottle_cap`); the phone asks it for `instrument_stack`, `count_caps` and `take_caps`
(`src/instruments.rs`). Without it the app says there is nothing to sell and no cap drops.

Every number is in `smartphone/le-bon-plan.json`, written with the defaults on the first start
(a file still with those from before 0.8.16 takes the new rarities and instruments);
the offers are in `le-bon-plan-annonces.json` beside it. Defaults (`src/shop.rs`):

- Price: the instrument's (caisse claire 8, trompette 10, trombone 12, flûte 12, clarinette 12,
  saxophone alto 14, mellophone 14, grosse caisse 15, euphonium 16, saxophone ténor 17, marimba 20,
  soubassophone 22, saxophone baryton 24) x its rarity's (Normal 1, Peu commun 3, Rare 9, Épique 40,
  Légendaire 200) x its condition's (neuf 1, poqué 0.6, très poqué 0.35), rounded, from 1 to
  2000, what an inventory can hold. A legendary trumpet, new: 2000 caps; very worn: 700.
- Rarity of an offer: Normal 60 %, Peu commun 30 %, Rare 9.5 %, Épique 0.45 % (two a day),
  Légendaire 0.05 % (one every four or five days);
  condition: neuf 30 %, poqué 45 %, très poqué 25 %. Three different instruments.
- Haggling (`haggle`): 10 % off or on each try, rounded, at least a cap and never below 1; the
  tries work 50 %, 35 %, 25 %, 15 %, 10 % of the time, then 5 %. One try a second at most; the
  server rolls the dice.
- Caps: mostly tips from the audience when players make music together (instruments mod). Here,
  only a little extra: 1, 2 % of the time, from a zombie (husk, drowned, zombie villager), a
  skeleton (stray), a piglin or a zombified piglin a player kills; 1 or 2, 30 % of the time, in a
  village chest or a dungeon chest opened for the first time. Each beer drunk (instruments mod)
  gives its cap back too.

### Voice and music

The optional dependency `police` 0.2 answers its secret numbers (`src/emergency.rs`).

The optional dependency `voice_server` 0.4.8 (`horizon-mod.toml`): when that mod is installed on the
server, everyone on a call hears the others wherever they are, the music app plays, video
messages keep their sound, and voice messages record (`src/voice.rs`; its searches wait for `yt-dlp`, on a thread of their own).
Videos also need `ffmpeg` on the server's `PATH`. Without it calls ring
and connect silently, and the music app says the server can't play.

## How it works

The client takes the screenshot, keeps the middle of it in the photo's shape (4:3 at 640 x 480,
3:4 at 480 x 640, 1:1 at 480 x 480), writes the caption into it, and sends it as a PNG in 30 KB pieces (vanilla's limit for what a client sends). The server checks it reads as a picture and
keeps it beside the world, in `smartphone/`:

- `photos/<id>.png`, the photos, readable anywhere;
- `voice/<id>.voice`, the voice messages: the voice chat's Opus frames, 20 ms each;
- `index.json`: each photo's author, date and recipients; the photos printed, which anyone may then see; each player's deleted and new photos,
  number, contacts, points on the map, unread messages and when they were last on; the messages, and those to
  everyone, kept once (`general`), with the last one each player read.

Phones ask the server for the photos they show (one PNG per message) and turn them into textures:
thumbnails 112 pixels on their longest side, the open photo 512, each in the photo's own shape
(the photo just taken, on the caption page, 320). The open photo's texture is made once,
512 x 512, and each photo opened goes in it: the game packs a mod's textures in one square,
cutting it in rows, and after enough thumbnails no room as tall as a portrait photo was left,
so a photo opened stayed « Chargement... » for good. A large texture the game still refuses
frees the thumbnails and posters first (made again as they show). A photo that doesn't come is
asked again after 8 seconds, three times; a photo the server refuses or has lost is answered
empty (and written in the server's log). Either way the phone then says « Impossible de charger
la photo », and tries again 30 seconds later. Each step is in the game's log (`smartphone:
asking for photo 4`, `photo 4 received`, `photo 4 shown`, or what failed). A photo's shape is its PNG's, and a video frame's its own width and height: nothing else says which
way up it is. Nothing between players is thrown away with time: photos, video and voice messages
stay until the files are removed by hand. Only the chat with everyone is: a message over its
limits goes with its video or voice file, and with its photo once that is in no gallery, no other
conversation and on no wall (`Store::trim_general`).

The chat with everyone is a conversation with `proto::GENERAL`, nobody's UUID: the phone asks for
it, writes to it and fetches its photos, posters and voices as with a player. The server sets the
author. Every second, if something was said, it sends each phone its directory again, where the
unread count is; a phone with the chat open then asks for the messages.

A voice message is what the voice server keeps of the player's voice (`record`), taken every tick
and recorded on, so the phone shows how loud it is as it comes (`src/memo.rs`). The voice chat
sends nothing between phrases: a tick without voice, once the recording is 200 ms behind the clock,
puts a silence there. The server decodes the frames (`rusty-opus`, Opus in Rust) for their
loudness and the 24 bars of the waveform; the phone fetches the file when it is played, decodes it
and plays the samples for its player only (`play_local_pcm`, the « Voix » source). 512 KB at most.

A printed picture is blocks `smartphone:photo_frame`, one per block of its size: a ladder
underneath (it needs the wall behind it and falls with it; not climbable), thin, with no collision
and no model, its block entity keeping the photo, the picture's size, the block's place in it and
the picture's top left block (`src/frame.rs`). Each block draws its part of the photo, a texture
the client makes from the PNG (160 pixels on its longest side, the four pictures last in view at
most), and the frame on the picture's edges. The first of its blocks removed drops the item, and
the server removes the others at the next tick.

The map is drawn by the client from the chunks it has (`src/chart.rs`): the colours of the game's own maps, with
their shading from north to south and the depth of water. Two chunks a tick at most, and one that
changes again after 3 seconds. Tiles of 256 x 256 blocks, a byte a block, are kept in
`horizon-mod-data/smartphone/maps/<world>/<player>/<dimension>/` on the player's disk, compressed,
128 in memory at most; a thread reads and writes them, every 30 seconds and when leaving. A player
who changes computer starts a new map there. The phone shows one texture of 256 x 384, drawn again
when the view leaves it or the land changes, twice a second at most. `<world>` is a random number the
server keeps in `smartphone.txt` in the world's folder: a new world gets a blank map.

The points are the server's, in `index.json`, with the world they are in: they follow the player
from a computer to another. The server checks each: its name as plain text, its colour, its place within
the world, a dimension that exists, one change every 200 ms and one share a second.

The phone's camera for calls and video messages is a second view of the world, drawn by the game
from where the phone is (two mixins on Horizon's world views, `src/mixins/`; a third draws the
fisheye over the frame) and copied off the GPU
(`src/capture.rs`). Horizon leaves the mods' own textures (the picture of a television or a
projector) out of such a view: a fourth mixin (`extras.rs`) gathers them from the frame, only
when a picture is wanted, and they are drawn before the copy. It replaces the game's
`render_frame`: its `fingerprint` changes with the Horizon pin. Such a view has no sun, moon,
clouds, particles or projector's beam, and the player's own body shows only when the game's camera is not in their eyes, for the whole frame (Horizon cannot draw
it in one view alone). So filming the face turns the game's view to the selfie camera (the
game's front view, moved to the phone in the hand: `camera_distance`, `camera_pose`; the phone
hidden for this player: `render_worn_equipment`; the arm aimed at the camera:
`arm_pose_transform`)
while the phone is out or a video message records; phone away during a call, the view is
the player's own again and the last picture of the face goes again every second. Frames are 192 x 108 (108 x 192 upright), in 16-bit colour, compressed (`src/video.rs`), under 30 KB
each; the server passes each on to whoever is on the call, the latest only when a connection is
slow. A video message is its frames and its sound (`smartphone/clips/<id>.clip`). The voice server keeps
what the player says and hears while they film (`record::start_scene`), silences included, and
mixes it on a thread once they stop; the frames are spread by when they came (`movie::even`), so
both stay together. YouTube videos are read by the server (`src/tube.rs`), 256 x
144, 15 minutes at most, decoded up to 5 s ahead should YouTube slow down; their frames are
numbered, all sent in order, and the game plays them from a 0.7 s buffer (`src/jitter.rs`).

## Files

- `src/lib.rs`: the hooks and the channels; `server.rs` and `client.rs`, each half.
- `src/ui.rs`: the phone's screen as a list of places to draw and click, testable without a game.
- `src/proto.rs`: the messages between client and server. `src/store.rs`: galleries, numbers,
  contacts, texts and photos sent. `src/calls.rs`: the calls' states, any number on a call.
  `src/locate.rs`: who sees whom. `src/shop.rs`: leboncoin's offers, prices and caps;
  `src/instruments.rs`: what it asks the instruments mod. `src/voice.rs`: the voice of calls, music and video messages.
  `src/capture.rs`, `src/mixins/`: the camera. `src/video.rs`: frames. `src/movie.rs`: video
  messages. `src/memo.rs`: voice messages. `src/frame.rs`: printed photos on the walls.
  `src/tube.rs`: YouTube's picture; `src/jitter.rs`: its frames played evenly.
- `src/map.rs`: the map's tiles, colours, zoom and moves, testable without a game; `src/chart.rs`:
  the land seen and the files.
- `src/png.rs`, `src/image.rs`: pictures. `src/lens.rs` and `src/mixins/lens.rs`: the wide angle, a
  pass on the GPU over the game's picture (one table of the lens, read by the shader and, for a
  frame the pass couldn't draw on, by the CPU). `src/caption.rs`: captions and their pixel font.
- `src/field.rs`: text fields. `src/pose.rs`: how players hold the phone. `src/crack.rs`: the cracked screen. `src/screen.rs`: the
  screen of the phone in the hand.
- `assets/`, `data/`: the item, its model (body, raised screen, camera bump, buttons) and its 32 x 32
  texture, and the cracked one (`scripts/dessiner-smartphone.py` draws both); the framed photo (the painting's icon) and
  its block.

`Cargo.lock` keeps the versions the prebuilt game uses (`miniz_oxide` 0.8.9 with `simd`): commit the
one `native-build` leaves, not one a `cargo` command on the Mac rewrites.
