//! Packing a brigade's regiments into rows that fit the way ahead.

use gc_fixed::{Angle, Fx};

use crate::brigades::{
    Brigades, IN_STEP, LEAD, LOOK, MAX_MEMBERS, Mode, PROFILE, QUARTER, REACH, SAME_PLACE, right_of,
};
use crate::combat::Block;
use crate::formation::GROUP_GAP;
use crate::nav::Nav;
use crate::regiments::Regiments;
use crate::{PlayerId, Terrain, UnitStats};

/// The anchor walks at full pace while its hindmost member is no further
/// behind its place than this, in tiles...
const LAG_FREE: Fx = Fx::ONE;

/// ... slows over this much more...
const LAG_SPAN: Fx = Fx::from_int(6);

/// ... down to this share of its pace, never to a stand: the body creeps
/// on while it forms.
const CRAWL: Fx = Fx::from_ratio(3, 8);

/// The ground's width is measured every this many tiles along the track...
const SAMPLE: Fx = Fx::from_int(2);

/// ... or as far as the body reaches to either side of the track, up to
/// this (its flanks have that far to come in).
const FAR_LOOK: Fx = Fx::from_int(24);

const MAX_REACH: Fx = Fx::from_int(30);

/// Room kept between a row's end and the edge of the ground, in tiles.
const EDGE: Fx = Fx::from_ratio(1, 2);

/// Members whose places lie within this of a row's front, in tiles, are
/// of that row.
const ROW: Fx = Fx::from_ratio(3, 2);

/// A member within this of its place along the track and across it, in
/// tiles, is in step: it and its neighbours in step leave each other be
/// (see [`Regiments::leaves_be`]).
const IN_STEP_ALONG: Fx = Fx::from_ratio(3, 2);

const IN_STEP_ACROSS: Fx = Fx::from_ratio(5, 4);

/// How fast a place moves up the body when rows close up, in tiles a
/// tick, at the least (else as fast as its member could gain on the
/// anchor, so it can keep up), falls back when they file, and moves
/// across.
const SLEW_UP: Fx = Fx::from_ratio(1, 32);

const SLEW_BACK: Fx = Fx::from_ratio(1, 8);

const SLEW_SIDE: Fx = Fx::from_ratio(1, 16);

/// How far ahead of the anchor the track is checked for ground that has
/// changed, in tiles, and how often, in ticks.
const WATCH: Fx = Fx::from_int(16);

/// When a row files, a member this much further along the track than
/// the one before it in the file, in tiles, takes its turn.
const OVERTAKE: Fx = Fx::from_int(2);

/// Where a brigade lets go, its regiments marching on each by its own
/// way as they did before there were brigades (see [`Brigades::pack`]).
/// A file through a gap that squeezes its blocks (a gate) is slow, and
/// rows that reach far to the side are long coming in to it: a body of
/// more than this many...
const FILE_MOST: usize = 8;

/// ... that reaches further to either side of the track than this, in
/// tiles, lets go at such a gap. (Twelve in rows of four were 37% later
/// through a Gate than apart; twelve in rows of two no later, in a third
/// of the disorder.)
const DEEP_BODY: Fx = Fx::from_int(10);

/// A member being placed in [`Brigades::pack`].
#[derive(Clone, Copy)]
struct Placing {
    slot: u32,
    /// Where it stands in the body as it arrives: right of the middle and
    /// behind it.
    lat: Fx,
    back: Fx,
    half_width: Fx,
    half_depth: Fx,
    /// How far to the right of the track it stands now.
    across: Fx,
    /// How far along the track it is (less how far off to the side of
    /// it), and the place it had: when its row files, each holds its turn
    /// unless one behind it in the file is clearly further along.
    arc: Fx,
    was: Fx,
    /// The width of ground it has when that is less than its block.
    tight: Option<Fx>,
    side: Fx,
    station: Fx,
}

impl Brigades {
    /// Whether the track of the brigade in `slot` is still open ground
    /// for [`WATCH`] ahead of the anchor.
    pub(super) fn open_ahead(&self, slot: usize, tread: PlayerId, nav: &Nav) -> bool {
        let b = &self.pool[slot];
        let n = b.len as usize;
        let mut from = b.at(b.arc).0;
        for k in 1..n {
            if b.cum[k] <= b.arc {
                continue;
            }
            let last = b.cum[k] >= b.arc + WATCH;
            let to = if last {
                b.at(b.arc + WATCH).0
            } else {
                b.track[k]
            };
            if !nav.clear_line(tread, from, to) {
                return false;
            }
            if last {
                break;
            }
            from = to;
        }
        true
    }

    /// Tell off the places of the brigade in `slot` for the ground it is
    /// on and coming to.
    ///
    /// Each member has a place in the body as it will stand on arriving:
    /// so far right of its middle and so far behind, seen the way the
    /// track comes in. Members about level are a row. A row marches
    /// abreast, as it will stand, where the ground either side of the
    /// track is wide enough for it from [`LOOK`] ahead of it back to its
    /// rear (shifted across to fit, if it must be); where it is not, as
    /// many of the row as fit side by side go first and the rest fall in
    /// behind them, as many abreast again. Nobody is put closer behind a
    /// member in its way than their blocks and [`GROUP_GAP`] allow, so
    /// rows that file through a narrows string out behind each other and
    /// close up again beyond it.
    ///
    /// Looking [`LOOK`] ahead, a row has filed before it reaches a
    /// narrows, and it widens again once its rear is through.
    ///
    /// False where the brigade is to let go instead: filing here it would
    /// be slower than its regiments each by its own way (see
    /// [`FILE_MOST`]).
    pub(super) fn pack(
        &mut self,
        slot: usize,
        owner: PlayerId,
        regs: &Regiments,
        units: &[UnitStats],
        nav: &Nav,
        terrain: &Terrain,
    ) -> bool {
        let b = self.pool[slot];
        let n = self.list.len();
        let right = right_of(b.ahead);
        let mut m = [Placing {
            slot: 0,
            across: Fx::ZERO,
            lat: Fx::ZERO,
            back: Fx::ZERO,
            half_width: Fx::ZERO,
            half_depth: Fx::ZERO,
            arc: Fx::ZERO,
            was: Fx::ZERO,
            tight: None,
            side: Fx::ZERO,
            station: Fx::ZERO,
        }; MAX_MEMBERS];
        let (mut front, mut reach) = (Fx::MAX, REACH);
        for (k, &i) in self.list.iter().enumerate() {
            let i = i as usize;
            let rel = self.members[i].end - b.centre;
            let now = Block::of(regs, units, i);
            let full = Block::drawn_up(regs, units, i, regs.position[i]);
            let lat = rel.dot(right);
            // Off to the side of the track, it has that far to come in
            // before it can go on: so much the later its turn.
            let across = b.across(self.members[i].arc, regs.position[i]);
            m[k] = Placing {
                slot: i as u32,
                lat,
                across,
                arc: self.members[i].arc - across.abs(),
                was: self.members[i].want_station,
                tight: None,
                back: -rel.dot(b.ahead),
                half_width: full.half_width,
                half_depth: now.half_depth.max(full.half_depth),
                side: Fx::ZERO,
                station: Fx::ZERO,
            };
            front = front.min(m[k].back);
            reach = reach.max(m[k].lat.abs() + m[k].half_width + EDGE + Fx::ONE);
        }
        let reach = reach.min(MAX_REACH);
        // A wide body looks further ahead: its flanks have further to
        // come in before a narrows.
        let look = (reach - EDGE - Fx::ONE).clamp(LOOK, FAR_LOOK);
        let m = &mut m[..n];
        // From the front back, and each row from the left.
        m.sort_unstable_by_key(|p| (p.back.raw(), p.lat.raw(), p.slot));

        // The ground's width along the track, from ahead of the front.
        let top = b.arc - front + look;
        let tread = self.tread(owner, regs);
        for k in 0..PROFILE {
            // (Behind where the track was searched from, as there, and
            // past its end as at its end: the lead-in and the line on
            // from the end are lines, not ways anyone found.)
            let arc = (top - SAMPLE * k as i32).max(Fx::ZERO);
            let arc = if b.partial { arc } else { arc.min(b.total()) };
            let (p, dir) = b.at_smooth(arc);
            self.room[k] = nav.room_sides(tread, p, Angle::of_vec(dir), reach, |q| terrain.wet(q));
        }
        // The least room right and left of the track between two points
        // along it.
        let room = &self.room;
        let width = |lo: Fx, hi: Fx| {
            let k = |a: Fx| ((top - a).raw() / SAMPLE.raw()).clamp(0, PROFILE as i32 - 1) as usize;
            let (first, last) = (k(hi), (k(lo) + 1).min(PROFILE - 1));
            let mut least = [reach; 2];
            for r in &room[first..=last] {
                least = [least[0].min(r[0]), least[1].min(r[1])];
            }
            least
        };

        // The room right and left of the track for a row `station` behind
        // the anchor, `deep` from front to rear: an edge within reach
        // leaves a margin.
        let room_at = |station: Fx, deep: Fx| {
            let place = b.arc - station;
            let [r, l] = width(place - deep * 2 - Fx::ONE, place + look);
            let margin = |w: Fx| if w < reach { w - EDGE } else { w };
            (margin(r), margin(l))
        };
        // How far behind the anchor the front of `m[first..last]` must be
        // to be clear of those placed before them (`m[..first]`) in their
        // way, at least `row_back`; `staggered`: each stands as far behind
        // that front as it will on arriving, else all level.
        let clear_of = |m: &[Placing], first: usize, last: usize, row_back: Fx, staggered: bool| {
            let mut clear = row_back;
            for p in &m[first..last] {
                let own = if staggered {
                    p.back - row_back
                } else {
                    Fx::ZERO
                };
                for q in &m[..first] {
                    let beside = p.half_width + q.half_width + GROUP_GAP - QUARTER / 2;
                    if (p.side - q.side).abs() < beside {
                        let behind = q.station + q.half_depth + p.half_depth + GROUP_GAP;
                        clear = clear.max(behind - own);
                    }
                }
            }
            clear
        };

        // How many go one behind the other where rows file.
        let mut squeezed = false;
        let mut filing = false;
        let mut row = 0;
        while row < n {
            let mut end = row + 1;
            while end < n && m[end].back - m[row].back <= ROW {
                end += 1;
            }
            let row_back = m[row].back;
            let deep = (m[row..end].iter())
                .map(|p| p.half_depth + (p.back - row_back))
                .max()
                .unwrap_or(Fx::ZERO);
            // Abreast, as they will stand, moved across to fit.
            m[row..end].sort_unstable_by_key(|p| (p.lat.raw(), p.slot));
            let (lo, hi) = (
                m[row].lat - m[row].half_width,
                m[end - 1].lat + m[end - 1].half_width,
            );
            let mut station = row_back;
            let mut abreast = false;
            // Twice: where it is put may not be where it was first
            // measured for.
            for _ in 0..2 {
                let (r, l) = room_at(station, deep);
                abreast = hi - lo <= r + l;
                if !abreast {
                    break;
                }
                let shift = (-l - lo).max(Fx::ZERO) + (r - hi).min(Fx::ZERO);
                for p in &mut m[row..end] {
                    p.side = p.lat + shift;
                }
                let clear = clear_of(m, row, end, row_back, true);
                if clear == station {
                    break;
                }
                station = clear;
            }
            if abreast {
                for p in &mut m[row..end] {
                    p.station = station + (p.back - row_back);
                }
                row = end;
                continue;
            }
            // Filing: this row and each behind it that cannot march
            // abreast either go through as one file, those furthest
            // along first, as many as fit side by side.
            let mut deep = m[row..end]
                .iter()
                .map(|p| p.half_depth)
                .max()
                .unwrap_or(Fx::ZERO);
            while end < n {
                let mut next = end + 1;
                while next < n && m[next].back - m[end].back <= ROW {
                    next += 1;
                }
                let (mut lo, mut hi, mut depth) = (Fx::MAX, Fx::MIN, Fx::ZERO);
                for p in &m[end..next] {
                    lo = lo.min(p.lat - p.half_width);
                    hi = hi.max(p.lat + p.half_width);
                    depth = depth.max(p.half_depth);
                }
                let (r, l) = room_at(m[end].back, depth);
                if hi - lo <= r + l {
                    break;
                }
                deep = deep.max(depth);
                end = next;
            }
            // In the order they had, but one clearly further along than
            // the one before it goes before it.
            m[row..end].sort_unstable_by_key(|p| (p.was.raw(), p.lat.raw().abs(), p.slot));
            for _ in row..end {
                let mut swapped = false;
                for k in row..end - 1 {
                    if m[k + 1].arc > m[k].arc + OVERTAKE {
                        m.swap(k, k + 1);
                        swapped = true;
                    }
                }
                if !swapped {
                    break;
                }
            }
            let mut first = row;
            while first < end {
                let mut station = row_back;
                let mut last = first + 1;
                for _ in 0..2 {
                    let (r, l) = room_at(station, deep);
                    let wide = r + l;
                    let mut across = m[first].half_width * 2;
                    last = first + 1;
                    while last < end {
                        let more = m[last].half_width * 2 + GROUP_GAP;
                        if across + more > wide {
                            break;
                        }
                        across += more;
                        last += 1;
                    }
                    // Closed up about the track, or in the middle of a
                    // gap too narrow for one.
                    let mut abreast = [0u8; MAX_MEMBERS];
                    let abreast = &mut abreast[..last - first];
                    for (k, a) in abreast.iter_mut().enumerate() {
                        *a = (first + k) as u8;
                    }
                    abreast
                        .sort_unstable_by_key(|&k| (m[k as usize].lat.raw(), m[k as usize].slot));
                    let mut x = if across > wide {
                        (r - l) / 2 - across / 2
                    } else {
                        (-across / 2).clamp(-l, r - across)
                    };
                    for &k in abreast.iter() {
                        let p = &mut m[k as usize];
                        p.tight = (across > wide).then_some(wide);
                        p.side = x + p.half_width;
                        x += p.half_width * 2 + GROUP_GAP;
                    }
                    let clear = clear_of(m, first, last, row_back, false);
                    if clear == station {
                        break;
                    }
                    station = clear;
                }
                for p in &mut m[first..last] {
                    p.station = station;
                }
                squeezed |= m[first].tight.is_some();
                filing = true;
                first = last;
            }
            row = end;
        }
        // Where a row must file, a body lets go that would be slower
        // through than its regiments each by its own way: one whose
        // flanks are further out than it looks ahead (they could not
        // come in to the file in time); at a gap that squeezes its
        // blocks, a big body that is not a deep one; and, setting off,
        // one drawn up so close before such a gap that the ground
        // closes in on a member before it could come in.
        let setting_off = m
            .iter()
            .all(|p| self.members[p.slot as usize].mode == Mode::Plain);
        if filing {
            let half = reach - EDGE - Fx::ONE;
            if half > FAR_LOOK || (squeezed && n > FILE_MOST && half > DEEP_BODY) {
                return false;
            }
            if squeezed && setting_off {
                for p in m.iter() {
                    let arc = self.members[p.slot as usize].arc;
                    let across = p.across;
                    let come_in = (across - p.side).abs().max(look);
                    let [r, l] = width(arc, arc + come_in);
                    let room = if across > Fx::ZERO { r } else { l };
                    if room < reach && room < across.abs() + p.half_width {
                        return false;
                    }
                }
            }
        }
        for p in m.iter() {
            let i = p.slot as usize;
            self.members[i].want_station = p.station;
            self.members[i].want_side = p.side;
            // It keeps its frontage where the ground about the track has
            // room for it, whatever lies beside where it happens to be
            // (a block waiting its turn by a cliff is not in a narrows).
            self.members[i].floor = p.tight.map_or(u16::MAX, |wide| {
                let files = units[regs.unit[i] as usize].spacing(regs.formation[i]).0;
                (wide.raw() / files.raw().max(1)).clamp(1, i32::from(u16::MAX)) as u16
            });
        }
        // A brigade setting off: the anchor starts where nobody is ahead
        // of the place the body has for it.
        if setting_off {
            let mut arc = Fx::MIN;
            for p in m.iter() {
                arc = arc.max(self.members[p.slot as usize].arc + p.station);
            }
            self.pool[slot].arc = arc;
        }
        // A member just taken up has its place where it stands, and its
        // place moves from there to where the body has it (see
        // `measure`): the body sets off as it stands and grows into its
        // shape on the way, with nobody pushing past the rest to form
        // up first.
        let anchor = self.pool[slot].arc;
        for p in m.iter() {
            let i = p.slot as usize;
            if self.members[i].mode == Mode::Plain {
                self.members[i].station = anchor - self.members[i].arc;
                self.members[i].side = p.across;
            }
        }
        true
    }

    /// Where each member of the brigade in `slot` is along the track and
    /// against its place, and so how fast the anchor goes this tick.
    pub(super) fn measure(&mut self, slot: usize, regs: &mut Regiments, units: &[UnitStats]) {
        let b = self.pool[slot];
        let tag = slot as u8 + 1;
        let (mut lag, mut tail) = (Fx::ZERO, b.arc);
        // Each place as it is now and the room its block takes; and where
        // each stands along and across the track, and whether it is
        // marching with the body.
        #[derive(Clone, Copy)]
        struct Place {
            station: Fx,
            side: Fx,
            half_width: Fx,
            half_depth: Fx,
        }
        #[derive(Clone, Copy)]
        struct Stand {
            arc: Fx,
            across: Fx,
            half_width: Fx,
            marching: bool,
        }
        let mut places = [Place {
            station: Fx::ZERO,
            side: Fx::ZERO,
            half_width: Fx::ZERO,
            half_depth: Fx::ZERO,
        }; MAX_MEMBERS];
        let mut stands = [Stand {
            arc: Fx::ZERO,
            across: Fx::ZERO,
            half_width: Fx::ZERO,
            marching: false,
        }; MAX_MEMBERS];
        for (k, &i) in self.list.iter().enumerate() {
            let i = i as usize;
            let here = regs.position[i];
            if self.members[i].mode != Mode::Astray {
                self.members[i].arc = b.project(
                    here,
                    self.members[i].arc - SAME_PLACE,
                    self.members[i].arc + LEAD,
                );
            }
            let behind = b.arc - self.members[i].station - self.members[i].arc;
            let block = Block::drawn_up(regs, units, i, here);
            places[k] = Place {
                station: self.members[i].station,
                side: self.members[i].side,
                half_width: block.half_width,
                half_depth: block.half_depth,
            };
            stands[k] = Stand {
                arc: self.members[i].arc,
                across: b.across(self.members[i].arc, here),
                half_width: Block::of(regs, units, i).half_width,
                marching: self.kept_up(regs, i, behind),
            };
        }
        let n = self.list.len();
        for k in 0..n {
            let i = self.list[k] as usize;
            let (place, stand) = (places[k], stands[k]);
            // Its place is where the ground last put it, but never ahead
            // of a member marching in front of where it stands: it
            // follows that one until its own lane is clear, and does not
            // push through it to a place beyond.
            let mut to = self.members[i].want_station;
            for (other, theirs) in stands[..n].iter().zip(&places) {
                if other.marching
                    && other.arc > stand.arc
                    && (stand.across - other.across).abs()
                        < stand.half_width + other.half_width - QUARTER
                {
                    to = to.max(b.arc - other.arc + theirs.half_depth + place.half_depth);
                }
            }
            // Its place moves there gently: up the body as fast as it
            // could itself gain on the anchor. It comes no nearer behind
            // another's place in its way than their blocks allow: a rear
            // rank closes up as those before it move aside, not through
            // them.
            let station = place.station;
            self.members[i].station = if to < station {
                let mut least = to;
                for theirs in &places[..n] {
                    if theirs.station < station
                        && (place.side - theirs.side).abs()
                            < place.half_width + theirs.half_width - QUARTER
                    {
                        least = least
                            .max(theirs.station + theirs.half_depth + place.half_depth + GROUP_GAP);
                    }
                }
                let fastest = regs.carried(i, regs.speed[i]);
                let gain = if b.arrived() {
                    fastest
                } else {
                    (fastest - b.speed) * 3 / 4
                };
                (station - gain.max(SLEW_UP)).max(least).min(station)
            } else {
                (station + SLEW_BACK).min(to)
            };
            let to = self.members[i].want_side;
            let shift = (to - self.members[i].side).clamp(-SLEW_SIDE, SLEW_SIDE);
            self.members[i].side += shift;
            let behind = b.arc - self.members[i].station - self.members[i].arc;
            self.members[i].stall = if behind > Fx::ONE && !regs.stepped(i) {
                self.members[i].stall.saturating_add(1)
            } else {
                0
            };
            let across = stand.across - self.members[i].side;
            // In step: at its place, and its place where the body has it
            // (places still on the move may cross each other's).
            let in_step = self.members[i].mode == Mode::Lane
                && self.members[i].station == self.members[i].want_station
                && self.members[i].side == self.members[i].want_side
                && behind.abs() < IN_STEP_ALONG
                && across.abs() < IN_STEP_ACROSS;
            regs.step_with[i] = if in_step { tag | IN_STEP } else { tag };
            regs.files_floor[i] = self.members[i].floor;
            regs.step_arc[i] = self.members[i].arc;
            if self.kept_up(regs, i, behind) {
                if !self.members[i].held {
                    lag = lag.max(behind);
                }
                tail = tail.min(self.members[i].arc);
            }
        }
        let slow = (Fx::ONE - (lag - LAG_FREE) / LAG_SPAN).clamp(CRAWL, Fx::ONE);
        // Over the ground: a column's quick march, a run or a march power
        // carries the whole body along when all of it has one (one slowed
        // lags, see `Regiments::carried`).
        let pace = (self.list.iter())
            .map(|&i| regs.carried(i as usize, self.members[i as usize].ordered))
            .min();
        let b = &mut self.pool[slot];
        b.pace = pace.unwrap_or(b.pace);
        b.tail = tail;
        b.speed = if b.halted || b.arrived() {
            Fx::ZERO
        } else {
            b.pace * slow
        };
    }
}
