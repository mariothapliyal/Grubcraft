# 51 · Research

Wave 6c of [50 · The next level](50-next-level.md), finding [SIM-CONQUEST-2](next-level/sim-conquest.md). The Clans' Forge and the Choir's Harmonics Lab were sold for 175 Grub and did nothing. Now each faction has a place to study, three lines of three levels, and one choice at tier 3 that shuts the other out.

All of it is **first-pass numbers for Mario to look at**. No existing price or stat changes. A side that never researches plays as it did.

## What a player sees

- Select the building that studies (table below). Its card has a button for each line's next level and, at tier 3, the two choices. A greyed button says what is missing.
- One study at a time in a building, and no line twice at once. It is paid for at the start. Call it off for three quarters back, as a building's upgrade is; a building that falls takes its study with it and gives nothing back.
- When a study lands, **every regiment that side has, and every one it raises later, has it at once.** Its panel shows the levels.
- A regiment that changes sides (a prisoner recruited, a company hired away) fights with what its new side knows.

| Faction | Studies at | Weapons | Armour | Nerve | Tier 3, one of two |
|---|---|---|---|---|---|
| Ember Clans | Forge | Folded Steel | Lacquered Plate | Way of the Vigil | Thunder of Hooves (charge) or Endless Quivers (volleys) |
| Brood | Chrysalis Chamber | Barbed Limbs | Thickened Chitin | One Mind | Quickened Blood (pace) or Knitting Flesh (mending) |
| Shard Choir | Harmonics Lab | Keener Edges | Tempered Lattice | Steady Pitch | Split Harmonics (volleys) or Living Lattice (mending) |
| Carrion Concord | Guildhall | Sharpened Terms | Bone Indemnity | Binding Clauses | Hostile Takeover (walls) or Limited Liability (flanks) |

## What each does

| Study | Effect | Where it works |
|---|---|---|
| Weapons, a level | +8% damage from blows and volleys | after a veteran's rank (each rank is +10%) |
| Armour, a level | 6% less damage from blows, volleys and towers | on regiments, not buildings |
| Nerve, a level | breaking point 3 lower | as a veteran's rank does (5 each) |
| Charge | the charge bonus is a quarter larger | on the regiment that charges |
| Volleys | reloads 15% sooner | bows, guns and glass, against regiments |
| Pace | marches 8% faster | adds to a march power's |
| Mending | a resting regiment's wounded regain 1 hit point every 5 s | out of a fight; not on top of a healer's |
| Walls | half again as much damage to buildings | every regiment, engines too |
| Flanks | hits from the side and rear do 1.2 and 1.4, not 1.4 and 1.8 | as Gravewardens have (they gain nothing) |

Armour turns a tower's shots too. Fire, falls and hero abilities pass it by.

| Level | Tier | Weapons and Armour | Nerve | Seconds |
|---|---|---|---|---|
| 1 | 1 (the Brood's chamber needs 2) | 100 Grub, 25 Marrow | 75, 25 | 45 |
| 2 | 2 | 175, 75 | 125, 50 | 60 |
| 3 | 3 | 250, 125 | 175, 100 | 75 |
| The choice | 3 | 250, 150 | | 90 |

Everything for one side costs 1,650 Grub and 775 Marrow. All three weapon levels are worth about a quarter more damage, a little less than a regiment that has reached rank 3. That makes research worth its price from about six regiments up: one more regiment is better than Weapons 1 for an army of four.

## Real use

- **A small raid** (one to three regiments): a level is worth less than a fourth regiment. The raider buys troops, and the player who turtles buys levels. That is the choice the mechanic is for.
- **A line battle** (six to twenty regiments): both lines hold longer or shorter by the difference in levels. Two equal sides with equal levels fight as before, about as long: +8% damage against 6% less taken.
- **Column, wedge, brace, gates and bridges:** nothing about a regiment's size, place or pace changes except for Quickened Blood. A brigade marches at its slowest member's pace, and the whole side has it, so no formation comes apart.
- **On walls and in woods:** levels multiply what is there. Loopholes and Endless Quivers add up to 38% sooner.
- **Sieges:** a tier 1 Forge or Lab in a fortress plan works for the defender from the first minute. Hostile Takeover helps a side without engines against gates, and engines a little.
- **Power:** the Harmonics Lab stops its study while its power is cut, as its Assembly does. The study goes on when power returns.
- **Haste:** Overclock on a Lab speeds its study.
- **Heroes and creeps:** a hero's blows gain from Weapons and Armour; creeps have no research.
- **Seeing it:** a selected enemy regiment shows its levels, as it shows its rank.

## How it is built

- `gc_sim::research`: the table (`ResearchStats`), what each side knows, what each building studies, and the packed `lore` each regiment carries (set every tick from its owner's, so a change of side needs nothing else).
- `Command::Research { structure, item }`; `Command::CallOff` stops a study; `Event::Researched`.
- `data/rosters/*.ron` `research:` lists, baked to `ResearchRecord`.
- Computer players (`gc_ai/src/conquest/steward/study.rs`): build the place at tier 2 with an army standing, study what their army is made of, and take the tier 3 choice that fits it.
- Tests: unit tests for payment, refund, order of levels, the exclusive choice, power cuts and collapse; a golden (`conquest-research-1v1`); the stress scenario `research`.
