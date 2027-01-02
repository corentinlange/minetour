//! The default prices, written to `config/hub.txt` at the first start.

pub const PRICES: &str = "\
# Les boutiques du Cours Jean-Jau : ce que chacun vend, et contre quoi.
# Une offre par ligne : prix [+ second prix] -> objet [x fois par jour]
# Une quantité devant l'objet (1 sinon) ; « capsule » est instruments:bottle_cap.
# « partition <morceau> » : sa partition pour l'instrument que le client a en main, s'il ne
# le connaît pas ; « partition tout » : les morceaux qui n'ont pas leur ligne.
# Les objets d'un mod absent sont ignorés. Relu au démarrage du serveur et par /hub recharger.

[luthier]
12 capsule -> instruments:snare_drum
15 capsule -> instruments:trumpet
18 capsule -> instruments:trombone
18 capsule -> instruments:flute
18 capsule -> instruments:clarinet
21 capsule -> instruments:alto_sax
21 capsule -> instruments:mellophone
23 capsule -> instruments:bass_drum
24 capsule -> instruments:euphonium
26 capsule -> instruments:tenor_sax
30 capsule -> instruments:marimba
33 capsule -> instruments:sousaphone
36 capsule -> instruments:baritone_sax
5 capsule -> instruments:tambourine
5 capsule -> instruments:maracas
4 capsule -> instruments:triangle
4 capsule -> instruments:cowbell
6 capsule -> instruments:hi_hat
2 capsule -> instruments:blank_score
10 capsule -> instruments:old_score x12
20 capsule -> partition tout
3 capsule -> instruments:hat
5 capsule -> instruments:tip_box
3 capsule -> instruments:earmuffs
6 capsule -> cases:small_case
10 capsule -> cases:medium_case
16 capsule -> cases:large_case
24 capsule -> cases:huge_case
3 capsule -> 4 minecraft:copper_ingot

[telephone]
12 capsule -> smartphone:smartphone
4 capsule + smartphone:phone_cracked -> smartphone:smartphone
1 capsule -> 8 minecraft:paper
2 capsule -> 4 minecraft:glass_pane

[garagiste]
64 capsule -> vehicles:car
64 capsule + 32 capsule -> vehicles:minibus
2 capsule -> 4 minecraft:iron_ingot
1 capsule -> 2 minecraft:red_dye
1 capsule -> 2 minecraft:blue_dye
1 capsule -> 2 minecraft:yellow_dye
1 capsule -> 2 minecraft:black_dye
1 capsule -> 2 minecraft:white_dye

[cinema]
3 capsule -> 2 frames:frame
12 capsule -> frames:tv
18 capsule -> frames:projector
3 capsule -> frames:remote
6 capsule -> 4 screens:screen

[croupier]
4 capsule -> dice:cup
2 capsule -> dice:die
8 capsule -> 5 dice:die
1 capsule -> 2 minecraft:green_dye
1 capsule -> 2 minecraft:purple_dye

[barman]
3 capsule -> instruments:beer
8 capsule -> 3 instruments:beer
4 capsule -> bar:pint
4 capsule -> bar:kombucha
16 capsule -> bar:pack_6
30 capsule -> bar:pack_12
56 capsule -> bar:pack_24
64 capsule + 44 capsule -> bar:pack_48
64 capsule -> bar:cap_bag
4 bar:cap_bag + 32 capsule -> bar:pack_144
1 capsule -> bar:schmeg
16 capsule -> bar:schmeg_pack
1 capsule -> 2 beto:ecocup
48 capsule -> beto:jacqueline x1
1 capsule -> 3 minecraft:bread
2 capsule -> 4 minecraft:baked_potato
3 capsule -> 2 minecraft:cooked_beef

[gendarme]
8 capsule -> police:fanfareball
5 capsule -> minecraft:shield
2 capsule -> minecraft:lead
6 capsule -> minecraft:bell x4

[danse]
9 capsule -> minecraft:jukebox
2 capsule -> minecraft:note_block
12 capsule -> minecraft:music_disc_cat x1
12 capsule -> minecraft:music_disc_blocks x1
12 capsule -> minecraft:music_disc_chirp x1
12 capsule -> minecraft:music_disc_stal x1

[guide]
12 capsule -> tents:tent
2 capsule -> minecraft:map
3 capsule -> minecraft:compass
4 capsule -> minecraft:clock
2 capsule -> minecraft:oak_boat
3 capsule -> minecraft:white_bed
1 capsule -> 16 minecraft:torch
2 capsule -> 2 minecraft:lantern

[crieur]
10 capsule -> minecraft:goat_horn x4
6 capsule -> minecraft:spyglass
10 capsule -> minecraft:name_tag x4
3 capsule -> minecraft:writable_book
2 capsule -> 4 minecraft:oak_sign

[bucheron]
4 capsule -> minecraft:iron_axe
24 capsule -> minecraft:diamond_axe x1
2 capsule -> 4 minecraft:oak_sapling
2 capsule -> 4 minecraft:birch_sapling
2 capsule -> 4 minecraft:spruce_sapling
3 capsule -> 4 minecraft:cherry_sapling
3 capsule -> 4 minecraft:dark_oak_sapling
2 capsule -> 8 minecraft:bone_meal

[changeur]
minecraft:emerald -> capsule x10
4 minecraft:gold_ingot -> capsule x16
minecraft:diamond -> capsule x4
3 capsule -> minecraft:emerald x16
";
