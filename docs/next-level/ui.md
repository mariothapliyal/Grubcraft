# Findings: the interface

Line numbers in `crates/gc_game/src/main.rs` in this file are from before that file was split. `docs/codebase/game-app.md` lists where each part went.

Read at commit `4827c14` (2026-12-21). Paths are under `crates/` unless they start with `docs/` or `data/`. Nothing was built or run, so frame costs are counted, not timed. None of these changes simulation behaviour, so none needs a replay re-bless.

The world already looks like a finished game (`playtest-2026-12-01/2-clans-town-assault-wide-9m02.jpg`). The interface does not: one tiny terminal font, one-colour pixel icons, letters for portraits, and match-deciding news in a debug box. That gap is most of what separates it from a commercial RTS.

## Top 5

1. **UI-1** Replace the 8x16 one-bit terminal font with real typefaces and a picture atlas. The largest single change to how the game looks.
2. **UI-2** Give news, objectives and refusals their own panels. Today they share one five-second line in the developer overlay.
3. **UI-3** Rebuild the minimap as a texture: fog, live water, larger, and it takes attack-move and queued orders.
4. **UI-4** Fix health and morale that lie: 26 single-body units show 100% health until they die, and units that never rout show 0% morale. Small and quick.
5. **UI-5** The missing RTS hands: double-click to select a type, a control-group bar, Tab between types, several buildings at once.

Urgent and tiny: **UI-6**. In an ordinary match against the computer, `Tab` hands you the enemy's army and eyes.

---

### UI-1 · Real type and real pictures

- **Kind:** quality. **Payoff:** huge: every screen, every label and every minute of play.
- **Effort:** L in all; the first stage is S to M and gives half the gain. **Risk:** medium (layout tests). No sim change. **Confidence:** CONFIRMED.
- **Evidence:**
  - All text is `gc_render/src/debug_font.rs`: 95 glyphs, one bit a pixel, headed "for the dev overlay". `gc_render/src/shaders/overlay.wgsl:50-53` takes the nearest texel and discards the rest, so there is no antialiasing at any size.
  - `Renderer::set_ui` (`gc_render/src/lib.rs:2275`) leaves the scale unrounded on purpose. At 75, 90, 115, 125 or 150% (Settings, Larger text, or Windows display scaling at 125%) some stems are one pixel wide and some two. At 200% on a Retina Mac it is the same 8x16 letter in bigger blocks. Titles are the same glyphs doubled (`Ui::button` uses scale 2 from 44 px height).
  - Fixed width costs room: grid labels hold 9 letters, so `conquest_card::short` (`gc_game/src/conquest_card.rs:1396`) cuts every name to its first word. In `tooltips/outpost-build-tooltip.png` the build grid reads "Ember", "Ancestor", "Kite", "Watchto..".
  - Only ASCII draws (`gc_ui/src/draw.rs:194-198` prints `?`), and typing drops everything else (`gc_game/src/main.rs:7630`), so a friend called José can't write his name.
  - No textures in the UI pass: icons are 12x12 bit patterns, portraits are "the unit's initial until there is art" (`gc_ui/src/hud.rs:2310`, `draw_portrait`). `screenshots/heroes/daimyo-in-conquest.png`: a detailed mounted Daimyo on the field, a red square with "D" in his panel.
  - `docs/10-architecture.md:399` already chose an MSDF atlas. It was never built.
- **Change:** in stages.
  1. Keep every layout number. Bake antialiased glyphs of a good monospaced face at the real pixel sizes needed (scale 1, 1.15, 1.25, 1.5, 2 and the doubled title sizes) into one R8 atlas, in `tools/gc_artbake`, with Latin-1 added. The shader samples coverage and blends instead of discarding. Snap glyph origins to whole pixels. About 1 MB.
  2. Add `Font` metrics to `gc_ui::draw` (`advance`, `text_width(face, size, str)`) and move `fit`, `wrap` and the `CELL_W * chars` sums on to them. 18 files use `CELL_W` or `CELL_H`, most of them a handful of times. Then switch body text to a proportional face and titles to a display face. Both must be under the OFL and listed in `docs/dependencies.md`.
  3. Give `Quad` a third kind, a picture from an RGBA atlas. Fill it with unit and building portraits rendered from the models the unit viewer already loads, painted command icons, and a nine-slice linen frame. Use `draw_portrait` and `icons::icon` as the two choke points.
- **Verify:** the existing "text stays inside its panel" tests at 1280x720 and every UI scale; screenshots at 1x, 1.25x and 2x of the menu, settings, HUD and Guide, before and after.

### UI-2 · A news feed, an objective banner and a refusal line

- **Kind:** quality. **Payoff:** huge: the living world (camps, hamlets, floods, Titan Events, sieges) only reaches the player through this.
- **Effort:** M. **Risk:** low. No sim change. **Confidence:** CONFIRMED.
- **Evidence:**
  - Every line goes through `Running::say` (`gc_game/src/main.rs:12377`) into one slot, shown for `MESSAGE_TIME`, 5 s (`main.rs:702`). The next line replaces it, so "not enough Grub" wipes out "the enemy has lit the beacon". About 135 calls share it.
  - It is drawn by `show_overlay` (`main.rs:10263`) as white terminal text on a dark box, `[10, 12, 16, 190]` in `gc_render/src/overlay.rs:49`. It ignores the UI scale and Larger text (`set_overlay`, `lib.rs:2255`, rounds its own scale) and `overlay::layout` never wraps, so a long joined line runs off the window.
  - The countdown that decides matches is in there: `playtest-2026-12-04/15-heart-held-countdown-hollowlung-2550.jpg` shows "HEART red holds the Titan's Heart: 2:49 of 3:00" as a debug line in the corner, eleven seconds from the end of the match. `13-shrine-lost-message-hollowlung-1017.jpg` shows "You lost a Shrine" under a replay's file name.
  - Online, the box always carries "NETWORK hosting on port 47820, delay 150 ms: Player 2937 ms" (`screenshots/match-kit/2-ping-wheel.png`).
  - No history: a line missed is gone.
- **Change:** three pieces in `gc_ui`, drawn with the HUD.
  1. `feed`: up to five linen strips under the power buttons, each with an icon, a severity colour and an age. Clicking one jumps to its place; `HudState::note` already holds places. A small button opens the last 50.
  2. `objective`: a banner under the top bar's middle for the Heart, the Siege clock and "you are out", with a bar for the hold and a sound at 60, 30 and 10 s.
  3. `refusal`: one short line above the tray or by the cursor, replaced freely, with the error sound.

  Change `say(String)` to `say(News { kind, text, at })`, with `refuse(text)` for the other half. Sort the calls by hand: they are already short sentences. Leave the overlay box for `F11`, and put ping and delay in the top bar's status chip as one small signal icon.
- **Verify:** unit tests that a refusal never removes news, that five lines at the 1280 width wrap inside the strip, and that a click returns the note's place. Re-shoot playtest pictures 07, 08, 13 and 15 from the kept replays.

### UI-3 · A minimap you can read and command from

- **Kind:** quality, performance. **Payoff:** big: the most looked-at 150 pixels in any RTS.
- **Effort:** M. **Risk:** low. No sim change. **Confidence:** CONFIRMED (quad counts measured from screenshots, so approximate).
- **Evidence:**
  - No fog. `MinimapData` has no field for it and `minimap_terrain` (`gc_game/src/hud.rs:445`) is a still picture made once per map (`HudState::set_terrain`, only called at `main.rs:2475` and `8490`). Every seep, vein and river of an unexplored map shows from the first second, while `docs/08-ui-ux.md:34` lists "terrain, fog" and `docs/20-ambushes.md:227` lists minimap fog as planned work.
  - Floods, dried beds, dams and burnt woods never appear.
  - 48 to 80 cells across in 152 px; regiments, seeps, veins, camps and hamlets are all 2 to 5 px dots of similar weight. In `17-company-hired-free-company-6p-0702.jpg` you cannot tell army from scenery.
  - It redraws the picture as merged rectangles every frame: about 1,200 quads on a small map and about 2,950 on the 640-tile map, more than everything else in the HUD together.
  - Left click always moves the camera, even with Attack armed, and right click only ever gives a plain move (`gc_ui/src/hud.rs:1589-1598`, `apply_hud_event`), so there is no attack-move, no Shift queue and no rally point through it.
- **Change:** one 256x256 texture, rebuilt on the CPU at 4 Hz from terrain colour, height shading, water depth, burnt cover and the fog map (`fog.rs` already has the canvas with its three levels: tint seen-before to about 60%, leave never-seen dark). Draw it as one quad through the picture path of UI-1 stage 3, or its own bind group before that. Hide nodes in ground never seen. Units as team squares with a dark outline, camps and hamlets as small symbols, attack alerts as an expanding ring. Size 200 px at 1080p and up, with a toggle for a large one. In `Hud::minimap`, when an order is armed the left click sends it there; pass Shift; and let a right click with a building selected set its rally.
- **Verify:** the current minimap tests, plus one each for an armed click, Shift and the rally; a test that unseen ground gives the dark colour; quad count in `draws_dots_and_stays_under_the_quad_cap` with a full-size map.

### UI-4 · Health and morale bars that tell the truth

- **Kind:** bug. **Payoff:** big for its size: it misleads in every siege, every monster fight and every Concord match.
- **Effort:** S. **Risk:** low. No sim change. **Confidence:** CONFIRMED.
- **Evidence:**
  - Health is soldiers left over full soldiers (`gc_ui/src/hud.rs:1878` `draw_selection` and `2215` `draw_card`; filled at `gc_game/src/hud.rs:614-642` and `1212-1230`). Only a hero selected alone gets hit points (`hero_hp`, `hud.rs:658-661`). 22 units that are neither heroes nor workers have `models: 1`: all four rams, siege towers and wall-breakers, the Oni-Bound (520 hit points), Monolith (650), The Insolvent (640), Colossus Maw (600), Mausoleum Engine, Broodmother Bulk and others. With the 4 workers that makes 26. Each shows "1 of 1 soldiers, 100%" in green until the moment it dies. A Seiro with 800 hit points gives no sign that it is about to burn. `screenshots/orders-feedback/01-selected.png` shows the panel for a Battering Ram.
  - The hover card has the same count, so an enemy hero reads "The Maestro, 1 of 1 soldiers" (`screenshots/siege-kit-2026-12-05/ribwall-1-ember-tower.png`). You can't see whether a hero is worth chasing.
  - `never_routs: true` bakes to a morale stat of 0 (`tools/gc_bake/src/lib.rs:208-210`), a fresh regiment starts at that (`gc_sim/src/morale.rs:177`) and the check skips it (`morale.rs:245`, `if stats.morale != 0`). So Bone Pikes, Gravewardens, Lantern Wraiths, Bound Dead, Spectral Samurai, Spawnlings, summoned spirits and every worker show an empty morale bar at 0%. The steadiest troops in the game look the most broken. In a mixed selection their zeros also drag the average down (`hud.rs:623`, `642`).
- **Change:** use `World::health_of` (`gc_sim/src/lib.rs:5025`) for the bar of every regiment: it already sums the soldiers' hit points. Keep the soldier count as the text, and say "412 of 800 hit points" when full strength is one body. Add `never_routs: bool` to `Card`, `Selection` and `HoverCard`: hide the bar and write "Never routs". Leave those units out of the average.
- **Verify:** tests in `gc_ui/src/hud.rs` beside `a_selection_shows_a_banner...`; one glue test that spawns a ram, hurts it and reads the fraction.

### UI-5 · The hands of an RTS player

- **Kind:** mechanic. **Payoff:** big: a practised player reaches for these in the first minute and finds nothing.
- **Effort:** M for all four; the first is S. **Risk:** low. No sim change. **Confidence:** CONFIRMED. `docs/quick-reference.md:276` lists the first and third as not built.
- **Evidence and change:**
  1. **Double-click (or Ctrl+click) selects every visible regiment of that type.** Nothing in `mouse_button` remembers the last click. Keep `(RegimentHandle, Instant)`; on a second click on the same unit type within `DOUBLE_TAP` (`main.rs:597`, 350 ms) call `regiments_in_box` (`main.rs:4632`) with the field's whole rectangle and keep those of that type. Shift adds.
  2. **A control-group bar.** Only first person has one (`person_hud::tile_rects`, drawn by `take_command.rs:1482`); the normal HUD shows the group last recalled and nothing else. Draw a tab for each filled group above the tray: number, icon, count, a health line, red when fighting, a lock when it is an army. Click recalls, double-click centres.
  3. **Tab moves between types in a mixed selection.** Tab is taken by the sandbox (see UI-6). Add `focus: Option<UnitId>` to the selection, highlight those cards, and let hero abilities work with a hero in a mixed army: today they need the hero selected alone.
  4. **More than one building.** `Picked` (`selection.rs`) holds one structure. Let it hold several of one type so that Shift+click and double-click work, spread training over the shortest queue, and let Ctrl+n store buildings.

  Fix with it: Ctrl+n with a building or nothing selected silently empties that group (`main.rs:4668-4670` copies `selected.regiments()`, which is empty). Ignore it, or store the building. A box drag also mixes workers into an army; take fighters first unless there are none.
- **Verify:** unit tests on `Picked` and on a pure `select_type` function; two or three headless HUD tests for the group bar.

### UI-6 · Sandbox and developer keys work in real matches

- **Kind:** bug. **Payoff:** big: one stray key breaks an ordinary match. **Effort:** S. **Risk:** low. No sim change. **Confidence:** CONFIRMED.
- **Evidence:** the key match in `gc_game/src/main.rs`:
  - `Tab` (`3118`) calls `switch_side` with no check but `online` (`3000-3010`). `parties` holds the computer players too, so in an offline Conquest or Field Battle it commands the next side. Fog, HUD and orders all follow `sandbox.side`, so you see the enemy's base and can march their army away. `docs/08-ui-ux.md:113` says this is for the sandbox.
  - `L` (`3238`) has no check at all. It lists what each computer player is planning, also on the host of a network match, where the computer players' minds run.
  - `C` (`3195`) is a grid key. When the selection can't plant stakes it opens the credits as text over the battle.
  - `F9`, `F12` and `F10` change the light, the weather's look and a tuning panel in any match; `F11` prints memory numbers. All are listed for the player in `HELP_GROUPS` (`gc_ui/src/hud.rs:397-439`), beside the whole Sandbox group, in every match.
  - The window's title is debug figures every half second in every build (`main.rs:7197`).
- **Change:** a `dev_keys()` test: true in the sandbox, in a replay, or with a `--dev` flag. Put Tab, L, G, F9, F10, F12 and the credits behind it (Tab stays in replays, where changing the viewpoint is useful). Show only the groups that apply in the Scroll. Set the title to "Grubcraft" unless `F11` is on.
- **Verify:** pull the table into a pure function `allowed(key, mode)` and test each row for Conquest, Field Battle, sandbox, replay and online.

### UI-7 · Tell the player when things finish

- **Kind:** quality. **Payoff:** big: "unit ready" and "building complete" are half of how an RTS talks to you, and the first ten minutes are silent without them.
- **Effort:** S to M. **Risk:** low if derived on the UI side. **Confidence:** CONFIRMED.
- **Evidence:** `gc_sim::events::Event` has no event for a building finished, a regiment trained, an upgrade or tier done, a hero fallen or revived, or supply blocked. No news line, alert kind (`alerts.rs`: Attack, Ambush, Rout, Ping, Camp, Site, Titan, Dam) or sound (`gc_audio::SoundId`) covers them. Menus make no sound: none of the 34 `ui_sound` calls is in `run_menu`, `run_guide` or `run_post_game`.
- **Change:** a small `Ledger` in `gc_game` that compares your own structures, queues, tier and heroes with the last tick's and yields `Finished`, `Trained`, `TierUp`, `HeroFell`, `HeroBack` and `QueueEmpty`. Feed UI-2's strips, a badge when off screen, `Space` to jump, and three new sounds (built, ready, fanfare). Play a click and a page sound from `Ui::button` by having `Ui` count clicks in a frame.
- **Verify:** unit test the ledger on two hand-made snapshots. Check that a replay jump does not play a hundred at once (`leave_marks` shows the pattern).

### UI-8 · The first ten minutes

- **Kind:** quality. **Payoff:** big for anyone who is not already a player: people should pick the game up in minutes.
- **Effort:** M. **Risk:** low. No sim change. **Confidence:** CONFIRMED.
- **Evidence:**
  - Playing the computer has no door of its own. The path is Play, "Host a game for friends", a password box, Host, a lobby of six slots, Add AI, Start (`Menu::play_screen`, `lobby_screen`; `screenshots/tapestry-menus/menu-lobby-720.png`). Sandbox, a tool, sits second on the main menu; Learn is fourth.
  - The tutorial never starts itself, and `docs/quick-reference.md` lists the first-launch screen as not built.
  - Its six steps (`gc_game/src/coach.rs:61-92`) are paragraphs in a card. Nothing points at the seep, the Dojo button or the enemy. `screenshots/learn/03-tutorial-step1.png`: a text card top left, twelve greyed buttons bottom right, a camera showing the edge of the world and the sky beyond it.
  - It stops at "break a building": nothing on camera control, groups, heroes, tiers, camps, hamlets or the Heart, which won two of the four playtest matches.
- **Change:** first launch opens one card: "Learn to play (10 minutes)", "Play against the computer", "I know what I'm doing". Add **Skirmish** at the top of the main menu: one screen with map picture, faction, opponent level and Start, remembering the last choice. Give each tutorial step a `target` (world point, building type, grid slot or minimap) and draw a pulsing ring or arrow on it, dim the rest, and move the camera there once. Add three steps: a control group, a hero, and holding ground. Start the camera a little inward from a corner base.
- **Verify:** `menu.rs` harness test that Skirmish reaches a match in two clicks; coach test that every step's target exists. Watch one person who has never seen it.

### UI-9 · Marks over regiments

- **Kind:** quality. **Payoff:** big: reading a battle at a glance is the Total War half of the game. **Effort:** M. **Risk:** low. No sim change. **Confidence:** CONFIRMED.
- **Evidence:** `docs/08-ui-ux.md:155` asks for a banner over every regiment with its unit icon, a soldier bar and its morale. Built so far: a standard planted only by wavering, routing or shattered regiments (`main.rs:10806-10832`), an order tab over selected ones, and chevrons for veterans. A steady regiment, a hero or a monster has nothing over it, so strength, type and hero level need a click or a third of a second's hover each. In `08-ambush-hero-fight-marrowfen-1602.jpg` two heroes and four regiments are one knot of bodies.
- **Change:** a small plate over each visible regiment: team strip, unit icon, strength bar with its breaking mark, morale as the strip's colour. Heroes get a larger one with level and hit points, and enemy heroes a gold edge. Draw them in the UI pass from the positions `run_hud` already projects for chevrons. Setting: always, in fights and when selected (default), or Alt held. Fold them into flags in Commander View. Give plates that overlap a small upward shift.
- **Verify:** a six-player late-game replay at 1280x720 for clutter; the quad count (see UI-15).

### UI-10 · Use the bottom of the screen better

- **Kind:** quality. **Payoff:** big. **Effort:** M (S for the top bar part). **Risk:** medium: many layout tests. **Confidence:** CONFIRMED.
- **Evidence:**
  - The bar is a full-width opaque 168 px (`gc_ui/src/hud.rs:28`): 22% of a 760 px window. With nothing selected it is a blank sheet of about 750 px, 1,390 px at 1080p, that says "Click a regiment to command it", beside twelve greyed buttons. Every replay picture in both playtests looks like this.
  - With one regiment selected the panel fills at most 460 px and shows no attack, armour, range or speed; the numbers are only in the Guide.
  - The top bar gives room to its right-hand chips first, and `draw_resources` (`gc_ui/src/conquest.rs:303`) stops at the first item that does not fit. The season, the weather sentence, Ransom, Recruit, Execute, Hand over and Light the beacon all push the economy out. In `siege-maps-2026-12-05/after/gullet-keep.png` at 1280 wide "Tithe 0/250" ends about 9 px from the first chip, so one more hides it.
- **Change:** three islands instead of a bar: minimap, a tray as wide as its content (hidden when empty), the grid; the field shows between them. `hud_cover` then returns only what is opaque, so check the world pass that uses it. Selected panel: four stat chips with their upgrades. With nothing selected show the group tabs (UI-5) and idle or producing buildings. Top bar: the economy always first; prisoner and beacon buttons move to a panel by the stockade's card or a small "Prisoners 12" chip that opens one; weather becomes an icon with a tooltip.
- **Verify:** the layout tests, with a new one: every economy item is drawn at 1280 wide with all chips on.

### UI-11 · Grid buttons that explain themselves

- **Kind:** quality. **Payoff:** medium to big for new players. **Effort:** S. **Risk:** low. No sim change. **Confidence:** CONFIRMED.
- **Evidence:** `slot_colors` (`gc_ui/src/hud.rs:769`) draws `Off` and `Blocked` with the same colours, so "too poor by 5 Grub", "needs tier 2" and "not for this unit" look alike. The price line is never coloured for what is short. Greyed text has a contrast of 2.6 to 1 and its key letter 2.0, so the greyed half of the grid is hard to read at all. Clicking any unit in a building's queue takes out the last one (`HudEvent::Unqueue(_) => self.untrain()`, `gc_game/src/hud.rs:1759`).
- **Change:** give `Blocked` its own look: normal cloth, a small lock or tier numeral, and the short resource in madder on the price line. Hide slots that mean nothing for the selection instead of greying them. Let a tooltip say "You have 95 of 150 Grub". Two-line labels ("Ember / Dojo") now, whole names with UI-1. For the queue, `Command::Untrain` takes only the last; either draw the cross on the last item only (S) or add an index to the command (a sim and format change, so separate).
- **Verify:** `button_states_read_differently` in `ui.rs` is the pattern for the grid.

### UI-12 · Team colours and contrast

- **Kind:** quality. **Payoff:** medium; decisive for roughly one man in twelve. **Effort:** S. **Risk:** low. No sim change. **Confidence:** CONFIRMED (computed: Machado simulation, CIE76 distance, WCAG contrast).
- **Evidence:**
  - `colorblind_palette` and `high_contrast_banners` are saved, shown as switches and read by nothing (`gc_ui/src/menu.rs:2334`, `2339` are their only uses). The screen says so itself: "Not working yet: palette, banners." (`menu.rs:2380`).
  - `PLAYER_COLORS` (`gc_ui/src/lobby.rs:16`): the closest pair, Bone and Jade, is 46.7 apart to normal sight, 28.4 with deuteranopia and 25.0 with protanopia. On the minimap's grass a red dot falls from 82 to 17 with deuteranopia, and on woods from 83 to 9 with protanopia. Jade on grass is only 20 for anyone.
  - The Siege panel writes "taking 4/20 s" in weld on linen (`gc_game/src/siege_ui.rs:318`): 1.6 to 1. The full and hurt colours of health bars are 1.2 to 1 against each other. Edge badges reuse three colours for eight kinds and tell them apart by a letter (`alerts.rs:46-72`).
- **Change:** pick the shown colour in one place, `color_of` (`gc_game/src/main.rs:1985`) and `Party::color` for the viewer's machine only: with the switch on, use sky (86, 180, 233), green (0, 158, 115), white (245, 245, 240), black (30, 30, 34), navy (26, 40, 110) and orange (230, 159, 0), whose closest pair is 39.5 in the worst of the three. Say the colour's name from the same table in news. High contrast: a 2 px ink-and-white edge on banners, dots and plates. Use `WAVER_INK` for weld text on linen. Give badges icons.
- **Verify:** a test that computes the least distance under both simulations and the contrast of each text and ground pair in `theme`.

### UI-13 · Settings in pages, with what players look for first

- **Kind:** quality. **Payoff:** medium. **Effort:** M. **Risk:** low. No sim change. **Confidence:** CONFIRMED.
- **Evidence:** every field traced to its reader. Dead: the two in UI-12. Work but have no row: `look_invert_y` and `eye_fov` (`take_command.rs:417`, `330`), `guard_toggle`, `sprint_toggle`, `check_for_updates`. Missing altogether: camera speed, edge scrolling on or off (`EDGE_SCROLL_PX` is a constant, `main.rs:391`, and the bottom edge is switched off in matches), tooltip delay, resolution scale, and a Controls page. The screen is a fixed 880x680 panel of two full columns, so nothing more fits; at 1080p it is a small island of 8 px text (`settings-Ultra-1920x1080.png`).
- **Change:** tabs: Graphics, Sound, Interface, Controls, Accessibility. Add the missing rows, a Reset button per page, and one line of help for the row under the mouse. Remove a switch until it does something.
- **Verify:** a test that every `Settings` field is either named on a page or in a short list of file-only fields, so the next one can't be forgotten.

### UI-14 · Key rebinding

- **Kind:** quality. **Payoff:** medium to big: a must for a finished RTS, and AZERTY players see wrong letters today. **Effort:** L. **Risk:** medium: the order of checks in the key handler matters. No sim change. **Confidence:** CONFIRMED.
- **Evidence:** 194 uses of `KeyCode` in six files: `main.rs` 128 (`GRID_CODES` 570, the handler about 2976 to 3290, `menu_key` 7626, `guide_event`, `viewer_event`, `tune_key` 12222, `light_key` 12316, `digit` 12875), `take_command.rs` 47 (`person_key` 440 and the walking keys), `wall_tool.rs` 9 (`wall_key` 786), `match_kit.rs` 4, `faction_powers.rs` 3 (F2 to F5), `post_game.rs` 3. All match the physical key, so positions are right on any keyboard, but the letters shown are fixed text in `GRID_KEYS`, `POWER_KEYS`, `HELP_GROUPS`, tooltips, the coach's steps and rules, hints and the Guide.
- **Change:** `enum Action` (about 70), `Bindings { map: Vec<(Context, Chord, Action)> }` in `Settings`, and `resolve(contexts, chord) -> Option<Action>`, where contexts is the ordered list the handler implies today (text, chat, first person, laying, wall tool, card, powers, battle, sandbox). Move one context at a time, starting with the grid, then the rest of the battle keys. `label(Action)` gives the text everywhere; write `{Attack}` in coach and tip strings and fill it in. Use winit's logical key for the label so AZERTY reads right. The Controls page lists the actions, takes a key and warns of a clash in the same context.
- **Verify:** a test that the default table gives the same action as today's match for every key and context; a test that no player text names a key by hand.

### UI-15 · What the interface costs, and the silent limit

- **Kind:** performance, bug. **Payoff:** small to medium. **Effort:** S. **Risk:** low. **Confidence:** the drop is CONFIRMED in code; that a real match reaches it is LIKELY (log the peak on a six-player replay to settle it).
- **Evidence:**
  - The GPU side is fine: one instanced draw, at most 131 KB written a frame. The CPU side builds everything again each frame: a scan of all regiments for dots and again for chevrons, all buildings and nodes, a `String` for each card name, chip and price, a few short `Vec`s, and boxed closures in `draw_resources`. Expect tenths of a millisecond, not a frame-rate problem. It is worth measuring before spending time on it.
  - `DrawList::push` drops quads past 8,192 without a word (`gc_ui/src/draw.rs:155`), and what is drawn last goes first: tooltips, hover card, help, tutorial card. A six-player late match has about 2,950 for the minimap picture, up to 72 for each three-chevron veteran (`draw_chevrons` is 12 quads a chevron, drawn twice), and about 2,000 for the open Scroll.
- **Change:** UI-3 removes the largest share. Make a chevron an icon glyph (1 quad, not 12). Count drops in `DrawList`, log the first, and show the peak in the `F11` overlay. Add UI build time to the frame stats.
- **Verify:** a HUD test with 300 regiments, 60 veterans, a full-size minimap and the Scroll open, asserting nothing is dropped.

### UI-16 · A battlefield that loads instead of freezing

- **Kind:** quality. **Payoff:** medium. **Effort:** S for a card, M for a worker thread. **Risk:** low. **Confidence:** CONFIRMED that it runs in one piece on the main thread with no loading screen; how long it takes is LIKELY 2 s or more on large maps (`docs/27-living-land.md:293` measured about 2 s for a 768 map alone; `docs/01-vision.md:71` allows 3 s).
- **Evidence:** `MenuAction::StartMatch` calls `start_match`, then `restart_match` (`gc_game/src/main.rs:7748`, `7989-8060`), which makes the map, the scenery and the world before returning. The only "loading" text in `gc_game` is for the replay list. The menu just stops answering.
- **Change:** first, draw one frame of a loading card (map picture, both armies' banners, one tip from the primers), then start. Later, move map and scenery making to a worker as `map_preview.rs` already does and show real progress.
- **Verify:** log the time from click to first frame, per map size.

### UI-17 · Choosing a map, and a lobby that remembers

- **Kind:** quality. **Payoff:** medium. **Effort:** M. **Risk:** low. No sim change. **Confidence:** CONFIRMED.
- **Evidence:** the map is a stepper through 18 names in a Field Battle, 12 in Conquest and 17 in a Siege (`maps_for`, `gc_ui/src/lobby.rs:644`), one click each with one picture shown. The lobby fits about a dozen options in the header, the row, the strip and the footer (`Menu::lobby_screen`, 600 lines) with cut labels ("Mode: Field B.." in `menu-lobby-720.png`). `Menu::host` starts from `LobbySettings::default()` each launch, and `Settings` keeps only `last_game`, so the host sets everything again every evening.
- **Change:** a map page: a grid of pictures with player count, size and blurb, from the preview worker. Group the rules under "Match rules" with a one-line summary for guests. Save the last `LobbySettings` and the computer slots in `Settings`.
- **Verify:** `menu.rs` harness; a settings round-trip test.

### UI-18 · Watching replays

- **Kind:** quality. **Payoff:** medium. **Effort:** M (S for the bar without going back). **Risk:** low. **Confidence:** CONFIRMED.
- **Evidence:** a replay shows a debug line, "REPLAY name 7:02 of 30:09". Pause, speed and side are keys only; there is no timeline (`HudEvent` has no such event). `jump_to` can already run forward to a tick, for Watch. The match report has graphs and battles but no table of what each player trained, lost, killed, gathered or built. `Chronicle` already follows every regiment's losses and kills and every player's income; what was trained and built would be new counters there (no sim change). Its income graph is a jagged line of raw ten-second samples (`16-postgame-heart-win-hollowlung-2601.jpg`).
- **Change:** a bar along the bottom in replays: play, speed, a timeline with battle marks from the chronicle, and side buttons in team colours in place of Tab. Going back means playing again from the start or from a kept state, so start with forward only. In the report add a Summary tab with a row for each player, and smooth income over a minute.
- **Verify:** `gc_ui` tests for the bar; `post_game.rs` layout tests for the new tab.

### UI-19 · One layout toolkit

- **Kind:** cleanup. **Payoff:** medium: it makes UI-1, 2, 10 and 13 cheaper. **Effort:** M. **Risk:** low with the present tests. No sim change. **Confidence:** CONFIRMED.
- **Evidence:**
  - Two widget systems: `Ui` for menus and `Hud` with bare `Press` and `Rect` sums. Two stitched borders (`DrawList::stitched_border`, `ui.rs:690 stitch`), two banners (`Ui::banner`, `hud.rs banner`), three tooltip types (`Tip`, `KitTip`, the Place panel's).
  - `Hud::top_bar` (335 lines) repeats one yellow button block for Help, Guide, Place, Hand over and the chips. `gc_game/src/hud.rs` passes them as five `(String, String, bool)` tuples.
  - `menu.rs` writes the same eight lines for a choice of an enum 24 times (`ALL.iter().position(..)`, names, `stepper`, write back), twice over for most, since Play and Lobby repeat each other.
  - Cards are laid out by hand in `coach.rs`, `siege_ui.rs` and `take_command.rs`. `run_hud` is one function of about 870 lines; `lobby_screen` 600.
- **Change:** in `gc_ui::layout`: `Row` and `Column` cursors (grow `Stack` in `menu.rs`), `Rect::split_*`, `Grid`. In `ui`: `choice<T: Named>(rect, label, &mut T)` for the 24, one `Tooltip`, one `Banner`, one `Chip`. Let the HUD use `Ui` for its buttons, with ids by name. Split `run_hud` into `gather_*` functions that each fill one part of `HudData`, and `lobby_screen` by section.
- **Verify:** no picture should change: compare draw lists before and after in a test for each screen.

### UI-20 · Guide polish and small wrong words

- **Kind:** bug, quality. **Payoff:** small each, but all of them show. **Effort:** S. **Risk:** low. **Confidence:** CONFIRMED.
- **Evidence and change:**
  - The Mechanics list tags entries "core" and "M4", our own milestone names (`gc_game/src/mechanics_data.rs:129` to `1436`; `11-codex-guide-mechanics-tiers.jpg`). Use "Basics" and "The living world", as list headings.
  - "See also" rows are plain text (`gc_ui/src/guide.rs:809-812`), though `Guide::show` can already jump to an entry. Make them links, and add a search box. The card is two thirds empty in `12-codex-guide-titan-events-entry.jpg`: give each rule a small picture as Quick Start does.
  - "AMBUSH! violet's The Refractor shot from hiding at your The Queen-in-Waiting" (`08-ambush-hero-fight-marrowfen-1602.jpg`): `alert_ambushes` (`main.rs:7317`) does not drop "The " as `camp_news` does (`9797`). Share one `short_name`.
  - `docs/08-ui-ux.md` still opens with a layout that no longer matches (minimap with fog, idle worker place). Mark it as the goal.
- **Verify:** a test over every news function with a "The ..." unit that no line holds "your The" or "'s The".

---

## Suggested order

UI-6 and UI-4 first: both are small bug fixes. Then UI-2 with UI-7, UI-1 stage 1, UI-5 part 1 and UI-11. Then UI-3, UI-19 and the rest of UI-1, which UI-8, 9, 10 and 13 lean on. UI-14 last of the large ones, once the key handler is being split anyway.

## Checked and fine

- **Volumes, V-sync, frame cap, full screen, clarity, tilt shift, blood, larger text, shake, hints, hero view:** all saved and all applied. `docs/quick-reference.md` is right about the two that are not.
- **Click handling:** `Press` arms on press and fires on release over the same widget, in menus and HUD alike, with tests.
- **Execute prisoners** asks for a second click; Surrender too; Enter never surrenders.
- **UI drawing on the GPU:** one draw call, and the world under the opaque bar is not drawn (`Renderer::set_covered`).
- **Interface sharpness is independent of the 3D resolution** chosen by the graphics presets.
- **Settings file:** a broken file, an old one, an unknown preset and hand edits are all handled and tested.
- **Tooltips and hover cards** stay on the screen at the corners and wait a third of a second.
- **Guide numbers** are read from rosters and simulation constants, with tests for every unit and building; "See also" names are checked.
- **Text that isn't ASCII** can't crash anything; it shows as a question mark.
- **The match report covered by the status box** (pictures 10 and 16) is fixed: `show_overlay` is empty while the report is open.
- **The tutorial card's cut last line** (`learn/03-tutorial-step1.png`) is fixed: it now reads "F7 skips a step, Shift+F7 ends it".
- **Workers shown "Wavering 20%"** in older pictures: gone since workers stopped having morale. They now show 0%, which is UI-4.
- **The pause menu** stops the simulation offline; a network match goes on behind it, as intended.
- **Voices for "under attack" and "routing"** exist, with cool-downs.
