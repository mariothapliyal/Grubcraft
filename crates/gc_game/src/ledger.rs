//! What this side has finished, trained, raised and lost, worked out by
//! comparing its buildings, queues, tier and heroes with the last tick's.
//! Plain data in and out; `objectives.rs` reads the world into it.

use gc_sim::TICKS_PER_SECOND;

/// Regiments of one type that come out within this are told as one line.
const GROUP_TICKS: u32 = TICKS_PER_SECOND;
/// Workers, who come out one after another, are told of this often at most.
const WORKER_TICKS: u32 = 30 * TICKS_PER_SECOND;

/// One of the side's buildings.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Building {
    pub key: u64,
    /// Its building type.
    pub kind: u16,
    pub finished: bool,
    /// An upgrade is going on.
    pub upgrading: bool,
    /// It is a main building, whose upgrades are told as tiers.
    pub main: bool,
    /// Its training queue, the one in training first.
    pub queue: Vec<u16>,
    pub at: [f32; 2],
}

/// One of the side's heroes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hero {
    pub unit: u16,
    pub dead: bool,
    pub at: [f32; 2],
}

/// One of the side's regiments.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Regiment {
    pub key: u64,
    pub unit: u16,
    pub worker: bool,
    pub at: [f32; 2],
}

/// The side's holdings as they stand after a tick.
#[derive(Clone, Debug, Default)]
pub(crate) struct Snapshot {
    pub tick: u32,
    pub side: u8,
    pub tier: u8,
    pub buildings: Vec<Building>,
    pub heroes: Vec<Hero>,
    pub regiments: Vec<Regiment>,
}

/// Something worth telling the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Entry {
    Built { kind: u16, at: [f32; 2] },
    Trained { unit: u16, count: u32, at: [f32; 2] },
    TierUp { tier: u8, at: [f32; 2] },
    HeroFell { unit: u16, at: [f32; 2] },
    HeroBack { unit: u16, at: [f32; 2] },
}

/// Trained regiments waiting to be told of.
struct Group {
    unit: u16,
    count: u32,
    worker: bool,
    at: [f32; 2],
    /// The tick it is told at.
    due: u32,
}

#[derive(Default)]
pub(crate) struct Ledger {
    last: Option<Snapshot>,
    groups: Vec<Group>,
    /// Workers are not told of again before this tick.
    workers_next: u32,
}

impl Ledger {
    /// Take in `now` and say what has happened since the tick before. Says
    /// nothing while `quiet` (a match being caught up on), nor across a jump:
    /// a first look, another side, or a tick that doesn't follow the last.
    pub(crate) fn take(&mut self, now: Snapshot, quiet: bool) -> Vec<Entry> {
        let last = self.last.take();
        let follows = last
            .as_ref()
            .is_some_and(|l| l.side == now.side && l.tick + 1 == now.tick);
        let mut out = Vec::new();
        match last {
            Some(last) if follows && !quiet => {
                self.compare(&last, &now, &mut out);
                let tick = now.tick;
                self.groups.retain(|g| {
                    let due = tick >= g.due;
                    if due {
                        if g.worker {
                            self.workers_next = tick + WORKER_TICKS;
                        }
                        out.push(Entry::Trained {
                            unit: g.unit,
                            count: g.count,
                            at: g.at,
                        });
                    }
                    !due
                });
            }
            _ => {
                self.groups.clear();
                self.workers_next = 0;
            }
        }
        self.last = Some(now);
        out
    }

    fn compare(&mut self, last: &Snapshot, now: &Snapshot, out: &mut Vec<Entry>) {
        let before = |key| last.buildings.iter().find(|b| b.key == key);
        // What left the front of a queue, to be matched with who came out.
        let mut done: Vec<u16> = Vec::new();
        for b in &now.buildings {
            let Some(was) = before(b.key) else { continue };
            let raised = was.upgrading && !b.upgrading && b.kind != was.kind && !b.main;
            if (b.finished && !was.finished) || raised {
                out.push(Entry::Built {
                    kind: b.kind,
                    at: b.at,
                });
            }
            if let Some(&front) = was.queue.first()
                && (b.queue.len() < was.queue.len() || b.queue.first() != Some(&front))
            {
                done.push(front);
            }
        }
        if now.tier > last.tier && last.tier > 0 {
            let at = (now.buildings.iter())
                .find(|b| b.main && b.finished)
                .map_or([0.0; 2], |b| b.at);
            out.push(Entry::TierUp { tier: now.tier, at });
        }
        for h in &now.heroes {
            match last.heroes.iter().find(|w| w.unit == h.unit) {
                Some(w) if h.dead && !w.dead => out.push(Entry::HeroFell {
                    unit: h.unit,
                    at: h.at,
                }),
                Some(w) if !h.dead && w.dead => {
                    out.push(Entry::HeroBack {
                        unit: h.unit,
                        at: h.at,
                    });
                    // Told of as a hero, not as trained.
                    if let Some(i) = done.iter().position(|&u| u == h.unit) {
                        done.swap_remove(i);
                    }
                }
                _ => {}
            }
        }
        for r in &now.regiments {
            if last.regiments.iter().any(|w| w.key == r.key) {
                continue;
            }
            let Some(i) = done.iter().position(|&u| u == r.unit) else {
                continue;
            };
            done.swap_remove(i);
            match self.groups.iter_mut().find(|g| g.unit == r.unit) {
                Some(g) => {
                    g.count += 1;
                    g.at = r.at;
                }
                None => self.groups.push(Group {
                    unit: r.unit,
                    count: 1,
                    worker: r.worker,
                    at: r.at,
                    due: (now.tick + GROUP_TICKS).max(if r.worker { self.workers_next } else { 0 }),
                }),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn building(key: u64, finished: bool, queue: &[u16]) -> Building {
        Building {
            key,
            kind: 3,
            finished,
            queue: queue.to_vec(),
            at: [key as f32, 1.0],
            ..Building::default()
        }
    }

    fn regiment(key: u64, unit: u16) -> Regiment {
        Regiment {
            key,
            unit,
            worker: false,
            at: [key as f32, 2.0],
        }
    }

    fn snap(tick: u32, buildings: Vec<Building>, regiments: Vec<Regiment>) -> Snapshot {
        Snapshot {
            tick,
            tier: 1,
            buildings,
            regiments,
            ..Snapshot::default()
        }
    }

    /// Feed the ledger `snaps` and ticks after them until groups are told.
    fn run(snaps: Vec<Snapshot>) -> Vec<Entry> {
        let mut ledger = Ledger::default();
        let mut out = Vec::new();
        let last = snaps.last().unwrap().clone();
        for s in snaps {
            out.extend(ledger.take(s, false));
        }
        for k in 1..=GROUP_TICKS {
            let mut s = last.clone();
            s.tick += k;
            out.extend(ledger.take(s, false));
        }
        out
    }

    #[test]
    fn a_finished_building_is_told_once() {
        let out = run(vec![
            snap(1, vec![building(1, false, &[])], vec![]),
            snap(2, vec![building(1, true, &[])], vec![]),
        ]);
        assert_eq!(
            out,
            [Entry::Built {
                kind: 3,
                at: [1.0, 1.0]
            }]
        );
    }

    #[test]
    fn regiments_out_within_a_second_are_one_line() {
        let out = run(vec![
            snap(1, vec![building(1, true, &[7, 7, 7])], vec![]),
            snap(2, vec![building(1, true, &[7, 7])], vec![regiment(1, 7)]),
            snap(
                3,
                vec![building(1, true, &[7])],
                vec![regiment(1, 7), regiment(2, 7)],
            ),
            snap(
                4,
                vec![building(1, true, &[])],
                vec![regiment(1, 7), regiment(2, 7), regiment(3, 7)],
            ),
        ]);
        assert_eq!(
            out,
            [Entry::Trained {
                unit: 7,
                count: 3,
                at: [3.0, 2.0]
            }]
        );
    }

    #[test]
    fn workers_one_after_another_are_one_line_in_a_while() {
        let mut ledger = Ledger::default();
        let mut told = Vec::new();
        // A long queue of workers, one out every 12 s.
        let every = 12 * TICKS_PER_SECOND;
        for tick in 1..=every * 6 {
            let out = tick / every;
            let queue = vec![7; 9 - out as usize];
            let workers = (0..u64::from(out)).map(|k| Regiment {
                worker: true,
                ..regiment(k, 7)
            });
            let now = snap(tick, vec![building(1, true, &queue)], workers.collect());
            told.extend(ledger.take(now, false).into_iter().map(|e| (tick, e)));
        }
        let counts: Vec<(u32, u32)> = (told.iter())
            .map(|(tick, e)| match e {
                Entry::Trained { count, .. } => (tick / TICKS_PER_SECOND, *count),
                e => panic!("{e:?}"),
            })
            .collect();
        // The first at once, the next two together half a minute on.
        assert_eq!(counts, [(13, 1), (43, 2)]);
    }

    #[test]
    fn a_called_off_queue_and_a_hired_regiment_are_not_trained() {
        let out = run(vec![
            snap(1, vec![building(1, true, &[7])], vec![]),
            snap(2, vec![building(1, true, &[])], vec![]),
            snap(3, vec![building(1, true, &[])], vec![regiment(9, 7)]),
        ]);
        assert!(out.is_empty(), "{out:?}");
    }

    #[test]
    fn the_tier_and_heroes_are_told() {
        let hero = |dead| Hero {
            unit: 4,
            dead,
            at: [5.0, 5.0],
        };
        let mut a = snap(1, vec![], vec![]);
        a.heroes = vec![hero(false)];
        let mut b = snap(2, vec![], vec![]);
        b.heroes = vec![hero(true)];
        b.tier = 2;
        let mut c = snap(3, vec![building(1, true, &[])], vec![regiment(1, 4)]);
        c.heroes = vec![hero(false)];
        c.tier = 2;
        let mut back = b.clone();
        back.buildings = vec![building(1, true, &[4])];
        let out = run(vec![a, back, c]);
        assert_eq!(
            out,
            [
                Entry::TierUp {
                    tier: 2,
                    at: [0.0, 0.0]
                },
                Entry::HeroFell {
                    unit: 4,
                    at: [5.0, 5.0]
                },
                Entry::HeroBack {
                    unit: 4,
                    at: [5.0, 5.0]
                },
            ]
        );
    }

    #[test]
    fn a_jump_a_catch_up_or_another_side_says_nothing() {
        let before = || snap(1, vec![building(1, false, &[7])], vec![]);
        let after = |tick| snap(tick, vec![building(1, true, &[])], vec![regiment(1, 7)]);
        for (next, quiet) in [
            (after(500), false),
            (after(1), false),
            (after(2), true),
            (
                Snapshot {
                    side: 1,
                    ..after(2)
                },
                false,
            ),
        ] {
            let mut ledger = Ledger::default();
            assert!(ledger.take(before(), false).is_empty());
            let tick = next.tick;
            let held = next.clone();
            assert!(ledger.take(next, quiet).is_empty());
            for k in 1..=GROUP_TICKS {
                let mut s = held.clone();
                s.tick = tick + k;
                assert!(ledger.take(s, false).is_empty());
            }
        }
        // A match installed part way: its first look says nothing.
        assert!(Ledger::default().take(after(900), false).is_empty());
    }
}
