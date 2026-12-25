//! How the hero abilities and faction powers look (docs/44-hero-abilities.md,
//! docs/03-factions.md) in the realistic look: each its own shapes on the
//! ground at its true reach ([`Sigil`]), cuts, beams and chains in the air
//! ([`Ribbon`]), and fire, smoke and lights in its faction's colours: the
//! Clans' vermilion and gold, the Choir's pale prism, the Brood's acid green
//! and bruise purple, the Concord's ghost green and ledger gold.
//!
//! Only a picture. A cast is told by the simulation ([`Spells::cast`]); what a
//! power does to a regiment is seen from its state each frame
//! ([`Spells::block`]). How long each shows follows the ability's own time
//! (`gc_sim::abilities`), but nothing here can change a match.

use std::collections::HashMap;
use std::f32::consts::TAU;

use gc_ai::Faction;
use gc_render::{Band, Effects, HitStyle, Mark, Ribbon, Rim, Sigil};
use gc_sim::RegimentHandle;
use gc_sim::abilities::Kit;
use glam::{Vec2, Vec3};

use crate::buildings::Aura;
use crate::land::smooth;
use crate::siege::Style;

type Rgb = [u8; 3];

const VERMILION: Rgb = [255, 70, 14];
const GOLD: Rgb = [255, 184, 84];
const FOX: Rgb = [58, 118, 255];
const FOX_HEART: Rgb = [170, 215, 255];
pub(crate) const ICE: Rgb = [96, 176, 255];
pub(crate) const GLASS: Rgb = [225, 240, 255];
pub(crate) const VIOLET: Rgb = [150, 104, 255];
pub(crate) const ACID: Rgb = [120, 214, 26];
pub(crate) const ACID_HEART: Rgb = [206, 255, 96];
/// What the Brood's guts carry.
pub(crate) const GRUB: Rgb = [255, 170, 206];
pub(crate) const BRUISE: Rgb = [150, 36, 172];
const SPORE: Rgb = [196, 142, 60];
pub(crate) const GHOST: Rgb = [44, 206, 134];
pub(crate) const GHOST_HEART: Rgb = [186, 255, 214];
const COIN: Rgb = [226, 150, 30];
const COIN_HEART: Rgb = [255, 226, 140];
const DEBT: Rgb = [224, 36, 40];
const PALE_DUST: Rgb = [198, 194, 210];
const EARTH: Rgb = [122, 100, 76];

/// A regiment further than this from where it was a tick ago did not walk.
pub(crate) const LEAP_TILES: f32 = 4.0;
/// The most spells at work at once; the oldest go.
const MOST: usize = 96;

/// A regiment as it is drawn this frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Body {
    /// Its middle, on the ground.
    pub at: Vec3,
    pub facing: Vec2,
    /// Half its block's width and depth.
    pub half: Vec2,
    pub faction: Faction,
    /// The simulation's ticks left of each [`Aura`], in [`AURAS`]' order.
    pub auras: [u16; AURAS.len()],
    pub cocoon: bool,
}

/// The auras in the order of [`Body::auras`].
pub(crate) const AURAS: [Aura; 7] = [
    Aura::Haste,
    Aura::March,
    Aura::Steadfast,
    Aura::Spectral,
    Aura::Sung,
    Aura::Acid,
    Aura::Spores,
];
const SPECTRAL: usize = 3;

/// What is at work.
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Cast(Kit, u8),
    /// A power or a summoning took hold of a regiment.
    Took(Aura, Faction),
    /// A regiment shifted from one place to another.
    Shift,
    /// A brood came out of its cocoons.
    Hatch,
    /// A building gave way.
    Down(Style),
    /// A building of the Brood is done growing.
    Grown,
}

#[derive(Clone, Debug)]
struct Live {
    what: What,
    /// Who cast it, or the regiment it took hold of: it goes with them.
    who: RegimentHandle,
    follows: bool,
    /// Where the caster stood, and where the spell was aimed.
    from: Vec3,
    at: Vec3,
    half: Vec2,
    facing: Vec2,
    /// The regiments it works on.
    on: Vec<RegimentHandle>,
    /// Buildings it works on: the middle and how wide.
    halls: Vec<(Vec3, f32)>,
    age: f32,
    lasts: f32,
    seed: u8,
}

/// A cast as it is told.
#[derive(Clone, Debug)]
pub(crate) struct Told {
    pub kit: Kit,
    pub slot: u8,
    pub hero: RegimentHandle,
    pub from: Vec3,
    pub at: Vec3,
    pub on: Vec<RegimentHandle>,
    pub halls: Vec<(Vec3, f32)>,
}

/// How far ability `slot` of `kit` reaches from its place, in tiles, and
/// whether it is the caster's own side it works on: whom
/// [`Told::on`] should name. None for one that names nobody.
pub(crate) fn reach(kit: Kit, slot: u8) -> Option<(f32, bool)> {
    match (kit, slot) {
        (Kit::Daimyo, 0) | (Kit::Maestro, 0) => Some((12.0, true)),
        (Kit::Queen, 1) => Some((20.0, true)),
        (Kit::Whisperer, 1) => Some((20.0, false)),
        (Kit::HollowBell, 1) => Some((14.0, false)),
        (Kit::Whisperer, 0) => Some((5.0, false)),
        (Kit::HollowBell | Kit::Usurer, _) => Some((1.5, false)),
        _ => None,
    }
}

/// How long it shows, in seconds.
fn lasts(kit: Kit, slot: u8) -> f32 {
    match (kit, slot) {
        (Kit::Daimyo, 0) => 4.0,
        (Kit::Daimyo, _) => 20.0,
        (Kit::Ronin, 0) => 1.6,
        (Kit::Ronin, _) => 3.2,
        (Kit::Onmyoji, 0) => 3.5,
        (Kit::Onmyoji, _) => 10.5,
        (Kit::Queen, 0) => 4.0,
        (Kit::Queen, _) => 15.0,
        (Kit::Devourer, 0) => 5.0,
        (Kit::Devourer, _) => 3.4,
        (Kit::Whisperer, 0) => 5.0,
        (Kit::Whisperer, _) => 10.0,
        (Kit::Maestro, 0) => 10.0,
        (Kit::Maestro, _) => 30.0,
        (Kit::Refractor, 0) => 7.0,
        (Kit::Refractor, _) => 7.0,
        (Kit::HollowBell, 0) => 3.0,
        (Kit::HollowBell, _) => 3.5,
        (Kit::Magnate, _) => 30.0,
        (Kit::Undertaker, 0) => 4.0,
        (Kit::Undertaker, _) => 15.0,
        (Kit::Usurer, 0) => 3.4,
        (Kit::Usurer, _) => 4.0,
    }
}

/// What a frame's spells draw into.
struct Brush<'a> {
    fx: &'a mut Effects,
    sigils: &'a mut Vec<Sigil>,
    ribbons: &'a mut Vec<Ribbon>,
    ground: &'a dyn Fn(Vec2) -> f32,
    dt: f32,
}

/// A number from 0 to 1 by two others, the same every time.
fn chance(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9e37_79b9) ^ b.wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

/// Fast at first, easing to rest at 1 when `x` is 1.
fn rush(x: f32) -> f32 {
    1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3)
}

/// Up in `rise` seconds, and down over the last `fall` of `lasts`.
fn swell(age: f32, rise: f32, lasts: f32, fall: f32) -> f32 {
    smooth(0.0, rise, age) * (1.0 - smooth(lasts - fall, lasts, age))
}

fn flat(v: Vec2) -> Vec3 {
    Vec3::new(v.x, 0.0, v.y)
}

fn xz(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

impl Brush<'_> {
    fn on_ground(&self, at: Vec2) -> Vec3 {
        Vec3::new(at.x, (self.ground)(at), at.y)
    }

    /// Whether `when` falls in this frame of a spell now `age` old.
    fn at(&self, age: f32, when: f32) -> bool {
        // (Its first frame is already one step on.)
        self.dt > 0.0 && age >= when && (age - self.dt < when || age <= self.dt)
    }

    /// How many times a thing done every `every` seconds comes round in this
    /// frame: the numbers of them.
    fn beats(&self, age: f32, every: f32) -> std::ops::Range<u32> {
        let n = |t: f32| (t.max(0.0) / every).ceil() as u32;
        n(age - self.dt)..n(age)
    }

    #[allow(clippy::too_many_arguments)]
    fn mark(
        &mut self,
        mark: Mark,
        at: Vec3,
        radius: f32,
        (color, heart): (Rgb, Rgb),
        age: f32,
        grow: f32,
        strength: f32,
        seed: u8,
    ) {
        if strength > 0.01 {
            self.sigils.push(Sigil {
                at: xz(at),
                half: Vec2::splat(radius),
                dir: Vec2::Y,
                mark,
                rim: Rim::Fire,
                color,
                heart,
                age,
                grow,
                strength,
                seed,
            });
        }
    }

    /// A wave out to `radius` that starts at `starts` and takes `takes`.
    fn wave(&mut self, at: Vec3, radius: f32, c: (Rgb, Rgb), age: f32, starts: f32, takes: f32) {
        let t = (age - starts) / takes;
        if (0.0..1.4).contains(&t) {
            let fade = 1.0 - smooth(0.75, 1.4, t);
            self.mark(Mark::Wave, at, radius, c, age, rush(t), fade, 0);
        }
    }

    fn rim(&mut self, body: &Body, rim: Rim, (color, heart): (Rgb, Rgb), age: f32, strength: f32) {
        if strength > 0.01 {
            self.sigils.push(Sigil {
                at: xz(body.at),
                half: body.half + 0.95,
                dir: body.facing,
                mark: Mark::Rim,
                rim,
                color,
                heart,
                age,
                grow: 1.0,
                strength,
                seed: 0,
            });
        }
    }

    #[allow(clippy::too_many_arguments)] // one line of a drawing list
    fn streak(
        &mut self,
        from: Vec3,
        to: Vec3,
        half: f32,
        (color, heart): (Rgb, Rgb),
        age: f32,
        grow: f32,
        strength: f32,
    ) {
        let way = xz(to - from);
        if strength > 0.01 && way.length() > 0.1 {
            self.sigils.push(Sigil {
                at: xz((from + to) * 0.5),
                half: Vec2::new(half, way.length() * 0.5),
                dir: way.normalize(),
                mark: Mark::Streak,
                rim: Rim::Fire,
                color,
                heart,
                age,
                grow,
                strength,
                seed: (from.x * 7.0) as u8,
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn band(
        &mut self,
        band: Band,
        from: Vec3,
        to: Vec3,
        bend: Vec3,
        half: f32,
        (color, heart): (Rgb, Rgb),
        age: f32,
        grow: f32,
        strength: f32,
    ) {
        if strength > 0.01 {
            self.ribbons.push(Ribbon {
                from,
                to,
                bend,
                half,
                band,
                color,
                heart,
                age,
                grow,
                strength,
                seed: ((from.x + to.z) * 5.0) as i32 as u8,
            });
        }
    }

    /// A shaft of light `tall` over `at`.
    fn pillar(&mut self, at: Vec3, tall: f32, half: f32, c: (Rgb, Rgb), age: f32, strength: f32) {
        let up = at + Vec3::Y * tall;
        self.band(
            Band::Pillar,
            at,
            up,
            Vec3::ZERO,
            half,
            c,
            age,
            1.0,
            strength,
        );
    }

    /// A sword's cut across `at` at a man's height, `long` tiles, its way by
    /// `turn`; it lands in a tenth of a second and hangs for `hangs`.
    fn cut(&mut self, at: Vec3, long: f32, turn: f32, c: (Rgb, Rgb), age: f32, hangs: f32) {
        if !(0.0..hangs).contains(&age) {
            return;
        }
        let dir = flat(Vec2::from_angle(turn));
        let side = flat(Vec2::from_angle(turn + TAU / 4.0));
        let tilt = Vec3::Y * ((turn * 3.7).sin() * 0.35 * long.min(2.0));
        let from = at - dir * (long * 0.5) - tilt;
        let to = at + dir * (long * 0.5) + tilt;
        let fade = 1.0 - smooth(hangs * 0.35, hangs, age);
        let bend = side * (long * 0.2);
        self.band(
            Band::Slash,
            from,
            to,
            bend,
            0.12 * long,
            c,
            age,
            rush(age / 0.1),
            fade,
        );
    }
}

#[derive(Default)]
pub(crate) struct Spells {
    /// Whether the renderer draws them; the old look stands in where it
    /// doesn't.
    on: bool,
    live: Vec<Live>,
    /// The regiments drawn this frame, and those of the last one with how
    /// long each aura has been on them.
    bodies: HashMap<RegimentHandle, Body>,
    held: HashMap<RegimentHandle, Held>,
    told: u32,
    sigils: Vec<Sigil>,
    ribbons: Vec<Ribbon>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Held {
    /// Seconds each aura has been on, and has been fading since it went.
    since: [f32; AURAS.len()],
    fades: [f32; AURAS.len()],
    cocoon: bool,
    /// Seconds since it was first seen.
    age: f32,
    seen: bool,
}

/// Seconds an aura takes to go once its power is over.
const FADE: f32 = 0.6;

impl Spells {
    pub fn set_on(&mut self, on: bool) {
        self.on = on;
        if !on {
            self.clear();
        }
    }

    pub fn on(&self) -> bool {
        self.on
    }

    pub fn clear(&mut self) {
        self.live.clear();
        self.bodies.clear();
        self.held.clear();
    }

    fn begin(&mut self, mut spell: Live) {
        self.told = self.told.wrapping_add(1);
        spell.seed = (chance(self.told, 7) * 255.0) as u8;
        if self.live.len() >= MOST {
            self.live.remove(0);
        }
        self.live.push(spell);
    }

    /// A hero cast an ability the viewer sees.
    pub fn cast(&mut self, told: Told) {
        let Told {
            kit,
            slot,
            hero,
            from,
            at,
            on,
            halls,
        } = told;
        let way = xz(at - from).normalize_or(Vec2::Y);
        self.begin(Live {
            what: What::Cast(kit, slot),
            who: hero,
            follows: matches!(
                (kit, slot),
                (Kit::Daimyo, _)
                    | (Kit::Ronin, 1)
                    | (Kit::Queen, 1)
                    | (Kit::Whisperer, 1)
                    | (Kit::Maestro, _)
                    | (Kit::Refractor, 0)
                    | (Kit::HollowBell, 1)
            ),
            from,
            at,
            half: Vec2::ONE,
            facing: way,
            on,
            halls,
            age: 0.0,
            lasts: lasts(kit, slot),
            seed: 0,
        });
    }

    /// Regiment `who` was at `from` a tick ago and is at `to` now, `half` its
    /// block, further than legs could have taken it ([`LEAP_TILES`]).
    pub fn moved(&mut self, who: RegimentHandle, from: Vec3, to: Vec3, half: Vec2) {
        if !self.on {
            return;
        }
        self.begin(Live {
            what: What::Shift,
            who,
            follows: false,
            from,
            at: to,
            half,
            facing: Vec2::Y,
            on: Vec::new(),
            halls: Vec::new(),
            age: 0.0,
            lasts: 1.8,
            seed: 0,
        });
    }

    /// A building made of `style`, `half` its size, gave way at `at`.
    pub fn fell(&mut self, at: Vec3, half: Vec2, style: Style) {
        self.building(What::Down(style), at, half, 6.0);
    }

    /// A building of the Brood at `at`, `half` its size, is grown.
    pub fn grew(&mut self, at: Vec3, half: Vec2) {
        self.building(What::Grown, at, half, 3.5);
    }

    fn building(&mut self, what: What, at: Vec3, half: Vec2, lasts: f32) {
        if !self.on {
            return;
        }
        self.begin(Live {
            what,
            who: RegimentHandle {
                index: u32::MAX,
                generation: 0,
            },
            follows: false,
            from: at,
            at,
            half,
            facing: Vec2::Y,
            on: Vec::new(),
            halls: Vec::new(),
            age: 0.0,
            lasts,
            seed: 0,
        });
    }

    /// Regiment `who` is drawn this frame as `body`.
    pub fn block(&mut self, who: RegimentHandle, body: Body) {
        if self.on {
            self.bodies.insert(who, body);
        }
    }

    /// The shapes of the frame `dt` seconds after the last, their lights and
    /// smoke into `fx`. `more` adds what stands on the field (a power's hold
    /// on a building, chords), and `sees` says whether a ball is in view.
    pub fn frame(
        &mut self,
        fx: &mut Effects,
        dt: f32,
        ground: &dyn Fn(Vec2) -> f32,
        threads: impl IntoIterator<Item = Ribbon>,
        sites: impl IntoIterator<Item = Sigil>,
        sees: impl Fn(Vec3, f32) -> bool,
    ) -> (&[Sigil], &[Ribbon]) {
        self.sigils.clear();
        self.ribbons.clear();
        if !self.on {
            return (&self.sigils, &self.ribbons);
        }
        let mut bodies = std::mem::take(&mut self.bodies);
        self.hold(&bodies, dt);
        let mut brush = Brush {
            fx,
            sigils: &mut self.sigils,
            ribbons: &mut self.ribbons,
            ground,
            dt,
        };
        for spell in &mut self.live {
            spell.age += dt;
            if spell.follows
                && let Some(b) = bodies.get(&spell.who)
            {
                spell.at = b.at;
                (spell.half, spell.facing) = (b.half, b.facing);
            }
            spell.draw(&mut brush, &bodies);
        }
        self.live.retain(|s| s.age < s.lasts);
        for (who, body) in &bodies {
            if let Some(held) = self.held.get(who) {
                auras(&mut brush, body, held);
            }
        }
        // (Kept for its room.)
        bodies.clear();
        self.bodies = bodies;
        self.ribbons.extend(threads);
        self.sigils.extend(sites);
        // (What is out of view would only take the place of what isn't.)
        (self.sigils).retain(|s| {
            let at = Vec3::new(s.at.x, ground(s.at), s.at.y);
            sees(at, s.half.length() * 1.06 + 2.0)
        });
        (&self.sigils, &self.ribbons)
    }

    /// Keep count of what each regiment is under, and begin a spell where a
    /// power has just taken hold.
    fn hold(&mut self, bodies: &HashMap<RegimentHandle, Body>, dt: f32) {
        for h in self.held.values_mut() {
            h.seen = false;
        }
        let mut begun = Vec::new();
        for (&who, body) in bodies {
            let new = !self.held.contains_key(&who);
            let held = self.held.entry(who).or_default();
            held.seen = true;
            held.age += dt;
            let mut begin = |what, lasts| {
                begun.push(Live {
                    what,
                    who,
                    follows: true,
                    from: body.at,
                    at: body.at,
                    half: body.half,
                    facing: body.facing,
                    on: Vec::new(),
                    halls: Vec::new(),
                    age: 0.0,
                    lasts,
                    seed: 0,
                });
            };
            for (k, aura) in AURAS.into_iter().enumerate() {
                if body.auras[k] > 0 {
                    // One already under it when first seen (come out of the
                    // fog, a match joined late) makes no show of it, but for
                    // the newly raised, who are always new.
                    let fresh = !new
                        || (k == SPECTRAL
                            && u32::from(body.auras[k]) > 28 * gc_sim::TICKS_PER_SECOND);
                    let shows = !matches!(aura, Aura::Sung | Aura::Acid | Aura::Spores);
                    if held.since[k] == 0.0 && held.fades[k] == 0.0 && fresh && shows {
                        begin(What::Took(aura, body.faction), 3.0);
                    }
                    held.since[k] += dt.max(1e-3);
                    held.fades[k] = FADE;
                } else if held.fades[k] > 0.0 {
                    held.fades[k] = (held.fades[k] - dt).max(0.0);
                    if held.fades[k] == 0.0 {
                        held.since[k] = 0.0;
                    }
                }
            }
            if held.cocoon && !body.cocoon {
                begin(What::Hatch, 2.5);
            }
            held.cocoon = body.cocoon;
        }
        self.held.retain(|_, h| h.seen);
        for spell in begun {
            self.begin(spell);
        }
    }
}

/// The look of each aura that lasts, round `body`.
fn auras(b: &mut Brush, body: &Body, held: &Held) {
    for (k, aura) in AURAS.into_iter().enumerate() {
        let strength = smooth(0.0, 0.5, held.since[k]) * (held.fades[k] / FADE);
        if strength <= 0.0 {
            continue;
        }
        let area = body.half.x * body.half.y;
        let (rim, color, share, lights) = match aura {
            Aura::Haste => (Rim::Current, (ICE, GLASS), 1.0, 1.4),
            Aura::March => (Rim::March, (VERMILION, GOLD), 0.8, 0.5),
            Aura::Steadfast => (Rim::Fire, (GOLD, COIN_HEART), 0.8, 1.2),
            Aura::Spectral => match body.faction {
                Faction::EmberClans => (Rim::Mist, (VERMILION, GOLD), 0.5, 1.0),
                Faction::Brood => (Rim::Seethe, (ACID, ACID_HEART), 0.5, 0.4),
                Faction::Choir => (Rim::Mist, (VIOLET, GLASS), 0.5, 0.8),
                Faction::CarrionConcord => (Rim::Mist, (GHOST, GHOST_HEART), 0.75, 1.0),
            },
            Aura::Sung => (Rim::Sound, (VIOLET, GLASS), 0.6, 0.0),
            Aura::Acid => (Rim::Seethe, (ACID, ACID_HEART), 0.9, 0.0),
            Aura::Spores => (Rim::Seethe, (SPORE, GOLD), 0.8, 0.0),
        };
        b.rim(body, rim, color, held.since[k], strength * share);
        let rate = lights * (2.0 + area * 0.25) * strength * b.dt;
        b.fx.spirits(body.at, body.half.max_element(), color.0, rate, (0.09, 1.0));
    }
    if body.cocoon {
        let c = (ACID, ACID_HEART);
        b.rim(body, Rim::Seethe, c, held.age, 0.8);
        let rate = (1.0 + body.half.x) * b.dt;
        b.fx.spirits(body.at, body.half.max_element(), ACID, rate, (0.07, 0.6));
    }
}

impl Live {
    fn draw(&self, b: &mut Brush, bodies: &HashMap<RegimentHandle, Body>) {
        match self.what {
            What::Cast(kit, slot) => self.ability(kit, slot, b, bodies),
            What::Took(aura, faction) => self.took(aura, faction, b),
            What::Shift => self.shift(b),
            What::Hatch => self.hatch(b),
            What::Down(style) => self.down(style, b),
            What::Grown => self.grown(b),
        }
    }

    fn rand(&self, k: u32) -> f32 {
        chance(k, 100 + u32::from(self.seed))
    }

    /// The `k`th place of many spread evenly at random over a disc.
    fn spot(&self, k: u32, radius: f32) -> Vec2 {
        Vec2::from_angle(self.rand(k * 2) * TAU) * (self.rand(k * 2 + 1).sqrt() * radius)
    }

    fn ability(&self, kit: Kit, slot: u8, b: &mut Brush, bodies: &HashMap<RegimentHandle, Body>) {
        let (t, at, dt) = (self.age, self.at, b.dt);
        let chest = Vec3::Y * 0.7;
        let on = || self.on.iter().filter_map(|h| bodies.get(h));
        let ember = (VERMILION, GOLD);
        let end = self.lasts;
        match (kit, slot) {
            // ------------------------------------------- the Ember Clans
            (Kit::Daimyo, 0) => {
                // The sun rises under him and runs out over his men.
                if b.at(t, 0.0) {
                    b.fx.flash(at + chest, GOLD, 13.0, 3.0, 0.6, 5.0);
                    b.fx.starburst(at + chest, GOLD, 40.0, 7.0);
                    b.fx.spirits(at, 1.5, GOLD, 30.0, (0.14, 4.0));
                }
                b.wave(at, 12.0, ember, t, 0.0, 0.85);
                let sun = swell(t, 0.2, 2.6, 1.0);
                b.mark(Mark::Sun, at, 4.5, ember, t, rush(t / 0.5) * 1.1, sun, 0);
                b.pillar(at, 10.0, 1.3, ember, t, 1.0 - smooth(0.4, 1.5, t));
                for body in on() {
                    let reached = xz(body.at).distance(xz(at)) / 12.0 * 0.6;
                    let k = swell(t - reached, 0.25, end - reached, 1.2);
                    b.rim(body, Rim::Fire, ember, t, k);
                    if b.at(t, reached) {
                        let n = 8.0 + body.half.x * 4.0;
                        b.fx.spirits(body.at, body.half.max_element(), GOLD, n, (0.13, 3.0));
                    }
                }
            }
            (Kit::Daimyo, _) => {
                if b.at(t, 0.0) {
                    b.fx.flash(at + chest, GOLD, 18.0, 3.0, 0.8, 8.0);
                    b.fx.starburst(at + chest, GOLD, 70.0, 10.0);
                    b.fx.dust_cloud(at, 1.6, 4.0, EARTH);
                }
                b.wave(at, 20.0, ember, t, 0.0, 1.1);
                let sun = swell(t, 0.3, end, 2.0) * (0.5 + 0.5 * (1.0 - smooth(2.0, 5.0, t)));
                b.mark(Mark::Sun, at, 7.0, ember, t, rush(t / 0.7) * 1.1, sun, 0);
                b.pillar(at, 16.0, 2.0, ember, t, 1.0 - smooth(1.0, 3.0, t));
                // Four fires burn at the corners of his ground.
                for k in 0..4 {
                    let a = TAU * (k as f32 + 0.5) / 4.0;
                    let foot = b.on_ground(xz(at) + Vec2::from_angle(a) * 5.6);
                    if t < 6.0 {
                        b.fx.witchfire(foot, 0.5 * swell(t, 0.3, 6.0, 1.5), [255; 3], 1.0);
                    }
                }
                b.fx.spirits(at, 5.0, GOLD, 9.0 * dt * sun, (0.12, 2.0));
            }
            (Kit::Ronin, 0) => {
                let (from, to) = (self.from, at);
                let way = to - from;
                let long = way.length().max(0.5);
                let side = flat(xz(way).perp().normalize_or(Vec2::X));
                if b.at(t, 0.0) {
                    b.fx.dust_burst(from, 1.2, 6.0, EARTH);
                    b.fx.dust_burst(to, 1.6, 8.0, EARTH);
                    b.fx.flash(to + chest, GOLD, 6.0, 2.5, 0.3, 2.0);
                    b.fx.sparks(to + chest, way.normalize_or_zero(), 26.0);
                }
                // One long stroke, and its echo.
                let fade = 1.0 - smooth(0.3, 0.95, t);
                let past = to + way / long * 0.8;
                b.band(
                    Band::Slash,
                    from + chest,
                    past + chest,
                    side * (long * 0.06) + Vec3::Y * 0.25,
                    0.62,
                    ember,
                    t,
                    rush(t / 0.13),
                    fade,
                );
                b.band(
                    Band::Slash,
                    from + chest * 1.7,
                    past + chest * 0.5,
                    side * (long * -0.05),
                    0.24,
                    (GOLD, GLASS),
                    t,
                    rush((t - 0.05) / 0.13),
                    fade * step(t, 0.05),
                );
                b.streak(from, to, 0.55, ember, t, 1.0, 1.0 - smooth(0.7, 1.6, t));
                // The cuts of those he passed show a breath later.
                for k in 0..(long / 1.4) as u32 {
                    let when = 0.16 + 0.03 * k as f32;
                    let p = from + way * ((k as f32 + 0.7) * 1.4 / long).min(1.0) + chest;
                    b.cut(p, 2.2, self.rand(k) * TAU, ember, t - when, 0.45);
                    if b.at(t, when) {
                        b.fx.sparks(p, side, 8.0);
                    }
                }
            }
            (Kit::Ronin, _) => {
                let ring = swell(t, 0.15, end, 0.5);
                b.mark(Mark::Wave, at, 4.0, ember, t, 1.0, ring * 0.55, self.seed);
                // Fourteen cuts a second, all round him.
                const EVERY: f32 = 0.07;
                const HANGS: f32 = 0.36;
                let newest = (t / EVERY) as u32;
                for k in newest.saturating_sub((HANGS / EVERY) as u32 + 1)..=newest {
                    let began = k as f32 * EVERY;
                    if began > end - 0.4 {
                        continue;
                    }
                    let p = self.spot(k, 3.1);
                    let mid = at + flat(p) + Vec3::Y * (0.4 + 0.9 * self.rand(k + 900));
                    let long = 2.4 + 1.8 * self.rand(k + 500);
                    let turn = self.rand(k + 300) * TAU;
                    b.cut(mid, long, turn, ember, t - began, HANGS);
                    if b.at(t, began) {
                        b.fx.sparks(mid, flat(p), 5.0);
                        if k.is_multiple_of(5) {
                            b.fx.dust_burst(at + flat(p), 0.9, 3.0, EARTH);
                            b.fx.flash(mid, GOLD, 4.0, 1.5, 0.15, 0.0);
                        }
                    }
                }
            }
            // The spirit's own arrival is told by its regiment
            // ([`Live::took`]): here he writes the seal.
            (Kit::Onmyoji, 0) => {
                let k = swell(t, 0.1, end, 1.2);
                b.mark(Mark::Seal, at, 2.6, ember, t, rush(t / 0.7), k, self.seed);
                b.pillar(at, 7.0, 0.8, ember, t, 0.8 * swell(t, 0.3, 1.8, 0.9));
                b.fx.spirits(at, 2.2, GOLD, 16.0 * dt * k, (0.12, 2.6));
            }
            (Kit::Onmyoji, _) => {
                let fox = (FOX, FOX_HEART);
                let k = swell(t, 0.2, end, 0.9);
                b.mark(Mark::Seal, at, 8.0, fox, t, rush(t / 0.9), k, self.seed);
                if b.at(t, 0.0) {
                    b.fx.flash(at + chest, FOX_HEART, 14.0, 2.5, 0.6, 4.0);
                }
                b.wave(at, 8.0, fox, t, 0.0, 0.6);
                // Nine tails of blue fire stand on the circle.
                for tail in 0..9u32 {
                    let a = TAU * tail as f32 / 9.0;
                    let foot = b.on_ground(xz(at) + Vec2::from_angle(a) * 7.0);
                    let lit = smooth(0.1, 0.35, t - tail as f32 * 0.07) * k;
                    if lit > 0.02 {
                        b.fx.witchfire(foot, 1.7 * lit, FOX, lit);
                    }
                }
                // Every beat foxfires fall on those inside.
                for n in b.beats(t, 0.2) {
                    if n as f32 * 0.2 > end - 0.8 {
                        continue;
                    }
                    let foot = b.on_ground(xz(at) + self.spot(n, 6.6));
                    b.fx.starburst(foot + chest * 0.5, FOX_HEART, 12.0, 4.5);
                    b.fx.flash(foot + chest, FOX, 5.0, 1.6, 0.35, 0.0);
                }
                let newest = (t / 0.2) as u32;
                for n in newest.saturating_sub(3)..=newest + 2 {
                    let when = n as f32 * 0.2;
                    if when > end - 0.8 {
                        continue;
                    }
                    let since = t - when;
                    let foot = b.on_ground(xz(at) + self.spot(n, 6.6));
                    // It falls for a third of a second before it lands.
                    if (-0.34..0.12).contains(&since) {
                        let sky = foot + Vec3::new(1.6, 9.0, -1.2);
                        let tip = sky.lerp(foot, smooth(-0.34, 0.0, since));
                        let tail = sky.lerp(foot, smooth(-0.24, 0.12, since));
                        b.band(Band::Pillar, tip, tail, Vec3::ZERO, 0.5, fox, t, 1.0, 1.0);
                    }
                    if (0.0..0.5).contains(&since) {
                        b.fx.witchfire(foot, 1.3, FOX, 1.0 - smooth(0.2, 0.5, since));
                    }
                }
                b.fx.spirits(at, 7.0, FOX, 26.0 * dt * k, (0.13, 2.2));
            }
            // ------------------------------------------------- the Brood
            (Kit::Queen, 0) => {
                let c = (BRUISE, ACID_HEART);
                let k = swell(t, 0.1, end, 1.4);
                b.mark(
                    Mark::Veins,
                    at,
                    3.6,
                    c,
                    t,
                    rush(t / 0.9) * 1.05,
                    k,
                    self.seed,
                );
                for n in b.beats(t, 0.16) {
                    if n < 9 {
                        let foot = b.on_ground(xz(at) + self.spot(n, 2.6));
                        b.fx.slime(foot, ACID, 1.5 + self.rand(n + 60));
                        b.fx.spray(foot, Vec3::Y, gc_render::ICHOR, 6.0);
                    }
                }
                if b.at(t, 0.0) {
                    b.fx.flash(at + chest, ACID, 6.0, 2.0, 0.4, 0.0);
                    b.fx.miasma(at, 1.8, [104, 128, 58], 5.0, 1.8);
                }
            }
            (Kit::Queen, _) => {
                let c = (ACID, ACID_HEART);
                let on_her = swell(t, 0.2, 4.0, 1.5);
                b.wave(at, 20.0, c, t, 0.0, 1.0);
                b.wave(at, 20.0, c, t, 0.4, 1.0);
                b.mark(
                    Mark::Veins,
                    at,
                    9.0,
                    c,
                    t,
                    rush(t / 1.4) * 1.05,
                    on_her,
                    self.seed,
                );
                if b.at(t, 0.0) {
                    b.fx.flash(at + chest, ACID, 16.0, 2.6, 0.6, 5.0);
                    b.fx.miasma(at, 2.5, [104, 128, 58], 8.0, 2.4);
                    b.fx.slime(at, ACID, 4.0);
                }
                for body in on() {
                    let k = swell(t - 0.4, 0.4, end - 0.4, 1.0);
                    b.rim(body, Rim::Seethe, c, t, k);
                    let rate = (1.0 + body.half.x) * 1.4 * dt * k;
                    b.fx.spirits(body.at, body.half.max_element(), ACID, rate, (0.1, 1.4));
                }
            }
            (Kit::Devourer, 0) => {
                let (from, to) = (self.from, at);
                // The ground heaves along the way it dug, then breaks open.
                const DIG: f32 = 0.35;
                let long = xz(to - from).length();
                for n in b.beats(t, 0.03) {
                    let u = n as f32 * 0.03 / DIG;
                    if u < 1.0 {
                        let p = b.on_ground(xz(from).lerp(xz(to), u));
                        b.fx.debris(p, EARTH, 5.0, 0.7);
                        b.fx.dust_burst(p, 0.9, 4.0, EARTH);
                    }
                }
                let soil = 1.0 - smooth(end - 2.0, end, t);
                b.streak(
                    from,
                    to,
                    0.7,
                    (EARTH, EARTH),
                    9.0,
                    rush(t / DIG),
                    0.9 * soil,
                );
                if b.at(t, DIG) {
                    b.fx.flash(to + chest, SPORE, 9.0, 2.0, 0.4, 5.0);
                    b.fx.dust_burst(to, 2.4, 12.0, EARTH);
                    b.fx.debris(to, EARTH, 46.0, 1.7);
                    b.fx.slime(to, BRUISE, 2.6);
                }
                if t > DIG {
                    let grow = rush((t - DIG) / 0.3) * 1.25;
                    let c = (ACID, ACID_HEART);
                    b.mark(Mark::Cracks, to, 4.2, c, t - DIG, grow, soil, self.seed);
                    b.wave(to, 3.0 + 0.1 * long, (EARTH, SPORE), t, DIG, 0.45);
                }
            }
            (Kit::Devourer, _) => {
                let c = (BRUISE, DEBT);
                // Open in a snap, hold, and shut.
                let open = rush(t / 0.3) * (1.0 - smooth(1.9, 2.3, t));
                let cracks = 1.0 - smooth(end - 0.8, end, t);
                b.mark(
                    Mark::Cracks,
                    at,
                    7.5,
                    c,
                    t * 0.5,
                    rush(t / 0.4) * 1.2,
                    cracks,
                    self.seed,
                );
                b.mark(Mark::Maw, at, 5.0, c, t, open, 1.0, self.seed);
                if b.at(t, 0.0) || b.at(t, 2.2) {
                    b.fx.flash(at + chest, DEBT, 11.0, 2.4, 0.5, 6.0);
                    b.fx.dust_burst(at, 3.0, 12.0, EARTH);
                    b.fx.debris(at, EARTH, 50.0, 1.8);
                }
                if b.at(t, 2.2) {
                    b.fx.slime(at, [150, 24, 30], 5.0);
                }
                for n in b.beats(t, 0.12) {
                    if t < 2.0 {
                        let foot = b.on_ground(xz(at) + self.spot(n, 4.6));
                        b.fx.slime(foot, [150, 24, 40], 1.4 + self.rand(n + 40));
                    }
                }
            }
            (Kit::Whisperer, 0) => {
                let k = swell(t, 0.4, end, 1.2);
                let c = (BRUISE, SPORE);
                b.mark(
                    Mark::Ghost,
                    at,
                    5.0,
                    c,
                    t,
                    rush(t / 0.6) * 1.1,
                    k,
                    self.seed,
                );
                b.fx.miasma(at, 4.2, [92, 44, 100], 18.0 * dt * k, 2.4);
                b.fx.miasma(at, 3.6, [112, 82, 40], 9.0 * dt * k, 1.8);
                b.fx.spirits(at, 4.6, [226, 150, 220], 34.0 * dt * k, (0.09, 0.9));
                if b.at(t, 0.0) {
                    b.fx.miasma(at, 3.5, [92, 44, 100], 14.0, 2.6);
                    b.fx.flash(at + chest, BRUISE, 8.0, 1.6, 0.5, 0.0);
                }
            }
            (Kit::Whisperer, _) => {
                let c = (BRUISE, [255, 170, 250]);
                let k = swell(t, 0.3, end, 0.8);
                b.mark(
                    Mark::Veins,
                    at,
                    4.5,
                    c,
                    t,
                    rush(t / 0.8) * 1.05,
                    k * 0.8,
                    self.seed,
                );
                if b.at(t, 0.0) {
                    b.fx.flash(at + chest, BRUISE, 16.0, 2.4, 0.7, 4.0);
                }
                b.wave(at, 20.0, c, t, 0.0, 1.0);
                // A thread to each it holds, from over its head.
                let hand = at + Vec3::Y * 2.8;
                for body in on() {
                    b.rim(body, Rim::Current, c, t, k * 0.8);
                    let reach = body.at.distance(at);
                    for side in [-0.6, 0.0, 0.6] {
                        let across = flat(body.facing.perp()) * (body.half.x * side);
                        let to = body.at + across + Vec3::Y * 1.0;
                        let bend = Vec3::Y * (1.2 + reach * 0.12);
                        b.band(Band::Thread, hand, to, bend, 0.16, c, t, rush(t / 0.6), k);
                    }
                }
            }
            // ------------------------------------------ the Shard Choir
            (Kit::Maestro, 0) => {
                let c = (ICE, GLASS);
                if b.at(t, 0.0) {
                    b.fx.flash(at + chest, GLASS, 13.0, 2.4, 0.6, 4.0);
                }
                let k = swell(t, 0.2, 3.0, 1.2);
                b.mark(Mark::Harmonic, at, 12.0, c, t, rush(t / 0.8), k, self.seed);
                for n in 0..3 {
                    b.wave(at, 12.0, c, t, 0.45 * n as f32, 0.8);
                }
                b.pillar(at, 8.0, 0.8, c, t, 1.0 - smooth(0.8, 2.0, t));
                for body in on() {
                    let k = swell(t - 0.5, 0.4, end - 0.5, 0.8);
                    b.rim(body, Rim::Sound, c, t, k);
                }
            }
            (Kit::Maestro, _) => {
                let c = (VIOLET, GLASS);
                if b.at(t, 0.0) {
                    b.fx.flash(at + chest, GLASS, 18.0, 3.0, 0.9, 7.0);
                    b.fx.spirits(at, 3.0, ICE, 50.0, (0.14, 4.0));
                }
                let k = swell(t, 0.3, 6.0, 2.0);
                b.mark(Mark::Harmonic, at, 10.0, c, t, rush(t / 1.0), k, self.seed);
                b.pillar(at, 14.0, 1.6, c, t, 1.0 - smooth(1.5, 5.0, t));
                let hold = swell(t, 0.8, end, 2.0);
                for &(hall, wide) in &self.halls {
                    let top = hall + Vec3::Y * 3.4;
                    let bend = Vec3::Y * 2.5;
                    b.band(
                        Band::Thread,
                        at + chest * 2.0,
                        top,
                        bend,
                        0.22,
                        c,
                        t,
                        rush(t),
                        k,
                    );
                    b.mark(
                        Mark::Harmonic,
                        hall,
                        wide + 1.6,
                        c,
                        t,
                        1.0,
                        hold * 0.8,
                        self.seed,
                    );
                    b.pillar(hall, 9.0, wide * 0.5, c, t, hold * 0.5);
                }
            }
            (Kit::Refractor, 0) => {
                let c = (ICE, GLASS);
                let k = swell(t, 0.15, end, 0.8);
                if b.at(t, 0.0) {
                    b.fx.flash(at + chest, GLASS, 6.0, 2.4, 0.35, 0.0);
                    b.fx.shards(at + chest, Vec3::Y, 16.0);
                }
                // Three prisms turn about him, each splitting the light.
                for n in 0..3 {
                    let a = TAU * n as f32 / 3.0 + t * 2.2;
                    let p = at + flat(Vec2::from_angle(a)) * 1.5 + Vec3::Y * 1.7;
                    b.band(
                        Band::Beam,
                        at + Vec3::Y * 1.7,
                        p + flat(Vec2::from_angle(a)) * 0.9,
                        Vec3::ZERO,
                        0.3,
                        c,
                        t,
                        1.0,
                        k * 0.75,
                    );
                    b.pillar(p - Vec3::Y * 0.7, 1.9, 0.26, (VIOLET, GLASS), t, k);
                }
                b.mark(Mark::Harmonic, at, 2.6, c, t, 1.0, k * 0.8, self.seed);
            }
            (Kit::Refractor, _) => {
                let c = (ICE, GLASS);
                let far = xz(self.from) + self.facing * 40.0;
                let from = self.from + Vec3::Y * 1.2;
                let to = b.on_ground(far) + Vec3::Y * 1.2;
                let burns = 1.0 - smooth(0.55, 1.1, t);
                b.band(
                    Band::Beam,
                    from,
                    to,
                    Vec3::ZERO,
                    1.5,
                    c,
                    t,
                    rush(t / 0.14),
                    burns,
                );
                // The ground it passed over runs to glass.
                b.streak(
                    self.from,
                    to,
                    1.0,
                    c,
                    t,
                    rush(t / 0.14),
                    1.0 - smooth(end - 3.0, end, t),
                );
                if b.at(t, 0.0) {
                    b.fx.flash(from, GLASS, 12.0, 3.0, 0.6, 3.0);
                }
                for n in b.beats(t, 0.02) {
                    if n < 28 {
                        let u = (n as f32 + 0.5) / 28.0;
                        let p = b.on_ground(xz(self.from) + self.facing * (40.0 * u));
                        let way = flat(self.facing.perp());
                        b.fx.shards(p + chest * 0.4, Vec3::Y + way * (u - 0.5), 9.0);
                        b.fx.starburst(p + chest * 0.5, GLASS, 5.0, 4.0);
                        if n.is_multiple_of(4) {
                            b.fx.flash(p + chest, ICE, 7.0, 2.2, 0.6, 0.0);
                        }
                    }
                }
            }
            (Kit::HollowBell, 0) => {
                let c = (ICE, GLASS);
                for n in 0..4 {
                    b.wave(at, 4.5, c, t, 0.3 * n as f32, 0.6);
                }
                if b.at(t, 0.0) {
                    b.fx.flash(at + chest, GLASS, 8.0, 2.4, 0.5, 4.0);
                    b.fx.dust_cloud(at, 1.4, 3.0, PALE_DUST);
                }
                b.pillar(at, 9.0, 1.4, c, t, 1.0 - smooth(0.3, 1.3, t));
                let hum = self.from + Vec3::Y * 1.4;
                let fade = 1.0 - smooth(0.3, 0.8, t);
                b.band(
                    Band::Thread,
                    hum,
                    at + chest,
                    Vec3::Y,
                    0.4,
                    c,
                    t,
                    rush(t / 0.2),
                    fade,
                );
                for body in on() {
                    b.rim(body, Rim::Sound, c, t, swell(t, 0.1, end, 0.6));
                }
            }
            (Kit::HollowBell, _) => {
                let c = (VIOLET, GLASS);
                for n in 0..5 {
                    let starts = 0.28 * n as f32;
                    b.wave(at, 14.0, c, t, starts, 0.8);
                    if b.at(t, starts) {
                        b.fx.flash(at + chest, GLASS, 14.0, 2.4, 0.5, 9.0);
                        b.fx.dust_cloud(at, 1.8, 4.0, PALE_DUST);
                    }
                }
                let k = swell(t, 0.2, 2.6, 1.0);
                b.mark(
                    Mark::Harmonic,
                    at,
                    14.0,
                    c,
                    t,
                    rush(t / 0.7),
                    k * 0.9,
                    self.seed,
                );
                b.pillar(at, 12.0, 1.8, c, t, 1.0 - smooth(0.8, 2.2, t));
                for body in on() {
                    b.rim(body, Rim::Sound, c, t, swell(t - 0.3, 0.2, end - 0.3, 0.7));
                }
            }
            // --------------------------------------- the Carrion Concord
            (Kit::Magnate, _) => {
                let c = (COIN, COIN_HEART);
                let k = swell(t, 0.2, 4.0, 1.5);
                b.mark(
                    Mark::Ledger,
                    at,
                    4.0,
                    c,
                    t,
                    rush(t / 0.6) * 1.1,
                    k,
                    self.seed,
                );
                if b.at(t, 0.0) {
                    b.fx.flash(at + chest, COIN_HEART, 10.0, 2.4, 0.6, 4.0);
                    b.fx.starburst(at + chest, COIN_HEART, 50.0, 6.0);
                }
                b.pillar(at, 9.0, 1.0, c, t, 1.0 - smooth(0.6, 2.0, t));
                // Red ledgers under every enemy hall, their coin falling away.
                let debt = (DEBT, COIN_HEART);
                let hold = swell(t, 0.6, end, 1.5);
                for &(hall, wide) in &self.halls {
                    b.mark(
                        Mark::Ledger,
                        hall,
                        wide + 2.6,
                        debt,
                        t,
                        rush(t) * 1.1,
                        hold,
                        self.seed,
                    );
                    b.pillar(hall, 11.0, wide * 0.8, debt, t, 0.6 * hold);
                    b.fx.starburst(hall + Vec3::Y * 3.0, COIN_HEART, 9.0 * dt * hold, 3.0);
                }
            }
            (Kit::Undertaker, _) => {
                let c = (GHOST, GHOST_HEART);
                let (radius, k) = if slot == 0 {
                    (8.0, swell(t, 0.25, end, 1.5))
                } else {
                    (10.0, swell(t, 0.4, end, 1.5))
                };
                b.mark(
                    Mark::Ghost,
                    at,
                    radius,
                    c,
                    t,
                    rush(t / 0.8) * 1.15,
                    k,
                    self.seed,
                );
                if b.at(t, 0.0) {
                    b.fx.flash(at + chest, GHOST, 13.0, 2.2, 0.8, 4.0);
                    b.fx.miasma(at, radius * 0.7, [52, 66, 60], 10.0, 2.6);
                }
                if slot != 0 {
                    // It splits bright, then dims so the fight on it shows.
                    let split = k * (1.0 - 0.6 * smooth(0.9, 2.2, t));
                    b.mark(
                        Mark::Cracks,
                        at,
                        9.0,
                        c,
                        0.4,
                        rush(t / 0.7) * 1.15,
                        split,
                        self.seed,
                    );
                    for n in 0..6 {
                        let a = TAU * n as f32 / 6.0;
                        let foot = b.on_ground(xz(at) + Vec2::from_angle(a) * 9.0);
                        b.fx.witchfire(foot, 0.7 * k, GHOST, k);
                    }
                }
                b.fx.miasma(at, radius * 0.8, [52, 66, 60], 2.4 * dt * k, 2.2);
                b.fx.spirits(at, radius * 0.9, GHOST, 30.0 * dt * k, (0.13, 2.2));
                self.souls(b, at, at + Vec3::Y * 2.2, radius, c, k);
            }
            (Kit::Usurer, 0) => {
                // What it owes runs back to him in blood and gold.
                let body = self.on.first().and_then(|h| bodies.get(h));
                let from = body.map_or(at, |x| x.at) + chest;
                let to = bodies.get(&self.who).map_or(self.from, |x| x.at) + Vec3::Y * 1.2;
                let c = (DEBT, COIN_HEART);
                let k = swell(t, 0.15, end, 0.5);
                let grow = rush(t / 0.35);
                // Hand to hand the streams are thinner, or they'd hide him.
                let far = (from.distance(to) / 6.0).clamp(0.3, 1.0);
                for n in 0..3 {
                    let a = n as f32 * 2.1 + t * 1.7;
                    let bend = Vec3::new(a.sin() * 0.7, 1.0 + 0.4 * a.cos(), a.cos() * 0.7);
                    b.band(
                        Band::Wisp,
                        from,
                        to,
                        bend * far,
                        0.5 * far,
                        c,
                        t,
                        grow,
                        k * far,
                    );
                }
                b.band(Band::Thread, from, to, Vec3::Y, 0.24, c, t, grow, k);
                if let Some(body) = body {
                    b.rim(body, Rim::Mist, c, t, k);
                }
                b.mark(
                    Mark::Ledger,
                    to - Vec3::Y * 1.2,
                    1.8,
                    c,
                    t,
                    1.1,
                    k,
                    self.seed,
                );
                for n in b.beats(t, 1.0) {
                    if n < 3 {
                        b.fx.flash(from, DEBT, 5.0, 1.8, 0.35, 0.0);
                        b.fx.spray(from, to - from, DEBT, 14.0);
                    }
                }
            }
            (Kit::Usurer, _) => {
                let body = self.on.first().and_then(|h| bodies.get(h));
                let (mid, half) = body.map_or((at, 2.0), |x| (x.at, x.half.max_element()));
                let c = (COIN, COIN_HEART);
                let k = swell(t, 0.15, end, 0.9);
                let radius = half + 2.4;
                b.mark(
                    Mark::Ledger,
                    mid,
                    radius,
                    c,
                    t,
                    rush(t / 0.5) * 1.1,
                    k,
                    self.seed,
                );
                if b.at(t, 0.0) {
                    b.fx.flash(mid + chest, COIN_HEART, 10.0, 2.6, 0.6, 4.0);
                    // (Under the size that brings up one great cloud: the men in
                    // the seal are to be seen.)
                    b.fx.dust_burst(mid, 1.8, 6.0, EARTH);
                }
                // Six chains out of the ground, over it and tight.
                for n in 0..6 {
                    let a = TAU * n as f32 / 6.0 + 0.3;
                    let foot = b.on_ground(xz(mid) + Vec2::from_angle(a) * radius * 0.95);
                    let over = b.on_ground(xz(mid) - Vec2::from_angle(a) * radius * 0.35);
                    let taut = 1.0 - 0.75 * smooth(0.5, 1.0, t);
                    b.band(
                        Band::Chain,
                        foot,
                        over + Vec3::Y * 0.9,
                        Vec3::Y * (2.4 * taut),
                        0.2,
                        c,
                        t,
                        rush((t - 0.05 * n as f32) / 0.45),
                        1.0 - smooth(end - 0.8, end, t),
                    );
                }
                b.fx.spirits(mid, half, COIN_HEART, 16.0 * dt * k, (0.1, 1.8));
            }
        }
    }

    /// Souls drawn out of the ground within `radius` of `at` to `to`.
    fn souls(&self, b: &mut Brush, at: Vec3, to: Vec3, radius: f32, c: (Rgb, Rgb), k: f32) {
        const EVERY: f32 = 0.16;
        const TAKES: f32 = 1.1;
        let newest = (self.age / EVERY) as u32;
        for n in newest.saturating_sub((TAKES / EVERY) as u32)..=newest {
            let u = (self.age - n as f32 * EVERY) / TAKES;
            if !(0.0..1.0).contains(&u) {
                continue;
            }
            let from = b.on_ground(xz(at) + self.spot(n, radius * 0.92));
            let show = k * smooth(0.0, 0.2, u) * (1.0 - smooth(0.7, 1.0, u));
            let bend = Vec3::Y * (1.5 + 2.0 * self.rand(n + 70));
            b.band(
                Band::Wisp,
                from,
                to,
                bend,
                0.42,
                c,
                self.age,
                rush(u * 1.6),
                show,
            );
        }
    }

    /// A power, or a summoning, takes hold of a regiment.
    fn took(&self, aura: Aura, faction: Faction, b: &mut Brush) {
        let (t, at, dt) = (self.age, self.at, b.dt);
        let reach = self.half.max_element();
        let begins = b.at(t, 0.0);
        let up = at + Vec3::Y * 0.7;
        let k = swell(t, 0.1, self.lasts, 1.3);
        match aura {
            Aura::Haste => {
                let c = (ICE, GLASS);
                b.wave(at, reach + 2.5, c, t, 0.0, 0.5);
                b.mark(
                    Mark::Harmonic,
                    at,
                    reach + 1.6,
                    c,
                    t,
                    rush(t / 0.4),
                    k,
                    self.seed,
                );
                b.pillar(at, 6.0, reach.min(2.5), c, t, 1.0 - smooth(0.2, 1.0, t));
                if begins {
                    b.fx.flash(up, GLASS, 8.0, 2.2, 0.45, 3.0);
                    b.fx.spirits(at, reach, ICE, 24.0, (0.12, 3.5));
                }
            }
            Aura::March => {
                b.wave(at, reach + 1.2, (VERMILION, GOLD), t, 0.0, 0.35);
                if begins {
                    b.fx.flash(up, GOLD, 7.0, 1.8, 0.4, 2.0);
                    b.fx.spirits(at, reach, GOLD, 18.0, (0.12, 3.0));
                    b.fx.dust_burst(at, reach.min(2.5), 8.0, EARTH);
                }
            }
            Aura::Steadfast => {
                let c = (GOLD, COIN_HEART);
                // (Many at once under one banner: its sun is the hero's, and
                // each takes only a shaft of its light.)
                b.pillar(
                    at,
                    9.0,
                    reach.min(1.6),
                    c,
                    t,
                    0.8 - 0.8 * smooth(0.3, 1.4, t),
                );
                if begins {
                    b.fx.flash(up, GOLD, 9.0, 2.2, 0.5, 3.0);
                    b.fx.spirits(at, reach, GOLD, 26.0, (0.13, 3.5));
                }
            }
            _ => match faction {
                Faction::EmberClans => {
                    // Written, then called up in fire.
                    let c = (VERMILION, GOLD);
                    let wide = reach + 1.4;
                    b.mark(Mark::Seal, at, wide, c, t, rush(t / 0.35), k, self.seed);
                    if begins {
                        b.fx.blast(at, (reach * 0.8).clamp(1.2, 2.4));
                        b.fx.embers(at, reach, 30.0);
                    }
                    for n in 0..5 {
                        let a = TAU * n as f32 / 5.0;
                        let foot = b.on_ground(xz(at) + Vec2::from_angle(a) * wide * 0.75);
                        b.fx.witchfire(foot, 0.6 * k, [255; 3], k);
                    }
                    b.pillar(at, 9.0, reach.min(2.0), c, t, 1.0 - smooth(0.3, 1.4, t));
                }
                Faction::Brood => {
                    let c = (BRUISE, ACID_HEART);
                    b.mark(
                        Mark::Veins,
                        at,
                        reach + 1.8,
                        c,
                        t,
                        rush(t / 0.6) * 1.05,
                        k,
                        self.seed,
                    );
                    self.burst_open(b, begins);
                }
                Faction::Choir => {
                    let c = (VIOLET, GLASS);
                    b.mark(
                        Mark::Harmonic,
                        at,
                        reach + 1.6,
                        c,
                        t,
                        rush(t / 0.5),
                        k,
                        self.seed,
                    );
                    if begins {
                        b.fx.shards(up, Vec3::Y, 20.0);
                        b.fx.flash(up, GLASS, 8.0, 2.2, 0.5, 3.0);
                    }
                }
                Faction::CarrionConcord => {
                    let c = (GHOST, GHOST_HEART);
                    let wide = reach + 1.8;
                    b.mark(
                        Mark::Cracks,
                        at,
                        wide,
                        c,
                        t * 0.4,
                        rush(t / 0.5) * 1.2,
                        k,
                        self.seed,
                    );
                    b.mark(
                        Mark::Ghost,
                        at,
                        wide,
                        c,
                        t,
                        rush(t / 0.5) * 1.15,
                        k,
                        self.seed,
                    );
                    b.pillar(
                        at,
                        7.0,
                        reach.min(2.0),
                        c,
                        t,
                        0.8 * (1.0 - smooth(0.6, 2.0, t)),
                    );
                    if begins {
                        b.fx.flash(up, GHOST, 9.0, 2.2, 0.7, 3.0);
                        b.fx.miasma(at, reach, [52, 66, 60], 6.0, 2.0);
                        b.fx.debris(at, EARTH, 24.0, 1.0);
                    }
                    b.fx.spirits(at, reach, GHOST, 20.0 * dt * k, (0.13, 2.0));
                    self.souls(b, at, at + Vec3::Y * 3.5, wide, c, k * 0.8);
                }
            },
        }
    }

    /// What the Brood comes out of splits and runs.
    fn burst_open(&self, b: &mut Brush, begins: bool) {
        let reach = self.half.max_element();
        if begins {
            let up = self.at + Vec3::Y * 0.6;
            b.fx.flash(up, ACID, 7.0, 2.0, 0.4, 0.0);
            b.fx.miasma(self.at, reach * 0.8, [118, 132, 74], 5.0, 1.8);
            let n = (4.0 + self.half.x * self.half.y * 1.2).min(22.0) as u32;
            let across = self.facing.perp();
            for k in 0..n {
                let p = across * (self.half.x * (2.0 * self.rand(k) - 1.0))
                    + self.facing * (self.half.y * (2.0 * self.rand(k + 50) - 1.0));
                let foot = b.on_ground(xz(self.at) + p);
                b.fx.slime(foot, ACID, 1.2 + 0.8 * self.rand(k + 90));
                b.fx.hit(foot + Vec3::Y * 0.4, Vec3::Y, HitStyle::Ichor, false, 1.0);
            }
        }
    }

    fn hatch(&self, b: &mut Brush) {
        let reach = self.half.max_element();
        let t = self.age;
        let k = swell(t, 0.05, self.lasts, 1.4);
        let c = (BRUISE, ACID_HEART);
        b.mark(Mark::Veins, self.at, reach + 1.4, c, t, 1.05, k, self.seed);
        b.wave(self.at, reach + 2.0, (ACID, ACID_HEART), t, 0.0, 0.5);
        let begins = b.at(t, 0.0);
        self.burst_open(b, begins);
    }

    /// The Brood's new hall opens: what fed it runs out over the ground.
    fn grown(&self, b: &mut Brush) {
        let (t, reach) = (self.age, self.half.max_element());
        let k = swell(t, 0.1, self.lasts, 1.6);
        let c = (BRUISE, ACID_HEART);
        let out = rush(t / 0.8) * 1.05;
        b.mark(Mark::Veins, self.at, reach + 2.4, c, t, out, k, self.seed);
        let begins = b.at(t, 0.0);
        if begins {
            let up = self.at + Vec3::Y * 1.2;
            b.fx.flash(up, ACID, reach * 2.0 + 4.0, 1.8, 0.6, 0.0);
            b.fx.miasma(self.at, reach, [118, 132, 74], 6.0, 2.0);
            for n in 0..9 {
                let foot = xz(self.at) + Vec2::from_angle(TAU * n as f32 / 9.0) * (reach + 0.5);
                let foot = b.on_ground(foot);
                b.fx.slime(foot, ACID, 1.4 + self.rand(n));
            }
        }
    }

    /// A building comes down, and leaves the mark of what it was made of.
    fn down(&self, style: Style, b: &mut Brush) {
        let (t, at, end) = (self.age, self.at, self.lasts);
        let reach = self.half.max_element();
        let up = at + Vec3::Y * (0.8 + reach * 0.4);
        let begins = b.at(t, 0.0);
        let k = 1.0 - smooth(end - 2.0, end, t);
        let mark = |b: &mut Brush, mark, wide, c, takes: f32, k| {
            let grow = rush(t / takes) * 1.05;
            b.mark(mark, at, reach + wide, c, t, grow, k, self.seed);
        };
        match style {
            Style::Timber => {
                // The fire goes up as the roof comes in.
                // (Only embers glow in the split ground, and not for long: a
                // web of light would read as a spell.)
                mark(b, Mark::Cracks, 2.2, (EARTH, EARTH), 0.7, k);
                mark(b, Mark::Cracks, 1.4, (VERMILION, GOLD), 0.7, 0.35 * k * k);
                if begins {
                    b.fx.flash(up, GOLD, reach * 3.0 + 6.0, 2.8, 0.7, 5.0);
                    b.fx.starburst(up, GOLD, 26.0 + reach * 10.0, 8.0);
                }
                for n in b.beats(t, 0.22) {
                    if n < 5 {
                        let off = self.spot(n, 0.75) * self.half;
                        let foot = b.on_ground(xz(at) + off);
                        b.fx.fire_hit(foot + Vec3::Y * 0.6);
                        b.fx.embers(foot + Vec3::Y, 0.5, 14.0);
                    }
                }
            }
            Style::Stone => {
                mark(b, Mark::Cracks, 2.6, (EARTH, EARTH), 0.6, k);
                // The ground jumps: a ring of dust runs out.
                for n in b.beats(t, 0.12) {
                    if (1..5).contains(&n) {
                        let ring = reach + n as f32 * 0.55;
                        for i in 0..6 {
                            let a = TAU * (i as f32 + self.rand(n)) / 6.0;
                            let foot = b.on_ground(xz(at) + Vec2::from_angle(a) * ring);
                            b.fx.dust_cloud(foot, 1.2, 2.0, [168, 158, 142]);
                        }
                    }
                }
            }
            Style::Bone => {
                // Those built into its walls are let go.
                let c = (GHOST, GHOST_HEART);
                mark(b, Mark::Ghost, 2.4, c, 0.8, k);
                let tall = at + Vec3::Y * (4.5 + reach);
                self.souls(b, at, tall, reach + 1.0, c, swell(t, 0.1, end - 1.5, 1.0));
                if begins {
                    b.fx.flash(up, GHOST, reach * 2.6 + 5.0, 2.4, 0.8, 4.0);
                    b.fx.spirits(at, reach, GHOST, 40.0, (0.16, 3.5));
                    b.fx.miasma(at, reach, [92, 124, 100], 5.0, 2.2);
                }
            }
            Style::Crystal => {
                // One last note, and it is glass.
                let c = (ICE, GLASS);
                mark(b, Mark::Harmonic, 2.4, c, 0.4, 1.0 - smooth(1.5, 4.0, t));
                b.wave(at, reach + 6.0, c, t, 0.0, 0.6);
                b.pillar(at, 12.0, reach * 0.6, c, t, 1.0 - smooth(0.15, 1.1, t));
                if begins {
                    b.fx.flash(up, GLASS, reach * 3.0 + 6.0, 3.4, 0.6, 5.0);
                    b.fx.starburst(up, ICE, 40.0 + reach * 14.0, 10.0);
                }
                for n in b.beats(t, 0.18) {
                    if n < 6 {
                        let foot = b.on_ground(xz(at) + self.spot(n, 0.9) * self.half);
                        b.fx.shards(foot + Vec3::Y * 1.2, Vec3::Y, 18.0);
                    }
                }
            }
            Style::Shell => {
                mark(b, Mark::Veins, 2.8, (ACID, ACID_HEART), 1.2, k);
                if begins {
                    b.fx.flash(up, ACID, reach * 2.0 + 4.0, 1.8, 0.6, 0.0);
                    b.fx.slime(at, ACID, reach * 1.6 + 1.0);
                    b.fx.miasma(at, reach, [118, 132, 74], 8.0, 2.6);
                }
                for n in b.beats(t, 0.13) {
                    if n < 9 {
                        let foot = b.on_ground(xz(at) + self.spot(n, 1.1) * self.half);
                        b.fx.slime(foot, ACID, 1.6 + self.rand(n + 9));
                    }
                }
            }
        }
    }

    /// Gone in light from one place, there in another.
    fn shift(&self, b: &mut Brush) {
        let t = self.age;
        let c = (VIOLET, GLASS);
        let wide = self.half.max_element() + 1.4;
        for (place, starts) in [(self.from, 0.0), (self.at, 0.12)] {
            let t = t - starts;
            if t < 0.0 {
                continue;
            }
            let k = 1.0 - smooth(0.5, 1.6, t);
            b.mark(
                Mark::Harmonic,
                place,
                wide,
                c,
                t,
                rush(t / 0.25),
                k,
                self.seed,
            );
            b.wave(place, wide + 2.0, c, t, 0.0, 0.5);
            b.pillar(place, 13.0, wide * 0.7, c, t, 1.0 - smooth(0.15, 0.9, t));
            if b.at(t, 0.0) {
                let up = place + Vec3::Y * 0.8;
                b.fx.flash(up, GLASS, 11.0, 3.0, 0.5, 4.0);
                b.fx.shards(up, Vec3::Y, 26.0);
                b.fx.spirits(place, wide, VIOLET, 34.0, (0.13, 5.0));
            }
        }
        let up = Vec3::Y * 2.0;
        let fade = 1.0 - smooth(0.2, 0.7, t);
        let bend = Vec3::Y * (2.0 + self.from.distance(self.at) * 0.08);
        b.band(
            Band::Thread,
            self.from + up,
            self.at + up,
            bend,
            0.35,
            c,
            t,
            rush(t / 0.25),
            fade,
        );
    }
}

/// 1 from `edge` on, 0 before it.
fn step(x: f32, edge: f32) -> f32 {
    if x >= edge { 1.0 } else { 0.0 }
}
