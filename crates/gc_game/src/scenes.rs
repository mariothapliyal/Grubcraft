//! Scenes staged in the sandbox to look at: the siege, the wall, the bridge
//! and the march through the gates.

use gc_sim::formation::{GroupMember, GroupOrder, group_move};
use gc_sim::{BuildingId, PlayerCommand, UnitId};
use glam::Vec2;

use crate::convert::{from_fx_vec, fx_vec};
use crate::{Running, SIEGE_SCENE_DISTANCE, SceneBuilding, buildings};

/// One bridge of `GC_BRIDGES`: `NAME;WIDTH;MEN,MEN;X,Z;X,Z;...`, bridges
/// apart by `|`: laid along those points (in tiles), with that many regiments
/// of player 0 sent over it from its first end and of player 1 from its last.
struct StagedBridge {
    building: String,
    width: u8,
    men: [usize; 2],
    points: Vec<Vec2>,
}

impl StagedBridge {
    /// Its two armies: whose, how many regiments, the end they cross from
    /// and the way that end's bridge runs.
    fn armies(&self) -> [(u8, usize, Vec2, Vec2); 2] {
        let p = &self.points;
        let n = p.len();
        [
            (0, self.men[0], p[0], (p[1] - p[0]).normalize_or(Vec2::X)),
            (
                1,
                self.men[1],
                p[n - 1],
                (p[n - 2] - p[n - 1]).normalize_or(Vec2::X),
            ),
        ]
    }
}

/// `GC_BRIDGES`, a dev knob for `--bridge-scene`.
fn staged_bridges() -> Option<Vec<StagedBridge>> {
    let text = std::env::var("GC_BRIDGES").ok()?;
    let pair = |v: &str| -> Option<Vec2> {
        let (x, z) = v.split_once(',')?;
        Some(Vec2::new(x.trim().parse().ok()?, z.trim().parse().ok()?))
    };
    (text.split('|'))
        .map(|b| {
            let mut parts = b.split(';');
            let building = parts.next()?.trim().to_string();
            let width = parts.next()?.trim().parse().ok()?;
            let men = pair(parts.next()?)?;
            let points: Vec<Vec2> = parts.map(pair).collect::<Option<_>>()?;
            (points.len() >= 2).then_some(StagedBridge {
                building,
                width,
                men: [men.x as usize, men.y as usize],
                points,
            })
        })
        .collect()
}

impl Running {
    /// `--siege`: Ember Clans troops of every kind attack buildings in
    /// front of the camera (blades a hall, archers a farmstead, a ram a
    /// watchtower, rocket carts the hall, a Concord engine a tenement).
    pub(crate) fn stage_siege(&mut self) {
        // Building, where (from the camera's focus), and its attackers:
        // unit, and how far south of the building they start.
        const SCENE: [SceneBuilding; 4] = [
            (
                "Clan Hall",
                Vec2::new(0.0, -12.0),
                &[
                    ("Katana Samurai", -3.0, 8.0),
                    ("Yari Ashigaru", 4.0, 8.0),
                    ("Ember Rocket Cart", 0.0, 32.0),
                ],
            ),
            (
                "Farmstead",
                Vec2::new(-18.0, -6.0),
                &[("Yumi Ashigaru", 0.0, 16.0)],
            ),
            (
                "Watchtower",
                Vec2::new(18.0, -6.0),
                &[("Battering Ram", 0.0, 6.0)],
            ),
            (
                "Tenement",
                Vec2::new(-34.0, -10.0),
                &[("Mausoleum Engine", 0.0, 9.0)],
            ),
        ];
        let Some(step) = self.siege_scene else {
            return;
        };
        let unit = |name: &str| self.units.names.iter().position(|n| n == name);
        let building = |name: &str| {
            (0..self.buildings.len() as BuildingId).find(|&id| self.buildings.name(id) == name)
        };
        let focus = self.camera.focus.round();
        let north = gc_fixed::Angle::of_vec(fx_vec(Vec2::NEG_Y));
        match step {
            0 => {
                for (name, at, attackers) in SCENE {
                    let Some(id) = building(name) else { continue };
                    let stats = self.buildings.stats[usize::from(id)];
                    let tile = buildings::tile_for(focus + at, stats.width, stats.depth);
                    self.human_orders.push(PlayerCommand {
                        player: 1,
                        command: gc_sim::Command::SpawnStructure {
                            building: id,
                            tile: (tile.0 as i16, tile.1 as i16),
                            turn: 0,
                        },
                    });
                    for &(soldiers, across, back) in attackers {
                        let Some(unit) = unit(soldiers) else { continue };
                        let half = f32::from(stats.depth) / 2.0;
                        self.human_orders.push(PlayerCommand {
                            player: 0,
                            command: gc_sim::Command::SpawnRegiment {
                                unit: unit as UnitId,
                                position: fx_vec(focus + at + Vec2::new(across, half + back)),
                                facing: north,
                            },
                        });
                    }
                }
                // Close enough to see the blows, and the placer out of the
                // way.
                self.camera.distance = SIEGE_SCENE_DISTANCE;
                self.hud.placer = false;
                self.sandbox.placing = false;
                self.siege_scene = Some(1);
            }
            1 if self.world.structures().is_some_and(|s| !s.is_empty()) => {
                let mut orders = Vec::new();
                for s in self
                    .world
                    .structures()
                    .into_iter()
                    .flat_map(gc_sim::Structures::iter)
                {
                    let name = self.buildings.name(s.building);
                    let Some((_, _, attackers)) = SCENE.iter().find(|(n, ..)| *n == name) else {
                        continue;
                    };
                    for r in self.world.regiments.iter().filter(|r| r.owner == 0) {
                        let soldiers = &self.units.names[usize::from(r.unit)];
                        if attackers.iter().any(|(n, ..)| n == soldiers) {
                            orders.push(PlayerCommand {
                                player: 0,
                                command: gc_sim::Command::AttackStructure {
                                    regiment: r.handle,
                                    structure: s.handle,
                                },
                            });
                        }
                    }
                }
                self.human_orders.extend(orders);
                self.siege_scene = None;
            }
            _ => {}
        }
    }

    /// Stage `--wall-scene`: a Clan Hall, a Stone Wall south of it (a
    /// straight stretch, then a diagonal one), and archers inside sent up
    /// onto its walkway, the camera close over it: to see a raised kit wall
    /// manned in a real match. `GC_WALL` names another wall to build.
    pub(crate) fn stage_wall_scene(&mut self) {
        let Some(step) = self.wall_scene else {
            return;
        };
        let building = |name: &str| {
            (0..self.buildings.len() as BuildingId).find(|&id| self.buildings.name(id) == name)
        };
        let focus = self.camera.focus.round();
        // South of the start, clear of the hall already there.
        let (x0, row) = (focus.x as i32 - 4, focus.y as i32 + 10);
        let (Some(hall), Some(wall), Some(archers)) = (
            building("Clan Hall"),
            building(std::env::var("GC_WALL").as_deref().unwrap_or("Stone Wall")),
            self.units.names.iter().position(|n| n == "Yumi Ashigaru"),
        ) else {
            self.wall_scene = None;
            return;
        };
        match step {
            0 => {
                let mut spawn = |building, tile: (i32, i32)| {
                    self.human_orders.push(PlayerCommand {
                        player: 0,
                        command: gc_sim::Command::SpawnStructure {
                            building,
                            tile: (tile.0 as i16, tile.1 as i16),
                            turn: 0,
                        },
                    });
                };
                spawn(hall, (x0 + 2, row - 12));
                for x in x0..x0 + 8 {
                    spawn(wall, (x, row));
                }
                for k in 1..5 {
                    spawn(wall, (x0 + 7 + k, row + k));
                }
                self.human_orders.push(PlayerCommand {
                    player: 0,
                    command: gc_sim::Command::SpawnRegiment {
                        unit: archers as UnitId,
                        position: fx_vec(Vec2::new(x0 as f32 + 4.0, row as f32 - 4.0)),
                        facing: gc_fixed::Angle::of_vec(fx_vec(Vec2::Y)),
                    },
                });
                self.camera.focus = Vec2::new(x0 as f32 + 5.0, row as f32);
                self.camera.distance = 14.0;
                self.hud.placer = false;
                self.sandbox.placing = false;
                self.wall_scene = Some(1);
            }
            1 => {
                // The middle of the straight stretch (the camera has moved).
                let mut tiles: Vec<_> = (self.world.structures().into_iter())
                    .flat_map(gc_sim::Structures::iter)
                    .filter(|s| s.building == wall && s.owner == 0)
                    .map(|s| (s.tile.1, s.tile.0, s.handle))
                    .collect();
                tiles.sort_unstable_by_key(|t| (t.0, t.1));
                let target = tiles.get(4).map(|t| t.2);
                let regiment = (self.world.regiments.iter())
                    .find(|r| r.owner == 0 && usize::from(r.unit) == archers)
                    .map(|r| r.handle);
                if let (Some(structure), Some(regiment)) = (target, regiment) {
                    if let Err(why) = self.world.man_check(regiment, structure) {
                        eprintln!("wall scene: the archers can't man the wall: {why:?}");
                    }
                    self.human_orders.push(PlayerCommand {
                        player: 0,
                        command: gc_sim::Command::ManWall {
                            regiment,
                            structure,
                        },
                    });
                    self.wall_scene = None;
                }
            }
            _ => {}
        }
    }

    /// Stage `--bridge-scene`: a two-lane Timber Bridge over the nearest
    /// river crossing east to west from the start, a regiment on its west
    /// bank sent over it, and the camera close over the bridge: to see a
    /// bridge's deck meet its banks, and men cross it, in a real match.
    pub(crate) fn stage_bridge_scene(&mut self) {
        let Some((step, [at, far])) = self.bridge_scene else {
            return;
        };
        let building = |name: &str| {
            (0..self.buildings.len() as BuildingId).find(|&id| self.buildings.name(id) == name)
        };
        let (Some(bridge), Some(soldiers)) = (
            building("Timber Bridge"),
            self.units.names.iter().position(|n| n == "Yari Ashigaru"),
        ) else {
            self.bridge_scene = None;
            return;
        };
        if let Some(lines) = staged_bridges() {
            if step == 0 {
                lines
                    .iter()
                    .for_each(|l| self.lay_staged_bridge(l, soldiers));
            } else if !self.march_staged(&lines, soldiers) {
                return;
            }
            self.bridge_scene = (step == 0).then_some((1, [at, far]));
            return;
        }
        let focus = self.camera.focus.round();
        let (fx, fy) = (focus.x as i32, focus.y as i32);
        match step {
            0 => {
                let hm = &self.heightmap;
                let wet = |x: i32, y: i32| {
                    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                    hm.height_at(x, y) < hm.water_at(x, y)
                };
                let fits = |x: i32, y: i32| self.world.can_build(bridge, (x, y), 0).is_ok();
                // The crossing nearest the start: a dry tile, 3 to 12 wet
                // ones, a dry tile, along two rows, every tile buildable.
                let crossing = |y: i32, x0: i32| -> Option<i32> {
                    if wet(x0, y) || wet(x0, y + 1) {
                        return None;
                    }
                    let x1 = (x0 + 1..x0 + 14).find(|&x| !wet(x, y) || !wet(x, y + 1))?;
                    if x1 - x0 <= 3 || wet(x1, y) || wet(x1, y + 1) {
                        return None;
                    }
                    // Across a river running north to south, not along one:
                    // water beside the middle, dry land a few tiles out.
                    let mid = (x0 + x1) / 2;
                    let across = wet(mid, y - 2) && wet(mid, y + 3);
                    let banks = (1..6).all(|d| !wet(x0 - d, y) && !wet(x1 + d, y));
                    if !across || !banks {
                        return None;
                    }
                    (x0..=x1)
                        .all(|x| fits(x, y) && fits(x, y + 1))
                        .then_some(x1)
                };
                let found = (0..80).find_map(|r: i32| {
                    let ring = (-r..=r).flat_map(|d| {
                        [
                            (fx + d, fy - r),
                            (fx + d, fy + r),
                            (fx - r, fy + d),
                            (fx + r, fy + d),
                        ]
                    });
                    ring.into_iter()
                        .find_map(|(x, y)| crossing(y, x).map(|x1| (x, x1, y)))
                });
                let Some((x0, x1, row)) = found else {
                    eprintln!("bridge scene: no river crossing near the start");
                    self.bridge_scene = None;
                    return;
                };
                eprintln!(
                    "bridge scene: tiles {x0}..={x1} on rows {row} and {}",
                    row + 1
                );
                for x in x0..=x1 {
                    for y in [row, row + 1] {
                        self.human_orders.push(PlayerCommand {
                            player: 0,
                            command: gc_sim::Command::SpawnStructure {
                                building: bridge,
                                tile: (x as i16, y as i16),
                                turn: 0,
                            },
                        });
                    }
                }
                let at = Vec2::new(x0 as f32 - 3.0, row as f32 + 1.0);
                self.human_orders.push(PlayerCommand {
                    player: 0,
                    command: gc_sim::Command::SpawnRegiment {
                        unit: soldiers as UnitId,
                        position: fx_vec(at),
                        facing: gc_fixed::Angle::of_vec(fx_vec(Vec2::X)),
                    },
                });
                self.camera.focus = Vec2::new((x0 + x1) as f32 / 2.0 + 0.5, row as f32 + 1.0);
                self.camera.distance = 14.0;
                self.hud.placer = false;
                self.sandbox.placing = false;
                let far = Vec2::new(x1 as f32 + 6.0, row as f32 + 1.0);
                self.bridge_scene = Some((1, [at, far]));
            }
            1 => {
                // The one spawned west of the bridge, not one of the start.
                let regiment = (self.world.regiments.iter())
                    .filter(|r| r.owner == 0 && usize::from(r.unit) == soldiers)
                    .find(|r| from_fx_vec(r.position).distance(at) < 2.0)
                    .map(|r| r.handle);
                if let Some(regiment) = regiment {
                    self.human_orders.push(PlayerCommand {
                        player: 0,
                        command: gc_sim::Command::MoveTo {
                            regiment,
                            target: fx_vec(far),
                            facing: Some(gc_fixed::Angle::of_vec(fx_vec(Vec2::X))),
                            files: 0,
                            pace: gc_fixed::Fx::ZERO,
                            brigade: 0,
                        },
                    });
                    self.bridge_scene = None;
                }
            }
            _ => {}
        }
    }

    /// Lay one of `GC_BRIDGES` whole, its armies drawn up behind its ends.
    fn lay_staged_bridge(&mut self, b: &StagedBridge, soldiers: usize) {
        let id = (0..self.buildings.len() as BuildingId)
            .find(|&id| self.buildings.name(id) == b.building);
        let half: Vec<(i16, i16)> = (b.points.iter())
            .map(|p| ((p.x * 2.0).round() as i16, (p.y * 2.0).round() as i16))
            .collect();
        let path = gc_sim::drawn::DrawnPath::new(&half, |_| false);
        let laid = id.zip(path).is_some_and(|(id, path)| {
            let line = gc_sim::walls::Line::drawn(path, b.width);
            match self.world.line_fits(0, id, &line) {
                Err(why) => eprintln!("bridge scene: {why:?}"),
                Ok(tiles) => {
                    for t in tiles.iter().filter(|t| t.fits.is_err()) {
                        eprintln!("bridge scene: {:?}", t);
                    }
                }
            }
            self.world.stage_line(0, id, &line)
        });
        eprintln!("bridge scene: {} laid: {laid}", b.building);
        self.hud.placer = false;
        self.sandbox.placing = false;
        for (player, men, at, way) in b.armies() {
            let across = Vec2::new(-way.y, way.x);
            for k in 0..men {
                let row = (k / 3) as f32;
                let file = (k % 3) as f32 - 1.0;
                let position = at - way * (3.0 + 3.0 * row) + across * file * 7.0;
                self.human_orders.push(PlayerCommand {
                    player,
                    command: gc_sim::Command::SpawnRegiment {
                        unit: soldiers as UnitId,
                        position: fx_vec(position),
                        facing: gc_fixed::Angle::of_vec(fx_vec(way)),
                    },
                });
            }
        }
    }

    /// Send the armies of `GC_BRIDGES` over their bridges, once they are
    /// there. Whether they were.
    fn march_staged(&mut self, bridges: &[StagedBridge], soldiers: usize) -> bool {
        let mut orders = Vec::new();
        for b in bridges {
            let ends = [b.points[0], b.points[b.points.len() - 1]];
            for (player, _, at, way) in b.armies() {
                let to = if at == ends[0] { ends[1] } else { ends[0] };
                // As a player sends them: all picked and one order given.
                let mut army: Vec<_> = (self.world.regiments.iter())
                    .filter(|r| {
                        let near = from_fx_vec(r.position).distance(at) < 22.0;
                        r.owner == player && usize::from(r.unit) == soldiers && near
                    })
                    .map(|r| GroupMember::of(&r, &self.units.stats[usize::from(r.unit)]))
                    .collect();
                let mut sent = Vec::new();
                group_move(
                    &mut army,
                    GroupOrder {
                        target: fx_vec(to + way * 14.0),
                        facing: Some(gc_fixed::Angle::of_vec(fx_vec(way))),
                        width: None,
                        brigade: 1 + u16::from(player),
                    },
                    &mut sent,
                );
                orders.extend((sent.into_iter()).map(|command| PlayerCommand { player, command }));
            }
        }
        let wanted = bridges.iter().any(|b| b.men != [0, 0]);
        let there = !orders.is_empty() || !wanted;
        self.human_orders.extend(orders);
        there
    }

    /// Stage `--gate-march`: every gate in a wall run east to west, a
    /// regiment south of each marching through it to the north, and the
    /// camera low over the one looked at.
    pub(crate) fn stage_gate_march(&mut self) {
        const APART: i32 = 10;
        const MARCH: f32 = 9.0;
        let Some((step, looked)) = self.gate_scene else {
            return;
        };
        let building = |name: &str| {
            (0..self.buildings.len() as BuildingId).find(|&id| self.buildings.name(id) == name)
        };
        let unit = |name: &str| self.units.names.iter().position(|n| n == name);
        let gates: Vec<BuildingId> = (0..self.buildings.len() as BuildingId)
            .filter(|&b| self.buildings.is_gate(b))
            .collect();
        let focus = self.camera.focus.round();
        let (x0, row) = (focus.x as i32 - APART * 3, focus.y as i32);
        let gate_x = |k: usize| x0 + APART * k as i32;
        let north = gc_fixed::Angle::of_vec(fx_vec(Vec2::NEG_Y));
        match step {
            0 => {
                let (Some(palisade), Some(soldiers)) =
                    (building("Palisade"), unit("Yari Ashigaru"))
                else {
                    self.gate_scene = None;
                    return;
                };
                let mut spawn = |building, tile: (i32, i32), turn| {
                    self.human_orders.push(PlayerCommand {
                        player: 0,
                        command: gc_sim::Command::SpawnStructure {
                            building,
                            tile: (tile.0 as i16, tile.1 as i16),
                            turn,
                        },
                    });
                };
                let mut gaps = Vec::new();
                for (k, &id) in gates.iter().enumerate() {
                    // Turned a quarter, a gate runs east to west.
                    spawn(id, (gate_x(k), row), 1);
                    gaps.extend(gate_x(k)..gate_x(k) + 3);
                }
                for x in x0 - APART..gate_x(gates.len()) + APART {
                    if !gaps.contains(&x) {
                        spawn(palisade, (x, row), 0);
                    }
                }
                for k in 0..gates.len() {
                    let at = Vec2::new(gate_x(k) as f32 + 1.5, row as f32 + 0.5 + MARCH);
                    self.human_orders.push(PlayerCommand {
                        player: 0,
                        command: gc_sim::Command::SpawnRegiment {
                            unit: soldiers as UnitId,
                            position: fx_vec(at),
                            facing: north,
                        },
                    });
                }
                let k = looked.min(gates.len() - 1);
                self.camera.focus = Vec2::new(gate_x(k) as f32 + 1.5, row as f32 + 0.5);
                self.camera.distance = 16.0;
                self.hud.placer = false;
                self.sandbox.placing = false;
                self.gate_scene = Some((1, looked));
            }
            // A few seconds to settle, then march.
            1 if self.world.regiments.iter().filter(|r| r.owner == 0).count() >= gates.len() => {
                let orders = (self.world.regiments.iter())
                    .filter(|r| r.owner == 0)
                    .map(|r| {
                        let p = from_fx_vec(r.position);
                        PlayerCommand {
                            player: 0,
                            command: gc_sim::Command::MoveTo {
                                regiment: r.handle,
                                target: fx_vec(Vec2::new(p.x, p.y - 2.0 * MARCH)),
                                facing: Some(north),
                                files: 0,
                                pace: gc_fixed::Fx::ZERO,
                                brigade: 0,
                            },
                        }
                    });
                self.human_orders.extend(orders);
                self.gate_scene = None;
            }
            _ => {}
        }
    }
}
