# 47 · The Reach Lives: finishing M4

Mario's ask (2026-12-02, 2:22 pm NZDT): "Complete living world M4 comprehensively", with the order and staging left to Claude ("As you see fit"). This document is the plan for everything milestone M4 of [13 · Roadmap](13-roadmap.md#m4--the-reach-lives) still lacks, checked against `main` after #470 and against the gap list kept in the project files (`plans/roadmap-gaps.md`, refreshed 2026-12-02).

It covers the open M4 rows: creep camps, hero items, the relations ledger, playable hamlets, mercenaries and mercenary companies, the parley panel and the Envoy, frontier sites and first contact, Titan Events, neutral Shrines, the post-game screen and "Restage this battle", the Codex, unit voices and faction themes, the two launch maps, and the water engine's last stages. Concord's Foreclose (an M5 power) is built here too, because it only waits on creep camps.

Not in this plan: the movement overhaul's stage 5 and the Brood line footprints (the movement thread's), the tutorial, hints and primers (built, #451), and the newcomer test in M4's exit (it needs people).

## Ground rules for every stage

- **One sim thread for M4.** Sim changes are bundled into six PRs (stages 1, 2a, 2b, 3, 4 and 8; stage 2 was split in two, see below), each taking one rules-version turn (`sim-next`, `scripts/rules-bump.py`) and re-blessing the golden replays once.
- **No faction stat changes.** Existing units, buildings and powers keep their numbers. New systems get their own numbers, measured with headless tests and the balance tournament. If a new system moves a faction pair's Conquest result by more than 5 points, the new system's numbers change, not the faction's.
- **Every PR:** `scripts/pre-pr-check.sh --quick`, `/simplify` and `/code-review` on Opus, guides and docs updated in the same PR, its stress scenario added and run, and computer players using the feature before it counts as done.
- **Conquest only,** unless a stage says otherwise. Field Battles keep their clean field.
- **Helpers:** Sonnet 5.5 writes UI, render and tool work behind the sim API (parley panel, post-game screen, Codex pages, models); Haiku 5.5 does docs, tests and bench runs. The lead reviews every helper diff and keeps the sim, netcode and replay logic.

## Two choices made up front

Both were checked on Opus before building (see the end of this document).

1. **World parties use the free party slots.** Matches hold at most six players, and the sim has room for eight parties (`MAX_PARTIES`). Party 6 is the **Titan-spawn** (creeps) and party 7 the **Grubfolk** (hamlet garrisons and mercenary companies between contracts), so hook 8 (widening past eight parties, [18](18-ai.md#engine-hooks)) is not needed for M4. Because one party can't hold sixteen hamlets' different moods:
   - each world regiment carries a **band** (its hamlet, camp or company in the ledger), and the sim keeps, for each band, the mask of players it is hostile to; `hostile()` reads that mask for a world regiment. Creep bands are hostile to every player; parties 6 and 7 never fight each other.
   - Hiring a company and Foreclosing a camp **move ownership** of its regiments to the employer for the contract (re-slotted in the combat grid, out of any brigade, orders cleared, supply counted) and back at the end, at the start of a tick. Nothing moves ownership today, so stage 1 builds it.
   - **Victory, the Heart and AI views count players only:** every mask in `verdict.rs` is cut to the lobby's players, a hamlet hall is not a main building, and computer players' rival and threat views leave world parties out, with their own view of camps and hamlets. Creeps and hamlets get neutral colours on the field and minimap.
2. **Hollow Lung and Marrowfen are made as named grown maps**, not hand-drawn ones: presets of the Living Land generator ([27](27-living-land.md)) that steer it to each map's idea (a central bowl ringed by Shrines; Marrow-rich bog lowlands). They join the lobby's Land list beside Random, Plains, Mixed and Wild. Hand-drawn maps would be the only ones in the lobby that never change, and the grown maps already pass the fairness checks.

## Stage 1 · World parties, creep camps and hero items (sim PR 1)

The world-party plumbing of choice 1 (bands, ownership moves, players-only victory and AI views), creeps, items and Foreclose. Every map change of the plan lands here too, so the maps and the golden replays change once: grown Conquest maps gain Towns and a Bazaar, 4 to 8 frontier slots, 3 or more Bloodseep sites (unbuildable from the start) and the Old Mouth on Large maps, all checked by `gc_mapcheck`.

### Creep camps

- **Creeps** are party 6 regiments with four new unit types in `data/units.ron`: **Gutworms** (seeps and bogs, burrow until an enemy is close, weak), **Bile Toads** (fords and bogs, slow, spit at range), **Marrow Golems** (Marrow veins, heavy and slow, drop 40 Marrow each on death) and **Rib Harpies** (ridges, fast light skirmishers). Harpies don't fly: the sim has no air layer, and adding one is not worth it for one creep.
- **The Old Mouth:** one boss on Large Conquest maps, in the map's deepest lair. Huge, slow, a single model with many hit points; drops a good item and shows the whole map to its killer's side for 20 seconds.
- **Camps** are a few creep regiments at a camp site, in three sizes (small, medium, large), placed by the map from the sites that exist today ("The lair", "The old fort", camps by contested Marrow veins), and guarding what the map put near them.
- **Rules, not a mind:** a camp sleeps at its post. It wakes when an enemy regiment comes within its **aggro radius** (12 tiles by day, 6 at night), fights, chases up to its **leash** (32 tiles from the post, past any bow's reach), then walks home and heals to full over 20 seconds. Woken creeps call the rest of their camp. Creeps never go hunting and never leave their leash. Archers and towers never shoot a camp that isn't fighting, so an army passing outside the aggro radius leaves it asleep; an order to attack it does wake it. No camp stands within 40 tiles (its leash and a margin) of any start, so creeps never raid a base.
- **No free kills:** a creep walking home that is hurt by an enemy inside the leash turns and fights again; towers never shoot creeps, and nothing can be built within 16 tiles (aggro plus 4) of a camp not yet cleared.
- **Rewards:** killing creeps gives hero experience through the existing rule (deaths near a hero), a camp's loot when its last creep falls (Grub, Marrow and a chance of an item, by camp size), and (once the ledger lands in stage 2) a memory with any hamlet within 30 tiles ("Killed creeps near our home"). Camps don't come back.

### Hero items

- *Built (stage 1):* 12 passive items in three tiers of four, a fixed rules table in `gc_sim::items` (like abilities, they are rules, not data): hit points, melee damage, missile damage, or hit points mended a second. A medium camp drops a tier-1 item, a large camp tier 2, the Old Mouth tier 3. Single-use items and auras are left for the stage 2 markets.
- **Three slots a hero;** auras of the same item don't stack. An item dropped by a camp lies on the ground at the camp's first creep's home; the nearest standing hero within 10 tiles with a free slot takes it (wide enough to reach it past its own army standing on the post), whoever's it is, so a prize can be raced for. A full hero leaves it. A fallen hero keeps its items and has them again when revived. Items of a hero whose player is put out, or of a hired hero who leaves, drop on the ground. Hired heroes and Foreclosed creeps count in the experience split but not against a player's hero limit.
- Items come from camps in this stage and from Town and Bazaar markets in stage 2.

### Foreclose (Concord, M5)

The Tithe contract already listed in [03](03-factions.md) (60 Tithe, tier 2, 120 s cooldown): cast on a creep camp, its creeps serve the Concord for 120 seconds as a regiment the Concord commands, then go home to their post at full strength (and the camp is still there to be cleared later).

### Real use

- **Armies passing a camp.** Trails already avoid lairs (`grown/trails.rs`); the map keeps every camp at least its aggro radius plus 4 tiles off the trails and passes it doesn't guard, so a column of march on a trail never wakes one by accident. A stress scenario walks a six-regiment army past a camp on the nearest trail and checks no creep wakes.
- **Clearing.** A tier-1 force (three regiments and a hero) clears a small camp and loses at most a fifth of its men; a medium camp needs four or five regiments; a large camp or the Old Mouth needs a tier-2 army. Measured in a headless test for each faction.
- **Pulling and leash.** Creeps that chase to the leash and turn home take no free hits from the rule itself (they walk home in order, at their own pace), but a player can pull a camp into a prepared line on purpose. A stress scenario pulls a camp to its leash and back three times and checks the creeps end at their post at full health.
- **Ford and bog camps.** Bile Toads and Gutworms live in water; the wading rules (slow, extra blows on waders) already apply to them, so fighting them in the ford is harder, and baiting them out onto dry ground is the play.
- **Fights that spill.** Two players fighting by a camp wake it; it attacks whoever is nearest, so a battle fought on a lair's doorstep turns three-sided. Creeps share no side, so they never help either player.

### Computer players

Veteran and up send their hero and a small army to clear the nearest camp it can beat (by the same estimator the Marshal uses for fights) once its base is safe and before tier 2; General and Warlord take the Old Mouth with a tier-2 army. Every level picks up items. The Concord casts Foreclose on a camp near an enemy army or base.

## Stage 2 · Playable hamlets (sim PRs 2 and 3)

*As built (stage 2a, 2026-12-02):* stage 2 is two PRs. **2a** has the ledger, hamlets as places with garrisons and stores, the market, gifts, sacking, ruin and rebuilding, the parley panel, the Envoy's trading and gifts and the raiding party, Towns and a Bazaar on Medium and Large grown maps, and the bands (choice 1's per-hamlet hostility, which stage 1 did not need). **2b** has mercenaries, rumours and the Town and Bazaar item shops. Choices made in 2a, checked on Opus (build plan in the project files, `plans/m4-stage2-build.md`):

- **No hall building and no palisade.** A raid is a **sack**: with no unbroken garrison within its leash, a fighting regiment of a player the hamlet is Hostile to holds the green (within 6 tiles of its middle, none of that player's enemies within 10) for 20 seconds. A hall would have been the first building outside every faction, with new art, and its footprint would have blocked the hamlet's own green. Palisades are left for later; a Town's and the Bazaar's heavier garrison does their job.
- **Three relations between regiments:** they *fight* (party hostility, then the band's foes for a garrison), they are *allied* (teammates; a garrison is no player's ally, so heals and morale never count it), or neither: a Neutral garrison and a player's army make way for each other like friends and never fight.
- **No stray-arrow rule.** The sim has no friendly fire, so a fight beside a Neutral hamlet never touches it. An Attack order, a charge or a targeted ability on a garrison is what makes its hamlet Hostile.
- **The deeds table is a rules table** in `gc_sim::relations`, like the item and ability tables, not `data/relations.ron`. Every hamlet starts at liking +10 and trust 50 for every player (faction leanings later).
- A garrison killed with no sack is raised again after 3 minutes with none of the hamlet's enemies near. A sacked hamlet closes to caravan trade and to Hire Militia until it rebuilds. The Concord's caravans pay at any standing hamlet whatever its stance (their trade is the economy's, unchanged in 2a); Barter at the hamlet itself needs it met and not Hostile. One held-hamlet rule (no unbroken regiment the player fights, other than a garrison, within 10 tiles) serves trade, sacking and Hire Militia. One Attack order given to many regiments is one attack on the hamlet.

*As built (stage 2b, 2026-12-03):* what 2b changes or adds to the plan above (build plan in `plans/m4-stage2b-build.md`, "After the Opus check"):

- **Presence.** A hire, a rumour or an item needs one of the buyer's own unbroken regiments within 8 tiles of the hamlet's middle. For an item, a hero with a free slot must be within 8 tiles. A hamlet that is Wary or Hostile to the buyer sells none of it.
- **The Reeve** is a lone champion for 5 minutes. It is not a hero: no items, abilities or experience, and it does not count against the hero limit. It is paid once.
- **Upkeep.** A hire pays the fee and the first minute's upkeep at once. Upkeep then falls due each minute. An unpaid minute brings an overdue warning, and the next payment owes that minute too. A minute later, if both are not paid, the regiment leaves as soon as it is out of a fight. A Friendly hamlet's 10% off holds for the whole contract. Leaving is a departure, not a death: no corpses and no Tithe. Dismiss is refused in a fight.
- **Supply.** Hired units have no roster entry, so the hamlets' rules table gives each kind its supply (Militia 3, Slingers 4, the Reeve 2, Tamers 6) and the supply count adds it. A hire over the cap is refused.
- **Prices.** The fee is half a reference price, and the upkeep a fifth of it a minute. The references are the tier-1 spears (110 Grub) and archers (128 Grub), and the tier-3 monsters (260 Grub and 150 Marrow) for the Tamers. So Militia costs 55 Grub and then 22 a minute (77 at once), Slingers 64 and 26 a minute (90 at once), Tamers 130 Grub and 75 Marrow and then 52 Grub and 30 Marrow a minute, and the Reeve 300 Grub and 50 Marrow, once.
- **Pools** are emptied by a sack and do not refill while the hamlet is ruined. The Concord's Hire Militia does not draw on them.
- **Rumours** are fog watch posts, so the dark does not hide them. Enemy buildings in the circle are marked seen.
- **Shops.** A Town offers two items (tiers 1 and 2), the Bazaar four (tiers 1 to 3). A shop restocks every 5 minutes, and a sold slot stays empty until then. Tier 1 costs 150 Grub, tier 2 300 Grub, and tier 3 500 Grub and 100 Marrow. Friendly hamlets charge 10% less for all of it.
- **The AI.** The Envoy hires when its army is behind an enemy's, up to four at once, taking the best of Tamers, Slingers and Militia that its market offers and it can pay for. When no enemy building is found by 4:00, it buys a rumour of the nearest start that is not its own, up to three times. A Steward hero passing a Town's or the Bazaar's shop buys the dearest item it can pay for with Grub to spare.

### The ledger (engine hook 7, first half)

Nothing reads the ledger until hamlets are parties, so it comes with them.

- A party table: kind (Player, Titan-spawn, Grubfolk hamlet, Company), kin group, starting attitude.
- For each ordered pair of parties, **liking** (−100 to +100) and **trust** (0 to 100), made of **memories** that fade. A fixed pool of 512 memories, the faintest forgotten first; one memory per kind of event per pair, repeats add up to a cap.
- The event table lives in `data/relations.ron`, with the first-pass values of [18 · Relations](18-ai.md#memories-and-time).
- **Stance** for rule-driven parties follows liking (Friendly at +30, Neutral at 0, Wary below 0, Hostile at −30, with a 5-point gap so it doesn't flicker). Hamlets each count as their own party in the ledger (up to 16), on Grubfolk party 7 with a band each (choice 1); their stance to each player sets their band's hostility mask.
- Players' stances to each other stay the lobby's teams. Hashed, updated on events and once a second for fading.

### Hamlets as places

- Each hamlet becomes a **Grubfolk party** in the ledger, with a **hall** (a neutral building with hit points), a **palisade** for Towns and the Bazaar, a **store** (Grub and Marrow, by size) and a **garrison** (a militia regiment of party 7 that stands on its green: light for a Village, medium for a Town, heavy for the Bazaar).
- Grown maps place **Towns** and one **Bazaar** besides their Villages (from stage 1's map change): on Medium and Large Conquest maps about one Town per two players and one Bazaar near the middle.
- **First contact:** a hamlet is Unknown to a player until one of its units sees it; the first sighting pings the minimap and is a ledger event.

### The market

- Swap **Grub for Marrow** or back, in lots of 100 Grub, at the hamlet's price: buying Marrow costs 4 Grub a Marrow at a Village, 3.6 at a Town and 3.2 at the Bazaar; selling Marrow pays 70% of that hamlet's buying price, so carrying Marrow from the Bazaar to a Village loses Grub. Wary hamlets charge 25% more to buy; Friendly ones 10% less. The modifiers never improve what selling pays.
- **Moving prices:** every trade moves that hamlet's price 5% against the side that traded (buying Marrow makes Marrow dearer); the price drifts back by 1% every 10 seconds. Each hamlet has one price for everyone, so a rival buying Marrow there makes it dearer for you too.
- **Trading** is done by a worker or a Caravan standing at the hamlet (the Concord's caravan trade stays as it is), so markets are a reason to hold ground, and a trade is a ledger memory ("Traded with us", +2).
- Towns and the Bazaar sell **items** (stage 1's list): two at a Town, four at the Bazaar, restocked every 5 minutes, bought by a hero standing at the hamlet.

### Rumours

Pay 60 Grub at a hamlet that is Neutral or better to reveal a circle of 24 tiles you choose within 64 tiles of the hamlet, for 30 seconds. The Bazaar's rumours can point anywhere on the map. Each player can buy one rumour every 90 seconds.

### Mercenaries for every faction

- Hire from a hamlet that is Neutral or better, with a unit at it: a **Village** hires out **Grubfolk Militia** (spears); a **Town** also **Grubfolk Slingers** and a **hero-for-a-while** (a Grubfolk Reeve, level 3, for 5 minutes); the **Bazaar** also an **exotic**: **Titan-spawn Tamers**, a team driving a tamed Marrow Golem.
- A hire costs a **fee** plus **upkeep** each minute (a Hire contract, [18](18-ai.md#deals-and-contracts)); stop paying and the regiment leaves after a minute's warning. Mercenaries take supply like your own troops.
- Each hamlet has a **pool** (Village 2 regiments, Town 3, Bazaar 4) that refills one every 3 minutes; a hamlet hires out nothing while an enemy of yours holds it (the rule Hire Militia uses now).
- The Concord's **Hire Militia** power stays as it is: its own cheaper, Tithe-paid way to hire at any hamlet.

### Raiding, ruin and rebuilding

- **Attacking** a hamlet's garrison or hall makes it Hostile to you, and every other hamlet Wary of you for about ten minutes (the ledger's kin rule). A Hostile hamlet's garrison shoots and fights your units within 12 tiles and won't trade.
- **Raiding:** bring down the hall (and, for a Town or the Bazaar, a palisade gap first) and you take its store (Village about 400 Grub and 100 Marrow, Town 700 and 180, Bazaar 1,200 and 300). The hamlet burns (the fire rules, [32](32-changing-land.md)) and stands ruined for 5 minutes, then rebuilds, Hostile to the raider, with an empty store that refills slowly (to full over 10 minutes), so raiding the same hamlet again soon pays little. Raid memories fade over 30 minutes, much slower than trade memories. A razed Bazaar never rebuilds.
- **Hostile Takeover** (the Concord's Magnate, [17](17-unit-rosters.md)) is left for later; its hero ability list doesn't include it today.

### The parley panel

Select a hamlet's hall or garrison and the panel opens beside the command card ([08 · Parley](08-ui-ux.md#parley-m4)): stance, liking and trust as bars with the top two reasons from the ledger ("You traded with us", "You burned Millbrook"), the current price, and at most four actions on the grid keys (Trade, Hire, Rumours, Gift). Each action shows its likely answer before you commit. No pop-up and no pause.

### Real use

- **Hamlets in the way of armies.** A hamlet's green, cottages and palisade are footprints on the walking grid. The palisade has two gates at least 8 tiles wide (a regiment in column passes; the clearance check covers them), open to everyone (the walking grid can't keep a gate shut to some sides and open to others), so an army can march through a Town in column; a Hostile Town's garrison fights whoever comes in. Villages have no palisade.
- **Caravans and workers at the market.** Traders stand at the hall's door ring; up to six at once, others queue on the green as at a Counting House.
- **Raids of each size.** One regiment can kill a Village garrison but not a Town's; a Town needs about three regiments and a gap in the palisade; the Bazaar needs a tier-2 army. Stress scenario `hamlet-raid`: three regiments raid a Village and a Town, checking the loot, the fire, the ruin timer and the rebuild.
- **Fighting near a hamlet.** A fight between two players beside a Neutral hamlet doesn't wake its garrison, and nothing in it can hurt the garrison (no friendly fire). *(2a: no palisade, so no gates; an army of any size marches through the green in line or column, making way round the garrison as round a friendly regiment.)*
- **With fire.** A burning hamlet lights dry woods next to it, as burning buildings do now.

### Computer players

The Envoy wakes up ([18 · Envoy](18-ai.md#envoy-relations-and-deals)): it trades at the nearest safe market when it lacks Marrow for what it wants to build and has Grub to spare; hires mercenaries when its army is behind and it has the Grub; gives a gift to a market it uses that has turned Wary (stage 2a; hiring is stage 2b, done 2026-12-03); and raids a hamlet only if its personality's aggression or opportunism is high and no rival is near enough to punish it. Every choice is a command, and the panel shows the same answer it gets.

## Stage 3 · Companies and the frontier (sim PR 3)

### Mercenary companies

*Built in stage 3b. The plan is below; what was built, and where it differs, comes after it.*

- Two or three **companies** on each Medium or Large Conquest map, each with a captain (a hero-like regiment), a personality (honour, greed, vengefulness from [18](18-ai.md#personalities-and-faction-doctrine)), a roster of two to four regiments and a price: a **Grubfolk free company** (spears and slings), **Titan-spawn tamers** (a Golem and Toads) and **disgraced ronin** (swords and bows). They camp at a "company camp" site or at a hamlet, and wander between hamlets every few minutes.
- **Hiring** is a Hire contract: a fee, then upkeep each minute, for 5 minutes or until cancelled. While it runs the company is **Serving**: the employer commands its regiments (the command test becomes "you own it, or you hold a contract over it", engine hook 2).
- **Changing sides is never mid-fight:** a company changes employer only when none of its regiments is fighting or within 10 tiles of its new enemy, and the move happens whole at the start of a tick.
- **Breaking and desertion:** stop paying and the company stops obeying, then walks away. A company with low honour and low trust in you may switch sides to a rival who offers enough more; that is a decision by its small mind, so it always arrives as a visible command and a news line. A cheated company tells every other company (kin), and they all want more from you.
- **Small minds:** a Sovereign (stay paid, stay alive) and an Envoy (whom to offer itself to, when to raise the price, when to leave); while Serving, its regiments take the employer's orders.

*As built (stage 3b):*

- **Where they stand.** None on a Small map, two on a Medium map and three on a Large one. The first camps at the map's company camp, and the rest stand 16 tiles off a hamlet's middle (clear of its trade and its fights): towns first, then bazaars, then villages. The match seed gives each company one kind, shuffled, and an honour from 20 to 80.
- **Kinds and prices.** Grubfolk Free Company: a Reeve captain, two Militia and two Slingers; 230 Grub fee, then 92 Grub a minute; supply 12. Titan-spawn Tamers: a Reeve, a Marrow Golem and two Bile Toads; 240 Grub and 75 Marrow fee, then 96 Grub and 30 Marrow a minute; supply 11. Ronin Company: a Reeve, two Ronin Blades and Ronin Bows, who look like the Clans' Katana Samurai and Yumi Ashigaru; 240 Grub fee, then 96 Grub a minute; supply 13. The hire pays the fee and the first minute.
- **Hiring.** One of your unbroken regiments must stand within 8 tiles of one of the company's regiments, and the company must be free, not fighting, and at least Neutral to you. Supply and coin are checked too, and each refusal gives its reason.
- **Term and upkeep.** A term is 5 minutes, and upkeep falls due each minute. Unpaid once, the contract is overdue and you are told; the next payment then owes both minutes. Unpaid twice, the company walks away, which is a cheat. It turns Hostile to you, and its kin hear of it and charge you 25% more for a long while. Dismissing a company, or a term running out, is no cheat, but a minute still owed is paid then, and if it can't be, that is a cheat too.
- **Outbidding.** A rival present, as for a hire, can offer 150% of the fee plus the first minute. The company takes the offer when its trust in its employer plus its honour is under 100; otherwise it refuses as loyal. It changes sides only out of a fight. First it goes back to the Grubfolk, once none of its regiments is fighting. Then it walks to the rival's nearest regiment and is theirs once no enemy of theirs is within 10 tiles and they can still pay. The offer lapses after 60 seconds.
- **Trust.** Each company keeps its own ledger, starting at 50. Each upkeep paid on time adds 3, and late payment costs trust. A broken contract costs more. Attacking a free company makes it Hostile to the attacker and the other companies Wary.
- **Wandering.** A free company walks to the next standing hamlet, in hamlet order, every 4 minutes (not while it is fighting), and camps 16 tiles off its middle.
- **Never mid-fight.** A company goes back to the Grubfolk, or changes employer, only when none of its regiments is fighting. A company leaving its employer takes no more orders from them and drops the ones queued, so its fight ends and it can go. A player put out of the match loses its companies at once.
- **Minds.** These choices are plain rules of the simulation, made once a second. They are simpler than the Sovereign and Envoy minds planned above.

### Frontier sites and first contact (campaign C-0)

- Grown Conquest maps have **4 to 8 frontier slots** and **3 or more Bloodseep sites** from stage 1's map change, equally far from every start (checked by `gc_mapcheck`). The match seed fills each slot from [19 · Frontier sites](19-campaign.md#frontier-sites): ruined waystation (cache of 150 Grub and 40 Marrow), lost caravan (rescue it or rob it; gone in 2 minutes), hermit's hollow (50 Grub: next Tremor's place, shown a minute before its beacon), Titan scar (reveals the land round it for the match), company camp, relic barrow (a good item, behind a strong camp).
- **First sight** of any site, hamlet or company pings the minimap, raises an edge alert and is a ledger event.

*As built (2026-12-03, sim PR A):* the ruined waystation, the lost caravan, the Titan scar and the relic barrow are in the sim. The company camp came with stage 3b, as the first company's camp. Hermit's hollow came with stage 4 and waits for its Tremors, as described below.

- **Slots.** Grown Conquest maps already place one slot per start (4 on Medium, 6 on Large; a Small two-player map has one per start). The match seed shuffles the four kinds and fills each slot in turn, so a Medium map has one of each kind. There are at most 8 sites.
- **Ruined waystation.** The first regiment within 4 tiles takes the cache: 150 Grub and 40 Marrow. Any regiment counts, a worker too. Once only.
- **Lost caravan.** A Grubfolk Caravan regiment that never routs, beset by a creep camp of 2 regiments 5 tiles away. Killing the camp's creeps rescues it: 120 Grub to the rescuer, and every hamlet likes them more (ledger deed "Rescued", +15 liking). Robbing it is the order `Command::Rob { site }` (replay tag 69, net tag 67). It needs a standing regiment of yours within 8 tiles of the caravan, and it pays 300 Grub and 60 Marrow. Every hamlet likes you less (deed "Robbed", -20 liking, slow to fade). The caravan leaves 2 minutes after anyone first sees it if nobody rescued or robbed it.
- **Titan scar.** The first regiment within 4 tiles claims it for its side for the whole match. That side then sees round it (a vision post, radius 20), even after the regiment leaves.
- **Relic barrow.** A strong creep camp (the lair camp's creeps) stands on it. The prize is always a tier-3 item.
- **Feedback.** `Event::FirstSight` fires when a player's regiment first comes within the hamlets' meeting distance (MEET_TILES) of a site. The UI shows a green "S" alert and a news line, and the site stays on the ground and the minimap from then on.

### Real use

- Wandering companies keep to trails at a walk, in column, and step aside for armies on the trail like any friendly-to-all column; a company's camp is not on a trail.
- A hired company in a player's army moves and fights through the same orders as the player's own regiments, including group orders and brigades ([42](42-armies-that-march.md)).
- A turned company never changes sides in the middle of a fight. It waits until none of its regiments is fighting.
- Armies that pass a free company leave it be, unless they attack it.
- Stress scenario `company-turns`: a low-honour company Serving player 1 is outbid by player 2 in mid-battle and changes sides without leaving a regiment in two armies.
- Stress scenario `frontier`: each site kind on a grown Medium map, and two General computer players who find sites and take a cache or scar.

### Computer players

*As built (2026-12-03):* the scouts visit unseen frontier sites once they have seen the enemy starts. The Steward sends one free worker at a time to a seen, untaken waystation or Titan scar within 80 tiles of home, when no enemy army is within 20 tiles of it. The Steward robs a caravan that one of its regiments stands by when most hamlets it has met are Wary of it or worse (or it has met none). Otherwise its army clears the caravan's creeps like any camp, which rescues it.

*As built (companies, stage 3b):* the Steward hires the nearest free company within 150 tiles of home that isn't wary of it, has no enemy army by it and that it can pay for (what Grub it lacks it must earn within 90 seconds), when its army is behind an enemy's, when it is still short of an army after 5 minutes, or with 900 Grub banked, and no company serves it; it saves for the hire before its army trains, and other buildings than housing wait. It sends one worker to its camp, who waits there for the coin and the company, and meanwhile the Envoy hires no hamlet mercenaries. It hires with the first minute's upkeep after the hire banked too, gives up after 150 seconds and then wants none for 2 minutes. It keeps each upkeep back from 20 seconds before it falls due (ahead of anything else) and, if still short as it falls due, dismisses the company rather than let it go unpaid and wants none for 4 minutes, and it outbids an enemy's company that its regiments stand by when it can pay the offer.

The Pilgrim, not the Envoy, buys the hermit's secret when Tremors are on (stage 4). The Envoy never breaks a contract on purpose below Warlord, and the Warlord does only when it is winning anyway.

## Stage 4 · Titan Events and Shrines (sim PR 4)

*As built (2026-12-03, sim PR 4):* Titan Events, Shrines, Gut Fog and the hermit's hollow are in the simulation. The lobby's Titan Events switch is on by default, and off means no Tremor, Bloodseep, Marrow Bloom, Heartbeat or hermit. Where it differs from the plan below:

- **Tremors** open the Bloodseep sites in Tremor order: the site furthest, on average, from every start first, ties drawn from the match seed, at most 8 sites. The ground is cleared by walking idle regiments off the site 5 s before it opens (within 3 tiles; regiments fighting, routing or working are left alone). Sites are unbuildable all match.
- **Times** are scaled by the tempo's build percent. Swift gives 9:00, 18:00 and 27:00 for the Tremors, Epic 14:24, 28:48 and 43:12. The Marrow Bloom starts at minute 15 (scaled) and then comes every 4 to 7 minutes (drawn). The Heartbeat comes every 10 minutes (scaled) and lasts 30 s, healing creeps as well as regiments.
- **Gut Fog** is Off (default), Light (2 banks) or Heavy (4 banks), each bank reaching 16 tiles from its middle. Banks start on low ground and drift to another point every 180 to 300 s (drawn) at half a tile a second. Sight into, out of or within a bank is half as far, and only where fog of war or cover is on. Fog never changes movement. There are no detector units yet.
- **Heavy fog and the Marshal:** in heavy Gut Fog, with fog of war on, the Marshal doesn't start an attack on a target inside a bank unless its personality's ambush liking is 50 or more of 100, the attack is a timing push, or its army is at its fullest. The rest wait for the bank to drift off.
- **Shrines** are taken by standing regiments within 5 tiles in 20 s. Any regiment counts, workers too, so one regiment is as good as ten. A hostile regiment within 5 tiles contests the taking, which stands still. A held Shrine is seen round for 24 tiles, as from a watch post. Its holder's regiments within 12 tiles regain morale 1.5 points a second faster (half the usual recovery), and it pays Clans Honor as an Ancestor Shrine does.
- **The hermit's hollow** is a frontier site, drawn among the kinds only with Titan Events on. A standing regiment within 4 tiles of it, while a Tremor is still to come, pays 50 Grub (if the player has it) and learns where that Tremor opens. The site shows 60 s before that Tremor's beacon, once per Tremor per player.

### Titan Events ([04](04-economy.md#titan-events-the-living-world))

- **Tremor** at minutes 12, 24 and 36: a beacon marks a Bloodseep site 60 s before a **Bloodseep** opens there (a Grub seep at double rate holding 5,000). The site is picked from the match seed among the unused sites furthest, on average, from every start, so it is always contested. Bloodseep sites are unbuildable from the start of the match.
- **Marrow Bloom**, randomly after minute 15: a creep-guarded vein refills to full, with a news line for players who can see it.
- **Heartbeat** every 10 minutes: for 30 seconds regiments within 16 tiles of the Titan's Heart heal 1 hit point a soldier a second and gain 2 points of morale a second.
- **Gut Fog**, a map setting (off, light, heavy): banks of fog drift over low ground every few minutes and shrink sight ranges inside them to half.
- **Lobby switch:** Titan Events on (default) or off. Gut Fog has its own setting. All events are seeded by the match seed, so lockstep and replays hold.

### Neutral Shrines

- A map's Shrines ("The standing stones" on grown maps; the Hollow Lung's rim) are captured by standing regiments within 5 tiles of one for 20 seconds. A hostile regiment within 5 tiles contests the taking, which stands still. A captured Shrine's holder sees 24 tiles round it as from a watch post, its regiments within 12 tiles regain morale 1.5 points a second faster (half the usual recovery), and it pays the Clans Honor as an Ancestor Shrine does.
- Shrines can be retaken the same way, from the holder.

### Real use

- **A Bloodseep opening under an army:** idle regiments within 3 tiles of the site are walked just off it 5 s before it opens (regiments fighting, routing or working are left alone), and workers can gather from it at once. Stress scenario `titan` (a grown Medium map at Swift tempo): a Shrine is taken, held against a rival and retaken; the hermit is paid; the first Tremor's beacon shows a minute before it and an idle regiment on the site steps off; heavy Gut Fog's 4 banks drift; Titan Events off gives none of it; then two General computer players play 13 minutes, taking Shrines, buying the hermit's word and gathering from the open Bloodseep.
- **Fog in battle:** Gut Fog only changes sight, and only where fog of war or cover is on; it never changes movement; ambush rules read the shrunken sight, so fog makes the lowland ambushes of [20](20-ambushes.md) stronger, which is the point.
- **Shrine capture by a big army:** capture counts regiments, not soldiers, so a single regiment is as good as ten, and a contested Shrine doesn't flip.

### Computer players

*As built (2026-12-03, sim PR 4):* the Marshal takes a Tremor beacon, or the site a hermit told it of, as an objective: it goes to hold the Bloodseep once its army is gathered and ready (or strong enough), and an army already attacking turns to it when the Bloodseep is nearer than its target. The Steward expands at once to an open Bloodseep with Grub left, with no hall of its own by it and no enemy within 20 tiles, and weighs a Bloodseep as five seeps for expansion sites. The Pilgrim (Veteran and up) lends one waiting regiment to take the nearest unheld or rival-held Shrine within 90 tiles of the rally point, when no rival is seen within 20 tiles of it, retakes Shrines it loses, and buys the hermit's word when it can pay. In heavy Gut Fog the Marshal waits as described above. There are no detector units yet.

The plan's other fog idea, that a mind seeks fog out as an ambusher, is only part-built: the ambush liking above lets a personality attack into a bank, and nothing else about fog is done yet.

## Stage 5 · After the battle (no sim change)

- **Post-game screen:** the winner, graphs over time (income, army value, supply), a list of the biggest battles (by soldiers killed, found by grouping deaths close in time and place) with **Watch** (open the replay at that moment) and **Restage**, the most deadly regiment, and one funny stat. The numbers are sampled from the sim's public views every 10 seconds during the match (`gc_match`), so the sim is untouched.
- **Restage this battle:** from a Conquest match's battle list, replay to the tick the battle began, copy the players' regiments that fought it (with their soldiers, veteran ranks, heroes and their items; creeps and hamlet garrisons left out), and start a battle on the same map at that spot with only those armies, through `MatchSetup` (hook 6, [18](18-ai.md#engine-hooks)). It runs with the Conquest unit table and heroes, on a field setup with no economy, because Field Battles use their own unit table. Players choose which side they take; computer players take the rest. If copying a hero's items needs a sim change, it rides in the next sim PR.
- Sonnet helper for the screen; the lead builds the restage copy.

*As built (2026-12-03, the screen):* `gc_ui::post_game` draws the screen from plain data (it knows nothing of `gc_match`): the headline (Victory, Defeat, or "<Side> wins" in a replay or with no local side) and match length, three graph tabs (Income, Army value, Supply) with a line per player, up to five battles each with a Watch button and, in a Conquest match, a Restage button under it, the deadliest regiment, and one more stat, with **Back to the field** and **Main menu**. `gc_game::post_game` builds that data from the `Chronicle`. The game owns one chronicle, made fresh for every world (`restart_match`: Conquest, Field Battle, replay, online) and fed in `Running::step`, the only place a world is ticked, so it sees every tick once, a replay's jump included. The screen opens by itself two seconds after `Battle::judge` reports the match decided, and when a replay reaches its end, once per world; `J` opens and closes it any time (listed in the Marshal's Scroll, the quick reference and Quick Start; the outcome and replay-end lines say "J: report"). Watch saves the recording, loads it as the menu's Watch does, and sets `Watching::jump_to` to `Battle::watch_from()`, with the camera on `Battle::centre`; in a replay it jumps ahead, or restarts the replay and jumps when the battle is behind the current tick. The sim stays untouched, and the screen does not pause an offline match behind it, as the Guide does not. Main menu opens the Esc menu, so the match can still be resumed.

*As built (stage 5, Restage, 2026-12-03):* Restage is built. `gc_match::restage` plays the match's recording back to the second between Watch's start and the battle's last death, at the moment when the most players who fought the battle were there and, of those, their regiments had the most soldiers near it (one long camp fight can be over before the enemy comes; restaging it used to say only one side was there). It copies every player's regiment that fought the battle, or stood within the battle's reach plus 12 tiles, as it stood: soldiers, frontage, veteran rank and, for a hero, its level and items. Workers, creeps and Grubfolk are left out. It then starts a fresh battle on the same Conquest map, with no buildings or economy, on the Conquest unit and hero tables. Each copy is set down by a `SpawnCopy { unit, position, facing, files, models, rank, level, items }` order in the fresh battle's first turn. It is a setup command, not a player order, and it makes a hero when `level` is above 0 (`SIM_VERSION` 118). This machine takes its own side if it fought there, or the first side; General computer players take the rest. The fresh battle is recorded like any battle, and its replay's header says it is restaged (replay `FORMAT` 70, with `SpawnCopy` as replay tag 73), so the replay is drawn on the Conquest map. The network `PROTOCOL` is 60, with `SpawnCopy` as net tag 71.

*Since 2026-12-26* the [war scroll](54-war-scroll.md) opens when a match is decided, in place of the report; the report is a button beside it, or `J`.

*Rules numbers and leftovers (stage 5):* the chronicle samples every 10 seconds (`SAMPLE_SECS`). A battle is a run of deaths within 24 tiles of a battle under way (`JOIN_TILES`); it ends after 30 seconds with no deaths (`QUIET_SECS`), and a battle with under 20 soldiers killed (`MIN_LOST`) is dropped. The screen lists up to five, biggest first. A volley's kills are credited to its shooter, and melee losses to the foe the regiment fought. The funny stat is the regiment that broke and ran most often, if that was at least twice; otherwise a fallback. Watch opens the replay 10 seconds before the battle's first death (`LEAD_IN_SECS`). Not done: choosing which side to take before a restage (a restage takes your own side), and Restage over the network, which is local only.

## Stage 6 · Codex and sound (no sim change)

- **Codex:** a **Mechanics** tab in the Guide with short entries for every M4 system (creeps, items, hamlets, the market, raiding, reputation, companies, Titan Events, Shrines) and the older ones the Guide doesn't explain (morale, charges, formations, fog, upkeep, tiers, prisoners), each with its real numbers from the sim's constants, and good-against and weak-against rows on every troop card from the class table.
- *As built (Codex, 2026-12-03):* the Guide's fourth tab, **Mechanics**, lists 22 entries (since 2026-12-25 also Who beats whom) (`gc_game::mechanics_data`): Tiers, Upkeep and supply, Fog of war, Formations and frontage, Charges, Morale, Prisoners, then the M4 systems, Creep camps, Hero items, Hamlets, The market, Mercenaries, Mercenary companies, Raiding and ruin, Reputation, Frontier sites, Titan Events, Shrines, Gut Fog, Post-game report and Restage. One list for every faction, so the faction buttons rest and the card has no Upgrades tab. The prose is written there but every number is read from the sim's own `pub const`s (or the hamlet, company and item tables), so it cannot drift; a rule whose number is private (the stance lines, the buy and sell spread) states none. Tier prices come from the rosters. Troop cards already had Strong against and Weak against rows, worked out from `data/guide/classes.ron`; a test now recomputes them for every regiment of every faction.
- *As built (sound, 2026-12-03):* each faction has six voice lines (two "selected", two "ordered", "under attack", "routing"; Ember from the male adventurer and ArcadeParty recordings, Brood from the creature clips, the Choir from the chant and bells, the Concord from the undead and ghost moans, no new sources). Only the player's own regiments speak, one line at a time, with cool-downs; "under attack" waits 15 s on screen and 5 s out of view, and never sounds for a regiment that charged. Four new beds (small and large distant clashes, rain on armour, Fen insects) are mixed by fight size, weather and land. The Brood, Choir and Concord have a calm and a battle loop each and the menu its own theme; a match plays the player's faction's. The Effects, Unit voices and Interface sliders now work, as one gain per bus in the mixer, so they also change sounds already playing.
- *As built (morale fix, 2026-12-03, SIM 119):* writing the Codex found that a Shrine's aura and the Heartbeat gave ten times the morale meant (their tenths were taken as whole points). They now give 1.5 and 2 points a second; every morale gain lands through one tenths path.
- **Unit voices:** acknowledgements when a regiment is selected and ordered, and barks for "under attack" and "routing", in each faction's voice, from CC0 or CC-BY recordings (credited), at most one voice line at a time; the voices volume setting applied, and the effects and interface volumes with it.
- **Battle-ambience layers:** the beds that are built get layers by fight size, weather and land (distant clashes, rain on armour, Fen insects), mixed by the existing adaptive music logic.
- **Faction themes:** a calm and a battle loop for the Brood, the Choir and the Concord (the Clans have theirs), and one neutral theme for the menus, made the same way as today's loops.

## Stage 7 · Launch maps (map generator, no sim change)

- **Hollow Lung** (2 to 4 players, Medium): a grown map steered to a great bowl in the middle, the Heart in it and four Shrines on its rim, the starts on the outer slope.
- **Marrowfen** (2 to 4 players, Medium): low, wet ground, few Grub seeps and many Marrow veins, bogs and fords, more Bile Toad camps. Built for the Choir and the Concord.
- Both are generator presets (choice 2 above) that pass `gc_mapcheck`'s fairness checks, with their own lobby entries. Hollow Lung's rim Shrines need stage 4 and Marrowfen's camps stage 1, so this stage lands after stage 4.

*As built (stage 7, 2026-12-03):* both are `gc_map::grown::Preset`s (`Standard`, `HollowLung`, `Marrowfen`), a field of `Grown` that old descriptions don't have (it defaults to `Standard`, so every existing map is made exactly as before). They are the last two entries of `gc_ui::lobby::CONQUEST_MAPS` (**Hollow Lung** is 10, **Marrowfen** 11; a replay stores the index, so they are only ever appended), for 2 to 4 players at every size (`CONQUEST_MAP_PLAYERS` 4, so Large offers four of its six starts), with a blurb under the name in the lobby (`LAUNCH_MAP_BLURBS`) and `--conquest hollow-lung|marrowfen`. `gc_game::conquest::make_map` makes them through `gc_map::grown::describe_conquest_preset` (same seed, same size, the Wilds size range, sixteen tries then the Classic map, as plain grown land does); the preset ignores the lobby's wildness. No sim change, no `SIM_VERSION`, replay or network bump.

- **Hollow Lung** (`grown/preset.rs`): gentle ground (Plains dials, almost no mountain country), then after the erosion a bowl is cut round the middle of the map's turned copy: a flat floor 2.4 tiles over the water out to 58% of the rim's radius (19% of the map's side: 85 tiles at Medium, 121 at Large), a smooth rise of 4.2 tiles to the rim, and a slope outside it down into the land over another 140% of the radius, so the starts (157 tiles out at Medium) stand on the outer slope. The rim has four wide gaps on the compass points, at the floor's own height, so the bowl drains and nobody climbs. No rain falls inside the rim (a new `dry` mask for the water layer), so the bowl holds no lake. The Heart's clearing is on the floor. The standard share's Shrine and the standing stones are left out, and two Shrines are put on the rim at its north-west and north-east (`rim_shrines`, the south's their turned copies), four in all, on the crest between the gaps, in a line between the corner starts and the Heart. *(Since 2026-12-25 the bowl is bent out of round. Since 2026-12-27 neither map has a turned copy: each corner of the rim gets a Shrine of its own, on the walk that comes out most even, see [27](27-living-land.md#conquest-land-that-is-never-a-copy-2026-12-27).)*
- **Marrowfen**: Plains dials with no mountains, little wood (0.3), more rivers (a river starts at 0.6% of the map draining through a tile, not 0.9%), the broad land sunk 0.7 tile toward the water, and more of the low ground fen (the moisture line for fen drops from 0.72 to 0.38, its height limit rises from 1.4 to 3 tiles over the water). Its share (`share_of`) keeps a start's base, natural expansion, hamlet, Shrine, Bloodseep site and frontier slot, and trades the two contested seeps and the one contested vein for one seep and five veins in three groups, each group with a camp of Bile Toads (the Marrow Golems camp is gone). At Medium it has 22 seeps and 26 veins (a normal grown map of the same seed 26 and 10), 10 toad camps (6), 80% fen land and 21% bog (15% and 7%), twice the ford tiles and ground 1.2 tiles over the water on average (2.05).
- **Checks.** `gc_mapcheck` gained one check, `wide_ways` (`gc_map::grown::preset::formation_width`): the widest formation that can march from the first start to every start, the Heart and every Shrine, over ground that wide (a tile counts if the square of `r` tiles round it is walkable), noted for every Conquest map and an error under 9 tiles across (`BIG_FORMATION_TILES`) on a preset map; both launch maps reach 17 (the most it tries) at 2, 3 and 4 players, Hollow Lung's Large map 11 at 3 and 4 players. The "nearest Shrine" fairness metric compares only the alike starts when the map has fewer Shrines than starts (Hollow Lung's four), as the Heart's does. A preset is also made again from the next seed when its finished land (trails and all) puts a site on a ford or cliff or fails the wide-formation check (`preset::playable`). `every_launch_map_passes_the_checker` (3 seeds of each at 320, 448 and 640; `SWEEP=N` for more) passes the fairness checks, and the standard grown maps are as before.
- **Stress scenario `launch_maps`** (8 s): both maps at Medium and Large, at two, three and four players. The Heart is in the middle, four Shrines stand on the rim at least 3 tiles over it (6.7 over the water, the Heart 2.4), the starts are outside it and below it, 100% of the rim is walkable, a formation 9 tiles across joins the starts, the Heart and the Shrines; Marrowfen has fewer seeps than veins, fewer seeps and more veins, more toad camps, more fen and bog, fords and lower ground than a normal grown map.
- **Computer players** (`ai_only_hollow_lung_1v1_ends_in_a_win`, `ai_only_marrowfen_1v1_ends_in_a_win`, General against General at Medium, seed 3): on Hollow Lung Ember Clans beat the Brood by the Heart at 23:03 and each side's Pilgrim took one rim Shrine; on Marrowfen the Concord annihilated the Choir at 11:56 after 810 (Choir) and 315 (Concord) Marrow gathered.
- Pictures of both maps at Medium and Large (seed 7) are in the project files, `m4-stage7/`.

## Stage 8 · Water engine, last stages (sim PR 5)

Paused by Mario on 2026-11-01 after stage 4c; listed here because M4 includes it. Stage 4d (computer players clearing log jams and repairing bridges), stage 5 (computer players using the river: fording where it is shallow, choosing crossings, using floods) and stage 6 (dams) from [39](39-water-engine.md). This stage starts last, and only if Mario doesn't stop it when the earlier stages land.

*As built (stage 8a, #486, 2026-12-03):* computer players use the river: crossings timed to floods, the Marshal's ford watch, rafts and felling against enemy bridges and armies, and bracing threatened bridges. No sim change. Rules are in [39 · stage 5](39-water-engine.md#built-stage-5-computer-players-use-the-river). **8b (dams, stage 6) is built (2026-12-04, SIM 120 / FORMAT 71 / PROTOCOL 61 / BUILDING_SCHEMA 16)**: see [39 · Built: stage 6](39-water-engine.md#built-stage-6-dams).

## Stage 9 · M4 playtest

One playtest in the real game with everything on: full six-player and 1v1 Conquest matches against computer players, clips of each new system, a report of what is clunky or breaks across systems, and fixes filed. Then the **first full balance pass** of M4's exit: the balance tournament and the Conquest arena with every M4 system on. New systems' numbers are tuned by the thread; any change a faction's own numbers would need goes to Mario first. Then the gap list and [13](13-roadmap.md) are updated.

*As built (stage 9, 2026-12-04):* four Conquest matches between General computer players (a 1v1 on Marrowfen, a 1v1 on Hollow Lung, six players on Large grown land, and Hollow Lung with heavy Gut Fog), recorded and watched in the real game; the report and 20 screenshots are in the project files (`playtest-2026-12-04/`). Camps, hamlets, items, frontier sites, Titan Events, Shrines, the Heart, heroes, the post-game report and Restage all worked in play. Fixed (#489, no sim change):
- **Companies churned:** a computer player hired the same company six times and let it go a minute later for want of the first upkeep. It now hires with the first upkeep banked too, keeps upkeep back first, and rests 4 minutes after letting one go.
- **No dam was ever drawn:** rivers lie about 40 tiles or more from every start, past the moat reach. The moat reach is now 64 tiles (at most 0.4 of the way to the enemy), a Warlord's weapon reach 90 (0.6).
- **A beaten side idled 18 minutes:** a mind with no regiment, no coin for a worker and no Tithe for 90 s now concedes.
- The world parties are named in every news line, a lootless camp says so, the status panel no longer covers the post-game report, and the Codex has a "Rivers, floods and dams" entry.

Not seen in play: floods and spillways (the headless matches played under a still sky, now `AI_LIVING=1` plays the seasons' weather and Titan Events), hamlet sacks and caravan robbery (only Warlords raid). The balance pass with `AI_LIVING=1`: the Conquest arena's General beats Veteran in 15 of 24 (62%, as before M4). The tournament flags six pairs, five of them the Shard Choir's (52 of 192 Conquest wins, first army at 7:23 against 4:06 to 6:02), with Brood v Concord on Ribcage Pass the sixth; no M4 system's numbers stand out, so nothing was tuned here, and the Choir's numbers go to Mario.

After #489, three matches with the seasons' weather showed dams and floods in the real game (shots 21 to 28): a Glass Sluice and a Stone Weir finished, a full reservoir, a Great Flood over a hamlet's banks. A pool behind a dam that looked flat was winter ice, and a dam that wouldn't select belonged to the side not being watched. Generals still dammed only 2 matches in 20, because the whole line's price was never spare at once; they now save for a dam they found a line for (see [18](18-ai.md)), 6 in 20.

## Order and timing

Stages 1 to 4 build in order (each needs the one before: the ledger, then hamlets on it, then companies on hamlets' contracts, then events that use camps and sites). Stages 5 and 6 touch no sim and are handed to helpers alongside, each its own PR; stage 7 follows stage 4. Stage 8 follows stage 4. Stage 9 closes M4.

## Numbers to measure, not guess

| What | Target | How |
|---|---|---|
| Small camp vs tier-1 force | cleared, at most 20% losses | headless test, every faction |
| Creeping's effect on faction pairs | no Conquest pair moves more than 5 points | balance tournament with creeps on, against main |
| Market price | trading 1,000 Grub for Marrow at a Village costs about 30% more than the first lot's price | unit test |
| Raid payoff | a Village raid pays back one regiment's cost; reputation loss costs more over a match | Conquest AI arena, raiders against traders |
| Mercenary price | a hired regiment costs about 1.5 times a trained one of the same strength over 5 minutes | unit test from the rosters |
| Sim cost | ledger and creeps under 0.05 ms a tick; sim heap within 8 MB | benchmarks in CI |

## Checks on this plan

Reviewed on Opus before building (2026-12-02). It agreed with both up-front choices, and its fifteen points are folded in above: bands and ownership moves instead of one stance per world party, players-only victory checks and AI views, the ledger moved to PR 2, all map changes in PR 1, a buy and sell spread against market arbitrage, no free kills on leashed creeps, slow store refill after a raid, no side changes mid-fight, unbuildable Bloodseep sites, item rules, a rumour cooldown, battle-ambience layers, the balance pass in stage 9, and Restage on Conquest rules.
