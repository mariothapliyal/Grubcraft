//! What stands still, without the GPU: which kept mesh a figure draws, which
//! are kept and where, how a run's figures are ordered to draw them, and when
//! they belong in the kept shadow map.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::Range;

use crate::soldiers::{FEET_AS_POSED, SoldierInstance};
use crate::still::KEPT_VERTEX_BYTES;

/// Frames the figures that stand still must stay as they are before they are
/// drawn into the kept shadow map: while one is added or taken away every
/// few frames, they are drawn with what moves instead, and the kept map of
/// land and scenery is left alone.
pub(crate) const QUIET_FRAMES: u32 = 30;

/// Which kept mesh a figure draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Key {
    pub model: u16,
    pub lod: u8,
    /// The pose: two frame rows and the blend between them, as the instance
    /// holds it.
    pub frames: [u16; 2],
    pub blend: u8,
}

impl Key {
    /// The mesh `s`, a `model` at level `lod`, would draw, or none when its
    /// pose depends on more than the key says: a layer on top, a turned
    /// head, or feet that bend to the ground (`fitted`: the model has a
    /// skeleton).
    pub fn of(model: u16, lod: usize, fitted: bool, s: &SoldierInstance) -> Option<Key> {
        let still = s.look_weight == 0
            && s.layers.iter().all(|l| l.weight == 0)
            && (!fitted || s.feet == FEET_AS_POSED);
        still.then(|| Key {
            model,
            lod: lod as u8,
            frames: s.frames,
            // Between a frame and itself there is one pose.
            blend: if s.frames[0] == s.frames[1] {
                0
            } else {
                s.flags[0]
            },
        })
    }

    /// The pose alone, which tells apart the figures of one run.
    fn pose(self) -> u64 {
        u64::from(self.frames[0]) | u64::from(self.frames[1]) << 16 | u64::from(self.blend) << 32
    }

    /// A number for the mesh, for [`caster`].
    fn number(self) -> u64 {
        let mesh = u64::from(self.model) << 8 | u64::from(self.lod);
        mix(mix(1, self.pose()), mesh)
    }
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    start: u32,
    len: u32,
    /// The last frame it was drawn in.
    used: u64,
}

/// Which meshes are kept and where, in vertices: the bookkeeping, no GPU.
/// The least recently drawn give way first, never one this frame draws.
#[derive(Debug, Default)]
pub(crate) struct Cache {
    /// Vertices the buffers hold now, and the most they may.
    capacity: u32,
    max: u32,
    /// Free runs as (start, length), by start, none touching the next.
    free: Vec<(u32, u32)>,
    entries: HashMap<Key, Entry>,
    frame: u64,
}

/// Vertices the buffers start with, once anything is kept.
const START_VERTICES: u32 = 64 << 10;

impl Cache {
    /// An empty cache of at most `bytes`.
    pub fn new(bytes: u64) -> Cache {
        Cache {
            max: (bytes / KEPT_VERTEX_BYTES).min(u64::from(u32::MAX / 2)) as u32,
            ..Default::default()
        }
    }

    /// The vertices the buffers must hold for what is kept.
    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Vertices kept now.
    pub fn used(&self) -> u32 {
        self.entries.values().map(|e| e.len).sum()
    }

    /// A new frame begins: nothing is drawn by it yet.
    pub fn begin(&mut self) {
        self.frame += 1;
    }

    /// Where `key`'s vertices start, if it is kept; this frame draws it.
    pub fn get(&mut self, key: Key) -> Option<u32> {
        let frame = self.frame;
        self.entries.get_mut(&key).map(|e| {
            e.used = frame;
            e.start
        })
    }

    /// Make room for `key`, a mesh of `len` vertices that is not kept, and
    /// say where it goes; this frame draws it. None when it does not fit
    /// beside what this frame already draws.
    pub fn insert(&mut self, key: Key, len: u32) -> Option<u32> {
        if len == 0 || len > self.max {
            return None;
        }
        let start = loop {
            if let Some(start) = self.take(len) {
                break start;
            }
            if self.capacity < self.max {
                let to = (self.capacity.max(START_VERTICES / 2))
                    .saturating_mul(2)
                    .max(self.capacity.saturating_add(len))
                    .min(self.max);
                self.give(self.capacity, to - self.capacity);
                self.capacity = to;
                continue;
            }
            let frame = self.frame;
            let oldest = (self.entries.iter())
                .filter(|(_, e)| e.used < frame)
                .min_by_key(|(_, e)| (e.used, e.start))
                .map(|(&k, _)| k)?;
            let e = self.entries.remove(&oldest)?;
            self.give(e.start, e.len);
        };
        let used = self.frame;
        self.entries.insert(key, Entry { start, len, used });
        Some(start)
    }

    /// Forget everything kept.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.free.clear();
        if self.capacity > 0 {
            self.free.push((0, self.capacity));
        }
    }

    /// The first free run of at least `len`, taken from its front.
    fn take(&mut self, len: u32) -> Option<u32> {
        let k = self.free.iter().position(|&(_, n)| n >= len)?;
        let (start, n) = self.free[k];
        if n == len {
            self.free.remove(k);
        } else {
            self.free[k] = (start + len, n - len);
        }
        Some(start)
    }

    /// Give a run back, joined to its free neighbours.
    fn give(&mut self, start: u32, len: u32) {
        let k = self.free.partition_point(|&(s, _)| s < start);
        self.free.insert(k, (start, len));
        if k + 1 < self.free.len() && start + len == self.free[k + 1].0 {
            self.free[k].1 += self.free.remove(k + 1).1;
        }
        if k > 0 && self.free[k - 1].0 + self.free[k - 1].1 == self.free[k].0 {
            self.free[k - 1].1 += self.free.remove(k).1;
        }
    }
}

/// The figures of a run that share a mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Group {
    pub key: Key,
    /// Where the mesh's vertices start, if it is kept.
    pub at: Option<u32>,
    pub count: u32,
}

/// One settled run, as [`Order::laid`] put it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Laid {
    /// Figures in front, drawn from kept meshes.
    pub kept: usize,
    /// Their [`caster`] numbers, added up.
    pub casters: u64,
}

/// Puts the settled figures of a frame in the order they are drawn. Each run
/// is first [read](Order::read), so that what the frame draws keeps its room
/// and what it [misses](Order::missing) can be made, then
/// [laid out](Order::laid). Costs one look up a figure, and a frame
/// allocates nothing.
#[derive(Default)]
pub(crate) struct Order {
    /// Every run's groups, run after run.
    groups: Vec<Group>,
    /// Per run, its groups and the first of its figures' marks.
    runs: Vec<(Range<usize>, usize)>,
    /// Per figure, its group ([`NO_GROUP`] for none).
    marks: Vec<u32>,
    /// The groups of the run being read, by pose.
    by_pose: HashMap<u64, u32, BuildHasherDefault<PoseHasher>>,
    missing: Vec<(Key, u32)>,
    /// Per group of the run being laid out, where its next figure goes and
    /// what its casters' numbers start from.
    next: Vec<(usize, u64)>,
}

/// The mark of a figure no mesh can be kept for.
const NO_GROUP: u32 = u32::MAX;

impl Order {
    /// A new frame.
    pub fn begin(&mut self) {
        self.groups.clear();
        self.runs.clear();
        self.marks.clear();
    }

    /// Read the next run: figures of `model` at level `lod`, `fitted` as for
    /// [`Key::of`].
    pub fn read(
        &mut self,
        run: &[SoldierInstance],
        model: u16,
        lod: usize,
        fitted: bool,
        cache: &mut Cache,
    ) {
        let (first, marks) = (self.groups.len(), self.marks.len());
        self.by_pose.clear();
        for s in run {
            let Some(key) = Key::of(model, lod, fitted, s) else {
                self.marks.push(NO_GROUP);
                continue;
            };
            let g = *self.by_pose.entry(key.pose()).or_insert_with(|| {
                self.groups.push(Group {
                    key,
                    at: cache.get(key),
                    count: 0,
                });
                self.groups.len() as u32 - 1
            });
            self.groups[g as usize].count += 1;
            self.marks.push(g);
        }
        self.runs.push((first..self.groups.len(), marks));
    }

    /// The meshes the runs read want and are not kept, with how many figures
    /// want each, the most wanted first.
    pub fn missing(&mut self) -> &[(Key, u32)] {
        self.missing.clear();
        self.missing.extend(
            (self.groups.iter())
                .filter(|g| g.at.is_none())
                .map(|g| (g.key, g.count)),
        );
        // A mesh is wanted by a run on screen and by one of casters alike.
        self.missing.sort_unstable_by_key(|&(key, _)| key);
        self.missing.dedup_by(|b, a| {
            let same = a.0 == b.0;
            if same {
                a.1 += b.1;
            }
            same
        });
        self.missing
            .sort_unstable_by_key(|&(key, n)| (std::cmp::Reverse(n), key));
        &self.missing
    }

    /// Lay out run `k` of those read, `from` as it was read, `into` the order
    /// it is drawn in: the figures with a kept mesh in front, those of one
    /// mesh together ([`Order::groups`]), and the rest, to be skinned, behind
    /// in the order they came.
    pub fn laid(
        &mut self,
        k: usize,
        from: &[SoldierInstance],
        into: &mut [SoldierInstance],
        cache: &mut Cache,
    ) -> Laid {
        let (range, marks) = self.runs[k].clone();
        self.next.clear();
        let mut kept = 0;
        for g in &mut self.groups[range.clone()] {
            // (Those missing may have been made since.)
            g.at = g.at.or_else(|| cache.get(g.key));
            self.next.push((kept, g.key.number()));
            if g.at.is_some() {
                kept += g.count as usize;
            }
        }
        let (mut rest, mut casters) = (kept, 0u64);
        let marks = &self.marks[marks..marks + from.len()];
        for (s, &g) in from.iter().zip(marks) {
            if g != NO_GROUP && self.groups[g as usize].at.is_some() {
                let (at, number) = &mut self.next[g as usize - range.start];
                into[*at] = *s;
                *at += 1;
                casters = casters.wrapping_add(caster(*number, s));
            } else {
                into[rest] = *s;
                rest += 1;
            }
        }
        Laid { kept, casters }
    }

    /// The groups of run `k` that are drawn from kept meshes, in order.
    pub fn groups(&self, k: usize) -> impl Iterator<Item = (u32, u32)> + '_ {
        (self.groups[self.runs[k].0.clone()].iter()).filter_map(|g| Some((g.at?, g.count)))
    }
}

/// Hashes a [`Key::pose`]: a multiply, as tens of thousands are looked up a
/// frame.
#[derive(Default)]
pub(crate) struct PoseHasher(u64);

impl Hasher for PoseHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(u64::from(b));
        }
    }

    fn write_u64(&mut self, v: u64) {
        self.0 = mix(self.0, v);
    }
}

fn mix(h: u64, v: u64) -> u64 {
    let x = (h ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^ x >> 32
}

/// A number for a caster that stands still, from its mesh's
/// ([`Key::number`]) and everything of its instance that moves its shadow.
/// The numbers of a frame's casters are added up, so that their order does
/// not matter.
fn caster(mesh: u64, s: &SoldierInstance) -> u64 {
    let two = |a: f32, b: f32| u64::from(a.to_bits()) | u64::from(b.to_bits()) << 32;
    // (The tip and the way it falls; not the highlight.)
    let tip = u64::from(s.flags[2]) | u64::from(s.flags[3]) << 8;
    let h = mix(mesh, tip);
    let h = mix(h, two(s.pos[0], s.pos[1]));
    let h = mix(h, two(s.facing[0], s.facing[1]));
    mix(mix(h, two(s.lift, s.scale)), 1)
}

/// The version of the set of casters that stand still, for the kept shadow
/// map's key.
#[derive(Debug, Default)]
pub(crate) struct Casters {
    seen: (u64, usize),
    version: u64,
    quiet: u32,
}

impl Casters {
    /// This frame draws `count` still casters whose [`caster`] numbers add up
    /// to `sum`. Returns their version when they belong in the kept map (they
    /// have held for [`QUIET_FRAMES`]), else 0: there are none, or they are
    /// drawn with what moves.
    pub fn note(&mut self, sum: u64, count: usize) -> u64 {
        if self.seen == (sum, count) {
            self.quiet = self.quiet.saturating_add(1);
        } else {
            self.seen = (sum, count);
            self.version += 1;
            self.quiet = 0;
        }
        if count > 0 && self.quiet >= QUIET_FRAMES {
            self.version
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::STILL_CACHE_BYTES;
    use crate::soldiers::PoseLayer;

    fn key(model: u16) -> Key {
        Key {
            model,
            ..Default::default()
        }
    }

    /// A cache of exactly `vertices`, grown to it at once.
    fn cache_of(vertices: u32) -> Cache {
        Cache::new(u64::from(vertices) * KEPT_VERTEX_BYTES)
    }

    #[test]
    fn it_keeps_to_its_budget_and_drops_the_least_recently_drawn() {
        let mut c = cache_of(300);
        c.begin();
        let a = c.insert(key(1), 100).unwrap();
        let b = c.insert(key(2), 100).unwrap();
        let d = c.insert(key(3), 100).unwrap();
        assert_eq!((c.capacity(), c.used()), (300, 300));
        assert_eq!([a, b, d], [0, 100, 200]);
        // This frame draws all three, so nothing gives way for a fourth.
        assert_eq!(c.insert(key(4), 100), None);
        // A frame that draws 1 and 3: 2 is the oldest and goes.
        c.begin();
        assert_eq!((c.get(key(1)), c.get(key(3))), (Some(0), Some(200)));
        assert_eq!(c.insert(key(4), 100), Some(100));
        assert_eq!(c.get(key(2)), None);
        assert_eq!((c.len(), c.used()), (3, 300));
        // A bigger mesh takes several neighbours' room.
        c.begin();
        c.get(key(1));
        assert_eq!(c.insert(key(5), 200), Some(100));
        assert_eq!(c.len(), 2);
        // One larger than the whole budget is refused, and drops nothing.
        c.begin();
        assert_eq!(c.insert(key(6), 301), None);
        assert_eq!(c.len(), 2);
        c.clear();
        assert_eq!((c.len(), c.used(), c.get(key(1))), (0, 0, None));
        assert_eq!(c.insert(key(6), 300), Some(0));
    }

    #[test]
    fn the_buffers_grow_as_meshes_are_kept() {
        let mut c = Cache::new(STILL_CACHE_BYTES);
        assert_eq!(c.capacity(), 0);
        c.begin();
        c.insert(key(1), 1000);
        assert_eq!(c.capacity(), START_VERTICES);
        c.insert(key(2), START_VERTICES);
        assert_eq!(c.capacity(), 2 * START_VERTICES);
        // Nothing moved when it grew.
        assert_eq!(c.get(key(1)), Some(0));
    }

    fn figure(x: f32, row: u16) -> SoldierInstance {
        SoldierInstance {
            pos: [x, 0.0],
            frames: [row, row],
            feet: FEET_AS_POSED,
            ..Default::default()
        }
    }

    #[test]
    fn only_a_pose_the_key_says_all_of_is_kept() {
        let s = figure(0.0, 3);
        assert!(Key::of(0, 1, true, &s).is_some());
        let looking = SoldierInstance {
            look_weight: 1,
            ..s
        };
        let planting = SoldierInstance { feet: 0, ..s };
        let mut layered = s;
        layered.layers[1] = PoseLayer {
            weight: 1,
            ..Default::default()
        };
        assert_eq!(Key::of(0, 1, true, &looking), None);
        assert_eq!(Key::of(0, 1, true, &layered), None);
        assert_eq!(Key::of(0, 1, true, &planting), None);
        // A model with no skeleton has no feet to plant.
        assert!(Key::of(0, 1, false, &planting).is_some());
        // Level and blend tell meshes apart; a blend between one frame and
        // itself does not.
        let mut half = s;
        half.flags[0] = 128;
        assert_eq!(Key::of(0, 1, true, &half), Key::of(0, 1, true, &s));
        half.frames = [3, 4];
        assert_eq!(Key::of(0, 1, true, &half).unwrap().blend, 128);
        assert_ne!(Key::of(0, 1, true, &s), Key::of(0, 2, true, &s));
    }

    #[test]
    fn a_figure_without_a_kept_mesh_falls_back_and_each_is_in_one_place() {
        let mut c = cache_of(1000);
        c.begin();
        let of = |row| Key::of(7, 2, true, &figure(0.0, row)).unwrap();
        c.insert(of(10), 100);
        c.insert(of(20), 100);
        let mut came: Vec<_> = [(0.0, 20), (1.0, 30), (2.0, 10), (3.0, 20), (4.0, 30)]
            .map(|(x, row)| figure(x, row))
            .into();
        // One with no key at all: he plants his feet.
        came.push(SoldierInstance {
            feet: 0,
            ..figure(5.0, 10)
        });
        let mut order = Order::default();
        let mut lay = |c: &mut Cache, make: &[u16]| {
            order.begin();
            order.read(&came, 7, 2, true, c);
            order.read(&came[1..2], 7, 2, true, c);
            let missing = order.missing().to_vec();
            for &row in make {
                c.insert(of(row), 100);
            }
            let mut run = came.clone();
            let laid = order.laid(0, &came, &mut run, c);
            let xs: Vec<f32> = run.iter().map(|s| s.pos[0]).collect();
            let groups: Vec<_> = order.groups(0).collect();
            (missing, laid.kept, xs, groups)
        };
        let (missing, kept, xs, groups) = lay(&mut c, &[]);
        assert_eq!(missing, [(of(30), 3)]);
        assert_eq!(kept, 3);
        assert_eq!(xs, [0.0, 3.0, 2.0, 1.0, 4.0, 5.0]);
        assert_eq!(groups, [(100, 2), (0, 1)]);
        // A mesh made in the frame is drawn from in the same frame.
        let (_, kept, xs, groups) = lay(&mut c, &[30]);
        assert_eq!(kept, 5);
        assert_eq!(xs, [0.0, 3.0, 1.0, 4.0, 2.0, 5.0]);
        assert_eq!(groups, [(100, 2), (200, 2), (0, 1)]);
    }

    #[test]
    #[ignore = "a measuring run, not a check: run it by hand with --release"]
    fn planning_bench() {
        for n in [900usize, 3_000, 30_000] {
            // Two dozen runs of a dozen poses.
            let runs = 24;
            let all: Vec<SoldierInstance> = (0..n as u32)
                .map(|i| {
                    figure(
                        i as f32 * 0.37,
                        (i.wrapping_mul(2_654_435_761) >> 20) as u16 % 12,
                    )
                })
                .collect();
            let mut c = Cache::new(STILL_CACHE_BYTES);
            let mut order = Order::default();
            let mut staged = Vec::new();
            let mut best = f64::MAX;
            for _ in 0..100 {
                let start = std::time::Instant::now();
                c.begin();
                order.begin();
                staged.clear();
                staged.extend_from_slice(&all);
                let spans = || (0..runs).map(|r| (r, r * n / runs..(r + 1) * n / runs));
                for (r, span) in spans() {
                    order.read(&all[span], r as u16, 3, true, &mut c);
                }
                for (key, _) in order.missing().to_vec() {
                    c.insert(key, 200);
                }
                let mut sum = 0u64;
                for (r, span) in spans() {
                    let laid = order.laid(r, &all[span.clone()], &mut staged[span], &mut c);
                    sum = sum.wrapping_add(laid.casters);
                }
                std::hint::black_box((sum, &staged));
                best = best.min(start.elapsed().as_secs_f64() * 1e3);
            }
            println!("{n} settled figures planned in {best:.2} ms");
        }
    }

    #[test]
    fn casters_go_in_the_kept_map_once_they_hold() {
        let mut casters = Casters::default();
        for _ in 0..QUIET_FRAMES {
            assert_eq!(casters.note(5, 2), 0);
        }
        let version = casters.note(5, 2);
        assert!(version > 0);
        assert_eq!(casters.note(5, 2), version);
        // One added, one removed and one changed each make another version,
        // drawn with what moves until it holds.
        let mut last = version;
        for (sum, count) in [(9, 3), (5, 2), (6, 2)] {
            assert_eq!(casters.note(sum, count), 0);
            for _ in 1..QUIET_FRAMES {
                casters.note(sum, count);
            }
            let next = casters.note(sum, count);
            assert!(next > last);
            last = next;
        }
        // With none left there is nothing to hold.
        for _ in 0..=QUIET_FRAMES {
            assert_eq!(casters.note(0, 0), 0);
        }
    }

    #[test]
    fn a_casters_number_follows_what_moves_its_shadow() {
        let s = figure(1.0, 3);
        let k = Key::of(0, 1, true, &s).unwrap();
        let number = |k: Key, s: &SoldierInstance| caster(k.number(), s);
        let base = number(k, &s);
        let selected = SoldierInstance {
            flags: [0, 40, 0, 0],
            ..s
        };
        assert_eq!(number(k, &selected), base);
        for moved in [
            SoldierInstance { lift: -0.1, ..s },
            SoldierInstance {
                pos: [1.0, 0.5],
                ..s
            },
            SoldierInstance {
                flags: [0, 0, 255, 0],
                ..s
            },
        ] {
            assert_ne!(number(k, &moved), base);
        }
        assert_ne!(number(Key { lod: 2, ..k }, &s), base);
        // Two that swap what they differ in do not cancel out.
        let at = |x: f32, scale: f32| SoldierInstance {
            scale,
            ..figure(x, 3)
        };
        let two = |a, b| number(k, &a).wrapping_add(number(k, &b));
        assert_ne!(
            two(at(1.0, 1.0), at(2.0, -1.0)),
            two(at(1.0, -1.0), at(2.0, 1.0))
        );
    }
}
