# Golden replays

Recorded battles that the simulation must keep playing exactly as recorded. Each `.gcr` file holds a match's setup (seed, unit table, teams, map, and since format 3 its woods and tall grass) and every command of the battle, plus the simulation's state hash once a second. Playing one back must give the same hashes, on every machine. See [10 · Architecture](../docs/10-architecture.md#testing-strategy) and the `gc_replay` crate.

| Replay | What it is |
|---|---|
| `field-1v1.gcr` | Ember Clans (Veteran AI) against Brood (General AI), ten regiments each, on a generated 256-tile map |
| `field-2v2.gcr` | Ember Clans and Carrion Concord against Brood and Choir, all computer players, ten regiments each |
| `field-woods-1v1.gcr` | Brood against Choir (both General AI) on a generated map with woods and tall grass: regiments hide and are spotted, and 21 ambushes are sprung ([20 · Ambushes](../docs/20-ambushes.md)) |
| `field-night-rain-1v1.gcr` | Ember Clans against Choir (both General AI) at 23:00 in heavy rain on the woods map: troops hide in the dark, the computer players hear each other and close, fighting melee regiments light their torches and 16 ambushes are sprung ([32 · Changing land](../docs/32-changing-land.md), stage 3b; replay format 38) |
| `field-river-storm-1v1.gcr` | Ember Clans against Carrion Concord (both General AI) on a grown 256-tile map with rivers: a storm from the first minute swells the rivers stretch by stretch and rolls a major flash flood, told to everyone ahead, whose front shuts the fords one after another ([39 · The water engine](../docs/39-water-engine.md), stage 1; sim version 63) |
| `field-fire-1v1.gcr` | Carrion Concord against Brood (both General AI) on the woods map in a dry wind: every 20 seconds the Concord sets the woods beside its regiments alight, the fire spreads downwind and burns troops, and the computer players march them out ([32 · Changing land](../docs/32-changing-land.md#woods-that-burn-idea-2), stage 4a; replay format 41) |
| `field-flood-1v1.gcr` | Ember Clans against Carrion Concord (both General AI, some 1,200 soldiers each) in a downpour on the river map: at 3:11 the rivers rise over the fords and shut them, and the battle runs on to 5:33 on either bank ([32 · Changing land](../docs/32-changing-land.md#fords-that-flood-idea-6), stage 5; replay format 42) |
| `sandbox-tuning.gcr` | Ember Clans against Carrion Concord, with a stat change at 1:00 and a regiment removed at 1:30 (the sandbox's commands) |
| `field-deploy-1v1.gcr` | Ember Clans against Carrion Concord, both Veteran AI, opening with the deployment phase people play: both sides get a zone, Ember places by hand (a regiment moved and turned inside the zone; a move outside it, an order to an enemy regiment, a shield wall without shields, an attack, a second zone and a regiment raised outside the zone all refused; a change to close order taken), Concord is ready at once, Ember never readies so the 90 seconds run out, then a paced advance |
| `field-handover-2v2.gcr` | Four armies that only charge, two against two; a minute in, the Choir hands its army to its ally the Ember Clans, who charge with it from then on, the Choir's own order a tick later and the Concord handing its army to an enemy are both refused, and at 1:10 the Choir takes its army back (replay format 16). At 1:15 the Concord surrenders, which decides nothing while its ally stands, and a tick later the Brood does too, so the Ember Clans and Choir win by surrender (`Concede`, replay format 52) |
| `field-champions-1v1.gcr` | Ember Clans against Choir, both Veteran AI, with champions allowed: two champions duel between the lines and one kills the other before the armies close (replay format 4) |
| `field-brace-1v1.gcr` | Ember Clans spears braced against a Brood army that only charges; two of side 0's regiments fall back once the lines meet (replay format 13) |
| `field-orders-1v1.gcr` | Ember Clans against Carrion Concord, both Veteran, three minutes of attack-moves and Shift-queued orders (`gc_game/src/goldens.rs`) |
| `field-new-orders-1v1.gcr` | Ember Clans v Carrion Concord, both General AI, 4 minutes; the AI holds, skirmishes and runs, side 0's first regiment is put in column at the start (its General, whose Captain wants its line, forms it up again within a second) and its second runs at 0:10; recorded from `gc_game/src/goldens.rs` |
| `field-brigade-1v1.gcr` | Ember Clans against Carrion Concord, three minutes: side 0's ten regiments march as one brigade a third of the way toward side 1 and off to one side, then attack-move on as a second brigade (a Shift-queued leg) while side 1, which stood for half a minute, charges; the recording fails if side 0 is not a brigade five seconds in ([42](../docs/42-armies-that-march.md); recorded from `gc_game/src/goldens.rs`) |
| `field-heroes-1v1.gcr` | Ember Clans against Carrion Concord, both Veteran AI, at the Battle budget with champions allowed, six minutes: each buys its hero at level 5 (the Daimyo, the Usurer; `SpawnHero`, replay format 62, which also keeps the battle's hero table), who is its general and levels as the battle is fought ([43](../docs/43-heroes.md#heroes-in-field-battles); recorded from `gc_game/src/field_heroes_golden.rs` with `GOLDEN=field-heroes-1v1`) |
| `field-8000pt-2v2.gcr` | The `gc_bench` grand battle: four armies of about 1,500 soldiers on a 384-tile map, every regiment charging the nearest enemy |
| `conquest-river-1v1.gcr` | Three minutes of Conquest on grown land with a river: two scripted Clans sides fell bank woods into it and tip rafts in ([39](../docs/39-water-engine.md); recorded from `gc_game/src/river_golden.rs` with `GOLDEN=conquest-river-1v1`) |
| `conquest-evolve-tithe-1v1.gcr` | Brood against Carrion Concord on Ribcage Pass at Swift tempo, four scripted minutes of the factions' own rules: the host puts up a Great Hive and a Chrysalis Chamber for the Brood and a Reliquary midway for the Concord, the Brood cocoons two Skitterlings into Spitters and Burrowers (`Evolve`, replay format 55) and sends Chitin Guard against Bone Pikes and crossbows by the Reliquary, the dead pay the Concord Tithe and it raises the Bound at the fullest grave (recorded from `gc_game/src/faction_golden.rs` with `GOLDEN=conquest-evolve-tithe-1v1`) |
| `conquest-heroes-1v1.gcr` | Ember Clans against Carrion Concord on Ribcage Pass at Swift tempo, three scripted minutes of heroes: the host puts up an Ancestor Shrine and a Vault of Names and raises three Yari and three Bone Pikes regiments midway, each side hires its first hero (the Daimyo, the Usurer), and from 0:50 both march on each other while the Daimyo casts Rally when foes are near (`Cast` at the hero) and the Usurer casts Leech Debt on the nearest foe, walking into reach first (`Cast` at a regiment, replay format 59; [44](../docs/44-hero-abilities.md); recorded from `gc_game/src/hero_golden.rs` with `GOLDEN=conquest-heroes-1v1`) |
| `conquest-heroes-possessed.gcr` | Ember Clans against Brood on Ribcage Pass at Swift tempo, 75 scripted seconds of a hero played by hand ([46](../docs/46-first-person-hero.md)): the host sets the Daimyo (level 1) and two Chitin Guard and a Mantid Reapers regiment down in the middle of the map; the Daimyo walks, sprints and dodges toward them (`Steer`), swings once away from every foe (a whiff) and then light and heavy blows at the nearest (`Strike`) with the guard up and down between them (`Guard`), walks out of the lock (a break-out) and casts Rally on itself (`Cast`); `Steer`, `Strike` and `Guard` are replay tags 60 to 62; recorded from `gc_game/src/possessed_golden.rs` with `GOLDEN=conquest-heroes-possessed`) |
| `conquest-prisoners-1v1.gcr` | Ember Clans against Brood on Ribcage Pass at Swift tempo, six scripted minutes: the host raises a Skitterlings regiment alone midway and Mounted Samurai and Yari a little way off, the Clans hunt the Skitterlings until they give themselves up and are held at the Clan Hall, and the Brood buys them back (`Ransom`, replay format 60); twice more the Clans run fresh Skitterlings down, take the second lot into their army (`Recruit`) and put the third to death (`Execute`, replay format 61; [45](../docs/45-prisoners.md); recorded from `gc_game/src/prisoners_golden.rs` with `GOLDEN=conquest-prisoners-1v1`) |
| `conquest-ribcage-1v1.gcr` | Ember Clans against Carrion Concord on Ribcage Pass at Swift tempo, five minutes between two scripted sides that use every Conquest order: they gather Grub and Marrow, train workers (one is taken back off the queue), lay a Dojo or Ossuary and help build it, build houses as supply runs short, lay a cheap building and call it off, upgrade the main building to tier 2, train soldiers who rally ahead and then attack the other side's main building, and at the end the host removes a building; the Concord side gathers Marrow only and runs its caravans to the nearest hamlet with `Trade`, and opens with 900 Grub and 100 Marrow so its slower Grub keeps up; played for Annihilation and the Titan's Heart, which doesn't unlock in five minutes (replay format 14) |

`cargo run --release -p gc_replay -- info replays` describes each one. Between them they give every kind of command; `the_goldens_cover_every_kind_of_command` in `gc_replay/tests/goldens.rs` checks it, so a new kind of command needs a golden that gives it. The Conquest golden is recorded from `crates/gc_game/src/conquest_golden.rs` with `GOLDEN=conquest-ribcage-1v1 cargo test --release -p gc_game record_golden_replays -- --ignored --nocapture`, and with the faction-rules, hero and prisoners goldens the goldens cover all 50 kinds of command. Since 2026-10-24 each side's host also puts up a tower by its main building, which is told to shoot the first enemy regiment it sees in range (`FocusTower`, replay format 25). Since stage 2 of the fortifications the tower goes up turned a quarter and the first house a half turn, so the golden gives the turned build and spawn tags of format 26.

## When a check fails

`cargo test` (`gc_replay/tests/goldens.rs`) and CI (`gc_replay verify` on macOS, Windows and Linux) play every replay back. A failure names the first second where the state differs.

- **The change wasn't meant to alter how battles play out:** it's a bug (or a determinism leak). Fix it.
- **It was** (new combat rules, a movement change): bless the replays in the same pull request and say why in its description. Blessing keeps the recorded commands and stores the hashes the simulation produces now:

  ```text
  cargo run --release -p gc_replay -- bless replays
  ```

- **Every bless also bumps `SIM_VERSION`** in `gc_sim/src/lib.rs` and updates the `PINNED` table in `gc_replay/tests/goldens.rs` (`cargo run --release -p gc_replay -- pin` writes it; `scripts/rules-bump.py` below does all three). The sim version is in the build's name, so the lobby keeps builds with different rules apart, and it is stamped in each replay's header (format 7; format 8 adds the battle's result, `World::verdict`, as the recording ended; format 10 keeps the header and the few fields the list shows in a block of its own, so listing replays doesn't decompress them; format 11 adds the map choice; format 12 the Conquest setup; format 13 brace and fall back; format 14, from Conquest's victories on 2026-10-16: how a battle was won, and the Conquest victories and Titan's Heart; format 15, 2026-10-17: the unit types' names, so a reordered unit table is caught; format 16, the same day: the hand-over command; it has moved on with the features since, and `gc_replay::FORMAT` holds the current one, 51 on 2026-10-31), so the replay list marks replays made with other rules, and the viewer pauses at the first checkpoint where a replay plays differently and says so. A test fails if the goldens change without the bump.
- **Mac and Windows disagree:** a real cross-platform determinism bug; this is what the check exists to catch. Never bless to make it go away.

## Taking the next rules version

Several pull requests change the simulation at once, and each takes the next `SIM_VERSION` (some also the replay `FORMAT` or the network `PROTOCOL`). Two that both took 80 used to conflict, on whichever merged second, in every golden, the `PINNED` table and `gc_sim/src/lib.rs`. GitHub's merge queue would order them, but it is only offered on repositories owned by an organization, so this repository orders them itself.

**Catch up with one command.** On your branch, with your work committed:

```text
python3 scripts/rules-bump.py
```

It puts the numbers, the `PINNED` rows, the goldens and the bench baseline your branch changed back to the merge base (one commit), merges `origin/main` (a merge, never a rebase, so the bumps don't replay one by one), takes main's number + 1 for each one your branch bumps, blesses the goldens, pins them, runs the goldens test, re-measures `tools/gc_bench/baseline.json` if your branch changed it (Linux with valgrind; otherwise it says so), and commits. Goldens your branch added are kept; main's recordings of the others are kept unless you name one your branch re-recorded with `--keep replays/NAME.gcr`. About a minute and a half, then push. If the merge stops on a conflict in code, resolve it, commit, and run the command it prints (it carries `--bump`, `--take FORMAT` or `PROTOCOL`, `--keep` and `--rebench` as needed). Afterwards, fix any number your branch's docs quote, and if `FORMAT` or `PROTOCOL` moved, check the tags and `format >=` tests you added against main's.

**CI says so in seconds.** The *Rules numbers ahead of main* job (`rules-bump.py --check`) fails a pull request whose `SIM_VERSION`, `FORMAT` or `PROTOCOL` bump is not ahead of main's as it is when the job runs, or that makes goldens play differently without a SIM_VERSION bump. A pull request that conflicts with main gets no CI run at all, so this mostly catches merges resolved by hand that kept a taken number.

**Take turns at the end.** Only one simulation pull request at a time does its final catch-up, so no two burn a 40-minute CI run where one is sure to be wasted:

1. When your pull request is otherwise done (reviews fixed, CI green), add the label `sim-next` to it. Then list the open pull requests with that label: if one with a lower number has it too, take yours off and wait for that one to merge.
2. The holder runs `scripts/rules-bump.py`, pushes, merges on green, and takes the label off (merging takes it off the list anyway).
3. The others keep working on their branches meanwhile, and after the holder merges, the next lowest number takes the label.
4. A label nobody has pushed to for 2 hours may be taken over (say so in that pull request's thread).


Retuning `data/units.ron` or changing the map generator doesn't touch these files: each replay keeps the unit table and the ground it was recorded with. A change that makes the same map choice, size and seed into different land bumps `gc_map::MAP_MAKER` (format 58 stamps it in the header); the viewer draws a replay from another version, or one whose stored ground this build no longer makes, on its stored ground instead of re-making the map, and says so. The goldens need no re-bless for it.

The checked-in goldens stay in the format they were recorded in (older formats still load, and bless writes the current one only when it is run); `cargo run --release -p gc_replay -- verify replays` plays them all either way.

## Recording them again

Only needed to add a golden, or when a battle no longer makes sense after big rule changes (blessing keeps the old orders, which may no longer fit). The recorder is an ignored test in `gc_game` that plays the battles headless with the computer players:

```text
cargo test --release -p gc_game record_golden_replays -- --ignored --nocapture
GOLDEN=field-1v1 cargo test --release -p gc_game record_golden_replays -- --ignored --nocapture
```
