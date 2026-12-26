# Findings: the computer players (`ai`)

Read-only audit at 4827c14. Call counts, paths and guards were traced in the code. No build, test or timing was run, so every millisecond figure here is an estimate and is marked as one.

## Top 5

1. **AI-1.** A beaten Conquest army says "falling back" and then stands and dies. The retreat order is thrown away for every regiment near the fight.
2. **AI-2.** The likeliest cause of the 100 ms ticks: every General searches for a bridge in the first seconds of a match, even when it needs none. The first fix is one line.
3. **AI-3.** The Ember Clans and the Choir never use a faction power, at any level.
4. **AI-4.** The computer has one army, one battle and one job at a time. Two raiding regiments pull its whole army home.
5. **AI-5.** In battle it never pulls a tired regiment out of melee and fights in one row, which is why a General is only a faster Veteran.

What a human would notice most, in order: it retreats and comes back (AI-1), it uses its powers (AI-3), it defends and attacks at the same time (AI-4), its workers run and its towers matter (AI-7, AI-8), it rotates fresh troops in (AI-5), and an allied computer player answers pings (AI-9).

None of these findings changes simulation behaviour. Replays record commands, so no `SIM_VERSION` bump and no golden re-bless, unless a finding says otherwise. Behaviour changes do move the balance tournament, so run it on each.

---

### AI-1 · A beaten Conquest army never actually retreats
- Kind: bug
- Payoff: huge. The player sees an opponent that saves its army, draws you back onto its towers and comes again, instead of feeding you the last third of every attack.
- Effort: M, Risk: medium. No sim change.
- Confidence: CONFIRMED
- Evidence:
  - `crates/gc_ai/src/conquest/marshal.rs:913-937`: when fewer than 35% of the soldiers it set out with are left (`FALL_BACK_SHARE` :214, `cost_too_much` :2810), the goal becomes `Gather`, `out` is cleared and the journal says "The attack has cost too much: falling back". `decide` then asks everyone to march to the rally point (:1067).
  - `marshal.rs:509-511` removes that wish for every regiment in the battle's view, which is everyone within `BATTLE_REACH` 60 tiles of the enemy (:37, :689-702). So the troops that need to retreat are exactly the ones not told to.
  - The Captain they stay with is only told `press(false)` (:631-632). It may withdraw only when the enemy is more than 35 tiles off and not closing, 25 tiles at a time, twice at most (`captain/posture.rs:38-63`, limits at `captain/mod.rs:310-327`). When losing close up it holds its ground (`posture.rs:201-211`).
  - The battle ends only after 8 s with no enemy near (:639-644), so in an enemy base it ends when they are dead.
  - The same line defeats `pick_mending` (:1165-1190): a regiment under half strength is taken off the attack's roll to refill, but its march is stripped too while it is within 60 tiles of the enemy.
  - The odds are never weighed again after setting out. `attack_plan` is called only from `Goal::Gather` (:883-885), and the Marshal never reads the Captain's own estimate. 65% losses is the only trigger.
  - No test covers a Conquest retreat. docs/18 promises a "fighting withdrawal", and docs/29 item 8 lists pulling back and holding a bridge or gate when outnumbered.
- Change:
  1. Add `Goal::Withdraw(to)`. `to` is the nearest of: own towers or gate, a bridge or ford on the way home, a reinforcement point, the rally point.
  2. While it is the goal, drop the battle (or give the Captain a `Posture::Withdraw` that ignores the gap and count limits) and keep the Marshal's wishes.
  3. Engaged regiments get `Act::FallBack` first (`Command::FallBack`, `gc_sim/src/lib.rs:802-807`: backs away in good order, one parting blow), then the march. Give these a priority above `ROUTINE`. Fast and ranged regiments that are free cover for about 10 s, then follow.
  4. Trigger on odds as well as losses: every Marshal think in `Attack`, compare armies with the estimator, plus enemy towers in reach (`spymaster::odds_at`). Withdraw after about 5 s below a floor set by the personality's caution. Add a margin so it does not flip back and forth.
  5. Skip it for Recruits, so they still make the mistake.
- Verify: a new test in `gc_game/src/conquest_ai.rs`, named `ai_only_a_beaten_army_gets_home`: a General attacks a base it can't beat, and at least half of the regiments alive at "falling back" reach the rally point. Then `conquest_arena`, General with against without, 48 games; and the balance tournament.

### AI-2 · Every General searches for a bridge at the start of the match, needed or not
- Kind: performance
- Payoff: huge. Removes what is very likely the worst hitch in six-player games.
- Effort: S for the first fix, M for all of it. Risk: low. No sim change, and steps 1 to 3 find the same bridge as today.
- Confidence: CONFIRMED that the wasted search runs and how big it is. LIKELY that it is the 100 ms tick (AI-6 would confirm it).
- Evidence:
  - docs/12-performance.md:167 and docs/perf-log.md:63: six Generals cost about 0.9 ms at p99, with "rare ticks of 100 ms or more when a General plans". `match_speed` prints the maximum but not which mind, tick or planner.
  - `crates/gc_ai/src/conquest/steward/engineer.rs:766-770`: `let cut_off = ...; let Some(found) = crossing().filter(|_| cut_off)`. `crossing()` runs in full and its answer is then thrown away when the base is not cut off.
  - `narrowest_crossing` (:1210-1268): 13 starts by 3 directions, each through `bent_bridge` (:1284-1324). Where the straight span is refused, that tries 16 bows and 16 S-bends and tests all of them, because `min_by_key` cannot stop early. The worst case is 13 x 3 x 33 = 1,287 calls to `World::line_fits`.
  - Each bridge call goes through `bridge_band` (`crates/gc_sim/src/bridges.rs:276`) and `Curve::band` (`crates/gc_sim/src/drawn.rs:356`), which test every tile of the bounding box against every piece of the curve: about 200 tiles by up to 64 pieces in 128-bit maths for a long span. At an estimated 0.1 to 0.2 ms a call, that is about 130 to 250 ms for one mind at worst.
  - Each candidate that would be the new best adds a flood fill of the whole map (`far`, :1228-1232, `Terrain::ground_of`, `terrain.rs:609-634`), and `cut_off` is another. On a Large map that is 1,280 x 1,280 = 1.6 million cells, about 8 to 15 ms each (estimated).
  - It runs for `Fortify::Full`, which is General and Warlord (:333), with no tier gate, on the Engineer's first think. All Conquest timers start at 0 (AI-10), so six Generals do it on the same tick.
  - It happens again every 10 s while the chosen ground is crowded (:832-835), before each repeat order (:807), and in mid-match when a General is seated for a player who dropped (`gc_match/src/cover.rs:18`, `COVER_LEVEL`). That last one stalls the host, and so the turn, for everybody.
- Change:
  1. `let Some(found) = cut_off.then(crossing).flatten() else { ... }`. One line; do it today.
  2. In `bent_bridge`, build the paths, sort by length, and return the first that fits. Skip any path already longer than the best so far.
  3. Label the connected ground once per `Terrain` (one flood, one `u16` a cell, dropped when the grid changes) and share it through the `Arc`. `cut_off`, `is_joined` and `far` become look-ups for all minds.
  4. Look at one of the 13 starts per Engineer think and keep the best in `Bridge::Looking { k, best }`. The answer comes 26 s later at most, still long before it can pay for a bridge.
- Verify: `MATCH_PLAYERS=6 MATCH_MINUTES=5 match_speed` before and after: `ai max` and "ticks over 16.7 ms: minds". `ai_only_generals_bridge_a_river_that_cuts_them_off` and `ai_only_generals_bridge_to_the_far_bank_not_an_inlet` stay green.

### AI-3 · The Ember Clans and the Choir never use a faction power
- Kind: mechanic
- Payoff: huge for the effort. Half the factions play without their signature ability. Using it is what players most easily read as skill.
- Effort: M, Risk: low. No sim change.
- Confidence: CONFIRMED
- Evidence: `Command::UsePower` appears once in `gc_ai/src`, in `steward/meters.rs:260`. That function returns at once when the bank holds no Tithe (:224) and only accepts powers whose meter is `Meter::Tithe` (:231). Built and unused: Rice Tax, Forced March, Banner of the Ancestors, Ancestral Return (`data/rosters/ember_clans.ron:45-90`), Overclock and Phase Shift (`data/rosters/choir.ron:43-65`). "Silence the Chord" is not built in the sim, so leave it out. `plans/roadmap-gaps.md` lines 157 and 165 already list the gap.
- Change: a `powers` step beside `contracts`, keyed on `PowerEffect` and not on faction, asking `World::can_use_power` first:
  - `Grant` (Rice Tax): when Honor is near full, or when short of Grub for something it is saving for and no fight is near.
  - `March` (Forced March): the army 25 to 60 tiles from its target in a timing push, going home to defend, or retreating (AI-1).
  - `Steadfast` (Banner): in the battle, on the point with most of its own shaken regiments within 12 tiles, three or more.
  - `Summon` (Ancestral Return): at a Shrine or hero within reach of a battle that is close to even.
  - `Haste` (Overclock): the ranged regiment with most enemies in reach, or a barracks while arming.
  - `Shift` (Phase Shift): the army home when `keeps_home` fires and it is over 60 tiles away; later, a beaten army out.
  - Thresholds: Recruit never, Veteran the economy ones, General and Warlord all. Each costs one order.
- Verify: extend `ai_only_brood_evolves_and_the_concord_signs_contracts` to the other two factions, counting each power used. Then the balance tournament, since Clans and Choir will get stronger and may need their numbers looked at.

### AI-4 · One army, one battle, one job
- Kind: mechanic
- Payoff: huge. This is what makes a computer player feel like a script: raid it with two regiments and its attack turns round.
- Effort: L, Risk: medium. No sim change.
- Confidence: CONFIRMED
- Evidence:
  - `marshal.rs:796-809`: a threat at home sets `Goal::Defend` and `out` = the whole army. The threshold is `HOME_SHARE` 0.1 (:94, :2700-2710): enemies worth a tenth of its soldiers are enough.
  - `battle: Option<Battle>` (:274, :594-645): one Captain, about the enemy nearest the middle of the army. Troops fighting elsewhere have no commander, only the sim's reflexes.
  - Nothing is left at home when the army sets out: `out` = every regiment (:889).
  - Only the Warlord raids or plans timing pushes (`strategy.rs:229-251`).
- Change, in steps that each stand alone:
  1. **Answer in proportion.** For `Defend`, send the nearest regiments worth about 1.5 times the threat by the estimator (as `OVERWHELM` and `SENT_SHARE` already do at a base, :676-688), and let the attack go on unless the threat is large.
  2. **Home guard.** General and up leave 10 to 15% of supply at home, slow and ranged first, on the walls through `man_walls`.
  3. **Several battles.** `battles: Vec<Battle>` with a cap of 3, grouped by distance. Share the attention budget by size of fight.
  4. **Feint.** The Warlord's raiders strike 20 to 30 s before a timing push lands. The raider and the push both exist; only the timing between them is new.
- Verify: a new test: two raiding regiments at a General's base while its army is 100 tiles away; the attack goes on and the raid is beaten. `conquest_arena` new against old, 48 games.

### AI-5 · In battle, a General is a Veteran with quicker hands
- Kind: quality
- Payoff: big. Explains the 57 to 62% and gives the level something a player can see.
- Effort: L (each step is M), Risk: medium. No sim change.
- Confidence: CONFIRMED
- Evidence:
  - `difficulty.rs:73-128`: General and Veteran have the same doctrines, reserve, ground reading, focus and stances. They differ in reaction (12 against 16 ticks), orders (90 against 45), looks (every 2 against 7 ticks), a shorter leash and fewer slips. `morale_targeting` and `timed_hammer` are off for both, since regiments now hold until bloodied.
  - Against each other: 341 of 600 (57%) and the CI bar is 80 of 150 (`tests/versus.rs:318-331`). The Warlord is down to 82 of 144 (57%) against the General (`versus.rs:609-624`).
  - `captain/roles.rs:52-73`: a regiment in melee gets no orders at all, "nothing an order can change", except cavalry pulling out to charge again. `Command::FallBack` makes that untrue now. A spent regiment fights until it breaks.
  - A reserve exists only from 8 regiments (`captain/mod.rs:244`) and there is one line, one regiment deep (`captain/doctrine.rs:112`).
  - `save_wavering` works only outside melee (`roles.rs:74-80`), and regiments now waver late, so it rarely helps.
  - docs/18 records that at equal economy, General against Veteran is close to even in Conquest too.
- Change, best value first:
  1. **Line relief.** General and up: when an engaged line regiment is near its breaking point (the view has `morale_points`; add the breaking point beside it, which a person sees as the tick on the morale bar) and a fresh one stands within 12 tiles, order `FallBack` for the tired one and `Attack` for the fresh one, as one group.
  2. **Second line.** From 6 line regiments, a third of them stand 8 to 10 tiles behind and fill gaps or cover a flank. Drop the reserve threshold to 6.
  3. **Commit in waves.** Bring back `timed_hammer` for the General against the new morale: strike a target whose losses are near its breaking point, not one that wavers.
  4. **Refuse a flank** when outnumbered, and hold a ford, bridge or gate (docs/29's own check).
- Verify: two drills: a tired regiment is relieved, and an outnumbered General holds a bridge. `versus` sweep of 600 battles; aim for 70% and raise the bar to match.

### AI-6 · Nothing measures or limits what a mind costs
- Kind: test/CI
- Payoff: big. The 100 ms ticks were seen by hand weeks ago and nobody can say which planner they are. This also stops them coming back.
- Effort: S to M, Risk: low
- Confidence: CONFIRMED
- Evidence: docs/12 gives each mind 2 ms a tick and 16 MB. `tools/gc_bench` has no scenario with a mind. `match_speed` (`conquest_ai.rs:951-1053`) is ignored, run by hand, and prints percentiles for all minds together. The game only adds up one `stats.ai_time` (`main.rs:5659`, `:7474`).
- Change:
  1. Keep per mind the longest time in each planner (ring, bridge, dam, thicket, placing, Captain, perception), behind a cheap timer that `match_speed`, the F3 panel and the AI lens read.
  2. `match_speed` prints the ten slowest ticks with player, planner, match time.
  3. Put a six-General Large match of 10 minutes in the batch run, failing on any mind tick over a set limit. Prefer a work count to a wall clock (calls to `line_fits`, cells flooded), as `gc_bench` does with instructions, so a busy runner can't fail it.
  4. Add a rainy variant (AI-11).
- Verify: it names the bridge search on today's main, and goes quiet after AI-2.

### AI-7 · A battle's Captain can't see towers, walls or buildings
- Kind: quality
- Payoff: big. It stops forming its line under your towers, the easiest thing to exploit in its attacks.
- Effort: M, Risk: medium. No sim change.
- Confidence: CONFIRMED
- Evidence: `Perception` holds regiments and camps, no structures. `Captain::weigh` builds its forces from regiments only (`captain/mod.rs:961`). `Force::with_tower` exists and is tested, but only `spymaster::odds_at` uses it (`spymaster.rs:309`), before the army sets out. `captain/site.rs` scores ground by cover, rise and shade, not by who can shoot at it.
- Change: give `Perception` a short list of seen towers (position, range, damage, owner), filled in `subset` through the `spymaster` helpers so it stays fair. Then: add enemy towers in reach to `weigh` with `with_tower`; score a stand inside enemy tower range down and inside its own up; when `press` is off, hold just outside their reach; in defence, meet the enemy beside its own towers.
- Verify: two drills: it forms up outside a tower's reach, and as defender it fights inside its own. Then `conquest_arena`.

### AI-8 · Workers never run from raiders
- Kind: quality
- Payoff: big. A person saves their workers first. The computer keeps sending new ones to the seep where they die.
- Effort: S to M, Risk: low. No sim change.
- Confidence: CONFIRMED for `steward.rs` and `steward/`
- Evidence: no enemy check in `put_to_work`, `rebalance`, `builder` or `train_workers` in `steward.rs`; `builder` only skips workers already in melee. The only checks are for errands (`envoy.rs:115`, `riverwork.rs:253`, `frontier.rs:27`, `companies.rs:39`). docs/18:230 lists "pulling Hands to safety when raiders appear" as a duty of the Steward.
- Change: each Steward think (0.5 s), find workers with seen enemy fighters within about 14 tiles (`spymaster::fighters_near`). Move them to the nearest hall or tower on the far side from the enemy, one group order for each hall. Mark the seep closed until it has been clear for 10 s, so `put_to_work` and `rebalance` don't send them back. Recruit doesn't do it; Veteran does so late.
- Verify: new test: two raiding regiments at a General's seep kill under half its workers there, and they are gathering again within 30 s of the raid leaving. `ai_only_a_warlords_raiders_kill_enemy_workers` may need another seed, since the workers now run.

### AI-9 · An allied computer player ignores you
- Kind: mechanic
- Payoff: big for this group: a match holds six, so friends together against computer players, with computer allies filling their side, is a likely evening.
- Effort: L, Risk: low. No sim change. Pings and chat are net messages, so no replay change.
- Confidence: CONFIRMED (listed as not built in `plans/roadmap-gaps.md:40`; designed in docs/18 "AI allies")
- Evidence: players have a ping wheel and chat (`gc_net/src/proto.rs:174-178`, `gc_ui::match_kit::PingKind`). Nothing in `gc_ai` reads either. `Sovereign` picks its focus alone (`sovereign.rs:87-90`).
- Change: `Minds::hear(ping)` fed by the host from each ally's ping. The Sovereign holds one request for 90 s: "attack here" sets the focus and brings the next wave forward if the odds allow, "defend here" and "need help" set a `Defend` goal there with a share of the army (AI-4 step 1). It answers with a ping and one line in its personality's voice, at most one every 20 s, also when it refuses ("Not yet: they have two towers there"). It pings its own target when it sets out.
- Verify: a test that a pinged General ally reaches the place inside two minutes. Play one match with a friend.

### AI-10 · All Conquest minds think on the same ticks, on the main thread
- Kind: performance
- Payoff: big. Turns six minds' worst ticks into six small ones, and then takes them off the frame.
- Effort: S for the spread, L for the threads. Risk: low, then medium. No sim change.
- Confidence: CONFIRMED for the timers and what blocks a thread. LIKELY that `Minds` is `Send`.
- Evidence:
  - Only the Field Captain and the rehearsals start on a beat of their own (`gc_ai/src/lib.rs:234`, `:243`). Marshal (`marshal.rs:358-359`), Steward (:155), Engineer (:195), Sovereign (:69), dams, rivers and thicket all start at 0 and keep step for the whole match.
  - `Minds::tick` runs inside the frame's catch-up loop (`crates/gc_game/src/main.rs:5658`; host :7473), so 100 ms of planning is six lost frames.
  - What stops a thread today:
    - `World` is not `Sync`, only because of `Combat.seen: Vec<Cell<u32>>` and `search: Cell<u32>` (`gc_sim/src/combat.rs:606-607`). There is no other `Cell`, `Rc` or raw pointer in `gc_sim`.
    - `World` has no `Clone`, and a scratch copy carries no Conquest state, so there is no snapshot to hand over.
    - A Conquest mind asks the live world all through its thinking (`can_lay`, `line_fits`, `wall_ground`, `dam_preview`, `structures`, `bank`).
    - Nothing in `Mind` itself: it holds plain data, `Arc`s and join handles.
  - Timing and determinism: replays and lockstep record commands with their tick, so late orders can't desync or break a replay. Only the AI tests need fixed timing, and `rehearsal::Round` already shows how: a fixed due tick that tests wait for and the live game takes late.
- Change:
  1. Start each `next_*` at `party * interval / 6` in `Marshal::new`, `Steward::new`, `Engineer` and the rest. S, do it with AI-2.
  2. Make the two `Cell`s relaxed `AtomicU32`s (a mark, no ordering needed; check `gc_bench`), or pass the scratch in. Add `const fn assert_sync<T: Sync>()` for `World` and `assert_send` for `Minds`.
  3. Run the minds side by side inside the tick with `gc_platform::thread::spawn_scoped_tagged`, or a small pool, each filling its own list, joined in party order. Same results on any machine. Only worth waking on ticks when a heavy planner is due.
  4. Move the searches that need only ground (ring, bridge, dam, thicket) into background jobs over a copied ground mask plus the `Arc<Terrain>`, with a due tick, like `rehearsal::Round`. `can_lay` still checks the answer when it is used.
  5. If the sim gets its own thread (docs/10), minds go with it. Steps 1 and 2 are needed either way, and a 100 ms planner would then stall the sim instead of the frame, so AI-2 is still needed.
- Verify: `match_speed` maximum; the determinism tests; a Large six-player match hosted on the 4-core minimum machine.

### AI-11 · In rain, every computer player's map is read again each second
- Kind: performance
- Payoff: medium. Removes a regular small spike in all wet matches with a computer player.
- Effort: S to M, Risk: low. No sim change.
- Confidence: CONFIRMED for how often and how much; LIKELY about 4 to 8 ms a time on a Large map (estimate).
- Evidence: the sim soaks or dries the ground once a second (`gc_sim/src/lib.rs:2442-2444`). When the count of soaked tiles moves, `Terrain::stale` is true and `follow` calls `read_soft` (`gc_ai/src/terrain.rs:272-277`, `:437-446`). That asks `ground.soft()` for every tile, and a second time if any is soft: up to 819,200 calls at 640 x 640 tiles. A Warlord's rehearsal holding the `Arc` makes `Arc::make_mut` copy the whole terrain as well. `match_speed` plays in still weather, so it has never shown this.
- Change: the sim soaks tiles in a fixed order (`soak_order`, `gc_sim/src/terrain.rs:586`). Keep the last count and set only the tiles between the old and the new one, plus the rubble list when `rubble_moves` changes. Keep the full read as a debug check. Hold `soft` in its own `Arc` so a rehearsal doesn't force a copy of the rest.
- Verify: a test that the incremental result equals the full read through a wet and a dry spell. `match_speed` with a rainy sky.

### AI-12 · Dam, ring and thicket searches do far more work than they need
- Kind: performance
- Payoff: medium. The next worst planner ticks once AI-2 is fixed.
- Effort: M, Risk: low. No sim change.
- Confidence: CONFIRMED for the counts, LIKELY for the times (tens of ms at worst).
- Evidence:
  - `steward/damwork.rs`, `dam_line` (from about :377): 9 x 9 places by 4 directions = 324 `banks` and `line_fits`, plus a `dam_preview` (walks and sorts the whole reservoir) for each new best, for each stretch of river. `find_map` goes on to the next stretch when one has no place. Every 30 s from tier 2 (:34, :106-109), and the price is looked at only afterwards (:160 on).
  - `steward/engineer.rs:1096-1150`, `lay_works`: runs the minimum cut (`ringwork::lay`, about 7,400 nodes) twice, once to find a door and once to use it. `ringwork`'s `push` starts from the source again for each path. Again every 60 s while there is no wall, 10 s after a breach.
  - `terrain.rs:672-717`, `thicket_on_way`: builds three whole-map arrays (409,600 tiles on a Large map) for one A* every 90 s, for Veterans too.
- Change: dams: skip when Grub is below the cheapest dam, remember stretches with no place until the ground changes, look at one stretch a think, and order places by bank distance so the first that fits is best. Ring: keep the flow from the first cut and only add the door's change; keep the last ring and re-lay only near a breach. Thicket: skip when home and target are already joined by the labels from AI-2, and reuse the arrays.
- Verify: AI-6's planner times before and after. `ringwork` tests, `ai_only_generals_lay_traps_veterans_wall_too`, and the thicket test stay green.

### AI-13 · Its troops stand in burning woods in Conquest
- Kind: bug
- Payoff: medium. A person can burn a whole computer army for free by lighting the wood it stands in.
- Effort: S, Risk: low. No sim change.
- Confidence: CONFIRMED
- Evidence: `gc_ai/src/lib.rs:374-375`, "its realm doesn't march its troops out of one (docs/41, step 6)". `flee_fire`, `smoke_out` and `fire_woods` run only in the Field Battle half (:399-405). The Conquest half returns at :379.
- Change: call `flee_fire` on the Marshal's wishes in both `battle` and `decide`, above `ROUTINE`, leaving out regiments on a wall or in melee. With that safe, turn on `fire_woods` for Conquest from General up, with a check that none of its own regiments, workers or buildings stand downwind.
- Verify: `tests/fire.rs` has the Field case; add the same with a Conquest mind.

### AI-14 · The Warlord doesn't rehearse in Conquest
- Kind: quality
- Payoff: medium to big. Its best trick is missing from the main game mode.
- Effort: L, Risk: medium. No sim behaviour change if the fork stays outside `World::tick`.
- Confidence: CONFIRMED
- Evidence: `gc_ai/src/lib.rs:361-380` returns before `rehearse` at :381. `World::scratch` makes a world with no Conquest state, so towers, walls and buildings are missing (docs/48:234). docs/18's level table says "Estimator plus rehearsal" for the Warlord without saying it is Field Battles only.
- Change: first, rehearse Conquest battles with no buildings within 40 tiles, using the Marshal's own `Battle` view, Captain and a `Round`: small, and it covers most meetings on the road. Later, teach the fork to copy the structures inside a radius, fixed in place with no economy, so it can also answer "do I attack this base now?" and feed AI-1.
- Verify: `conquest_arena` Warlord against General; worker time a tick from `rehearsal`'s own count, already over budget at 28 ms of other cores' time a tick for one Warlord (docs/18:469).

### AI-15 · It never shuts its gate and never aims its towers
- Kind: mechanic
- Payoff: medium. Both are cheap things people do that make a base feel defended.
- Effort: S, Risk: low. No sim change.
- Confidence: CONFIRMED
- Evidence: of the 69 `Command` variants, these useful ones are never issued by a mind: `SetGate`, `FocusTower`, `Then` (queued orders), `CallOff` (most of the price back for a building about to fall), `Untrain`, `Dismiss` (a mercenary regiment) and `HandOver` (an ally's army). The other unused ones are set-up and sandbox orders, planning ghosts for people, taking a hero by hand (forbidden on purpose, `versus.rs:356`) and `Execute` (left out on purpose, `steward/ransom.rs`).
- Change: lock the gate when enemies worth more than the guards come within 25 tiles and its own army isn't on the way home; back to Auto when clear. Each second, point towers in reach of the same target at the weakest siege engine, ladder party or hero. Use `Then` to send a regiment through a ford or round a wall in one order.
- Verify: a small Siege or walled-town test for each. The Siege survey (docs/48) should show defenders holding longer, so check that attackers don't lose even more.

### AI-16 · Give the General one plan of its own in Conquest
- Kind: quality
- Payoff: medium. Makes levels feel different in kind, not only in speed.
- Effort: S, Risk: low. No sim change.
- Confidence: CONFIRMED
- Evidence: `strategy.rs:205-240`: a General has more workers (85 against 70%), counters what it sees, scouts all game, adapts, builds full walls. It has no pushes, raids or opportunism, the same producers per tier and the same time to expand. docs/18's own measure: with equal workers it beats a Veteran about half the time. The levels are knobs by design, and a test asserts that lower levels don't raid (`conquest_ai.rs`, `ai_only_a_warlords_raiders_kill_enemy_workers`), so this is a choice to change on purpose.
- Change: `pushes: true` for the General with one push (the Warlord keeps repeating every 6 minutes), and `raids: true` with one raiding party at a time from minute 8. Update that test and the docs/18 table.
- Verify: `conquest_arena` General against Veteran and Warlord against General, 48 games each. Aim for 70% in the first without the second falling under 65%.

### AI-17 · Heroes cast at the first enemy they meet
- Kind: quality
- Payoff: medium. An ultimate spent on one militia regiment looks silly and wastes the hero.
- Effort: S, Risk: low. No sim change.
- Confidence: CONFIRMED
- Evidence: `gc_ai/src/casting.rs:27-69`: for the ultimate, then the basic, it takes the nearest single enemy in reach (8 tiles for a cast on itself) and casts. It never counts how many are hit, asks what the ability does, or looks at the state of the fight. It is the same at every level.
- Change: score each cast: enemies within the ability's radius of the best point (try each enemy's position, plus the middle of each pair), weighted by strength, or own regiments near for a rally. The ultimate needs three or more, or a battle near even or losing. Cast on a break in the odds, not on contact. Recruits keep today's rule.
- Verify: a drill with one enemy in front and four behind: it waits for the four.

### AI-18 · A CI test that never runs
- Kind: test/CI
- Payoff: small. One guard nobody noticed was off.
- Effort: S, Risk: low
- Confidence: CONFIRMED
- Evidence: `crates/gc_game/src/conquest_ai.rs:1610-1611`: `ai_veterans_clear_creep_camps` is ignored with "CI runs it with --release". CI (`ci.yml:135`) and `scripts/pre-pr-check.sh:130` run only names containing `ai_only`. No other workflow names it.
- Change: rename it `ai_only_veterans_clear_creep_camps`. Run it once first, since it may have gone red unseen. Add a check in the pre-PR script: every test ignored with that reason has `ai_only` in its name.
- Verify: it shows in the CI log.

### AI-19 · Conquest strength is never checked, and the battle check is on a flat field
- Kind: test/CI
- Payoff: medium. Every behaviour change above needs this to be safe.
- Effort: M, Risk: low
- Confidence: CONFIRMED
- Evidence: the level gates (`tests/versus.rs`) are Field Battles of 10 identical regiments a side on a flat, open map. `conquest_arena` and `tier_survey` are hand-run. The balance tournament plays factions at one level against each other, so it can't see a level get weaker.
- Change: a batch job of 24 games, General against Veteran and Warlord against General, on Ribcage and one grown map, sides swapped, reporting win rate, average length, share of army lost in failed attacks and workers lost to raids. Fail only on a big drop. Add grown-map Field Battles to `versus`.
- Verify: the report appears in `balance-report`; break something on purpose once.

### AI-20 · Split `marshal.rs` (2,889 lines) and `steward.rs` (1,971)
*Done, December 2026, as moves only. `decide` is still one function, and `engineer.rs` was left whole.*

- Kind: cleanup
- Payoff: medium. AI-1, AI-4 and AI-16 all land in `decide`, which is about 415 lines in one function.
- Effort: M, Risk: low if only moved. Do it before AI-1 and AI-4.
- Confidence: CONFIRMED
- Evidence and change. `conquest/marshal/`:
  - `mod.rs`: the struct, `tick` (:410), `battle` (:594), and `decide` (:727-1143) cut into one function for each `Goal`.
  - `siege.rs`: `siege_works` (:1585), `ramp_foot`, `siege_approach` (:2107), `sally` (:1838), `siege_rally`, stand-off spots, about 900 lines.
  - `walls.rs`: `man_walls` (:1518), `find_wall_men` (:1794), `knock_down` (:1432).
  - `heart.rs`: `HeartNow`, `keeps_home`, `hold_heart` (:1910), `ring` (:1955).
  - `aims.rs`: `attack_plan` (:1273), `best_odds` (:1334), `target`, `raid_target`, `wave_size`.
  - `mending.rs` (:1165-1225) and `march.rs` (:2717 on).

  `conquest/steward/`, where nine helpers already live: `workers.rs` (`put_to_work`, `rebalance`, `builder`, `train_workers`), `caravans.rs`, `building.rs` (`build` and its closures, sites and lanes), `training.rs` (`train_army`, `mix`, `must_arm`), `tiers.rs`. From `engineer.rs` (1,422 lines) move the bridge search (:1078-1340) to `steward/bridging.rs`.
- Verify: moves only, so an `ai_only` match with a fixed seed gives the same journal before and after.

### AI-21 · Every mind looks at everything every tick
- Kind: performance
- Payoff: small (the p99 of all six minds is 0.9 ms).
- Effort: S, Risk: low. No sim change.
- Confidence: CONFIRMED
- Evidence: `gc_ai/src/lib.rs:771-780`: with fog or cover, a full `capture` runs every tick though no mind uses it, and `capture_for` runs for each mind every tick though Conquest looks every 4 ticks at most. `remember` (`perception.rs:450-465`) searches its list for each visible enemy. River crests are worked out for each mind each tick (`lib.rs:353-357`).
- Change: ask each mind whether it is due before capturing, but keep capturing on the ticks that matter for `remember` (every 4). Capture the full view only when no fog and no cover, or when the lens asks. Work the crests out once in `Minds::tick`. Index `remember` by handle slot.
- Verify: `match_speed` median and p99.

### AI-22 · A Conquest mind has up to twice its level's orders
- Kind: bug
- Payoff: small. A fairness slip: attention is what sets the levels apart.
- Effort: S, Risk: low
- Confidence: CONFIRMED
- Evidence: `Mind::with_knobs` gives `Mind.orders` the full orders a minute (`gc_ai/src/lib.rs:231`). `Realm::new` splits the same number again, 40 and 60, between economy and army (`conquest/mod.rs:204-212`). In Conquest, torches and stances spend from the first purse (`lib.rs:525`, `:568`).
- Change: in `Mind::conquest`, hand torches and stances to the Marshal's `Orders`. Count all three in `orders_sent`.
- Verify: a test that a Conquest General sends no more than 90 orders in any minute after the first burst.

### AI-23 · Small leaks past the fog
- Kind: bug
- Payoff: small. The design promises no map hacks.
- Effort: S, Risk: low
- Confidence: CONFIRMED for the first two. LIKELY for the third (check whether a person sees drifting debris through fog).
- Evidence: an enemy regiment it last saw is forgotten the moment it dies anywhere (`perception.rs:463-464`). Buildings seen once give their live hit points through `world.structures()`, used by `hurt_bridge_below` (`steward/damwork.rs:361-373`). `brace_bridge` reads every piece of enemy debris on the map (`steward/riverwork.rs:380`).
- Change: forget a dead regiment only when its side sees the place, or after a time-out. Keep hit points as last seen. Ask for sight of the debris.
- Verify: a unit test for each. The raider's kill count leans on the first, so give it its own tally of kills it could see.

### AI-24 · The AI docs have drifted
- Kind: docs
- Payoff: small. `docs/18-ai.md` is the first thing a new session reads.
- Effort: S, Risk: low
- Confidence: CONFIRMED
- Evidence: the level table says the General reacts in 0.8 s (docs/18:414), the code has 12 ticks, 0.6 s, as docs/18:527 says. The table gives the Warlord rehearsal without "Field Battles only". docs/18:19-25 and docs/12 say minds run on their own thread; they run on the main thread. docs/18:651 says faction powers aren't in the AI's hands; the Concord's are. The header of `gc_ai/src/lib.rs` still speaks of battle layers only. The header of `ground.rs` says the sim gives nothing for high ground; since 2026-10-13 it does.
- Change: correct each, and link `map-ai.md` if it is kept.
- Verify: read-through.

---

## Short answers to the questions asked

1. **Ticks over 100 ms.** Most likely the bridge search (AI-2), all minds on one tick (AI-10). After it: dams, the wall ring and thicket (AI-12), then the rain read (AI-11). Fix the search first, then spread the looks, then threads. Threads are held up by two `Cell`s in `Combat` and by there being no snapshot with Conquest state. Order timing is safe for replays and lockstep.
2. **General over Veteran, only 57 to 62%.** The same tactics with quicker hands, and an equal army (AI-5). In Conquest its edge is the economy; it retreats no better, raids no more and plans no pushes (AI-1, AI-4, AI-16). Against a decent human it lacks: pulling out, relieving a line, a second line, two jobs at once, knowing about towers, saving workers. It already does well: scouting starts and early builds, countering by class, choosing ground, flanking with cavalry, ambushes, waiting out floods.
3. **Never used.** Clan and Choir powers (AI-3), `SetGate`, `FocusTower`, `Then`, `Untrain`, `CallOff` (AI-15). Fire in Conquest (AI-13). Items are bought (the dearest it can afford, `steward/heroes.rs`) and work passively.
4. **Levels.** They differ in reaction, attention, how often they look, slips, and strategy switches. None gets free resources or extra sight. The exceptions are AI-22 and AI-23, which are the same at all levels.
5. **Tests.** Good on placing, drills, ambushes, the estimator, determinism and whole matches ending. Missing: cost, retreats, workers, powers, Conquest strength (AI-6, AI-18, AI-19).
6. **Splits.** AI-20.

## Order suggested

- `plans/roadmap-gaps.md:110` says the full smarter-generals plan (docs/29 item 8) "is not greenlit". AI-1, AI-4 and AI-5 overlap it, so they need the owner's yes. AI-1 can also stand as a bug fix, since the journal and docs/18 say it already happens.
- Suggested order: AI-18, AI-2 step 1 and AI-10 step 1 (an hour or two together), AI-6, AI-20, AI-1, AI-3, AI-8, AI-13, then AI-7, AI-4, AI-5.

## Checked and fine

- **Fairness in general:** `capture_for` respects fog and cover, enemy buildings go through `seen_by`, orders pay the full price, reaction time and attention apply everywhere.
- **Determinism:** each mind has its own seeded random numbers, no clock decides anything in tests, and rehearsals have a fixed due tick. The "same battle twice" tests cover General and Warlord.
- **Rehearsal threading:** cores less two, a late answer is taken late in live games, nothing blocks the frame.
- **Attack marches as plain moves:** on purpose (`marshal.rs:1126-1128`), not a bug.
- **`team_play` off in Conquest:** on purpose (`marshal.rs:703-709`).
- **Taking a hero by hand:** no mind ever does, on purpose, and `versus.rs:356` tests it.
- **A besieger that keeps ground it holds instead of falling back:** on purpose, with the reason written beside it (`marshal.rs:914-927`).
- **The one-row small army at a base (`OVERWHELM`):** works as described; it stops one enemy regiment from holding up a whole attack.
- **Minds at the end of a match:** a hopeless mind concedes; one with Tithe left does not.
- **Memory:** no unbounded lists found. The journal keeps 64 lines, reads and lists are pruned by time.
- **Cover for dropped players:** seating, handing back and the ready order all look right. The only cost is the first look (AI-2).
- **Supply lines, fatigue, faction signature rules, named commanders, learning from replays:** rejected by the owner, so not proposed.
