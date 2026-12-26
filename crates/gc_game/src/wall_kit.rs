//! Wall kits (docs/29, "Curved walls"): how a drawn Ember Palisade or
//! Carrion Concord bone wall is built, tile by tile, from separate pieces
//! (runs of logs or bone, posts at the joints, an end post where the wall
//! stops) laid along its piece of the curve, rather than one model per
//! tile. The pieces are chosen from the tile, so a wall looks the same on
//! every screen and every frame, and from its hit points (broken runs).
//!
//! The pieces keep their authored positions (assets-src/buildings/wall-kits.ron):
//! 1 tile = 1 unit, origin on the ground at the wall's centre line, a run
//! exactly a tile long along the model's +z, its front (outside) facing +x.

use gc_assets::model::Models;
use gc_sim::structures::StructureView;
use glam::Vec2;

use crate::bridge_kit::Piece;
use crate::wall_lines::Joint;

/// One look of a wall kit: the models of one wall type.
#[derive(Clone, Debug)]
pub struct WallKit {
    runs: Vec<usize>,
    /// At its joints and where it stops, if it has any (a line of stakes has
    /// none).
    post: Option<usize>,
    end: Option<usize>,
    broken: usize,
    /// While it goes up: half built, and nearly done.
    going_up: Option<[usize; 2]>,
    /// Half a run, to fill out a diagonal tile, if the kit has one.
    half: Option<usize>,
    /// Below a fifth of its hit points, if the kit has one (charred logs).
    burnt: Option<usize>,
    /// A buttress on the back, every few tiles, if the kit has one.
    brace: Option<usize>,
    /// Laid with the runs on a raised wall: a stone footing under them,
    /// iron bands on their front and a fighting step behind them.
    footing: Option<usize>,
    bands: Option<usize>,
    walkway: Option<usize>,
    /// Its run as it wears (cracked, its top bare, a gap), and its broken
    /// post, for the kits modelled in all four looks. The rest show `broken`.
    worn: Option<Worn>,
    /// Its run without the power it needs (the Choir's), standing open.
    dropped: Option<usize>,
    /// Where men manning it stand, if not on its top: how high, and how far
    /// behind its centre line, in tiles.
    walk: Option<(f32, f32)>,
}

/// The worn looks of a kit's run and post.
#[derive(Clone, Copy, Debug)]
struct Worn {
    cracked: usize,
    bare: usize,
    gap: usize,
    post: usize,
}

/// The top of the walkway's deck, and how far behind the wall's centre
/// line its middle is, in tiles (assets-src/buildings/wall-kits.ron: deck
/// top 0.82, x -0.66 .. -0.14).
pub const WALKWAY_DECK: f32 = 0.82;
pub const WALKWAY_BACK: f32 = 0.4;

/// How much higher each overlapping copy of a piece laid evenly over a
/// diagonal tile sits than the last, so their tops never fight.
const OVERLAP_LIFT: f32 = 0.01;

/// What the generator needs to know of one wall tile.
pub struct Tile<'a> {
    pub s: &'a StructureView,
    /// The middle of the tile's piece of the wall, the way it runs and how
    /// long it is from joint to joint (a tile, more on a diagonal, less on
    /// the inside of a bend).
    pub centre: Vec2,
    pub dir: Vec2,
    pub len: f32,
    /// The way out of the fort (the side its front faces), if known: away
    /// from its owner's nearest hall. Without it a line faces one fixed way.
    pub out: Option<Vec2>,
    /// What stands at the piece's two ends, behind and ahead along `dir`
    /// (see [`crate::wall_lines`]).
    pub ends: [Joint; 2],
    /// A further arm of a tile where three walls or more meet: its runs
    /// alone are doubled, not the tile's brace and works.
    pub arm: bool,
    /// It has lost the power it needs, and stands open.
    pub dropped: bool,
}

/// How much of a run's length a piece may come short by before it takes
/// another run (as `buildings::looks::SPOT_SLACK`).
pub(crate) const SLACK: f32 = 0.15;

/// How much a tile's runs may come short by before a half run fills it out.
const HALF_FROM: f32 = 0.25;

/// The eight tiles around a tile.
pub(crate) const NEIGHBOURS: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

/// Every how many tiles a palisade has a brace behind it.
const BRACE_EVERY: usize = 3;

/// Where men stand on a wall made anew: how high, and how far behind its
/// centre line, in tiles (measured on the models). Its highest point is a
/// merlon or a spine's tip, where they would float.
fn stand(wall: &str) -> Option<(f32, f32)> {
    Some(match wall {
        "Stone Wall" => (WALKWAY_DECK, WALKWAY_BACK),
        "Castle Wall" => (2.0, 0.35),
        "Ossuary Wall" => (1.43, 0.1),
        "Mausoleum Wall" => (1.78, 0.1),
        "Chitin Wall" => (1.57, 0.0),
        "Thorn Bulwark" => (2.01, 0.1),
        "Glass Wall" => (1.5, 0.155),
        "Singing Wall" => (2.03, 0.125),
        _ => return None,
    })
}

/// The pack's name for `wall`'s look `look`: names hold 24 bytes, so the
/// wall's is cut to make room (as `trial.py` cuts it).
pub(crate) fn look_name(wall: &str, look: &str) -> String {
    let room = NAME_BYTES - look.len() - 1;
    format!("{} {look}", wall[..wall.len().min(room)].trim_end())
}

/// How many bytes a model's name holds.
const NAME_BYTES: usize = 24;

/// Below this share of its hit points a run shows cracked, broken, open and
/// burnt, each where the kit has it.
const CRACKED_BELOW: u32 = 75;
pub(crate) const BROKEN_BELOW: u32 = 50;
const GAP_BELOW: u32 = 25;
const BURNT_BELOW: u32 = 20;

impl WallKit {
    /// The kit for wall type `name`, if it has one: the Palisade, and the
    /// Bone Fence with its raised Ossuary and Mausoleum Walls.
    pub fn for_wall(models: &Models<'_>, name: &str) -> Option<WallKit> {
        let find = |n: &str| models.by_name(n);
        if let Some(kit) = WallKit::remade(models, name) {
            return Some(kit);
        }
        match name {
            "Palisade" => Some(WallKit {
                runs: ["A", "B", "C", "D"]
                    .iter()
                    .map(|v| find(&format!("Palisade Kit Run {v}")))
                    .collect::<Option<_>>()?,
                post: Some(find("Palisade Kit Post")?),
                end: Some(find("Palisade Kit End Post")?),
                broken: find("Palisade Kit Run Broken")?,
                going_up: None,
                half: find("Palisade Kit Half Run"),
                burnt: find("Palisade Kit Run Burnt"),
                brace: find("Palisade Kit Brace"),
                footing: None,
                bands: None,
                walkway: None,
                worn: None,
                dropped: None,
                walk: None,
            }),
            // The Ember's raised wall: the palisade on a stone footing,
            // bound in iron, with a fighting step behind. It no longer burns
            // like logs, and its walkway takes the braces' place.
            "Stone Wall" => Some(WallKit {
                runs: ["A", "B", "C", "D"]
                    .iter()
                    .map(|v| find(&format!("Palisade Kit Run {v}")))
                    .collect::<Option<_>>()?,
                post: Some(find("Palisade Kit Post")?),
                end: Some(find("Palisade Kit End Post")?),
                broken: find("Palisade Kit Run Broken")?,
                going_up: None,
                half: find("Palisade Kit Half Run"),
                burnt: None,
                brace: None,
                footing: Some(find("Palisade Kit Footing")?),
                bands: Some(find("Palisade Kit Bands")?),
                walkway: Some(find("Palisade Kit Walkway")?),
                worn: None,
                dropped: None,
                walk: Some((WALKWAY_DECK, WALKWAY_BACK)),
            }),
            "Bone Fence" | "Ossuary Wall" | "Mausoleum Wall" => {
                let (level, variants): (&str, &[&str]) = match name {
                    "Bone Fence" => ("", &["A", "B", "C"]),
                    "Ossuary Wall" => ("L2 ", &["A", "B"]),
                    _ => ("L3 ", &["A", "B"]),
                };
                let broken = find(&format!("Bone Fence Kit {level}Broken"))?;
                // Only the walls made anew have a half run, and the looks
                // past the first cracks.
                let half = find(&format!("{name} Half Run"));
                let post = find(&format!("Bone Fence Kit {level}Post"))?;
                let worn = |_| {
                    Some(Worn {
                        cracked: broken,
                        bare: find(&look_name(name, "Battlements Lost"))?,
                        gap: find(&look_name(name, "Partial Gap"))?,
                        post,
                    })
                };
                Some(WallKit {
                    runs: (variants.iter())
                        .map(|v| find(&format!("Bone Fence Kit {level}Run {v}")))
                        .collect::<Option<_>>()?,
                    post: Some(post),
                    end: Some(find(&format!("Bone Fence Kit {level}End"))?),
                    broken,
                    going_up: None,
                    half,
                    burnt: None,
                    brace: None,
                    footing: None,
                    bands: None,
                    walkway: None,
                    worn: half.and_then(worn),
                    dropped: None,
                    walk: stand(name).filter(|_| half.is_some()),
                })
            }
            _ => None,
        }
    }

    /// The walls made anew (the Ember's whole with their walks, the Brood's
    /// and the Choir's), if the pack has them: each in its four looks from
    /// sound to nearly down.
    fn remade(models: &Models<'_>, name: &str) -> Option<WallKit> {
        let find = |n: &str| models.by_name(n);
        // The field works: a tile long each, end to end, with no posts. The
        // Ember's stakes go by another name in the pack.
        let works = match name {
            "Stake Line" => Some("Stakes"),
            "Cart Barricade" | "Bone Stakes" | "Coffin Barricade" | "Spine Stakes"
            | "Husk Barricade" | "Shard Stakes" | "Glass Barricade" => Some(name),
            _ => None,
        };
        if let Some(n) = works {
            let look = |l: &str| find(&look_name(n, l));
            let broken = look("Damaged").or_else(|| look("Broken"))?;
            return Some(WallKit {
                runs: [find(n)?]
                    .into_iter()
                    .chain(["B", "Run B", "Run C"].iter().filter_map(|v| look(v)))
                    .collect(),
                post: None,
                end: None,
                broken,
                // The Choir's have no look of their own while they grow.
                going_up: Some([
                    look("Stage1").unwrap_or(broken),
                    look("Stage2").unwrap_or(broken),
                ]),
                half: look("Half Run"),
                burnt: None,
                brace: None,
                footing: None,
                bands: None,
                walkway: None,
                worn: None,
                dropped: None,
                walk: None,
            });
        }
        // How each names its end and its run with the top gone.
        let (end, bare) = match name {
            "Stone Wall" => ("End Post", "Battlements Lost"),
            "Castle Wall" => ("Turret", "Battlements Lost"),
            "Resin Ridge" | "Chitin Wall" | "Thorn Bulwark" => ("End Post", "Tips Lost"),
            "Light Curtain" | "Glass Wall" | "Singing Wall" => ("End Post", "Battlements Lost"),
            _ => return None,
        };
        let look = |l: &str| find(&look_name(name, l));
        let bare = look(bare)?;
        let post = look("Post")?;
        Some(WallKit {
            runs: vec![find(name)?, look("Run B")?, look("Run C")?],
            post: Some(post),
            end: Some(look(end)?),
            broken: bare,
            going_up: None,
            half: Some(look("Half Run")?),
            burnt: None,
            brace: None,
            footing: None,
            bands: None,
            walkway: None,
            worn: Some(Worn {
                cracked: look("Cracked")?,
                bare,
                gap: look("Partial Gap")?,
                // Only the Ember's posts break.
                post: look("Post Broken").unwrap_or(post),
            }),
            dropped: look("Dropped"),
            walk: stand(name),
        })
    }

    /// Whether it takes fire: a log palisade does, stone, bone and crystal
    /// only crack.
    pub fn takes_fire(&self) -> bool {
        self.burnt.is_some()
    }

    /// The run model a finished wall tile shows (for its height).
    pub fn run(&self) -> usize {
        self.runs[0]
    }

    /// Where men manning it stand when that is a walk behind it and not its
    /// top: how high, and how far inside its centre line.
    pub fn walk(&self) -> Option<(f32, f32)> {
        self.walk
    }

    /// The pieces that build wall tile `t`, added to `out`: runs end to
    /// end along its piece of the wall, a post at a joint that is its to
    /// put and an end post where the wall stops. A tile going up shows its
    /// posts, and its runs from half built.
    pub fn pieces(&self, t: &Tile<'_>, out: &mut Vec<Piece>) {
        let s = t.s;
        // The front faces out of the fort; without a fort, every piece of a
        // line faces the same way whichever way it was drawn.
        let facing = facing(t.dir, t.out);
        let mut lay = |model: usize, at: Vec2, lift: f32| {
            out.push(Piece {
                model,
                at,
                facing,
                lift,
                pitch: 0.0,
                bend: None,
            });
        };
        let mut put = |model: Option<usize>, at: Vec2| {
            if let Some(model) = model {
                lay(model, at, 0.0);
            }
        };
        let half = t.dir * (t.len / 2.0);
        let hp = (crate::siege::health(s.hp, s.max_hp) * 100.0 + 0.001) as u32;
        let post = match self.worn {
            Some(worn) if s.finished() && hp < BROKEN_BELOW => Some(worn.post),
            _ => self.post,
        };
        for (joint, end) in [(t.centre - half, t.ends[0]), (t.centre + half, t.ends[1])] {
            match end {
                Joint::Stop => put(self.end, joint),
                Joint::Post => put(post, joint),
                Joint::Bare => {}
            }
        }
        if !s.finished() && s.built_percent < 50 && self.going_up.is_none() {
            return;
        }
        let dropped = self.dropped.filter(|_| t.dropped && s.finished());
        let run = |k: usize| match (self.burnt, self.worn) {
            _ if dropped.is_some() => dropped.unwrap_or(self.broken),
            (Some(burnt), _) if hp < BURNT_BELOW => burnt,
            (_, Some(worn)) if s.finished() && hp < GAP_BELOW => worn.gap,
            (_, Some(worn)) if s.finished() && hp < BROKEN_BELOW => worn.bare,
            (_, Some(worn)) if s.finished() && hp < CRACKED_BELOW => worn.cracked,
            _ if !s.finished() && self.going_up.is_some() => self
                .going_up
                .map_or(self.broken, |up| up[usize::from(s.built_percent >= 50)]),
            _ if hp < BROKEN_BELOW => self.broken,
            _ => self.runs[pick(s.tile, k, self.runs.len())],
        };
        // Whole runs to the tile's length, and a half run
        // where they would come well short (a diagonal); without a half
        // run, one more whole run, the runs closing up to fit.
        let mut count = (t.len + SLACK).floor().max(1.0) as usize;
        let short = t.len - count as f32;
        let whole =
            hp >= BROKEN_BELOW && dropped.is_none() && (s.finished() || self.going_up.is_none());
        let half_run = self.half.filter(|_| short > HALF_FROM && whole);
        if short > HALF_FROM && half_run.is_none() {
            count += 1;
        }
        let laid = if half_run.is_some() {
            count as f32 + 0.5
        } else {
            count as f32
        };
        // Laid end to end from one end, or evenly over the core when the
        // runs are more than it.
        let step = if laid > t.len && half_run.is_none() && count > 1 {
            (t.len - 1.0) / (count as f32 - 1.0)
        } else {
            1.0
        };
        let from =
            -(step * (count as f32 - 1.0) + 1.0 + if half_run.is_some() { 0.5 } else { 0.0 }) / 2.0;
        for k in 0..count {
            put(
                Some(run(k)),
                t.centre + t.dir * (from + 0.5 + step * k as f32),
            );
        }
        if let Some(half_run) = half_run {
            let at = from + step * (count as f32 - 1.0) + 1.25;
            put(Some(half_run), t.centre + t.dir * at);
        }
        if t.arm {
            return;
        }
        if let Some(brace) = self.brace
            && s.finished()
            && pick(s.tile, 7, BRACE_EVERY) == 0
        {
            put(Some(brace), t.centre);
        }
        // Footing, bands and walkway are a tile long each, laid evenly over
        // the tile's core: one on a straight tile, two overlapping on a
        // diagonal, the second a hair higher.
        let works = (t.len - SLACK).ceil().max(1.0) as usize;
        let spread = if works > 1 {
            (t.len - 1.0).max(0.0) / (works as f32 - 1.0)
        } else {
            0.0
        };
        let first = -spread * (works as f32 - 1.0) / 2.0;
        for k in 0..works {
            let at = t.centre + t.dir * (first + spread * k as f32);
            let lift = OVERLAP_LIFT * k as f32;
            for piece in [self.footing, self.bands, self.walkway]
                .into_iter()
                .flatten()
            {
                lay(piece, at, lift);
            }
        }
    }
}

/// The way a kit piece along `dir` faces: its front out of the fort
/// (`out`), or without one the same fixed way for a whole line, whichever
/// way it was drawn. The front, a piece's +x, is `(f.y, -f.x)`.
pub fn facing(dir: Vec2, out: Option<Vec2>) -> Vec2 {
    match out {
        Some(way) => facing_out(dir, way),
        None if forward(dir) => dir,
        None => -dir,
    }
}

/// The way a kit piece along `dir` fronts: `out`, or the fixed way a
/// line with no fort faces (see [`facing`]).
pub fn front(dir: Vec2, out: Option<Vec2>) -> Vec2 {
    out.unwrap_or_else(|| {
        let f = facing(dir, None);
        Vec2::new(f.y, -f.x)
    })
}

/// Of `dir` and its reverse, the one that puts a piece's +x (its front,
/// `(f.y, -f.x)`) on the `out` side.
fn facing_out(dir: Vec2, out: Vec2) -> Vec2 {
    if Vec2::new(dir.y, -dir.x).dot(out) >= 0.0 {
        dir
    } else {
        -dir
    }
}

/// Whether `way` points toward higher x (or straight toward higher y):
/// one of a line's two ways, the same whichever way it was drawn.
fn forward(way: Vec2) -> bool {
    way.x > 1e-3 || (way.x.abs() <= 1e-3 && way.y > 0.0)
}

/// A number below `n` that tile `tile` always gets for its `k`th piece.
pub(crate) fn pick(tile: (i32, i32), k: usize, n: usize) -> usize {
    let mut h = (tile.0 as u32).wrapping_mul(0x9E37_79B1)
        ^ (tile.1 as u32).wrapping_mul(0x85EB_CA77)
        ^ (k as u32).wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 13;
    h as usize % n.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_wall_kit_is_in_the_pack() {
        let models = crate::models::load().unwrap();
        for name in [
            "Palisade",
            "Stone Wall",
            "Bone Fence",
            "Ossuary Wall",
            "Mausoleum Wall",
        ] {
            let kit = WallKit::for_wall(&models, name);
            assert!(kit.is_some(), "{name} has no kit");
        }
        // The Castle Wall is a kit only in its new models.
        assert_eq!(
            WallKit::for_wall(&models, "Castle Wall").is_some(),
            models.by_name("Castle Wall").is_some()
        );
    }

    #[test]
    fn a_wall_tile_has_runs_end_to_end_and_end_posts_where_it_stops() {
        let models = crate::models::load().unwrap();
        let kit = WallKit::for_wall(&models, "Palisade").unwrap();
        let mut s = crate::buildings::footprint_view((5, 5), 1, 1, 0);
        s.built_percent = 100;
        let tile = Tile {
            s: &s,
            centre: Vec2::new(5.5, 5.5),
            dir: Vec2::X,
            len: 1.0,
            out: None,
            ends: [Joint::Stop, Joint::Post],
            arm: false,
            dropped: false,
        };
        let mut out = Vec::new();
        kit.pieces(&tile, &mut out);
        // An end post at the west end (the wall stops), a post at the east
        // joint (this tile's to put), and one run.
        let ends: Vec<_> = out.iter().filter(|p| Some(p.model) == kit.end).collect();
        assert_eq!(ends.len(), 1);
        assert_eq!(ends[0].at, Vec2::new(5.0, 5.5));
        assert_eq!(
            out.iter().filter(|p| kit.runs.contains(&p.model)).count(),
            1
        );
        assert_eq!(out.iter().filter(|p| Some(p.model) == kit.post).count(), 1);
        // A diagonal piece takes a run and a half, not two runs one over
        // the other; a piece a little longer than a tile, just the one.
        for (dir, len, runs, halves) in [
            (Vec2::new(1.0, 1.0), std::f32::consts::SQRT_2, 1, 1),
            (Vec2::new(10.0, 4.0), 1.077, 1, 0),
        ] {
            out.clear();
            let piece = Tile {
                dir: dir.normalize(),
                len,
                ..tile
            };
            kit.pieces(&piece, &mut out);
            let count = |m: &dyn Fn(usize) -> bool| out.iter().filter(|p| m(p.model)).count();
            assert_eq!(count(&|m| kit.runs.contains(&m)), runs, "{dir}");
            assert_eq!(count(&|m| Some(m) == kit.half), halves, "{dir}");
        }
    }

    #[test]
    fn a_wall_made_anew_cracks_then_bares_then_opens() {
        let models = crate::models::load().unwrap();
        for name in ["Stone Wall", "Castle Wall"] {
            // Only in the revamp's packs.
            let Some(kit) = WallKit::remade(&models, name) else {
                continue;
            };
            let worn = kit.worn.unwrap();
            let mut s = crate::buildings::footprint_view((5, 5), 1, 1, 0);
            s.built_percent = 100;
            s.max_hp = 100;
            let mut run_at = |hp| {
                s.hp = hp;
                let tile = Tile {
                    s: &s,
                    centre: Vec2::new(5.5, 5.5),
                    dir: Vec2::X,
                    len: 1.0,
                    out: None,
                    ends: [Joint::Bare, Joint::Post],
                    arm: false,
                    dropped: false,
                };
                let mut out = Vec::new();
                kit.pieces(&tile, &mut out);
                assert_eq!(out.len(), 2, "{name}: a post and a run");
                (out[0].model, out[1].model)
            };
            assert!(kit.runs.contains(&run_at(100).1));
            assert_eq!(run_at(74), (kit.post.unwrap(), worn.cracked));
            assert_eq!(run_at(49), (worn.post, worn.bare));
            assert_eq!(run_at(24), (worn.post, worn.gap));
        }
    }

    #[test]
    fn every_factions_new_walls_and_field_works_are_built_from_their_pieces() {
        let models = crate::models::load().unwrap();
        for name in [
            "Resin Ridge",
            "Chitin Wall",
            "Thorn Bulwark",
            "Light Curtain",
            "Glass Wall",
            "Singing Wall",
            "Spine Stakes",
            "Husk Barricade",
            "Bone Stakes",
            "Coffin Barricade",
            "Shard Stakes",
            "Glass Barricade",
        ] {
            // Only in the revamp's packs.
            if models.by_name(name).is_none() {
                continue;
            }
            let kit = WallKit::for_wall(&models, name);
            let kit = kit.unwrap_or_else(|| panic!("{name} has no kit"));
            assert!(kit.runs.len() > 1, "{name} has one run");
            let choirs = ["Light Curtain", "Glass Wall", "Singing Wall"].contains(&name);
            assert_eq!(kit.dropped.is_some(), choirs, "{name}");
            let mut s = crate::buildings::footprint_view((5, 5), 1, 1, 0);
            s.built_percent = 100;
            let run_with = |dropped| {
                let mut out = Vec::new();
                let tile = Tile {
                    s: &s,
                    centre: Vec2::new(5.5, 5.5),
                    dir: Vec2::X,
                    len: 1.0,
                    out: None,
                    ends: [Joint::Bare; 2],
                    arm: false,
                    dropped,
                };
                kit.pieces(&tile, &mut out);
                assert_eq!(out.len(), 1, "{name}: a run");
                out[0].model
            };
            assert!(kit.runs.contains(&run_with(false)));
            // Without its power a Choir wall stands open; no other changes.
            let open = run_with(true);
            assert_eq!(Some(open) == kit.dropped, choirs, "{name}");
        }
        // Names are cut to the pack's length.
        assert_eq!(
            look_name("Thorn Bulwark", "Partial Gap"),
            "Thorn Bulwar Partial Gap"
        );
        assert_eq!(
            look_name("Castle Wall", "Battlements Lost"),
            "Castle Battlements Lost"
        );
    }

    #[test]
    fn posts_stand_only_where_the_joints_say() {
        let models = crate::models::load().unwrap();
        let kit = WallKit::for_wall(&models, "Palisade").unwrap();
        let mut s = crate::buildings::footprint_view((5, 5), 1, 1, 0);
        s.built_percent = 100;
        let count = |ends: [Joint; 2], arm: bool| {
            let tile = Tile {
                s: &s,
                centre: Vec2::new(5.5, 5.5),
                dir: Vec2::X,
                len: 1.0,
                out: None,
                ends,
                arm,
                dropped: false,
            };
            let mut out = Vec::new();
            kit.pieces(&tile, &mut out);
            let n = |m: Option<usize>| out.iter().filter(|p| Some(p.model) == m).count();
            (n(kit.end), n(kit.post), out.len())
        };
        // A middle tile whose neighbours put the posts shows its run alone.
        let bare = count([Joint::Bare, Joint::Bare], false);
        assert_eq!((bare.0, bare.1), (0, 0));
        assert_eq!(count([Joint::Post, Joint::Stop], false), (1, 1, bare.2 + 2));
        // An arm doubles no brace.
        assert!(count([Joint::Bare, Joint::Bare], true).2 <= bare.2);
    }

    #[test]
    fn the_front_faces_out_of_the_fort_whichever_way_the_wall_was_drawn() {
        for dir in [Vec2::X, Vec2::NEG_X] {
            // The fort lies to the north (-y): out is south.
            let f = facing(dir, Some(Vec2::Y));
            assert_eq!(Vec2::new(f.y, -f.x), Vec2::Y, "{dir}");
        }
        // Without a fort, both ways of drawing face the same way.
        assert_eq!(facing(Vec2::X, None), facing(Vec2::NEG_X, None));
    }

    #[test]
    fn a_stone_wall_has_a_walk_fronts_outward_and_never_burns() {
        let models = crate::models::load().unwrap();
        let kit = WallKit::for_wall(&models, "Stone Wall").unwrap();
        assert!(kit.walk().is_some());
        let palisade = WallKit::for_wall(&models, "Palisade").unwrap();
        assert!(palisade.walk().is_none());
        // The wall made anew has its footing, bands and walk in its runs.
        let works = usize::from(kit.worn.is_none());
        let mut s = crate::buildings::footprint_view((5, 5), 1, 1, 0);
        s.built_percent = 100;
        let mut hurt = s;
        hurt.hp = s.max_hp / 10;
        let tile = Tile {
            s: &s,
            centre: Vec2::new(5.5, 5.5),
            dir: Vec2::X,
            len: 1.0,
            out: Some(Vec2::Y),
            ends: [Joint::Bare; 2],
            arm: false,
            dropped: false,
        };
        let mut out = Vec::new();
        kit.pieces(&tile, &mut out);
        let has = |m: Option<usize>| out.iter().filter(|p| Some(p.model) == m).count();
        assert_eq!(has(kit.walkway), works);
        assert_eq!(has(kit.footing), works);
        assert_eq!(has(kit.bands), works);
        assert_eq!(has(kit.brace), 0);
        // Every piece's front faces out.
        assert!(
            out.iter()
                .all(|p| Vec2::new(p.facing.y, -p.facing.x) == Vec2::Y)
        );
        // Badly hurt it shows broken runs, not burnt ones.
        out.clear();
        kit.pieces(&Tile { s: &hurt, ..tile }, &mut out);
        let broken = kit.worn.map_or(kit.broken, |w| w.gap);
        assert!(out.iter().any(|p| p.model == broken));
        // A diagonal tile takes two walkways, the second a hair higher.
        out.clear();
        let diagonal = Tile {
            dir: Vec2::new(1.0, 1.0).normalize(),
            len: std::f32::consts::SQRT_2,
            ..tile
        };
        kit.pieces(&diagonal, &mut out);
        let walks: Vec<_> = out
            .iter()
            .filter(|p| Some(p.model) == kit.walkway)
            .collect();
        assert_eq!(walks.len(), 2 * works);
        assert!(walks.windows(2).all(|w| w[1].lift > w[0].lift));
    }
}
