//! Rings and flags on the ground: fields, auras, graves, the Heart and rally
//! points.

use gc_render::{BoxInstance, MAX_BOX_INSTANCES};
use gc_sim::{HeartView, PlayerId, StructureHandle, StructureView, World};
use glam::Vec2;

use crate::art::Art;
use crate::buildings::veins::push_ribbon;
use crate::buildings::{HEART_BASE, block_corners};
use crate::props::Prop;
use crate::{Party, props};

/// The Titan's Heart: its stone, in tiles.
const HEART_WIDTH: f32 = 1.6;
const HEART_HEIGHT: f32 = 3.2;
const HEART_COLOR: [u8; 3] = [150, 20, 70];
const HEART_GLOW: u8 = 140;

/// The selected building's rally point: a pole this tall with a flag in
/// its owner's colour (tiles).
const POLE: [f32; 3] = [0.12, 2.4, 0.12];
const FLAG: [f32; 3] = [0.9, 0.55, 0.06];
const POLE_COLOR: [u8; 4] = [70, 55, 40, 0];

/// A field of power's edge is a faint ring on the ground, brighter and
/// wider while a building that needs power is being placed.
const RING_COLOR: [u8; 3] = [70, 115, 160];
const RING_GLOW: u8 = 20;
const RING_WIDTH: f32 = 0.1;
const RING_LIT_COLOR: [u8; 3] = [150, 215, 255];
const RING_LIT_GLOW: u8 = 130;
const RING_LIT_WIDTH: f32 = 0.22;
const RING_LIFT: f32 = 0.04;

/// Ring pieces round a corner are about this long (tiles).
const RING_STEP: f32 = 1.2;

/// Draw the edge of each field of power (Conquest) as a ring on the ground
/// round its building's footprint: `side`'s own, or every side's with
/// `reveal_all`. Faint, unless `lit` (a building that needs power is being
/// placed), when the rings stand out.
pub fn push_fields(
    world: &World,
    side: PlayerId,
    reveal_all: bool,
    lit: bool,
    out: &mut Vec<BoxInstance>,
) {
    let (colour, glow, width) = if lit {
        (RING_LIT_COLOR, RING_LIT_GLOW, RING_LIT_WIDTH)
    } else {
        (RING_COLOR, RING_GLOW, RING_WIDTH)
    };
    for f in world.power_fields() {
        if f.owner != side && !reveal_all {
            continue;
        }
        push_ring(
            f.foot.map(|v| v as f32),
            f.reach as f32,
            (width, colour, glow),
            RING_LIFT,
            out,
        );
    }
}

/// The glow on whatever a power works on: a ribbon, as wide as a chord's
/// edge, round a building's footprint or a regiment's block (cyan for a
/// haste). How far outside it stands, in tiles.
const HASTE_COLOR: [u8; 3] = [90, 230, 255];
const AURA_WIDTH: f32 = 0.2;
const AURA_REACH: f32 = 0.6;
const AURA_LIFT: f32 = RING_LIFT + 0.02;

/// Ring each building of `shown` that a power has hasted (Conquest)
/// with a cyan ribbon `glow` bright.
pub fn push_haste(
    world: &World,
    shown: impl Iterator<Item = StructureView>,
    glow: u8,
    out: &mut Vec<BoxInstance>,
) {
    for s in shown.filter(|s| world.structure_haste(s.handle) > 0) {
        let foot = [s.tile.0, s.tile.1, i32::from(s.width), i32::from(s.depth)];
        let look = (AURA_WIDTH, HASTE_COLOR, glow);
        push_ring(foot.map(|v| v as f32), AURA_REACH, look, AURA_LIFT, out);
    }
}

/// What a power or a troop's ability has done to a regiment, drawn as a ribbon round its block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aura {
    /// Hasted: cyan.
    Haste,
    /// Forced march: amber, a little further out.
    March,
    /// Steadfast: pale gold, further out still, so they show at once.
    Steadfast,
    /// A summoned regiment: spectral violet, furthest out.
    Spectral,
    /// Slowed by a Singing Wall: pale violet, further out, faint.
    Sung,
    /// Eaten by acid: sickly green, further out still.
    Acid,
    /// Choked by spores: dusty ochre, outermost.
    Spores,
}

impl Aura {
    /// Its ribbon's colour and how far outside the block it stands.
    fn look(self) -> ([u8; 3], f32) {
        match self {
            Aura::Haste => (HASTE_COLOR, AURA_REACH),
            Aura::March => (MARCH_COLOR, AURA_REACH + AURA_STEP),
            Aura::Steadfast => (STEADFAST_COLOR, AURA_REACH + 2.0 * AURA_STEP),
            Aura::Spectral => (SPECTRAL_COLOR, AURA_REACH + 3.0 * AURA_STEP),
            Aura::Sung => (SUNG_COLOR, AURA_REACH + 4.0 * AURA_STEP),
            Aura::Acid => (ACID_COLOR, AURA_REACH + 5.0 * AURA_STEP),
            Aura::Spores => (SPORES_COLOR, AURA_REACH + 6.0 * AURA_STEP),
        }
    }

    /// Its ribbon's brightness for a `base` glow: a summoned regiment's
    /// aura is the faintest, since it shows the whole time.
    fn glow(self, base: u8) -> u8 {
        match self {
            Aura::Spectral | Aura::Sung => base / 2,
            _ => base,
        }
    }
}

/// The colours of the other regiment auras, and how much further out each
/// stands than the one before.
const MARCH_COLOR: [u8; 3] = [255, 165, 50];
const STEADFAST_COLOR: [u8; 3] = [255, 225, 130];
const SPECTRAL_COLOR: [u8; 3] = [170, 140, 255];
const SUNG_COLOR: [u8; 3] = [215, 200, 255];
const ACID_COLOR: [u8; 3] = [150, 235, 40];
const SPORES_COLOR: [u8; 3] = [205, 165, 85];
const AURA_STEP: f32 = 0.35;

/// Outline a regiment's block (`width` across its `facing`, `depth` along
/// it, round `centre`) with the ribbon of `aura`, `glow` bright.
pub fn push_regiment_aura(
    aura: Aura,
    centre: Vec2,
    facing: Vec2,
    (width, depth): (f32, f32),
    glow: u8,
    out: &mut Vec<BoxInstance>,
) {
    let (colour, reach) = aura.look();
    let glow = aura.glow(glow);
    let half = (width / 2.0 + reach, depth / 2.0 + reach);
    let corners = block_corners(centre, facing, half);
    for (i, &from) in corners.iter().enumerate() {
        let to = corners[(i + 1) % corners.len()];
        let width = (AURA_WIDTH, AURA_WIDTH);
        push_ribbon(from, to, width, colour, AURA_LIFT, |_| glow, out);
    }
}

/// The ring a Banner of the Ancestors would cover: `tiles` round `at`, in
/// the steadfast colour, `glow` bright.
pub fn push_aim_ring(at: Vec2, tiles: f32, glow: u8, out: &mut Vec<BoxInstance>) {
    let look = (RING_LIT_WIDTH, STEADFAST_COLOR, glow);
    push_ring([at.x, at.y, 0.0, 0.0], tiles, look, AURA_LIFT, out);
}

/// The two rings of a Reliquary (Conquest), flat on the ground: the near
/// one is how far a death pays it Tithe and its undead are refilled, the far
/// one how far its owner's undead don't crumble.
const TITHE_RING_COLOR: [u8; 3] = [225, 215, 175];
const KEEP_RING_COLOR: [u8; 3] = [160, 140, 190];
const KEEP_RING_WIDTH: f32 = 0.16;

/// Ring a Reliquary standing (or about to) on `foot` (`[x, y, width,
/// depth]`) with its two reaches, both measured from its edge.
pub fn push_reliquary_rings(foot: [i32; 4], glow: u8, out: &mut Vec<BoxInstance>) {
    let foot = foot.map(|v| v as f32);
    let near = (RING_LIT_WIDTH, TITHE_RING_COLOR, glow);
    let far = (KEEP_RING_WIDTH, KEEP_RING_COLOR, glow / 2);
    push_ring(
        foot,
        gc_sim::tithe::TITHE_TILES as f32,
        near,
        AURA_LIFT,
        out,
    );
    push_ring(foot, gc_sim::tithe::KEEP_TILES as f32, far, AURA_LIFT, out);
}

/// Bone white, for a grave's crossed bones; brighter while a contract that
/// raises the dead is aimed.
const GRAVE_BONE_COLOR: [u8; 3] = [205, 198, 176];
const GRAVE_BONE_LIT_COLOR: [u8; 3] = [250, 245, 225];

/// How brightly a grave model shows while a raising is aimed.
const GRAVE_LIT_HIGHLIGHT: u8 = 90;

/// The bones' thickness and height, and their length for one corpse and
/// the most a grave's bones grow to.
const GRAVE_BONE_THICK: f32 = 0.1;
const GRAVE_BONE_HEIGHT: f32 = 0.05;
const GRAVE_BONE_MIN_LEN: f32 = 0.5;
pub(super) const GRAVE_BONE_MAX_LEN: f32 = 2.0;

/// A grave of `dead` corpses at `at` as two crossed bones on the ground,
/// longer the more corpses lie there.
pub fn grave_marks(at: Vec2, dead: u16, lit: bool) -> [BoxInstance; 2] {
    let len =
        (GRAVE_BONE_MIN_LEN + 0.15 * f32::from(dead.saturating_sub(1))).min(GRAVE_BONE_MAX_LEN);
    let [r, g, b] = if lit {
        GRAVE_BONE_LIT_COLOR
    } else {
        GRAVE_BONE_COLOR
    };
    let bone = |turn: f32| BoxInstance {
        pos: at.to_array(),
        facing: Vec2::from_angle(turn).to_array(),
        size: [len, GRAVE_BONE_HEIGHT, GRAVE_BONE_THICK],
        color: [r, g, b, 0],
        lift: 0.02,
    };
    [
        bone(std::f32::consts::FRAC_PI_4),
        bone(-std::f32::consts::FRAC_PI_4),
    ]
}

/// Draw the field's graves (Conquest, for a side whose meter is Tithe),
/// those `seen` allows, as crossed bones, or as grave models on `ground`
/// where `art` has them; `lit` while a contract that raises the dead is
/// being aimed.
pub fn push_graves(
    world: &World,
    seen: impl Fn(Vec2) -> bool,
    lit: bool,
    mut art: Option<&mut Art>,
    ground: impl Fn(Vec2) -> f32,
    out: &mut Vec<BoxInstance>,
) {
    for (at, dead) in world.graves() {
        let at = crate::from_fx_vec(at);
        if !seen(at) {
            continue;
        }
        if let Some(art) = art.as_deref_mut()
            && let Some(model) = art.props.grave(dead)
        {
            let prop = Prop {
                scale: props::GRAVE_SCALE,
                highlight: if lit { GRAVE_LIT_HIGHLIGHT } else { 0 },
                still: true,
                ..Prop::at(at)
            };
            if props::put(art, model, prop, ground(at)) {
                continue;
            }
        }
        if out.len() + 2 <= MAX_BOX_INSTANCES {
            out.extend(grave_marks(at, dead, lit));
        }
    }
}

/// A closed ring on the ground `reach` tiles outside the rectangle `foot`
/// (`[x, y, width, depth]`): straight along its sides, round at its
/// corners. `look` is its width, colour and glow.
fn push_ring(
    foot: [f32; 4],
    reach: f32,
    (width, colour, glow): (f32, [u8; 3], u8),
    lift: f32,
    out: &mut Vec<BoxInstance>,
) {
    let [x, y, w, d] = foot;
    let steps = ((reach * std::f32::consts::FRAC_PI_2 / RING_STEP).ceil() as usize).max(2);
    // Clockwise from the north-east corner, a quarter turn at each.
    let corners = [
        (Vec2::new(x + w, y), -90.0f32),
        (Vec2::new(x + w, y + d), 0.0),
        (Vec2::new(x, y + d), 90.0),
        (Vec2::new(x, y), 180.0),
    ];
    let point = |c: Vec2, from: f32, k: usize| {
        let a = (from + 90.0 * k as f32 / steps as f32).to_radians();
        c + Vec2::new(a.cos(), a.sin()) * reach
    };
    let mut piece = |from, to| push_ribbon(from, to, (width, width), colour, lift, |_| glow, out);
    let start = point(corners[0].0, corners[0].1, 0);
    let mut prev = start;
    for (c, from) in corners {
        for k in 0..=steps {
            let to = point(c, from, k);
            piece(prev, to);
            prev = to;
        }
    }
    piece(prev, start);
}

/// The Titan's Heart's colour: its holder's while held, else red.
pub fn heart_color(heart: &HeartView, parties: &[Party]) -> [u8; 3] {
    (heart.held).map_or(HEART_COLOR, |(p, _)| crate::color_of(parties, p))
}

/// The Titan's Heart: a stone, dim until it can be held, glowing after.
pub fn push_heart(world: &World, parties: &[Party], out: &mut Vec<BoxInstance>) {
    let Some(heart) = world.heart() else {
        return;
    };
    if out.len() + 2 > MAX_BOX_INSTANCES {
        return;
    }
    let [r, g, b] = heart_color(&heart, parties);
    let pos = crate::from_fx_vec(heart.at).to_array();
    out.push(BoxInstance {
        pos,
        facing: [0.0, 1.0],
        size: [HEART_BASE, 0.3, HEART_BASE],
        color: [60, 40, 40, 0],
        lift: 0.0,
    });
    out.push(BoxInstance {
        pos,
        facing: [0.0, 1.0],
        size: [HEART_WIDTH, HEART_HEIGHT, HEART_WIDTH],
        color: [r, g, b, if heart.open { HEART_GLOW } else { 0 }],
        lift: 0.0,
    });
}

/// A flag where building `h` sends what it trains, if it has a rally point.
pub fn push_rally(world: &World, h: StructureHandle, colour: [u8; 3], out: &mut Vec<BoxInstance>) {
    let Some(at) = world.production().and_then(|p| p.rally_of(h)) else {
        return;
    };
    if out.len() + 2 > MAX_BOX_INSTANCES {
        return;
    }
    let at = crate::from_fx_vec(at);
    let [r, g, b] = colour;
    out.push(BoxInstance {
        pos: at.to_array(),
        facing: [0.0, 1.0],
        size: POLE,
        color: POLE_COLOR,
        lift: 0.0,
    });
    out.push(BoxInstance {
        pos: (at + Vec2::new(FLAG[0] / 2.0, 0.0)).to_array(),
        facing: [0.0, 1.0],
        size: FLAG,
        color: [r, g, b, 40],
        lift: POLE[1] - FLAG[1],
    });
}
