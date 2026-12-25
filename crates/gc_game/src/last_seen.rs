//! Where an enemy was last seen (docs/20-ambushes.md, "Last seen"). An enemy
//! regiment that goes out of your side's sight leaves a mark at the place it
//! was last seen: a dashed ring on the ground, a faded plate with its unit
//! and how long ago that was, and a ring on the minimap. The mark
//! goes when the regiment is seen again, when the place comes back into sight
//! and it plainly isn't there, when one of yours stands on it, or after
//! [`KEPT`] ticks.
//!
//! It says only what the viewer saw: where the regiment went, or whether it
//! has died since, never moves or removes a mark. Presentation only: it reads
//! the world and writes nothing to it.

use gc_render::BoxInstance;
use gc_sim::{PlayerId, RegimentHandle, TICKS_PER_SECOND, UnitId, World};
use gc_ui::hud::CardState;
use gc_ui::plates::{Plate, wanted};
use glam::{Vec2, Vec3};

use crate::Running;
use crate::fog::FogView;
use crate::from_fx_vec;
use crate::hud::{project_ahead, troop_icon};
use crate::tracks::Eyes;

/// Ticks a mark stays: past this the news is too old to act on.
pub const KEPT: u32 = 90 * TICKS_PER_SECOND;
/// Ticks between looks: four a second of game time.
const ROUND: u32 = TICKS_PER_SECOND / 4;
/// One of yours this near the place (tiles) sees that it is empty, whatever
/// grows there: within it nobody stays hidden (`gc_sim::vision`).
const STOOD_ON: f32 = 4.0;
/// How near a mark the mouse counts as on it, in tiles.
const HOVER: f32 = 3.0;
/// The ring's half width on the ground, in tiles.
const RING: f32 = 2.6;
/// A ghost plate's id: over every regiment's slot, so the plates stay in
/// order.
const PLATE_ID: u32 = 1 << 31;

/// An enemy regiment as it was when last seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sighting {
    pub handle: RegimentHandle,
    pub owner: PlayerId,
    pub unit: UnitId,
    pub models: u16,
    pub at: Vec2,
    /// The tick it was seen.
    pub tick: u32,
    /// The place has been out of sight too since then.
    dark: bool,
}

/// The enemies in sight, and the marks of those that no longer are.
#[derive(Clone, Default)]
pub struct LastSeen {
    in_sight: Vec<Sighting>,
    marks: Vec<Sighting>,
    round: u32,
    side: Option<PlayerId>,
}

impl LastSeen {
    pub fn reset(&mut self) {
        *self = LastSeen::default();
    }

    pub fn marks(&self) -> &[Sighting] {
        &self.marks
    }

    /// Call after every tick: looks four times a second of game time, with
    /// the eyes of `side`.
    pub fn tick(&mut self, world: &World, fog: &FogView, side: PlayerId) {
        let tick = world.tick_count();
        if tick < self.round || self.side != Some(side) {
            self.reset();
            self.side = Some(side);
        } else if tick < self.round + ROUND {
            return;
        }
        self.round = tick;
        if world.deploying() {
            return;
        }
        let now = (world.regiments.iter())
            .filter(|r| world.hostile(side, r.owner) && r.models > 0)
            .filter(|r| !world.is_worker(r.handle) && world.sees(side, r.handle))
            .map(|r| Sighting {
                handle: r.handle,
                owner: r.owner,
                unit: r.unit,
                models: r.models,
                at: from_fx_vec(r.position),
                tick,
                dark: false,
            });
        let now: Vec<Sighting> = now.collect();
        let stands = |h| world.regiments.get(h).is_some();
        // The eyes are only asked for with a mark to look at.
        let eyes = std::cell::OnceCell::new();
        let clear = |at: Vec2| {
            let tile = (at.x.floor() as i32, at.y.floor() as i32);
            // In the dark or a bank of fog one may stand there unseen.
            let spot = crate::conquest::tile_centre(tile);
            let open = !world.air().dark
                && !world.gut_fog().covers(spot)
                && world.terrain().cover(spot) == gc_sim::terrain::Cover::Open;
            let eyes = eyes.get_or_init(|| Eyes::new(world, fog, side, false));
            (eyes.overlook(tile), open)
        };
        let stood_on = |at: Vec2| {
            (world.regiments.iter())
                .filter(|r| !world.hostile(side, r.owner))
                .any(|r| from_fx_vec(r.position).distance_squared(at) < STOOD_ON * STOOD_ON)
        };
        self.look(tick, now, stands, clear, stood_on);
    }

    /// Take in who is in sight `now`. `stands` says whether a regiment that
    /// was in sight a moment ago is still on the field (one that fell in
    /// plain sight leaves no mark), `clear` whether a place is in sight and
    /// whether it is open ground, and `stood_on` whether one of yours is
    /// there.
    fn look(
        &mut self,
        tick: u32,
        now: Vec<Sighting>,
        stands: impl Fn(RegimentHandle) -> bool,
        clear: impl Fn(Vec2) -> (bool, bool),
        stood_on: impl Fn(Vec2) -> bool,
    ) {
        let seen = |h| now.iter().any(|s| s.handle == h);
        let gone = (self.in_sight.iter()).filter(|s| !seen(s.handle) && stands(s.handle));
        self.marks.retain(|m| !seen(m.handle));
        self.marks.extend(gone);
        self.marks.retain_mut(|m| {
            if m.tick + KEPT <= tick || stood_on(m.at) {
                return false;
            }
            let (in_sight, open) = clear(m.at);
            // A place never out of sight is where it went out of sight, over
            // a crest or into a wood: the mark says so and stays.
            let empty = in_sight && m.dark && open;
            m.dark |= !in_sight;
            !empty
        });
        self.marks.sort_by_key(|m| m.handle.index);
        self.in_sight = now;
    }

    /// The mark nearest `p`, within [`HOVER`] tiles.
    fn at(&self, p: Vec2) -> Option<&Sighting> {
        let spots = self.marks.iter().enumerate().map(|(i, m)| (i, m.at));
        Some(&self.marks[crate::camp_marks::nearest(spots, p, HOVER)?])
    }
}

/// How long ago `m` was seen, in whole seconds.
fn age(m: &Sighting, tick: u32) -> u32 {
    tick.saturating_sub(m.tick) / TICKS_PER_SECOND
}

/// What the mouse on a mark reads.
fn tip(name: &str, whose: &str, models: u16, seconds: u32) -> (String, Vec<String>) {
    let lines = vec![
        format!("{whose}, {models} strong when seen"),
        format!("Went out of sight here {seconds} s ago"),
    ];
    (format!("Last seen: {name}"), lines)
}

impl Running {
    /// The marks to show: none while the whole map is shown, in a replay, or
    /// while they are still those of the side played before.
    fn last_seen_marks(&self) -> &[Sighting] {
        if self.reveal_all
            || self.watching.is_some()
            || self.last_seen.side != Some(self.sandbox.side)
        {
            return &[];
        }
        self.last_seen.marks()
    }

    /// Where the minimap marks an enemy last seen, and in whose colour.
    pub(crate) fn last_seen_dots(&self) -> impl Iterator<Item = (Vec2, [u8; 3])> + '_ {
        (self.last_seen_marks().iter()).map(|m| (m.at, crate::color_of(&self.parties, m.owner)))
    }

    /// The dashed rings on the ground.
    pub(crate) fn push_last_seen(&mut self) {
        let mut out: Vec<BoxInstance> = std::mem::take(&mut self.instances);
        for (at, color) in self.last_seen_dots() {
            crate::camp_marks::push_dashed_ring(&mut out, at, RING, 9, [0.55, 0.05, 0.16], color);
        }
        self.instances = out;
    }

    /// The faded plates, after those of the regiments in sight.
    pub(crate) fn last_seen_plates(
        &self,
        view_proj: glam::Mat4,
        screen: (i32, i32),
        field: gc_ui::Rect,
        out: &mut Vec<Plate>,
    ) {
        if self.ride.is_some()
            || self.commander
            || !wanted(
                self.menu.settings().unit_plates,
                self.input.alt,
                false,
                true,
                false,
            )
        {
            return;
        }
        let tick = self.world.tick_count();
        let far = self.camera.distance > crate::plates::FAR_FROM;
        for m in self.last_seen_marks() {
            let top = self.heightmap.height_at(m.at.x, m.at.y) + 1.0;
            let Some([x, y]) = project_ahead(view_proj, Vec3::new(m.at.x, top, m.at.y), screen)
            else {
                continue;
            };
            let at = (x as i32, y as i32);
            if !field.contains(at.0, at.1) {
                continue;
            }
            out.push(Plate {
                id: PLATE_ID | m.handle.index,
                at,
                team: crate::color_of(&self.parties, m.owner),
                icon: troop_icon(&self.units.stats[usize::from(m.unit)]),
                picture: None,
                health: 0.0,
                break_at: None,
                state: CardState::Steady,
                rank: 0,
                hero: None,
                enemy: true,
                selected: false,
                order: None,
                fighting: false,
                far,
                last_seen: Some(age(m, tick) as u16),
            });
        }
    }

    /// The mark at `p` on the ground, for its tooltip: its regiment's slot,
    /// a title and lines.
    pub(crate) fn last_seen_tip(&self, p: Vec2) -> Option<(u32, String, Vec<String>)> {
        if self.last_seen_marks().is_empty() {
            return None;
        }
        let m = self.last_seen.at(p)?;
        let whose = gc_match::battle::party_name(&self.parties, m.owner);
        let seconds = age(m, self.world.tick_count());
        let (title, lines) = tip(self.units.name(m.unit), &whose, m.models, seconds);
        Some((m.handle.index, title, lines))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enemy(index: u32, x: f32, tick: u32) -> Sighting {
        Sighting {
            handle: RegimentHandle {
                index,
                generation: 1,
            },
            owner: 1,
            unit: 0,
            models: 80,
            at: Vec2::new(x, 10.0),
            tick,
            dark: false,
        }
    }

    const FAR_OFF: fn(Vec2) -> bool = |_| false;

    #[test]
    fn an_enemy_out_of_sight_is_marked_until_it_is_seen_again() {
        let mut l = LastSeen::default();
        l.look(
            0,
            vec![enemy(3, 20.0, 0)],
            |_| true,
            |_| (true, true),
            FAR_OFF,
        );
        assert!(l.marks().is_empty());
        // Over the crest: the place is still in sight, and the mark stays.
        for t in [5, 10, 15] {
            l.look(t, vec![], |_| true, |_| (true, true), FAR_OFF);
            assert_eq!(l.marks(), [enemy(3, 20.0, 0)]);
        }
        l.look(
            20,
            vec![enemy(3, 60.0, 20)],
            |_| true,
            |_| (true, true),
            FAR_OFF,
        );
        assert!(l.marks().is_empty());
    }

    #[test]
    fn a_mark_goes_when_its_open_ground_is_seen_again_but_not_in_a_wood() {
        for (open, left) in [(true, 0), (false, 1)] {
            let mut l = LastSeen::default();
            l.look(
                0,
                vec![enemy(3, 20.0, 0)],
                |_| true,
                |_| (true, open),
                FAR_OFF,
            );
            l.look(5, vec![], |_| true, |_| (false, open), FAR_OFF);
            assert_eq!(l.marks().len(), 1);
            l.look(10, vec![], |_| true, |_| (true, open), FAR_OFF);
            assert_eq!(l.marks().len(), left);
            // One of yours goes to look.
            l.look(15, vec![], |_| true, |_| (true, open), |_| true);
            assert!(l.marks().is_empty());
        }
    }

    #[test]
    fn a_mark_gives_away_no_death_and_goes_stale() {
        let mut l = LastSeen::default();
        let both = vec![enemy(3, 20.0, 0), enemy(4, 30.0, 0)];
        l.look(0, both, |_| true, |_| (false, true), FAR_OFF);
        // Number 4 fell in plain sight, number 3 went off and falls later.
        l.look(5, vec![], |h| h.index == 3, |_| (false, true), FAR_OFF);
        assert_eq!(l.marks().len(), 1);
        l.look(KEPT - 1, vec![], |_| false, |_| (false, true), FAR_OFF);
        assert_eq!(l.marks()[0].handle.index, 3);
        l.look(KEPT, vec![], |_| false, |_| (false, true), FAR_OFF);
        assert!(l.marks().is_empty());
    }

    #[test]
    fn a_mark_is_told_in_words() {
        let mut l = LastSeen::default();
        l.look(
            0,
            vec![enemy(3, 20.0, 0)],
            |_| true,
            |_| (false, true),
            FAR_OFF,
        );
        l.look(5, vec![], |_| true, |_| (false, true), FAR_OFF);
        assert!(l.at(Vec2::new(22.0, 10.0)).is_some());
        assert!(l.at(Vec2::new(24.0, 10.0)).is_none());
        let m = l.marks()[0];
        let (title, lines) = tip("Ashigaru", "Red", m.models, age(&m, 250));
        assert_eq!(title, "Last seen: Ashigaru");
        assert_eq!(
            lines,
            [
                "Red, 80 strong when seen",
                "Went out of sight here 12 s ago"
            ]
        );
    }
}
