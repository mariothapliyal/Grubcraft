//! The minimap's picture in a match: what of the world goes on it, made
//! again a few times a second (see [`crate::map_picture`]).

use std::time::{Duration, Instant};

use gc_sim::structures::Role;
use gc_ui::draw::MapPicture;
use glam::Vec2;

use crate::convert::{from_fx_vec, fx_vec};
use crate::map_picture::{Fog, Land, MapGround, Mark, Water, compose};
use crate::{Running, color_of, drawn_position};

/// The picture is made again this often at most.
const EVERY: Duration = Duration::from_millis(200);

/// What the HUD keeps for the maps between frames.
#[derive(Default)]
pub(crate) struct MapState {
    /// The match's ground.
    ground: MapGround,
    /// The picture as last made, and when.
    live: Option<(Instant, MapPicture)>,
    /// What has changed on the land, and the ground changes and tick it was
    /// read at.
    land: Land,
    read: Option<u64>,
    /// Kept to save allocating.
    marks: Vec<Mark>,
    rgba: Vec<u8>,
    /// How long the last picture took to make, and the slowest yet.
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
        self.live.as_ref().map_or(&self.ground.still, |(_, p)| p)
    }
}

impl Running {
    /// Make the minimap's picture again if it is due. `parley_open` is the
    /// hamlet whose panel is open.
    pub(crate) fn draw_map(&mut self, parley_open: Option<usize>) {
        let now = Instant::now();
        if (self.hud.map.live.as_ref()).is_some_and(|(t, _)| now.duration_since(*t) < EVERY) {
            return;
        }
        let mut marks = std::mem::take(&mut self.hud.map.marks);
        marks.clear();
        self.map_marks(parley_open, &mut marks);
        self.read_land();
        let tiles = self.heightmap.tiles as usize;
        let fog = (self.fog.grid()).map(|grid| Fog { grid, tiles });
        let state = &mut self.hud.map;
        compose(&state.ground, &state.land, fog, &mut marks, &mut state.rgba);
        state.live = Some((now, MapPicture::new(state.rgba.clone())));
        state.marks = marks;
        let took = now.elapsed();
        state.took = (took, state.took.1.max(took));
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
