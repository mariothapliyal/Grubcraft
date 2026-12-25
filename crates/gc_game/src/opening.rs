//! A Siege's opening (docs/48-siege.md, "How a story siege goes"): the camera
//! flies low along the attackers' way in, from their camp to the last
//! objective, while three lines tell the story, then glides to the viewer's
//! own base. Looks only: the simulation runs under it as ever, and any key or
//! click ends it.

use gc_map::Map;
use gc_map::def::Land;
use gc_sim::siege::Holding;
use gc_ui::lobby::TimeOfDay;
use glam::{Vec2, Vec3};

use crate::atmosphere::SkyView;
use crate::camera::{FilmShot, RtsCamera};
use crate::siege_names::{capital, mid};
use crate::{Running, from_fx_vec, siege_titles};

/// The flight along the way, and the glide home after it, in seconds.
pub const FLIGHT_SECS: f32 = 18.0;
pub const HOME_SECS: f32 = 3.0;
/// How long a story line takes to come and to go.
const LINE_FADE: f32 = 0.7;
/// How high over the land the eye flies, in tiles.
const HEIGHT: f32 = 11.0;
/// How far down the way the eye looks, and how much of it that look is
/// averaged over, so a sharp turn of the way swings the view gently.
const AHEAD: f32 = 26.0;
const LOOK_SPREAD: i32 = 10;
/// How far short of the way's end the eye stops, to look at what is there.
const STOP_SHORT: f32 = 26.0;
/// How far round a point of the way the land is looked at for its height,
/// in samples (one a tile).
const CLEAR: usize = 12;
/// The flight's field of view and the battlefield camera's, radians.
const FILM_FOV: f32 = 50.0 * std::f32::consts::PI / 180.0;
/// The least daylight the flight is filmed in.
const FILM_LIGHT: f32 = 0.55;
/// The share of the flight spent getting up to speed, and slowing.
const EASE_SHARE: f32 = 0.2;

/// The sky the flight is filmed under: a night is lifted to late dusk, so
/// the land and the walls can be made out.
pub fn film_sky(mut sky: SkyView) -> SkyView {
    if sky.light < FILM_LIGHT {
        sky.light = FILM_LIGHT;
        sky.hour = if (4.0..12.0).contains(&sky.hour) {
            6.5
        } else {
            18.3
        };
    }
    sky
}

/// The share of the way gone at share `u` of the time: a steady speed, got
/// up to gently and left gently.
pub fn eased(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let a = EASE_SHARE;
    let cruise = 1.0 / (1.0 - a);
    if u < a {
        cruise * u * u / (2.0 * a)
    } else if u > 1.0 - a {
        1.0 - cruise * (1.0 - u) * (1.0 - u) / (2.0 * a)
    } else {
        cruise * (u - a / 2.0)
    }
}

/// The points a tile or so apart along a smooth (Catmull-Rom, centripetal)
/// curve through `points`, both ends kept.
pub fn smooth_way(points: &[Vec2]) -> Vec<Vec2> {
    let mut p: Vec<Vec2> = Vec::new();
    for &q in points {
        if p.last().is_none_or(|l| l.distance(q) > 1.0) {
            p.push(q);
        }
    }
    if p.len() < 2 {
        return p;
    }
    let n = p.len();
    let mut fine = vec![p[0]];
    for i in 0..n - 1 {
        let (p1, p2) = (p[i], p[i + 1]);
        let p0 = if i == 0 { p1 * 2.0 - p2 } else { p[i - 1] };
        let p3 = if i + 2 < n { p[i + 2] } else { p2 * 2.0 - p1 };
        // Centripetal knots: no loops or cusps at uneven spacing.
        let knot = |a: Vec2, b: Vec2| a.distance(b).sqrt().max(1e-3);
        let t1 = knot(p0, p1);
        let t2 = t1 + knot(p1, p2);
        let t3 = t2 + knot(p2, p3);
        let steps = p1.distance(p2).ceil().max(1.0) as usize * 4;
        for k in 1..=steps {
            let t = t1 + (t2 - t1) * k as f32 / steps as f32;
            let a1 = p0.lerp(p1, t / t1);
            let a2 = p1.lerp(p2, (t - t1) / (t2 - t1));
            let a3 = p2.lerp(p3, (t - t2) / (t3 - t2));
            let b1 = a1.lerp(a2, t / t2);
            let b2 = a2.lerp(a3, (t - t1) / (t3 - t1));
            fine.push(b1.lerp(b2, (t - t1) / (t2 - t1)));
        }
    }
    // Even steps of a tile, so a place along the way is an index.
    let mut out = vec![fine[0]];
    let mut since = 0.0;
    for w in fine.windows(2) {
        let len = w[0].distance(w[1]);
        let mut used = 0.0;
        while since + (len - used) >= 1.0 {
            used += 1.0 - since;
            out.push(w[0].lerp(w[1], used / len));
            since = 0.0;
        }
        since += len - used;
    }
    if since > 0.25 {
        out.push(fine[fine.len() - 1]);
    }
    out
}

/// The height the eye flies over at each sample of the way, from the land's
/// height under it: never below the land within [`CLEAR`] samples, and
/// smooth, so ridges are risen over before they are reached.
pub fn clearance(ground: &[f32]) -> Vec<f32> {
    let n = ground.len();
    let window = |v: &[f32], i: usize, r: usize| (i.saturating_sub(r), (i + r + 1).min(v.len()));
    let high: Vec<f32> = (0..n)
        .map(|i| {
            let (a, b) = window(ground, i, CLEAR);
            ground[a..b].iter().copied().fold(f32::MIN, f32::max)
        })
        .collect();
    let average = |v: &[f32]| -> Vec<f32> {
        (0..n)
            .map(|i| {
                let (a, b) = window(v, i, CLEAR / 2);
                v[a..b].iter().sum::<f32>() / (b - a) as f32
            })
            .collect()
    };
    average(&average(&high))
}

/// The value `s` samples along `v`, between samples in a straight line.
fn along<T: Copy>(v: &[T], s: f32, lerp: impl Fn(T, T, f32) -> T) -> T {
    let s = s.clamp(0.0, (v.len() - 1) as f32);
    let i = (s as usize).min(v.len() - 1);
    let j = (i + 1).min(v.len() - 1);
    lerp(v[i], v[j], s - i as f32)
}

/// Which of `lines` story lines shows `t` seconds into the flight, and how
/// solid: each has its share of the flight, coming and going.
pub fn line_at(t: f32, lines: usize) -> Option<(usize, f32)> {
    if lines == 0 || !(0.0..FLIGHT_SECS).contains(&t) {
        return None;
    }
    let share = FLIGHT_SECS / lines as f32;
    let k = ((t / share) as usize).min(lines - 1);
    let into = t - k as f32 * share;
    let alpha = (into / LINE_FADE)
        .min((share - into) / LINE_FADE)
        .clamp(0.0, 1.0);
    Some((k, alpha))
}

/// The way through a fortress for its flight: the attackers' camp, the act 1
/// holding nearest it, the act 2 holding nearest that, and the last
/// objective.
pub fn fortress_way(camp: Vec2, holdings: &[Holding]) -> Vec<Vec2> {
    let mut way = vec![camp];
    let mut from = camp;
    let nearest = |from: Vec2, wanted: &dyn Fn(&Holding) -> bool| {
        (holdings.iter())
            .filter(|h| wanted(h))
            .map(|h| from_fx_vec(h.at))
            .min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))
    };
    for act in [1, 2] {
        let next = nearest(from, &|h| !h.last && h.act == act && h.kind.is_ground());
        if let Some(at) = next {
            way.push(at);
            from = at;
        }
    }
    way.extend(nearest(from, &|h| h.last));
    way
}

/// Three lines for a fortress's flight, chosen by the match `seed`: the
/// hour, the land round the last objective, and what is at stake.
pub fn fortress_story(seed: u64, hour: TimeOfDay, land: Land, keep: &str) -> [String; 3] {
    let hours: [&str; 3] = match hour {
        TimeOfDay::GoldenHour => [
            "The sun sinks low as the host draws near.",
            "Long shadows run before the marching host.",
            "In the last gold of the day, an army arrives.",
        ],
        TimeOfDay::Noon => [
            "Under a high sun the host comes into view.",
            "At noon the drums are heard on the road.",
            "There is no shade and no hiding. The host is here.",
        ],
        TimeOfDay::Dusk => [
            "At dusk the host arrives.",
            "The light is failing, and the road is full of spears.",
            "Evening falls, and with it an army.",
        ],
        TimeOfDay::Overcast => [
            "Under a grey sky the host comes on.",
            "The clouds hang low over an army on the march.",
            "A dull day, and the road is full of spears.",
        ],
        TimeOfDay::Night => [
            "Torches come out of the dark.",
            "By night the host closes in.",
            "Nobody sleeps. The drums are too near.",
        ],
    };
    let lands: [&str; 3] = match land {
        Land::Meadow => [
            "Green fields lie between them and the walls.",
            "The open grass offers no cover to either side.",
            "These meadows will be trampled to mud.",
        ],
        Land::Forest => [
            "The old woods crowd close about the walls.",
            "Under the trees, every path may hide a spear.",
            "Axes have cleared a field of fire before the walls.",
        ],
        Land::Fen => [
            "The fen drags at every boot and wheel.",
            "Mud and reeds guard the walls as well as stone.",
            "There are few dry ways across this marsh.",
        ],
        Land::Highland => [
            "The stronghold stands high among the rocks.",
            "Every step toward it is a step uphill.",
            "Stone below, stone above, and a hard climb between.",
        ],
        Land::Waste => [
            "Nothing grows on this pale ground.",
            "Across the bone waste there is nowhere to hide.",
            "The waste has swallowed armies before.",
        ],
        Land::Valley => [
            "The stronghold commands the whole valley.",
            "Whoever holds these walls holds the river road.",
            "The valley is rich, and worth a war.",
        ],
    };
    let keep = mid(keep);
    let stakes = [
        format!("Hold {keep}, and the land is held."),
        format!("Everything turns on {keep}."),
        format!("If {keep} falls, all is lost."),
    ];
    let pick = |n: u64| (seed.rotate_right(n as u32 * 16).wrapping_add(n) % 3) as usize;
    [
        hours[pick(0)].to_string(),
        lands[pick(1)].to_string(),
        capital(&stakes[pick(2)]),
    ]
}

/// A flight under way.
pub struct Opening {
    /// Seconds in.
    pub t: f32,
    way: Vec<Vec2>,
    height: Vec<f32>,
    /// The heading over every line: the land's name.
    title: String,
    lines: Vec<String>,
}

impl Opening {
    /// A flight through `points` (at least two, apart) over `map`.
    pub fn new(map: &Map, points: &[Vec2], title: String, lines: Vec<String>) -> Option<Opening> {
        let way = smooth_way(points);
        if way.len() < 2 {
            return None;
        }
        let ground: Vec<f32> = way.iter().map(|p| map.surface_at(p.x, p.y)).collect();
        Some(Opening {
            t: 0.0,
            height: clearance(&ground),
            way,
            title,
            lines,
        })
    }

    pub fn over(&self) -> bool {
        self.t >= FLIGHT_SECS + HOME_SECS
    }

    /// Where the eye is and what it looks at on the flight, `t` seconds in.
    fn flight(&self, map: &Map, t: f32) -> (Vec3, Vec3) {
        let end = (self.way.len() - 1) as f32;
        let stop = (end - STOP_SHORT).max(0.0);
        let s = stop * eased(t / FLIGHT_SECS);
        let at = along(&self.way, s, Vec2::lerp);
        let height = along(&self.height, s, |a, b, k| a + (b - a) * k) + HEIGHT;
        let look = (-LOOK_SPREAD..=LOOK_SPREAD)
            .map(|k| along(&self.way, s + AHEAD + k as f32, Vec2::lerp))
            .sum::<Vec2>()
            / (2 * LOOK_SPREAD + 1) as f32;
        // A way too short to stop short on is looked at from behind.
        let back = if end < STOP_SHORT {
            (self.way[0] - self.way[self.way.len() - 1]).normalize_or(Vec2::Y) * (STOP_SHORT - end)
        } else {
            Vec2::ZERO
        };
        let eye = at + back;
        let target = Vec3::new(look.x, map.surface_at(look.x, look.y) + 2.0, look.y);
        (Vec3::new(eye.x, height, eye.y), target)
    }

    /// The camera for this moment, ending on `home`, the battlefield camera.
    pub fn shot(&self, map: &Map, home: &RtsCamera) -> FilmShot {
        if self.t < FLIGHT_SECS {
            let (eye, target) = self.flight(map, self.t);
            return FilmShot {
                eye,
                target,
                fov_y: FILM_FOV,
            };
        }
        let u = ((self.t - FLIGHT_SECS) / HOME_SECS).clamp(0.0, 1.0);
        let s = u * u * u * (u * (u * 6.0 - 15.0) + 10.0);
        let (eye, target) = self.flight(map, FLIGHT_SECS);
        let home = home.film();
        // Rise over what lies between, the further the higher.
        let rise = (eye.distance(home.eye) * 0.18).min(60.0) * (std::f32::consts::PI * s).sin();
        FilmShot {
            eye: eye.lerp(home.eye, s) + Vec3::Y * rise,
            target: target.lerp(home.target, s),
            fov_y: FILM_FOV + (home.fov_y - FILM_FOV) * s,
        }
    }
}

impl Running {
    /// Start a Siege's opening, for a match that has just begun.
    pub(crate) fn begin_opening(&mut self, hour: TimeOfDay) {
        let Some(view) = self.world.siege_view() else {
            return;
        };
        let holdings = self.world.holdings();
        let camp = (0..self.parties.len() as u8)
            .find(|&p| view.attacks(p))
            .map(|p| self.own_place(p));
        let map = &self.heightmap;
        let written: Vec<Vec2> = (map.siege.iter())
            .flat_map(|d| &d.opening)
            .map(|&(x, y)| Vec2::new(x as f32 + 0.5, y as f32 + 0.5))
            .collect();
        let last = holdings.iter().find(|h| h.last).map(|h| from_fx_vec(h.at));
        let points = if written.len() > 1 {
            let mut points = written;
            // The flight ends at the last objective.
            points.extend(last.filter(|&l| points[points.len() - 1].distance(l) > 20.0));
            points
        } else {
            camp.map_or_else(Vec::new, |c| fortress_way(c, holdings))
        };
        let mut lines: Vec<String> = (map.siege.iter()).flat_map(|d| d.story.clone()).collect();
        if lines.is_empty() {
            let at = last.unwrap_or_default();
            let tile = at.y.max(0.0) as usize * map.tiles as usize + at.x.max(0.0) as usize;
            let land = map.land_at(tile).unwrap_or_default();
            let names = self.siege_names();
            let keep = (holdings.iter().position(|h| h.last))
                .and_then(|i| names.get(i))
                .map_or("The Keep", String::as_str);
            lines = fortress_story(self.seed, hour, land, keep).into();
        }
        self.opening = Opening::new(map, &points, self.siege_place(), lines);
    }

    /// What a Siege's land is called: its map's name, or "The Siege" on
    /// land made from a seed.
    pub(crate) fn siege_place(&self) -> String {
        let name = &self.heightmap.name;
        if name.starts_with("Seed ") || !name.is_ascii() || name.is_empty() {
            "The Siege".to_string()
        } else {
            name.clone()
        }
    }

    /// Carry the flight `dt` seconds on; it ends by itself. A rejoining
    /// player has no opening.
    pub(crate) fn advance_opening(&mut self, dt: f32) {
        // (Not `catching_up`, which a short stall sets for any joiner.)
        let rejoining = self.online.is_some() && self.menu.net().rejoin_progress().is_some();
        let held = self.opening_held;
        let Some(opening) = &mut self.opening else {
            return;
        };
        opening.t = held.unwrap_or(opening.t + dt);
        if rejoining {
            self.titles.clear();
        }
        if opening.over() || rejoining {
            self.opening = None;
        }
    }

    /// The story line and the hint, over the flight.
    pub(crate) fn run_opening(&mut self) {
        let (screen, scale) = self.ui_screen();
        let Some(opening) = &self.opening else {
            return;
        };
        let draw = &mut self.hud.draw;
        draw.clear();
        // Above the lower letterbox bar.
        let foot = screen.1 - screen.1 * 12 / 100;
        if let Some((k, alpha)) = line_at(opening.t, opening.lines.len()) {
            // The land's name stays while its lines change.
            let whole = (opening.t / LINE_FADE)
                .min((FLIGHT_SECS - opening.t) / LINE_FADE)
                .clamp(0.0, 1.0);
            siege_titles::caption(
                draw,
                screen,
                foot,
                &opening.title,
                &opening.lines[k],
                (whole, alpha),
                0,
            );
        }
        let hint = "Press any key to skip";
        let w = gc_ui::draw::text_width(hint, 1);
        draw.text(
            screen.0 - w - 16,
            screen.1 - screen.1 * 5 / 100,
            1,
            gc_ui::ui::theme::MUTED,
            hint,
        );
        crate::hud::upload_ui(&mut self.renderer, &mut self.ui_quads, draw, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flight_starts_and_ends_gently() {
        assert_eq!(eased(0.0), 0.0);
        assert!((eased(1.0) - 1.0).abs() < 1e-5);
        assert!((eased(0.5) - 0.5).abs() < 1e-5);
        assert!(eased(0.01) < 0.001);
        let mut last = 0.0;
        for k in 0..=100 {
            let now = eased(k as f32 / 100.0);
            assert!(now >= last && now - last < 0.02);
            last = now;
        }
    }

    #[test]
    fn the_way_is_smooth_evenly_stepped_and_keeps_its_ends() {
        let points = [
            Vec2::new(0.0, 0.0),
            Vec2::new(40.0, 0.0),
            Vec2::new(40.0, 30.0),
            Vec2::new(40.0, 30.0),
        ];
        let way = smooth_way(&points);
        assert_eq!(way[0], points[0]);
        assert!(way[way.len() - 1].distance(points[2]) < 1.0);
        for w in way.windows(2) {
            assert!(w[0].distance(w[1]) < 1.05);
        }
        assert!(smooth_way(&points[2..]).len() < 2);
    }

    #[test]
    fn the_eye_clears_every_ridge() {
        let mut ground = vec![0.0f32; 80];
        ground[40] = 9.0;
        ground[41] = 3.0;
        let over = clearance(&ground);
        for (h, g) in over.iter().zip(&ground) {
            assert!(h + 1e-4 >= *g, "{h} {g}");
        }
        assert!(over[30] > 0.0, "it rises before the ridge");
        assert_eq!(over[0], 0.0);
    }

    #[test]
    fn each_story_line_has_its_share() {
        assert_eq!(line_at(0.0, 3), Some((0, 0.0)));
        assert_eq!(line_at(3.0, 3), Some((0, 1.0)));
        assert_eq!(line_at(9.0, 3).unwrap().0, 1);
        assert_eq!(line_at(15.0, 3).unwrap().0, 2);
        assert_eq!(line_at(FLIGHT_SECS, 3), None);
        assert_eq!(line_at(1.0, 0), None);
    }

    #[test]
    fn a_fortress_story_is_ascii_the_same_for_a_seed_and_varied() {
        let hours = TimeOfDay::ALL;
        let mut firsts = std::collections::HashSet::new();
        for seed in 0..40u64 {
            for &hour in &hours {
                for land in Land::ALL {
                    let lines = fortress_story(seed, hour, land, "The Keep");
                    assert!(lines.iter().all(|l| l.is_ascii() && l.len() < 80));
                    assert_eq!(lines, fortress_story(seed, hour, land, "The Keep"));
                    firsts.insert(lines[0].clone());
                }
            }
        }
        assert_eq!(firsts.len(), 3 * hours.len());
    }

    #[test]
    fn the_shipped_stories_are_ascii() {
        for &(file, _) in gc_map::SIEGE_MAPS {
            let def = gc_map::siege_map(file).unwrap().siege.unwrap();
            assert!(def.story.iter().all(|l| l.is_ascii()), "{file}");
        }
    }
}
