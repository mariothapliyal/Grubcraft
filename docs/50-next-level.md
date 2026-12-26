# 50 · The next level

Mario's call, 2026-12-22: go through the whole codebase end to end, write down how it works, then take the game to another level in performance, quality, mechanics and clean code. "Everything that can be done plan it document it, spec it out, and do it."

This is the plan. It comes from reading all of `main` at `4827c14` (about 330,000 lines) and from fresh benchmark runs on that commit.

- **How the code works today:** [the codebase, area by area](codebase/README.md).
- **Every finding, with its evidence, change and check:** the ten files in [next-level/](next-level/). The IDs below (AI-2, RENDER-1...) point into them. Line numbers there are as of `4827c14`.
- **What is built so far:** the [Progress](#progress) table at the end.

## Where the game stands

Measured on a 4-core cloud container at `4827c14`. A player's machine is faster, but the shape is the same.

| Run | Typical | p99 | Worst |
|---|---|---|---|
| Grand battle, one simulation tick | 0.94 ms | 2.66 ms | 12.7 ms |
| Six-player Conquest, one simulation tick (768 tiles) | 1.34 ms | 3.91 ms | 6.5 ms |
| Six Generals, 20 minutes: their thinking, per tick | | 0.85 ms | **799 ms** |
| Four Generals, 20 minutes: their thinking, per tick | | | **781 ms** |

A 60 fps frame is 16.7 ms, and today the simulation, the computer players, the network and the drawing all take turns inside it. So the simulation itself is in good shape, and the freezes come from elsewhere: one planner can stop the picture, and every joiner's match, for most of a second.

The four themes of the read:

1. **The engine is ahead of the game.** The deterministic core, networking, replays and renderer are strong. What a player meets on top of them (interface, feedback, controls, feel) is years behind.
2. **The game describes more than it does.** The Guide lists about 39 troop abilities, class counters and four flying regiments that the rules do not have, and sells two buildings that do nothing.
3. **The computer plays one trick.** One army, one battle, no retreat, no faction powers for two of the four factions.
4. **A few hot spots spoil a fast engine.** They are small, known and fixable.

## Standing rules for this plan

- No unit or economy number changes. New rules that shift balance are measured with the balance tournament and reported; Mario decides any retune.
- Not proposed, because Mario turned them down: supply lines, faction signature rules, learning replays, named commanders, a travel-distance economy, fatigue, dearer barracks, less starting Grub.
- Paused by Mario, and left paused: Siege's presentation stage and what is left of the water engine.
- Simulation work is bundled, one pull request at a time. Every pull request passes the pre-PR check, `/simplify` and an Opus code review.

## Wave 1: no more freezes, and nothing that lies

Small, safe, and felt at once. None of it changes how a battle plays out.

### 1a. The computer players stop freezing the match (AI-2, AI-6, AI-10, AI-11, AI-12)

Every General looks for a bridge on its first think, tries up to 1,287 shapes, and throws the answer away when its base is not cut off by water. All six do it on the same tick.

- Search only when the base is cut off. Try the shortest shape first and stop at the first that fits.
- Work out which ground is joined to which once per map, and share it between the minds.
- Give each mind its own turn, so the slow planners never fall on one tick together.
- Time each planner by name in `match_speed`, with a ceiling that fails the check, so this cannot creep back.

**Real use.** A base on an island still gets its bridge, at the same place as today, within the first half minute and long before the side can pay for it. A General seated for a player who drops out mid-match no longer stops the host.

**Done when** the worst thinking tick of a 20-minute six-General match is under 16 ms in the container (it is 799 ms today).

### 1b. Draw the men you can see (RENDER-1, RENDER-2, PRESENTATION-1, PRESENTATION-4, GAME-APP-12)

- A man behind the camera whose shadow cannot reach the screen is posed in full detail today. Test the shadow he casts, not the square he stands in, and pick his detail by how far he is.
- The posing budget holds about 2,300 close men. Past it, walls and buildings vanish first and the nearest men lose detail before the far ones. Turn that round: buildings are kept, the farthest men get coarser first, and the frame says what it dropped.
- Men no camera can see skip their full animation, but keep walking so they are in place when the camera swings to them.

**Real use.** Six armies at one gate: the wall stays, the front rank stays sharp, the far reserve gets coarser. Turning the camera quickly onto a battle never shows men sliding or popping into place. First-person hero view has men within arm's length on all sides, so near men are always kept.

**Done when** `--gpu-times` and a frame-time trace show the saving, and screenshots from the same seed and tick match except in the far ranks.

### 1c. Bugs you would trip over (GAME-APP-4, -7, -8, -9, UI-4, UI-6, INFRA-1, INFRA-7, PRESENTATION-6)

- `Tab` gives you the enemy's side and sight in a match against the computer, `L` shows its plans, `C` rolls the credits mid-battle. They become sandbox-only.
- The host drops a friend who loads slowly after 3 seconds. Loading gets its own, longer limit.
- An armed order (attack, a spell) is lost when the mouse touches the window edge. It stays armed.
- The Execute confirmation carries over to the next match. It clears.
- Health and morale bars lie for monsters, heroes and troops that never rout. They read the real value.
- The fog lets you see and hear bodies, arrows, crows and fighting you should not know about. It stops.
- One oversized message from a joiner can freeze a match. It is refused.
- Releases stop being blocked by one slow Windows build machine.

### 1d. The Guide tells the truth (DESIGN-1, -2, -5, SIM-CORE-1 stage 1, SIM-CONQUEST-2 quick fix)

Every ability in the rosters gets a `built` mark. The Guide and the Unit viewer show the rest under "Planned", drop the counter multipliers nothing applies, and correct the twelve hero cards and the four "flyers". The build menu greys the Forge and the Harmonics Lab with the reason. A test holds the mark to a real rule. Each ability turns from "Planned" to built as wave 6 lands.

## Wave 2: the frame is only the frame

### 2a. Split `main.rs` (GAME-APP-18, -20)

13,292 lines and one struct of about 170 fields. Fourteen moves, each a pure move with no change in behaviour. First, because everything after it touches this file.

### 2b. Twin worlds: the match runs on its own core (GAME-APP-1, SIM-CORE-2, SIM-CORE-5, SIM-CONQUEST-7)

Two identical simulations get the same orders, so they stay identical. The picture reads one while a worker advances the other; when the tick is done they swap. None of the 1,174 places that read the world change.

- `World` becomes cloneable, so a twin can start from any moment.
- One `Match` object owns both worlds, the minds and the recorder, with `submit`, `poll` and `front`.
- The tick moves first, then the minds.
- Tests and headless runs keep the in-line path. Debug builds compare the twins' hashes, which is a free check for desyncs.

**Real use.** Online, a host whose computer players think hard no longer delays everyone's turn. At 4x speed or when catching up after a stall, the worker runs several ticks before it swaps. A single-core or busy machine falls back to the in-line path. An order still lands on the same tick as before and shows at most one frame later.

**Done when** no frame of a six-player match waits on a simulation tick or a mind, and every golden replay gives the same hashes through the twin path.

### 2c. Save and continue (SIM-CORE-3, GAME-APP-2, INFRA-2, DESIGN-9)

The game already records every match once a minute and can already rebuild a world from a recording. What is missing is the lobby's settings in the file, a recorder that carries on, and a button.

- **Continue** on the main menu, with a progress bar. Computer players come back at their own level.
- A crash costs at most a minute.
- Online: the host's Continue opens the same lobby and friends come in through the rejoin that exists.
- Limits, said on the button: a save belongs to one build, and a long match takes 10 to 40 seconds to load.

**Real use.** A one-hour match over two evenings. A host whose machine dies: another player continues from their own recording. A match that was already decided does not offer Continue. The updater warns when a match is unfinished.

### 2d. Loading that moves (GAME-APP-3, -5, UI-16)

Match loading, Watch and Restage go to a worker behind a loading screen with the map, the sides and a tip. The window never stops answering.

## Wave 3: it plays like a modern strategy game

The world already looks finished. The interface does not, and that is most of the distance to a commercial game.

| Item | What the player gets | Spec |
|---|---|---|
| 3a | Real type: smooth fonts at every size, drawn portraits and icons in place of one tiny pixel font and letters | UI-1 |
| 3b | A news feed, an objective banner, and a line that says why an order was refused | UI-2, UI-7, GAME-APP-22 |
| 3c | A minimap you can read: land, fog, buildings, camps, pings, the camera's view, orders and queued orders from it | UI-3 |
| 3d | The hands of the genre: double-click selects all of a type on screen, control groups shown and clickable, Tab steps through the types in a selection, several barracks take one order | UI-5, GAME-APP-6 |
| 3e | A plate over every regiment: whose it is, what it is, strength and nerve, hidden when far | UI-9, PRESENTATION-8 |
| 3f | A camera with weight: eased panning, zoom to the pointer, saved views | GAME-APP-10 |
| 3g | Key rebinding, colour-blind palettes and high-contrast banners that work, settings in pages | UI-12, -13, -14, GAME-APP-11 |
| 3h | The first ten minutes: one button from the menu to a fair match, the lobby opens on Conquest and remembers | UI-8, -17, DESIGN-10 |

**Real use.** All of it has to hold with 40 regiments selected, six colours on screen, a 1280 by 800 laptop, a 4K screen at 200%, and a match already ten minutes old.

## Wave 4: the battle looks and sounds like a battle

None of this touches the rules.

- **Moves flow into each other** instead of snapping (PRESENTATION-2). The engine blends poses already; battles do not use it.
- **You can see an order.** Braced spears drop, shield walls close, archers draw and loose in ripples (PRESENTATION-3). Feet keep pace with the ground (PRESENTATION-7).
- **A battle of thousands sounds like one** (PRESENTATION-5).
- **Much bigger battles at the same frame rate:** far meshes made for the distance (RENDER-3), the ground's material kept in map space (RENDER-4), the settled dead and the buildings drawn from a still buffer (RENDER-5), leaner shadows (RENDER-6), posing (RENDER-7) and instances (PRESENTATION-11 to -13).
- **A benchmark for the picture,** so it cannot quietly get slower (PRESENTATION-14, GAME-APP-13).

## Wave 5: an opponent worth beating

No cheating and no free resources. It sees what its side sees and pays what you pay.

- **It retreats.** A beaten Conquest army draws off in good order, holds at its towers and comes back (AI-1). Today it says it is falling back and then dies where it stands.
- **It uses its powers.** Clans and Choir have never cast one (AI-3).
- **It does two things at once.** It answers a raid with enough men, not with everyone (AI-4), and its workers run (AI-8).
- **It respects towers** (AI-7), shuts its gate and aims its towers (AI-15), and saves its heroes' spells for the moment that matters (AI-17).
- **An allied computer player answers your pings** (AI-9, DESIGN-7).
- Relieving a tired line and keeping a second one (AI-5) were built, measured over 400 battles each, lost more than they won and were taken out ([18](18-ai.md), "Tried and dropped").
- Each step is measured against the version before it over 48 games, and by the balance tournament.

## Wave 6: the rules the game has been promising

Simulation work, bundled, each bundle with its stress scenario, a computer player that uses it, and a tournament run.

### 6a. Things that do not work as they should (SIM-CORE-4, SIM-MOVE-1, SIM-MOVE-4, SIM-CONQUEST-6, SIM-CONQUEST-12)

- Attack-move turns into a plain march, without a word, for a player's 33rd regiment and beyond. A legal army is 40.
- A chase never looks for a new way, so pursuers walk into the cliff their quarry went round.
- An attack-move turns aside for enemies it can never reach.
- A Choir regiment moved by Phase Shift still counts as standing on the wall it left.
- Broken men run away from what they see, not home, though the design has always said home (SIM-CORE-6).

### 6b. Every troop gets its trick (SIM-CORE-1, SIM-CONQUEST-1, DESIGN-6)

A table of effects (when, who, what, how long) read by the systems that exist, then the abilities the rosters describe, in slices: passives, then auras, then casts. The four scouts see further. The Guide's "Planned" marks turn off one by one. No stat is edited. Balance moves anyway, so every slice comes with its tournament table.

### 6c. Research (SIM-CONQUEST-2)

The Forge and the Harmonics Lab get their purpose: three lines of three levels a faction, and one choice at tier 3. Costs are first-pass numbers for Mario to look at.

### 6d. New things to do on the field

| Idea | In a sentence | Spec |
|---|---|---|
| The Heart keeps its count | One man stepping on the Titan's Heart stops the clock instead of wiping a three-minute hold | DESIGN-3 |
| Relieve the line | A fresh regiment takes over a fight and the tired one walks out through it | DESIGN-13 |
| Read the ground | Armies leave tracks that a scout can read: how many, which way, how long ago | DESIGN-14 |
| Raise the standard | Plant a banner that routed men rally to and enemies want to take | DESIGN-20 |
| Omens | The match warns of what the Titan is about to do, and you can prepare | DESIGN-18 |
| The Titan wakes | Late in a long match the ground itself starts to end it | DESIGN-15 |
| Two crowns, one army | Two friends share a side: one commands from above, one fights as the hero on the ground | DESIGN-12 |

Each has its own "real use" section in [next-level/design.md](next-level/design.md). They come after 6a to 6c, because a new rule on top of a broken one is wasted.

## Wave 7: lighter, faster to work on

- The art leaves the executable: the Mac download halves and a code-only update is 10 to 20 MB (INFRA-3).
- Maps grow two to four times faster (INFRA-6) and stop resembling each other (INFRA-5).
- Network turns stop depending on the frame rate (INFRA-4), and rejoin survives a new address (INFRA-9).
- CI drops from over half an hour to about twenty minutes (INFRA-8).
- The big files are split along the seams they already have (SIM-CORE-14, SIM-MOVE-11, AI-20: done), and nonsense orders get a fuzz test (INFRA-13).

## Progress

| Step | State | Pull request |
|---|---|---|
| Read the whole codebase, write the area pages and this plan | done 2026-12-22 | #508 |
| 1a. Computer players stop freezing the match | merged 2026-12-22: worst tick with six Generals 623 ms to 9.8 ms | #509 |
| 1b. Draw the men you can see | merged 2026-12-22: far armies thin out instead of vanishing, men off screen are not animated | #509 |
| 1c. Bugs you would trip over | merged 2026-12-22 | #509 |
| 1d. The Guide tells the truth | merged 2026-12-22 | #509 |
| 2a. Split `main.rs` | merged 2026-12-23: 13,292 lines to 3,400 and nineteen files, each a pure move | #510 |
| 2b. Twin worlds | merged 2026-12-23: the match plays on a thread of its own, a replay jump plays on a thread, and every golden plays through a twin in CI | #511 |
| 2c. Save and continue | merged 2026-12-23: offline, Continue goes on from the newest unfinished match (the online lobby for it is left) | #511 |
| 2c, the rest. Going on with friends, and several saved matches (INFRA-2, -9) | built 2026-12-26: anyone who was in a match can host it again from their own recording, a Saved matches screen, and a place that survives a new address | #541, in #553 |
| 2d. Loading that moves | merged 2026-12-23: every match is made behind a loading screen with a tip and Cancel where it can be called off | #511 |
| 3a. Real type (UI-1, first two of three stages) | merged 2026-12-23: Grenze titles and Fira Sans Condensed text on every screen; portraits and pictures still to come | #510 |
| 4. Moves flow into each other, and you can see an order (PRESENTATION-2, -3, -7) | merged 2026-12-23 | #510 |
| 7. The art skips the compiler (INFRA-3, first step) | merged 2026-12-23: a release build went from about 7 minutes and 10.5 GB of memory to under 4 minutes and 2 GB; the art is still in the executable | #511 |
| 6a. Things that do not work as they should, and broken men who run for home (SIM-CORE-6) | built 2026-12-23: chases look for a new way, a whole army can attack-move, nobody marches at an enemy they cannot reach, a regiment phased off a wall is off it, a returned creep forgets your orders | #512 |
| 5. An opponent worth beating (AI-1, -3, -4, -7, -8, -13, -15, -17) | built 2026-12-23: a beaten army gets home, the Clans and the Choir use their powers, the Choir sings, a raid is met by a guard, workers run, towers and gates are worked, heroes cast where it counts | #512 |
| 5. A computer ally answers your pings (AI-9) | built 2026-12-23: it attacks, comes to help or scouts where you ping, or says why not, online and offline | #513 |
| 3a. Portraits (UI-1, last stage) | built 2026-12-23: every unit, hero, building and site has one, baked from the game's own models | #513 |
| 3b. News, objectives and refusals (UI-2, -7, GAME-APP-22) | built 2026-12-23; an order that goes nowhere still says nothing in some cases | #513 |
| 3c. The minimap (UI-3) | built 2026-12-23: land, fog, buildings, orders from it, and a large map on Shift+M | #513 |
| 3d. The hands of the genre (UI-5, GAME-APP-6) | built 2026-12-23: select by type, a group bar, Tab between types, several buildings at once | #513 |
| 3, part two. Plates, grid buttons that explain themselves, islands at the screen's foot (UI-9, -10, -11, PRESENTATION-8) | built 2026-12-23: a plate over every regiment, buttons that say what is missing, and a minimap, tray and grid with the field between them; the economy is always whole at 1280 wide | #515 |
| 3f. A camera with weight (GAME-APP-10) | built 2026-12-23 | #513 |
| 3g. Colour-blind palettes, banners, settings in pages (UI-12, -13, GAME-APP-11) | built 2026-12-23; rebinding the keys (UI-14) built 2026-12-24 on the Controls page | #513, #522 |
| 3h. The first ten minutes (UI-8, -17, DESIGN-10) | built 2026-12-23: Skirmish from the menu, a lobby that remembers, a welcome card, tutorial rings | #513 |
| 4. A battle of thousands sounds like one (PRESENTATION-5) | built 2026-12-24: loudness that grows with the battle, marching, hooves, crowd and rumble, charges that crash, volleys that ripple | #513 |
| 4. What stands still is drawn as standing still, and men have shadows at their feet (RENDER-5, PRESENTATION-9) | built 2026-12-24: the settled dead and the buildings are posed once, no longer every frame | #514 |
| 4. Far soldiers are light (RENDER-2) | built 2026-12-24: far models of few triangles for every unit | #515 |
| 6b, first part. Twenty-one troop abilities work by themselves (DESIGN-1) | built 2026-12-24: fear, healing, acid and spores, bursting rockets, paid demolition and more, as the rosters describe them; computer players train and keep healers | #519 |
| 6c. Research (SIM-CONQUEST-2, [51](51-research.md)) | built 2026-12-24: three lines of three levels and a great work at tier 3 for every faction, priced in what each has to spare; computer players study what suits their army; the regiment card names abilities and studies | #521 |
| 6d, first. The Heart keeps its count (DESIGN-3) | built 2026-12-24: a contested hold waits, an empty one runs back; 43 of 48 four-player General matches end by minute 45, up from 35 | #521 |
| The Titan's Heart is a model (first of the Conquest landmarks), and workers say what they are at | built 2026-12-24: a beating heart in place of two boxes, dark before it opens, the holder's colour while held ([25](25-scenery-models.md#the-titans-heart)) | #522 |
| Read the ground (DESIGN-14) | built 2026-12-24: armies leave tracks a scout can read on ground in sight ([35](35-ground-marks.md#tracks)) | #523 |
| Models for the other marks of a Conquest map: the Shrine, the rally flag and the frontier sites | built 2026-12-24: seven small models in place of boxes and bare rings, lit in the holder's colour or dark once taken | #523 |
| 6b, second part. Seven more troop abilities (DESIGN-1) | built 2026-12-24: digging in, eating the dead, raising them, the pulse, the leap and hatching sacs ([52](52-standards.md)) | #524 |
| 6d. Raise the standard (DESIGN-20) | built 2026-12-24: a veteran regiment wiped out leaves a standard that is brought home for its rank or hung as a trophy; computer players fetch them ([52](52-standards.md)) | #524 |
| 7. Route links cost a seventh of what they did | built 2026-12-24: a six-player match runs on 32% fewer instructions, with the same outcome ([perf log](perf-log.md)) | #524 |
| Balance: the Choir starts with two Resonators, the Clans' Hands gather a little slower | built 2026-12-24, Mario's choice: three lopsided pairings down to one ([04](04-economy.md)) | #524 |
| Omens (DESIGN-18, [55](55-omens.md)) | built 2026-12-26: a lobby setting, None by default, that makes one thing different for a whole Conquest match; eight of them, or one by lot | #545, in #554 |
| The Titan wakes (DESIGN-15, [06](06-game-modes.md)) | built 2026-12-26 as its own commits: from minute 30 a hold of 2 minutes wins, from minute 36 of 1; each Heartbeat then shows the ground it heals. Over 96 matches of four Generals each, played with and without it, 2 were still open at 45 minutes instead of 12, and 15 instead of 24 went past minute 36. A computer army with one enemy left answers sooner at the Heart; making all of them do so, or give up raids once it wakes, did no better | #548, in #554 |
| Nonsense orders (INFRA-13) | built 2026-12-26: `gc_net/tests/nonsense.rs` plays every recorded battle with random and spoilt orders mixed in. It found one fault (a hand-over to a player who isn't there), fixed | #547, in #554 |
| Maps grow faster (INFRA-6, steps 1 and 2) | built 2026-12-26: the walks run on a ring of buckets, one thread a start; the land is the same tile for tile. The largest measured maps (768 tiles) take 3.8 to 4.2 s instead of 4.8 to 5.8 on four cores, and other large maps about 5% less, so the shaping steps are what is left | #547, in #554 |
| Net turns without frames (INFRA-4) | built 2026-12-26: a network match goes on by itself when no frame is drawn for two ticks (a minimised window). The host's turns come due on the clock and a thread of the network's own sends them, so a host that hitches for 0.9 s stops nobody ([11](11-networking.md)). A Mac is asked not to slow the game in a lobby or a match, seen or not (`gc_platform`'s `awake.rs`) | #549, in #554 |
| Shorter CI (INFRA-8, steps 2 and part of 1) | built 2026-12-26: Linux and Windows run the debug tests and the release checks as two jobs side by side (30 and 28 minutes before, about 17 and 23 expected); the `dev` feature runs only its own tests | #547, in #554 |
| Pleas ([56](56-pleas.md)) | built 2026-12-26: hamlets ask players for four kinds of help, and thank them or remember it | #550, in #554 |
| 7. The biggest files split (SIM-CORE-14, SIM-MOVE-11, AI-20) | built 2026-12-26: ten files of 2,100 to 6,400 lines cut into parts by what they do, each a pure move; the drawing files followed (`gc_render` lib, `buildings.rs`, `main.rs`), then the pathfinding files (`gc_sim` nav) | #562, #570 |
| The rest of waves 3 to 7 | planned | |
