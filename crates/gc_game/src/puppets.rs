//! Soldier puppets: the presentation layer that turns each regiment block from
//! the simulation into individual soldiers (docs/10-architecture.md, "The
//! two-tier simulation").
//!
//! Every soldier steers toward its formation slot with a little lag and its
//! own pace, so blocks ripple and jostle instead of sliding rigidly. Soldiers
//! speed up and slow down rather than snapping to full pace, the front rank
//! sets off before the rear, a halting block overshoots a touch and settles,
//! and a regiment at rest sways and looks about. In melee each front-rank
//! soldier pairs off with the nearest enemy across the line and the two trade
//! blows (docs/09-art-and-audio.md, "Animation"). Each blow is parried,
//! blocked, staggers its man or crushes through his guard: as the
//! simulation's own blow by that man came out, when it told one, else with
//! the odds the simulation uses; a heavier charge knocks men off their feet;
//! and the man the simulation's blow killed falls to his killer's blow, the
//! two playing a matched kill when their models have one made for them. When the
//! simulation calls out champions before a battle, one man steps out of each
//! champion's regiment, runs to the spot between the lines and plays out
//! the duel the simulation rolled, blow by blow. None of this feeds back
//! into the simulation, so it may use floats and frame time.

mod dry;
mod fallen;
mod kills;
mod men;

use gc_sim::formation::MAX_MODELS;
use gc_sim::{General, PlayerId, RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use crate::motion::Motion;

pub use dry::Footing;
use dry::{Way, keep_dry, onto_ground, way_to};
use fallen::Fallen;
pub use fallen::{Hit, Impact, Lodged};
use kills::{Act, Duel, Killing, fall_glance, flinch, kill_swing, stoop};
pub use kills::{KillTiming, Kills};
use men::{Bend, SlotConst, slot_offset, stance_at, wall_stand};
pub use men::{Block, Fighter, Head, Move, Soldier, Stance, Stand, WallSlot};

const SLOTS: usize = MAX_MODELS as usize;
/// How far a soldier may stand from its exact slot, in tiles, so ranks don't
/// look ruled with a straight edge.
const SLOT_JITTER: f32 = 0.07;
/// Soldiers jog faster than the regiment marches so they can catch up.
const CATCH_UP: f32 = 1.35;
/// Extra speed per tile of distance from the slot, so stragglers close gaps.
const PULL_PER_TILE: f32 = 1.5;
/// A block this far from where it was a frame ago, over what it can walk in
/// that time, was set down there (Phase Shift): its men go with it. Past the
/// longest dash.
pub(crate) const SET_DOWN: f32 = 11.0;
/// Below this distance a soldier is standing in its slot.
const SETTLED: f32 = 0.03;
/// Turn speed for a soldier's facing, radians per second.
const TURN_RATE: f32 = 6.0;
/// How far a soldier in a fighting front rank lunges forward, in tiles, and
/// how many lunges a second.
const LUNGE: f32 = 0.18;
const LUNGE_RATE: f32 = 1.6;
/// How quickly a front-rank soldier gains or sheds speed, in tiles per second
/// squared; each rank further back is slower to react, so a block stretches a
/// little as it sets off and bunches as it halts.
const ACCEL: f32 = 10.0;
const ACCEL_FALLOFF_PER_RANK: f32 = 0.3;
/// Near his slot a soldier is pulled in like a spring that is a little short
/// of fully damped (natural frequency in radians per second, and damping
/// ratio), which gives the small overshoot and settle.
const SPRING: f32 = 4.0;
const DAMPING: f32 = 0.75;
/// How much of the block's own pace a soldier matches outright; the rest he
/// makes up by trailing his slot slightly, which softens the halt.
const LEAD: f32 = 0.6;
/// At rest: side-to-side sway in tiles, and how far a soldier glances aside,
/// in radians.
const SWAY: f32 = 0.025;
const GLANCE: f32 = 0.22;
/// How long, and from how far, men turn their heads to a comrade falling
/// beside them (seconds, tiles; fading out over the last half tile), how
/// long the turn takes to come and to go, the most a man is slow to react,
/// and how far down they look at him (radians).
const FALL_GLANCE_SECONDS: f32 = 1.2;
const FALL_GLANCE_LATE: f32 = 0.25;
/// How fast a man's look follows where he means to look (per second), so
/// it never snaps.
const GLANCE_EASE: f32 = 10.0;
/// Paired soldiers close to this gap, in tiles: the usual one, a spear's
/// length, big bodies (cavalry, monsters and great blades) and small ones
/// (swarms) that get right on top of their man. A pair stands apart by the
/// mean of its two men's gaps, each body taking its own half.
const DUEL_GAP: f32 = 0.85;
/// A dueling soldier strays no further than his leash from his own slot:
/// this much, plus up to the extra for the bolder men, so the meeting line
/// breaks up into a ragged band.
const DUEL_LEASH: f32 = 0.6;
const LEASH_BOLD: f32 = 0.6;
/// In melee the ranks behind the fighting ones close up by this fraction
/// of their spacing, pressing in behind the men in front.
const PRESS: f32 = 0.25;
/// Men waiting their turn behind the fighting ranks shift their weight this
/// much more than men at rest, and about half of them shout now and then:
/// for this long, in seconds, once in this many.
const RESTLESS: f32 = 2.0;
const SHOUT_SECONDS: f32 = 1.2;
const SHOUT_EVERY: f32 = 7.0;
/// The step in and back as a pair trades blows, in tiles, and its rate.
const DUEL_STEP: f32 = 0.16;
/// A swing takes this long, in seconds, and its blow lands this far into it.
pub(crate) const SWING_SECONDS: f32 = 0.7;
pub(crate) const BLOW_AT: f32 = gc_assets::anim::BLOW_AT;
const STAGGER_SECONDS: f32 = 0.6;
/// The dent is full while this many ticks of the plough are left, then
/// springs back as the line holds again.
pub const DENT_EASE_TICKS: f32 = 10.0;
/// How finely a soldier off firm ground looks for it on the way in to the
/// middle of his block, in tiles.
const GROUND_STEP: f32 = 0.25;
/// The points kept of where each regiment came, a tile apart: enough to lead
/// a man [`LEFT_BEHIND`] round a bend.
const TRAIL: usize = 16;
/// A man this far from his place, in tiles, takes the straight way to it
/// whatever lies between.
const LEFT_BEHIND: f32 = 12.0;
/// One this far from it hurries, whatever his rank, so it doesn't come to
/// that.
const STRAGGLING: f32 = 3.0;
/// A regiment not updated for this long, in seconds, is gone.
const STALE: f32 = 0.5;
/// How long a blow the simulation told waits for the striker's next swing
/// to land on the man it struck, in seconds: a little over a round. The sim
/// strikes a little more often than men swing on screen, so a swing plays
/// the latest blow, or a wound if one of two drew blood.
const TOLD_KEEP: f32 = 1.5;
/// No partner.
const NONE: u32 = u32::MAX;
/// Intrusive spatial hash for melee pairing (`Puppets::pair`).
const PAIR_BUCKET_BITS: u32 = 12;
const PAIR_BUCKETS: usize = 1 << PAIR_BUCKET_BITS;
/// [`Puppets::general`] of a regiment without one.
const NO_GENERAL: u8 = u8::MAX;

/// A general's speech (see [`Puppets::generals`]): he holds his weapon up
/// this long, and his men cheer in turn, each for [`CHEER_TURN`] seconds,
/// starting up to [`CHEER_SPREAD`] seconds after he begins.
const SPEECH_SHOW: f32 = 4.0;
const CHEER_TURN: f32 = 1.6;
const CHEER_SPREAD: f32 = 2.4;
/// The share of men near him who cheer.
const CHEERING: f32 = 0.7;
/// When a general falls, the men of his side near him flinch as one, a
/// moment after.
const FLINCH_AFTER: f32 = 0.3;

/// What the generals mean to one block this frame (see
/// [`Puppets::heeding`]).
#[derive(Clone, Copy, Debug, Default)]
struct Heed {
    /// How far through the flinch at their general's fall, if they are in
    /// one.
    flinch: Option<f32>,
    /// Seconds since their general's speech, if they heard it.
    speech: Option<f32>,
}

impl Heed {
    /// What soldier `k` of block `h` does for it, when nothing else has
    /// him busy: the general raises his weapon through his speech, most of
    /// his men cheer in turn, and all flinch as one when he falls.
    fn of(self, h: RegimentHandle, k: usize, general: bool) -> Option<Move> {
        if let Some(f) = self.flinch {
            return Some(Move::Stagger(f));
        }
        let since = self.speech?;
        let cheers = if general {
            (0.0..SPEECH_SHOW).contains(&since)
        } else {
            unit_hash(h, k, 21) < CHEERING
                && (0.0..CHEER_TURN).contains(&(since - unit_hash(h, k, 22) * CHEER_SPREAD))
        };
        cheers.then_some(Move::Cheer)
    }
}
/// A routing regiment's soldiers spread this much further apart (as a
/// fraction of their spacing) and this much further off their slots, in
/// tiles. The simulation scatters their bodies as they run
/// (`gc_sim::bodies::ROUT_SPREAD`), so the screen adds only a little.
const ROUT_SPREAD: f32 = 0.0;
const ROUT_JITTER: f32 = 0.15;
/// A regiment fully out of order (pushing through friends): ranks open up by
/// this fraction, soldiers stand this much further off their slots, in
/// tiles, and drift about them by this much more, at this rate, looking
/// this far either way (radians).
const DISORDER_SPREAD: f32 = 0.25;
const DISORDER_JITTER: f32 = 0.3;
/// Under trees the ranks open out by this share and each soldier stands up
/// to this far (tiles) from his slot, all the block in woods; part of it,
/// that share. Looser than a block in good order, tighter than disorder.
const WOODS_SPREAD: f32 = 0.15;
const WOODS_JITTER: f32 = 0.18;
const DISORDER_DRIFT: f32 = 0.22;
const DISORDER_RATE: f32 = 0.7;
const DISORDER_LOOK: f32 = 0.9;
const DISORDER_LOOK_RATE: f32 = 0.8;
/// The fallen lie where they fell for the whole battle. When the field is
/// full (the corpse capacity `Puppets::new` was given) the oldest sinks into
/// the ground over this many seconds to make room, and at most this many
/// sink at once; more than that, in a burst, just go.
const CORPSE_SINK_SECONDS: f32 = 3.0;
const MAX_SINKING: usize = 256;
/// Champions run out at this pace, in tiles per second: a little faster
/// than the simulation allows for, so they are there when the duel starts.
const CHAMPION_RUN: f32 = 5.5;
/// How fast a soldier climbs to or down from the wall top, in tiles per
/// second.
const CLIMB_RATE: f32 = 1.5;

/// A man finishing one knocked down stands this far from him, in tiles,
/// over his body.
pub(crate) const FINISH_GAP: f32 = 0.55;
/// Blows told and not yet collected, at most; later ones are dropped.
const MAX_IMPACTS: usize = 256;

/// Puppet state for every regiment slot in the pool: `MAX_MODELS` soldiers
/// per regiment, by pool index. Allocated once.
pub struct Puppets {
    owner: Vec<Option<RegimentHandle>>,
    /// Soldiers each regiment had last frame, to notice casualties.
    models: Vec<u16>,
    /// Last frame's centre, player, fighting state and files, for pairing.
    centre: Vec<Vec2>,
    /// Each regiment's own velocity, smoothed, so soldiers keep pace with
    /// a marching block instead of trailing it.
    drift: Vec<Vec2>,
    player: Vec<u8>,
    engaged: Vec<bool>,
    files: Vec<u16>,
    fighter: Vec<Fighter>,
    charge: Vec<u16>,
    ploughed_by: Vec<Option<RegimentHandle>>,
    /// Each regiment's facing, and half its width and depth, to tell which
    /// side a blow falls on.
    heading: Vec<Vec2>,
    half: Vec<Vec2>,
    /// When each regiment was last updated, to skip ones that are gone.
    seen: Vec<f32>,
    pos: Vec<Vec2>,
    vel: Vec<Vec2>,
    facing: Vec<Vec2>,
    /// Each soldier's duel partner, a puppet index, or `NONE`.
    partner: Vec<u32>,
    /// What each soldier last suffered or dealt outside his round of swings,
    /// and when; and until when a blow has him reeling, which costs him any
    /// swing begun before then.
    act: Vec<(Act, f32)>,
    /// Per puppet, the killing blow he is dealing (while his act is
    /// [`Act::Kill`]).
    killing: Vec<Killing>,
    /// The matched kills each pair of unit types plays.
    kills: Kills,
    reeling: Vec<f32>,
    /// Each soldier's look ([`Soldier::look`]), which goes with him when he
    /// steps into a gap.
    looks: Vec<u8>,
    /// How many soldiers have picked each soldier as their man, counted
    /// afresh every frame.
    marked: Vec<u8>,
    /// Scratch for pairing: regiments in melee, and the intrusive spatial hash
    /// over their front-rank soldiers.
    fighting: Vec<u32>,
    pair_head: Vec<u32>,
    pair_next: Vec<u32>,
    pair_cell: Vec<(i32, i32)>,
    pair_touched: Vec<u16>,
    /// The unit type of each regiment, for the colours and model of anyone
    /// who falls when it is wiped out.
    unit: Vec<u16>,
    /// Fallen soldiers, a ring buffer; the oldest are replaced first, and
    /// sink away while they go.
    corpses: Vec<Fallen>,
    corpse_capacity: usize,
    next_corpse: usize,
    /// Soldiers sinking out of sight to make room, and when each began.
    sinking: Vec<(Fallen, f32)>,
    /// Soldiers each regiment has lost to arrows this frame that have yet to
    /// fall, and the way the volley that took them flew.
    shot: Vec<u8>,
    shot_dir: Vec<Vec2>,
    /// Arrows that stuck in the bodies of soldiers who fell this frame.
    lodged: Vec<Lodged>,
    /// Blows that have landed, or will when the puppet time reaches the
    /// first of each pair (a killing blow lands as its victim falls).
    impacts: Vec<(f32, Impact)>,
    /// Scratch for [`Puppets::drain_impacts`]: those that are due.
    ready: Vec<Impact>,
    /// Soldiers the simulation's blows have killed and the puppets have yet
    /// to fell, in the order they fell: the regiment, his slot then, and
    /// the puppet who struck him (or `NONE`).
    slain: Vec<(RegimentHandle, u8, u32)>,
    /// Per puppet, the simulation's last blow by him that didn't kill: the
    /// puppet it fell on, whether it wounded him, and when it was told.
    told: Vec<Option<(u32, bool, f32)>>,
    /// Per puppet slot, when a man last stepped into it (or left it): blows
    /// told on that slot before then fell on someone else.
    filled: Vec<f32>,
    time: f32,
    /// The last frame's step, in seconds.
    dt: f32,
    /// Per regiment, the wall tiles it stands on (empty: in its block), set
    /// by [`Puppets::stand_on_wall`]; and per puppet how high he stands.
    wall: Vec<Vec<WallSlot>>,
    /// Per regiment, where its middle came along, newest first, a tile
    /// apart: how its men can walk after it.
    trail: Vec<[Vec2; TRAIL]>,
    /// Per regiment, the middle line of the winding bridge it is on (empty:
    /// none), set by [`Puppets::wind_along`].
    winding: Vec<Vec<Vec2>>,
    lift: Vec<f32>,
    /// How far the simulation has each soldier pushed off his slot (see
    /// `gc_sim::bodies`), by regiment slot and soldier: his slot moves by
    /// as much ([`Puppets::set_bodies`]).
    body: Vec<Vec2>,
    /// Per regiment, how high its soldiers stand in their block at the
    /// head of a ladder (0: not on one), set by [`Puppets::stand_on_ladder`].
    ladder: Vec<f32>,
    /// Per regiment, where and when its last man fell (or will, as the blow
    /// lands), for the men beside him to look.
    last_fall: Vec<(Vec2, f32)>,
    /// Per puppet, where he looks (see [`Soldier::head`]), eased.
    glance: Vec<Head>,
    /// Per puppet slot, what never changes about the man in it.
    consts: Vec<SlotConst>,
    /// Per puppet, what he last showed and his stride ([`Motion`]).
    motion: Vec<Motion>,
    /// Per regiment: its stance before this one, this one, and since when.
    stance: Vec<(Stance, Stance, f32)>,
    /// Per regiment, whether anyone can see its men this frame
    /// ([`Puppets::set_watched`]), and whether no one could at its last
    /// update.
    watched: Vec<bool>,
    away: Vec<bool>,
    /// Whether the match has been hurried on in this frame, and since it.
    hurried: bool,
    hurry: bool,
    /// Per regiment, whether its men may hold partners, to clear them only
    /// once when it stops fighting.
    paired: Vec<bool>,
    /// Per regiment, the slot its general stands in, or `NO_GENERAL`.
    general: Vec<u8>,
    /// Per regiment, how many times it had faced about when last seen
    /// (`RegimentView::abouts`).
    abouts: Vec<u8>,
    /// Per puppet, until when he brandishes his weapon over a man he
    /// killed (a general's flourish).
    brandish: Vec<f32>,
    duel: Option<Duel>,
    /// The tick the duel the puppets are done with was called.
    duel_over: Option<u32>,
    /// Each side's general, as the simulation last told it, and its time
    /// then, in ticks (interpolated).
    generals: Vec<General>,
    general_now: f32,
}

impl Puppets {
    pub fn new(regiment_capacity: usize, corpse_capacity: usize) -> Puppets {
        Puppets {
            owner: vec![None; regiment_capacity],
            models: vec![0; regiment_capacity],
            centre: vec![Vec2::ZERO; regiment_capacity],
            drift: vec![Vec2::ZERO; regiment_capacity],
            player: vec![0; regiment_capacity],
            engaged: vec![false; regiment_capacity],
            files: vec![1; regiment_capacity],
            fighter: vec![Fighter::default(); regiment_capacity],
            charge: vec![0; regiment_capacity],
            ploughed_by: vec![None; regiment_capacity],
            heading: vec![Vec2::NEG_Y; regiment_capacity],
            half: vec![Vec2::ONE; regiment_capacity],
            seen: vec![f32::NEG_INFINITY; regiment_capacity],
            pos: vec![Vec2::ZERO; regiment_capacity * SLOTS],
            vel: vec![Vec2::ZERO; regiment_capacity * SLOTS],
            facing: vec![Vec2::NEG_Y; regiment_capacity * SLOTS],
            partner: vec![NONE; regiment_capacity * SLOTS],
            act: vec![(Act::None, 0.0); regiment_capacity * SLOTS],
            killing: vec![Killing::NONE; regiment_capacity * SLOTS],
            kills: Kills::default(),
            reeling: vec![f32::NEG_INFINITY; regiment_capacity * SLOTS],
            looks: vec![0; regiment_capacity * SLOTS],
            marked: vec![0; regiment_capacity * SLOTS],
            fighting: Vec::with_capacity(regiment_capacity),
            pair_head: vec![NONE; PAIR_BUCKETS],
            pair_next: vec![NONE; regiment_capacity * SLOTS],
            pair_cell: vec![(0, 0); regiment_capacity * SLOTS],
            pair_touched: Vec::with_capacity(PAIR_BUCKETS),
            unit: vec![0; regiment_capacity],
            corpses: Vec::with_capacity(corpse_capacity.max(1)),
            corpse_capacity: corpse_capacity.max(1),
            next_corpse: 0,
            sinking: Vec::with_capacity(MAX_SINKING),
            shot: vec![0; regiment_capacity],
            shot_dir: vec![Vec2::X; regiment_capacity],
            lodged: Vec::with_capacity(MAX_SINKING),
            impacts: Vec::with_capacity(MAX_IMPACTS),
            ready: Vec::with_capacity(MAX_IMPACTS),
            slain: Vec::with_capacity(MAX_SINKING),
            told: vec![None; regiment_capacity * SLOTS],
            filled: vec![f32::NEG_INFINITY; regiment_capacity * SLOTS],
            time: 0.0,
            dt: 0.0,
            wall: vec![Vec::new(); regiment_capacity],
            trail: vec![[Vec2::ZERO; TRAIL]; regiment_capacity],
            winding: vec![Vec::new(); regiment_capacity],
            ladder: vec![0.0; regiment_capacity],
            lift: vec![0.0; regiment_capacity * SLOTS],
            body: vec![Vec2::ZERO; regiment_capacity * SLOTS],
            last_fall: vec![(Vec2::ZERO, f32::NEG_INFINITY); regiment_capacity],
            glance: vec![Head::default(); regiment_capacity * SLOTS],
            consts: vec![SlotConst::default(); regiment_capacity * SLOTS],
            motion: vec![Motion::default(); regiment_capacity * SLOTS],
            stance: vec![(Stance::None, Stance::None, f32::NEG_INFINITY); regiment_capacity],
            watched: vec![true; regiment_capacity],
            away: vec![false; regiment_capacity],
            hurried: false,
            hurry: false,
            paired: vec![false; regiment_capacity],
            general: vec![NO_GENERAL; regiment_capacity],
            abouts: vec![0; regiment_capacity],
            brandish: vec![f32::NEG_INFINITY; regiment_capacity * SLOTS],
            duel: None,
            duel_over: None,
            generals: Vec::with_capacity(gc_sim::MAX_PARTIES),
            general_now: 0.0,
        }
    }

    /// The matched kills soldiers play, by their unit types (see [`Kills`]).
    pub fn set_kills(&mut self, kills: Kills) {
        self.kills = kills;
    }

    /// Regiment `handle` has faced about `abouts` times (counting round).
    /// When that is an odd number more than last time, it has faced about: its men's places turned
    /// round with it (the rear rank is the front), so each man keeps his
    /// own ground and turns where he stands. Call it every frame before the
    /// regiment's update.
    pub fn faced_about(&mut self, handle: RegimentHandle, abouts: u8) {
        let r = handle.index as usize;
        // Two about-faces since the last frame leave the men as they were.
        let times = abouts.wrapping_sub(std::mem::replace(&mut self.abouts[r], abouts));
        if self.owner[r] != Some(handle) || times.is_multiple_of(2) {
            return;
        }
        let n = usize::from(self.models[r]).min(SLOTS);
        let base = r * SLOTS;
        let range = base..base + n;
        self.pos[range.clone()].reverse();
        self.vel[range.clone()].reverse();
        self.facing[range.clone()].reverse();
        self.partner[range.clone()].reverse();
        self.act[range.clone()].reverse();
        self.killing[range.clone()].reverse();
        self.reeling[range.clone()].reverse();
        self.looks[range.clone()].reverse();
        self.marked[range.clone()].reverse();
        self.told[range.clone()].reverse();
        self.filled[range.clone()].reverse();
        self.lift[range.clone()].reverse();
        self.glance[range.clone()].reverse();
        self.brandish[range.clone()].reverse();
        // Anyone who had one of its men as his: the same man, in his new
        // place.
        let mirror = |k: usize| n - 1 - k;
        let turned = |p: u32| {
            let p = p as usize;
            if range.contains(&p) {
                (base + mirror(p - base)) as u32
            } else {
                p as u32
            }
        };
        for p in &mut self.partner {
            if *p != NONE {
                *p = turned(*p);
            }
        }
        for t in self.told.iter_mut().flatten() {
            t.0 = turned(t.0);
        }
        for (h, slot, by) in &mut self.slain {
            if *h == handle && usize::from(*slot) < n {
                *slot = mirror(usize::from(*slot)) as u8;
            }
            if *by != NONE {
                *by = turned(*by);
            }
        }
        if let Some(d) = &mut self.duel {
            for c in &mut d.champion {
                if *c != NONE {
                    *c = turned(*c);
                }
            }
        }
    }

    /// Whether anyone can see regiment `handle`'s men: it is not hidden,
    /// the camera or their shadows reach them, and they are drawn as men.
    /// Unwatched, its updates only keep each man at his place, keeping pace
    /// with the block, and let the fallen fall; watched again, its men are
    /// put where they would be, walking. Call it every frame before the
    /// regiment's update.
    pub fn set_watched(&mut self, handle: RegimentHandle, watched: bool) {
        if let Some(w) = self.watched.get_mut(handle.index as usize) {
            *w = watched;
        }
    }

    /// The match has been hurried on by more than its men could keep up
    /// with: in the next frame they are put where they would be, and
    /// whatever blows they were trading are long over.
    pub fn hurried(&mut self) {
        self.hurry = true;
    }

    /// Regiment `r`'s men are no longer where they were fighting.
    fn break_off(&mut self, r: usize) {
        let men = r * SLOTS..(r + 1) * SLOTS;
        self.partner[men.clone()].fill(NONE);
        self.act[men.clone()].fill((Act::None, 0.0));
        self.brandish[men].fill(f32::NEG_INFINITY);
    }

    /// How far from its centre the men of `block` may be: its ranks and
    /// files as they may spread, or where any of its men stands now if that
    /// is farther (a champion out between the lines, men along a wall or
    /// still closing up after it changed shape).
    pub fn extent(&self, block: &Block) -> f32 {
        let files = block.files.clamp(1, block.models.max(1));
        let ranks = block.models.div_ceil(files).max(1);
        let size = Vec2::new(
            f32::from(files) * block.file_spacing,
            f32::from(ranks) * block.rank_spacing,
        );
        let spread = size.length() / 2.0 * (1.0 + DISORDER_SPREAD + WOODS_SPREAD);
        let r = block.handle.index as usize;
        if self.owner[r] != Some(block.handle) {
            return spread;
        }
        let men = usize::from(self.models[r]).min(SLOTS);
        (self.pos[r * SLOTS..r * SLOTS + men].iter())
            .map(|p| p.distance_squared(block.centre))
            .fold(spread * spread, f32::max)
            .sqrt()
    }

    /// Put regiment `handle`'s soldiers on `slots` from now on (soldier `k`
    /// on slot `k % slots.len()`), or back in their block if `slots` is
    /// empty. Call it every frame before the regiment's update; it does not
    /// allocate once warm.
    pub fn stand_on_wall(&mut self, handle: RegimentHandle, slots: impl Iterator<Item = WallSlot>) {
        let Some(held) = self.wall.get_mut(handle.index as usize) else {
            return;
        };
        held.clear();
        held.extend(slots);
        self.ladder[handle.index as usize] = 0.0;
    }

    /// Bend regiment `handle`'s block along `line`, the middle of the bridge
    /// it is on, from now on; an empty line keeps it square. Call it every
    /// frame before the regiment's update.
    pub fn wind_along(&mut self, handle: RegimentHandle, line: impl Iterator<Item = Vec2>) {
        if let Some(held) = self.winding.get_mut(handle.index as usize) {
            held.clear();
            held.extend(line);
        }
    }

    /// Where the simulation has regiment `handle`'s soldiers off their
    /// slots, in slot order (see `World::men_off_slot`): each stands that
    /// much off his place in the block. Call it every frame before the
    /// regiment's update; men left out stand on their slots.
    pub fn set_bodies(&mut self, handle: RegimentHandle, offsets: impl Iterator<Item = Vec2>) {
        let base = handle.index as usize * SLOTS;
        let Some(mine) = self.body.get_mut(base..base + SLOTS) else {
            return;
        };
        mine.fill(Vec2::ZERO);
        for (to, off) in mine.iter_mut().zip(offsets) {
            *to = off;
        }
    }

    /// Lift regiment `handle`'s soldiers to `height` where they stand in
    /// their block, as at the head of a ladder against a wall that high
    /// (0 puts them down). Call it every frame before the regiment's
    /// update.
    pub fn stand_on_ladder(&mut self, handle: RegimentHandle, height: f32) {
        let i = handle.index as usize;
        if let (Some(w), Some(l)) = (self.wall.get_mut(i), self.ladder.get_mut(i)) {
            w.clear();
            *l = height;
        }
    }

    /// Whether regiment `handle`'s soldiers are lifted on a ladder.
    pub fn on_ladder(&self, handle: RegimentHandle) -> bool {
        (self.ladder.get(handle.index as usize)).is_some_and(|&h| h > 0.0)
    }

    /// Whether regiment `handle`'s soldiers are set to stand on a wall.
    pub fn on_wall(&self, handle: RegimentHandle) -> bool {
        self.wall
            .get(handle.index as usize)
            .is_some_and(|w| !w.is_empty())
    }

    /// How far over the ground the first man of regiment `handle` was last
    /// drawn: he is on a bridge's deck, or a wall.
    pub fn lift_of(&self, handle: RegimentHandle) -> f32 {
        let r = handle.index as usize;
        let known = self.owner.get(r).is_some_and(|&o| o == Some(handle));
        if known { self.lift[r * SLOTS] } else { 0.0 }
    }

    /// How high the top of the wall regiment `handle` stands on is (the
    /// highest of its tiles), or 0 if it is not on one.
    pub fn wall_top(&self, handle: RegimentHandle) -> f32 {
        let i = handle.index as usize;
        let slots =
            (self.wall.get(i)).map_or(0.0, |w| w.iter().map(|s| s.lift).fold(0.0, f32::max));
        slots.max(self.ladder.get(i).copied().unwrap_or(0.0))
    }

    /// Follow the generals (see [`gc_sim::generals`]) at the simulation's
    /// time `now`, in ticks (interpolated).
    pub fn generals<'a>(&mut self, generals: impl Iterator<Item = &'a General>, now: f32) {
        self.generals.clear();
        self.generals.extend(generals.copied());
        self.general_now = now;
    }

    /// Seconds since tick `t`, by the generals' clock.
    fn since(&self, t: u32) -> f32 {
        (self.general_now - t as f32) / TICKS_PER_SECOND as f32
    }

    /// What the generals of `owner`'s side mean to a block of theirs
    /// standing at `centre`: the moment of a flinch at his fall, or seconds
    /// since his speech, if they are near enough to be part of it.
    fn heeding(&self, owner: u8, centre: Vec2) -> Heed {
        let mut heed = Heed::default();
        for g in self.generals.iter().filter(|g| g.party == owner) {
            let d = crate::from_fx_vec(g.at).distance_squared(centre);
            let within = |tiles: i32| d <= (tiles * tiles) as f32;
            match (g.fell, g.spoke) {
                (Some(t), _) if within(gc_sim::generals::PANIC_TILES) => {
                    let f = (self.since(t) - FLINCH_AFTER) / STAGGER_SECONDS;
                    heed.flinch = heed.flinch.or((0.0..1.0).contains(&f).then_some(f));
                }
                (None, Some(t)) if within(gc_sim::generals::LEAD_TILES) => {
                    heed.speech = heed.speech.or(Some(self.since(t)));
                }
                _ => {}
            }
        }
        heed
    }

    /// Game seconds since the puppets started (stops while paused).
    pub fn time(&self) -> f32 {
        self.time
    }

    /// Start a new frame `dt` seconds after the last one.
    pub fn advance(&mut self, dt: f32) {
        self.time += dt;
        self.dt = dt;
        self.hurried = std::mem::take(&mut self.hurry);
        let time = self.time;
        self.sinking
            .retain(|&(_, from)| time - from < CORPSE_SINK_SECONDS);
    }

    /// One more soldier has puppet `j` as his man.
    fn mark(&mut self, j: usize) {
        self.marked[j] = self.marked[j].saturating_add(1);
    }

    /// Whether regiment `r` was updated recently and is still in play.
    fn live(&self, r: usize) -> bool {
        self.owner[r].is_some() && self.time - self.seen[r] <= STALE
    }

    /// Advance one regiment's soldiers and hand each to `out`. `owner` is the
    /// regiment's player, to colour anyone who falls.
    #[cfg(test)]
    pub fn update(&mut self, block: &Block, owner: u8, dt: f32, out: impl FnMut(Soldier)) {
        let mut out = out;
        self.update_on(block, owner, dt, |_| true, Stand::ground, |s, _| out(s));
    }

    /// [`Puppets::update`] on a map where soldiers may stand only where
    /// `ground` says (off deep water and cliffs): a soldier whose place in
    /// the block falls off firm ground stands at the nearest firm ground on
    /// the way in toward the middle of his block instead, so a block
    /// brushing the bank crowds along it rather than wading off the edge,
    /// and a man catching up with it goes along the bank, not over the water.
    /// `deck` is where a soldier standing at a point is drawn on what
    /// carries him over the ground there ([`Stand::ground`] off any).
    pub fn update_on(
        &mut self,
        block: &Block,
        owner: u8,
        dt: f32,
        ground: impl Footing,
        deck: impl Fn(Vec2) -> Stand,
        mut out: impl FnMut(Soldier, &mut Motion),
    ) {
        let r = block.handle.index as usize;
        let models = block.models.min(MAX_MODELS) as usize;
        let fresh = self.owner[r] != Some(block.handle);
        self.owner[r] = Some(block.handle);
        if fresh {
            self.break_off(r);
            self.reeling[r * SLOTS..(r + 1) * SLOTS].fill(f32::NEG_INFINITY);
            self.told[r * SLOTS..(r + 1) * SLOTS].fill(None);
            self.filled[r * SLOTS..(r + 1) * SLOTS].fill(self.time);
            self.lift[r * SLOTS..(r + 1) * SLOTS].fill(0.0);
            self.last_fall[r] = (Vec2::ZERO, f32::NEG_INFINITY);
            self.glance[r * SLOTS..(r + 1) * SLOTS].fill(Head::default());
            for k in 0..SLOTS {
                self.looks[r * SLOTS + k] = look_of(block.handle, k);
                self.consts[r * SLOTS + k] = SlotConst::of(block.handle, k);
                self.motion[r * SLOTS + k] = Motion::new(self.consts[r * SLOTS + k].phase);
            }
            self.stance[r] = (Stance::None, block.stance, f32::NEG_INFINITY);
        } else {
            self.fall(block, owner, models);
        }
        self.shot[r] = 0;
        if self.stance[r].1 != block.stance {
            self.stance[r] = (self.stance[r].1, block.stance, self.time);
        }
        let watched = self.watched[r];
        let walked = block.speed * CATCH_UP * dt.max(0.0);
        let set_down =
            !fresh && (self.hurried || self.centre[r].distance(block.centre) > SET_DOWN + walked);
        if set_down {
            self.break_off(r);
        }
        // Coming back into sight, or set down elsewhere: place them as if
        // they were first seen, but walking.
        let back_in_sight = !fresh && watched && (self.away[r] || set_down);
        let placed = fresh || back_in_sight;
        self.away[r] = !watched;
        self.unit[r] = block.unit;
        self.charge[r] = block.charge;
        self.ploughed_by[r] = block.ploughed_by.filter(|_| block.ploughed > 0.0);
        self.fighter[r] = block.fighter;
        self.models[r] = models as u16;
        self.drift[r] = if fresh || set_down {
            Vec2::ZERO
        } else if dt <= 0.0 {
            // Paused: men the camera comes to meanwhile are caught in stride.
            self.drift[r]
        } else {
            let now = (block.centre - self.centre[r]) / dt;
            self.drift[r].lerp(now, (dt * 8.0).min(1.0))
        };
        self.centre[r] = block.centre;
        self.player[r] = owner;
        self.engaged[r] = block.engaged;
        let files = block.files.clamp(1, block.models.max(1));
        self.files[r] = files;
        self.seen[r] = self.time;
        self.heading[r] = block.facing;
        let ranks = block.models.div_ceil(files).max(1);
        self.half[r] = Vec2::new(
            f32::from(files) * block.file_spacing,
            f32::from(ranks) * block.rank_spacing,
        ) / 2.0;
        let right = Vec2::new(-block.facing.y, block.facing.x);
        let back = -block.facing;
        let tau = core::f32::consts::TAU;
        // The sim never has a router in disorder.
        let mess = block.disorder.clamp(0.0, 1.0);
        let (spread, scatter) = if block.routing {
            (1.0 + ROUT_SPREAD, SLOT_JITTER + ROUT_JITTER)
        } else {
            let trees = block.wooded.clamp(0.0, 1.0);
            (
                1.0 + DISORDER_SPREAD * mess + WOODS_SPREAD * trees,
                SLOT_JITTER + DISORDER_JITTER * mess + WOODS_JITTER * trees,
            )
        };
        let champion_here = self.champion_of(r);
        let general = block.general.map(usize::from);
        self.general[r] = block.general.unwrap_or(NO_GENERAL);
        let heed = if block.engaged || block.routing {
            Heed::default()
        } else {
            self.heeding(owner, block.centre)
        };
        let band = self.band(r);
        let pressing = block.engaged && !block.routing;
        let dent = self.dent(r, block, right);
        let bend = Bend::of(&self.winding[r], block.centre, block.facing);
        let gone = self.trail[r][0].distance_squared(block.centre);
        if fresh || gone > LEFT_BEHIND * LEFT_BEHIND {
            self.trail[r] = [block.centre; TRAIL];
        } else if gone >= 1.0 {
            self.trail[r].rotate_right(1);
            self.trail[r][0] = block.centre;
        }
        for k in 0..models {
            let i = r * SLOTS + k;
            let rank = f32::from(k as u16 / files);
            let man = self.consts[i];
            // On a wall each man stands on his tile, and climbs to its top.
            let held =
                (!self.wall[r].is_empty()).then(|| wall_stand(&self.wall[r], k, models, right));
            let mut local = slot_offset(
                k as u16,
                files,
                block.models,
                block.file_spacing,
                block.rank_spacing,
            ) * spread
                + man.jitter * scatter;
            if pressing {
                // The ranks behind press in on the fighting ones.
                local.y -= rank * PRESS * block.rank_spacing;
            }
            if let Some(d) = &dent {
                // Driven in where the charge hit, the men further from it
                // giving way less.
                let rel = local - d.from;
                let off = rel.perp_dot(d.push) / d.half;
                let fade = 1.0 - 0.5 * ((rel.dot(d.push) - d.near) / d.span).clamp(0.0, 1.0);
                local += d.push * (d.depth * (1.0 - off * off).max(0.0) * fade);
            }
            // Where the simulation's body for him stands, off his slot.
            let square = block.centre + right * local.x + back * local.y;
            let mut slot = bend.as_ref().map_or(square, |b| b.put(square, local)) + self.body[i];
            if mess > 0.0 {
                // Jostled about: each soldier wanders round his slot.
                let wander = Vec2::from_angle(self.time * DISORDER_RATE * tau + man.wander);
                slot += wander * (DISORDER_DRIFT * mess * man.drift);
            }
            let stand = held
                .is_none()
                .then(|| deck(onto_ground(slot, block.centre, &ground)));
            let slot = stand.map_or_else(|| held.map_or(slot, |(spot, _)| spot), |f| f.at);
            // Up to the top of the wall or ladder, or as high as the deck is
            // under his own feet, wherever his place in the block is.
            let footing = if placed || !watched {
                stand
            } else {
                stand.map(|_| deck(self.pos[i]))
            };
            let up = held.map_or(0.0, |(_, lift)| lift);
            let up = footing.map_or(up, |f| match self.ladder[r] {
                l if l > 0.0 => l.max(f.lift),
                _ => f.lift,
            });
            let joined = footing.is_some_and(|f| f.joined) && self.ladder[r] <= 0.0;
            let climb = CLIMB_RATE * dt.max(0.0);
            self.lift[i] = if placed || !watched || joined {
                up
            } else {
                self.lift[i] + (up - self.lift[i]).clamp(-climb, climb)
            };
            // A champion out between the lines faces the other; a dueling
            // soldier in the front rank closes on his man, on a leash from
            // his slot, and a spearman behind him thrusts from his place;
            // one knocked down lies where he fell.
            let champion = champion_here
                .filter(|&(_, _, c)| c == i)
                .map(|(d, side, _)| (d, side));
            if !watched {
                self.pos[i] = champion.map_or(slot, |(d, side)| self.stance(&d, side));
                self.vel[i] = self.drift[r].clamp_length_max(block.speed * CATCH_UP);
                self.facing[i] = block.facing;
                self.glance[i] = Head::default();
                continue;
            }
            let j = self.partner[i];
            // A champion's moves come from the rolled duel.
            let duel = champion.map(|(d, side)| d.moves(side, block.fighter.shield));
            let acting = match duel {
                Some((act, _)) => act,
                None => self.acting(i).filter(|_| !block.routing),
            };
            // Dealing a killing blow, he strikes where his man stood; a
            // general brandishes his weapon over him after.
            let killing = matches!(acting, Some((Act::Kill, _)));
            let brandishing = self.brandish[i] > self.time && !killing && !block.routing;
            let foe = match champion {
                Some((d, side)) => match d.champion[1 - side] {
                    NONE => Some(d.spot),
                    other => Some(self.pos[other as usize]),
                },
                None if killing || brandishing => Some(self.killing[i].spot),
                None => (j != NONE && !block.routing).then(|| self.pos[j as usize]),
            };
            let down = matches!(acting, Some((Act::Down, _)));
            // Motion warping: a man of the front rank dealing a killing blow
            // makes for the distance it needs from where his man stood,
            // whatever his leash from his place, and gets there as it lands.
            // A champion ending his duel with a matched kill is warped onto
            // its reach the same way.
            let warp = match (champion, acting) {
                (Some((d, side)), _) => d
                    .kill_begun()
                    .filter(|_| d.won(side))
                    .map(|_| (self.stance(&d, side), d.blow_in())),
                (None, Some((Act::Kill, f))) if self.killing[i].front => {
                    let kill = self.killing[i];
                    let from = match kill.from {
                        Vec2::ZERO => (self.pos[i] - kill.spot).normalize_or(back),
                        from => from,
                    };
                    let exact = kill.spot + from * kill.gap;
                    Some((exact, self.kill_lands_in(i, f)))
                }
                _ => None,
            };
            let target = match (champion, foe) {
                (Some((d, side)), _) => self.stance(&d, side),
                // Down, or brandishing over his man, he stays where he is.
                _ if down || brandishing => self.pos[i],
                _ if warp.is_some() => warp.map_or(slot, |(exact, _)| exact),
                (None, Some(_)) if k >= files as usize => slot,
                (None, Some(f)) => {
                    let gap = if killing {
                        self.killing[i].gap
                    } else {
                        self.duel_gap(j as usize / SLOTS, block)
                    };
                    let spot = f + (self.pos[i] - f).normalize_or(back) * gap;
                    let spot = slot + (spot - slot).clamp_length_max(man.leash);
                    // (Not off the bank or the deck to get at him.)
                    match held {
                        Some(_) => spot,
                        None => onto_ground(spot, slot, &ground),
                    }
                }
                (None, None) => slot,
            };
            if placed {
                self.pos[i] = target;
                (self.vel[i], self.facing[i]) = if back_in_sight {
                    let going = self.drift[r].clamp_length_max(block.speed * CATCH_UP);
                    let face =
                        foe.map_or(block.facing, |f| (f - target).normalize_or(block.facing));
                    (going, face)
                } else {
                    (Vec2::ZERO, block.facing)
                };
            } else if dt > 0.0 {
                let dist = (target - self.pos[i]).length();
                let way = if held.is_some() || self.ladder[r] > 0.0 {
                    // On a wall or a ladder he goes by his place on it.
                    Way::Across
                } else if dist <= GROUND_STEP {
                    Way::Clear
                } else {
                    let (from, trail) = (self.pos[i], &self.trail[r]);
                    way_to(from, target, block.centre, trail, &ground)
                };
                let round = matches!(way, Way::Round(_));
                let to = match way {
                    Way::Round(p) => p,
                    _ => target,
                } - self.pos[i];
                let pace = man.pace;
                let top = if champion.is_some() {
                    CHAMPION_RUN
                } else {
                    (block.speed * CATCH_UP + dist * PULL_PER_TILE) * pace
                };
                // (One going round, or well behind, has nobody in front to
                // wait for.)
                let hurries = round || dist > STRAGGLING;
                let behind = if hurries { 0.0 } else { rank };
                let accel = ACCEL * pace / (1.0 + behind * ACCEL_FALLOFF_PER_RANK);
                let accel = if block.routing { accel * 1.5 } else { accel };
                let v = self.vel[i];
                let pull = if dist > SETTLED { to } else { Vec2::ZERO };
                let carry = if down || champion.is_some() {
                    Vec2::ZERO
                } else if round {
                    to.normalize_or_zero() * self.drift[r].length()
                } else {
                    self.drift[r] * LEAD
                };
                let push = pull * (SPRING * SPRING) - (v - carry) * (2.0 * DAMPING * SPRING);
                // Warped, he covers the rest of the way to his blow's
                // distance in his share of the time left until it lands, and
                // holds there as he follows through: his feet keep the pace.
                match warp {
                    Some((exact, left)) if left <= dt => {
                        self.pos[i] = exact;
                        self.vel[i] = Vec2::ZERO;
                    }
                    Some((exact, left)) => {
                        self.vel[i] = (exact - self.pos[i]) / left;
                        self.pos[i] += self.vel[i] * dt;
                    }
                    None => {
                        self.vel[i] = (v + push.clamp_length_max(accel) * dt).clamp_length_max(top);
                        let to = self.pos[i] + self.vel[i] * dt;
                        let went = match way {
                            Way::Across => to,
                            _ => keep_dry(self.pos[i], to, &ground),
                        };
                        if went != to {
                            self.vel[i] = (went - self.pos[i]) / dt;
                        }
                        self.pos[i] = went;
                    }
                }
                // Face your man, or where you walk when it's more than a
                // shuffle, else the regiment's way; lie still when down. A
                // man warped onto his blow faces his man.
                let walking = warp.is_none() && self.vel[i].length() > 0.6 && dist > 0.4;
                let look = match foe {
                    _ if down => self.facing[i],
                    Some(f) if !walking => (f - self.pos[i]).normalize_or(block.facing),
                    _ if walking => self.vel[i].normalize_or(block.facing),
                    _ => block.facing,
                };
                // Out of order, men look this way and that for their place.
                let look = if mess > 0.0 && foe.is_none() {
                    let p = man.look_about;
                    let turn = (self.time * DISORDER_LOOK_RATE + p).sin() * DISORDER_LOOK * mess;
                    Vec2::from_angle(turn).rotate(look)
                } else {
                    look
                };
                self.facing[i] = turn_toward(self.facing[i], look, TURN_RATE * dt);
            }
            let speed = if fresh { 0.0 } else { self.vel[i].length() };
            let mut pos = self.pos[i];
            let mut facing = self.facing[i];
            let striking = block.engaged && k < band && champion.is_none();
            let waiting = pressing && !striking && champion.is_none();
            // About half the men waiting their turn shout now and then.
            let shout = (self.time / SHOUT_EVERY + man.shout).fract();
            let shouting =
                (waiting && speed < 0.15 && man.shouts && shout * SHOUT_EVERY < SHOUT_SECONDS)
                    .then_some(shout * SHOUT_EVERY);
            let phase = man.phase;
            let dueling = foe.is_some() && striking && j != NONE;
            let beat = dueling.then(|| Self::beat(i, j as usize, self.time));
            let swing = match duel {
                Some((_, swing)) => swing,
                None => beat.and_then(|b| Some((self.swing(i, b)?, b))),
            };
            // A champion stands on guard once he has reached his place.
            let on_guard =
                dueling || champion.is_some() && self.pos[i].distance_squared(target) < 0.25;
            let duel_kill = champion.and_then(|(d, side)| d.kill_move(side));
            let fight = match (acting, swing) {
                _ if duel_kill.is_some() => duel_kill,
                _ if champion.is_some_and(|(d, side)| d.cheering(side)) => Some(Move::Cheer),
                (Some((Act::Kill, f)), _) => Some(match self.pair_of(i) {
                    Some((pair, _)) => Move::Kill { pair, at: f },
                    // A finisher made for it plays once through.
                    None => match self.killing[i].strike {
                        Some((_, seed)) => Move::Finish { at: f, seed },
                        None => Move::Swing {
                            at: kill_swing(f),
                            blow: None,
                        },
                    },
                }),
                (Some((Act::Down, f)), _) => Some(Move::Down(f)),
                (Some((Act::Stagger, f)), _) => Some(Move::Stagger(f)),
                (_, Some((at, beat))) => Some(Move::Swing {
                    at,
                    blow: Some(beat as u32),
                }),
                (Some((Act::Block, f)), _) => Some(Move::Block(f)),
                (Some((Act::Parry, f)), _) => Some(Move::Parry(f)),
                _ if brandishing => Some(Move::Cheer),
                _ if on_guard => Some(Move::Guard),
                // Not fighting: a speech to cheer, or their general's fall.
                _ if champion.is_none() => heed.of(block.handle, k, general == Some(k)),
                _ => None,
            };
            let reeling = acting.is_some_and(|(act, _)| act.reels());
            if let Some(beat) = beat.filter(|_| !reeling && !killing) {
                // The pair shares a rhythm, half a round apart: one steps in
                // to swing as the other gives ground.
                pos += facing * DUEL_STEP * (beat.fract() * tau).sin();
            } else if striking && fight.is_none() {
                let swing = ((self.time * LUNGE_RATE + man.lunge) * tau).sin();
                pos += facing * LUNGE * swing.max(0.0);
            } else if speed < 0.15
                && !block.routing
                && champion.is_none()
                && held.is_none()
                && !killing
            {
                // At rest: shift weight and glance about; restlessly, waiting
                // to fight.
                let p = man.sway;
                let sway_by = if waiting { SWAY * RESTLESS } else { SWAY };
                let sway = (self.time * 0.9 + p).sin() + 0.5 * (self.time * 2.3 + p * 1.7).sin();
                pos += right * sway_by * sway;
                let glance = (self.time * 0.31 + p).sin() * (self.time * 0.13 + p * 0.6).sin();
                facing = Vec2::from_angle(GLANCE * glance).rotate(facing);
            }
            // Not fighting, he looks at a comrade falling beside him, easing
            // toward it; and on top he flinches from a blow he takes.
            let (at, fell) = self.last_fall[r];
            let goal = if fight.is_none() && !fresh {
                fall_glance(pos, facing, at, self.time - fell, man.late)
            } else {
                Head::default()
            };
            let ease = if placed {
                1.0
            } else {
                (GLANCE_EASE * dt).min(1.0)
            };
            let g = &mut self.glance[i];
            g.yaw += (goal.yaw - g.yaw) * ease;
            g.pitch += (goal.pitch - g.pitch) * ease;
            if goal == Head::default() && g.yaw.abs() + g.pitch.abs() < 1e-3 {
                *g = Head::default();
            }
            let jolt = match acting {
                Some((act, f)) => flinch(act, f, 2.0 * phase - 1.0),
                None => Head::default(),
            };
            let head =
                (g.yaw != 0.0 || g.pitch != 0.0 || jolt != Head::default()).then_some(Head {
                    yaw: g.yaw + jolt.yaw,
                    pitch: g.pitch + jolt.pitch,
                });
            let (was, now, since) = self.stance[r];
            let soldier = Soldier {
                pos,
                facing,
                speed,
                // Clearly backwards, so a sideways shuffle doesn't flip
                // the walk back and forth.
                backing: self.vel[i].dot(facing) < -0.5 * speed,
                striking,
                shouting,
                fight,
                phase,
                look: self.looks[i],
                general: general == Some(k),
                stoop: match acting {
                    Some((Act::Kill, f))
                        if self.killing[i].finish && self.killing[i].strike.is_none() =>
                    {
                        stoop(f)
                    }
                    _ => 0.0,
                },
                lift: self.lift[i],
                head,
                stance: stance_at(was, now, self.time - since, rank),
            };
            out(soldier, &mut self.motion[i]);
        }
    }

    /// `side` looks over the field: it remembers every fallen soldier lying
    /// where `in_sight`. Call it once a frame.
    pub fn look(&mut self, side: PlayerId, in_sight: impl Fn(Vec2) -> bool) {
        let sinking = self.sinking.iter_mut().map(|(f, _)| f);
        for f in self.corpses.iter_mut().chain(sinking) {
            f.seen.look(side, || in_sight(f.pos));
        }
    }
}

/// Where a man of a block standing square at `square` is drawn while his
/// regiment is on the bridge whose middle is `line` (empty: it doesn't
/// bend), for the stress suite.
#[cfg(test)]
pub(crate) fn drawn_on_bend(line: &[Vec2], centre: Vec2, facing: Vec2, square: Vec2) -> Vec2 {
    let from = square - centre;
    let right = Vec2::new(-facing.y, facing.x);
    let local = Vec2::new(from.dot(right), -from.dot(facing));
    Bend::of(line, centre, facing).map_or(square, |b| b.put(square, local))
}

/// A stable pseudo-random value in [0, 1) per soldier and purpose.
fn unit_hash(h: RegimentHandle, k: usize, salt: u32) -> f32 {
    mix(h.index, u32::from(h.generation), k as u32, salt)
}

/// A stable look per soldier (see [`Soldier::look`]).
fn look_of(h: RegimentHandle, k: usize) -> u8 {
    (unit_hash(h, k, 16) * 256.0) as u8
}

/// A stable value in [0, 1) for blow `blow` between two puppets, one per
/// `salt`.
fn roll(i: usize, j: usize, blow: u32, salt: u32) -> f32 {
    mix(i as u32, j as u32, blow, salt)
}

/// A stable value in [0, 1) from four numbers.
pub(crate) fn mix(a: u32, b: u32, c: u32, d: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9)
        ^ b.wrapping_mul(0x85EB_CA6B)
        ^ c.wrapping_mul(0xC2B2_AE35)
        ^ d.wrapping_mul(0x27D4_EB2F);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

fn jitter(h: RegimentHandle, k: usize) -> Vec2 {
    Vec2::new(
        unit_hash(h, k, 2) * 2.0 - 1.0,
        unit_hash(h, k, 3) * 2.0 - 1.0,
    )
}

fn turn_toward(from: Vec2, to: Vec2, max_angle: f32) -> Vec2 {
    let angle = from.angle_to(to);
    if angle.abs() <= max_angle {
        to
    } else {
        Vec2::from_angle(max_angle.copysign(angle)).rotate(from)
    }
}

impl<F: Fn(Vec2) -> bool> Footing for F {
    fn firm(&self, p: Vec2) -> bool {
        self(p)
    }
}

#[cfg(test)]
mod tests;
