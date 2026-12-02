//! Hero items (docs/47-the-reach-lives.md, stage 1): what a cleared creep
//! camp drops, carried by heroes.
//!
//! - **Where they come from.** A cleared camp with a prize (a medium camp
//!   1, a large one 2, the Old Mouth 3) drops one item of that tier at its
//!   post. Which of the tier's items is fixed by the camp and the tick, so
//!   every machine drops the same one.
//! - **Picking up.** An item on the ground goes to the nearest standing
//!   hero within [`PICKUP_TILES`] with a free slot, whoever's it is, so a
//!   camp's prize can be raced for. A hero carries [`SLOTS`] items.
//! - **What they do.** Every item is passive: hit points, harder blows,
//!   harder shots, or hit points mended each second. They add to the
//!   hero's levels' growth and are counted afresh whenever either changes.
//! - **The fall.** A fallen hero keeps its items and has them again when
//!   it is revived. An item is never lost.
//!
//! The items are a fixed table here, not data: like abilities, they are
//! rules. The ground and each hero's slots are in the state hash.

use alloc::vec::Vec;

use gc_fixed::FxVec2;

use crate::StateHasher;

/// The items a hero carries at most.
pub const SLOTS: usize = 3;
/// A standing hero this close to an item on the ground (centre to centre,
/// tiles) picks it up.
pub const PICKUP_TILES: i32 = 5;
/// The most items lying on the ground at once (one for each camp).
pub const MAX_GROUND: usize = crate::camps::MAX_CAMPS;

/// An item, by its place in [`ITEMS`].
pub type ItemId = u8;

/// What one item gives the hero carrying it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub name: &'static str,
    /// 1 to 3: the prize of the camps that drop it.
    pub tier: u8,
    /// Hit points.
    pub hp: u16,
    /// Melee damage, in percent of the unit's.
    pub melee_percent: u16,
    /// Missile damage, in percent of the unit's.
    pub missile_percent: u16,
    /// Hit points mended each second, up to full.
    pub mend: u16,
}

const fn item(name: &'static str, tier: u8, hp: u16, melee: u16, missile: u16, mend: u16) -> Item {
    Item {
        name,
        tier,
        hp,
        melee_percent: melee,
        missile_percent: missile,
        mend,
    }
}

/// Every item, four to a tier. A tier-1 item is worth about a level and a
/// half of a hero's growth, a tier-3 one about four.
pub const ITEMS: [Item; 12] = [
    item("Gutworm Charm", 1, 45, 0, 0, 0),
    item("Bone Whetstone", 1, 0, 15, 0, 0),
    item("Rib Fletchings", 1, 0, 0, 20, 0),
    item("Toad-Hide Wraps", 1, 0, 0, 0, 2),
    item("Marrow Heart", 2, 100, 0, 0, 0),
    item("Harpy Talon", 2, 0, 30, 15, 0),
    item("Bile Flask", 2, 0, 0, 0, 5),
    item("Golem Plate", 2, 70, 10, 0, 1),
    item("Tooth of the Old Mouth", 3, 120, 45, 0, 0),
    item("Heartstone", 3, 160, 0, 0, 8),
    item("Titan's Eye", 3, 0, 20, 60, 0),
    item("Crown of Teeth", 3, 90, 25, 25, 3),
];

/// The item a camp numbered `camp` with prize `tier` drops at tick
/// `tick`: one of that tier's four.
pub fn drop_of(tier: u8, camp: u16, tick: u32) -> Option<ItemId> {
    let of_tier = ITEMS.iter().filter(|i| i.tier == tier).count();
    let pick = (usize::from(camp) + tick as usize / crate::TICKS_PER_SECOND as usize)
        .checked_rem(of_tier)?;
    let k = ITEMS
        .iter()
        .enumerate()
        .filter(|(_, i)| i.tier == tier)
        .nth(pick)?
        .0;
    ItemId::try_from(k).ok()
}

/// What a hero's items give, summed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Carried {
    pub hp: u16,
    pub melee_percent: u16,
    pub missile_percent: u16,
    pub mend: u16,
}

/// What `slots` give together.
pub fn carried(slots: &[Option<ItemId>; SLOTS]) -> Carried {
    let mut c = Carried::default();
    for i in slots
        .iter()
        .flatten()
        .filter_map(|&k| ITEMS.get(usize::from(k)))
    {
        c.hp = c.hp.saturating_add(i.hp);
        c.melee_percent = c.melee_percent.saturating_add(i.melee_percent);
        c.missile_percent = c.missile_percent.saturating_add(i.missile_percent);
        c.mend = c.mend.saturating_add(i.mend);
    }
    c
}

/// An item lying where a camp fell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dropped {
    pub item: ItemId,
    pub at: FxVec2,
}

/// The items on the ground.
#[derive(Clone, Debug, Default)]
pub struct Ground {
    pub(crate) list: Vec<Dropped>,
}

impl Ground {
    pub(crate) fn new() -> Ground {
        Ground {
            list: Vec::with_capacity(MAX_GROUND),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &Dropped> {
        self.list.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Lay `item` at `at`: false with [`MAX_GROUND`] lying already.
    pub(crate) fn drop_at(&mut self, item: ItemId, at: FxVec2) -> bool {
        let room = self.list.len() < MAX_GROUND;
        if room {
            self.list.push(Dropped { item, at });
        }
        room
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        h.u32(self.list.len() as u32);
        for d in &self.list {
            h.u8(d.item);
            h.i32(d.at.x.raw());
            h.i32(d.at.y.raw());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tier_has_four_items_and_each_camp_drops_one() {
        for tier in 1..=3 {
            assert_eq!(ITEMS.iter().filter(|i| i.tier == tier).count(), 4);
            for camp in 0..8 {
                let k = drop_of(tier, camp, 1234).expect("an item");
                assert_eq!(ITEMS[usize::from(k)].tier, tier);
            }
        }
        assert_eq!(drop_of(0, 3, 0), None);
    }

    #[test]
    fn carried_items_add_up() {
        let c = carried(&[Some(0), Some(4), None]);
        assert_eq!(c.hp, 145);
        assert_eq!(carried(&[None; SLOTS]), Carried::default());
    }
}
