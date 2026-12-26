# Map: the interface (`gc_ui` and its glue in `gc_game`)

For a developer new to the area. Sizes are lines including tests, as of 2026-12-21.

## The shape of it

- `crates/gc_ui` (about 21,800 lines) lays out and draws every menu, the battle HUD, the Guide, the lobby, the match report and the Place panel. It has no GPU code and knows nothing of the simulation. It depends only on `gc_data`, `gc_platform`, `gc_type`, `ron` and `serde`.
- `crates/gc_scroll` paints the war scroll on the CPU ([54](../54-war-scroll.md)).
- `crates/gc_type` holds the two typefaces and the war scroll's, their measures (`set`, `advance`, `width`, `baseline`) and their rasteriser.
- `crates/gc_game/src` holds the glue: it reads the world, fills plain structs (`HudData`, `GuideData`, `PostGame` and so on), hands them to `gc_ui`, and turns the events that come back into simulation commands. Most of it is `impl Running` spread over many files.
- `crates/gc_render` draws the result. `ui_text.rs` and `shaders/ui.wgsl` draw the UI (`Renderer::set_ui`), where kinds 5 to 14 are the textured look (`ui_text/skin.rs`); `overlay.rs` and `shaders/overlay.wgsl` draw the developer overlay's text (`Renderer::set_overlay`).
- `gc_net` depends on `gc_ui`, because the lobby model and the `Network` trait live in `gc_ui::lobby`. `gc_match` reads the lobby types and `PLAYER_COLORS` from there too.

Everything on screen is a `Quad`: a solid rectangle, or one glyph, carrying face, size, character and a pen position to an eighth of a UI pixel (`gc_type::GlyphCode`). Body text (text scale 1) is Fira Sans Condensed 500 at 15 px in a 16 px line; titles (scale 2 and up) are Cormorant SC 700 at 15 px a step. `gc_render` rasterises glyphs at their size on screen into a coverage atlas as they are first wanted. The developer overlay keeps the one-bit font of `gc_render::debug_font`. A quad can also be a picture: a 96 pixel cell of the portrait atlas (`DrawList::portrait`; `gc_ui::portraits` finds a unit's or building's cell by name; the game gives the renderer the atlas once, at start, where it is 1,536 by 1,248 texels, 7.7 MB, with no mips: the shader takes four samples a pixel) or the live picture, 512 by 512, which is the minimap or a map preview (`DrawList::picture` with a `MapPicture`, uploaded when its id changes). One frame has one live picture. It is all still one draw call. Icons, chevrons and banners are runs of rectangles.

## Modules in `gc_ui`

| Module | What it is for | Key types |
|---|---|---|
| `draw` | The draw list, rectangles, text helpers | `DrawList`, `Quad`, `Rect`, `LINE_H`, `MAX_QUADS`, `fit`, `wrap`, `tail`, `text_width`, `typable` |
| `ui` | The widget toolkit for menus, and the colours | `Ui`, `UiInput`, `Press`, `ButtonStyle`, `theme` |
| `skin` | The look: dark leather and iron panels, bronze frames, metal buttons, and the parts of the baked atlases (`assets/ui-skin.png`, `ui-grain.png`, `ui-skin.txt`) that each look quad draws. The codes match `gc_render/src/ui_text/skin.rs` | `Part` |
| `icons` | The 78 game-icons.net pictures, in the order of `assets-src/ui/icons.txt` (baked to `assets/ui-icons.png`) | `Icon`, `icon` |
| `portraits` | Which cell of the atlas shows a name, the framed picture, and text that reads over one; a name with none shows its first letter | `cell`, `framed`, `plated`, `caption`, `LIST` |
| `menu` | All menu screens, in `menu/`: `play.rs` (setting a game up), `lobby_page.rs`, `army_page.rs`, `skirmish.rs`, `saves.rs`, `settings_pages.rs`, `welcome.rs`, and `pages.rs` for the rest | `Menu`, `Screen`, `MenuAction`, `Page`, `Stack` (private) |
| `remember` | What the menus keep between launches | `SkirmishMemory`, `HostMemory` |
| `keys` | The keys a player can change: actions, defaults, the player's table, and the text a key is shown as. Text names a key as `{ActionId}`, filled in by `draw`'s `text`, `wrap`, `fit` and `text_width`. The game's key handler reads default keys: `gc_game/src/bound_keys.rs` translates a press first | `Action`, `Bindings` |
| `lobby` | The lobby model, match settings, map list, team colours, the network contract | `LobbySettings`, `Slot`, `MatchStart`, `Network`, `LocalNetwork`, `PLAYER_COLORS`, `MAPS` |
| `settings` | The saved options and their file | `Settings`, `GraphicsPreset`, `GraphicsStatus` |
| `hud` | The battle HUD: top bar, minimap, tray, command grid, tooltips, hover card, Marshal's Scroll. `hud/`: `data.rs` (what goes in and out), `top_bar.rs`, `minimap.rs`, `tray.rs`, `slots.rs` (the grid), `tips.rs` | `Hud`, `HudData`, `HudInput`, `HudEvent`, `HudLayout`, `GridSlot`, `Card`, `Selection`, `MinimapData`, `HELP_GROUPS` |
| `group_bar` | The control-group tabs and the whole-army button over the bar's left end; `row`, which first person's group tiles use too | `GroupBar`, `GroupTab`, `row` |
| `plates` | The plates over regiments: which the setting wants, where each goes (inside the field, stepping up off one another), how a crowd shrinks to fit the quads left, and how each is drawn. `gc_game/src/plates.rs` fills them | `Plate`, `HeroPlate`, `wanted`, `draw` |
| `conquest` | Economy items on the top bar, building card and queue, node and camp dots, tips card | `TopBar`, `StructurePanel`, `QueueItem`, `NodeDot`, `TipsCard` |
| `alerts` | Edge badges for off-screen events, the idle worker button | `Alert`, `AlertKind`, `AlertData` |
| `orders` | Words and pictures for what a regiment does and why it wavers | `Order`, `Wait`, `Orders`, `why` |
| `hero`, `powers`, `parley`, `placer` | Hero panel, faction power buttons, hamlet and company panel, the sandbox Place panel | `HeroPanel`, `PowerButton`, `ParleyPanel`, `PlacePicker` |
| `match_kit` | Chat, pings, ping wheel, surrender vote, pause and catch-up banners | `ChatBox`, `KitData`, `Wheel` |
| `loading` | The loading screen: the match's card (mode, map, who plays which faction with the computer's level), its picture, a tip, a bar saying what is being done, and Cancel where it can be called off | `Card`, `Seat`, `Along`, `screen` |
| `guide`, `quick_start`, `primers` | The Guide and its first page, the Learn screen's lessons | `Guide`, `GuideData`, `GuideEntry`, `Primer` |
| `post_game` | The match report | `PostGameScreen`, `PostGame`, `PostGameEvent` |
| `viewer` | The unit viewer's side panels | `Viewer`, `Entry` |

## Glue modules in `gc_game/src`

| Module | What it does |
|---|---|
| `hud.rs` | `Running::run_hud`, which builds `HudData` and draws. Also `apply_hud_event`, `battle_press` and `finish_armed_order` (grid orders), `top_bar` and projection helpers. `hud/`: `state.rs` (`HudState`, what the HUD keeps between frames), `hover.rs` (what lies under the mouse), `ransoms.rs` (the prisoner buttons), `place_units.rs` (the Place panel), `words.rs` (words and pictures for orders) |
| `conquest_card.rs` | What the grid offers for a building, workers and the build menu (`Action`, `Card`, `conquest_card`, `card_press`), and the right-clicks that mean more than a move: man, climb, rally, gather, focus a tower |
| `selection.rs` | `Picked`: regiments or one building, never both |
| `guide_data.rs`, `mechanics_data.rs` | Join rosters, `data/guide/*.ron` and simulation constants into `GuideData`. `blurb_book` and `tip_book` feed tooltips and building tips |
| `coach.rs` | The First Harvest tutorial and the contextual hints, both decided from one `Snapshot` |
| `load_tips.rs` | The tips the loading screen shows (their rules are in `quick-reference.md`) |
| `tale.rs`, `war_scroll.rs` | The war scroll: its words from the `Chronicle`, and the photographs of the past ([54](../54-war-scroll.md)) |
| `post_game.rs` | Builds the match report from the `Chronicle`; opens it, and runs Watch and Restage |
| `siege_ui.rs`, `titan_ui.rs`, `company_ui.rs`, `parley.rs`, `site_ui.rs`, `sky_news.rs` | Words, marks, tooltips and news of each system |
| `camp_marks.rs`, `hamlet_marks.rs`, `site_marks.rs` | Remembered views of world sites, for fog |
| `person_hud.rs`, `take_command.rs` | The first-person screen. `person_hud` is the pure layout half |
| `match_kit.rs`, `faction_powers.rs`, `wall_tool.rs` | Chat and pings, F2 to F5 powers, the wall tool, each with its own keys |
| `map_preview.rs` | Makes lobby map pictures on a worker thread |
| `lens.rs` | The AI lens, a developer view |
| `input.rs` | The window event handler (`window_event`, which holds the battle keys), `mouse_button`, `menu_key`, `run_menu`, `run_guide`, `guide_event`, `viewer_event` |
| `groups.rs`, `picking.rs` | Control groups, and box select (`regiments_in_box`) |
| `overlay.rs` | `post`, `tell`, `refuse`, `tuner_text` and `show_overlay` |
| `objectives.rs`, `ledger.rs` | The banners' contents, and what the side has finished |
| `marks.rs`, `news.rs` | `leave_marks`, which turns events into news, and the news functions it calls |

## One frame

1. `window_event` in `input.rs` gets keys and mouse. If a text field, chat, menu, guide or viewer has the keyboard, the event goes to `menu_key`, `guide_event`, `viewer_event` or the chat box. Otherwise one long match on `KeyCode` runs. Mouse presses go to `HudState::press_left` and friends when `hud_wants_mouse` is true, else to the field.
2. The simulation ticks. Events are read per tick, so anything built from `World::events` must run inside the tick loop, not once a frame.
3. `Running` picks one screen: the Guide, the post-game screen, the menu, the first-person screen, or `run_hud`.
4. `run_hud` empties and refills the vectors in `HudState` (dots, blocks, nodes, cards, camps), builds `HudData<'_>` borrowing from them, clears `hud.draw`, draws the band box, then calls `Hud::frame(draw, screen, input, data)`. After that it draws extra pieces (hover card, world tooltips, the match kit, the coach's card).
5. `Hud::frame` returns `HudEvent`s. `apply_hud_event` carries each one out. Orders go into `human_orders` as `PlayerCommand`s and take effect on a later tick, through the network when there is one.
6. `upload_ui` copies the quads into `ui_quads` and calls `Renderer::set_ui`, which writes one instance buffer. The UI is one draw call.
7. `run_news` draws `gc_ui::news::Feed` (strips, log, objective banners, replay line, refusal) round the cards already drawn, and moves its quads under the HUD's own so tooltips cover it. The open log stays on top.
8. Separately, when `sandbox.dirty` is set, `refresh_overlay` rebuilds the dev overlay's box at the top left, in the debug font: the stats tuner, the credits, the lens and light panels, and `F11`'s figures.

Menus follow the same path with `Ui` instead of `Hud`: `Ui::begin_frame(input, screen)`, `Menu::frame(&mut ui) -> MenuAction`, `Ui::end_frame`, `upload_ui`.

## Units and scale

- All layout is in UI pixels as `i32`. `Running::ui_screen` gives the window in UI pixels and the scale; `ui_cursor` gives the mouse in the same units.
- Scale is the window's scale factor times the UI scale setting (75% to 150%) times 1.25 with Larger text (`Settings::effective_ui_scale`), held to what leaves the window `settings::MIN_SCREEN` (853 by 480 UI pixels), so no button is ever off a small window. It is not rounded.
- The overlay box rounds its scale to a whole number and does not follow the UI scale setting.
- Menus and panels must fit 1280 by 720. Many tests check it.
- The band at the screen's foot is `BAR_HEIGHT`, the top bar `TOP_BAR_HEIGHT`. `HudLayout::bar` is that band: panels over the field stand above it. Only the islands in it are opaque (`Hud::islands`, `HudLayout::map_island` and `grid_island`, and the tray's, as wide as its content), so the gaps are the world's; `run_hud` tells the renderer of the islands (`Renderer::set_covered`) and the world under them is not shaded. An island must stay opaque. What shows the world (plates, box select) runs to the screen's foot.
- The top bar measures its chips (`chips_width`) and says less, step by step, until the economy fits. `the_economy_fits_at_1280_whatever_the_faction_the_name_and_the_chips` holds the worst case: a new chip or meter goes there.

## Clicks

- `Press` is the shared rule: a widget arms when the button goes down on it and fires when it comes up on the same widget. Both `Ui` and `Hud` use it.
- `Ui` widgets take ids in call order. A widget that comes and goes must keep the count steady with `Ui::reserve_ids`, or the text focus jumps to another field.
- `Hud::wants` says whether the mouse belongs to the HUD. A panel drawn over the field must be added there, or clicks fall through to the battle. `hero`, `parley`, `placer`, tips and help all do this.
- The minimap follows the press like a slider, not the release. While the mouse is on the large map (Shift+M, or the button on the small map's corner), no widget under it gets the mouse. The prisoners' panel under its chip works the same way; a click anywhere off it closes it.
- What a click brings must not move what was clicked: the group tabs stand above the band with a tray or without, or the second click of two would land on a card.
- `SlotState::Off` does not click. `SlotState::Blocked` clicks, so the game can say why. `Off` with no name is drawn bare; `Blocked` keeps its look, with `short`, `lock` and `why` saying what is missing.

## Data flow for text

- News: `Running::post(News)` adds a strip and a log line, `tell` is a tool's note, `refuse` is the answer to something tried (its own line, never a strip). `gc_ui::alerts::AlertKind` gives news and edge badges one list of kinds, colours and pictures.
- News lines are pure functions in the module that owns the system (`siege_ui::news_line`, `company_ui::news_line`, `titan_ui`, `site_marks`, `hamlet_marks`), with tests on the words.
- Building and unit words for the Guide come from `data/guide/<faction>.ron`: `buildings` (name, summary, tips), `units` (name, tagline, summary, notes). `data/guide/classes.ron` holds which class is strong and weak against which. Numbers never go in these files; they are read from the rosters and simulation constants.
- Mechanics entries are written in `mechanics_data.rs` with their numbers read from `gc_sim` constants.
- Tooltips for grid slots come from `GridSlot` (title, text, price line) filled in `hud.rs` and `conquest_card.rs`. World tooltips come from `camp_or_item_under_cursor`.

## Invariants

- `sandbox.side` is the side the player commands, sees as and is shown for, everywhere. In a real match it is set when the match starts.
- `online` is `Some` only in a network match. Anything that would change this machine's game alone must check it.
- The interface never changes the world. It only pushes `PlayerCommand`s. A UI change needs no replay re-bless.
- `gc_ui` must not learn about `gc_sim`. When it needs a simulation idea (an order, a morale reason), it has its own type and the game maps to it. `the_uis_reason_bits_are_the_simulations` checks the one mapping done by bits.
- Text is measured in pixels (`text_width`, `fit`, `wrap`), never by counting characters. The faces have Latin, Latin-1, Latin Extended-A and a little punctuation (`scripts/subset_fonts.py`); anything else draws as a question mark, and typing drops it. The guide files, the coach and the mechanics entries are still held to ASCII by tests.
- What fog hides must not be read. Use `World::sees`, `fog.sees_tile`, `buildings::shown_to` or the `*_memory` views, as the existing panels do.
- The draw list holds at most `MAX_QUADS`. Past that, later quads are dropped, counted in `DrawList::dropped` and logged once, so draw what matters most first. What stands over regiments (plates, order tabs, chevrons) is drawn last, in the room the rest leaves, and turned under it.

## Where to make common changes

- **Add a setting:** a field with a serde default in `Settings`, a clamp in `sanitize`, a row in `ROWS` with its arms in `reset` and `setting_row` (`menu/settings_pages.rs`), and the reader. A test fails for a field that is on no page and not in `FILE_ONLY`.
- **What the menus remember:** `remember.rs` (the Skirmish choices and the last hosted lobby), saved by name.
- **Team colours:** `lobby::team_color(index, colorblind)`; the game repaints its parties with `team_colors::repaint`, and recordings keep the lobby's colours.
- **Add a match rule to the lobby:** a type in `lobby.rs` with `ALL` and `name`, a field in `LobbySettings`, a stepper in both `play_screen` and `lobby_screen`, the read-only text for guests, the network message in `gc_net`, and the replay header if it changes play.
- **Add a grid order:** a slot constant and an icon in `gc_ui::hud`, the slot's text in `run_hud`, the action in `battle_press`, the key in `window_event` (`input.rs`), a line in `HELP_GROUPS`, and `docs/quick-reference.md`.
- **Add a building action:** `Action` in `conquest_card.rs`, its slot in the card builder, its words in `describe_card`, its effect in `card_press`.
- **Add news:** a pure line function with a test next to the system, a call from `leave_marks` (`marks.rs`), and `HudState::note` if it has a place.
- **Add a unit or a building:** add its line to the end of `assets/portraits.txt` (its name, a tab, the model it wears), make its picture (`assets-src/portraits/README.md`), and give `assets/portraits.png`, the stand-in, room for one more cell.
- **Add an alert kind:** `AlertKind` in `alerts.rs` (letter and colour), then `HudState::note`.
- **Change a colour:** `gc_ui::ui::theme`. Team colours: `PLAYER_COLORS`, which reach the field through `Party::color` and `color_of` in `main.rs`.
- **Add a Guide entry:** the faction's file in `data/guide`, or `mechanics_data::entries`. Tests fail if a roster name has no entry or an entry names nothing.
- **Change the font:** the files in `crates/gc_type/fonts` (made by `scripts/subset_fonts.py`) and the sizes in `gc_ui::draw`.

## Keys

Battle keys are matched by physical key (`KeyCode`) in nine files: `input.rs` (most, in the match in `window_event`), `sandbox_tools.rs` (the sandbox and developer keys), `take_command.rs` (`person_key`), `wall_tool.rs` (`wall_key`), `main.rs` (`GRID_CODES` for the twelve slots), `convert.rs` (`digit`), `match_kit.rs` (`chat_key`), `faction_powers.rs` (`KEY_CODES`) and `post_game.rs`. The names shown to the player are separate text: `GRID_KEYS`, `POWER_KEYS`, `HELP_GROUPS`, the tooltips, the coach's steps and the guide. A test ties `GRID_CODES` to `GRID_KEYS`; nothing ties the rest.

The order of the checks matters: text entry, chat, first person, turning a building being placed, the wall tool, the sandbox tools that are off in this kind of match, the build menu and building card, faction powers, then the battle grid and everything else.

## Gotchas

- `run_hud`, the key handler and `Menu::lobby_screen` are very long functions (about 880, 520 and 600 lines). Read the comments before moving a block: several orders of drawing and matching are on purpose.
- The feed draws only with the HUD. The first-person screen shows banners under its hint and the latest refusal or news in its status place. Behind the menu, the Guide and the post-game report neither shows.
- `Feed` keeps its own `Press` and covered rectangles: `HudState::wants` asks it as well as `Hud`.
- `MapGround` (`gc_game/src/map_picture.rs`) samples the ground once when a map is loaded. `Running::draw_map` lays floods, ice, dams, fires, fog and marks over it every 200 ms. The frame reads the world (`map_live.rs`) and a thread paints the picture; F11 shows how long painting took. Land out of sight stays as last seen: `Land::look` compares a few rows of it with the world every frame, and `forget_land` starts it afresh when a replay is wound or the side watched changes.
- A click on the minimap sets `hud.map_aim`, which makes `cursor_ray` point straight down at that spot, so every order picks its target as it does on the field.
- `TopBar` items are drawn left to right until one does not fit. The status strip and the chips on the right are laid out first, so a new chip can push an economy item off a narrow window.
- `Selection`, `Card` and `HoverCard` take their health bar from hit points (`hp`, from `World::health_of`), which the breaking point marked on it is a percent of too. The words beside it count soldiers, or hit points for a single body.
- Units that never rout have a morale stat of 0, so `morale_points` is 0 for them.
- A replay is watched with the same HUD. Every action must check `watching`.
- `Tab`, `L`, `G`, `F9`, `F10`, `F12` and `C` (credits) are sandbox or developer keys: `sandbox_tools_on` in `sandbox_tools.rs` keeps them to the sandbox and replays, and `HELP_GROUPS` lists them in its last group, which a match leaves out.
- The overlay box, with the last message in it, is hidden while the menu, the match report or the showroom is open.
- A grid slot's label is the whole name. `hud::label_lines` breaks it over two lines to fit the button, and shortens it only when two lines are not enough. A slot with a `price` has it at the top right, beside the key, in place of the picture.
- The Guide's "See also" rows are plain text. They do not open the entry they name.

## Tests

All of them run without a window or a GPU. They draw into a `DrawList` and look for text or rectangles.

| What | Guarded by |
|---|---|
| Click rule, widgets, focus | `ui.rs` tests, `hud_buttons_fire_on_release_over_the_same_button`, `a_grid_button_fires_on_release_not_press` |
| HUD layout at 1280 by 760, minimap clicks, tooltips, top bar items | the tests in `gc_ui/src/hud/tests.rs` |
| Every menu screen has its banner, Back button and hint; host, join and surrender flows | the 53 tests in `menu/tests.rs`, driven by a small harness that clicks buttons by their text |
| Text stays inside its panel | tests in `guide.rs`, `post_game.rs`, `placer.rs`, `settings.rs`, `coach.rs`, `person_hud.rs` |
| Settings survive a bad file, an old file and hand edits | `settings.rs` tests |
| Guide text covers every building and unit, and its numbers match | `guide_data.rs` and `mechanics_data.rs` tests |
| News wording | tests in each system's `_ui` or `_marks` file |
| Tutorial steps and hint timing | `coach.rs` tests |
| Quad limit | the large-map test in `gc_ui/src/hud/tests.rs` (40 cards, far under half the limit), `six_players_over_a_long_match_stay_under_the_quad_limit` (the report only) |

Not guarded by any test: a full late-game HUD against the quad limit, key text against the key handler outside the grid, contrast, `run_hud` itself, and anything in `parley.rs` in `gc_game`.

## Related documents

- `docs/08-ui-ux.md` is the design and the record of what was built, piece by piece. Read the "Built so far" notes; the layout sketch at the top is older than the code.
- `docs/quick-reference.md` lists every key and says what is not built.
- `docs/47-the-reach-lives.md` stages 5 and 6 cover the match report, Restage, the Mechanics tab and sound.
- `docs/46-first-person-hero.md` section 10 covers the first-person screen.
- `docs/10-architecture.md` still plans an MSDF font atlas. It is not built.
