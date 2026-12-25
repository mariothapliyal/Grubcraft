# 52 · Fallen standards, and seven more abilities

Wave 6d of [50 · The next level](50-next-level.md): finding [DESIGN-20](next-level/design.md), the second part of DESIGN-1, and a draw when nobody is left. Rules in `gc_sim::standards`, `gc_sim::tricks` and `gc_sim::verdict`.

All of it is **first-pass numbers for Mario to look at**. No existing price or stat changes, but abilities that the unit cards already promised now do what they say, so units that have one are stronger than they were.

## Fallen standards (Conquest)

A veteran regiment killed to the last man is not all lost.

| | Rule |
|---|---|
| Leaves one | a regiment of veteran rank 1 or more, wiped out, that its side can raise again: not a hero, worker, trader, engine, hired company, recruited prisoner or anything summoned |
| Taken up | by itself, by the nearest regiment standing still and out of a fight within 4 tiles, one each, whoever's it is |
| Carried | at the bearer's own pace, until it breaks, dies or comes home. Then the standard lies there |
| Home | within 8 tiles of a finished main or training building of the bearer's side |
| Your own, or an ally's | the next regiment of that kind its owner trains starts with the fallen's rank. An evolution counts as the kind it cocooned from. Up to 8 wait, the highest first |
| An enemy's | hangs as a trophy: every regiment of the side that hung it has a breaking point 1 lower, and up to 3 count |
| Rots | after 240 s on the ground in all. 32 at most lie or are carried at once |

**Why rank 1 and not 2.** The plan said rank 2 and up, so that the field isn't littered. In a 20-minute match of four Generals, 108 regiments were lost, 12 with a rank and only 2 of those with the second. At rank 1 a match has about one every two minutes.

**Why the bearer isn't slowed.** The plan had it march at a walk. A brigade marches at its slowest member's pace, so one standard would slow a whole army that was only passing.

**On screen:** a planted standard in its side's colour with a ring under it, a dot on the minimap, a hover text that says what it is worth, a smaller one behind its bearer, a line on the bearer's card, a note on the train button when a rank waits, and news when one falls, is taken, comes home or is hung. Your own are always known. Others are shown as last seen, as Shrines are.

**Computer players:** the Pilgrim sends a regiment for a standard near its army before it looks at Shrines, and a bearer walks home when nothing presses. Four Generals on the Four Teeth, 24 minutes: 17 fell, 22 pick-ups, 8 brought home or hung.

### Real use

- **One rider or a raid of three:** the quickest way to win one back. It takes a second of standing beside it, with no enemy in contact, so a rider can't snatch it out of a fight.
- **A line battle (six to twenty regiments):** whoever holds the field when it is over gets what lies there without an order, as each regiment that stands within 4 tiles takes one. The rest wait for a second walk past.
- **After a grand battle:** at most 32, one a regiment. An army marching home brings all it carries within 8 tiles of the hall as it arrives; it need not stop there.
- **Column, brigade, wedge:** nothing about size, place or pace changes, so no formation comes apart, and a bearer passes gates, bridges and fords as it did. One on a wall can't take one up.
- **At a gate or on a bridge:** a standard blocks nobody. It lies under everyone's feet until the fight is over.
- **In a river:** it lies where the regiment died, a ford too. It doesn't drift.
- **Bearer killed on the way:** it lies there with the time it had left, so a chase can go to and fro, but not for ever.
- **Team games:** an ally may bring yours home, to his own hall. You get the rank.
- **The captor's gain is small on purpose** (3 points of breaking point at most, one level of a nerve study), so that the winner of the first fight doesn't run away with the match. The owner's gain is a rank he had already earned.

## Seven abilities that now work

They are used by the troops themselves: no button, as the 21 before them.

| Unit | Ability | What it does |
|---|---|---|
| Chitin Guard | Hunker | after 3 s standing where it was put, out of a fight: +20 melee defence, until it marches or attacks |
| Shellbacks | Root | the same: +25 melee defence and 6 tiles more range |
| Reclaimer | Digest | eats a corpse every 0.5 s within 2 tiles, 2 Grub each. Idle, it goes to corpses within 10 tiles unless an enemy is within 16 of it or it was told to hold |
| Mausoleum Engine | Interment | with an enemy within 30 tiles, raises up to 8 corpses within 10 as Bound Dead for 30 s, every 15 s |
| Harmonic Walkers | Sonic Pulse | as they meet the enemy, every 25 s: those within 8 tiles before them lose 6 morale and 20 melee defence for 5 s, and all but the heavy, heroes, those on walls and those told to hold are thrown back 3 tiles |
| Glass Striders | Phase Charge | ordered to attack a regiment, they leap the last 3 to 10 tiles into a full charge, every 30 s. Not through walls or friends, nor onto braced spears |
| Broodmother Bulk | Larva Sac | its shots burst over 2 tiles at half strength, friends too, and hatch Spawnlings there for 20 s |

**Real use.** *Digging in* pays the side that got there first: a line of Guards at a gate or bridge head is hard to shift head-on, and is out again the moment it follows up. An attacker shoots it, or goes round: nothing is added against volleys or on the flank. *The pulse* opens a line for the charge behind it. Thrown men land where they can stand, never in water, a wall or a friend. *The leap* gets riders past the last volley, and braced spears stop it as they stop any charge. *Sacs and corpses* work on open ground, and a raised regiment takes its place beside the one that raised it. In a Field Battle nothing hatches from a sac, as armies there are bought.

## Nobody left

A battle in which both sides had lost everyone went on for ever. Now it is a draw: ten seconds after the last regiment of both is gone, or a minute after only broken ones are left.

## Checks

- `gc_sim`: `tests/tricks.rs`, `standards_tests.rs`, `tests/verdict.rs`.
- Stress scenarios `standards` (home, trophy, a dead bearer, four Generals) and `signatures` (each ability on the real units).
