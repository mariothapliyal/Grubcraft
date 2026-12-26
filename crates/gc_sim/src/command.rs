//! The orders a player can give, and how they are written down.

use gc_fixed::{Angle, Fx, FxVec2};

use crate::{
    BuildingId, Formation, PlayerId, PowerTarget, RegimentHandle, StructureHandle, TradePost,
    UnitId, UnitStats, abilities, drawn, gates, items, orders, research, steering,
};

/// A player's order. The only way anything outside the sim changes the sim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Debug/sandbox: create a full-strength regiment. Real production comes with M3.
    SpawnRegiment {
        unit: UnitId,
        position: FxVec2,
        facing: Angle,
    },
    /// Put hero `unit` on the field at `level` (1 to
    /// [`crate::heroes::MAX_LEVEL`]), with the experience that level took: a
    /// Field Battle's army raises its heroes so (docs/43-heroes.md, H3),
    /// and the sandbox can. Refused without the hero table
    /// ([`crate::World::field_roster`], or Conquest's), for a unit that isn't a
    /// hero, or if the player has that hero already or as many as anyone
    /// may ([`crate::heroes::MAX_HEROES`]). Like [`Command::SpawnRegiment`], set
    /// down on standable ground, inside the player's zone while deploying.
    SpawnHero {
        unit: UnitId,
        position: FxVec2,
        facing: Angle,
        level: u8,
    },
    /// Put a regiment on the field as it stood in an earlier battle
    /// ("Restage this battle", docs/47-the-reach-lives.md, stage 5): like
    /// [`Command::SpawnRegiment`], but with only `models` soldiers (each at
    /// full hit points, at most full strength), `files` to a rank and at
    /// veteran `rank` (0 to 3), fighting with what its side had studied
    /// (`lore`). With `level` above 0 it is a hero raised as
    /// by [`Command::SpawnHero`] instead, carrying `items` (the hero item
    /// ids, see [`items`]). Setup, not a player's order.
    SpawnCopy {
        unit: UnitId,
        position: FxVec2,
        facing: Angle,
        files: u16,
        models: u16,
        rank: u8,
        lore: research::Lore,
        level: u8,
        items: [Option<items::ItemId>; items::SLOTS],
    },
    /// March the block's centre to `target`. Group orders are expanded into
    /// one of these per regiment by [`crate::formation::group_move`]. While the
    /// armies deploy, the regiment is put straight down there instead, if
    /// that is inside its owner's zone (see [`crate::deploy`]).
    MoveTo {
        regiment: RegimentHandle,
        target: FxVec2,
        /// Facing on arrival; `None` keeps the direction of travel.
        facing: Option<Angle>,
        /// New frontage in soldiers; 0 keeps the current one.
        files: u16,
        /// Tiles per second; zero means the regiment's own speed.
        pace: Fx,
        /// The brigade it marches in (see [`crate::brigades`]): the moves one
        /// player gives with the same number keep together on the way.
        /// 0 for none.
        brigade: u16,
    },
    /// Close with an enemy regiment and fight it (melee), or move into range
    /// and shoot it (ranged). The target must be one the player's side can
    /// see (see [`crate::vision`]).
    Attack {
        regiment: RegimentHandle,
        target: RegimentHandle,
    },
    /// Attack-move: march to `target` as [`Command::MoveTo`], but stop to
    /// fight any enemy regiment met on the way, then march on (see
    /// [`orders`]). While the armies deploy, a plain placement.
    AttackMove {
        regiment: RegimentHandle,
        target: FxVec2,
        facing: Option<Angle>,
        files: u16,
        pace: Fx,
        brigade: u16,
    },
    /// A Shift-queued order: carry out `step` once everything the regiment
    /// was ordered before is done, or at once if it has nothing to do.
    /// Refused when its queue is full ([`orders::QUEUE_LEN`]), and while
    /// the armies deploy.
    Then {
        regiment: RegimentHandle,
        step: orders::Step,
    },
    /// Sandbox: take a regiment off the field (any player's).
    RemoveRegiment { regiment: RegimentHandle },
    /// Sandbox: change a regiment type's stats mid-match. Regiments already
    /// on the field take the new speed, turn rate and fighting stats at once;
    /// their soldiers keep the hit points they have.
    TuneUnit { unit: UnitId, stats: UnitStats },
    /// Change how closely a regiment's soldiers stand (see [`Formation`]).
    /// Only shielded regiments can form a shield wall; regiments locked in
    /// melee or running can't re-form.
    SetFormation {
        regiment: RegimentHandle,
        formation: Formation,
    },
    /// Pull a regiment out of its fight in good order: it backs away
    /// [`crate::combat::FALL_BACK_TILES`] straight back from its foe (or from where
    /// it faces, if it isn't fighting) at half pace, still facing the
    /// enemy. Its foes get one parting blow and don't follow; an enemy that
    /// reaches its flank or rear catches it (docs/05-combat.md).
    FallBack { regiment: RegimentHandle },
    /// Set spears or pikes against a charge, or lift them (`on` false): a
    /// braced regiment stands, and a charge into its front runs onto the
    /// points (docs/05-combat.md). Only regiments with long weapons, out of
    /// melee, can brace; any move or attack order lifts it.
    Brace { regiment: RegimentHandle, on: bool },
    /// Stand fast, or stop (`on` false): a held regiment halts where it
    /// stands, fights only what reaches it, never presses after a foe or
    /// steps aside for friends, and gives ground at
    /// [`crate::regiments::HOLD_DRIVEN_PERCENT`] of the pace (docs/05-combat.md,
    /// "Hold"). Any regiment not routing, in a fight too; any move,
    /// attack, fall back or run lifts it.
    Hold { regiment: RegimentHandle, on: bool },
    /// Keep away from melee, or stop (`on` false): a skirmishing regiment
    /// that shoots steps back [`crate::combat::SKIRMISH_STEP`] whenever an enemy
    /// melee regiment comes within [`crate::combat::SKIRMISH_GAP`], and turns to
    /// shoot again. Only regiments that shoot; it lasts until lifted.
    Skirmish { regiment: RegimentHandle, on: bool },
    /// Run: the regiment's march or attack goes at
    /// [`crate::regiments::RUN_PERCENT`] of its pace for up to
    /// [`crate::regiments::RUN_TICKS`], until it arrives or meets a foe; then it
    /// is winded for [`crate::regiments::WINDED_TICKS`] (slower, weaker blows, no
    /// second run). Refused for a regiment with nowhere to go, fighting,
    /// falling back, routing, winded or in a shield wall.
    Run { regiment: RegimentHandle },
    /// Light a regiment's torches, or put them out (`lit` false). They burn
    /// only in the dark ([`crate::Air::dark`]): a lit regiment is never hidden,
    /// and lights the ground round it, so it sees further and is seen and
    /// shot from much further (see [`crate::vision`]). Any of the issuer's
    /// regiments, at any time, deploying too.
    Torches { regiment: RegimentHandle, lit: bool },
    /// Set the woods beside a regiment alight: the burnable tile (scrub,
    /// woods or thicket, or debris jammed against a bridge) nearest its
    /// centre within a tile of its block catches, and the fire spreads
    /// with the wind (see [`crate::fire`]; a jam burns down where it lies and the
    /// deck above with it, docs/39-water-engine.md, "Burning it"). The
    /// issuer's own regiment, not fighting or routed; refused when nothing
    /// is in reach or the ground is too wet to catch. Not while deploying.
    Burn { regiment: RegimentHandle },
    /// Field Battle: give the issuing player a deployment zone. The first
    /// one starts the deployment phase (see [`crate::deploy`]); more are accepted
    /// until the battle begins, one per player.
    DeployZone { center: FxVec2, radius: Fx },
    /// During deployment: you are done placing. The battle starts when
    /// every player with a zone is, or when time runs out.
    Ready,
    /// Conquest setup and sandbox: put up a finished building of the
    /// issuing player's with its north-west tile at `tile`, turned `turn`
    /// quarter turns clockwise (see [`crate::structures`]). Refused where it
    /// doesn't fit, or for a turn of [`crate::structures::TURNS`] or more.
    SpawnStructure {
        building: BuildingId,
        tile: (i16, i16),
        turn: u8,
    },
    /// Close with an enemy building and knock it down. In fog of war, only
    /// one the issuer's side has seen.
    AttackStructure {
        regiment: RegimentHandle,
        structure: StructureHandle,
    },
    /// Conquest: a worker regiment gathers at node `node` (a Grub seep or
    /// Marrow vein, see [`crate::economy`]) and carries each load home, until
    /// given another order.
    Gather { regiment: RegimentHandle, node: u16 },
    /// Conquest: a caravan (a unit that trades) shuttles between its
    /// owner's nearest main building and a trade post, banking each
    /// delivery as Grub, until given another order (see [`crate::economy`]).
    /// Refused for any other unit, and for a post that is none for its
    /// owner: not a Waystation of theirs or an ally's main building, or
    /// not there.
    Trade {
        regiment: RegimentHandle,
        post: TradePost,
    },
    /// Conquest: a worker lays the foundation of a building of type
    /// `building` with its north-west tile at `tile`, turned `turn` quarter
    /// turns clockwise, pays for it, and builds it (see [`crate::structures`]).
    /// Refused where it doesn't fit, before its owner's tier allows it,
    /// when they can't pay, or for a turn of [`crate::structures::TURNS`] or more.
    Build {
        regiment: RegimentHandle,
        building: BuildingId,
        tile: (i16, i16),
        turn: u8,
    },
    /// Conquest: a worker clears what grows on the `size.0` × `size.1`
    /// tiles from `tile` (north-west corner), at most
    /// [`crate::clearing::MAX_CLEAR_SIDE`] a side: scrub, woods and thicket (see
    /// [`crate::clearing`]). Refused for an area with nothing to clear.
    Clear {
        regiment: RegimentHandle,
        tile: (i16, i16),
        size: (u8, u8),
    },
    /// Conquest: [`Command::Clear`], felling the woods and thicket beside
    /// a river into it ([`crate::clearing::Work::Fell`]). Only for workers whose
    /// faction fells ([`crate::clearing::ClearStyle::fells`]).
    Fell {
        regiment: RegimentHandle,
        tile: (i16, i16),
        size: (u8, u8),
    },
    /// Conquest: a worker walks to the bank of river tile `tile` and tips
    /// a raft in ([`crate::clearing::Work::Dump`], docs/39 section 3), paying
    /// [`crate::rivers::debris::RAFT_GRUB`] when it goes in. Refused for a tile
    /// that isn't running river, a player who can't pay, or one with
    /// [`crate::rivers::debris::SHARE`] pieces on the water already.
    Dump {
        regiment: RegimentHandle,
        tile: (i16, i16),
    },
    /// Conquest: a worker helps build one of its owner's buildings, or
    /// mends it once it is up.
    Construct {
        regiment: RegimentHandle,
        structure: StructureHandle,
    },
    /// Conquest: a building begins study `item` of the match's research
    /// (see [`research`]), paid for now.
    Research {
        structure: StructureHandle,
        item: u8,
    },
    /// Conquest: call off a building still going up, its tier upgrade or
    /// its study, for most of what it cost.
    CallOff { structure: StructureHandle },
    /// Conquest: a building queues a regiment of type `unit` (see
    /// [`crate::production`]), paid for now.
    Train {
        structure: StructureHandle,
        unit: UnitId,
    },
    /// Conquest: take the last regiment off a building's queue, for all it
    /// cost.
    Untrain { structure: StructureHandle },
    /// Conquest: a main building starts its tier upgrade.
    Upgrade { structure: StructureHandle },
    /// Conquest: where what a building trains marches to.
    Rally {
        structure: StructureHandle,
        at: FxVec2,
    },
    /// Sandbox: take a building off the field (any player's).
    RemoveStructure { structure: StructureHandle },
    /// Hand the issuing player's army to an ally, who then gives its
    /// orders (moving, attacking, formations); `to` the issuer itself takes
    /// it back (see [`crate::Stances::commander`]). Refused for an enemy.
    HandOver { to: PlayerId },
    /// The issuing party surrenders: once everyone left in the match who
    /// hasn't is on one side, that side wins ([`crate::Win::Surrender`], see
    /// [`crate::verdict`]). A network match's host gives it for each player of a
    /// team whose surrender vote passed, so it is not a player order.
    /// Refused while the armies deploy and once the match is decided.
    Concede,
    /// Conquest: use faction power `power` (an index into
    /// [`crate::ConquestSetup::powers`]) on `target`, paid from the issuer's
    /// faction meter (see [`crate::powers`]). Refused before their tier allows it,
    /// while it cools down, or when they can't pay.
    UsePower { power: u8, target: PowerTarget },
    /// Conquest: hero `regiment` casts its ability `ability` (0 its basic
    /// one, 1 its ultimate) at `target` (see [`abilities`]). Refused before
    /// its level opens it, while it cools down, while the hero is stunned
    /// or cocooned, and for a target its side can't see. Out of reach, the
    /// hero walks into reach and casts there; another order calls it off.
    Cast {
        regiment: RegimentHandle,
        ability: u8,
        target: abilities::CastTarget,
    },
    /// Conquest: the issuer's regiment cocoons where it stands and comes
    /// out as `into`, one of its unit type's evolutions (see [`crate::evolve`]).
    /// Refused unless they are at its tier, have a finished building that
    /// unlocks it, supply room and the price, and the regiment is out of
    /// melee, not routing, off the walls and not in a cocoon already.
    Evolve {
        regiment: RegimentHandle,
        into: UnitId,
    },
    /// Conquest: the issuer ransoms the oldest lot (at most a full
    /// regiment) of their soldiers of `unit` that player `from` holds
    /// prisoner, paying `from` what reinforcing them would cost; it comes
    /// out at the issuer's main building (see [`crate::prisoners`]). Refused
    /// unless `from` is hostile and holds some, and the issuer has a
    /// finished main building, the supply and the price.
    Ransom { from: PlayerId, unit: UnitId },
    /// Conquest: the issuer takes the oldest lot (at most a full regiment)
    /// of player `from`'s soldiers of `unit` that they hold prisoner into
    /// their own army, for half what reinforcing them would cost. It
    /// stands up at its stockade's door, keeping its rank, at half its
    /// morale, and is never reinforced or evolved (see [`crate::prisoners`]).
    /// Refused unless the issuer holds some and has the supply and the
    /// price.
    Recruit { from: PlayerId, unit: UnitId },
    /// First person (docs/46, stage B): steer hero `regiment` by hand. Its
    /// legs go along `move_heading` at `gait`'s pace while its body turns
    /// to `face`; a steer lapses to a stop after a short while unless it is
    /// sent again. `seq` is the client's sequence number (wraps), kept for
    /// its prediction. Refused unless `regiment` is a hero the issuer
    /// commands (see [`steering`]).
    Steer {
        regiment: RegimentHandle,
        move_heading: Angle,
        face: Angle,
        gait: steering::Gait,
        seq: u8,
    },
    /// First person: steered hero `regiment` swings at `aim` (a light or a
    /// heavy blow, see [`steering`]). Refused unless it is steered, in
    /// contact with a foe and not breaking out.
    Strike {
        regiment: RegimentHandle,
        aim: Angle,
        power: steering::Power,
    },
    /// First person: steered hero `regiment` raises (`up`) or lowers its
    /// guard (see [`steering`]).
    Guard { regiment: RegimentHandle, up: bool },
    /// Conquest: the issuer puts to death every prisoner they hold at
    /// their building `stockade`. Their owners can never ransom them, and
    /// from then on those owners' regiments never give themselves up to
    /// the issuer (see [`crate::prisoners`]). Refused unless the issuer holds
    /// some there.
    Execute { stockade: StructureHandle },
    /// Conquest: the issuer's worker or caravan `trader`, within
    /// [`crate::hamlets::TRADE_TILES`] of hamlet `hamlet`, trades one lot there:
    /// 100 Grub for Marrow (`buy`), or Marrow for 100 Grub (see
    /// [`crate::hamlets`]). Refused unless the hamlet is known, standing, not
    /// Hostile and not held against the issuer, and they can pay.
    Barter {
        trader: RegimentHandle,
        hamlet: u8,
        buy: bool,
    },
    /// Conquest: the issuer gives hamlet `hamlet` `lots` of 100 Grub, for
    /// its liking (see [`crate::relations`]). Refused unless they have met it and
    /// it stands.
    Gift { hamlet: u8, lots: u8 },
    /// Conquest: the issuer hires a mercenary of kind `kind` (a
    /// [`crate::hamlets::Hire`]) at hamlet `hamlet`, with one of their regiments
    /// within [`crate::hamlets::TRADE_TILES`] of it. Refused unless the hamlet is
    /// known, standing, Neutral or better and not held against them, has
    /// one left in its pool, and the issuer has the supply and can pay the
    /// fee and the first minute's upkeep.
    Hire { hamlet: u8, kind: u8 },
    /// Conquest: the issuer's mercenary `regiment` leaves their service.
    /// Refused while it fights.
    Dismiss { regiment: RegimentHandle },
    /// Conquest: the issuer buys a rumour at hamlet `hamlet`, with one of
    /// their regiments there: sight round `at` for a while (see
    /// [`crate::hamlets`]).
    Rumour { hamlet: u8, at: FxVec2 },
    /// Conquest: the issuer's hero `hero`, within
    /// [`crate::hamlets::TRADE_TILES`] of hamlet `hamlet`, buys the item in slot
    /// `slot` of its shop.
    BuyItem {
        hero: RegimentHandle,
        hamlet: u8,
        slot: u8,
    },
    /// Conquest: the issuer robs the lost caravan at frontier site `site`,
    /// with one of their regiments within [`crate::hamlets::TRADE_TILES`] of it
    /// (see [`crate::sites`]).
    Rob { site: u8 },
    /// Conquest: the issuer keeps the grain a hamlet asked them for, lying
    /// at the camp they cleared (see [`crate::pleas`]).
    KeepGrain,
    /// Conquest: the issuer hires mercenary company `company`, with one of
    /// their regiments near it (see [`crate::companies`]).
    HireCompany { company: u8 },
    /// Conquest: the issuer lets company `company`, which serves them, go
    /// once it is out of a fight.
    DismissCompany { company: u8 },
    /// Conquest: the issuer offers company `company` more than its employer
    /// pays, with one of their regiments near it (see [`crate::companies`]).
    Outbid { company: u8 },
    /// Conquest: one of the issuer's towers shoots enemy regiment `target`
    /// first whenever it is in range, until it falls; `None` lets the tower
    /// choose again (see [`crate::towers`]). The target must be one the issuer's
    /// side can see.
    FocusTower {
        structure: StructureHandle,
        target: Option<RegimentHandle>,
    },
    /// Conquest: open or close the spillway of the issuer's dam that
    /// `structure` (any tile of it) belongs to (see [`crate::rivers::dams`]):
    /// opening sends a flood down the river below. In a Siege, a dam with
    /// a holding by it is worked by that holding's holder instead.
    Spillway {
        structure: StructureHandle,
        open: bool,
    },
    /// Conquest: everyone the issuer has on the wall `structure` is a piece
    /// of falls back to the next wall or the keep, and the gate is shut
    /// behind them (see [`crate::manning::withdraw`]).
    LeaveWall { structure: StructureHandle },
    /// Siege: light beacon `beacon` (see [`crate::siege_beats`]), while a
    /// defender holds it; its relief army comes to the issuer.
    LightBeacon { beacon: u8 },
    /// Siege: the issuer calls move `what` of the war council at `at`, paid
    /// from the war chest (see [`crate::council::Move`]; `at` is not looked at for
    /// a move that isn't aimed).
    Council { what: u8, at: FxVec2 },
    /// Conquest: set one of the issuer's gates Auto, Locked or Open (see
    /// [`gates`]). Takes effect once it is built.
    SetGate {
        structure: StructureHandle,
        mode: gates::GateMode,
    },
    /// Conquest: one of the issuer's workers draws a wall of type
    /// `building` from tile `from` to tile `to`, pays for it and builds it
    /// tile by tile (see [`crate::walls`]). A wall grown along veins (the
    /// Brood's) takes no worker: `regiment` is `None` for it.
    BuildWall {
        regiment: Option<RegimentHandle>,
        building: BuildingId,
        from: (i16, i16),
        to: (i16, i16),
    },
    /// Conquest: one of the issuer's workers draws a wall or bridge of type
    /// `building` along `path`, a bridge `width` tiles across (see
    /// [`drawn`]), pays for it and builds it tile by tile, as
    /// [`Command::BuildWall`] does for a straight line. A wall grown along
    /// veins takes no worker: `regiment` is `None` for it.
    DrawLine {
        regiment: Option<RegimentHandle>,
        building: BuildingId,
        path: drawn::DrawnPath,
        width: u8,
    },
    /// Conquest: plan a wall of type `building` along `path` as a
    /// blueprint (see [`crate::blueprints`]), as [`Command::PlanWall`] does for a
    /// straight line.
    PlanLine {
        building: BuildingId,
        path: drawn::DrawnPath,
    },
    /// Conquest: raise the stretch of the issuer's wall joined to tile
    /// `structure` a level, paying for every tile now (see
    /// [`Conquest::wall_level`](crate::conquest::Conquest)). A drawn wall's tiles go
    /// up as builders work them, and the worker `regiment`, if named, goes
    /// and works along; a grown wall's grow on their own (`regiment` is
    /// `None` for it).
    RaiseWall {
        structure: StructureHandle,
        regiment: Option<RegimentHandle>,
    },
    /// Conquest: plan a wall of type `building` from tile `from` to tile
    /// `to` as a blueprint, paid for and laid tile by tile as workers set to
    /// the plans reach it (see [`crate::blueprints`]).
    PlanWall {
        building: BuildingId,
        from: (i16, i16),
        to: (i16, i16),
    },
    /// Conquest: drop the issuer's planned tiles on the line from tile
    /// `from` to tile `to`.
    DropPlan { from: (i16, i16), to: (i16, i16) },
    /// Conquest: one of the issuer's workers works the issuer's plans (see
    /// [`crate::blueprints`]) until given another order.
    WorkPlan { regiment: RegimentHandle },
    /// Conquest: a regiment of foot or archers mans the issuer's wall of
    /// level 2 or 3 at tile `structure`: it climbs at the nearest stair and
    /// holds the walkway until given another order (see [`crate::manning`]).
    ManWall {
        regiment: RegimentHandle,
        structure: StructureHandle,
    },
    /// Conquest: a regiment of foot or archers climbs an enemy's wall of
    /// level 2 or 3 at tile `structure` on ladders: it fights whoever
    /// holds that tile from the ladder head, then takes the wall (see
    /// [`crate::manning`]).
    Climb {
        regiment: RegimentHandle,
        structure: StructureHandle,
    },
    /// Conquest: a regiment of spearmen or archers halts and hammers a
    /// free line of stakes of type `building` across its front (see
    /// [`crate::fieldworks`]).
    PlantStakes {
        regiment: RegimentHandle,
        building: BuildingId,
    },
}

impl Command {
    /// The command that gives regiment `h` the order `step`: queued after
    /// its others (`queued`, as with Shift held), or in their place.
    pub fn of_step(regiment: RegimentHandle, step: orders::Step, queued: bool) -> Command {
        if queued {
            return Command::Then { regiment, step };
        }
        match step {
            orders::Step::Move {
                target,
                facing,
                files,
                pace,
                hunt: false,
                brigade,
            } => Command::MoveTo {
                regiment,
                target,
                facing,
                files,
                pace,
                brigade,
            },
            orders::Step::Move {
                target,
                facing,
                files,
                pace,
                hunt: true,
                brigade,
            } => Command::AttackMove {
                regiment,
                target,
                facing,
                files,
                pace,
                brigade,
            },
            orders::Step::Attack { target } => Command::Attack { regiment, target },
        }
    }

    /// Whether this is one of a player's own orders to their regiments (or
    /// Ready), rather than setup (zones, raising armies) or the sandbox's
    /// tools (removing, tuning). In a network match only the host may send
    /// the rest. No `_` arm: a new kind of command must be decided here.
    /// The regiment a work order (siege, gathering, building, the walls)
    /// sets to work, in place of its queued orders and any attack-move.
    pub fn sets_to_work(&self) -> Option<RegimentHandle> {
        match *self {
            Command::AttackStructure { regiment, .. }
            | Command::Gather { regiment, .. }
            | Command::Trade { regiment, .. }
            | Command::Build { regiment, .. }
            | Command::Clear { regiment, .. }
            | Command::Fell { regiment, .. }
            | Command::Dump { regiment, .. }
            | Command::Construct { regiment, .. }
            | Command::WorkPlan { regiment, .. }
            | Command::ManWall { regiment, .. }
            | Command::Climb { regiment, .. }
            | Command::PlantStakes { regiment, .. } => Some(regiment),
            Command::BuildWall { regiment, .. } | Command::RaiseWall { regiment, .. } => regiment,
            _ => None,
        }
    }

    /// The regiment a move, attack or work order sends elsewhere: a hero's
    /// waiting cast (see [`abilities`]) is called off by it.
    pub fn redirects(&self) -> Option<RegimentHandle> {
        match *self {
            Command::MoveTo { regiment, .. }
            | Command::AttackMove { regiment, .. }
            | Command::Attack { regiment, .. }
            | Command::FallBack { regiment }
            | Command::Hold { regiment, on: true } => Some(regiment),
            _ => self.sets_to_work(),
        }
    }

    /// The regiment an ordinary order from its player sends elsewhere or
    /// changes the stance of: a hero steered by hand is let go by it
    /// ([`crate::World::release_steering`]), as another order calls off a cast.
    /// Not `Cast`, `Steer`, `Strike` or `Guard`, which are the hero's own.
    pub fn releases_steering(&self) -> Option<RegimentHandle> {
        match *self {
            Command::Then { regiment, .. }
            | Command::FallBack { regiment }
            | Command::Brace { regiment, .. }
            | Command::Hold { regiment, .. }
            | Command::Skirmish { regiment, .. }
            | Command::Run { regiment } => Some(regiment),
            _ => self.redirects(),
        }
    }

    pub fn is_player_order(&self) -> bool {
        match self {
            Command::MoveTo { .. }
            | Command::Attack { .. }
            | Command::AttackMove { .. }
            | Command::Then { .. }
            | Command::SetFormation { .. }
            | Command::Ready
            | Command::FallBack { .. }
            | Command::Brace { .. }
            | Command::Hold { .. }
            | Command::Skirmish { .. }
            | Command::Run { .. }
            | Command::Torches { .. }
            | Command::Burn { .. }
            | Command::AttackStructure { .. }
            | Command::Gather { .. }
            | Command::Trade { .. }
            | Command::Build { .. }
            | Command::Clear { .. }
            | Command::Fell { .. }
            | Command::Dump { .. }
            | Command::Construct { .. }
            | Command::CallOff { .. }
            | Command::Train { .. }
            | Command::Untrain { .. }
            | Command::Upgrade { .. }
            | Command::Research { .. }
            | Command::UsePower { .. }
            | Command::Cast { .. }
            | Command::Evolve { .. }
            | Command::Ransom { .. }
            | Command::Recruit { .. }
            | Command::Steer { .. }
            | Command::Strike { .. }
            | Command::Guard { .. }
            | Command::Execute { .. }
            | Command::Barter { .. }
            | Command::Gift { .. }
            | Command::Hire { .. }
            | Command::Dismiss { .. }
            | Command::Rumour { .. }
            | Command::BuyItem { .. }
            | Command::Rob { .. }
            | Command::KeepGrain
            | Command::HireCompany { .. }
            | Command::DismissCompany { .. }
            | Command::Outbid { .. }
            | Command::FocusTower { .. }
            | Command::SetGate { .. }
            | Command::Spillway { .. }
            | Command::LightBeacon { .. }
            | Command::Council { .. }
            | Command::BuildWall { .. }
            | Command::DrawLine { .. }
            | Command::PlanLine { .. }
            | Command::RaiseWall { .. }
            | Command::PlanWall { .. }
            | Command::DropPlan { .. }
            | Command::WorkPlan { .. }
            | Command::ManWall { .. }
            | Command::LeaveWall { .. }
            | Command::Climb { .. }
            | Command::PlantStakes { .. }
            | Command::Rally { .. }
            | Command::HandOver { .. } => true,
            Command::SpawnRegiment { .. }
            | Command::SpawnHero { .. }
            | Command::SpawnCopy { .. }
            | Command::RemoveRegiment { .. }
            | Command::TuneUnit { .. }
            | Command::DeployZone { .. }
            | Command::SpawnStructure { .. }
            | Command::RemoveStructure { .. }
            | Command::Concede => false,
        }
    }
}

/// A command tagged with who issued it. Turn bundles carry these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerCommand {
    pub player: PlayerId,
    pub command: Command,
}
