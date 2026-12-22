//! Which map a match is played on, making it and handing its ground to the
//! renderer, and the looks a lobby's settings stand for.

use std::sync::Arc;

use gc_map::{FieldMap, Map};
use gc_match::terrain_view;
use gc_platform::tagged_alloc;
use gc_platform::tagged_alloc::Tag;
use gc_render::{BoxInstance, Renderer, Terrain};
use gc_sim::UnitId;
use gc_sim::scenario::Drill;
use gc_ui::menu::MapPreviewKey;

use crate::convert::mb;
use crate::{BLOCKED_COLOR, BLOCKED_LIFT, BLOCKED_MARK, HUMAN, conquest, ground_look};

/// A map the lobby can play on: a Field Battle map made from its choice,
/// size and seed, or a Conquest map made from its choice, size and seed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MapKey {
    Field(FieldMap),
    /// An index into `gc_ui::lobby::SIEGE_MAPS` (the Conquest maps, then the Siege story maps), and the size and seed
    /// a Wilds map is made at (`gc_ui::lobby::MapSize::conquest_tiles`,
    /// `gc_ui::lobby::conquest_map_seed`; a shipped map ignores both).
    Conquest {
        choice: usize,
        tiles: u32,
        seed: u64,
    },
}

impl MapKey {
    /// What its trees are seeded with. A Conquest map's are the same in
    /// every match on it, and on every machine; a Field Battle map's follow
    /// its seed.
    pub(crate) fn trees(self) -> u64 {
        match self {
            MapKey::Field(k) => k.seed,
            MapKey::Conquest { choice, seed, .. } => seed ^ choice as u64,
        }
    }

    pub(crate) fn make(self) -> Map {
        match self {
            MapKey::Field(key) => key.make(),
            MapKey::Conquest {
                choice,
                tiles,
                seed,
            } => {
                let (map, note) = conquest::make_map_noted(choice, tiles, seed);
                if let Some(note) = note {
                    eprintln!("{note}");
                }
                map
            }
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            MapKey::Field(key) => gc_map::FIELD_MAPS.get(key.choice),
            MapKey::Conquest { choice, .. } => gc_ui::lobby::SIEGE_MAPS.get(choice),
        }
        .copied()
        .unwrap_or("?")
    }
}

impl From<MapPreviewKey> for MapKey {
    fn from(key: MapPreviewKey) -> MapKey {
        match key {
            MapPreviewKey::Field {
                choice,
                tiles,
                seed,
                players,
            } => MapKey::Field(FieldMap::new(choice, tiles, seed, usize::from(players))),
            MapPreviewKey::Conquest {
                choice,
                tiles,
                seed,
            } => MapKey::Conquest {
                choice,
                tiles,
                seed,
            },
        }
    }
}

/// The renderer's tier of look for a Graphics preset.
pub(crate) fn tier_of(preset: gc_ui::settings::GraphicsPreset) -> gc_render::Tier {
    use gc_ui::settings::GraphicsPreset;
    match preset {
        GraphicsPreset::Battery | GraphicsPreset::Balanced => gc_render::Tier::Standard,
        GraphicsPreset::High => gc_render::Tier::High,
        GraphicsPreset::Ultra => gc_render::Tier::Ultra,
    }
}

/// The prepared look a lobby's time of day stands for.
pub(crate) fn preset_of(time_of_day: gc_ui::lobby::TimeOfDay) -> gc_render::LookPreset {
    use gc_ui::lobby::TimeOfDay;
    match time_of_day {
        TimeOfDay::GoldenHour => gc_render::LookPreset::GoldenHour,
        TimeOfDay::Noon => gc_render::LookPreset::Noon,
        TimeOfDay::Dusk => gc_render::LookPreset::Dusk,
        TimeOfDay::Overcast => gc_render::LookPreset::Overcast,
        TimeOfDay::Night => gc_render::LookPreset::Night,
    }
}

/// The map a lobby match of `players` is played on.
pub(crate) fn battle_map(settings: &gc_ui::lobby::LobbySettings, players: usize) -> MapKey {
    gc_ui::menu::preview_key(settings, players).into()
}

/// The last lobby map made, so the lobby's preview, the host's
/// fingerprint and the match itself make it once between them.
static LAST_MAP: std::sync::Mutex<Option<(MapKey, Arc<Map>)>> = std::sync::Mutex::new(None);

/// Make the lobby map `key`, or share it if it was the last made.
/// The lock is held while a map is made, so a second ask for the same map
/// (the match starting while its picture is being made) waits for it
/// instead of making it again.
pub(crate) fn make_map(key: MapKey) -> Arc<Map> {
    let mut last = LAST_MAP
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((k, map)) = &*last
        && *k == key
    {
        return Arc::clone(map);
    }
    let map = Arc::new(tagged_alloc::scope(Tag::Map, || key.make()));
    *last = Some((key, Arc::clone(&map)));
    map
}

/// The fingerprint of a lobby battle's map, which the host sends to every
/// player when a network match starts ([`gc_net::Identity::map_hash`]).
pub(crate) fn battle_map_hash(settings: &gc_ui::lobby::LobbySettings, players: usize) -> u64 {
    make_map(battle_map(settings, players)).hash()
}

/// The scripted opponents of the sandbox.
pub(crate) fn make_drill(seed: u64, map_tiles: u32) -> Drill {
    let mut drill = Drill::new(seed);
    drill.map_tiles = map_tiles as i32;
    drill.skip_player = Some(HUMAN);
    // The last unit type is the archers: every army's back two rows.
    drill.unit_of = |player, k, types| {
        if types > 1 && k >= 40 {
            (types - 1) as UnitId
        } else {
            (player as usize % (types - 1).max(1)) as UnitId
        }
    };
    drill
}

pub(crate) fn print_memory(renderer: &Renderer) {
    let mem = gc_platform::memory::process_memory();
    eprintln!("memory by subsystem (heap, MB):");
    for tag in Tag::ALL {
        eprintln!(
            "  {:<8} {:>8.2}",
            tag.name(),
            mb(tagged_alloc::live_bytes(tag))
        );
    }
    eprintln!("  {:<8} {:>8.2}", "gpu", mb(renderer.gpu_bytes() as usize));
    if let Some(c) = mem.current {
        eprintln!("  process  {:>8.2}", mb(c as usize));
    }
}

/// What the renderer draws the ground with besides the map itself: the
/// grass's colour by land, the bare rock, the water.
pub(crate) struct Ground {
    tint_side: u32,
    tint: Vec<[u8; 4]>,
    water_levels: Vec<f32>,
    cliff: Vec<u8>,
    look: Vec<[u8; 4]>,
}

impl Ground {
    pub(crate) fn of(map: &Map) -> Ground {
        let (tint_side, tint) = terrain_view::ground_tint(map);
        Ground {
            tint_side,
            tint,
            water_levels: map.tile_water_levels(),
            cliff: map.cliff_cells(),
            look: ground_look::ground_look(map),
        }
    }

    /// Hand it to `renderer`, with the heights of `map`, which it is of.
    pub(crate) fn show(&self, map: &Map, renderer: &mut Renderer) {
        renderer.set_terrain(&Terrain {
            size: map.side(),
            samples_per_tile: gc_map::SAMPLES_PER_TILE,
            max_height: map.max_height(),
            water_level: map.water_level(),
            water_levels: &self.water_levels,
            heights: &map.samples,
            cliff: &self.cliff,
            tint: &self.tint,
            tint_side: self.tint_side,
            look: &self.look,
            flow: &map.flow,
        });
    }
}

/// A small square over every cell of ground no regiment can cross.
pub(crate) fn blocked_marks(nav: &[u8], map_tiles: u32) -> Vec<BoxInstance> {
    let per_tile = gc_sim::nav::CELLS_PER_TILE as usize;
    let side = map_tiles as usize * per_tile;
    let cell = 1.0 / per_tile as f32;
    let mut marks = Vec::new();
    for (k, _) in nav
        .iter()
        .enumerate()
        .filter(|&(_, &c)| c == gc_sim::nav::BLOCKED)
    {
        let (x, y) = (k % side, k / side);
        marks.push(BoxInstance {
            pos: [(x as f32 + 0.5) * cell, (y as f32 + 0.5) * cell],
            facing: [0.0, 1.0],
            size: BLOCKED_MARK,
            color: BLOCKED_COLOR,
            lift: BLOCKED_LIFT,
        });
    }
    marks
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lobby lists the maps gc_map makes, in its order: a lobby's map
    /// index picks the same map on every machine.
    #[test]
    fn the_lobby_offers_the_maps_gc_map_makes() {
        assert_eq!(gc_ui::lobby::MAPS, gc_map::FIELD_MAPS);
        assert_eq!(gc_ui::lobby::DEFAULT_MAP, gc_map::MEASURED);
    }

    /// A new lobby's two-player battle is on grown land, as wild as the
    /// seed picks, at the standard size for two.
    #[test]
    fn a_new_lobby_plays_on_measured_grown_land() {
        let key = battle_map(&gc_ui::lobby::LobbySettings::default(), 2);
        let wilds = FieldMap {
            choice: gc_map::MEASURED,
            tiles: 512,
            seed: 0x6772_7562,
            ring: 0,
        };
        assert_eq!(key, MapKey::Field(wilds));
    }
}
