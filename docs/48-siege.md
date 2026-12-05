# 48 · Siege: the flagship mode

Mario's ask (2026-12-04, 12:42 pm NZDT): "After doing stage 8B, can an Opus 5.5 on high plan out siege mode? So the maps, gameplay differences, etc. It really should be a flagship mode." His steer on the first draft (2026-12-05, 12:33 am NZDT): several options, not only a fortress; "quite heavily terrain based", for example **five set maps**; start with a **massive amount of income**; canyons to fight through, strategic mountains, rivers and lakes; "a clear flow of strategic sieges, utilizing the maps as storytelling", in the spirit of Helm's Deep and the 300 Spartans; immersive, and not focused on one choke point, because real sieges are fought over strategic terrain.

This document is the plan. It was reviewed on Opus twice (see [Checks on this plan](#checks-on-this-plan)).

**Mario's decisions (2026-12-05, 1:12 am NZDT):** "yes to everything and implement all the sides like 1v2, 2v3, etc. I don't want you measuring anything. Just implement this really damn good." So every call below is approved; uneven sides (1v2, 2v1, 2v3, 3v2 and the rest) are built from the start; and there is no measuring stage, tournament or balance pass. The first-pass numbers here are the numbers. Tests and stress scenarios check that things work, not how they balance.

It is grounded in `main` after #487 (dams): fortifications, all eight stages ([26](26-fortifications.md)); gates, door grids and crowding at gates (#203, #400); armies that march ([42](42-armies-that-march.md)); heroes ([43](43-heroes.md), [44](44-hero-abilities.md)); prisoners ([45](45-prisoners.md)); the living world of M4, with Shrines, frontier sites and Restage ([47](47-the-reach-lives.md)); the water engine and dams ([39](39-water-engine.md)); the hand-written maps (`data/maps/*.ron`, Ribcage Pass and The Four Teeth); the roadmap's "Co-op Siege" row ([13](13-roadmap.md#after-10-unordered)); and the campaign's stronghold battles ([19](19-campaign.md)).

## The idea

Siege is a war over one piece of land that tells a story. One side holds it: a pass, a gorge, a mesa, a river city, a line of ridges, with walls and forts where the land needs them. The other side has come to take it. Both start rich, with a war chest that pays far more than any Conquest economy, so the match is about armies, engines, works and ground, not about workers. The land sets the plot. The attackers fight up a canyon to the outer forts, find a way round or force the narrows, break the great wall, and storm the last keep, while the defenders fall back from one position to the next, buying time.

It runs 25 to 45 minutes, works from 1v1 to 3v3 and against the computer, and comes in two forms:

- **Story sieges** (the flagship): **five set maps**, each written by hand like Ribcage Pass, each with its own story, its own strategic terrain, three or more ways in and a flow of objectives in acts.
- **Fortress siege**: a fortress laid on random grown land by a fortress builder, for variety once the set maps are in.

**Last Stand**, the co-op form (players together holding a town against Titan-spawn waves, the roadmap's Co-op Siege), gets its own plan once Siege ships; it reuses the maps, the kit and the AI built here.

## Why it can be a flagship now

Almost every hard piece already exists and has been played through in Conquest:

- **Walls, gates and towers for every faction** at three levels, with the faction twists, gatehouses, Arrow, Bolt and Blast towers, traps, stakes and barricades ([26](26-fortifications.md)).
- **Manning and ladders:** regiments man raised walls (shooters reach 120% and take half from arrows), and foot climb ladders 3 wide at half damage, spears and pikes doing half again to climbers.
- **Gates that know sides,** with per-side walking grids, Auto gates a rout can carry its pursuers through, and crowding at gates fixed (#400).
- **Strategic ground that already matters:** downhill shots reach 115%; troops in water take 120% in melee; fords rise with rain and floods run down rivers; dams hold reservoirs, open spillways and burst; bridges fall with the regiments on them; woods and tall grass hide ambushes; Gut Fog halves sight in low ground; night cuts sight to 45% of the day's and hides unlit regiments beyond 6 tiles.
- **The day turns:** the sky's clock runs through the match (an hour of the day is 20 minutes of play), so a dusk assault can become a night fight and a night fight a dawn.
- **Siege engines and artillery:** the Ember Battering Ram and the Concord Mausoleum Engine (siege, x3.0 against Fortified), the Ember Rocket Cart (reach 60) and the Broodmother Bulk (45), and the Choir's Monolith.
- **Armies that march:** brigades, the column of march and drawn roads.
- **Computer players** that wall, man walls, assault gates first, climb ladders, use rivers and build and break dams.
- **Hand-written maps:** a map is a few dozen shapes and objects in a RON file (`gc_map::def`), with no symmetry required (`Symmetry::None`), so a set map is a readable text file an author can tune. Today only grown land has flowing rivers, fords and the water engine's levels (`stamp.rs` takes `flow` and `levels` from grown land only; hand-written maps have still water), so the map format's first job is rivers ([stage 2](#stage-2--the-map-format-and-the-first-map-map-tools)).

## How Siege differs from Conquest and Field Battle

| | Conquest | Field Battle | **Siege** |
|---|---|---|---|
| Sides | 2 to 6, symmetric | 2 to 6, symmetric | Attackers against defenders: any sizes up to six players, even or uneven (1v2, 2v3 and the rest); any slot can be a computer player |
| Map | Made or shipped, symmetric | Made | Five set story maps (or a fortress on random land); asymmetric |
| Start | One hall, a few workers | An army | Both sides at tier 2 with a base, workers and a first army; defenders also hold the map's forts and walls |
| Economy | Gathering | None | **War chest:** a large income paid without gathering, more for every **holding** held |
| Flow | Open | One battle | **Acts:** the approach, the outer works, the last stand |
| Win | Annihilation or the Heart | Hold the field | Attackers: hold the map's **last objective**, or put the defenders out. Defenders: hold until the **clock** runs out, or put the attackers out |
| Length | 20 to 60 min | 5 to 20 min | 25 to 45 min |

## The war chest (massive income)

Siege keeps Conquest's rules for building, training, tiers, workers, upkeep and supply, and replaces gathering with a war chest:

- **Start rich, spend on what matters:** each side starts at tier 2 with 5,000 Grub and 1,500 Marrow (first pass), its base on the map, its workers, and a first army. Defenders also start with the map's walls, gates, towers and forts finished.
- **Paid, not gathered:** each side is paid a base income every 5 seconds without any workers gathering: 3,000 Grub and 600 Marrow a minute (first pass: a strong Conquest economy makes about 1,000 Grub a minute between minutes 10 and 15, by the map checker's income figures, so this is about three times that from the first second). Seeps and veins on a story map are scenery. Workers build, repair and raise walls.
- **Holdings pay more and raise supply:** every holding (objective) pays its holder a share on top (first pass 200 Grub and 50 Marrow a minute each) and **raises its holder's supply cap by 10**. In a Siege the cap starts at 120 and holdings take it up to 180 at most. With money everywhere, supply is what holdings really buy: taking ground lets the attackers field more and makes the defenders field less, so the terrain is the economy.
- **Attackers' edge:** the attackers' base income is higher (130% of the defenders', more on a map whose story says so), since they must replace what dies against walls.
- **What stays scarce:** supply, build and train times, and ground. Upkeep applies to the war chest as it does to gathered Grub (55% above 100 supply). Towers and walls cost no supply, so a Siege caps towers at 12 a player beyond the map's own, or money would become a forest of towers. Stage 0 sizes the chest so a side can always replace its losses and build engines, but can't afford everything at once.
- **Faction economies:** the faction meters (Honor, Resonance, Tithe and the others) and powers work as in Conquest. Caravans and seeps don't, so the Concord's and the Brood's gathering identity is set aside in Siege. The Brood builds more Hatchery Pits for more larvae, and the Choir needs its Resonators or Siphons for supply; stage 0 measures both. The Concord's Indentured regiments take no supply, and a siege is mass death that fills the Tithe, so they would slip past Siege's scarce resource: whether they count against supply in a Siege is a call for Mario.

## How a story siege goes

1. **Lobby.** One of the five maps, who attacks, factions, the clock (the map's own, or longer or shorter), Tempo, and **Play both sides** (below). Each map sets its own time of day, weather, and how fast the hours pass.
2. **A short opening.** The camera follows the map's story for about 20 seconds (skippable): three lines of text over a flight along the attackers' way in, from their camp to the last keep. Then the match starts.
3. **Act 1, the approach.** Forward positions on the strategic ground: a ford, a bridge fort, a watch hill, a canyon mouth, a beacon. Each is a **holding**. Defenders delay; attackers take them and win income, time on the clock and ground to build on.
4. **Act 2, the outer works.** The main line: a wall across a valley, the narrows, a river front. Several ways at it: the gate, the walls, a weak point, a way round.
5. **Act 3, the last stand.** The keep, the inner city, the hill. The attackers win by holding its **last objective** for 2 minutes (the Titan's Heart rule in `gc_sim::verdict`, with Siege's own hold time and no unlock time; a contest pauses the hold rather than starting it again, so one regiment slipping in can't wipe out a long hold), or by putting the defenders out (every main building down; in a Siege nobody lays a new main building, except attackers at a forward camp, so the 90 seconds' grace can't drag on).
6. **The clock.** Defenders win when it runs out, or by putting the attackers out (every attacking main building down). The first time the attackers take each holding it adds time (first pass 3 minutes; retaking a lost one adds none, so time can't be farmed), so a fast advance is rewarded and a stalled one runs out.

An act is not a wall that opens: the attackers may go for any holding at any time, and the map lets them skip ahead by a way round. Acts are how the land is laid out, so the story reads in the order most matches play it.

**Holdings** are taken by the Shrine rule (standing regiments within 5 tiles for 20 s; a hostile regiment within 5 tiles contests it), except that regiments up on a walkway don't count, so a fort's holding stands in a yard at least 8 tiles across. Holdings have their own pool (up to 16 a map), apart from Shrines. A holding the attackers take becomes ground they can build on (a forward camp: production buildings and towers within 16 tiles of it), costs every defending regiment 10 morale once, and its share of income changes hands. Defenders can retake it the same way.

**Story beats** are map events, seeded and lockstep-safe as Titan Events are:

- **A beacon:** a holding that, while the defenders hold it, can be lit once; a set time later (first pass 6 minutes) a relief army joins the defenders from a map edge behind the attackers.
- **A hidden way:** a narrow track over a ridge, unseen and closed to the attackers until they find it, by holding a hut beside it for 30 s (a price in time and risk, since money is no price under a war chest).
- **A weak point:** wall pieces built weaker (a culvert over a dry channel, an old breach mended in haste): the same wall at lower hit points, written in the map. Walls never stand on water tiles today, so a culvert is written as dry tiles where the stream runs under in a pipe.
- **Water:** a dam that is a holding (in a Siege its holder works the spillway, a new rule: today only a dam's owner can, and buildings never change hands), a ford that rises with the map's rain, shallows that the rain shuts.
- **Light:** the start hour and the hours' pace (the sky already takes its day's length as a setup field, `Sky.day_ticks`), so a night battle can end at dawn.

**Play both sides:** a lobby option to play a map twice with sides swapped; whoever took the last objective faster wins.

**Siege-only switches:** no gathering, creeps, hamlets, companies or Titan Events; no Ransom or Execute (main buildings hold prisoners today). Prisoners are still taken and show on the result card.

## The five set maps

Each is a hand-written map (the `data/maps/*.ron` format, with the additions in [stage 2](#stage-2--the-map-format-and-the-first-map-map-tools)), asymmetric, with the attackers' camp on one side and the defenders' land on the other. Each has a story, strategic terrain, at least three ways at its outer works, and objectives in acts. Names are Grubcraft's own: the story is inspired by real and famous sieges, never copied from one.

### 1. The Gullet (the few against the many)

*Story:* the only road into the Reach runs along the Titan's throat, between sheer ribs and a bile lake. An old wall closes the narrowest stretch. A few hold it against many.

- **Terrain:** a lakeshore road 12 to 20 tiles wide under cliffs, narrowing to 9 at the Old Wall; the lake on one side (deep, with shallows at its end); ribs too steep to climb; beyond the wall, a hillock and the defenders' town in a valley.
- **Ways in:** the Old Wall in the narrows (a gate and a level-2 wall); the lake shallows at the far end, a ford that rises with rain and is shut in a storm; and a goat track over the ribs, 3 tiles wide and about 100 tiles long over soft, slow going, opened by holding a shepherd's hut, which comes down behind the wall.
- **Acts:** 1, the lakeshore outposts (two watch towers, a beacon); 2, the Old Wall; 3, the hillock and the town hall.
- **Why it isn't one choke:** the narrows are the obvious fight, but the shallows and the goat track make the defenders split a small army three ways. The defenders' income is lower and the attackers' far higher (first pass 160%): few against many.
- **Players:** 1v1 and 2v2, 320 tiles.
- **As written (2026-12-05, `data/maps/siege/the_gullet.ron`):** 1v1 up to 2v2, and 1v2 or 2v1. Bone ridges about 14 tiles high wall in a lakeshore road that bends north from the attackers' basin, 13 to 20 wide, past the Watch Field (a bay about 45 across) to the Narrows, a 10-tile pass cut through rock that the Old Wall (level 2, gate in the middle, two towers behind) closes from cliff to cliff. The bile lake fills the east, with a band of shallows across its north end reached by a beach track under the east ridges. The goat track, a gully about 100 tiles long with a 3-tile floor, climbs from a shepherd's cove south of the Watch Field over the west ridges and comes down behind the wall. The defenders' valley holds the hillock and the town. A relief gully comes in from the south-west behind the camp. The attackers get 160% of the army.
- **Real use (as written):** a big army marches the lakeshore road in line where it is 13 or more, deploys in the Watch Field out of the wall towers' reach, and can only meet the gate 8 tiles wide in the Narrows. The beach track takes a column, and the shallows take a column that rain can shut. The goat track takes a column 3 wide and nothing bigger, closed until the hut is held. The defenders must cover the gate, the shallows and the track's foot at once.

### 2. Deepwall (the night siege)

*Story:* at dusk an army reaches a gorge where a mountain people shelters behind a great wall and a keep on a rock. They must hold until dawn.

- **Terrain:** a broad valley narrowing into a gorge; across the gorge's mouth, a long curtain wall from cliff to cliff with a stream running out under it through a culvert; behind it, a keep on a rock spur reached by a ramp and causeway to its gate; caves at the gorge's back.
- **Ways in:** the culvert (dry wall tiles at half strength where the stream is piped under); ladders and siege towers anywhere along the curtain; the curtain's gate; and, once inside, the causeway to the keep's gate or ladders up the spur's lower wall.
- **Acts:** 1, the dyke and the valley farms (holdings in the field before the wall); 2, the curtain wall; 3, the keep, and the caves as the last objective.
- **Beat:** it starts at 19:00 (dark from about 19:30) and the hours pass about twelve times as fast (an hour in about 1.7 minutes), so dawn comes at about minute 19. If the defenders lit the keep's beacon and still hold it at dawn, a relief army rides down the valley side behind the attackers. On Deepwall holdings add no time: the clock is the night.
- **Why it isn't one choke:** the culvert, the whole length of the curtain and the gate are three attacks at once; the relief army turns the end into a battle on two fronts.
- **Players:** 1v1 to 3v3, 448 tiles.
- **As written (2026-12-05, `data/maps/siege/deepwall.ron`):** mountains about 12 tiles high with cliff edges wall in a valley about 300 tiles wide at the south edge that narrows to about 50 at the gorge's mouth (y 172), and a gorge 48 tiles wide running 150 tiles north to the caves. The curtain wall (level 3) runs from cliff to cliff at x 199 to 248, with the gatehouse at x 206 and the Culvert (x 222 to 228, half strength) over the stream; four towers stand 8 tiles behind it. The gorge stream runs down the gorge's west side to a pool behind the culvert, and the valley stream springs below the wall and bends east down the valley to the south edge, with fords at the dyke, the road, below the east farm and near the camp. The keep's spur (Hall on top, ringed by a level-2 wall with a gate) is a rock about 4.5 tiles above the gorge floor on its east side, cliffs all round, reached by a causeway about 8 tiles wide (5 at its narrowest) that climbs from the gorge floor to its gate. The relief road comes down a side valley 18 tiles wide from the east edge and joins the valley behind the camp. Holdings: the Dyke, West Farm and East Farm (4 players and up) in act 1; the Wall Yard behind the curtain in act 2; the Keep and the Caves (the last objective) in act 3. Barracks: two in the gorge, a third for 4 players and up.
- **Real use (as written):** a big army (9 wide) marches up the open valley in line on any of three ways (the Road up the middle, 12 tiles at its narrowest; the West and East Fields past the farms) and wades the stream at its fords in column, or keeps to the west bank; the dyke is a low bank, not a barrier. The deploying ground before the wall (40 tiles across, centred south of the culvert, its centre out of the towers' reach) holds a whole host formed up. At the wall three attacks go in at once: the gate (9 wide) and the Culvert, and ladders anywhere along the curtain's 50 tiles, where the West and East Curtain ways are 6 tiles wide at the cliffs. Inside, the gorge floor is 9 tiles or more beside the stream, wide enough for a big army in line to march on the caves past the spur; the causeway takes a regiment in column 5 wide to the keep's gate, and ladders can go up the spur's wall from its east side (4 tiles of room at the cliff foot). The relief army comes down an 18-tile side valley in column and comes out behind the camp, so the attackers fight on two fronts at dawn. The checker measures every one of these widths (`cargo run -p gc_mapcheck -- check`).

### 3. The Crown Mesa (the ramp)

*Story:* rebels hold a fortress on a mesa in a land of canyons. The only path up is a single switchback. The besiegers must fight through the canyons and build a ramp.

- **Terrain:** a maze of canyons, 6 to 14 tiles wide, with forts on the rims at the junctions; the mesa in the middle, its cliffs 6 tiles high; a switchback path 3 tiles wide up one face; three ramp sites, each a sloped apron of rubble at a cliff's foot written into the map; dry ground, no rivers.
- **Ways in:** the switchback, guarded by towers all the way up; a **siege ramp** built up the cliff at one of the three ramp sites (a new work in the [kit](#the-siege-kit)), slow and under fire from the walls; and ladders against the low level-2 rim walls where the cliff is lowest (ladders climb only raised walls, so the map puts walls where ladders should go).
- **Acts:** 1, the canyon forts (three, on three routes through the canyons, each a holding); 2, the foot of the mesa and the ramp; 3, the citadel on top.
- **Why it isn't one choke:** three canyon routes to three faces of the mesa; the rim forts command the canyons below with downhill fire, so the canyon you take decides where the ramp can go.
- **Players:** 1v1 to 2v2, 320 tiles.
- **As written (2026-12-05, `data/maps/siege/the_crown_mesa.ron`):** 1v1 up to 2v2. A high broken plateau, about 12 tiles up, is cut by three winding canyons from the attackers' basin in the south to the round basin about the mesa. Each canyon has a junction bowl with a fort (tower, short wall, holding), and two side cuts join the canyons. The mesa is an irregular butte about 6 tiles above the basin floor with cliffs all round. A switchback of three legs climbs its south face to a gate in a cross wall, and level-2 rim walls stand on the faces with ramp sites. Three rubble aprons at the cliff foot are the ramp sites (west, east, north). The citadel's Hall and the last objective stand on top. *Stage 3b (2026-12-05):* each ramp site is a straight slope 9 tiles long and 5 across, from a foot at about 76 sixteenths up to the mesa top at 160 (written as two parallel sloped lines a tile apart, so the slope covers the five tiles the ramp is built on), and each rim wall leaves a 5-tile gap where its ramp comes out on top. Until a ramp is built the gap opens onto a shut cliff; once one stands it is a breach the defenders must hold.
- **Real use (as written):** the east canyon takes a big army 9 wide; the west canyon and the gorge narrow to 5, so a column. The bowls let a column form a line to fight for the forts. The mesa basin is room to deploy (a 40-tile disc, out of the rim towers' reach) and to march on any ramp site. The switchback takes a column 3 wide under the rim towers. Ladders go up the rim walls, and a ramp built at a site (siege kit, stage 3b) is the big army's way up: a column three abreast climbs it in about 12 s and comes out through the rim wall's gap, and the Broodmother Bulk goes up after it (`siege-ramp`).

### 4. Marrowmere (the lake city)

*Story:* a rich city stands on an island where a river runs into a lake. Two bridges reach it, each with a fort at its land end. Upstream, the city's dam holds back a reservoir.

- **Terrain:** a wide lake, the river running in from the hills through fords that rise with rain; the island city walled at level 3; two bridges, each with a bridge fort on the shore, the north one near the river's mouth; shallows across the lake on the far side, a causeway of ford-deep water that the map's rain shuts; the dam upstream in a narrow valley, with the defenders' outpost on it, a holding.
- **Ways in:** storm a bridge fort and cross its bridge; ford the river when it is low and come round the lakeshore to wade the shallows; take the dam (its holder works the spillway in a Siege), then send its water down on the fords and the north bridge, or break it for a flood that strikes everything downstream to the lake (a burst stops where the river meets the lake, so it never reaches the city).
- **Acts:** 1, the dam and the upriver fords; 2, the bridge forts; 3, the island city's gate.
- **Why it isn't one choke:** three approaches over water, each changed by the dam and the weather. Rain closes the fords and helps the defenders; the dam is a prize for both.
- **Players:** 2v2 to 3v3, 448 tiles.
- **As written (2026-12-05, `data/maps/siege/marrowmere.ron`):** every side count from 1v1 up to 3v3, uneven ones too. Rolling hills on the north and east edges, and a bent valley from the north edge where the river runs past the dam (a Dam work across a stretch with a ford, the defenders' outpost beside it, a holding whose holder works the spillway). The river winds through open land with two wide upriver fords and falls into the lake's north shore. The lake has a scalloped shore round the walled island city (level 3 ring, a gate on the west, north and east). Two causeways 9 wide stand in for the bridges until the kit's stone bridges, the west one from the attackers' meadow and the north one by the river's mouth, each with a bridge fort at its land end. A band of shallows crosses from the east shore. The relief army comes up from the south edge to the north bridge fort.
- **Real use (as written):** big armies march the west meadow in line and deploy before the west bridge fort out of its reach. Each causeway takes a column or a narrow line 9 wide to an island gate. The upriver fords take a line (they are wide) until rain shuts them. The shallows take a column round the far side, and a storm shuts them. Whoever holds the dam can send a front down on the fords and the north causeway.

### 5. The Ribwall (the great walls)

*Story:* the capital lies inside the Titan's ribcage. Each rib is a ridge; between them, valleys run down to the city behind a double land wall. Above it all stands the Sternum, a peak that sees everything.

- **Terrain:** four valleys between five ribs, each valley 14 to 24 tiles wide, crossing passes over the ribs; a moat (a stream dammed in front of the wall); an outer wall at level 2 and an inner wall at level 3 with towers every 16 tiles; the Sternum peak on the attackers' left, its top in reach of the outer wall for artillery.
- **Ways in:** down any valley to its gate; over the passes from one valley to another to come at an unwatched stretch; and the Sternum, whose holder sees 32 tiles round it and whose artillery outranges the walls' towers.
- **Acts:** 1, the valley watch forts and the Sternum; 2, the outer wall; 3, the inner wall and the palace square.
- **Why it isn't one choke:** four valleys and the passes between them make it a wide front, the map for big team games; the Sternum is the strategic mountain both sides want.
- **Players:** 2v2 to 3v3, 640 tiles.
- **As written (2026-12-05, `data/maps/siege/the_ribwall.ron`):** every side count from 1v1 up to 3v3, uneven ones too. Five curved bone ribs run north to the walls. Between them, four valleys narrow and widen between about 15 and 21 tiles, with three passes over the ribs. The outer wall (level 2, a gate at each valley's mouth) and the inner wall (level 3, two gatehouses set off from the outer gates) run from mountain to mountain, with towers every 16 tiles. A moat of still water in front of the outer wall leaves a dry causeway at each gate. The capital lies in an irregular bowl behind, with the palace square. The Sternum peak stands west of the valleys, with a winding road to its top about 80 tiles from the outer wall. A relief road comes into the city from the north edge.
- **Real use (as written):** each valley takes a big army in line (14 at its narrowest), and the passes take a column 6 wide from one valley to the next. The glacis before the moat is room to deploy, out of the walls' reach. Each gate causeway takes a line 9 wide through the moat to its gate. Ladders go up the walls from the dry strip between moat and wall. The Sternum road takes a column, and its holder sees over the outer wall.

## The fortress siege (random land)

The second form, after the set maps: a fortress laid on random grown land by a fortress builder grown from the computer players' ring planner (`steward/ringwork.rs`), in three sizes (Outpost, Castle, Citadel), with its acts made from its rings. It gets its own short plan when stage 6 starts.

## Fortifications on every map

- **The defending side shares them.** Every defending player may man any wall or gatehouse on the map, open and lock its gates, and counts as inside its Walled Town. Today manning takes only the player's own walls and the town fill only its owner's (`manning.rs`, `towns.rs`), so this is a Siege-only rule. Each defending player is given a share of the forts and buildings, so each has something of their own to lose.
- **Faction character:** each faction's walls keep their twists. Castle Walls drop stones; Mausoleum Walls mend from every death at their foot; the Choir has no gates, walks through its own walls and its walls drop without power, so its maps place its Resonators and they become targets; Brood walls heal on root-veins and wither when the veins are cut, so its maps lay its veins. A set map's walls take the defenders' faction's look, laid by the map's lines.
- **Town life** (lanterns, smoke, carts, worn paths) runs inside the towns and forts. Drawing only.

## The siege kit

Built at an attacker's camp or forward camp with the war chest. It is a Siege-only list, **not added to Conquest rosters** (no faction stat changes). Each piece has one set of rules for every faction, and a faction look and name. Existing units keep their numbers, so a Rocket Cart or Broodmother Bulk is already artillery that hits walls.

| Piece | What it does | Ember Clans | Carrion Concord | Shard Choir | Brood |
|---|---|---|---|---|---|
| **Ram** | The Battering Ram's rules (siege, x3.0 against Fortified, hits only buildings), with a roof: arrows at it do half | Battering Ram (exists) | Coffin Ram | Resonance Spike | Butting Grub |
| **Siege tower** | A heavy one-model siege regiment pushed at walking pace to a raised wall; docks and puts foot onto the walkway 4 wide | Seiro | Bone Belfry | Phase Arch | Climbing Hulk |
| **Wall-breaker** | Artillery that hits only buildings: reach 44, slow, nothing within 10 tiles | Ishibiya (stone thrower) | Corpse Flinger | Shatter Harp | Spitting Gorge |
| **Siege ramp** | A drawn line built up a cliff face, as a bridge is built over water | Earth ramp | Bone ramp | Glass stair | Resin ramp |
| **Mantlets** | The existing barricades (70% from arrows, 80% from blows to the front, within 2 tiles) | Cart Barricade | Coffin Barricade | Glass Barricade | Husk Barricade |

**New rules the kit needs:**

- **Siege blows spread.** A blow from a ram, wall-breaker or siege unit on a wall tile also does a third of its damage to the next wall tile along the line each way, so engines wear a stretch and make breaches of 2 to 4 tiles. Infantry hacking still makes 1-tile gaps.
- **Breach rubble.** In a Siege, a wall tile or gate felled by blows leaves rubble on its footprint and on the tiles within 2 of it on both sides of the wall, so the ground in a breach is slow and nobody charges through it (today rubble covers only the footprint, one tile deep).
- **Siege tower docking.** A tower reaches a raised wall tile over rampable ground with no stakes, rubble, barricades or water in its last 6 tiles, docks in 5 s, and then works like the ladders' climb (`Command::Climb` and the ladder-head fight in `manning`) with a front 4 wide, full damage and no spear bonus against it; up to 2 regiments go over. It stays a regiment, so towers shoot it first and the walking grid never changes under it.
- **Siege ramp.** A drawn work of its own (not a bridge: bridges must span water), only at the ramp sites a map writes, 5 tiles wide, built tile by tile by workers from the foot up (first pass 20 s a tile) while the attackers hold the ground at its foot. Ground heights never change in a match, so each ramp site is written into the map as a sloped apron already climbing the cliff, closed to walking; a finished ramp tile opens its tile, so the ground under it is already a slope that the climbing, downhill and sight rules read correctly. It can be knocked down like a bridge, and the regiments on a fallen tile drop to the foot, hurt.
- **Braced gate.** A defending foot regiment standing in the gateway behind a shut gate gives the gate +50% hit points against blows while it stays there.
- **Faction twists:** the Choir's **Phase Arch** has no bridge (Choir foot within 6 tiles phase onto the walkway at the same 4-wide front); the **Resonance Spike**'s blows spread a half; the **Corpse Flinger** raises a Bone Pike regiment inside the walls for every 10 soldiers it kills there, as the Corpse Catapult does; the **Spitting Gorge** leaves acid where it hits for 6 s, as the Acid Bloater does.

## Real use

How armies of each size move through the terrain and the works, in traffic and in combat, and how Siege combines with the other systems. Measured numbers are from the stress scenarios in [40](40-real-play-checks.md); the rest are targets the map checks hold every set map to.

### Canyons and valleys

- **Width sets the fight.** A canyon 9 tiles or wider takes a regiment in line (the `wide_ways` check's big-formation width); 5 to 8 tiles, a column or a narrow line; under 5, a column two abreast only. Every route on a set map is checked at its narrowest, and every act has at least one route 9 tiles wide, so a big army is never forced into single file to play the map.
- **The heights rule the floor.** Archers on a canyon rim or a ridge reach 115% shooting down and can't be reached by melee from the floor; the attackers take a rim fort to clear the canyon below it. Woods on the rims and Gut Fog in the low ground hide ambushes ([20](20-ambushes.md)).
- **A big army (24 to 48 regiments)** marches a long canyon in column of march with a drawn road and deploys at its mouth (the column deploys at its head and forms within 6 tiles of its place). Two armies meeting head on in a canyon jam; brigades let go at tight ways (`brigade-big-gate`), so each act gives room to deploy before its works: at least 40 tiles of open ground in front of each main line.

### Passes, ridges and hidden ways

- **A pass** is a canyon at the top: the same widths. A ridge too steep to walk is a wall nobody has to build.
- **A hidden way** (the Gullet's goat track) is 3 tiles wide: a column two abreast, about one regiment every second or two in a brigade. It takes a raid of 2 to 6 regiments round in good time; a whole army takes too long and is seen coming once it is through. That is the point: the way round is a threat that splits the defenders, not a second front of the same size.

### Rivers, fords, lakes and causeways

- **Fords:** troops in water take 120% in melee and go slowly; a ford rises with rain and shuts in a storm; floods run down from rain and burst dams. A ford is a real way only in fair weather, and the map's weather setting decides how often it is open.
- **Bridges** (3 to 5 tiles) and **causeways** (5 tiles) take a column three to four abreast. 16 regiments (352 soldiers) cross a two-lane bridge in about 32 s (`army-bridge`). A bridge fort at the land end makes the crossing a gate fight. A bridge or causeway falls with the regiments on it into the water, and they come out on the nearest bank hurt and in disorder.
- **Dams** as built: the spillway sends a front down onto fords below; a burst floods everything downstream. On Marrowmere the map writes the dam so a burst drowns the far causeway and the upriver fords, never the city hall (dams refuse to drown a main hall today).

### Gates

- **A gate is 3 tiles (2.84 open).** Regiments fold into a column: one regiment about every 0.86 s apart, a brigade every 1.7 to 1.9 s; 200 soldiers through in about 21 s (`gate`), 48 regiments in about 50 s (`army-gate`).
- **A sally (2 to 4 regiments)** leaves by an Auto gate in 5 to 10 s. An Auto gate won't shut on its own soldiers, so a rout back through it carries the pursuers in: defenders lock a gate they mean to hold. Choir defenders step out through their own walls anywhere.
- **A broken gate** leaves 3 tiles of rubble (and in a Siege the tiles round it): slower than an open gate, with no charges. The gatehouse archers and the towers' bolts make the gateway the costliest ground in act 2, so the gate should be one attack of several.
- **Engines at the gate:** a ram reaches it in column with its escort behind, the escort clear of the gateway. A braced gate holds the ram longer, at the cost of a regiment out of the walls' fight.

### Breaches, walls and ramps

- **Breach width** is measured on the walking grid (2 cells a tile) across the gap, since a diagonal or curved wall is a staircase of tiles meeting at corners. A 1-tile gap passes a file one abreast. Two abreast needs 3 tiles (the widest two-abreast column is exactly 2.0 tiles). The widest unit, the Broodmother Bulk (2.7 tiles), needs 3. The clearance check adds breaches and ramps: no order sends an engine or monster at a gap narrower than itself.
- **The breach is the battle line.** Defenders fill it with a block whose frontage matches the gap; attackers come at it head on through rubble, with no charges. Packed attackers there are the blast tower's best target (up to 1.75 times, half splashing on up to 4 neighbours within 2 tiles), so attackers feed the breach from reserves 20 tiles back. Blast towers can't hit within 8 tiles of themselves, so an attacker who gets inside gets under them.
- **Ladders:** 9 s to climb, 3 wide, half damage, spears and pikes half again against climbers. **Siege towers:** 4 wide, full damage, 2 regiments over each, only up clear, rampable ground. **Siege ramps:** 5 wide, so a column three abreast or a monster goes up; slow to build under the walls' fire, so mantlets go in front of the ramp's foot.
- **Defenders on a walkway** hold a tile a soldier, up to 24 tiles a regiment. A stretch that falls under them drops them into the breach hurt (10 hit points each, never the last) and in disorder.

### Relief armies and two fronts

- When a beacon's relief army arrives behind the attackers, the attackers' rear becomes a front. Stakes, barricades and a line of spears facing out are their answer, as at a real siege's outer line. The relief army enters from the map edge in column and deploys in the open ground the map leaves for it.

### With the other systems

- **Fire** burns ground (scrub, woods, thicket), not buildings. Fire arrows and fire-pots set the woods on an approach alight; rain stops fire.
- **Night:** sight cut to 45% of the day's, unlit regiments seen only within 6 tiles, so torches give an attack away. Deepwall's night is the mode's showpiece.
- **Heroes:** blinks obey walls, shut gates and cliffs (no dash over a wall or up a mesa); abilities that do x1.5 to structures help at a breach.
- **Fliers:** there is no air layer yet, so nothing flies over a wall or a ridge. When fliers come, Siege needs its own rule for them.
- **Prisoners:** a routing regiment that has run 5 s, is caught, and has no friend within 8 tiles gives itself up, so a broken defence in the streets loses men fast.

## Computer players

Siege lives or dies on its AI. Each sim stage gives the computer players enough to use what it adds, and stage 5 makes them good at it.

- **Map knowledge:** each set map writes its routes as chains of waypoints (the ways at each act, with their widths) and its beats. The AI marches a route leg by leg as a player draws a road, since the route search alone always picks the cheapest way, and it reads the beats as the map's plan, so it doesn't have to discover a goat track or a dam's use from the ground alone. The Steward gets a Siege economy (spend the war chest; no gathering), since today it assumes gathering.
- **The besieger:** picks a main route and one or two threats from the map's routes (cheapest ground, fewest towers covering it, weakest wall, weather), takes holdings in order of what they open, builds a forward camp at each, sends a raid round a hidden way once found, uses the dam or the Sternum when the map has one, brings wall-breakers onto the towers covering its main stretch before the stretch itself, rams with escorts at the gate, ladders and towers at once to stretch the garrison, and feeds breaches from reserves. Against a relief army it turns a line to face it.
- **The defender:** holds act 1 to delay, not to the death, and falls back in good order when a holding is lost; mans each sector by threat with a reserve on the wall street; plugs breaches with spears matching their width; braces a gate a ram comes at; lights the beacon; sallies with cavalry against unescorted engines and ramp builders; opens the spillway on an army in the fords; falls back to act 3 when act 2 has two breaches it can't hold.
- **No rehearsal yet.** The battle Warlord rehearses in a fork of the sim, but a fork carries no buildings (`fork.rs` sets `conquest: None`), so it can't rehearse a siege. Siege AI scores its plans without forking.

**Done means:** two General computer players finish every set map, with the attackers winning 40% to 60% of games on each map averaged over faction pairs (no single pair outside 25% to 75%), and no engine standing idle for more than 60 s.

## Ground rules for every stage

- **One sim thread for Siege,** three sim PRs (stages 1a, 1b and 3; stage 6 adds one only if the fortress builder needs it), each taking one rules-version turn (`sim-next`, `scripts/rules-bump.py`) and re-blessing the golden replays once.
- **No faction stat changes.** Existing units, buildings, walls, towers and powers keep their numbers. New pieces (the war chest, holdings, beats, the kit) get their own numbers. Anything that would need a faction's numbers changed goes to Mario first.
- **Siege only.** Conquest and Field Battle play exactly as before.
- **Every PR:** `scripts/pre-pr-check.sh`, `/simplify` and `/code-review` on Opus, guides, the Codex and docs updated in the same PR, its stress scenarios added and run, and computer players using the feature before it counts as done.
- **Maps are played through, not only looked at:** every set map gets its own stress scenario (armies of 6, 16 and 32 regiments marched along every route to every act's works, timed) and real-match screenshots before it is called done.

## Build plan

### Stage 0 · Measure (dropped)

*Dropped by Mario (2026-12-05): no measuring. The first-pass numbers stand.* It would have been:

Headless tests of today's engines at today's walls (the Battering Ram, Mausoleum Engine, Rocket Cart, Broodmother Bulk and Monolith against a gate, a gatehouse and each faction's wall at each level, with and without defenders; ladders against a manned stretch; the gaps they leave), and what each faction can spend in 10 minutes from a war chest at the first-pass income, with supply from 120 to 180. *Haiku 5.5 runs; Opus 5.5 reads the results.*

### Stage 1a · Siege rules (sim PR 1)

- `SiegeSetup` on the Conquest world: roles, the war chest (start stores, base income without gathering, upkeep, the attackers' share), holdings (taking, income, supply, forward camps, morale, first-take clock time), the tower cap, no new main buildings, the last objective and the clock in `gc_sim::verdict`, the Siege-only switches.
- A bulk setup command (host only, first turn) that lays finished buildings and drawn lines (walls, gates, gatehouses, towers at their levels, weak pieces at their hit points) in one go and brings the walking grid and the side grids up to date once; the defending side shares the fortifications.
- Lobby, roles and the result card (Sonnet helpers); Codex entries.
- First AI: today's assault and manning aimed at holdings and the last objective, and a Steward that spends a war chest.
- **Checks from day one:** a hand-laid test map with a Citadel-sized set of works and 3v3 armies held to the six-player tick budget and the 8 MB sim heap; the bulk lay held to a time budget; the structure pool (2,048) checked against the biggest map's works.
- Stress scenarios: `siege-match` (holdings taken and retaken, the clock win and the last-objective win) and `siege-sally` (a rout carries its pursuers through an Auto gate; the defender then locks it).

*Lead: Opus 5.5 high (sim, verdict, replay and net formats). Sonnet 5.5: lobby, result card. Haiku 5.5: tests, stress scenarios, docs, golden re-bless.*

*As built (stage 1a, 2026-12-05, SIM_VERSION 121 / replay FORMAT 72 / network PROTOCOL 62):*

- **Rules** (`gc_sim::siege`, tests in `siege_tests.rs`). `World::siege(&SiegeSetup)` turns a fresh Conquest world into a Siege at tick 0: who attacks (a mask), the clock, the attackers' share, the holdings and the map's works. The war chest pays every player 3,000 Grub and 600 Marrow a minute in 5-second instalments through the ordinary earnings, so upkeep applies; attackers get 130%. Holdings are taken by the Shrine rule (an unbroken regiment within 5 tiles for 20 s, regiments on walls not counted), raise their holder's supply by 10 (from 120, at most 180) and pay 200 Grub and 50 Marrow a minute. The defenders lose 10 morale (a new reason, *ground lost*) whenever the attackers take one, and the attackers' first take of a holding that adds time puts 3 minutes on the clock. The attackers win by holding the last objective for 120 s, the hold pausing while it is contested (`Win::Keep`, to the lowest attacker); the defenders win when the clock runs out (`Win::Clock`, to the lowest defender); Annihilation still ends a Siege either way. Gathering, trade, ransom, recruiting and executing prisoners, barter, gifts, hamlet hiring, rumours, shops, robbing and companies are refused. No new main building or outpost, except an attacker's forward camp within 16 tiles of a holding it holds. At most 12 towers a player beyond the map's own. The Concord's Indentured and other regiments that take no supply take 3 in a Siege (call 5). The defenders share their works: any defender mans, sets, fills and mends any defender's walls, gates and towers.
- **The map's works** are laid finished, at their own hit points, by the same `SiegeSetup` rather than a bulk command: every machine builds the Siege after the Conquest plan from the same seed, and the replay records it (`SiegeRecord`), so no network command is needed. Drawn walls are laid in lengths below the 32-tile drawing limit; Brood and Choir walls are laid whatever the veins and power, which are only worked out on the first tick, with Pustules and Resonators inside the walls to keep them fed after it. The holdings have their own pool (16); the works fit the structure pool (2,048).
- **The fortress siege on random land** (`gc_game::siege_plan`, the first of the stage 4 options, ahead of its stage): on any Conquest lobby map, the defenders' keep is the start farthest from the attackers' camp, ringed 16 tiles out by a finished wall of the owner's faction at level 2, four sides each with a 5-tile gate (a Gatehouse on the side facing the camp; the Choir's walls have no gate and are walled through), four corner towers, two by the main gate and two at the forward post. Defenders' halls stand inside, the attackers' camps 14 tiles apart on their side. Holdings: the forward post (act 1, adds time), *Before the gate* (act 2), the keep (act 3, the last objective) and up to two Shrines (act 1). The clock is 30 minutes. Every side size works, even and uneven, up to six players: the lobby's teams become Attackers (team 1) and Defenders (the rest). Each player starts at tier 2 with 5,000 Grub and 1,500 Marrow, its workers and a first army of its cheapest tier 1 and 2 fighters, an attacker's with a siege engine where its faction has one.
- **Lobby and screen** (Sonnet helper): Siege in the Mode stepper, a Siege clock row (Short, Standard, Long) in place of Tempo and Victory, sides named Attackers and Defenders; in a match, a Siege panel (the clock, the viewer's side, every holding with its holder and how far it is taken, the keep's hold), rings on the ground at each holding that fill as one is taken, news lines when a holding changes hands, and a result card that says how it was decided. The Guide's Mechanics tab has a Siege entry with the numbers read from the simulation.
- **Computer players:** the Marshal goes for the ground of the Siege where it would go for the Titan's Heart: an attacker the first holding its side doesn't hold, act by act, then the keep, and it stays on the keep once held; a defender the holding the attackers hold that is furthest along the story. The Steward in a Siege gathers nothing and hires nothing, keeps 5 workers (9 as a defender), arms to its cap, builds production (up to 5) instead of housing and expansions, and sends workers to mend walls, gates, towers and halls below 80% (a defender its allies' too; not the Brood, whose workers are used up).
- **Checks:** stress scenarios `siege-match` (Generals play a 1v1 to its verdict, a 2v3 for ten minutes and a 3v3 for five; holdings taken and taken back, supply inside the Siege's caps, the 3v3's simulation heap within the Conquest soak's 48 MB) and `siege-sally` (routed archers carry their pursuers in through an Auto gate; once locked, no more get in). The last-objective win is covered by the rules tests rather than the AI match: in today's AI games the defenders hold out.

### Stage 1b · Story beats (sim PR 2)

Beacons and relief armies (spawned by the sim at their time, so no player command is needed over the network), hidden ways (closed to the attackers until the hut is held), dams as holdings whose holder works the spillway, the map's start hour and the hours' pace, and Play both sides. AI lights beacons, takes huts and works the spillway. Stress scenario `siege-beats` (a beacon lit and its relief army arriving; a hidden way opened; a held dam's spillway opened on a ford).

*Lead: Opus 5.5 high. Sonnet 5.5: the Play both sides card. Haiku 5.5: tests, docs.*

*As built (stage 1b, 2026-12-05, SIM_VERSION 122 / replay FORMAT 73 / network PROTOCOL 63):*

- **Beacons and relief armies** (`gc_sim::siege`). A beacon is a holding. While a defender holds it, any defender may light it once, with the new LightBeacon order; the Siege panel has a Light the beacon button for defenders. Six minutes later (`BEACON_DELAY_SECS` = 360) the lighter's relief army comes in at the map's edge and attack-moves along the beacon's road, fighting what it meets. A map may also give a not-before hour for the relief, but the hour clock comes with the set maps. In the fortress siege the beacon stands behind the keep (act 3), held by the defenders from the start. Each defender still in the match gets a relief army of 6 regiments. It comes in at the map's edge behind the attackers' camp and marches through the camp and the forward post to outside the main gate, so the attackers get a second front. A defender who is out of the match gets no army. Events show news lines when a beacon is lit (with when the relief comes) and when the relief arrives.
- **Hidden ways** (a track a map writes, bending through up to 8 points). Its tiles are shut to everyone at the start. Once the attackers have held the hut beside it (a Hut holding) for 10 seconds after taking it (`HUT_HOLD_SECS`; with the 20 s taking, the plan's 30 s in all), the tiles open for good. A hut pays nothing and adds no supply, clock time or morale hit.
- **Dams as holdings.** A map may lay a finished dam with a holding by it. Whoever holds that holding, and nobody else, works the spillway. The dam's owner can't work it once the attackers take the holding.
- **Income and cost.** A beacon or a dam is a holding like any other: it pays, raises supply, shakes the defenders when taken and adds clock time on a first take. A hut does none of these, founds no forward camp, and is never the last objective.
- **Play both sides** (lobby and screen). A Siege-only option, with a row in the host's settings and in the lobby room. The map is played twice with the sides swapped. After round 1's verdict, the post-game screen shows round 1's result and a "Round 2: swap sides" button. On one machine the button opens a new lobby with every team swapped. Online, the host's button takes every player back to the lobby with the sides swapped. Each player marks ready again, anyone who left during the match is played by the computer, and the others see "The host starts round 2". After round 2 the screen shows both rounds and the winner: the side whose attack held the keep faster wins. If only one side took the keep, it wins. If neither did, or both took it in the same time, it is a draw.
- **Computer players.** Defenders light the beacon once the attackers hold any ground holding or are taking the beacon. Attackers take huts. Whoever holds a dam's holding works its spillway.
- **Not in 1b:** the start hour and the hour pace. They came with the set maps (below), since the fortress siege uses the lobby's sky. No map placed hidden ways or dams in 1b; the story maps do now (below).
- **Checks:** stress scenario `siege-beats`, and the golden replay `replays/conquest-siege-1v1.gcr` (a scripted 7-minute Siege: the beacon lit, the attack, and the relief coming).

#### As built: the story maps

Built 2026-12-05, after stage 1b, with the five set maps in `data/maps/siege/` (SIM_VERSION 123: only the re-recorded Siege golden moved; the replay format and network protocol stay).

- **Lobby.** Play > Host > Mode: Siege lists every Conquest map first (a fortress laid on that land, as before), then the five story maps: The Gullet, Deepwall, The Crown Mesa, Marrowmere and The Ribwall. Each has a short blurb in the lobby. A new Siege starts on The Gullet.
- **How a map's siege block is laid.** A story map lays its own works and holdings from its map file, not from the fortress builder: its walls (at their levels, with their weak pieces), gates, gatehouses and towers; the defenders' halls (the map's hall for a defender's seat, else a hall at that defender's start); every player's base; the map's barracks; its holdings for the match's player count; and its beats.
- **Holdings and works by player count.** A holding or work marked `min_players` appears only when the match has at least that many players in all, both sides counted.
- **Beats.** The beacon sits on the holding the map names. A defender who holds it can light it once, and the relief army comes in along the map's road after its delay, and not before the map's dawn hour if the map sets one. The hidden way stays shut until the attackers hold the hut beside it. The dam holding is the map's dam (Marrowmere): whoever holds it works the spillway.
- **Sides.** Any side sizes from 1v1 to 3v3, and uneven splits too. Team 1 attacks, as in the fortress siege. A side with more players than the map has starts shares them round.
- **Hours and size.** A story map keeps its own start hour and hour pace: Deepwall starts at 7 pm, and its relief comes at dawn. The Size setting does not apply to story maps, which keep their own size. The Siege clock setting still applies.
- **Two fixes on the way.** The random-land fortress's gates now stand along their walls (stage 1a had turned them across the walls). Bases are no longer built on top of wall lines.
- **Stress scenario.** `siege-story`: computer Generals fight each story map at another split, for eight minutes: The Gullet 1v1, Deepwall 3v2, The Crown Mesa 1v2, Marrowmere 2v2 and The Ribwall 3v3. In each, the attackers take ground.
- **Not built yet.** The opening camera flight and story lines (stage 7); AI that uses a map's written routes (stage 5); and rain_percent, the map's wet weather. (Ramp sites came with stage 3b, below.)

### Stage 2 · The map format and the first map (map tools)

- **First, rivers:** a `rivers` entry (a line of points, a width and its fords) that cuts the channel and writes the flow, levels and ford tiles the water engine needs, with a test that dams, stretches, floods and rising fords work on a hand-written map as on grown land. Then the rest of what siege maps need: lakes and shallows; wall, gate and tower lines and forts with their levels and weak pieces; ramp sites with their aprons; holdings by act; the last objective; the attackers' camp; routes as waypoint chains with their widths; beats; works and holdings tagged with the fewest players they appear for (so one map plays 1v1 to 3v3); the opening's camera path and text. The checker (`gc_mapcheck`) gains siege checks: every route's width, at least two routes at every act's works besides the gate, at least one 9-tile route per act, 40 tiles of deploying room before each main line, the camp out of reach of every defending tower and unit counting the downhill and wall bonuses.
**Built so far (rivers, 2026-12-05):** written maps take `rivers` (points, width, mouth width, levels per point, valley, speed, fords) and `lakes` (shape, level, depth, edge; shallows no deeper than 5 sixteenths). The loader cuts channels, gentle banks and fords and writes the flow and levels the water engine reads, keeping grown land's rules (water stays in its banks, runs downhill, shores take the level); stretches, rising fords, fronts and dams work on a written river (`crates/gc_map/tests/written_rivers.rs`), and the map checker checks rivers run somewhere, fords can be waded and levels never climb. See [07](07-world-and-maps.md#map-format-and-tooling).

**Built so far (siege format, 2026-12-05):** sloped line stamps (`to`), and the `siege` block: clock, camp and defenders' starts, story text and camera path, start hour, hour length and rain, holdings by act (`last`, `held`, `adds_time`, `min_players`), works (walls of three levels with weak pieces, gates, gatehouses, towers, halls, barracks and dams, with seats and `min_players`), routes with widths, gate and hidden marks and deploying points, ramp sites and beats. The checker's siege checks run on every map with the block (holdings' yards, the last objective, reach, the camp's distance from the works, measured route widths, two routes besides the gate and a 9-wide one per act, 40 tiles of deploying room), and the picture draws routes, works and holdings. See [07](07-world-and-maps.md#map-format-and-tooling). The map carries the block to the game (`Map::siege`) for sim stage 1 to lay. Siege maps live in `data/maps/siege` and are listed in `gc_map::SIEGE_MAPS`, not in the Conquest lobby; all five maps are written and check clean (see each map's section above): Deepwall, The Gullet, The Crown Mesa, Marrowmere and The Ribwall. Every map plays any side count it has starts for, including uneven ones (1v2, 2v3), with extra works and holdings tagged for bigger matches.

**Built so far (looks from the real game, 2026-12-05):** once Siege laid the maps, screenshots from real matches showed the high ground as vast flat pale tables and the woods as perfect circles. The game colours ground by height (above about 175 sixteenths it draws pale bone whatever the land paint), so behind each rim the mountain masses now drop to green and golden uplands at 85 to 125 with forests, rolling swells and high basins, and only the rims, narrow rocky ridges and snowy summits stay high and pale. Woods and tall grass are lumpy clusters, the straight rivers bend, and the Gullet's lake shore wanders. Every rim, way, width, work and route is as before: the camp's and defenders' walkable stretches are unchanged (to within 1.2%), so the uplands are out of reach.

- **Deepwall** first, as the slice that proves the mode: written, checked, played through with its stress scenario and screenshots.

*Lead: Opus 5.5 high (map design and the format). Sonnet 5.5: writing the map file and tuning it from screenshots. Haiku 5.5: screenshots, docs.*

### Stage 3 · The siege kit (sim PR 3)

- Spreading siege blows, breach rubble, siege towers docking (on the climb code), wall-breakers, siege ramps (their own drawn work at written sites), the ram's roof, braced gates, the faction twists of the kit; built at camps and forward camps.
- The clearance check learns breaches, docking and ramps.
- AI uses each piece simply.
- Stress scenarios: `siege-breach` (a wall-breaker opens a level-2 stretch; 8 regiments in column go through, then a Broodmother Bulk), `siege-tower` (a tower docks under arrows and puts 2 regiments on a manned walkway), `siege-ramp` (a ramp built up a 6-tile cliff under fire; a column and a monster go up).
- **Models, in parallel from stage 1:** fifteen new models (three rams, four siege towers, four wall-breakers, four ramp kits; the Battering Ram exists), with building stages and pre-cut chunks for the towers. Mantlets are the existing barricades. Until a model lands, a piece shows as its faction's closest existing model. **Built (2026-12-05):** all fifteen models, their tower looks and chunks and the clearance check are in the repo, in two packs, not yet named by any rule: see [49](49-siege-models.md).

*Lead: Opus 5.5 high. 3D models: Sonnet 5.5 alone (the 3D modelling rule). Haiku 5.5: tests, stress scenarios, docs.*

*As built (stage 3a, 2026-12-05, SIM_VERSION 124 / replay FORMAT 74, which carries the kit's unit fields; the network PROTOCOL stays): everything in stage 3 but the siege ramps, which follow as stage 3b with the ramp sites (the Crown Mesa needs them).*

- **The kit is a list of its own.** Each roster has a `siege_kit` list after its heroes, so no unit number moved: 11 new units (Ember: Seiro and Ishibiya; Concord: Coffin Ram, Bone Belfry, Corpse Flinger; Choir: Resonance Spike, Phase Arch, Shatter Harp; Brood: Butting Grub, Climbing Hulk, Spitting Gorge). The Ember ram is the existing Battering Ram, marked as the Clans' ram and still trained at the Workshop. A kit unit's record carries its piece and twist (conquest unit schema 9). The Ember siege tower is spelt Seiro because the game's font has no ō.
- **Where they are trained.** In a Siege every main building of an attacker's (its hall at the camp, at any tier) trains every piece of its faction. Defenders can't, and outside a Siege nobody can, so Conquest and Field Battles are unchanged. The numbers are one set for every faction: a ram is tier 1, 100 Grub, 300 hit points; a siege tower tier 2, 220 Grub and 60 Marrow, 800 hit points, walking pace 1.25; a wall-breaker tier 2, 200 Grub and 80 Marrow, reach 44, 80 a shot every 10 s.
- **The rules** (`gc_sim::siege_kit`), every one a Siege's alone. Engines hit only buildings: they neither shoot at regiments nor wound one in melee. Rams and towers have roofs (half from volleys). A siege or artillery blow on a wall tile does a third (the Resonance Spike half) to the next wall tile each way. A wall tile or gate felled in a Siege leaves rubble 2 tiles round its footprint. A shut gate with a defending foot regiment within 2 tiles of it is braced and takes two thirds of each blow. A wall-breaker never shoots from nearer than 10 tiles: closer, it backs off first; when night or fog cuts its sight inside 12 tiles it can't shoot at all and waits where it is. A siege tower ordered to climb a raised wall (`Command::Climb`) walks to it, docks in 5 s if its last 6 tiles are clear of rubble, stakes, barricades and water, and then up to 2 of its side's foot regiments ordered to climb within 2 tiles of it go over it instead of up ladders: the fight at the head is 4 abreast at full damage, and spears get no bonus against it. Twists: the Phase Arch lets Choir foot within 6 tiles phase up; the Corpse Flinger's shots hurt the enemies on the wall piece they hit and those touching it (12 hit points a soldier; its own side's climbers are spared) and every 10 it kills there rise inside as Bone Pikes for 30 s; the Spitting Gorge leaves acid where it hits. Engines refill lost crew at their side's reinforcement points like any regiment.
- **Looks.** Each piece wears its own model ([49](49-siege-models.md)); the Ember ram is the Battering Ram. The ramp kits are drawn since stage 3b; the towers' assembly looks and chunks wait for tower building to use them.
- **Computer players.** An attacker keeps a siege train of up to 2 of each piece (2 rams, 1 tower and 4 wall-breakers since stage 5), one piece for every 3 fighters, and doesn't train past it. Its engines keep out of field battles. They go to work on the fortifications by the ground the army fights for, or, while it fights for open ground, by the first walled holding still to take; a besieger knows the fortress it marches on, so engines walk up to walls they have not seen yet. A ram goes for the nearest gate, a wall-breaker for the nearest tower and then the wall, and a siege tower for the nearest raised wall tile it can dock at (one its enemies man first). Up to 2 foot regiments near a docked tower climb over it. A Siege's first army brings the faction's ram.
- **Checks.** Sim tests (`crates/gc_sim/tests/siege_kit.rs`) for every rule. The clearance check learns breaches (the 3 tiles one struck tile can open fit the widest unit and a column) and docked towers (their 4-wide front fits a column and every climber), and measures each piece by its stand-in model. Stress scenarios `siege-breach` (a wall-breaker opens a stone wall; 8 regiments in column, then a Broodmother Bulk, go through) and `siege-tower` (a tower pushed 40 tiles under a watchtower's fire docks at a manned wall; 2 regiments go over it and fight the holders). `siege-match` also checks that the attackers bring a siege train and work the walls with it. A Haiku helper wrote the two new stress scenarios.

*As built (stage 3b, 2026-12-05, SIM_VERSION 125 / replay FORMAT 75, which carries a Siege's ramp sites, and BUILDING_SCHEMA 17, for the ramp role; the network PROTOCOL stays): the siege ramps and the Crown Mesa's ramp sites.*

- **Ramp sites.** A Siege lays up to 4 ramp sites from its map (`gc_sim::ramps::RampSetup`, a foot and a top). Each site is the band of tiles 5 wide along the straight line from foot to top, squared off at both ends. Ground heights never change in a match, so the map writes the slope already there; the Siege shuts every site's tiles to everyone when it is laid, as a hidden way is shut. The random-land fortress has no ramp sites, and neither do the other story maps.
- **Building a ramp.** Each faction has a ramp building, last in its list: Ember Earth Ramp, Concord Bone Ramp, Choir Glass Stair, Brood Resin Ramp. Each is tier 1, 5 Grub a tile, 4 s a tile, 400 hit points a tile, a drawn line only. Only a Siege's attackers can lay one. A worker draws it from near a site's foot to near its top (within 4 tiles of each, either way round, with `Command::BuildWall` or `DrawLine`), and the whole site is laid at once, less any tiles the player's ramps already cover, or nothing if anything stands on it. Nothing else can be built on a ramp site, and a ramp can't be put up a tile at a time. It is built a tile at a time from the foot row up, as a bridge is from the bank, and several workers on it share the work: four Hands build the Crown Mesa's 45-tile west ramp in 105 s. A Brood Gnawer is not used up by it.
- **Using it.** A finished tile opens its ground, which is already the slope that the climbing, downhill and sight rules read. It is anyone's to climb once it stands: the defenders can come down it too. A ramp tile falls to blows like a bridge tile. The ground shuts again, and every regiment standing on it drops to the ramp's foot, each soldier losing 10 hit points (never the last), and is put in disorder. The same site can then be laid again to fill the gap.
- **Looks.** A ramp is drawn from its faction's ramp kit ([49](49-siege-models.md)), one 5-wide piece a row, tilted to the slope under it and let down so the deck's face is the ground soldiers walk on. A row shows its footing while any tile of it is under half built, then its frame, then a finished deck (two variants), with kerbs on both sides, a post every second row, the toe at the foot and the head at the top. A row with a tile under half its hit points shows broken planks, and under a fifth the burnt piece. The build menu offers the ramp only to an attacker on a map with ramp sites; it is drawn with the wall tool and laid whole, as a bridge is.
- **Computer players.** An attacker's Steward lays a ramp at the site whose foot its army holds: at least 3 of its fighting regiments within 30 tiles of the foot, no enemy regiment within 12, and enough Grub for the whole ramp; the site with most of its fighters near if more than one qualifies. Only one ramp goes up at a time for a side. It keeps up to 4 workers on its ramp until it is built, and lays the site again if tiles fall. Its army then climbs a ramp wherever a route over it is shorter, since a finished ramp is open ground. The Marshal does not yet march the army to a ramp site on purpose; that comes with routes in stage 5. In the 8-minute `siege-story` Crown Mesa game (1v2) the attacker's army never gets within 70 tiles of a ramp's foot, so no ramp goes up there yet.
- **Checks.** Sim tests (`crates/gc_sim/src/siege_tests.rs`): a site is shut until the attackers build a ramp up it from the foot (a defender can't lay one, the ramp is laid whole, built from the foot, and opens tile by tile), and the regiments on a ramp tile that falls drop to its foot, hurt. The map checker checks that the middle 3 tiles of each site are standable ground, that every tile of a site is on the map, clear of works and of other sites, that the three tiles past its top are open ground with no work on them, and that a map has at most 4 sites. The clearance check holds the sim's ramp width to the widest unit with room each side and a column three abreast, and the kit's decks to it. Stress scenario `siege-ramp`, on the real Crown Mesa (Ember Clans and Brood against the Concord): all three sites start shut; four Ember Hands build the west ramp in 105 s, once the one tower reaching its foot is pulled down (single Hands don't live under a tower's bolts; covering the builders is the army's work); only that site opens; four Brood foot regiments three abreast reach the top in 12 s and a Broodmother Bulk in 12 s; then a computer attacker whose army starts at the east foot lays a ramp at 41 s and has it built by 345 s, its workers walking from the camp. `siege-story` reports the attackers' ramp tiles on the Crown Mesa. A Sonnet helper drew the ramp kits and the build menu.

### Stage 4 · The other four maps (map tools)

The Gullet, the Crown Mesa, Marrowmere and the Ribwall, one at a time, each written, checked, played through with its stress scenario and screenshots, and played once by two computer players to the end.

*Lead: Opus 5.5 high (design and review of each). Sonnet 5.5: writing and tuning the map files. Haiku 5.5: screenshots, docs.*

### Stage 5 · Siege AI (no sim change)

The besieger and the defender as above, on every set map. Stress scenario `siege-streets` (defenders fight a falling back from a breach to the last objective). Checked by two General computer players finishing every map, each side size once.

*Lead: Opus 5.5 high. Haiku 5.5: test runs.*

*As built (stage 5a, 2026-12-06, no sim change: the computer players only; SIM_VERSION, replay FORMAT and the network PROTOCOL stay). Stage 5b follows: the attackers don't yet win a story map.*

- **What was wrong.** A survey (`STRESS=siege-survey`, run by hand) played every story map 1v1 and 2v2 between General computer players to the end. Before this stage every game ran out the clock with the attackers stuck at act 1: the defenders kept retaking act 1, the attackers walked home after every fight, a besieger never reached tier 2 (it wanted 12 workers and a Siege keeps a few), its cannon filled its siege train so no ram or tower came, and its supply was full of fighters with no room for a new engine.
- **The front.** In a Siege the army gathers at the front, not at home, so what it trains walks to it: an attacker at the holding its side holds nearest the ground it fights for next (its forward camp), a defender at its line, the outermost holding of its inner acts that it still holds, the one nearest the attackers. A besieger sets out with a first wave's worth (16 supply) and is fed as it trains, rather than waiting for a wave that grows with the game.
- **Which ground.** An attacker fights for the last objective once its side holds it; else for its own ground (past act 1) the defenders are taking back, the deepest first; else the lowest act it doesn't hold, within an act open ground before the defenders' own (a dam deep in their lines waits) and then the nearest. A defender leaves act 1 to its forts (it doesn't go out to retake it, and never raids a camp, which ends no Siege), and goes out to retake other ground only when the fight looks winnable against every attacker it knows of within 100 tiles of it, those it can't see counted where it guesses they went. The last objective it always fights for. So once a breach is lost it falls back to its inner acts rather than dying in it, and comes again when the odds turn. Having retaken ground, it goes on to the next only if that fight looks winnable too.
- **Standing off and storming.** Ground under the defenders' towers (any tower whose reach, plus 6 tiles, covers it) an attacker doesn't walk up to while its siege kit is on the way: it stands just out of every tower's reach, at least 40 tiles from the ground, and fights whoever comes out to it but doesn't go at the walls. It storms when the fight there looks winnable (its towers counted), or nearly so with its supply full, or with no engine within 120 tiles, or after 150 s at most (the clock runs for the defenders). Storming, it marches in through any open gate or breach; held up short of the ground for 20 s, or under towers that cover it, it knocks down the towers, gates and walls in its way. Bare walls with no tower behind them it doesn't wait for.
- **The siege train.** Either side reaches the tiers in a Siege whatever its workers (the war chest pays, and the Clans' kit is all tier 2). A besieger's train is counted by its pieces, so cannon it fields besides doesn't fill it: up to 2 rams, 1 siege tower and 4 wall-breakers, one piece for every 3 fighters (a tower its menders keep up falls only to several breakers shooting at once). It keeps room in its supply for the pieces it is short of while it may train one, so a lost ram is replaced. Wall-breakers shoot at the weakest tower by the ground first; rams go for the nearest gate.
- **Menders are fair game.** A defender's workers mending the works, or an attacker's building a ramp, under a fight are fought like regiments: left alone, they undo what the siege kit knocks down.
- **Ramps.** An attacker whose ground stands up on a height (the top of a ramp site within 70 tiles of it) holds the foot of the site the fewest towers cover first, so its workers can lay the ramp there (stage 3b), while its kit works the rim above; not once some of its army is up on the ground by another way, and for 150 s at most at one foot, since defenders on the rim can keep a ramp from going up.
- **Marching up.** Regiments more than 36 tiles from the ground the army holds march up as one body, with one order, before each takes its place in the ring round it; engines march apart at their own pace. An order apiece for a whole army across the map ran the computer's orders dry, and a third of the army never set off.
- **The journal** (the side panel's "the computer plays this side" line) names the Siege ground: the ground of act 2, the last objective.
- **Checks.** Stress scenario `siege-streets`: on The Gullet the defender's Old Wall has lost its gate and towers, and two General attackers (Clans and Brood) fight one General defender (Concord) for 12 minutes. The attackers take the wall's ground (between 3:30 and 9:00 across this stage's runs, 8:12 now), the defenders are back nearer their inner acts within 90 s of losing it, and if the attackers get onto the last objective (they did at 10:17 in one run) the defenders come back at it.
- **Survey results.** Every story map 1v1 (Clans attacking the Concord) and 2v2 (Choir and Brood attacking the Clans and the Concord), General against General, played to the end: all ten games still end on the clock. The attackers now hold all of act 1 on every map, act 2 as well on Marrowmere, and on The Gullet their engines bring down every wall, gate and tower of the Old Wall, but with even sides they lose the fights for the inner acts. With two attackers against one defender (`siege-streets`) they take act 2, and in some runs act 3 and the keep.
- **Left for stage 5b.** Winning a siege with even sides; marching a map's written routes leg by leg; defenders manning sectors by threat, plugging a breach with spears, and sallying against unescorted engines; relief armies answered by a turned line; the dam and the Sternum used on purpose.

*As built (stage 5b, 2026-12-06, no sim change: the computer players only; SIM_VERSION, replay FORMAT and the network PROTOCOL stay).*

- **What was wrong.** Surveys of the Gullet after stage 5a showed two things. An attacker's army refilled, and its new regiments were trained, at its camp, 160 tiles and more behind the fight, while the defenders' halls stood 40 tiles behind theirs. And two attackers went at the walls one at a time, each beaten in turn, the second setting out as the first fell back (an attack on a building set out without waiting for the army to gather, then turned for the ground). Their siege trains, one each, also kept a fifth of the side's supply in engines long after the walls were down.
- **Forward camps.** Once the ground an attacker gathers at is more than 64 tiles from every main building of its own, it puts up a main building there, at a holding of its own (the rule lets an attacker found a camp within 16 tiles of one), 10 tiles back towards home off the holding's yard, and then 2 production buildings beside it. It trains at the buildings nearest its front first, and its spent regiments refill at the new hall, as a main building reinforces those near it. Not with an enemy regiment within 24 tiles of the ground; by an ally's holding it puts up production only.
- **Setting out together.** A besieger sets out for its ground once most (70%) of its fighters, and of each ally's, are at the rally point the allies share (or already up at the ground, an ally's attack to join), not strung out along the road back from refilling or a lost fight; after 45 s of waiting it goes anyway. With ground to take it goes for nothing else. Standing off, it counts its allies' fighters within 80 tiles in the storm's odds, and goes in as soon as one of theirs is in.
- **Taking and keeping ground.** Having stormed ground the defenders held, it gathers there (its rally and its next forward camp move up with it) before it sets out for the next, rather than going straight on with what was left and losing the ground behind it. Ground its side holds that the defenders are taking back it doesn't give up for its losses alone while any of its army stands on it (its battles still draw off from a fight they would lose).
- **The siege train.** A side's train is shared: an attacker counts its allies' rams, towers and wall-breakers in its own, so two attackers bring one train between them. With no walls or towers left by any ground still to take, it trains no more pieces and its supply goes on fighters. Engines whose walls are down go for the defenders' other buildings by the ground (halls and barracks: every main building down puts the defenders out); never bridges or dams.
- **Sallies.** A defender sends up to 2 of its fast regiments (cavalry and other shock troops) against an enemy siege engine or worker within 60 tiles of its line with no enemy fighter within 16 tiles of it, and brings them back when it falls, is guarded, draws off, or after 40 s. The journal says "Sallying with 2 riders against an unguarded enemy siege engine".
- **Checks.** `siege-story` now reports each map's forward camps and checks the attackers put some up: in its eight minutes every map gets at least one (Deepwall 3v2 three, The Ribwall 3v3 two). The other siege scenarios pass as before.
- **Survey results.** The same survey (every story map 1v1 and 2v2, General against General, to the end): all ten games still end on the clock. Attackers now put up forward camps on every map and take further on some (The Crown Mesa's act 2 in both games, Deepwall's act 2 in the 1v1; on The Gullet 1v1 the defenders are down to half the attackers' fighters by the end), but with even sides they still lose the last fights by the defenders' own halls. With the war chest every side's supply is full, so the attackers' larger share of the chest buys no larger army: that is a rule for Mario, not the computer players.
- **Not built yet.** Marching a map's written routes leg by leg (the routes stay in the map file: the match doesn't carry them, so that needs a sim change); defenders manning sectors by threat with a reserve and plugging a breach with spears; relief armies answered by a turned line; the dam and the Sternum used on purpose.

### Stage 6 · Fortress siege on random land (a sim PR only if needed)

The fortress builder (nested rings from `ringwork`, three fortress sizes, the layout rules, acts from the rings) on grown land, with its own stress scenario. It is a map-generator job; if it needs anything new in the sim, that is this stage's sim PR.

*Lead: Opus 5.5 high (the builder). Sonnet 5.5: the lobby entry and pictures. Haiku 5.5: tests and docs.*

### Stage 7 · A siege you remember (no sim change)

The openings' flights and text; the pre-cut collapse chunks and the cracks and holes that docs/26's sieges you can see still lists; a siege tower's ramp dropping; a relief army's horns; the siege overlay on the minimap (holdings, acts, breaches, the beacon's countdown); news lines and sounds for "Breach!", "The gate is down", "Holding taken", "The beacon is lit" and "Relief at dawn"; a siege theme that builds through the acts.

*Lead: Sonnet 5.5 (render, UI, sound); Opus 5.5 reviews. 3D chunks: Sonnet 5.5 alone.*

### Stage 8 · Siege playtest

One playtest in the real game: every set map against computer players and a Play both sides match, with clips of each new piece and real-match screenshots, a report of what is clunky or breaks across systems, and fixes filed. Fixes are for what is broken or clunky, not balance (no balance pass, Mario 2026-12-05). *Haiku 5.5 and Sonnet 5.5 capture; Opus 5.5 judges.*

### Order and timing

Stage 1a, then 1b. Stage 2 starts with stage 1a (the rivers come first and need no sim change) and Deepwall is finished after 1b (it needs the beats). Stage 3 follows stage 1b in the sim thread, beside stage 2; the kit's models start with stage 1. Stage 4 follows stage 3 (the Crown Mesa needs the ramp). Stage 5 follows stage 4; stage 7 runs beside stage 5. Stage 6 can run any time after stage 3. Stage 8 closes it. At most two threads at a time (the sim thread, and the maps or AI thread), plus a modelling thread. Deepwall is playable against the computer after stage 3.

### Later, with their own plans

- **Last Stand** (the roadmap's Co-op Siege): players hold a set map's town together against Titan-spawn waves.
- **Mines and sappers,** and gatehouse oil.
- **Restage a siege** from Conquest, and the campaign's stronghold battles (both need the setup command to carry hit points, a sim change).
- **Forks with buildings,** so the Warlord can rehearse a siege.
- **The kit in Conquest,** if Mario wants it.

## Targets (not measured: Mario, 2026-12-05)

What the first-pass numbers aim at. Nothing is tuned against these by a tournament; the stress scenarios check the ones marked with a scenario.

| What | Target | How |
|---|---|---|
| Attackers' wins | 40% to 60% on each map averaged over faction pairs; no pair outside 25% to 75% | siege tournament |
| Match length | 25 to 45 min | siege tournament |
| Act 2 reached | minute 8 to 15 | siege tournament |
| War chest | every faction can replace its losses and build engines, but not everything at once; no faction short of what it can spend | stage 0, headless test |
| Holdings | taking act 1 swings supply by 20 to 30 a side | siege tournament |
| Breach width | engines 2 to 4 tiles, infantry 1 | stage 0, `siege-breach` |
| Siege tower | docks from 40 tiles on flat ground under one arrow tower's fire, keeping over half its hit points | `siege-tower` |
| Siege ramp | a 6-tile cliff ramped in 2 to 4 minutes under fire | `siege-ramp` |
| Routes | 16 regiments march every route of every map to its act's works within the map's set times | each map's stress scenario |
| Sim cost | the Ribwall at 3v3 within the six-player p99 tick budget; sim heap within 8 MB | benchmarks in CI |

## Calls for Mario

*All approved by Mario on 2026-12-05 ("yes to everything"), with every side size from the start.*

1. **The five set maps are written by hand,** in the same RON format as Ribcage Pass, with rivers added to the format first. Recommended: yes. Every match on a map is the same story, and an author places the culvert, the goat track and the beacon exactly.
2. **The war chest replaces gathering.** Recommended: yes: start at tier 2 with 5,000 Grub and 1,500 Marrow and about 3,000 Grub and 600 Marrow a minute without gathering, sized in stage 0 so money stays a choice. The other choice, gathering at five times the rate, keeps the factions' gathering twists but makes raids on workers matter more than the siege.
3. **Holdings raise supply:** the cap starts at 120 and each holding adds 10, up to 180. Recommended: yes. It makes the terrain matter when money doesn't.
4. **Towers are capped** at 12 a player beyond the map's own. Recommended: yes, or a war chest buys a forest of towers.
5. **The Concord's Indentured regiments count against supply in a Siege.** Recommended: yes. Today they take none, and a siege's deaths would fill the Tithe; it is a change to a faction rule, so it is yours.
6. **The siege kit is Siege-only.** Recommended: yes, so Conquest balance doesn't change.
7. **Every side size,** even and uneven (1v2, 2v1, 2v3, 3v2 and the rest), from the start.
8. **Fortress siege on random land comes after the five maps,** and **Siege in 1.0.** Recommended: yes to both.

## Checks on this plan

**First review** (Opus, 2026-12-04, against `main` at #487): fifteen points, all folded in. A fork has no buildings, so the Warlord can't rehearse a siege; fire burns ground, not buildings; tower and unit ranges with the downhill and wall bonuses; rubble covers only the fallen footprint (hence breach rubble); allied defenders can't man each other's walls or share a Walled Town (hence shared fortifications); the Burrowers' Tunnel has no sim code, so nothing depends on it; the lobby's real sizes and the 40-regiment cap; main buildings hold prisoners (Ransom and Execute off); spawn commands are host-only (relief armies are spawned by the sim); breaches would always be one tile without spreading siege blows; works can't be built under a preparation phase that keeps attackers 40 tiles off (the phase was cut); defenders on a wall could hold an objective below it; a docked siege tower must stay a regiment; one multiplier can't balance sixteen pairs; two abreast needs 3 tiles; no fliers; a dam must be placed so its burst misses the hall; `siege-sally` and `siege-streets`; the benchmark and bulk-lay budget moved to stage 1; stage order and Opus leading the hard map work.

**Second review** (Opus, 2026-12-05, of the rework for Mario's steer): twelve points, all folded in. Hand-written maps have still water today, so stage 2 adds rivers to the map format first; only a dam's owner works its spillway and a burst stops at the lake, so dams are holdings in a Siege and Marrowmere's water was redrawn; walls never stand on water, so the culvert is dry tiles; Deepwall's night was retimed to fit the match; the war chest alone would cap supply in two minutes and buy a forest of towers, so holdings raise supply, towers are capped and upkeep applies; Indentured regiments slip past supply (a call for Mario); Annihilation's grace would never end with a war chest, so no new main buildings in a Siege; the hold pauses on a contest and time is added only on a first take; holdings are counted off walkways and have their own pool; the hidden way is opened by holding a hut, not by paying; ramps are their own work at written sloped sites, since heights never change and bridges must span water; ladders climb only raised walls; the goat track is about 100 tiles; even sides first; stage 1 split in two; AI routes as waypoint chains and a Steward that spends a war chest; night is 45% of the day's sight, not a 45% cut.
