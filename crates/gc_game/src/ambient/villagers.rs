//! Villagers (docs/34-ambient-life.md, "The people of a hamlet"): the
//! Grubfolk of `folk::people` about their day between the doors, stalls and
//! haystacks of their hamlet. Each keeps to a trade and a home: they come
//! out at dawn, work, stop to talk to each other, gather at the well at
//! dusk, keep in out of the rain and go home for the night, all but one who
//! walks the watch. They know the soldiers who come by: friends are waved
//! at and children run up to them, strangers are looked over, those the
//! hamlet is wary of are watched while the children are sent in, and from
//! an enemy or a fight everybody runs home and bars the door. A burnt
//! hamlet's people pick through what is left and hammer it back together.
//! They say a few words now and then (`folk::talk`), and one you talk to
//! stops and turns to you.
//!
//! A picture only: not in the simulation, not saved, not sent, in nobody's
//! way (nothing blocks soldiers and the villagers do not feel them). A
//! hamlet's people are put out when the camera comes near it and forgotten
//! when it goes away again; who they are never changes.

use std::collections::{BTreeMap, HashSet};

use gc_sim::PlayerId;
use gc_sim::relations::Stance;
use gc_sim::sky::WeatherKind;
use glam::Vec2;

use super::hamlets::{Hamlets, Node, Rng, Spot};
use super::wildlife::{reach, turn_toward};
use crate::folk::people::{self, Job, Temper};
use crate::folk::talk::{self, Cue, Hour};

/// How far past the camera's reach a hamlet is kept (tiles).
const KEEP: f32 = 14.0;
/// A fight this near a hamlet's middle (tiles) sends everyone indoors, and
/// they come out this many seconds after the last one near.
const ALARM: f32 = 40.0;
const CALM: f32 = 10.0;
/// So does an enemy this near the middle, fighting or not.
const DREAD: f32 = 20.0;
/// Soldiers this near a villager (tiles) are noticed.
const WATCH: f32 = 15.0;
/// How close to a hamlet's middle (the well, or the ring of stalls) a villager
/// walks, in tiles: a chord nearer than this bends round it.
const MIDDLE: f32 = 1.5;
/// How quickly a villager turns, in radians a second.
const TURN: f32 = 4.0;
/// Seconds a villager stands about, the least and the most.
const REST: (f32, f32) = (1.5, 5.0);
/// Seconds of work at the trade's own place, and at a stop on the way.
const WORK: (f32, f32) = (6.0, 14.0);
const PAUSE: (f32, f32) = (3.0, 6.0);
/// Seconds spent indoors after going in.
const INDOORS: (f32, f32) = (6.0, 14.0);
/// The stagger between people coming out when a fight or the night is over,
/// in seconds.
const EMERGE: (f32, f32) = (0.5, 5.0);
const WAKE: (f32, f32) = (0.5, 25.0);
/// Seconds of a wave to friends, a look at strangers, a stare at those they
/// are wary of; and how long after it the soldiers are old news.
const WAVE: (f32, f32) = (2.0, 3.5);
const LOOK: (f32, f32) = (3.0, 6.0);
const STARE: (f32, f32) = (6.0, 10.0);
const USED: (f32, f32) = (25.0, 40.0);
const UNEASY: (f32, f32) = (8.0, 14.0);
/// Two people standing about this near each other (tiles) fall to talking,
/// for this long, and not again for a while.
const CHAT: f32 = 2.6;
const CHATTING: (f32, f32) = (6.0, 12.0);
const TALKED_OUT: (f32, f32) = (15.0, 35.0);
/// Seconds before the other one's turn to speak.
const TURNS: f32 = 2.5;
/// People keep this far apart where they stand, in tiles.
const ELBOW: f32 = 0.8;
/// Seconds words hang over a head, and the quiet after them; then the least
/// and most before somebody speaks up over nothing.
const SAID: f32 = 3.5;
const QUIET: (f32, f32) = (5.0, 9.0);
const IDLE: (f32, f32) = (9.0, 18.0);

/// What a villager is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Stand,
    Walk,
    Run,
    /// The trade's work: hoeing, mopping a brow, jumping, sniffing.
    Work,
    Talk,
    Wave,
    Point,
    Cower,
    Hammer,
}

/// What to do on getting there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    /// What the place is for.
    Settle,
    /// Go in at the door.
    Enter,
    /// Wave to the soldiers.
    Greet,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Task {
    /// Standing about for `left` seconds.
    Rest {
        left: f32,
    },
    /// Going to node `hop` on the way to node `goal`.
    Go {
        hop: usize,
        goal: usize,
        run: bool,
        then: Then,
    },
    /// Working, or putting a burnt house back up.
    Work {
        left: f32,
    },
    Hammer {
        left: f32,
    },
    /// Looking at soldiers, waving to them, shrinking from them.
    Watch {
        left: f32,
    },
    Wave {
        left: f32,
    },
    Cower {
        left: f32,
    },
    /// Talking with somebody at `with`; `first` opens.
    Chat {
        left: f32,
        with: Vec2,
        first: bool,
    },
    /// Out of sight indoors at node `door`: `left` seconds, which stop while
    /// there is a reason to stay in.
    Inside {
        door: usize,
        left: f32,
    },
}

#[derive(Clone, Debug)]
struct Villager {
    job: Job,
    temper: Temper,
    /// The door of their home, as a node.
    home: usize,
    /// Where they stand at a place, so nobody stands in anybody: steps
    /// aside and back.
    aside: Vec2,
    /// Whether they walk the hamlet at night.
    watchman: bool,
    pos: Vec2,
    facing: Vec2,
    /// The node it last stood at.
    at: usize,
    task: Task,
    /// Seconds until soldiers are worth a look again, and until another
    /// chat.
    used: f32,
    talked: f32,
    /// What just gave them something to say.
    cue: Option<Cue>,
    rng: Rng,
    phase: f32,
}

/// What a hamlet's people have round them this frame.
struct Around<'a> {
    centre: Vec2,
    nodes: &'a [Node],
    /// A fight or an enemy is near.
    alarm: bool,
    /// Somebody the hamlet is wary of is on its doorstep.
    uneasy: bool,
    /// The soldiers near, and how the hamlet counts whose they are.
    passing: &'a [(Vec2, Stance)],
    hour: Hour,
    /// Raining or snowing.
    wet: bool,
    ruin: bool,
}

/// Words over somebody's head.
#[derive(Clone, Copy, Debug)]
struct Said {
    who: usize,
    text: &'static str,
    cue: Cue,
    left: f32,
}

#[derive(Clone, Debug)]
struct Group {
    centre: Vec2,
    nodes: Vec<Node>,
    people: Vec<Villager>,
    /// Seconds of alarm left.
    alarm: f32,
    ruin: bool,
    said: Option<Said>,
    /// Seconds until somebody may speak again, and until somebody does
    /// anyway.
    quiet: f32,
    idle: f32,
    rng: Rng,
}

/// A villager as it is drawn this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    /// The hamlet's site, and which of its people (`people::roster`).
    pub site: usize,
    pub who: usize,
    pub job: Job,
    pub pos: Vec2,
    pub facing: Vec2,
    pub doing: Doing,
    pub phase: f32,
    /// The words over their head.
    pub says: Option<&'static str>,
}

/// Somebody the viewer is talking to: they stop and turn to `toward`, and
/// `point` the way while they tell of trouble.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    pub site: usize,
    pub who: usize,
    pub toward: Vec2,
    pub point: bool,
}

#[derive(Default)]
pub struct Villagers {
    groups: BTreeMap<usize, Group>,
    /// Sites looked at that nobody could live in, so they are not looked at
    /// every frame.
    bare: HashSet<usize>,
    seen: Vec<Seen>,
    pub held: Option<Held>,
}

/// What the viewer sees of the field's soldiers: where every regiment is, and
/// where the ones in melee are.
#[derive(Clone, Copy)]
pub struct Eyes<'a> {
    pub armies: &'a [Vec2],
    pub fights: &'a [Vec2],
}

/// A regiment in view, and whose it is.
#[derive(Clone, Copy, Debug)]
pub struct Army {
    pub at: Vec2,
    pub owner: PlayerId,
}

/// The day as the villagers live it.
#[derive(Clone, Copy)]
pub struct Day<'a> {
    pub armies: &'a [Army],
    /// Where fighting is going on.
    pub fights: &'a [Vec2],
    pub hour: Hour,
    pub weather: WeatherKind,
    /// How the hamlet at a site counts an owner's soldiers; nothing for
    /// its own guard, whom nobody minds.
    pub stance: &'a dyn Fn(usize, PlayerId) -> Option<Stance>,
    /// Whether the site is empty for good (a Bazaar razed).
    pub gone: &'a dyn Fn(usize) -> bool,
}

impl Villager {
    fn pick(&mut self, range: (f32, f32)) -> f32 {
        range.0 + (range.1 - range.0) * self.rng.unit()
    }

    fn rest(&mut self) -> Task {
        Task::Rest {
            left: self.pick(REST),
        }
    }

    fn indoors(&self) -> bool {
        matches!(self.task, Task::Inside { .. })
    }

    /// The next node on the way from `from` to `goal`: the one next in
    /// bearing, the short way round.
    fn next_hop(from: usize, goal: usize, n: usize) -> usize {
        let forward = (goal + n - from) % n;
        if forward <= n - forward {
            (from + 1) % n
        } else {
            (from + n - 1) % n
        }
    }

    /// Off to node `goal`, round by the others.
    fn go(&self, goal: usize, n: usize, run: bool, then: Then) -> Task {
        let hop = if goal == self.at {
            goal
        } else {
            Villager::next_hop(self.at, goal, n)
        };
        Task::Go {
            hop,
            goal,
            run,
            then,
        }
    }

    /// Where this one stands at `node`: a little aside and back from it, or
    /// right at a door to go in.
    fn place(&self, node: Node, then: Then) -> Vec2 {
        if then == Then::Enter {
            return node.at;
        }
        node.at + node.look.perp() * self.aside.x - node.look * self.aside.y
    }

    /// Whether they keep in, or go in as soon as they may.
    fn keeps_in(&self, a: &Around) -> bool {
        a.alarm
            || (a.uneasy && self.job.shy())
            || (!a.ruin
                && self.job != Job::Dog
                && ((a.hour == Hour::Night && !self.watchman) || (a.wet && self.job.shy())))
    }

    /// How much this one likes to go to `node` (number `i`) now.
    fn likes(&self, i: usize, node: &Node, a: &Around) -> f32 {
        if i == self.at {
            return 0.0;
        }
        let own = i == self.home;
        if a.ruin {
            return match node.spot {
                Spot::Door => 3.0,
                _ => 1.0,
            };
        }
        let trade = match (self.job, node.spot) {
            (Job::Farmer, Spot::Haystack) | (Job::Porter, Spot::Stall) => 5.0,
            (Job::Trader, Spot::Stall) => 8.0,
            (Job::Smith | Job::Granny, Spot::Door) if own => 8.0,
            (Job::Porter | Job::Reeve, Spot::Door) => 1.5,
            (Job::Reeve, Spot::Stall) => 2.0,
            (_, Spot::Well) => 2.0,
            (_, Spot::Door) if own => 2.0,
            _ => 0.7,
        };
        match (a.hour, node.spot) {
            // The day's work done, they gather where the others are.
            (Hour::Dusk, Spot::Well) => trade + 6.0,
            (Hour::Dusk, Spot::Stall) => trade + 2.0,
            (_, Spot::Door) if a.wet => trade + 4.0,
            _ => trade,
        }
    }

    /// The chance of going in at a door rather than stopping at it.
    fn homebody(&self, a: &Around) -> f32 {
        // Only the watchman chooses a way at night, and they keep out.
        if a.ruin || a.hour == Hour::Night {
            return 0.0;
        }
        let wet = if a.wet { 0.4 } else { 0.0 };
        match self.job {
            Job::Farmer | Job::Trader => 0.5 + wet,
            Job::Child | Job::Smith | Job::Granny | Job::Reeve => 0.25 + wet,
            Job::Porter => 0.35 + wet,
            Job::Dog => 0.0,
        }
    }

    /// What next, from node `at`.
    fn choose(&mut self, a: &Around) -> Task {
        let n = a.nodes.len();
        if n < 2 {
            return self.rest();
        }
        if self.keeps_in(a) {
            return self.go(self.home, n, false, Then::Enter);
        }
        let likes: Vec<f32> = (a.nodes.iter().enumerate())
            .map(|(i, node)| self.likes(i, node, a))
            .collect();
        let mut roll = self.rng.unit() * likes.iter().sum::<f32>();
        let mut goal = (self.at + 1) % n;
        for (i, &w) in likes.iter().enumerate() {
            if w > 0.0 && roll < w {
                goal = i;
                break;
            }
            roll -= w;
        }
        let run = match self.job {
            Job::Child => !a.ruin,
            Job::Dog => self.rng.unit() < 0.4,
            _ => false,
        };
        let enter = a.nodes[goal].spot == Spot::Door && self.rng.unit() < self.homebody(a);
        let then = if enter { Then::Enter } else { Then::Settle };
        self.go(goal, n, run, then)
    }

    /// What it does on getting to node `node`.
    fn arrive(&mut self, a: &Around, node: usize, then: Then) -> Task {
        self.at = node;
        self.facing = a.nodes[node].look;
        match then {
            Then::Enter => {
                return Task::Inside {
                    door: node,
                    left: self.pick(INDOORS),
                };
            }
            Then::Greet => {
                return Task::Wave {
                    left: self.pick(WAVE),
                };
            }
            Then::Settle => {}
        }
        if a.ruin && self.job.grown() && self.job != Job::Granny {
            return Task::Hammer {
                left: self.pick(WORK),
            };
        }
        if a.ruin {
            return self.rest();
        }
        match (self.job, a.nodes[node].spot) {
            (Job::Farmer, Spot::Haystack) | (Job::Trader, Spot::Stall) => Task::Work {
                left: self.pick(WORK),
            },
            (Job::Smith, Spot::Door) if node == self.home => Task::Work {
                left: self.pick(WORK),
            },
            (Job::Granny, Spot::Door) | (Job::Porter, Spot::Stall) => Task::Work {
                left: self.pick(PAUSE),
            },
            (Job::Child | Job::Dog, _) => Task::Work {
                left: self.pick((1.5, 4.0)),
            },
            _ => self.rest(),
        }
    }

    /// The door nearest the person: where to run in an alarm.
    fn nearest_door(&self, nodes: &[Node]) -> Option<usize> {
        nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.spot == Spot::Door)
            .min_by(|a, b| {
                a.1.at
                    .distance_squared(self.pos)
                    .total_cmp(&b.1.at.distance_squared(self.pos))
            })
            .map(|(i, _)| i)
    }

    /// Fear first: in an alarm everybody out of doors makes for the nearest
    /// door, and the young and old go home from those the hamlet is wary
    /// of.
    fn flee(&mut self, a: &Around) {
        let going_in = matches!(
            self.task,
            Task::Inside { .. }
                | Task::Go {
                    run: true,
                    then: Then::Enter,
                    ..
                }
        );
        if going_in {
            return;
        }
        if a.alarm {
            // From where it stands: straight to that door, then in.
            if let Some(door) = self.nearest_door(a.nodes) {
                self.task = Task::Go {
                    hop: door,
                    goal: door,
                    run: true,
                    then: Then::Enter,
                };
                self.cue = Some(Cue::Alarm);
            }
        } else if a.uneasy && self.job.shy() {
            self.task = self.go(self.home, a.nodes.len(), true, Then::Enter);
        }
    }

    /// Take notice of soldiers near who are not old news.
    fn notice(&mut self, a: &Around) {
        if self.used > 0.0
            || a.alarm
            || self.job == Job::Dog
            || matches!(
                self.task,
                Task::Inside { .. }
                    | Task::Go {
                        then: Then::Enter | Then::Greet,
                        ..
                    }
            )
        {
            return;
        }
        let Some((at, stance)) = self.soldiers(a) else {
            return;
        };
        self.cue = Some(Cue::Soldiers(stance));
        self.used = self.pick(if stance == Stance::Wary { UNEASY } else { USED });
        self.task = match stance {
            Stance::Friendly if self.job == Job::Child => {
                let near = (0..a.nodes.len()).min_by(|&i, &j| {
                    let d = |k: usize| a.nodes[k].at.distance_squared(at);
                    d(i).total_cmp(&d(j))
                });
                self.go(near.unwrap_or(self.at), a.nodes.len(), true, Then::Greet)
            }
            Stance::Friendly => Task::Wave {
                left: self.pick(WAVE),
            },
            Stance::Neutral => Task::Watch {
                left: self.pick(LOOK),
            },
            Stance::Wary | Stance::Hostile if self.temper == Temper::Anxious => Task::Cower {
                left: self.pick(STARE),
            },
            Stance::Wary | Stance::Hostile => Task::Watch {
                left: self.pick(STARE),
            },
        };
    }

    /// The nearest soldiers this one can see.
    fn soldiers(&self, a: &Around) -> Option<(Vec2, Stance)> {
        (a.passing.iter().copied())
            .filter(|(at, _)| at.distance(self.pos) < WATCH)
            .min_by(|x, y| {
                x.0.distance_squared(self.pos)
                    .total_cmp(&y.0.distance_squared(self.pos))
            })
    }

    fn step(&mut self, dt: f32, a: &Around) {
        if a.nodes.is_empty() {
            return;
        }
        self.used = (self.used - dt).max(0.0);
        self.talked = (self.talked - dt).max(0.0);
        self.flee(a);
        self.notice(a);
        let left = |left: f32| (left > dt).then_some(left - dt);
        match self.task {
            Task::Rest { left: l } => {
                self.task = match left(l) {
                    Some(left) => Task::Rest { left },
                    None => self.choose(a),
                };
            }
            Task::Work { left: l } => {
                self.task = match left(l) {
                    Some(left) => Task::Work { left },
                    None => self.choose(a),
                };
            }
            Task::Hammer { left: l } => {
                self.task = match left(l) {
                    Some(left) if a.ruin => Task::Hammer { left },
                    _ => self.choose(a),
                };
            }
            Task::Chat {
                left: l,
                with,
                first,
            } => {
                self.facing = turn_toward(self.facing, with - self.pos, TURN * dt);
                self.task = match left(l) {
                    Some(left) => Task::Chat { left, with, first },
                    None => self.choose(a),
                };
            }
            Task::Watch { left: l } | Task::Wave { left: l } | Task::Cower { left: l } => {
                if let Some((at, _)) = self.soldiers(a) {
                    self.facing = turn_toward(self.facing, at - self.pos, TURN * dt);
                }
                self.task = match (left(l), self.task) {
                    (None, _) => self.choose(a),
                    (Some(left), Task::Wave { .. }) => Task::Wave { left },
                    (Some(left), Task::Cower { .. }) => Task::Cower { left },
                    (Some(left), _) => Task::Watch { left },
                };
            }
            Task::Inside { door, left: l } => {
                if self.keeps_in(a) {
                    // Keep the door shut. The night's sleepers wake in
                    // their own time.
                    let stagger = if a.alarm || a.uneasy { EMERGE } else { WAKE };
                    self.task = Task::Inside {
                        door,
                        left: self.pick(stagger),
                    };
                } else if let Some(left) = left(l) {
                    self.task = Task::Inside { door, left };
                } else {
                    self.at = door;
                    self.pos = a.nodes[door].at;
                    self.facing = -a.nodes[door].look;
                    self.task = Task::Rest {
                        left: self.pick((0.5, 2.0)),
                    };
                }
            }
            Task::Go {
                hop,
                goal,
                run,
                then,
            } => self.walk(dt, a, (hop, goal), run, then),
        }
    }

    /// A step of the way to node `goal` by node `hop`.
    fn walk(&mut self, dt: f32, a: &Around, (hop, goal): (usize, usize), run: bool, then: Then) {
        let (walk, dash) = self.job.pace();
        let speed = if run { dash } else { walk };
        let node = a.nodes[hop];
        let end = if hop == goal {
            self.place(node, then)
        } else {
            node.at
        };
        let mut aim = end;
        // A chord that would cut through the well, or the ring of stalls,
        // bends round it.
        let line = aim - self.pos;
        let along =
            ((a.centre - self.pos).dot(line) / line.length_squared().max(1e-6)).clamp(0.0, 1.0);
        let nearest = self.pos + line * along;
        if nearest.distance(a.centre) < MIDDLE && along > 0.0 && along < 1.0 {
            let off = (nearest - a.centre)
                .try_normalize()
                .unwrap_or_else(|| line.perp().normalize_or(Vec2::X));
            aim = a.centre + off * (MIDDLE + 0.4);
        }
        let to = aim - self.pos;
        let dist = to.length();
        if dist > 1e-3 {
            self.facing = turn_toward(self.facing, to, TURN * dt);
        }
        if dist > speed * dt {
            self.pos += to / dist * speed * dt;
            return;
        }
        // There, or round the middle; on to the node next time.
        self.pos = aim;
        if aim != end {
            return;
        }
        self.at = hop;
        self.task = if hop == goal {
            self.arrive(a, hop, then)
        } else {
            Task::Go {
                hop: Villager::next_hop(hop, goal, a.nodes.len()),
                goal,
                run,
                then,
            }
        };
    }

    fn doing(&self) -> Option<Doing> {
        Some(match self.task {
            Task::Inside { .. } => return None,
            Task::Rest { .. } | Task::Watch { .. } => Doing::Stand,
            Task::Work { .. } => Doing::Work,
            Task::Hammer { .. } => Doing::Hammer,
            Task::Wave { .. } if self.job == Job::Child => Doing::Work,
            Task::Wave { .. } => Doing::Wave,
            Task::Cower { .. } => Doing::Cower,
            // Turn and turn about.
            Task::Chat { left, first, .. } if (left / TURNS) as u32 % 2 == u32::from(first) => {
                Doing::Talk
            }
            Task::Chat { .. } => Doing::Stand,
            Task::Go { run: false, .. } => Doing::Walk,
            Task::Go { run: true, .. } => Doing::Run,
        })
    }
}

/// How much a cue wants saying: the greater goes over the lesser.
fn weight(cue: Cue) -> u8 {
    match cue {
        Cue::Idle => 0,
        Cue::Chat => 1,
        Cue::Ruin => 2,
        Cue::Soldiers(_) => 3,
        Cue::Traded => 4,
        Cue::Gift | Cue::Creeps | Cue::Rebuilt => 5,
        Cue::Alarm => 6,
    }
}

impl Group {
    /// The people of site `i` of `hamlets`, at their places.
    fn found(
        hamlets: &Hamlets,
        i: usize,
        (alarm, hour): (bool, Hour),
        occupied: impl Fn((i32, i32)) -> bool,
    ) -> Option<Group> {
        let nodes = hamlets.nodes(i, occupied);
        let doors: Vec<usize> = (0..nodes.len())
            .filter(|&k| nodes[k].spot == Spot::Door)
            .collect();
        if nodes.len() < 3 || doors.is_empty() {
            return None;
        }
        let centre = hamlets.centre(i);
        let site = (centre.x as i32, centre.y as i32);
        let seed = people::seed_of(site);
        let roster = people::roster(site, hamlets.size(i));
        let watchman = roster.iter().position(|p| p.job == Job::Porter);
        let people = (roster.iter().enumerate())
            .map(|(k, p)| {
                let mut rng = Rng::seeded(seed.wrapping_add(k as u32 * 0x9e37));
                let home = doors[p.home % doors.len()];
                let watchman = watchman == Some(k);
                let asleep =
                    hour == Hour::Night && !watchman && p.job != Job::Dog && !hamlets.ruined(i);
                let inside = alarm || asleep;
                let at = if inside {
                    home
                } else {
                    (rng.unit() * nodes.len() as f32) as usize % nodes.len()
                };
                let task = if inside {
                    Task::Inside {
                        door: at,
                        left: 0.0,
                    }
                } else {
                    Task::Rest {
                        left: 0.5 + 4.0 * rng.unit(),
                    }
                };
                let mut v = Villager {
                    job: p.job,
                    temper: p.temper,
                    home,
                    aside: Vec2::new((k % 3) as f32 - 1.0, (k / 3 % 2) as f32 * 0.6) * ELBOW,
                    watchman,
                    pos: nodes[at].at,
                    facing: nodes[at].look,
                    at,
                    task,
                    used: 0.0,
                    talked: 0.0,
                    cue: None,
                    rng,
                    phase: k as f32 * 0.37,
                };
                if !inside {
                    v.pos = v.place(nodes[at], Then::Settle);
                }
                v
            })
            .collect();
        Some(Group {
            centre,
            nodes,
            people,
            alarm: 0.0,
            ruin: hamlets.ruined(i),
            said: None,
            quiet: 0.0,
            idle: 3.0,
            rng: Rng::seeded(seed ^ 0x51ed),
        })
    }

    /// `dt` seconds of everybody's day; `held` is who the viewer is talking
    /// to.
    fn step(&mut self, dt: f32, a: &Around, held: Option<Held>, weather: WeatherKind) {
        for (k, p) in self.people.iter_mut().enumerate() {
            match held.filter(|h| h.who == k) {
                Some(h) if !a.alarm && !p.indoors() => {
                    p.facing = turn_toward(p.facing, h.toward - p.pos, TURN * dt);
                }
                _ => p.step(dt, a),
            }
        }
        self.chat(held.map(|h| h.who));
        self.speak(dt, a, weather);
    }

    /// Two people standing about near each other fall to talking.
    fn chat(&mut self, held: Option<usize>) {
        let free = |k: usize, p: &Villager| {
            matches!(p.task, Task::Rest { .. })
                && p.talked <= 0.0
                && p.job.talks()
                && held != Some(k)
        };
        for i in 0..self.people.len() {
            if !free(i, &self.people[i]) {
                continue;
            }
            let from = self.people[i].pos;
            let Some(j) = (i + 1..self.people.len())
                .find(|&j| free(j, &self.people[j]) && self.people[j].pos.distance(from) < CHAT)
            else {
                continue;
            };
            let (to, left) = (self.people[j].pos, self.people[i].pick(CHATTING));
            for (k, with, first) in [(i, to, true), (j, from, false)] {
                let p = &mut self.people[k];
                p.talked = left + p.pick(TALKED_OUT);
                p.task = Task::Chat { left, with, first };
            }
            self.people[i].cue = Some(Cue::Chat);
        }
    }

    /// At most one of them speaks at a time: whoever has most cause.
    fn speak(&mut self, dt: f32, a: &Around, weather: WeatherKind) {
        self.quiet = (self.quiet - dt).max(0.0);
        self.idle = (self.idle - dt).max(0.0);
        if let Some(s) = &mut self.said {
            s.left -= dt;
            if s.left <= 0.0 || self.people[s.who].indoors() {
                self.said = None;
            }
        }
        let wants = (self.people.iter_mut().enumerate())
            .filter_map(|(k, p)| {
                let cue = p.cue.take()?;
                (!p.indoors()).then_some((k, cue))
            })
            .max_by_key(|&(k, cue)| (weight(cue), std::cmp::Reverse(k)));
        let wants = wants.or_else(|| {
            // Nothing doing: a word about the day.
            let idle = self.idle <= 0.0 && a.hour != Hour::Night && !a.alarm;
            let k = idle.then(|| (self.rng.unit() * self.people.len() as f32) as usize)?;
            let cue = if a.ruin { Cue::Ruin } else { Cue::Idle };
            let p = self.people.get(k)?;
            let standing = matches!(
                p.task,
                Task::Rest { .. } | Task::Work { .. } | Task::Hammer { .. }
            );
            standing.then_some((k, cue))
        });
        let Some((who, cue)) = wants else {
            return;
        };
        let louder = (self.said).is_none_or(|s| weight(cue) > weight(s.cue).max(2));
        if !louder || (self.quiet > 0.0 && weight(cue) < 3) {
            return;
        }
        let pick = (self.rng.unit() * 997.0) as u32;
        let text = talk::bark(self.people[who].job, cue, a.hour, weather, pick);
        if text.is_empty() {
            return;
        }
        self.said = Some(Said {
            who,
            text,
            cue,
            left: SAID,
        });
        let between = |r: (f32, f32), u: f32| r.0 + (r.1 - r.0) * u;
        self.quiet = SAID + between(QUIET, self.rng.unit());
        self.idle = SAID + between(IDLE, self.rng.unit());
    }

    /// Something good happened: whoever is out cheers it, or for a trade
    /// only whoever dealt.
    fn moment(&mut self, cue: Cue) {
        let one = cue == Cue::Traded;
        let mut out: Vec<usize> = (0..self.people.len())
            .filter(|&k| {
                let p = &self.people[k];
                !p.indoors() && if one { p.job.grown() } else { p.job.talks() }
            })
            .collect();
        if one {
            out.sort_by_key(|&k| match self.people[k].job {
                Job::Trader => 0,
                Job::Reeve => 1,
                _ => 2,
            });
            out.truncate(1);
        }
        for k in out {
            let p = &mut self.people[k];
            p.cue = Some(cue);
            p.task = Task::Wave { left: p.pick(WAVE) };
        }
    }
}

impl Villagers {
    /// Forget everybody (a new match).
    pub fn clear(&mut self) {
        self.groups.clear();
        self.bare.clear();
        self.seen.clear();
        self.held = None;
    }

    /// Draw no villagers (the game is behind a menu, or the view is not the
    /// field's), keeping them as they are.
    pub fn hush(&mut self) {
        self.seen.clear();
    }

    /// The villagers to draw, as of the last `advance`.
    pub fn seen(&self) -> &[Seen] {
        &self.seen
    }

    /// Something good happened at `site`: the people there show it.
    pub fn moment(&mut self, site: usize, cue: Cue) {
        if let Some(g) = self.groups.get_mut(&site) {
            g.moment(cue);
        }
    }

    /// Move the villagers of the hamlets near `focus` (the camera, `distance`
    /// away) on by `dt` seconds of effects time through `day`; a hamlet's
    /// people are put out without the cottages and stalls `occupied` says a
    /// player has built on.
    pub fn advance(
        &mut self,
        dt: f32,
        focus: Vec2,
        distance: f32,
        hamlets: &Hamlets,
        day: Day,
        occupied: impl Fn((i32, i32)) -> bool,
    ) {
        let dt = dt.min(0.25);
        let near = reach(distance) + super::hamlets::SPREAD;
        self.groups
            .retain(|&i, g| g.centre.distance(focus) <= near + KEEP && !(day.gone)(i));
        // The soldiers near site `i`, as its people count them.
        let passing = |i: usize| -> Vec<(Vec2, Stance)> {
            let centre = hamlets.centre(i);
            (day.armies.iter())
                .filter(|r| r.at.distance(centre) < DREAD + WATCH)
                .filter_map(|r| Some((r.at, (day.stance)(i, r.owner)?)))
                .collect()
        };
        let close = |i: usize, passing: &[(Vec2, Stance)], stance: Stance| {
            (passing.iter()).any(|&(at, s)| s == stance && at.distance(hamlets.centre(i)) < DREAD)
        };
        let alarmed = |i: usize, passing: &[(Vec2, Stance)]| {
            close(i, passing, Stance::Hostile)
                || (day.fights.iter()).any(|f| f.distance(hamlets.centre(i)) < ALARM)
        };
        for i in 0..hamlets.len() {
            if hamlets.centre(i).distance(focus) > near
                || self.groups.contains_key(&i)
                || self.bare.contains(&i)
                || (day.gone)(i)
            {
                continue;
            }
            let start = (alarmed(i, &passing(i)), day.hour);
            match Group::found(hamlets, i, start, &occupied) {
                Some(g) => {
                    self.groups.insert(i, g);
                }
                // No door to live behind (every cottage is built over, or
                // the ground left none): nobody lives there.
                None => {
                    self.bare.insert(i);
                }
            }
        }
        for (&i, g) in &mut self.groups {
            let passing = passing(i);
            g.alarm = if alarmed(i, &passing) {
                CALM
            } else {
                (g.alarm - dt).max(0.0)
            };
            let ruin = hamlets.ruined(i);
            if g.ruin && !ruin {
                g.moment(Cue::Rebuilt);
            }
            g.ruin = ruin;
            if dt > 0.0 {
                let nodes = std::mem::take(&mut g.nodes);
                let around = Around {
                    centre: g.centre,
                    nodes: &nodes,
                    alarm: g.alarm > 0.0,
                    uneasy: close(i, &passing, Stance::Wary),
                    passing: &passing,
                    hour: day.hour,
                    wet: matches!(day.weather, WeatherKind::Rain | WeatherKind::Snow),
                    ruin,
                };
                let held = self.held.filter(|h| h.site == i);
                g.step(dt, &around, held, day.weather);
                g.nodes = nodes;
            }
        }
        self.seen.clear();
        for (&site, g) in &self.groups {
            let held = self.held.filter(|h| h.site == site && g.alarm <= 0.0);
            for (who, p) in g.people.iter().enumerate() {
                let Some(doing) = p.doing() else { continue };
                let held = held.filter(|h| h.who == who);
                self.seen.push(Seen {
                    site,
                    who,
                    job: p.job,
                    pos: p.pos,
                    facing: p.facing,
                    doing: match held {
                        Some(h) if h.point => Doing::Point,
                        Some(_) => Doing::Talk,
                        None => doing,
                    },
                    phase: p.phase,
                    // Whoever talks to you says it in the panel.
                    says: (g.said)
                        .filter(|s| s.who == who && held.is_none())
                        .map(|s| s.text),
                });
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;
    use crate::ambient::hamlets::tests::flat;

    /// Whose soldiers the hamlets of these tests count how.
    fn by_owner(_: usize, owner: PlayerId) -> Option<Stance> {
        Some(match owner {
            0 => Stance::Friendly,
            1 => Stance::Neutral,
            2 => Stance::Wary,
            3 => Stance::Hostile,
            _ => return None,
        })
    }

    fn nobody_gone(_: usize) -> bool {
        false
    }

    /// A clear day with nobody about.
    const QUIET_DAY: Day = Day {
        armies: &[],
        fights: &[],
        hour: Hour::Day,
        weather: WeatherKind::Clear,
        stance: &by_owner,
        gone: &nobody_gone,
    };

    /// The flat test map's village, town and bazaar, with their middles.
    fn world() -> (Hamlets, [Vec2; 3]) {
        let (map, sites) = flat();
        let at = |k: usize| Vec2::new(sites[k].1.0 as f32 + 0.5, sites[k].1.1 as f32 + 0.5);
        (Hamlets::new(&map), [at(0), at(1), at(2)])
    }

    fn free(_: (i32, i32)) -> bool {
        false
    }

    /// The group whose hamlet is at `at`.
    fn hamlet(v: &Villagers, at: Vec2) -> &Group {
        v.groups.values().find(|g| g.centre == at).unwrap()
    }

    /// The villagers out of doors at `at`.
    fn out(v: &Villagers, at: Vec2) -> Vec<&Villager> {
        (hamlet(v, at).people.iter())
            .filter(|p| !p.indoors())
            .collect()
    }

    /// Run `seconds` in steps of 0.1 s with the camera at `focus`.
    fn run(v: &mut Villagers, h: &Hamlets, focus: Vec2, seconds: u32, day: Day) {
        for _ in 0..seconds * 10 {
            v.advance(0.1, focus, 30.0, h, day, free);
        }
    }

    #[test]
    fn each_hamlet_has_its_roster_and_only_near_the_camera() {
        let (h, at) = world();
        for k in 0..3 {
            let mut v = Villagers::default();
            v.advance(0.1, at[k], 30.0, &h, QUIET_DAY, free);
            let jobs: Vec<Job> = hamlet(&v, at[k]).people.iter().map(|p| p.job).collect();
            assert_eq!(jobs, people::jobs(h.size(k)));
            assert_eq!(out(&v, at[k]).len(), jobs.len());
            // Far off: nobody is kept.
            v.advance(0.1, Vec2::splat(-1.0e5), 30.0, &h, QUIET_DAY, free);
            assert!(v.groups.is_empty() && v.seen().is_empty());
        }
    }

    #[test]
    fn by_day_they_walk_work_talk_and_go_in_without_leaving_the_hamlet() {
        let (h, at) = world();
        for k in 0..3 {
            let mut v = Villagers::default();
            let mut did = HashSet::new();
            let (mut went_in, mut spoke) = (false, false);
            for _ in 0..3000 {
                v.advance(0.1, at[k], 30.0, &h, QUIET_DAY, free);
                for p in out(&v, at[k]) {
                    assert!(p.pos.distance(at[k]) < 12.0, "{p:?} wandered off");
                    // And never into the well or the middle of the stalls.
                    assert!(p.pos.distance(at[k]) > 1.1, "{p:?} is on the well");
                }
                did.extend(v.seen().iter().map(|s| format!("{:?}", s.doing)));
                went_in |= out(&v, at[k]).len() < hamlet(&v, at[k]).people.len();
                // One speaks at a time.
                let words = |site| {
                    let of = |s: &&Seen| s.site == site && s.says.is_some();
                    v.seen().iter().filter(of).count()
                };
                assert!((0..3).all(|site| words(site) <= 1));
                spoke |= words(k) == 1;
            }
            for what in ["Walk", "Work", "Talk", "Stand"] {
                assert!(did.contains(what), "nobody did {what} at {k}: {did:?}");
            }
            assert!(went_in && spoke, "{k}: went in {went_in}, spoke {spoke}");
        }
    }

    #[test]
    fn people_standing_about_do_not_stand_in_each_other() {
        let (h, at) = world();
        let mut v = Villagers::default();
        let (mut close, mut pairs) = (0, 0);
        for _ in 0..3000 {
            v.advance(0.1, at[2], 30.0, &h, QUIET_DAY, free);
            let still: Vec<Vec2> = (v.seen().iter())
                .filter(|s| !matches!(s.doing, Doing::Walk | Doing::Run))
                .map(|s| s.pos)
                .collect();
            for (i, a) in still.iter().enumerate() {
                for b in &still[i + 1..] {
                    pairs += 1;
                    close += usize::from(a.distance(*b) < 0.4);
                }
            }
        }
        assert!(close * 100 < pairs, "{close} of {pairs} stood in another");
    }

    #[test]
    fn at_night_all_but_the_watchman_and_the_dog_sleep_and_dawn_wakes_them() {
        let (h, at) = world();
        let night = Day {
            hour: Hour::Night,
            ..QUIET_DAY
        };
        for k in 0..3 {
            let mut v = Villagers::default();
            run(&mut v, &h, at[k], 20, QUIET_DAY);
            assert!(out(&v, at[k]).len() > 2);
            run(&mut v, &h, at[k], 120, night);
            for p in out(&v, at[k]) {
                assert!(p.watchman || p.job == Job::Dog, "{k}: {p:?} is up");
            }
            assert!(out(&v, at[k]).iter().any(|p| p.watchman));
            let dawn = Day {
                hour: Hour::Dawn,
                ..QUIET_DAY
            };
            run(&mut v, &h, at[k], 28, dawn);
            assert!(out(&v, at[k]).len() > 2, "nobody got up at {k}");
        }
    }

    #[test]
    fn rain_keeps_the_children_and_the_old_in() {
        let (h, at) = world();
        let mut v = Villagers::default();
        let rain = Day {
            weather: WeatherKind::Rain,
            ..QUIET_DAY
        };
        run(&mut v, &h, at[1], 90, rain);
        assert!(out(&v, at[1]).iter().all(|p| !p.job.shy()));
    }

    #[test]
    fn a_fight_or_an_enemy_sends_everyone_indoors_and_they_come_out_when_it_is_quiet() {
        let (h, at) = world();
        for k in 0..3 {
            let foe = [Army {
                at: at[k] + Vec2::new(16.0, 0.0),
                owner: 3,
            }];
            let fight = [at[k] + Vec2::new(25.0, 0.0)];
            for day in [
                Day {
                    fights: &fight,
                    ..QUIET_DAY
                },
                Day {
                    armies: &foe,
                    ..QUIET_DAY
                },
            ] {
                let mut v = Villagers::default();
                run(&mut v, &h, at[k], 5, QUIET_DAY);
                run(&mut v, &h, at[k], 30, day);
                assert_eq!(out(&v, at[k]).len(), 0, "site {k}");
                // Still shut in a while after it has gone.
                run(&mut v, &h, at[k], 5, QUIET_DAY);
                assert_eq!(out(&v, at[k]).len(), 0);
                run(&mut v, &h, at[k], 12, QUIET_DAY);
                assert!(!out(&v, at[k]).is_empty(), "nobody came out at {k}");
                // Put out in the middle of it, they are indoors already.
                let mut fresh = Villagers::default();
                fresh.advance(0.1, at[k], 30.0, &h, day, free);
                assert_eq!(out(&fresh, at[k]).len(), 0);
            }
        }
    }

    #[test]
    fn they_know_friends_from_strangers_and_neither_stops_their_day_for_good() {
        let (h, at) = world();
        for (owner, want) in [(0, Doing::Wave), (1, Doing::Stand)] {
            let mut v = Villagers::default();
            run(&mut v, &h, at[1], 3, QUIET_DAY);
            let army = [Army {
                at: at[1] + Vec2::new(6.0, 0.0),
                owner,
            }];
            let day = Day {
                armies: &army,
                ..QUIET_DAY
            };
            run(&mut v, &h, at[1], 1, day);
            let looking = (v.seen().iter())
                .filter(|s| s.doing == want && s.facing.dot((army[0].at - s.pos).normalize()) > 0.9)
                .count();
            assert!(looking >= 3, "owner {owner}: only {looking} noticed");
            assert!(v.seen().iter().any(|s| s.says.is_some()));
            // An army camped there is soon old news.
            run(&mut v, &h, at[1], 14, day);
            assert!(
                (v.seen().iter()).any(|s| matches!(s.doing, Doing::Walk | Doing::Work)),
                "they stare for ever at {owner}"
            );
        }
    }

    #[test]
    fn the_children_run_up_to_friends_and_home_from_those_they_are_wary_of() {
        let (h, at) = world();
        let by = |owner| {
            [Army {
                at: at[1] + Vec2::new(12.0, 0.0),
                owner,
            }]
        };
        let mut v = Villagers::default();
        run(&mut v, &h, at[1], 3, QUIET_DAY);
        let wary = by(2);
        let day = Day {
            armies: &wary,
            ..QUIET_DAY
        };
        run(&mut v, &h, at[1], 25, day);
        assert!(out(&v, at[1]).iter().all(|p| !p.job.shy()));
        assert!(out(&v, at[1]).iter().any(|p| p.job.grown()));
        let friends = by(0);
        let day = Day {
            armies: &friends,
            ..QUIET_DAY
        };
        let mut greeted = false;
        for _ in 0..600 {
            v.advance(0.1, at[1], 30.0, &h, day, free);
            greeted |= (out(&v, at[1]).iter())
                .any(|p| p.job == Job::Child && matches!(p.task, Task::Wave { .. }));
        }
        assert!(greeted);
    }

    #[test]
    fn the_hamlets_own_guard_worries_nobody() {
        let (h, at) = world();
        let guard = [Army {
            at: at[0],
            owner: gc_sim::GRUBFOLK,
        }];
        let day = Day {
            armies: &guard,
            ..QUIET_DAY
        };
        let (mut a, mut b) = (Villagers::default(), Villagers::default());
        run(&mut a, &h, at[0], 30, day);
        run(&mut b, &h, at[0], 30, QUIET_DAY);
        assert_eq!(a.seen(), b.seen());
    }

    #[test]
    fn one_you_talk_to_stops_and_turns_to_you() {
        let (h, at) = world();
        let mut v = Villagers::default();
        run(&mut v, &h, at[0], 3, QUIET_DAY);
        let site = v.seen()[0].site;
        let me = at[0] + Vec2::new(0.0, 9.0);
        let who = (v.seen().iter())
            .find(|s| s.job == Job::Farmer)
            .unwrap()
            .who;
        v.held = Some(Held {
            site,
            who,
            toward: me,
            point: false,
        });
        run(&mut v, &h, at[0], 2, QUIET_DAY);
        let one = |v: &Villagers| *v.seen().iter().find(|s| s.who == who).unwrap();
        let was = one(&v);
        run(&mut v, &h, at[0], 20, QUIET_DAY);
        let now = one(&v);
        assert_eq!((was.pos, now.doing), (now.pos, Doing::Talk));
        assert!(now.facing.dot((me - now.pos).normalize()) > 0.95);
        v.held = None;
        run(&mut v, &h, at[0], 20, QUIET_DAY);
        assert!((v.seen().iter().find(|s| s.who == who)).is_none_or(|s| s.pos != was.pos));
    }

    #[test]
    fn nobody_cuts_through_the_well() {
        let (h, at) = world();
        let mut v = Villagers::default();
        v.advance(0.0, at[0], 30.0, &h, QUIET_DAY, free);
        // A long chord across a green: from one door to the one opposite.
        let mut g = hamlet(&v, at[0]).clone();
        let (a, b) = (0, g.nodes.len() / 2);
        let p = &mut g.people[1];
        p.pos = g.nodes[a].at;
        p.at = a;
        p.task = Task::Go {
            hop: b,
            goal: b,
            run: false,
            then: Then::Settle,
        };
        let around = Around {
            centre: at[0],
            nodes: &g.nodes,
            alarm: false,
            uneasy: false,
            passing: &[],
            hour: Hour::Day,
            wet: false,
            ruin: false,
        };
        let mut reached = false;
        for _ in 0..600 {
            p.step(0.1, &around);
            reached |= p.at == b;
            assert!(p.pos.distance(at[0]) >= 1.1, "{:?}", p.pos);
        }
        assert!(reached);
    }

    #[test]
    fn the_same_hamlet_has_the_same_days() {
        let (h, at) = world();
        let (mut a, mut b) = (Villagers::default(), Villagers::default());
        run(&mut a, &h, at[0], 60, QUIET_DAY);
        run(&mut b, &h, at[0], 60, QUIET_DAY);
        assert_eq!(a.seen(), b.seen());
    }

    #[test]
    fn a_burnt_hamlets_people_hammer_at_it_and_have_their_day_back_once_it_stands() {
        let (h0, at) = world();
        let mut h = h0;
        let mut v = Villagers::default();
        run(&mut v, &h, at[1], 5, QUIET_DAY);
        assert!(h.follow_sim(1, true));
        let mut hammered = false;
        for _ in 0..600 {
            v.advance(0.1, at[1], 30.0, &h, QUIET_DAY, free);
            hammered |= v.seen().iter().any(|s| s.doing == Doing::Hammer);
        }
        assert!(hammered, "nobody is putting it back up");
        // The camera away and back: they are still there.
        v.advance(0.1, Vec2::splat(-1.0e5), 30.0, &h, QUIET_DAY, free);
        run(&mut v, &h, at[1], 2, QUIET_DAY);
        assert!(!out(&v, at[1]).is_empty());
        h.follow_sim(1, false);
        run(&mut v, &h, at[1], 1, QUIET_DAY);
        assert!(v.seen().iter().any(|s| s.doing == Doing::Wave), "no cheer");
        run(&mut v, &h, at[1], 60, QUIET_DAY);
        assert!(v.seen().iter().all(|s| s.doing != Doing::Hammer));
        // A place razed for good is empty.
        let razed = Day {
            gone: &|_| true,
            ..QUIET_DAY
        };
        run(&mut v, &h, at[1], 1, razed);
        assert!(v.seen().is_empty());
    }
}
