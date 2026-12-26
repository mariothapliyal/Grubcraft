# Grubcraft: what the game is today

Written 2026-12-21 against main at 4827c14 (SIM_VERSION 126); what is and is not built was checked again on 2026-12-26 (version 0.2.0). It describes what is built, not what the docs plan.
Where the docs and the code disagree, this page follows the code. Numbers are the shipped ones.

## 1. In one paragraph

Grubcraft is a real-time strategy game for two to six friends and computer players, on Mac and Windows, hosted by one of the players.
It plays like Warcraft III at the base (workers, buildings, three tiers, heroes, creep camps, a shop in the wild) and like Total War: Shogun in the field (whole regiments, morale, facing, flanks, charges, no per-soldier orders).
The land is a dead Titan, the Reach: rivers flood, woods burn, seasons turn, neutral villages trade and remember what you did.
Every soldier is a body with a place, a weapon and an opponent. Regiments win by breaking the enemy's morale, not by killing everyone.

## 2. Modes

| Mode | Players | Length | Won by | Where the rules live |
|---|---|---|---|---|
| Conquest (the main game) | 2 to 6 | 20 to 60 min, Tempo setting | Annihilation, or holding the Titan's Heart 3 min | `gc_sim::verdict`, `gc_game/src/conquest.rs` |
| Field Battle | 2 to 6 | 5 to 20 min | Holding the field 10 s with no enemy fighters in sight | `gc_match::battle`, `gc_sim::deploy` |
| Siege | 2 to 6, attackers v defenders | 20, 30 or 40 min clock | Attackers: taking and holding the last objective. Defenders: the clock. Either: Annihilation | `gc_sim::siege`, `siege_beats`, `siege_kit` |
| Sandbox | 1 | open | nothing | `gc_game/src/sandbox.rs` |
| Learn | 1 | 5 to 15 min | steps done | `gc_game/src/coach.rs` |
| Replays, Restage | 1 | as recorded | as recorded | `gc_replay`, `gc_match::restage` |

Notes on the modes:
- The lobby opens on Field Battle although Conquest is the main mode (`LobbySettings::default`).
- Field Battle armies come from a points budget of 2,000, 4,000 or 8,000 and the units in `data/units.ron` and the rosters. There are 90 s to deploy. There is no clock and no objective.
- Siege has five story maps (The Gullet, Deepwall, Crown Mesa, Marrowmere, Ribwall) and can put a fortress (Outpost, Castle, Citadel) on any Conquest map. Attackers get a war chest and 130% supply. "Play both sides" swaps the roles for a second round and compares times.
- Restage takes one battle out of a finished Conquest match and lets you fight it again on your own machine only.
- A match left before its end can be gone on with (Continue, Saved matches), alone or with the friends who were in it. There is no campaign, no profile, no unlocks and no spectator seat.

## 3. A Conquest match, minute by minute (Standard tempo)

1. **0 to 4: the opening.** You start with a main building and a handful of workers, and 250 to 350 Grub. You put workers on the seep, add workers, build supply and the first barracks. The supply cap starts at 12.
2. **2 to 6: the wild.** Creep camps near home give Grub, experience and items. The first regiments that walk within 20 tiles of a hamlet meet it. Frontier sites (a wrecked waystation, a lost caravan, a Titan scar, a relic barrow, a hermit) lie in the fog. Measured first armies: Clans 4:06, Brood 4:39, Concord 6:02, Choir 7:23.
3. **5 to 9: tier 2 and the first hero.** Tier 2 costs 300 Grub and 100 Marrow and takes 60 s. It opens heavy infantry, cavalry, dams, bridges of the second level and the second hero.
4. **Minute 10 and every 10 after: the Heartbeat.** For 30 s all living troops heal and gain morale.
5. **12, 24, 36: Tremors.** A beacon stands a minute, then a Bloodseep opens at a contested spot: 5,000 Grub at double rate.
6. **From 15: Marrow Blooms.** Every 4 to 7 min a guarded vein refills.
7. **20: the Heart unlocks.** Any unit within 6 tiles of it for 3 minutes wins. The count waits while enemies are there too, and runs back while none of the holder's side is. From minute 30 two minutes win, from 36 one (Titan Events on).
8. **25 to 45: decision.** In the last survey of four-player General games, 41 of 96 were decided by minute 30, the average end was 33:42 and 13 of 96 were still open at minute 45.

Upkeep keeps leaders in check: income is 100% up to 60 supply, 75% up to 100 and 55% above it. The supply cap is 150.
A player who loses the last main building has 90 s to lay a new one (exile), then is out.

## 4. The economy loop

- **Grub** comes from seeps (7,500, then dregs for ever at a quarter of the rate). **Marrow** comes from veins (3,000). Only so many workers fit a node, so growth means new nodes and new outposts.
- Workers carry loads to a drop-off, except for the Choir, whose Resonators and Siphons work nodes with no workers at all.
- Clearing woods pays timber as Grub (more for the Clans, none for the Choir and the Concord).
- Other income: camps, sites, hamlet markets, sacking hamlets, ransom for prisoners, Bloodseeps, the Concord's trade caravans.
- Damaged regiments refill near their own buildings for a share of their price (`gc_sim::reinforce`), so a veteran regiment is worth walking home.
- Code: `economy.rs`, `production.rs`, `structures.rs`, `reinforce.rs`, `clearing.rs`, `prisoners.rs`, `hamlets.rs`.

## 5. The four factions

| | Ember Clans | Brood | Choir | Carrion Concord |
|---|---|---|---|---|
| Picture | Samurai and demons | Insects | Living glass and sound | Undead debt collectors |
| Start | 5 Hands, 250 Grub | 6 Gnawers, 3 larvae, 300 | Spire, 1 Resonator, 3 Tuners, 300 | 4 Clerks, 1 Caravan, 350 |
| How it eats | Workers and granaries | Workers who are eaten by the buildings they become; root-veins | Resonators in triangles (chords), no gatherers | Clerks plus Caravans that pay by distance |
| How it builds an army | Queues in barracks | Larvae hatch anything at once, in bursts; regiments evolve in the field | Few, dear, crystal regiments; power fields | Pikes that never rout but crumble; militia for hire |
| Meter | Honor: earned by routs and Shrines, lost when your own men run | Larvae | Resonance from chords | Tithe from the dead near a Reliquary |
| Spends it on | Rice Tax, Forced March, Banner of the Ancestors, Ancestral Return | Hatching; evolutions at a Chrysalis Chamber | Overclock, Phase Shift | Hire Militia, Raise the Bound, Indenture, Foreclose a camp |
| Clearing land | Fells and hauls, can drop bank woods into the river | Eats it | Shatters it, thicket as fast as wood | Burns it |
| Record in 192 computer games | 119 wins | 109 | 52 | 73 |

Faction code is spread by rule: `honor.rs`, `larvae.rs`, `evolve.rs`, `chords.rs`, `power.rs`, `tithe.rs`, `powers.rs`; the numbers are in `data/rosters/*.ron`.

## 6. Units: roles, and what really counters what

Every roster has the same skeleton: a cheap tier 1 line, a tier 1 shooter (the Brood evolves its own at tier 2), a tier 2 heavy, a tier 2 rider or fast unit, artillery, a tier 3 monster, a "flyer", a ram, a tower, a siege engine and three heroes.

**The simulation knows numbers, not classes.** `gc_sim::UnitStats` holds speed, turn rate, soldiers, hit points, files, spacing, melee attack, defence and damage, charge bonus, range, missile damage, reload, accuracy, morale, mass, reach, swing room, shield and discipline. There is no flying yet. The kind a regiment counts as (Spears, Swarm, Swords, Shooters, Horse, Monster, Engine) is read from those numbers (`UnitStats::kind` in `tricks.rs`), and it does 150% to the kinds it beats; the Guide's "Who beats whom" lists them. What a unit does beyond its numbers (fear, acid, healing and the like) is its tricks, also in `tricks.rs`.

What does decide a fight:
- **To hit:** 50 + attack - defence, kept between 10 and 90 per cent.
- **Kind:** 150% to a kind it is meant to beat.
- **Angle:** a blow in the flank does 1.4 times the damage, in the rear 1.8 times, and both cost morale.
- **Touch:** only soldiers who touch an enemy strike, so width beats depth until the line breaks. Long weapons strike from the second rank; big swings need room.
- **Charge:** weight times speed at contact. It needs a run-up. Braced points at the front of a spear block stop it. Mud, uphill ground, woods and stakes spoil it.
- **Shields and missiles:** shields stop part of the volley at the front. Volleys need a clear line, and night, rain and fog cut their range. Friendly fire is not simulated.
- **Morale:** falls with losses, flank hits, being pinned, being outnumbered nearby and friends routing within 16 tiles; rises out of the fight, near heroes, near held Shrines and during the Heartbeat. Nerve alone cannot break a fresh regiment: it only wavers and routs once it is cut down to its breaking point, 45% of its hit points for levies, 40% for line troops and 35% for elites, 5 either way. Routers may rally; a second rout soon after shatters them. Undead never break; they crumble instead.
- **Veteran ranks** (up to three) add damage and a lower breaking point and are never lost.

**Orders a regiment knows:** move, face and width by dragging, attack-move, Hold, Skirmish, Run, Brace, Fall back, Column, Wedge, line depth (Tight, Loose, Shield wall), torches, burn, plant stakes, man a wall, enter a brigade. Armies can be shaped (Line, Deep, Hammer, Square, Plain and three saved shapes), saved as standing armies, sent along a drawn road and told to advance in line.

## 7. Heroes and first person

- Three heroes a faction, hired at one building, up to three at once by tier. Levels 1 to 10. One basic ability and one ultimate at level 6, all in `gc_sim::abilities` (`Kit`). Three item slots; items drop from camps, sites and hamlets and are picked up within `items::PICKUP_TILES`.
- Heroes lead: regiments near them hold longer. When they fall the army is shaken. They come back at their building for Grub.
- **F6 takes command of your hero** in Conquest: walk, sprint, sidestep, light and heavy blows, guard, stamina, a wheel for orders, "To me!", an overlay on Tab, and the scroll wheel pulls out to third person. Good play halves the damage he takes. The army keeps its orders meanwhile. Code: `gc_game/src/take_command.rs`, `steer_input.rs`, `steer_predict.rs`, `person_*.rs`, and in the sim `steering.rs`.
- Computer players hire, level and cast with heroes but never drive one by hand.
- In Field Battle each side has a general in a regiment (`generals.rs`), and before the fight champions may duel between the lines (`champions.rs`).

## 8. The living map

| Feature | What it does to a match | Code |
|---|---|---|
| Hamlets: Village, Town, Bazaar | Market, mercenaries, rumours, items, gifts, or a sack for loot and hatred | `hamlets.rs`, `relations.rs` |
| Companies | Three bands of swords for hire for 5 min, can be outbid | `companies.rs` |
| Creep camps | Guard veins and ground; experience, Grub, items; sleep till you come near | `camps.rs`, `data/creeps.ron` |
| Frontier sites | One-off finds | `sites.rs` |
| Shrines | Taken in 20 s; sight of 24 tiles round it, faster morale nearby, Honor for the Clans | `shrines.rs` |
| Titan events | Heartbeat, Tremor, Bloom, Heart | `titan.rs`, `verdict.rs` |
| Rivers | Fords, bridges with levels, floods in four bands, currents, logs, sandbars, dams that hold water back and burst | `rivers.rs`, `flood.rs`, `bridges.rs` |
| Woods and grass | Hide troops; an attack from hiding is an ambush. Can be felled or burnt | `vision.rs`, `clearing.rs`, `fire.rs` |
| Sky | Weather spells, day and night, four seasons of 8 min | `sky.rs` |
| Gut Fog | Drifting banks on low ground, off by default | `gut_fog.rs` |

**Sight** is one number for everybody, 32 tiles, cut by night, fog and rain, and stopped by hills and thick woods (`lines.rs`). Only Shrines, scars and rumours add to it.

**Building in the land:** walls of three levels with a faction twist, gates and gatehouses, men on walls, bolt and blast towers, stakes, barricades, traps, walled towns (a closed ring gives cover and healing), siege ramps, ladders, towers and engines. Code: `drawn.rs`, `walls.rs`, `gates.rs`, `manning.rs`, `towers.rs`, `towns.rs`, `twists.rs`, `traps.rs`, `fieldworks.rs`, `ramps.rs`.

## 9. Siege

The defender starts with a finished fortress, the attacker with a war chest and a camp. Nobody gathers: both sides are paid a war chest by the minute, and holdings pay Grub, Marrow and supply to whoever holds them. Taking one shakes every defender and can add time. Attackers win by taking the last objective and holding it; defenders win when the clock runs out. Story beats (`siege_beats.rs`) are a beacon that brings a relief army, a hidden way in, and a dam worked by whoever holds it. Each side buys four great moves from its war council (`council.rs`: stones, mines, hosts, arrow storms, masons, stands), acts fall for good once the attackers hold half their ground and the defenders none, and attackers in the keep when the clock runs out get up to 5 minutes more. In the last recorded survey all ten games between equal Generals ran to the clock, and that survey was not repeated after the attackers' supply went to 130%.

## 10. Computer players

- They live on the host and send ordinary commands, so a match with them records and replays like any other. Crate `gc_ai`.
- **Levels:** Recruit, Veteran, General, Warlord. They differ in reaction time (30, 16, 12 and 5 ticks), clicks, what they look at and whether they rehearse. They do not cheat with resources or sight.
- **Parts:** the Captain fights one battle (`captain/`), the Steward runs the economy (`conquest/steward.rs` and `steward/`), the Marshal (`conquest/marshal.rs` and `marshal/`) picks targets, the Spymaster remembers enemies, the Sovereign sets the plan, the Envoy talks to hamlets, the Pilgrim collects items, plus a scout, raider, creeper, engineer (walls, stakes, traps), bridge, river and dam work.
- Eight personalities (`data/ai/personalities.ron`) and four openings (`data/ai/openings.ron`). A Warlord tries its plan in a copy of the battle first (`rehearsal.rs`, `gc_sim::fork`).
- `gc_match::cover` lets a computer play for somebody who dropped out.
- What they do not do: answer pings in a Field Battle.

## 11. How the systems meet

- **Fight and economy:** a flank charge breaks a regiment; the men who run can be taken prisoner; prisoners work, are ransomed or join you; the dead near a Reliquary pay Tithe; the rout pays Honor.
- **Sky and land:** rain puts out fires, fills rivers and makes mud; mud stops charges; dry summers open sandbars and make woods burn; night hides armies without torches.
- **Water and war:** a dam upstream dries a ford for your army and drowns theirs when it bursts.
- **World and politics:** gifts, trades, rescued caravans and sacks move a hamlet's liking, which sets its prices, its mercenaries and whether its garrison attacks you.
- **After the match:** `gc_match::chronicle` samples income and army value and groups deaths into battles; the post-game screen shows them, plays them back and restages them.

Weak links, for whoever plans next: Shrines and the Heart meet only at the end; nine abilities of ordinary troops are planned, not built (the Guide and Unit viewer say so; `built: Some(Rule)` in the rosters marks the rest).

## 12. Rules that must stay true

- The sim is deterministic: fixed point (`gc_fixed`), one RNG, no floats, no hash-map order, commands only. A rule change means a higher `SIM_VERSION` and re-blessed replays in the same pull request (`scripts/rules-bump.py`).
- No allocation inside `World::tick`. Reserve at match start.
- Everything a player can do is a `gc_sim::Command`; a computer player has no other way in.
- `MAX_PARTIES` is 8: players 0 to 5, 6 Titan-spawn, 7 Grubfolk and companies. A ninth side needs a wider mask.
- `gc_ai`, `gc_match::chronicle` and all drawing only read the world.
- No unit or economy stat changes without the owner's word.

## 13. Where to change common things

| To change | Go to |
|---|---|
| A unit's numbers, price, tier | `data/rosters/*.ron` (Conquest), `data/units.ron` (Field Battle and Sandbox), then `gc_bake` |
| What a roster flag does in play | `unit_of` in `gc_game/src/conquest.rs`; a flag it does not read does nothing |
| Words in the Guide | `data/guide/*.ron`, joined with the rosters in `gc_game/src/guide_data.rs`, mechanics pages in `mechanics_data.rs` |
| A hero ability | `gc_sim/src/abilities.rs`, `gc_game/src/hero_casts.rs`, `gc_ai/src/casting.rs`, `stress/abilities.rs` |
| A meter power | `gc_sim/src/powers.rs`, `gc_game/src/faction_powers.rs`, `gc_ai/src/conquest/steward/meters.rs` |
| Combat maths | `gc_sim/src/combat.rs` and `combat/`, `morale.rs`, `bodies.rs`; the estimator in `gc_ai/src/estimator.rs` must follow |
| A map event | `gc_sim/src/titan.rs`, `gc_game/src/titan_plan.rs`, `titan_ui.rs` |
| Lobby settings | `gc_ui/src/lobby.rs`, and `gc_net/src/proto.rs` if the wire changes (`PROTOCOL`) |
| How an AI spends | `gc_ai/src/conquest/steward.rs` and `steward/` |

## 14. What guards what

- `replays/*.gcr`: every faction's match start, sieges, rivers, prisoners, hamlets, brigades, first person. A changed hash is a changed rule.
- `gc_game/src/stress/*`: one scenario a system in real use, for example `gate`, `brigade`, `make_way`, `dam_burst`, `siege_survey`, `titan`, `possessed`. Run one with `STRESS=name scripts/pre-pr-check.sh --quick`.
- `gc_sim/tests` and the `*_tests.rs` files: rules in small worlds.
- `gc_ai/tests/versus.rs`, `estimator.rs`, `drills.rs`: level against level, and the estimator against the sim.
- Batch runs (`.github/workflows/batch.yml`): the faction tournament, the Field Battle table, full map sweep, match screenshots.
- `guide_data.rs` tests check that each roster entry has a card and that numbers on the card come from the roster. An ability marked `built` in a roster must have a rule behind it (a test lists them).

## 15. Traps for a newcomer

- A roster `abilities:` entry is a sentence, not code, unless it says `built: Some(Rule)`. Search `gc_sim` for the effect before you mark one.
- `docs/03`, `05`, `17` mix design and built rules. The code, `docs/quick-reference.md` and the "Built" notes come first, in that order.
- "Flyers" (War Kite, Drone-Moths, Skyglass, Lantern Wraiths) walk and are stopped by cliffs and rivers.
- Two functions are called `battle_map`. The one in `gc_map/src/battle.rs` makes 448-region battlefields and nothing in the game calls it.
- The tempo setting scales build times and event times together, so quote minutes only for Standard.
