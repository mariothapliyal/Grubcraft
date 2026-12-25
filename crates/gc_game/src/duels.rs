//! What each regiment is worth for its price (docs/17-unit-rosters.md,
//! "The balance rules"): every fighting regiment of every faction against
//! every other at equal cost on open ground, no walls or powers (heroes and
//! siege engines only when `DUEL_ONLY` names them).
//!
//! ```text
//! cargo test --release -p gc_game duel_table -- --ignored --nocapture
//! ```
//!
//! `DUEL_SPEND` is what each side spends (Grub, Marrow counted twice),
//! `DUEL_SEEDS` how many fights a pair, `DUEL_ONLY` names to keep (comma
//! separated), and `DUEL_SET` tries numbers without touching the data:
//! `Yari Ashigaru:hp=10,grub=110;Yumi Ashigaru:acc=30`. `DUEL_SCREEN` puts
//! that many Yari Ashigaru before each side, and `DUEL_OUT` names the file
//! (`target/balance/duels.csv`): each pair's share of its spending left.

use std::fmt::Write as _;

use gc_data::conquest::Class;
use gc_sim::scenario::NORTH;
use gc_sim::{Command, PlayerCommand, RegimentHandle, TICKS_PER_SECOND, World};

use crate::conquest_ai::tests::{env_number, over_every_core};
use crate::headless::Real;
use crate::stress::arena::{Arena, SOUTH, centre, order, spawn};

const TILES: u32 = 128;
/// The longest a fight goes on.
const SECONDS: u32 = 240;

struct Fighter {
    unit: u16,
    name: String,
    class: Class,
    /// Grub, with Marrow counted twice and what it evolved from included.
    cost: u32,
    shoots: bool,
    reach: bool,
    kind: gc_sim::tricks::Kind,
}

impl Fighter {
    /// Rides in to strike, rather than shooting from the saddle.
    fn charges(&self) -> bool {
        self.class == Class::Cavalry && !self.shoots
    }
}

/// The real data with `DUEL_SET`'s changes.
fn load() -> (Real, Vec<(u32, u32)>) {
    let mut real = Real::load();
    let mut costs: Vec<(u32, u32)> = (real.data.conquest_units.iter())
        .map(|u| (u32::from(u.cost_grub), u32::from(u.cost_marrow)))
        .collect();
    let set = std::env::var("DUEL_SET").unwrap_or_default();
    for one in set.split(';').filter(|s| !s.trim().is_empty()) {
        let (name, changes) = one.split_once(':').expect("name:key=value");
        let i = usize::from(real.unit(name.trim()));
        let u = &mut real.units[i];
        for c in changes.split(',') {
            let (key, value) = c.split_once('=').expect("key=value");
            let v: u32 = value.trim().parse().expect("a whole number");
            match key.trim() {
                "hp" => u.hp_per_model = v as u16,
                "models" => u.models = v as u16,
                "files" => u.files = v as u16,
                "atk" => u.melee_attack = v as u8,
                "def" => u.melee_defence = v as u8,
                "dmg" => u.melee_damage = v as u16,
                "chg" => u.charge_bonus = v as u8,
                "mor" => u.morale = v as u8,
                "acc" => u.accuracy = v as u8,
                "shot" => u.missile_damage = v as u16,
                "range" => u.range = gc_fixed::Fx::from_int(v as i32),
                "reload" => u.reload_ticks = (v * TICKS_PER_SECOND / 10) as u16,
                "speed" => u.speed = gc_fixed::Fx::from_ratio(v as i32, 100),
                "reach" => u.reach = v != 0,
                "swing" => u.swing_room = v != 0,
                "armoured" => u.tricks |= gc_sim::tricks::ARMOURED,
                "grub" => costs[i].0 = v,
                "marrow" => costs[i].1 = v,
                k => panic!("no such number: {k}"),
            }
        }
    }
    (real, costs)
}

fn fighters(real: &Real, costs: &[(u32, u32)]) -> Vec<Fighter> {
    let only = std::env::var("DUEL_ONLY").unwrap_or_default();
    let only: Vec<&str> = (only.split(',').map(str::trim))
        .filter(|n| !n.is_empty())
        .collect();
    let units = real.data.conquest_units;
    (0..units.len())
        .filter(|&i| {
            let u = &units[i];
            u.tier > 0
                && !(u.siege_kit() && u.trained_at == gc_data::conquest::NONE)
                && !crate::roster::left_out(u)
                && if only.is_empty() {
                    !u.hero() && !matches!(u.class(), Class::Siege | Class::Support)
                } else {
                    only.contains(&u.name())
                }
        })
        .map(|i| Fighter {
            unit: i as u16,
            name: units[i].name().into(),
            class: units[i].class(),
            cost: crate::roster::full_cost(units, i, |at| costs[at]),
            shoots: real.units[i].range > gc_fixed::Fx::ZERO,
            reach: real.units[i].reach,
            kind: real.units[i].kind(),
        })
        .collect()
}

/// How many of each to field so both sides spend the same: near `spend`
/// each, and within a few parts in a hundred of each other.
fn counts(a: u32, b: u32, spend: u32) -> (usize, usize) {
    let mut best = (f64::MAX, 1, 1);
    for x in 1..=14u32 {
        for y in 1..=14u32 {
            let (va, vb) = (f64::from(a * x), f64::from(b * y));
            let uneven = (va / vb).ln().abs();
            let off = ((va + vb) / 2.0 / f64::from(spend)).ln().abs();
            let score = uneven * 8.0 + off;
            if score < best.0 {
                best = (score, x as usize, y as usize);
            }
        }
    }
    (best.1, best.2)
}

/// What every fight of the table shares.
struct Rules {
    spend: u32,
    /// How many Yari Ashigaru stand before each side, and what one costs.
    screen: i32,
    yari_cost: u32,
}

/// The share of its spending each side still has standing at the end.
fn fight(real: &Real, a: &Fighter, b: &Fighter, rules: &Rules, seed: u64) -> (f64, f64) {
    let screen = rules.screen;
    let n = counts(a.cost, b.cost, rules.spend);
    let arena = Arena::new(TILES);
    let mut world = arena.world(real, 1000 + seed, 0);
    let mut sides: Vec<Vec<RegimentHandle>> = Vec::new();
    for (p, f, n) in [(0u8, a, n.0), (1, b, n.1)] {
        let rows = n.div_ceil(6);
        let per = n.div_ceil(rows);
        let at: Vec<_> = (0..n)
            .map(|i| {
                let (col, row) = ((i % per) as i32, (i / per) as i32);
                let mut x = 64 + (2 * col + 1 - per as i32) * 4;
                if screen > 0 && f.class == Class::Cavalry {
                    // Horse rides on the wings.
                    x += if 2 * col < per as i32 { -20 } else { 20 };
                }
                let y = if p == 0 { 46 - row * 6 } else { 82 + row * 6 };
                (f.unit, centre(x, y))
            })
            .collect();
        sides.push(spawn(
            &mut world,
            p,
            &at,
            if p == 0 { SOUTH } else { NORTH },
        ));
    }
    let mut screens: [Vec<RegimentHandle>; 2] = Default::default();
    // A line of Yari Ashigaru before each side, for those who fight from
    // behind one.
    let yari = real.unit("Yari Ashigaru");
    if screen > 0 {
        for (p, y, face) in [(0u8, 54, SOUTH), (1, 74, NORTH)] {
            let at: Vec<_> = (0..screen)
                .map(|i| (yari, centre(64 + (2 * i + 1 - screen) * 4, y)))
                .collect();
            let line = spawn(&mut world, p, &at, face);
            screens[usize::from(p)] = line;
        }
    }
    let braces = [a.reach && b.charges(), b.reach && a.charges()];
    // Each regiment still in heart counts for its price, by the hit points
    // it has left.
    let price = |unit: u16| match unit {
        u if u == a.unit => a.cost,
        u if u == b.unit => b.cost,
        u if u == yari => rules.yari_cost,
        // Hatched and raised on the way: nobody paid for them.
        _ => 0,
    };
    let left = |world: &World, p: u8| -> f64 {
        let on: f64 = (world.regiments.iter())
            .filter(|r| r.owner == p && !r.morale.broken())
            .map(|r| {
                let (now, full) = world.health_of(r.handle).unwrap_or((0, 1));
                f64::from(now) / f64::from(full) * f64::from(price(r.unit))
            })
            .sum();
        let k = usize::from(p);
        let spent =
            [a.cost, b.cost][k] * sides[k].len() as u32 + rules.yari_cost * screens[k].len() as u32;
        on / f64::from(spent)
    };
    for t in 0..SECONDS * TICKS_PER_SECOND {
        let mut orders: Vec<PlayerCommand> = Vec::new();
        if t % (3 * TICKS_PER_SECOND) == 0 {
            for p in 0..2u8 {
                let k = usize::from(p);
                let past = if [a, b][k].charges() {
                    &screens[1 - k][..]
                } else {
                    &[]
                };
                orders.extend(sent(&world, p, &sides[k], braces[k], past));
                orders.extend(sent(&world, p, &screens[k], false, &[]));
            }
        }
        world.tick(&orders);
        if t % TICKS_PER_SECOND == 0 && (left(&world, 0) == 0.0 || left(&world, 1) == 0.0) {
            break;
        }
    }
    (left(&world, 0), left(&world, 1))
}

/// Everyone out of a fight goes for the nearest foe still in heart; spears
/// that face horse stand braced and let it come.
fn sent(
    world: &World,
    p: u8,
    own: &[RegimentHandle],
    braces: bool,
    past: &[RegimentHandle],
) -> Vec<PlayerCommand> {
    let foes: Vec<_> = (world.regiments.iter())
        .filter(|r| r.owner != p && !r.morale.broken())
        .collect();
    (world.regiments.iter())
        .filter(|r| own.contains(&r.handle) && !r.engaged && !r.morale.broken())
        .filter_map(|r| {
            // Whoever rides past the enemy's line does so while there is
            // someone behind it.
            let foe = (foes.iter()).min_by_key(|f| {
                (
                    past.contains(&f.handle),
                    (f.position - r.position).length_sq_raw(),
                )
            })?;
            if braces {
                return (!r.braced).then(|| {
                    order(
                        p,
                        Command::Brace {
                            regiment: r.handle,
                            on: true,
                        },
                    )
                });
            }
            Some(order(
                p,
                Command::Attack {
                    regiment: r.handle,
                    target: foe.handle,
                },
            ))
        })
        .collect()
}

/// Every pair, and what each regiment is worth for its price.
#[test]
#[ignore = "a measurement: run it by hand with --release"]
fn duel_table() {
    let (real, costs) = load();
    let all = fighters(&real, &costs);
    let yari = costs[usize::from(real.unit("Yari Ashigaru"))];
    let rules = Rules {
        spend: env_number("DUEL_SPEND", 1_000) as u32,
        screen: env_number("DUEL_SCREEN", 0) as i32,
        yari_cost: yari.0 + 2 * yari.1,
    };
    let seeds = env_number("DUEL_SEEDS", 2);
    let pairs: Vec<(usize, usize)> = (0..all.len())
        .flat_map(|i| (i + 1..all.len()).map(move |j| (i, j)))
        .collect();
    let left = over_every_core(&pairs, |&(i, j)| {
        let (mut x, mut y) = (0.0, 0.0);
        for seed in 0..seeds {
            // Ends swapped every other fight.
            let (l, r) = if seed % 2 == 0 {
                fight(&real, &all[i], &all[j], &rules, seed)
            } else {
                let (r, l) = fight(&real, &all[j], &all[i], &rules, seed);
                (l, r)
            };
            x += l / seeds as f64;
            y += r / seeds as f64;
        }
        (x, y)
    });
    let mut out = String::from("name,kind,cost,foe,foe_kind,foe_cost,n,foe_n,left,foe_left\n");
    for (&(i, j), (x, y)) in pairs.iter().zip(left) {
        let (a, b) = (&all[i], &all[j]);
        let n = counts(a.cost, b.cost, rules.spend);
        let _ = writeln!(
            out,
            "{},{:?},{},{},{:?},{},{},{},{x:.3},{y:.3}",
            a.name, a.kind, a.cost, b.name, b.kind, b.cost, n.0, n.1
        );
    }
    let to = std::env::var("DUEL_OUT").unwrap_or_else(|_| {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/balance");
        std::fs::create_dir_all(dir).unwrap();
        format!("{dir}/duels.csv")
    });
    std::fs::write(&to, out).unwrap();
    println!("wrote {to}");
}
