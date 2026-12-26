//! What a regiment's men are doing, for their puppets and for
//! the siege's blows.

use gc_sim::{Formation, RegimentHandle, UnitStats, World};
use glam::Vec2;

use crate::convert::{from_fx_vec, fx_to_f32};
use crate::match_setup::UnitTable;
use crate::models::Action;
use crate::puppets::{Block, Fighter, Stance};
use crate::{convert, puppets, siege};

/// What the puppets are told of regiment `r`, drawn at `pos` facing
/// `facing` with `under_trees` of its block's points in the woods.
pub(super) fn block_of(
    r: &gc_sim::RegimentView,
    stats: &UnitStats,
    pos: Vec2,
    facing: Vec2,
    under_trees: i32,
    stance: Stance,
) -> Block {
    let (file_spacing, rank_spacing) = stats.spacing(r.formation);
    Block {
        handle: r.handle,
        unit: r.unit,
        centre: pos,
        facing,
        files: r.files,
        models: r.models,
        file_spacing: fx_to_f32(file_spacing),
        rank_spacing: fx_to_f32(r.rank_spacing(rank_spacing)),
        speed: fx_to_f32(stats.speed),
        engaged: r.engaged,
        routing: r.morale.broken(),
        running: r.running,
        disorder: f32::from(r.disorder) / f32::from(gc_sim::combat::DISORDER_TICKS),
        wooded: under_trees as f32 / gc_sim::terrain::BLOCK_POINTS as f32,
        charge: r.charge,
        ploughed: (f32::from(r.ploughed) / puppets::DENT_EASE_TICKS).min(1.0),
        ploughed_by: r.ploughed_by,
        general: r.general,
        fighter: fighter_of(stats, r),
        stance,
    }
}

/// How a regiment's soldiers fight, for choosing what their blows do on
/// screen: the simulation's numbers for its unit and state.
fn fighter_of(stats: &UnitStats, r: &gc_sim::RegimentView) -> Fighter {
    Fighter {
        attack: i32::from(stats.melee_attack),
        defence: stats.melee_defence_in(r.formation, true, r.still),
        flank_defence: stats.melee_defence_in(r.formation, false, r.still),
        sharpness: (gc_sim::combat::heart_percent(r.morale)
            * stats.weapon_room_percent(r.formation)
            / 100) as u32,
        shield: stats.shield,
        mass: stats.mass,
        heavy_blade: stats.swing_room,
        reach: stats.reach,
    }
}

/// One of the two strikes, so neighbours swing out of step.
pub(super) fn swing(first: bool) -> Action {
    if first {
        Action::Attack
    } else {
        Action::Attack2
    }
}

/// Regiment `by` as the siege draws its blow on a building; `seen` says
/// whether the viewer can see it, `ground` the height of the ground at a
/// point.
pub(super) fn attacker_of(
    world: &World,
    units: &UnitTable,
    by: RegimentHandle,
    seen: bool,
    ground: impl Fn(Vec2) -> f32,
) -> Option<siege::Attacker> {
    let r = world.regiments.get(by)?;
    let stats = units.stats.get(usize::from(r.unit))?;
    let breaker = units.breakers.get(usize::from(r.unit)).copied();
    let (frontage, _) = stats.block_size_in(r.formation, r.files, r.models);
    let at = from_fx_vec(r.position);
    Some(siege::Attacker {
        handle: by,
        at,
        ground: ground(at),
        kind: siege::Kind::of(stats.range.raw() > 0, breaker.unwrap_or_default()),
        missile: units.missile(usize::from(r.unit)),
        frontage: fx_to_f32(frontage),
        seen,
    })
}

/// How near its foe, in tiles, a regiment on the attack levels its weapons
/// for the charge.
const CHARGE_SIGHT: f32 = 9.0;

/// How regiment `r`'s state shows on its men.
pub(super) fn stance_of(world: &World, r: &gc_sim::RegimentView, stats: &UnitStats) -> Stance {
    if r.morale.broken() {
        return Stance::None;
    }
    if r.braced {
        return Stance::Braced;
    }
    if r.formation == Formation::ShieldWall {
        return Stance::Guarded;
    }
    let may_charge = r.moving
        && !r.engaged
        && !r.falling_back
        && stats.range.raw() == 0
        && stats.charge_bonus > 0
        && r.formation.can_charge();
    let closing = may_charge
        && (world.regiments.foe_of(r.handle))
            .and_then(|h| world.regiments.position(h))
            .is_some_and(|foe| {
                let way = from_fx_vec(foe) - from_fx_vec(r.position);
                way.length() <= CHARGE_SIGHT
                    && way.normalize_or_zero().dot(convert::angle_vec(r.facing)) > 0.7
            });
    if closing {
        Stance::Charging
    } else {
        Stance::None
    }
}
