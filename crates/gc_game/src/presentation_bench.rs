//! What the picture's CPU half costs in the grand battle, without a window
//! or a GPU (docs/12-performance.md): the recorded `field-8000pt-2v2` is
//! played on, and between ticks the puppets are advanced and the draw lists
//! built as a frame builds them, under a fixed camera. It covers the living
//! and the dead; scenery, buildings and effects are not in it. Run it with
//! `cargo test --release -p gc_game presentation_bench -- --ignored --nocapture`.

use std::path::Path;
use std::time::Instant;

use gc_assets::model::LODS;
use gc_render::{Budgeted, Cull, LookPreset, SoldierInstance, budget_meter};
use glam::{Vec2, Vec3};

use super::*;
use crate::art::Spot;
use crate::block_stance::{block_of, stance_of};
use crate::convert::angle_vec;
use crate::watch::{firm_ground, in_sight};

/// Frames drawn a simulation tick (60 a second to the sim's 20).
const FRAMES_PER_TICK: u32 = 3;
/// The ticks measured: the armies meet and fight through them.
const FROM_TICK: u32 = 600;
const TICKS: u32 = 300;
/// The window's height in pixels.
const HEIGHT: f32 = 1080.0;

/// The camera distances measured: close, middle, the default and pulled back
/// to take in the whole fight.
const DISTANCES: [f32; 4] = [30.0, 60.0, 110.0, 200.0];
/// How near another regiment counts towards the thickest of the fight.
const NEARBY_TILES: f32 = 24.0;

/// What one run measured.
#[derive(Default)]
struct Run {
    millis: Vec<f64>,
    /// The frame that asked the most vertices.
    budget: Budgeted,
}

fn play(distance: f32) -> Run {
    let replay = gc_replay::Replay::load(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../replays/field-8000pt-2v2.gcr"),
    )
    .expect("the grand battle");
    let models = models::load().expect("the model pack");
    let game_data = data::load();
    let units = UnitTable::of(game_data.units.iter(), Some(&models));
    let mut art = Art::new(&models, &buildings::Table::new(&game_data), None);
    let mut world = replay.new_world();
    while world.tick_count() < FROM_TICK {
        world.tick(replay.commands_at(world.tick_count()));
    }
    let size = replay.map_tiles as f32;
    let mut puppets = Puppets::new(replay.regiments as usize, MAX_CORPSES);
    let mut camera = RtsCamera::new(size, thickest(&world));
    camera.set_distance(distance);
    camera.aspect = 16.0 / 9.0;
    let sun = LookPreset::GoldenHour.look().sun_dir();
    let budget_of = budget_meter(&models);
    let mut run = Run::default();
    let dt = 1.0 / 60.0;
    while world.tick_count() < FROM_TICK + TICKS {
        world.tick(replay.commands_at(world.tick_count()));
        for blow in world.blows() {
            puppets.struck(blow);
        }
        for _ in 0..FRAMES_PER_TICK {
            let start = Instant::now();
            let view_proj = camera.view_proj();
            let cull = Cull::measuring(view_proj, sun, size, 0.0, 8.0, true);
            puppets.advance(dt);
            puppets.pair(|a, b| world.hostile(a, b));
            art.begin(
                camera.eye(),
                camera.forward(),
                camera.pixel_scale(HEIGHT),
                cull,
            );
            draw(&mut puppets, &mut art, &units, &world, &cull, dt);
            art.finish();
            run.millis.push(start.elapsed().as_secs_f64() * 1e3);
        }
        drop(puppets.drain_impacts());
        drop(puppets.drain_lodged());
        let budget = budget_of(&art.batches);
        if budget.asked > run.budget.asked {
            run.budget = budget;
        }
    }
    run
}

/// The regiment with the most men around it: where the camera is held.
fn thickest(world: &gc_sim::World) -> Vec2 {
    let regiments: Vec<(Vec2, u32)> = (world.regiments.iter())
        .map(|r| (from_fx_vec(r.position), u32::from(r.models)))
        .collect();
    let near = |at: Vec2| -> u32 {
        (regiments.iter())
            .filter(|(p, _)| p.distance(at) <= NEARBY_TILES)
            .map(|(_, n)| n)
            .sum()
    };
    (regiments.iter())
        .map(|(p, _)| *p)
        .max_by_key(|p| near(*p))
        .expect("a regiment")
}

/// A frame's puppets and draw lists, as `Running::frame` makes them.
fn draw(
    puppets: &mut Puppets,
    art: &mut Art,
    units: &UnitTable,
    world: &gc_sim::World,
    cull: &Cull,
    dt: f32,
) {
    let nav = world.nav();
    for r in world.regiments.iter() {
        let pos = from_fx_vec(r.position);
        let facing = angle_vec(r.facing);
        let stats = &units.stats[r.unit as usize];
        let size = stats.block_size_in(r.formation, r.files, r.models);
        let under = (world.terrain()).under_trees(
            fx_vec(pos),
            gc_fixed::Angle::of_vec(fx_vec(facing)),
            size,
        );
        let block = block_of(&r, stats, pos, facing, under, stance_of(world, &r, stats));
        puppets.faced_about(r.handle, r.abouts);
        puppets.set_bodies(
            r.handle,
            (world.men_off_slot(r.handle)).map(|v| Vec2::new(fx_to_f32(v.x), fx_to_f32(v.y))),
        );
        let Some(model) = units.models.get(r.unit as usize).copied().flatten() else {
            continue;
        };
        let (view, body) = (art.view, art.sizes[model]);
        let extent = puppets.extent(&block);
        puppets.set_watched(r.handle, in_sight(cull, pos, 0.0, extent, body));
        let (clips, buckets) = (&art.clips, &mut art.buckets);
        let time = puppets.time();
        puppets.update_on(
            &block,
            r.owner,
            dt,
            firm_ground(nav, r.owner, pos, extent),
            crate::puppets::Stand::ground,
            |s, motion| {
                let Some(spot) = view.place(body, Vec3::new(s.pos.x, s.lift, s.pos.y)) else {
                    return;
                };
                let look = models::look(s.look);
                let seconds = time * look.rate + s.phase * 4.0;
                let told = motion::Told {
                    now: time,
                    dt,
                    loops: seconds,
                    coarse: !spot.blends(),
                    ..Default::default()
                };
                let Some((pose, layers, flat)) =
                    motion::pose_of(clips, model, &s, &block, &told, motion)
                else {
                    return;
                };
                let man = SoldierInstance {
                    pos: s.pos.to_array(),
                    facing: s.facing.to_array(),
                    frames: pose.rows,
                    flags: models::pose_flags(pose, 0, flat),
                    color: [255, 255, 255, look.tone],
                    lift: s.lift,
                    scale: look.scale,
                    layers,
                    ..Default::default()
                };
                buckets.push(model, spot, man);
            },
        );
    }
    for c in puppets.corpses() {
        let Some(model) = units.models.get(c.unit as usize).copied().flatten() else {
            continue;
        };
        let age = if c.lying { f32::INFINITY } else { c.age };
        let Some((pose, flat)) = art.clips.death(model, age, c.kill, c.look) else {
            continue;
        };
        let at = Vec3::new(c.pos.x, 0.0, c.pos.y);
        let Some(spot) = art.place(model, 1.0, at) else {
            continue;
        };
        let spot = Spot {
            lod: spot.lod + if age >= 0.0 { CORPSE_LOD_BIAS } else { 0 },
            ..spot
        };
        if spot.lod >= LODS {
            continue;
        }
        let look = models::look(c.look);
        let body = SoldierInstance {
            pos: c.pos.to_array(),
            facing: c.facing.to_array(),
            frames: pose.rows,
            flags: models::pose_flags(pose, 0, flat),
            color: [255, 255, 255, look.tone],
            lift: c.lift,
            scale: look.scale,
            layers: if spot.blends() {
                c.from
            } else {
                Default::default()
            },
            ..Default::default()
        };
        (art.buckets).push_dead(model, spot, body);
    }
}

#[test]
#[ignore = "a measuring run, not a check: run it by hand with --release"]
fn presentation_bench() {
    println!("distance  ms a frame: mean   p50   p99  | figures  vertices asked  posed  left out");
    for distance in DISTANCES {
        let mut run = play(distance);
        run.millis.sort_unstable_by(f64::total_cmp);
        let mean = run.millis.iter().sum::<f64>() / run.millis.len() as f64;
        let at = |q: f64| run.millis[((run.millis.len() - 1) as f64 * q) as usize];
        let b = run.budget;
        println!(
            "{distance:>8}  {mean:>16.2} {:>5.2} {:>5.2}  | {:>7} {:>15} {:>6} {:>9}",
            at(0.5),
            at(0.99),
            b.figures,
            b.asked,
            b.posed,
            b.left_out,
        );
    }
}
