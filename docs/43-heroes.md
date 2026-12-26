# 43 · Heroes

Faction depth stage 9 ([03](03-factions.md), [17](17-unit-rosters.md#heroes), [05 · Heroes](05-combat.md#heroes)), Mario's go on 2026-11-22 ("Do number 2"). Stages 7 (Tithe) and 8 (Brood evolutions) merged in #415; heroes are what is left of the faction depth plan. Every soldier as a body in the simulation (option C) is the same work item but is built after the movement overhaul's stage 4 ([42](42-armies-that-march.md)), as agreed with that thread, so both don't rewrite movement at once. (Option C was built afterwards, 2026-11-29 to 2026-11-30, [28](28-soldier-combat.md).)

## What a hero is

- **A regiment of one.** A hero is a one-model regiment of its own unit type, with the roster's stats, that never routs. It moves, fights, takes orders and is selected like any regiment, so formations, brigades, gates, bridges and every movement rule already apply to it. Its unit is in the Conquest unit table with a hero flag, so the sandbox and Field Battles can place it too.
- **Twelve heroes, three a faction**, from the rosters: the Daimyo, Ronin and Onmyoji (Clans), the Queen-in-Waiting, Devourer and Whisperer (Brood), the Maestro, Refractor and Hollow Bell (Choir), the Magnate, Undertaker and Usurer (Concord). Each is hired at its faction's hero building (Ancestor Shrine, Queen's Chamber, Sanctum of Echoes, Vault of Names).
- **Hire:** 200 Grub and 50 Marrow (the Daimyo and The Ronin 300 and 75: they beat equal money of foot, Mario's choice, 2026-12-26), 40 s, 5 supply, as the rosters say. A player can have one hero at tier 1, two at tier 2, three at tier 3, counting the living, the dead and the one in training, and each named hero once.
- **Levels 1 to 10.** Experience is the full hit points of every soldier hostile to the hero's player who dies within 24 tiles of the hero, whatever killed him (blows, volleys, towers, fire, powers), shared evenly between that player's heroes in reach; allies' heroes share too if they are in reach. Heroes level by being where battles are, as in Warcraft III. Levels come at 200, 450, 750, 1100, 1500, 1950, 2450, 3000 and 3600 experience. Tier-1 regiments hold 128 to 252 hit points and rout at 35 to 45% strength, so only about 60% of an army's hit points die; level 2 is about one regiment's worth killed near the hero, level 10 about 25 regiments' worth, a long Conquest game for a hero with its army. The curve is tuned with the Conquest soak. Each level adds the roster's `per_level` hit points and damage, heals the new hit points (H1 banked a skill point a level; H2 dropped skill points). Heroes gain no veteran ranks: levels are their experience.
- **Abilities (stage H2, built):** two a hero, a basic ability with three ranks (from levels 1, 4 and 7) and an ultimate from level 6, with no skill points: they grow with the hero's level by themselves ([44 · Hero abilities](44-hero-abilities.md)). Items wait for creep camps and merchants, which aren't built.
- **Leadership.** The Field Battle general's rules, shared code: every regiment of the hero's player within 16 tiles is led, as the general leads: it gains 1 morale point a second (scaled by the battle's pace) and its breaking point is 5 points lower; the Concord's undead (by the units' undead flag, not by having no morale, so workers and heroes are not counted) strike 10% harder instead. Being led is one flag, so two heroes near a regiment lead it no more than one. Not while the hero is routing (it never routs) or in a cocoon. The rosters' "25% less from casualties" is dropped: the breaking point is what decides a rout.
- **When a hero falls,** every regiment of its player within 16 tiles loses 10 morale, as at a general's fall (a hero falls more often than a general, so its player's whole army doesn't panic as well), and undead within 16 tiles fall into disorder. Swarm Instinct's "50% more when a nearby hero dies" is not built yet (it is a follow-up).
- **Items (2026-12-02, [47](47-the-reach-lives.md#hero-items)):** three slots a hero. Cleared creep camps drop passive items (hit points, melee or missile damage, mending); the nearest standing hero within 10 tiles with a free slot takes one, and keeps it through a fall. They add to its levels' growth.
- **Revive:** a dead hero is revived at any finished hero building of its owner, keeping its level, experience and ranks, for its hire price and time times 50% + 15% a level (level 1: 130 Grub, 32 Marrow, 26 s; level 10: 400 Grub, 100 Marrow, 80 s; the Daimyo and The Ronin 195 and 48, and 600 and 150), the time scaled by the match's tempo like training. It uses no supply while dead. It comes out at the building like a trained regiment, at full hit points.
- **Champions:** in Conquest a champion is a soldier of a regiment of two or more, so heroes are never picked there. In a Field Battle (H3) a side's general who is a hero is its champion, and a hero who loses the duel is wounded rather than killed.

## Stages

- **H1, heroes in Conquest:** the hero table (baked from the rosters' `heroes`), hiring with the tier limit, levels and experience, per-level growth, leadership and the fall, revive; the hero panel fed with real data; computer players put up their hero building at tier 2 once they have an army, hire one hero as soon as they have it, the next at each tier, revive a fallen one when they can pay, and march it with the army; stress scenario `heroes`; Guide, Quick Start and building tips.
- **H2, abilities (built 2026-11-22):** cut down by Mario to two abilities a hero, 24 in all, with no skill points; the engine, `Command::Cast`, the command grid's `A` and `S`, computer players casting by simple rules, the `abilities` stress scenario and the `conquest-heroes-1v1` golden. The details are in [44 · Hero abilities](44-hero-abilities.md).
- **H3, heroes in Field Battles (built 2026-11-29):** the army builder buys up to three heroes, with levels for points; a side's first hero takes the general's place (leadership, speech, the fall) instead of a soldier of the best regiment, and is its side's champion. The details are in [Heroes in Field Battles](#heroes-in-field-battles) below.

Since H2, the heroes whose strength is in their abilities (the Maestro, the Magnate) earn their place through them: the Maestro's Crescendo and Symphony, the Magnate's Compound Interest and Market Crash.

## Real use

Heroes are the smallest bodies on the field, so passages are never the problem; how they fight and travel with an army is.

- **Through gates, bridges, fords and walls:** a hero's footprint is 1.0 by 1.0 tiles (the Ronin, the Undertaker) to 1.4 by 2.0 (the mounted Daimyo); the Devourer at 1.75 by 2.5 is the largest, under every passage's width check (the clearance check covers it with the rest of the roster). Heroes don't man walls, so a hero goes through the gate.
- **On the march:** in a group order a hero is a member of the brigade like any regiment; as a block one model wide it packs into any row and never forms a column. Heroes walk at 3.25 to 5.5 (the Daimyo rides), against 2.25 to 7.0 for regiments, so most outrun the line they lead; the computer players move them in the army's brigade, not on their own.
- **In combat** (retuned 2026-11-22 for Mario: "strong shock impact, strategic assets, but not invincible; three regiments should kill one in about 30 s; it should be able to fight its way out"):
  - **Toughness:** hit points about 8% lower, melee defence 5 lower and growth a level about 10% lower than the first rosters.
  - **Exposed:** melee is limited by frontage, so only a few men of a line reach a one-man block. Melee blows on a hero land at 130% (`HERO_EXPOSED_PERCENT`), so a few regiments together do pull one down (they push it no harder).
  - **Shock:** every soldier a hero kills in melee costs the regiment it struck 4 morale (`HERO_SHOCK`), shown as "hero's onslaught" among the reasons it wavers. Above its breaking point a regiment can't rout, so the shock tells once it is bloodied: it breaks sooner.
  - **Breaking out:** a hero given a move order while it fights cuts its way out, as a fall back (each foe gets one parting blow and nobody can lock it in melee for up to 8 s), but from any side and at its marching pace, facing the way it goes. It keeps the way and pace of its move order. Once every enemy regiment's block is more than 4 tiles off (`CLEAR_TILES`), or at the end of the 8 s, it marches on as usual and can be caught again. A second move order while breaking out breaks out again. Attack-moves and the Fall back order don't break out; a hero falling back is caught at its flank or rear like anyone.
  - **Measured** in the `heroes` stress scenario (real data, Daimyo): beside his Yari he breaks a Skitterlings regiment head-on in 10 s. Two Chitin Guard and a Mantid Reapers regiment attacking a fresh level-1 Daimyo on open ground, four fights in four places: they take 91% of his hit points in their first 30 s and kill him in 31, 29 and 15 s; in the fourth they break first. Ordered out of the same ring after 3 s of fighting, he is clear in under 4 s, having lost about 60. Each fight's dead level a hero up, and a level-3 hero lasts about twice as long. The scenario checks the 70%-in-30-s mark (over the four fights) and the break-out on every pull request.
- **Leadership and generals:** in Conquest there are no generals, so heroes are the only leaders. In Field Battles (H3) a side's first hero replaces the general, so the two never stack.
- **Traffic at its building:** a revived or hired hero comes out at the building's front like a trained regiment and joins the rally point, so it queues with the rest.
- **Computer players** count a hero as a fighting regiment and march it with the army. Keeping it a row behind the front and pulling it back when badly hurt is a follow-up, as is counting its levels in the AI's fight estimates.

## Heroes in Field Battles

Stage H3, built 2026-11-29 for the heroes thread's plan ("Do number 2").

- **Buying them.** The Army screen lists the faction's three heroes with its regiments. A hero is bought once: `+` adds him at level 1 and then raises his level, up to 10; `-` lowers it, and at level 1 sends him home. An army takes up to three heroes, at the head of its list. A hero costs 600 points at level 1 (`FIELD_HERO_POINTS`), except four priced by what they do alone against three regiments since 2026-11-29 (`FIELD_HERO_PRICES`, see [the balance note](#field-battle-balance-with-heroes)): the Usurer and the Ronin 900, the Queen-in-Waiting and the Refractor 450. Each level past the first adds 15% of the first level's price, to the nearest 10 (`gc_data::army::LEVEL_PERCENT`): a 600-point hero is 960 at level 5 and 1,410 at level 10. In Conquest most heroes are hired for the same (the Daimyo and The Ronin for more). The host holds every army to its budget as before: a hero's points are his level's, each hero once, three at most. The lobby keeps an army entry's level in its top four bits (`gc_data::army`), so the lobby protocol carries it unchanged in form (protocol 53).
- **On the field.** A hero takes the field as `Command::SpawnHero` at his level, with the experience that level took (`LEVELS`) and its hit points and damage: no level 1 hero who levels up during deployment. He levels on as the battle is fought, from the dead within 24 tiles of him, as in Conquest. Field Battles have no hero buildings, so a fallen hero stays dead.
- **The general.** A side's first hero (the first in its list) is its general instead of a soldier of its best regiment: he leads within 20 tiles, gives the speech and his fall panics his side as a general's does ([37 · Commander](37-commander.md)), at his own hit points (a general's tripled hit points are a soldier's armour, not a hero's). His own fall as a hero (10 morale within 16 tiles) isn't counted on top. Other heroes lead within 16 tiles as in Conquest. A side without heroes has a soldier general as before.
- **The champion.** When champions come out ([05 · Combat](05-combat.md#champions-before-battle)), a side's hero general within 25 tiles of its regiment nearest the enemy, not fighting, running or hiding, is its champion. A hero who loses the duel isn't killed: he loses half the hit points he has left (`HERO_WOUND_PERCENT`), and his side loses heart as usual.
- **Abilities.** They work as in Conquest, except those that move Grub or raise the dead from the Tithe's graves, which a Field Battle has none of: the Maestro's Symphony, both of the Magnate's and both of the Undertaker's. Pressing one says "works only in Conquest". The Magnate and the Undertaker can still be bought, as fighters and leaders.
- **Computer players** take the first of their faction's heroes whose abilities all work in a Field Battle (the Daimyo, the Queen-in-Waiting, the Refractor, the Usurer), at the highest level that costs at most a quarter of their budget (at Skirmish's 2,000 a quarter buys only the Brood's and the Choir's 450-point heroes, at level 1; at Battle the Daimyo comes at level 5, the Queen-in-Waiting and the Refractor at 9 and the Usurer at 1), and spend the rest on regiments as before. Their heroes cast by the same simple rules as in Conquest (`gc_ai::casting`).
- **Replays** of a Field Battle keep the hero table it was played with (replay format 62); `replays/field-heroes-1v1.gcr` is the golden.
- **Measured** (with and without heroes, same seeds): see [the balance note](#field-battle-balance-with-heroes).

### Field Battle balance with heroes

Measured 2026-11-29 with the sandbox's roster table (`AI_BATTLES=24 cargo test -p gc_game --release roster_field_table -- --ignored --nocapture`; `AI_HEROES=0` plays it without heroes, `AI_NOHERO=<faction>` takes one faction's away), Veteran against Veteran at the Battle budget, 24 battles a pair, the first side's wins:

| Pair | No heroes | Heroes | Concord without its hero | Clans without theirs |
|---|---|---|---|---|
| Clans v Brood | 62% | 71% | 71% | |
| Clans v Choir | 62% | 67 to 79% | 67% | |
| Clans v Concord | 67% | 8 to 21% | 71% | 29% |
| Brood v Choir | 83% | 62 to 75% | 75% | |
| Brood v Concord | 58% | 12% | 54% | |
| Choir v Concord | 25% | 4 to 8% | 54% | |

The Usurer swings the Concord's battles by about 40 points; the Daimyo moves the Clans' by about 4. It isn't his abilities (with the computer players' casting off the Clans still win 25% against him), nor the general's fall (without its panic the same 12 battles end the same way), nor the computer player sending its hero general into the front (holding him behind the line as a reserve made no difference, so it was not kept). Then each hero alone against three regiments on open ground, four fights each (a throwaway probe, not kept): at level 5 the two foot duelists, the Usurer and the Ronin, beat three regiments of Yari and Katana or Bone Pikes and Gravewardens in most fights; the mounted Daimyo falls to the spears in about 30 s; the Queen-in-Waiting falls in about 14 s and the Refractor in about 30. The computer players take the Daimyo, the Queen and the Refractor, but the Concord gets the Usurer; with the Ronin in the Daimyo's place, Clans v Concord was 50%. Making levels dearer (40% a level) didn't help (Clans v Concord 33%, Choir v Concord 8%).

**Prices by strength (Mario's choice, 2026-11-29):** the Usurer and the Ronin 900 at level 1, the Queen-in-Waiting and the Refractor 450, the rest 600. The same table after it:

| Pair | Heroes at 600 | Prices by strength | No heroes |
|---|---|---|---|
| Clans v Brood | 71% | 33% | 62% |
| Clans v Choir | 67% | 46% | 62% |
| Clans v Concord | 21% | 50% | 67% |
| Brood v Choir | 75% | 71% | 83% |
| Brood v Concord | 12% | 46% | 58% |
| Choir v Concord | 4% | 25% | 25% |

The Concord no longer runs away with it; the Clans now trail the Brood, whose cheaper Queen comes at level 9. The golden replay `field-heroes-1v1` was recorded before the prices (it keeps its level-5 Usurer); its test records the match afresh, with the Usurer at level 1.

**Taking command (docs/46).** A selected hero can be played from its own eye (F6, Settings > Take command): WASD, a sprint with stamina, blows, a guard, a sidestep, the abilities at the crosshair, and the army wheel. A fallen hero ends first person (the view sinks, then lifts to the map) and is revived at its building as before; press F6 again once it stands. The Guide's hero cards say how, and say plainly that a joiner on a slow link has a late hero.
