//! SCRATCH proving ground.
#![cfg(test)]
use gc_fixed::FxVec2;
use gc_sim::scenario::NORTH;
use gc_sim::structures::Role;
use gc_sim::{Command, RegimentHandle, StructureHandle, TICKS_PER_SECOND, World};

use super::arena::*;

const SECOND: u32 = TICKS_PER_SECOND;
const T: u32 = 96;

fn world(real: &Real, seed: u64) -> World {
    Arena::new(T).world(real, seed, 60_000)
}

/// What feeds it: a Choir Resonator or a Brood Hive by it.
fn feed(real: &Real, w: &mut World, p: u8, name: &str, at: (i32, i32)) {
    let b = &real.table.stats[usize::from(real.building(name))];
    if b.flags & gc_sim::structures::NEEDS_POWER != 0 {
        put_up(w, p, &[(real.building("Resonator"), at, 0)]);
    }
    if b.flags & gc_sim::structures::GROWN != 0 {
        put_up(w, p, &[(real.building("Hive"), at, 0)]);
    }
}

fn alive(w: &World, h: StructureHandle) -> Option<u32> {
    w.structures().unwrap().get(h).map(|v| u32::from(v.hp))
}

fn count(w: &World, hs: &[RegimentHandle]) -> String {
    let (n, hpx) = (soldiers(w, hs), hs.iter().map(|&h| hp(w, h)).sum::<u32>());
    format!("{n}({hpx}hp)")
}

fn hit(p: u8, r: RegimentHandle, s: StructureHandle) -> gc_sim::PlayerCommand {
    order(p, Command::AttackStructure { regiment: r, structure: s })
}

const TOWERS: [&str; 24] = [
    "Watchtower", "Fire-Arrow Watchtower", "Ballista Yagura", "Great Ballista Yagura", "Horoku Tower", "Great Horoku Tower",
    "Tollgate", "Toll House", "Collector's Bolt", "Debt Collector's Bolt", "Corpse Catapult", "Ossuary Catapult",
    "Bell Tower", "Great Bell Tower", "Prism Lance", "Prism Spire", "Chord Obelisk", "Choral Obelisk",
    "Spine Mound", "Spine Bastion", "Harpoon Maw", "Harpoon Gullet", "Acid Bloater", "Acid Gorger",
];
const WALLS: [&str; 12] = [
    "Palisade", "Stone Wall", "Castle Wall", "Bone Fence", "Ossuary Wall", "Mausoleum Wall",
    "Light Curtain", "Glass Wall", "Singing Wall", "Resin Ridge", "Chitin Wall", "Thorn Bulwark",
];
const RAMS: [&str; 4] = ["Battering Ram", "?", "?", "?"];

#[test]
#[ignore]
fn prove_towers() {
    let real = Real::load();
    println!("tower | one minute at 20 tiles, dead of: 3 katana, 2 yumi, 2 mounted, 1 bulk hp, 2 kites | 2 katana storm it: secs, lost | 2 yumi | 1 ram");
    for name in TOWERS {
        let b = real.building(name);
        let mut line = format!("{name:24}");
        for (unit, n) in [("Katana Samurai", 3), ("Yumi Ashigaru", 2), ("Mounted Samurai", 2), ("Broodmother Bulk", 1), ("War Kite", 2)] {
            let mut w = world(&real, 5);
            feed(&real, &mut w, 0, name, (47, 54));
            put_up(&mut w, 0, &[(b, (48, 50), 0)]);
            let u = real.unit(unit);
            let foe: Vec<_> = (0..n).map(|k| (u, centre(38 + 10 * k, 30))).collect();
            let foe = spawn(&mut w, 1, &foe, SOUTH);
            let holds: Vec<_> = foe.iter().map(|&r| order(1, Command::Hold { regiment: r, on: true })).collect();
            w.tick(&holds);
            let was: (u32, u32) = (soldiers(&w, &foe), foe.iter().map(|&h| hp(&w, h)).sum());
            for _ in 0..60 * SECOND { w.tick(&[]); }
            let now: (u32, u32) = (soldiers(&w, &foe), foe.iter().map(|&h| hp(&w, h)).sum());
            line += &format!(" | {}/{} ({}hp)", was.0 - now.0, was.0, was.1 - now.1);
        }
        for (unit, n) in [("Katana Samurai", 2), ("Yumi Ashigaru", 2), ("Battering Ram", 1)] {
            let mut w = world(&real, 6);
            feed(&real, &mut w, 0, name, (47, 54));
            let h = put_up(&mut w, 0, &[(b, (48, 50), 0)])[0];
            let u = real.unit(unit);
            let foe: Vec<_> = (0..n).map(|k| (u, centre(43 + 10 * k, 12))).collect();
            let foe = spawn(&mut w, 1, &foe, SOUTH);
            let was = soldiers(&w, &foe);
            let o: Vec<_> = foe.iter().map(|&r| hit(1, r, h)).collect();
            w.tick(&o);
            let mut t = 0;
            while alive(&w, h).is_some() && t < 300 * SECOND && soldiers(&w, &foe) > 0 { w.tick(&[]); t += 1; }
            line += &format!(" | {}{}s lost {}/{}", if alive(&w, h).is_some() { "STANDS " } else { "" }, t / SECOND, was - soldiers(&w, &foe), was);
        }
        println!("{line}");
    }
}

#[test]
#[ignore]
fn prove_walls() {
    let real = Real::load();
    let _ = RAMS;
    println!("wall | secs to open a tile (lost) by: 1 katana, 1 bulk, 1 ram, 1 Ishibiya, 1 yumi");
    for name in WALLS {
        let b = real.building(name);
        let mut line = format!("{name:16}");
        for unit in ["Katana Samurai", "Broodmother Bulk", "Battering Ram", "Ishibiya", "Yumi Ashigaru"] {
            let mut w = world(&real, 6);
            for x in [36, 46, 56] { feed(&real, &mut w, 0, name, (x, 53)); }
            let ws: Vec<_> = (36..60).map(|x| (b, (x, 50), 0)).collect();
            let hs = put_up(&mut w, 0, &ws);
            let h = hs[12];
            let foe = spawn(&mut w, 1, &[(real.unit(unit), centre(48, 30))], SOUTH);
            let (was, whp) = (soldiers(&w, &foe), hp(&w, foe[0]));
            w.tick(&[hit(1, foe[0], h)]);
            let mut t = 0;
            let mut first = 0;
            while alive(&w, h).is_some() && t < 400 * SECOND && soldiers(&w, &foe) > 0 {
                w.tick(&[]);
                t += 1;
                if first == 0 && alive(&w, h).is_some_and(|x| x < u32::from(real.table.stats[usize::from(b)].hp)) { first = t; }
            }
            line += &format!(" | {}{}s lost {}/{} ({}hp)", if alive(&w, h).is_some() { "STANDS " } else { "" }, (t - first.min(t)) / SECOND, was - soldiers(&w, &foe), was, whp - hp(&w, foe[0]));
        }
        println!("{line}");
    }
}

/// Two archer regiments on a wall across the map, and in the open, stormed
/// by three of foot on ladders and one of archers.
#[test]
#[ignore]
fn prove_manning() {
    let real = Real::load();
    let kits = [
        ("Yumi Ashigaru", "Yari Ashigaru", "Katana Samurai"),
        ("Crossbow Auditors", "Bone Pikes", "Gravewardens"),
        ("Refractors", "Shardlings", "Shardlings"),
        ("Spitters", "Chitin Guard", "Chitin Guard"),
    ];
    let names: Vec<_> = real.data.conquest_units.iter().map(|u| u.name().to_string()).collect();
    println!("{names:?}");
    for (f, kit) in kits.iter().enumerate() {
        for level in [None, Some(1), Some(2)] {
            for spear in [false, true] {
                if !names.iter().any(|n| n == kit.0) || !names.iter().any(|n| n == kit.1) { continue; }
                let mut w = world(&real, 9);
                let mut mans = Vec::new();
                let men: Vec<_> = if spear { vec![(real.unit(kit.0), centre(40, 56)), (real.unit(kit.1), centre(52, 56))] } else { vec![(real.unit(kit.0), centre(40, 56)), (real.unit(kit.0), centre(52, 56))] };
                let men = if level.is_none() { men.iter().map(|m| (m.0, FxVec2::new(m.1.x, centre(0, 50).y))).collect() } else { men };
                if let Some(l) = level {
                    let name = WALLS[f * 3 + l];
                    for x in (2..T as i32 - 6).step_by(9) { feed(&real, &mut w, 0, name, (x, 52)); }
                    let ws: Vec<_> = (0..T as i32).map(|x| (real.building(name), (x, 50), 0)).collect();
                    mans = put_up(&mut w, 0, &ws);
                }
                let men = spawn(&mut w, 0, &men, NORTH);
                if level.is_some() {
                    let o: Vec<_> = men.iter().zip([40, 60]).map(|(&r, x)| order(0, Command::ManWall { regiment: r, structure: mans[x] })).collect();
                    w.tick(&o);
                    for _ in 0..40 * SECOND { w.tick(&[]); }
                }
                let up = men.iter().filter(|&&r| w.on_wall(r)).count();
                let [yari, katana, yumi] = real.ember_line();
                let foe = spawn(&mut w, 1, &[(katana, centre(36, 14)), (katana, centre(48, 14)), (yari, centre(60, 14)), (yumi, centre(48, 6))], SOUTH);
                let (a, d) = (count(&w, &foe), count(&w, &men));
                let mut o: Vec<_> = Vec::new();
                for (k, &r) in foe.iter().enumerate() {
                    o.push(if level.is_some() && k < 3 {
                        order(1, Command::Climb { regiment: r, structure: mans[[40, 50, 60][k]] })
                    } else {
                        order(1, Command::Attack { regiment: r, target: men[k % 2] })
                    });
                }
                w.tick(&o);
                let mut t = 0;
                while t < 240 * SECOND && soldiers(&w, &foe[..3]) > 0 && soldiers(&w, &men) > 0 { w.tick(&[]); t += 1; }
                println!("{:16} {:14} up {up} | {}s attackers {a} -> {} | defenders {d} -> {} | foes up {}", level.map_or("open", |l| WALLS[f * 3 + l]), if spear { "bow+spear" } else { "2 bows" }, t / SECOND, count(&w, &foe), count(&w, &men), foe.iter().filter(|&&r| w.on_wall(r)).count());
            }
        }
    }
}

/// Stakes, barricades and traps, each with and without.
#[test]
#[ignore]
fn prove_field_works() {
    let real = Real::load();
    let sets = [
        ("Stake Line", "Cart Barricade", "Spike Pit"),
        ("Bone Stakes", "Coffin Barricade", "Grave Hands"),
        ("Shard Stakes", "Glass Barricade", "Shard Mine"),
        ("Spine Stakes", "Husk Barricade", "Burrow Nest"),
    ];
    let [yari, katana, yumi] = real.ember_line();
    let horse = real.unit("Mounted Samurai");
    let bulk = real.unit("Oni-Bound");
    for (stakes, barricade, trap) in sets {
        for (what, piece, us, them) in [
            ("horse at bows", stakes, vec![yumi, yumi], vec![horse, horse]),
            ("horse at spears", stakes, vec![yari, yari], vec![horse, horse]),
            ("bulk at spears", stakes, vec![yari, yari], vec![bulk, bulk]),
            ("bows at bows", barricade, vec![yumi, yumi], vec![yumi, yumi]),
            ("foot at spears", barricade, vec![yari, yari], vec![katana, katana]),
        ] {
            for with in [false, true] {
                let mut w = world(&real, 9);
                if with {
                    let ws: Vec<_> = (34..62).map(|x| (real.building(piece), (x, 47), 0)).collect();
                    put_up(&mut w, 0, &ws);
                }
                let men: Vec<_> = us.iter().enumerate().map(|(k, &u)| (u, centre(41 + 14 * k as i32, 49))).collect();
                let men = spawn(&mut w, 0, &men, NORTH);
                let foe: Vec<_> = them.iter().enumerate().map(|(k, &u)| (u, centre(41 + 14 * k as i32, 24))).collect();
                let foe = spawn(&mut w, 1, &foe, SOUTH);
                let (a, d) = (count(&w, &foe), count(&w, &men));
                let mut o: Vec<_> = men.iter().map(|&r| order(0, Command::Hold { regiment: r, on: true })).collect();
                o.extend(foe.iter().zip(&men).map(|(&r, &t)| order(1, Command::Attack { regiment: r, target: t })));
                w.tick(&o);
                for _ in 0..60 * SECOND { w.tick(&[]); }
                let going = of(&w, &foe).filter(|v| v.engaged || v.moving).count();
                println!("{piece:16} still at it {going} {what:16} {} | attackers {a} -> {} | defenders {d} -> {}", if with { "WITH" } else { "none" }, count(&w, &foe), count(&w, &men));
            }
        }
        // The trap: a regiment marches over it, bows waiting behind.
        for u in [katana, horse, bulk] {
            for with in [false, true] {
                let mut w = world(&real, 9);
                if with { put_up(&mut w, 0, &[(real.building(trap), (48, 40), 0)]); }
                let men = spawn(&mut w, 0, &[(yumi, centre(48, 62))], NORTH);
                let foe = spawn(&mut w, 1, &[(u, centre(48, 20))], SOUTH);
                let (a, d) = (count(&w, &foe), count(&w, &men));
                w.tick(&[order(1, Command::Attack { regiment: foe[0], target: men[0] })]);
                let mut met = 0;
                for t in 0..60 * SECOND { w.tick(&[]); if met == 0 && of(&w, &foe).next().is_some_and(|v| v.engaged) { met = t; } }
                println!("{trap:16} {:16} {} | attackers {a} -> {} | defenders {d} -> {} | met after {}s", real.data.conquest_units[usize::from(u)].name(), if with { "WITH" } else { "none" }, count(&w, &foe), count(&w, &men), met / SECOND);
            }
        }
    }
}

/// A worker builds each faction's every piece, raises it and mends it.
#[test]
#[ignore]
fn prove_building() {
    let real = Real::load();
    let workers = ["Peasant", "Ledger Clerk", "?", "Gnawer"];
    let _ = workers;
    for f in gc_data::Faction::ALL {
        let kit = crate::conquest_golden::Kit::of(&real.data, &real.table, f);
        let top = (0..real.table.stats.len()).find(|&i| real.table.stats[i].role == Role::Main && real.table.stats[i].tier == 3 && real.data.buildings[i].faction() == f).unwrap() as u16;
        for (i, rec) in real.data.buildings.iter().enumerate() {
            let s = &real.table.stats[i];
            if rec.faction() != f { continue; }
            let line = matches!(s.role, Role::Stakes | Role::Barricade | Role::Bank | Role::Channel) || s.role == Role::Wall && s.flags & gc_sim::structures::LINE != 0;
            if !line && !matches!(s.role, Role::Defence | Role::Wall | Role::Trap) { continue; }
            let mut w = world(&real, 5);
            // Its tier and tech: a finished main building.
            put_up(&mut w, 0, &[(top, (10, 40), 0)]);
            feed(&real, &mut w, 0, rec.name(), (47, 54));
            let base = if let Some(b) = s.upgrades_from { b } else { i as u16 };
            let base2 = real.table.stats[usize::from(base)].upgrades_from.unwrap_or(base);
            let builder = spawn(&mut w, 0, &[(kit.worker, centre(44, 46))], SOUTH)[0];
            let up = s.upgrades_from.is_some();
            let bank = |w: &World| w.bank(0).map(|b| (b.grub, b.marrow)).unwrap();
            let before = bank(&w);
            let cmd = if line {
                Command::BuildWall { regiment: Some(builder), building: base2, from: (42, 50), to: (51, 50) }
            } else {
                Command::Build { regiment: builder, building: base, tile: (47, 50), turn: 0 }
            };
            let ok = w.tick(&[order(0, cmd)]).commands_applied;
            let done = |w: &World, b: u16| w.structures().unwrap().iter().filter(|v| v.owner == 0 && v.building == b && v.finished()).count();
            let want = if line { 10 } else { 1 };
            let t0 = until_ticks(&mut w, 400, |w| done(w, base2) >= want || done(w, base) >= want);
            let mut t1 = None;
            let mut ok2 = 1;
            if up {
                let steps: Vec<u16> = if base2 == base { vec![i as u16] } else { vec![base, i as u16] };
                for st in steps {
                    let h = w.structures().unwrap().iter().find(|v| v.owner == 0 && v.tile.1 == 50 && v.finished()).map(|v| v.handle);
                    let Some(h) = h else { ok2 = 0; break };
                    let c = if line { Command::RaiseWall { structure: h, regiment: Some(builder) } } else { Command::Upgrade { structure: h } };
                    ok2 = w.tick(&[order(0, c)]).commands_applied;
                    t1 = until_ticks(&mut w, 400, |w| done(w, st) >= want);
                }
            }
            let after = bank(&w);
            // Hurt it, then mend it.
            let hs: Vec<_> = w.structures().unwrap().iter().filter(|v| v.owner == 0 && v.building == i as u16 && v.tile.1 == 50).map(|v| (v.handle, v.hp)).collect();
            let mut mend = String::from("-");
            if let Some(&(h, _)) = hs.first() {
                let foe = spawn(&mut w, 1, &[(real.unit("Broodmother Bulk"), centre(43, 40))], SOUTH);
                w.tick(&[hit(1, foe[0], h)]);
                let full = u32::from(s.hp);
                until_ticks(&mut w, 60, |w| alive(w, h).is_none_or(|x| x < full * 7 / 10));
                w.tick(&[order(1, Command::RemoveRegiment { regiment: foe[0] })]);
                let hurt = alive(&w, h);
                let ok3 = w.tick(&[order(0, Command::Construct { regiment: builder, structure: h })]).commands_applied;
                let m0 = bank(&w);
                let t = until_ticks(&mut w, 200, |w| alive(w, h) == Some(full)).map(|t| t);
                mend = format!("hurt to {hurt:?} mend ok {ok3} whole {} cost {:?}", t.is_some(), (m0.0 - bank(&w).0, m0.1 - bank(&w).1));
            }
            println!("{:14} {:24} ordered {ok} built {} raised ok {ok2} {} cost {:?} | {mend}", f.name(), rec.name(), t0.is_some(), if up { t1.is_some().to_string() } else { "-".into() }, (before.0.saturating_sub(after.0), before.1.saturating_sub(after.1)));
        }
    }
}

/// Every fighting unit of `f`'s that walks.
fn army(real: &Real, f: gc_data::Faction) -> Vec<u16> {
    let kit = crate::conquest_golden::Kit::of(&real.data, &real.table, f);
    (real.data.conquest_units.iter().enumerate())
        .filter(|(i, u)| u.faction() == f && *i as u16 != kit.worker && u.flags & gc_data::conquest::UNIT_FLYING == 0)
        .map(|(i, _)| i as u16)
        .collect()
}

#[test]
#[ignore]
fn prove_passing() {
    let real = Real::load();
    use gc_data::Faction::*;
    for (f, wall, gate) in [
        (EmberClans, "Palisade", Some("Gate")), (EmberClans, "Castle Wall", Some("Yagura Gatehouse")),
        (CarrionConcord, "Bone Fence", Some("Iron Gate")), (CarrionConcord, "Mausoleum Wall", Some("Gate of Debts")),
        (Brood, "Resin Ridge", Some("Maw Gate")), (Brood, "Thorn Bulwark", Some("Chitin Maw")),
        (Choir, "Light Curtain", None), (Choir, "Glass Wall", None), (Choir, "Singing Wall", None),
    ] {
        for u in army(&real, f) {
            for own in [true, false] {
                let mut w = world(&real, 4);
                let span = 46..49;
                let mut ws: Vec<_> = (0..T as i32).filter(|x| gate.is_none() || !span.contains(x)).map(|x| (real.building(wall), (x, 50), 0)).collect();
                if let Some(g) = gate {
                    let st = &real.table.stats[usize::from(real.building(g))];
                    ws.push((real.building(g), (46, 50), u8::from(st.width < st.depth)));
                }
                for x in (2..T as i32 - 6).step_by(9) { feed(&real, &mut w, 0, wall, (x, 52)); }
                put_up(&mut w, 0, &ws);
                let p = u8::from(!own);
                let r = spawn(&mut w, p, &[(u, centre(47, 38))], SOUTH);
                w.tick(&[move_to(p, r[0], centre(47, 66))]);
                let mut t = 0;
                let past = |w: &World| of(w, &r).next().is_some_and(|v| v.position.y.floor_int() > 58);
                while !past(&w) && t < 60 * SECOND { w.tick(&[]); t += 1; }
                if past(&w) != own { println!("BAD {wall:15} {gate:?} {:24} own {own}: past {}", real.data.conquest_units[usize::from(u)].name(), past(&w)); }
                else if own && t > 30 * SECOND { println!("slow {wall:15} {:24} {}s", real.data.conquest_units[usize::from(u)].name(), t / SECOND); }
            }
        }
        println!("done {wall} {gate:?}");
    }
}

fn besieged(real: &Real, wall: &str) -> (World, Vec<StructureHandle>) {
    use gc_sim::siege::*;
    let mut w = world(real, 9);
    let b = real.building(wall);
    let mut works = Vec::new();
    let fl = real.table.stats[usize::from(b)].flags;
    let feeder = if fl & gc_sim::structures::NEEDS_POWER != 0 { Some("Resonator") } else if fl & gc_sim::structures::GROWN != 0 { Some("Hive") } else { None };
    if let Some(n) = feeder {
        for x in (2..T as i32 - 6).step_by(9) { works.push(WorkSetup { building: real.building(n), tile: (x as i16, 62), turn: 0, owner: 1, hp_percent: 100 }); }
    }
    let ok = w.siege(&SiegeSetup {
        attackers: 1, clock_ticks: 0, attacker_percent: 130,
        holdings: &[HoldingSetup { at: FxVec2::from_ints(88, 88), act: 3, last: true, adds_time: false, holder: Some(1), kind: HoldingKind::Ground }],
        works: &works,
        lines: &[LineSetup { building: b, from: (0, 60), to: (T as i16 - 1, 60), owner: 1, hp_percent: 100 }],
        beacons: &[], relief: &[], ways: &[], dams: &[], ramps: &[],
    });
    assert!(ok, "{wall}");
    w.tick(&[]);
    let mut hs: Vec<_> = w.structures().unwrap().iter().filter(|v| v.building == b).map(|v| (v.tile.0, v.handle)).collect();
    hs.sort_unstable_by_key(|h| h.0);
    (w, hs.into_iter().map(|h| h.1).collect())
}

/// Every faction's siege tower, ram, wall-breaker and ladders at every
/// faction's raised walls.
#[test]
#[ignore]
fn prove_siege() {
    let real = Real::load();
    let kits = [("Battering Ram", "Seiro", "Ishibiya", "Katana Samurai", "Yari Ashigaru"), ("Coffin Ram", "Bone Belfry", "Corpse Flinger", "Gravewardens", "Bone Pikes"), ("Resonance Spike", "Phase Arch", "Shatter Harp", "Shardlings", "Shardlings"), ("Butting Grub", "Climbing Hulk", "Spitting Gorge", "Chitin Guard", "Mantid Reapers")];
    for wall in WALLS {
        let raised = !["Palisade", "Bone Fence", "Light Curtain", "Resin Ridge"].contains(&wall);
        for (ram, tower, breaker, foot, foot2) in kits {
            let mut line = format!("{wall:15} by {ram:16}");
            for e in [ram, breaker] {
                let (mut w, hs) = besieged(&real, wall);
                let r = spawn(&mut w, 0, &[(real.unit(e), centre(48, 30))], SOUTH)[0];
                w.tick(&[hit(0, r, hs[48])]);
                let t = until_ticks(&mut w, 300, |w| alive(w, hs[48]).is_none());
                line += &format!(" | {e} {}", t.map_or("NEVER".into(), |t| (t / SECOND).to_string()));
            }
            if raised {
                // Unmanned: a tower docks, two regiments go over it and on in.
                let (mut w, hs) = besieged(&real, wall);
                let t = spawn(&mut w, 0, &[(real.unit(tower), centre(48, 40))], SOUTH)[0];
                let men = spawn(&mut w, 0, &[(real.unit(foot), centre(44, 32)), (real.unit(foot2), centre(54, 32))], SOUTH);
                let ok = w.tick(&[order(0, Command::Climb { regiment: t, structure: hs[48] })]).commands_applied;
                let d = until_ticks(&mut w, 120, |w| w.dock_of(t).is_some_and(|d| d.1));
                let o: Vec<_> = men.iter().map(|&r| order(0, Command::Climb { regiment: r, structure: hs[48] })).collect();
                let ok2 = w.tick(&o).commands_applied;
                let u = until_ticks(&mut w, 90, |w| men.iter().all(|&r| w.on_wall(r)));
                let o: Vec<_> = men.iter().enumerate().map(|(k, &r)| move_to(0, r, centre(44 + 8 * k as i32, 76))).collect();
                w.tick(&o);
                let i = until_ticks(&mut w, 90, |w| of(w, &men).all(|v| v.position.y.floor_int() > 66));
                let s = |t: Option<u32>| t.map_or("NEVER".into(), |t| (t / SECOND).to_string());
                line += &format!(" | {tower} ok {ok}{ok2} docks {} up {} in {}", s(d), s(u), s(i));
                // Ladders.
                let (mut w, hs) = besieged(&real, wall);
                let men = spawn(&mut w, 0, &[(real.unit(foot), centre(44, 40)), (real.unit(foot2), centre(54, 40))], SOUTH);
                let o: Vec<_> = men.iter().enumerate().map(|(k, &r)| order(0, Command::Climb { regiment: r, structure: hs[44 + 10 * k] })).collect();
                let ok = w.tick(&o).commands_applied;
                let u = until_ticks(&mut w, 60, |w| men.iter().all(|&r| w.on_wall(r)));
                line += &format!(" | ladders ok {ok} up {}", s(u));
            }
            println!("{line}");
        }
    }
}

/// Towers against an army marching past, and through a siege of it.
#[test]
#[ignore]
fn prove_towers_army() {
    let real = Real::load();
    println!("tower | army of 6 yari marching past at 12 tiles: dead, arrived | 6 yari standing 20 off a minute | 3 oni hp of 1");
    for name in TOWERS {
        let b = real.building(name);
        let mut line = format!("{name:24}");
        for (u, n) in [("Yari Ashigaru", 6), ("Oni-Bound", 3), ("Mounted Samurai", 4)] {
            for march in [true, false] {
                let mut w = world(&real, 5);
                feed(&real, &mut w, 0, name, (47, 54));
                put_up(&mut w, 0, &[(b, (48, 50), 0)]);
                let u = real.unit(u);
                let men: Vec<_> = (0..n).map(|k| (u, if march { centre(62 + 9 * (k % 3), 8 + 8 * (k / 3)) } else { centre(39 + 9 * (k % 3), 28 - 6 * (k / 3)) })).collect();
                let men = spawn(&mut w, 1, &men, SOUTH);
                let was: (u32, u32) = (soldiers(&w, &men), men.iter().map(|&h| hp(&w, h)).sum());
                if march {
                    let o: Vec<_> = men.iter().enumerate().map(|(k, &r)| move_to(1, r, centre(62 + 9 * (k as i32 % 3), 78 + 8 * (k as i32 / 3)))).collect();
                    w.tick(&o);
                }
                for _ in 0..60 * SECOND { w.tick(&[]); }
                let now: (u32, u32) = (soldiers(&w, &men), men.iter().map(|&h| hp(&w, h)).sum());
                let there = of(&w, &men).filter(|v| v.position.y.floor_int() > 72).count();
                line += &format!(" | {}/{} {}hp{}", was.0 - now.0, was.0, was.1 - now.1, if march { format!(" there {there}/{}", of(&w, &men).count()) } else { String::new() });
            }
        }
        println!("{line}");
    }
}

/// How long each siege weapon lasts under each kind of attack, and whether
/// a siege train gets to a held wall.
#[test]
#[ignore]
fn prove_engines() {
    let real = Real::load();
    let last = |w: &mut World, e: RegimentHandle, secs: u32| {
        let full = hp(w, e);
        let ran = std::cell::Cell::new(false);
        let t = until_ticks(w, secs, |w| {
            if w.regiments.get(e).is_some_and(|v| v.morale.broken()) { ran.set(true); }
            hp(w, e) == 0 || w.regiments.get(e).is_none()
        });
        let r = if ran.get() { "r" } else { "" };
        t.map_or(format!("{:>3}%{r}", hp(w, e) * 100 / full), |t| format!("{:>3}s{r}", t / SECOND))
    };
    let foes: [(&str, usize); 9] = [("Yumi Ashigaru", 1), ("Yumi Ashigaru", 3), ("Yari Ashigaru", 1), ("Katana Samurai", 1), ("Katana Samurai", 3), ("Mounted Samurai", 1), ("Oni-Bound", 1), ("Ember Rocket Cart", 2), ("Yabusame Riders", 1)];
    let towers = ["Watchtower", "Fire-Arrow Watchtower", "Ballista Yagura", "Horoku Tower"];
    println!("engine: secs to die, or % left after 180 s (r: it ran) under {foes:?} then {towers:?}");
    for e in ["Battering Ram", "Butting Grub", "Seiro", "Ishibiya", "Ember Rocket Cart", "Mausoleum Engine", "Broodmother Bulk", "Oni-Bound"] {
        let mut line = format!("{e:18}");
        for (foe, n) in foes {
            let (mut w, _) = besieged(&real, "Palisade");
            let v = spawn(&mut w, 0, &[(real.unit(e), centre(48, 30))], SOUTH)[0];
            let men: Vec<_> = (0..n).map(|k| (real.unit(foe), centre(48 + 11 * (k as i32 - n as i32 / 2), 45))).collect();
            let men = spawn(&mut w, 1, &men, NORTH);
            let o: Vec<_> = men.iter().map(|&r| order(1, Command::Attack { regiment: r, target: v })).collect();
            w.tick(&o);
            line += &format!(" | {}", last(&mut w, v, 180));
        }
        for t in towers {
            let mut w = world(&real, 9);
            put_up(&mut w, 1, &[(real.building(t), (48, 46), 0)]);
            let v = spawn(&mut w, 0, &[(real.unit(e), centre(48, 28))], SOUTH)[0];
            line += &format!(" | {}", last(&mut w, v, 180));
        }
        println!("{line}");
    }
    println!("train of ram, tower, breaker and 2 regiments from 45 tiles out at a wall");
    for (wall, held, ts) in [("Stone Wall", 0, 0), ("Stone Wall", 2, 0), ("Stone Wall", 2, 2), ("Castle Wall", 3, 3)] {
        for sally in [false, true] {
            let (mut w, hs) = besieged(&real, wall);
            let men: Vec<_> = (0..held).map(|k| (real.unit("Yumi Ashigaru"), centre(38 + 9 * k, 66))).collect();
            let men = spawn(&mut w, 1, &men, NORTH);
            let o: Vec<_> = men.iter().enumerate().map(|(k, &r)| order(1, Command::ManWall { regiment: r, structure: hs[38 + 9 * k] })).collect();
            w.tick(&o);
            for k in 0..ts { put_up(&mut w, 1, &[(real.building(["Watchtower", "Ballista Yagura", "Watchtower"][k as usize]), (40 + 8 * k, 63), 0)]); }
            for _ in 0..30 * SECOND { w.tick(&[]); }
            let eng = spawn(&mut w, 0, &[(real.unit("Battering Ram"), centre(48, 15)), (real.unit("Seiro"), centre(40, 15)), (real.unit("Ishibiya"), centre(56, 15))], SOUTH);
            let foot = spawn(&mut w, 0, &[(real.unit("Yari Ashigaru"), centre(44, 8)), (real.unit("Katana Samurai"), centre(56, 8))], SOUTH);
            let mut o = vec![hit(0, eng[0], hs[48]), order(0, Command::Climb { regiment: eng[1], structure: hs[40] }), hit(0, eng[2], hs[56])];
            if sally {
                let s = spawn(&mut w, 1, &[(real.unit("Katana Samurai"), centre(48, 55))], NORTH)[0];
                o.push(order(1, Command::Attack { regiment: s, target: eng[0] }));
            }
            w.tick(&o);
            let mut said = [String::new(), String::new(), String::new()];
            let mut open = [None; 3];
            for t in 0..240 * SECOND {
                w.tick(&[]);
                for (k, x) in [48usize, 40, 56].into_iter().enumerate() {
                    if said[k].is_empty() && hp(&w, eng[k]) == 0 { said[k] = format!("dead {}s", t / SECOND); }
                    if open[k].is_none() && (alive(&w, hs[x]).is_none() || (k == 1 && w.dock_of(eng[1]).is_some_and(|d| d.1))) { open[k] = Some(t / SECOND); }
                }
            }
            for k in 0..3 { if said[k].is_empty() { said[k] = format!("{}hp left", hp(&w, eng[k])); } }
            println!("{wall:12} {held} bows {ts} towers sally {sally:5} | ram {} job {:?} | tower {} job {:?} | breaker {} job {:?} | foot {}", said[0], open[0], said[1], open[1], said[2], open[2], count(&w, &foot));
        }
    }
}

#[test]
#[ignore]
fn prove_choir_wall() {
    let real = Real::load();
    for wall in ["Light Curtain", "Glass Wall"] {
        let mut w = world(&real, 4);
        for x in (2..T as i32 - 6).step_by(9) { feed(&real, &mut w, 0, wall, (x, 52)); }
        let ws: Vec<_> = (0..T as i32).map(|x| (real.building(wall), (x, 50), 0)).collect();
        let hs = put_up(&mut w, 0, &ws);
        let r = spawn(&mut w, 1, &[(real.unit("Katana Samurai"), centre(47, 38))], SOUTH);
        w.tick(&[move_to(1, r[0], centre(47, 66))]);
        let dead: Vec<_> = (0..T as i32).filter(|&x| w.nav().walkable(1, centre(x, 50))).collect();
        println!("{wall} open to the foe at x {dead:?} n {}", hs.len());
        for t in 0..40 {
            for _ in 0..SECOND { w.tick(&[]); }
            if t % 3 == 0 { let v = of(&w, &r).next().unwrap(); println!("  {t}s at {:?}", (v.position.x.floor_int(), v.position.y.floor_int())); }
        }
        println!("walkable foe {} own {}", w.nav().walkable(1, centre(47, 50)), w.nav().walkable(0, centre(47, 50)));
    }
}
