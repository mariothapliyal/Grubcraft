//! The fallen: how they go down, lie, and sink away.

use gc_render::{POSE_LAYERS, PoseLayer};
use gc_sim::combat::{Blow, Outcome};
use gc_sim::{Mass, RegimentHandle};
use glam::Vec2;

use crate::fog::SeenBy;
use crate::models::down_depth;
use crate::motion::{FADE_REEL, Shown};
use crate::puppets::kills::{Act, Killing};
use crate::puppets::men::{Block, nth_of};
use crate::puppets::{
    BLOW_AT, CORPSE_SINK_SECONDS, DUEL_LEASH, FALL_GLANCE_LATE, FALL_GLANCE_SECONDS, LEASH_BOLD,
    MAX_IMPACTS, MAX_SINKING, NONE, Puppets, SLOTS, SWING_SECONDS, TOLD_KEEP, unit_hash,
};

/// A matched kill plays only when the two stand within the leash of its
/// reach, as the killer is warped onto it; a big body (cavalry, monsters)
/// and a hero on his own lunge forward onto it as far as the boldest man
/// strays, since one alone, a beast among men, keeps its foes further off
/// than the length of its kill. They step back no further than a man does.
const HEAVY_LUNGE: f32 = DUEL_LEASH + LEASH_BOLD;

/// Seconds the men of a regiment that gave itself up stand before they sink
/// away.
const YIELD_STAND_SECONDS: f32 = 3.0;

/// How far ahead a man who gave himself up "falls": never, in a match.
const NEVER_FALLS_SECONDS: f32 = 1.0e4;

/// An arrow that killed a soldier sticks in him anywhere within this much
/// of his length (along the way he lies) and of his width, in tiles.
const LODGED_ALONG: f32 = 0.5;

const LODGED_ASIDE: f32 = 0.2;

/// A man killed by a blow is driven back along it as he falls, by up to
/// this far in tiles for each step of how hard it hit him (see
/// [`Fallen::owner`]), over this many seconds from the moment it lands.
pub(super) const RECOIL: f32 = 0.15;

pub(super) const RECOIL_SECONDS: f32 = 0.35;

/// A man a much heavier man's blow or a charge kills is thrown instead
/// (see [`THROWN`]): this far back along the blow, in tiles, over this many
/// seconds, the first part of it in the air, rising this high, as he
/// turns over by this much, in radians (four tenths of a turn), one way or
/// the other ([`SPIN_LEFT`]).
pub(super) const THROW: f32 = 0.9;

const THROW_SECONDS: f32 = 0.6;

pub(super) const FLIGHT_SECONDS: f32 = 0.4;

const THROW_HEIGHT: f32 = 0.3;

pub(super) const THROW_TURN: f32 = 0.8 * core::f32::consts::PI;

/// The turn's cosine and sine, for a man who has come down.
const THROW_TURNED: Vec2 = Vec2::new(-0.809_017, 0.587_785);

pub(super) const HERO_BRANDISH: f32 = 1.0;

/// How fast a general may cover the ground to his blow (tiles a second),
/// the seconds he rests after brandishing before he takes another, and
/// how far off his man's line (radians) he comes in, beside him.
const HERO_STRIDE: f32 = 4.0;

const HERO_ASIDE: f32 = 0.5;

/// A soldier lying where he fell, as the puppets keep him: 52 bytes, so a
/// field of 32,768 of them is 1.7 MB.
#[derive(Clone, Copy, Debug)]
pub(super) struct Fallen {
    /// What he showed as he stood, to fade from, and when.
    from: Shown,
    laid: f32,
    pub(super) pos: Vec2,
    facing: Vec2,
    /// When he fell, in puppet time (later than now while he still stands,
    /// waiting for the killing blow).
    fell: f32,
    unit: u16,
    /// His player in the low bits, above [`RECOIL_SHIFT`] how hard the
    /// blow that killed him drove him back: 0 for none (arrows, and men who
    /// simply drop), 1 for a blow, 2 for a heavier man's, [`FINISHED`] for
    /// one finished where he lay; or [`THROWN`] for a man thrown by it, and
    /// [`SPIN_LEFT`] for which way he turns.
    owner: u8,
    look: u8,
    /// The matched kill he fell to, if any.
    pair: Option<u16>,
    pub(super) seen: SeenBy,
}

const RECOIL_SHIFT: u32 = 4;

/// [`Fallen::owner`]'s bit for a man thrown by the blow that killed him
/// (a much heavier man's, or a charge's): he tumbles through the air and
/// lands a way off, turned over; and the bit for turning to his left.
const THROWN: u8 = 1 << 6;

const SPIN_LEFT: u8 = 1 << 7;

/// [`Fallen::owner`]'s recoil step for a man killed lying down, knocked
/// off his feet: he lies as he was, and isn't driven anywhere.
const FINISHED: u8 = 3 << RECOIL_SHIFT;

/// How far through `seconds` `age` is, eased out: 0 before, 1 after.
fn ease_out(age: f32, seconds: f32) -> f32 {
    let f = (age / seconds).clamp(0.0, 1.0);
    1.0 - (1.0 - f) * (1.0 - f)
}

impl Fallen {
    fn player(&self) -> u8 {
        self.owner & ((1 << RECOIL_SHIFT) - 1)
    }

    /// Where he is `age` seconds after he fell, driven back (or thrown)
    /// along the blow from where it struck him, the way he faces (a thrown
    /// man turns over in the air) and how high he is off the ground (only
    /// while a thrown man flies).
    fn pose(&self, age: f32) -> (Vec2, Vec2, f32) {
        if self.owner & THROWN == 0 {
            let steps = (self.owner >> RECOIL_SHIFT) & 3;
            // A man finished where he lay isn't driven anywhere.
            if steps == 0 || steps == FINISHED >> RECOIL_SHIFT || age <= 0.0 {
                return (self.pos, self.facing, 0.0);
            }
            let back = RECOIL * f32::from(steps) * ease_out(age, RECOIL_SECONDS);
            return (self.pos - self.facing * back, self.facing, 0.0);
        }
        let pos = self.pos - self.facing * (THROW * ease_out(age, THROW_SECONDS));
        let left = self.owner & SPIN_LEFT != 0;
        let (turn, lift) = match age {
            _ if age <= 0.0 => return (self.pos, self.facing, 0.0),
            _ if age >= FLIGHT_SECONDS => (THROW_TURNED, 0.0),
            _ => {
                let f = age / FLIGHT_SECONDS;
                let turn = Vec2::from_angle(THROW_TURN * ease_out(age, FLIGHT_SECONDS));
                (turn, 4.0 * THROW_HEIGHT * f * (1.0 - f))
            }
        };
        let turn = if left {
            turn
        } else {
            Vec2::new(turn.x, -turn.y)
        };
        (pos, turn.rotate(self.facing), lift)
    }

    /// Whether he was killed lying down (see [`FINISHED`]).
    fn lying(&self) -> bool {
        self.owner & (THROWN | FINISHED) == FINISHED
    }

    /// Where he comes to rest.
    fn rest(&self) -> Vec2 {
        self.pose(f32::INFINITY).0
    }
}

/// A soldier lying where he fell.
#[derive(Clone, Copy, Debug)]
pub struct Corpse {
    /// His last pose as a man standing, fading into the fall: done before
    /// the blow of a matched kill lands.
    pub from: [PoseLayer; POSE_LAYERS],
    pub pos: Vec2,
    pub facing: Vec2,
    /// Where he comes to rest, and facing which way, once his fall (and any
    /// throw or recoil) is over.
    pub rest: Vec2,
    pub rest_facing: Vec2,
    pub rest_lift: f32,
    pub owner: u8,
    pub unit: u16,
    /// His look, as he had it standing ([`super::Soldier::look`]).
    pub look: u8,
    /// How high he is off the ground, in tiles: a man thrown by the blow
    /// that killed him, in the air.
    pub lift: f32,
    /// Seconds since he fell; negative while he still stands, waiting for
    /// the killing blow.
    pub age: f32,
    /// How far it has sunk into the ground, from 0 (lying on it) to 1 (gone),
    /// once it is the oldest on a full field and makes room for a new one.
    pub sink: f32,
    /// Killed lying down, knocked off his feet: he lies as he was, in the
    /// last of his death move.
    pub lying: bool,
    /// The matched kill he fell to (as for [`super::Move::Kill`]): he plays its
    /// victim's half, which starts with his killer's, `age` + its contact
    /// seconds ago. `None` for his own death.
    pub kill: Option<u16>,
    /// He gave himself up and was not killed: he stands, then sinks away.
    /// Not a body: no crows, no dirt, not counted among the dead.
    pub yielded: bool,
    /// The sides that have seen him lie there (see [`Puppets::look`]).
    pub seen: SeenBy,
}

/// An arrow that has just killed a soldier and stays in his body: where it
/// stuck, and the way it flew.
#[derive(Clone, Copy, Debug)]
pub struct Lodged {
    pub pos: Vec2,
    pub dir: Vec2,
}

/// What a soldier's blow did, for the sparks and wounds the game shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// Turned aside on a weapon.
    Parried,
    /// Taken on a shield.
    Blocked,
    /// It got through and staggered him.
    Wounded,
    /// It crushed through and knocked him down.
    Crushed,
    /// It killed him.
    Killed,
}

/// A blow landing on a soldier, told once as it lands (`Puppets::drain_impacts`).
#[derive(Clone, Copy, Debug)]
pub struct Impact {
    /// Where it landed on the ground plane, and the way it travelled.
    pub pos: Vec2,
    pub dir: Vec2,
    pub hit: Hit,
    /// The unit type of the man struck.
    pub victim: u16,
    /// The unit type of the man who struck him.
    pub striker: u16,
}

impl Puppets {
    /// Arrows from a volley flying along `dir` killed `lost` of regiment
    /// `target`'s soldiers; the first that fall in the next update each keep
    /// an arrow in them (see [`Puppets::drain_lodged`]).
    pub fn shot_down(&mut self, target: RegimentHandle, dir: Vec2, lost: u16) {
        let r = target.index as usize;
        if lost > 0 && self.owner[r] == Some(target) {
            self.shot[r] = self.shot[r].saturating_add(lost.min(u16::from(u8::MAX)) as u8);
            self.shot_dir[r] = dir;
        }
    }

    /// A melee blow the simulation struck (`World::blows`): the striker
    /// takes its target as his man, his next swing wounds him or is turned
    /// aside as the blow was, and a man it killed is the one who falls, to
    /// his blow. Call for each tick's blows, in order.
    pub fn struck(&mut self, b: &Blow) {
        let (s, r) = (b.striker.index as usize, b.target.index as usize);
        let striker = if self.owner[s] == Some(b.striker) {
            (s * SLOTS + b.striker_slot as usize) as u32
        } else {
            NONE
        };
        match b.outcome {
            Outcome::Killed { men } if self.owner[r] == Some(b.target) => {
                if striker != NONE {
                    // His killing blow is played; what he struck before is done.
                    self.told[striker as usize] = None;
                }
                if self.slain.len() + usize::from(men) > self.slain.capacity() {
                    // Kills for regiments since gone that never fell here.
                    let owner = &self.owner;
                    self.slain
                        .retain(|&(h, ..)| owner[h.index as usize] == Some(h));
                }
                // The first falls to the blow; any more who step up into
                // his place go down with him.
                for m in 0..men {
                    if self.slain.len() < self.slain.capacity() {
                        let by = if m == 0 { striker } else { NONE };
                        self.slain.push((b.target, b.target_slot, by));
                    }
                }
            }
            _ if striker != NONE && self.owner[r] == Some(b.target) => {
                let target = (r * SLOTS + b.target_slot as usize) as u32;
                self.partner[striker as usize] = target;
                self.paired[s] = true;
                let told = &mut self.told[striker as usize];
                // Two blows before his next swing: it shows the wound, if
                // either drew blood on that man.
                let bled =
                    told.is_some_and(|(t, w, at)| w && t == target && self.time - at <= TOLD_KEEP);
                *told = Some((target, b.outcome == Outcome::Wounded || bled, self.time));
            }
            _ => {}
        }
    }

    /// The blows that landed since the last call, for sparks and wounds.
    pub fn drain_impacts(&mut self) -> impl Iterator<Item = Impact> + '_ {
        let now = self.time;
        let due = self.impacts.extract_if(.., |&mut (when, _)| when <= now);
        self.ready.extend(due.map(|(_, i)| i));
        self.ready.drain(..)
    }

    /// Note that `striker`'s blow lands on `victim` (puppet indices) at
    /// `when`, doing `hit`.
    pub(super) fn impact(&mut self, when: f32, striker: usize, victim: usize, hit: Hit) {
        // A full queue keeps the kills, the blows most worth showing, by
        // giving up a lesser blow for one.
        let room = if self.impacts.len() < MAX_IMPACTS {
            Some(self.impacts.len())
        } else if hit == Hit::Killed {
            self.impacts.iter().position(|(_, i)| i.hit != Hit::Killed)
        } else {
            None
        };
        let Some(slot) = room else {
            return;
        };
        let dir = (self.pos[victim] - self.pos[striker]).normalize_or(self.facing[striker]);
        let told = (
            when,
            Impact {
                pos: self.pos[victim] - dir * 0.2,
                dir,
                hit,
                victim: self.unit[victim / SLOTS],
                striker: self.unit[striker / SLOTS],
            },
        );
        match self.impacts.get_mut(slot) {
            Some(old) => *old = told,
            None => self.impacts.push(told),
        }
    }

    /// The arrows that stuck in soldiers who fell since the last call.
    pub fn drain_lodged(&mut self) -> impl Iterator<Item = Lodged> + '_ {
        self.lodged.drain(..)
    }

    /// Regiment `h` was wiped out: its last soldiers (the ones its final
    /// update never saw fall, as the regiment is gone from the simulation
    /// before the next one) drop where they stood. A regiment that is gone
    /// for any other reason, taken off the field by the player, leaves
    /// nobody. Tells whose it was, if it had been on the field.
    pub fn wiped(&mut self, h: RegimentHandle) -> Option<u8> {
        let r = h.index as usize;
        if self.owner[r] != Some(h) {
            return None;
        }
        let base = r * SLOTS;
        for k in 0..(self.models[r] as usize).min(SLOTS) {
            let fallen = Fallen {
                from: self.motion[base + k].last(self.time),
                laid: self.time,
                pos: self.pos[base + k],
                facing: self.facing[base + k],
                fell: self.time,
                unit: self.unit[r],
                owner: self.player[r],
                look: self.looks[base + k],
                pair: None,
                seen: SeenBy::default(),
            };
            self.lay(fallen);
            self.lodge(h, k, &fallen);
        }
        self.owner[r] = None;
        self.models[r] = 0;
        self.shot[r] = 0;
        self.slain.retain(|&(s, ..)| s != h);
        Some(self.player[r])
    }

    /// Regiment `h` gave itself up (see `gc_sim::prisoners`): its men stand
    /// where they are for [`YIELD_STAND_SECONDS`], then sink away, if the
    /// viewer `seen` them; nobody lies dead.
    pub fn surrendered(&mut self, h: RegimentHandle, seen: bool) {
        let r = h.index as usize;
        if self.owner[r] != Some(h) {
            return;
        }
        let base = r * SLOTS;
        for k in 0..(self.models[r] as usize).min(SLOTS) {
            if !seen || self.sinking.len() >= MAX_SINKING {
                break;
            }
            // Never falling: the blow he waits for never comes.
            let man = Fallen {
                from: self.motion[base + k].last(self.time),
                laid: self.time,
                pos: self.pos[base + k],
                facing: self.facing[base + k],
                fell: self.time + NEVER_FALLS_SECONDS,
                unit: self.unit[r],
                owner: self.player[r],
                look: self.looks[base + k],
                pair: None,
                seen: SeenBy::default(),
            };
            self.sinking.push((man, self.time + YIELD_STAND_SECONDS));
        }
        self.owner[r] = None;
        self.models[r] = 0;
        self.shot[r] = 0;
        self.slain.retain(|&(s, ..)| s != h);
    }

    /// If an arrow of regiment `h`'s last volley is still to find a man,
    /// it stays in `fallen` (its `k`th to fall), somewhere along his length
    /// and a little to one side.
    fn lodge(&mut self, h: RegimentHandle, k: usize, fallen: &Fallen) {
        let r = h.index as usize;
        if self.shot[r] == 0 {
            return;
        }
        self.shot[r] -= 1;
        let along = unit_hash(h, k, 11) - 0.5;
        let aside = unit_hash(h, k, 12) - 0.5;
        let side = Vec2::new(-fallen.facing.y, fallen.facing.x);
        // In his body where it comes to rest.
        let at = fallen.rest();
        self.lodged.push(Lodged {
            pos: at + fallen.facing * (along * LODGED_ALONG) + side * (aside * LODGED_ASIDE),
            dir: self.shot_dir[r],
        });
    }

    /// Lay a soldier on the field. When it is full the oldest sinks away to
    /// make room.
    fn lay(&mut self, fallen: Fallen) {
        if self.corpses.len() < self.corpse_capacity {
            self.corpses.push(fallen);
            return;
        }
        let oldest = core::mem::replace(&mut self.corpses[self.next_corpse], fallen);
        self.next_corpse = (self.next_corpse + 1) % self.corpse_capacity;
        if self.sinking.len() < MAX_SINKING {
            self.sinking.push((oldest, self.time));
        }
    }

    /// Soldiers lost since last frame fall where they stand, and the soldier
    /// from the emptied last slot takes the place of each and walks up to
    /// fill the gap. A man the simulation's blows killed (see
    /// [`Puppets::struck`]) is the one who falls, to his striker's killing
    /// blow. For other losses the men who fall are the ones fighting: a
    /// front-rank soldier (any soldier, for a block under arrows), in melee
    /// one locked in a duel if any are, whose man swings the killing blow;
    /// a man struck down stands until the blow lands. A champion who has
    /// lost his duel falls to the other's last blow; one still fighting is
    /// never taken from the ranks.
    pub(super) fn fall(&mut self, block: &Block, owner: u8, models: usize) {
        let r = block.handle.index as usize;
        let base = r * SLOTS;
        let before = (self.models[r] as usize).min(SLOTS);
        let files = block.files.clamp(1, block.models.max(1)) as usize;
        for gone in (models..before).rev() {
            let pool = if block.engaged {
                files.min(gone + 1)
            } else {
                gone + 1
            };
            let roll = unit_hash(block.handle, gone, self.time.to_bits());
            let slain = self.slain_champion(r);
            // The next man the simulation's blows killed, unless it is the
            // champion's turn to fall.
            let blow = slain
                .is_none()
                .then(|| self.slain.iter().position(|&(h, ..)| h == block.handle))
                .flatten()
                .map(|n| self.slain.remove(n));
            let champion = self.champion_of(r).map(|(_, _, c)| c);
            let out = |k: usize| champion == Some(base + k);
            let blow = blow.filter(|&(_, k, _)| usize::from(k) <= gone && !out(usize::from(k)));
            // Best a man and his partner fighting each other, then any man
            // with a partner, else anyone not out as a champion.
            let partner = |k: usize| self.partner[base + k] as usize;
            let pick = slain
                .map(|(champion, _)| champion - base)
                .or(blow.map(|(_, k, _)| usize::from(k)))
                .or_else(|| {
                    nth_of(pool, roll, |k| {
                        partner(k) != NONE as usize && self.partner[partner(k)] as usize == base + k
                    })
                })
                .or_else(|| nth_of(pool, roll, |k| partner(k) != NONE as usize && !out(k)))
                .or_else(|| nth_of(pool, roll, |k| !out(k)))
                .unwrap_or(gone);
            let (victim, last) = (base + pick, base + gone);
            let killer = match (slain, blow) {
                // No blow of a hurried match is seen: its men are not yet
                // where they fell.
                _ if self.hurried => NONE as usize,
                (Some((_, killer)), _) => killer,
                (None, Some((.., by))) if by != NONE => by as usize,
                _ => self.partner[victim] as usize,
            };
            // The matched kill he falls to, if his killer starts one now.
            let mut paired = None;
            // Knocked off his feet and down: he dies where he lies, and his
            // killer stands over him to finish him.
            let lying = slain.is_none()
                && matches!(self.acting(victim), Some((Act::Down, f)) if down_depth(f) > 0.5);
            let salt = self.time.to_bits() ^ 16;
            // His general, near, takes the blow from his man, coming in
            // beside him, with a matched kill if the two have one: if he can
            // get there by the time it lands.
            let hero = (slain.is_none() && killer != NONE as usize)
                .then(|| self.hero_for(killer, victim))
                .flatten()
                .and_then(|gi| {
                    let kr = gi / SLOTS;
                    let roll = unit_hash(block.handle, pick, salt);
                    let pair = (!lying)
                        .then(|| self.kills.pick(self.unit[kr], block.unit, roll))
                        .flatten();
                    let (gap, lands) = match pair {
                        Some((_, k)) => (k.reach, k.contact * k.seconds),
                        None if lying => {
                            let unit = self.unit[kr];
                            let seconds = self.kills.finisher(unit).map_or(SWING_SECONDS, |f| f.1);
                            (self.kills.finish_gap(unit), BLOW_AT * seconds)
                        }
                        None => (self.duel_gap(kr, block), BLOW_AT * SWING_SECONDS),
                    };
                    let spot = self.strike_spot(kr, victim, lying);
                    let toward = (self.pos[gi] - spot).normalize_or(Vec2::Y);
                    let man = self.pos[killer] - spot;
                    let away = if toward.perp_dot(man) > 0.0 {
                        -1.0
                    } else {
                        1.0
                    };
                    let from = if gi == killer {
                        toward
                    } else {
                        Vec2::from_angle(HERO_ASIDE * away).rotate(toward)
                    };
                    let way = self.pos[gi].distance(spot + from * gap);
                    (way <= HERO_STRIDE * lands).then_some((gi, pair, from))
                });
            let killer = hero.map_or(killer, |(gi, ..)| gi);
            let blow_in = if killer == NONE as usize {
                None
            } else if slain.is_some() {
                // The other champion's last blow has landed, as their matched
                // kill's has if they play one: he lies as its half goes on.
                match self.duel.and_then(|d| Some((d.killing()?.0, d.blow_in()))) {
                    Some((pair, blow_in)) => {
                        paired = Some(pair);
                        Some(blow_in)
                    }
                    None => Some(0.0),
                }
            } else {
                match self.acting(killer) {
                    // His man is reeling or down and can't strike: he just
                    // drops.
                    Some((act, _)) if act.reels() => None,
                    // His man is already swinging a killing blow: he falls to
                    // it too.
                    Some((Act::Kill, f)) if self.kill_lands_in(killer, f) > 0.0 => {
                        // Unless one is on the ground and the blow is
                        // aimed at a standing man, or the other way about:
                        // then he just drops.
                        (self.killing[killer].finish == lying)
                            .then(|| self.kill_lands_in(killer, f))
                    }
                    // He is playing out a matched kill (or a finisher)
                    // that has landed: this man just drops, rather than cut
                    // it short.
                    Some((Act::Kill, _)) if self.kill_timing(killer).is_some() => None,
                    _ => {
                        self.act[killer] = (Act::Kill, self.time);
                        // He steps in to strike where his man stands, at
                        // the distance the two keep, or the matched kill's
                        // reach when they play one: only a man of the front
                        // rank, who can close to that reach from where he
                        // stands (one behind strikes from his place).
                        let kr = killer / SLOTS;
                        let apart = self.pos[killer].distance(self.pos[victim]);
                        let front = hero.is_some() || killer % SLOTS < self.front(kr);
                        let lunge = match self.fighter[kr].mass {
                            Mass::Heavy => HEAVY_LUNGE,
                            _ if self.models[kr] == 1 => HEAVY_LUNGE,
                            _ => DUEL_LEASH,
                        };
                        let pair = match hero {
                            Some((_, pair, _)) => pair,
                            None => (!lying && front)
                                .then(|| {
                                    let roll = unit_hash(block.handle, pick, salt);
                                    self.kills.pick(self.unit[kr], block.unit, roll)
                                })
                                .flatten()
                                .filter(|&(_, k)| {
                                    (-DUEL_LEASH..=lunge).contains(&(apart - k.reach))
                                }),
                        };
                        let gap = match pair {
                            Some((_, k)) => k.reach,
                            None if lying => self.kills.finish_gap(self.unit[kr]),
                            None => self.duel_gap(kr, block),
                        };
                        self.killing[killer] = Killing {
                            spot: self.strike_spot(kr, victim, lying),
                            gap,
                            pair,
                            finish: lying,
                            front,
                            from: hero.map_or(Vec2::ZERO, |(.., from)| from),
                            strike: lying
                                .then(|| self.kills.finisher(self.unit[kr]))
                                .flatten()
                                .map(|(_, seconds)| {
                                    let seed = unit_hash(block.handle, pick, salt ^ 1);
                                    (seconds, (seed * u32::MAX as f32) as u32)
                                }),
                        };
                        if hero.is_some() {
                            let length = self
                                .kill_timing(killer)
                                .map_or(Act::Kill.seconds(), |k| k.seconds);
                            self.brandish[killer] = self.time + length + HERO_BRANDISH;
                        }
                        paired = pair.map(|(id, _)| id);
                        Some(self.kill_lands_in(killer, 0.0))
                    }
                }
            };
            let (fell, facing) = match blow_in {
                Some(wait) if lying => (self.time + wait, self.facing[victim]),
                Some(wait) => (
                    self.time + wait,
                    (self.pos[killer] - self.pos[victim]).normalize_or(self.facing[victim]),
                ),
                None => (self.time, self.facing[victim]),
            };
            // A blow drives him back as he falls, a heavier man's further,
            // and a much heavier man's or a charge's throws him; a matched
            // kill plays his fall itself.
            let driven = match blow_in {
                _ if lying => FINISHED,
                _ if paired.is_some() => 0,
                Some(_) => {
                    let kr = killer / SLOTS;
                    let outweighs = self.fighter[kr].outweighs(&self.fighter[r], true);
                    let charging = (block.ploughed_by)
                        .filter(|_| block.ploughed > 0.0)
                        .is_some_and(|h| self.owner[kr] == Some(h));
                    if outweighs >= 2.0 || charging {
                        let left = unit_hash(block.handle, pick, self.time.to_bits() ^ 17) < 0.5;
                        THROWN | if left { SPIN_LEFT } else { 0 }
                    } else {
                        (1 + outweighs as u8) << RECOIL_SHIFT
                    }
                }
                None => 0,
            };
            let fallen = Fallen {
                from: self.motion[victim].last(self.time),
                laid: self.time,
                pos: self.pos[victim],
                facing,
                fell,
                unit: block.unit,
                owner: {
                    debug_assert!(owner < 1 << RECOIL_SHIFT, "player {owner}");
                    owner | driven
                },
                look: self.looks[victim],
                pair: paired,
                seen: SeenBy::default(),
            };
            self.lay(fallen);
            // Men already looking at one man keep to him.
            let since = self.time - self.last_fall[r].1;
            if !(0.0..FALL_GLANCE_SECONDS + FALL_GLANCE_LATE).contains(&since) {
                self.last_fall[r] = (fallen.pos, fell);
            }
            if blow_in.is_some() {
                self.impact(fell, killer, victim, Hit::Killed);
            }
            if fell <= self.time {
                self.lodge(block.handle, gone, &fallen);
            }
            self.pos[victim] = self.pos[last];
            self.vel[victim] = self.vel[last];
            self.facing[victim] = self.facing[last];
            self.act[victim] = self.act[last];
            self.act[last] = (Act::None, 0.0);
            self.killing[victim] = self.killing[last];
            self.reeling[victim] = self.reeling[last];
            self.reeling[last] = f32::NEG_INFINITY;
            self.looks[victim] = self.looks[last];
            self.motion[victim] = self.motion[last].moved();
            self.glance[victim] = self.glance[last];
            self.brandish[victim] = self.brandish[last];
            self.brandish[last] = f32::NEG_INFINITY;
            // Whoever steps into the gap finds a new man, so the blows he
            // struck from the last slot are done with.
            // Blows told on whoever stood in either slot are not his.
            self.filled[victim] = self.time;
            self.filled[last] = self.time;
            self.told[victim] = None;
            self.told[last] = None;
            // Whoever steps into the gap finds his own man next frame.
            self.partner[victim] = NONE;
            self.partner[last] = NONE;
            if let Some(d) = &mut self.duel {
                for c in &mut d.champion {
                    if *c == victim as u32 {
                        *c = NONE;
                    } else if *c == last as u32 {
                        // A champion in the last slot moved into the gap.
                        *c = victim as u32;
                    }
                }
            }
        }
    }

    /// The champion of regiment `r` who has lost his duel and is due to
    /// fall, and the champion who killed him: (puppet, killer puppet).
    fn slain_champion(&self, r: usize) -> Option<(usize, usize)> {
        let d = self.duel.as_ref()?;
        let c = &d.challenge;
        let w = c.winner? as usize;
        let lost = d.champion[1 - w];
        (c.abandoned.is_none()
            && c.champions[1 - w].index as usize == r
            && lost != NONE
            && d.now >= c.ends() as f32 - 1.0)
            .then_some((lost as usize, d.champion[w] as usize))
    }

    /// Every fallen soldier still on the field, those making room for newer
    /// ones last.
    pub fn corpses(&self) -> impl Iterator<Item = Corpse> + '_ {
        let corpse = move |f: &Fallen, sink: f32| {
            let age = self.time - f.fell;
            let (pos, facing, lift) = f.pose(age);
            let (rest, rest_facing, rest_lift) = f.pose(f32::INFINITY);
            let fade = if f.pair.is_some() {
                FADE_REEL.min(f.fell - f.laid)
            } else {
                FADE_REEL
            };
            let since = self.time - f.laid;
            Corpse {
                // Long dead, as most of them are, he has nothing to fade.
                from: if since < fade {
                    f.from.over(1.0 - since / fade)
                } else {
                    Default::default()
                },
                pos,
                facing,
                rest,
                rest_facing,
                rest_lift,
                lift,
                owner: f.player(),
                unit: f.unit,
                look: f.look,
                age,
                sink,
                kill: f.pair,
                lying: f.lying(),
                yielded: -age > NEVER_FALLS_SECONDS / 2.0,
                seen: f.seen,
            }
        };
        self.corpses.iter().map(move |f| corpse(f, 0.0)).chain(
            self.sinking.iter().map(move |(f, from)| {
                corpse(f, ((self.time - from) / CORPSE_SINK_SECONDS).max(0.0))
            }),
        )
    }

    /// How many fallen soldiers are on the field, sinking ones included.
    pub fn corpse_count(&self) -> usize {
        self.corpses.len() + self.sinking.len()
    }
}
