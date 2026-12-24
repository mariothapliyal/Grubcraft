//! Dams (docs/39-water-engine.md, section 10; docs/18-ai.md): a General
//! dams the river where its enemies' way crosses a ford near its hall, so
//! the reservoir drowns that ford (a moat with a door it holds); a Warlord
//! also dams a stretch above the fords on the enemy's side, a flood it
//! keeps in hand. Either dams it to bare a road over deep water to the
//! enemy, or to run an enemy moat dry (see `damsites`).
//!
//! It opens the spillway when the reservoir is two thirds full or more and
//! an enemy army is wading a ford below, never with its own troops in
//! those fords (or on the bed the dam has bared), nor with more than one
//! about to be for every two of the enemy's; a Warlord also opens it on a hurt enemy bridge below, and
//! to drain a dam of its own that is breaking. It shuts it again once the
//! reservoir has drained, to fill it again.

use gc_sim::rivers::Rivers;
use gc_sim::rivers::dams::{DAM_CREST, DAM_WIDTHS, WEAK_PERMILLE};
use gc_sim::structures::Role;
use gc_sim::walls::Line;
use gc_sim::{Command, TICKS_PER_SECOND};
use glam::Vec2;

use super::damsites::dam_sites;
use super::engineer::{Order, banks, tile_mid};
use super::riverwork::ARMY_REGIMENTS;
use super::{Look, Steward};
use crate::conquest::Sense;
use crate::cost::{Planner, timed};
use crate::orders::Hands as Clicks;
use crate::perception::{Seen, v2};
use crate::river::{RiverUse, below_dam, ways_over};

/// How many dams `s`'s party has.
fn own_dams(s: &Sense) -> usize {
    let dams = s.world.flood().rivers().dams();
    dams.iter().filter(|d| d.owner() == s.party).count()
}

/// How often it looks for somewhere to dam.
const LOOK_EVERY: u32 = 30 * TICKS_PER_SECOND;
/// How often it looks at its dams' spillways.
const USE_EVERY: u32 = 2 * TICKS_PER_SECOND;
/// The farthest from its hall a moat's ford lies, tiles, and as a share of
/// the way to the nearest enemy start (so on a small map a moat stays on
/// its own side).
pub(super) const MOAT_REACH: f32 = 64.0;
pub(super) const MOAT_SHARE: f32 = 0.4;
/// The farthest from its hall it dams the river for a flood to let go,
/// tiles, and as a share of the way to the nearest enemy start.
pub(super) const WEAPON_REACH: f32 = 90.0;
pub(super) const WEAPON_SHARE: f32 = 0.6;
/// Grub it keeps beyond a dam's price when it has not saved for it.
const DAM_SPARE: u32 = 250;
/// How long it saves for a dam it found a line for but couldn't pay for,
/// before looking again whether it still wants it.
const SAVE_FOR: u32 = 90 * TICKS_PER_SECOND;
/// The longest it saves for dams it can't yet pay for, all told, and how
/// long it then goes without (its tier and towers come first meanwhile).
const SAVE_MOST: u32 = 4 * 60 * TICKS_PER_SECOND;
const SAVE_REST: u32 = 4 * 60 * TICKS_PER_SECOND;
/// How long an order to draw a dam has to show on the rivers' list before
/// it looks again.
const ORDER_WAIT: u32 = 30 * TICKS_PER_SECOND;
/// Orders to draw a dam in a row that never show on the rivers' list, at
/// most, before giving up.
const TRIES: u8 = 4;
/// Regiments this near a ford tile count as in it, tiles.
const IN_FORD: f32 = 2.5;
/// How far along its way it looks at most for one of its own regiments
/// coming to a ford below the dam before the flood does, tiles; and how many
/// enemies in the fords make up for each that will.
const WADING_SOON: f32 = 40.0;
const WORTH: usize = 2;
/// A Warlord lets the flood go on an enemy bridge tile below with less
/// than this of its hit points, percent.
const HURT_BRIDGE: u32 = 75;
/// It shuts the spillway once the reservoir has drained under this share
/// of its crest.
const DRAINED: u16 = DAM_CREST / 6;
/// How far round a stretch's middle it looks for a line to dam it on,
/// tiles, and the step.
const SEARCH: i32 = 8;
const STEP: i32 = 2;

/// What it is doing with dams.
#[derive(Clone, Debug, Default)]
pub(super) struct Damwork {
    next_look: u32,
    next_use: u32,
    /// When it last ordered a dam drawn, and how many of its own stood then.
    ordered: Option<(u32, usize)>,
    tries: u8,
    /// What it saves for a dam it found a line for.
    goal: Option<Goal>,
    /// When it began saving for a dam without paying for one yet.
    saving_since: Option<u32>,
}

/// What a mind saves for a dam: the Steward's saving, which is the price
/// and the works' reserve, and until when.
#[derive(Clone, Copy, Debug)]
struct Goal {
    saving: (u32, u32),
    until: u32,
}

impl Steward {
    /// Draw a dam (see the module docs): a General one, a Warlord two.
    /// `spare` is the Grub it may spend on works, `marrow` its Marrow.
    pub(super) fn dam(
        &mut self,
        s: &Sense,
        look: &Look,
        home: Vec2,
        (spare, marrow): (u32, u32),
    ) -> Option<Order> {
        if s.river < RiverUse::Uses || look.tier < 2 || s.now < self.damwork.next_look {
            return None;
        }
        self.damwork.next_look = s.now + LOOK_EVERY;
        let b = s.kit.works(Role::Dam)?;
        let rivers = s.world.flood().rivers();
        // Saved for, the price is all it needs (the training kept its
        // hands off it); else some to spare besides. The saving stops
        // unless it is set again below.
        let saved = self.saving_for_dam(s.now);
        let goal = self.damwork.goal.take();
        if !rivers.any() || self.damwork.tries >= TRIES {
            return None;
        }
        let own = own_dams(s);
        // An order that showed on the list worked: the tries start again.
        if let Some((_, had)) = self.damwork.ordered
            && own > had
        {
            (self.damwork.ordered, self.damwork.tries) = (None, 0);
        }
        let want = if s.river >= RiverUse::Masters { 2 } else { 1 };
        if own >= want {
            return None;
        }
        // An order still on its way to the rivers' list.
        if let Some((sent, had)) = self.damwork.ordered
            && own <= had
            && s.now < sent + ORDER_WAIT
        {
            // Keeping back what it costs till the sim takes it.
            self.damwork.goal = goal;
            return None;
        }
        let enemy = super::super::nearest_other_start(s, home)?;
        let (line, tiles) = timed(Planner::Dam, || {
            (dam_sites(s, home, enemy).into_iter()).find_map(|st| dam_line(s, b.id, st))
        })?;
        let price = (
            u32::from(b.stats.cost_grub) * tiles,
            u32::from(b.stats.cost_marrow) * tiles,
        );
        let saving = (price.0 + super::engineer::RESERVE, price.1);
        let over = match saved && goal.is_some_and(|g| g.saving == saving) {
            true => 0,
            false => DAM_SPARE,
        };
        let paid = spare >= price.0 + over && marrow >= price.1;
        // Save for it, as for a hero: the army trains with what is over;
        // and on while the order is on its way, as the sim takes the price
        // only when the order lands. Not for ever: a while without after.
        let since = *self.damwork.saving_since.get_or_insert(s.now);
        if !paid {
            if s.now < since + SAVE_MOST {
                self.damwork.goal = Some(Goal {
                    saving,
                    until: s.now + SAVE_FOR,
                });
            } else if s.now >= since + SAVE_MOST + SAVE_REST {
                self.damwork.saving_since = None;
            }
            return None;
        }
        // Paid for: kept back on, a worker free or not.
        self.damwork.saving_since = None;
        self.damwork.goal = Some(Goal {
            saving,
            until: s.now + ORDER_WAIT,
        });
        let w = self.builder_at(s, look, line.path.ends().0)?;
        self.damwork.ordered = Some((s.now, own));
        self.damwork.tries += 1;
        let order = Command::DrawLine {
            regiment: Some(w),
            building: b.id,
            path: line.path,
            width: line.width,
        };
        Some((order, Some(w)))
    }

    /// Keep back what a dam it wants costs, so the army doesn't spend it
    /// first (called before training, as for a hero or a company), when
    /// it saves for nothing else.
    pub(super) fn save_for_dam(&mut self, s: &Sense) {
        let Some(goal) = self.damwork.goal else {
            return;
        };
        // An order that showed on the rivers' list has been paid for.
        if s.now >= goal.until
            || self
                .damwork
                .ordered
                .is_some_and(|(_, had)| own_dams(s) > had)
        {
            self.damwork.goal = None;
        } else if self.ledger.saving == (0, 0) {
            self.ledger.saving = goal.saving;
        }
    }

    /// Whether what the Steward saves for is the dam it wants: the works
    /// then keep only their reserve back, not the saving too.
    pub(super) fn saving_for_dam(&self, now: u32) -> bool {
        (self.damwork.goal).is_some_and(|g| now < g.until && self.ledger.saving == g.saving)
    }

    /// Open or shut one of its dams' spillways (see the module docs). What
    /// it did, for the journal.
    pub(super) fn work_the_dams(
        &mut self,
        s: &Sense,
        clicks: &mut Clicks,
        look: &Look,
    ) -> Option<String> {
        if s.river < RiverUse::Uses || s.now < self.damwork.next_use || !clicks.free() {
            return None;
        }
        self.damwork.next_use = s.now + USE_EVERY;
        let rivers = s.world.flood().rivers();
        for (k, d) in rivers.dams().iter().enumerate() {
            // Its own, or in a Siege one whose holding it holds.
            if !s.world.works_dam(s.party, k) || !d.holding() {
                continue;
            }
            // A tile of it still standing (one fallen on a bank leaves the
            // dam holding).
            let Some(tile) = (d.tiles().iter().copied())
                .find(|&h| s.world.structures().is_some_and(|st| st.get(h).is_some()))
            else {
                continue;
            };
            let level = rivers.dam_level(k);
            if d.open() {
                if level < DRAINED {
                    let order = Command::Spillway {
                        structure: tile,
                        open: false,
                    };
                    if clicks.give(s.now, order) {
                        return Some("Shutting the spillway to fill the reservoir".to_string());
                    }
                }
                continue;
            }
            if s.world.spillway_refusal(s.party, tile, true).is_some() {
                continue;
            }
            // A Warlord drains a dam of its own that is breaking.
            let breaking = s.river >= RiverUse::Masters
                && (look.mine.iter()).any(|m| {
                    d.tiles().contains(&m.view.handle)
                        && m.hp_percent() * 10 < u32::from(WEAK_PERMILLE)
                });
            let loaded = rivers.dam_loaded(k);
            if !breaking && !loaded {
                continue;
            }
            let below = below_dam(rivers, d.stretch());
            // (The fords on its own stretch are drowned.)
            let (theirs, ours, soon) =
                in_fords_below(s, rivers, &below[1..], rivers.spill_lead_seconds(k));
            let why = if ours > 0 || soon * WORTH > theirs {
                None
            } else if breaking {
                Some("Our dam is breaking: draining it".to_string())
            } else if theirs >= ARMY_REGIMENTS {
                let lead = rivers.spill_lead_seconds(k);
                Some(format!(
                    "Opening the spillway: their army is in the ford below (crest in about {lead} s)"
                ))
            } else if s.river >= RiverUse::Masters && hurt_bridge_below(s, rivers, &below) {
                Some("Opening the spillway on their hurt bridge below".to_string())
            } else {
                None
            };
            let Some(why) = why else {
                continue;
            };
            let order = Command::Spillway {
                structure: tile,
                open: true,
            };
            if clicks.give(s.now, order) {
                return Some(why);
            }
        }
        None
    }
}

/// The middle of ford tiles `fords` (as `(row, column)`).
pub(super) fn ford_middle(fords: &[(i32, i32)]) -> Vec2 {
    let n = fords.len().max(1) as f32;
    fords
        .iter()
        .fold(Vec2::ZERO, |a, &(y, x)| a + tile_mid((x, y)))
        / n
}

/// Whether the way of its regiment `r` runs over any of the tiles `fords`
/// (as `(row, column)`, sorted) within `lead` seconds' march.
fn about_to_wade(s: &Sense, r: &Seen, fords: &[(i32, i32)], lead: u32) -> bool {
    let mut from = r.pos;
    let mut left = WADING_SOON.min(lead as f32 * s.view.unit(r).speed);
    for p in s.world.route(r.handle).iter().map(|&p| v2(p)) {
        let length = from.distance(p);
        let steps = length.min(left).ceil().max(1.0) as i32;
        let towards = (p - from).normalize_or_zero();
        for k in 0..=steps {
            let q = from + towards * (k as f32).min(length);
            let t = (q.y.floor() as i32, q.x.floor() as i32);
            if fords.binary_search(&t).is_ok() {
                return true;
            }
        }
        left -= length;
        if left <= 0.0 {
            return false;
        }
        from = p;
    }
    false
}

/// The seen enemy regiments in the fords (and beds the dam has bared) on
/// stretches `below`, its own there, and its own who will be before the
/// flood is, `lead` seconds off.
fn in_fords_below(s: &Sense, rivers: &Rivers, below: &[usize], lead: u32) -> (usize, usize, usize) {
    let mut fords: Vec<(i32, i32)> = (ways_over(rivers).into_iter())
        .filter(|(b, _)| below.contains(b))
        .flat_map(|(_, f)| f)
        .collect();
    if fords.is_empty() {
        return (0, 0, 0);
    }
    fords.sort_unstable();
    let near = |p: Vec2| (fords.iter()).any(|&(y, x)| tile_mid((x, y)).distance(p) <= IN_FORD);
    let (mut theirs, mut ours, mut soon) = (0, 0, 0);
    for r in &s.view.regiments {
        if r.owner == s.party {
            if near(r.pos) {
                ours += 1;
            } else if about_to_wade(s, r, &fords, lead) {
                soon += 1;
            }
        } else if s.view.rival(s.party, r.owner) {
            theirs += usize::from(near(r.pos));
        }
    }
    (theirs, ours, soon)
}

/// Whether a seen enemy bridge tile on stretches `below` is hurt under
/// [`HURT_BRIDGE`].
fn hurt_bridge_below(s: &Sense, rivers: &Rivers, below: &[usize]) -> bool {
    let Some(st) = s.world.structures() else {
        return false;
    };
    (super::super::spymaster::enemy_sighted(s).iter())
        .filter(|b| b.role == Role::Bridge)
        .filter_map(|b| st.get(b.handle))
        .any(|v| {
            let (x, y) = v.tile;
            v.hp * 100 < HURT_BRIDGE * v.max_hp.max(1)
                && rivers.stretch_at(x, y).is_some_and(|t| below.contains(&t))
        })
}

/// The cheapest line to dam stretch `st` on with dam `building`, that the
/// sim would take whole now and whose reservoir drowns none of its own
/// buildings, and its tiles.
fn dam_line(s: &Sense, building: gc_sim::BuildingId, st: usize) -> Option<(Line, u32)> {
    let rivers = s.world.flood().rivers();
    let mid = rivers.middle(st);
    let width = DAM_WIDTHS[1];
    let dirs = [
        Vec2::X,
        Vec2::Y,
        Vec2::new(1.0, 1.0).normalize(),
        Vec2::new(1.0, -1.0).normalize(),
    ];
    let mut best: Option<(Line, u32)> = None;
    for dy in (-SEARCH..=SEARCH).step_by(STEP as usize) {
        for dx in (-SEARCH..=SEARCH).step_by(STEP as usize) {
            let (x, y) = (mid.0 + dx, mid.1 + dy);
            let p = tile_mid((x, y));
            if rivers.stretch_at(x, y) != Some(st) || !s.terrain.water(p) {
                continue;
            }
            for dir in dirs {
                let Some((from, to)) = banks(s, p, dir) else {
                    continue;
                };
                let line = Line::drawn(gc_sim::drawn::DrawnPath::straight(from, to), width);
                let Ok(tiles) = s.world.line_fits(s.party, building, &line) else {
                    continue;
                };
                let n = tiles.len() as u32;
                if tiles.is_empty()
                    || tiles.iter().any(|t| t.fits.is_err())
                    || best.as_ref().is_some_and(|b| b.1 <= n)
                {
                    continue;
                }
                let fits = (s.world.dam_preview(s.party, building, &line))
                    .is_ok_and(|p| p.drowns.is_empty());
                if fits {
                    best = Some((line, n));
                }
            }
        }
    }
    best
}
