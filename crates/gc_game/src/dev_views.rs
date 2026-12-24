//! `GC_VIEWS` (a dev knob, for screenshots): several views of a map from one
//! start of the game, each held for `GC_VIEW_FRAMES` drawn frames (4 unset)
//! with no interface over it. `X,Z,YAW,PITCH,DISTANCE` in tiles and degrees,
//! views apart by `;`. A sixth value raises every river tile's water by that
//! many tiles, a seventh covers the water with ice (0 to 1), an eighth lowers
//! the rivers; left out, the water is the match's own. A
//! ninth other than 0 sets a regiment down at X,Z (in the sandbox).
//!
//! `GC_MOATS="X,Z,X,Z,FULL;..."` digs channels from one place to another, each
//! full of that much water (0 dry to 1), the ground cut away under them.

use std::sync::OnceLock;

use crate::Running;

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
            let held = std::env::var("GC_VIEW_FRAMES")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(4);
            Some((views, held))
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

/// `GC_MOATS`: the ditches, and the water in them.
fn moats() -> Option<(Vec<gc_render::GroundCut>, Vec<gc_render::ChannelWater>)> {
    let text = std::env::var("GC_MOATS").ok()?;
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
        });
        let steps = (x1 - x0).abs().max((z1 - z0).abs()).ceil().max(1.0) as u32;
        water.extend((0..=steps).map(|k| {
            let at = |a: f32, b: f32| (a + (b - a) * k as f32 / steps as f32) as u32;
            gc_render::ChannelWater {
                tile: [at(x0, x1), at(z0, z1)],
                full,
            }
        }));
    }
    Some((cuts, water))
}

impl Running {
    /// Put the camera at this frame's view.
    pub(crate) fn dev_view(&mut self) {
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
        self.camera.set_distance(distance);
        self.camera.focus = glam::Vec2::new(x, z);
        self.camera.focus_height = self
            .heightmap
            .height_at(x, z)
            .max(self.heightmap.water_at(x, z));
        self.camera.yaw = yaw.to_radians();
        self.camera.pitch = pitch.to_radians();
        if self.stats.frames == 0
            && let Some((cuts, water)) = moats()
        {
            self.renderer.set_ground_cuts(&cuts);
            self.renderer.set_channels(&water);
        }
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
