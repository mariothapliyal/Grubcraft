//! What happened in the last tick, told by the simulation itself (review
//! fix T2), so sounds, soldiers falling, shooting marks and alerts don't
//! each work it out by comparing what they saw before with what they see
//! now. Events are not part of the match's state (not hashed, not in a
//! snapshot): a viewer that skips ticks, catching up or seeking, simply
//! doesn't read theirs.

use alloc::vec::Vec;

use gc_fixed::FxVec2;

use crate::PlayerId;
use crate::combat::Combat;
use crate::morale::MoraleState;
use crate::regiments::{RegimentHandle, Regiments};
use crate::structures::{StructureHandle, TowerShot, WallTwist};
use crate::terrain::Growth;
use crate::twists::Twisted;
use crate::vision::Ambush;

/// One volley, from when it is loosed until it comes down: the pool slot it
/// flies in and the tick it was loosed on (a slot is reused once it lands).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VolleyId {
    pub slot: u32,
    pub launch_tick: u32,
}

/// Who loosed a volley: a regiment, or a tower (docs/26-fortifications.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shooter {
    Regiment(RegimentHandle),
    Tower(StructureHandle),
}

impl Shooter {
    /// The regiment that loosed it, if a regiment did.
    pub fn regiment(self) -> Option<RegimentHandle> {
        match self {
            Shooter::Regiment(h) => Some(h),
            Shooter::Tower(_) => None,
        }
    }

    /// The tower that loosed it, if a tower did.
    pub fn tower(self) -> Option<StructureHandle> {
        match self {
            Shooter::Tower(h) => Some(h),
            Shooter::Regiment(_) => None,
        }
    }
}

/// Something that happened in the last tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// `shooter` loosed a volley at `target`.
    Loosed {
        volley: VolleyId,
        shooter: Shooter,
        target: RegimentHandle,
    },
    /// A volley came down where it was aimed, and `lost` of its target's
    /// soldiers fell to it (none if the target had walked out from under
    /// it, or was gone).
    Landed {
        volley: VolleyId,
        target: RegimentHandle,
        at: FxVec2,
        lost: u16,
        /// What came down: arrows, or a tower's bolt or blast.
        kind: TowerShot,
    },
    /// A regiment lost soldiers this tick, to anything (`lost` is all it
    /// had when it is wiped out; its handle is no longer live then).
    Losses { regiment: RegimentHandle, lost: u16 },
    /// A regiment's heart changed: it wavered, broke, rallied or shattered.
    Morale {
        regiment: RegimentHandle,
        from: MoraleState,
        to: MoraleState,
    },
    /// Hero `striker`'s aimed blow (see [`crate::steering`]) found no
    /// soldier in its arc: it struck at `aim` and hit nothing.
    Whiff {
        striker: RegimentHandle,
        aim: gc_fixed::Angle,
    },
    /// A regiment met an enemy in melee, having fought nobody last tick.
    Contact {
        regiment: RegimentHandle,
        foe: RegimentHandle,
    },
    /// An ambush was sprung.
    Ambush(Ambush),
    /// A Bell Tower tolled: enemy powers can't be used near it for a while
    /// (see [`crate::towers`]).
    Tolled { structure: StructureHandle },
    /// Regiment `by` struck a blow on a building: a melee blow, or a shot
    /// (each volley, or each shot of a siege engine), which always lands.
    /// The last blow on a building is told too, before it is `Fallen`.
    Struck {
        structure: StructureHandle,
        by: RegimentHandle,
    },
    /// A building was brought down (its handle is no longer live).
    Fallen { structure: StructureHandle },
    /// A wall's faction twist answered (see [`crate::twists`]): a stone,
    /// a thorn or a song on regiment `on`, or (no regiment) a Mausoleum
    /// Wall mended by the dead.
    Twist {
        structure: StructureHandle,
        twist: WallTwist,
        on: Option<RegimentHandle>,
    },
    /// A troop did something by itself that both sides should notice (see
    /// [`crate::tricks`]).
    Tricked {
        regiment: RegimentHandle,
        trick: crate::tricks::Trick,
    },
    /// A veteran regiment of `owner`'s fell to the last man and left its
    /// standard at `at` (see [`crate::standards`]).
    /// The regiment's handle is no longer live.
    StandardFell {
        regiment: RegimentHandle,
        owner: crate::PlayerId,
        unit: crate::UnitId,
        at: FxVec2,
    },
    /// `by`'s regiment `bearer` took up `owner`'s fallen standard.
    StandardTaken {
        owner: crate::PlayerId,
        by: crate::PlayerId,
        unit: crate::UnitId,
        bearer: RegimentHandle,
    },
    /// `by` brought it home: back to its own side, or as a trophy.
    StandardHome {
        owner: crate::PlayerId,
        by: crate::PlayerId,
        unit: crate::UnitId,
        rank: u8,
    },
    /// A side finished study `item` of its match's research (see
    /// [`crate::research`]).
    Researched { owner: crate::PlayerId, item: u8 },
    /// A hidden trap went off (see [`crate::traps`]); its handle is no
    /// longer live.
    Sprung(crate::traps::Sprung),
    /// A worker was used up to start a building growing (the Brood's
    /// Gnawers; its handle is no longer live). It is not told as a loss.
    Consumed {
        worker: RegimentHandle,
        structure: StructureHandle,
    },
    /// The tile `(x, y)` was cleared of what grew there (`was`); it is
    /// open ground now (docs/32-changing-land.md), scorched if `burnt`.
    Cleared {
        x: i32,
        y: i32,
        was: Growth,
        burnt: bool,
    },
    /// The tile `(x, y)` caught fire (see [`crate::fire`]): it burns until
    /// it is cleared, burnt.
    Kindled { x: i32, y: i32 },
    /// A storm's lightning struck the tile `(x, y)` (see
    /// [`crate::fire::Fires::lightning`]), and set it alight if `caught`
    /// (a [`Event::Kindled`] for it comes too).
    Lightning { x: i32, y: i32, caught: bool },
    /// The rivers rose over the fords and shut them (`closed`), or went
    /// down and opened them again (see [`crate::flood`]).
    Flooded { closed: bool },
    /// A dry summer dropped the water so the summer fords can be waded
    /// (`open`), or it came back over them (see [`crate::flood`]).
    Shallows { open: bool },
    /// In a hard winter the deep rivers have frozen thick enough for foot
    /// to cross (`thick`), or the ice has broken up.
    Ice { thick: bool },
    /// A heavy regiment has gone through the ice at tile `at`.
    IceBroke { at: (i32, i32) },
    /// Enemies up on the wall have winched `structure`, a gate, open (see
    /// [`crate::manning::along`]).
    GateSeized { structure: StructureHandle },
    /// A flash flood is coming down a river, the river has shut fords, or
    /// the water has fallen and they are open again (see
    /// [`crate::rivers`]).
    FlashFlood { stage: crate::rivers::Stage },
    /// A major or catastrophic flash flood is on its way: told to
    /// everyone at once, well before it comes (see
    /// [`crate::rivers::Band::lead_seconds`]).
    GreatFlood { band: crate::rivers::Band },
    /// A flash flood swept `regiments` out of its river's fords this
    /// second and down the river: some of each drowned, and the rest
    /// washed up on a bank (see [`crate::rivers::DROWN_PERCENT`]). Told
    /// once a second at most.
    SweptAway { regiments: u16 },
    /// Debris riding a river struck regiments wading where it passed
    /// this tick (see [`crate::rivers::debris`]): of the players in
    /// `owners`, a bit each. Told once a tick at most.
    DebrisStruck { owners: u8 },
    /// Debris riding a river jammed against the piers of bridges of the
    /// players in `owners` (a bit each) this tick (see
    /// [`crate::rivers::debris::piers`]). Told once a tick at most.
    BridgeJammed { owners: u8 },
    /// A dam's spillway opened: a front of `band` sets off from the dam at
    /// tile `at` once its warning has been given (see
    /// [`crate::rivers::dams`]). Told to everyone.
    Spillway {
        at: (i32, i32),
        band: crate::rivers::Band,
    },
    /// The dam at tile `at` burst: its reservoir lets go at once as a
    /// front of `band` (none if it was under a third full). Told to
    /// everyone.
    DamBurst {
        at: (i32, i32),
        band: Option<crate::rivers::Band>,
    },
    /// `player`'s dam at tile `at` is full.
    DamFull { player: PlayerId, at: (i32, i32) },
    /// `player`'s full dam at tile `at` strains at a weak tile: it will
    /// break unless mended or drained. Told every 30 seconds at most.
    DamStrained { player: PlayerId, at: (i32, i32) },
    /// A new season began (see [`crate::sky::Season`]); not told of the
    /// match's first spring.
    Season { season: crate::sky::Season },
    /// A player's walls closed round its main building (`walled`), or its
    /// ring was breached (see [`crate::towns`]).
    Town { player: PlayerId, walled: bool },
    /// Hero `hero` cast its ability `slot` (0 basic, 1 ultimate) at `at`
    /// (see [`crate::abilities`]).
    Cast {
        hero: RegimentHandle,
        slot: u8,
        at: FxVec2,
    },
    /// Hero `hero`'s cast of its ability `slot` couldn't go off, and why;
    /// no cooldown was spent.
    CastRefused {
        hero: RegimentHandle,
        slot: u8,
        why: crate::structures::Refusal,
    },
    /// Regiment `regiment` (no longer live) gave itself up: its `soldiers`
    /// of unit `unit`, at `at`, are prisoners of `captor` (see
    /// [`crate::prisoners`]). Not told as losses.
    Surrendered {
        regiment: RegimentHandle,
        owner: crate::PlayerId,
        captor: crate::PlayerId,
        unit: crate::UnitId,
        soldiers: u16,
        at: FxVec2,
    },
    /// `captor` put to death the `soldiers` prisoners it held at the
    /// stockade standing at `at`, taken from the players in mask `owners`
    /// (see [`owner_bit`]); those players' regiments never give up to
    /// `captor` again (see [`crate::prisoners`]).
    Executed {
        captor: crate::PlayerId,
        owners: u8,
        soldiers: u32,
        at: FxVec2,
    },
    /// Creep camp number `camp` (in [`crate::World::camps`]), its post at
    /// `at`, was cleared: by `by`, who was paid its loot, or by nobody
    /// when its creeps fell serving a master (see [`crate::camps`]).
    CampCleared {
        camp: u16,
        by: Option<PlayerId>,
        at: FxVec2,
    },
    /// `owner`'s hero `hero` picked up `item` lying at `at` (see
    /// [`crate::items`]).
    ItemTaken {
        hero: RegimentHandle,
        owner: PlayerId,
        item: crate::items::ItemId,
        at: FxVec2,
    },
    /// Hamlet number `hamlet` (in [`crate::World::hamlets`]) was met by
    /// the players in the bitmask `players` (see [`crate::hamlets`]).
    HamletMet {
        hamlet: u16,
        players: u8,
        at: FxVec2,
    },
    /// Hamlet `hamlet` turned to `stance` toward `player`.
    HamletStance {
        hamlet: u16,
        player: PlayerId,
        stance: crate::relations::Stance,
    },
    /// `by` sacked hamlet `hamlet` and took `grub` and `marrow`.
    HamletSacked {
        hamlet: u16,
        by: PlayerId,
        grub: u32,
        marrow: u32,
        at: FxVec2,
    },
    /// Hamlet `hamlet` rebuilt, or raised a new garrison.
    HamletRaised { hamlet: u16, at: FxVec2 },
    /// `owner` hired mercenary `regiment`, of `kind`, at hamlet `hamlet`
    /// (see [`crate::hamlets`]).
    Hired {
        hamlet: u16,
        owner: PlayerId,
        regiment: RegimentHandle,
        kind: crate::hamlets::Hire,
    },
    /// `owner` could not pay mercenary `regiment`'s upkeep: it leaves if
    /// the next goes unpaid too.
    UpkeepUnpaid {
        owner: PlayerId,
        regiment: RegimentHandle,
    },
    /// Mercenary `regiment` left `owner`'s service (dismissed or unpaid).
    MercenaryLeft {
        owner: PlayerId,
        regiment: RegimentHandle,
    },
    /// A hamlet asked `player` for something (see [`crate::pleas`]).
    PleaMade {
        player: PlayerId,
        plea: crate::pleas::Plea,
    },
    /// The camp that had the grain a hamlet asked `player` for is cleared,
    /// and the grain lies there.
    GrainFound {
        player: PlayerId,
        plea: crate::pleas::Plea,
    },
    /// The plea `player` had open is over.
    PleaEnded {
        player: PlayerId,
        plea: crate::pleas::Plea,
        end: crate::pleas::PleaEnd,
    },
    /// `player` found frontier site `site` (in [`crate::World::sites`]).
    FirstSight {
        player: PlayerId,
        site: u16,
        at: FxVec2,
    },
    /// `player` took a ruined waystation's cache (see [`crate::sites`]).
    CacheTaken { player: PlayerId, at: FxVec2 },
    /// `player` claimed a Titan scar: their side sees round it.
    ScarClaimed { player: PlayerId, at: FxVec2 },
    /// `player` rescued a lost caravan.
    CaravanRescued { player: PlayerId, at: FxVec2 },
    /// `player` robbed a lost caravan.
    CaravanRobbed { player: PlayerId, at: FxVec2 },
    /// A lost caravan nobody saved went on its way.
    CaravanGone { at: FxVec2 },
    /// `owner` hired mercenary company `company` (in
    /// [`crate::World::companies`]), or it came over to them.
    CompanyHired { company: u8, owner: PlayerId },
    /// `owner` could not pay company `company`'s upkeep: it walks if the
    /// next goes unpaid too.
    CompanyUnpaid { company: u8, owner: PlayerId },
    /// Company `company` left `from`'s service (term over, dismissed,
    /// unpaid, outbid or put out).
    CompanyLeft { company: u8, from: PlayerId },
    /// Company `company` took `to`'s offer to leave `from`: it changes
    /// sides once out of a fight.
    CompanyTurned {
        company: u8,
        from: PlayerId,
        to: PlayerId,
    },
    /// The ground shakes: Bloodseep `seep` (see [`crate::titan`]) opens at
    /// `at` in [`crate::titan::BEACON_SECS`].
    TremorBeacon { seep: u8, at: FxVec2 },
    /// Bloodseep `seep` opened at `at`: node `node` can be gathered.
    BloodseepOpened { seep: u8, node: u16, at: FxVec2 },
    /// The guarded Marrow vein `node` at `at` filled again.
    MarrowBloom { node: u16, at: FxVec2 },
    /// A hermit at `at` told `player` where the next Tremor opens (see
    /// [`crate::World::foretold`]), for [`crate::sites::HERMIT_GRUB`].
    HermitTold { player: PlayerId, at: FxVec2 },
    /// The Titan's Heart at `at` began to beat.
    Heartbeat { at: FxVec2 },
    /// `by` took neutral Shrine `shrine` (see [`crate::shrines`]), from
    /// `from` if it was held.
    ShrineTaken {
        shrine: u8,
        by: PlayerId,
        from: Option<PlayerId>,
    },
    /// `by` took Siege holding `holding` (see [`crate::siege`]), from
    /// `from` if it was held.
    HoldingTaken {
        holding: u8,
        by: PlayerId,
        from: Option<PlayerId>,
    },
    /// `by` lit Siege beacon `beacon` (see [`crate::siege_beats`]): its
    /// relief army comes on tick `comes`.
    BeaconLit {
        beacon: u8,
        by: PlayerId,
        comes: u32,
    },
    /// Beacon `beacon`'s relief army came for `owner`: `regiments` of it.
    ReliefCame {
        beacon: u8,
        owner: PlayerId,
        regiments: u8,
    },
    /// `by` called `what` of the war council (see [`crate::council`]) at
    /// `at`.
    CouncilCalled {
        what: crate::council::Move,
        by: PlayerId,
        at: FxVec2,
    },
    /// The mine dug under `at` was broken into and is lost.
    MineFoiled { at: FxVec2 },
    /// `by`'s mine under `at` sprang: `fell` pieces of wall came down.
    MineSprung { by: PlayerId, at: FxVec2, fell: u8 },
    /// The defenders have lost all their ground of Siege act `act`: it is
    /// the attackers' for good, with what nobody held of it.
    ActFallen { act: u8 },
    /// The Siege's clock ran out with the attackers in the last objective:
    /// the match goes on while they are.
    LastMinute,
    /// The attackers found Siege hidden way `way`: it is open to all.
    WayFound { way: u8 },
}

/// The bit player `p` has in an owners mask (`DebrisStruck`,
/// `BridgeJammed`).
pub fn owner_bit(p: PlayerId) -> u8 {
    1u8.checked_shl(u32::from(p)).unwrap_or(0)
}

/// Each regiment slot as it stood before the tick.
#[derive(Clone, Copy)]
struct Before {
    alive: bool,
    generation: u16,
    models: u16,
    morale: MoraleState,
    engaged: bool,
}

/// The last tick's events, with all their room reserved when the match
/// starts.
#[derive(Clone)]
pub(crate) struct Events {
    list: Vec<Event>,
    /// Events orders caused this tick, before the list was cleared for
    /// it: they open its list.
    staged: Vec<Event>,
    before: Vec<Before>,
}

impl Events {
    pub(crate) fn new(capacity: usize) -> Events {
        Events {
            // A volley's two events, and each regiment's four at most.
            // And each hero's cast.
            list: Vec::with_capacity(
                2 * crate::combat::MAX_VOLLEYS
                    + 4 * capacity
                    + crate::MAX_PARTIES * crate::heroes::MAX_HEROES
                    // Each camp cleared, and its prize taken.
                    + 2 * crate::camps::MAX_CAMPS,
            ),
            before: alloc::vec![
                Before {
                    alive: false,
                    generation: 0,
                    models: 0,
                    morale: MoraleState::Steady,
                    engaged: false,
                };
                capacity
            ],
            staged: Vec::new(),
        }
    }

    /// No room at all, for a world that tells no one (a rehearsal's).
    pub(crate) fn none() -> Events {
        Events {
            list: Vec::new(),
            staged: Vec::new(),
            before: Vec::new(),
        }
    }

    /// Room for two events per building too (Conquest), one falling and
    /// one tolling, a blow on a building by each of the `regiments` and
    /// its wall's answer, a mended wall for each, and one for each
    /// regiment clearing a tile.
    pub(crate) fn reserve(&mut self, structures: usize, regiments: usize) {
        // `reserve` counts from the length, not the capacity.
        let room = self.list.capacity() - self.list.len()
            + 2 * structures
            + 4 * regiments
            + self.before.len();
        self.list.reserve(room);
    }

    /// Tell of hero `hero` casting its ability `slot` at `at`.
    pub(crate) fn cast(&mut self, hero: RegimentHandle, slot: u8, at: FxVec2) {
        self.list.push(Event::Cast { hero, slot, at });
    }

    /// Tell of hero `hero`'s cast of ability `slot` refused, and why.
    pub(crate) fn cast_refused(
        &mut self,
        hero: RegimentHandle,
        slot: u8,
        why: crate::structures::Refusal,
    ) {
        self.list.push(Event::CastRefused { hero, slot, why });
    }

    /// Tell of a troop's own doing (see [`Event::Tricked`]).
    pub(crate) fn tricked(&mut self, regiment: RegimentHandle, trick: crate::tricks::Trick) {
        self.list.push(Event::Tricked { regiment, trick });
    }

    /// Tell of a fallen standard (see [`crate::standards`]).
    pub(crate) fn standard(&mut self, e: Event) {
        self.list.push(e);
    }

    /// Tell of a side's finished study (see [`Event::Researched`]).
    pub(crate) fn researched(&mut self, owner: crate::PlayerId, item: u8) {
        self.list.push(Event::Researched { owner, item });
    }

    /// Tell of a regiment giving itself up (see [`Event::Surrendered`]).
    pub(crate) fn surrendered(&mut self, e: Event) {
        self.list.push(e);
    }

    /// Tell of prisoners put to death (see [`Event::Executed`]).
    pub(crate) fn executed(&mut self, e: Event) {
        self.list.push(e);
    }

    /// Tell of the tile `(x, y)` cleared of `was` (burnt, if `burnt`).
    pub(crate) fn cleared(&mut self, x: i32, y: i32, was: Growth, burnt: bool) {
        self.list.push(Event::Cleared { x, y, was, burnt });
    }

    /// Tell of a creep camp cleared (see [`Event::CampCleared`]).
    pub(crate) fn camp_cleared(&mut self, camp: u16, by: Option<PlayerId>, at: FxVec2) {
        self.list.push(Event::CampCleared { camp, by, at });
    }

    /// Tell of an item picked up (see [`Event::ItemTaken`]).
    pub(crate) fn item_taken(
        &mut self,
        hero: RegimentHandle,
        owner: PlayerId,
        item: crate::items::ItemId,
        at: FxVec2,
    ) {
        self.list.push(Event::ItemTaken {
            hero,
            owner,
            item,
            at,
        });
    }

    /// Tell of something that befell a hamlet (see [`crate::hamlets`]).
    pub(crate) fn hamlet(&mut self, e: Event) {
        self.list.push(e);
    }

    /// Tell of the tile `(x, y)` catching fire.
    pub(crate) fn kindled(&mut self, x: i32, y: i32) {
        self.list.push(Event::Kindled { x, y });
    }

    /// Tell of lightning striking the tile `(x, y)`.
    pub(crate) fn lightning(&mut self, x: i32, y: i32, caught: bool) {
        self.list.push(Event::Lightning { x, y, caught });
    }

    /// Tell of the fords shutting in a flood, or opening again.
    pub(crate) fn flooded(&mut self, closed: bool) {
        self.list.push(Event::Flooded { closed });
    }

    /// Tell of the summer fords opening, or going deep again.
    pub(crate) fn shallows(&mut self, open: bool) {
        self.list.push(Event::Shallows { open });
    }

    /// Tell of the deep rivers' ice bearing troops, or breaking up.
    pub(crate) fn ice(&mut self, thick: bool) {
        self.list.push(Event::Ice { thick });
    }

    /// Tell of the ice broken at `at` by a heavy regiment.
    pub(crate) fn ice_broke(&mut self, at: (i32, i32)) {
        self.list.push(Event::IceBroke { at });
    }

    /// Tell of a flash flood coming, arriving or passing.
    pub(crate) fn flash(&mut self, stage: crate::rivers::Stage) {
        self.list.push(Event::FlashFlood { stage });
    }

    pub(crate) fn great_flood(&mut self, band: crate::rivers::Band) {
        self.list.push(Event::GreatFlood { band });
    }

    /// Tell of a spillway opened by an order (it opens this tick's list).
    pub(crate) fn spillway(&mut self, at: (i32, i32), band: crate::rivers::Band) {
        self.staged.push(Event::Spillway { at, band });
    }

    /// Tell of a beacon lit by an order (it opens this tick's list).
    pub(crate) fn beacon_lit(&mut self, beacon: u8, by: PlayerId, comes: u32) {
        self.staged.push(Event::BeaconLit { beacon, by, comes });
    }

    /// Tell of a war council's move called by an order (it opens this
    /// tick's list).
    pub(crate) fn council_called(&mut self, what: crate::council::Move, by: PlayerId, at: FxVec2) {
        self.staged.push(Event::CouncilCalled { what, by, at });
    }

    pub(crate) fn dam_burst(&mut self, at: (i32, i32), band: Option<crate::rivers::Band>) {
        self.list.push(Event::DamBurst { at, band });
    }

    pub(crate) fn dam_full(&mut self, player: PlayerId, at: (i32, i32)) {
        self.list.push(Event::DamFull { player, at });
    }

    pub(crate) fn dam_strained(&mut self, player: PlayerId, at: (i32, i32)) {
        self.list.push(Event::DamStrained { player, at });
    }

    /// Tell of `regiments` swept away by a flash flood this second.
    pub(crate) fn swept_away(&mut self, regiments: u16) {
        self.list.push(Event::SweptAway { regiments });
    }

    /// Tell of the regiments of `owners` (a bit each) struck by debris
    /// riding a river this tick.
    pub(crate) fn debris_struck(&mut self, owners: u8) {
        self.list.push(Event::DebrisStruck { owners });
    }

    /// Tell of debris jammed on bridges of `owners` (a bit each) this tick.
    pub(crate) fn bridge_jammed(&mut self, owners: u8) {
        self.list.push(Event::BridgeJammed { owners });
    }

    /// Tell of walled towns closed and breached at this tick's survey.
    pub(crate) fn towns(&mut self, changed: &[(PlayerId, bool)]) {
        (self.list).extend(
            changed
                .iter()
                .map(|&(player, walled)| Event::Town { player, walled }),
        );
    }

    /// Tell of a new season.
    pub(crate) fn season(&mut self, season: crate::sky::Season) {
        self.list.push(Event::Season { season });
    }

    /// Tell of the bells tolled, the blows struck on buildings, the walls'
    /// answers and the buildings brought down in the tick just played.
    pub(crate) fn fallen(
        &mut self,
        tolled: &[StructureHandle],
        struck: &[(StructureHandle, RegimentHandle)],
        twisted: &[Twisted],
        sprung: &[crate::traps::Sprung],
        fallen: &[StructureHandle],
        seized: &[StructureHandle],
    ) {
        self.list
            .extend(tolled.iter().map(|&structure| Event::Tolled { structure }));
        self.list.extend(
            struck
                .iter()
                .map(|&(structure, by)| Event::Struck { structure, by }),
        );
        self.list.extend(
            (twisted.iter()).map(|&(structure, twist, on)| Event::Twist {
                structure,
                twist,
                on,
            }),
        );
        self.list.extend(sprung.iter().map(|&s| Event::Sprung(s)));
        self.list
            .extend(fallen.iter().map(|&structure| Event::Fallen { structure }));
        self.list
            .extend((seized.iter()).map(|&structure| Event::GateSeized { structure }));
    }

    pub(crate) fn list(&self) -> &[Event] {
        &self.list
    }

    /// Forget the last tick's events (a tick with nothing played, such as
    /// one spent deploying, has none).
    pub(crate) fn clear(&mut self) {
        self.list.clear();
        self.list.append(&mut self.staged);
    }

    /// Note each regiment as it stands before the tick is played (after
    /// its commands, so regiments placed or removed by them aren't told).
    pub(crate) fn before(&mut self, regs: &Regiments) {
        for (i, b) in self.before.iter_mut().enumerate() {
            *b = Before {
                alive: regs.alive[i],
                generation: regs.generation[i],
                models: regs.models[i],
                morale: regs.morale_state[i],
                engaged: regs.engaged[i].is_some(),
            };
        }
    }

    /// Tell what the tick just played did. `consumed` are the workers used
    /// up by the buildings they started, `left` the shattered regiments
    /// that left the field: gone, but not killed.
    pub(crate) fn after(
        &mut self,
        regs: &Regiments,
        combat: &Combat,
        ambushes: &[Ambush],
        consumed: &[(RegimentHandle, StructureHandle)],
        left: &[RegimentHandle],
        surrendered: &[RegimentHandle],
    ) {
        let list = &mut self.list;
        list.extend(
            combat
                .loosed()
                .iter()
                .map(|&(volley, shooter, target)| Event::Loosed {
                    volley,
                    shooter,
                    target,
                }),
        );
        list.extend_from_slice(combat.landed());
        list.extend((combat.whiffs().iter()).map(|&(striker, aim)| Event::Whiff { striker, aim }));
        for (i, b) in self.before.iter().enumerate() {
            if !b.alive {
                continue;
            }
            let regiment = RegimentHandle {
                index: i as u32,
                generation: b.generation,
            };
            // Gone: wiped out, or used up.
            let still = regs.alive[i] && regs.generation[i] == b.generation;
            if !still
                && (consumed.iter().any(|&(w, _)| w == regiment)
                    || left.contains(&regiment)
                    || surrendered.contains(&regiment))
            {
                continue;
            }
            let models = if still { regs.models[i] } else { 0 };
            if models < b.models {
                list.push(Event::Losses {
                    regiment,
                    lost: b.models - models,
                });
            }
            if !still {
                continue;
            }
            if regs.morale_state[i] != b.morale {
                list.push(Event::Morale {
                    regiment,
                    from: b.morale,
                    to: regs.morale_state[i],
                });
            }
            // (Not with a foe cut down later in the same tick: its lock
            // goes next tick.)
            if let Some(foe) = regs.engaged[i]
                && !b.engaged
                && regs.resolve(foe).is_some()
            {
                list.push(Event::Contact { regiment, foe });
            }
        }
        list.extend(ambushes.iter().copied().map(Event::Ambush));
        list.extend(
            consumed
                .iter()
                .map(|&(worker, structure)| Event::Consumed { worker, structure }),
        );
    }
}
