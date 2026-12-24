# DESIGN: the game as a whole

Audit of main at 4827c14, 2026-12-21. Read only; nothing was built or run, so every play or cost figure below that is not quoted from a report is an estimate and says so.
Owner's rules kept: nothing here changes an existing unit or economy number. Ideas marked "needs Mario's yes" add new rules.

## Top 5

1. **DESIGN-1 and 2: the Guide teaches a different game.** It lists class counters the battle never uses, about 38 troop abilities that do not exist, and dropped abilities on all 12 hero cards. Small to fix, first thing a new friend reads.
2. **DESIGN-3: one regiment stepping on the Heart for a second wipes a three-minute hold.** The likeliest reason 13 of 96 four-player games are still open at minute 45. One-line rule, copied from Siege.
3. **DESIGN-4: computer Clans and Choir never spend their meters.** Honor and Resonance fill and sit for the whole match. The Choir, the weakest faction, plays without its two powers.
4. **DESIGN-12: Two crowns, one army.** Two friends share a side: one commands from above, the other is the hero on the ground in first person. Nothing else on the market does this and most of the parts exist.
5. **DESIGN-13 and 14: Relieve the line, and Read the ground.** The two tactical moves the battle most lacks: a reserve that takes over a fight, and tracks that make scouting pay.

---

# Part A. Findings

### DESIGN-1 · The Guide teaches class counters the battle does not have
- **Kind:** bug (teaching), docs
- **Payoff:** big. New players choose armies from these lines, and the lines are false.
- **Effort:** S for removal, M with measured numbers. Risk low. No sim change.
- **Confidence:** CONFIRMED.
- **Evidence:** `data/guide/classes.ron:23` onward holds multipliers (Spear v Cavalry 1.5 at :30, Cavalry v Ranged 1.4 at :41). `crates/gc_game/src/guide_data.rs:1232` `class_links` prints them as "Strong against: Cavalry (x1.5)", and the test at `:1913` pins that text. `gc_sim::UnitStats` (`crates/gc_sim/src/lib.rs:460`) has no class and no code in `gc_sim` reads a multiplier. The file's own comment says the battle "does not apply all of it yet"; it applies none. Class only changes damage to buildings (`structures.rs:237`, `Breaker::percent`). `docs/05-combat.md:323` states the 0.7 to 1.5 multipliers as a rule.
- **Change:** delete the multiplier lines. Replace them with "How it fights", built from numbers the sim does use: braces or not, charge weight, reach, shield, range, morale class. Then add one headless table: every regiment against every class at equal points, 5 seeds each, in the Field Battle runner (`gc_match::play`); write "beats / even / loses to" into the Guide from that table, checked in CI batch so it cannot drift.
- **Verify:** the changed test reads the measured table; the batch job fails if a "beats" flips.

### DESIGN-2 · About 38 troop abilities and all 12 hero cards describe things that are not in the game
- **Kind:** bug (teaching)
- **Payoff:** big. A player who buys Oni-Bound for its Terror, or Spitters for their Acid, gets neither and is not told.
- **Effort:** S to hide, M with a guard test. Risk low. No sim change.
- **Confidence:** CONFIRMED by name and by effect for the list below.
- **Evidence:**
  - `guide_data.rs:1308` adds every roster `abilities:` entry as an ability card, through `ability_upgrade` (`:796`), with no "not built" mark. The Unit viewer shows the same text (`tools/gc_bake/src/viewer.rs:96`). The Guide's own `Ability` struct (`guide_data.rs:282`) does not read the `built` field that the baker already has for meter powers (`tools/gc_bake/src/rosters.rs:343`).
  - Text only: Fire Arrows, Kiai, Ride Down, Parthian Shot (volleys on the move are ruled out, `combat.rs:3517`), Rocket Salvo's burst and 10-tile minimum, Screaming Fire, Fire Pots, High Watch, Terror (four monsters), Bound Chains, Swarm Instinct, Hunker, Digest, Mending Ooze, Acid, Tunnel, the Burrowers' Ambush, Scything Arms, Root, Spines, Spore Bomb, Antennae, Larva Sac, Devour, Shatter, Refraction, Sonic Pulse, Phase Charge, Glint, Mobile Resonator, Tuning Fork, the Monolith's Sonic Beam bonus, Audit, Unfeeling, Repossess, Dread Light, Interment, Stitched Together.
  - `crates/gc_game/src/conquest.rs:193` `unit_of` passes on only the Hatches, Consumed, Burrows, BuildsOnly and Undead flags. Flying, AntiAir, Detector, Terror, DirectFire, FriendlyFire, SiegeOnly and Crystal are dropped.
  - Hero summaries still sell abilities dropped on 2026-11-22 (`docs/44-hero-abilities.md:101`): `data/guide/ember_clans.ron:442` (aura, duel), `:447` (Wind Cut), `:452` (ward, reveal); `brood.ron:398` (Royal Jelly, Pheromone Trail), `:403` (Gorge, Grow), `:408`; `choir.ron:355`, `:360`, `:365`; `carrion_concord.ron:404`, `:409`, `:414`. That is every hero.
  - "Flyers" walk. `data/guide/ember_clans.ron:124` says War Kites "see 18 tiles; only archers and other flyers can answer them". Every regiment sees 32 (`gc_sim/src/vision.rs:85`) and anyone can hit a kite.
  - `docs/quick-reference.md:278` admits this; the game does not.
- **Change:** give roster unit abilities the same `built` mark as meter powers; the Guide and viewer show unbuilt ones under "Planned, not in the game yet" or not at all. Rewrite the 12 hero summaries and the four flyer cards. Add a test: each ability marked built names a sim flag, stat, `Kit` or general rule; each hero summary mentions only names in its roster entry.
- **Verify:** that test; one screenshot of the Yumi and the Ronin cards.

### DESIGN-3 · Any touch resets the Titan's Heart clock to zero
*Built 2026-12-24, as below. Measured with `tier_survey` (48 four-player General matches, two sets of seeds): 40 to 42 end by minute 45, against 35 before; without research the rule alone gives 42.*

- **Kind:** quality (end-game)
- **Payoff:** big. Games end; the last ten minutes stop being whack-a-mole.
- **Effort:** S. Risk medium (victory rule). Changes sim behaviour: SIM_VERSION bump and re-bless. Needs Mario's yes.
- **Confidence:** the rule is CONFIRMED; that it causes the undecided games is LIKELY (a rerun of `tier_survey` with the change would show it).
- **Evidence:** `crates/gc_sim/src/verdict.rs:254-261`: `one_side(at_heart)` is `None` when enemies share the circle, and `(_, None) => None` throws the hold away. Standing alone restarts it at `now`. So one cheap regiment inside 6 tiles (`:46`) at one of the once-a-second looks costs the holder everything. Siege already pauses instead (`siege.rs`, module notes, "The last objective"). `docs/18-ai.md:685`: 13 of 96 four-player General games undecided at 45 minutes, 21 before the last AI fix.
- **Change:** contested: the clock pauses. Empty: it runs back at the speed it ran up. Taken by an enemy: it starts again. Show the paused clock in amber. DESIGN-15 builds the full end-game on top.
- **Verify:** unit tests beside `verdict.rs`; `AI_LEVEL=General AI_GAMES=48 cargo test --release -p gc_game tier_survey -- --ignored` before and after; stress scenario `titan`.

### DESIGN-4 · Computer players use only the Concord's meter
- **Kind:** quality (AI)
- **Payoff:** big. A friend who knows the faction sees the computer's meter sit full, and the Choir (52 wins of 192, the fewest) plays without the two powers it was given.
- **Effort:** M. Risk low. No sim rule change; recorded replays hold commands, so they stay green. Balance will move and should be measured.
- **Confidence:** CONFIRMED.
- **Evidence:** the only `Command::UsePower` in `gc_ai` is `conquest/steward/meters.rs:260`, inside `contracts()`, which looks for Raise, Hire and Foreclose. Rice Tax, Forced March, Banner of the Ancestors, Ancestral Return, Overclock and Phase Shift are built and never cast. The 12-04 playtest pictures show Honor standing at 40 and 46 of 100. `data/ai/personalities.ron` promises the Grand Chord a "Phase Shift defence". `docs/18-ai.md:230` lists Honor spending as the Steward's job.
- **Change:** add `edicts()` and `resonance()` beside `contracts()`, using `World::can_use_power`:
  - Overclock (20): the busiest production building with a full queue; in a battle, the artillery or the line's anchor.
  - Phase Shift (60): the main building or a Resonator under attack and the army more than 60 tiles away.
  - Forced March when the Marshal commits to an attack over 80 tiles; Banner when a battle's odds are 0.8 to 1.2 and the lines have met; Rice Tax when Honor is over 45 with no enemy near; Ancestral Return at 80 when defending.
  - Keep a reserve by personality, and let Recruits forget.
- **Verify:** a counter in `conquest_soak` (each faction casts each built power at least once in ten General games); the balance tournament.

### DESIGN-5 · Two buildings and two units that take your money and do nothing
- **Kind:** quality
- **Payoff:** medium. Removes 175-Grub traps from the first ten minutes.
- **Effort:** S. Risk low. No sim change if only the menu hides them.
- **Confidence:** CONFIRMED.
- **Evidence:** the build card lists every `buildable` (`crates/gc_game/src/conquest_card.rs:151`), so the Forge (`data/rosters/ember_clans.ron:233`, 175 Grub) and Harmonics Lab (`choir.ron:173`, 175 Grub) can be raised; there is no research. The Guide is honest about it (`data/guide/ember_clans.ron:145`), the build button is not: their `effect` text says "Researches weapon and armour upgrades" (`ember_clans.ron:241`). The Conductor (`choir.ron:660`, 120 Grub and 60 Marrow, both abilities unbuilt) and the Reclaimer (`brood.ron:552`, 75 Grub, both unbuilt) are weak fighters with no working skill; the AI refuses to train them (`gc_game/src/conquest_ai.rs:46`).
- **Change:** a `hidden_until_built` mark in the rosters that the card, the train menu and the Guide respect. Lift it when DESIGN-6 gives them a job.
- **Verify:** a card test per faction; `guide_data` tests at `:1753` and `:1939` change with it.

### DESIGN-6 · Give each troop its one real trick (needs Mario's yes)
- **Kind:** mechanic
- **Payoff:** huge. Today tier 2 choices differ in numbers only; this is what makes a Warcraft player say "I need those".
- **Effort:** L for a first eight (about half a day each with AI and tests). Risk medium: balance. Changes sim behaviour.
- **Confidence:** the gap is CONFIRMED; the balance effect is unknown until measured.
- **Evidence:** as DESIGN-2. Not in `docs/13` or the gaps file as a piece of work; `docs/05-combat.md:351` lists terror as "not yet". Mario turned down "faction signature rules" (`docs/14-decisions-needed.md:79`); these are the unit abilities already written in his rosters, a different thing, so ask first.
- **Change:** a `Trait` byte per unit, read by the systems that exist, no new per-soldier work:

| Trait | Hook that exists | Units |
|---|---|---|
| Terror: enemies within 10 tiles lose nerve, unless a hero of theirs is near | the general's lead radius in `morale.rs` | Oni-Bound, Colossus Maw, Monolith, The Insolvent |
| Ride Down: more harm to routers | the rout blow in `bodies.rs` | Mounted Samurai |
| Kiai: one shock at contact | ambush shock in `vision.rs` | Katana Samurai |
| Acid: target defends worse for 8 s | the off-guard timer | Spitters |
| Fire Arrows: can light woods and stakes at range | `fire.rs` | Yumi |
| Minimum range 10 tiles | target choice in `combat.rs` | Ember Rocket Cart |
| Far eyes: sees 44 tiles instead of 32 | `vision::SIGHT` made a unit value | War Kite, Drone-Moths, Skyglass, Lantern Wraiths |
| Anchor: becomes a Resonator while it stands | `power.rs`, `chords.rs` | Conductor |

  "Far eyes" turns the four walking "flyers" into real scouts without an air layer.
- **Verify:** one small-world test each, a stress scenario `signatures`, the balance tournament per trait so each can be dropped alone.

### DESIGN-7 · Computer allies cannot hear you
- **Kind:** quality (AI, social)
- **Payoff:** medium to big for a pair of friends against computers with a computer ally.
- **Effort:** M. Risk low. No sim change (the host's mind reads pings; its orders are ordinary commands).
- **Confidence:** CONFIRMED.
- **Evidence:** no use of pings in `gc_ai` or `gc_match`. Offline they are refused: "Pings are for network battles." (`crates/gc_game/src/match_kit.rs:21`, `:82`). `docs/13-roadmap.md` (M3 AI track) and `docs/08-ui-ux.md` (Communication) promise it.
- **Change:** pass allied pings (kind, place, sender, time) into `Sense`. "Attack": the Marshal adds weight to targets within 30 tiles for 90 s. "Defend" or "Help": the army answers if its odds there are fair. "Look": the scout goes. The ally says yes or no in one chat line. Allow pings offline when you have an ally.
- **Verify:** an arena test: a pinged target is attacked within 90 s in 9 of 10 seeds when odds are at least even.

### DESIGN-8 · Nobody knows whether an attacker can win an even Siege
- **Kind:** test
- **Payoff:** medium. Siege is a flagship mode with five hand-made maps.
- **Effort:** S (one hand run). Risk none.
- **Confidence:** CONFIRMED that no result is recorded; the outcome is open.
- **Evidence:** `docs/48-siege.md` stage 5b, "Survey results": all ten even General games ran to the clock. The attackers' supply cap then rose to 130% (commit 9833f45, `gc_sim/src/siege.rs:62`) and no rerun is written down.
- **Change:** run `STRESS=siege-survey` on a quiet machine and add the table. If attackers still take less than a third, raise the time a captured holding adds before touching army sizes.
- **Verify:** the table itself. Put the survey in the six-hourly batch.

### DESIGN-9 · "Continue this match" is nearly free
- **Kind:** quality. Save and load is already planned (docs/11, M6); this is a cheaper way to build it, not a new feature.
- **Payoff:** big. An hour-long match with friends survives a crash, a dinner or a dropped host.
- **Effort:** M offline, L for a network lobby. Risk medium. No sim change.
- **Confidence:** LIKELY. Parts CONFIRMED; reload time measured only for 1v1 replays (a 21 to 26 minute match replays headless in seconds; my estimate for an hour with six players is about 30 s).
- **Evidence:** every match is already saved once a minute as a replay (`crates/gc_game/src/replays.rs` module notes). `gc_match::restage::world_at` (`restage.rs:25`) plays a recording to a tick and hands back the world. `gc_match::cover` (`cover.rs:100`) already seats a fresh computer mind in a running match.
- **Change:** a Continue button on an unfinished replay: replay to the last tick behind a progress bar, seat people and minds, go on recording. A computer player's memory is lost, as it is when it covers a dropped player. Online, all clients load the same file and check its hash first. Same game version only.
- **Verify:** play 10 minutes, continue, play 5 more: hash equal to an unbroken 15 minutes with the same commands.

### DESIGN-10 · The lobby opens on the secondary mode
- **Kind:** quality
- **Payoff:** small, but it is the first click of every evening.
- **Effort:** S. Risk low.
- **Confidence:** CONFIRMED.
- **Evidence:** `crates/gc_ui/src/lobby.rs:834` `mode: GameMode::FieldBattle`. Conquest is the main mode (docs/01, docs/06).
- **Change:** open on Conquest, and remember the last hosted settings. Tests that use the default to mean a Field Battle should say so.
- **Verify:** lobby tests.

### DESIGN-11 · Stale and contradicting docs
- **Kind:** docs
- **Payoff:** medium. Most work here is done by AI sessions that trust the docs.
- **Effort:** M. Risk none.
- **Confidence:** CONFIRMED for the rows below.

| File, heading | Says | Code or other doc |
|---|---|---|
| 13, Where things stand | codex not built (line 11), M4 river work open | both built, same file further down |
| 13, After 1.0, Co-op Siege row | early Siege stages only | stages 2 to 5b are built |
| README table, row 48 | Siege "not built" | built |
| quick-reference, section 8 | "Codex" not built | section 7 describes it |
| 14, decision 15 and 37 | companies, dams not built | `companies.rs`, `rivers/dams.rs` |
| 14, decision 14 and 18, Difficulty | a handicap exists or is chosen | no code; the glossary says so rightly |
| 03, Peoples of the Reach | companies planned, Titan Events not built | built |
| 03 regiment table, 17 Brood table | Skitterlings 100 and 90 Grub, Drone-Moths 120/30 | rosters: 65, and 100/25 |
| 04, Trading and raiding the Grubfolk | "Not built yet" | `hamlets.rs`, `relations.rs` |
| 05, Counters; Terror; Ranged combat; Air | multipliers, friendly fire for artillery, an air layer | none in the sim |
| 05, Weapons and formations | computer players don't change formation | `gc_ai/src/stances.rs:88-107` does |
| 26, Bridges; Field works; Traps | computer players don't use them yet | `steward/bridgework.rs`, `steward/engineer.rs` |
| 18, Difficulty table | General reacts in 0.8 s | `difficulty.rs`: 12 ticks, 0.6 s |
| 20, Fog of war | sight of 12 tiles | 32 (`vision.rs:85`) |
| 43, Items | picked up within 5 tiles | `items::PICKUP_TILES` is 10 |
| 07, Frontier sites; Creep camps; Launch maps | planned | built |
| 08, Settings | full key rebinding, as a feature | not built (13 says so) |
| plans/roadmap-gaps.md, M3 and M5 | items and Foreclose not built | built |

- **Change:** fix the rows. Then make the status single-source: one table in `quick-reference.md`, and docs 03, 04, 05, 07 and 17 marked at the top as "design; see quick-reference for what is built".
- **Verify:** a small script in `pre-pr-check.sh` that compares roster costs with the tables in 03 and 17, as `rules-bump.py` does for version numbers.

---

# Part B. Where the core loop is thin

| Question | Today | Gap against the best |
|---|---|---|
| First five minutes | One sensible build a faction, workers, first camp. Hamlets and sites are met by luck | Warcraft III asks a creep route and hero choice by minute 2. DESIGN-19 |
| Scouting | Same 32-tile sight for all, no scouts, rumours cost 60 Grub | Seeing the enemy changes nothing you can buy, because nothing counters by name. DESIGN-6, 14 |
| Tech choices | Tier up or not. No research | DESIGN-6 |
| The clash | The best part: width, flanks, charges, morale, ground | No way to rest a tired line; no way to time two forces. DESIGN-13, 16 |
| Comeback | Bloodseep, companies, exile grace | Nothing leans to the loser; a lost veteran regiment is lost. DESIGN-20, 22 |
| Objectives | Shrines give sight and a slow morale gain | Held once and forgotten; no active use. DESIGN-17 |
| End-game | Heart or wiping out | Clock resets; no pressure to finish. DESIGN-3, 15 |
| Replayability | Maps and seeds are excellent | Rules never vary between evenings. DESIGN-18 |
| Alone | Learn, Sandbox, computer players | No progress of any kind until the campaign. DESIGN-23 |
| Together | Teams, chat, pings, hand over a whole army | Can't share a side; the first one out watches for half an hour. DESIGN-12, 21 |

**Built but disconnected or unseen:** meter powers in computer hands (4); veteran ranks, which matter but die with the regiment (20); torn standards, drawn only (`aftermath.rs`); worn ground, drawn only and only for regiments you already see (`scars.rs:144-169`); the general in Field Battle, absent in Conquest; the chronicle, forgotten after one screen; `gc_map::battle::battle_map`, a generator of 448 battlefields used only by `gc_mapcheck`; Restage, which works for one person on one machine, though `docs/01-vision.md:59` shows it as a rematch between friends.

---

# Part C. Ideas, ranked by payoff for effort

None is in the code, rejected before or listed in `docs/13`; I searched the docs and plans for each. Overlaps are named. The evidence for an idea is its "Reuses" line: each module named there exists and was opened or searched. All need Mario's yes. Costs are my estimates against the 2 ms tick.
Reading order: 15 and 18 are cheap and safe; 13, 14 and 12 change how the game feels most.

### DESIGN-15 · The Titan wakes
- **Kind:** mechanic. **Payoff:** big: every match has a last act and an end. **Effort** S to M, risk medium, sim change. **Confidence:** need CONFIRMED, effect LIKELY.
- **What you do and feel:** at minute 30 the ground groans and the whole map hears it. The Heart now needs 2 minutes, from minute 36 only 1. Each Heartbeat shows everyone who stands at the Heart. Stay home and somebody else wins.
- **Real use:** *One regiment* can still interrupt but, with DESIGN-3, not undo. *A 1v1 with 6 to 10 regiments a side* gets one deciding fight in the open. *Six players with 20 or more each* arrive by several roads: brigades file through narrows and reach it in waves, so the first there must hold a ring facing outward, two ranks deep, spears on the roads. *Traffic:* the 6-tile circle fits about 4 to 6 regiments; the rest must hold the approaches, which is where the fight belongs.
- **Reuses:** `verdict.rs`, `titan.rs` (beats, beacon), `titan_ui.rs`, `sky_news.rs`.
- **Sim cost:** none to speak of.
- **AI:** it already goes for the Heart with a near-full army (docs/18). Read the shorter hold in that choice and in its fear of others holding it.
- **Risks:** punishes slow builders. Off in the lobby at Epic tempo; scale by tempo as the unlock is.
- **Change:** `HEART_HOLD_TICKS` becomes a function of the battle clock; add the events. **Verify:** `tier_survey`: under 5 of 96 open at 45 minutes, faction shares within 5 points.

### DESIGN-18 · Omens
- **Kind:** mode. **Payoff:** big: a different evening each time for almost nothing. **Effort** S for five, M for eight; risk low; four of the eight only fill in existing lobby settings, the other four add numbers to the match setup (a sim change). **Confidence:** LIKELY.
- **What you do and feel:** the loading screen shows one card, the same for all. *The Long Night:* dark all match, torches matter, ambushes rule. *Hungry Rivers:* always spring, always rain. *The Dry Year:* fords open, woods burn. *Heavy Breath:* thick Gut Fog. *The Restless Titan:* Tremors at 6, 14 and 22. *The Free Year:* every company looks for work at half price. *Old Friends:* all hamlets know and like you. *The Hunt:* bigger camps, better drops.
- **Real use:** *A lone scout* sees a few tiles on the Long Night, so you send three. *A regiment* with torches can be shot at full range, so an army marches dark in column and lights up to fight. *A large army* in Hungry Rivers depends on bridges and becomes a queue at each, so who holds the bridge holds the map.
- **Reuses:** `LobbySettings` (time, weather, seasons, fog, events), `TitanSetup`, `companies.rs` prices, `relations.rs` starting liking, `camps.rs`.
- **Sim cost:** none.
- **AI:** it already handles night, floods and fog. Weight personalities by omen; one soak per omen.
- **Risks:** some omens favour a faction (rain hurts the Clans' fire). Off by default in tournaments, on by default with friends.
- **Change:** an `Omen` enum that fills the setup; a card in the lobby and at load. **Verify:** `AI_LIVING=1` soak per omen; two screenshots.

### DESIGN-13 · Relieve the line
- **Kind:** mechanic. **Payoff:** big: the reserve becomes a decision, the heart of Shogun and of real battles. **Effort** M (1 to 2 days), risk medium, sim change. **Confidence:** LIKELY.
- **What you do and feel:** your centre is bleeding. You right-click it with a fresh regiment behind it. The fresh men walk up, the front opens, the tired ones step back through them, and the enemy faces new spears. Timing it is the skill.
- **Real use:**
  - *One for one,* equal width: the relief forms two tiles behind, both hold, ranks pass through each other over about 4 seconds, and the relieved falls back 8 tiles without the parting blow. During those seconds the pair defend at the worse of the two and cannot charge.
  - *A narrow relief of a wide line* covers only its own width; the rest stay locked. *A gate or bridge* one regiment wide is where it shines, and where two reliefs at once must be refused.
  - *Loose or Line* order lets men through, *Tight* is slower, *Shield wall* and *Wedge* refuse. *Riders and monsters* cannot relieve or be relieved.
  - *An army of 20:* select the second line and right-click the first; pairs match by nearest front, one swap a pair.
  - *Struck in the flank or charged while swapping,* both fall into disorder. That is the counter.
- **Reuses:** Fall back and its parting-blow rule (`combat.rs:88`, `:3084`), the friendly pass of `make_way` (`combat.rs:2422`, which today refuses with a foe near), awake men in `bodies.rs`, `brigades.rs` matching.
- **Sim cost:** a flag and a partner per regiment; men already awake. Under 0.05 ms in a large battle.
- **AI:** the Captain has `Role::Reserve` (`captain/mod.rs:117`) that waits to plug a gap. Let it relieve an Anchor that nears its breaking point; Veterans and up.
- **Risks:** fights last longer. Let a regiment be relieved at most once in 30 s.
- **Change:** `Command::Relieve { regiment, friend }`. **Verify:** tests for the flank and bridge cases; stress `relief`; Field Battle table for length.

### DESIGN-14 · Read the ground
- **Kind:** mechanic. **Payoff:** big: scouting with a purpose, and nothing like it elsewhere. **Effort** M, risk low, no sim change if the tracks live in the game layer. **Confidence:** LIKELY.
- **What you do and feel:** your scout finds a trampled road through wet grass. Hover: "A large force, riders among them, heading north, two minutes ago." You know where they went and turn your army to meet them.
- **Real use:** *One regiment* in dry grass leaves a faint line for a minute. *Ten in column* cut one deep track that hides their number. *Ten abreast* leave a wide one that tells it. *Snow and mud* keep tracks four times as long; *rock, roads, fords and rain* hide them, so a careful enemy marches up a stream. *Traffic* of many armies blurs into "many". You see tracks only on tiles in sight now, and never through fog.
- **Reuses:** `scars.rs` already wears the ground and heals it, but only under regiments you can see (`:144-169`). Keep a second small grid for hidden marches: per tile a direction, a weight class and a tick, updated four times a second. `clearing.rs` and `sky.rs` give wetness and snow.
- **Sim cost:** none. Game cost: one stamp for each moving regiment every 250 ms; about 1 MB on the largest map.
- **AI:** give the Spymaster the same facts through a deterministic copy, or leave them out and say so. Do not let it use what a player could not see.
- **Risks:** it must show nothing for units a player cannot have crossed. In a lockstep game every machine knows all, so this adds no new cheat.
- **Change:** `tracks.rs` in `gc_game`, one shader tint, one tooltip. **Verify:** test: no track is reported on a tile out of sight; two screenshots, mud and snow.

### DESIGN-12 · Two crowns, one army
- **Kind:** mode. **Payoff:** huge: the mode friends will talk about. **Effort** L (3 to 5 days in two steps), risk medium, sim change. **Confidence:** LIKELY.
- **What you do and feel:** two of you share one side. Step 1, any time in a team game: give one friend a wing: "take the cavalry". Step 2, in the lobby: a second seat on the same side. One plays the map. The other lives in the hero with F6, fights in the line, calls "To me!", and shouts what he sees.
- **Real use:** *Early on* the second player leads the hero's creep party while the first builds: two things at once, no idle seat. *Mid-size battle:* one holds the centre, the other takes three riders round the wood. *Large army:* wings are saved armies, so each has its own brigades and its own lane and nobody pulls regiments out of the other's line. *Traffic:* a wing changes hands only as a whole and never while in a lock.
- **Reuses:** `Stances::commander` and `can_command` (`stances.rs:163-172`), which today swap a whole party (`Command::HandOver`, `lib.rs:949`); about 15 callers in `gc_sim` and `take_command.rs:612` already ask it. Add a commander byte to a regiment and ask `can_command_regiment`. `gc_match::cover` plays the seat of a friend who leaves.
- **Sim cost:** one byte a regiment.
- **AI:** none needed at first. Later a computer general can hand you a wing, which is a gentle way to teach.
- **Risks:** two people spending one purse. The owner alone builds and spends; the captain asks by ping. The second seat uses one of the six player slots, and victory must ignore a party that never had a base (`had_main` in `verdict.rs` nearly does).
- **Change:** `Command::HandWing { regiments, to }`, then the lobby seat. **Verify:** golden `field-handover-2v2` plus a new wing golden; an online test with a leaver.

### DESIGN-20 · Raise the standard
- **Kind:** mechanic. **Payoff:** big for its size: veterans become characters. **Effort** M, risk low, sim change. **Confidence:** LIKELY.
- **What you do and feel:** your third-rank Yari die to the last man. Their torn standard stands where they fell. Get a regiment there, carry it home, and you can raise them again with their name and rank at the usual price. If the enemy carries it off first, he hangs it at his hall, and every regiment he raises starts with a little more nerve.
- **Real use:** *A fast regiment* can snatch one but marches at a walk while carrying and drops it if it routs. *After a grand battle* there may be a dozen standards; whoever holds the field gets them without micromanagement, because a standing regiment within 4 tiles picks one up by itself, one each. *A raid of three riders* to win back a standard is a small story with a clear goal. *At a gate* it falls under everyone's feet and decides who pushes once more.
- **Reuses:** `aftermath.rs` already plants the torn standard where a regiment died; `items.rs` ground items; `veterancy.rs`, `production.rs`, `honor.rs`.
- **Sim cost:** a pool of 32, looked at once a second.
- **AI:** the Pilgrim already fetches items; give standards a value by rank.
- **Risks:** snowballing for the winner, so the captor's gain has a low cap. Only rank 2 and 3 regiments leave one, or the field is littered.
- **Change:** `standards.rs` in `gc_sim`. **Verify:** small-world tests; stress `after_battle`.

### DESIGN-19 · The Reach asks
- **Kind:** mechanic. **Payoff:** big: choices in minutes 2 to 10. **Effort** M to L, risk medium, sim change. **Confidence:** LIKELY.
- **What you do and feel:** at minute 2 a hamlet sends a runner: "Wolves of the Titan took our seed grain." An arrow at the screen's edge, 2 minutes to answer. Clear that camp and Millbrook gives you a militia regiment, or a cheap market. Or take the grain yourself and be hated. Two hamlets may ask against each other.
- **Real use:** *One regiment and a hero* is the right size for the first pleas, so it competes with scouting and creeping. *Three to five regiments* for a mid-game one, such as breaking a rival's toll at a bridge: your main army must do without them. *Two rivals sent to one camp* gives the first clash of the match a reason and a place. Pleas are placed off the roads between bases so errands do not jam the armies.
- **Reuses:** `relations.rs` deeds and stances, `hamlets.rs`, `camps.rs`, `sites.rs` (the lost caravan already works like this), edge alerts, Hire effect.
- **Sim cost:** two or three timers and a check once a second.
- **AI:** the Envoy weighs a plea as it weighs a gift; the Creeper runs it if the camp is on its list.
- **Risks:** noise. At most one open plea a player, none after minute 15, none in Siege.
- **Change:** `pleas.rs` with four kinds. **Verify:** a scenario where a plea is answered, ignored and betrayed; how many of ten General games answer one.

### DESIGN-17 · The Titan's organs
- **Kind:** mechanic. **Payoff:** big: Shrines become worth a battle, and the living land becomes a weapon. **Effort** L (2 to 3 days), risk medium, sim change. **Confidence:** LIKELY.
- **What you do and feel:** each Shrine is an organ with one power that whoever holds it can call every five minutes. *The Bladder* sends a flood crest down its river. *The Lung* breathes a fog bank over a place for a minute. *The Drum* shakes the ground: everyone in 10 tiles stumbles into disorder, yours too. *The Eye* opens over any point for 30 seconds. Everybody hears the call and sees the spot ten seconds before.
- **Real use:** *A single regiment* can step out of the ring in ten seconds. *A long line in contact* cannot without breaking its fight, so the Drum works as the opening of a charge. *An army in column on a ford* is the Bladder's prey; a wise one sends an advance guard over first and crosses by brigade. *Mixed armies of allies* share the Shrine, one call for the team. *Dense traffic* at a bridge makes it the best target on the map, so people build a second one.
- **Reuses:** `shrines.rs`, targeting and cooldowns in `powers.rs`, `gut_fog.rs` banks, flood bands and fronts in `rivers.rs` (`storm`), disorder in `combat.rs`, sight as Rumours give it, beacons in `titan.rs`.
- **Sim cost:** a flood crest is an existing load; the rest is one radius test.
- **AI:** first the simple ones: the Eye before a march, the Drum when a battle joins with odds near even, the Bladder when a remembered army stands on a ford.
- **Risks:** feeling robbed. The ten-second warning, no direct kills except by water, one call at a time on the map.
- **Change:** an `Organ` a Shrine, set by the map from the ground it stands on. **Verify:** stress `titan`, `bridge_flood_armies`; does Shrine ownership change hands more often.

### DESIGN-16 · The horn
- **Kind:** mechanic. **Payoff:** big in teams, medium alone. **Effort** M to L, risk low, sim change (new command). **Confidence:** LIKELY.
- **What you do and feel:** you lay the plan before the fight. The riders' orders are drawn to the wood and marked *Wait for the horn*. The centre advances. You press the horn, everyone hears it, and three forces move at once. An ally can hang his attack on your horn.
- **Real use:** *Two regiments* gain little. *Six to ten:* the flank waits hidden and strikes when the centre is locked, with no scrambling between groups. *Twenty and more,* two players: each marches by his own drawn road, so columns do not cross, and waits in line at the start position, which clears the road for those behind. *On a bridge* the waiting regiment stands aside past the end, not on the deck; the order must refuse a wait on a crossing.
- **Reuses:** the Shift queue (`orders.rs`, four steps, `Command::Then`), drawn roads, standing armies, plan lines, ambush cover, pings for sharing.
- **Sim cost:** none.
- **AI:** the Captain already times its Hammer. An allied computer can wait on your horn for a wing it promised (after DESIGN-7).
- **Risks:** four queue steps are few; raise to six. A waiting regiment that is attacked fights and forgets the wait.
- **Change:** `Step::Await { horn }` and `Command::Horn { horn }`, three horns a team. **Verify:** queue tests, stress `orders`, a golden.

### DESIGN-22 · The Reach backs the underdog
- **Kind:** mechanic. **Payoff:** medium: the losing side has something to try at minute 18. **Effort** S to M, risk medium, sim change. **Confidence:** LIKELY.
- **What you do and feel:** the biggest power frightens people. When one side's army is worth twice the next, free companies ask it more and the weaker sides less, and a hamlet may send its militia to the smallest neighbour. It is said out loud: "The Reach fears the Clans."
- **Real use:** *A player with two regiments left* can hire three and defend one hill, not win the war. *The leader* must guard hamlets on his flank with a regiment or two, which thins the main army a little. *In a team game* it counts the team. Hired bands march from their hamlet, so they arrive on the flank and not in the base queue.
- **Reuses:** `companies.rs` prices (already dearer for a disliked player, `:392-405`), `relations.rs`, the army value that `chronicle.rs` works out (move the sum into the sim).
- **Sim cost:** a sum every 10 seconds.
- **AI:** the Envoy already hires when its army is behind.
- **Risks:** it must not make winning worse. Cap at half and double price.
- **Change:** one factor in the fee. **Verify:** tournament length and shares do not move by more than 5 points.

### DESIGN-21 · Out of the match, not out of the evening
- **Kind:** mode, social. **Payoff:** big for groups of four to six. **Effort** M after DESIGN-12, risk medium, sim change. **Confidence:** LIKELY.
- **What you do and feel:** your last hall burns at minute 19. You can leave, or take the road: you become captain of the Free Company. You choose where it wanders, and your friends still in the game must pay *you*. Fight for one, be outbid by another, take your revenge.
- **Real use:** *Up to five regiments* in one band, so it tips a fight between equals and never wins the match alone. *With one company already serving,* you wait or take the Tamers. *Two exiles* lead two bands. *On the road* it moves as one brigade and stays outside bases it is not welcome in.
- **Reuses:** `companies.rs` (duty, fee, outbid, loyalty), wings from DESIGN-12, `verdict.rs`, which already stops counting players who are out.
- **Sim cost:** none.
- **AI:** computer employers hire it as they hire any company.
- **Risks:** kingmaking. That is half the fun among friends; a lobby switch turns it off.
- **Change:** a company's `captain: Option<PlayerId>`. **Verify:** a scenario with an exile hired and outbid; replay golden.

### DESIGN-23 · The March
- **Kind:** mode. **Payoff:** huge for playing alone or as a pair: the first thing in the game that carries over. **Effort** L (a week), risk medium, little sim change. **Confidence:** LIKELY.
- **Overlap to settle:** `docs/14-decisions-needed.md:86` asks whether Field Battle should have a ladder with a lasting army and recommends folding it into the campaign. This is a small answer that can ship before the campaign and teach us what it needs.
- **What you do and feel:** one evening, five to seven battles, one army. You start with six regiments and a general. After each fight you see who lived, who earned a rank, and pick one of three roads: a rich hamlet, a hard pass with a famous company, a night march past the enemy. The last battle is at the Heart. Lose and the March ends with a page of its story.
- **Real use:** *Battle 1,* six regiments a side, ten minutes. *Battle 5,* fourteen a side with your scarred veterans in the line, where you know each one. Because losses last, you withdraw, protect and use reserves; formations and flanks matter more than trading. *Two friends* each bring half the army. *Traffic:* the maps have written lanes and narrows, so a bigger army is not simply better.
- **Reuses:** `restage.rs` and `Command::SpawnCopy` (soldiers, rank, hero level, items) as the army's save form; `gc_map::battle::battle_map` with its 448 regions; `gc_match::play` and `battle`; `chronicle.rs` for the story; personalities for enemy lords.
- **Sim cost:** none: ordinary Field Battles.
- **AI:** the Captain as it is.
- **Risks:** scope. First cut: five battles, no shop, one save file, plain text between fights.
- **Change:** `gc_game/src/march.rs`, one save file, two screens. **Verify:** a headless run of a whole March, AI against AI, over 20 seeds: how many reach the last battle.

---

# Planned already, worth pulling forward

- **Handicap** (docs/14, decision 14). A mixed group of friends needs it more than any balance work. `SiegeSetup::attacker_percent` shows the shape.
- **AI habits and a sparring partner** (docs/18, later list): the natural follow-on from DESIGN-4 and 7.
- **Restage with friends:** the vision page promises it; the orders it needs are already ordinary commands.

# Checked and fine

- Computer players do change formation, plant stakes, lay traps, build bridges and dams; the docs are behind, not the code.
- Difficulty levels do not cheat with income or sight.
- Meter powers, evolutions, prisoners, companies, sites, Shrines and Titan events are all reachable by a player and covered by goldens or stress scenarios.
- The Guide is honest about the Forge and the Lab, and roster numbers on its cards come from the rosters and are tested.
- Friendly traffic: make way, brigades and advance in line are built and tested; no new traffic rule is proposed.
- Hero abilities: all 24 are built and match `docs/44`; only the prose summaries are old.
- Siege holds pause under contest, as described.
- `gc_map::battle::battle_map` is not dead: `gc_mapcheck` uses it, and the March would.

# What I did not read closely

Docs 09 to 12, 15, 16, 21 to 25, 30, 31, 33 to 36, 41 and 49 were skimmed by heading, status line and search; 17 and 29 were read about halfway. `docs/perf-log.md`, the release checklist and the ADRs were only listed. I saw ten playtest pictures. `/mnt/project-files/insights` holds an empty template with nothing about the game. No game was played.
