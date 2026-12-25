//! The sound bank: every clip the game can play, in one embedded blob.
//!
//! Layout (little-endian): magic `GCSN`, version `u32`, clip count `u32`;
//! then one 20-byte entry per clip (`id u8`, `flags u8`, 2 bytes padding,
//! `rate u32`, `samples u32`, `offset u32`, `len u32`); then the ADPCM data.
//! Flags: 1 a loop, 2 stereo (the left side's data, then the right's). A
//! sound may have several clips, its takes, one after another.
//! `gc_sfx` writes it; the game embeds it (`gc_art`), in two banks: the
//! recordings, and the synthesised sounds they are laid over
//! ([`Bank::over`]).

use std::fmt;

/// Every sound the game knows. The numbers are stored in the bank and the
/// command queue, so only ever add to the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SoundId {
    /// A bowstring twang as a volley leaves the archers.
    ArrowRelease = 0,
    /// Arrows thudding into wood, shields and flesh.
    ArrowImpact = 1,
    /// Steel on steel: melee blows landing.
    Clash = 2,
    /// A war-drum roll as two regiments meet.
    Charge = 3,
    /// A low, uneasy tone when a regiment starts to waver.
    Waver = 4,
    /// A horn blown as a regiment breaks and runs.
    RoutHorn = 5,
    /// A crash as a regiment shatters for good.
    Shatter = 6,
    /// A rising horn as a routed regiment rallies.
    Rally = 7,
    /// UI: a regiment was selected.
    UiSelect = 8,
    /// UI: a move order was given.
    UiMove = 9,
    /// UI: an attack order was given.
    UiAttack = 10,
    /// Music, calm layer (loops).
    MusicCalm = 11,
    /// Music, battle layer (loops, plays in step with the calm layer).
    MusicBattle = 12,
    /// An Ember Clans regiment charges into contact: its war voice.
    EmberCharge = 13,
    /// An Ember Clans regiment breaks and runs: its war voice.
    EmberRout = 14,
    /// An Ember Clans regiment rallies: its war voice.
    EmberRally = 15,
    /// An Ember Clans regiment's champion wins the pre-battle duel; the regiment roars.
    EmberVictory = 16,
    /// A Brood regiment charges into contact: its war voice.
    BroodCharge = 17,
    /// A Brood regiment breaks and runs: its war voice.
    BroodRout = 18,
    /// A Brood regiment rallies: its war voice.
    BroodRally = 19,
    /// A Brood regiment's champion wins the pre-battle duel; the regiment roars.
    BroodVictory = 20,
    /// A Shard Choir regiment charges into contact: its war voice.
    ChoirCharge = 21,
    /// A Shard Choir regiment breaks and runs: its war voice.
    ChoirRout = 22,
    /// A Shard Choir regiment rallies: its war voice.
    ChoirRally = 23,
    /// A Shard Choir regiment's champion wins the pre-battle duel; the regiment roars.
    ChoirVictory = 24,
    /// A Carrion Concord regiment charges into contact: its war voice.
    CarrionCharge = 25,
    /// A Carrion Concord regiment breaks and runs: its war voice.
    CarrionRout = 26,
    /// A Carrion Concord regiment rallies: its war voice.
    CarrionRally = 27,
    /// A Carrion Concord regiment's champion wins the pre-battle duel; the regiment roars.
    CarrionVictory = 28,
    /// Bed (loops): wind over open ground.
    BedWind = 29,
    /// Bed (loops): running and lapping water.
    BedWater = 30,
    /// Bed (loops): leaves and branches in woods.
    BedWoods = 31,
    /// Bed (loops): the far roar of many soldiers fighting.
    BedBattle = 32,
    /// A blade or club striking a wall or door: a woody thunk, a splintery
    /// crack and a little grit falling. Short and dry so many can overlap.
    WallHit = 33,
    /// A boulder or siege shot slamming into a building: a deep boom, a
    /// crunch of timber and stone and rubble trickling down.
    SiegeImpact = 34,
    /// A catapult or siege engine firing: a creak, the heavy whump of the
    /// arm and a rushing whoosh.
    SiegeLaunch = 35,
    /// A building coming down: a cracking groan, a rumbling roar of masonry
    /// and timber with heavy thuds, settling into trickling debris.
    Collapse = 36,
    /// Thunder: a tearing crack and a long roll, a moment after lightning.
    Thunder = 37,
    /// Bed (loops): a meadow's insects and soft air.
    BedMeadow = 38,
    /// Bed (loops): a forest's deep hush, with the odd creak.
    BedForest = 39,
    /// Bed (loops): a fen's low drone and frogs.
    BedFen = 40,
    /// Bed (loops): thin high wind over moor and rock.
    BedHighland = 41,
    /// Bed (loops): dry, hollow wind over the bone waste.
    BedWaste = 42,
    /// Bed (loops): rain on ground and leaves.
    BedRain = 43,
    /// Bed (loops): the crackle and roar of burning woods.
    BedFire = 44,
    /// A blow turned aside on a weapon: a ring of steel.
    HitParry = 45,
    /// A blow taken on a shield: wood and a crack.
    HitBlock = 46,
    /// A blow into flesh.
    HitFlesh = 47,
    /// A blow into the Brood's chitin and ichor.
    HitIchor = 48,
    /// A blow into the Choir's glass.
    HitCrystal = 49,
    /// A blow into the Concord's bone.
    HitBone = 50,
    /// Under a blow on armour: a clang.
    HitArmour = 51,
    /// Under a heavy or crushing blow: a deep thump.
    HitHeavy = 52,
    /// A tile of woods catching fire: a whoosh.
    Kindle = 53,
    /// The rivers rising over the fords: a rush of water.
    FloodRush = 54,
    /// A Ember Clans regiment is selected: its acknowledgement (first take).
    EmberSelectA = 55,
    /// the same, second take, so a second click is not the same words.
    EmberSelectB = 56,
    /// A Ember Clans regiment is given an order: its acknowledgement (first take).
    EmberOrderA = 57,
    /// the same, second take.
    EmberOrderB = 58,
    /// A Ember Clans regiment of the player is under attack: its bark.
    EmberAttacked = 59,
    /// A Ember Clans regiment of the player breaks and runs: its bark.
    EmberRouting = 60,
    /// A Brood regiment is selected: its acknowledgement (first take).
    BroodSelectA = 61,
    /// the same, second take, so a second click is not the same words.
    BroodSelectB = 62,
    /// A Brood regiment is given an order: its acknowledgement (first take).
    BroodOrderA = 63,
    /// the same, second take.
    BroodOrderB = 64,
    /// A Brood regiment of the player is under attack: its bark.
    BroodAttacked = 65,
    /// A Brood regiment of the player breaks and runs: its bark.
    BroodRouting = 66,
    /// A Shard Choir regiment is selected: its acknowledgement (first take).
    ChoirSelectA = 67,
    /// the same, second take, so a second click is not the same words.
    ChoirSelectB = 68,
    /// A Shard Choir regiment is given an order: its acknowledgement (first take).
    ChoirOrderA = 69,
    /// the same, second take.
    ChoirOrderB = 70,
    /// A Shard Choir regiment of the player is under attack: its bark.
    ChoirAttacked = 71,
    /// A Shard Choir regiment of the player breaks and runs: its bark.
    ChoirRouting = 72,
    /// A Carrion Concord regiment is selected: its acknowledgement (first take).
    CarrionSelectA = 73,
    /// the same, second take, so a second click is not the same words.
    CarrionSelectB = 74,
    /// A Carrion Concord regiment is given an order: its acknowledgement (first take).
    CarrionOrderA = 75,
    /// the same, second take.
    CarrionOrderB = 76,
    /// A Carrion Concord regiment of the player is under attack: its bark.
    CarrionAttacked = 77,
    /// A Carrion Concord regiment of the player breaks and runs: its bark.
    CarrionRouting = 78,
    /// Bed (loops): distant clashes of a small fight.
    BedClashSmall = 79,
    /// Bed (loops): the heavier, more crowded clashing of a big fight.
    BedClashLarge = 80,
    /// Bed (loops): rain pattering on helmets and mail, for rain and fighting together.
    BedRainArmour = 81,
    /// Bed (loops): the whine and trill of fen insects, over the fen drone.
    BedInsects = 82,
    /// Music, the Brood's calm layer (loops).
    MusicBroodCalm = 83,
    /// Music, the Brood's battle layer (same length as its calm layer).
    MusicBroodBattle = 84,
    /// Music, the Shard Choir's calm layer (loops).
    MusicChoirCalm = 85,
    /// Music, the Shard Choir's battle layer.
    MusicChoirBattle = 86,
    /// Music, the Carrion Concord's calm layer (loops).
    MusicConcordCalm = 87,
    /// Music, the Carrion Concord's battle layer.
    MusicConcordBattle = 88,
    /// Music: the neutral theme of the menus (loops, one layer).
    MusicMenu = 89,
    /// Bed (loops): straw sandals and wood, the Ember Clans on the march.
    BedMarchEmber = 90,
    /// Bed (loops): chitin claws scuttling, the Brood on the move.
    BedMarchBrood = 91,
    /// Bed (loops): glass feet chiming, the Shard Choir on the march.
    BedMarchChoir = 92,
    /// Bed (loops): bone on earth, the Carrion Concord on the march.
    BedMarchConcord = 93,
    /// Bed (loops): riders at a trot.
    BedHoofTrot = 94,
    /// Bed (loops): riders at a gallop.
    BedHoofGallop = 95,
    /// Bed (loops): the roar of many voices, from the recorded shouts.
    BedCrowd = 96,
    /// Bed (loops): a rumble under 80 Hz, for great masses and charges.
    BedRumble = 97,
    /// A charge hitting home: two lines crashing together.
    LineCrash = 98,
    /// A volley passing over the camera.
    ArrowPass = 99,
    /// A breach: a wall stretch felled in a Siege (a deep crumbling crash,
    /// rubble pouring).
    Breach = 100,
    /// A gate or gatehouse destroyed in a Siege (timber and iron, chains, a
    /// low boom).
    GateDown = 101,
    /// A holding changes hands: a rising horn call.
    HoldingTaken = 102,
    /// The viewer's side loses a holding: the call falling.
    HoldingLost = 103,
    /// A Siege beacon is lit: fire catching, a roar and a distant bell.
    BeaconLit = 104,
    /// A relief army comes: war horns answering each other from afar.
    ReliefHorns = 105,
    /// Music, the Siege's act 1 theme, calm layer (loops): the approach.
    MusicSiege1Calm = 106,
    /// Music, the Siege's act 1 theme, battle layer.
    MusicSiege1Battle = 107,
    /// Music, the Siege's act 2 theme, calm layer (loops): the outer works.
    MusicSiege2Calm = 108,
    /// Music, the Siege's act 2 theme, battle layer.
    MusicSiege2Battle = 109,
    /// Music, the Siege's act 3 theme, calm layer (loops): the last stand.
    MusicSiege3Calm = 110,
    /// Music, the Siege's act 3 theme, battle layer.
    MusicSiege3Battle = 111,
    /// An Ember Clans soldier is cut down.
    EmberDeath = 112,
    /// A Brood creature dies.
    BroodDeath = 113,
    /// A Shard Choir singer shatters.
    ChoirDeath = 114,
    /// One of the Carrion Concord's dead comes apart.
    CarrionDeath = 115,
    /// An Ember Clans soldier putting his back into a blow.
    EmberStrain = 116,
    /// A Brood creature lunging.
    BroodStrain = 117,
    /// A Shard Choir singer striking: a breath of glass.
    ChoirStrain = 118,
    /// One of the Concord's dead swinging: a dry groan.
    CarrionStrain = 119,
    /// A blade or a haft cutting the air.
    Swing = 120,
    /// A body in armour hitting the ground.
    BodyFall = 121,
    /// One footfall on earth and grass.
    Step = 122,
    /// Armour and straps shifting on a moving man.
    Rattle = 123,
    /// A horse: a whinny or a snort.
    Neigh = 124,
    /// A songbird, by day, in trees and meadows.
    BirdCall = 125,
    /// A crow: over the bone waste, and over the dead.
    Crow = 126,
    /// An owl, at night, in woods.
    Owl = 127,
    /// Wolves, far off at night.
    Wolf = 128,
    /// A hawk over high ground.
    Hawk = 129,
    /// Hens and a cock in a hamlet.
    Hen = 130,
    /// Oxen, goats and sheep in a hamlet.
    Cattle = 131,
    /// A smith's hammer on an anvil.
    Anvil = 132,
    /// An axe biting into a tree.
    Chop = 133,
    /// Something heavy going into water.
    Splash = 134,
    /// Black powder going off.
    Blast = 135,
    /// An Ember Clans hero's ability: flame and drum.
    EmberCast = 136,
    /// A Brood hero's ability: a wet roar.
    BroodCast = 137,
    /// A Shard Choir hero's ability: glass swelling to a chord.
    ChoirCast = 138,
    /// A Carrion Concord hero's ability: a bell and a breath.
    CarrionCast = 139,
    /// A great bell, once.
    Toll = 140,
    /// Heavy timber and rope under load.
    Creak = 141,
    /// One blow on a great drum.
    WarDrum = 142,
    /// Timber breaking: a tree or a palisade coming down.
    Timber = 143,
    /// Bed (loops): crickets and still air at night.
    BedNight = 144,
    /// Bed (loops): a wood full of birds by day.
    BedBirds = 145,
    /// Bed (loops): a hamlet's voices and work.
    BedVillage = 146,
    /// Bed (loops): a hard wind howling.
    BedGale = 147,
    /// Bed (loops): a big river, or a flood.
    BedTorrent = 148,
    /// Bed (loops): an Ember Clans base: fires, hammers, a distant drum.
    BedHomeEmber = 149,
    /// Bed (loops): a Brood hive: wet, breathing, crawling.
    BedHomeBrood = 150,
    /// Bed (loops): a Shard Choir base: humming glass.
    BedHomeChoir = 151,
    /// Bed (loops): a Carrion Concord base: hollow air and a low toll.
    BedHomeConcord = 152,
}

impl SoundId {
    /// The battle cries, by faction (Ember Clans, Brood, Shard Choir,
    /// Carrion Concord) and by [`Cry`].
    const CRIES: [[SoundId; 4]; 4] = [
        [
            SoundId::EmberCharge,
            SoundId::EmberRout,
            SoundId::EmberRally,
            SoundId::EmberVictory,
        ],
        [
            SoundId::BroodCharge,
            SoundId::BroodRout,
            SoundId::BroodRally,
            SoundId::BroodVictory,
        ],
        [
            SoundId::ChoirCharge,
            SoundId::ChoirRout,
            SoundId::ChoirRally,
            SoundId::ChoirVictory,
        ],
        [
            SoundId::CarrionCharge,
            SoundId::CarrionRout,
            SoundId::CarrionRally,
            SoundId::CarrionVictory,
        ],
    ];

    pub const COUNT: usize = 153;

    /// Every sound, in the order of their numbers.
    pub const ALL: [SoundId; SoundId::COUNT] = [
        SoundId::ArrowRelease,
        SoundId::ArrowImpact,
        SoundId::Clash,
        SoundId::Charge,
        SoundId::Waver,
        SoundId::RoutHorn,
        SoundId::Shatter,
        SoundId::Rally,
        SoundId::UiSelect,
        SoundId::UiMove,
        SoundId::UiAttack,
        SoundId::MusicCalm,
        SoundId::MusicBattle,
        SoundId::EmberCharge,
        SoundId::EmberRout,
        SoundId::EmberRally,
        SoundId::EmberVictory,
        SoundId::BroodCharge,
        SoundId::BroodRout,
        SoundId::BroodRally,
        SoundId::BroodVictory,
        SoundId::ChoirCharge,
        SoundId::ChoirRout,
        SoundId::ChoirRally,
        SoundId::ChoirVictory,
        SoundId::CarrionCharge,
        SoundId::CarrionRout,
        SoundId::CarrionRally,
        SoundId::CarrionVictory,
        SoundId::BedWind,
        SoundId::BedWater,
        SoundId::BedWoods,
        SoundId::BedBattle,
        SoundId::WallHit,
        SoundId::SiegeImpact,
        SoundId::SiegeLaunch,
        SoundId::Collapse,
        SoundId::Thunder,
        SoundId::BedMeadow,
        SoundId::BedForest,
        SoundId::BedFen,
        SoundId::BedHighland,
        SoundId::BedWaste,
        SoundId::BedRain,
        SoundId::BedFire,
        SoundId::HitParry,
        SoundId::HitBlock,
        SoundId::HitFlesh,
        SoundId::HitIchor,
        SoundId::HitCrystal,
        SoundId::HitBone,
        SoundId::HitArmour,
        SoundId::HitHeavy,
        SoundId::Kindle,
        SoundId::FloodRush,
        SoundId::EmberSelectA,
        SoundId::EmberSelectB,
        SoundId::EmberOrderA,
        SoundId::EmberOrderB,
        SoundId::EmberAttacked,
        SoundId::EmberRouting,
        SoundId::BroodSelectA,
        SoundId::BroodSelectB,
        SoundId::BroodOrderA,
        SoundId::BroodOrderB,
        SoundId::BroodAttacked,
        SoundId::BroodRouting,
        SoundId::ChoirSelectA,
        SoundId::ChoirSelectB,
        SoundId::ChoirOrderA,
        SoundId::ChoirOrderB,
        SoundId::ChoirAttacked,
        SoundId::ChoirRouting,
        SoundId::CarrionSelectA,
        SoundId::CarrionSelectB,
        SoundId::CarrionOrderA,
        SoundId::CarrionOrderB,
        SoundId::CarrionAttacked,
        SoundId::CarrionRouting,
        SoundId::BedClashSmall,
        SoundId::BedClashLarge,
        SoundId::BedRainArmour,
        SoundId::BedInsects,
        SoundId::MusicBroodCalm,
        SoundId::MusicBroodBattle,
        SoundId::MusicChoirCalm,
        SoundId::MusicChoirBattle,
        SoundId::MusicConcordCalm,
        SoundId::MusicConcordBattle,
        SoundId::MusicMenu,
        SoundId::BedMarchEmber,
        SoundId::BedMarchBrood,
        SoundId::BedMarchChoir,
        SoundId::BedMarchConcord,
        SoundId::BedHoofTrot,
        SoundId::BedHoofGallop,
        SoundId::BedCrowd,
        SoundId::BedRumble,
        SoundId::LineCrash,
        SoundId::ArrowPass,
        SoundId::Breach,
        SoundId::GateDown,
        SoundId::HoldingTaken,
        SoundId::HoldingLost,
        SoundId::BeaconLit,
        SoundId::ReliefHorns,
        SoundId::MusicSiege1Calm,
        SoundId::MusicSiege1Battle,
        SoundId::MusicSiege2Calm,
        SoundId::MusicSiege2Battle,
        SoundId::MusicSiege3Calm,
        SoundId::MusicSiege3Battle,
        SoundId::EmberDeath,
        SoundId::BroodDeath,
        SoundId::ChoirDeath,
        SoundId::CarrionDeath,
        SoundId::EmberStrain,
        SoundId::BroodStrain,
        SoundId::ChoirStrain,
        SoundId::CarrionStrain,
        SoundId::Swing,
        SoundId::BodyFall,
        SoundId::Step,
        SoundId::Rattle,
        SoundId::Neigh,
        SoundId::BirdCall,
        SoundId::Crow,
        SoundId::Owl,
        SoundId::Wolf,
        SoundId::Hawk,
        SoundId::Hen,
        SoundId::Cattle,
        SoundId::Anvil,
        SoundId::Chop,
        SoundId::Splash,
        SoundId::Blast,
        SoundId::EmberCast,
        SoundId::BroodCast,
        SoundId::ChoirCast,
        SoundId::CarrionCast,
        SoundId::Toll,
        SoundId::Creak,
        SoundId::WarDrum,
        SoundId::Timber,
        SoundId::BedNight,
        SoundId::BedBirds,
        SoundId::BedVillage,
        SoundId::BedGale,
        SoundId::BedTorrent,
        SoundId::BedHomeEmber,
        SoundId::BedHomeBrood,
        SoundId::BedHomeChoir,
        SoundId::BedHomeConcord,
    ];

    /// The ambient beds, in the order [`Bed`](crate::queue::Command::Bed) numbers them.
    pub const BEDS: [SoundId; 32] = [
        SoundId::BedWind,
        SoundId::BedWater,
        SoundId::BedWoods,
        SoundId::BedBattle,
        SoundId::BedMeadow,
        SoundId::BedForest,
        SoundId::BedFen,
        SoundId::BedHighland,
        SoundId::BedWaste,
        SoundId::BedRain,
        SoundId::BedFire,
        SoundId::BedClashSmall,
        SoundId::BedClashLarge,
        SoundId::BedRainArmour,
        SoundId::BedInsects,
        SoundId::BedMarchEmber,
        SoundId::BedMarchBrood,
        SoundId::BedMarchChoir,
        SoundId::BedMarchConcord,
        SoundId::BedHoofTrot,
        SoundId::BedHoofGallop,
        SoundId::BedCrowd,
        SoundId::BedRumble,
        SoundId::BedNight,
        SoundId::BedBirds,
        SoundId::BedVillage,
        SoundId::BedGale,
        SoundId::BedTorrent,
        SoundId::BedHomeEmber,
        SoundId::BedHomeBrood,
        SoundId::BedHomeChoir,
        SoundId::BedHomeConcord,
    ];

    /// The unit voices, by faction (as [`SoundId::cry`]) and then by
    /// `[SelectA, SelectB, OrderA, OrderB, Attacked, Routing]`.
    pub const VOICES: [[SoundId; 6]; 4] = [
        [
            SoundId::EmberSelectA,
            SoundId::EmberSelectB,
            SoundId::EmberOrderA,
            SoundId::EmberOrderB,
            SoundId::EmberAttacked,
            SoundId::EmberRouting,
        ],
        [
            SoundId::BroodSelectA,
            SoundId::BroodSelectB,
            SoundId::BroodOrderA,
            SoundId::BroodOrderB,
            SoundId::BroodAttacked,
            SoundId::BroodRouting,
        ],
        [
            SoundId::ChoirSelectA,
            SoundId::ChoirSelectB,
            SoundId::ChoirOrderA,
            SoundId::ChoirOrderB,
            SoundId::ChoirAttacked,
            SoundId::ChoirRouting,
        ],
        [
            SoundId::CarrionSelectA,
            SoundId::CarrionSelectB,
            SoundId::CarrionOrderA,
            SoundId::CarrionOrderB,
            SoundId::CarrionAttacked,
            SoundId::CarrionRouting,
        ],
    ];

    /// The music themes, by [`SoundId::theme`] number: the calm layer and
    /// the battle layer that crossfades with it (the menu's has none).
    const THEMES: [(SoundId, Option<SoundId>); 8] = [
        (SoundId::MusicCalm, Some(SoundId::MusicBattle)),
        (SoundId::MusicBroodCalm, Some(SoundId::MusicBroodBattle)),
        (SoundId::MusicChoirCalm, Some(SoundId::MusicChoirBattle)),
        (SoundId::MusicConcordCalm, Some(SoundId::MusicConcordBattle)),
        (SoundId::MusicMenu, None),
        (SoundId::MusicSiege1Calm, Some(SoundId::MusicSiege1Battle)),
        (SoundId::MusicSiege2Calm, Some(SoundId::MusicSiege2Battle)),
        (SoundId::MusicSiege3Calm, Some(SoundId::MusicSiege3Battle)),
    ];

    /// The theme number of the menus' music; 0 to 3 are the factions', in
    /// the order of [`SoundId::cry`].
    pub const MENU_THEME: u8 = 4;

    /// The theme number of the Siege's act 1 music; acts 2 and 3 follow it.
    pub const SIEGE_THEME: u8 = 5;

    /// How many music themes there are: the factions', the menus' and the
    /// Siege's three acts.
    pub const THEME_COUNT: u8 = SoundId::THEMES.len() as u8;

    /// The theme number of the Siege's music for `act` (1 to 3; others are
    /// clamped to those).
    pub fn siege_theme(act: u8) -> u8 {
        SoundId::SIEGE_THEME + act.clamp(1, 3) - 1
    }

    /// `theme` if it names a theme, else the menus' (so a stray number from
    /// the command queue is harmless).
    pub fn valid_theme(theme: u8) -> u8 {
        if theme < SoundId::THEME_COUNT {
            theme
        } else {
            SoundId::MENU_THEME
        }
    }

    pub fn from_u8(v: u8) -> Option<SoundId> {
        let at = SoundId::ALL.binary_search_by_key(&v, |&id| id as u8);
        at.ok().map(|i| SoundId::ALL[i])
    }

    pub fn is_music(self) -> bool {
        SoundId::THEMES
            .iter()
            .any(|&(calm, battle)| calm == self || battle == Some(self))
    }

    /// The calm and battle layers of music theme `theme` (0 to 3 a
    /// faction's, [`SoundId::MENU_THEME`] the menus', which has no battle
    /// layer, [`SoundId::siege_theme`] the Siege's acts'; any other number
    /// is the menus' too).
    pub fn theme(theme: u8) -> (SoundId, Option<SoundId>) {
        SoundId::THEMES[usize::from(SoundId::valid_theme(theme))]
    }

    /// A unit voice line of a faction (numbered as for [`SoundId::cry`]).
    /// `variant` picks between the two takes of an acknowledgement.
    pub fn voice(faction: u8, line: VoiceLine, variant: u8) -> SoundId {
        let slot = match line {
            VoiceLine::Select => usize::from(variant % 2),
            VoiceLine::Order => 2 + usize::from(variant % 2),
            VoiceLine::UnderAttack => 4,
            VoiceLine::Routing => 5,
        };
        SoundId::VOICES[usize::from(faction % 4)][slot]
    }

    /// Whether this is a unit voice line (an acknowledgement or a bark,
    /// not a battle cry).
    pub fn is_voice_line(self) -> bool {
        SoundId::VOICES.iter().any(|row| row.contains(&self))
    }

    /// Whether this is an ambient bed: a loop the mixer plays continuously
    /// at a level it is told, not a one-shot.
    pub fn is_bed(self) -> bool {
        SoundId::BEDS.contains(&self)
    }

    /// The volume bus this sound plays on: what the Interface and Unit
    /// voices sliders move; everything else is an effect.
    pub fn bus(self) -> Bus {
        if self.is_voice_line() || SoundId::CRIES.iter().any(|row| row.contains(&self)) {
            Bus::Voices
        } else if matches!(
            self,
            SoundId::UiSelect | SoundId::UiMove | SoundId::UiAttack
        ) {
            Bus::Interface
        } else {
            Bus::Effects
        }
    }

    /// The cry of a soldier of `faction` (as [`SoundId::cry`]) cut down.
    pub fn death(faction: u8) -> SoundId {
        [
            SoundId::EmberDeath,
            SoundId::BroodDeath,
            SoundId::ChoirDeath,
            SoundId::CarrionDeath,
        ][usize::from(faction % 4)]
    }

    /// The grunt of a soldier of `faction` as he strikes.
    pub fn strain(faction: u8) -> SoundId {
        [
            SoundId::EmberStrain,
            SoundId::BroodStrain,
            SoundId::ChoirStrain,
            SoundId::CarrionStrain,
        ][usize::from(faction % 4)]
    }

    /// The ability of a hero of `faction`.
    pub fn cast(faction: u8) -> SoundId {
        [
            SoundId::EmberCast,
            SoundId::BroodCast,
            SoundId::ChoirCast,
            SoundId::CarrionCast,
        ][usize::from(faction % 4)]
    }

    /// The bed of a base of `faction`.
    pub fn home(faction: u8) -> SoundId {
        [
            SoundId::BedHomeEmber,
            SoundId::BedHomeBrood,
            SoundId::BedHomeChoir,
            SoundId::BedHomeConcord,
        ][usize::from(faction % 4)]
    }

    /// The battle cry of a faction (0 Ember Clans, 1 Brood, 2 Shard Choir,
    /// 3 Carrion Concord, the order of the game's factions; a larger number
    /// wraps) for an event.
    pub fn cry(faction: u8, cry: Cry) -> SoundId {
        SoundId::CRIES[usize::from(faction % 4)][cry as usize]
    }
}

/// The volume buses the mixer keeps besides Master and Music, one per
/// Settings slider; [`SoundId::bus`] says which a sound is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Bus {
    /// Battle, weather, siege and ambient sounds, and the beds.
    Effects = 0,
    /// Regiments' voices: cries, acknowledgements and barks.
    Voices = 1,
    /// Interface clicks.
    Interface = 2,
}

impl Bus {
    /// Every sound, in the order of their numbers.
    pub const ALL: [Bus; 3] = [Bus::Effects, Bus::Voices, Bus::Interface];

    pub fn from_u8(v: u8) -> Option<Bus> {
        Bus::ALL.get(usize::from(v)).copied()
    }
}

/// What a regiment shouts about; each faction has its own voice for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Cry {
    /// It charges into contact with the enemy.
    Charge = 0,
    /// It breaks and runs.
    Rout = 1,
    /// It rallies after a rout.
    Rally = 2,
    /// Its champion wins the duel between the lines.
    Victory = 3,
}

/// What a unit says: each faction has its own voice for each. No line may
/// run longer than [`VOICE_SECONDS`], so one at a time can be kept by a clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum VoiceLine {
    /// "Yes?": the regiment is selected.
    Select = 0,
    /// "On it": the regiment is given an order.
    Order = 1,
    /// A bark: the regiment is under attack.
    UnderAttack = 2,
    /// A bark: the regiment breaks and runs.
    Routing = 3,
}

/// The longest a unit voice line may run, in seconds.
pub const VOICE_SECONDS: f32 = 1.0;

/// One compressed clip, borrowed from the bank blob.
#[derive(Clone, Copy, Debug)]
pub struct Clip<'a> {
    /// Samples per second.
    pub rate: u32,
    /// Decoded length in samples.
    pub samples: u32,
    pub looped: bool,
    pub data: &'a [u8],
    /// The right side of a stereo clip (`data` is then the left).
    pub right: Option<&'a [u8]>,
}

impl<'a> Clip<'a> {
    /// The right side as a clip of its own, if this one is stereo.
    pub fn right(&self) -> Option<Clip<'a>> {
        self.right.map(|data| Clip {
            data,
            right: None,
            ..*self
        })
    }
}

/// A clip to be written into a bank.
pub struct ClipSource<'a> {
    pub id: SoundId,
    pub rate: u32,
    pub looped: bool,
    pub pcm: &'a [i16],
    /// The right side of a stereo sound, as long as `pcm`.
    pub right: Option<&'a [i16]>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum BankError {
    Truncated,
    BadMagic,
    BadVersion(u32),
    BadEntry(usize),
    Missing(SoundId),
}

impl fmt::Display for BankError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BankError::Truncated => write!(f, "sound bank is truncated"),
            BankError::BadMagic => write!(f, "not a sound bank"),
            BankError::BadVersion(v) => write!(f, "unsupported sound bank version {v}"),
            BankError::BadEntry(i) => write!(f, "sound bank entry {i} is invalid"),
            BankError::Missing(id) => write!(f, "sound bank has no {id:?}"),
        }
    }
}

impl std::error::Error for BankError {}

const MAGIC: &[u8; 4] = b"GCSN";
const VERSION: u32 = 2;
const LOOPED: u8 = 1;
const STEREO: u8 = 2;
const HEADER: usize = 12;
const ENTRY: usize = 20;

pub struct Bank<'a> {
    /// Every sound's takes, together.
    clips: Vec<Clip<'a>>,
    /// Where each sound's takes begin in `clips`, by its number, and how
    /// many there are.
    takes: [(u16, u16); 256],
}

impl<'a> Bank<'a> {
    pub fn parse(blob: &'a [u8]) -> Result<Bank<'a>, BankError> {
        if blob.len() < HEADER {
            return Err(BankError::Truncated);
        }
        if &blob[0..4] != MAGIC {
            return Err(BankError::BadMagic);
        }
        let u32_at = |at: usize| u32::from_le_bytes(blob[at..at + 4].try_into().unwrap());
        let version = u32_at(4);
        if version != VERSION {
            return Err(BankError::BadVersion(version));
        }
        let count = u32_at(8) as usize;
        if count > usize::from(u16::MAX) {
            return Err(BankError::BadEntry(count));
        }
        let table_end = HEADER + count * ENTRY;
        if blob.len() < table_end {
            return Err(BankError::Truncated);
        }
        let mut clips = Vec::with_capacity(count);
        let mut takes = [(0u16, 0u16); 256];
        let mut last = None;
        for i in 0..count {
            let at = HEADER + i * ENTRY;
            let id = SoundId::from_u8(blob[at]).ok_or(BankError::BadEntry(i))?;
            let flags = blob[at + 1];
            let stereo = flags & STEREO != 0;
            let (rate, samples) = (u32_at(at + 4), u32_at(at + 8));
            let (offset, len) = (u32_at(at + 12) as usize, u32_at(at + 16) as usize);
            let end = offset.checked_add(len).ok_or(BankError::BadEntry(i))?;
            if end > blob.len() || offset < table_end {
                return Err(BankError::Truncated);
            }
            let side = (samples as usize).div_ceil(2);
            let (first, have) = &mut takes[id as usize];
            if rate == 0
                || len != side * (1 + usize::from(stereo))
                || (*have > 0 && last != Some(id))
            {
                return Err(BankError::BadEntry(i));
            }
            if *have == 0 {
                *first = i as u16;
            }
            *have += 1;
            last = Some(id);
            let data = &blob[offset..end];
            clips.push(Clip {
                rate,
                samples,
                looped: flags & LOOPED != 0,
                data: &data[..side],
                right: stereo.then(|| &data[side..]),
            });
        }
        Ok(Bank { clips, takes })
    }

    /// This bank laid over `under`: its takes of a sound stand in for all of
    /// `under`'s.
    pub fn over(self, under: Bank<'a>) -> Bank<'a> {
        let mut clips = Vec::new();
        let mut takes = [(0u16, 0u16); 256];
        for (k, to) in takes.iter_mut().enumerate() {
            let from = if self.takes[k].1 > 0 { &self } else { &under };
            let (first, count) = from.takes[k];
            *to = (clips.len() as u16, count);
            clips.extend_from_slice(&from.clips[usize::from(first)..][..usize::from(count)]);
        }
        Bank { clips, takes }
    }

    /// Every take of `id`; empty if the bank lacks it.
    pub fn takes(&self, id: SoundId) -> &[Clip<'a>] {
        let (first, count) = self.takes[id as usize];
        &self.clips[usize::from(first)..][..usize::from(count)]
    }

    /// The first take of `id`.
    pub fn clip(&self, id: SoundId) -> Option<&Clip<'a>> {
        self.takes(id).first()
    }

    /// Fails unless every sound in [`SoundId::ALL`] is present.
    pub fn require_all(&self) -> Result<(), BankError> {
        match SoundId::ALL.iter().find(|&&id| self.clip(id).is_none()) {
            Some(&id) => Err(BankError::Missing(id)),
            None => Ok(()),
        }
    }

    /// Total compressed size of all clips, for the dev overlay.
    pub fn data_bytes(&self) -> usize {
        let bytes = |c: &Clip| c.data.len() + c.right.map_or(0, <[u8]>::len);
        self.clips.iter().map(bytes).sum()
    }
}

/// Compress clips and lay them out as a bank blob. A sound's takes must be
/// next to each other.
pub fn write_bank(sources: &[ClipSource]) -> Vec<u8> {
    let packed: Vec<Vec<u8>> = sources
        .iter()
        .map(|s| {
            let mut data = crate::adpcm::encode(s.pcm);
            if let Some(right) = s.right {
                assert_eq!(right.len(), s.pcm.len(), "{:?}: uneven sides", s.id);
                data.extend(crate::adpcm::encode(right));
            }
            data
        })
        .collect();
    let mut blob = Vec::new();
    blob.extend_from_slice(MAGIC);
    blob.extend_from_slice(&VERSION.to_le_bytes());
    blob.extend_from_slice(&(sources.len() as u32).to_le_bytes());
    let mut offset = HEADER + sources.len() * ENTRY;
    for (s, data) in sources.iter().zip(&packed) {
        blob.push(s.id as u8);
        blob.push(u8::from(s.looped) * LOOPED + u8::from(s.right.is_some()) * STEREO);
        blob.extend_from_slice(&[0, 0]);
        blob.extend_from_slice(&s.rate.to_le_bytes());
        blob.extend_from_slice(&(s.pcm.len() as u32).to_le_bytes());
        blob.extend_from_slice(&(offset as u32).to_le_bytes());
        blob.extend_from_slice(&(data.len() as u32).to_le_bytes());
        offset += data.len();
    }
    for data in &packed {
        blob.extend_from_slice(data);
    }
    blob
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_then_parse() {
        let pcm: Vec<i16> = (0..1001).map(|i| (i * 20) as i16).collect();
        let blob = write_bank(&[
            ClipSource {
                id: SoundId::Clash,
                rate: 22050,
                looped: false,
                pcm: &pcm,
                right: None,
            },
            ClipSource {
                id: SoundId::MusicCalm,
                rate: 16000,
                looped: true,
                pcm: &pcm[..400],
                right: None,
            },
        ]);
        let bank = Bank::parse(&blob).unwrap();
        let clash = bank.clip(SoundId::Clash).unwrap();
        assert_eq!(
            (clash.rate, clash.samples, clash.looped),
            (22050, 1001, false)
        );
        let calm = bank.clip(SoundId::MusicCalm).unwrap();
        assert_eq!((calm.rate, calm.samples, calm.looped), (16000, 400, true));
        assert!(bank.clip(SoundId::Rally).is_none());
        assert_eq!(
            bank.require_all(),
            Err(BankError::Missing(SoundId::ArrowRelease))
        );
    }

    #[test]
    fn takes_and_stereo_and_one_bank_over_another() {
        let pcm: Vec<i16> = (0..101).map(|i| (i * 20) as i16).collect();
        let take = |id, n: usize, stereo: bool| ClipSource {
            id,
            rate: 8000,
            looped: false,
            pcm: &pcm[..n],
            right: stereo.then_some(&pcm[..n]),
        };
        let under = write_bank(&[
            take(SoundId::Clash, 50, false),
            take(SoundId::Rally, 60, false),
        ]);
        let over = write_bank(&[
            take(SoundId::Clash, 101, true),
            take(SoundId::Clash, 90, false),
        ]);
        let bank = (Bank::parse(&over).unwrap()).over(Bank::parse(&under).unwrap());
        let lengths = |id| bank.takes(id).iter().map(|c| c.samples).collect::<Vec<_>>();
        assert_eq!(lengths(SoundId::Clash), [101, 90]);
        assert_eq!(lengths(SoundId::Rally), [60]);
        assert!(lengths(SoundId::Charge).is_empty());
        let clash = bank.takes(SoundId::Clash);
        assert_eq!(clash[0].right().unwrap().data, clash[0].data);
        assert!(clash[1].right().is_none());
        // A sound's takes must be together.
        let apart = write_bank(&[
            take(SoundId::Clash, 5, false),
            take(SoundId::Rally, 5, false),
            take(SoundId::Clash, 5, false),
        ]);
        assert_eq!(Bank::parse(&apart).err(), Some(BankError::BadEntry(2)));
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(Bank::parse(b"nope").err(), Some(BankError::Truncated));
        assert_eq!(Bank::parse(&[0u8; 32]).err(), Some(BankError::BadMagic));
        let mut blob = write_bank(&[ClipSource {
            id: SoundId::Clash,
            rate: 8000,
            looped: false,
            pcm: &[1, 2, 3],
            right: None,
        }]);
        blob.truncate(blob.len() - 1);
        assert!(Bank::parse(&blob).is_err());
    }

    #[test]
    fn ids_round_trip() {
        for id in SoundId::ALL {
            assert_eq!(SoundId::from_u8(id as u8), Some(id));
        }
        assert_eq!(SoundId::from_u8(u8::MAX), None);
    }

    #[test]
    fn every_faction_has_its_four_cries() {
        let mut seen = Vec::new();
        for (faction, row) in SoundId::VOICES.into_iter().enumerate() {
            let lines = [
                (VoiceLine::Select, 0),
                (VoiceLine::Select, 1),
                (VoiceLine::Order, 0),
                (VoiceLine::Order, 1),
                (VoiceLine::UnderAttack, 0),
                (VoiceLine::Routing, 0),
            ];
            for ((line, variant), slot) in lines.into_iter().zip(row) {
                let id = SoundId::voice(faction as u8, line, variant);
                assert_eq!(id, slot);
                assert!(id.is_voice_line() && !seen.contains(&id));
                seen.push(id);
            }
        }
        assert_eq!(seen.len(), 24);
        assert_eq!(
            SoundId::voice(1, VoiceLine::Select, 2),
            SoundId::BroodSelectA,
            "variants wrap"
        );
        assert!(!SoundId::EmberVictory.is_voice_line());
    }

    #[test]
    fn music_themes_and_new_beds_are_classified() {
        for theme in 0..SoundId::THEME_COUNT {
            let (calm, battle) = SoundId::theme(theme);
            assert!(calm.is_music() && battle.is_none_or(SoundId::is_music));
            assert_eq!(battle.is_none(), theme == SoundId::MENU_THEME);
        }
        assert_eq!(SoundId::theme(SoundId::THEME_COUNT).0, SoundId::MusicMenu);
        assert_eq!(SoundId::theme(200).0, SoundId::MusicMenu);
        // The Siege's three acts follow the menus' theme and are their own.
        assert_eq!(SoundId::siege_theme(1), SoundId::SIEGE_THEME);
        assert_eq!(SoundId::siege_theme(3), SoundId::THEME_COUNT - 1);
        assert_eq!(SoundId::siege_theme(0), SoundId::siege_theme(1));
        assert_eq!(SoundId::siege_theme(9), SoundId::siege_theme(3));
        assert_eq!(
            SoundId::theme(SoundId::siege_theme(2)).0,
            SoundId::MusicSiege2Calm
        );
        assert_eq!(
            SoundId::theme(SoundId::siege_theme(3)).1,
            Some(SoundId::MusicSiege3Battle)
        );
        assert_eq!(SoundId::BEDS.len(), 32);
        for bed in SoundId::BEDS {
            assert!(bed.is_bed() && !bed.is_music());
        }
        assert_eq!(
            SoundId::ALL.iter().filter(|s| s.is_bed()).count(),
            SoundId::BEDS.len()
        );
        assert_eq!(
            SoundId::ALL.iter().filter(|s| s.is_music()).count(),
            2 * 4 + 1 + 2 * 3
        );
    }
}
