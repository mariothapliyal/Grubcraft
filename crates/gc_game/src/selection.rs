//! What the player has selected (nothing, some regiments, or some buildings
//! of one type), and the plain rules for picking: by type, by box, the type
//! in focus, which building is asked to train, and moving things between
//! control groups. All of it works on plain data.

use std::time::{Duration, Instant};

use gc_sim::{BuildingId, RegimentHandle, StructureHandle, UnitId};

/// The selection. Regiments and buildings are never picked together: a
/// building is selected only while no regiment is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Picked {
    #[default]
    Nothing,
    /// Never empty: the last regiment going leaves `Nothing`.
    Regiments(Vec<RegimentHandle>),
    /// Buildings of one type, the first being the one whose card shows.
    /// Never empty.
    Structures(Vec<StructureHandle>),
}

impl From<Vec<RegimentHandle>> for Picked {
    fn from(regiments: Vec<RegimentHandle>) -> Picked {
        if regiments.is_empty() {
            Picked::Nothing
        } else {
            Picked::Regiments(regiments)
        }
    }
}

impl Picked {
    /// The regiments selected, if any are.
    pub fn regiments(&self) -> &[RegimentHandle] {
        match self {
            Picked::Regiments(regiments) => regiments,
            Picked::Nothing | Picked::Structures(_) => &[],
        }
    }

    /// Nothing is selected, neither regiments nor a building.
    pub fn is_nothing(&self) -> bool {
        matches!(self, Picked::Nothing)
    }

    /// The building whose card shows: the first of those selected.
    pub fn structure(&self) -> Option<StructureHandle> {
        self.structures().first().copied()
    }

    /// The buildings selected, if any are.
    pub fn structures(&self) -> &[StructureHandle] {
        match self {
            Picked::Structures(buildings) => buildings,
            Picked::Nothing | Picked::Regiments(_) => &[],
        }
    }

    /// Select nothing.
    pub fn clear(&mut self) {
        *self = Picked::Nothing;
    }

    /// Let go of the regiments, keeping a building if that is what is selected.
    pub fn clear_regiments(&mut self) {
        if matches!(self, Picked::Regiments(_)) {
            self.clear();
        }
    }

    /// Let go of the buildings, keeping regiments if those are what is selected.
    pub fn drop_structure(&mut self) {
        if matches!(self, Picked::Structures(_)) {
            self.clear();
        }
    }

    /// Keep only the buildings `keep` says yes to.
    pub fn retain_structures(&mut self, keep: impl FnMut(&StructureHandle) -> bool) {
        if let Picked::Structures(buildings) = self {
            buildings.retain(keep);
            if buildings.is_empty() {
                self.clear();
            }
        }
    }

    /// Select this building alone.
    pub fn select_structure(&mut self, h: StructureHandle) {
        *self = Picked::Structures(vec![h]);
    }

    /// Select these buildings, which are of one type, the first leading.
    pub fn select_structures(&mut self, buildings: Vec<StructureHandle>) {
        *self = if buildings.is_empty() {
            Picked::Nothing
        } else {
            Picked::Structures(buildings)
        };
    }

    /// Add `h` to the buildings selected, or take it out if it is already in.
    /// The caller keeps them of one type.
    pub fn toggle_structure(&mut self, h: StructureHandle) {
        match self {
            Picked::Structures(buildings) => match buildings.iter().position(|&s| s == h) {
                Some(i) => {
                    buildings.remove(i);
                    if buildings.is_empty() {
                        self.clear();
                    }
                }
                None => buildings.push(h),
            },
            Picked::Nothing | Picked::Regiments(_) => self.select_structure(h),
        }
    }

    /// Select this regiment alone.
    pub fn select_only(&mut self, h: RegimentHandle) {
        match self {
            Picked::Regiments(regiments) => {
                regiments.clear();
                regiments.push(h);
            }
            Picked::Nothing | Picked::Structures(_) => *self = Picked::Regiments(vec![h]),
        }
    }

    /// Add `h` to the regiments selected, if it is not among them. A building
    /// selected is let go.
    pub fn add(&mut self, h: RegimentHandle) {
        match self {
            Picked::Regiments(regiments) => {
                if !regiments.contains(&h) {
                    regiments.push(h);
                }
            }
            Picked::Nothing | Picked::Structures(_) => self.select_only(h),
        }
    }

    /// Add `h` to the regiments selected, or take it out if it is already in.
    pub fn toggle(&mut self, h: RegimentHandle) {
        match self {
            Picked::Regiments(regiments) => match regiments.iter().position(|&s| s == h) {
                Some(i) => {
                    regiments.swap_remove(i);
                    if regiments.is_empty() {
                        self.clear();
                    }
                }
                None => regiments.push(h),
            },
            Picked::Nothing | Picked::Structures(_) => self.select_only(h),
        }
    }

    /// Keep only the regiments `keep` says yes to. Losing the last one leaves
    /// nothing selected, not the building that was selected before them.
    pub fn retain(&mut self, keep: impl FnMut(&RegimentHandle) -> bool) {
        if let Picked::Regiments(regiments) = self {
            regiments.retain(keep);
            if regiments.is_empty() {
                self.clear();
            }
        }
    }

    /// Take the regiments out of the selection, leaving none (a building
    /// selected stays).
    pub fn take_regiments(&mut self) -> Vec<RegimentHandle> {
        match std::mem::take(self) {
            Picked::Regiments(regiments) => regiments,
            kept => {
                *self = kept;
                Vec::new()
            }
        }
    }
}

/// What a click landed on, for telling a second click on the same type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Troop(UnitId),
    Building(BuildingId),
}

/// The last click on something of yours.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clicks(Option<(Kind, Instant)>);

impl Clicks {
    /// Note a click on a thing of `kind`; true if it is the second on that
    /// type within `window`. A third starts over.
    pub fn second(&mut self, kind: Kind, now: Instant, window: Duration) -> bool {
        let second = matches!(self.0, Some((k, t)) if k == kind && now - t < window);
        self.0 = (!second).then_some((kind, now));
        second
    }

    pub fn forget(&mut self) {
        self.0 = None;
    }
}

/// Those of `things` whose type is `kind`, in their order.
pub fn of_type<H: Copy, T: PartialEq>(things: impl IntoIterator<Item = (H, T)>, kind: T) -> Vec<H> {
    (things.into_iter())
        .filter(|(_, t)| *t == kind)
        .map(|(h, _)| h)
        .collect()
}

/// A box with any fighters in it leaves its workers out; a box of workers
/// alone takes them.
pub fn fighters_first<H: Copy>(boxed: &mut Vec<H>, is_worker: impl Fn(H) -> bool) {
    if boxed.iter().any(|&h| !is_worker(h)) {
        boxed.retain(|&h| !is_worker(h));
    }
}

/// The type Tab has put in focus in a mixed selection.
#[derive(Clone, Debug, Default)]
pub struct Focus(Option<(UnitId, Vec<RegimentHandle>)>);

impl Focus {
    /// The type in focus among `selected`: none once the selection holds a
    /// regiment it did not when Tab was pressed, or none of that type.
    pub fn of(
        &self,
        selected: &[RegimentHandle],
        unit_of: impl Fn(RegimentHandle) -> Option<UnitId>,
    ) -> Option<UnitId> {
        let (unit, then) = self.0.as_ref()?;
        (selected.iter().all(|h| then.contains(h))
            && selected.iter().any(|&h| unit_of(h) == Some(*unit)))
        .then_some(*unit)
    }

    /// Tab (`back`: Shift+Tab): step from the whole selection through each
    /// of its types in turn and round to the whole again. A selection of one
    /// type has no focus. Returns whether there was a type to step to.
    pub fn step(
        &mut self,
        selected: &[RegimentHandle],
        unit_of: impl Fn(RegimentHandle) -> Option<UnitId>,
        back: bool,
    ) -> bool {
        let mut types: Vec<UnitId> = selected.iter().filter_map(|&h| unit_of(h)).collect();
        types.sort_unstable();
        types.dedup();
        if types.len() < 2 {
            self.0 = None;
            return false;
        }
        let at = (self.of(selected, unit_of)).and_then(|u| types.iter().position(|&t| t == u));
        // Place 0 is the whole selection.
        let places = types.len() + 1;
        let next = (at.map_or(0, |i| i + 1) + if back { places - 1 } else { 1 }) % places;
        self.0 = (next > 0).then(|| (types[next - 1], selected.to_vec()));
        true
    }

    /// The regiments the grid, the panel and the hero's abilities are about:
    /// those of the type in focus, or all of `selected`.
    pub fn regiments(
        &self,
        selected: &[RegimentHandle],
        unit_of: impl Fn(RegimentHandle) -> Option<UnitId>,
    ) -> Vec<RegimentHandle> {
        match self.of(selected, &unit_of) {
            Some(unit) => (selected.iter().copied())
                .filter(|&h| unit_of(h) == Some(unit))
                .collect(),
            None => selected.to_vec(),
        }
    }
}

/// How long a training order counts as queued before the queue shows it.
const PROMISE: Duration = Duration::from_millis(800);

/// Training orders given but maybe not yet in their building's queue, so
/// that quick presses still go round the buildings.
#[derive(Clone, Debug, Default)]
pub struct Promised(Vec<(StructureHandle, usize, Instant)>);

impl Promised {
    /// How long `h`'s queue is, counting what it was just asked for.
    pub fn queued(&self, h: StructureHandle, seen: usize, now: Instant) -> usize {
        (self.0.iter())
            .filter(|(b, _, t)| *b == h && now - *t < PROMISE)
            .map(|&(_, length, _)| length)
            .fold(seen, usize::max)
    }

    /// `h` was asked to train: its queue is about to be `length` long.
    pub fn note(&mut self, h: StructureHandle, length: usize, now: Instant) {
        self.0.retain(|(b, _, t)| *b != h && now - *t < PROMISE);
        self.0.push((h, length, now));
    }
}

/// Which of the buildings has the shortest queue: the first of them if
/// several tie. `None` for none.
pub fn shortest_queue(lengths: impl IntoIterator<Item = usize>) -> Option<usize> {
    (lengths.into_iter().enumerate())
        .min_by_key(|&(i, length)| (length, i))
        .map(|(i, _)| i)
}

/// Which has the longest queue, to take the last regiment back from: the
/// last of them if several tie. `None` if all are empty.
pub fn longest_queue(lengths: impl IntoIterator<Item = usize>) -> Option<usize> {
    (lengths.into_iter().enumerate())
        .filter(|&(_, length)| length > 0)
        .max_by_key(|&(i, length)| (length, i))
        .map(|(i, _)| i)
}

/// The first `room` places of several queues side by side, as (building,
/// place): every front first, then every second, and so on.
pub fn side_by_side(lengths: &[usize], room: usize) -> Vec<(usize, usize)> {
    let deepest = lengths.iter().copied().max().unwrap_or(0);
    (0..deepest)
        .flat_map(|place| {
            (lengths.iter().enumerate())
                .filter(move |&(_, &length)| place < length)
                .map(move |(building, _)| (building, place))
        })
        .take(room)
        .collect()
}

/// Ctrl+Alt+number: put `moved` into group `n` and take them out of every
/// other. Returns whether group `n` gained any.
pub fn steal<H: Copy + PartialEq>(groups: &mut [Vec<H>], n: usize, moved: &[H]) -> bool {
    for (i, group) in groups.iter_mut().enumerate() {
        if i != n {
            group.retain(|h| !moved.contains(h));
        }
    }
    let before = groups[n].len();
    for &h in moved {
        if !groups[n].contains(&h) {
            groups[n].push(h);
        }
    }
    groups[n].len() > before
}

/// The commonest of `types`; the first met of those that tie.
pub fn commonest<T: Copy + PartialEq>(types: &[T]) -> Option<T> {
    let count = |t: T| types.iter().filter(|&&u| u == t).count();
    (types.iter().copied().enumerate())
        .max_by_key(|&(i, t)| (count(t), std::cmp::Reverse(i)))
        .map(|(_, t)| t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regiment(index: u32) -> RegimentHandle {
        RegimentHandle {
            index,
            generation: 0,
        }
    }

    fn structure(index: u32) -> StructureHandle {
        StructureHandle {
            index,
            generation: 0,
        }
    }

    #[test]
    fn regiments_and_a_building_never_mix() {
        let mut s = Picked::default();
        s.select_structure(structure(1));
        assert_eq!(s.structure(), Some(structure(1)));
        assert!(s.regiments().is_empty());
        s.add(regiment(1));
        assert_eq!(s.regiments(), [regiment(1)]);
        assert_eq!(s.structure(), None);
        s.select_structure(structure(2));
        s.select_only(regiment(2));
        assert_eq!(s.structure(), None);
        s.select_structure(structure(3));
        s.toggle(regiment(3));
        assert_eq!(s.regiments(), [regiment(3)]);
        assert_eq!(s.structure(), None);
    }

    #[test]
    fn losing_the_regiments_does_not_bring_a_building_back() {
        let mut s = Picked::default();
        s.select_structure(structure(1));
        s.select_only(regiment(1));
        s.retain(|_| false);
        assert_eq!(s, Picked::Nothing);
        s.select_only(regiment(2));
        s.toggle(regiment(2));
        assert_eq!(s, Picked::Nothing);
    }

    #[test]
    fn clearing_keeps_what_it_was_not_asked_to_drop() {
        let mut s = Picked::from(vec![regiment(1), regiment(2)]);
        s.drop_structure();
        assert_eq!(s.regiments().len(), 2);
        s.clear_regiments();
        assert_eq!(s, Picked::Nothing);
        s.select_structure(structure(1));
        s.clear_regiments();
        assert_eq!(s.structure(), Some(structure(1)));
        assert!(s.take_regiments().is_empty());
        s.drop_structure();
        assert_eq!(s, Picked::Nothing);
        assert_eq!(Picked::from(Vec::new()), Picked::Nothing);
    }

    #[test]
    fn adding_skips_one_already_there_and_toggling_removes_it() {
        let mut s = Picked::default();
        s.add(regiment(1));
        s.add(regiment(1));
        s.add(regiment(2));
        assert_eq!(s.regiments().len(), 2);
        s.toggle(regiment(1));
        assert_eq!(s.regiments(), [regiment(2)]);
        assert_eq!(s.take_regiments(), [regiment(2)]);
        assert_eq!(s, Picked::Nothing);
    }

    #[test]
    fn a_second_click_on_the_same_type_takes_the_type() {
        let mut clicks = Clicks::default();
        let t = Instant::now();
        let window = Duration::from_millis(350);
        let at = |ms| t + Duration::from_millis(ms);
        assert!(!clicks.second(Kind::Troop(1), at(0), window));
        assert!(clicks.second(Kind::Troop(1), at(100), window));
        assert!(
            !clicks.second(Kind::Troop(1), at(200), window),
            "a third starts over"
        );
        assert!(
            !clicks.second(Kind::Troop(2), at(300), window),
            "another type"
        );
        assert!(!clicks.second(Kind::Building(2), at(350), window));
        assert!(
            !clicks.second(Kind::Building(2), at(800), window),
            "too late"
        );
        let found = [(regiment(1), 4), (regiment(2), 5), (regiment(3), 4)];
        assert_eq!(of_type(found, 4), [regiment(1), regiment(3)]);
    }

    #[test]
    fn a_box_with_fighters_leaves_workers_out() {
        let worker = |h: u32| h > 10;
        let mut boxed = vec![11, 1, 12, 2];
        fighters_first(&mut boxed, worker);
        assert_eq!(boxed, [1, 2]);
        let mut boxed = vec![11, 12];
        fighters_first(&mut boxed, worker);
        assert_eq!(boxed, [11, 12]);
    }

    #[test]
    fn tab_steps_through_the_types_and_back_to_the_whole() {
        // Regiments 1 and 2 are of type 7, 3 of type 3.
        let unit = |h: RegimentHandle| Some(if h.index == 3 { 3 } else { 7 });
        let all = [regiment(1), regiment(2), regiment(3)];
        let mut focus = Focus::default();
        assert_eq!(focus.of(&all, unit), None);
        assert!(focus.step(&all, unit, false));
        assert_eq!(focus.of(&all, unit), Some(3));
        focus.step(&all, unit, false);
        assert_eq!(focus.regiments(&all, unit), [regiment(1), regiment(2)]);
        focus.step(&all, unit, false);
        assert_eq!(focus.regiments(&all, unit), all);
        focus.step(&all, unit, true);
        assert_eq!(focus.of(&all, unit), Some(7));
        // It holds while the selection only shrinks, and ends with its type.
        assert_eq!(focus.of(&all[..2], unit), Some(7));
        assert_eq!(focus.of(&all[2..], unit), None);
        assert_eq!(focus.of(&[regiment(1), regiment(9)], unit), None);
        // One type has nothing to step through.
        assert!(!focus.step(&all[..2], unit, false));
        assert_eq!(focus.of(&all[..2], unit), None);
        assert!(!focus.step(&[], unit, false));
    }

    #[test]
    fn training_goes_round_the_shortest_queues() {
        let mut promised = Promised::default();
        let now = Instant::now();
        let buildings = [structure(1), structure(2), structure(3)];
        // The queues do not show the orders yet.
        let seen = [1, 0, 0];
        let mut asked = Vec::new();
        for _ in 0..5 {
            let lengths: Vec<usize> = (buildings.iter().zip(seen))
                .map(|(&b, n)| promised.queued(b, n, now))
                .collect();
            let i = shortest_queue(lengths.iter().copied()).unwrap();
            promised.note(buildings[i], lengths[i] + 1, now);
            asked.push(i);
        }
        assert_eq!(asked, [1, 2, 0, 1, 2]);
        // A promise lapses, and one the queue shows is not counted twice.
        assert_eq!(promised.queued(buildings[1], 2, now), 2);
        assert_eq!(promised.queued(buildings[1], 0, now + PROMISE), 0);
        assert_eq!(shortest_queue([]), None);
        assert_eq!(longest_queue([2, 3, 3, 0]), Some(2));
        assert_eq!(longest_queue([0, 0]), None);
        assert_eq!(side_by_side(&[3, 0, 1], 3), [(0, 0), (2, 0), (0, 1)]);
    }

    #[test]
    fn stealing_moves_into_one_group_and_out_of_the_rest() {
        let mut groups = [vec![1, 2], vec![3], vec![2, 3, 4]];
        assert!(steal(&mut groups, 1, &[2, 3]));
        assert_eq!(groups, [vec![1], vec![3, 2], vec![4]]);
        assert!(!steal(&mut groups, 1, &[2]), "already there");
        assert_eq!(commonest(&[5, 6, 6, 5, 7]), Some(5));
        assert_eq!(commonest(&[5, 6, 6]), Some(6));
        assert_eq!(commonest::<u8>(&[]), None);
    }

    #[test]
    fn several_buildings_toggle_and_lead() {
        let mut s = Picked::default();
        s.toggle_structure(structure(1));
        s.toggle_structure(structure(2));
        assert_eq!(s.structures(), [structure(1), structure(2)]);
        assert_eq!(s.structure(), Some(structure(1)));
        s.toggle_structure(structure(1));
        assert_eq!(s.structure(), Some(structure(2)));
        s.retain_structures(|_| false);
        assert_eq!(s, Picked::Nothing);
        s.select_structures(Vec::new());
        assert_eq!(s, Picked::Nothing);
    }
}
