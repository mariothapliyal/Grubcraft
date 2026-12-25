# Omens

An Omen makes one thing different for a whole Conquest match, the same for everyone. The idea is DESIGN-18 in [next-level/design.md](next-level/design.md): the map and the seed change from evening to evening, the rules never did.

The host picks one in the lobby (**Omen**, beside the map's size). **None** is the default, so nobody meets one by surprise. **By lot** draws one that suits the map. The lobby says what the chosen one does; the loading screen and the news at the start of the match say which it is.

| Omen | What it does | Suits a map with |
|---|---|---|
| Long Night | Half past five in the morning, and the clock stands still: dark by the rules, light enough on the screen to play by (midnight was tried and was close to black) | any |
| Hungry Rivers | Spring all match, every spell of weather is rain, of varying strength | running rivers |
| Dry Year | High summer all match, fair weather | any |
| Heavy Breath | Gut Fog at Heavy | any |
| Restless Titan | Titan Events on; Tremors at 6, 14 and 22 minutes (Standard tempo) in place of 12, 24 and 36 | Bloodseeps |
| Free Year | Mercenary companies ask half their fee and half their upkeep | 384 tiles or more a side |
| Old Friends | Every hamlet starts at liking +35, which is Friendly | hamlets |
| The Hunt | Each camp but the Old Mouth has one more regiment (up to 4) and half as much Grub and Marrow again; an item, where it has one, is a tier better (up to 3) | camps |

An Omen wins over the lobby setting it touches (time of day, weather, seasons, Gut Fog, Titan Events). One that finds nothing to change on the map is not played, and the loading screen says so.

No unit's numbers and no price a player pays at home change under any Omen.

## Real use

- **Long Night.** Sight is short all match, so one scout sees little: send several. Torches give light and give the regiment away, so an army marches dark and lights up to fight. Archers and engines lose range as they do on any night; walls and towers see no further than the troops.
- **Hungry Rivers.** The rain fills the rivers and shuts the fords, to siege engines first. A regiment can go round; an army needs a bridge, queues at it, and whoever holds it holds that side of the map. Rain also damps fire, which costs the Ember Clans something. Drawn bridges and dams work as ever.
- **Dry Year.** Low rivers open more ways across, so a base behind a river is less safe, for a column and for engines alike. Dry woods burn fast: don't camp an army in them.
- **Heavy Breath.** Four banks drift over the low ground. Small raids get through; a large army in a valley is ambushed more easily.
- **Restless Titan.** The first Bloodseep opens before most armies are large, so it is fought for with what there is. Idle troops still step off a site as it opens.
- **Free Year.** A company costs about what an opening regiment does, so the first fights come sooner. A company still belongs to one player at a time and can be outbid.
- **Old Friends.** Hires, rumours and trade are open from the start. Friendship is over with the first wrong: a hamlet that remembers an attack, a sack or a robbery thinks of that player as it would without the Omen, so an attack makes it Hostile at once and the others Wary.
- **The Hunt.** Lairs already have four regiments and only pay better. Any other camp needs one more regiment than usual to clear at a fair price. Its post is laid out by the same code, so the larger camp stands on open ground like the others.

Computer players need nothing new: they already read the dark, the weather, the fords, the fog, camps, companies' prices and hamlets' stances.

## How it is built

- `gc_ui::omens`: the names, the texts and the lobby's choice (`LobbySettings::omen`, sent as one byte, since protocol 73).
- `gc_game::omens`: which Omen a match has (`of`), and what it does to the sky (`sky`), the living land (`settle`) and the plan (`change`). Every machine works it out from the settings, the map and the seed, so nothing else is sent.
- `gc_sim::omens::OmenRules`: the three numbers the simulation did not have (Tremor times, the companies' percent, the hamlets' first liking), in `ConquestSetup`. Their defaults are the usual rules, and the state hashes other values only, so matches with no Omen play as before and the golden replays did not move.
- `Sky::year_from`: a match can begin in another season than spring.
- Replays keep all of it (format 84); older ones read as having none.

## Checks

- The stress scenario `omens` sets up all eight as the lobby would and reads each effect back from the match.
- Computer players against each other: each Omen on one map, and None, Hungry Rivers and Old Friends on four more seeds. No match got stuck: on the four seeds they ended at 23 to 31 minutes, against 23 to 26 with none.
- `AI_OMEN=long-night` (or any name) plays `conquest_ai_watch` under one.
