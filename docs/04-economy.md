# 04 · Economy and Resources

The economy should be *readable at a glance* and *interesting to attack*. Every faction's income has a visible weak point on the map: workers in transit, veins, triangles, caravans.

## The HUD shows four things

```
[ Grub 1,240 ]  [ Marrow 185 ]  [ Supply 64/90 ]  [ Honor ███████░░░ 70 ]
```

That is the entire economic HUD. Everything else is visible in the world (seep pips, glowing veins, chord triangles, caravan routes).

## Resources

### Grub (common)
- Comes from **seeps**. Every faction can harvest every seep.
- Pays for almost everything.
- A fresh seep holds **7,500 Grub**. When it runs dry it becomes **dregs** and yields 25% of its normal rate forever, so late games never fully starve and stalemates still have income.

### Marrow (rare)
- Comes from **Marrow veins**, usually 1 near each start position and several in exposed or creep-guarded spots.
- A vein holds **3,000 Marrow** and does not regenerate. It turns to dregs at 25% like seeps.
- Pays for tier upgrades, elite units, monsters, hero revival and most research. Marrow is what makes expansion and map control matter.

### Supply
- Cap of **150**, raised by housing (Farmstead +10, Pustule +8, Resonator +4, Tenement +10; each main building tier +10). The Clans' Outpost Hall adds +6, and a Choir Siphon +4 like the Resonator it is.
- A regiment takes its supply when it starts training, and counts toward the cap while it trains. A queue waits while there is no room under the cap.
- Supply costs are listed in [03 · Factions](03-factions.md#faction-design-rules). Each building's supply, with its cost, build time and hit points, is in [21 · Buildings](21-buildings.md).

### Faction meter
One per faction (Honor, Larvae, Resonance, Tithe). See each faction.

*Built (2026-11-21): the Concord's Tithe. Every death within 12 tiles of a Reliquary pays its owner 1 Tithe, up to 250. Its contracts and the crumbling of the dead are in [03 · Factions](03-factions.md#faction-meter-tithe-0-to-250).*

*Built (2026-10-17, faction depth stage 1): Brood larvae are simulated. Each Hive and Hatchery Pit holds up to 3 larvae and grows one every 12 s while it has room, at the match's tempo. The opening Hive starts full, and a Hive or Pit built from a foundation starts empty, while a tier upgrade keeps its larvae. Every Brood unit, workers included, takes a larva when it is queued, and training is refused while none is ready; calling it off gives the larva back, to whichever Hive or Pit with room holds the most. Brood regiments in one queue hatch together, in queue order: one waiting for supply holds back those behind it, and a Brood building is grown by a Gnawer that is used up at the foundation.*

## Harvest rates (first-pass targets)

All four economies were tuned so that a **fully developed seep produces about 200 Grub per minute** for every faction at Standard tempo. They differ in startup cost, risk and ceiling, not in the base number. (The Clans' and Choir's figures changed on 2026-10-30; see the note below.)

| Faction | To saturate one seep | Ceiling | Main risk |
|---|---|---|---|
| Ember Clans | 5 Hands (250 Grub) + optional Granary | about 200/min | Hands killed in transit |
| Brood | 5 Gnawers (250 Grub, 5 larvae) + vein link | about 230/min | Pustule killed, vein cut |
| Choir | 1 Resonator (175 Grub) per seep | about 109/min, up to about 140/min in a large chord | One pylon breaks the chord |
| Concord | n/a (trade-based) | ~200/min per 3-caravan route of average length | Caravans raided |

A Marrow vein saturated by 3 workers (or one Siphon) yields about **50 Marrow per minute** (the Siphon's figure is about 40 since 2026-10-30).

*Rebalanced (2026-10-30, faction rebalance PR 1): a Resonator now tunes one seep, its nearest free Grub seep within 4 tiles (one with Grub left before one run to dregs), and a Siphon one vein; tuners and nodes are paired nearest first, and a tuner that would be left idle takes a node from one that has another in reach. A tuned seep yields about 109 Grub a minute (a load of 10 every 5.5 s), down from about 200, and a tuned vein about 40 Marrow (5 every 7.5 s), down from 50. Chords add 10% to 30% (was 10% to 60%), so a large chord gives up to about 140 a minute. The Resonator costs 175 Grub (was 150) and the Choir starts with the Spire and one Resonator (was two). The Spire gives 8 supply (was 4), the Cathedral 18 (was 14) and the Grand Organ 28 (was 24), so the Choir's cap still starts at 12. Ember Clans Hands fill a load in two thirds of the time (10 Grub in 6 s, was 9 s; 5 Marrow in 8 s, was 12 s), a per-unit `gather_percent` of 150 for Hands and 100 for every other worker. With the walk unchanged that is about a fifth more income (measured +22% by minute 5), so five Hands on a seep near the hall bring in about 240 Grub a minute (was 200). The Concord starts with 300 Grub (was 400), its Caravans are paid 37 Grub plus 1.1 per tile of straight-line distance (about 81 at 40 tiles, was 40 plus 1.2), and Bone Pikes cost 110 Grub (was 90). Why: the Choir earned about 3.5 times what the Clans did and won every AI-vs-AI game, while the Clans won 8 of 96. In 192 headless AI-vs-AI Conquest games (Veteran, Ribcage Pass, seeds 1 to 8 and 101 to 108, both starts) the factions now win Ember Clans 71%, Choir 54%, Concord 39% and Brood 36%, where the Clans won 8% and the Choir 100% before. Income by minute 10 is about 3,260 Grub for the Clans, 2,090 for the Brood, 3,160 for the Choir and 2,710 for the Concord (the Choir was about 9,830). The Clans lead because their first army (450 Grub's worth) is ready at about 3:40, a minute before the others; the even early game (docs/29) was the next step, then the Brood swarm cut on top of frontage (both built 2026-10-31, #340 and #359). The measuring tool is the ignored test `conquest_balance` in `gc_game`.*

*Built (2026-10-16, M3 step 2): workers are simulated. A worker regiment ordered to gather walks to a node, fills a load (10 Grub in 9 s, or 5 Marrow in 12 s), carries it to the nearest drop-off that takes that resource and banks it. A seep works five workers at once and a vein three; others wait beside it. A node that runs dry becomes dregs: it still gives whole loads, but each takes four times as long. In tests, five workers on a seep seven tiles from their hall bring in about 200 Grub a minute, and three on a vein about 50 Marrow a minute, so a drop-off near a seep pays. In a Conquest match with seasons, Grub fills a quarter faster in the autumn and a quarter slower in the winter ([32](32-changing-land.md#seasons-idea-7)). Nothing can be built on a seep or vein, and a worker that three times in a row gets no nearer to its node or drop-off gives up. Workers never rout (2026-11-02): one attacked while it works fights where it stands, and goes back to work if it lives. The Brood's Gnawers now burrow and send their loads home through root-veins (faction depth stage 2, docs/03); Choir Resonators and Siphons tune nodes with no workers since faction depth stage 3 (docs/03): at the time about 200 Grub a minute from a tuned seep and 50 Marrow from a tuned vein (rebalanced on 2026-10-30 to about 109 and 40; see Harvest rates). Concord caravans come later.*

*Built (2026-10-16, M3 step 3): construction, training and tiers are simulated. A foundation stands at 10% of its hit points and rises as it is built, with up to four builders (the first at full speed, each further one at half). It gives no supply, tier or drop-off until finished. A building's queue holds five regiments, paid for when queued, and each starts once supply has room. Calling off a building refunds 75%. Tier upgrades take their time with no builders, and the building keeps working. Tempo scales all of it. The lobby and HUD come in step 4.*

*Built (2026-10-16, Conquest step 4a): until each faction's own economy arrives (Choir Resonators, Concord caravans), every faction's main building takes both Grub and Marrow from workers, so all four can gather in Conquest. The roster files say so for now (`data/rosters/*.ron`), each marked to come out when that faction's own economy is built. Since faction depth stage 2 (2026-10-17) the Brood's Hive takes none: Gnawers send their loads home through the root-veins. Since stage 3 the Choir's Spire takes none either: its seeps and veins are tuned, and Tuners only build. Since stage 6 (2026-10-17) the Concord's buildings take Marrow only (the Counting House, Exchange, Grand Bourse and Waystation have `DropOffMarrow` and no `DropOffGrub` in the roster): Clerks mine Marrow only (a `Gather` order to a Grub seep or a Grub pile is refused: the game bakes, for each unit, the drop-offs its faction's buildings lack), and the Concord's Grub is from caravans, below.*

*Since 2026-12-25 a delivery pays 50 Grub plus 0.6 a tile (74 at 40 tiles, 62 at 20), a run of 26 tiles as before and longer ones less: on big maps the Concord had earned 27% to 112% more Grub than the others by minute 10.*

*Built (2026-10-17, faction depth stage 6): caravan trade (see [03 · Factions](03-factions.md#economy-trade-routes-and-tithes)).* A caravan ordered to a trade post shuttles between it and the owner's nearest main building; a delivery pays 37 Grub plus 1.1 per whole tile of straight line between them (81 at 40 tiles, 59 at 20, 92 at 50; rebalanced 2026-10-30 from 40 plus 1.2), halved at a Waystation, and at an ally's main building the ally gains 20% of it as a bonus. It loads for 8 seconds at the post (tempo scales it), and Grub banked is cut by upkeep as ever. A caravan destroyed with cargo drops half of it as a Grub pile anyone can gather. Each caravan's post and cargo are in the state hash. The numbers (`37`, `1.1`, since 2026-10-30) are the Caravan's in the roster; the Waystation's half, the ally's 20%, the load time, the 3-tile reach and the 16 piles are constants of `gc_sim::economy` (`WAYSTATION_PERCENT`, `ALLY_PERCENT`, `LOAD_TICKS`, `POST_REACH`, `MAX_PILES`). Measured (Concord AI against Clans AI, Ribcage Pass, seed 7, Veteran, ten minutes): the Concord banks about 170 Grub a minute from caravans (a caravan makes a delivery of 85 about every 60 to 75 seconds on a hamlet 31 tiles out as the crow flies, 45 by the road, and the AI runs three), where its old worker drop-offs banked about 300; raiders at the ford cost it deliveries, as the design intends.

## Starting state (Conquest)

| | Clans | Brood | Choir | Concord |
|---|---|---|---|---|
| Main building | Clan Hall | Hive | Spire + 2 Resonators | Counting House |
| Workers | 5 Hands | 6 Gnawers + 3 larvae | 3 Tuners | 4 Clerks + 1 Caravan |
| Grub / Marrow | 250 / 0 | 300 / 0 | 300 / 0 | 350 / 0 |
| Supply cap | 12 | 12 | 16 | 12 |

*Even early game (2026-10-30, faction rebalance PR 2): the Clans start with 250 Grub and the Concord with 350 (both were 300), so first armies come closer together. The Clans gather fastest and had their first army (450 Grub's worth) ready at about 3:40, the Choir at 4:35 and the Concord at 4:45; now they are at about 3:50, 4:30 and 4:10. The Brood's first wave (about 5:25) is set by the Brood swarm cut, which came next (#359, 2026-10-31: its first army at about 6:15).*

*Brood swarm (2026-10-31, faction rebalance PR 3): Gnawers fill a load in 87% of the time (`gather_percent: 115`), so a seep of five brings in about 230 Grub a minute, and Brood regiments are cheaper and weaker one by one (docs/17). In 96 headless AI-vs-AI Conquest games for each Brood pair, on the holding-until-bloodied morale rules, the Brood has about 2.3 times the Clans' soldiers by minute 10 (about 200 to 87; it was 1.5 times) and trades level (0.97 to 0.99 worth killed per worth lost). Its income by minute 10 is about 2,080 Grub, where the Clans take about 3,350, because it spends larvae on regiments rather than Gnawers. Its first army (450 worth) is ready at about 6:15 (was 5:25), well after a Clans player's first two regiments.*

*Even Conquest (2026-10-31, faction rebalance PR 4): Hands fill a load in three quarters of the time (`gather_percent: 135`, was 150): 10 Grub in about 6.7 s and 5 Marrow in about 8.9 s, so five Hands on a seep near the hall bring in about 225 Grub a minute. By minute 10 the Clans take about 3,100 Grub (3,360 at 150), still about 13% more than before PR 1, and their first army is ready at about 3:50. With the regiment prices of docs/17 the Conquest tournament reads Clans 49%, Brood 46%, Choir 52% and Concord 44% over 192 games each (it was 66%, 28%, 35% and 65%). At 150 the Clans won 62% even with the rest of the pass.*

*Brood start (2026-11-22, balance tournament, docs/17): the Brood start with 6 Gnawers (was 4). The tournament on today's rules had the Brood's first army ready at about 5:44 (never, in 17 of 192 games) against 3:59 to 4:25 for the others, and the Brood winning 32 of 192 Conquest games: their Grub at 5 minutes was about half the others'. With 6 Gnawers first armies are ready from 4:01 to 4:32 (the Brood's at about 4:20), and the Brood win about two Conquest games in five. With 5 their first army came at 5:00 and the Clans beat them 82% on grown Medium maps.*

*After frontage (2026-10-31, PR 5): `gather_percent: 125`, so 10 Grub take about 7.2 s and 5 Marrow about 9.6 s, and five Hands on a seep near the hall bring in about 210 Grub a minute (still about 9% more than before PR 1). With the hit point changes of [docs/17](17-unit-rosters.md#frontage-pass) the tournament reads Clans 53%, Brood 43%, Choir 48%, Concord 45%.*

*The Choir's start (2026-12-24, on the rules with research, abilities and standards; Mario's choice): the Choir starts with 2 Resonators (was 1), so both of its home seeps are tuned from the first second, and Hands have `gather_percent: 115` (was 125): 10 Grub in about 7.8 s, 5 Marrow in about 10.4 s. Before, the Choir's first army came at 7:47 against the Clans' 4:02, and of 192 one-on-one games each the Clans won 118, the Brood 98, the Concord 94 and the Choir 69, with three lopsided pairings. Now first armies come from 4:22 to 6:22, the wins are 89, 88, 93 and 111, and one pairing is lopsided: the Choir beats the Concord in 78% on Ribcage Pass.*

Every start position has 2 Grub seeps and 1 Marrow vein within its natural base area, a "natural expansion" with 2 more seeps nearby, and a Grubfolk hamlet within reach.

## Upkeep (Warcraft III style)

Big armies tax your income, which keeps the economy relevant late and rewards fighting over turtling:

| Supply used | Grub income |
|---|---|
| 0 to 60 | 100% |
| 61 to 100 | 75% |
| 101 to 150 | 55% |

Upkeep is built in the simulation (2026-10-16, M3 step 2), and it never cuts Marrow. The current upkeep band is shown as a colour on the supply counter (white, amber, red), with a tooltip.

## Tech tiers

| Upgrade | Cost | Time | Unlocks |
|---|---|---|---|
| Tier 2 | 300 Grub, 100 Marrow | 60 s | Elite infantry, cavalry, air, artillery, second hero |
| Tier 3 | 600 Grub, 250 Marrow | 90 s | Monsters, top upgrades, third hero, tier-3 meter abilities |

Pacing targets at Standard tempo: first tier-2 around minute 5 to 6, first big army clash around minute 8 to 12, supply cap reached around minute 18 to 25.

## Reinforcement (Total War replenishment)

*Built 2026-11-21 (`gc_sim::reinforce`, whose top comment is the spec).*

Regiments that lose soldiers **reinforce** instead of being replaced, which keeps veterans valuable:

- A damaged regiment standing within reach of a reinforcement point, out of the fight, regains 1 soldier every 3 s at full hit points, joining its back rank. It must first stand out of the fight there for 3 seconds. In its own walled town the count is 2 s a soldier ([26](26-fortifications.md#towns)). Any hit point lost (a blow, an arrow, fire, a fall) starts the 3 seconds again.
- Each soldier costs his share of what the regiment cost: its Grub and Marrow cost divided by its full strength, by whole numbers, so refilling a regiment costs exactly what those soldiers were worth of it new. Short of Grub or Marrow, it waits at the point, and its card says "can't pay to reinforce". While it refills, its order line says "(reinforcing)".
- Reinforcement points, the same rule for every faction: within 8 tiles of the edge of a finished main building, outpost hall or any building that trains soldiers (Clans: Clan Hall and its upgrades, Outpost Hall, Dojo, Stables, Ember Workshop, Kite Loft; Concord: Counting House, Guildhall, Ossuary and the rest); anywhere on the owner's linked root-veins (Brood); anywhere in the owner's fields of power (Choir, Resonators and the like).
- A regiment does not reinforce while marching, fighting in melee, routing or shattered.
- Units nothing trains (summoned, raised by a tower) do not reinforce. An evolved Brood regiment reinforces like its parent: where the parent's training building refills, paying the parent's and its own cost together. The Concord's undead never rout, and Grub never refills them. A hurt undead regiment standing quiet within 12 tiles of its own Reliquary is refilled one soldier at a time instead, paying Tithe per soldier (one eighth of its hit points, and at least 1). Living Concord units reinforce with Grub as before.
- **Veterancy** (3 ranks, earned by kills) survives reinforcement: new soldiers join at the regiment's rank. +10% damage and 5 points off the breaking point per rank (built 2026-10-31, [05](05-combat.md#veterancy)).
- Computer players send a regiment at home that is below 85% of its soldiers to stand a few tiles out from the nearest reinforcement point until it is full again. A threat at home or an attack setting out takes it along as before.

## Prisoners and ransom

Added 2026-11-28 ([45](45-prisoners.md)).

- **Where they are held:** soldiers taken prisoner in Conquest are held at the captor's nearest finished main building or outpost hall. A main building holds 60 and an outpost hall 30; what fits nowhere is let go.
- **Work:** each held soldier earns its captor 1 Grub a minute, cut by upkeep like gathered Grub.
- **Ransom:** their owner can buy back a lot (at most a full regiment) at once with the Ransom button, for what reinforcing those soldiers would cost, paid to the captor. It comes out at the owner's main building with its rank and needs the supply.
- **When a stockade falls:** its prisoners stand up there as their owner's regiments, while the owner has the supply.
- **Recruit (Mario 2026-11-28):** the captor can take a lot into its own army with the Recruit button, for half its ransom. It stands up at the stockade with its rank, at half its morale, and is never reinforced or evolved.
- **Mass execution:** the captor can put everyone held at a stockade to death with the Execute button. The dead lie in a grave there (the Concord's Tithe can raise them), the owner can never ransom them, and from then on the owner's regiments never give themselves up to that captor.

## Expansion

Each faction expands differently, consistent with its economy:

- **Clans:** build an **Outpost Hall** (cheaper main building without production) by the new seeps.
- **Brood:** chain Pustules out to the seeps, then optionally a Hive for larvae.
- **Choir:** just plant Resonators, and decide whether to stretch a chord over them.
- **Concord:** build a Waystation, which both extends trade routes and works as a drop-off for Marrow.

## Titan Events (the living world)

*Built (2026-12-03, sim PR 4):* the events are in the simulation, with the lobby's **Titan Events** switch. The hermit's hollow that sells the next Tremor's place is a frontier site ([19 · Frontier sites](19-campaign.md#frontier-sites)); Shrines are [47 · stage 4](47-the-reach-lives.md#stage-4--titan-events-and-shrines-sim-pr-4).

The Titan is still slightly alive. Events push players together and break stalemates. They are on by default. Titan Events Off in the lobby means none of them happen, and no hermit appears. Gut Fog is its own lobby setting.

| Event | When | What happens |
|---|---|---|
| **Tremor** | Minute 12, 24, 36 (Swift 9:00, 18:00, 27:00; Epic 14:24, 28:48, 43:12) | The next **Bloodseep** site opens: a Grub node holding 5,000 Grub, gathered at double speed, which workers can gather from at once. The site is the one furthest, on average, from every start (ties drawn from the seed; at most 8 sites). A beacon marks it 60 s before, and idle regiments standing on it are walked off 5 s before. Sites are unbuildable all match. |
| **Marrow Bloom** | From minute 15 (tempo-scaled), every 4 to 7 minutes (drawn) | A Marrow vein guarded by a creep camp refills to full. Players who can see it get a news line. |
| **Heartbeat** | Every 10 minutes (tempo-scaled), for 30 s | Regiments within 16 tiles of the Titan's Heart heal 1 hit point a soldier a second and gain morale (creeps too). A ring pulses out from the Heart. |
| **Gut Fog** | Lobby setting: Off (default), Light (2 banks) or Heavy (4 banks) | Each bank reaches 16 tiles from its middle and starts on low ground. Every 180 to 300 s (drawn) it drifts to another point at half a tile a second. Sight into, out of or within a bank is half as far, only where fog of war or cover is on. Fog never changes movement, and there are no detector units yet. |

Events are deterministic (seeded by the match seed) so they work with lockstep networking and replays.

## Trading and raiding the Grubfolk

*Built in M4 (see [47 · The Reach Lives](47-the-reach-lives.md)): hamlets with markets, trade, raids, rumours and reputation (`gc_sim/src/hamlets.rs`, `relations.rs`) and mercenary companies (`companies.rs`). This section was first written on 2026-10-31, when none of it was built.*

Neutral **Grubfolk hamlets** sit near seeps across the map. Any faction can interact with them, the Concord most of all. Full detail in [07 · World and Maps](07-world-and-maps.md#grubfolk-hamlets).

- **Market:** swap Grub for Marrow or back. Every trade moves the price by 5% against you; prices drift back over time. Buying a lot of Marrow fast is possible but expensive.
- **Mercenaries:** hire a Grubfolk militia regiment (or something stranger at bigger hamlets).
- **Rumours:** pay to reveal an area of the map for 30 s.
- **Raiding:** destroy the hamlet's palisade and you loot its store (roughly 400 Grub, 100 Marrow). The hamlet burns for 5 minutes, then rebuilds *hostile to you*. Every other hamlet becomes **Wary** of you (prices +25%, no mercenaries). Raiding is a strong tempo play with a long memory.

Reputation per hamlet per player: **Friendly → Neutral → Wary → Hostile**. Visible on the hamlet's banner. It is one use of the relations ledger shared by every party in the game ([18 · AI](18-ai.md#relations)).

## Creep camps

Warcraft-style neutral monster camps guard Marrow veins, treasure and Shrines. Killing them gives hero experience and loot (single-use or passive items, three inventory slots per hero). Camps do not respawn, so clearing them is a race.

## Tempo setting

A lobby option that scales the whole economy so the same map plays at different lengths:

| Tempo | Gather rate | Build and research time | Typical 1v1 length |
|---|---|---|---|
| Swift | ×1.5 | ×0.75 | 15 to 25 min |
| Standard | ×1.0 | ×1.0 | 25 to 40 min |
| Epic | ×0.8 | ×1.2 | 45 to 70 min |

## Field Battle points

Field Battle has no economy. Armies are bought with **points**, where a unit's point cost is `Grub + 2 × Marrow` from its Conquest cost (plus fixed prices for upgrades and hero levels). One price list for both modes means balance work carries over.
