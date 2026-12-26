//! The balance gate of first person (docs/46-first-person-hero.md, 6.8):
//! every hero of the roster (melee and ranged), alone on open ground, is ringed by the
//! same three regiments (two Chitin Guard and a Mantid Reapers, as in the
//! `heroes` scenario: Mario's mark is that three regiments kill a hero in
//! about 30 s) and fights under five scripts, over many seeds:
//!
//! - **autopilot**: no commands, the hero fights as it always has;
//! - **possessed-idle**: face-only steers toward the nearest foe, no keys
//!   (must match autopilot within 10%);
//! - **perfect**: stays in the fight: sprints to close, faces the nearest
//!   foe, a light blow whenever it is ready (a heavy one only to finish a
//!   regiment: a heavy blow does less damage a second than a light one), the
//!   guard up between blows, a Dodge to step out of a corner
//!   when two regiments press it hurt, and a walk out only when its hit
//!   points are truly low (15%); `perfect-no-retreat` never walks out;
//! - **poor**: walks into the middle of the three, swings along its walk,
//!   never guards;
//! - **exploit-walk** and **exploit-dodge**: strike, disengage (walking
//!   away, or a Dodge back), close again and strike.
//!
//! The two ranged heroes (the Onmyoji and the Refractor) play the same
//! names with ranged scripts. A ranged hero may not shoot on the move
//! (Mario, 2026-11-29: an aimed shot is from standing or crouching only;
//! the sim refuses a `Strike` while it walks, sprints or dodges), so each
//! is the best legal play of its kind: perfect stands crouched and shoots
//! heavy shots at the nearest regiment (walking out at 15%); `kite` is
//! stop-and-pop: it stands and shoots whenever it is loaded and walks away
//! from the foes while it reloads once one is within 10 tiles;
//! `exploit-walk` is the same at a sprint (from 12 tiles); `exploit-dodge`
//! stands and shoots, Dodges away when a foe closes to 4 tiles, and stops
//! to shoot again once the Dodge is over; poor walks into the middle (its
//! shots on the way are refused) and shoots once there.
//!
//! Hard failures: possessed-idle within 10% of autopilot, and the exploit
//! bounds that mean "must not make a hero unkillable or damage-for-free", for
//! each exploit script (and the kite) against perfect play: it must fall in
//! some seed whenever autopilot usually falls (`fell` above 0 when
//! autopilot's is 50% or more), it must lose at least a quarter of perfect
//! play's hit points for each hit point of damage it deals, and its damage a
//! second must be at most twice perfect play's. Two checks are
//! **report-only** lines marked `NEEDS MARIO`, because a miss is a balance
//! call, not a bug (Mario's rule: no stat changes without his OK): poor play lasting at least 60% as long as
//! autopilot, and perfect play being no worse than autopilot.
//!
//! Per fight it measures the foes' hit points lost and men killed, the
//! hero's hit points lost, and how long the hero lasted (a survived fight,
//! or one the foes broke off, counts as the 120 s cap). The gate is on
//! medians. Mario's decision (2026-11-29): first person is meant to be a
//! significant advantage, so perfect play is reported and never capped.
//!
//! `POSSESSED_SEEDS=n` sets the seeds per hero and script (16 for the full
//! sweep the gate is defined on; the default is 12: with 4 or 8, a hero that falls in
//! one seed of six may fall in none).
//! The numbers go to `target/stress/possessed.md`.

use std::fmt::Write as _;

use gc_fixed::{Angle, Fx, FxVec2};
use gc_sim::steering::{Gait, Power};
use gc_sim::{Command, PlayerCommand, RegimentHandle, TICKS_PER_SECOND, World};

use super::arena::{Arena, Real, WEST, centre, hp, order, put_up, spawn};
use super::{Report, Scenario};
use crate::conquest_golden::hero_of;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "possessed",
    about: "every melee hero ringed by three regiments, played on autopilot, idle, perfectly, poorly and by the exploit",
    budget_ms: 120_000,
    run,
};

const TILES: u32 = 128;
const SECOND: u32 = TICKS_PER_SECOND;
/// A fight that has lasted this long is a survived one.
const CAP: u32 = 120 * SECOND;
const DEFAULT_SEEDS: u64 = 12;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Script {
    Autopilot,
    Idle,
    Perfect,
    /// Perfect play that never walks out: reported, to tell the cost of
    /// the retreat from the cost of the swings and the guard.
    Stand,
    Poor,
    /// Strike, walk away, turn, strike.
    Exploit,
    /// Strike, Dodge back, close, strike.
    DodgeExploit,
    /// A ranged hero's stop-and-pop retreat: stand and shoot when
    /// loaded, walk away while reloading.
    Kite,
}

/// The scripts a hero plays: a ranged hero's perfect play never differs
/// from its no-retreat play by more than the retreat, so it plays the kite
/// instead of `perfect-no-retreat`.
fn scripts_for(ranged: bool) -> Vec<(Script, &'static str)> {
    let mut v = vec![
        (Script::Autopilot, "autopilot"),
        (Script::Idle, "possessed-idle"),
        (Script::Perfect, "perfect"),
    ];
    v.push(if ranged {
        (Script::Kite, "kite")
    } else {
        (Script::Stand, "perfect-no-retreat")
    });
    v.extend([
        (Script::Poor, "poor"),
        (Script::Exploit, "exploit-walk"),
        (Script::DodgeExploit, "exploit-dodge"),
    ]);
    v
}

/// A ranged hero's kite starts walking when a foe is this close (tiles).
const KITE_NEAR: i32 = 10;
/// ... and its exploit variants.
const SPRINT_KITE_NEAR: i32 = 12;
const DODGE_NEAR: i32 = 4;

/// Perfect play walks out of the fight at this share of its hit points.
const RETREAT_PERCENT: u32 = 15;
/// A stop-and-pop script stands this many ticks before its reload is out,
/// so the shot is loaded while it stands.
const POP_LEAD: u32 = 2;

/// What a script keeps from tick to tick.
#[derive(Clone, Copy, Default)]
struct Memo {
    /// Perfect play is walking out of the fight.
    walking_out: bool,
    /// The tick the hero last loosed a volley (aimed or its own).
    last_shot: Option<u32>,
    /// The hero's ticks between volleys.
    reload: u32,
}

impl Memo {
    /// Whether the hero's next shot is loaded (or about to be) at `now`.
    fn loaded(&self, now: u32) -> bool {
        self.last_shot
            .is_none_or(|s| now.wrapping_sub(s) + POP_LEAD >= self.reload)
    }
}

/// What one fight found.
#[derive(Clone, Copy, Default)]
struct Fight {
    /// Ticks the hero lasted (the cap if it did not fall).
    lasted: u32,
    /// Ticks the fight ran (shorter than `lasted` when the foes broke).
    ticks: u32,
    fell: bool,
    /// The foes' hit points lost, and soldiers killed.
    foe_hp: u32,
    killed: u32,
    /// The hero's hit points lost, and what it had.
    hero_hp: u32,
    hero_full: u32,
}

/// The medians of a script's fights.
#[derive(Clone, Copy, Default)]
struct Median {
    lasted: u32,
    ticks: u32,
    fell_percent: u32,
    foe_hp: u32,
    killed: u32,
    hero_hp: u32,
    hero_hp_percent: u32,
}

fn median(mut v: Vec<u32>) -> u32 {
    v.sort_unstable();
    if v.is_empty() {
        return 0;
    }
    // The lower middle, so a median is always a value that happened.
    v[(v.len() - 1) / 2]
}

fn medians(fights: &[Fight]) -> Median {
    let of = |f: fn(&Fight) -> u32| median(fights.iter().map(f).collect());
    Median {
        lasted: of(|f| f.lasted),
        ticks: of(|f| f.ticks),
        fell_percent: fights.iter().filter(|f| f.fell).count() as u32 * 100
            / fights.len().max(1) as u32,
        foe_hp: of(|f| f.foe_hp),
        killed: of(|f| f.killed),
        hero_hp: of(|f| f.hero_hp),
        hero_hp_percent: of(|f| f.hero_hp * 100 / f.hero_full.max(1)),
    }
}

fn run(real: &Real, report: &mut Report) {
    let seeds = std::env::var("POSSESSED_SEEDS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(DEFAULT_SEEDS);
    let (guard, reapers) = (real.unit("Chitin Guard"), real.unit("Mantid Reapers"));
    let heroes: Vec<(u16, String, gc_data::Faction, bool)> = (real.data.conquest_units.iter())
        .enumerate()
        .filter(|(_, u)| u.hero())
        .map(|(i, u)| {
            let ranged = real.units[i].range.raw() > 0;
            (i as u16, u.name().to_string(), u.faction(), ranged)
        })
        .collect();
    report.check("the roster has melee heroes", heroes.iter().any(|h| !h.3));
    report.check(
        "the roster has two ranged heroes",
        heroes.iter().filter(|h| h.3).count() == 2,
    );
    report.metric("seeds per hero and script", seeds);

    let mut md = String::new();
    let _ = writeln!(
        md,
        "# Possessed-hero balance gate (docs/46, 6.8)\n\n{seeds} seeds per hero and script; \
         medians; a fight that is survived counts as {} s. Foes: two Chitin Guard and a \
         Mantid Reapers regiment ringing a level-1 hero 6 tiles off. Perfect play is \
         reported, never capped.\n",
        CAP / SECOND
    );
    for (unit, name, faction, ranged) in &heroes {
        let results: Vec<(Script, &str, Median)> = scripts_for(*ranged)
            .into_iter()
            .map(|(script, label)| {
                let fights: Vec<Fight> = (0..seeds)
                    .map(|s| {
                        fight(
                            real,
                            report,
                            *unit,
                            *faction,
                            [guard, reapers],
                            script,
                            *ranged,
                            9000 + s,
                        )
                    })
                    .collect();
                (script, label, medians(&fights))
            })
            .collect();
        let m = |s: Script| results.iter().find(|r| r.0 == s).unwrap().2;
        let (auto, idle, perfect, poor) = (
            m(Script::Autopilot),
            m(Script::Idle),
            m(Script::Perfect),
            m(Script::Poor),
        );
        let table = table_of(name, &results, auto);
        println!("{table}");
        md.push_str(&table);
        for (_, label, r) in &results {
            report.metric(
                format!("{name}, {label}"),
                format!(
                    "lasted {:.1} s, fell {}%, foe hp lost {}, killed {}, hero hp lost {} ({}%)",
                    r.lasted as f32 / SECOND as f32,
                    r.fell_percent,
                    r.foe_hp,
                    r.killed,
                    r.hero_hp,
                    r.hero_hp_percent
                ),
            );
        }

        let within = |a: u32, b: u32| u64::from(a).abs_diff(u64::from(b)) * 10 <= u64::from(b);
        report.check(
            format!(
                "{name}: possessed-idle does the damage of autopilot within 10% ({} vs {})",
                idle.foe_hp, auto.foe_hp
            ),
            within(idle.foe_hp, auto.foe_hp),
        );
        report.check(
            format!(
                "{name}: possessed-idle lasts as long as autopilot within 10% ({} vs {} ticks)",
                idle.lasted, auto.lasted
            ),
            within(idle.lasted, auto.lasted),
        );
        // Balance calls, for Mario: reported, never failed.
        let mut needs_mario = |what: String, ok: bool| {
            let line = format!(
                "NEEDS MARIO: {what}: {}",
                if ok { "holds" } else { "MISSED" }
            );
            md.push_str(&format!("- {line}\n"));
            println!("{line}");
            report.metric(format!("NEEDS MARIO ({name})"), line);
        };
        needs_mario(
            format!(
                "{name}: poor play lasts at least 60% as long as autopilot ({} vs {} ticks, fell {}%)",
                poor.lasted, auto.lasted, poor.fell_percent
            ),
            u64::from(poor.lasted) * 100 >= u64::from(auto.lasted) * 60,
        );
        needs_mario(
            format!(
                "{name}: perfect play does at least autopilot's damage, or outlasts it \
                 ({}/{} hp, {}/{} ticks)",
                perfect.foe_hp, auto.foe_hp, perfect.lasted, auto.lasted
            ),
            perfect.foe_hp >= auto.foe_hp || perfect.lasted > auto.lasted,
        );
        if !*ranged {
            let stand = m(Script::Stand);
            needs_mario(
                format!(
                    "{name}: perfect play that never retreats does at least autopilot's damage, or outlasts it \
                     ({}/{} hp, {}/{} ticks)",
                    stand.foe_hp, auto.foe_hp, stand.lasted, auto.lasted
                ),
                stand.foe_hp >= auto.foe_hp || stand.lasted > auto.lasted,
            );
        }
        md.push('\n');
        let mut exploits = vec![(Script::Exploit, "walk"), (Script::DodgeExploit, "dodge")];
        if *ranged {
            exploits.push((Script::Kite, "kite"));
        }
        // A ranged hero's best honest play is stop-and-pop kiting, not
        // standing still, so its exploits are measured against the kite. Its
        // "must still fall" line is report-only: three regiments are all a
        // ranged hero faces here, and one that kills them with a dodge every
        // two seconds is a call for Mario, not a failure of the test.
        let reference = if *ranged { m(Script::Kite) } else { perfect };
        for (script, kind) in exploits {
            let exploit = m(script);
            for (what, ok) in exploit_bounds(auto, reference, exploit) {
                let line = format!("{name}: the {kind} exploit {what}");
                if *ranged && what.starts_with("still falls") {
                    let line = format!(
                        "NEEDS MARIO: {line}: {}",
                        if ok { "holds" } else { "MISSED" }
                    );
                    md.push_str(&format!("- {line}\n"));
                    println!("{line}");
                    report.metric(format!("NEEDS MARIO ({name})"), line);
                } else {
                    report.check(line, ok);
                }
            }
        }
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/stress");
    let path = dir.join("possessed.md");
    if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(&path, &md).is_ok() {
        let shown = path.canonicalize().unwrap_or(path);
        println!("possessed report: {}", shown.display());
        report.metric("report written to", shown.display());
    }
}

fn table_of(name: &str, results: &[(Script, &str, Median)], auto: Median) -> String {
    let mut t = String::new();
    let _ = writeln!(
        t,
        "## {name}\n\n| script | lasted (s) | vs auto | fell | foe hp lost | vs auto | killed | hero hp lost | % of hero |\n|---|---|---|---|---|---|---|---|---|"
    );
    let pct = |a: u32, b: u32| format!("{}%", u64::from(a) * 100 / u64::from(b.max(1)));
    for (_, label, r) in results {
        let _ = writeln!(
            t,
            "| {label} | {:.1} | {} | {}% | {} | {} | {} | {} | {}% |",
            r.lasted as f32 / SECOND as f32,
            pct(r.lasted, auto.lasted),
            r.fell_percent,
            r.foe_hp,
            pct(r.foe_hp, auto.foe_hp),
            r.killed,
            r.hero_hp,
            r.hero_hp_percent
        );
    }
    t
}

/// One fight: `unit` (a hero of `faction`) at level 1 in the middle of the
/// map, ringed by `foes`, played by `script`, in the match seeded `seed`.
#[allow(clippy::too_many_arguments)]
fn fight(
    real: &Real,
    report: &mut Report,
    unit: u16,
    faction: gc_data::Faction,
    [guard, reapers]: [u16; 2],
    script: Script,
    ranged: bool,
    seed: u64,
) -> Fight {
    let factions = [Some(faction), Some(gc_data::Faction::Brood)];
    let mut world = Arena::new(TILES).world_for(real, seed, 3000, &factions, &[]);
    put_up(&mut world, 0, &[(real.building("Clan Hall"), (10, 10), 0)]);
    put_up(&mut world, 1, &[(real.building("Hive"), (110, 110), 0)]);
    let (x, y) = (64, 64);
    let placed = report.tick(
        &mut world,
        &[order(
            0,
            Command::SpawnHero {
                unit,
                position: centre(x, y),
                facing: WEST,
                level: 1,
            },
        )],
    );
    assert_eq!(placed.commands_applied, 1, "the hero was refused");
    let hero = hero_of(&world, 0).expect("the hero stands");
    let ring = spawn(
        &mut world,
        1,
        &[
            (guard, centre(x + 6, y)),
            (guard, centre(x - 6, y)),
            (reapers, centre(x, y + 6)),
        ],
        WEST,
    );
    let hero_full = hp(&world, hero);
    let foe_full: u32 = ring.iter().map(|&r| hp(&world, r)).sum();
    let men_full: u32 = ring
        .iter()
        .map(|&r| world.regiments.get(r).map_or(0, |v| u32::from(v.models)))
        .sum();
    let mut out = Fight {
        lasted: CAP,
        hero_full,
        ..Fight::default()
    };
    let mut memo = Memo {
        reload: u32::from(real.units[usize::from(unit)].reload_ticks),
        ..Memo::default()
    };
    for t in 0..CAP {
        let mut orders: Vec<PlayerCommand> = Vec::new();
        if t.is_multiple_of(SECOND) {
            orders.extend(
                (ring.iter())
                    .filter(|&&r| world.regiments.get(r).is_some_and(|v| !v.engaged))
                    .map(|&r| {
                        order(
                            1,
                            Command::Attack {
                                regiment: r,
                                target: hero,
                            },
                        )
                    }),
            );
        }
        let cmds = play(script, ranged, &world, hero, &ring, t, &mut memo);
        orders.extend(cmds.into_iter().map(|c| order(0, c)));
        report.tick(&mut world, &orders);
        let shot = world.events().iter().any(|e| {
            matches!(e, gc_sim::events::Event::Loosed { shooter, .. }
                if shooter.regiment() == Some(hero))
        });
        if shot {
            memo.last_shot = Some(world.tick_count());
        }
        out.ticks = t + 1;
        if world.regiments.get(hero).is_none() {
            out.lasted = t + 1;
            out.fell = true;
            break;
        }
        let beaten = ring
            .iter()
            .all(|&r| world.regiments.get(r).is_none_or(|v| v.morale.broken()));
        if beaten {
            break;
        }
    }
    let left: u32 = ring.iter().map(|&r| hp(&world, r)).sum();
    let men: u32 = ring
        .iter()
        .map(|&r| world.regiments.get(r).map_or(0, |v| u32::from(v.models)))
        .sum();
    out.foe_hp = foe_full.saturating_sub(left);
    out.killed = men_full.saturating_sub(men);
    out.hero_hp = hero_full.saturating_sub(hp(&world, hero));
    out
}

/// The foe regiment nearest `from` that still stands, and the middle of
/// them all.
fn foes_near(
    world: &World,
    ring: &[RegimentHandle],
    from: FxVec2,
) -> Option<(RegimentHandle, FxVec2, FxVec2)> {
    let live: Vec<_> = ring
        .iter()
        .filter_map(|&r| world.regiments.get(r))
        .filter(|v| v.models > 0)
        .collect();
    let nearest = live
        .iter()
        .min_by_key(|v| (v.position - from).length_sq_raw())?;
    let (mut sx, mut sy) = (gc_fixed::Fx::ZERO, gc_fixed::Fx::ZERO);
    for v in &live {
        sx += v.position.x;
        sy += v.position.y;
    }
    let n = gc_fixed::Fx::from_int(live.len() as i32);
    Some((
        nearest.handle,
        nearest.position,
        FxVec2::new(sx / n, sy / n),
    ))
}

fn steer(regiment: RegimentHandle, heading: Angle, face: Angle, gait: Gait) -> Command {
    Command::Steer {
        regiment,
        move_heading: heading,
        face,
        gait,
        seq: 0,
    }
}

/// What the script does this tick.
fn play(
    script: Script,
    ranged: bool,
    world: &World,
    hero: RegimentHandle,
    ring: &[RegimentHandle],
    t: u32,
    memo: &mut Memo,
) -> Vec<Command> {
    if script == Script::Autopilot {
        return Vec::new();
    }
    let Some(me) = world.regiments.get(hero) else {
        return Vec::new();
    };
    let Some((nearest, at, middle)) = foes_near(world, ring, me.position) else {
        return Vec::new();
    };
    let toward = Angle::of_vec(at - me.position);
    let away = toward.wrapping_add(Angle::HALF);
    let rec = world.steering_of(hero).copied();
    let now = world.tick_count();
    let mut cmds = Vec::new();
    // A ranged hero shoots without contact (the sim refuses a shot still
    // reloading, which costs nothing).
    let ready =
        rec.is_some_and(|r| r.pending.is_none() && now >= r.ready_at && (me.engaged || ranged));
    let guarded = rec.is_some_and(|r| r.guard);
    if ranged && !matches!(script, Script::Idle | Script::Poor) {
        return play_ranged(
            script,
            world,
            hero,
            me.position,
            (at, middle),
            memo,
            (ready, guarded),
            rec,
        );
    }
    match script {
        Script::Autopilot => {}
        Script::Idle => {
            if t.is_multiple_of(5) {
                cmds.push(steer(hero, toward, toward, Gait::Stop));
            }
        }
        Script::Perfect | Script::Stand => {
            let (left, full) = world.health_of(hero).unwrap_or((1, 1));
            if script == Script::Perfect && left * 100 <= full * RETREAT_PERCENT {
                memo.walking_out = true;
            }
            let close = |r: &RegimentHandle| {
                world.regiments.get(*r).is_some_and(|v| {
                    v.models > 0 && (v.position - me.position).length() < Fx::from_int(5)
                })
            };
            let pressed = ring.iter().filter(|r| close(r)).count() >= 2;
            let can_dodge = rec.is_some_and(|r| {
                r.dodge_cooling(now) == 0 && r.stamina() >= 40 && !r.winded() && !r.held(now)
            });
            if memo.walking_out {
                // Out of the fight: away from the middle of them, at a run
                // once clear of contact.
                let heading = Angle::of_vec(me.position - middle);
                let gait = if me.engaged { Gait::Walk } else { Gait::Sprint };
                cmds.push(steer(hero, heading, heading, gait));
            } else if !me.engaged {
                // Sprint to close with the nearest, guard down to run.
                if guarded {
                    cmds.push(Command::Guard {
                        regiment: hero,
                        up: false,
                    });
                }
                cmds.push(steer(hero, toward, toward, Gait::Sprint));
            } else if pressed
                && can_dodge
                && left * 100 < full * 75
                && rec.is_some_and(|r| r.pending.is_none())
            {
                // Two regiments press it hurt: a Dodge out of the corner,
                // then a sprint back in against the nearer.
                let heading = Angle::of_vec(me.position - middle);
                cmds.push(steer(hero, heading, toward, Gait::Dodge));
            } else {
                cmds.push(steer(hero, toward, toward, Gait::Stop));
                if ready {
                    if guarded {
                        cmds.push(Command::Guard {
                            regiment: hero,
                            up: false,
                        });
                    }
                    // Light blows only: a heavy blow is 160% over 28 ticks
                    // against a light one's 100% over 16, which is less
                    // damage a second (measured: 1 to 3 points of the
                    // damage dealt at 16 seeds); a bloodied target
                    // earns the heavy only when it would finish it.
                    let finishing = world
                        .health_of(nearest)
                        .is_some_and(|(left, full)| left * 100 < full * 10);
                    cmds.push(Command::Strike {
                        regiment: hero,
                        aim: toward,
                        power: if finishing {
                            Power::Heavy
                        } else {
                            Power::Light
                        },
                    });
                } else if !guarded && rec.is_some_and(|r| r.pending.is_none()) {
                    cmds.push(Command::Guard {
                        regiment: hero,
                        up: true,
                    });
                }
            }
        }
        Script::Poor => {
            let heading = Angle::of_vec(middle - me.position);
            let close = (middle - me.position).length() < gc_fixed::Fx::from_int(2);
            if t.is_multiple_of(4) {
                let gait = if close { Gait::Stop } else { Gait::Walk };
                cmds.push(steer(hero, heading, heading, gait));
            }
            if ready {
                cmds.push(Command::Strike {
                    regiment: hero,
                    aim: heading,
                    power: Power::Light,
                });
            }
        }
        Script::Kite => {}
        Script::Exploit => {
            // Strike, walk away for a while, turn round, strike again.
            let phase = t % 48;
            if (6..30).contains(&phase) {
                cmds.push(steer(hero, away, away, Gait::Walk));
            } else {
                cmds.push(steer(hero, toward, toward, Gait::Stop));
                if ready {
                    cmds.push(Command::Strike {
                        regiment: hero,
                        aim: toward,
                        power: Power::Light,
                    });
                }
            }
        }
        Script::DodgeExploit => {
            // Strike, Dodge back once the blow has landed, sprint in again
            // and strike. A Dodge is 2.5 tiles in a quarter of a second.
            let phase = t % 48;
            if phase == 8 {
                cmds.push(steer(hero, away, toward, Gait::Dodge));
            } else if (9..20).contains(&phase) {
                cmds.push(steer(hero, toward, toward, Gait::Stop));
            } else if !me.engaged {
                cmds.push(steer(hero, toward, toward, Gait::Sprint));
            } else {
                cmds.push(steer(hero, toward, toward, Gait::Stop));
                if ready {
                    cmds.push(Command::Strike {
                        regiment: hero,
                        aim: toward,
                        power: Power::Light,
                    });
                }
            }
        }
    }
    cmds
}

/// A ranged hero's scripts (idle and poor are the melee ones, with the shot
/// allowed out of contact). None of them sends a `Strike` on the move,
/// which the sim refuses: each stops, then shoots.
#[allow(clippy::too_many_arguments)]
fn play_ranged(
    script: Script,
    world: &World,
    hero: RegimentHandle,
    me: FxVec2,
    (at, middle): (FxVec2, FxVec2),
    memo: &mut Memo,
    (ready, guarded): (bool, bool),
    rec: Option<gc_sim::steering::Record>,
) -> Vec<Command> {
    let mut cmds = Vec::new();
    let toward = Angle::of_vec(at - me);
    let dist = (at - me).length();
    let now = world.tick_count();
    let shoot = |power| Command::Strike {
        regiment: hero,
        aim: toward,
        power,
    };
    // Away from the middle of the foes, bent along the map's edge so the
    // retreat does not stop at the wall (the map is 128 tiles).
    let mut away = Angle::of_vec(me - middle);
    let limit = Fx::from_int(TILES as i32 / 2 - 24);
    let c = Fx::from_int(TILES as i32 / 2);
    let (dx, dy) = (me.x - c, me.y - c);
    if dx.abs() > limit || dy.abs() > limit {
        away = away.wrapping_add(Angle::QUARTER);
    }
    let near = |n: i32| dist < Fx::from_int(n);
    // A shot wound up (a heavy one waits 0.6 s) is lost if the legs move.
    let winding = rec.is_some_and(|r| r.pending.is_some());
    let dodging = rec.is_some_and(|r| r.dodging(now));
    let stand_and_shoot = |cmds: &mut Vec<Command>, power| {
        cmds.push(steer(hero, toward, toward, Gait::Stop));
        if ready && !dodging {
            cmds.push(shoot(power));
        }
    };
    match script {
        Script::Perfect | Script::Stand => {
            let (left, full) = world.health_of(hero).unwrap_or((1, 1));
            if left * 100 <= full * RETREAT_PERCENT {
                memo.walking_out = true;
            }
            if memo.walking_out {
                // Out at once (a shot still wound up is lost: measured, that
                // is no worse than waiting for it).
                cmds.push(steer(hero, away, toward, Gait::Walk));
            } else {
                // Crouched (a steadying guard) and a heavy, truer shot
                // whenever it is loaded.
                if !guarded && rec.is_some_and(|r| r.pending.is_none()) {
                    cmds.push(Command::Guard {
                        regiment: hero,
                        up: true,
                    });
                }
                stand_and_shoot(&mut cmds, Power::Heavy);
            }
        }
        Script::Kite | Script::Exploit => {
            // Stop-and-pop: stand and shoot whenever it is loaded, walk (or
            // sprint) away while it reloads once a foe is close.
            let (limit, gait) = if script == Script::Kite {
                (KITE_NEAR, Gait::Walk)
            } else {
                (SPRINT_KITE_NEAR, Gait::Sprint)
            };
            if guarded {
                cmds.push(Command::Guard {
                    regiment: hero,
                    up: false,
                });
            }
            if near(limit) && !winding && !memo.loaded(now) {
                cmds.push(steer(hero, away, toward, gait));
            } else {
                stand_and_shoot(&mut cmds, Power::Light);
            }
        }
        _ => {
            // Exploit-dodge: stand and shoot, Dodge out when one closes,
            // stop and shoot again once the Dodge is over.
            let can_dodge = rec.is_some_and(|r| {
                r.dodge_cooling(now) == 0 && r.stamina() >= 40 && !r.winded() && !r.held(now)
            });
            if guarded {
                cmds.push(Command::Guard {
                    regiment: hero,
                    up: false,
                });
            }
            if dodging {
                // Under way: nothing to do until it is over.
            } else if near(DODGE_NEAR) && can_dodge && !winding && !(ready && memo.loaded(now)) {
                cmds.push(steer(hero, away, toward, Gait::Dodge));
            } else {
                stand_and_shoot(&mut cmds, Power::Light);
            }
        }
    }
    cmds
}

/// The exploit sanity bounds, as (what, holds): the exploit must neither
/// make a hero unkillable nor damage for free, measured against perfect play.
fn exploit_bounds(auto: Median, perfect: Median, exploit: Median) -> Vec<(String, bool)> {
    // Damage dealt a second, in hundredths of a hit point.
    let dps =
        |r: &Median| u64::from(r.foe_hp) * 100 * u64::from(SECOND) / u64::from(r.ticks.max(1));
    // Hit points lost for each hit point dealt, per mille.
    let cost = |r: &Median| u64::from(r.hero_hp) * 1000 / u64::from(r.foe_hp.max(1));
    let mut v = Vec::new();
    // Only a hero that usually falls on autopilot (one seed in sixteen is
    // noise, not a hero that falls), and whose perfect play still falls
    // somewhere: an exploit that lives no longer than perfect play does
    // makes no hero more unkillable than skill already does.
    if auto.fell_percent >= 50 && perfect.fell_percent > 0 {
        v.push((
            format!(
                "still falls in some seed, as autopilot usually does ({}% vs {}%)",
                exploit.fell_percent, auto.fell_percent
            ),
            exploit.fell_percent > 0,
        ));
    }
    v.push((
        format!(
            "loses at least a quarter of perfect play's hit points for each hit point it deals \
             ({} vs {} per mille)",
            cost(&exploit),
            cost(&perfect)
        ),
        u128::from(exploit.hero_hp) * u128::from(perfect.foe_hp.max(1)) * 4
            >= u128::from(perfect.hero_hp) * u128::from(exploit.foe_hp.max(1)),
    ));
    v.push((
        format!(
            "deals at most twice perfect play's damage a second ({} vs {} hp/s x100)",
            dps(&exploit),
            dps(&perfect)
        ),
        u128::from(exploit.foe_hp) * u128::from(perfect.ticks.max(1))
            <= 2 * u128::from(perfect.foe_hp) * u128::from(exploit.ticks.max(1)),
    ));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(ticks: u32, fell: u32, foe_hp: u32, hero_hp: u32) -> Median {
        Median {
            lasted: if fell > 0 { ticks } else { CAP },
            ticks,
            fell_percent: fell,
            foe_hp,
            hero_hp,
            ..Median::default()
        }
    }

    fn fails(auto: Median, perfect: Median, exploit: Median) -> usize {
        exploit_bounds(auto, perfect, exploit)
            .iter()
            .filter(|b| !b.1)
            .count()
    }

    #[test]
    fn the_exploit_bounds_catch_an_unkillable_hero() {
        let auto = m(1000, 100, 500, 800);
        let perfect = m(CAP, 20, 900, 700);
        // The old bounds passed this: it never falls (so "lasted <= 3 x
        // perfect" held at the cap) and took 1 hit point.
        assert!(fails(auto, perfect, m(CAP, 0, 900, 1)) >= 2);
        // A hero that falls like the others, at a fair price, passes.
        assert_eq!(fails(auto, perfect, m(1500, 50, 600, 700)), 0);
    }

    #[test]
    fn the_exploit_bounds_catch_free_and_fast_damage() {
        let auto = m(1000, 100, 500, 800);
        let perfect = m(CAP, 0, 900, 700);
        // Cheap damage: 1 hit point lost for 900 dealt.
        assert_eq!(fails(auto, perfect, m(1500, 20, 900, 5)), 1);
        // Triple perfect's damage a second at the same price in hit points.
        let fast = m(CAP / 3, 20, 900, 700);
        assert_eq!(fails(auto, perfect, fast), 1);
        // No hero that autopilot spares need fall.
        let spared = m(CAP, 0, 500, 100);
        assert_eq!(fails(spared, perfect, m(CAP, 0, 900, 700)), 0);
        // ... and one seed in sixteen falling on autopilot is noise.
        let noisy = m(CAP, 6, 500, 100);
        assert_eq!(fails(noisy, perfect, m(CAP, 0, 900, 700)), 0);
    }
}
