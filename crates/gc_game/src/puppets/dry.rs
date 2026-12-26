//! Keeping men out of deep water and off sheer ground.

use glam::Vec2;

use crate::puppets::{GROUND_STEP, LEFT_BEHIND};

/// What a block's soldiers may stand on and walk over.
pub trait Footing {
    /// Whether `p` is a place for a man of the block: firm ground he can
    /// reach from its middle.
    fn firm(&self, p: Vec2) -> bool;
    /// Whether a man may walk at `p` on his way there.
    fn dry(&self, p: Vec2) -> bool {
        self.firm(p)
    }
}

/// Whether a man could walk straight from `from` to `to`.
fn way_is_dry(from: Vec2, to: Vec2, ground: &impl Footing) -> bool {
    let way = to - from;
    let steps = (way.length() / GROUND_STEP).ceil() as i32;
    (1..=steps).all(|k| ground.dry(from + way * (k as f32 / steps as f32)))
}

/// How a man gets to his place.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Way {
    /// Straight there, keeping off the water's edge.
    Clear,
    /// By this point first: something lies between him and his place.
    Round(Vec2),
    /// Nobody could walk there (the bridge is gone, the gate is shut, the
    /// regiment was carried off by a power), or he is too far behind to go
    /// round: straight there, whatever lies between.
    Across,
}

/// How a man at `from` gets to his place at `to`. When water, a cliff or a
/// wall lies between, he goes after his regiment: to its middle `centre`
/// if he can walk straight there, or else to the last point he can of the
/// `trail` it came by (newest first).
pub(super) fn way_to(
    from: Vec2,
    to: Vec2,
    centre: Vec2,
    trail: &[Vec2],
    ground: &impl Footing,
) -> Way {
    if way_is_dry(from, to, ground) {
        return Way::Clear;
    }
    if from.distance_squared(to) > LEFT_BEHIND * LEFT_BEHIND
        || !ground.dry(from)
        || !ground.dry(to)
        || from.distance_squared(centre) < GROUND_STEP * GROUND_STEP
    {
        return Way::Across;
    }
    let mut newer = centre;
    for p in core::iter::once(centre).chain(trail.iter().copied()) {
        // (It must still lead on: a gate may have shut since.)
        if !way_is_dry(p, newer, ground) {
            break;
        }
        if way_is_dry(from, p, ground) {
            return Way::Round(p);
        }
        newer = p;
    }
    Way::Across
}

/// Where a man stepping from `from` to `to` gets: along the edge of the
/// water or the cliff rather than over it. One in the water goes on, out of
/// it.
pub(super) fn keep_dry(from: Vec2, to: Vec2, ground: &impl Footing) -> Vec2 {
    if ground.dry(to) || !ground.dry(from) {
        return to;
    }
    [Vec2::new(to.x, from.y), Vec2::new(from.x, to.y)]
        .into_iter()
        .find(|&p| ground.dry(p))
        .unwrap_or(from)
}

/// `slot`, or if that is off firm ground, the first firm ground on the way
/// from it to `centre` (in quarter tiles); `slot` itself if there is none
/// (the whole block is in the water).
pub(super) fn onto_ground(slot: Vec2, centre: Vec2, ground: &impl Footing) -> Vec2 {
    if ground.firm(slot) {
        return slot;
    }
    let to = centre - slot;
    let steps = (to.length() / GROUND_STEP).ceil() as i32;
    (1..=steps)
        .map(|k| slot + to * (k as f32 / steps as f32))
        .find(|&p| ground.firm(p))
        .unwrap_or(slot)
}
