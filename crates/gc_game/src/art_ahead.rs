//! Which models' art to have read before a frame first draws them.
//!
//! The renderer holds the art of the models a match shows, and reads the rest
//! when it is asked to ([`gc_render::Renderer::want_models`]); a frame that
//! draws a model it does not hold waits for it. So every so often the game
//! names what could be on screen next: everything standing on the map or being
//! made there, all that the sides near the camera could put down at a stroke,
//! and the small things that every match has.

use std::time::{Duration, Instant};

use gc_ai::Faction;
use gc_assets::model::Models;
use gc_sim::structures::Role;
use gc_sim::{BuildingId, PlayerId, World};
use glam::Vec2;

use crate::Running;
use crate::buildings;
use crate::convert::from_fx_vec;
use crate::match_setup::{MatchKind, UnitTable};
use crate::models::Loaded;

/// How often to look round for what to read.
const EVERY: Duration = Duration::from_millis(400);
/// A side with anything this near the camera, in tiles, may put down a new
/// building in sight of it.
const NEAR: f32 = 96.0;

/// The models that go together, each named by one of its family.
#[derive(Default)]
pub(crate) struct Ahead {
    /// What no faction has for its own: the wild, the hamlets, graves,
    /// standards, shots.
    always: Vec<usize>,
    /// By building type, all it is ever drawn as: going up, whole, hurt, in
    /// pieces, and its kit.
    buildings: Vec<Vec<usize>>,
    /// By faction, what it draws that is neither a building nor a soldier.
    rest: [Vec<usize>; Faction::ALL.len()],
    looked: Option<Instant>,
    /// What was asked for while the match was being made.
    asked: Vec<usize>,
    /// Whether the player knows that some art could not be read.
    told: bool,
}

/// The faction whose art file `name` is; `None` for one they all share.
fn faction_of(name: &str) -> Option<Faction> {
    let of = |f: &Faction| match f {
        Faction::EmberClans => "ember-",
        Faction::Brood => "brood-",
        Faction::Choir => "choir-",
        Faction::CarrionConcord => "concord-",
    };
    Faction::ALL.into_iter().find(|f| name.starts_with(of(f)))
}

impl Ahead {
    /// From the game's own tables: the buildings, and the units a match with
    /// buildings has, with the factions' own first (`roster` of them).
    pub(crate) fn new(
        loaded: &Loaded,
        models: &Models<'_>,
        table: &buildings::Table,
        units: &UnitTable,
        roster: usize,
    ) -> Ahead {
        let mut ahead = Ahead {
            buildings: vec![Vec::new(); table.stats.len()],
            ..Default::default()
        };
        // Creeps, garrisons and hired bands are any match's.
        let wild: Vec<usize> = (units.models.iter().skip(roster).copied().flatten()).collect();
        let soldiers: Vec<usize> = (units.models.iter().take(roster).copied().flatten()).collect();
        for (file, family) in loaded.families() {
            let Some(&first) = family.first() else {
                continue;
            };
            let faction = faction_of(file).filter(|_| !family.iter().any(|m| wild.contains(m)));
            let Some(faction) = faction else {
                ahead.always.push(first);
                continue;
            };
            let mut placed = family.iter().any(|m| soldiers.contains(m));
            for (id, of) in ahead.buildings.iter_mut().enumerate() {
                let name = table.name(id as BuildingId);
                let its = |m: &usize| {
                    let rest = models.models[*m].name().strip_prefix(name);
                    rest.is_some_and(|r| r.is_empty() || r.starts_with(' '))
                };
                if table.faction(id as BuildingId) == Some(faction) && family.iter().any(its) {
                    of.push(first);
                    placed = true;
                }
            }
            if !placed {
                ahead.rest[faction as usize].push(first);
            }
        }
        // An upgrade may be built of the pieces of what it goes up on.
        let named = ahead.buildings.clone();
        for (id, all) in ahead.buildings.iter_mut().enumerate() {
            let mut below = table.stats[id].upgrades_from;
            while let Some(b) = below.map(usize::from) {
                all.extend(&named[b]);
                below = table.stats[b].upgrades_from;
            }
        }
        ahead
    }

    /// The models that are in the scene or may be at a stroke.
    fn soon(&self, scene: &Scene<'_>) -> Vec<usize> {
        let &Scene { world, table, .. } = scene;
        let kinds = &scene.units.factions;
        let mut buildings = vec![false; table.stats.len()];
        let mut units = vec![false; kinds.len()];
        let mut there = [false; Faction::ALL.len()];
        // By faction, the highest tier of its sides near the camera.
        let mut near = [None::<u8>; Faction::ALL.len()];
        let structures = world.structures();
        let tier_of = |side| structures.map_or(1, |s| s.tier_of(side)).max(1);
        let mut meet = |faction: Faction, side, at: Vec2| {
            there[faction as usize] = true;
            if side == scene.me || at.distance_squared(scene.eye) < NEAR * NEAR {
                let tier = &mut near[faction as usize];
                *tier = (*tier).max(Some(tier_of(side)));
            }
        };
        for s in structures.iter().flat_map(|s| s.iter()) {
            if let Some(faction) = table.faction(s.building) {
                meet(faction, s.owner, from_fx_vec(s.centre()));
            }
            buildings[usize::from(s.building)] = true;
            if let Some((to, _)) = s.upgrading {
                buildings[usize::from(to)] = true;
            }
            let queue = world.production().map(|p| p.queue_of(s.handle));
            for &unit in queue.unwrap_or_default() {
                units[usize::from(unit)] = true;
            }
        }
        for r in world.regiments.iter() {
            let unit = usize::from(r.unit);
            units[unit] = true;
            meet(kinds[unit], r.owner, from_fx_vec(r.position));
        }
        if let Some(faction) = scene.placing {
            there[faction as usize] = true;
            near[faction as usize] = Some(u8::MAX);
        }

        let mut soon = self.always.clone();
        for (u, on_map) in units.into_iter().enumerate() {
            if on_map || (u < scene.roster && near[kinds[u] as usize].is_some()) {
                soon.extend((scene.units.models[u].iter()).flat_map(|&m| &scene.dress[m]));
            }
        }
        for faction in Faction::ALL {
            if there[faction as usize] {
                soon.extend(&self.rest[faction as usize]);
            }
            if let Some(tier) = near[faction as usize] {
                for b in table.buildable(faction) {
                    let b = usize::from(b);
                    buildings[b] |= table.stats[b].tier <= tier;
                }
            }
        }
        for (b, _) in buildings.iter().enumerate().filter(|&(_, &on)| on) {
            let building = b as BuildingId;
            let own = self.buildings.get(scene.looks.place(building));
            soon.extend(own.into_iter().flatten());
            soon.extend(scene.looks.worker_of(building));
        }
        soon
    }
}

/// What there is to go by.
struct Scene<'a> {
    world: &'a World,
    units: &'a UnitTable,
    /// How many of `units`, from the first, the factions train.
    roster: usize,
    table: &'a buildings::Table,
    looks: &'a buildings::Looks,
    dress: &'a [Vec<usize>],
    me: PlayerId,
    /// Where the camera is, over the ground.
    eye: Vec2,
    /// The faction whose things may be put down anywhere (the sandbox).
    placing: Option<Faction>,
}

impl Running {
    /// Have the art read of what may soon be on screen, every so often.
    pub(crate) fn read_art_ahead(&mut self) {
        let looked = self.art_ahead.looked;
        if looked.is_none_or(|at| at.elapsed() >= EVERY) {
            self.art_ahead.looked = Some(Instant::now());
            let soon = self.soon_drawn();
            self.renderer.want_models(soon.into_iter());
            if self.renderer.models_lost() && !self.art_ahead.told {
                self.art_ahead.told = true;
                self.tell(
                    "Some of the game's art can't be read, so not everything is drawn. \
                     Restart the game."
                        .into(),
                );
            }
        }
    }

    /// A new match is there: hold its art, and no longer the last one's.
    pub(crate) fn hold_art_of_match(&mut self) {
        let mut soon = self.soon_drawn();
        soon.append(&mut self.art_ahead.asked);
        self.art_ahead.told = false;
        self.renderer.hold_models(soon.iter().copied());
        self.renderer.want_models(soon.into_iter());
        self.art_ahead.looked = Some(Instant::now());
    }

    /// Have the art read that the sides of `kind` start with, while the match
    /// is made.
    pub(crate) fn read_art_of(&mut self, kind: &MatchKind) {
        self.art_ahead.asked.clear();
        let (Some(start), Some(art)) = (kind.start(), &self.art) else {
            return;
        };
        let units = self.table_of(crate::match_setup::play_of(start));
        let mut soon = self.art_ahead.always.clone();
        for player in &start.players {
            let faction = Faction::ALL[player.faction as usize];
            soon.extend(&self.art_ahead.rest[faction as usize]);
            for (id, of) in self.art_ahead.buildings.iter().enumerate() {
                let building = id as BuildingId;
                let stats = &self.own_buildings().stats[id];
                if self.own_buildings().faction(building) == Some(faction)
                    && stats.role == Role::Main
                    && stats.upgrades_from.is_none()
                {
                    soon.extend(of);
                }
            }
            let own = units.models.iter().zip(&units.factions);
            for (&model, _) in own.filter(|&(_, &f)| f == faction) {
                soon.extend(model.iter().flat_map(|&m| &art.dress[m]));
            }
        }
        self.renderer.want_models(soon.iter().copied());
        self.art_ahead.asked = soon;
    }

    /// The models that are on the map or may be there at a stroke.
    fn soon_drawn(&self) -> Vec<usize> {
        let Some(art) = &self.art else {
            return Vec::new();
        };
        let eye = self.active_camera().eye();
        // The sandbox puts down what it likes.
        let placing = (self.hud.placer && !self.menu_open)
            .then(|| Faction::ALL[usize::from(self.hud.place_faction) % Faction::ALL.len()]);
        self.art_ahead.soon(&Scene {
            world: &self.world,
            units: &self.units,
            roster: self.data.conquest_units.len(),
            table: &self.buildings,
            looks: &art.looks,
            dress: &art.dress,
            me: self.sandbox.side,
            eye: Vec2::new(eye.x, eye.z),
            placing,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use gc_ai::Difficulty;

    use super::*;
    use crate::art::Art;
    use crate::headless::{Headless, Real};
    use crate::{conquest, models};

    /// The game's own tables, and what goes with them.
    struct All {
        real: Real,
        units: UnitTable,
        art: Art,
        ahead: Ahead,
    }

    fn all() -> All {
        let real = Real::load();
        let loaded = models::all().unwrap();
        let models = loaded.models().unwrap();
        let units = UnitTable::of(conquest::unit_records(&real.data), Some(&models));
        let roster = real.data.conquest_units.len();
        let ahead = Ahead::new(loaded, &models, &real.table, &units, roster);
        let art = Art::new(&models, &real.table, None);
        All {
            real,
            units,
            art,
            ahead,
        }
    }

    /// The families of a match under way are asked for before anything of
    /// theirs comes to be: a frame that had to wait for one would be late.
    #[test]
    fn what_a_match_puts_down_was_asked_for_before_it_was_there() {
        let all = all();
        let families: Vec<&[usize]> = models::all().unwrap().families().map(|f| f.1).collect();
        let mut family_of = vec![usize::MAX; all.art.sizes.len()];
        for (n, models) in families.iter().enumerate() {
            for &m in *models {
                family_of[m] = n;
            }
        }
        let seed = 11;
        let sides = Faction::ALL;
        let game = Headless::new(&all.real, conquest::make_map(1, 0, seed), &sides, seed);
        let plan = game.plan(
            gc_ui::lobby::LobbySettings::default().tempo,
            conquest::victories(gc_ui::lobby::LobbySettings::default().victory),
        );
        let mut world = game.world(&plan);
        let mut minds = game.minds();
        for i in 0..sides.len() {
            let temper = crate::conquest_ai::temper(seed, i);
            minds.add(game.mind(i, Difficulty::General, temper, None));
        }
        game.open(&mut world, World::tick);
        // Over a rival's hall.
        let hall = |w: &World| {
            let structures = w.structures().unwrap();
            let own = structures.iter().find(|s| s.owner == 1);
            own.map(|s| from_fx_vec(s.centre()))
        };
        let mut eye = hall(&world).unwrap();
        let mut asked: HashSet<usize> = HashSet::new();
        let mut cmds = Vec::new();
        let every = gc_sim::TICKS_PER_SECOND * EVERY.as_millis() as u32 / 1000;
        let minutes = std::env::var("AI_MINUTES").map_or(8, |m| m.parse().unwrap());
        while world.verdict().is_none()
            && world.tick_count() < minutes * 60 * gc_sim::TICKS_PER_SECOND
        {
            let mut drawn = Vec::new();
            for s in world.structures().unwrap().iter() {
                let near = from_fx_vec(s.centre()).distance(eye) < NEAR * 0.7;
                if near || s.owner == 0 {
                    drawn.extend(all.art.looks.model_of(&s));
                    drawn.extend(all.art.looks.leaf_of(s.building).map(|l| l.model));
                }
            }
            for r in world.regiments.iter() {
                let near = from_fx_vec(r.position).distance(eye) < NEAR * 0.7;
                if near || r.owner == 0 {
                    let models = all.units.models[usize::from(r.unit)].iter();
                    drawn.extend(models.flat_map(|&m| all.art.dress[m].iter().copied()));
                }
            }
            let at = world.tick_count();
            if at.is_multiple_of(every) || asked.is_empty() {
                eye = hall(&world).unwrap_or(eye);
                let soon = all.ahead.soon(&Scene {
                    world: &world,
                    units: &all.units,
                    roster: all.real.data.conquest_units.len(),
                    table: &all.real.table,
                    looks: &all.art.looks,
                    dress: &all.art.dress,
                    me: 0,
                    eye,
                    placing: None,
                });
                if asked.is_empty() {
                    asked.extend(soon.iter().map(|&m| family_of[m]));
                }
                let new = |m: &&usize| !asked.contains(&family_of[**m]);
                let late = drawn.iter().find(new);
                let models = models::load().unwrap();
                assert!(
                    late.is_none(),
                    "tick {at}: {} was not asked for",
                    models.models[*late.unwrap()].name()
                );
                asked.extend(soon.iter().map(|&m| family_of[m]));
            }
            cmds.clear();
            minds.tick(&world, &mut cmds);
            world.tick(&cmds);
        }
        let share = asked.len() as f32 / families.len() as f32;
        println!("{} of {} families asked for", asked.len(), families.len());
        assert!(share < 0.95, "everything was asked for");
    }

    /// Every look of every building is asked for with it.
    #[test]
    fn a_buildings_looks_come_with_it() {
        let all = all();
        let loaded = models::all().unwrap();
        let models = loaded.models().unwrap();
        let families: Vec<&[usize]> = loaded.families().map(|f| f.1).collect();
        for b in 0..all.real.table.stats.len() as BuildingId {
            let faction = all.real.table.faction(b).unwrap();
            let own = &all.ahead.buildings[usize::from(b)];
            let with = [own, &all.ahead.always, &all.ahead.rest[faction as usize]];
            let held: HashSet<usize> = (families.iter())
                .filter(|f| with.iter().any(|w| w.contains(&f[0])))
                .flat_map(|f| f.iter().copied())
                .collect();
            for m in all.art.looks.all_of(b) {
                assert!(
                    held.contains(&m),
                    "{} without {}",
                    all.real.table.name(b),
                    models.models[m].name()
                );
            }
        }
    }
}
