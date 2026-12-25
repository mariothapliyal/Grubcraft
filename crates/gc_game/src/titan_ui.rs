//! The Titan Events on screen (docs/47): the beacon over the Bloodseep that
//! is about to open, the open Bloodseeps, the Shrines and the Heart's
//! pulse on the ground and the minimap, their tooltips, the news and the
//! edge alert for what happens, and the banks of Gut Fog. All of it is read
//! from the world; none of it changes play.

use gc_render::BoxInstance;
use gc_sim::events::Event;
use gc_sim::shrines::{AURA_TILES, CAPTURE_SECS, CAPTURE_TILES, Shrine};
use gc_sim::titan::{BLOODSEEP_GRUB, SEEP_TILES};
use gc_sim::{PlayerId, TICKS_PER_SECOND};
use gc_ui::news::News;
use glam::Vec2;

use crate::camp_marks::{nearest, push_dashed_ring};
use crate::{Running, color_of, from_fx_vec};

/// How far from a Shrine's or a Bloodseep's middle the mouse still counts
/// as on it, in tiles.
pub const SPOT_TILES: f32 = 3.0;

/// A Shrine nobody holds.
pub const NEUTRAL: [u8; 3] = [150, 150, 150];
/// The red a Bloodseep's mark has once it is open.
pub const SEEP_RED: [u8; 3] = [205, 50, 40];
/// The amber of the beacon.
pub const BEACON: [u8; 3] = [245, 200, 80];
/// The Heartbeat's ring.
pub const PULSE: [u8; 3] = [235, 90, 90];
/// The pale, sickly tint of Gut Fog.
pub const FOG_TINT: [u8; 3] = [196, 168, 172];

/// The dashes of a Shrine's outer ring, and of the inner one that fills as
/// it is taken.
const RING_DASHES: usize = 10;
pub(crate) const FILL_DASHES: usize = 20;

/// Who holds a Shrine, from the viewer's side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    You,
    Ally,
    Enemy,
    Nobody,
    /// The viewer can't see it now.
    Unseen,
}

/// A Shrine's mark colour: its holder's, or grey when nobody holds it.
pub fn shrine_color(holder_color: Option<[u8; 3]>) -> [u8; 3] {
    holder_color.unwrap_or(NEUTRAL)
}

/// How many of the fill ring's dashes are lit after `secs` of taking.
pub fn fill_dashes(secs: u8) -> usize {
    (usize::from(secs.min(CAPTURE_SECS)) * FILL_DASHES).div_ceil(usize::from(CAPTURE_SECS))
}

/// The radius of the Heartbeat's ring `tick` ticks in: it spreads out from
/// the Heart each second, `reach` tiles at the most.
pub fn pulse_radius(tick: u32, reach: f32) -> f32 {
    let frac = (tick % TICKS_PER_SECOND) as f32 / TICKS_PER_SECOND as f32;
    2.0 + frac * (reach - 2.0)
}

/// The words for who holds a Shrine.
pub fn holder_words(h: Holder) -> &'static str {
    match h {
        Holder::You => "Held by you",
        Holder::Ally => "Held by an ally",
        Holder::Enemy => "Held by an enemy",
        Holder::Nobody => "Held by no one",
        Holder::Unseen => "Out of sight",
    }
}

/// What the mouse on a Shrine reads: the title, then its lines. `taking` is
/// the seconds a side has stood there so far.
pub fn shrine_tip(holder: Holder, taking: Option<u8>) -> (String, Vec<String>) {
    let mut lines = vec![holder_words(holder).to_string()];
    if let Some(secs) = taking {
        lines.push(format!("Being taken: {secs} of {CAPTURE_SECS} s"));
    }
    lines.push(format!(
        "Stand within {CAPTURE_TILES} tiles with no enemy near for {CAPTURE_SECS} s to take it"
    ));
    lines.push(format!(
        "Holder: sight round it, faster morale within {AURA_TILES} tiles, Honor for the Ember Clans"
    ));
    ("Shrine".to_string(), lines)
}

/// What the mouse on a Bloodseep reads. `opens` is the seconds to its
/// Tremor when it is the next to open, `open` whether it already has.
pub fn seep_tip(open: bool, opens: Option<u32>) -> (String, Vec<String>) {
    let line = if open {
        format!(
            "{} Grub, gathered twice as fast",
            gc_ui::lobby::thousands(BLOODSEEP_GRUB)
        )
    } else {
        match opens {
            Some(s) => format!("Opens at the next Tremor, in {s} s"),
            None => "Opens at a later Tremor".to_string(),
        }
    };
    let title = if open {
        "Bloodseep"
    } else {
        "Bloodseep (closed)"
    };
    (title.to_string(), vec![line])
}

/// The seconds from tick `now` to `tick`, rounded up.
pub fn secs_until(tick: u32, now: u32) -> u32 {
    tick.saturating_sub(now).div_ceil(TICKS_PER_SECOND)
}

/// The news line for a Tremor's beacon: everyone feels it.
pub fn beacon_line() -> &'static str {
    "The ground shakes: a Bloodseep opens here in a minute"
}

/// The news line for a Bloodseep opening.
pub fn opened_line() -> &'static str {
    "A Bloodseep has opened"
}

/// The news line for a Marrow Bloom the viewer can see.
pub fn bloom_line() -> &'static str {
    "A Marrow vein bloomed full again"
}

/// The news line for a hermit's word to the viewer.
pub fn hermit_line() -> &'static str {
    "The hermit tells you where the next Tremor will open"
}

/// The news line for the Heart's beat, whether or not the Titan has begun
/// to wake.
pub fn heartbeat_line(woken: bool) -> &'static str {
    if woken {
        "The Titan's Heart beats: regiments near it heal, and everyone sees who stands there"
    } else {
        "The Titan's Heart beats: regiments near it heal"
    }
}

/// The news line for a Shrine changing hands, as the viewer's side is
/// concerned: it took one, or lost one (none for others' business).
pub fn shrine_line(by_me: bool, lost: bool) -> Option<&'static str> {
    match (by_me, lost) {
        (true, _) => Some("You took a Shrine"),
        (false, true) => Some("You lost a Shrine"),
        _ => None,
    }
}

/// Which spot the ground point `p` is on, among those offered as (id, spot)
/// pairs: the nearest within [`SPOT_TILES`].
pub fn spot_at(spots: impl Iterator<Item = (usize, Vec2)>, p: Vec2) -> Option<usize> {
    nearest(spots, p, SPOT_TILES)
}

impl Running {
    /// Whether the viewer sees the ground at `at` now (who holds a Shrine,
    /// and who is taking it, shows only then).
    fn sees(&self, at: gc_fixed::FxVec2) -> bool {
        self.reveal_all || self.fog.sees_at(from_fx_vec(at))
    }

    fn holder_of(&self, holder: Option<PlayerId>) -> Holder {
        let side = self.sandbox.side;
        match holder {
            None => Holder::Nobody,
            Some(p) if p == side => Holder::You,
            Some(p) if self.world.hostile(side, p) => Holder::Enemy,
            Some(_) => Holder::Ally,
        }
    }

    /// The next Bloodseep the viewer knows of at `tick`: the one with a
    /// beacon, or the one a hermit told them of before it.
    pub(crate) fn coming_seep(&self, tick: u32) -> Option<u16> {
        (self.world.coming_seep(self.sandbox.side, tick)).map(|s| s.node)
    }

    /// Marks on the ground: the beacon over the next Bloodseep, the open
    /// ones in red, each Shrine in its holder's colour with a ring filling
    /// as it is taken, and the Heartbeat's ring.
    pub fn push_titan_marks(&mut self) {
        let tick = self.world.tick_count();
        let beacon = self.coming_seep(tick);
        let seen: Vec<bool> = (self.world.shrines().iter())
            .map(|s| self.sees(s.at))
            .collect();
        let stoneless = (self.art.as_ref()).is_none_or(|art| art.landmarks.shrine.is_none());
        // The Bloodseep's own model and its sparks (landmarks.rs) stand for
        // the pillar, but for the Commander View, which has no sparks.
        let pillar = self.commander || !self.own_seeps();
        let out = &mut self.instances;
        if self.world.titan().on() {
            for s in self.world.titan().seeps() {
                let at = from_fx_vec(s.at);
                if s.open {
                    push_dashed_ring(out, at, 2.4, 12, [0.55, 0.06, 0.2], SEEP_RED);
                    push_dashed_ring(out, at, 1.2, 6, [0.4, 0.06, 0.2], SEEP_RED);
                } else if beacon == Some(s.node) {
                    // A pillar of amber light and a ring on the ground
                    // that breathes in and out.
                    if pillar {
                        out.push(BoxInstance {
                            pos: at.to_array(),
                            facing: [0.0, 1.0],
                            size: [0.3, 7.0, 0.3],
                            color: [BEACON[0], BEACON[1], BEACON[2], 255],
                            lift: 0.0,
                        });
                    }
                    let r = pulse_radius(tick, SEEP_TILES as f32 + 1.0);
                    push_dashed_ring(out, at, r, 16, [0.55, 0.06, 0.2], BEACON);
                }
            }
            if self.world.titan().beating(tick)
                && let Some(heart) = self.world.heart()
            {
                let r = pulse_radius(tick, gc_sim::titan::HEARTBEAT_TILES as f32);
                push_dashed_ring(out, from_fx_vec(heart.at), r, 32, [0.6, 0.06, 0.2], PULSE);
            }
        }
        for (sh, seen) in self.world.shrines().iter().zip(seen) {
            let at = from_fx_vec(sh.at);
            // Out of sight, only where it stands.
            let sh = if seen {
                *sh
            } else {
                Shrine {
                    holder: None,
                    taking: None,
                    ..*sh
                }
            };
            let color = shrine_color(sh.holder.map(|p| color_of(&self.parties, p)));
            push_dashed_ring(out, at, 1.8, RING_DASHES, [0.55, 0.06, 0.2], color);
            // Where the pack has no stone for it, a pillar.
            if stoneless {
                out.push(BoxInstance {
                    pos: at.to_array(),
                    facing: [0.0, 1.0],
                    size: [0.35, 1.1, 0.35],
                    color: [color[0], color[1], color[2], 0],
                    lift: 0.0,
                });
            }
            if let Some((taker, secs)) = sh.taking {
                let c = color_of(&self.parties, taker);
                let lit = fill_dashes(secs);
                for k in 0..lit {
                    let along =
                        Vec2::from_angle(std::f32::consts::TAU * k as f32 / FILL_DASHES as f32);
                    out.push(BoxInstance {
                        pos: (at + along * 1.1).to_array(),
                        facing: along.to_array(),
                        size: [0.3, 0.06, 0.16],
                        color: [c[0], c[1], c[2], 255],
                        lift: 0.01,
                    });
                }
            }
        }
    }

    /// The beacon and the open Bloodseeps for the minimap, as (spot, colour)
    /// pairs.
    pub fn titan_dots(&self) -> Vec<(Vec2, [u8; 3])> {
        let mut dots = Vec::new();
        let tick = self.world.tick_count();
        if self.world.titan().on() {
            let beacon = self.coming_seep(tick);
            for s in self.world.titan().seeps() {
                if s.open {
                    dots.push((from_fx_vec(s.at), SEEP_RED));
                } else if beacon == Some(s.node) {
                    dots.push((from_fx_vec(s.at), BEACON));
                }
            }
        }
        dots
    }

    /// The Shrines for the minimap, as (spot, colour) pairs: a holder shows
    /// while the Shrine is in sight.
    pub fn shrine_dots(&self) -> impl Iterator<Item = (Vec2, [u8; 3])> {
        self.world.shrines().iter().map(|sh| {
            let holder = sh.holder.filter(|_| self.sees(sh.at));
            let color = shrine_color(holder.map(|p| color_of(&self.parties, p)));
            (from_fx_vec(sh.at), color)
        })
    }

    /// The Shrine or Bloodseep under ground point `p`, for its tooltip: a
    /// name for it (a new one restarts the delay), its title and lines.
    pub fn titan_tip_at(&self, p: Vec2) -> Option<(u64, String, Vec<String>)> {
        const SEEP: u64 = 1 << 8;
        let shrines = self.world.shrines();
        let spots = shrines
            .iter()
            .enumerate()
            .map(|(k, s)| (k, from_fx_vec(s.at)));
        if let Some(k) = spot_at(spots, p) {
            let s = shrines.get(k)?;
            let (title, lines) = if self.sees(s.at) {
                shrine_tip(self.holder_of(s.holder), s.taking.map(|(_, secs)| secs))
            } else {
                shrine_tip(Holder::Unseen, None)
            };
            return Some((k as u64, title, lines));
        }
        if !self.world.titan().on() {
            return None;
        }
        let tick = self.world.tick_count();
        let beacon = self.coming_seep(tick);
        // Only what the ground shows: the open Bloodseeps and the one
        // with a beacon; the rest stay a secret until their Tremor.
        let seeps: Vec<_> = (self.world.titan().seeps().enumerate())
            .filter(|(_, s)| s.open || beacon == Some(s.node))
            .collect();
        let spots = seeps.iter().map(|&(k, s)| (k, from_fx_vec(s.at)));
        let k = spot_at(spots, p)?;
        let (_, s) = seeps.into_iter().find(|&(i, _)| i == k)?;
        let (title, lines) = seep_tip(s.open, s.opens.map(|t| secs_until(t, tick)));
        Some((SEEP | k as u64, title, lines))
    }

    /// The news of the last tick's Titan Events, with an edge alert where
    /// a Tremor's beacon stands.
    pub fn titan_news(&mut self) -> Vec<News> {
        let mut lines: Vec<News> = Vec::new();
        let told = |line: &str| News::new(gc_ui::alerts::AlertKind::Titan, line);
        let side = self.sandbox.side;
        let (world, hud, fog) = (&self.world, &mut self.hud, &self.fog);
        let all = self.reveal_all;
        let tick = world.tick_count();
        for &e in world.events() {
            match e {
                Event::TremorBeacon { at, .. } => {
                    hud.note(gc_ui::alerts::AlertKind::Titan, from_fx_vec(at), tick);
                    lines.push(told(beacon_line()).at(from_fx_vec(at)));
                }
                Event::BloodseepOpened { .. } => lines.push(told(opened_line())),
                Event::MarrowBloom { at, .. } => {
                    let p = from_fx_vec(at);
                    if all || fog.sees_tile((p.x.floor() as i32, p.y.floor() as i32)) {
                        lines.push(told(bloom_line()).at(p));
                    }
                }
                Event::Heartbeat { .. } => {
                    let woken = world.heart().is_some_and(|h| h.woken());
                    lines.push(told(heartbeat_line(woken)));
                }
                Event::HermitTold { player, .. } if player == side => {
                    lines.push(told(hermit_line()));
                }
                Event::ShrineTaken { by, from, .. } => {
                    if let Some(l) = shrine_line(by == side, from == Some(side)) {
                        lines.push(told(l));
                    }
                }
                _ => {}
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shrine_is_grey_until_held_then_its_holders_colour() {
        assert_eq!(shrine_color(None), NEUTRAL);
        assert_eq!(shrine_color(Some([1, 2, 3])), [1, 2, 3]);
    }

    #[test]
    fn the_fill_ring_lights_up_as_the_shrine_is_taken() {
        assert_eq!(fill_dashes(0), 0);
        assert_eq!(fill_dashes(1), 1);
        assert_eq!(fill_dashes(CAPTURE_SECS / 2), FILL_DASHES / 2);
        assert_eq!(fill_dashes(CAPTURE_SECS), FILL_DASHES);
        assert_eq!(fill_dashes(255), FILL_DASHES);
    }

    #[test]
    fn the_pulse_spreads_from_two_tiles_to_its_reach_each_second() {
        assert_eq!(pulse_radius(0, 16.0), 2.0);
        assert_eq!(pulse_radius(TICKS_PER_SECOND, 16.0), 2.0);
        let late = pulse_radius(TICKS_PER_SECOND - 1, 16.0);
        assert!(late > 14.0 && late < 16.0);
    }

    #[test]
    fn a_shrines_tip_says_who_holds_it_and_how_to_take_it() {
        let (title, lines) = shrine_tip(Holder::Nobody, None);
        assert_eq!(title, "Shrine");
        assert_eq!(lines[0], "Held by no one");
        assert_eq!(
            lines[1],
            "Stand within 5 tiles with no enemy near for 20 s to take it"
        );
        assert!(lines[2].contains("within 12 tiles") && lines[2].contains("Ember Clans"));
        let (_, taking) = shrine_tip(Holder::Enemy, Some(7));
        assert_eq!(taking[0], "Held by an enemy");
        assert_eq!(taking[1], "Being taken: 7 of 20 s");
        assert_eq!(shrine_tip(Holder::You, None).1[0], "Held by you");
        assert_eq!(shrine_tip(Holder::Ally, None).1[0], "Held by an ally");
    }

    #[test]
    fn a_bloodseeps_tip_counts_down_or_says_what_it_holds() {
        let (_, next) = seep_tip(false, Some(42));
        assert_eq!(next[0], "Opens at the next Tremor, in 42 s");
        let (title, open) = seep_tip(true, None);
        assert_eq!(title, "Bloodseep");
        assert_eq!(open[0], "5,000 Grub, gathered twice as fast");
    }

    #[test]
    fn seconds_round_up_and_never_go_below_zero() {
        assert_eq!(secs_until(100 + TICKS_PER_SECOND * 3, 100), 3);
        assert_eq!(secs_until(101, 100), 1);
        assert_eq!(secs_until(50, 100), 0);
    }

    #[test]
    fn the_news_reads_plainly_and_only_the_viewers_shrines_count() {
        assert!(beacon_line().starts_with("The ground shakes"));
        assert_eq!(opened_line(), "A Bloodseep has opened");
        for woken in [false, true] {
            assert!(heartbeat_line(woken).contains("regiments near it heal"));
        }
        assert_eq!(shrine_line(true, false), Some("You took a Shrine"));
        assert_eq!(shrine_line(false, true), Some("You lost a Shrine"));
        assert_eq!(shrine_line(false, false), None);
    }

    #[test]
    fn the_mouse_finds_the_nearest_spot_within_three_tiles() {
        let spots = [(0, Vec2::new(10.0, 10.0)), (1, Vec2::new(20.0, 10.0))];
        assert_eq!(spot_at(spots.into_iter(), Vec2::new(12.0, 10.0)), Some(0));
        assert_eq!(spot_at(spots.into_iter(), Vec2::new(15.0, 10.0)), None);
    }
}
