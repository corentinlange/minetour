# Emotes

Gestures and dances for the players. Everyone knows the gestures; the dances are learned by
watching someone dance them, and are danced together. Installed on the server and on each player's
game (`side = "both"`).

It needs the [animations](../animations) mod, which moves the players and holds the dances. With
the [instruments](../instruments) mod, the dances keep the beat of the band.

## In the game

- **Y** joins the choreography close by, if you know its dance, and otherwise opens the menu;
  sneaking, it always opens the menu. It can be changed in the controls, under *Emotes* (**B** is
  the game's own wheel of cosmetic emotes, which only you see).
- **Gestures**: coucou, applaudir, montrer, bof, facepalm, révérence, victoire, dab, s'asseoir,
  réfléchir. The clapping, the sitting and the thinking go on until you move.
- **Dances**: you start with one, *Balancement*. The others show as `???`. Watch someone who isn't
  a player dance one (the public of a band, for instance), within 13 blocks and near the middle of
  your view, for three seconds: *Nouvelle emote !*
- **Choreographies**: a dance started from the menu is one. Whoever is within 10 blocks and knows
  the dance can join in; they all make the same moves, in step. Starting the same dance close to
  others joins them too. With a band playing within 32 blocks, the steps fall on its beat, otherwise
  they go at 120 beats a minute.
- Moving away (0.7 blocks) ends any emote. The view goes to the third person meanwhile.

`/emotes tout` learns every dance, `/emotes rien` forgets them (operators, to try things out).

Other mods can make a player dab in passing, legs free and the view left alone: `emotes::dab` (the
[bar](../bar)'s toasts do).

## What is kept

`emotes.txt` in the world's folder: a line per player, their UUID and the dances they learned.

The game says which dance its player watched; the server checks that the dancer exists, isn't a
player and is close. It can't see whether they really dance, so a modified game could learn a dance
from any creature.

## Files

- `src/server.rs`: who knows what, the choreographies.
- `src/client.rs`: the menu, watching the dancers, the HUD, the camera.
- `src/stage.rs`: everything asked of the other mods.
- `src/gestures.rs` and `assets/emotes/player_animations/gestes.json`: the gestures, written by
  `scripts/emotes-gestes.py`. To look at them out of the game:
  `ANIMATIONS_CLIPS=<gestes.json> ANIMATIONS_POSES=<out.json> cargo test -- --ignored preview::poses`
  in `both/animations`.
