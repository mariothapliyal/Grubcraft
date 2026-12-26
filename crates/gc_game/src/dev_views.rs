//! `GC_VIEWS` (a dev knob, for screenshots): several views of a map from one
//! start of the game, each held for `GC_VIEW_FRAMES` drawn frames (4 unset)
//! with no interface over it. `X,Z,YAW,PITCH,DISTANCE` in tiles and degrees,
//! views apart by `;`. A sixth value raises every river tile's water by that
//! many tiles, a seventh covers the water with ice (0 to 1), an eighth lowers
//! the rivers; left out, the water is the match's own. A
//! ninth other than 0 sets a regiment down at X,Z (in the sandbox).
//!
//! In place of X, `@NAME` or `@NAME:K` is the first (or `K`th, from 0) of a
//! kind of place, and Z is then left empty: `hamlet`, `bazaar`, `shrine`,
//! `seep`, `heart`, `camp`, `boss`, `waystation`, `caravan`, `scar`,
//! `barrow`, `hermit`, `gutfog`, a Siege's `holding`, `beacon` or `hut`, or
//! a land (`meadow`, `forest`, `fen`, `highland`, `waste`, `valley`; the
//! second is at the edge of its woods). Such a view lifts the fog of war, and
//! where every place is gets printed at the first frame; but `lastseen` (an
//! enemy gone out of sight) and `standard` (a fallen one that lies there) keep
//! the fog. `GC_VIEW_HUD=1` leaves the interface on. `GC_VIEW_FROM` is
//! the frame the first view gives way to the second from, counted as if it
//! had just begun there (after `GC_PLAY_FROM` has hurried the match on, say).
//!
//! `GC_HERO_VIEW="N,YAW,PITCH,BACK;..."` does the same from the Nth hero: at
//! its eye, or BACK tiles behind it. With BACK under 0 the hero is selected on
//! the map instead, seen from -BACK tiles. `GC_BARE=1` leaves the interface
//! off such shots, and off any other run.
//!
//! `GC_MOATS="X,Z,X,Z,FULL;..."` digs channels from one place to another, each
//! full of that much water (0 dry to 1), the ground cut away under them.
//!
//! `GC_STAGE="..."` puts up a scene in a Conquest match or the sandbox, its
//! parts by `;`, each beginning with its owner's number: `0,Dojo,X,Z[,TURN]` a
//! building with its north-west tile there, `0,Stone Wall,X,Z,to,X,Z` a run
//! of them, and `1,Katana Samurai,X,Z,at,X,Z` a regiment that attacks toward
//! the second place. `0,The Ronin,X,Z,cast,SLOT,X,Z` is a hero of the top
//! level who casts ability SLOT (0 or 1) at the second place (or at the enemy
//! nearest it) on frame 60, or the one given as a last value; without
//! `cast` a hero stands or attacks as a regiment does. `GC_HERO_VIEW` finds
//! either, in the order they are written. (A player has each hero once, and
//! three at most.)
//! `2,Overclock,X,Z,power,FRAME[,X,Z]` uses a faction power (free in a staged
//! match) on what of that player's stands there, a shift going to the building
//! at the second place, and `1,Skitterlings,X,Z,evolve,FRAME,Spitters` has the
//! regiment there evolve; `1,Gnawer,X,Z,build,FRAME,Pustule,X,Z` has it lay
//! that building at the second place.

use std::sync::OnceLock;

use gc_map::def::Land;
use gc_sim::hamlets::HamletKind;
use gc_sim::siege::HoldingKind;
use gc_sim::sites::SiteKind;
use glam::Vec2;

use crate::Running;
use crate::convert::from_fx_vec;

/// The views of `GC_VIEWS` and how they pass.
struct Views {
    views: Vec<View>,
    /// Frames each is held for.
    held: u64,
    /// The frame they pass from.
    from: u64,
}

struct View {
    numbers: [f32; 9],
    /// The place it looks at, in place of its first two numbers.
    place: Option<(String, usize)>,
}

fn view_of(text: &str) -> View {
    let mut numbers = [0.0, 0.0, 0.0, 50.0, 45.0, 0.0, 0.0, 0.0, 0.0];
    for (to, n) in numbers.iter_mut().zip(text.split(',')) {
        *to = n.trim().parse().unwrap_or(*to);
    }
    let place = text.split(',').next().and_then(|f| {
        let name = f.trim().strip_prefix('@')?;
        let (name, k) = name.split_once(':').unwrap_or((name, "0"));
        Some((name.to_owned(), k.parse().unwrap_or(0)))
    });
    View { numbers, place }
}

fn env_number(name: &str) -> Option<u64> {
    std::env::var(name).ok()?.parse().ok()
}

/// How many frames each view is held.
fn view_frames() -> u64 {
    env_number("GC_VIEW_FRAMES").unwrap_or(4).max(1)
}

/// `GC_HERO_VIEW`'s looks, and how many frames each is held.
fn hero_looks() -> Option<&'static (Vec<[f32; 4]>, u64)> {
    static LOOKS: OnceLock<Option<(Vec<[f32; 4]>, u64)>> = OnceLock::new();
    LOOKS
        .get_or_init(|| {
            let text = std::env::var("GC_HERO_VIEW")
                .ok()
                .filter(|v| !v.is_empty())?;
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

fn views() -> Option<&'static Views> {
    static VIEWS: OnceLock<Option<Views>> = OnceLock::new();
    VIEWS
        .get_or_init(|| {
            let text = std::env::var("GC_VIEWS").ok()?;
            Some(Views {
                views: text.split(';').map(view_of).collect(),
                held: view_frames(),
                from: env_number("GC_VIEW_FROM").unwrap_or(0),
            })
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

/// The places a view goes to without lifting the fog of war.
const LAST_SEEN: &str = "lastseen";
const STANDARD: &str = "standard";

/// Whether the interface is off: for `GC_VIEWS` (unless `GC_VIEW_HUD` leaves
/// it on), or by `GC_BARE`.
pub(crate) fn bare() -> bool {
    static BARE: OnceLock<bool> = OnceLock::new();
    *BARE.get_or_init(|| {
        let set = |name| std::env::var_os(name).is_some();
        set("GC_BARE") || views().is_some() && !set("GC_VIEW_HUD")
    })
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
    /// The ability a hero casts at `to`, and on which frame.
    cast: Option<(u8, u64)>,
    /// What is done with it instead of standing it there, and on which frame.
    act: Option<(Act, u64)>,
}

/// Something done to what stands at a staged part's place.
enum Act {
    /// The faction power it names, a shift going to the building at `to`.
    Power,
    /// Its regiment evolves into this unit.
    Evolve(String),
    /// Its workers lay this building at `to`.
    Build(String),
}

/// `plan` as a staged scene (`GC_STAGE`) has it: free powers, and enough in
/// store for anything in it, so all of it can be looked at. (Never for an
/// online match, whose players must all have the same rules.)
pub(crate) fn stage_plan(plan: &mut gc_replay::ConquestRecord) {
    if std::env::var_os("GC_STAGE").is_none() {
        return;
    }
    plan.start.fill((5000, 5000));
    for p in &mut plan.powers {
        (p.tier, p.cost) = (1, 0);
    }
}

fn staged() -> Vec<Staged> {
    let text = std::env::var("GC_STAGE").unwrap_or_default();
    let part = |p: &str| {
        let f: Vec<&str> = p.split(',').map(str::trim).collect();
        let n = |i: usize| f.get(i).and_then(|v| v.parse::<i32>().ok());
        let cast = (f.get(4) == Some(&"cast")).then(|| n(5)).flatten();
        let act = match f.get(4) {
            Some(&"power") => Some(Act::Power),
            Some(&"evolve") => f.get(6).map(|&into| Act::Evolve(into.to_owned())),
            Some(&"build") => f.get(6).map(|&what| Act::Build(what.to_owned())),
            _ => None,
        };
        // (The place a cast is aimed at comes after its slot, and an act's
        // after its frame, or the building's name.)
        let to = match act {
            Some(Act::Build(_)) => 7,
            Some(_) => 6,
            None if cast.is_some() => 6,
            None => 5,
        };
        Some(Staged {
            act: act.zip(Some(n(5).map_or(60, |f| f as u64))),
            cast: cast.map(|slot| (slot as u8, n(8).map_or(60, |f| f as u64))),
            player: n(0)? as u8,
            name: (*f.get(1)?).to_owned(),
            from: [n(2)?, n(3)?],
            to: n(to).zip(n(to + 1)).map(|(x, z)| [x, z]),
            turn: n(4).unwrap_or(0) as u8,
        })
    };
    text.split(';').filter_map(part).collect()
}

/// Half the side of the square a land is judged by, in tiles.
const LAND_REACH: usize = 14;

/// For each land the map has, the middle of its openest ground, then of its
/// edge of the woods.
fn lands_of(map: &gc_map::Map) -> Vec<(String, Vec2)> {
    let tiles = map.tiles as usize;
    let middles = || (LAND_REACH..tiles.saturating_sub(LAND_REACH)).step_by(7);
    let mut best = [[(0.0, Vec2::ZERO); 2]; Land::ALL.len()];
    for (cy, cx) in middles().flat_map(|y| middles().map(move |x| (y, x))) {
        let Some(land) = map.land_at(cy * tiles + cx) else {
            continue;
        };
        let (mut same, mut woods) = (0, 0);
        for y in cy - LAND_REACH..cy + LAND_REACH {
            for i in y * tiles + cx - LAND_REACH..y * tiles + cx + LAND_REACH {
                same += u32::from(map.land_at(i) == Some(land));
                woods += u32::from(map.is_wood(i));
            }
        }
        let all = (4 * LAND_REACH * LAND_REACH) as f32;
        let (same, woods) = (same as f32 / all, woods as f32 / all);
        let scores = [same - woods, same - (woods - 0.4).abs() * 2.0];
        for (b, score) in best[land as usize].iter_mut().zip(scores) {
            if score > b.0 {
                *b = (score, Vec2::new(cx as f32, cy as f32));
            }
        }
    }
    (Land::ALL.into_iter().zip(best))
        .flat_map(|(land, spots)| spots.map(|(score, at)| (land, score, at)))
        .filter(|&(_, score, _)| score > 0.0)
        .map(|(land, _, at)| (format!("{land:?}").to_ascii_lowercase(), at))
        .collect()
}

impl Running {
    /// Put up `GC_STAGE`'s scene at the first frame, and send its regiments
    /// off once they stand.
    fn stage_scene(&mut self) {
        // (Never in a match with other people, or in a recording.)
        if self.online.is_some() || self.watching.is_some() {
            return;
        }
        let frame = self.stats.frames;
        self.raze_scene(frame);
        static PARTS: OnceLock<Vec<Staged>> = OnceLock::new();
        let place = |[x, z]: [i32; 2]| glam::Vec2::new(x as f32, z as f32);
        let parts = PARTS.get_or_init(staged);
        // (Whoever's it is, it is to be looked at.)
        self.reveal_all |= !parts.is_empty();
        for part in parts {
            if let Some((act, when)) = &part.act {
                if frame == *when {
                    self.stage_act(part, act);
                }
                continue;
            }
            if frame != 0 && frame != part.cast.map_or(20, |c| c.1) {
                continue;
            }
            let mut order = |command| {
                self.human_orders.push(gc_sim::PlayerCommand {
                    player: part.player,
                    command,
                });
            };
            let unit = self.units.names.iter().position(|n| *n == part.name);
            if let Some(unit) = unit {
                let from = place(part.from);
                let to = part.to.map_or(from, place);
                let way = (to - from).normalize_or(glam::Vec2::Y);
                let facing = gc_fixed::Angle::of_vec(crate::fx_vec(way));
                if frame == 0 {
                    let hero =
                        part.cast.is_some() || gc_sim::abilities::Kit::named(&part.name).is_some();
                    let (unit, position) = (unit as gc_sim::UnitId, crate::fx_vec(from));
                    order(if hero {
                        gc_sim::Command::SpawnHero {
                            unit,
                            position,
                            facing,
                            level: 10,
                        }
                    } else {
                        gc_sim::Command::SpawnRegiment {
                            unit,
                            position,
                            facing,
                        }
                    });
                    continue;
                }
                if let Some((slot, _)) = part.cast {
                    use gc_sim::abilities::{Aim, CastTarget};
                    let world = &self.world;
                    let hero = (world.heroes())
                        .find(|h| h.owner == part.player && usize::from(h.unit) == unit);
                    let Some((h, kit)) = hero.and_then(|h| Some((h.regiment?, h.kit?.kit))) else {
                        eprintln!("GC_STAGE: no {} to cast", part.name);
                        continue;
                    };
                    let near = |r: &gc_sim::RegimentView| {
                        crate::convert::from_fx_vec(r.position).distance_squared(to)
                    };
                    let target = match kit.abilities()[usize::from(slot.min(1))].aim {
                        Aim::Hero => CastTarget::Hero,
                        Aim::Point => CastTarget::Point(crate::fx_vec(to)),
                        Aim::Regiment => (world.regiments.iter())
                            .filter(|r| world.hostile(part.player, r.owner))
                            .min_by(|a, b| near(a).total_cmp(&near(b)))
                            .map_or(CastTarget::Hero, |r| CastTarget::Regiment(r.handle)),
                    };
                    if let Err(why) = world.cast_check(part.player, h, slot, target) {
                        eprintln!("GC_STAGE: {} can't cast {slot}: {why:?}", part.name);
                    }
                    order(gc_sim::Command::Cast {
                        regiment: h,
                        ability: slot,
                        target,
                    });
                    continue;
                }
                let stands = (self.world.regiments.iter()).find(|r| {
                    let at = crate::convert::from_fx_vec(r.position);
                    r.owner == part.player
                        && usize::from(r.unit) == unit
                        && at.distance(place(part.from)) < 3.0
                });
                // (Sent to where an enemy's building stands, it storms that.)
                let storms = (self.world.structures().into_iter())
                    .flat_map(gc_sim::Structures::iter)
                    .find(|s| {
                        let at = glam::Vec2::new(s.tile.0 as f32, s.tile.1 as f32);
                        self.world.hostile(part.player, s.owner) && at.distance(to) < 0.5
                    });
                match stands {
                    Some(r) if storms.is_some() => order(gc_sim::Command::AttackStructure {
                        regiment: r.handle,
                        structure: storms.expect("just seen").handle,
                    }),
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

    /// Use a power on what stands at the part's place, evolve it, or have it
    /// build.
    fn stage_act(&mut self, part: &Staged, act: &Act) {
        use gc_sim::{Command, PowerEffect, PowerTarget};
        let place = |[x, z]: [i32; 2]| glam::Vec2::new(x as f32, z as f32);
        let from = place(part.from);
        let regiment = (self.world.regiments.iter())
            .filter(|r| r.owner == part.player)
            .map(|r| {
                (
                    r.handle,
                    crate::convert::from_fx_vec(r.position).distance(from),
                )
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let building = |at: glam::Vec2| {
            (self.world.structures().into_iter())
                .flat_map(gc_sim::Structures::iter)
                .filter(|s| s.owner == part.player)
                .map(|s| {
                    let tile = glam::Vec2::new(s.tile.0 as f32, s.tile.1 as f32);
                    (s.handle, tile.distance(at))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
        };
        let command = match act {
            Act::Power => {
                let power = self.data.powers.iter().position(|p| p.name() == part.name);
                let target = power.map(|k| self.world.powers()[k].effect);
                let target = match target {
                    Some(PowerEffect::Haste { .. }) => match (regiment, building(from)) {
                        (Some(r), b) if b.is_none_or(|b| r.1 < b.1) => {
                            Some(PowerTarget::Regiment(r.0))
                        }
                        (_, b) => b.map(|b| PowerTarget::Structure(b.0)),
                    },
                    Some(PowerEffect::March { .. }) => regiment.map(|r| PowerTarget::Regiment(r.0)),
                    Some(PowerEffect::Shift { .. }) => {
                        let to = part.to.and_then(|to| building(place(to)));
                        regiment.zip(to).map(|(r, to)| PowerTarget::Shift {
                            regiment: r.0,
                            to: to.0,
                        })
                    }
                    Some(PowerEffect::Grant { .. }) => Some(PowerTarget::Caster),
                    Some(PowerEffect::Summon { .. }) => {
                        building(from).map(|b| PowerTarget::Structure(b.0))
                    }
                    Some(_) => Some(PowerTarget::Point(crate::fx_vec(from))),
                    None => None,
                };
                power.zip(target).map(|(k, target)| Command::UsePower {
                    power: k as u8,
                    target,
                })
            }
            Act::Evolve(into) => (self.units.names.iter())
                .position(|n| n == into)
                .zip(regiment)
                .map(|(into, r)| {
                    let into = into as gc_sim::UnitId;
                    if let Err(why) = self.world.can_evolve(part.player, r.0, into) {
                        eprintln!("GC_STAGE: {} can't evolve: {why:?}", part.name);
                    }
                    Command::Evolve {
                        regiment: r.0,
                        into,
                    }
                }),
            Act::Build(what) => (0..self.buildings.len() as gc_sim::BuildingId)
                .find(|&id| self.buildings.name(id) == what)
                .zip(regiment)
                .zip(part.to)
                .map(|((building, r), [x, z])| {
                    if let Err(why) = self.world.can_lay(part.player, building, (x, z), 0) {
                        eprintln!("GC_STAGE: {what} can't go there: {why:?}");
                    }
                    Command::Build {
                        regiment: r.0,
                        building,
                        tile: (x as i16, z as i16),
                        turn: 0,
                    }
                }),
        };
        match command {
            Some(command) => self.human_orders.push(gc_sim::PlayerCommand {
                player: part.player,
                command,
            }),
            None => eprintln!("GC_STAGE: {} can't be done", part.name),
        }
    }

    /// Every place `GC_VIEWS` can look at by name.
    fn places(&self) -> Vec<(String, Vec2)> {
        // (The lands stay where they are, and take a while to find.)
        static LANDS: OnceLock<Vec<(String, Vec2)>> = OnceLock::new();
        let lands = LANDS.get_or_init(|| lands_of(&self.heightmap));
        let world = &self.world;
        let hamlets = world.hamlets().map(|h| match h.kind {
            HamletKind::Bazaar => ("bazaar", h.at),
            _ => ("hamlet", h.at),
        });
        let sites = world.sites().iter().map(|s| {
            let name = match s.setup.kind {
                SiteKind::Waystation => "waystation",
                SiteKind::Caravan => "caravan",
                SiteKind::Scar => "scar",
                SiteKind::Barrow => "barrow",
                SiteKind::Hermit => "hermit",
            };
            (name, s.setup.at)
        });
        let camps = world
            .camps()
            .map(|c| (if c.boss { "boss" } else { "camp" }, c.at));
        hamlets
            .chain(sites)
            .chain(camps)
            .chain(world.shrines().iter().map(|s| ("shrine", s.at)))
            .chain(world.titan().seeps().map(|s| ("seep", s.at)))
            .chain(world.heart().map(|h| ("heart", h.at)))
            .chain(world.holdings().iter().map(|h| {
                let name = match h.kind {
                    HoldingKind::Beacon => "beacon",
                    HoldingKind::Hut { .. } => "hut",
                    HoldingKind::Ground | HoldingKind::Dam { .. } => "holding",
                };
                (name, h.at)
            }))
            .chain(world.gut_fog().banks().iter().map(|b| ("gutfog", b.at)))
            .map(|(name, at)| (name.to_string(), from_fx_vec(at)))
            .chain(lands.iter().cloned())
            .chain(
                self.last_seen_dots()
                    .map(|(at, _)| (LAST_SEEN.to_string(), at)),
            )
            .chain(
                self.standard_dots()
                    .map(|(at, _)| (STANDARD.to_string(), at)),
            )
            .collect()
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
            if let Some(l) = self.siege.look(structure) {
                self.scars.scorch(l.min, l.max, 1.0);
            }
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
        let Some(Views { views, held, from }) = views() else {
            return;
        };
        // (A named place lifts the fog of war: never against other people.)
        if self.online.is_some() && views.iter().any(|v| v.place.is_some()) {
            return;
        }
        if self.stats.frames == 0 && views.iter().any(|v| v.place.is_some()) {
            for (name, at) in self.places() {
                eprintln!("GC_VIEWS: {name} at {:.0},{:.0}", at.x, at.y);
            }
        }
        let frame = self.stats.frames.saturating_sub(*from);
        let changes = self.stats.frames >= *from && frame.is_multiple_of(*held);
        let at = (frame / held) as usize;
        let view_at = |k: usize| {
            let View { numbers, place } = views.get(k)?;
            let mut numbers = *numbers;
            if let Some((name, k)) = place {
                let mut places = self.places().into_iter().filter(|(n, _)| n == name);
                let at = places.nth(*k)?.1;
                [numbers[0], numbers[1]] = at.to_array();
            }
            let lifts = |name: &str| ![LAST_SEEN, STANDARD].contains(&name);
            Some((numbers, place.as_ref().is_some_and(|(n, _)| lifts(n))))
        };
        let Some((mut view, placed)) = view_at(at.min(views.len() - 1)) else {
            return;
        };
        // `GC_VIEW_GLIDE=1`: on the way to the next one, easing in and out.
        if std::env::var("GC_VIEW_GLIDE").is_ok_and(|v| v == "1")
            && let Some((next, _)) = view_at(at + 1)
        {
            let t = (frame % held) as f32 / *held as f32;
            for (v, n) in view.iter_mut().zip(next) {
                *v += (n - *v) * t * t * (3.0 - 2.0 * t);
            }
        }
        self.reveal_all |= placed;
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
            for s in (self.world.structures().into_iter()).flat_map(gc_sim::Structures::iter) {
                let name = self.buildings.name(s.building);
                eprintln!("GC_VIEWS: {name} of {} at {:?}", s.owner, s.tile);
            }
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
        if (rise, ice, low) != (0.0, 0.0, 0.0) && changes {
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
        if men != 0.0 && changes {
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
