//! The pictures of maps the lobby and the Host a game card show.
//!
//! A Field Battle map takes about a third of a second to make (320 tiles,
//! optimised), far too long for one frame. So the menu says which map it
//! wants ([`Menu::wanted_map_preview`]), a worker thread makes it and boils
//! it down to the minimap's colours, and the latest answer is handed back to
//! the menu. Answers for maps nobody is looking at any more are dropped.

use std::sync::mpsc;

use gc_platform::logln;
use gc_ui::draw::MapPicture;
use gc_ui::menu::MapPreviewKey;
use gc_ui::{Menu, Network};
use glam::Vec2;

use crate::map_picture::MapGround;
use crate::{MapKey, make_map};

/// One map's picture, as the worker makes it.
struct Made {
    key: MapPreviewKey,
    picture: MapPicture,
    starts: Vec<[f32; 2]>,
}

/// The worker: make each wanted map, newest request first (a request that
/// has been overtaken is skipped). Ends when the game drops its end.
fn work(jobs: mpsc::Receiver<MapPreviewKey>, made: mpsc::Sender<Made>) {
    while let Ok(mut key) = jobs.recv() {
        while let Ok(newer) = jobs.try_recv() {
            key = newer;
        }
        // The last map made is kept, so the match then started on it costs
        // only a copy.
        let map = make_map(MapKey::from(key));
        let starts = match key {
            // (Measured land moves the starts off the plateaus, or puts
            // three or five round a ring.)
            MapPreviewKey::Field { tiles, players, .. } => {
                let side = tiles as f32;
                (gc_match::terrain_view::field_starts(&map, usize::from(players)).iter())
                    .map(|p| (*p / side).to_array())
                    .collect()
            }
            MapPreviewKey::Conquest { .. } => {
                let side = map.tiles as f32;
                map.start_positions()
                    .iter()
                    .map(|p| ((*p + Vec2::splat(0.5)) / side).to_array())
                    .collect()
            }
        };
        let answer = Made {
            key,
            picture: MapGround::new(&map).still,
            starts,
        };
        if made.send(answer).is_err() {
            return;
        }
    }
}

/// Keeps the menu's map picture up to date. Call [`MapPreviews::poll`] each
/// frame the menu runs.
pub struct MapPreviews {
    /// Requests to the worker; `None` if it could not start or has gone.
    jobs: Option<mpsc::Sender<MapPreviewKey>>,
    made: mpsc::Receiver<Made>,
    /// The map last asked for.
    asked: Option<MapPreviewKey>,
}

impl MapPreviews {
    pub fn new() -> MapPreviews {
        let (jobs, requests) = mpsc::channel();
        let (answer, made) = mpsc::channel();
        let started = std::thread::Builder::new()
            .name("map-preview".into())
            .spawn(move || work(requests, answer));
        if let Err(e) = &started {
            logln!("grubcraft: could not start the map preview: {e}");
        }
        MapPreviews {
            jobs: started.is_ok().then_some(jobs),
            made,
            asked: None,
        }
    }

    /// Ask for the map the menu wants now (after its frame), and give it
    /// the newest picture that is still the one it wants.
    pub fn poll<N: Network>(&mut self, menu: &mut Menu<N>) {
        let wanted = menu.wanted_map_preview();
        if wanted != self.asked {
            self.asked = wanted;
            if let (Some(key), Some(jobs)) = (wanted, &self.jobs)
                && jobs.send(key).is_err()
            {
                logln!("grubcraft: the map preview stopped");
                self.jobs = None;
            }
        }
        while let Ok(m) = self.made.try_recv() {
            if Some(m.key) == self.asked {
                menu.set_map_preview(m.key, m.picture, m.starts);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_ui::lobby::DEFAULT_MAP_SEED;
    use gc_ui::{Screen, Ui, UiInput};
    use std::time::{Duration, Instant};

    /// One menu frame, then the previews' poll.
    fn step(menu: &mut Menu, ui: &mut Ui, previews: &mut MapPreviews) {
        ui.begin_frame(UiInput::default(), (1280, 760));
        menu.frame(ui);
        ui.end_frame();
        previews.poll(menu);
    }

    /// Frames until the menu shows the picture of `key`.
    fn wait_for(menu: &mut Menu, ui: &mut Ui, previews: &mut MapPreviews, key: MapPreviewKey) {
        let give_up = Instant::now() + Duration::from_secs(120);
        while menu.shown_map_preview() != Some(key) {
            assert!(Instant::now() < give_up, "no picture for {key:?}");
            std::thread::sleep(Duration::from_millis(5));
            step(menu, ui, previews);
        }
    }

    #[test]
    fn starts_are_inside_the_map() {
        for tiles in [256, 320] {
            let starts = gc_map::plateaus(tiles);
            assert!(
                starts
                    .iter()
                    .all(|&(x, z)| { [x, z].iter().all(|&v| 0 < v && v < tiles as i32) })
            );
        }
    }

    #[test]
    fn the_menu_gets_a_picture_of_the_map_it_wants_and_follows_it() {
        let mut menu = Menu::new(
            gc_ui::LocalNetwork::new(),
            gc_ui::Settings::default(),
            None,
            "test",
        );
        let mut ui = Ui::new();
        let mut previews = MapPreviews::new();
        menu.set_map_seed(DEFAULT_MAP_SEED);
        menu.show(Screen::Play);
        step(&mut menu, &mut ui, &mut previews);
        // The hosted lobby opens on Conquest.
        let first = menu.wanted_map_preview().expect("a picture is wanted");
        let MapPreviewKey::Conquest {
            choice,
            tiles,
            seed,
        } = first
        else {
            panic!("not a Conquest map: {first:?}");
        };
        assert_eq!(seed, DEFAULT_MAP_SEED);
        let conquest = |seed| MapPreviewKey::Conquest {
            choice,
            tiles,
            seed,
        };
        // Not made yet, so not shown.
        assert_eq!(menu.shown_map_preview(), None);
        wait_for(&mut menu, &mut ui, &mut previews, first);
        // The host card moves to another map; its picture arrives too, and
        // the old one is not shown for it.
        menu.set_map_seed(7);
        step(&mut menu, &mut ui, &mut previews);
        assert_eq!(menu.wanted_map_preview(), Some(conquest(7)));
        assert_eq!(menu.shown_map_preview(), None);
        wait_for(&mut menu, &mut ui, &mut previews, conquest(7));
        // Leaving for the main menu wants nothing.
        menu.show(Screen::Main);
        step(&mut menu, &mut ui, &mut previews);
        assert_eq!(menu.wanted_map_preview(), None);
    }
}
