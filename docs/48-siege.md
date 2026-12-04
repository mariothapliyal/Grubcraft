# 48 · Siege: the flagship mode

Mario's ask (2026-12-04, 12:42 pm NZDT): "After doing stage 8B, can an Opus 5.5 on high plan out siege mode? So the maps, gameplay differences, etc. It really should be a flagship mode." This document is that plan. It is planning only: nothing here is built yet, and every new number is a first pass to be measured (see [Numbers to measure](#numbers-to-measure-not-guess)). It was reviewed on Opus before it went to Mario (see [Checks on this plan](#checks-on-this-plan)).

It is grounded in `main` after #487 (dams): fortifications, all eight stages ([26](26-fortifications.md)); gates, door grids and crowding at gates (#203, #400); armies that march ([42](42-armies-that-march.md)); heroes ([43](43-heroes.md), [44](44-hero-abilities.md)); prisoners ([45](45-prisoners.md)); the living world of M4, with Shrines and Restage ([47](47-the-reach-lives.md)); the water engine and dams ([39](39-water-engine.md)); the roadmap's "Co-op Siege" row ([13](13-roadmap.md#after-10-unordered), [06](06-game-modes.md#later-modes-not-in-first-release)); and the campaign's stronghold battles ([19](19-campaign.md)).

## The idea in one paragraph

Siege is a match about one place. One side holds a fortress: a real town of its faction's walls, gates, towers and halls, with a Keep at its heart. The other side has come to take it, with engines, ladders, siege towers and an army that arrives in two waves. It plays like a Total War siege battle, with Conquest's walls and towers doing the work: you pick where to break in, the defenders shift men along the walkways to meet you, the breach becomes the battle line, and the last fight is in the streets round the Keep. It runs 20 to 35 minutes and works from 1v1 to 3v3 and against the computer. This plan is for that mode, **Assault**. The co-op form, **Last Stand** (the roadmap's Co-op Siege: players together holding a town against Titan-spawn waves), gets its own plan once Assault ships; it reuses the fortress, the kit and the AI built here.

## Why it can be a flagship now

Almost every hard piece already exists and has been played through in Conquest:

- **Walls, gates and towers for every faction**, at three levels, with the four faction twists, gatehouses, Arrow, Bolt and Blast towers, traps, stakes and barricades ([26](26-fortifications.md)).
- **Manning and ladders:** regiments man raised walls (shooters reach 120% and take half from arrows), and foot climb ladders 3 wide at half damage, spears and pikes doing half again to climbers.
- **Gates that know sides**, with per-side walking grids that cost well under a megabyte a side, Auto gates that a rout can carry its pursuers through, and crowding at gates fixed (#400).
- **Breaches and rubble:** a fallen wall tile is a gap and its footprint is rubble for three minutes (slow, no charges); walls and towers topple the way the last blow came.
- **The Walled Town:** buildings inside take 75% of ordinary blows, regiments inside lose a point less morale a second, and resting soldiers heal.
- **Siege engines and artillery:** the Ember Battering Ram and the Concord Mausoleum Engine (siege, x3.0 against Fortified), the Ember Rocket Cart (reach 60) and the Broodmother Bulk (45), and the Choir's Monolith (a tier-3 monster whose beam shatters structures).
- **Armies that march:** brigades, the column of march and drawn roads.
- **Computer players** that wall, man walls, assault gates first and climb ladders (stage 8 of [26](26-fortifications.md)), and build and break dams ([39](39-water-engine.md)).
- **Setup by commands:** `SpawnStructure`, `SpawnRegiment`, `SpawnHero` and `SpawnCopy` build a match in its first turn (sent by the host), so replays and lockstep hold.

What is missing is the mode itself: a fortress laid for you that a whole team can defend, a reason to be attacker or defender, engines that make an assault a plan rather than a grind, objectives and a clock that give it an arc, and an AI that besieges and defends well.

## How Siege differs from Conquest and Field Battle

| | Conquest | Field Battle | **Siege** |
|---|---|---|---|
| Sides | 2 to 6, symmetric | 2 to 6, symmetric | Attackers against defenders: 1v1, 2v1, 2v2, 3v2, 3v3; any slot can be a computer player |
| Base | You build it | None | Defenders start in a finished fortress they share as a team; attackers in a camp |
| Economy | Full | None | None: points before the battle; **Siege Supply** at the camp, **Stores** in the fortress |
| Army | Trained | Bought with points | Bought with points; attackers bring more, in **two waves** |
| Phases | Continuous | Deployment, battle | Deployment (with works placed), battle |
| Win | Annihilation or the Heart | Hold the field | Attackers: hold the **Keep**, or break the garrison. Defenders: hold until the **clock** runs out, or break the attack |
| Length | 20 to 60 min | 5 to 20 min | 20 to 35 min |
| Fog | Yes | Light | Yes; the fortress itself is known to the attackers from the start |

## How a match goes

1. **Lobby.** Map (one of the [siege maps](#maps)), size, who attacks, factions, **Fortress** (Outpost, Castle or Citadel), **Points** (2,000, 4,000 or 8,000, as Field Battle), **Clock** (20, 30 or 45 minutes), time of day and weather from the lobby's existing lists (Golden hour, Noon, Overcast, Dusk, Night; Fair, Changing, Rain, Snow, Fog), and **Play both sides** (below).
2. **Army builder.** Both sides spend points on regiments and heroes as in a Field Battle. Attackers have a larger budget (first pass 150% of the lobby's points; tuned per defending faction, see [Numbers](#numbers-to-measure-not-guess)) split into **two waves**: the first deploys at the start, the second arrives at the camp's edge at minute 10. Each player's army stays within the lobby's 40-regiment cap (`MAX_ARMY`) across both waves. Attackers also spend **Siege Supply** on the [siege kit](#the-siege-kit). Defenders spend **Works points** on extra towers, traps, stakes, barricades and wall levels on top of the fortress.
3. **Deployment (90 s, time stands still).** As a Field Battle. Defenders place regiments inside their walls and on the walkways (manned at once, no climbing), and place their bought works on the plan the fortress allows. Attackers place regiments, assembled engines and mantlets inside the camp zone. Works go down finished; nobody builds during the match except repairs.
4. **The battle.** The clock starts. The attackers pick where to break in: the gate (rams), a stretch of wall (wall-breakers), the walkways themselves (siege towers and ladders), or several at once to stretch the garrison.
5. **The arc.** The fortress has two or three **Banners**, in open squares at least 8 tiles from any wall (in the yard behind each gate, and on the inner ring of a Castle or Citadel), and the **Keep**. Banners are taken by the Shrine rule (standing regiments within 5 tiles for 20 s, any hostile regiment within 5 tiles contesting), except that regiments up on a wall don't count. Each banner the attackers take adds 3 minutes to the clock, moves their second wave's arrival point up to it, and costs every defending regiment 10 morale once. Defenders can retake a banner the same way.
6. **The end.** Attackers win by holding the Keep square uncontested for 2 minutes (the Titan's Heart rule in `gc_sim::verdict`, 6 tiles round the Keep's door), or by breaking the garrison (every defending regiment routed, shattered, dead or taken, held 10 s as in a Field Battle). Defenders win when the clock runs out, or when the attack is broken (every attacking regiment routed or dead, held 10 s, with no wave still to come).

**Play both sides.** For a fair contest between friends, a match can be played twice with the sides swapped, on the same map, seed and points. Whoever took the Keep faster wins; if neither did, whoever held more banners at the end, then whoever lost fewer soldiers. Nothing new in the sim: two matches back to back and a result card that adds them up.

### Stores (defenders)

Defenders refill their regiments as the Walled Town does (a soldier every 2 s to a regiment resting inside), but from the town's **Stores**, a pool of soldiers worth 30% of the defenders' points at the start, and only at the Keep, a banner or a gatehouse (today's rule refills only near a main building or a building that trains). When the Stores are empty, nobody is refilled. Each banner taken takes a third of what is left. A turtle can't refill forever, and the attackers have a reason to press.

### Siege Supply (attackers)

Attackers refill only at the camp (a soldier every 3 s to a regiment resting in the camp zone), from **Siege Supply**, which also buys and repairs engines. It starts at a lobby-set amount (first pass 25% of the attackers' points) and grows by a small fixed amount a minute, so a long siege lets the attackers replace engines, never a whole army.

### Siege-only switches

So the mode plays clean, a Siege match switches off: gathering, training and tier-ups; creeps, hamlets, companies and Titan Events; and Ransom and Execute (the Keep is a main building, and main buildings hold prisoners). Prisoners are still taken by the usual rule and show on the result card.

## The fortress

The defenders' fortress is laid at setup from the map's **fortress site** and the defenders' faction, by a **fortress builder**. It starts from the computer players' ring planner (`steward/ringwork.rs`: the minimum cut that leans on cliffs, water and crests and draws curved stretches), widened from one ring within 30 tiles to two or three nested rings, and uses each faction's own walls, gates, gatehouses, towers and buildings. So every fortress looks like its faction's town and no fortress is hand-placed. It is laid by the host in the first turn with a bulk setup command (stage 1), so replays and lockstep hold.

| Fortress | Rings | Walls | Gates | Towers | Inside |
|---|---|---|---|---|---|
| **Outpost** | One | Level 1 | One gate | 2 arrow | Main building (tier 1) as the Keep, 6 to 8 buildings |
| **Castle** | Outer and inner | Outer level 2, inner level 3 | Gatehouse outside, gate inside | 4 arrow, 1 bolt, 1 blast | Main building (tier 2) as the Keep, 12 to 16 buildings |
| **Citadel** | Three | Level 2, 3, 3 | Two gatehouses outside, one gate each ring inside | 6 arrow, 2 bolt, 2 blast, half at level 2 | Main building (tier 3) as the Keep, 18 to 24 buildings |

- **The defending side owns the fortress, together.** In a Siege, every defending player may man any wall or gatehouse of the fortress, open and lock its gates, and counts as inside its Walled Town; the town's ring is the fortress's rings, whoever's walls they are, and its reach is the fortress's size rather than 40 tiles from one hall. Today manning takes only the player's own walls and the town fill only its owner's (`manning.rs`, `towns.rs`), so this is a Siege-only rule in stage 1. The builder gives each defending player a sector of the ring and some of the buildings, so each has something of their own to lose.
- **The Keep** is the defenders' main building at the tier the fortress gives. It is the objective, not a victory by destruction: attackers can knock it down, which leaves its square open to hold.
- **Layout rules** (checked by `gc_mapcheck`): a **main street** at least 5 tiles wide from every gate to the Keep square; a **wall street** at least 3 tiles wide inside every ring; a **Keep square** at least 14 tiles across; banners at least 8 tiles from any wall; towers at the ring's corners and every 14 to 18 tiles of wall (the ring tool's missing tower suggestions, built here); a stair (tower or gatehouse) within 12 tiles of every walkway tile; and no building within 2 tiles of a wall's inside face.
- **Faction character** is kept as built, and it makes each defence different: Ember Castle Walls drop stones and give loopholes; Concord Mausoleum Walls mend from every death at their foot, the attackers' too; the Choir has no gates, walks through its own walls (so it sallies anywhere along a curtain) and its walls drop without power, so its fortress comes with its Resonators and they become targets; Brood walls grow and heal on root-veins and wither when the veins are cut, so its fortress comes with veins and a relay is a way in. For the Choir, banners stand in open squares behind its curtains, with no gate yards.
- **Town life** (lanterns, smoke, carts, worn paths) runs inside the fortress as in a Conquest town. Drawing only.

## The siege kit

What the attackers buy with Siege Supply. It is a Siege-only list, **not added to Conquest rosters** (no faction stat changes; see [Calls for Mario](#calls-for-mario)). Each piece has one set of rules for every faction, and a faction look and name. Existing units keep their numbers and are bought with army points as now, so a Rocket Cart or Broodmother Bulk in the army is already artillery that hits walls.

| Piece | What it does | Ember Clans | Carrion Concord | Shard Choir | Brood |
|---|---|---|---|---|---|
| **Ram** | The Battering Ram's rules (siege, x3.0 against Fortified, hits only buildings), with a roof: arrows at it do half | Battering Ram (exists) | Coffin Ram | Resonance Spike | Butting Grub |
| **Siege tower** | A heavy one-model siege regiment pushed at walking pace to a raised wall; docks and puts foot onto the walkway 4 wide | Seirō | Bone Belfry | Phase Arch | Climbing Hulk |
| **Wall-breaker** | Artillery that hits only buildings: reach 44, slow, nothing within 10 tiles | Ishibiya (stone thrower) | Corpse Flinger | Shatter Harp | Spitting Gorge |
| **Mantlets** | The existing barricades (70% from arrows, 80% from blows to the front, within 2 tiles), placed finished in deployment | Cart Barricade | Coffin Barricade | Glass Barricade | Husk Barricade |

**New rules the kit needs** (stage 4):

- **Siege blows spread.** A blow from a ram, wall-breaker or siege unit on a wall tile also does a third of its damage to the next wall tile along the line each way. So engines wear a stretch, and when the first tile falls its neighbours are close behind: breaches of 2 to 4 tiles, where infantry hacking still makes 1-tile gaps. (Without this, neighbours stand at full hit points when a tile falls, and every breach is one tile.)
- **Breach rubble.** In a Siege, a wall tile or gate felled by blows leaves rubble on its own footprint and on the tiles within 2 of it on both sides of the wall, so the ground in and around a breach is slow and nobody charges through it. Today rubble covers only the fallen footprint, a strip one tile deep.
- **Siege tower docking.** A tower must reach a raised wall tile (level 2 or 3) over ground a ramp could climb, with no stakes, rubble, barricades or water in its last 6 tiles. It docks in 5 s, then works like the ladders' climb (`Command::Climb`, the ladder-head fight in `manning`) with a front 4 wide instead of 3, at full damage, and no spear bonus against it. Up to 2 regiments go over it. It stays a regiment, so towers shoot it (siege first, as every tower already does) and the walking grid never changes under it.
- **Braced gate.** A defending foot regiment standing in the gateway behind a shut gate gives the gate +50% hit points against blows while it stays there, out of the walls' fight.
- The Choir's **Phase Arch** has no bridge: Choir foot within 6 tiles of a docked arch phase onto the walkway, at the same 4-wide front. The **Resonance Spike**'s blows spread a half, not a third. The **Corpse Flinger** raises a Bone Pike regiment inside the walls for every 10 soldiers it kills there, as the Corpse Catapult does. The **Spitting Gorge** leaves acid where it hits for 6 s, as the Acid Bloater does.

## Maps

Siege maps are named grown-land presets (as Hollow Lung and Marrowfen, docs/47 choice 2), each steering the Living Land generator to a fortress site and a camp, with the fortress laid by the builder. Every seed is a new siege of the same kind, and all pass the fairness checks. Three at launch:

| Map | The idea | What it plays like |
|---|---|---|
| **Crownhold** | A citadel on a broad hill crest, ramps on two sides, steep on the others | Attackers fight uphill to the walls, slower, and the walls' archers shoot further (downhill fire reaches 115%). The ramps are the obvious ways in; the steep sides are where ladders go. |
| **Riverbend** | A town in a river's bend, water on three sides, a land gate and a bridge gate, a dam upstream, full at the start | The bridge and the land neck are the fights. Defenders can open the spillway onto an army wading the ford below; attackers can break the dam, so the builder places the dam where its flood runs past the town's walls and into the attackers' lowland, never onto the Keep (dams already refuse to drown a main hall). |
| **Ribgate** | A wall across a narrow pass between two rib-ridges, a second ring behind | One front, little room to go round. Wall-breakers and siege towers decide it, and a Castle here is the hardest defence in the game. |

**Sizes** are the lobby's: Small (320 tiles) and Medium (448) for up to 4 players, Large (640) for 3v3. **Map checks** (`gc_mapcheck`): every gate reached from the camp by a formation at least 9 tiles wide (the `wide_ways` check); every street at its width; at least two approaches to the outer wall besides the gate's; and the camp out of reach of every defending tower and every unit a defender can buy, counting the downhill and wall bonuses (about 72 tiles from the outer wall, since the Rocket Cart reaches 60). Shelling from out of the towers' reach is allowed and is what wall-breakers are for; defenders answer with their own artillery or a sally.

## Real use

How armies of each size move through gates, breaches and over walls, in traffic and in combat, and how Siege combines with the other systems. Measured numbers are from the stress scenarios in [40](40-real-play-checks.md).

### Through gates

- **A gate is 3 tiles (2.84 open between the jambs).** Regiments fold into a column to pass. Apart, one regiment goes through about every 0.86 s; a brigade in ranks every 1.7 to 1.9 s. 200 soldiers go through one gate in about 21 s (`gate`), 48 regiments (936 soldiers) in about 50 s (`army-gate`).
- **A small sally (2 to 4 regiments)** leaves by an Auto gate in 5 to 10 s and is back as fast. That is the attackers' window: an Auto gate won't shut on its own soldiers, so a rout back through it carries the pursuers in. Defenders lock a gate they mean to hold and sally from one the attackers aren't at. Choir defenders need no gate: they step out through their own curtain anywhere.
- **A defending army (8 to 12 regiments)** shifting round the ring walks the wall street, 3 tiles wide, two abreast: the column of march's own layout. The builder keeps the wall street clear for exactly this.
- **A big attacking army** goes in by the gate only once it is broken. A broken gate leaves 3 tiles of rubble (and, in a Siege, the tiles round it), so regiments pass it at rubble pace, slower than an open gate and with no charge. The gatehouse's archers and the towers' bolts make the gateway the costliest ground on the map, which is why the gate should be one attack of two.
- **Engines at the gate.** A ram is a one-model regiment: it reaches the gate in column with its escort behind and the escort waits clear of the gateway. A braced gate holds the ram longer, at the cost of a regiment out of the walls' fight.

### Through breaches

- **Width decides who gets in.** A wall is one tile thick, and a diagonal or curved wall is a staircase of tiles meeting at their corners, so breach width is measured on the walking grid (2 cells a tile), across the gap. A 1-tile gap passes a file one abreast. Two abreast needs 3 tiles: the widest two-abreast column, the Mantid Reapers', is exactly 2.0 tiles, and the walking grid needs room either side. The widest unit, the Broodmother Bulk (2.7 tiles), also needs 3. The real-play clearance check adds breaches: no order, a player's or the AI's, sends an engine or monster at a gap narrower than itself (refused with a reason).
- **The breach is the battle line.** Defenders fill it with a block whose frontage matches the gap (frontage already fits a block to its ground); attackers come at it head on, through rubble, with no charges in or out. That is an infantry grind, as it should be. Cavalry waits for the streets.
- **Packed attackers at a breach** are the blast tower's best target (up to 1.75 times on a packed block, half splashing on up to 4 neighbours within 2 tiles), so attackers keep reserves back and feed the breach. Blast towers can't hit within 8 tiles of themselves, so the builder sets them back from the wall, and an attacker who gets inside gets under them.
- **A big army (24 to 48 regiments)** at one breach jams as at a gate: brigades let go at tight ways (`brigade-big-gate`). Good players and the AI open two or three breaches and feed each in turn.

### Over the walls

- **Ladders:** 9 s to climb, 3 wide at the ladder head, half damage, spears and pikes half again against climbers. Cheap and slow: for stretching a garrison thin, not for beating spears on a stretch.
- **Siege towers:** 4 wide, full damage, 2 regiments over each. A tower must come up clear, rampable ground, so stakes, rubble and barricades in its last 6 tiles are a defence, as are the slopes of Crownhold and the water of Riverbend.
- **Defenders on the walkway** hold a tile a soldier, up to 24 tiles a regiment. Spreading thin to cover every ladder is the mistake attackers play for; a reserve on the wall street near a stair is the answer.
- **When a stretch falls under defenders** they come down into the breach hurt (10 hit points each, never the last) and in disorder, as built.
- **Fliers:** there is no air layer in the sim yet, so nothing flies over a wall. When fliers come, Siege needs its own rule for them.

### In the streets and at the Keep

- **The main street (5 tiles)** takes a regiment 5 wide or a column; the Keep square (14 across) lets defenders form a real line in front of the Keep. Streets are where cavalry and monsters matter again.
- **Routing inside the walls:** a routing defender that has run 5 s, is caught, and has no friend within 8 tiles gives itself up (the prisoners' rule, every mode), so a broken inner ring loses men fast.

### With the other systems

- **Fire:** fire burns ground (scrub, woods, thicket), not buildings: buildings below about a third of their hit points only show flames. The Fire-Arrow Watchtower's arrows and the Horoku Tower's fire-pots set ground alight, so woods and scrub on an approach are a danger to the attackers' camp side, and rain stops fires.
- **Weather and night:** the lobby's Night cuts sight by 45% and an unlit regiment in the open is seen only within 6 tiles, so torches give an attack away and a dark approach is a real choice. Fog cuts sight up to 60%.
- **Water:** Riverbend's dam, spillway and flood as built; bridges fall into the river with the regiments on them.
- **Heroes:** blinks obey walls and shut gates (no Iaijutsu Dash over a wall); abilities that do x1.5 to structures help at a breach. Heroes fall and return as in a Field Battle.
- **Formations and orders:** Hold, Column and Wedge as everywhere. A wedge at a breach is a good attack; Hold at a breach is a good defence.
- **Faction meters and powers** work as in Conquest.

## Computer players

Siege lives or dies on its AI. Each sim stage gives the computer players enough to play what it adds (the project's rule: a feature isn't done until the AI uses it), and stage 5 makes them good at it.

- **The besieger** (a new `gc_ai::siege` module, giving orders through the Marshal):
  - **Reads the fortress:** prices every stretch of the outer ring by its level, the towers covering it, the ground in front (uphill, water, stakes) and how many defenders hold it. The cheapest stretch is the main attack; the gate the second; ladders go where defenders are thinnest. For the Choir, its Resonators; for the Brood, its vein relays.
  - **Assaults in order:** wall-breakers on the towers covering the main stretch, then on the stretch; rams with escorts at the gate; ladders and towers at the same moment to stretch the garrison; the breach fed by blocks whose frontage fits it, with reserves 20 tiles back.
  - **Takes banners,** then the Keep, sending the second wave to the forward point.
- **The defender** (on the Steward and Marshal's walls code):
  - Mans each sector by threat, archers first, and keeps a reserve on the wall street near the middle of the ring.
  - Plugs a breach with spears the moment it opens, matching its width; braces the gate when a ram comes.
  - Sallies with cavalry against unescorted engines when a gate is clear of attackers, and locks the gate behind them.
  - Falls back to the inner ring when the outer has two breaches it can't hold, and to the Keep square at the end.
- **No rehearsal yet.** The battle Warlord rehearses in a fork of the sim, but a fork carries no buildings (`fork.rs` sets `conquest: None`), so it can't rehearse an assault. Siege AI scores its plans without forking. Forks that carry buildings are a later sim task, measured for their heap cost.

**Done means:** two General computer players finish a Siege on every map and fortress size, with the attackers winning 40% to 60% of games averaged over faction pairs (no single pair outside 25% to 75%), and no engine standing idle for more than 60 s.

## Ground rules for every stage

- **One sim thread for Siege,** three sim PRs (stages 1, 3 and 4), each taking one rules-version turn (`sim-next`, `scripts/rules-bump.py`) and re-blessing the golden replays once.
- **No faction stat changes.** Existing units, buildings, walls, towers and powers keep their numbers. New pieces (the kit, Stores, Siege Supply, waves, banners) get their own numbers, measured. Anything that would need a faction's numbers changed goes to Mario first.
- **Siege only.** Conquest and Field Battle play exactly as before. Shared ownership of the fortress, spreading siege blows, breach rubble, siege towers and braced gates are switched on only in a Siege match.
- **Every PR:** `scripts/pre-pr-check.sh`, `/simplify` and `/code-review` on Opus, guides, the Codex and docs updated in the same PR, its stress scenarios added and run, and computer players using the feature before it counts as done.

## Build plan

### Stage 0 · Measure the assault we have (no code change)

Headless tests of today's engines at today's walls: the Battering Ram, Mausoleum Engine, Rocket Cart, Broodmother Bulk and Monolith, each against a gate, a gatehouse and a stretch of each faction's wall at each level, with and without defenders; ladders against a manned stretch; how wide the gaps are when they fall. These set the kit's first numbers, the points and the clock. *Haiku 5.5 runs; Opus 5.5 reads the results.*

### Stage 1 · Laying a fortress (sim PR 1)

- A bulk setup command (host only, first turn) that lays finished buildings and drawn lines (walls, gates, gatehouses, towers at their levels) in one go and brings the walking grid and the side grids up to date once, not once a tile.
- The defending side owns the fortress together: manning, gates and the Walled Town for every defending player, the town's reach set by the fortress.
- **Checks from day one:** a hand-laid Citadel with 3v3 armies on a Large map, held to the six-player tick budget and the 8 MB sim heap; the bulk lay of the Citadel held to a time budget; the structure pool (2,048) checked against the largest fortress plus works.
- Stress scenario `fortress-lay`: each fortress size for each faction laid and manned by two allied defenders.

*Lead: Opus 5.5 high (sim, nav, replay and net formats). Haiku 5.5: tests, benchmarks, docs.*

### Stage 2 · The fortress builder and three maps (map generator, no sim change)

- The builder: nested rings from `ringwork` (widened past its one ring and 30 tiles), the faction's walls, gates, towers and buildings by fortress size, the Choir's Resonators and the Brood's veins, sectors for each defender, the layout rules.
- Crownhold, Riverbend and Ribgate at three sizes, with the new `gc_mapcheck` checks.
- Stress scenario `siege-maps`: every map, size and fortress for each faction, checking the layout rules and the 9-tile way from the camp to every gate. Pictures of each in the project files.

*Lead: Opus 5.5 high (the builder is the heart of the mode). Sonnet 5.5: the three map presets. Haiku 5.5: pictures and docs.*

### Stage 3 · The Siege match (sim PR 2)

- `SiegeSetup`: roles, the clock, banners, the Keep, two waves (the second spawned by the sim at its time, so no player command is needed over the network), Stores, Siege Supply, works placed in deployment, and the Siege-only switches.
- Banners and the Keep in `gc_sim::verdict`; breaking the garrison and breaking the attack.
- Lobby, roles, army builder with waves and works, the result card and Play both sides (Sonnet helpers); Codex and guide entries.
- First AI: attackers use today's assault (gate first, ladders, towers first), defenders today's manning, both aimed at banners and the Keep.
- Stress scenarios: `siege-match` (an Outpost on a flat map, a scripted attacker with a ram at the gate and ladders on the wall; the clock win and the Keep win each tested) and `siege-sally` (a rout carries its pursuers through an Auto gate; the defender then locks it).

*Lead: Opus 5.5 high. Sonnet 5.5: lobby, army builder, result card. Haiku 5.5: tests, stress scenarios, docs, golden re-bless.*

### Stage 4 · The siege kit (sim PR 3)

- Spreading siege blows, breach rubble, siege towers docking (on the climb code), wall-breakers, the ram's roof, braced gates, and the faction twists of the kit.
- The kit as Siege-only units and works, bought with Siege Supply.
- The clearance check learns breach widths and docking.
- AI uses each piece simply (towers at the nearest raised stretch, wall-breakers on the nearest tower then the wall).
- Stress scenarios: `siege-breach` (a wall-breaker opens a level-2 stretch; a column of 8 regiments goes through, then a Broodmother Bulk) and `siege-tower` (a tower docks under arrows and puts 2 regiments on a manned walkway).
- **Models, in parallel from stage 1:** eleven new models (three rams, four siege towers, four wall-breakers; the Battering Ram exists) with building stages and pre-cut chunks for the towers. Mantlets are the existing barricades. Until a model lands, a piece shows as its faction's closest existing model.

*Lead: Opus 5.5 high. 3D models: Sonnet 5.5 alone (the 3D modelling rule). Haiku 5.5: tests, stress scenarios, docs.*

### Stage 5 · Siege AI (no sim change)

The besieger and the defender as above. Stress scenario `siege-streets` (defenders fight a falling back from a breach to the Keep square). Measured by a **siege tournament**: General against General on every map, fortress and faction pair, 4 seeds each, added to `batch.yml` beside the balance runs.

*Lead: Opus 5.5 high. Haiku 5.5: tournament runs and the report.*

### Stage 6 · A siege you remember (no sim change)

The pre-cut collapse chunks and the cracks and holes that docs/26's sieges you can see still lists; a siege tower's ramp dropping onto the walkway; the siege overlay on the minimap (banners, breaches, the second wave); news lines and sounds for "Breach!", "The gate is down", "Banner taken" and "Second wave"; a siege theme.

*Lead: Sonnet 5.5 (render, UI, sound); Opus 5.5 reviews. 3D chunks: Sonnet 5.5 alone.*

### Stage 7 · Siege playtest and balance

One playtest in the real game: Siege on every map at each size against computer players and a Play both sides match, with clips of each new piece and real-match screenshots, a report of what is clunky or breaks across systems, and fixes filed. Then the first balance pass of the mode's own numbers (the attackers' multiplier per defending faction, waves, Stores, Siege Supply, kit prices, clock). *Haiku 5.5 and Sonnet 5.5 capture; Opus 5.5 judges.*

### Order and timing

Stage 0, then stage 1. Stage 2 follows stage 1 (it lays fortresses with stage 1's command), and stage 3 can run beside stage 2 on a hand-laid fortress. Stage 4 follows stage 3 in the sim thread; the kit's models start with stage 1. Stage 5 follows stage 4; stage 6 runs beside stage 5. Stage 7 closes it. That is two threads at a time at most (the sim thread, and the builder or AI thread), plus a modelling thread. Siege is playable against the computer after stage 3, and complete after stage 7.

### Later, with their own plans

- **Last Stand** (the roadmap's Co-op Siege): up to six players hold a shared town against Titan-spawn waves, with siege beasts, a wave AI and a score table.
- **Mines and sappers**, and gatehouse oil: left out to keep the mode simple. Mines need a hidden-dig rule in fog of war.
- **Skullkeep** (a fortress in the Titan's skull, with cave gates) and **Fenwatch** (a bog fort): need ground the generator doesn't make yet.
- **Restage a siege** from Conquest, and the campaign's stronghold battles: both need the setup command to carry hit points, a sim change.
- **Forks with buildings,** so the Warlord can rehearse an assault.
- **The kit in Conquest,** once the tournament has measured it, if Mario wants it.

## Numbers to measure, not guess

| What | Target | How |
|---|---|---|
| Attackers' wins | 40% to 60% averaged over faction pairs on every map and fortress; no pair outside 25% to 75% | siege tournament |
| Match length | 20 to 35 min | siege tournament |
| First breach | minute 6 to 12 | siege tournament |
| Attackers' points | the multiplier, per defending faction, that gives the wins above, starting at 150% | siege tournament |
| Stores | defenders refill about a third of their losses before they run out | headless test |
| Breach width | engines 2 to 4 tiles, infantry 1 | stage 0, `siege-breach` |
| Siege tower | docks from the camp's edge on flat ground under one arrow tower's fire, keeping over half its hit points | `siege-tower` |
| Through a breach | 8 regiments in column through a 3-tile breach in under 40 s, unopposed | `siege-breach` |
| Laying a Citadel | the bulk lay within a time budget set in stage 1 | `fortress-lay` |
| Sim cost | a Citadel at 3v3 within the six-player p99 tick budget; sim heap within 8 MB | benchmarks in CI |

## Calls for Mario

Each has a recommendation; nothing is built until Mario says go.

1. **Siege in 1.0.** Recommended: plan for it, and decide after stage 5's tournament. The roadmap lists Co-op Siege after 1.0, and M6's exit (a month of game nights with no crash or desync) shouldn't wait on a new mode, but most of what Siege stands on is built.
2. **The siege kit is Siege-only.** Recommended: yes. Putting siege towers and the new rams into Conquest rosters changes faction balance, which needs Mario's OK; they can follow once measured.
3. **Attackers bring more, in two waves.** Recommended: 150% of the points to start, tuned per defending faction by the tournament.
4. **Play both sides** as a lobby option. Recommended: yes, off by default.
5. **Last Stand gets its own plan** after Assault ships. Recommended: yes. It needs shared sectors, Titan-spawn siege beasts and a wave AI: half a mode of its own.

## Checks on this plan

Reviewed on Opus on 2026-12-04, against `main` at #487. It found fifteen points, all folded in above. The main ones:

- **Fixed facts:** a fork has no buildings, so the Warlord can't rehearse an assault; fire burns ground, not buildings, so burning engines were cut; tower and unit ranges with the downhill and wall bonuses (the camp now sits out of every defender's reach); rubble covers only the fallen footprint today (hence the Siege-only breach rubble); allied defenders can't man each other's walls or share a Walled Town today (hence shared ownership in stage 1); the Burrowers' Tunnel is roster text with no sim code, so nothing depends on it; the lobby's real map sizes, lists and 40-regiment cap; the Keep as a prisoner stockade (Ransom and Execute are off in a Siege); spawn commands are host-only, so the second wave is spawned by the sim.
- **Design:** breaches would always be one tile wide without spreading siege blows; the preparation phase contradicted itself, so works are now placed finished in deployment; defenders on a wall could hold a banner below them, so wall regiments don't count and banners stand 8 tiles off; a docked siege tower stays a regiment on the climb code, so the walking grid never changes; one multiplier can't balance sixteen pairs, so it is per defending faction.
- **Real use:** two abreast needs a 3-tile breach; no fliers; the dam on Riverbend is placed so its flood misses the Keep; `siege-sally` and `siege-streets` added; the Citadel benchmark and the bulk lay's time budget moved to stage 1.
- **Staging:** stage 2 follows stage 1; the builder is led by Opus; every sim stage has its own first AI; Restage a siege, mines, oil, Skullkeep, Fenwatch and Last Stand moved to later plans.
