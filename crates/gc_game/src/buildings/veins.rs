//! Marrow: the nodes, the veins between them, and the Choir's tuned towers.

use gc_render::{BoxInstance, MAX_BOX_INSTANCES};
use gc_sim::{PlayerId, Resource, World};
use gc_ui::conquest::node_color;
use glam::{Vec2, Vec3};

use crate::buildings::{centre_of, tint};
use crate::scenery::{Extra, Model};

/// A gathering spot is a low mound this tall and, while full, this wide
/// (in tiles); it shrinks to `NODE_LEAST` percent as it runs down.
const NODE_HEIGHT: f32 = 0.35;
const NODE_WIDTH: f32 = 1.8;

/// A temporary Grub pile's height, against a node's.
const PILE_HEIGHT: f32 = 0.5;
const NODE_LEAST: f32 = 40.0;

/// Seeps and veins glow in their minimap colours; dry ones don't.
const NODE_GLOW: u8 = 90;

/// As models, a full or part-used spot is drawn this bright (128 as
/// baked) and a dry one this dark.
const NODE_SHADE: u8 = 140;
const NODE_DRY_SHADE: u8 = 62;

/// A full spot's model is this much bigger than baked (about 2.5 tiles
/// across), so it reads from the RTS camera; workers gather within 2.
const NODE_MODEL_SCALE: f32 = 1.2;

/// The red cross on a spot the veins do not reach floats this high, above
/// the seep's pool and through the vein's bones.
const CUT_MARK_LIFT: f32 = 0.6;

/// Draw every gathering spot (Conquest): a glowing mound, smaller as it
/// runs down and dim once only dregs are left.
pub fn push_nodes(world: &World, out: &mut Vec<BoxInstance>) {
    let Some(economy) = world.economy() else {
        return;
    };
    for n in economy.nodes() {
        if out.len() >= MAX_BOX_INSTANCES {
            return;
        }
        let [r, g, b] = node_color(n.resource == Resource::Marrow, n.left == 0);
        let width = NODE_WIDTH * node_fill(&n);
        let glow = if n.left == 0 { 0 } else { NODE_GLOW };
        // A Grub pile (a strongbox spilled) is a low heap, not a mound.
        let height = if n.temporary {
            NODE_HEIGHT * PILE_HEIGHT
        } else {
            NODE_HEIGHT
        };
        out.push(BoxInstance {
            pos: crate::from_fx_vec(n.at).to_array(),
            facing: [0.0, 1.0],
            size: [width, height, width],
            color: [r, g, b, glow],
            lift: 0.0,
        });
    }
}

/// A gathering spot's size as a share of full: 1 while full, down to
/// `NODE_LEAST` percent as it runs down.
pub fn node_fill(n: &gc_sim::NodeView) -> f32 {
    let left = n.left as f32 / n.full.max(1) as f32;
    (NODE_LEAST + (100.0 - NODE_LEAST) * left) / 100.0
}

/// How a gathering spot looks as a scenery model ([`crate::scenery`]):
/// shrunk from `NODE_MODEL_SCALE` to `NODE_LEAST` percent of it as it runs down, a touch
/// bright while it holds (so it stands out on any land), dim when dry.
pub fn node_look(n: &gc_sim::NodeView, ground: impl Fn(Vec2) -> f32) -> Extra {
    let at = crate::from_fx_vec(n.at);
    let shade = if n.left == 0 {
        NODE_DRY_SHADE
    } else {
        NODE_SHADE
    };
    Extra {
        model: if n.resource == Resource::Marrow {
            Model::MarrowVein
        } else {
            Model::GrubSeep
        },
        at: Vec3::new(at.x, ground(at), at.y),
        // Turned by where it lies, so no two look the same way.
        turn: (at.x * 37.0 + at.y * 91.0) as i64 as u8,
        scale: NODE_MODEL_SCALE * node_fill(n),
        tint: [shade; 3],
        // Wind phase from the turn, so neighbours sway apart.
        phase: (at.x * 37.0 + at.y * 91.0) as i64 as u8,
        lean: 0,
        fall: 0,
    }
}

/// Ribbons (the flow along root-veins, beams, auras) lie flat this thick
/// (tiles), in segments this long so each follows the ground it crosses, a
/// hair above it.
const RIBBON_THICK: f32 = 0.06;
const RIBBON_SEGMENT: f32 = 3.0;
const RIBBON_LIFT: f32 = 0.05;

/// The flow home from a node, as a width in tiles.
const VEIN_FLOW_WIDTH: f32 = 0.5;

/// The flow of Grub is this violet, a quarter of the way to its owner's
/// colour.
const VEIN_FLOW_COLOR: [u8; 3] = [200, 80, 170];

/// Flow pulses along its ribbon, a pulse every this many ticks per
/// segment (and so every few seconds along the whole ribbon).
const FLOW_PULSE_TICKS: u32 = 12;

/// A node the veins do not reach: a dull stub towards the network and a
/// red cross on the node.
const CUT_COLOR: [u8; 3] = [92, 62, 62];
const CUT_MARK_COLOR: [u8; 3] = [210, 50, 40];
const CUT_GLOW: u8 = 60;
const CUT_STUB: f32 = 3.0;

/// A flat ribbon from `from` to `to` on the ground, in segments that
/// taper from width `widths.0` to `widths.1`, each as bright as `glow`
/// says of its place along the ribbon.
pub(super) fn push_ribbon(
    from: Vec2,
    to: Vec2,
    widths: (f32, f32),
    colour: [u8; 3],
    lift: f32,
    glow: impl Fn(usize) -> u8,
    out: &mut Vec<BoxInstance>,
) {
    let d = to - from;
    let len = d.length();
    if len < 0.05 {
        return;
    }
    let dir = d / len;
    let n = ((len / RIBBON_SEGMENT).ceil() as usize).max(1);
    for i in 0..n {
        if out.len() >= MAX_BOX_INSTANCES {
            return;
        }
        let mid = (i as f32 + 0.5) / n as f32;
        let [r, g, b] = colour;
        out.push(BoxInstance {
            pos: (from + d * mid).to_array(),
            facing: dir.to_array(),
            // A little longer than its share, so segments meet.
            size: [
                widths.0 + (widths.1 - widths.0) * mid,
                RIBBON_THICK,
                len / n as f32 + 0.1,
            ],
            color: [r, g, b, glow(i)],
            lift,
        });
    }
}

/// What burrowed workers of `owner` at a node on or off the Brood's
/// root-veins send home.
pub struct VeinFlow {
    pub owner: PlayerId,
    /// The node.
    pub from: Vec2,
    /// The building that carries the load home; for a node that is `cut`
    /// off, a little way toward the nearest veins, if there are any.
    pub to: Option<Vec2>,
    pub cut: bool,
}

impl VeinFlow {
    /// The flow's colour, its side's being `team`.
    pub fn colour(&self, team: [u8; 3]) -> [u8; 3] {
        if self.cut {
            CUT_COLOR
        } else {
            tint(VEIN_FLOW_COLOR, team, 25)
        }
    }
}

/// The flows of `side`'s workers, or everyone's if `reveal_all`: an enemy's
/// can be in the fog.
pub fn vein_flows(world: &World, side: PlayerId, reveal_all: bool) -> Vec<VeinFlow> {
    let Some(economy) = world.economy() else {
        return Vec::new();
    };
    // The nodes burrowed workers are at, each once, with who works it.
    let mut worked: Vec<(PlayerId, u16)> = Vec::new();
    for r in world.regiments.iter() {
        if (r.owner == side || reveal_all)
            && let Some(node) = world.burrowed_at(r.handle)
            && !worked.contains(&(r.owner, node))
        {
            worked.push((r.owner, node));
        }
    }
    let nodes = economy.node_positions();
    let flow = |(owner, node): (PlayerId, u16)| {
        let &node_at = nodes.get(usize::from(node))?;
        let from = crate::from_fx_vec(node_at);
        let home = world.vein_home(owner, node_at);
        let to = match &home {
            Some(v) => Some(crate::from_fx_vec(v.at)),
            None => (world.veins())
                .filter(|v| v.owner == owner)
                .min_by_key(|v| (v.at - node_at).length_sq_raw())
                .map(|v| {
                    let d = crate::from_fx_vec(v.at) - from;
                    from + d.normalize_or_zero() * CUT_STUB.min(d.length() / 2.0)
                }),
        };
        Some(VeinFlow {
            owner,
            from,
            to,
            cut: home.is_none(),
        })
    };
    worked.into_iter().filter_map(flow).collect()
}

/// Draw what moves along the Brood's root-veins (Conquest); the veins
/// themselves are the ground's (`land.rs`). Where `side`'s burrowed workers
/// work a node on the veins, a bright ribbon pulses from the node to the
/// building that carries the load home; a node off the veins gets a dull
/// stub and a red cross, so the break shows. `reveal_all` shows every
/// side's workers too. Without `ribbons` only the crosses are drawn.
pub fn push_veins(
    world: &World,
    side: PlayerId,
    reveal_all: bool,
    ribbons: bool,
    team: impl Fn(PlayerId) -> [u8; 3],
    out: &mut Vec<BoxInstance>,
) {
    let phase = (world.tick_count() / FLOW_PULSE_TICKS) as usize % 4;
    for flow in vein_flows(world, side, reveal_all) {
        if out.len() >= MAX_BOX_INSTANCES {
            return;
        }
        if let Some(to) = flow.to.filter(|_| ribbons) {
            // The Grub flows: pulses run from the node to the building
            // that carries it home.
            let end = if flow.cut { 0.5 } else { 1.0 };
            push_ribbon(
                flow.from,
                to,
                (VEIN_FLOW_WIDTH, VEIN_FLOW_WIDTH * end),
                flow.colour(team(flow.owner)),
                RIBBON_LIFT + 0.01,
                |i| match (i + 4 - phase).is_multiple_of(4) {
                    _ if flow.cut => 0,
                    true => 150,
                    false => 80,
                },
                out,
            );
        }
        if !flow.cut {
            continue;
        }
        for facing in [Vec2::new(1.0, 1.0), Vec2::new(1.0, -1.0)] {
            if out.len() >= MAX_BOX_INSTANCES {
                return;
            }
            let [r, g, b] = CUT_MARK_COLOR;
            out.push(BoxInstance {
                pos: flow.from.to_array(),
                facing: facing.normalize().to_array(),
                size: [0.25, 0.1, 1.5],
                color: [r, g, b, CUT_GLOW],
                lift: CUT_MARK_LIFT,
            });
        }
    }
}

/// A tuning beam: a thin, glowing crystal-blue ribbon from a tuning
/// building to each node it works, in tiles.
const BEAM_WIDTH: f32 = 0.16;
const BEAM_COLOR: [u8; 3] = [140, 210, 255];
const BEAM_GLOW: u8 = 150;
const BEAM_LIFT: f32 = RIBBON_LIFT + 0.02;

/// Draw the Choir's tuning (Conquest): a beam from each of `side`'s tuning
/// buildings to every node it tunes. `reveal_all` shows every side's. (An
/// enemy's are never drawn from what was once seen: which nodes it tunes
/// changes in the fog.)
pub fn push_tuning(world: &World, side: PlayerId, reveal_all: bool, out: &mut Vec<BoxInstance>) {
    let (Some(structures), Some(economy)) = (world.structures(), world.economy()) else {
        return;
    };
    for n in economy.nodes() {
        let Some(s) =
            (n.tuner.and_then(|h| structures.get(h))).filter(|s| reveal_all || s.owner == side)
        else {
            continue;
        };
        if out.len() >= MAX_BOX_INSTANCES {
            return;
        }
        push_ribbon(
            centre_of(s.tile, s.width, s.depth),
            crate::from_fx_vec(n.at),
            (BEAM_WIDTH, BEAM_WIDTH),
            BEAM_COLOR,
            BEAM_LIFT,
            |_| BEAM_GLOW,
            out,
        );
    }
}

/// A chord's edge: a glowing Choir cyan-violet ribbon, a little wider and
/// brighter than a tuning beam, brighter still for a stronger chord. A link
/// that is no chord's edge is a thin, faint line.
const CHORD_WIDTH: f32 = 0.34;
const CHORD_COLOR: [u8; 3] = [150, 150, 255];
const CHORD_GLOW: u8 = 170;
const CHORD_LIFT: f32 = BEAM_LIFT + 0.02;
const LINK_WIDTH: f32 = 0.08;
const LINK_COLOR: [u8; 3] = [120, 170, 235];
const LINK_GLOW: u8 = 55;
const LINK_LIFT: f32 = BEAM_LIFT - 0.01;

/// Draw the Choir's chords and links (Conquest): each link of `side`'s
/// between two of its buildings as a ribbon, a glowing one if it is a
/// chord's edge (brighter for a stronger chord), else a thin faint line.
/// `reveal_all` shows every side's. (An enemy's are never drawn from what
/// was once seen: they change in the fog.)
pub fn push_chords(world: &World, side: PlayerId, reveal_all: bool, out: &mut Vec<BoxInstance>) {
    for l in world.links() {
        if l.owner != side && !reveal_all {
            continue;
        }
        if out.len() >= MAX_BOX_INSTANCES {
            return;
        }
        let (width, colour, lift, glow) = if l.harmony > 0 {
            let glow = CHORD_GLOW.saturating_add(l.harmony);
            (CHORD_WIDTH, CHORD_COLOR, CHORD_LIFT, glow)
        } else {
            (LINK_WIDTH, LINK_COLOR, LINK_LIFT, LINK_GLOW)
        };
        let [from, to] = l.at.map(crate::from_fx_vec);
        push_ribbon(from, to, (width, width), colour, lift, |_| glow, out);
    }
}
