# Audio assets

Two banks make up the game's sound, both compressed as IMA ADPCM and embedded in the game (`crates/gc_art`):

- `recorded.gcsnd` (about 50 MB): real recordings and music played on sampled instruments, in several takes of each sound, and in stereo where it matters. What the player hears is nearly all from here.
- `sounds.gcsnd` (about 4.1 MB): the older bank, synthesised or layered by `tools/gc_sfx`. A sound in both is played from the recordings (`Bank::over`); the unit voice lines, the Shard Choir's cries, the rout and rally cries, the Siege's horns and music and whatever has no recording come from here.

The list of sounds is `SoundId` in `crates/gc_audio/src/bank.rs`.

## The recordings

Every source, its author, licence and page is in [SOURCES.md](SOURCES.md); the ones that need a credit are on the credits screen through `CREDITS.md`. Most are Freesound clips from the FSD50K set and packs from OpenGameArt.org.

They are cut, levelled and layered outside git, because the sources are gigabytes. In the project's shared folder, `assets-src/sound-upgrade/`:

| File | What it does |
|---|---|
| `clips.py`, `clips_table.py` | One short recipe for each sound: which recordings, how they are cut and layered. Writes `Name-1.wav`, `Name-2.wav`... |
| `music.py`, `drums.py` | The fifteen pieces of music as notes, played on the MuseScore General soundfont |
| `credits.py` | The tables in `CREDITS.md` and `SOURCES.md` |

To pack a folder of finished 16-bit WAV files into the bank:

```text
cargo run --release -p gc_sfx -- --recorded DIR   # writes recorded.gcsnd and its manifest
```

- A file is named after its `SoundId`; `Clash-1.wav`, `Clash-2.wav` are takes, and the mixer never plays the same take twice running. A sound with several takes is also sped up or slowed by up to 5% and made up to 1.5 dB louder or softer each time.
- Beds and music loop; the recipes lay a bed on a ring of 24 seconds, so there is no seam. A theme's calm and battle layers must be the same length.
- `gc_sfx -- --check` (CI) only checks that the bank is the one its manifest was written with, since the sources aren't in git.

## Room and distance

The mixer (`crates/gc_audio/src/mixer.rs`) gives a placed sound to both ears: the far ear hears it later, softer and duller. Everything also goes to a reverb (`reverb.rs`), more the further off it is. `Command::Room` sets how the place answers: its size, how bright it is, how much of it is heard, and an echo from far hills. The game sets it from the land and the buildings round the camera (`crates/gc_game/src/sounds/place.rs`). The mix ends in a compressor and a limiter, so a great battle is loud without breaking up.

To hear a real match without a sound card, run the game with `GC_SOUND_LOG=PATH`: it writes the mixer's commands, with their times, to PATH. Then `cargo run --release -p gc_audio --example render_log -- assets/audio/recorded.gcsnd,assets/audio/sounds.gcsnd PATH out.wav` mixes them.

## Where the synthesised sounds come from

The music, the battle sounds and the UI clicks are **synthesised by `tools/gc_sfx`** (`tools/gc_sfx/src/synth.rs`): original work, released with the rest of the game, with no licence to track.

The 16 **battle cries** and the 24 **unit voice lines** are the exception. The cries are layered by `tools/gc_sfx/src/cries.rs` and the voice lines by `tools/gc_sfx/src/lines.rs` from real recorded voices kept under `assets-src/voices/` (CC0, plus one CC-BY clip whose author the credits screen credits). See the sources table below, and `assets-src/MANIFEST.md` for each source's page, author, licence evidence and file hashes.

To change a sound, edit its recipe and rewrite the bank from the repository root:

```text
cargo run -p gc_sfx                 # rewrites assets/audio/sounds.gcsnd
cargo run -p gc_sfx -- --wav out/   # also writes each sound as a WAV file to listen to
```

Commit the rewritten `sounds.gcsnd` and its `sounds.manifest` (baker version, bank hash and size) with the change. The tool reads the recordings from `assets-src/voices/` wherever it is run from. CI runs `cargo run -p gc_sfx -- --check`, which re-synthesises the bank and fails if it differs from the committed bank or manifest, so a recipe edit without a rewrite is caught. If a change to the `gc_sfx` tool itself (not a recipe) changes the bytes, bump `BAKER_VERSION` in `tools/gc_sfx/src/main.rs`.

## Catalogue

Lengths and descriptions are of the synthesised bank; a recorded take may be longer.

| Sound | Length | When it plays |
|---|---|---|
| `ArrowRelease` | 0.55 s | A volley leaves the archers (string twang and rush) |
| `ArrowImpact` | 0.35 s | A volley lands (a ragged handful of thunks) |
| `Clash` | 0.70 s | Melee blows: when soldiers fall, and a soft ambient clash from regiments in contact |
| `Charge` | 1.40 s | Two regiments come into contact (accelerating war-drum roll) |
| `Waver` | 1.00 s | A regiment starts to waver (low, uneasy tremolo) |
| `RoutHorn` | 1.25 s | A regiment breaks and runs (short-long horn signal) |
| `Shatter` | 1.60 s | A regiment shatters for good (crash, falling metal, boom) |
| `Rally` | 1.15 s | A routed regiment rallies (two rising horn notes) |
| `EmberCharge` / `EmberRout` / `EmberRally` / `EmberVictory` | 1.5 / 1.2 / 1.2 / 1.6 s | Ember Clans' voice: a deep warcry with a roaring line of men and kiai (charge); men crying out in fear (rout); a ragged rising shout (rally); a roar of triumph (champion wins) |
| `BroodCharge` / `BroodRout` / `BroodRally` / `BroodVictory` | 1.4 / 1.1 / 1.1 / 1.6 s | Brood's voice: a swarm squealing over clicking mandibles and a hiss (charge); a falling shriek (rout); climbing chitter (rally); a shriek over a buzzing roar (champion wins) |
| `ChoirCharge` / `ChoirRout` / `ChoirRally` / `ChoirVictory` | 1.3 / 1.0 / 1.2 / 1.6 s | Shard Choir's voice: a sung open-fifth chord struck like a shout, glass and bells ringing (charge); a chord that sours and falls (rout); a rising A major chord and a climb of glass notes (rally); a wide bright chord with bells ringing out (champion wins) |
| `CarrionCharge` / `CarrionRout` / `CarrionRally` / `CarrionVictory` | 1.5 / 1.2 / 1.3 / 1.6 s | Carrion Concord's voice: hollow moans, zombie shouts and a rattle of bone (charge); dying wails and clatter (rout); a long climbing moan (rally); a deep chorus of the grave with bones beating time (champion wins) |
| `BedWind` | 8 s loop | Ambient bed: a low rush with a breathy upper band, swelling in gusts |
| `BedWater` | 8 s loop | Ambient bed: a hiss with a chuckling, bubbling band and scattered glugs |
| `BedWoods` | 8 s loop | Ambient bed: leaves and branches rustling over a faint hush |
| `BedBattle` | 8 s loop | Ambient bed: the roar of a crowd in four vowel-like bands, surging, with low drum thumps and now and then steel ringing |
| `WallHit` | 0.40 s | A melee blow lands on a building (a dull woody thunk, a short splintery crack, a little grit falling; dry and brief so many can overlap) |
| `SiegeImpact` | 0.90 s | A siege engine's or artillery shot hits a building (a deep boom, a crunch of timber and stone, rubble trickling down) |
| `SiegeLaunch` | 0.70 s | A siege engine or artillery piece fires at a building (a wooden creak, the heavy whump of the arm, a rushing whoosh) |
| `Collapse` | 2.60 s | A building is brought down (a cracking groan, a rumbling roar of masonry and timber with heavy thuds, settling into trickling debris) |
| `Thunder` | 2.45 s | Lightning in a storm (four sharp cracks and a darkening hiss, a deep thump, then a rolling rumble with a mid-range growl, dying away); played 0.3 to 3 s after the flash, centred, softer and duller the further the stroke |
| `BedMeadow` / `BedForest` / `BedFen` / `BedHighland` / `BedWaste` | 8 s loops | Land beds, mixed by each land's share of the ground round the camera: soft air with insect trills; a deep hush with leaves and the odd creak; a low drone with croaking frogs; thin whistling wind; dry hollow air with a rattle of small bones |
| `BedRain` / `BedFire` | 8 s loops | Rain on ground and leaves; the roar, sizzle and pops of burning woods |
| `HitParry` / `HitBlock` | 0.35 / 0.25 s | A blow turned aside (ring of steel); a blow on a shield (wood and a crack) |
| `HitFlesh` / `HitIchor` / `HitCrystal` / `HitBone` | 0.25-0.4 s | A blow into flesh; into the Brood's chitin and ichor; into the Choir's glass; into the Concord's bone |
| `HitArmour` / `HitHeavy` | 0.4 s | Under a blow on armour (clang); under a heavy or killing blow (deep thump) |
| `Kindle` / `FloodRush` | 1.0 / 1.9 s | A tile of woods catching fire; the rivers rising over the fords |
| `UiSelect` / `UiMove` / `UiAttack` | 0.1-0.24 s | Interface clicks: selecting a regiment; a move order; an attack order (Interface slider) |
| `EmberSelectA` / `B`, `EmberOrderA` / `B`, `EmberAttacked`, `EmberRouting` | 0.80 / 0.65, 0.80 / 0.95, 0.95, 0.95 s | Ember Clans' unit voice: a soldier's "aye?" (selected); a shout of the attack pack ("forward", "at them", then a "yes"); an alarm with cries of the hurt (under attack); men crying out as they run (routing) |
| `BroodSelectA` / `B`, `BroodOrderA` / `B`, `BroodAttacked`, `BroodRouting` | 0.60 / 0.70, 0.90 / 0.90, 0.95, 0.95 s | Brood's unit voice: a few clicks and a chirp, chopped like mandibles; a longer chitter that climbs; a scream over clicks; a falling shriek |
| `ChoirSelectA` / `B`, `ChoirOrderA` / `B`, `ChoirAttacked`, `ChoirRouting` | 0.80 / 0.80, 0.90 / 0.90, 0.95, 0.95 s | Shard Choir's unit voice: two sung notes with a glass ringing; a rising pair; a chord with a semitone in it, struck hard with glass cracking; the same chord sinking away |
| `CarrionSelectA` / `B`, `CarrionOrderA` / `B`, `CarrionAttacked`, `CarrionRouting` | 0.90 / 0.70, 0.80 / 0.90, 0.95, 0.95 s | Carrion Concord's unit voice: a moan from the ground; short zombie shouts; a rasping yell with a clatter of bone; a dying wail with bones falling |
| `BedClashSmall` / `BedClashLarge` | 8 s loops | Battle layers: distant clashes of steel over a faint haze (few and far apart); the same crowded over a steady roar |
| `BedRainArmour` | 8 s loop | Battle layer: rain pattering on helmets and mail (a dense scatter of tiny pings over a bright hiss) |
| `BedInsects` | 8 s loop | Land layer: the whine and trilling chirps of fen insects, over the fen's drone |
| `BedMarchEmber` / `BedMarchBrood` / `BedMarchChoir` / `BedMarchConcord` | 8 s loops | Battle layer: a body of men walking: straw sandals and wooden knocks; scuttling claws; glass chiming on stone; bone on earth |
| `BedHoofTrot` / `BedHoofGallop` | 8 s loops | Battle layer: many horses, two beats at a trot, three at a gallop |
| `BedCrowd` | 8 s loop | Battle layer: a roar of many voices, scattered from the CC0 shouts and yells (the sources of the cries) and dulled |
| `BedRumble` | 8 s loop | Battle layer: noise and two low notes, all under 80 Hz |
| `LineCrash` | 1.80 s | A charge hits home: a deep blow, shields, wood and steel piling up, debris |
| `ArrowPass` | 0.90 s | A volley passes over the camera |
| `MusicCalm` | 19.2 s loop | Shakuhachi-style flute over a drone, sparse taiko, plucked string (D hirajoshi, 100 bpm) |
| `MusicBattle` | 19.2 s loop | Taiko on every beat with fills, plucked ostinato, brass pad. Same length as the calm loop; the two play in step and crossfade with battle intensity |
| `MusicBroodCalm` / `MusicBroodBattle` | 14.55 s loops | The Brood's theme (E phrygian dominant, 132 bpm): a buzzing wing-beat drone, ticks like mandibles, a high plucked chitter and a climbing keen; the battle layer adds drums, a gnawing bass, tritone stabs and risers |
| `MusicChoirCalm` / `MusicChoirBattle` | 13.33 s loops | The Shard Choir's theme (A major, 72 bpm): sung "ah" pads over A, F# minor, D, E with struck glass; the battle layer adds timpani, hard chords and a quick glass arpeggio |
| `MusicConcordCalm` / `MusicConcordBattle` | 14.55 s loops | The Carrion Concord's theme (D minor, 66 bpm): a deep drone, a tolling bell, moans from the ground and whispers; the battle layer adds slow heavy drums, bones on the off-beats and a plucked ostinato |
| `Breach` | 1.60 s | A wall stretch of a fortress falls in a Siege (a deep stone crack and thud, a dark roar of masonry, big blocks landing, rubble pouring down); played where it fell, at most once per 8 s within 20 tiles, so a wall-breaker felling several tiles makes one |
| `GateDown` | 1.80 s | A gate or gatehouse of the defenders falls in a Siege (timber splitting, iron clanking, a low boom, the leaves hitting the ground with a deeper one, chains running out, dust settling); same throttle, kept apart from the breach's |
| `HoldingTaken` / `HoldingLost` | 1.2 / 1.2 s | A Siege holding changes hands (`Event::HoldingTaken`), heard centred: a bright horn call rising in three notes over a drum (softer when neither side is the viewer's); the call falling in a minor figure, with a low horn and slow drums, when the viewer's side loses it |
| `BeaconLit` | 2.00 s | A Siege beacon is lit (`Event::BeaconLit`), centred: a whoosh that climbs and falls away, a fluttering roar, crackle and pops, a bell tolling twice far off |
| `ReliefHorns` | 2.95 s | A relief army comes (`Event::ReliefCame` with regiments), panned towards the edge it arrives at and duller the further the camera is: three hills' chorus of war horns answering each other, then one chord, darkened and echoed over a far drum |
| `MusicSiege1Calm` / `MusicSiege1Battle` | 13.33 s loops | The Siege's act 1 theme, the approach (E minor, 72 bpm): a low drone, a heartbeat of low drums, wind and a far horn calling E, G, B, A, F sharp; the battle layer adds low drums every second beat, a roll, a semitone leaning on the drone and a slow plucked pulse |
| `MusicSiege2Calm` / `MusicSiege2Battle` | 15.00 s loops | Act 2, the outer works (E minor, 96 bpm): strings moving E, C, D under a plucked ostinato in eighths, drums every second beat and the call in the open; the battle layer has drums every beat with fills, brass chords, the ostinato harder, rim clicks and the call louder |
| `MusicSiege3Calm` / `MusicSiege3Battle` | 16.00 s loops | Act 3, the last stand (E minor, 120 bpm): sung chords E minor, C, D and B over a low root with bells, a drum on every second beat and a root pulse; the battle layer has short hard chords an octave up, brass, driving drums with fills, an ostinato, the call at the top of the brass and a riser |
| `MusicMenu` | 11.43 s loop | The menus' neutral theme (C major pentatonic, 84 bpm): a soft drone, a plucked arpeggio and a flute. One layer, no battle |

## Ambient beds

Beds are not one-shots: the mixer plays each continuously at a level, pan and muffling the game sets (`Command::Bed`), gliding to new values so nothing clicks. They are synthesised by `tools/gc_sfx/src/synth.rs` from filtered noise shaped by slow random swells, each built longer than the loop and its tail crossfaded into its head so the join cannot be heard; all are original work with no licence to track (`BedCrowd` is layered from the CC0 recordings). `crates/gc_game/src/sounds.rs` drives them: the battle roar from the regiments in contact that the player can see, and wind, water and woods from the ground (cover, water line and height) round the camera. Distance also takes the highs off every placed one-shot (`Command::Play` has a `dull` byte), and a `pitch` byte plays it faster or slower (blows are pitched by weapon). Beds are indexed by `SoundId::BEDS`: wind, water, woods, battle roar, the five lands, rain, fire, then four layers over the roar: distant clashes (small fight), distant clashes (large fight), rain on armour and the fen's insects, then the battle's: feet by faction, hooves, the crowd and the rumble.

The battle's levels come from `crates/gc_audio/src/scape.rs`: a log curve over the men engaged, walking or riding near the camera, in regiment equivalents. The small-fight clashes turn into the large-fight ones from 2 regiments to 12; both carry the battle bed's pan. Rain on armour is the rain's strength times the square root of the battle bed's level, so it needs rain and fighting both. The fen's insects follow the fen's share of the ground round the camera, are quieter when there is fighting (down to 40%) or rain (down to 30%), and fade with the zoom like the other land beds. Every bed's level also carries the Effects slider.

## Battle cries

Regiments shout in their faction's voice (`crates/gc_game/src/sounds.rs`, from what the simulation reports in `World::events` and `World::challenge`). The sounds are presentation only: nothing here touches the simulation.

| Event | Cry | Notes |
|---|---|---|
| A regiment charges | `*Charge` | Starts a moment before contact: a regiment on the march that is facing an enemy within 7 tiles (centre to centre) and can charge (not a shield wall, not a missile-only regiment). Hitting home at speed (`Contact` with a charge bonus) cries too, if it hasn't just done so |
| A regiment breaks (`Morale`: any state to Routing) | `*Rout` | |
| A regiment rallies (`Morale`: Routing to a state that isn't broken) | `*Rally` | |
| A champion wins the duel between the lines (`World::challenge`, outcome `Killed`) | `*Victory` | Once per duel, heard where it was fought, in the winning champion's regiment's faction voice |

A regiment's faction comes from its unit type. Cries are placed at the regiment and follow the same rules as the other battle sounds: quieter with distance, panned, and silent for a regiment the player cannot see or while a rejoining player catches up. A cry carries 1.3 times as far as the hearing range. The same regiment is not heard to cry the same cry again for 10 s (charge) or 8 s (rout, rally), and at most 4 cries sound at once; a cry that is left out does not use up the regiment's cool-down. Units with no morale (the Concord's undead) never rout, so the Concord's rout and rally cries only sound for a unit that has morale.

## Unit voices

The player's own regiments answer and bark (`crates/gc_game/src/sounds.rs`; presentation only, nothing here touches the simulation). Each faction has six lines (`SoundId::voice`), all under `VOICE_SECONDS` (1 s), made from the same recordings as its battle cries, but as one or two voices, not a crowd: Ember Clans from the male adventurer pack (`yes0`, `yes1`, `attack1`, `attack3`, `attackbig3`, `hurt2`, `hurt3`, `hurt6`) and ArcadeParty's `humanYell4` and `humanDeath1`; Brood from the rubberduck creature clips (`bug_01` to `bug_04`, `alien_01`, `alien_03` to `alien_06`, `scream_01`, `scream_02`) chopped at 22-28 Hz over a faint hiss; Shard Choir from the chant (`chant-a`, `chant-b`) held on two or three notes, with `bell_ding4` and a synthesised glass ring; Carrion Concord from the zombie yells and deaths (`zombieYell1`, `2`, `3`, `6`, `7`, `zombieDeath2`, `3`, `4`), `undead-1`, `undead-2`, `undead-4`, `qubodup-GhostMoan05` and synthesised bone knocks. No new recordings or licences: the CC-BY warcry is not used in them, and the credits are unchanged.

| Line | When | Rules |
|---|---|---|
| `*Select` (two takes that take turns) | The player selects a regiment of theirs (a click, a box, a control group) | Not again within 2 s |
| `*Order` (two takes that take turns) | The player orders it: a move, an attack, a siege order | Not again within 1.5 s |
| `*Attacked` | One of the player's regiments loses soldiers, or an enemy charges into it | A regiment barks it at most every 20 s; any regiment at most every 15 s while it is on screen, every 5 s while it is out of the camera's hearing |
| `*Routing` | One of the player's regiments breaks (routing, or shattered from steady or wavering) | A regiment at most every 10 s; any regiment at most every 2.5 s |

At most one voice line sounds at a time: a line has the floor for 1.1 s (`VOICE_SLOT`), and a line asked for in that time is left out and uses up no cool-down. Lines are centred (barks panned a little towards the regiment), take no distance falloff, and are silent in a replay, for regiments that aren't the player's and while a rejoining player catches up. The battle cries are not voice lines: they have their own cap (four at once) and cool-downs. A test checks that every voice line in the bank fits `VOICE_SECONDS`.

## Volume sliders

The mixer puts every sound on its slider's bus (`SoundId::bus`) and applies Master (and mute) over all: **Effects** for battle, weather, siege and first-person sounds and every bed, **Unit voices** for the battle cries and the voice lines, **Interface** for the clicks. **Music** is the mixer's music volume (and N), **Master** the mixer's master volume (and M). Changing a slider applies at once.

## Music themes

Music is a pair of looped layers (calm and battle) that crossfade with battle intensity. `SoundId::theme(n)` names the pair of theme `n`: 0 the Ember Clans' (`MusicCalm`, `MusicBattle`), 1 Brood, 2 Choir, 3 Concord (the faction order of `SoundId::cry`), 4 (`SoundId::MENU_THEME`) the menus' neutral loop, which has no battle layer, 5 to 7 (`SoundId::siege_theme(act)`) the Siege's acts 1 to 3, each with a calm and a battle layer (see below). The game asks for the local player's faction's theme in a match (the pause menu keeps it), the Siege's act theme in a Siege, and the menu theme in the main menu (`Sounds::set_theme`, from `check_devices`). The mixer fades the old theme out and the new one in (`Command::MusicTheme`, 1.2 s each way) and starts the new one from its beginning. A pair's loops must be the same length (a test checks it); different themes need not be.

### The Siege's theme

In a Siege the match theme is the current act's, not the faction's (`Running::music_theme`). The act is worked out by `siege_ui::siege_act` from the world each frame: one past the highest `act` among the ground holdings (not huts) the attackers hold, the last objective counting as act 3, at most 3, so it is act 1 at the start and the music moves up when a holding is taken; it stays there if the defenders retake it. A change of act fades like any theme change. The three acts are one tune in E minor (a horn call, E G B then A F sharp, in the far distance in act 1, in the open over a plucked ostinato in act 2, at the top of sung chords in act 3) at 72, 96 and 120 beats a minute, and are mixed louder act by act (their peaks are 0.40 to 0.90 of full scale, set in `synth.rs`). `tools/gc_sfx/src/synth/siege.rs` makes them and the Siege's effects.

The Siege's news sounds are played in `sounds.rs` off the events (`siege_told`: `HoldingTaken`, `BeaconLit`, `ReliefCame`); the breach and the gate down are told by `marks.rs` when a defender's wall piece or gate falls (`Event::Fallen`, for what the renderer remembers of the building: its owner, its role and whether it is a gate) and played through `siege::Sound`. News lines go with them (`siege_ui.rs`).

## Recorded sources (the battle cries and voice lines)

All downloaded from OpenGameArt.org on 2026-10-16. The files are in `assets-src/voices/<directory>/`, each download in its own directory with the originals unmodified (and a `wav/` folder of the mono 16-bit WAV that `gc_sfx` reads for each `.ogg` or `.flac`). Licence evidence and SHA-256 hashes are in `assets-src/MANIFEST.md`; authors are on the credits screen (`C`) through `CREDITS.md`.

| Directory | Source (OpenGameArt page) | Author | Licence | Used for |
|---|---|---|---|---|
| `rpg-male-adventurer-wolfwoot/` | Voice Clip Pack - Male Adventurer RPG | wolfwoot / 2DPIXX | CC0 | Ember Clans: shouts, kiai, victory and fear cries; the selection, order and bark lines |
| `battlecry-spookymodem/` | Battlecry | spookymodem | **CC-BY 3.0** (credit required) | Ember Clans: the deep warcry in the charge and victory cries |
| `zombie-skeleton-monster-voices-arcadeparty/` | Zombie / Skeleton / Monster Voice Effects | ArcadeParty / Snabisch | CC0 | Carrion Concord: zombie yells and death cries; a few human yells for the Ember Clans |
| `ghost-moans-qubodup/` | Ghost Monster Voice Moaning & Growling | qubodup | CC0 | Carrion Concord: hollow moans |
| `undead-moans-antumdeluge/` | Undead Moans | AntumDeluge | CC0 | Carrion Concord: the moans under every cry |
| `creature-sfx-80-rubberduck/` | 80 CC0 creature SFX | rubberduck / Chasersgaming | CC0 | Brood: alien, bug, scream, roar and monster clips |
| `insect-or-alien-scream-qubodup/` | Insect or alien scream | qubodup | CC0 | Brood: the long squeal |
| `gregorian-chant-christislord/` | Chant | christislord | CC0 (public domain) | Shard Choir: two steady stretches of a men's chant, pitched into a sung chord |
| `bell-dings-pwl/` | Bell dings/chimes | PWL | CC0 (public domain) | Shard Choir: bells under the chord |

How a cry is made (`tools/gc_sfx/src/voices.rs` and `cries.rs`): each take is cut, pitched (the speed changes with it, like a tape) and sometimes bent over its length, then several copies of each shout are layered with small differences in start (up to 0.25-0.7 s), pitch (up to 1.5-2 semitones) and loudness, so a regiment sounds like many soldiers and not one. The layer is filtered, thickened with quick echoes and squashed gently. The Brood's takes are pitched up and chopped at 19-28 Hz like mandibles over a hiss; the Shard Choir's chant is pitched up to A4 and above in an open or major chord with a few voices a hair apart, over real bell recordings and a synthesised glass ring; the Carrion Concord's are pitched down, band-limited and laid over bone knocks (synthesised).
