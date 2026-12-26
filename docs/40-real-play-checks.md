# 40. Real-play checks

Mario's rule (2026-10-30): looking right in Blender is not enough; what
counts is how things work in play. Past misses were gates units couldn't
walk through and bridges too narrow to cross properly. Two cheap checks run
on every pull request, and failures block the merge.

## 1. Clearance check

`crates/gc_game/src/clearance.rs`, run by `cargo test --workspace`.

Every passage troops walk through or over is measured twice: as the
simulation walks it (its footprint) and as the player sees it (its finished
model, measured from the baked triangles at chest height, 0.1 to 1.2 tiles
above its floor: the threshold or deck under the middle of the way through). Each is held against:

- **the widest walking unit**: the widest model across (flyers left out),
  plus 0.1 tiles each side. Today the Broodmother Bulk, 2.7 tiles;
- **a column of line troops two abreast**: twice the widest file spacing of
  any foot regiment of nine or more soldiers. Today the Mantid Reapers,
  2.0 tiles;
- and the model must leave open what the footprint lets through.

Passages today: every gate and gatehouse (footprint: its long side) and
every bridge, measured at the narrowest width a player can draw (3 tiles, `gc_sim::drawn::BRIDGE_WIDTHS`); drawn bridges are built from each faction's kit (`bridge_kit`), and everything that stands along a deck's edges in it (rails, posts, the heads at the ends, the crown) is held to the same need by `drawn_bridges_leave_their_deck_open`.

Problems already found are listed in `KNOWN` with what fixes them. A new
problem fails the check; so does a listed one that has been fixed, so the
list only shrinks. It is empty today (2026-10-31): all three problems found when the check was built are fixed.

| Passage | Problem | Fix |
|---|---|---|
| ~~All six gate and gatehouse models~~ | ~~the door leaves were modelled shut across the doorway: 0 tiles open~~ | fixed 2026-10-30: doorways 2.84 to 2.93 open, doors are separate swinging leaf models ([26](26-fortifications.md), "How gates are drawn") |
| ~~Timber Bridge model (every faction's bridge shows it)~~ | ~~its rails leave 1.4 of the 2 tiles open at chest height~~ | fixed 2026-10-31: drawn bridges are 3 to 5 tiles wide and built from the timber kit, rails on the outer edges (#334, #362) |
| ~~Every bridge~~ | ~~the Broodmother Bulk (2.7 tiles) is wider than the 2-tile deck~~ | fixed 2026-10-30: the narrowest bridge is 3 tiles (#334) |

A dam's walkway is a passage too: `passages()` measures it at the narrowest dam, 3 tiles.

## 2. Stress scenarios

`crates/gc_game/src/stress/`, run in CI on Linux in release:

```text
cargo test --release -p gc_game stress_suite -- --ignored --nocapture
STRESS=gate cargo test --release -p gc_game stress_suite -- --ignored --nocapture
```

Each scenario plays armies of the real game data through a hard place,
checks what must hold, and reports what it measured. The runner times every
tick (p50, p99, max) and the whole scenario. The report is printed and
saved to `target/stress/report.txt` (CI keeps it as the `stress-report`
artifact). The whole suite takes a few seconds.

| Scenario | What it plays | Checks (last measured) |
|---|---|---|
| `gate` | 200 Ember soldiers (4 spear, 3 sword, 2 bow regiments and horse) march through one Gate in a Palisade across the map | all through and standing within 75 s (20.6 s; 21.8 s before regiments made room for each other, 27.0 s before columns grew forward), no soldier lost |
| `bridge` | a column of 6 regiments crosses a two-lane Timber Bridge over a deep river while 3 archer regiments shoot from the far bank | all across within 70 s (23.6 s, 30.6 s before columns grew forward; a routed regiment, running from the archers, no longer counts as part of the column), no regiment strays off the deck into the river |
| `queued-orders` | 4 Ember regiments get, in one tick, a march up to their Gate, a Shift-queued march through it and a Shift-queued attack on an enemy regiment beyond | the enemy beaten within 100 s, every regiment that fought did so through the Gate (3 of 4 fought), none lost |
| `forest-retreat` | 6 regiments fall back west through 16 tiles of woods broken by thicket, 6 foot regiments chasing from 24 tiles behind; the player re-sends any that stop | every regiment out, fallen or caught within 85 s, at least half get out (before regiments held until bloodied: 43 s, 6 of 6 out, 108 of 132 soldiers). Since regiments hold until bloodied (2026-10-30), one the pursuers catch fights it out instead of running at the first blows, so a caught regiment no longer has to get out in time: 18.2 s, 6 of 6 out, 104 of 132 soldiers |
| `ai-walls` | a General (Ember) on Ribcage Pass against an Ember base walled all round with a Palisade and a Gate | it hits the wall and gets inside within 10 minutes (5:11, 5:23) |
| `forest-pass` | 12 Ember regiments march 86 tiles east past a 40 by 56 tile forest packed with staggered thicket clumps, lying right across the straight way, with open fields north and south | all arrived and standing within 65 s (47.6 s; 40.4 s before blocks kept their spacing near woods and buildings, which costs this march a few seconds and saves far more in bases), at least half the pace of a straight march on open ground (60%), under a tenth of regiment-ticks in the forest (0%: the army goes round), no soldier lost |
| `armies-crossing` | two armies of the same player, 6 regiments each, swap places head on along the same rows, 54 tiles apart | all arrived and standing within 30 s (19 s), at least 70% of a straight march's pace (94%), no soldier lost |
| `town-gaps` | 8 regiments march north through their own town of 76 Farmsteads built right across the map in 4 rows, streets and lanes 2 tiles wide, every other row shifted so no street runs straight through | all through and standing within 40 s (16.1 s, 20.9 s before columns grew forward, first through at 9 s; 38 regiment-seconds in disorder from crowding, 53 before columns grew forward), at least half a straight march's pace (111%: a column narrowing into a street walks its extra depth forward, so its centre gets ahead of a straight march), no soldier lost |
| `army-gate` | 48 Ember regiments (936 soldiers: spears, swords, bows, horse) eight abreast on a 128-tile map march through one Gate in a Palisade across the map | all through and standing within 240 s (70.4 s since regiments take turns, [42](42-armies-that-march.md#over-a-bridge-in-full); 50.0 s when they walked through each other, 63.3 s before regiments drew up beside a taken spot and kept their spacing near walls, 70.3 s before columns grew forward, 79 s before trailing; 14 regiment-seconds stuck before the gap, 296 before trailing; 1,193 in disorder from crowding, 1,380 and 1,568 before), no soldier lost |
| `army-bridge` | 16 regiments (352 soldiers) four abreast cross a two-lane Timber Bridge over a deep river, all ordered at once | all across and standing within 150 s (31.4 s, 33.3 s before regiments made room, 41.3 s before columns grew forward, 73 s before trailing; 4 regiment-seconds stuck, 241 before trailing; 286 in disorder, 299 and 373 before), no soldier lost |
| `mountain` | 8 regiments ordered onto spots on a hill's steep south side (4 tiles high, sides falling over 8 tiles) | the hill has a steep side, every regiment stops, none stands on steep ground at the end |
| `taking-turns` | six regiments a side, sent as a player sends them, over a 4-wide, a 3-wide and a bent bridge and through a gate: one way, both ways at once, and as enemies (from four starts, judged together) | everyone over and standing in time (33 s one way, 40 s both ways: 25 to 31 s); under 2% of men off a bridge's edge (7% of a bent one's stepped tiles, 8% in a fight) and 5% past a gate's posts; under one man in a thousand drawn over the water, and everyone at his place at the end; under 3% inside a man's place of another regiment; no soldier lost but in the fights |
| `bridge-flood` | a column of 6 regiments (the first 3 setting off at 45 s, the third to stand on the weak span until it goes, the rest 14 s later) crosses a Timber Bridge 3 tiles wide over a flowing river (`Arena::flowing`) as a squall rolls a catastrophic flood down it, with logs torn off bank woods above; enemy archers first wear the bridge's first span over the water to 58% (under the strain line, over the sweep line); a second bridge 28 tiles upstream | a catastrophic flood comes; the weakened span is swept away while it runs (55.8, 58.8 and 59.8 s, row by row); every sound pier stands; a regiment is on the span when it goes and washes up out of the water (1); none walks off the deck into the river; every regiment still short of the gap goes round by the upstream bridge on its own within 10 s (3 regiments, 0.9 s); all across and standing within 150 s (90 s), no order given twice |
| `bridge-flood-armies` | two armies of the same player, 11 regiments and over 200 soldiers a side, cross one Timber Bridge 3 tiles wide opposite ways after a catastrophic flood has shut the ford upstream | at least 200 a side (212); the flood has shut the ford; no regiment stuck (getting under a quarter tile nearer its goal, `March::stuck`, now reported by every march) more than 10 s (1.9 s); all arrived and standing within 180 s (33 s, 37 s before regiments made room, 41 s before columns grew forward), at least 20% of a straight march's pace (50%), no soldier lost |
| `carry-on` | 12 regiments, half sent before and half after a catastrophic flood shuts the only ford; and 12 sent over a river with no bridge, where a Timber Bridge goes up after a minute | at least half have to wait (7 at the ford, all 12 at the river); at most 2 are broken by the water (none); all over and standing within 90 s of a way opening (31 s and 25 s), on the one order each was given |
| `crest-crossing` | a General's army of 8 regiments (spears and swords) is ordered across one ford while a squall rolls a catastrophic flood down the river, on a 96-tile arena; the enemy stands well back; then two regiments are put down in the ford with the crest 10 s off | a flood of Flood band or more comes down and shuts the ford; the General sees the crest and waits for it; no regiment is swept away; the first is over within 20 s of the ford opening again; at least 75% of the army is over the river by the end; the two in the ford leave it before it shuts |
| `river-raid` | a General on grown land (seed 3, 250 Grub, as in `river_ai.rs`) plays eight minutes, three times over with other dice, with a bridge of an enemy's over the river, in its sight | in each at least 2 pieces go in (seen afloat, not only ordered) and a strike or a jam on the bridge (its hp goes down, or debris jams on it); rafts cost no more than 10% of what it earned, plus one raft's 12 Grub; no more than 2 of its workers die (first run: 2 pieces in, bridge hp 2100 down to 2046, no workers lost) |
| `river-match` | two Warlords (Clans v Clans, Swift) play 15-minute Conquest matches on three grown river maps (seeds 5, 9, 11, where armies meet floods at fords) under a 10 s squall every minute from 3:00 | the squalls send a flood of Flood band or more down the river; the minds use the river (journal lines for holding waves short of fords, splitting waves, waiting for crests, the floodplain, rafts, burning jams); the floods sweep no more than 2 regiments out of the fords in all three (10 floods, 1 wave held, 1 regiment swept, 12 s) |
| `dam-walkway` | two armies of 200 cross a dam's 3-wide walkway opposite ways, with the reservoir drowning the ford above; then a Broodmother Bulk, a Siege Engine and a line of 8 files cross the same walkway | both armies across in about 33 s, the longest stall 3.8 s, nobody in the reservoir |
| `dam-burst` | a full dam breaks with a column on its walkway, a regiment wading a ford 40 tiles below, and a bridge 70 tiles below already hurt | the burst is catastrophic and told within 1 s; the troops on the fallen tiles wash up on a bank; the column behind re-routes at once by the bridge below (watched until the flood takes that bridge too, about 28 s later); the wader is swept; the hurt bridge falls; the fords above reopen in about 2 s |
| `ai-ring` | two Generals (Ember Clans and Carrion Concord) play Conquest on Four Teeth for up to 30 minutes with no victory rule, so each has the whole time; up to four matches, until each has walled its town in one of them (in about three matches in ten one General is kept too poor by the other's raids to pay for its wall in time, and which matches those are changes with any change to how battles play) | each walls its town all round within 30 minutes in one of the four matches (one or two played as a rule), and a town walled all round has a gate; it also reports how many of each side's walls were drawn as curves (since 2026-11-22) |
| `rally-point` | 12 Ember regiments come up in single file to one rally point beside a row of 9 Farmsteads, as a base's new regiments do, then all are sent to one spot 48 tiles off, as an army is | all at the rally point, standing in good order for 5 s, within 60 s (29.9 s; never before regiments made room for each other: they stood in one heap, out of order, for good); all marched off and standing in good order within 60 s (28.5 s; never before); under 200 regiment-seconds in disorder gathering (67; 1,592 in 150 s before) and under 400 marching off (164; 1,718 before); no soldier lost |
| `gated-towns` | six walled towns on a 192-tile map, one a side, each with a Gate in its south wall; each side's regiment marches out of its own Gate and home twice, so every gate swings again and again | each march done within 60 s, every regiment where sent; every gate swung (48 swings); six sides' grids cost less than one more whole grid (0.93 MB more than one grid, 5.44 MB before sides' grids shared cells); gate swing tick 8.7 ms typical, 18 to 21 ms slowest (20.7 and 41.6 ms before) |
| `brigade-ford` | 8 Ember regiments, four abreast and two deep, ordered as one group (a brigade, [42](42-armies-that-march.md)) wade a river by its one ford, 8 tiles wide; the same march is played first as separate moves | as a brigade the last arrives no more than 15% later than apart (42.3 s against 40.6 s), first to last no further apart (11.6 s against 12.5 s), in no more disorder (18 regiment-seconds against 129); every regiment arrives, no soldier lost, both ways |
| `brigade-gate` | the same 8 through one Gate in a Palisade across the map | the same three limits (42.3 s against 38.0 s; 2.2 s against 10.4 s; 26 against 119) |
| `brigade-column-gate` | 12 regiments two abreast and six deep through the same Gate | the same three limits (30.8 s against 36.1 s; 5.6 s against 13.2 s; 64 against 161) |
| `brigade-corner` | the 8 march from the south side of a thicket to its north side, back round its east corner, so the way doubles back and the brigade lets go | as a brigade about as apart: the last arrives no more than 10% later (58.0 s against 58.4 s), first to last and disorder within 25% (20.4 s against 20.8 s; 82 against 78); 74 s and 142 before a brigade let go of a way that doubles back |
| `brigade-big-gate` | 24 regiments eight abreast and three deep through one Gate: rows too wide to come in to a file in time, so the brigade lets go | the same limits as `brigade-corner` (52.0 s against 52.8 s apart; 23.0 s against 23.6 s; 383 against 396, since regiments take turns at a gate), on the average of five starts a tile apart, because which of so many goes first moves one march by 15%; 85 s when 24 filed through as a brigade |
| `evolve_tithe` | a Brood regiment hurt in a skirmish (13 of 32 Skitterlings left) cocoons; a Chitin Guard cocoon is attacked by Ember spearmen; a third regiment marches close past the hurt cocoon; a Concord and an Ember regiment fight by a Reliquary, with fresh regiments of both sides coming up as it thins | the hurt Skitterlings come out as 7 Spitters (its share of 16); the attacked cocoon stands put, loses 4 and kills none, then comes out as Shellbacks; the close march past the hurt cocoon takes 6.6 s; the Concord raises the Bound 11 s in (16 Bound Dead from a grave of 26), earns 200 Tithe in about 2 minutes, Indentures at the fullest grave left and marches it 60 tiles off (it crumbles), is refused militia from a hamlet an Ember regiment stands by and hires it from a free one (gone after 120 s), and its hurt undead by the Reliquary are refilled, paying Tithe |
| `charges` | Mounted Samurai charge from 30 tiles into the front of Bone Pikes, unbraced and braced; into Katana Samurai from the front, flank and rear; into the flank of Bone Pikes locked with Katana; uphill onto Katana on a summit and out of woods; two Generals play Conquest, Ember Clans against Carrion Concord | unbraced pikes lose 52 hp to the horse's 32 and are ploughed back 1.7 s; braced they lose 26 to 47, the horse is disordered 3 s and nothing is ploughed; into Katana the front ploughs 1.7 s, the flank and rear 1.95 s; locked pikes hit in the flank lose 58 and cost the horse nothing; uphill the bonus falls from 71 to 30 with no plough, out of woods to 64; the Generals brace (20 times) and pull horse out to charge again (once) within two matches |
| `dropped-player` | Conquest on Ribcage Pass with no victory on (a side put out would end the cover early), side 1 a General and side 0 a Recruit (since 2026-12-01: a General against it now finishes a beaten side within the six minutes); at six minutes side 1's player drops, the side stands idle 30 s, then the cover mind (`gc_match::cover`, [11](11-networking.md#disconnects-and-rejoining)) takes it over for six minutes and hands it back | nobody commands the side while it waits; the computer takes it and gives it back; the cover mind gives orders and runs the economy (424 orders, 64 economy clicks); the side builds or trains (36 regiments and buildings made while covered, counted as they appear, as its net count can fall under attack; 7 buildings and 18 regiments to 25 and 35); no orders for the side once given back |
| `frontier` | a grown Medium Conquest map (one site of each kind): a Clans regiment comes to the ruined waystation; a Brood regiment to the Titan scar, then walks 40 tiles off; a Clans regiment finds the lost caravan and robs it; the relic barrow's camp is read; then two Generals play nine minutes from the start | the cache (150 Grub, 40 Marrow) is banked once; the scar stays the Brood's and its side still sees round it in fog after the regiment has gone; the robbery pays 300 Grub and 60 Marrow, every hamlet likes the Clans less and the caravan is gone; the barrow is a camp of 2 or more creeps with a tier-3 prize; the Generals find 5 sites, take 2 caches or scars and rob a caravan |
| `company-turns` | a low-honour company on a real Medium map is hired by player 1 and outbid by player 2 in the middle of a battle; then two General computer players play ten minutes with 1,500 Grub and 600 Marrow to start on, and ten more, Brood against Choir on another map, with the usual start | the company changes sides only once none of its regiments fights (it fought on 5.4 s after the offer); no regiment ever answers to two players; the Generals hire a company in both matches (4 with the rich start, 2 with the usual one), and in neither is an upkeep left unpaid (0 missed) or a company cheated |
| `titan` | a grown Medium Conquest map at Swift tempo: a regiment of player 0 takes a Shrine, player 1 holds the taking back, then takes it from the holder; the first Tremor's beacon stands a minute before it and an idle regiment on the site steps off when it opens; heavy Gut Fog's four banks drift between low-ground points; Titan Events off gives no Tremor and no hermit; then two General computer players play 13 minutes with Titan Events on, taking Shrines, buying the hermit's word and gathering from the open Bloodseep | the Shrine changes hands only once the contest ends; the open Bloodseep holds Grub that workers gather; the banks drift; the computer players take Shrines, the first Tremor opens a Bloodseep and their workers gather from it (the checks in `crates/gc_game/src/stress/titan.rs`) |
| `after-battle` | two General computer players play a Medium Conquest match with Titan Events on at Swift tempo; the post-game screen's graphs, battles and deadliest regiment are found from the match and from its recording, and its biggest battle is restaged from the recording, both sides' armies fighting it again | the chronicle of the recording is the chronicle of the match; a sample every ten seconds; both sides' income, army value and supply on the graphs; battles listed biggest first, with both sides losing soldiers and a deadliest regiment with kills; every copy set down as it stood, heroes at their level with their items; the restaged battle fought, with both sides losing soldiers; watching a tick costs under 0.2 ms (the report prints its numbers; none are recorded here yet) |
| `signatures` | the troops' abilities that work by themselves, on the real game data: an Oni-Bound among two Yari regiments; Katana Samurai marched into Crossbow Auditors; two Ember Rocket Carts shooting over their own Yari line; Debt Collectors at a Farmstead; a cut-up Chitin Guard beside a Reclaimer; then two Brood Generals and two Choir Generals play Ribcage Pass | the panel says why a frightened regiment wavers; the shout comes once, as the lines meet; the rockets take more of the enemy than of their own side; the Farmstead pays half its price; the healer makes whole who rests by it and nobody out of its reach; both computer sides train a healer once they have an army and keep it by its regiments, out of melee |
| `research` | studies on the real game data: a study begun at a Forge and called off; two Yumi regiments shooting at two Bone Pikes regiments, plain, with three levels of steel, and against three levels of plate; then four Generals, one of each faction, play the Four Teeth for 20 minutes | a study costs its price and gives three quarters back called off; steel takes more of the pikes and plate saves some; at least two of the Generals study |
| `low-water` | 26 regiments, a Broodmother Bulk and a ram among them, wait at a deep river with no ford and no bridge; a dam upstream runs it low; they cross the bared bed in three columns of full lines; then the spillway opens ([39](39-water-engine.md#11-low-water-below-a-dam)) | no way over before the dam holds; everyone is over after it, monster and engine too; the bed shuts again once the spillway opens |
| `moat` | a channel two tiles wide, fed by the river, before a Stone Wall and a Gate ([39](39-water-engine.md#13-channels-and-moats)): the defenders' army marches out over the gate's crossing, then the enemy sends ladders at the wall far from the gate | the army gets out; no ladder reaches the wall while the moat is full; the enemy's foot fill a tile of each row in and climb |
| `ridge-ambush` | two foot regiments and Mounted Samurai lie behind a ridge while five Yari regiments march past its foot, without and with a War Kite over the ridge ([20](20-ambushes.md#line-of-sight-and-dead-ground)); then two Generals fight a Field Battle on hilly grown land | without the kite nobody is seen before they come over the crest and they spring an ambush; with it all three are seen and none does; the battle is decided inside 12 minutes |
| `wall-lost` | a Stone Wall right across open ground, in three parts ([26](26-fortifications.md#holding-a-wall-and-losing-it)): two regiments climb an unmanned stretch 30 tiles from the Gate and go along the wall to it; a tile is beaten down to a gap and foot, a Broodmother Bulk and a ram are sent through it; six regiments on the outer wall fall back at one order | the climbers winch the Gate open and 200 soldiers march in; the foot pass the gap, the monster and the ram never use it; all six regiments are behind the inner wall and its Gate is Locked behind the last of them |

The evolution and Tithe rules also have a golden replay, `replays/conquest-evolve-tithe-1v1.gcr` (listed in `replays/README.md`), and an AI-only test, `ai_only_brood_evolves_and_the_concord_signs_contracts` (General Brood against General Concord, 40 minutes, seeds 9 to 14 until both have shown their rules; since charges by weight, seed 14 is the first where the Brood evolves), which runs with the other AI-only games in CI.

Checks are on what the simulation decides (ticks, positions, losses), the
same on every machine, so they don't flake. Time is held only to each
scenario's generous budget, which catches a slowdown of several times.
A change that moves a scenario's numbers on purpose (better pathfinding, new
morale) updates its limit in the same pull request and says why.

### Adding a scenario

1. Write `crates/gc_game/src/stress/<name>.rs` with a
   `pub(super) const SCENARIO: Scenario` (name, one line about it, time
   budget, and `run(&Real, &mut Report)`; the game data is loaded once for
   the suite) and list it in `SCENARIOS` in `stress/mod.rs`.
2. Build the world with `arena::Arena` (a flat map: paint `river`, `woods`,
   `thicket` on it and the game's own map maker, gc_map, makes it, with
   the same banks, cover and blocking rules as a real map; `world()` gives a two-player Conquest world with every
   faction's units and buildings) or any gc_map map, as `ai-walls` does.
   `Real` looks units and buildings up by name; `spawn` and `put_up` set
   the field up (untimed), `move_to`, `attack_nearest` and `grid` give
   the usual orders and places, `of` and `soldiers` read regiments back,
   and `march` sends an army to its goals and says when every regiment
   stood there and how that compares with a straight march on open ground
   (`March::report` adds those metrics and the usual checks: there in
   time, a pace floor, no soldier lost).
3. Play only through `report.tick` so the time is measured.
4. `report.metric` what is worth seeing; `report.check` what must hold.
   Set limits about one and a half times what it measures today.
5. Run it before the PR: `STRESS=name scripts/pre-pr-check.sh --quick`.

Every new feature units interact with (gates, bridges, dams, walls,
terrain, buildings, water) adds its scenario, and one where a computer
player uses it (crosses it, opens it, clears it, repairs it).

## 3. Batched playtests

Not code: when a plan stage or a batch of threads has merged, one playtest
thread plays everything together in the real game against the AI, records
short before/after clips of each new feature and reports what is clunky.
See the project instructions.

## 4. Per PR and batched

What runs where (2026-11-01, updated 2026-12-26). Run
`scripts/pre-pr-check.sh --quick` before opening a pull request and before
each push to one (with `STRESS=name` for a new scenario); CI runs the rest of
the per-PR checks below. The Mac tests and the Mac app are not per PR: they run on
main after merges (the newest commit when several land together), the tests in
a run of their own that nothing waits for.

| Runs | Checks |
|---|---|
| Every pull request (`ci.yml`) | formatting, clippy, rules numbers, `cargo test --workspace` (with the clearance check), golden replays, map check, the stress scenarios and the Conquest soak (seconds in release), one Warlord determinism test, Conquest AI-only games, benchmarks and instruction counts, pack manifests, the Linux smoke run (and the Windows app build with its Direct3D one when drawing changed; Windows' own debug tests when its code or the build changed), the oldest Rust |
| Main after merges (`latest.yml`) | all of the above again, plus the Mac app build and smoke run; then the "latest" build is published |
| Main after merges, on its own (`mac-tests.yml`) | the Mac tests, which hold no build back |
| A release tag (`release.yml`) | both zips built; the Linux and Windows checks only if the commit had not passed them; no Mac tests |
| Once per batch of merges (`batch.yml`: every six hours when main has moved, or by hand from the Actions tab) | the balance runs: the 72-battle Warlord contest, the Field Battle and full-roster tables and Conquest balance (`balance-report`); the full map sweeps (`SWEEP=1 cargo test -p gc_mapcheck --test recipes`: every grown map at four seeds and every lobby map at every big size, where a PR checks a quarter); screenshots of a real battle against a General (`match-screenshots`) |

A failure in a batch gets fixed before the next batch merges.
