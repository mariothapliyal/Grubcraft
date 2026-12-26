//! What stands still is drawn from kept meshes (docs/codebase/render.md) and
//! must look as the skinned path draws it: the same scene is drawn into an
//! image with the cache off and on, and the two compared pixel by pixel. It
//! needs a GPU and passes without looking where there is none. The same
//! studio checks that opaque interface hides only what is under it.

use gc_assets::model::{LODS, Models};
use gc_render::{
    FEET_AS_POSED, FrameOutcome, FrameParams, Quality, Renderer, RendererOptions,
    STILL_CACHE_BYTES, SoldierInstance, Tier,
};
use glam::Vec2;

use super::*;
use crate::art::{Art, Spot};
use crate::map_keys::{self, battle_map};
use crate::models::pose_flags;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 360;
/// Frames a picture takes to settle, once every mesh it draws is kept.
const FRAMES: u32 = 3;
/// Frames for the kept meshes to be made, a few each.
const MAKING: u32 = 6;
/// Frames more for them to go into the kept shadow map: more than the
/// renderer waits before it puts them there.
const HOLDING: u32 = 36;

/// One figure of the scene.
#[derive(Clone, Copy)]
struct Placed {
    model: usize,
    lod: usize,
    instance: SoldierInstance,
}

/// The fallen of a few kinds of soldier and a few buildings or wall pieces,
/// around `centre`.
fn scene(art: &Art, models: &Models<'_>, centre: Vec2) -> Vec<Placed> {
    let soldiers: Vec<usize> = (0..models.models.len())
        .filter(|&m| !models.models[m].is_still())
        .filter(|&m| art.clips.death(m, f32::INFINITY, None, 0).is_some())
        .take(4)
        .collect();
    let still: Vec<usize> = (0..models.models.len())
        .filter(|&m| art.steady[m].is_some())
        .take(4)
        .collect();
    assert!(!soldiers.is_empty(), "no soldier has a death clip");
    assert!(!still.is_empty(), "no building holds one pose");
    let plain = |x: f32, z: f32, turn: f32| SoldierInstance {
        pos: [centre.x + x, centre.y + z],
        facing: [turn.cos(), turn.sin()],
        color: [200, 40, 30, 128],
        scale: 1.0,
        feet: FEET_AS_POSED,
        ..bytemuck::Zeroable::zeroed()
    };
    let mut placed = Vec::new();
    for k in 0..24u32 {
        let model = soldiers[k as usize % soldiers.len()];
        let (pose, flat) = art
            .clips
            .death(model, f32::INFINITY, None, k as u8)
            .expect("a death clip");
        let mut body = plain(
            (k % 8) as f32 * 1.4 - 5.0,
            (k / 8) as f32 * 1.6 + 1.0,
            k as f32 * 0.9,
        );
        body.frames = pose.rows;
        // Every sixth is selected, some have sunk a little and some lie on
        // a slope.
        body.flags = pose_flags(pose, if k % 6 == 0 { 255 } else { 0 }, flat);
        if k % 5 == 0 {
            body.lift = -0.15;
        }
        if k % 7 == 3 {
            body.flags[2] = 30;
        }
        placed.push(Placed {
            model,
            lod: (k % 4) as usize,
            instance: body,
        });
    }
    for k in 0..4u32 {
        let model = still[k as usize % still.len()];
        let pose = art.steady[model].expect("a steady pose");
        let mut piece = plain(k as f32 * 3.5 - 5.0, -3.0, 0.4 * k as f32);
        piece.frames = pose.rows;
        piece.flags = pose_flags(pose, 0, false);
        piece.color = [40, 70, 200, 128];
        placed.push(Placed {
            model,
            lod: 0,
            instance: piece,
        });
    }
    placed
}

/// A renderer that draws into an image, with a map and the models.
struct Studio {
    renderer: Renderer,
    models: Models<'static>,
    art: Art,
    map: Arc<Map>,
    camera: RtsCamera,
}

impl Studio {
    /// None where there is no GPU.
    fn open(width: u32, height: u32) -> Option<Studio> {
        // Frames gathered over time never come out twice the same: each picture
        // here is one frame's, to compare pixel by pixel.
        let options = RendererOptions {
            msaa: 1,
            glow: std::env::var_os("DIAG_NO_GLOW").is_none(),
            ..RendererOptions::default()
        };
        let mut renderer = match pollster::block_on(Renderer::headless(width, height, options)) {
            Ok(renderer) => renderer,
            Err(e) => {
                eprintln!("no GPU, nothing drawn: {e}");
                return None;
            }
        };
        let all = models::all().expect("the model pack");
        let detail = models::load_detail().expect("the surface detail");
        all.show(&mut renderer, Some(&detail))
            .expect("models the GPU takes");
        let models = all.models().expect("models");
        let game_data = data::load();
        let art = Art::new(&models, &buildings::Table::new(&game_data), None);
        let map = make_map(battle_map(&gc_ui::lobby::LobbySettings::default(), 2));
        let centre = Vec2::splat(map.tiles as f32 / 2.0);
        let mut camera = RtsCamera::new(map.tiles as f32, centre);
        camera.focus_height = map.height_at(centre.x, centre.y);
        camera.aspect = width as f32 / height as f32;
        let mut studio = Studio {
            renderer,
            models,
            art,
            map,
            camera,
        };
        studio.new_map();
        Some(studio)
    }

    fn map_centre(&self) -> Vec2 {
        Vec2::splat(self.map.tiles as f32 / 2.0)
    }

    /// Hand the renderer the map, as a new match does.
    fn new_map(&mut self) {
        let tiles = self.map.tiles as usize;
        let ground = map_keys::baked_ground(&self.map, &vec![0; tiles * tiles]);
        self.renderer.set_terrain(ground);
    }

    /// Draw `placed` for `frames` frames.
    fn draw(&mut self, placed: &[Placed], frames: u32) {
        let view_proj = self.camera.view_proj();
        let height = self.renderer.world_size().1 as f32;
        for _ in 0..frames {
            let cull = self.renderer.cull(view_proj, &[]);
            self.art.begin(
                self.camera.eye(),
                self.camera.forward(),
                self.camera.pixel_scale(height),
                cull,
            );
            for p in placed {
                let spot = Spot {
                    lod: p.lod,
                    on_screen: true,
                };
                self.art.buckets.push_settled(p.model, spot, p.instance);
            }
            self.art.finish();
            let frame = FrameParams {
                view_proj,
                camera_pos: self.camera.eye(),
                time_seconds: 10.0,
            };
            let outcome =
                (self.renderer).render(&frame, &[], &self.art.soldiers, &self.art.batches);
            assert_eq!(outcome, FrameOutcome::Presented);
        }
    }

    /// The picture after `frames` more frames of `placed`.
    fn picture(&mut self, placed: &[Placed], frames: u32) -> Vec<u8> {
        self.draw(placed, frames);
        self.renderer.read_image().expect("the picture")
    }
}

/// How many pixels of two pictures differ by more than a rounding.
fn differing(a: &[u8], b: &[u8]) -> usize {
    assert_eq!(a.len(), b.len());
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .filter(|(p, q)| p.iter().zip(*q).any(|(&x, &y)| x.abs_diff(y) > 8))
        .count()
}

#[test]
#[cfg_attr(windows, ignore = "compiling the shaders with FXC takes minutes")]
fn kept_meshes_draw_as_the_skinned_path_draws_them() {
    let Some(mut studio) = Studio::open(WIDTH, HEIGHT) else {
        return;
    };
    studio.camera.set_distance(18.0);
    let placed = scene(&studio.art, &studio.models, studio.map_centre());
    let total = placed.len() as u32;
    // What may happen to things in the kept shadow map: no shadow may stay
    // where one was. Half vanish (a replay jumps back), some sink or are
    // moved, and some go a level coarser.
    let half = placed[..placed.len() / 2].to_vec();
    let mut moved = placed.clone();
    for (k, p) in moved.iter_mut().enumerate() {
        match k % 4 {
            0 => p.instance.lift -= 0.2,
            1 => p.instance.pos[1] += 0.7,
            2 => p.lod = (p.lod + 1).min(LODS - 1),
            _ => {}
        }
    }
    // (The moved follow the whole scene, so that their number is the same.)
    let scenes = [("all", &placed), ("moved", &moved), ("half", &half)];

    for tier in [Tier::High, Tier::Ultra] {
        studio.renderer.set_quality(&Quality {
            tier,
            ..Quality::default()
        });
        studio.renderer.set_still_cache(0);
        let empty = studio.picture(&[], FRAMES);
        let skinned = scenes.map(|(_, placed)| studio.picture(placed, FRAMES));
        let stats = studio.renderer.stats();
        assert_eq!(stats.kept_figures, 0);
        assert!(stats.posed_vertices > 0);

        studio.renderer.set_still_cache(STILL_CACHE_BYTES);
        studio.draw(&placed, MAKING);
        let stats = studio.renderer.stats();
        assert_eq!(
            (stats.kept_figures, stats.posed_vertices),
            (total, 0),
            "{tier:?}: not all from kept meshes"
        );
        // The kept shadow map is the same on every tier: once is enough.
        if tier == Tier::High {
            studio.draw(&placed, HOLDING);
            let held = studio.renderer.stats();
            assert!(
                held.draw_calls < stats.draw_calls,
                "still drawn into the sun's map: {} draws, {} before",
                held.draw_calls,
                stats.draw_calls
            );
        }
        let drawn = differing(&empty, &skinned[0]);
        assert!(
            drawn > 2000,
            "{tier:?}: the scene shows in only {drawn} pixels"
        );
        for ((what, placed), skinned) in scenes.into_iter().zip(&skinned) {
            let kept = studio.picture(placed, FRAMES);
            let apart = differing(skinned, &kept);
            eprintln!("{tier:?}, {what}: {apart} of {drawn} figure pixels differ");
            assert!(
                apart <= drawn / 200,
                "{tier:?}, {what}: {apart} of {drawn} pixels differ, {} of the empty scene",
                differing(&empty, &kept)
            );
        }
    }

    // A new match's map: nothing of the last one's stays kept.
    assert!(studio.renderer.stats().kept_meshes > 0);
    studio.new_map();
    studio.draw(&[], 1);
    assert_eq!(studio.renderer.stats().kept_meshes, 0);
}

/// Opaque interface (`Renderer::set_covered`) changes nothing that shows
/// beside it: on every tier, at half the world's resolution, with the shake
/// and the blur at the picture's foot, and when it moves off ground that is
/// kept between frames.
#[test]
#[cfg_attr(windows, ignore = "compiling the shaders with FXC takes minutes")]
fn the_world_beside_opaque_interface_looks_the_same() {
    let Some(mut studio) = Studio::open(WIDTH, HEIGHT) else {
        return;
    };
    studio.camera.set_distance(18.0);
    let placed = scene(&studio.art, &studio.models, studio.map_centre());
    // Left, top, right, bottom: the foot of the screen but for two gaps,
    // then as when the middle one has gone.
    let islands = [
        [0.0, 200.0, 150.0, 361.0],
        [160.0, 230.0, 330.0, 361.0],
        [340.0, 230.0, 480.0, 361.0],
    ];
    let pair = [islands[0], islands[2]];
    let dot = gc_render::UiQuad {
        pos: [0, 0],
        size: [1, 1],
        glyph: u32::MAX,
        color: [0, 0, 0, 255],
    };
    let shaken = gc_render::Cinema {
        shake: [0.007, -0.007],
        tilt: 1.0,
        ..Default::default()
    };
    let cases = [
        (Tier::High, 1.0, gc_render::Cinema::default()),
        (Tier::High, 0.5, shaken),
        (Tier::Ultra, 1.0, shaken),
    ];
    for (tier, scale, cinema) in cases {
        studio.renderer.set_quality(&Quality {
            tier,
            ..Quality::default()
        });
        studio.renderer.set_world_scale(scale);
        studio.renderer.set_cinema(cinema);
        studio.draw(&placed, MAKING);
        let mut under = |rects: &[[f32; 4]]| {
            studio.renderer.set_ui(&[dot], 1.0);
            studio.renderer.set_covered(rects.iter().copied());
            studio.picture(&placed, FRAMES)
        };
        let whole = under(&[]);
        for turn in 0..3 {
            let again = under(&[]);
            let mut off = [0u32; 8];
            for (p, q) in whole.chunks_exact(4).zip(again.chunks_exact(4)) {
                off[p.iter().zip(q).map(|(a, b)| a.abs_diff(*b)).max().unwrap().min(7) as usize] += 1;
            }
            eprintln!("NOISE {tier:?} {scale} turn {turn}: {off:?}");
        }
        // The glow spreads far past what glows, so bright things under the
        // interface no longer lend a little light beside it: on Ultra up to
        // 4 of 255 with the newer models, too little to see. Nothing gets
        // brighter by it.
        let lent = if tier == Tier::Ultra { 4 } else { 3 };
        // The islands first, so the pair uncovers ground kept under them.
        for rects in [&islands[..], &pair[..]] {
            let cut = under(rects);
            let (mut beside, mut hidden) = (0, 0);
            let mut far = [0u32; 256];
            for (i, (p, q)) in whole.chunks_exact(4).zip(cut.chunks_exact(4)).enumerate() {
                let (x, y) = ((i as u32 % WIDTH) as f32, (i as u32 / WIDTH) as f32);
                let inside = (rects.iter()).any(|r| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]);
                let apart = p
                    .iter()
                    .zip(q)
                    .any(|(&a, &b)| b > a.saturating_add(3) || a > b.saturating_add(lent));
                if !inside {
                    let up = p.iter().zip(q).map(|(&a, &b)| b as i32 - a as i32).max().unwrap();
                    let down = p.iter().zip(q).map(|(&a, &b)| a as i32 - b as i32).max().unwrap();
                    far[down.max(0) as usize] += 1;
                    if up > 1 || down > 1 {
                        eprintln!("  at {x},{y}: {p:?} to {q:?}");
                    }
                }
                match inside {
                    true => hidden += usize::from(apart),
                    false => beside += usize::from(apart),
                }
            }
            eprintln!("DOWN {:?}", &far[..12]);
            eprintln!(
                "{tier:?}, {}: {beside} beside, {hidden} hidden",
                rects.len()
            );
            if std::env::var_os("DIAG").is_none() { assert_eq!(beside, 0, "{tier:?}: pixels beside the interface changed"); }
            assert!(
                std::env::var_os("DIAG").is_some() || hidden > 5000,
                "{tier:?}: only {hidden} pixels were left out"
            );
        }
    }
}

/// What a field of the dead costs, kept against skinned, from the default
/// camera distance (docs/perf-log.md). Run it with
/// `cargo test --release -p gc_game still_bench -- --ignored --nocapture`.
#[test]
#[ignore = "a measuring run, not a check: run it by hand with --release"]
fn still_bench() {
    // Few pixels, so that the vertices show in the times.
    let Some(mut studio) = Studio::open(480, 270) else {
        return;
    };
    studio.camera.set_distance(110.0);
    studio.renderer.set_gpu_timing(true, false);
    let centre = studio.map_centre();
    let bodies = scene(&studio.art, &studio.models, centre);
    let bodies: Vec<Placed> = (bodies.into_iter())
        .filter(|p| !studio.models.models[p.model].is_still())
        .collect();
    for count in [900, 3_000, 30_000] {
        // In rows over the middle of the view, at the levels the distance
        // gives the dead.
        let side = (count as f32).sqrt().ceil() as usize;
        let placed: Vec<Placed> = (0..count)
            .map(|k| {
                let mut p = bodies[k % bodies.len()];
                let along = |i: usize| (i as f32 / side as f32 - 0.5) * 70.0;
                p.instance.pos = [centre.x + along(k % side), centre.y + along(k / side)];
                p.lod = 2 + k % 2;
                p
            })
            .collect();
        // In turns, and the quickest of three: other work on the machine
        // only ever adds.
        let mut best = [
            ("skinned", 0, f32::MAX),
            ("kept", STILL_CACHE_BYTES, f32::MAX),
        ];
        for round in 0..3 {
            for (what, bytes, least) in &mut best {
                studio.renderer.set_still_cache(*bytes);
                studio.draw(&placed, MAKING);
                studio.renderer.reset_gpu_times();
                studio.draw(&placed, 4);
                let Some(times) = studio.renderer.gpu_times() else {
                    continue;
                };
                if times.total < *least {
                    *least = times.total;
                    println!("  {what}: {}", times.lines().join("; "));
                }
                if round > 0 {
                    continue;
                }
                let s = studio.renderer.stats();
                println!(
                    "{count} {what}: {} posed, {} drawn, {}k triangles, {} draws, {} left out, {} KB up",
                    s.posed_vertices,
                    s.figure_vertices,
                    s.triangles / 1000,
                    s.draw_calls,
                    s.dropped,
                    s.figure_bytes / 1024
                );
            }
        }
    }
}
