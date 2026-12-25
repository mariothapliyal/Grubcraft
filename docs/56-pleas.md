# Pleas: what the hamlets ask

In Conquest a hamlet that has met you, and thinks no worse of you than Neutral, sometimes asks for help. Help it and it does something for you and remembers it. Ignore it and nothing is lost. The rules are `gc_sim::pleas`; every number here is a constant there.

| Plea | When | What to do | What you get |
|---|---|---|---|
| **Seed grain** | from 2:00, a creep camp within 40 tiles of the hamlet, nearer your main building than any rival's and reachable on foot (before 5:00 only camps of up to 3 regiments; never the Old Mouth) | clear that camp within 3 minutes | the grain lies there 20 seconds. Leave it: the hamlet fetches it and sends a Militia regiment with its first 3 minutes paid (60 Grub if you have no supply or room for it). Keep it: 100 Grub, and the hamlet remembers a robbery |
| **Guard** | from 4:00, a player it is Hostile to, or a roused camp, within 40 tiles | stand a fighting regiment on its green for 60 seconds in all, within 3 minutes | it trades with you at Friendly prices for 3 minutes, whoever else you guard meanwhile |
| **Lean winter** | from 5:00, its Marrow costs 25% or more above the usual, or it snows | send any gift within 2 minutes | the gift counts twice |
| **Toll** | from 7:00, a rival's army has stood within 12 tiles for a minute | be there within 2 minutes with none of that rival's fighters left within 12 tiles | it shows you that rival's nearest main building for as long as a rumour would, in place of any rumour of yours still showing (60 Grub if that rival has no base) |

- **One at a time.** You have one plea open at most, and 90 seconds pass before the next. None is asked before 2:00 or from 15:00 on, and none in Siege.
- **The same for everyone.** Several players can be asked, by the same hamlet too. An ally's troops count as yours for the camp, the guard and the toll, and an ally's gift answers a lean winter. Allies who were each asked are each thanked. No hamlet asks you to guard it from your own ally. If someone else clears the camp the plea lapses.
- **Memory.** Every plea answered is worth +12 liking and +8 trust (fading by half in 10 minutes, at most +30 and +25 in all). The other hamlets hear of it: +3 liking, at most +9. A plea that lapses changes nothing. Keeping the grain is a robbery at that hamlet, at its usual cost (the others don't hear of it).
- No unit's numbers and no price change, but the guard's thanks: for its 3 minutes that hamlet quotes you as a Friend, unless you turn it Wary.

## On screen

The asking is a news line with an alert at the edge of the screen, a mark of two yellow rings at the place, a yellow dot on the minimap, and a tooltip on the mark with what they want, what it brings and the time left. The hamlet's parley panel says it too. When the grain lies at the camp, a click on the mark puts a **Keep** button on the grid's first slot (`Command::KeepGrain`); a click on your own regiment standing there picks the regiment first, and a second click is for the grain; doing nothing is the friendly answer.

## Real use

- **One regiment.** It can stand guard alone if nothing dangerous is near. The green is the ground you hold for a sack, so a block of any width fits, and it may fight there while the time counts. It needs 60 seconds in all, not in one stand, so it can step out to meet a raider and come back.
- **An army.** Two to four regiments clear a small camp as they would for its prize, and the prize is still theirs. The place asked about can be walked to from the hamlet on the player's own side of the walls, so no plea sends an army over a broken bridge when it is asked. If a bridge falls or a gate shuts later, let the plea lapse: it is free.
- **Siege engines and workers** neither guard nor take toll: only regiments that fight count.
- **Workers and traffic.** The thanks come to the green. The Militia appears where hired Militia does and needs the same room; with the green crowded or an enemy on it, 60 Grub comes instead.
- **Toll.** Marching past a hamlet is not toll: a rival must stay a minute. Two armies facing each other over a green is the usual way this one arises, and it is answered by winning the ground, not by arriving.
- **Raiders.** A hamlet sacked while its plea is open forgets it. So does one that turns Wary of you.

## Computer players

Veteran and up answer. The Creeper takes the camp a hamlet named before nearer ones, if it would beat it cheaply anyway, and leaves the grain. The Pilgrim (one regiment lent from those waiting) stands guard, or goes to a hamlet whose toll-taker has walked off, one trip a plea and not while it knows of a rival's fighters within 20 tiles; it comes back when the base is attacked. Every level sends a gift in a lean winter if it has 300 Grub more than it is saving for. None of them ever keeps the grain, and none raids a hamlet that is asking for its help or owes it for a guard.

## How it is built

- `Hamlets::pleas`: at most one plea and one timer a player, and a one-byte counter for each hamlet and player for toll. It is hashed once anybody has been asked. Checked once a second.
- `Command::KeepGrain` (replay tag 79, order tag 77), replay format 85, protocol 74, `SIM_VERSION` 136.
- Events `PleaMade`, `GrainFound`, `PleaEnded`; deeds `Answered` and `KinAnswered`.
- The screen: `gc_game/src/plea_ui.rs`, the Keep button in `site_ui.rs`.

## Checks

- `gc_sim`'s `hamlet_sim_tests/pleas.rs`: each kind answered, lapsed, the grain kept, closed by a sack, no Militia without supply.
- Stress scenario `pleas`: the grain left and kept on a real map; six players asked at every hamlet of a Large map, twice, ending the same to the bit; computer players answering.
- `cargo test --release -p gc_game ten_matches_answered -- --ignored --nocapture`: ten matches of two Generals on three maps, at least six with a plea answered.
- Golden replay `conquest-pleas-1v1`.
