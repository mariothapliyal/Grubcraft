//! The launch maps in real use (docs/47-the-reach-lives.md, stage 7): Hollow
//! Lung and Marrowfen, presets of grown Conquest land, made as the lobby
//! makes them at Medium and Large, for two, three and four players.
//!
//! - **Hollow Lung.** The Heart stands in the middle, on a floor well below
//!   a ring of four Shrines on the bowl's rim, and every start is outside
//!   the rim, on the slope.
//! - **Marrowfen.** Low ground, wetter than a normal grown map (more fen and
//!   bog, fords on its rivers), with fewer Grub seeps than Marrow veins and
//!   more Bile Toad camps than a normal grown map.
//! - **For armies.** On both maps every start the players take, the Heart
//!   and every Shrine are joined by ground a big formation (nine tiles
//!   across) can march over, and the bowl's rim can be walked right round.

use gc_map::def::Land;
use gc_map::grown::conquest_rerolls;
use gc_map::grown::preset::{
    BIG_FORMATION_TILES, Formations, formation_targets, map_formations, rim_radius,
};
use gc_map::grown::{Habitat, Preset};
use gc_map::{Ground, Kind, Map};
use gc_ui::lobby::MapSize;

use super::arena::Real;
use super::{Report, Scenario};
use crate::conquest;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "launch_maps",
    about: "Hollow Lung's bowl, Heart and rim Shrines and Marrowfen's low wet ground, Marrow veins and toad camps, at two to four players; big formations reach every start",
    budget_ms: 60_000,
    run,
};

const SEED: u64 = 0x1a4c;

/// A map with its ground worked out once for every question put to it.
struct Made {
    map: Map,
    ground: Vec<Ground>,
    walk: Vec<bool>,
    formations: Formations,
}

impl Made {
    fn new(map: Map) -> Made {
        let ground = map.tile_ground(&map.nav_costs());
        let walk = map.standable(&ground);
        let formations = map_formations(&map, &walk).expect("a Conquest map has starts");
        Made {
            map,
            ground,
            walk,
            formations,
        }
    }

    /// Tiles of ford on the map's rivers.
    fn fords(&self) -> usize {
        self.ground.iter().filter(|&&g| g == Ground::Ford).count()
    }

    /// How wide a formation can march between the starts `players` take,
    /// the Heart and every Shrine (tiles across, up to 17); every player
    /// count starts from the first start, so one flood answers them all.
    fn width(&self, players: usize) -> i32 {
        let starts = conquest::player_starts(&self.map, players);
        let targets = formation_targets(&self.map.objects, Some(&starts));
        self.formations.width_to(&targets)
    }

    /// The share of points round the rim, at its radius from the middle,
    /// that a regiment can stand on.
    fn rim_walked(&self) -> f32 {
        let n = self.map.tiles as i32;
        let r = f64::from(rim_radius(n as usize));
        let c = f64::from(n - 1) / 2.0;
        let samples = 360;
        let on = (0..samples)
            .filter(|&k| {
                let a = f64::from(k) * std::f64::consts::TAU / f64::from(samples);
                let p = (
                    (c + r * a.cos()).round() as i32,
                    (c + r * a.sin()).round() as i32,
                );
                self.walk[(p.1 * n + p.0) as usize]
            })
            .count();
        on as f32 / samples as f32
    }
}

/// A tile's height over the water, in tiles.
fn height(map: &Map, p: (i32, i32)) -> f32 {
    let i = (p.1 * map.tiles as i32 + p.0) as usize;
    (f32::from(map.heights[i]) - f32::from(map.water)) / 256.0
}

fn count(map: &Map, kind: Kind) -> usize {
    map.objects_of(kind).count()
}

/// The share of the map's tiles (0 to 1) that `of` says yes to.
fn share(map: &Map, of: impl Fn(usize) -> bool) -> f32 {
    let n = (map.tiles * map.tiles) as usize;
    (0..n).filter(|&i| of(i)).count() as f32 / n as f32
}

fn fen(map: &Map) -> f32 {
    share(map, |i| Land::from_u8(map.land[i]) == Land::Fen)
}

fn bog(map: &Map) -> f32 {
    let wet = [Habitat::PeatBog as u8, Habitat::AlderCarr as u8];
    share(map, |i| wet.contains(&map.habitat[i]))
}

fn distance(a: (i32, i32), b: (i32, i32)) -> f32 {
    (((a.0 - b.0).pow(2) + (a.1 - b.1).pow(2)) as f32).sqrt()
}

fn run(real: &Real, report: &mut Report) {
    for size in [MapSize::Medium, MapSize::Large] {
        let tiles = size.conquest_tiles();
        let tag = format!("{size:?}");
        let normal = Made::new(conquest::make_map(
            gc_ui::lobby::DEFAULT_CONQUEST_MAP,
            tiles,
            SEED,
        ));
        for preset in Preset::LAUNCH {
            let name = preset.name();
            // How many seeds the map's making passed over (none falling
            // back on Classic land).
            let def = gc_map::grown::describe_conquest_preset(
                tiles as i32,
                SEED,
                gc_map::wilds::Wildness::ALL[0],
                preset,
            )
            .expect("a size the map comes in");
            // (What `conquest::make_map` makes for the lobby's choice.)
            let made = Made::new(Map::from_def(&def));
            let rerolls = conquest_rerolls(&def, SEED);
            report.metric(
                format!("{name} {tag}: seeds passed over before its land was fit to play"),
                rerolls.map_or("fell back on Classic land".into(), |k| k.to_string()),
            );
            report.check(
                format!("{name} {tag}: made from its own grown land"),
                rerolls.is_some(),
            );
            match preset {
                Preset::HollowLung => hollow_lung(report, &tag, &made),
                _ => marrowfen(report, real, &tag, &made, &normal),
            }
            for players in 2..=4 {
                let w = made.width(players);
                report.metric(
                    format!("{name} {tag}, {players} players: widest formation joining the starts, Heart and Shrines, tiles"),
                    w,
                );
                report.check(
                    format!("{name} {tag}: a big formation joins {players} players' starts, the Heart and the Shrines"),
                    w >= BIG_FORMATION_TILES,
                );
            }
        }
    }
}

fn hollow_lung(report: &mut Report, tag: &str, made: &Made) {
    let map = &made.map;
    let n = map.tiles as i32;
    let mid = (n / 2, n / 2);
    let rim = rim_radius(n as usize) as f32;
    let heart: Vec<_> = map.objects_of(Kind::Heart).map(|o| o.at).collect();
    report.check(
        format!("Hollow Lung {tag}: the Heart is in the middle"),
        heart.len() == 1 && distance(heart[0], mid) <= 2.0,
    );
    let shrines: Vec<_> = map.objects_of(Kind::Shrine).map(|o| o.at).collect();
    report.check(
        format!("Hollow Lung {tag}: four Shrines"),
        shrines.len() == 4,
    );
    let on_rim = shrines
        .iter()
        .all(|&s| (distance(s, mid) - rim).abs() <= 0.25 * rim);
    report.check(
        format!("Hollow Lung {tag}: the Shrines stand on the rim"),
        on_rim,
    );
    let starts: Vec<_> = map.objects_of(Kind::Start).map(|o| o.at).collect();
    let nearest = starts
        .iter()
        .map(|&s| distance(s, mid))
        .fold(f32::MAX, f32::min);
    report.check(
        format!("Hollow Lung {tag}: the starts are outside the rim"),
        nearest > 1.4 * rim,
    );
    let floor = heart.first().map_or(0.0, |&h| height(map, h));
    let top = shrines
        .iter()
        .map(|&s| height(map, s))
        .fold(f32::MAX, f32::min);
    let outer = starts.iter().map(|&s| height(map, s)).fold(0.0, f32::max);
    report.check(
        format!("Hollow Lung {tag}: the Shrines stand at least 3 tiles over the Heart"),
        top >= floor + 3.0,
    );
    report.check(
        format!("Hollow Lung {tag}: the starts are on the slope, below the rim"),
        outer < top,
    );
    let walked = made.rim_walked();
    report.check(
        format!("Hollow Lung {tag}: the rim is walkable almost all the way round"),
        walked >= 0.9,
    );
    report.metric(
        format!("Hollow Lung {tag}: rim radius, nearest start from the middle, tiles"),
        format!("{rim:.0} / {nearest:.0}"),
    );
    report.metric(
        format!("Hollow Lung {tag}: Heart, lowest Shrine and highest start over the water, tiles"),
        format!("{floor:.1} / {top:.1} / {outer:.1}"),
    );
    report.metric(
        format!("Hollow Lung {tag}: share of the rim a regiment can stand on"),
        format!("{:.0}%", walked * 100.0),
    );
}

fn marrowfen(report: &mut Report, real: &Real, tag: &str, made: &Made, normals: &Made) {
    let (map, normal) = (&made.map, &normals.map);
    let (seeps, veins) = (count(map, Kind::GrubSeep), count(map, Kind::MarrowVein));
    let (n_seeps, n_veins) = (
        count(normal, Kind::GrubSeep),
        count(normal, Kind::MarrowVein),
    );
    report.metric(
        format!("Marrowfen {tag}: Grub seeps, Marrow veins (a normal grown map's)"),
        format!("{seeps}, {veins} ({n_seeps}, {n_veins})"),
    );
    report.check(
        format!("Marrowfen {tag}: fewer Grub seeps than Marrow veins"),
        seeps < veins,
    );
    report.check(
        format!("Marrowfen {tag}: fewer seeps and more veins than a normal grown map"),
        seeps < n_seeps && veins > n_veins,
    );
    let toads = |m: &Map| {
        let data = &real.data;
        let id = crate::creeps::creep_id(data, crate::creeps::BILE_TOADS);
        let camps = crate::creeps::camps_of(data, m);
        let with = camps
            .iter()
            .filter(|c| c.creeps.iter().flatten().any(|&u| Some(u) == id))
            .count();
        (with, camps.len())
    };
    let ((t, all), (nt, nall)) = (toads(map), toads(normal));
    report.metric(
        format!("Marrowfen {tag}: camps with Bile Toads, camps (a normal grown map's)"),
        format!("{t}, {all} ({nt}, {nall})"),
    );
    report.check(
        format!("Marrowfen {tag}: more Bile Toad camps than a normal grown map"),
        t > nt,
    );
    let (f, b, nf, nb) = (fen(map), bog(map), fen(normal), bog(normal));
    report.metric(
        format!("Marrowfen {tag}: fen, bog share of the map (a normal grown map's)"),
        format!(
            "{:.0}%, {:.0}% ({:.0}%, {:.0}%)",
            f * 100.0,
            b * 100.0,
            nf * 100.0,
            nb * 100.0
        ),
    );
    report.check(
        format!("Marrowfen {tag}: wetter than a normal grown map (more fen and more bog)"),
        f > nf && b > nb,
    );
    let normal_fords = normals.fords();
    let ford = made.fords();
    report.metric(
        format!("Marrowfen {tag}: ford tiles (a normal grown map's)"),
        format!("{ford} ({})", normal_fords),
    );
    report.check(format!("Marrowfen {tag}: it has fords"), ford >= 20);
    let low = |m: &Map| {
        let n = m.tiles as i32;
        let mut sum = 0.0;
        let mut k = 0;
        for y in (0..n).step_by(8) {
            for x in (0..n).step_by(8) {
                sum += height(m, (x, y));
                k += 1;
            }
        }
        sum / k as f32
    };
    let (l, nl) = (low(map), low(normal));
    report.metric(
        format!("Marrowfen {tag}: mean height over the water, tiles (a normal grown map's)"),
        format!("{l:.2} ({nl:.2})"),
    );
    report.check(format!("Marrowfen {tag}: lower ground"), l < nl);
}
