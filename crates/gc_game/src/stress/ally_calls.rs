//! A computer ally answers its friend's pings (docs/18-ai.md, "AI
//! allies"), on the Four Teeth: player 0, whom nobody orders about, and a
//! General on one side, two sides with no minds against them.
//!
//! - **Help**: three regiments come at player 0's base. It calls for help:
//!   the General says it is coming, comes, sees them off and goes home.
//! - **Too many**: fourteen come. The General says no, and stays.
//! - **Own base attacked**: it calls while three stand at the General's own
//!   base: the General says no, and stays.
//! - **Ping after ping**: it calls for help every second with no enemy
//!   about: the General goes home between, and in the end stays there.
//! - **Attack**: it calls for an attack on a base it has seen, twice: the
//!   General says yes twice, goes and breaks into it.
//! - **Look**: it points at the middle of the map: a scout goes there.
//! - **Far**: it points at a corner of the map: the General goes there.
//! - **Siege**: a fellow besieger calls for an attack on the last objective,
//!   and then on the ground that comes first: no, and yes.

use gc_ai::conquest::marshal::Goal;
use gc_ai::{Ask, Call, Difficulty, Minds, Sign, Word};
use gc_data::Faction::{self, Brood, CarrionConcord, EmberClans};
use gc_fixed::FxVec2;
use gc_sim::{Command, PlayerCommand, RegimentHandle, TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::SiegeFortress;
use glam::Vec2;

use super::arena::Real;
use super::{Report, Scenario, seconds};
use crate::conquest;
use crate::conquest_golden::{Kit, main_of, regiments_of};
use crate::convert::from_fx_vec;
use crate::headless::Headless;
use crate::siege_plan;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "ally-calls",
    about: "a General answers its ally's pings: it comes to help, says no to a lost cause or with enemies at home, attacks where asked, has a look, and isn't led about for ever",
    budget_ms: 30_000,
    run,
};

/// The Four Teeth.
const MAP: usize = 1;
const SEED: u64 = 5;
const SIDES: [Faction; 4] = [EmberClans, EmberClans, CarrionConcord, Brood];
const TEAMS: [u8; 4] = [0, 0, 1, 1];
/// The one who calls, the one who answers, and whom they are up against.
const FRIEND: u8 = 0;
const ALLY: u8 = 1;
const FOE: u8 = 2;
/// The answer must come within this many seconds.
const ANSWERS_WITHIN: u32 = 5;
/// A regiment this near a place has come to it, tiles.
const THERE: f32 = 35.0;

fn run(real: &Real, report: &mut Report) {
    help(real, report);
    too_many(real, report);
    own_base_attacked(real, report);
    ping_after_ping(real, report);
    attack(real, report);
    look(real, report);
    siege(real, report);
    far(real, report);
}

struct Piece {
    world: World,
    minds: Minds,
    /// Each player's main building's middle, and its fighter.
    homes: [Vec2; 4],
    fighters: [u16; 4],
}

impl Piece {
    /// The match opened, with `army` of the General's regiments before its
    /// base, and the General awake.
    fn new(real: &Real, report: &mut Report, army: i32) -> Piece {
        let game =
            Headless::new(real, conquest::make_map(MAP, 0, SEED), &SIDES, SEED).sided(&TEAMS);
        let plan = game.plan(gc_ui::lobby::Tempo::Standard, Victories::BOTH);
        let mut world = game.world(&plan);
        game.open(&mut world, |w, orders| report.tick(w, orders));
        let kits = SIDES.map(|f| Kit::of(&real.data, &real.table, f));
        let homes = std::array::from_fn(|p| {
            let main = main_of(&world, &kits[p], p as u8).expect("a main building");
            from_fx_vec(main.centre())
        });
        let minds = general(&game);
        let mut piece = Piece {
            world,
            minds,
            homes,
            fighters: kits.map(|k| k.fighter),
        };
        let front = piece.before(ALLY, 24.0);
        piece.spawn(report, ALLY, army, front);
        piece
    }

    /// The point `tiles` out from `player`'s main building towards the
    /// middle of the map.
    fn before(&self, player: u8, tiles: f32) -> Vec2 {
        let home = self.homes[usize::from(player)];
        home + (self.middle() - home).normalize() * tiles
    }

    fn middle(&self) -> Vec2 {
        self.homes.iter().sum::<Vec2>() / 4.0
    }

    /// `n` of `player`'s regiments of fighters about `at`.
    fn spawn(&mut self, report: &mut Report, player: u8, n: i32, at: Vec2) {
        let unit = self.fighters[usize::from(player)];
        let (x, y) = (at.x as i32, at.y as i32);
        let mut left = n;
        for (x, y) in conquest::ring([x, y, 1, 1], 0).step_by(37).take(400) {
            if left == 0 {
                return;
            }
            let command = Command::SpawnRegiment {
                unit,
                position: FxVec2::from_ints(x, y),
                facing: gc_sim::scenario::NORTH,
            };
            let stats = report.tick(&mut self.world, &[PlayerCommand { player, command }]);
            left -= stats.commands_applied as i32;
        }
        assert_eq!(left, 0, "no room for {n} regiments near {at}");
    }

    /// Player 0 pings. What the General said before is forgotten, so the
    /// next word is its answer.
    fn call(&mut self, ask: Ask, at: Vec2) {
        let from = FRIEND;
        self.minds.words();
        self.minds.hear(&self.world, Call { from, ask, at });
    }

    /// What the General's army is about.
    fn goal(&self) -> Goal {
        goal(&self.minds)
    }

    /// Play `secs` seconds, or till `enough`. How long that took, if so.
    fn play(
        &mut self,
        report: &mut Report,
        secs: u32,
        mut enough: impl FnMut(&World, &mut Minds) -> bool,
    ) -> Option<u32> {
        let began = self.world.tick_count();
        let mut cmds = Vec::new();
        while self.world.tick_count() < began + secs * TICKS_PER_SECOND {
            cmds.clear();
            self.minds.tick(&self.world, &mut cmds);
            report.tick(&mut self.world, &cmds);
            if enough(&self.world, &mut self.minds) {
                return Some(self.world.tick_count() - began);
            }
        }
        None
    }

    /// The General's answer to a call just made.
    fn answer(&mut self, report: &mut Report, what: &str) -> Option<Word> {
        let mut said = None;
        self.play(report, ANSWERS_WITHIN, |_, minds| {
            said = minds.words().into_iter().next();
            said.is_some()
        });
        let line = said
            .as_ref()
            .map_or("nothing".into(), |w: &Word| format!("\"{}\"", w.line));
        report.metric(format!("{what}: it says"), line);
        said
    }

    fn army(&self) -> Vec<RegimentHandle> {
        regiments_of(&self.world, ALLY, self.fighters[usize::from(ALLY)])
    }
}

/// The General alone.
fn general(game: &Headless) -> Minds {
    let mut minds = game.minds();
    minds.add(game.mind(usize::from(ALLY), Difficulty::General, 7, None));
    minds
}

fn goal(minds: &Minds) -> Goal {
    let realm = minds.get(ALLY).and_then(|m| m.realm());
    realm.expect("the General").marshal.goal
}

/// How many of `army` are within [`THERE`] of `at`.
fn there(world: &World, army: &[RegimentHandle], at: Vec2) -> usize {
    (army.iter().filter_map(|&h| world.regiments.get(h)))
        .filter(|r| from_fx_vec(r.position).distance(at) <= THERE)
        .count()
}

/// The soldiers `player` has within [`THERE`] of `at`.
fn soldiers(world: &World, player: u8, at: Vec2) -> u32 {
    (world.regiments.iter())
        .filter(|r| r.owner == player && from_fx_vec(r.position).distance(at) <= THERE)
        .map(|r| u32::from(r.models))
        .sum()
}

fn help(real: &Real, report: &mut Report) {
    let mut p = Piece::new(real, report, 7);
    let (at, home) = (p.homes[usize::from(FRIEND)], p.homes[usize::from(ALLY)]);
    let front = p.before(FRIEND, 14.0);
    p.spawn(report, FOE, 3, front);
    p.play(report, 5, |_, _| false);
    p.call(Ask::Help, at);
    let said = p.answer(report, "help");
    let army = p.army();
    let came = p.play(report, 150, |w, _| there(w, &army, at) >= 4);
    let clear = p.play(report, 120, |w, _| soldiers(w, FOE, at) == 0);
    let back = p.play(report, 240, |w, _| there(w, &army, at) == 0);
    report.metric("help: tiles between the bases", at.distance(home).round());
    report.metric("help: four regiments there after", seconds(came));
    report.metric("help: and the enemy gone after", seconds(clear));
    report.metric("help: and all home again after", seconds(back));
    report.check(
        "the General says it is coming to help",
        said.is_some_and(|w| w.sign.is_some_and(|(s, _)| s == Sign::OnMyWay)),
    );
    report.check("it brings four regiments or more", came.is_some());
    report.check(
        "the enemy at its friend's base is seen off",
        clear.is_some(),
    );
    report.check("it doesn't stay for ever", back.is_some());
}

fn too_many(real: &Real, report: &mut Report) {
    let mut p = Piece::new(real, report, 4);
    let at = p.homes[usize::from(FRIEND)];
    let front = p.before(FRIEND, 14.0);
    for foe in [FOE, FOE + 1] {
        p.spawn(report, foe, 7, front);
    }
    p.play(report, 2, |_, _| false);
    p.call(Ask::Help, at);
    let said = p.answer(report, "too many");
    let army = p.army();
    let went = p.play(report, 60, |w, _| there(w, &army, at) > 0);
    report.check(
        "the General says no to a lost cause",
        said.is_some_and(|w| w.sign.is_none()),
    );
    report.check("and doesn't go", went.is_none());
}

fn own_base_attacked(real: &Real, report: &mut Report) {
    let mut p = Piece::new(real, report, 5);
    let at = p.homes[usize::from(FRIEND)];
    let front = p.before(ALLY, 14.0);
    p.spawn(report, FOE, 3, front);
    p.play(report, 2, |_, _| false);
    p.call(Ask::Help, at);
    let said = p.answer(report, "own base attacked");
    report.check(
        "the General says no with enemies at its own base",
        said.is_some_and(|w| w.sign.is_none()),
    );
    report.check("and defends it", matches!(p.goal(), Goal::Defend(_)));
}

fn ping_after_ping(real: &Real, report: &mut Report) {
    const SECONDS: u32 = 270;
    let mut p = Piece::new(real, report, 5);
    let at = p.homes[usize::from(FRIEND)];
    p.play(report, 5, |_, _| false);
    let (mut helped, mut times, mut words) = (0, 0, 0);
    for _ in 0..SECONDS {
        let was = p.goal();
        let from = FRIEND;
        p.minds.hear(
            &p.world,
            Call {
                from,
                ask: Ask::Help,
                at,
            },
        );
        p.play(report, 1, |_, _| false);
        words += p.minds.words().len();
        let helps = |g| matches!(g, Goal::Aid(_));
        helped += u32::from(helps(p.goal()));
        times += u32::from(helps(p.goal()) && !helps(was));
    }
    report.metric("ping after ping: times it set out", times);
    report.metric("ping after ping: seconds it helped", helped);
    report.metric("ping after ping: lines it said", words);
    report.check(
        "a string of pings doesn't keep the General for ever",
        (1..=4).contains(&times) && helped < SECONDS * 3 / 4,
    );
    report.check("nor have it chatter", words as u32 <= SECONDS / 6 + 1);
}

fn far(real: &Real, report: &mut Report) {
    let edge = conquest::make_map(MAP, 0, SEED).tiles as f32 - 2.0;
    let mut came = 0;
    // (An enemy lives by each of the other two.)
    for x in [2.0, edge] {
        let mut p = Piece::new(real, report, 5);
        let at = Vec2::new(x, 2.0);
        p.play(report, 3, |_, _| false);
        p.call(Ask::Attack, at);
        let said = p.answer(report, "a corner of the map");
        let army = p.army();
        let went = p.play(report, 240, |w, _| there(w, &army, at) >= 4);
        came += usize::from(said.is_some_and(|w| w.sign.is_some()) && went.is_some());
    }
    report.check(
        "the General goes to a corner of the map if asked",
        came == 2,
    );
}

fn siege(real: &Real, report: &mut Report) {
    let sides = [EmberClans, EmberClans, CarrionConcord, Brood];
    let fortress = SiegeFortress::Castle;
    let (game, mut world, roles) = siege_plan::headless_sized(real, MAP, &sides, 2, SEED, fortress);
    assert!([FRIEND, ALLY].iter().all(|p| roles.attackers.contains(p)));
    let mut minds = general(&game);
    let mut play = |world: &mut World, minds: &mut Minds, secs: u32| {
        let mut cmds = Vec::new();
        for _ in 0..secs * TICKS_PER_SECOND {
            cmds.clear();
            minds.tick(world, &mut cmds);
            report.tick(world, &cmds);
        }
    };
    // (Its opening's army is all it needs: which ground, not how it goes.
    // Two Generals can stand before the keep, the last ground, in five
    // minutes, so it is asked well before that.)
    play(&mut world, &mut minds, 90);
    let last = |w: &World| {
        w.holdings()
            .iter()
            .find(|h| h.last)
            .map(|h| from_fx_vec(h.at))
    };
    let first = |w: &World| {
        (w.holdings().iter())
            .filter(|h| !h.holder.is_some_and(|p| p < 2))
            .min_by_key(|h| (h.last, h.act, h.holder.is_some()))
            .map(|h| from_fx_vec(h.at))
    };
    let mut says = Vec::new();
    for at in [last(&world), first(&world)] {
        let (from, at) = (FRIEND, at.expect("ground to take"));
        minds.words();
        minds.hear(
            &world,
            Call {
                from,
                ask: Ask::Attack,
                at,
            },
        );
        play(&mut world, &mut minds, 7);
        says.push(minds.words().into_iter().next());
    }
    let line = |w: &Option<Word>| w.as_ref().map_or("nothing".into(), |w| w.line.clone());
    let lines: Vec<String> = says.iter().map(line).collect();
    report.metric("siege: it says", format!("{lines:?}"));
    report.check(
        "a besieging General goes for no ground out of its turn",
        says[0].as_ref().is_some_and(|w| w.sign.is_none()),
    );
    report.check(
        "and for the ground that comes first when asked",
        says[1].as_ref().is_some_and(|w| w.sign.is_some())
            && matches!(goal(&minds), Goal::Heart(_)),
    );
}

fn attack(real: &Real, report: &mut Report) {
    let mut p = Piece::new(real, report, 9);
    let at = p.homes[usize::from(FOE)];
    // A friend's regiment has a look at the base, so its side knows of it.
    let front = p.before(FOE, 16.0);
    p.spawn(report, FRIEND, 1, front);
    p.play(report, 2, |_, _| false);
    let standing = |w: &World| -> u32 {
        (w.structures()
            .into_iter()
            .flat_map(gc_sim::Structures::iter))
        .filter(|v| v.owner == FOE)
        .map(|v| v.hp)
        .sum()
    };
    let whole = standing(&p.world);
    p.call(Ask::Attack, at + Vec2::splat(8.0));
    let said = p.answer(report, "attack");
    p.play(report, 7, |_, _| false);
    p.call(Ask::Attack, at);
    let again = p.answer(report, "attack, asked again");
    let hit = p.play(report, 240, |w, _| standing(w) < whole * 3 / 4);
    report.metric("attack: a quarter of the base down after", seconds(hit));
    report.check(
        "the General says it attacks there",
        [said, again]
            .iter()
            .flatten()
            .filter(|w| w.sign.is_some_and(|(s, _)| s == Sign::Attack))
            .count()
            == 2,
    );
    report.check("and breaks into the base", hit.is_some());
}

fn look(real: &Real, report: &mut Report) {
    let mut p = Piece::new(real, report, 4);
    let at = p.middle();
    p.play(report, 5, |_, _| false);
    p.call(Ask::Look, at);
    let said = p.answer(report, "look");
    let army = p.army();
    let seen = p.play(report, 150, |w, _| {
        (army.iter().filter_map(|&h| w.regiments.get(h)))
            .any(|r| from_fx_vec(r.position).distance(at) <= 16.0)
    });
    report.metric("look: a scout there after", seconds(seen));
    report.check(
        "the General says it will have a look",
        said.is_some_and(|w| w.sign.is_some()),
    );
    report.check("and a scout of its goes there", seen.is_some());
}
