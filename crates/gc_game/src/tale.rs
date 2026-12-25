//! What the war scroll says (docs/54-war-scroll.md): the match's chronicle,
//! map and verdict told as a tale, and which moments of it are painted.

use gc_ai::Faction;
use gc_map::Map;
use gc_match::battle::{Party, party_name};
use gc_match::chronicle::{Battle, Chronicle, What};
use gc_scroll::{Hero, Land, Leaf, Lost, March, Mark, Photo, Tale, Weave};
use gc_sim::structures::Role;
use gc_sim::{PlayerId, RegimentHandle, TICKS_PER_SECOND, Verdict, Win, World};
use glam::Vec2;

use crate::convert::from_fx_vec;
use crate::river_watch::capitalised as cap;
use crate::{buildings, hamlet_marks, river_watch};

/// The most battles a scroll tells of: the biggest.
pub(crate) const MOST_BATTLES: usize = 5;
/// The most lines under "What Else Befell".
const MOST_CHANCES: usize = 6;
/// The map's picture is painted from so many samples a side.
const LAND_SIDE: usize = 512;
/// A battle this near a player's hall is fought at it, in tiles.
const AT_TOWN: f32 = 34.0;

/// A moment to photograph.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub tick: u32,
    pub at: Vec2,
    pub regiments: Vec<RegimentHandle>,
    /// A wide view of the field, for the end.
    pub wide: bool,
}

/// What the tale is told from.
pub struct Source<'a> {
    pub chronicle: &'a Chronicle,
    /// The world as it stands at the end.
    pub world: &'a World,
    pub map: &'a Map,
    pub parties: &'a [Party],
    pub units: &'a [String],
    pub buildings: &'a buildings::Table,
    /// Whether this machine's player won, if one played.
    pub won: Option<bool>,
    pub me: Option<PlayerId>,
    /// The portrait atlas: its size and pixels.
    pub portraits: Option<((u32, u32), Vec<u8>)>,
    /// Whether the moments can be photographed.
    pub pictured: bool,
}

const ONES: [&str; 20] = [
    "no",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

/// "one hundred and eighty-four".
pub fn number(n: u32) -> String {
    let low = |n: u32| match n {
        0..20 => ONES[n as usize].to_string(),
        _ if n.is_multiple_of(10) => TENS[(n / 10) as usize].to_string(),
        _ => format!("{}-{}", TENS[(n / 10) as usize], ONES[(n % 10) as usize]),
    };
    match n {
        0..100 => low(n),
        100..1000 if n.is_multiple_of(100) => format!("{} hundred", low(n / 100)),
        100..1000 => format!("{} hundred and {}", low(n / 100), low(n % 100)),
        1000..100_000 => {
            let rest = n % 1000;
            let thousands = format!("{} thousand", low(n / 1000));
            match rest {
                0 => thousands,
                1..100 => format!("{thousands} and {}", low(rest)),
                _ => format!("{thousands}, {}", number(rest)),
            }
        }
        _ => n.to_string(),
    }
}

/// "seventh", "twenty-first".
fn ordinal(n: u32) -> String {
    let words = number(n);
    let cut = words.rfind(['-', ' ']).map_or(0, |i| i + 1);
    let (head, last) = words.split_at(cut);
    let last = match last {
        "one" => "first".to_string(),
        "two" => "second".to_string(),
        "three" => "third".to_string(),
        "five" => "fifth".to_string(),
        "eight" => "eighth".to_string(),
        "nine" => "ninth".to_string(),
        "twelve" => "twelfth".to_string(),
        w => match w.strip_suffix('y') {
            Some(stem) => format!("{stem}ieth"),
            None => format!("{w}th"),
        },
    };
    format!("{head}{last}")
}

fn count(n: u32, one: &str, many: &str) -> String {
    format!("{} {}", number(n), if n == 1 { one } else { many })
}

/// "once", "twice", "five times".
fn times(n: u32) -> String {
    match n {
        1 => "once".into(),
        2 => "twice".into(),
        _ => format!("{} times", number(n)),
    }
}

/// "Mario", "Mario and Luigi", "Mario, Luigi and Wario".
fn list(names: &[String]) -> String {
    crate::post_game::join_names(names)
}

/// "the seventh minute".
fn minute(tick: u32) -> String {
    format!("the {} minute", ordinal(tick / (60 * TICKS_PER_SECOND) + 1))
}

/// "Brackwater" of "the Brackwater".
fn bare(name: &str) -> &str {
    name.trim_start_matches("the ")
}

/// A span of time: "forty seconds", "three minutes".
fn span(ticks: u32) -> String {
    let secs = ticks / TICKS_PER_SECOND;
    match secs {
        0..=9 => "a few moments".into(),
        10..=80 => count((secs + 5) / 10 * 10, "second", "seconds"),
        _ => count((secs + 30) / 60, "minute", "minutes"),
    }
}

/// What the scroll calls each side: the name of a player ("Mario" of "Red
/// (Mario)"); a computer player goes by its people, "the Brood", and by its
/// colour where two would share a name.
pub fn names(parties: &[Party], players: usize) -> Vec<String> {
    let parts = |p: usize| {
        let whole = party_name(parties, p as PlayerId);
        let (colour, name) = match whole.split_once(" (") {
            Some((c, n)) => (c.to_string(), n.trim_end_matches(')').to_string()),
            None => (whole.clone(), String::new()),
        };
        let machine = name
            .strip_prefix("AI ")
            .is_some_and(|n| n.parse::<u32>().is_ok());
        let people = parties.get(p).and_then(|p| p.faction).map(Faction::name);
        match people {
            Some(f) if machine || name.is_empty() => {
                (format!("the {f}"), format!("the {colour} {f}"))
            }
            None if machine || name.is_empty() => {
                let host = format!("the {} host", colour.to_lowercase());
                (host.clone(), host)
            }
            _ => (name.clone(), format!("{colour} {name}")),
        }
    };
    let all: Vec<_> = (0..players).map(parts).collect();
    (all.iter())
        .map(|(name, full)| {
            let shared = all.iter().filter(|(n, _)| n == name).count() > 1;
            if shared { full.clone() } else { name.clone() }
        })
        .collect()
}

/// Where something was fought.
#[derive(Clone, Debug, PartialEq)]
enum Place {
    Town(PlayerId),
    Hamlet(String),
    River(String),
    Woods,
    Heights,
    Open,
}

struct Teller<'a> {
    s: &'a Source<'a>,
    names: Vec<String>,
    /// Each player's hall, where it first stood.
    halls: Vec<Option<Vec2>>,
    seed: u32,
    end: u32,
}

impl Teller<'_> {
    fn name(&self, p: PlayerId) -> String {
        self.names
            .get(usize::from(p))
            .cloned()
            .unwrap_or_else(|| match p {
                gc_sim::TITAN_SPAWN => "the Titan-spawn".into(),
                _ => "the Grubfolk".into(),
            })
    }

    /// One of `ways` of saying it, the same each time for `k`.
    fn pick(&self, k: u32, ways: usize) -> usize {
        let h = (self.seed ^ k.wrapping_mul(0x9E37_79B9)).wrapping_mul(0x85EB_CA6B);
        (h >> 13) as usize % ways
    }

    fn say<'t>(&self, k: u32, ways: &[&'t str]) -> &'t str {
        ways[self.pick(k, ways.len())]
    }

    fn place(&self, at: Vec2) -> Place {
        let map = self.s.map;
        let near_hall = (self.halls.iter().enumerate())
            .filter_map(|(p, h)| Some((p, h.as_ref()?.distance(at))))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((p, d)) = near_hall
            && d < AT_TOWN
        {
            return Place::Town(p as PlayerId);
        }
        let hamlet = (self.s.world.hamlets().enumerate())
            .map(|(k, h)| (k, h.kind, from_fx_vec(h.at).distance(at)))
            .min_by(|a, b| a.2.total_cmp(&b.2));
        if let Some((k, kind, d)) = hamlet
            && d < 20.0
        {
            let name = hamlet_marks::hamlet_name(k, kind);
            return Place::Hamlet(name.replace("The Great", "the Great"));
        }
        // The nearest river, looked for in rings.
        let rivers = self.s.world.flood().rivers();
        let mut river = None;
        'rings: for r in (0..=16).step_by(4) {
            for k in 0..16 {
                let p = at + Vec2::from_angle(k as f32 * std::f32::consts::TAU / 16.0) * r as f32;
                if let Some(s) = rivers.stretch_at(p.x as i32, p.y as i32) {
                    river = Some(rivers.reading(s, 0).river);
                    break 'rings;
                }
            }
        }
        if let Some(r) = river {
            return Place::River(river_watch::name_of(rivers, usize::from(r)));
        }
        let tile = |d: Vec2| {
            let p = (at + d).clamp(Vec2::ZERO, Vec2::splat(map.tiles as f32 - 1.0));
            p.y as usize * map.tiles as usize + p.x as usize
        };
        let around = || (0..24).map(|k| Vec2::from_angle(k as f32 * 2.4) * (2.0 + 0.45 * k as f32));
        let wooded = around().filter(|&d| map.is_wood(tile(d))).count();
        if wooded >= 9 {
            return Place::Woods;
        }
        let here = map.height_at(at.x, at.y);
        let mean = (0..24)
            .map(|k| {
                let p = at + Vec2::from_angle(k as f32 * 2.4) * (24.0 + 2.0 * k as f32);
                let p = p.clamp(Vec2::ZERO, Vec2::splat(map.tiles as f32 - 1.0));
                map.height_at(p.x, p.y)
            })
            .sum::<f32>()
            / 24.0;
        if here > mean + 1.4 {
            Place::Heights
        } else {
            Place::Open
        }
    }

    /// "by the Brackwater".
    fn by(&self, place: &Place) -> String {
        match place {
            Place::Town(p) => format!("before the halls of {}", self.name(*p)),
            Place::Hamlet(h) => format!("by {h}"),
            Place::River(r) => format!("on the banks of {r}"),
            Place::Woods => "under the trees".into(),
            Place::Heights => "on the high ground".into(),
            Place::Open => "in the open".into(),
        }
    }

    /// Every side in a battle, those that lost most first.
    fn sides(&self, b: &Battle) -> Vec<(PlayerId, u32)> {
        let mut sides: Vec<(PlayerId, u32)> =
            b.sides().map(|p| (p, b.lost[usize::from(p)])).collect();
        for d in self.s.chronicle.deeds() {
            if d.kills > 0
                && b.regiments.contains(&d.regiment)
                && sides.iter().all(|s| s.0 != d.owner)
            {
                sides.push((d.owner, 0));
            }
        }
        sides.sort_by_key(|s| std::cmp::Reverse(s.1));
        sides
    }

    fn heading(&self, k: usize, b: &Battle, place: &Place, said: &[String]) -> String {
        let last = b.last + 60 * TICKS_PER_SECOND >= self.end;
        let k = k as u32;
        let first = match place {
            Place::Town(p) if last => format!("The Last Stand of {}", self.name(*p)),
            Place::Town(p) => match self.pick(k, 2) {
                0 => format!("The Storm on {}", self.name(*p)),
                _ => format!("At the Gates of {}", self.name(*p)),
            },
            Place::Hamlet(h) => format!("The Fight for {h}"),
            Place::River(r) => match self.pick(k, 3) {
                0 => format!("The Battle of the {}", bare(r)),
                1 => format!("Blood on the {}", bare(r)),
                _ => format!("The Crossing of the {}", bare(r)),
            },
            Place::Woods => self
                .say(k, &["The Battle Under the Trees", "The Fight in the Woods"])
                .into(),
            Place::Heights => self
                .say(k, &["The Battle of the Heights", "The Taking of the Hill"])
                .into(),
            Place::Open => self
                .say(k, &["The Battle of the Plain", "The Meeting in the Field"])
                .into(),
        };
        if !said.contains(&first) {
            return first;
        }
        // Fought over again.
        for n in ["Second", "Third", "Fourth", "Fifth"] {
            let again = match first.strip_prefix("The ") {
                Some(rest) => format!("The {n} {rest}"),
                None => format!("{first}, the {n} Time"),
            };
            if !said.contains(&again) {
                return again;
            }
        }
        first
    }

    /// The words under one battle.
    fn battle(&self, k: usize, b: &Battle, place: &Place) -> String {
        let k = k as u32;
        let sides = self.sides(b);
        let name = |p: PlayerId| self.name(p);
        let mut out = Vec::new();
        let who: Vec<String> = sides.iter().map(|s| name(s.0)).collect();
        // Who came, and to where.
        let by = self.by(place);
        // (An ally at the hall came to help.)
        let foes: Vec<String> = match place {
            Place::Town(home) => (sides.iter().map(|s| s.0))
                .filter(|&p| self.s.world.hostile(p, *home))
                .map(name)
                .collect(),
            _ => Vec::new(),
        };
        out.push(match place {
            Place::Town(home) if !foes.is_empty() => {
                let host = name(*home);
                match self.pick(k, 2) {
                    0 => format!(
                        "{} carried the war to the halls of {host}.",
                        cap(&list(&foes))
                    ),
                    _ => format!(
                        "The war came home to {host}, and {} brought it.",
                        list(&foes)
                    ),
                }
            }
            _ if who.len() > 1 => match self.pick(k, 3) {
                0 => format!("{} met {by}.", cap(&list(&who))),
                1 => format!("{} came to blows {by}.", cap(&list(&who))),
                _ => format!("Here {by} the armies of {} found each other.", list(&who)),
            },
            _ => format!("There was slaughter {by}."),
        });
        // How long, and at what cost.
        let long = span(b.last.saturating_sub(b.first));
        let killed = b.killed();
        let worst = b.fury;
        out.push(match self.pick(k + 31, 2) {
            0 => format!(
                "They fought for {long}, and {} never left the field.",
                count(killed, "soldier", "soldiers")
            ),
            _ => format!("It lasted {long} and cost {} lives.", number(killed)),
        });
        if worst.killed >= 12 {
            out.push(format!(
                "At its worst {} fell in {} seconds{}.",
                number(worst.killed),
                number(gc_match::chronicle::FURY_SECS),
                if self.s.pictured {
                    ", and that is the moment painted here"
                } else {
                    ""
                }
            ));
        }
        if let [(loser, most), .., (winner, least)] = sides[..] {
            if most >= least.saturating_mul(3).max(12) {
                out.push(if least == 0 {
                    format!(
                        "It was no contest: {} lost {} and {} not one.",
                        name(loser),
                        number(most),
                        name(winner)
                    )
                } else {
                    format!(
                        "{} paid the most for it, {} dead to the {} of {}.",
                        cap(&name(loser)),
                        number(most),
                        number(least),
                        name(winner)
                    )
                });
            } else if most * 10 <= least * 12 {
                out.push(format!(
                    "Neither had the better of it: {} dead of {} and {} of {}.",
                    number(most),
                    name(loser),
                    number(least),
                    name(winner)
                ));
            } else {
                let each: Vec<String> = (sides.iter().filter(|s| s.1 > 0))
                    .map(|&(p, n)| format!("{} {}", name(p), number(n)))
                    .collect();
                out.push(format!("The dead were counted: {}.", list(&each)));
            }
        }
        // Whom it finished.
        let near = |at: Vec2, tick: u32| {
            (b.first..=b.last + 2 * TICKS_PER_SECOND).contains(&tick)
                && at.distance(b.centre) <= b.reach + 24.0
        };
        let gone = (self.s.chronicle.fallen().iter())
            .filter(|f| near(f.at, f.tick))
            .count() as u32;
        if gone > 0 {
            out.push(format!(
                "{} died in it to the last soldier.",
                cap(&count(gone, "regiment", "regiments"))
            ));
        }
        for h in self.s.chronicle.happenings() {
            if let What::HeroFell { owner, unit } = h.what
                && near(h.at, h.tick)
            {
                out.push(format!("{} of {} fell there.", self.the(unit), name(owner)));
                break;
            }
        }
        out.join(" ")
    }

    fn unit(&self, unit: gc_sim::UnitId) -> String {
        (self.s.units.get(usize::from(unit))).map_or_else(|| "a regiment".into(), Clone::clone)
    }

    /// "The Yari Ashigaru"; heroes are called "The Ronin" already.
    fn the(&self, unit: gc_sim::UnitId) -> String {
        let name = self.unit(unit);
        if name.starts_with("The ") {
            name
        } else {
            format!("The {name}")
        }
    }

    /// How the match was decided, with the winners' and losers' names.
    fn ending(&self, verdict: Option<Verdict>, won: &[String], lost: &[String]) -> String {
        let (victors, beaten) = (cap(&list(won)), list(lost));
        let when = verdict.map(|v| minute(v.tick)).unwrap_or_default();
        let Some(v) = verdict else {
            return "Here the tale breaks off. The field was left before it was won, and nobody \
                    can say how it would have gone."
                .into();
        };
        let how = match v.by {
            Win::Field => format!(
                "In {when} there was nobody left to stand against {}. {victors} held the field, \
                 and {beaten} had lost it.",
                list(won)
            ),
            Win::Annihilation => format!(
                "In {when} the last hall of {beaten} came down, and with it the war. {victors} \
                 stood alone on the land they had fought for."
            ),
            Win::Heart => format!(
                "In {when} the Titan's Heart beat for {}. {victors} had held it long enough, and \
                 {beaten} came too late to take it back.",
                list(won)
            ),
            Win::Draw => format!(
                "In {when} they brought each other down together. Nobody was left to claim the \
                 land, so it belongs to the crows."
            ),
            Win::Surrender => format!(
                "In {when} {beaten} laid down their arms. {victors} took the field without \
                 another blow."
            ),
            Win::Keep => format!(
                "In {when} the keep was taken. {victors} stood in its hall, and {beaten} had no \
                 wall left to stand behind."
            ),
            Win::Clock => format!(
                "In {when} the besiegers' time ran out. The keep still stood, and {victors} still \
                 stood in it. {} went home with nothing.",
                cap(&beaten)
            ),
        };
        let standing = (self.s.world.regiments.iter())
            .filter(|r| {
                !self.s.world.is_worker(r.handle)
                    && usize::from(r.owner) < self.names.len()
                    && won.contains(&self.name(r.owner))
            })
            .count() as u32;
        if v.by == Win::Draw || standing == 0 {
            how
        } else {
            format!(
                "{how} {} still followed {} banners when it was over.",
                cap(&count(standing, "regiment", "regiments")),
                if won.len() == 1 {
                    "the winner's"
                } else {
                    "the winners'"
                }
            )
        }
    }
}

/// The hour in words, for `day` a fraction of a day.
fn hour(day: f32) -> &'static str {
    match (day * 24.0) as u32 {
        0..=3 => "in the dead of night",
        4..=6 => "as the sun came up",
        7..=10 => "on a fine morning",
        11..=13 => "at noon",
        14..=16 => "in the long afternoon",
        17..=19 => "as the light was going",
        _ => "after dark",
    }
}

/// The land as the scroll's map is painted from it.
fn land(map: &Map) -> Land {
    let tiles = map.tiles as f32;
    let per = tiles / LAND_SIDE as f32;
    let spots = || {
        (0..LAND_SIDE * LAND_SIDE).map(move |k| {
            let at = |i: usize| (i as f32 + 0.5) * per;
            (at(k % LAND_SIDE), at(k / LAND_SIDE))
        })
    };
    let height: Vec<f32> = spots().map(|(x, y)| map.height_at(x, y)).collect();
    let water = (spots().zip(&height))
        .map(|((x, y), h)| (map.water_at(x, y) - h).max(0.0))
        .collect();
    let wood = spots()
        .map(|(x, y)| {
            let tile = y as usize * map.tiles as usize + x as usize;
            u8::from(map.is_wood(tile))
        })
        .collect();
    Land {
        side: LAND_SIDE,
        height,
        water,
        wood,
        tiles,
    }
}

/// A unit's picture out of the atlas.
fn portrait(atlas: &((u32, u32), Vec<u8>), name: &str) -> Option<Photo> {
    let cell = usize::from(gc_ui::portraits::cell(name)?);
    let ((width, _), rgba) = atlas;
    let width = *width as usize;
    let side = gc_render::PORTRAIT_SIDE as usize;
    let across = width / side;
    let (x, y) = (cell % across * side, cell / across * side);
    let mut out = Vec::with_capacity(side * side * 4);
    for row in 0..side {
        let from = ((y + row) * width + x) * 4;
        out.extend_from_slice(rgba.get(from..from + side * 4)?);
    }
    Some(Photo {
        width: side,
        height: side,
        rgba: out,
        ..Photo::default()
    })
}

/// The way each army went: its biggest gathering, sample by sample, without
/// the dithering.
fn march(chronicle: &Chronicle, p: usize, tiles: f32) -> Vec<Vec2> {
    let mut way: Vec<Vec2> = Vec::new();
    for at in chronicle.samples.iter().filter_map(|s| s.army_at[p]) {
        if way.last().is_none_or(|l| l.distance(at) > tiles * 0.035) {
            way.push(at);
        }
    }
    // Thinned to what a brush can follow.
    let every = way.len().div_ceil(48).max(1);
    let last = way.last().copied();
    let mut way: Vec<Vec2> = way.into_iter().step_by(every).collect();
    if way.last().copied() != last {
        way.extend(last);
    }
    way.into_iter().map(|at| at / tiles).collect()
}

/// What a Siege decided `by` this is called; `held` if its defenders won.
fn siege_title(by: Option<Win>, held: bool) -> &'static str {
    match by {
        None | Some(Win::Draw) => "The Siege",
        Some(_) if held => "The Keep That Held",
        Some(Win::Surrender) => "The Keep That Yielded",
        Some(_) => "The Keep That Fell",
    }
}

/// The tale of a match, and the moments to paint: one for each battle told
/// of, then the end.
pub fn tell(s: &Source) -> (Tale, Vec<Shot>) {
    let players = s.chronicle.players();
    let verdict = s.world.verdict();
    let end = verdict.map_or(s.world.tick_count(), |v| v.tick);
    let tiles = s.map.tiles as f32;
    let is_main =
        |b: u16| (s.buildings.stats.get(usize::from(b))).is_some_and(|b| b.role == Role::Main);

    // Where each player lived: a hall that stands or fell, or where the army
    // first stood.
    let mut halls: Vec<Option<Vec2>> = vec![None; players];
    for h in s.chronicle.happenings() {
        if let What::BuildingFell { owner, building } = h.what
            && is_main(building)
        {
            halls[usize::from(owner)].get_or_insert(h.at);
        }
    }
    for b in (s.world.structures().into_iter()).flat_map(gc_sim::Structures::iter) {
        if is_main(b.building)
            && let Some(hall) = halls.get_mut(usize::from(b.owner))
        {
            hall.get_or_insert(buildings::centre_of(b.tile, b.width, b.depth));
        }
    }
    let conquest = s.world.structures().is_some();
    let homes: Vec<Option<Vec2>> = (0..players)
        .map(|p| halls[p].or_else(|| s.chronicle.samples.iter().find_map(|x| x.army_at[p])))
        .collect();

    let seed = (s.map.tiles)
        .wrapping_mul(31)
        .wrapping_add(end)
        .wrapping_mul(2_654_435_761);
    let t = Teller {
        s,
        names: names(s.parties, players),
        halls,
        seed,
        end,
    };
    let dye = |p: PlayerId| crate::color_of(s.parties, p);

    // The sides, winners first.
    let stances = s.world.stances();
    let lead = match verdict {
        Some(v) if v.by != Win::Draw => v.holder,
        _ => s.me.unwrap_or(0),
    };
    let with = |p: PlayerId| p == lead || stances.allied(p, lead);
    let (ours, theirs): (Vec<PlayerId>, Vec<PlayerId>) =
        (0..players as PlayerId).partition(|&p| with(p));
    let called = |side: &[PlayerId]| -> Vec<String> { side.iter().map(|&p| t.name(p)).collect() };
    let of_people = |p: PlayerId| {
        let name = t.name(p);
        match s.parties.get(usize::from(p)).and_then(|p| p.faction) {
            Some(f) if !name.contains(f.name()) => format!("{name} of the {}", f.name()),
            _ => name,
        }
    };
    let peoples =
        |side: &[PlayerId]| -> Vec<String> { side.iter().map(|&p| of_people(p)).collect() };

    // The battles, the biggest in the order they were fought.
    let mut told: Vec<&Battle> = s.chronicle.biggest_battles();
    let fought = told.len();
    let dead: u32 = told.iter().map(|b| b.killed()).sum();
    // Fights with the wild are told only for want of better.
    told.sort_by_key(|b| {
        let hosts = b.sides().filter(|&p| usize::from(p) < players).count();
        std::cmp::Reverse(b.killed() * if hosts > 1 { 4 } else { 1 })
    });
    let greatest = told.first().map(|b| t.place(b.centre));
    told.truncate(MOST_BATTLES);
    told.sort_by_key(|b| b.first);
    let mut battles = Vec::new();
    let mut shots = Vec::new();
    let mut said = Vec::new();
    for (k, b) in told.iter().enumerate() {
        let place = t.place(b.centre);
        let heading = t.heading(k, b, &place, &said);
        said.push(heading.clone());
        battles.push(Leaf {
            heading,
            when: cap(&format!("in {}, {}", minute(b.first), t.by(&place))),
            words: t.battle(k, b, &place),
            at: b.centre / tiles,
        });
        shots.push(Shot {
            tick: b.fury.tick,
            at: b.fury.at,
            regiments: b.regiments.clone(),
            wide: false,
        });
    }

    // The end: at the last thing that fell, or the last battle.
    let fell = (s.chronicle.happenings().iter().rev())
        .find(|h| matches!(h.what, What::BuildingFell { .. }) && h.tick + 1200 >= end)
        .map(|h| h.at);
    let last = fell
        .or_else(|| {
            (s.chronicle.biggest_battles().into_iter())
                .max_by_key(|b| b.last)
                .map(|b| b.centre)
        })
        .or_else(|| homes.get(usize::from(lead)).copied().flatten())
        .unwrap_or(Vec2::splat(tiles * 0.5));
    shots.push(Shot {
        tick: end,
        at: last,
        regiments: Vec::new(),
        wide: true,
    });

    let siege = s.world.siege_view();
    let by = verdict.map(|v| v.by);
    let title = siege.map(|v| siege_title(by, v.defenders >> lead & 1 == 1).to_string());
    let title = title.unwrap_or_else(|| match (&greatest, by) {
        (Some(Place::River(r)), _) => format!("The War of the {}", bare(r)),
        (Some(Place::Hamlet(h)), _) => format!("The War for {h}"),
        (_, Some(Win::Annihilation)) if theirs.len() == 1 => {
            format!("The Fall of {}", t.name(theirs[0]))
        }
        (Some(Place::Woods), _) => "The War in the Woods".into(),
        (Some(Place::Heights), _) => "The War of the Heights".into(),
        (Some(_), _) => format!("The War of {}", t.name(lead)),
        (None, _) => "The Quiet War".into(),
    });

    // The opening.
    let day = s.world.daylight();
    let turn = i64::from(day.day_ticks.max(1));
    let began = (i64::from(day.tick_of_day) - i64::from(s.world.tick_count())).rem_euclid(turn);
    let spring = if s.world.season().is_some() {
        "In the spring, "
    } else {
        ""
    };
    let mut opening = cap(&format!(
        "{spring}{}, {} went to war with {}.",
        hour(began as f32 / turn as f32),
        list(&peoples(&ours)),
        if theirs.is_empty() {
            "nobody".into()
        } else {
            list(&peoples(&theirs))
        },
    ));
    let mins = end / (60 * TICKS_PER_SECOND);
    let long = if mins == 0 {
        "Less than a minute".into()
    } else {
        cap(&count(mins, "minute", "minutes"))
    };
    let tail = match (fought as u32, verdict.is_some()) {
        (0, _) => format!(" {long} went by, and no battle was fought that is worth the name."),
        (1, true) => format!(
            " {long} and one battle later it was settled, and {} soldiers had died of it.",
            number(dead)
        ),
        (n, true) => format!(
            " {long} and {} battles later it was settled, and {} soldiers had died of it.",
            number(n),
            number(dead)
        ),
        (n, false) => format!(
            " {long} went by and {} fought, and {} soldiers died of it.",
            if n == 1 {
                "one battle was".to_string()
            } else {
                format!("{} battles were", number(n))
            },
            number(dead)
        ),
    };
    opening.push_str(&tail);
    opening.push_str(" This is how it went.");

    // What else the field heard of.
    let mut chances = Vec::new();
    let (mut ice, mut flood) = (false, false);
    for h in s.chronicle.happenings() {
        let when = cap(&format!("in {}", minute(h.tick)));
        let line = match h.what {
            What::GreatFlood if !flood => {
                flood = true;
                format!("{when} a storm broke in the hills, and the river came down in flood.")
            }
            What::DamBurst => format!("{when} a dam gave way, and the water took the low ground."),
            What::IceBroke if !ice => {
                ice = true;
                format!("{when} the ice broke under marching feet.")
            }
            What::BuildingFell { owner, building } if is_main(building) => format!(
                "{when} the {} of {} fell.",
                s.buildings.name(building),
                t.name(owner)
            ),
            _ => continue,
        };
        if chances.len() < MOST_CHANCES && !chances.contains(&line) {
            chances.push(line);
        }
    }

    let mut heroes: Vec<_> = s.chronicle.heroes().to_vec();
    heroes.sort_by_key(|h| std::cmp::Reverse(h.level));
    heroes.truncate(6);
    let heroes = (heroes.iter())
        .map(|h| {
            let name = t.unit(h.unit);
            let mut words = format!("Fought for {}.", t.name(h.owner));
            if h.level > 1 {
                words += &format!(" Rose to the {} level.", ordinal(u32::from(h.level)));
            }
            words += &match (h.falls, h.dead) {
                (0, _) => " Never fell, and was standing at the end.".into(),
                (1, true) => " Fell once, and did not rise.".into(),
                (n, true) => format!(" Fell {}, and the last time did not rise.", times(n)),
                (n, false) => format!(" Fell {} and came back for more.", times(n)),
            };
            Hero {
                portrait: (s.portraits.as_ref()).and_then(|a| portrait(a, &name)),
                name,
                words,
                dye: dye(h.owner),
                dead: h.dead,
            }
        })
        .collect();

    let mut honours = Vec::new();
    if let Some(d) = s.chronicle.deadliest() {
        honours.push((
            "The Deadliest".to_string(),
            format!(
                "{} of {}, one regiment, who killed {}.",
                t.the(d.unit),
                t.name(d.owner),
                number(d.kills)
            ),
        ));
    }
    if let Some(d) = s.chronicle.most_routed() {
        honours.push((
            "The Swiftest of Foot".to_string(),
            format!(
                "{} of {}, who broke and ran {} and {}.",
                t.the(d.unit),
                t.name(d.owner),
                times(d.routs),
                if d.alive {
                    "lived to tell of it"
                } else {
                    "died all the same"
                }
            ),
        ));
    }

    let lost = (0..players as PlayerId)
        .filter_map(|p| {
            let mut kinds: Vec<(gc_sim::UnitId, u32)> = Vec::new();
            for f in s.chronicle.fallen().iter().filter(|f| f.owner == p) {
                match kinds.iter_mut().find(|k| k.0 == f.unit) {
                    Some(k) => k.1 += 1,
                    None => kinds.push((f.unit, 1)),
                }
            }
            let all: u32 = kinds.iter().map(|k| k.1).sum();
            if all == 0 {
                return None;
            }
            kinds.sort_by_key(|k| std::cmp::Reverse(k.1));
            let mut parts: Vec<String> = (kinds.iter().take(3))
                .map(|&(u, n)| format!("{} of {}", number(n), t.unit(u)))
                .collect();
            let rest: u32 = kinds.iter().skip(3).map(|k| k.1).sum();
            if rest > 0 {
                parts.push(count(rest, "other", "others"));
            }
            Some(Lost {
                name: cap(&t.name(p)),
                dye: dye(p),
                regiments: all as usize,
                words: format!(
                    "{}: {}.",
                    cap(&count(all, "regiment", "regiments")),
                    list(&parts)
                ),
            })
        })
        .collect();

    let seal = match (verdict.map(|v| v.by), s.won) {
        (None, _) => "Unfinished",
        (Some(Win::Draw), _) => "Ruin",
        (Some(_), Some(false)) => "Defeat",
        (Some(_), _) => "Victory",
    };
    let weave = match s.parties.get(usize::from(lead)).and_then(|p| p.faction) {
        Some(Faction::Brood) => Weave::Scales,
        Some(Faction::Choir) => Weave::Crystals,
        Some(Faction::CarrionConcord) => Weave::Coins,
        _ => Weave::Waves,
    };
    let tale = Tale {
        seed,
        title,
        subtitle: if theirs.is_empty() {
            cap(&list(&peoples(&ours)))
        } else {
            format!(
                "{} against {}",
                cap(&list(&peoples(&ours))),
                list(&peoples(&theirs))
            )
        },
        seal: seal.into(),
        silk: dye(lead),
        weave,
        opening,
        land: land(s.map),
        towns: (0..players)
            .filter_map(|p| {
                Some(Mark {
                    at: homes[p]? / tiles,
                    dye: dye(p as PlayerId),
                    name: if conquest || siege.is_some() {
                        cap(&t.names[p])
                    } else {
                        format!("{}'s line", cap(&t.names[p]))
                    },
                })
            })
            .collect(),
        marches: (0..players)
            .map(|p| March {
                dye: dye(p as PlayerId),
                way: march(s.chronicle, p, tiles),
            })
            .collect(),
        battles,
        chances,
        heroes,
        honours,
        lost,
        ending: t.ending(verdict, &called(&ours), &called(&theirs)),
        colophon: format!("Fought on {} · Grubcraft", s.map.name),
        pictured: s.pictured,
    };
    (tale, shots)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_out() {
        let said: Vec<String> = [1, 12, 20, 34, 100, 184, 1000, 1007, 2450]
            .into_iter()
            .map(number)
            .collect();
        assert_eq!(
            said,
            [
                "one",
                "twelve",
                "twenty",
                "thirty-four",
                "one hundred",
                "one hundred and eighty-four",
                "one thousand",
                "one thousand and seven",
                "two thousand, four hundred and fifty"
            ]
        );
        let said: Vec<String> = [1, 5, 12, 20, 21, 33, 40]
            .into_iter()
            .map(ordinal)
            .collect();
        assert_eq!(
            said,
            [
                "first",
                "fifth",
                "twelfth",
                "twentieth",
                "twenty-first",
                "thirty-third",
                "fortieth"
            ]
        );
    }

    #[test]
    fn a_siege_is_named_after_its_keep() {
        assert_eq!(siege_title(Some(Win::Keep), false), "The Keep That Fell");
        assert_eq!(siege_title(Some(Win::Clock), true), "The Keep That Held");
        // Either side may give up.
        assert_eq!(
            siege_title(Some(Win::Surrender), true),
            "The Keep That Held"
        );
        assert_eq!(
            siege_title(Some(Win::Surrender), false),
            "The Keep That Yielded"
        );
        assert_eq!(siege_title(None, false), "The Siege");
    }

    #[test]
    fn every_side_has_a_name_of_its_own() {
        let party = |name: &str, faction| Party {
            name: name.into(),
            color: [0; 3],
            faction,
        };
        let named = names(
            &[
                party("Red (Mario)", Some(Faction::EmberClans)),
                party("Blue (AI 2)", Some(Faction::Brood)),
                party("Green (AI 3)", Some(Faction::Choir)),
                party("Gold (AI 4)", Some(Faction::Choir)),
            ],
            4,
        );
        assert_eq!(
            named,
            ["Mario", "the Brood", "the Green Choir", "the Gold Choir"]
        );
        let plain = names(&[party("red", None), party("blue", None)], 2);
        assert_eq!(plain, ["the red host", "the blue host"]);
    }

    /// A whole Conquest match of computer players, recorded to `OUT`, to
    /// watch its scroll in the game (`grubcraft --watch FILE`):
    ///
    /// ```text
    /// OUT=/tmp/match.gcr SIDES=4 SEED=7 cargo test --release -p gc_game record_a_match -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "records a long match to look at; run by hand"]
    fn record_a_match() {
        use crate::conquest;
        use crate::headless::{Headless, Real};
        use gc_ui::lobby::{MapSize, Tempo};
        let number = |name: &str, or: u64| {
            let set = std::env::var(name).ok();
            set.map_or(or, |v| v.parse().expect("a number"))
        };
        let out = std::env::var("OUT").expect("OUT, the file to write");
        let sides = number("SIDES", 2) as usize;
        let seed = number("SEED", 7);
        let minutes = number("MINUTES", 45) as u32;
        let factions = [
            Faction::EmberClans,
            Faction::CarrionConcord,
            Faction::Brood,
            Faction::Choir,
        ];
        let factions = &factions[..sides];
        let real = Real::load();
        let tiles = MapSize::Medium.conquest_tiles();
        let map = conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, seed);
        let teams: Vec<u8> = (0..sides).map(|p| (p * 2 / sides) as u8).collect();
        let game = Headless::new(&real, map, factions, seed).sided(&teams);
        let plan = game.plan_with(
            Tempo::Swift,
            gc_sim::Victories::BOTH,
            conquest::LandOptions::TITAN,
        );
        let mut world = game.world(&plan);
        let mut rec = gc_replay::Recorder::new(&game.setup(), &world, String::new()).conquest(plan);
        game.open(&mut world, |w, orders| rec.tick(w, orders));
        let mut minds = game.minds();
        for p in 0..sides {
            let level = match p {
                0 => gc_ai::Difficulty::Warlord,
                _ => gc_ai::Difficulty::General,
            };
            minds.add(game.mind(p, level, 3 + 6 * p as u32, None));
        }
        let mut chronicle = Chronicle::new(sides);
        let mut orders = Vec::new();
        while world.verdict().is_none() && world.tick_count() < minutes * 60 * TICKS_PER_SECOND {
            orders.clear();
            minds.tick(&world, &mut orders);
            rec.tick(&mut world, &orders);
            chronicle.observe(&world);
        }
        let mut replay = rec.finish();
        replay.header.map = Some(gc_ui::lobby::DEFAULT_CONQUEST_MAP as u8);
        replay.header.players = (factions.iter().enumerate())
            .map(|(k, f)| {
                let (word, color) = gc_ui::lobby::team_color(k as u8, false);
                gc_replay::Player {
                    name: format!("{word} (AI {})", k + 1),
                    color,
                    faction: Some(*f as u8),
                }
            })
            .collect();
        replay.header.unit_names = crate::goldens::unit_names(&real.data, replay.units.len());
        replay
            .save(std::path::Path::new(&out))
            .expect("the file is written");
        println!(
            "{} ticks, {:?}, {} battles, {} heroes",
            replay.ticks,
            world.verdict(),
            chronicle.biggest_battles().len(),
            chronicle.heroes().len()
        );
    }
}
