//! How fast frames come, and what the picture gives up to hold the rate.

use std::time::{Duration, Instant};

use gc_platform::logln;

use crate::convert::mb;
use crate::{Running, SPEEDS, dev_views, resolution};

impl Running {
    /// The frames a second the game draws at: `(rate, held)`, where `held`
    /// says V-sync on a screen no faster than Settings' frame cap already
    /// holds the frames to the screen's rate. The rate is 0 when neither a
    /// cap nor V-sync limits it.
    fn frame_rate(&self) -> (u32, bool) {
        let settings = self.menu.settings();
        let cap = u32::from(settings.frame_cap);
        let refresh = self.refresh.map_or(0, |(_, hz)| hz);
        if settings.vsync && refresh > 0 && (cap == 0 || refresh <= cap + 1) {
            (refresh, true)
        } else {
            (cap, false)
        }
    }

    /// When the frame after one starting `now` may start, under Settings'
    /// frame cap (30, 60 or 120 a second, or none): a frame drawn faster than
    /// the cap only heats the GPU. `None` when uncapped, or when V-sync
    /// already holds the frames (see `frame_rate`). Each frame is due a whole
    /// period after the last was, so oversleeping does not drift the rate
    /// down; a frame later than that starts the count again from now.
    pub(super) fn next_frame_due(&self, now: Instant) -> Option<Instant> {
        let (cap, held) = self.frame_rate();
        // (A film's clock runs ahead of the wall's: it would wait for it.)
        if cap == 0 || held || self.opts_gpu_times || dev_views::filming() {
            return None;
        }
        let period = Duration::from_secs(1) / cap;
        Some(match self.frame_due {
            Some(due) if now < due + period => due + period,
            _ => now + period,
        })
    }

    /// The time each frame has to be drawn in, in milliseconds (a 60th of
    /// a second where nothing limits the rate).
    fn frame_budget_ms(&self) -> f32 {
        let (rate, _) = self.frame_rate();
        1000.0 / if rate == 0 { 60.0 } else { rate as f32 }
    }

    /// The Graphics preset this run draws at: the saved one, or `--quality`.
    pub(super) fn preset(&self) -> gc_ui::settings::GraphicsPreset {
        self.quality_override
            .unwrap_or(self.menu.settings().graphics)
    }

    /// What to draw of it now: the preset's share less what the governor has
    /// shed, and Clarity.
    pub(super) fn quality(&self) -> gc_render::Quality {
        gc_render::Quality {
            clarity: self.menu.settings().clarity,
            ..resolution::drawn(self.preset(), self.governor.level())
        }
    }

    /// Every half second, set the world's resolution (Balanced and Battery) or
    /// what is shed from the GPU's time for the frames since (see
    /// `resolution`), unless `--world-scale` or `--gpu-times` fixed it. The GPU
    /// is timed only while something reads the times: this, the dev overlay or
    /// `--gpu-times`.
    pub(super) fn choose_resolution(&mut self) {
        let preset = self.preset();
        let aim = resolution::aim(preset);
        let shown = self.overlay || self.opts_gpu_times;
        let auto = self.auto_resolution.is_some() && aim.is_some();
        let govern = self.auto_resolution.is_some()
            && !self.no_governor
            && resolution::ladder_len(preset) > 0;
        self.renderer.set_gpu_timing(shown || auto || govern, shown);
        if self.governed_preset != Some(preset) {
            self.governed_preset = Some(preset);
            self.governor.start_over();
        }
        let budget = self.frame_budget_ms();
        let Some(auto_resolution) = &mut self.auto_resolution else {
            return;
        };
        if aim.is_none() {
            // High and Ultra: full resolution, at once; the governor sheds
            // looks instead, once a window of frames has been timed.
            let scale = auto_resolution.update(0.0, 0.0, None);
            self.renderer.set_world_scale(scale);
            if govern && preset == gc_ui::settings::GraphicsPreset::Ultra {
                self.renderer.make_ready_for(gc_render::Tier::High);
            }
            if govern
                && self.renderer.gpu_frames() >= resolution::WINDOW_FRAMES
                && let Some(times) = self.renderer.gpu_times()
            {
                let before = self.governor.level();
                let level = self.governor.update(times.total, budget, preset);
                if level != before {
                    logln!(
                        "grubcraft: {} of the looks eased off ({} before): the GPU takes {:.1} ms a frame, and has {budget:.1}",
                        level,
                        before,
                        times.total
                    );
                }
                self.renderer.reset_gpu_times();
            }
            return;
        }
        if self.renderer.gpu_frames() < resolution::WINDOW_FRAMES {
            return;
        }
        let Some(times) = self.renderer.gpu_times() else {
            return;
        };
        let scale = auto_resolution.update(times.total, budget, aim);
        self.renderer.set_world_scale(scale);
        self.renderer.reset_gpu_times();
    }

    /// Tell the Settings screen whether Ultra is offered and what the
    /// governor has switched off, when either has changed.
    pub(super) fn tell_graphics_status(&mut self) {
        let preset = self.preset();
        let level = self.governor.level();
        let stays = self.governor.stays_off(preset);
        let key = (preset, level, self.caps.offers_ultra(), stays);
        if self.graphics_told == Some(key) {
            return;
        }
        self.graphics_told = Some(key);
        self.menu
            .set_graphics_status(gc_ui::settings::GraphicsStatus {
                ultra_offered: key.2,
                held: self
                    .governor
                    .held(preset)
                    .map(|h| resolution::held_line(preset, h, stays)),
            });
    }

    /// `--gpu-times`: each pass's average GPU time, at exit.
    pub(super) fn print_gpu_times(&self) {
        let info = self.renderer.adapter_info();
        match self.renderer.gpu_times() {
            Some(t) => {
                let rs = self.renderer.stats();
                let (width, height) = self.renderer.world_size();
                println!(
                    "gpu times on {} via {:?}, world {}x{}: {} draw calls, {} soldiers, {} scenery, {}k triangles",
                    info.name,
                    info.backend,
                    width,
                    height,
                    rs.draw_calls,
                    rs.soldiers_drawn,
                    rs.scenery_drawn,
                    rs.triangles / 1000
                );
                for line in t.lines() {
                    println!("{line}");
                }
                println!(
                    "figures, last frame: {} vertices posed, {} drawn, {} KB of instance data; \
                     {} drawn from {} kept meshes ({} KB)",
                    rs.posed_vertices,
                    rs.figure_vertices,
                    rs.figure_bytes / 1024,
                    rs.kept_figures,
                    rs.kept_meshes,
                    rs.kept_bytes / 1024
                );
            }
            None => println!("gpu times: this GPU cannot time passes"),
        }
        self.stats.clock.print();
    }

    pub(super) fn print_hidden_window_check(&self) {
        let Some(check) = &self.hidden_check else {
            return;
        };
        self.renderer.wait_idle();
        let after = gc_platform::memory::process_memory().current;
        let figure =
            |bytes: Option<u64>| bytes.map_or("?".into(), |b| format!("{:.1}", mb(b as usize)));
        println!(
            "hidden window: {} frames in {:.1} s, process {} MB before, {} MB halfway, {} MB after",
            self.stats.frames - check.from,
            check.since.elapsed().as_secs_f32(),
            figure(check.before),
            figure(check.halfway),
            figure(after)
        );
    }

    /// How fast the match runs against the clock on the wall.
    pub(super) fn pace(&self) -> f32 {
        SPEEDS[self.speed] * self.film_pace()
    }
}
