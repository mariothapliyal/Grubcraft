//! What a delivery is meant to be: its kind, its triangle targets, and the
//! model, unit or building of the game it replaces.

use std::path::Path;

use gc_assets::model::{LODS, Models, POSITION_SCALE};
use gc_assets::scenery::Family;
use gc_data::GameData;
use gc_data::conquest::{BUILDING_GATE, BUILDING_LINE, BuildingRecord, Class, Role, UNIT_FLYING};
use glam::{Mat4, Vec3};
use serde::Deserialize;

use super::{Ask, EAVES, Findings, SCAFFOLD, clearance};
use crate::gather::{Bones, SAME};
use crate::{Config, ModelConfig, Options, Skeleton, Source, open, rig, sizes};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Unit,
    Building,
    Wall,
    Gate,
    Tower,
    /// A tree, of leaves cut out of cards.
    Tree,
    /// Any other plant, of the same.
    Plant,
    /// Anything else: rocks, animals, camps. It has no triangle target.
    Prop,
}

impl Kind {
    const ALL: [(Kind, &'static str); 8] = [
        (Kind::Unit, "unit"),
        (Kind::Building, "building"),
        (Kind::Wall, "wall"),
        (Kind::Gate, "gate"),
        (Kind::Tower, "tower"),
        (Kind::Tree, "tree"),
        (Kind::Plant, "plant"),
        (Kind::Prop, "prop"),
    ];

    fn named(name: &str) -> Result<Kind, String> {
        let kind = Kind::ALL.iter().find(|(_, n)| *n == name);
        kind.map(|(k, _)| *k)
            .ok_or_else(|| format!("no kind {name:?}: --kind is one of {}", Kind::list()))
    }

    fn list() -> String {
        Kind::ALL.map(|(_, n)| n).join(", ")
    }

    fn name(self) -> &'static str {
        Kind::ALL.iter().find(|(k, _)| *k == self).unwrap().1
    }

    /// Plants are open sheets by nature, drawn from both sides.
    pub fn is_foliage(self) -> bool {
        matches!(self, Kind::Tree | Kind::Plant)
    }

    /// The triangles each level should have (plans/revamp-model-brief.md).
    fn targets(self) -> Option<[usize; LODS]> {
        match self {
            Kind::Unit => Some([20_000, 8_000, 2_000, 400]),
            Kind::Building => Some([25_000, 8_000, 2_000, 500]),
            Kind::Wall => Some([3_000, 1_000, 300, 80]),
            Kind::Gate => Some([15_000, 5_000, 1_500, 400]),
            Kind::Tower => Some([20_000, 6_000, 1_500, 400]),
            Kind::Tree => Some([6_000, 2_000, 400, 10]),
            Kind::Plant | Kind::Prop => None,
        }
    }
}

/// `name` as a folder is called: "Oni-Bound" and "The Daimyo's" as
/// "oni-bound" and "the-daimyos".
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().filter(|&c| c != '\'') {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// The game as it is today: its models' settings, its buildings, and the
/// widest unit that walks.
pub struct Game {
    models: Vec<ModelConfig>,
    scenery: Vec<Plant>,
    buildings: Vec<BuildingRecord>,
    fliers: Vec<String>,
    walkers: Vec<String>,
    pub widest: (f32, String),
    /// The widest column of line troops [`clearance::COLUMN_FILES`] abreast.
    column: f32,
}

/// What `assets-src/scenery.ron` says of a model that matters here.
#[derive(Deserialize)]
struct Plant {
    name: String,
    family: String,
}

#[derive(Deserialize)]
struct Scenery {
    models: Vec<Plant>,
}

fn read_ron<T: for<'a> Deserialize<'a>>(path: &Path) -> Result<T, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    ron::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

impl Game {
    pub fn load(root: &Path, opts: &Options) -> Result<Game, String> {
        let mut lists = vec![opts.repo_src.join("models.ron")];
        let dir = opts.repo_src.join("buildings");
        let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        lists.extend(
            entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "ron")),
        );
        lists.sort();
        let mut models = Vec::new();
        for list in &lists {
            models.extend(read_ron::<Config>(list)?.models);
        }
        let scenery: Scenery = read_ron(&opts.repo_src.join("scenery.ron"))?;

        let baked = gc_bake::bake(&root.join("data")).map_err(|e| e.to_string())?;
        crate::packs::with_pack(&baked.pack, |pack| {
            let data = GameData::from_pack(pack).map_err(|e| e.to_string())?;
            let mut widest: Option<(f32, String)> = None;
            crate::packs::each_of_units(root, |m| {
                let wider = |a: &(f32, String), b: &(f32, String)| a.0.total_cmp(&b.0);
                widest = (widest.take().into_iter())
                    .chain(widest_walker(&data, m))
                    .max_by(wider);
                Ok(())
            })?;
            let widest = widest.ok_or("no unit walks")?;
            let (fliers, walkers): (Vec<_>, Vec<_>) =
                data.conquest_units.iter().partition(|u| flies(u));
            let names = |units: Vec<&gc_data::conquest::ConquestUnitRecord>| {
                units.iter().map(|u| u.name().to_string()).collect()
            };
            Ok(Game {
                models,
                scenery: scenery.models,
                buildings: data.buildings.to_vec(),
                fliers: names(fliers),
                walkers: names(walkers),
                widest,
                column: widest_column(&data),
            })
        })
    }

    /// What the delivery in `dir`, a folder called `folder`, is.
    pub fn subject(
        &self,
        folder: &str,
        ask: &Ask,
        dir: &Path,
        opts: &Options,
    ) -> Result<Subject<'_>, String> {
        let wanted = slug(ask.like.as_deref().unwrap_or(folder));
        // Another man of the same unit: "katana-samurai-b" is judged as the
        // Katana Samurai.
        let wanted = match wanted.rsplit_once('-') {
            Some((unit, letter)) if letter.len() == 1 => unit.to_string(),
            _ => wanted,
        };
        // By name, or by the folder its source lies in today.
        let source_folder = |m: &ModelConfig| {
            let parent = Path::new(&m.source).parent().and_then(Path::file_name);
            parent.is_some_and(|p| slug(&p.to_string_lossy()) == wanted)
        };
        let named = |name: &str| slug(name) == wanted || slug(name) == format!("the-{wanted}");
        let current = (self.models.iter()).find(|m| named(&m.name)).or_else(|| {
            self.models
                .iter()
                .find(|m| source_folder(m) && !m.name.contains('#'))
        });
        let name = current.map_or("", |m| m.name.as_str());
        let building = (self.buildings.iter())
            .find(|b| named(b.name()) || b.name() == name)
            .copied();
        let plant = self.scenery.iter().find(|p| named(&p.name));
        if let Some(like) = &ask.like
            && current.is_none()
            && building.is_none()
            && plant.is_none()
        {
            return Err(format!("the game has no model called {like:?}"));
        }
        let fights = |units: &[String]| units.iter().any(|u| u == name);
        let kind = match (&ask.kind, building, plant) {
            (Some(kind), ..) => Kind::named(kind)?,
            (None, Some(b), _) => {
                if b.flags & BUILDING_GATE != 0 {
                    Kind::Gate
                } else if b.flags & BUILDING_LINE != 0 {
                    Kind::Wall
                } else if b.role == Role::Defence as u8 && b.attack_damage > 0 {
                    Kind::Tower
                } else {
                    Kind::Building
                }
            }
            (None, None, Some(p)) => match Family::from_name(&p.family) {
                Some(Family::Tree) => Kind::Tree,
                Some(Family::Bush | Family::Grass) => Kind::Plant,
                Some(Family::Rock) | None => Kind::Prop,
            },
            _ if fights(&self.fliers) || fights(&self.walkers) => Kind::Unit,
            _ if current.is_some() => Kind::Prop,
            _ => {
                return Err(format!(
                    "the game has nothing called {folder:?}, so say what {} is: --kind (one of {}), \
                     or --like \"Name\" for the model it replaces",
                    dir.display(),
                    Kind::list()
                ));
            }
        };
        let targets = ask.triangles.or(kind.targets());
        // Its source may be missing here, which `Subject::rig` tells of.
        let tall = |m: &ModelConfig| {
            // `height` is the height of the model it is sized like, if any.
            let path = opts
                .resolve(m.sized_like.as_ref().unwrap_or(&m.source))
                .ok()?;
            sizes::tall(&path).ok()
        };
        Ok(Subject {
            kind,
            targets,
            current,
            current_tall: current.filter(|m| !m.keep_origin).and_then(tall),
            building,
            walks: kind == Kind::Unit && fights(&self.walkers),
        })
    }

    /// How wide a gate's doorway is and how wide it must be, its footprint
    /// allowing.
    pub fn doorway(&self, tris: &[[Vec3; 3]], building: Option<&BuildingRecord>) -> (f32, f32) {
        let needed = (self.widest.0 + 2.0 * clearance::MARGIN).max(self.column);
        let footprint = building.map_or(f32::MAX, |b| f32::from(b.width.max(b.depth)));
        (
            clearance::doorway(tris, footprint / 2.0),
            footprint.min(needed) - clearance::MARGIN,
        )
    }
}

fn flies(u: &gc_data::conquest::ConquestUnitRecord) -> bool {
    u.flags & UNIT_FLYING != 0 || u.class() == Class::Air
}

/// The widest unit that walks of those in `models`, across its model as the
/// game draws it.
fn widest_walker(data: &GameData<'_>, models: &Models<'_>) -> Option<(f32, String)> {
    (data.conquest_units.iter())
        .filter(|u| !flies(u))
        .filter_map(|u| {
            let m = models.by_name(u.name())?;
            let across = (models.vertices_of(m).iter())
                .map(|v| f32::from(v.pos[0]).abs() * 2.0 / POSITION_SCALE)
                .fold(0.0, f32::max);
            Some((across, u.name().to_string()))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
}

fn widest_column(data: &GameData<'_>) -> f32 {
    (data.conquest_units.iter())
        .filter(|u| {
            matches!(
                u.class(),
                Class::Light | Class::Spear | Class::Heavy | Class::Ranged
            ) && u.stats.models >= clearance::LINE_MODELS
        })
        .map(|u| clearance::COLUMN_FILES * u.stats.file_spacing().raw() as f32 / 65_536.0)
        .fold(0.0, f32::max)
}

/// What a delivery is meant to be.
pub struct Subject<'a> {
    pub kind: Kind,
    pub targets: Option<[usize; LODS]>,
    /// The game's model it replaces.
    current: Option<&'a ModelConfig>,
    /// How tall that model's source is, in its own units, if it is scaled
    /// to a height.
    current_tall: Option<f32>,
    pub building: Option<BuildingRecord>,
    /// A unit that walks, so must fit through every gate.
    pub walks: bool,
}

impl Subject<'_> {
    pub fn words(&self) -> String {
        let like = match (self.current, &self.building) {
            (Some(m), _) => format!(", replacing {:?}", m.name),
            (None, Some(b)) => format!(", for {:?}", b.name()),
            (None, None) => ", new to the game".into(),
        };
        let targets = self.targets.map_or(String::new(), |t| {
            format!("; target {} / {} / {} / {}", t[0], t[1], t[2], t[3])
        });
        format!("{}{like}{targets}", self.kind.name())
    }

    /// The tiles across and along that a building may cover, and how far past
    /// them it may reach when finished. A bridge, dam or ramp counts as one
    /// tile in the rosters, but its models are laid a row at a time, as wide
    /// as the widest that is drawn (`gc_sim`'s `BRIDGE_WIDTHS`, `DAM_WIDTHS`
    /// and `RAMP_WIDTH`), with their kerb posts outside that.
    pub fn footprint(&self) -> Option<(u8, u8, f32)> {
        let b = self.building?;
        Some(match Role::from_u8(b.role) {
            Some(Role::Bridge | Role::Ramp) => (5, 1, SCAFFOLD),
            Some(Role::Dam) => (4, 1, SCAFFOLD),
            _ => (b.width, b.depth, EAVES),
        })
    }

    /// Tiles per unit of its glTF, and the point of it that the baker puts at
    /// the origin, `bounds` being the full level's: today's models that do
    /// not keep their own origin are centred and scaled to their height, and
    /// the one that replaces it has its scale (`sized_like`). One
    /// that does is delivered at its true size, whatever `scale` today's has.
    pub fn placing(&self, (lo, hi): (Vec3, Vec3)) -> (f32, Vec3) {
        match self.current {
            Some(m) if !m.keep_origin => {
                let middle = (lo + hi) / 2.0;
                let scale = m.height / self.current_tall.unwrap_or((hi.y - lo.y).max(1e-6));
                (scale, Vec3::new(middle.x, lo.y, middle.z))
            }
            _ => (1.0, Vec3::ZERO),
        }
    }

    /// Check lod0's skeleton and clips against the current model's.
    pub(super) fn rig(
        &self,
        name: &str,
        src: &Source,
        skel: &Skeleton,
        bones: &Bones,
        opts: &Options,
        found: &mut Findings,
    ) {
        let Some(cfg) = self.current else {
            if self.kind == Kind::Unit {
                found.note("it replaces no model, so its joints were not compared");
            }
            return;
        };
        let theirs = opts.resolve(&cfg.source).and_then(|p| open(&p));
        let theirs = match theirs {
            Ok(src) => src,
            Err(e) => {
                found.wrong(format!(
                    "its joints can't be compared with today's {:?}: {e}",
                    cfg.name
                ));
                return;
            }
        };
        let their_skel = Skeleton::new(&theirs.doc);
        let their_bones = match Bones::new(&theirs, &their_skel) {
            Ok(b) => b,
            Err(e) => return found.wrong(format!("today's {:?}: {e}", cfg.name)),
        };
        joints(
            name,
            &cfg.name,
            (skel, bones),
            (&their_skel, &their_bones),
            found,
        );
        let has = |clip: &str| src.doc.animations().any(|a| a.name() == Some(clip));
        let own_moves = cfg.moves.iter().filter(|_| cfg.moves_from.is_none());
        let mut lost: Vec<&str> = (cfg.clips.values().map(String::as_str))
            .chain(own_moves.map(|m| m.anim.as_str()))
            .filter(|c| !has(c))
            .collect();
        lost.sort_unstable();
        lost.dedup();
        if !lost.is_empty() {
            found.wrong(format!(
                "{name} lacks clips the game plays: {}",
                lost.join(", ")
            ));
        }
    }
}

/// Up to a few of `names`, and how many more there are.
fn some(names: &[&str]) -> String {
    let shown = names.iter().take(6).copied().collect::<Vec<_>>().join(", ");
    match names.len().saturating_sub(6) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

/// Compare the joints of `name` with those of the game's `like`.
fn joints(
    name: &str,
    like: &str,
    (skel, bones): (&Skeleton, &Bones),
    (their_skel, their_bones): (&Skeleton, &Bones),
    found: &mut Findings,
) {
    let new_rig =
        |s: &Skeleton, b: &Bones| rig::Rig::new(&b.joints, &s.parent, &s.names, &b.rest_globals);
    let (mine, theirs) = (new_rig(skel, bones), new_rig(their_skel, their_bones));
    if mine == theirs {
        return;
    }
    let find = |r: &rig::Rig, n: &str| r.names.iter().position(|x| x == n);
    let apart = |a: &rig::Rig, b: &rig::Rig| -> Vec<String> {
        (a.names.iter())
            .filter(|n| find(b, n).is_none())
            .cloned()
            .collect()
    };
    let words = |v: &[String]| some(&v.iter().map(String::as_str).collect::<Vec<_>>());
    let (lost, new) = (apart(&theirs, &mine), apart(&mine, &theirs));
    if !lost.is_empty() {
        found.wrong(format!("{name} lacks joints of {like}: {}", words(&lost)));
    }
    if !new.is_empty() {
        found.wrong(format!("{name} has joints {like} has not: {}", words(&new)));
    }
    let parent = |r: &rig::Rig, j: usize| r.parent[j].map(|p| r.names[p].clone());
    let (mut hung, mut moved) = (Vec::new(), Vec::new());
    for (j, n) in mine.names.iter().enumerate() {
        let Some(k) = find(&theirs, n) else { continue };
        if parent(&mine, j) != parent(&theirs, k) {
            hung.push(n.as_str());
        }
        let rest = |b: &Bones, j: usize| -> Mat4 { b.rest_globals[b.joints[j]] };
        if !rest(bones, j).abs_diff_eq(rest(their_bones, k), SAME) {
            moved.push(n.as_str());
        }
    }
    if !hung.is_empty() {
        found.wrong(format!(
            "{name}: joints hang from others than in {like}: {}",
            some(&hung)
        ));
    }
    if !moved.is_empty() {
        found.wrong(format!(
            "{name}: joints rest elsewhere than in {like}: {}",
            some(&moved)
        ));
    }
    if lost.is_empty() && new.is_empty() && hung.is_empty() && moved.is_empty() {
        found.note(format!(
            "{name} has {like}'s joints, but in another order or a hair apart, so it can't share \
             that skeleton's moves until every model on it is replaced"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deliveries::{Folder, Mesh};

    #[test]
    fn another_skeleton_is_told_joint_by_joint() {
        let dir = Folder::new("rigs");
        let faults = |mine: &[&'static str], theirs: &[&'static str]| {
            let [a, b] = [("mine", mine), ("theirs", theirs)].map(|(name, joints)| {
                let mut mesh = Mesh::of(&[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]);
                mesh.joints = joints.to_vec();
                let path = dir.0.join(format!("{name}.glb"));
                mesh.write(&path, 1);
                let src = open(&path).unwrap();
                let skel = Skeleton::new(&src.doc);
                let bones = Bones::new(&src, &skel).unwrap();
                (skel, bones)
            });
            let mut found = Findings::default();
            joints("man", "Ronin", (&a.0, &a.1), (&b.0, &b.1), &mut found);
            found.wrong.join("\n")
        };
        assert_eq!(faults(&["hips", "chest"], &["hips", "chest"]), "");
        let found = faults(&["hips", "tail"], &["hips", "chest"]);
        assert!(
            found.contains("man lacks joints of Ronin: chest"),
            "{found}"
        );
        assert!(
            found.contains("man has joints Ronin has not: tail"),
            "{found}"
        );
        let found = faults(&["chest", "hips"], &["hips", "chest"]);
        assert!(found.contains("hang from others"), "{found}");
        assert!(found.contains("rest elsewhere"), "{found}");
    }
}
