//! How one of a soldier's moves gives way to the next, and how his feet
//! keep pace with the ground (docs/28-soldier-combat.md, "What is built").
//!
//! The puppets keep a [`Motion`] for every slot, which goes with the man when
//! he steps into a gap. When his move changes, the pose he last showed is
//! held still and faded out over the new move, through the pose layers of
//! [`gc_render::SoldierInstance`]; a move of the upper body alone fades on
//! its own, while the legs carry on. None of it allocates.

use gc_assets::anim::{Act, Mask};
use gc_render::{POSE_LAYERS, PoseLayer};
use gc_sim::{RegimentHandle, TICKS_PER_SECOND};

use crate::models::{Action, Clips, Pose};
use crate::puppets::{BLOW_AT, Block, Move, SWING_SECONDS, Soldier, Stance};

/// How long one move takes to give way to the next, in seconds.
const FADE: f32 = 0.15;
/// The same into a stagger or a knockdown, which strikes suddenly.
pub const FADE_REEL: f32 = 0.08;
/// A man not drawn for longer than this, in seconds, is met again without a
/// fade: what he last showed is long gone.
const UNSEEN: f32 = 0.1;

/// The fastest a walk or run cycles, against the pace it was made at.
const CADENCE_CAP: f32 = 1.6;
/// The speeds, in tiles a second for a man of [`STRIDE_HEIGHT`] tiles,
/// between which a walk gives way to a run.
const RUN_FROM: f32 = 1.3;
const RUN_FULL: f32 = 2.3;
const STRIDE_HEIGHT: f32 = 1.6;

/// The most of a run that shows in a march at the regiment's own pace: a
/// quick step, so that a run ordered, a charge and a rout look faster.
const QUICK_STEP: f32 = 0.5;
/// How long a man takes to break from a walk into a full run, or to slow
/// from one, in seconds.
const GAIT_EASE: f32 = 0.25;
/// The same into or out of his regiment's stance.
const STANCE_EASE: f32 = 0.25;

/// How much of a run shows in the gait of a man `height` tiles tall moving
/// at `speed` tiles a second, 0 (walking) to 1 (running).
fn run_share(speed: f32, height: f32) -> f32 {
    let at = speed * STRIDE_HEIGHT / height.max(0.1);
    ((at - RUN_FROM) / (RUN_FULL - RUN_FROM)).clamp(0.0, 1.0)
}

/// A man moving faster than this, in tiles a second, is walking: below it he
/// stands, and doesn't tread. One already walking keeps on down to
/// [`STILL`], so the walk doesn't flicker.
const WALKING: f32 = 0.25;
const STILL: f32 = 0.15;

/// How far into its block clip a man in a shield wall or set against a
/// charge holds his guard, and how far into his attack clip a charging man
/// holds his weapon levelled.
const GUARD_DEPTH: f32 = 0.25;
const LEVELLED: f32 = 0.2;
/// The most a man's volley comes early or late, in seconds.
pub const VOLLEY_SPREAD: f32 = 0.15;

/// Names of the moves, for telling when one changes. A swing's carries its
/// blow's number, so each blow fades in from the last.
mod key {
    pub const IDLE: u8 = 1;
    pub const GAIT: u8 = 2;
    pub const ATTACK: u8 = 3;
    pub const ATTACK2: u8 = 4;
    pub const SHOOT: u8 = 5;
    pub const CHEER: u8 = 6;
    pub const PARRY: u8 = 7;
    pub const BLOCK: u8 = 8;
    pub const STAGGER: u8 = 9;
    pub const DOWN: u8 = 10;
    pub const FINISH: u8 = 11;
    pub const KILL: u8 = 12;
    pub const KILLED: u8 = 13;
    pub const GUARD_UP: u8 = 14;
    pub const LEVELLED: u8 = 15;
    pub const SWING: u8 = 64;
}

/// What a man out of a duel swings, shoots or shouts, wherever his legs take
/// him, from his puppet and his regiment. `shot`: his volley is being drawn
/// or loosed.
fn doing(s: &Soldier, block: &Block, shot: bool) -> Option<Action> {
    if block.routing {
        None
    } else if s.shouting.is_some() {
        Some(Action::Cheer)
    } else if s.striking {
        // Behind the fighting line, some wait their turn.
        (s.phase <= 0.6).then(|| swing(s.phase))
    } else {
        shot.then_some(Action::Shoot)
    }
}

/// One of the two strikes, so neighbours swing out of step.
fn swing(phase: f32) -> Action {
    if phase < 0.5 {
        Action::Attack
    } else {
        Action::Attack2
    }
}

/// What a frame tells [`pose_of`] about one man beyond his puppet.
#[derive(Clone, Copy, Debug, Default)]
pub struct Told {
    /// Puppet time, and the frame's step of it, in seconds.
    pub now: f32,
    pub dt: f32,
    /// How far into his loops he is, out of step with his neighbours.
    pub loops: f32,
    /// Swinging at a wall, a tree or a building site.
    pub working: bool,
    /// Where he is in his volley's shot, 0 to 1 of the clip.
    pub volley: Option<f32>,
    /// Shooting at a wall, round and round.
    pub shooting: bool,
    /// Seen at the coarsest level, or not at all: one pose does, with
    /// nothing laid over it.
    pub coarse: bool,
}

/// The pose a man of `model` shows this frame, the moves laid on top of it,
/// and whether to lay the model flat; `None` for a model without the move.
pub fn pose_of(
    clips: &Clips,
    model: usize,
    s: &Soldier,
    block: &Block,
    told: &Told,
    motion: &mut Motion,
) -> Option<(Pose, [PoseLayer; POSE_LAYERS], bool)> {
    let (show, flat) = compose(clips, model, s, block, told, motion)?;
    let layers = motion.show(told.now, &show, clips.layered(model), !told.coarse);
    Some((show.pose, layers, flat))
}

/// What a man of `model` shows, before any fade, and whether he lies flat.
fn compose(
    clips: &Clips,
    model: usize,
    s: &Soldier,
    block: &Block,
    told: &Told,
    motion: &mut Motion,
) -> Option<(Show, bool)> {
    let layered = clips.layered(model) && !told.coarse;
    let moving = s.speed > if motion.walked() { STILL } else { WALKING };
    let guard = motion.guard(clips, model, s.stance, told);
    let loop_of = |action| clips.pose(model, action, told.loops);
    let mut show = Show::of(key::IDLE);

    // On guard in a duel he stands, or shuffles about, as out of one.
    if let Some(fight) = s.fight.filter(|&f| f != Move::Guard) {
        let (name, pose, flat) = fighting(clips, model, fight, told.loops, s.look)?;
        show.fade = match fight {
            Move::Stagger(_) | Move::Down(_) | Move::Kill { .. } | Move::Killed { .. } => FADE_REEL,
            _ => FADE,
        };
        // The blow's own frame is shown clean: the fade ends before it.
        if let Some(left) = blow_in(clips, model, fight) {
            show.fade = show.fade.min(left.max(0.0));
        }
        // Moving while he swings or cheers, his legs keep walking.
        let arms = matches!(
            fight,
            Move::Swing { .. } | Move::Cheer | Move::Parry(_) | Move::Block(_)
        );
        if moving && arms && layered {
            gait(clips, model, s, block, told, motion, &mut show)?;
            show.upper = Some((name, pose, 1.0));
        } else {
            (show.key, show.pose) = (name, pose);
        }
        return Some((show, flat));
    }

    let shot = told.volley.is_some() || told.shooting;
    let action = if s.fight.is_some() {
        None
    } else if told.working {
        Some(swing(s.phase))
    } else {
        doing(s, block, shot)
    };
    let arms = match action {
        None => None,
        Some(action) => {
            let pose = match (action, told.volley) {
                (Action::Shoot, Some(at)) => clips.at(model, Action::Shoot, at)?,
                // A shout plays from its start.
                (Action::Cheer, _) => {
                    clips.pose(model, Action::Cheer, s.shouting.unwrap_or(told.loops))?
                }
                _ => loop_of(action)?,
            };
            Some((action_key(action), pose))
        }
    };
    if moving {
        gait(clips, model, s, block, told, motion, &mut show)?;
    }
    match (arms, guard) {
        (Some((name, pose)), _) if moving && layered => show.upper = Some((name, pose, 1.0)),
        // Bone rows can't split a body: a blow or a shout takes the whole of
        // it, but a shot leaves him walking.
        (Some((name, pose)), _) if !moving || action != Some(Action::Shoot) => {
            (show.key, show.pose, show.run) = (name, pose, None);
        }
        (None, Some(held)) if layered => show.upper = Some(held),
        (None, Some((name, pose, weight))) if !moving && weight >= 0.5 => {
            (show.key, show.pose) = (name, pose);
        }
        _ => {}
    }
    if show.key == key::IDLE {
        show.pose = loop_of(Action::Idle)?;
    }
    Some((show, false))
}

fn action_key(action: Action) -> u8 {
    match action {
        Action::Attack => key::ATTACK,
        Action::Attack2 => key::ATTACK2,
        Action::Shoot => key::SHOOT,
        Action::Cheer => key::CHEER,
        Action::Block => key::BLOCK,
        Action::Idle | Action::Walk | Action::Run | Action::Hit => key::IDLE,
    }
}

/// Seconds until the blow a man is dealing or taking lands, negative once it
/// has; `None` for a move without one.
fn blow_in(clips: &Clips, model: usize, fight: Move) -> Option<f32> {
    match fight {
        Move::Swing { at, .. } => Some((BLOW_AT - at) * SWING_SECONDS),
        Move::Finish { at, seed } => {
            let strike = clips.finisher(model, seed)?.strike;
            Some((BLOW_AT - at) * strike.seconds())
        }
        Move::Kill { pair, at } | Move::Killed { pair, at } => {
            let (contact, seconds) = clips.contact(pair)?;
            Some((contact - at) * seconds)
        }
        _ => None,
    }
}

/// A duel's move: its name, pose and whether he lies flat.
fn fighting(
    clips: &Clips,
    model: usize,
    fight: Move,
    loops: f32,
    look: u8,
) -> Option<(u8, Pose, bool)> {
    let name = match fight {
        Move::Guard => key::IDLE,
        Move::Cheer => key::CHEER,
        Move::Swing { blow, .. } => key::SWING | (blow.unwrap_or(63) % 64) as u8,
        Move::Finish { .. } => key::FINISH,
        Move::Parry(_) => key::PARRY,
        Move::Block(_) => key::BLOCK,
        Move::Stagger(_) => key::STAGGER,
        Move::Down(_) => key::DOWN,
        Move::Kill { .. } => key::KILL,
        Move::Killed { .. } => key::KILLED,
    };
    let (pose, flat) = clips.fight(model, fight, loops, look)?;
    Some((name, pose, flat))
}

/// His legs' walk or run into `show`: both cycle at the same place in the
/// stride, which moves on by the ground he covers. `None` for a model that
/// can't walk.
fn gait(
    clips: &Clips,
    model: usize,
    s: &Soldier,
    block: &Block,
    told: &Told,
    motion: &mut Motion,
    show: &mut Show,
) -> Option<()> {
    let walk = clips.clip(model, Action::Walk)?;
    let run = clips.clip(model, Action::Run)?;
    let body = clips.gait(model);
    let goal = if block.routing {
        1.0
    } else if s.backing {
        0.0
    } else {
        // Hurrying to catch his place in the ranks up, a man runs too.
        let hurries =
            block.running || block.stance == Stance::Charging || s.speed > block.speed * 1.25 + 0.3;
        run_share(s.speed, body.height).min(if hurries { 1.0 } else { QUICK_STEP })
    };
    let share = motion.hurry(goal, told);
    let lerp = |a: f32, b: f32| a + (b - a) * share;
    let stride = lerp(body.walk, body.run);
    let most = CADENCE_CAP / lerp(walk.seconds(), run.seconds()) * told.dt;
    let way = if s.backing { -1.0 } else { 1.0 };
    let phase = motion.stride(way * s.speed * told.dt, stride, most);
    let (main, other, over) = if share <= 0.5 {
        (walk, run, share)
    } else {
        (run, walk, 1.0 - share)
    };
    show.key = key::GAIT;
    show.pose = main.round(phase);
    show.run = (over > 0.0 && !told.coarse).then(|| (other.round(phase), over));
    Some(())
}

/// `at` moved toward `goal` by `step` at most.
fn toward(at: f32, goal: f32, step: f32) -> f32 {
    at + (goal - at).clamp(-step, step)
}

/// A pose as last shown, with how much of it showed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Held {
    rows: [u16; 2],
    blend: u8,
    weight: u8,
}

impl Held {
    fn of(pose: Pose, weight: f32) -> Held {
        Held {
            rows: pose.rows,
            blend: (pose.blend * 255.0) as u8,
            weight: byte(weight),
        }
    }

    /// How much of it showed, 0 to 1.
    fn part(self) -> f32 {
        f32::from(self.weight) / 255.0
    }

    /// This pose as a layer showing `weight` of it on the joints `mask`
    /// covers; none at all when nothing was held.
    fn layer(self, weight: f32, mask: Mask) -> PoseLayer {
        let weight = byte(weight);
        if self.weight == 0 || weight == 0 {
            return PoseLayer::default();
        }
        PoseLayer {
            frames: self.rows,
            blend: self.blend,
            weight,
            mask: mask as u8,
            flags: 0,
        }
    }
}

fn byte(weight: f32) -> u8 {
    // Rounds without a library call: this runs for every man every frame.
    (weight.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// All of a man's pose as last shown: his whole body's move, the other gait
/// mixed into it, and his upper body's own move. 18 bytes, nothing in it
/// when he wasn't drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown {
    base: Held,
    run: Held,
    upper: Held,
}

impl Shown {
    /// The layers that show `weight` of his whole body's pose over another:
    /// its move and, unless `plain`, the gait mixed into it. Laid one after
    /// the other they come out in the parts they showed in.
    fn body(&self, weight: f32, plain: bool) -> [PoseLayer; 2] {
        let run = if plain { 0.0 } else { self.run.part() };
        [
            self.base
                .layer(weight * (1.0 - run) / (1.0 - weight * run), Mask::All),
            self.run.layer(weight * run, Mask::All),
        ]
    }

    /// The layers that show `weight` of the whole pose over another.
    pub fn over(&self, weight: f32) -> [PoseLayer; POSE_LAYERS] {
        let [base, run] = self.body(weight, false);
        let upper = self.upper.layer(weight * self.upper.part(), Mask::Upper);
        [base, run, upper]
    }
}

/// What a man shows this frame, before any fade.
#[derive(Clone, Copy, Debug)]
struct Show {
    /// Names the whole-body move: a change of it fades.
    key: u8,
    pose: Pose,
    /// The other gait mixed into the walk or run, and how much of it (half
    /// at most).
    run: Option<(Pose, f32)>,
    /// A move for the upper body alone: its name, pose and how much of it
    /// shows.
    upper: Option<(u8, Pose, f32)>,
    /// How long a change to this takes, in seconds (0 snaps).
    fade: f32,
}

impl Show {
    /// Move `key`, its pose still to be filled in.
    fn of(key: u8) -> Show {
        Show {
            key,
            pose: Pose {
                rows: [0; 2],
                blend: 0.0,
            },
            run: None,
            upper: None,
            fade: FADE,
        }
    }
}

/// When a move began to give way to the next, and how long it takes to go,
/// in seconds.
#[derive(Clone, Copy, Debug, Default)]
struct Fade {
    began: f32,
    takes: f32,
}

impl Fade {
    /// How much of it is left at `now`, 1 to 0.
    fn left(self, now: f32) -> f32 {
        if self.takes <= 0.0 {
            return 0.0;
        }
        (1.0 - (now - self.began) / self.takes).clamp(0.0, 1.0)
    }
}

/// What one man last showed, and where he is in his stride and his stance.
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    shown: Shown,
    /// The poses giving way, and the fades of his whole body's and of his
    /// upper body's.
    from: Shown,
    body: Fade,
    arms: Fade,
    /// When he was last drawn.
    drawn: f32,
    /// How far through his stride he is, in cycles, 0 to 1.
    phase: f32,
    /// How much of a run is in his gait, 0 to 1.
    run: f32,
    /// How much of his stance shows, and which one: the last he was in,
    /// while it goes.
    guard: f32,
    stance: Stance,
    /// The names of the moves his whole body and his upper body last played.
    keys: [u8; 2],
}

impl Default for Motion {
    fn default() -> Motion {
        Motion {
            shown: Shown::default(),
            from: Shown::default(),
            body: Fade::default(),
            arms: Fade::default(),
            drawn: f32::NEG_INFINITY,
            phase: 0.0,
            run: 0.0,
            guard: 0.0,
            stance: Stance::None,
            keys: [0; 2],
        }
    }
}

impl Motion {
    /// A man newly in this slot, `phase` of the way through his stride so
    /// that no two walk in step.
    pub fn new(phase: f32) -> Motion {
        Motion {
            phase,
            ..Motion::default()
        }
    }

    /// The same man in another slot. His loops run by his slot, so whatever
    /// he plays round and round jumps, and has to fade; a stride and a
    /// stance go on as they are.
    pub fn moved(mut self) -> Motion {
        if self.keys[0] != key::GAIT {
            self.keys[0] = 0;
        }
        if ![key::GUARD_UP, key::LEVELLED].contains(&self.keys[1]) {
            self.keys[1] = 0;
        }
        self
    }

    /// Whether he was drawn a moment before `now`, so that what he shows
    /// next follows on from what he showed.
    fn seen(&self, now: f32) -> bool {
        (0.0..=UNSEEN).contains(&(now - self.drawn))
    }

    /// Whether he walked or ran when last drawn.
    fn walked(&self) -> bool {
        self.keys[0] == key::GAIT
    }

    /// Break toward `goal` of a run (0 walking, 1 running), and return how
    /// much of one he is in now.
    fn hurry(&mut self, goal: f32, told: &Told) -> f32 {
        self.run = if self.walked() && self.seen(told.now) {
            toward(self.run, goal, told.dt / GAIT_EASE)
        } else {
            goal
        };
        self.run
    }

    /// Take up `stance`, or let go of the last one: its name, its pose and
    /// how much of it shows. `None` out of one, and for a model without the
    /// move for it.
    fn guard(
        &mut self,
        clips: &Clips,
        model: usize,
        stance: Stance,
        told: &Told,
    ) -> Option<(u8, Pose, f32)> {
        if stance != Stance::None {
            self.stance = stance;
        }
        let (name, action, depth, full) = match self.stance {
            Stance::None => return None,
            Stance::Guarded => (key::GUARD_UP, Action::Block, GUARD_DEPTH, 1.0),
            Stance::Braced => {
                let full = clips.brace(model);
                (key::GUARD_UP, Action::Block, GUARD_DEPTH, full)
            }
            Stance::Charging => (key::LEVELLED, Action::Attack, LEVELLED, 1.0),
        };
        let goal = if stance == Stance::None { 0.0 } else { full };
        self.guard = if self.seen(told.now) {
            toward(self.guard, goal, full * told.dt / STANCE_EASE)
        } else {
            goal
        };
        if self.guard <= 0.0 {
            self.stance = Stance::None;
            return None;
        }
        let clip = clips.clip(model, action).filter(|c| c.act != Act::Idle)?;
        Some((name, clip.at(depth), self.guard))
    }

    /// Walk `distance` tiles (negative: backwards) in a gait that covers
    /// `stride` tiles a cycle, but no faster than `most` cycles this frame;
    /// returns how far through the cycle he now is.
    fn stride(&mut self, distance: f32, stride: f32, most: f32) -> f32 {
        let cycles = (distance / stride.max(0.01)).clamp(-most, most);
        // `most` is well under a cycle, so one step of wrapping does; a
        // long step falls back to the general way.
        let phase = self.phase + cycles;
        self.phase = if (0.0..1.0).contains(&phase) {
            phase
        } else {
            phase.rem_euclid(1.0)
        };
        self.phase
    }

    /// The pose he last showed, if he was drawn a moment ago.
    pub fn last(&self, now: f32) -> Shown {
        if self.seen(now) {
            self.shown
        } else {
            Shown::default()
        }
    }

    /// Show `show` at `now`: the layers to play over its base pose. A model
    /// that is not `layered` (posed from bone rows) plays whole-body layers
    /// only, so it is given no upper body; `detail` off (the coarsest level)
    /// gives none at all and keeps no pose to fade from.
    fn show(
        &mut self,
        now: f32,
        show: &Show,
        layered: bool,
        detail: bool,
    ) -> [PoseLayer; POSE_LAYERS] {
        let mut layers = [PoseLayer::default(); POSE_LAYERS];
        let upper = show.upper.filter(|_| layered);
        let keys = [show.key, upper.map_or(0, |(name, ..)| name)];
        let was = std::mem::replace(&mut self.keys, keys);
        let seen = self.seen(now);
        self.drawn = now;
        if !detail || !seen {
            (self.body, self.arms) = Default::default();
            (self.from, self.shown) = Default::default();
        }
        if !detail {
            return layers;
        }
        let fade = Fade {
            began: now,
            takes: show.fade,
        };
        // A change in the middle of a fade goes on from whichever of the two
        // poses he mostly shows, at what it shows of it.
        if seen && keys[0] != was[0] {
            let left = self.from.base.part() * self.body.left(now);
            if left > 0.5 {
                self.from.base.weight = byte(left);
            } else {
                (self.from.base, self.from.run) = (self.shown.base, self.shown.run);
            }
            self.body = fade;
        }
        if seen && keys[1] != was[1] {
            let left = self.from.upper.part() * self.arms.left(now);
            if left > 0.5 {
                self.from.upper.weight = byte(left);
            } else {
                self.from.upper = self.shown.upper;
            }
            self.arms = fade;
        }
        let (body, arms) = (self.body.left(now), self.arms.left(now));
        let base = Held::of(show.pose, 1.0);
        // One plain move, as most men play: nothing to lay on it.
        if show.run.is_none() && upper.is_none() && body == 0.0 && arms == 0.0 {
            self.shown = Shown {
                base,
                ..Shown::default()
            };
            return layers;
        }
        let (body, old) = (body * self.from.base.part(), self.from.upper.part());
        self.shown = Shown {
            base,
            run: show.run.map_or(Held::default(), |(p, w)| Held::of(p, w)),
            // Out of nothing it fades in, over legs and arms that walk on;
            // under another upper body's move it is there from the first.
            upper: upper.map_or(Held::default(), |(_, p, w)| {
                Held::of(p, w * (1.0 - arms).max(old))
            }),
        };
        let upper = self.shown.upper;

        // The gaits mixed into the new move and into the old one take what
        // room the others leave: only a man changing legs and arms at once
        // goes without.
        let mut room = POSE_LAYERS
            - usize::from(body > 0.0)
            - usize::from(upper.weight > 0)
            - usize::from(arms * old > 0.0);
        let mut n = 0;
        let mut push = |layer: PoseLayer| {
            if layer.weight > 0 && n < POSE_LAYERS {
                layers[n] = layer;
                n += 1;
            }
        };
        if self.shown.run.weight > 0 && room > 0 {
            push(self.shown.run.layer(self.shown.run.part(), Mask::All));
            room -= 1;
        }
        if body > 0.0 {
            let [base, run] = self.from.body(body, room == 0);
            push(base);
            push(run);
        }
        push(upper.layer(upper.part(), Mask::Upper));
        push(self.from.upper.layer(arms * old, Mask::Upper));
        layers
    }
}

/// How late a volley may be before its men give up their draw, in seconds.
const VOLLEY_LATE: f32 = 0.3;

/// When a regiment's last volley left and the time between its volleys, so
/// that the next draw can end on its launch.
#[derive(Clone, Copy, Debug, Default)]
pub struct Volleys {
    handle: Option<RegimentHandle>,
    last: u32,
    every: u32,
}

impl Volleys {
    /// Regiment `handle`, which reloads in `reload` ticks, loosed at `tick`.
    /// Told of the same volley again, or an older one, this does nothing.
    pub fn loosed(&mut self, handle: RegimentHandle, tick: u32, reload: u32) {
        let same = self.handle == Some(handle);
        if same && tick <= self.last {
            return;
        }
        // The pace it has been keeping, when that looks like its reload:
        // haste and the like change it.
        let gap = tick - if same { self.last } else { 0 };
        let steady = same && gap * 5 >= reload * 3 && gap * 2 <= reload * 3;
        *self = Volleys {
            handle: Some(handle),
            last: tick,
            every: if steady { gap } else { reload },
        };
    }

    /// Where `handle` is in its shooting at `now` (in ticks): seconds since
    /// the launch it follows through, or (negative) until the one it draws
    /// for, expected only while it `keeps` shooting. `None` when it has
    /// loosed nothing yet.
    pub fn shot(&self, handle: RegimentHandle, now: f32, keeps: bool) -> Option<f32> {
        if self.handle != Some(handle) {
            return None;
        }
        let second = TICKS_PER_SECOND as f32;
        let since = (now - self.last as f32) / second;
        let every = self.every as f32 / second;
        // `now` trails the newest tick by up to one.
        if since < -0.1 {
            None
        } else if since <= every * 0.5 {
            Some(since.max(0.0))
        } else if keeps && since <= every + VOLLEY_LATE {
            Some((since - every).min(0.0))
        } else {
            None
        }
    }
}

/// How far through his shot clip (`seconds` long, loosing `release` of the
/// way through) a man is, `shot` seconds after the launch and `late` seconds
/// behind his regiment; `None` before he starts and once he is done.
pub fn shot_frame(shot: f32, late: f32, release: f32, seconds: f32) -> Option<f32> {
    let at = release + (shot - late) / seconds.max(0.1);
    (0.0..=1.0).contains(&at).then_some(at)
}

#[cfg(test)]
#[path = "motion_tests.rs"]
mod tests;
