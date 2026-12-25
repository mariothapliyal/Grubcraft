//! `GC_VIEWS` (a dev knob, for screenshots): several views of a map from one
//! start of the game, each held for `GC_VIEW_FRAMES` drawn frames (4 unset)
//! with no interface over it. `X,Z,YAW,PITCH,DISTANCE` in tiles and degrees,
//! views apart by `;`. A sixth value raises every river tile's water by that
//! many tiles, a seventh covers the water with ice (0 to 1), an eighth lowers
//! the rivers; left out, the water is the match's own. A
//! ninth other than 0 sets a regiment down at X,Z (in the sandbox).
//!
//! `GC_HERO_VIEW="N,YAW,PITCH,BACK;..."` does the same from the Nth hero: at
//! its eye, or BACK tiles behind it. With BACK under 0 the hero is selected on
//! the map instead, seen from -BACK tiles.
//!
//! `GC_MOATS="X,Z,X,Z,FULL;..."` digs channels from one place to another, each
//! full of that much water (0 dry to 1), the ground cut away under them.
//!
//! `GC_STAGE="..."` puts up a scene in a Conquest match or the sandbox, its
//! parts by `;`, each beginning with its owner's number: `0,Dojo,X,Z[,TURN]` a
//! building with its north-west tile there, `0,Stone Wall,X,Z,to,X,Z` a run
//! of them, and `1,Katana Samurai,X,Z,at,X,Z` a regiment that attacks toward
//! the second place.

use std::sync::OnceLock;

use crate::Running;

/// How many frames each view is held.
fn view_frames() -> u64 {
    let held = std::env::var("GC_VIEW_FRAMES").ok();
    held.and_then(|v| v.parse().ok()).unwrap_or(4)
}

/// `GC_HERO_VIEW`'s looks, and how many frames each is held.
fn hero_looks() -> Option<&'static (Vec<[f32; 4]>, u64)> {
    static LOOKS: OnceLock<Option<(Vec<[f32; 4]>, u64)>> = OnceLock::new();
    LOOKS
        .get_or_init(|| {
            let text = std::env::var("GC_HERO_VIEW").ok()?;
            let look = |v: &str| {
                let mut look = [0.0; 4];
                for (to, n) in look.iter_mut().zip(v.split(',')) {
                    *to = n.trim().parse().unwrap_or(*to);
                }
                look
            };
            Some((text.split(';').map(look).collect(), view_frames()))
        })
        .as_ref()
}

fn views() -> Option<&'static (Vec<[f32; 9]>, u64)> {
    static VIEWS: OnceLock<Option<(Vec<[f32; 9]>, u64)>> = OnceLock::new();
    VIEWS
        .get_or_init(|| {
            let text = std::env::var("GC_VIEWS").ok()?;
            let views = text
                .split(';')
                .map(|v| {
                    let mut view = [0.0, 0.0, 0.0, 50.0, 45.0, 0.0, 0.0, 0.0, 0.0];
                    for (to, n) in view.iter_mut().zip(v.split(',')) {
                        *to = n.trim().parse().unwrap_or(*to);
                    }
                    view
                })
                .collect();
            Some((views, view_frames()))
        })
        .as_ref()
}

/// Whether this run is filmed (`GC_FILM`).
pub(crate) fn filming() -> bool {
    static FILMING: OnceLock<bool> = OnceLock::new();
    *FILMING.get_or_init(|| std::env::var_os("GC_FILM").is_some())
}

/// The pictures a second a film plays at: 30, or `GC_FILM_RATE`.
pub(crate) fn film_rate() -> u32 {
    static RATE: OnceLock<u32> = OnceLock::new();
    *RATE.get_or_init(|| {
        let rate = std::env::var("GC_FILM_RATE").ok();
        rate.and_then(|v| v.parse().ok()).unwrap_or(30).max(1)
    })
}

/// Whether the views are on, and the interface so off.
pub(crate) fn on() -> bool {
    views().is_some()
}

/// `GC_MOATS`: the ditches dug beside the match's own, and the water in them.
pub(crate) fn moats() -> (Vec<gc_render::GroundCut>, Vec<gc_render::ChannelWater>) {
    let text = std::env::var("GC_MOATS").unwrap_or_default();
    let (mut cuts, mut water) = (Vec::new(), Vec::new());
    for moat in text.split(';') {
        let n: Vec<f32> = moat
            .split(',')
            .filter_map(|v| v.trim().parse().ok())
            .collect();
        let &[x0, z0, x1, z1, full] = &n[..] else {
            continue;
        };
        cuts.push(gc_render::GroundCut {
            from: [x0, z0],
            to: [x1, z1],
            open: [false; 2],
            square: [false; 2],
        });
        let steps = (x1 - x0).abs().max((z1 - z0).abs()).ceil().max(1.0) as u32;
        water.extend((0..=steps).map(|k| {
            let at = |a: f32, b: f32| (a + (b - a) * k as f32 / steps as f32) as u32;
            gc_render::ChannelWater {
                tile: [at(x0, x1), at(z0, z1)],
                full,
                iced: false,
            }
        }));
    }
    (cuts, water)
}

/// A part of the scene `GC_STAGE` puts up.
struct Staged {
    player: u8,
    name: String,
    from: [i32; 2],
    /// Where a run of walls ends or a regiment goes.
    to: Option<[i32; 2]>,
    turn: u8,
}

fn staged() -> Vec<Staged> {
    let text = std::env::var("GC_STAGE").unwrap_or_default();
    let part = |p: &str| {
        let f: Vec<&str> = p.split(',').map(str::trim).collect();
        let n = |i: usize| f.get(i).and_then(|v| v.parse::<i32>().ok());
        Some(Staged {
            player: n(0)? as u8,
            name: (*f.get(1)?).to_owned(),
            from: [n(2)?, n(3)?],
            to: n(5).zip(n(6)).map(|(x, z)| [x, z]),
            turn: n(4).unwrap_or(0) as u8,
        })
    };
    text.split(';').filter_map(part).collect()
}

impl Running {
    /// Put up `GC_STAGE`'s scene at the first frame, and send its regiments
    /// off once they stand.
    fn stage_scene(&mut self) {
        let frame = self.stats.frames;
        self.raze_scene(frame);
        if frame != 0 && frame != 20 {
            return;
        }
        let place = |[x, z]: [i32; 2]| glam::Vec2::new(x as f32, z as f32);
        for part in staged() {
            let mut order = |command| {
                self.human_orders.push(gc_sim::PlayerCommand {
                    player: part.player,
                    command,
                });
            };
            let unit = self.units.names.iter().position(|n| *n == part.name);
            if let Some(unit) = unit {
                let to = part.to.map_or(place(part.from), place);
                let way = (to - place(part.from)).normalize_or(glam::Vec2::Y);
                let facing = gc_fixed::Angle::of_vec(crate::fx_vec(way));
                if frame == 0 {
                    order(gc_sim::Command::SpawnRegiment {
                        unit: unit as gc_sim::UnitId,
                        position: crate::fx_vec(place(part.from)),
                        facing,
                    });
                    continue;
                }
                let stands = (self.world.regiments.iter()).find(|r| {
                    let at = crate::convert::from_fx_vec(r.position);
                    r.owner == part.player
                        && usize::from(r.unit) == unit
                        && at.distance(place(part.from)) < 3.0
                });
                match stands {
                    Some(r) => order(gc_sim::Command::AttackMove {
                        regiment: r.handle,
                        target: crate::fx_vec(to),
                        facing: Some(facing),
                        files: 0,
                        pace: gc_fixed::Fx::ZERO,
                        brigade: 0,
                    }),
                    None => eprintln!("GC_STAGE: no {} at {:?}", part.name, part.from),
                }
                continue;
            }
            let id = (0..self.buildings.len() as gc_sim::BuildingId)
                .find(|&id| self.buildings.name(id) == part.name);
            let Some(building) = id else {
                eprintln!("GC_STAGE: nothing is called {}", part.name);
                continue;
            };
            let [x, z] = part.from;
            let [dx, dz] = part.to.map_or([0, 0], |[tx, tz]| [tx - x, tz - z]);
            let steps = dx.abs().max(dz.abs());
            for k in 0..=steps {
                let tile = (x + dx * k / steps.max(1), z + dz * k / steps.max(1));
                if frame == 0 {
                    order(gc_sim::Command::SpawnStructure {
                        building,
                        tile: (tile.0 as i16, tile.1 as i16),
                        turn: if part.to.is_some() { 0 } else { part.turn },
                    });
                } else if !(self.world.structures().into_iter())
                    .flat_map(gc_sim::Structures::iter)
                    .any(|s| s.tile == tile)
                {
                    eprintln!("GC_STAGE: no {} on {tile:?}", part.name);
                }
            }
        }
    }

    /// `GC_RAZE=FRAME[,NAME]`: bring every building down at that frame (or
    /// every one called that), to look at them falling.
    fn raze_scene(&mut self, frame: u64) {
        let Ok(text) = std::env::var("GC_RAZE") else {
            return;
        };
        let (at, name) = text.split_once(',').unwrap_or((&text, ""));
        if at.parse() != Ok(frame) {
            return;
        }
        let doomed: Vec<_> = (self.world.structures().into_iter())
            .flat_map(gc_sim::Structures::iter)
            .filter(|s| name.is_empty() || self.buildings.name(s.building) == name)
            .map(|s| (s.handle, s.owner))
            .collect();
        for (structure, player) in doomed {
            self.siege.fallen(structure);
            self.human_orders.push(gc_sim::PlayerCommand {
                player,
                command: gc_sim::Command::RemoveStructure { structure },
            });
        }
    }

    /// `GC_HERO_VIEW="N,YAW,PITCH,BACK;..."`: take the view of the Nth hero on
    /// the field (either side's), and look YAW degrees round from where it
    /// faces, PITCH up and BACK tiles behind it, each for `GC_VIEW_FRAMES`.
    fn hero_view(&mut self) {
        let Some((looks, held)) = hero_looks() else {
            return;
        };
        if self.loading.is_some() || !self.match_started {
            return;
        }
        let at = (self.stats.frames / held) as usize;
        let [nth, yaw, pitch, back] = looks[at.min(looks.len() - 1)];
        let Some(hero) = (self.world.heroes().filter_map(|h| h.regiment)).nth(nth as usize) else {
            return;
        };
        if back < 0.0 {
            self.leave_ride();
            self.selected.select_only(hero);
            if let Some(r) = self.world.regiments.get(hero) {
                self.camera.focus = crate::convert::from_fx_vec(r.position);
            }
            self.camera.set_distance(-back);
            return;
        }
        if self.ride.as_ref().is_none_or(|r| r.regiment != hero) {
            self.enter_hero(hero);
        }
        let Some(r) = self.world.regiments.get(hero) else {
            return;
        };
        let facing = self.ride_target(&r).facing.to_angle();
        if let Some(ride) = &mut self.ride {
            let turn = facing + yaw.to_radians() - ride.camera.yaw();
            ride.camera.look(turn, -10.0);
            ride.camera.look(0.0, crate::camera::EYE_PITCH_LIMIT);
            ride.camera.look(0.0, pitch.to_radians());
            ride.camera.set_back(back);
        }
    }

    /// Put the camera at this frame's view.
    pub(crate) fn dev_view(&mut self) {
        self.stage_scene();
        self.hero_view();
        let Some((views, held)) = views() else { return };
        let at = (self.stats.frames / held) as usize;
        let mut view = views[at.min(views.len() - 1)];
        // `GC_VIEW_GLIDE=1`: on the way to the next one, easing in and out.
        if std::env::var("GC_VIEW_GLIDE").is_ok_and(|v| v == "1")
            && let Some(next) = views.get(at + 1)
        {
            let t = (self.stats.frames % held) as f32 / *held as f32;
            for (v, n) in view.iter_mut().zip(next) {
                *v += (n - *v) * t * t * (3.0 - 2.0 * t);
            }
        }
        let [x, z, yaw, pitch, distance, rise, ice, low, men] = view;
        if self.stats.frames == 0 {
            // What the ground is there: how high (a share of the most) and wet.
            let hm = &self.heightmap;
            eprintln!(
                "GC_VIEWS: ground {:.2} of {:.1}, water {:.2}",
                hm.height_at(x, z),
                hm.max_height(),
                hm.water_at(x, z)
            );
        }
        self.camera.set_distance(distance);
        self.camera.focus = glam::Vec2::new(x, z);
        self.camera.focus_height = self
            .heightmap
            .height_at(x, z)
            .max(self.heightmap.water_at(x, z));
        self.camera.yaw = yaw.to_radians();
        self.camera.pitch = pitch.to_radians();
        // (A view that says nothing of the water leaves the match's own.)
        if (rise, ice, low) != (0.0, 0.0, 0.0) && self.stats.frames.is_multiple_of(*held) {
            let n = (self.heightmap.tiles * self.heightmap.tiles) as usize;
            let level = |v: f32| (v > 0.0).then(|| vec![(v * 128.0) as u8; n]);
            self.renderer.set_river_water(level(rise).as_deref());
            self.renderer.set_river_low(level(low).as_deref());
            let ice = gc_render::WaterTile {
                ice: (ice * 255.0) as u8,
                hole: 0,
            };
            self.renderer.set_water_tiles(Some(&vec![ice; n]));
        }
        if men != 0.0 && self.stats.frames.is_multiple_of(*held) {
            self.human_orders.push(gc_sim::PlayerCommand {
                player: 0,
                command: gc_sim::Command::SpawnRegiment {
                    unit: 0,
                    position: crate::fx_vec(glam::Vec2::new(x, z)),
                    facing: gc_fixed::Angle::of_vec(crate::fx_vec(glam::Vec2::X)),
                },
            });
        }
    }
}
