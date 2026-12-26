# 03 · World and Factions

## The world: the Reach

Nobody remembers the sky before the **Titan** fell. It came down burning, broke the old world, and died. Its body is the land now: ridges of fossilised rib, plains of compacted hide, forests rooted in its fur, rivers running through old veins. At the centre of every map, somewhere under the soil, its heart still beats once a day.

As the Titan slowly rots and regrows it weeps **Grub**: a warm, glowing, faintly sweet ooze that wells up at **seeps**. Grub is food, fuel, mortar and medicine. Deeper down, the Titan's bones hold **Marrow**, a dense, luminous crystal that makes steel stronger, magic sharper and machines sing. The lands built on the corpse are called **the Reach**.

Tone: *whimsical-grim*. Warcraft III's bright, chunky, slightly comic world, with Shogun's seriousness on the battlefield. Units have personality and joke when you click them too many times; battles feel weighty and dangerous.

### Peoples of the Reach

- **Four playable factions** (below), each a different answer to "what do you do with a dead god?"
- **The Grubfolk.** Small, stubborn, neutral farmers who live in hamlets around seeps. They trade, they hire out militia, and they hold grudges. See [07 · World and Maps](07-world-and-maps.md).
- **Titan-spawn.** Feral creatures that grow from the corpse: gutworms, bile toads, marrow golems. They guard rich spots and drop loot (Warcraft-style creep camps).
- **Mercenary companies** (built in M4, stage 3; see [47 · The Reach Lives](47-the-reach-lives.md), stage 3). Bands of fighters with a captain and a price who camp at hamlets or wander between them, and serve whoever pays and keeps paying. See [18 · AI](18-ai.md#the-living-world-encounters).
- **Other peoples** (later). Factions met while exploring the Reach, friendly, neutral or hostile, each with its own mind and memory of how you treated it.
- **The Titan itself.** It is still slightly alive. Its tremors reshape matches (see *Titan Events* in [04 · Economy](04-economy.md); built in M4, stage 4, `gc_sim/src/titan.rs`).

---

## Faction design rules

All four factions share:

- The same two resources: **Grub** (common) and **Marrow** (rare, tech and elites).
- A supply cap of **150**, raised by a faction-specific housing structure.
- Three tech tiers, unlocked by upgrading the main building.
- Three heroes (one at a time at tier 1, up to three by tier 3), levelling 1 to 10.
- One **faction meter** shown next to the resources. It is the only extra thing on the HUD.
- Six to eight regiment types plus workers, siege and one tier-3 monster.

*Built (2026-11-22 and 2026-11-29, [43](43-heroes.md)): heroes are in Conquest, hired at each faction's hero building for 200 Grub and 50 Marrow (two of the Clans' for 300 and 75), and in Field Battles, bought at a level. Each hero has two abilities ([44](44-hero-abilities.md)).*

What differs is *how you get Grub*, *what the meter does*, and *the signature rule* each faction bends.

Regiment sizes and costs below are first-pass numbers for balance to start from. Full rosters with every stat, ability, summon and hero, plus a few regiments added to fill gaps, are in [17 · Unit Rosters](17-unit-rosters.md); the canonical values live in `data/rosters/*.ron`, not in these docs.

**Supply costs** (common to all factions): worker 1, light regiment 3, line regiment 4, elite or cavalry 5, artillery 4, air flight 3, monster 6, hero 5.

---

## 1 · The Ember Clans

> *"The Titan gave us its flesh. We give it discipline."*

Feudal clans who terraced the Titan's flanks into rice-paddy steps, forged its marrow into blades, and fight in tight disciplined blocks under their lords' banners. The **Shogun** faction, and the recommended first faction for new players because it plays like a classic RTS.

**Fantasy:** banners, drums, spear walls, charging samurai cavalry, fire rockets at dusk, giant war kites.

### Economy: carry and store (the classic)
- **Hands** (workers) walk to a seep, fill buckets, carry Grub back to the **Clan Hall** or a **Granary**. Up to 5 Hands per seep saturate it; the seep shows five pips so saturation is obvious.
- Marrow is mined the same way at Marrow veins (3 Hands saturate).
- Vulnerable but readable: raiders kill workers in transit. Granaries placed close to seeps shorten trips.

### Faction meter: **Honor** (0 to 100)
Earned by fighting well, lost by fleeing:
- +5 when an enemy regiment routs in combat with yours
- +10 for winning an engagement while outnumbered
- +2 per minute per Shrine held
- −5 when one of your regiments routs

Spent on **Edicts**, global abilities cast from the Ancestor Shrine:

| Edict | Honor | Effect |
|---|---|---|
| Rice Tax | 25 | Instantly gain 300 Grub |
| Forced March | 20 | Selected army +30% speed for 30 s |
| Banner of the Ancestors | 35 | Regiments in an area cannot rout for 20 s |
| Ancestral Return (tier 3) | 80 | Summon a spectral samurai regiment for 60 s |

*Built (2026-10-17, faction depth stage 5a): the Honor meter, the points above and the three Edicts that are built ([17 · Unit rosters](17-unit-rosters.md#honor-edicts-meter-0-to-100)). Honor is earned after morale each tick, and only by a player whose meter is Honor. The outnumbered bonus applies when the soldiers of yours engaged with the routed regiment were fewer than its own. A finished Ancestor Shrine earns a point every 30 seconds. Rice Tax grants 300 Grub at once; Forced March makes the chosen regiments 30% faster for 30 s (regiments picked within a second of each other share one payment); Banner of the Ancestors (tier 2) stops regiments within 12 tiles of the chosen point from routing for 20 s. An Edict needs a finished Ancestor Shrine to cast it from, a Banner planted where it steadies none of yours is refused (and costs nothing), and a marched regiment that routs loses its march. Ancestral Return and formation discipline are stage 5b, below.*

*Built (2026-10-17, faction depth stage 5b): **Ancestral Return** (80 Honor, tier 3, 180 s cooldown): aimed at one of your own finished Ancestor Shrines, it puts a full Spectral Samurai regiment down beside it, on the nearest spot round the Shrine where its whole block stands on open ground (a spot too near blocked ground is moved to ground that has room, as a rallied regiment is, or skipped; clear of other regiments if there is room), facing away from it. With no such spot, or a full regiment pool, it is refused too, and the game says so ("No room round that Shrine.") before the order goes. It takes no supply, never routs (its morale is held at the edge of breaking for as long as it lasts, even if the unit is retuned to have morale), and vanishes after 60 s, out of any fight, so the regiment fighting it lets go. Anything else as a target (an enemy or unfinished Shrine, another building, a regiment, a point) is refused and costs nothing. The Clans have no heroes in Conquest yet (stage 9), so a Shrine is the only place to cast it; casting it at a hero comes then.* *Updated 2026-12-02: the Clans have had heroes in Conquest since 2026-11-22, but Ancestral Return is still cast from a Shrine only; casting it at a hero is not built.*

Honor makes the Clans *want* to take fair fights and win them, which is exactly Shogun's spirit.

### Signature rule: **Formation discipline**
Clan regiments get +15% defence while in a tight formation and not moving, and their spear regiments can **Brace** (hold stance) to double charge-defence. They are the best at holding a line and the worst at chasing.

*Built (2026-10-17, faction depth stage 5b): a unit with the "Formation Discipline" passive in the roster (Yari Ashigaru, Yumi Ashigaru, Katana Samurai) has the **discipline** trait, which works in Field Battles as in Conquest (the same unit stats; `data/units.ron` says `discipline: true` for the two it holds). Its melee defence rises by 15% of its own (rounded down, at least 1: the Yari's 45 gains 6) while its regiment is in **Tight** order or a **shield wall** and is not marching (no move or attack order to carry out; turning on the spot, or standing locked in a fight, doesn't count as marching, but an order to march does, even in melee). It adds to Tight's own +10. A shield wall's discipline guards its front only, as its +10 does. In Line or Loose order it gives nothing. Ranged units have it too, which matters only when they are caught in melee. Brace is not changed (it stays the spear regiments' own order).*

### Structures
| Structure | Role |
|---|---|
| Clan Hall → Castle Keep → Daimyo's Citadel | Main building, workers, Grub drop-off, tiers |
| Farmstead | +10 supply |
| Granary | Grub drop-off, research economy upgrades |
| Dojo | Infantry |
| Stables | Cavalry |
| Ember Workshop | Rocket carts, battering rams |
| Kite Loft | Air |
| Ancestor Shrine | Heroes and Edicts |
| Forge | Weapon and armour upgrades |
| Watchtower, Palisade, Gate | Defence |

Cost, hit points, build time and size for each: [21 · Buildings](21-buildings.md#ember-clans).

### Regiments
| Unit | Tier | Models | Cost (Grub/Marrow) | Role and signature |
|---|---|---|---|---|
| Hands | 1 | 1 | 50 / 0 | Worker |
| Yari Ashigaru | 1 | 28 | 120 / 0 | Spear line. **Brace** vs cavalry |
| Yumi Ashigaru | 1 | 16 | 130 / 0 | Archers. **Fire Arrows** toggle for burning buildings |
| Battering Ram | 1 | 1 | 100 / 0 | Siege, only hits buildings (in a Siege; outside one it still wounds soldiers and has no roof, see [48 · Siege](48-siege.md)) |
| Katana Samurai | 2 | 16 | 160 / 40 | Elite melee, high morale, **Kiai** shout breaks enemy morale |
| Mounted Samurai | 2 | 8 | 180 / 40 | Shock cavalry, devastating charges |
| Ember Rocket Cart | 2 | 4 | 150 / 60 | Long-range area artillery, inaccurate, terrifying |
| War Kite | 2 | 4 | 140 / 40 | Air scout, drops fire pots |
| Yabusame Riders | 2 | 8 | 170 / 40 | Horse archers that shoot on the move (added in 17) |
| Oni-Bound | 3 | 1 | 250 / 150 | Bound demon monster, **Terror** aura shakes nearby enemy morale |

### Heroes
- **The Daimyo** (commander): *Rally* (restores morale in an area), *Command Aura* (+armour), *Challenge* (forces an enemy hero to duel), ultimate *Shogun's Banner* (army-wide morale and speed).
- **The Ronin** (duelist): *Iaijutsu Dash* (blink strike), *Wind Cut* (cone damage), *Wanderer* (passive regen when alone), ultimate *Thousand Cuts*.
- **The Onmyōji** (mystic): *Fire Spirit* (summon), *Ward Talisman* (zone that blocks ranged fire), *Divination* (reveal area), ultimate *Kitsune Storm*.
- *Built: each hero has two abilities, as [44](44-hero-abilities.md) sets them. The Daimyo has Rally and Shogun's Banner; the Ronin has Iaijutsu Dash and Thousand Cuts; the Onmyōji has Fire Spirit and Kitsune Storm. The other abilities above were dropped.*

**Strengths:** defensive lines, morale, approachable. **Weaknesses:** slow, worker-raidable, punished by flanks they can't turn to face.

---

## 2 · The Brood

> *"We were the grubs in the god's belly. Now we are the god's hunger."*

The namesake faction. Insects that grew fat and clever eating the Titan from the inside, now a single hive mind with a thousand mouths. **Zerg-flavoured but built around a network, not a swarm.**

**Fantasy:** pulsing hives, glowing root-veins across the ground, mid-battle metamorphosis, devouring the dead.

### Economy: the vein network
- **Gnawers** (worker grubs) **burrow into a seep and stay there** (5 per seep). Burrowed Gnawers are invisible and immune to almost everything.
- Grub flows back to the **Hive** through **root-veins**, a creep-like network that spreads from the Hive and from **Pustules** (cheap relay nodes, which also give +8 supply).
- **The network is the weak point.** If a raider kills a Pustule, every seep beyond it stops delivering until the vein is regrown. You raid the Brood by cutting veins, not by hunting workers. Veins glow brighter as Grub flows through them, so both players can read the economy at a glance.
- **Reclaimers** walk over corpses on any battlefield and digest them into Grub. The Brood profits from every fight.
- Brood structures are grown by *consuming* a Gnawer, so building costs you a worker.

### Faction meter: **Larvae** (0 to N)
- Every regiment hatches from a larva. Each Hive and Hatchery pit holds up to 3 larvae and spawns one every 12 s.
- The meter shows larvae available across all hives. It is both a production limiter and a decision: Gnawer or warrior?
- *Built (2026-10-17, faction depth stage 1): the larvae are simulated, and every Brood unit hatches from one. Root-veins came next.*
- *Built (2026-10-17, faction depth stage 2): the root-veins are simulated. The Hive (every tier) spreads them 15 tiles from its edge, enough to reach its base's two seeps and Marrow vein on every map, and a Pustule 8 tiles from its edge. A Pustule links to the network when it stands within reach of linked veins, so Pustules chain outwards, and killing one cuts off everything linked only through it. A Gnawer sent to gather burrows in at its seep or vein and stays there: each load takes 6 s longer and then flows home through the veins, so five Gnawers on a seep bring in about 200 Grub a minute, as the other factions' walking workers do. A load waits at a node that is off the network until a Pustule links it again. The Hive no longer takes loads from walking workers. Living buildings on their owner's linked veins regrow 2 hit points a second. Burrowed Gnawers can still be seen and hurt; hiding them is a later stage.* *Built (2026-10-23, idea 19): the veins are the ground itself, a living skin of dark flesh crossed by glowing veins that pulse towards the Hive, spreading when a building links and withdrawing when one is lost (docs/33).*

### Signature rule: **Metamorphosis in the field**
Every tier-1 Brood regiment can evolve, *on the battlefield*, into one of two tier-2 forms. It cocoons where it stands for the evolved unit's train time (vulnerable, cannot move), then emerges as the new form with its veterancy intact. You adapt your army to the fight you are in, not the one you guessed at.

```
Skitterlings ─┬─▶ Spitters  (ranged acid, armour-melting)
              └─▶ Burrowers (tunnel under terrain, ambush from below)
Chitin Guard ─┬─▶ Mantid Reapers (anti-cavalry, high damage)
              └─▶ Shellbacks     (near-immobile bastion, anti-air spines)
```

*Built (2026-11-21).* The player selects the regiments and presses one of the two Evolve buttons on the card (grid slots F and C). The button's tooltip gives the price and the cocoon time. A regiment can evolve only when:

- its owner is at tier 2 and has a finished **Chrysalis Chamber** (the building flagged Evolutions);
- it is not fighting, not broken, not on a wall, not summoned and not already in a cocoon; and
- its owner has supply room for the new form.

The **price** is the evolved unit's full cost, scaled by the share of soldiers that come out, so a half-strength regiment pays about half. The new form's **supply** counts from the moment it cocoons. The cocoon lasts the evolved unit's train time, scaled by tempo. In the cocoon the regiment cannot move, strike, shoot, rout or be reinforced, and it is neither pushed back nor stepped forward in a fight. It can still be attacked. Its seconds left show on its order line ("in its cocoon, N s left"), and cocoons are drawn as pale sacs. It comes out as the new form at the same share of its strength, rounded up, with soldiers at full hit points and its experience kept.

An evolved regiment reinforces like its parent: where the parent's training building refills, paying the parent's and its own cost together.

### Real use: evolutions

The stress scenario `evolve_tithe` ([40](40-real-play-checks.md#2-stress-scenarios)) plays a Skitterling regiment hurt in a skirmish (13 of 32 left): it cocoons and comes out as 7 Spitters, its share of their 16. A Chitin Guard cocoon is attacked by Ember spearmen, stands put, loses 4 soldiers, kills none and comes out as Shellbacks, while a third regiment marches close past the hurt cocoon in 6.6 s. In the AI, a 40-minute test game (General Brood against General Concord, seed 9) had the General Brood reach tier 2 and evolve 23 regiments. A Veteran Brood seldom reaches tier 2 in 40 minutes, since it goes up a tier at 12 workers and often holds fewer, so it rarely evolves.

### Structures
| Structure | Role |
|---|---|
| Hive → Great Hive → Throne Hive | Main building, larvae, tiers |
| Pustule | Vein relay, +8 supply |
| Hatchery Pit | Where the tier-1 fighters hatch (the Brood's barracks); +3 larva capacity, and grows its own larva every 12 s like the Hive |
| Chrysalis Chamber | Unlocks evolutions |
| Moth Roost | Air |
| Gorge | Monsters and siege |
| Spine Mound | Defensive tower |
| Queen's Chamber | Heroes |
| Resin Ridge | Defence: a wall grown along root-veins with no Gnawer |
| Maw Gate | Defence: a gate, set on the ridge |

Cost, hit points, build time and size for each: [21 · Buildings](21-buildings.md#brood).

*Built (2026-11-27, #434): the Hatchery Pit is the Brood's barracks. Skitterlings, Chitin Guard and Reclaimers hatch there, taking a larva from any Hive or Pit. The Hive hatches only Gnawers.*

### Regiments
| Unit | Tier | Models | Cost (Grub/Marrow) | Role and signature |
|---|---|---|---|---|
| Gnawer | 1 | 1 | 50 / 0 | Worker, burrows in seeps, consumed to build |
| Skitterlings | 1 | 32 | 65 / 0 | Fast, fragile swarm; evolves |
| Chitin Guard | 1 | 12 | 130 / 0 | Armoured melee anchor; evolves |
| Reclaimer | 1 | 1 | 75 / 0 | Eats corpses into Grub, slow heal aura |
| Drone-Moths | 2 | 6 | 100 / 25 | Air scouts, spore bombs, reveal burrowed units |
| Broodmother Bulk | 2 | 1 | 160 / 60 | Siege, lobs larva sacs that hatch temporary Skitterlings |
| Colossus Maw | 3 | 1 | 260 / 140 | Monster, **Devour** swallows enemy models whole, terror |

### Heroes
- **The Queen-in-Waiting** (mother): *Spawn Brood* (free temporary swarm), *Royal Jelly* (heal), *Pheromone Trail* (speed for allies), ultimate *Swarm Tide*.
- **The Devourer** (bruiser): *Gorge* (eats a model to heal), *Grow* (gets permanently larger as it kills, capped), *Burrow Charge*, ultimate *Maw of the Titan*.
- **The Whisperer** (controller): *Mind-Spore* (take control of a creep or small enemy regiment), *Confusion Cloud*, *Hive Sight*, ultimate *Puppet Army*.
- *Built: the Queen-in-Waiting has Spawn Brood and Swarm Tide; the Devourer has Burrow Charge and Maw of the Titan; the Whisperer has Confusion Cloud and Puppet Army, both cut down (they stun and disorder, but do not turn enemies; see [44](44-hero-abilities.md#the-24-abilities)).*

**Strengths:** safe workers, flexible army, feeds on war. **Weaknesses:** fragile network, larva bottleneck, buildings cost workers.

---

## 3 · The Choir

> *"Listen. The god is still singing. We only tune the chord."*

Ancient crystal automata, the Titan's own nervous system come loose and self-aware, or perhaps visitors that fell with it. They harvest by *resonance*. The **sci-fi** faction: luminous glass, harmonic machines, light-beams, teleportation.

**Fantasy:** humming pylons, triangles of light stretched across the map, beams that refract through crystal soldiers, armies that blink across the battlefield.

### Economy: chords and geometry
- **Tuners** (worker constructs) build and repair. They do not gather.
- **Resonators** (pylons) placed within 4 tiles of a seep *tune* it, one seep each, producing Grub with no workers at all. Each Resonator also gives +4 supply.
- Resonators within 14 tiles of each other link with a visible beam. **Any three mutually linked Resonators form a Chord**: a glowing triangle on the ground.
- **Harmony bonus:** every seep inside a Chord produces extra Grub, scaling with the triangle's area, from +10% for a small chord to +30% at the maximum area. A seep only takes its best chord; overlapping chords do not stack.
- **The weak point is geometry.** Kill one Resonator and every chord using it collapses. Bigger triangles pay more and are harder to defend. Every Choir player is constantly choosing between greed and safety, and every opponent can *see* that choice on the map.
- Marrow is harvested by **Siphons**, special Resonators built against Marrow veins.
- Choir structures must sit inside a Resonator's field (powered); outside it they shut down.
- *Built (2026-10-17, faction depth stage 3): Resonators and Siphons tune nodes and the Choir's buildings need power. A finished Resonator tunes its nearest free seep within 4 tiles of its edge, and a Siphon its nearest Marrow vein within 3, one node each, with no workers: about 200 Grub or 50 Marrow a minute each at the time, running the node dry and to dregs as workers would (rebalanced on 2026-10-30 to about 109 Grub and 40 Marrow a minute). A node takes only the tuner whose centre is nearest it, and each tuner works one node. The Spire powers a field 8 tiles from its edge and a Resonator or Siphon 6; every other Choir building can only be laid inside one of its owner's fields and trains nothing while none reaches it. The Spire takes no loads and Tuners don't gather, so the Choir's income is its Resonators and Siphons: it starts with one Resonator, placed in reach of the base's seeps (it started with two until 2026-10-30). On the field your fields of power show as faint rings (joined into one outline where they overlap in the realistic look since 2026-12-25; bright while you lay a building that needs power), beams run from your Resonators and Siphons to the nodes they tune, and a building's card says whether it is powered and what it tunes a minute. Chords and Resonance come next.*
- *Built (2026-10-17, faction depth stage 4): chords and Resonance. Two of a player's finished Resonators or Siphons link when their centres are within 14 tiles (`links` in `data/rosters/choir.ron`), and any three mutually linked (not in a line) form a chord. A seep a chord covers, tuned by that player, yields 10% more Grub in a sliver of a triangle and up to 30% more for an equilateral triangle 14 tiles a side (60% before 2026-10-30), growing with the area; a seep takes only its best chord, and veins get none. Each chord charges Resonance, a point every 3 seconds (20 a minute), up to three chords at once (60 a minute), to a top of 100. Overlapping chords charge only as the triangles that don't overlap (no more than two fewer than the player's linking buildings), so four Resonators in a square make four chords but charge as two. A player keeps their first 128 chords. Losing a corner breaks every chord on it at once. Spending Resonance (Overclock, Phase Shift, Silence the Chord) comes next.*
- *Built (2026-10-17, faction depth stage 4b): Overclock and Phase Shift spend Resonance (see [17 · Unit rosters](17-unit-rosters.md#resonance-abilities-meter-0-to-100)). Silence the Chord comes later.*

### Faction meter: **Resonance** (0 to 100)
Charges continuously while chords are intact (faster with more chords). Spent on:

| Ability | Resonance | Effect |
|---|---|---|
| Overclock | 20 | A structure or regiment works/attacks 50% faster for 20 s |
| Phase Shift | 60 | Teleport selected regiments to any of your Resonators |
| Silence the Chord (tier 3) | 80 | Enemy abilities and faction meters near a target point freeze for 15 s |

### Signature rule: **Refraction**
Choir beam weapons pass *through* allied crystal units and split. A Prism Lancer firing past a Shardling regiment hits two targets instead of one. Positioning your own units as lenses is the faction's micro skill ceiling, and it reads beautifully on screen.

### Structures
| Structure | Role |
|---|---|
| Spire → Cathedral → Grand Organ | Main building, Tuners, tiers |
| Resonator | Tunes one seep, links chords, +4 supply, powers buildings |
| Siphon | Marrow harvesting |
| Forge of Facets | Infantry |
| Harmonics Lab | Upgrades |
| Skyglass Loom | Air |
| Bell Tower | Defence, pulse that silences abilities |
| Sanctum of Echoes | Heroes |
| Light Curtain | Defence: a wall your own troops walk through; drops without power |

Cost, hit points, build time and size for each: [21 · Buildings](21-buildings.md#choir).

### Regiments
| Unit | Tier | Models | Cost (Grub/Marrow) | Role and signature |
|---|---|---|---|---|
| Tuner | 1 | 1 | 60 / 0 | Builder and repairer |
| Shardlings | 1 | 14 | 110 / 0 | Light melee; shatter on death for small area damage |
| Prism Lancers | 1 | 10 | 140 / 0 | Beam ranged; **Refraction** through allied crystal |
| Harmonic Walkers | 2 | 6 | 170 / 50 | Tanky tripods, **Sonic Pulse** knockback breaks enemy formations |
| Skyglass | 2 | 4 | 130 / 40 | Fast fragile air, strong anti-air |
| Conductor | 2 | 1 | 120 / 60 | Support, carries a **mobile Resonator** that can complete a chord |
| Glass Striders | 2 | 6 | 175 / 45 | Crystal cavalry, **Phase Charge** blinks into contact (added in 17) |
| Monolith | 3 | 1 | 280 / 160 | Slow siege monster, sonic beam shatters structures |

### Heroes
- **The Maestro** (economy/support): *Crescendo* (allied attack speed), *Retune* (move a Resonator instantly), *Harmony* (passive chord bonus), ultimate *Symphony* (all chords +100% for 30 s).
- **The Refractor** (damage): *Split Beam*, *Mirror Shield* (reflect projectiles), *Lens* (makes any allied unit refract), ultimate *Prismatic Lance*.
- **The Hollow Bell** (control): *Toll* (stun), *Silence*, *Echo Step* (blink), ultimate *Deafening Peal* (area rout check).
- *Built: the Maestro has Crescendo and Symphony; the Refractor has Split Beam (cut down) and Prismatic Lance; the Hollow Bell has Toll and Deafening Peal. Symphony works only in Conquest.*

**Strengths:** no workers to kill, mobility, high skill ceiling. **Weaknesses:** brittle chords, low model counts, expensive losses.

---

## 4 · The Carrion Concord

> *"Everything on this corpse is collateral. Even you."*

A guild of merchant-necromancers who run the Reach's trade roads, buy the dead at a discount and raise them to settle debts. The **trade and undeath** faction: bone caravans, ledgers, lanterns, skeleton pikemen who never break.

**Fantasy:** long caravans rolling between towns, ledger-clerks stamping contracts, raising yesterday's battlefield as today's army.

### Economy: trade routes and tithes
- **Ledger Clerks** (workers) build, and mine Marrow the classic way (carry).
- **Caravans** carry goods between your **Counting House** and a **trade post**: a neutral Grubfolk hamlet (full rate), your own **Waystation** (half rate), or an allied player's main building (full rate, and the ally gets a share). **Income per trip scales with distance.**
- Caravans are big, slow and visible. Raiding them is the main way to hurt the Concord, and escorting them is the main way to defend. Long routes are rich and dangerous; short routes are safe and poor.
- Every map guarantees a hamlet within reach of every start position, and Waystations let the Concord trade even if hamlets are hostile or razed.

*Built (2026-10-17, faction depth stage 6): Concord caravans.* A unit with the **trades** trait (the Caravan; baked from `trade: Some((base: 50, per_tile_tenths: 6))` in `data/rosters/carrion_concord.ron`) takes `Command::Trade { regiment, post }`. It walks to the trade post, loads for 8 seconds (at Standard tempo; the tempo scales it like gathering), carries the cargo to its owner's main building nearest the post and banks it as Grub, cut by upkeep like any Grub brought in, then goes back, until it is given another order (a caravan stopped with cargo keeps it and banks it the next time it gets home). A delivery pays **37 Grub plus 1.1 for each whole tile** of straight line between the post and that main building (a post 40 tiles out pays 81; the pay was 40 plus 1.2 until 2026-10-30). A **trade post** is:
  - one of the map's neutral hamlets, any Village, Town or Bazaar on the map, at **full rate** (the map generator is unchanged; `gc_game` hands the simulation their tile centres, in the map's order, and an order names one by that index; a caravan trades once its centre is within 3 tiles of it);
  - your own finished **Waystation** (the `TradePost` building flag), at **half rate** (50%);
  - an allied player's finished main building, at **full rate**, and **the ally gains a 20% bonus** on top of each delivery (a 100 Grub delivery gives the ally 20), banked, cut by the ally's own upkeep, when the caravan gets home. Allied means on the same team and not at war.

  An enemy's building, an unfinished Waystation and anything else is refused. Tiles of route are counted on the straight line, not the walk, so a post behind a lake pays as much as one on open ground and takes longer to reach. **Strongbox:** a caravan destroyed carrying cargo drops **half** of it as a Grub pile where it fell, a temporary node (up to 16 piles on the field; with none free the cargo is lost) that anyone's workers can gather like a seep (a Concord Clerk can't: its buildings take no Grub, so the order is refused, in the game's controls too) and that is gone once empty. An ally whose main building a caravan traded at gains its fifth only if it is still in the match when the cargo gets home. Another order to a caravan or a post that falls just stops the run, and a caravan with no main building to go home to waits for one. The economy switch goes with it: the Counting House, Exchange, Grand Bourse and Waystation take **Marrow only**, and Clerks mine Marrow only; all the Concord's Grub is from trade. The Concord's AI sends about three caravans to each route it runs (more as it tiers up), to the nearest hamlet in reach or, with none in reach, to a Waystation it builds; see [18 · AI](18-ai.md).

### Faction meter: **Tithe** (0 to 250)

*Built (2026-11-21).* Every model that dies, *on any side*, within 12 tiles of a Concord **Reliquary** pays its owner 1 Tithe, once per death even with several Reliquaries in reach. The meter shows in the top bar as "Tithe v/250". Reliquaries are cheap (75 Grub) and can be built anywhere you have vision, including next to other players' fights.

The dead lie in **graves**: up to 48 on the field, a grave every 3 tiles, and each grave rots after 3 minutes. The Concord player sees graves as crossed bones while their meter is Tithe, and sees the corpse count in reach while aiming a raising.

Tithe buys contracts (faction powers):

| Contract | Tithe | Tier | Cooldown | Effect |
|---|---|---|---|---|
| Hire Militia | 30 | 1 | 30 s | Hire a Grubfolk Militia regiment from a hamlet (a neutral trade post) within 8 tiles of the point. Refused if any enemy regiment stands within 10 tiles of that hamlet. Gone after 120 s. |
| Raise the Bound | 40 | 1 | 30 s | Corpses within 8 tiles of the point become a Bound Dead regiment of up to 16 (as many as lie there, and at least 4). Gone after 90 s. |
| Indenture | 100 | 2 | 60 s | The same raising, but permanent, using no supply. |
| Foreclose | 60 | 2 | 120 s | A sleeping creep camp within 12 tiles of the chosen point serves you for 120 s, then walks home whole. *Built (2026-12-02).* |

### Signature rule: **The dead don't rout**
Concord undead regiments ignore morale entirely: they never rout, and Grub never refills them. Instead they have two rules of their own, both built (2026-11-21):

- **Crumbling.** An undead regiment that is not summoned (so Indentured and trained undead, not the timed Bound Dead or militia) more than 30 tiles from every one of its owner's finished Reliquaries and main buildings loses a soldier every 60 seconds, and goes when none are left. A crumbled soldier turns to dust: it leaves no corpse and pays no Tithe. Main buildings count, so an early Concord does not crumble at home.
- **Refill with Tithe.** A hurt undead regiment standing quiet within 12 tiles of its own Reliquary is refilled one soldier at a time, paying Tithe per soldier: one eighth of its hit points, and at least 1.

Their living units (crossbowmen, cavalry riders) do rout, and reinforce with Grub like any other regiment. Mixing reliable dead with fragile living is the faction's puzzle.

### Real use: Tithe and crumbling

In the stress scenario `evolve_tithe` ([40](40-real-play-checks.md#2-stress-scenarios)), a Concord and an Ember regiment fight beside a Reliquary, with fresh regiments of both sides coming up as it thins. The Concord raises the Bound 11 seconds in, giving 16 Bound Dead from a grave of 26. It earns 200 Tithe in about 3 minutes, then Indentures at the fullest grave left and marches that regiment 60 tiles off, where it crumbles. It is refused militia from a hamlet an Ember regiment stands by, and hires it from a free one (gone after 120 s). Its hurt undead by the Reliquary are refilled, paying Tithe.

In AI games, with crumbling at 60 seconds the Concord won 13 of 24 games, the same as before the change. At 20 seconds it fell to about a third.

### Structures
| Structure | Role |
|---|---|
| Counting House → Exchange → Grand Bourse | Main building, Clerks, Caravans, tiers |
| Waystation | Own trade post, extends routes |
| Tenement | +10 supply |
| Reliquary | Collects Tithe, raises dead |
| Ossuary | Undead infantry |
| Guildhall | Living infantry and cavalry |
| Lantern Spire | Air |
| Tollgate | Defensive tower; damage it deals earns Grub |
| Vault of Names | Heroes |
| Bone Fence | Defence: a drawn wall |
| Iron Gate | Defence: a gate, set on the fence |

Cost, hit points, build time and size for each: [21 · Buildings](21-buildings.md#carrion-concord).

### Regiments
| Unit | Tier | Models | Cost (Grub/Marrow) | Role and signature |
|---|---|---|---|---|
| Ledger Clerk | 1 | 1 | 50 / 0 | Worker |
| Caravan | 1 | 1 | 75 / 0 | Trade unit; no attack |
| Bone Pikes | 1 | 19 | 100 / 0 | Undead pike line, never routs |
| Crossbow Auditors | 1 | 12 | 125 / 0 | Living, armour-piercing ranged |
| Gravewardens | 2 | 12 | 170 / 40 | Undead heavy infantry, shrugs off flank and rear hits (added in 17) |
| Debt Collectors | 2 | 6 | 190 / 50 | Bone-horse heavy cavalry; paid for the enemy buildings they tear down |
| Lantern Wraiths | 2 | 4 | 140 / 40 | Air, drains enemy morale |
| Mausoleum Engine | 3 | 1 | 240 / 120 | Mobile crypt siege, raises dead around it |
| The Insolvent | 3 | 1 | 260 / 150 | Stitched flesh giant monster |

### Heroes
- **The Magnate** (economy): *Hostile Takeover* (convert a hamlet to your exclusive trade post), *Bribe* (pacify a creep camp), *Compound Interest* (passive income), ultimate *Market Crash* (enemy income −50% for 30 s).
- **The Undertaker** (necromancy): *Raise Dead*, *Corpse Explosion*, *Last Rites* (heal undead), ultimate *Mass Grave*.
- **The Usurer** (duelist/debuff): *Leech Debt* (life drain), *Lien* (marked target takes extra damage), *Collateral* (steal a buff), ultimate *Foreclosure* (instantly kill a damaged regiment's weakest third).
- *Built: the Magnate has Compound Interest (passive) and Market Crash; the Undertaker has Raise Dead and Mass Grave (cut down); the Usurer has Leech Debt and Foreclosure.*

**Strengths:** grows richer the longer and bloodier the game, undead never break. **Weaknesses:** slow start, exposed caravans, depends on the map and on others fighting.

---

## Faction pairing and release order

Recommended order (see [13 · Roadmap](13-roadmap.md)):

1. **Ember Clans and the Brood first.** They contrast hard (disciplined lines versus adaptive swarm; carry economy versus network economy) but both are easy to understand, and between them they exercise every core system: formations, morale, workers, structures, heroes, evolution, corpses.
2. **The Choir third.** Needs the chord-geometry system and teleportation.
3. **The Carrion Concord fourth.** Needs NPC hamlets, trade routes and corpse-raising, which arrive with the living-world milestone.

## Factions considered and set aside

- **Drowned Tide** (water faction, tides and sunken reefs as economy). Parked until naval gameplay exists.
- **Feathered Republic** (sky-nomads with an all-air army). Too hard to balance against ground-only factions early on; a possible fifth faction once air is mature.
