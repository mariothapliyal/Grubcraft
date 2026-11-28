//! Stage 0 of option C, every soldier a body (see the plan in
//! docs/28-soldier-combat.md, stage 7): a measure only. With `--bodies`,
//! each tick after the simulation's own, the men of every regiment near a
//! fight are moved as bodies beside it (steered to their slots, pushed
//! apart from any body they overlap, friend or foe, by weight, and paired
//! with the nearest enemy in reach), and the time this takes is reported.
//! Nothing here feeds back into the battle: the world plays as recorded.
//!
//! The maths is the simulation's own fixed point, and the men are worked
//! through in a fixed order, as the real thing would have to be, so the
//! cost measured is the cost it would have.

use std::time::Instant;

use gc_fixed::{Fx, FxVec2};
use gc_sim::formation::{MAX_MODELS, local_to_world, slot_offset};
use gc_sim::{Mass, World};

/// An enemy this near (tiles, past both blocks' half sizes) wakes a regiment.
const WAKE_GAP: i32 = 4;
/// Ticks a regiment stays awake after the last reason to be.
const STAY_AWAKE: u16 = 60;
/// Size of a cell of the body hash, tiles.
const CELL: i32 = 1;
/// How far a man reaches for an enemy to fight, past both bodies, tiles/16.
const REACH_16THS: i32 = 12;

#[derive(Clone, Copy, Default)]
struct Body {
    pos: FxVec2,
    vel: FxVec2,
}

#[derive(Default)]
pub struct Bodies {
    /// By regiment slot: ticks left awake (0: asleep).
    awake: Vec<u16>,
    /// By regiment slot and soldier: `MAX_MODELS` a regiment.
    bodies: Vec<Body>,
    /// This tick's awake bodies: (regiment slot, soldier, owner, radius raw,
    /// weight).
    live: Vec<(u32, u16, u8, i32, i32)>,
    /// The men who may touch another regiment's, sorted by the 1-tile cell
    /// they stand in: their cells, as `live` entries, and positions.
    cells: Vec<u32>,
    sorted: Vec<(u32, u16, u8, i32, i32)>,
    grid_w: i32,
    /// Regiments this tick: (slot, owner, centre, half size raw).
    regs: Vec<(u32, u8, FxVec2, i32)>,
    coarse_head: Vec<u32>,
    coarse_next: Vec<u32>,
    /// Whether owner a fights owner b, by a * 16 + b.
    foes: Vec<bool>,
    /// Positions of the `sorted` men (copied in from `bodies` and back, so
    /// the pair loop walks memory in order).
    pos: Vec<FxVec2>,
    /// Sort keys (cell, then `live` index) for this tick's `sorted`.
    order: Vec<(u64, FxVec2)>,
    /// By `sorted` index: an enemy body is in his reach.
    found: Vec<bool>,
    /// Time each tick's bodies took, us.
    pub times_us: Vec<f64>,
    /// Seconds in all spent waking, steering, sorting and pairing.
    parts: [f64; 4],
    /// Pairs of bodies found overlapping and pushed apart, and men looked at
    /// for pairs, over the whole run.
    touching: u64,
    visits: u64,
    /// `GC_BODIES_ALL=1`: every man a body all the time, to see what that
    /// would cost.
    everyone: bool,
    /// By regiment slot: another block is within a tile of it this tick.
    touch: Vec<bool>,
    pub most_awake: (usize, u32),
    pub most_pairs: u64,
    pub most_fighting: u32,
    pub ticks: u32,
}

const NONE: u32 = u32::MAX;
/// Ticks between a regiment's looks for enemies near enough to wake it.
const LOOK_EVERY: usize = 4;

/// The share of a push the first man takes, by his weight (1, 2 or 4) times
/// five plus the other's: the other's weight over both.
const SHARE: [Fx; 25] = {
    let mut t = [Fx::ZERO; 25];
    let ws = [1, 2, 4];
    let mut a = 0;
    while a < 3 {
        let mut b = 0;
        while b < 3 {
            t[(ws[a] * 5 + ws[b]) as usize] = Fx::from_ratio(ws[b], ws[a] + ws[b]);
            b += 1;
        }
        a += 1;
    }
    t
};
const COARSE: i32 = 16;

fn weight(m: Mass) -> i32 {
    match m {
        Mass::Light => 1,
        Mass::Medium => 2,
        Mass::Heavy => 4,
    }
}

impl Bodies {
    pub fn new(map_tiles: i32) -> Bodies {
        let w = map_tiles / CELL + 2;
        let cw = map_tiles / COARSE + 2;
        Bodies {
            foes: vec![false; 256],
            everyone: std::env::var_os("GC_BODIES_ALL").is_some(),
            grid_w: w,
            coarse_head: vec![NONE; (cw * cw) as usize],
            ..Bodies::default()
        }
    }

    /// Heap the probe holds, bytes.
    pub fn bytes(&self) -> usize {
        self.awake.capacity() * 2
            + self.bodies.capacity() * core::mem::size_of::<Body>()
            + self.live.capacity() * 24
            + self.cells.capacity() * 4
            + self.sorted.capacity() * 16
            + self.order.capacity() * 16
            + self.found.capacity()
            + self.regs.capacity() * 20
            + self.pos.capacity() * 8
            + (self.coarse_head.capacity() + self.coarse_next.capacity()) * 4
    }

    fn cell_of(&self, p: FxVec2, size: i32) -> Option<(i32, i32)> {
        let (x, y) = (p.x.floor_int() / size + 1, p.y.floor_int() / size + 1);
        let w = if size == COARSE {
            (self.grid_w - 2) * CELL / COARSE + 2
        } else {
            self.grid_w
        };
        (x >= 0 && y >= 0 && x < w && y < w).then_some((x, y))
    }

    pub fn step(&mut self, world: &World) {
        let units = world.units();
        let cap = world.regiments.capacity();
        if self.awake.len() < cap {
            self.awake.resize(cap, 0);
            self.touch.resize(cap, false);
            self.bodies
                .resize(cap * MAX_MODELS as usize, Body::default());
        }
        let cw = (self.grid_w - 2) * CELL / COARSE + 2;
        for a in 0..16u8 {
            for b in 0..16u8 {
                self.foes[usize::from(a) * 16 + usize::from(b)] = a != b && world.hostile(a, b);
            }
        }

        let t0 = Instant::now();
        // Which regiments are near an enemy: a coarse hash of centres.
        self.regs.clear();
        self.coarse_next.clear();
        for r in world.regiments.iter() {
            let u = &units[r.unit as usize];
            let (w, d) = u.block_size_in(r.formation, r.files, r.models);
            let half = w.max(d).raw() / 2;
            self.regs.push((r.handle.index, r.owner, r.position, half));
            self.coarse_next.push(NONE);
            let n = (self.regs.len() - 1) as u32;
            if let Some((x, y)) = self.cell_of(r.position, COARSE) {
                let c = (y * cw + x) as usize;
                self.coarse_next[n as usize] = self.coarse_head[c];
                self.coarse_head[c] = n;
            }
        }
        for (n, r) in world.regiments.iter().enumerate() {
            let (slot, owner, pos, half) = self.regs[n];
            let mut wake = self.everyone || r.engaged || r.charge > 0 || r.ploughed > 0;
            // Whether any other block comes within a tile of his: only then
            // can his men touch another regiment's.
            let mut touch = self.touch[slot as usize];
            // The look round is staggered, a quarter of the regiments a tick.
            let look = (self.ticks as usize + n).is_multiple_of(LOOK_EVERY);
            if look {
                touch = false;
            }
            if look && let Some((cx, cy)) = self.cell_of(pos, COARSE) {
                for y in cy - 1..=cy + 1 {
                    for x in cx - 1..=cx + 1 {
                        if x < 0 || y < 0 || x >= cw || y >= cw {
                            continue;
                        }
                        let mut m = self.coarse_head[(y * cw + x) as usize];
                        while m != NONE {
                            let (s2, o2, p2, h2) = self.regs[m as usize];
                            m = self.coarse_next[m as usize];
                            if s2 == slot {
                                continue;
                            }
                            let sq = (p2 - pos).length_sq_raw();
                            let near = i64::from(half + h2) + i64::from(Fx::ONE.raw());
                            touch |= sq < (near * near) as u64;
                            if self.foes[usize::from(owner) * 16 + usize::from(o2)] {
                                let gap =
                                    i64::from(half + h2) + i64::from(Fx::from_int(WAKE_GAP).raw());
                                wake |= sq < (gap * gap) as u64;
                            }
                        }
                    }
                }
            }
            self.touch[slot as usize] = touch;
            let s = slot as usize;
            if wake {
                if self.awake[s] == 0 {
                    // Wakes: his men stand on their slots.
                    let u = &units[r.unit as usize];
                    let (fs, rs) = u.spacing(r.formation);
                    for k in 0..r.models {
                        let p = local_to_world(
                            r.position,
                            r.facing,
                            slot_offset(k, r.files, r.models, fs, rs),
                        );
                        self.bodies[s * MAX_MODELS as usize + k as usize] = Body {
                            pos: p,
                            vel: FxVec2::ZERO,
                        };
                    }
                }
                self.awake[s] = STAY_AWAKE;
            } else if self.awake[s] > 0 {
                self.awake[s] -= 1;
            }
        }
        for &(_, _, p, _) in &self.regs {
            if let Some((x, y)) = self.cell_of(p, COARSE) {
                self.coarse_head[(y * cw + x) as usize] = NONE;
            }
        }

        self.parts[0] += t0.elapsed().as_secs_f64();
        let t0 = Instant::now();
        // Steer every awake man to his slot.
        self.live.clear();
        let damp = Fx::from_ratio(3, 4);
        let pull = Fx::from_ratio(1, 8);
        for r in world.regiments.iter() {
            let s = r.handle.index as usize;
            if self.awake[s] == 0 {
                continue;
            }
            let u = &units[r.unit as usize];
            let (fs, rs) = u.spacing(r.formation);
            let radius = (fs.min(rs) * 2 / 5).raw();
            let top = u.speed * 2 / gc_sim::TICKS_PER_SECOND as i32;
            for k in 0..r.models {
                let b = &mut self.bodies[s * MAX_MODELS as usize + k as usize];
                let want = local_to_world(
                    r.position,
                    r.facing,
                    slot_offset(k, r.files, r.models, fs, rs),
                );
                let mut v = b.vel * damp + (want - b.pos) * pull;
                let len = v.length();
                if len > top && len.raw() > 0 {
                    v = v * (top / len);
                }
                b.vel = v;
                b.pos += v;
                self.live
                    .push((s as u32, k, r.owner, radius, weight(u.mass)));
            }
        }
        let awake = self.live.len();
        if awake > self.most_awake.0 {
            self.most_awake = (awake, self.ticks);
        }

        self.parts[1] += t0.elapsed().as_secs_f64();
        let t0 = Instant::now();
        // Push apart every pair of men that overlaps and find each an enemy
        // in reach. Men sorted by hash cell (then by their fixed order), so each
        // cell's men lie together and the pair loop walks memory in order.
        self.order.clear();
        for i in 0..awake {
            let (s, k, ..) = self.live[i];
            if !self.touch[s as usize] {
                continue;
            }
            let p = self.bodies[s as usize * MAX_MODELS as usize + k as usize].pos;
            if let Some((x, y)) = self.cell_of(p, CELL) {
                self.order
                    .push((((y * self.grid_w + x) as u64) << 32 | i as u64, p));
            }
        }
        self.order.sort_unstable_by_key(|o| o.0);
        let n = self.order.len();
        self.cells.clear();
        self.pos.clear();
        self.sorted.clear();
        for &(key, p) in &self.order {
            let c = (key >> 32) as u32;
            self.cells.push(c);
            self.pos.push(p);
            self.sorted.push(self.live[(key & 0xffff_ffff) as usize]);
        }
        self.parts[2] += t0.elapsed().as_secs_f64();
        let t0 = Instant::now();
        let reach = Fx::from_ratio(REACH_16THS, 16).raw();
        let (mut pairs, mut fighting) = (0u64, 0u32);
        let w = self.grid_w as usize;
        self.found.clear();
        self.found.resize(n, false);
        // Each pair once: a man's own cell (men after him), then the cell to
        // his right and the three below, so both men of a pair learn from it.
        let (pos, sorted, cells, found, foes) = (
            &mut self.pos[..],
            &self.sorted[..],
            &self.cells[..],
            &mut self.found[..],
            &self.foes[..],
        );
        let cell_count = w * w;
        let (mut visits, mut touching) = (0u64, 0u64);
        let mut i = 0;
        while i < n {
            let c = cells[i] as usize;
            let mut end = i;
            while end < n && cells[end] as usize == c {
                end += 1;
            }
            if c < w + 1 || c + w + 1 >= cell_count {
                i = end;
                continue;
            }
            // The men he may touch: those after him in his own cell, the
            // cell to his right (next in the sort), and the row below's three
            // (together in the sort too), found once for the whole cell.
            let right = end..cells[end..].partition_point(|&x| (x as usize) <= c + 1) + end;
            let below = cells.partition_point(|&x| (x as usize) < c + w - 1)
                ..cells.partition_point(|&x| (x as usize) <= c + w + 1);
            for a in i..end {
                let (reg, _, owner, ra, wa) = sorted[a];
                for range in [a + 1..end, right.clone(), below.clone()] {
                    for b in range {
                        visits += 1;
                        let (reg2, _, o2, rb, wb) = sorted[b];
                        if reg2 == reg {
                            // His own regiment's men are kept apart by
                            // their slots, not by pushing.
                            continue;
                        }
                        pairs += 1;
                        let d = pos[b] - pos[a];
                        let sq = d.length_sq_raw();
                        if foes[usize::from(owner) * 16 + usize::from(o2)] {
                            let r = i64::from(ra + rb + reach);
                            if sq < (r * r) as u64 {
                                found[a] = true;
                                found[b] = true;
                            }
                        }
                        let touch = i64::from(ra + rb);
                        if sq < (touch * touch) as u64 && sq > 0 {
                            // Shared out by weight: the lighter man gives more.
                            // No square root: (t² - d²) / (t² + d²) is
                            // close to the overlap over the distance while
                            // the overlap is small, which it is.
                            let t2 = (touch * touch) as u64;
                            let k = Fx::from_raw((((t2 - sq) << 16) / (t2 + sq)) as i32);
                            let push = d * k;
                            let share = SHARE[(wa * 5 + wb) as usize];
                            pos[a] = pos[a] - push * share;
                            pos[b] += push * (Fx::ONE - share);
                            touching += 1;
                        }
                    }
                }
            }
            i = end;
        }
        self.visits += visits;
        self.touching += touching;
        fighting += self.found.iter().filter(|&&f| f).count() as u32;
        for i in 0..n {
            let (s, k, ..) = self.sorted[i];
            self.bodies[s as usize * MAX_MODELS as usize + k as usize].pos = self.pos[i];
        }
        self.parts[3] += t0.elapsed().as_secs_f64();
        self.most_pairs = self.most_pairs.max(pairs);
        self.most_fighting = self.most_fighting.max(fighting);
        self.ticks += 1;
    }
}

impl Bodies {
    /// Print what the bodies cost, beside the ticks they ran after.
    pub fn report(&mut self, ticks_us: &[f64]) {
        let pct = |v: &[f64], p: f64| {
            let last = v.len().saturating_sub(1);
            v.get((last as f64 * p) as usize).copied().unwrap_or(0.0)
        };
        // `ticks_us` is sorted by now, so the two are added as p99s.
        let mut own = self.times_us.clone();
        own.sort_by(f64::total_cmp);
        let (n, at) = self.most_awake;
        let at = at / gc_sim::TICKS_PER_SECOND;
        println!(
            "bodies awake {n:>9}      (most at once, at {}:{:02})",
            at / 60,
            at % 60
        );
        println!(
            "bodies fight {:>9}      (most men with an enemy body in reach)",
            self.most_fighting
        );
        println!(
            "body pairs   {:>9}      (most pairs looked at in a tick)",
            self.most_pairs
        );
        println!(
            "bodies parts wake {:.2} s, steer {:.2} s, sort {:.2} s, pairs {:.2} s; \
             {} men looked at, {} overlaps pushed apart",
            self.parts[0], self.parts[1], self.parts[2], self.parts[3], self.visits, self.touching
        );
        println!("bodies p50   {:>9.1} us", pct(&own, 0.50));
        println!("bodies p99   {:>9.1} us", pct(&own, 0.99));
        println!("bodies max   {:>9.1} us", pct(&own, 1.0));
        println!(
            "tick+bodies  {:>9.1} us   (p99 tick plus p99 bodies, an upper bound)",
            pct(ticks_us, 0.99) + pct(&own, 0.99)
        );
        let grid = self.coarse_head.capacity() * 4;
        println!(
            "bodies heap  {:>9.2} MB   ({:.2} MB of it the coarse grid of regiments)",
            self.bytes() as f64 / 1048576.0,
            grid as f64 / 1048576.0
        );
    }
}
