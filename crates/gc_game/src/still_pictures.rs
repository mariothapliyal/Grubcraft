//! What stands still is drawn from kept meshes (docs/codebase/render.md) and
//! must look as the skinned path draws it: the same scene is drawn into an
//! image with the cache off and on, and the two compared pixel by pixel. It
//! needs a GPU and passes without looking where there is none.

use gc_assets::model::Models;
use gc_render::{
    BakedTerrain, FEET_AS_POSED, FrameOutcome, FrameParams, Quality, Renderer, RendererOptions,
    STILL_CACHE_BYTES, SoldierInstance, Tier,
};
use glam::Vec2;

use super::*;
use crate::art::{Art, Spot};
use crate::map_keys::{self, battle_map};
use crate::models::pose_flags;

const WIDTH: u32 = 640;
const HEIGHT: u32 = 480;
/// Frames a picture of the skinned path takes to settle.
const FRAMES: u32 = 3;
/// Frames for the kept meshes to be made and then to go into the kept shadow
/// map: more than the renderer waits before it puts them there.
const KEPT_FRAMES: u32 = 40;

/// One figure of the scene.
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

/// Draw `placed` for `frames` frames and read the picture back.
fn picture(
    renderer: &mut Renderer,
    art: &mut Art,
    camera: &RtsCamera,
    placed: &[Placed],
    frames: u32,
) -> Vec<u8> {
    let view_proj = camera.view_proj();
    for _ in 0..frames {
        let cull = renderer.cull(view_proj);
        art.begin(
            camera.eye(),
            camera.forward(),
            camera.pixel_scale(HEIGHT as f32),
            cull,
        );
        for p in placed {
            let spot = Spot {
                lod: p.lod,
                on_screen: true,
            };
            art.buckets.push_settled(p.model, spot, p.instance);
        }
        art.finish();
        let frame = FrameParams {
            view_proj,
            camera_pos: camera.eye(),
            time_seconds: 10.0,
        };
        let outcome = renderer.render(&frame, &[], &art.soldiers, &art.batches);
        assert_eq!(outcome, FrameOutcome::Presented);
    }
    renderer.read_image().expect("the picture")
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
    let options = RendererOptions::default();
    let mut renderer = match pollster::block_on(Renderer::headless(WIDTH, HEIGHT, options)) {
        Ok(renderer) => renderer,
        Err(e) => {
            eprintln!("no GPU, pictures not compared: {e}");
            return;
        }
    };
    let models = models::load().expect("the model pack");
    renderer.set_models(&models, None).expect("models");
    let game_data = data::load();
    let mut art = Art::new(&models, &buildings::Table::new(&game_data), None);
    let map = make_map(battle_map(&gc_ui::lobby::LobbySettings::default(), 2));
    let tiles = map.tiles as usize;
    let ground = || -> BakedTerrain { map_keys::baked_ground(&map, &vec![0; tiles * tiles]) };
    renderer.set_terrain(ground());
    let centre = Vec2::splat(map.tiles as f32 / 2.0);
    let mut camera = RtsCamera::new(map.tiles as f32, centre);
    camera.focus_height = map.height_at(centre.x, centre.y);
    camera.set_distance(18.0);
    camera.aspect = WIDTH as f32 / HEIGHT as f32;
    let placed = scene(&art, &models, centre);
    let total = placed.len() as u32;

    // Fewer of them, as when a replay jumps back: no shadow may stay.
    let half = &placed[..placed.len() / 2];

    for tier in [Tier::Standard, Tier::High] {
        renderer.set_quality(&Quality {
            tier,
            ..Quality::default()
        });
        renderer.set_still_cache(0);
        let mut draw = |renderer: &mut Renderer, placed: &[Placed], frames| {
            picture(renderer, &mut art, &camera, placed, frames)
        };
        let empty = draw(&mut renderer, &[], FRAMES);
        let skinned = draw(&mut renderer, &placed, FRAMES);
        let stats = renderer.stats();
        assert_eq!(stats.kept_figures, 0);
        assert!(stats.posed_vertices > 0);
        let skinned_half = draw(&mut renderer, half, FRAMES);
        renderer.set_still_cache(STILL_CACHE_BYTES);
        let kept = draw(&mut renderer, &placed, KEPT_FRAMES);
        let stats = renderer.stats();
        assert_eq!(
            stats.kept_figures, total,
            "{tier:?}: not all from kept meshes"
        );
        assert_eq!(
            stats.posed_vertices, 0,
            "{tier:?}: still posing what is kept"
        );
        let kept_half = draw(&mut renderer, half, FRAMES);
        assert_eq!(renderer.stats().kept_figures, half.len() as u32);

        let drawn = differing(&empty, &skinned);
        assert!(
            drawn > 2000,
            "{tier:?}: the scene shows in only {drawn} pixels"
        );
        for (what, skinned, kept) in [
            ("all", &skinned, &kept),
            ("half", &skinned_half, &kept_half),
        ] {
            let apart = differing(skinned, kept);
            eprintln!(
                "{tier:?}, {what}: {apart} of {drawn} figure pixels differ between the paths"
            );
            assert!(
                apart <= drawn / 200,
                "{tier:?}, {what}: {apart} pixels differ"
            );
        }
    }

    // A new match's map: nothing of the last one's stays kept.
    assert!(renderer.stats().kept_meshes > 0);
    renderer.set_terrain(ground());
    picture(&mut renderer, &mut art, &camera, &[], 1);
    assert_eq!(renderer.stats().kept_meshes, 0);
}
