//! Point lights from what shines at night. Lit windows and fires report a
//! [`Glow`] each frame they are on (`gc_render::Effects::lamp` and
//! `flames`); this keeps each one lit for a short while after its last
//! report, so a fire that is only stoked every few frames does not blink,
//! picks the ones that matter most to the camera and turns them into the
//! renderer's [`PointLight`]s. In daylight there are none, so the shaders pay
//! nothing. Presentation only: nothing here touches the simulation, and only
//! glows the viewer can see this frame are kept (the caller filters them), so
//! a light never shows a fire in the fog.

use gc_render::{BASE_LIGHTS, Flash, Glow, MAX_LIGHTS, PointLight};
use glam::Vec2;

/// A glow not reported again for this many seconds of effects time goes out,
/// fading over the last of it.
const KEEP: f32 = 0.5;
/// Glows within this many tiles of each other are the one light, or within
/// this share of the larger one's reach if that is more (a collapsing
/// building throws flames all over its footprint; they are one fire).
const MERGE: f32 = 0.45;
const MERGE_REACH: f32 = 0.5;
/// The most glows tracked at once.
const MOST: usize = 512;
/// How strong a light of full strength is: HDR, where about 1.7 is sunlit
/// white paint. Ground and walls are dark and the light falls off with the
/// square of the way to its edge, so a lamp needs this much to show.
const BRIGHTNESS: f32 = 5.0;
/// No lights from a camera higher than `REACH`, fading out over the 30 tiles
/// below it (they are a few pixels across from there).
const REACH: f32 = 140.0;
const REACH_FADE: f32 = 30.0;
/// Below this share of darkness a fire adds no light at all (a lamp is
/// already dim by day: the caller passes it scaled by dusk).
const DARK_ENOUGH: f32 = 0.05;
/// How many of the last lights in the ranking fade out rather than cut, so
/// panning does not pop a light on or off.
const FADE_RANKS: usize = 4;

struct Item {
    glow: Glow,
    /// Seconds since it was last reported.
    quiet: f32,
}

/// A flash that is lit: how long since it began.
struct Burst {
    flash: Flash,
    age: f32,
}

/// The most flashes alive at once.
const MOST_BURSTS: usize = 48;
/// How much brighter than its place in the ranking a flash is counted: a
/// burst is brief, so it is picked before a steady fire of the same size.
const FLASH_RANK: f32 = 3.0;
/// By day a flash is this much of what it is at night.
const FLASH_DAY: f32 = 0.35;
/// A flash this strong is a big one, and no more than `BIG_PER_SECOND` of
/// them start in any second: a night melee or a siege can ring with them,
/// and more than three a second is what a person with a sensitivity to
/// flashing cannot be asked to watch.
const BIG: f32 = 2.0;
const BIG_PER_SECOND: usize = 3;
/// The smaller flashes (sparks, charges, casts: under `BIG`) are rationed
/// too, more loosely: no more than `SMALL_PER_SECOND` of them start in any
/// second, so a melee cannot strobe the ground with them either.
const SMALL_PER_SECOND: usize = 12;
/// The share of the lights that flashes may take (the rest are the fires
/// and lamps, which a fight must not push out and let back in).
const BURST_SHARE: usize = 4;

/// How bright a flash is `t` (0 to 1) of the way through its life: a quick
/// rise to the top, then a decay that is fast at first.
fn flash_envelope(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let rise = (t / 0.1).min(1.0);
    rise * rise * (3.0 - 2.0 * rise) * (1.0 - t).powi(2)
}

#[derive(Default)]
pub struct Lights {
    items: Vec<Item>,
    bursts: Vec<Burst>,
    /// How long ago each big flash of the last second began.
    big: Vec<f32>,
    /// The same for the smaller flashes.
    small: Vec<f32>,
}

/// Whether flashes light the ground at all: on Ultra, and not under Clarity
/// or Reduced screen shake (a burst of light is a flash in the eye, and
/// these are the settings that ask for a calmer picture).
pub fn flashes_lit(ultra: bool, clarity: bool, reduced_shake: bool) -> bool {
    ultra && !clarity && !reduced_shake
}

/// How many lights may be drawn: Ultra's 40 until the governor sheds that
/// step, else 24.
pub fn light_cap(ultra: bool, shed: u8) -> usize {
    if ultra && shed < gc_render::SHED_LIGHTS_AT {
        MAX_LIGHTS
    } else {
        BASE_LIGHTS
    }
}

impl Lights {
    /// Forget everything (a new match).
    pub fn clear(&mut self) {
        self.items.clear();
        self.bursts.clear();
        self.big.clear();
        self.small.clear();
    }

    /// Start these flashes now (the caller has kept only those the viewer
    /// sees, and none where the player has asked for no flashing). Big ones
    /// beyond three in a second are left out, and smaller ones beyond twelve.
    pub fn flash(&mut self, flashes: impl IntoIterator<Item = Flash>) {
        for flash in flashes {
            if self.bursts.len() >= MOST_BURSTS {
                break;
            }
            let (recent, most) = if flash.strength >= BIG {
                (&mut self.big, BIG_PER_SECOND)
            } else {
                (&mut self.small, SMALL_PER_SECOND)
            };
            if recent.len() >= most {
                continue;
            }
            recent.push(0.0);
            self.bursts.push(Burst { flash, age: 0.0 });
        }
    }

    /// The lights to draw. `dt` seconds of effects time have passed since
    /// the last call, and `glows` are the ones that shone in them and are
    /// in the viewer's sight (a glow in the fog is not passed). The camera
    /// is at `focus` and `distance` high; `darkness` runs from 0 (day) to 1.
    pub fn frame(
        &mut self,
        dt: f32,
        glows: impl IntoIterator<Item = Glow>,
        focus: Vec2,
        distance: f32,
        darkness: f32,
        cap: usize,
    ) -> Vec<PointLight> {
        let cap = cap.clamp(1, MAX_LIGHTS);
        // Age first, so a glow reported this frame is full strength however
        // long the frame was.
        for item in &mut self.items {
            item.quiet += dt.max(0.0);
        }
        self.items.retain(|i| i.quiet < KEEP);
        for burst in &mut self.bursts {
            burst.age += dt.max(0.0);
        }
        self.bursts.retain(|b| b.age < b.flash.life);
        for age in self.big.iter_mut().chain(&mut self.small) {
            *age += dt.max(0.0);
        }
        self.big.retain(|a| *a < 1.0);
        self.small.retain(|a| *a < 1.0);
        self.note(glows);
        let far = 1.0 - ((distance - (REACH - REACH_FADE)) / REACH_FADE).clamp(0.0, 1.0);
        if far <= 0.0 {
            return Vec::new();
        }
        let day = FLASH_DAY + (1.0 - FLASH_DAY) * darkness.clamp(0.0, 1.0);
        let bursts: Vec<(f32, PointLight)> = self
            .bursts
            .iter()
            .filter_map(|b| {
                let f = &b.flash;
                let level = f.strength * flash_envelope(b.age / f.life) * day * far;
                if level <= 0.02 {
                    return None;
                }
                let at = Vec2::new(f.pos.x, f.pos.z);
                let score =
                    FLASH_RANK * level * f.radius * f.radius / (25.0 + at.distance_squared(focus));
                let [r, g, bl] = f.color.map(|c| (f32::from(c) / 255.0).powf(2.2));
                let k = level * BRIGHTNESS * 0.8;
                Some((
                    score,
                    PointLight {
                        pos: f.pos,
                        radius: f.radius,
                        color: [r * k, g * k, bl * k],
                        seed: seed_of(f.pos.x, f.pos.z),
                    },
                ))
            })
            .collect();
        let mut ranked: Vec<(f32, &Item, f32)> = self
            .items
            .iter()
            .filter_map(|i| {
                let dark = if i.glow.needs_dark {
                    if darkness < DARK_ENOUGH {
                        return None;
                    }
                    darkness
                } else {
                    1.0
                };
                let fade = 1.0 - (i.quiet / KEEP).powi(2);
                let level = i.glow.strength * fade * dark * far;
                if level <= 0.02 {
                    return None;
                }
                let away = Vec2::new(i.glow.pos.x, i.glow.pos.z).distance_squared(focus);
                // Big, bright and near first.
                let score = level * i.glow.radius * i.glow.radius / (25.0 + away);
                Some((score, i, level))
            })
            .collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        // The flashes may take a quarter of the places, and any the fires
        // leave empty; the fires keep the rest, so a melee cannot push them
        // out all at once and let them back as the sparks die (a fire at the
        // margin fades by rank as the flashes come and go).
        let burst_cap = (cap / BURST_SHARE).max(cap.saturating_sub(ranked.len()));
        let mut out: Vec<(f32, PointLight)> = bursts;
        out.sort_by(|a, b| b.0.total_cmp(&a.0));
        out.truncate(burst_cap);
        let room = cap - out.len();
        let mut lights: Vec<PointLight> = out.into_iter().map(|(_, l)| l).collect();
        let glows: Vec<PointLight> = ranked
            .into_iter()
            .take(room)
            .enumerate()
            .map(|(rank, (_, i, level))| {
                let last = room - rank;
                let rank_fade = if last <= FADE_RANKS {
                    last as f32 / (FADE_RANKS + 1) as f32
                } else {
                    1.0
                };
                let [r, g, b] = i.glow.color.map(|c| (f32::from(c) / 255.0).powf(2.2));
                let k = level * rank_fade * BRIGHTNESS;
                PointLight {
                    pos: i.glow.pos,
                    radius: i.glow.radius,
                    color: [r * k, g * k, b * k],
                    seed: i
                        .glow
                        .seed
                        .unwrap_or_else(|| seed_of(i.glow.pos.x, i.glow.pos.z)),
                }
            })
            .collect();
        lights.extend(glows);
        lights
    }

    /// Glows reported this frame. One near an item that was already
    /// reported this frame joins it (the brighter and wider of the two wins,
    /// at the stronger one's place); one near an older item replaces it.
    fn note(&mut self, glows: impl IntoIterator<Item = Glow>) {
        for glow in glows {
            let near = |i: &Item| {
                let reach = MERGE.max(MERGE_REACH * i.glow.radius.max(glow.radius));
                Vec2::new(i.glow.pos.x, i.glow.pos.z).distance(Vec2::new(glow.pos.x, glow.pos.z))
                    < reach
                    && (i.glow.pos.y - glow.pos.y).abs() < reach
            };
            match self.items.iter().position(near) {
                Some(at) => {
                    let item = &mut self.items[at];
                    if item.quiet > 0.0 {
                        *item = Item { glow, quiet: 0.0 };
                    } else {
                        let stronger = glow.strength > item.glow.strength;
                        let (strength, radius) = (
                            glow.strength.max(item.glow.strength),
                            glow.radius.max(item.glow.radius),
                        );
                        if stronger {
                            item.glow = glow;
                        }
                        item.glow.strength = strength;
                        item.glow.radius = radius;
                    }
                }
                None if self.items.len() < MOST => self.items.push(Item { glow, quiet: 0.0 }),
                None => {}
            }
        }
    }
}

/// Keep only the glows on tiles `sees` says the viewer sees now (and those
/// the caller placed itself, such as a regiment the simulation says is seen).
pub fn in_sight(glows: &mut Vec<Glow>, sees: impl Fn((i32, i32)) -> bool) {
    glows.retain(|g| g.placed || sees((g.pos.x.floor() as i32, g.pos.z.floor() as i32)));
}

/// A steady number for a place, so a light flickers in its own way.
fn seed_of(x: f32, z: f32) -> u8 {
    let h = (x * 73.0).floor() as i32 * 31 + (z * 57.0).floor() as i32 * 17;
    (h & 0xff) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn glow(x: f32, z: f32) -> Glow {
        Glow {
            pos: Vec3::new(x, 1.0, z),
            color: [255, 160, 70],
            radius: 3.0,
            strength: 1.0,
            needs_dark: true,
            seed: None,
            placed: false,
        }
    }

    const HERE: Vec2 = Vec2::new(5.0, 5.0);

    fn lit(lights: &mut Lights, dt: f32, glows: &[Glow], darkness: f32) -> Vec<PointLight> {
        lights.frame(dt, glows.iter().copied(), HERE, 40.0, darkness, BASE_LIGHTS)
    }

    #[test]
    fn a_regiments_light_skips_the_tile_check_and_keeps_its_own_flicker() {
        let mut glows = vec![
            glow(5.0, 5.0),
            Glow {
                placed: true,
                seed: Some(77),
                ..glow(6.0, 6.0)
            },
        ];
        in_sight(&mut glows, |_| false);
        assert_eq!(glows.len(), 1);
        let sent = lit(&mut Lights::default(), 0.0, &glows, 1.0);
        assert_eq!(sent[0].seed, 77, "not made from the place, which moves");
    }

    #[test]
    fn a_fire_gives_no_light_by_day_and_a_lamp_follows_what_it_was_given() {
        let mut lights = Lights::default();
        assert!(lit(&mut lights, 0.016, &[glow(5.0, 5.0)], 0.0).is_empty());
        assert_eq!(lit(&mut lights, 0.016, &[glow(5.0, 5.0)], 1.0).len(), 1);
        // A lamp is already dimmed by dusk when it is reported: it is not
        // dimmed again, and it does not need the dark to be on.
        let mut lamps = Lights::default();
        let lamp = Glow {
            needs_dark: false,
            strength: 0.5,
            ..glow(5.0, 5.0)
        };
        let half = lit(&mut lamps, 0.0, &[lamp], 0.2);
        let full = lit(&mut Lights::default(), 0.0, &[glow(5.0, 5.0)], 1.0);
        assert!((half[0].color[0] / full[0].color[0] - 0.5).abs() < 1e-4);
    }

    #[test]
    fn a_light_stays_a_moment_after_its_last_report_then_fades_out() {
        let mut lights = Lights::default();
        let first = lit(&mut lights, 0.0, &[glow(5.0, 5.0)], 1.0);
        let later = lit(&mut lights, 0.3, &[], 1.0);
        assert_eq!(later.len(), 1);
        assert!(
            later[0].color[0] < first[0].color[0],
            "dimming as it goes quiet"
        );
        assert!(
            lit(&mut lights, 0.3, &[], 1.0).is_empty(),
            "gone after half a second"
        );
    }

    #[test]
    fn a_light_reported_this_frame_is_full_strength_however_long_the_frame() {
        let mut lights = Lights::default();
        let first = lit(&mut lights, 0.0, &[glow(5.0, 5.0)], 1.0);
        // A hitch, or four times speed: the effects time between frames
        // is longer than a light is kept, but this frame reported it.
        let after = lit(&mut lights, 0.8, &[glow(5.0, 5.0)], 1.0);
        assert_eq!(after.len(), 1);
        assert!((after[0].color[0] - first[0].color[0]).abs() < 1e-5);
    }

    #[test]
    fn a_light_reported_again_is_one_light_not_two() {
        let mut lights = Lights::default();
        for _ in 0..10 {
            lit(&mut lights, 0.05, &[glow(5.0, 5.0), glow(5.1, 5.0)], 1.0);
        }
        assert_eq!(lights.items.len(), 1);
        lit(&mut lights, 0.0, &[glow(15.0, 5.0)], 1.0);
        assert_eq!(lights.items.len(), 2);
    }

    #[test]
    fn near_glows_in_one_frame_keep_the_brightest_not_the_last() {
        let mut lights = Lights::default();
        let big = Glow {
            strength: 1.4,
            radius: 6.0,
            ..glow(5.0, 5.0)
        };
        let small = Glow {
            strength: 0.3,
            radius: 2.0,
            ..glow(5.2, 5.0)
        };
        for order in [[big, small], [small, big]] {
            let mut lights = Lights::default();
            let sent = lit(&mut lights, 0.0, &order, 1.0);
            assert_eq!(sent.len(), 1);
            assert_eq!(sent[0].radius, 6.0);
            assert_eq!(sent[0].pos, big.pos);
        }
        // Next frame the old fire is not held up by the old brighter report.
        lit(&mut lights, 0.0, &[big], 1.0);
        let calmer = lit(&mut lights, 0.1, &[small], 1.0);
        assert_eq!(calmer[0].radius, 2.0);
    }

    #[test]
    fn a_building_falling_is_one_fire_not_a_dozen() {
        // Flames thrown at random points over a footprint, a dozen a frame.
        let mut lights = Lights::default();
        for f in 0..20 {
            let glows: Vec<Glow> = (0..12)
                .map(|k| {
                    let a = (f * 12 + k) as f32 * 2.399;
                    Glow {
                        radius: 5.3,
                        strength: 1.4,
                        ..glow(10.0 + a.cos() * 1.2, 10.0 + a.sin() * 1.2)
                    }
                })
                .collect();
            lights.frame(0.07, glows, HERE, 40.0, 1.0, BASE_LIGHTS);
        }
        assert!(lights.items.len() <= 2, "{}", lights.items.len());
    }

    #[test]
    fn the_biggest_nearest_lights_are_sent_and_the_last_few_fade_in_rank() {
        let mut lights = Lights::default();
        let glows: Vec<Glow> = (0..100).map(|i| glow(i as f32 * 2.0, 0.0)).collect();
        let sent = lights.frame(0.0, glows, Vec2::new(100.0, 0.0), 40.0, 1.0, BASE_LIGHTS);
        assert_eq!(sent.len(), BASE_LIGHTS);
        for l in &sent {
            assert!(
                (l.pos.x - 100.0).abs() <= BASE_LIGHTS as f32 + 2.0,
                "{}",
                l.pos.x
            );
        }
        let peak = sent.iter().map(|l| l.color[0]).fold(0.0, f32::max);
        let weakest = sent.iter().map(|l| l.color[0]).fold(f32::MAX, f32::min);
        assert!(
            weakest < peak * 0.4,
            "the last ranks are faded: {weakest} {peak}"
        );
        // A big fire a little farther off beats a dim lamp at the middle.
        let mut lights = Lights::default();
        let fire = Glow {
            radius: 7.0,
            strength: 1.4,
            ..glow(30.0, 5.0)
        };
        let lamps: Vec<Glow> = (0..30)
            .map(|i| Glow {
                strength: 0.1,
                ..glow(5.0 + i as f32 * 0.7, 5.0)
            })
            .chain([fire])
            .collect();
        let sent = lights.frame(0.0, lamps, HERE, 40.0, 1.0, BASE_LIGHTS);
        assert!(sent.iter().any(|l| l.radius == 7.0));
    }

    #[test]
    fn lights_are_hdr_colour_and_far_cameras_get_none_with_a_fade_before() {
        let mut lights = Lights::default();
        let sent = lights.frame(0.0, [glow(5.0, 5.0)], HERE, 40.0, 1.0, BASE_LIGHTS);
        let c = sent[0].color;
        assert!(c[0] > c[1] && c[1] > c[2] && c[2] > 0.0, "{c:?}");
        assert!(
            c[0] > 1.0,
            "a lamp is brighter than sunlit paint's half: {c:?}"
        );
        let high = lit_at(&mut lights, 125.0);
        assert!(high[0].color[0] < c[0] && high[0].color[0] > 0.0);
        assert!(lit_at(&mut lights, 141.0).is_empty());
    }

    fn lit_at(lights: &mut Lights, distance: f32) -> Vec<PointLight> {
        lights.frame(0.0, [glow(5.0, 5.0)], HERE, distance, 1.0, BASE_LIGHTS)
    }

    #[test]
    fn a_fire_in_the_fog_is_not_a_light() {
        let mut glows = vec![glow(5.5, 5.5), glow(40.5, 7.5), glow(-0.5, 3.0)];
        in_sight(&mut glows, |(x, _)| (0..20).contains(&x));
        assert_eq!(glows.len(), 1);
        assert_eq!(glows[0].pos.x, 5.5);
    }

    #[test]
    fn a_new_match_starts_dark() {
        let mut lights = Lights::default();
        lit(&mut lights, 0.0, &[glow(5.0, 5.0)], 1.0);
        lights.clear();
        assert!(lit(&mut lights, 0.0, &[], 1.0).is_empty());
    }

    fn burst(x: f32) -> Flash {
        Flash {
            pos: glam::Vec3::new(x, 1.0, 5.0),
            color: [255, 200, 120],
            radius: 5.0,
            strength: 1.5,
            life: 0.4,
            shock: 0.0,
        }
    }

    fn big_burst(x: f32) -> Flash {
        Flash {
            strength: 3.0,
            ..burst(x)
        }
    }

    #[test]
    fn a_flash_rises_then_dies_away_and_is_gone_at_the_end_of_its_life() {
        let mut lights = Lights::default();
        lights.flash([burst(5.0)]);
        let level = |lights: &mut Lights, dt| {
            lights
                .frame(dt, [], HERE, 40.0, 1.0, MAX_LIGHTS)
                .first()
                .map_or(0.0, |l| l.color[0])
        };
        let rising = level(&mut lights, 0.02);
        let top = level(&mut lights, 0.04);
        let later = level(&mut lights, 0.15);
        assert!(rising > 0.0 && top > rising, "{rising} {top}");
        assert!(later < top);
        assert_eq!(level(&mut lights, 0.5), 0.0);
        assert!(lights.bursts.is_empty());
    }

    #[test]
    fn a_flash_shows_by_day_but_dimmer_than_at_night() {
        let at = |darkness: f32| {
            let mut lights = Lights::default();
            lights.flash([burst(5.0)]);
            lights.frame(0.04, [], HERE, 40.0, darkness, MAX_LIGHTS)[0].color[0]
        };
        assert!(at(0.0) > 0.0);
        assert!(at(0.0) < at(1.0) * 0.5);
    }

    #[test]
    fn ultra_has_forty_lights_until_the_governor_sheds_the_extra_sixteen() {
        assert_eq!(light_cap(true, 0), MAX_LIGHTS);
        assert_eq!(MAX_LIGHTS, 40);
        assert_eq!(light_cap(true, gc_render::SHED_LIGHTS_AT - 1), MAX_LIGHTS);
        assert_eq!(light_cap(true, gc_render::SHED_LIGHTS_AT), BASE_LIGHTS);
        assert_eq!(light_cap(false, 0), BASE_LIGHTS);
        // Forty glows fill forty lights on Ultra and 24 otherwise.
        let glows: Vec<Glow> = (0..60).map(|i| glow(5.0 + i as f32 * 4.0, 5.0)).collect();
        let sent = |cap| {
            Lights::default()
                .frame(0.0, glows.clone(), HERE, 40.0, 1.0, cap)
                .len()
        };
        assert_eq!(sent(light_cap(true, 0)), MAX_LIGHTS);
        assert_eq!(sent(light_cap(false, 0)), BASE_LIGHTS);
    }

    #[test]
    fn flashes_cannot_push_the_fires_out() {
        let glows: Vec<Glow> = (0..60).map(|i| glow(5.0 + i as f32 * 4.0, 5.0)).collect();
        let mut lights = Lights::default();
        lights.flash((0..10).map(|i| burst(5.0 + i as f32)));
        let sent = lights.frame(0.04, glows.clone(), HERE, 40.0, 1.0, BASE_LIGHTS);
        assert_eq!(sent.len(), BASE_LIGHTS);
        // A quarter of the places at most are the flashes' while fires
        // want them; the glow at a given rank does not move with them.
        assert_eq!(
            sent.iter().filter(|l| l.radius == 5.0).count(),
            BASE_LIGHTS / BURST_SHARE
        );
        let mut quiet = Lights::default();
        let none = quiet.frame(0.04, glows, HERE, 40.0, 1.0, BASE_LIGHTS);
        let (a, b) = (
            sent.iter().find(|l| l.radius == 3.0).unwrap(),
            none.iter().find(|l| l.radius == 3.0).unwrap(),
        );
        assert_eq!(
            a.color, b.color,
            "the best fire is the same lit with or without a melee"
        );
        // With no fires the flashes have all the places.
        let mut alone = Lights::default();
        alone.flash((0..10).map(|i| burst(5.0 + i as f32)));
        assert_eq!(
            alone.frame(0.04, [], HERE, 40.0, 1.0, BASE_LIGHTS).len(),
            10
        );
    }

    #[test]
    fn flashes_light_only_on_ultra_and_never_under_clarity_or_reduced_shake() {
        assert!(flashes_lit(true, false, false));
        assert!(!flashes_lit(false, false, false));
        assert!(!flashes_lit(true, true, false));
        assert!(!flashes_lit(true, false, true));
    }

    #[test]
    fn no_more_than_three_big_flashes_start_in_a_second() {
        let mut lights = Lights::default();
        lights.flash((0..8).map(|i| big_burst(5.0 + i as f32)));
        assert_eq!(lights.bursts.len(), 3);
        // Small ones have a looser limit of their own.
        lights.flash((0..4).map(|i| burst(30.0 + i as f32)));
        assert_eq!(lights.bursts.len(), 7);
        // A second later there is room again.
        lights.frame(1.1, [], HERE, 40.0, 1.0, MAX_LIGHTS);
        lights.flash([big_burst(5.0)]);
        assert_eq!(lights.bursts.len(), 1);
    }

    #[test]
    fn no_more_than_twelve_small_flashes_start_in_a_second() {
        let mut lights = Lights::default();
        lights.flash((0..30).map(|i| burst(5.0 + i as f32)));
        assert_eq!(lights.bursts.len(), SMALL_PER_SECOND);
        lights.frame(1.1, [], HERE, 40.0, 1.0, MAX_LIGHTS);
        lights.flash([burst(5.0)]);
        assert_eq!(lights.bursts.len(), 1);
    }
}
