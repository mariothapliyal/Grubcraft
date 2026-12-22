# 14 · Decisions Needed

The calls only Mario can make. Each has a recommendation; work proceeds on the recommendation unless told otherwise. Once decided, record the outcome here (and in an ADR for technical ones).

> **Decided 2026-10-12:** Mario accepted every recommendation in the table below (decisions 1 to 12). The "Smaller questions for later" remain open.

| # | Decision | Outcome (accepted recommendation) | Why it matters |
|---|---|---|---|
| 1 | **Engine and language** | Custom engine in Rust on `wgpu` ([ADR 0001](adr/0001-engine-and-language.md)) | Sets everything else; the memory target is only realistic if we own the floor |
| 2 | **Units as regiments in Conquest too** (not only in Field Battle) | Yes, regiments everywhere | Gives the Total War feel in the main mode, reduces clicking, and makes the performance plan work |
| 3 | **Setting and tone**: the fallen Titan, Grub, "whimsical-grim" | Go with it | Names, art and audio all follow from it |
| 4 | **The four factions** (Ember Clans, Brood, Choir, Carrion Concord) | Keep all four; build Clans and Brood first | Faction work is the biggest content cost |
| 5 | **Art style**: stylized low-poly, palette-textured | Yes | It's both the look and a core memory strategy |
| 6 | **Who makes art and audio** | Start with CC0 kits (Quaternius, Kenney) and royalty-free audio; add custom models for key units later; consider friends recording voice lines | No art means no game; this unblocks M1 |
| 7 | **Field Battle first** in the build order | Yes (M1–M2), Conquest in M3 | De-risks determinism, combat and netcode with the smallest scope |
| 8 | **Internet play** | LAN plus a virtual-LAN tool (Tailscale/ZeroTier) at first; built-in hole punching later | Avoids running any servers |
| 9 | **Default match length** | Standard tempo, aiming at 25 to 40 min for 1v1 and 40 to 60 min for 4 to 6 players | Drives economy numbers and map sizes |
| 10 | **Titan's Heart victory on by default** | Yes, unlocking at minute 20 | Guarantees games end; can be turned off |
| 11 | **Mac code signing** | Ad-hoc signing; friends approve first launch once | Notarisation needs a paid Apple developer account |
| 12 | **Who tests on Windows** | Mario's or a friend's Windows PC for each milestone's game night, plus CI runners | CI has no real GPU; frame budgets need real hardware |

## AI and the living world (proposed 2026-10-12)

From the [AI design](18-ai.md). Work proceeds on these recommendations unless Mario says otherwise.

| # | Decision | Recommendation | Why it matters |
|---|---|---|---|
| 13 | **Bring AI players forward** from "after 1.0" | Yes: a battle AI with Field Battle (M2), a Conquest AI with Conquest (M3), built as a parallel track. **Accepted 2026-10-12. Built:** the battle AI 2026-10-12 to 2026-10-15 (AI-1 and AI-2); the Conquest AI stages 1 to 5 on 2026-10-17 (AI-3) | Practice and solo play long before 1.0; Mario asked for an intelligent AI now |
| 14 | **How difficulty works** | Four levels (Recruit, Veteran, General, Warlord) that differ in how well they think, never in cheating; a separate handicap (income 50% to 150%) for any slot. **Accepted 2026-10-12. Levels built;** the handicap is not built (no code found) | A fair AI is one you can learn from; the handicap is the honest way to balance mixed skill |
| 15 | **Mercenary companies** as their own parties (bands with a captain, a price and a memory), beyond hamlet militia | Yes, in M4. **Accepted 2026-10-12. Built in M4** (stage 3 of [47](47-the-reach-lives.md): `gc_sim/src/companies.rs`, `gc_ai` steward companies) | The first piece of "encountering people" on the map; tests the relations system early |
| 16 | **Diplomacy between players** (ceasefires, alliances, tribute in free-for-all) | Later, as a lobby option, off by default. **Accepted 2026-10-12 as later. Not built** | It changes how free-for-all plays; the relations system supports it whenever it's wanted |
| 17 | **Exploration content**: factions met while exploring (friendly, neutral, hostile) with their own minds | After 1.0, on the same relations system; sooner if Mario wants exploration to lead. **Accepted. Not built** (see decision 21 for the campaign timing) | The design keeps the door open; what those peoples are like is a creative call |

## Campaign and exploration (proposed 2026-10-15)

From the [campaign design](19-campaign.md). Mario asked for it on 2026-10-15; work proceeds on these recommendations unless he says otherwise.

| # | Decision | Recommendation | Why it matters |
|---|---|---|---|
| 18 | **A campaign map**, which the vision had ruled out | Yes, as a third mode kept light: a world map that gives battles a reason and the peoples of the Reach somewhere to live; no empire management. The vision's non-goal now reads "no empire management". **Accepted 2026-10-15** (Mario asked for it). **Partly built:** the campaign battle map generator (C2, 2026-10-16); the rest of the campaign is design only ([19](19-campaign.md)) | Exploring and meeting people become central, as Mario asked |
| 19 | **How campaign turns work** | Simultaneous seasons: everyone plans at once (90 s, ends early when all are Ready), then every move plays out together. **Accepted 2026-10-15. Not built** | Nobody waits for three friends' turns |
| 20 | **How campaign battles are fought** | Fight it as a Field Battle, or let the generals fight it: the battle AI plays every side in the real simulation, in seconds, with a replay. **Accepted 2026-10-15. Not built** | Every battle can be played, none has to be, and quick results are still real battles |
| 21 | **When the campaign is built** | Exploring inside a match with M4 (C-0); the campaign core from after M4, alongside M5 (C-1); peoples, diplomacy and all four factions as M7, after 1.0. **Accepted 2026-10-15.** Campaign battle maps built 2026-10-16; the campaign core is not built yet | Exploration arrives early without delaying 1.0; moving C-2 and C-3 before 1.0 would push 1.0 back about one milestone |
| 22 | **Diplomacy between players in the campaign** | On by default (ceasefires, alliances, tribute, and the reputation cost of breaking them); fixed teams as an option. **Accepted 2026-10-15. Not built** | Promises kept and broken over weeks are what a campaign adds |
| 23 | **Who lives in the Reach** | Start from the first drafts: Grubfolk, the Bazaar, three mercenary companies, the Heartbound (Titan cult), the Saltwander Caravan (nomad traders), the Discordant (Choir splinter), Titan-spawn lairs. **Accepted as drafts 2026-10-15. Not built** | A creative call; the systems work with any cast |

Decision 17 (exploration content after 1.0) is refined by 21: factions met while exploring arrive with the campaign's C-2 phase.

## Battle feel from Mount & Blade (decided 2026-10-15)

From the Mount & Blade study (MB-1 to MB-11, in the project's research notes). Mario picked the first four on 2026-10-15; the rest wait for his picks. A second batch was proposed on 2026-10-16 (brace and fall back, the field remembers the fight, ride with the banner, battle cries); Mario said yes to all four on 2026-10-17; brace and fall back is decision 28.

| # | Decision | What was decided | Where it lands |
|---|---|---|---|
| 24 | **Lines that push** (MB-1) | Yes: the side winning a locked melee drives the line back, weighted by mass (heavy shoves, light gives way); a regiment pushed into a friend, water or a cliff is disordered. **Built 2026-10-15** | [05 · Lines that push](05-combat.md#lines-that-push), [10](10-architecture.md#formations-and-combat) |
| 25 | **Duels that read the numbers** (MB-2) | Yes: soldier duels show blocks, parries, staggers, crush-throughs and knockdowns in proportions taken from the regiments' real stats; the kill comes from the partner. **Built 2026-10-15** | Presentation, [09](09-art-and-audio.md#animation) |
| 26 | **Weapon room** (MB-3) | Yes: reach, swing room and shields as unit flags, and Tight, Loose and Shield wall formations. **Built 2026-10-15** | [05 · Weapons and formations](05-combat.md#weapons-and-formations), [17](17-unit-rosters.md#weapon-flags-and-mass) |
| 27 | **Champions before battle** (MB-4) | Yes, as a chance event in battles with computer players, switched on or off in the lobby (on by default): two champions duel between the lines, the result decided by their stats, and the winner's army gains morale while the loser's loses some. Regiment champions stand in until heroes reach the simulation (M3). **Built 2026-10-15** | [05 · Champions before battle](05-combat.md#champions-before-battle), [06](06-game-modes.md#field-battle-extras) |
| 28 | **Brace and Fall back** (next Mount & Blade batch) | Yes (Mario, 2026-10-17): spears braced against a charge turn it back on the charger, and a regiment can pull out of a melee in good order. **Built 2026-10-16** | [05 · Brace and Fall back](05-combat.md#brace-and-fall-back) |

## Every soldier fights (decided 2026-10-23)

From the Every Soldier Fights study ([28](28-soldier-combat.md), concept page [Every Soldier Fights](https://claude.ai/artifact/3faYPzf1Njf69cHa4fWyUc)).

| # | Decision | What was decided | Where it lands |
|---|---|---|---|
| 29 | **How to build individual soldier combat** | Option B, duels in the simulation, is the official plan and is built when the project resumes; option C, every soldier simulated, is a later stage (Mario, 2026-10-23). Option A, look only, was not chosen. **Built:** option B on 2026-10-24; option C on 2026-11-29 to 2026-11-30 (#453 to #461) | [28 · The three ways](28-soldier-combat.md#the-three-ways-and-the-decision) |
| 30 | **Where the fighting moves come from** | Settled in the build (2026-10-24): Quaternius's Universal Animation Library 1 and 2 (CC0) retargeted for the Ember Clans' sword, katana and spear moves, and moves made for Grubcraft for the Brood, riders and other rigs of their own ([CREDITS](../CREDITS.md)); Mixamo or a bought pack stays open if swordplay still looks stiff; never moves from other games | [28 · The fight library](28-soldier-combat.md#the-fight-library-and-where-moves-come-from) |
| 31 | **Blood** | Stylised splashes by default, Full blood as a setting. **Built 2026-10-24** (#286) | [28 · Build stages](28-soldier-combat.md#build-stages) |
| 32 | **What first when the project resumes** | The scrum (stage 1, on screen), then duels in the sim (stage 2) straight after. **Both built 2026-10-24** | [28 · Build stages](28-soldier-combat.md#build-stages) |

## The second restart (decided 2026-10-30)

Mario's calls on the restart items of [29 · Restart plan](29-restart-plan.md), 2026-10-30 (go at 11:08 UTC).

| # | Decision | What was decided | Where it lands |
|---|---|---|---|
| 33 | **How battles play** | Eight changes approved: unit spacing, frontage, a balance tournament, an even early game, charges by weight and speed, responsive orders, clear feedback and smarter computer generals. Two more were dropped: a travel-distance economy and fatigue. Charges and smarter generals wait until frontage and the morale redesign have landed (both merged 2026-10-31). **Status 2026-12-02:** built, except the leftovers in the [29 table](29-restart-plan.md#progress): gap flow and route speed (item 1), the LAN timing check (item 6), the strict balance gate (item 3) and most of smarter generals (item 8) | [29 · How battles play](29-restart-plan.md#how-battles-play-eight-changes-in-brief) |
| 34 | **Ideas not taken up** | Supply lines, faction signature rules, learning replays and named commanders were proposed and not approved | **Decided 2026-10-30: not taken up.** Nothing to build |
| 35 | **Morale** | Regiments hold until they are cut down to a breaking point below half strength (holding until bloodied). **Built 2026-10-31** | [29 · Holding until bloodied](29-restart-plan.md#holding-until-bloodied-in-brief) |
| 36 | **Faction rebalance** | Fair economies, the Clans gathering about 20% faster, and the Brood a swarm of cheap, weak soldiers. **Built 2026-10-30 to 2026-10-31**; the Clans ended at `gather_percent: 125` once the passes after frontage were measured | [29 · Faction rebalance](29-restart-plan.md#faction-rebalance-in-brief) |
| 37 | **Dynamic bridges and the water engine** | Drawn timber bridges with curves, widths and upgrades, curved walls, and a water engine whose debris strikes and jams bridges. **Built to water engine stage 4e, 2026-11-01** (curved walls and bent bridges for computer players, 2026-11-28, #442). Stage 5 (computer players use the river) and dams (stage 6) are built too (`gc_sim/src/rivers/dams.rs`, `gc_ai` steward `riverwork.rs` and `damwork.rs`) | [29 · Dynamic bridges](29-restart-plan.md#dynamic-bridges-in-brief), [39](39-water-engine.md) |

## Smaller questions for later
- Should allied players share supply or resources by default in team games?
- Should Field Battle have a campaign-lite "ladder" among friends (persistent army veterancy across battles)? *Recommended: fold it into the campaign; a Short campaign with only Field Battles covers it ([19](19-campaign.md#open-questions)).*
- Is there appetite for a fifth faction before naval play, or naval first?
- Friendly-fire for all ranged units in Field Battle (more Shogun, less forgiving)?
- Should an AI remember a human's habits across matches (a small local profile per player name)? See [18 · AI](18-ai.md#open-questions) for this and two other AI questions.
