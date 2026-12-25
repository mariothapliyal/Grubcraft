//! The minimap's picture in a match: what of the world goes on it, made
//! again a few times a second (see [`crate::map_picture`]). The frame reads
//! the world; a thread of its own paints the picture.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use gc_sim::PlayerId;
use gc_sim::structures::Role;
use gc_sim::terrain::{Growth, Terrain};
use gc_ui::draw::MapPicture;
use glam::Vec2;

use crate::convert::from_fx_vec;
use crate::fog::{IN_SIGHT, UNEXPLORED};
use crate::map_picture::{BURNT, CLEARED, DRY, FLOODED, Fog, Land, MapGround, Mark, compose};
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
    /// What the viewer knows has changed: on the land, and which nodes are
    /// spent (by their order in the economy).
    land: Land,
    spent: Vec<bool>,
    /// Whose eyes that was seen with, and whether the fog was lifted.
    seen_as: Option<(PlayerId, bool)>,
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

    /// Forget what was seen of the land.
    pub(crate) fn forget_land(&mut self) {
        self.land = Land::default();
        self.spent.clear();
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
        // The fog is first drawn after the HUD (and again after a change of
        // side): until then nothing has been seen, and the next frame asks
        // again.
        let side = self.sandbox.side;
        let waiting = !self.reveal_all && self.world.fog() && self.fog.side() != Some(side);
        if !waiting {
            self.look_at_land();
        }
        let now = Instant::now();
        let early = (self.hud.map.asked).is_some_and(|t| now.duration_since(t) < EVERY);
        if early || self.hud.map.job.is_some() {
            return;
        }
        let mut marks = Vec::new();
        self.map_marks(parley_open, &mut marks);
        self.look_for_fires();
        let tiles = self.heightmap.tiles as usize;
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
        let painter = std::thread::Builder::new().name("map".into());
        let started = painter.spawn(move || {
            // Nobody listens once the match has gone.
            let _ = send.send(paint());
        });
        // Where no thread is to be had, the next picture is asked for as
        // usual.
        state.job = started.is_ok().then_some(receive);
    }

    /// See what has changed on the land in sight: a part of the map a
    /// frame, all of it in about a second.
    fn look_at_land(&mut self) {
        let terrain = self.world.terrain();
        let map = &mut self.hud.map;
        let seen_as = (self.sandbox.side, self.reveal_all);
        if map.seen_as != Some(seen_as) {
            map.forget_land();
            map.seen_as = Some(seen_as);
        }
        let land = &mut map.land;
        land.frozen = terrain.frozen();
        let as_made = terrain.changes() == 0
            && !terrain.river_up()
            && terrain.water_line() == i32::from(terrain.water_level());
        if as_made && land.untouched() {
            return;
        }
        let tiles = self.heightmap.tiles as usize;
        let (fog, scars) = (self.fog.grid(), &self.scars);
        land.look(
            tiles,
            |tile| fog.is_none_or(|grid| grid.get(tile) == Some(&IN_SIGHT)),
            |x, y, was| {
                water_now(terrain, x, y).unwrap_or(was & (FLOODED | DRY))
                    | if terrain.growth(x, y) == Growth::Open {
                        CLEARED
                    } else {
                        0
                    }
                    | if scars.burnt(x, y) { BURNT } else { 0 }
            },
        );
    }

    /// The fires in sight.
    fn look_for_fires(&mut self) {
        let n = self.heightmap.tiles as i32;
        let burning = &mut self.hud.map.land.burning;
        burning.clear();
        burning.extend(
            (self.world.fires().iter())
                .filter(|b| (0..n).contains(&b.x) && (0..n).contains(&b.y))
                .filter(|b| self.fog.sees_tile((b.x, b.y)))
                .map(|b| (b.y * n + b.x) as usize),
        );
        burning.sort_unstable();
    }

    /// Everything that stands on the minimap, as the viewer's side knows it.
    fn map_marks(&mut self, parley_open: Option<usize>, marks: &mut Vec<Mark>) {
        let side = self.sandbox.side;
        if let Some(economy) = self.world.economy() {
            let spent = &mut self.hud.map.spent;
            spent.resize(economy.nodes().count(), false);
            marks.extend(economy.nodes().zip(spent).map(|(n, spent)| {
                let at = from_fx_vec(n.at);
                if self.reveal_all || self.fog.sees_at(at) {
                    *spent = n.left == 0;
                }
                Mark::Node {
                    at,
                    marrow: n.resource == gc_sim::Resource::Marrow,
                    spent: *spent,
                }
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
        let sites = self.site_dots().into_iter().chain(self.titan_dots());
        let sites = sites.chain(self.standard_dots()).chain(self.plea_dot());
        marks.extend(sites.map(|(at, colour)| Mark::Site { at, colour }));
        marks.extend(
            self.shrine_dots()
                .map(|(at, colour)| Mark::Shrine { at, colour }),
        );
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
        marks.extend((self.last_seen_dots()).map(|(at, colour)| Mark::LastSeen { at, colour }));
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

/// Whether the tile at `(x, y)` has changed between land and water
/// ([`FLOODED`], [`DRY`] or neither); `None` while the water is ice, which
/// hides it.
fn water_now(terrain: &Terrain, x: i32, y: i32) -> Option<u8> {
    let p = gc_fixed::FxVec2::from_ints(x, y);
    // (A finished bridge keeps the feet dry and changes no water.)
    if terrain.on_deck(p) {
        return Some(0);
    }
    if terrain.frozen() {
        return None;
    }
    let as_made = terrain.height(p) < i32::from(terrain.tile_level(x, y));
    Some(match (as_made, terrain.wet(p)) {
        (false, true) => FLOODED,
        (true, false) => DRY,
        _ => 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conquest;
    use gc_ai::Faction;

    /// A Conquest map with rivers and woods, as its match begins: nothing
    /// has changed on it, and every tile the picture draws as woods grows.
    #[test]
    fn a_new_match_has_the_land_the_map_made() {
        let real = crate::headless::Real::load();
        let map = conquest::make_map(9, 320, 5);
        let factions = [Faction::EmberClans, Faction::Brood];
        let game = crate::headless::Headless::new(&real, map, &factions, 5);
        let (game, plan) = game.planned(true);
        let world = game.world(&plan);
        let terrain = world.terrain();
        let n = game.map.tiles as i32;
        let wet = (0..n * n)
            .filter(|i| {
                let (x, y) = (i % n, i / n);
                assert_eq!(water_now(terrain, x, y), Some(0), "at {x} {y}");
                let cover = gc_sim::Cover::from_u8(game.map.cover[*i as usize]);
                let grows = terrain.growth(x, y) != Growth::Open;
                assert!(cover != gc_sim::Cover::Wood || grows, "at {x} {y}");
                terrain.wet(gc_fixed::FxVec2::from_ints(x, y))
            })
            .count();
        assert!(wet > 500, "{wet} tiles of water");
    }
}
