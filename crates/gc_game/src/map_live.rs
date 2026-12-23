//! The minimap's picture in a match: what of the world goes on it, made
//! again a few times a second (see [`crate::map_picture`]). The frame reads
//! the world; a thread of its own paints the picture.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use gc_sim::structures::Role;
use gc_ui::draw::MapPicture;
use glam::Vec2;

use crate::convert::{from_fx_vec, fx_vec};
use crate::fog::UNEXPLORED;
use crate::map_picture::{Fog, Land, MapGround, Mark, Water, compose};
use crate::{Running, color_of, drawn_position};

/// The picture is made again this often at most.
const EVERY: Duration = Duration::from_millis(200);

/// What the HUD keeps for the maps between frames.
#[derive(Default)]
pub(crate) struct MapState {
    /// The match's ground.
    ground: MapGround,
    /// The picture as last painted.
    live: Option<MapPicture>,
    /// When a picture was last asked for.
    asked: Option<Instant>,
    /// The picture being painted, and how long that took.
    job: Option<Receiver<(Vec<u8>, Duration)>>,
    /// What has changed on the land, and the ground changes and tick it was
    /// read at.
    land: Land,
    read: Option<u64>,
    /// How long the last picture took to paint, and the slowest yet.
    pub(crate) took: (Duration, Duration),
}

impl MapState {
    /// A new match on `ground`.
    pub(crate) fn set_ground(&mut self, ground: MapGround) {
        *self = MapState {
            ground,
            ..MapState::default()
        };
    }

    /// The picture to draw now.
    pub(crate) fn shown(&self) -> &MapPicture {
        self.live.as_ref().unwrap_or(&self.ground.still)
    }

    /// Show a painted picture.
    fn painted(&mut self, rgba: Vec<u8>, took: Duration) {
        self.live = Some(MapPicture::new(rgba));
        self.took = (took, self.took.1.max(took));
    }

    /// Take the thread's picture if it has finished.
    fn collect(&mut self) {
        match self.job.as_ref().map(Receiver::try_recv) {
            Some(Ok((rgba, took))) => {
                self.job = None;
                self.painted(rgba, took);
            }
            Some(Err(TryRecvError::Disconnected)) => self.job = None,
            Some(Err(TryRecvError::Empty)) | None => {}
        }
    }
}

impl Running {
    /// Make the minimap's picture again if it is due. `parley_open` is the
    /// hamlet whose panel is open.
    pub(crate) fn draw_map(&mut self, parley_open: Option<usize>) {
        self.hud.map.collect();
        let now = Instant::now();
        let early = (self.hud.map.asked).is_some_and(|t| now.duration_since(t) < EVERY);
        if early || self.hud.map.job.is_some() {
            return;
        }
        let mut marks = Vec::new();
        self.map_marks(parley_open, &mut marks);
        self.read_land();
        let tiles = self.heightmap.tiles as usize;
        // The fog is first drawn after the HUD (and again after a change of
        // side): until then nothing has been seen, and the next frame asks
        // again.
        let side = self.sandbox.side;
        let waiting = !self.reveal_all && self.world.fog() && self.fog.side() != Some(side);
        let grid = if waiting {
            Some(vec![UNEXPLORED; tiles * tiles])
        } else {
            self.fog.grid().map(<[u8]>::to_vec)
        };
        let state = &mut self.hud.map;
        state.asked = (!waiting).then_some(now);
        let ground = state.ground.clone();
        let land = state.land.clone();
        let edged = self.menu.settings().high_contrast_banners;
        let mut paint = move || {
            let began = Instant::now();
            let fog = (grid.as_deref()).map(|grid| Fog { grid, tiles });
            let mut rgba = Vec::new();
            compose(&ground, &land, fog, &mut marks, edged, &mut rgba);
            (rgba, began.elapsed())
        };
        // The first is painted at once: the ground's still picture has no
        // fog on it.
        if state.live.is_none() {
            let (rgba, took) = paint();
            state.painted(rgba, took);
            return;
        }
        let (send, receive) = channel();
        state.job = Some(receive);
        std::thread::spawn(move || {
            // Nobody listens once the match has gone.
            let _ = send.send(paint());
        });
    }

    /// What has changed on the land since the match began.
    fn read_land(&mut self) {
        let tiles = self.heightmap.tiles;
        let n = tiles as i32;
        let terrain = self.world.terrain();
        let land = &mut self.hud.map.land;
        let frozen = terrain.frozen();
        land.water = (terrain.river_up() || terrain.low() > 0 || frozen).then(|| {
            Land::water_from(tiles, |p| {
                if frozen {
                    Water::Ice
                } else if terrain.wet(fx_vec(p)) {
                    Water::Wet
                } else {
                    Water::Dry
                }
            })
        });
        // Woods cleared: read again only when the ground has changed.
        let changes = terrain.changes();
        if changes != 0 && self.hud.map.read != Some(changes) {
            self.hud.map.read = Some(changes);
            land.cleared = Some(
                (0..n * n)
                    .map(|i| terrain.growth(i % n, i / n) == gc_sim::terrain::Growth::Open)
                    .collect(),
            );
        }
        land.scorch = self.scars.burnt(tiles as usize);
        // A fire shows where it is seen.
        land.burning.clear();
        for b in self.world.fires() {
            if (0..n).contains(&b.x) && (0..n).contains(&b.y) && self.fog.sees_tile((b.x, b.y)) {
                land.burning.push((b.y * n + b.x) as usize);
            }
        }
        land.burning.sort_unstable();
    }

    /// Everything that stands on the minimap, as the viewer's side knows it.
    fn map_marks(&mut self, parley_open: Option<usize>, marks: &mut Vec<Mark>) {
        let side = self.sandbox.side;
        if let Some(economy) = self.world.economy() {
            marks.extend(economy.nodes().map(|n| Mark::Node {
                at: from_fx_vec(n.at),
                marrow: n.resource == gc_sim::Resource::Marrow,
                spent: n.left == 0,
            }));
        }
        marks.extend(self.camp_memory.views().iter().filter_map(|c| {
            let mood = crate::camp_marks::mood_of(c.mood)?;
            Some(Mark::Camp {
                at: from_fx_vec(c.at),
                awake: mood == gc_ui::conquest::CampMood::Awake,
                boss: c.boss,
            })
        }));
        // The hamlets as last seen, by how they count you.
        for (k, m) in self.hamlet_memory.marks().iter().enumerate() {
            marks.push(Mark::Hamlet {
                at: from_fx_vec(m.view.at),
                colour: m.color(),
                sacked: m.view.sack.is_some(),
                open: parley_open == Some(k),
            });
        }
        // The frontier sites found, and the Titan's seeps.
        let mut sites = self.site_dots();
        let shrines = self.world.shrines().len();
        let mut titan = self.titan_dots();
        let shrine_dots = titan.split_off(titan.len().saturating_sub(shrines));
        sites.extend(titan);
        marks.extend((sites.into_iter()).map(|(at, colour)| Mark::Site { at, colour }));
        marks.extend((shrine_dots.into_iter()).map(|(at, colour)| Mark::Shrine { at, colour }));
        for h in self.world.holdings() {
            marks.push(Mark::Site {
                at: from_fx_vec(h.at),
                colour: h
                    .holder
                    .map_or(crate::siege_ui::NEUTRAL, |p| color_of(&self.parties, p)),
            });
        }
        if let Some(structures) = self.world.structures() {
            let shown = crate::buildings::shown_to(&self.buildings, side, self.reveal_all);
            marks.extend(
                structures
                    .iter()
                    .filter(|s| shown(s))
                    .map(|s| Mark::Building {
                        at: Vec2::new(s.tile.0 as f32, s.tile.1 as f32),
                        size: Vec2::new(f32::from(s.width), f32::from(s.depth)),
                        colour: color_of(&self.parties, s.owner),
                        main: self.buildings.stats[usize::from(s.building)].role == Role::Main,
                        bridge: self.buildings.is_bridge(s.building),
                        dam: self.buildings.is_dam(s.building),
                        selected: self.selected.structures().contains(&s.handle),
                    }),
            );
        }
        if let Some(heart) = self.world.heart() {
            marks.push(Mark::Heart {
                at: from_fx_vec(heart.at),
                colour: crate::buildings::heart_color(&heart, &self.parties),
            });
        }
        let picked = self.selected.regiments();
        for r in self.world.regiments.iter() {
            if !(r.owner == side || self.reveal_all || self.world.sees(side, r.handle)) {
                continue;
            }
            let at = drawn_position(&self.prev_positions, self.alpha, &r);
            let colour = color_of(&self.parties, r.owner);
            let own = r.owner == side;
            let selected = picked.contains(&r.handle);
            marks.push(if self.world.hero_of(r.handle).is_some() {
                Mark::Hero {
                    at,
                    colour,
                    own,
                    selected,
                }
            } else {
                Mark::Regiment {
                    at,
                    colour,
                    own,
                    selected,
                }
            });
        }
    }
}
