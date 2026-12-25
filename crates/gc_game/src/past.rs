//! Going on with a match from the middle: a replay wound on to a battle, or
//! a saved match continued.
//!
//! The world comes from its recording, played on a thread of its own
//! (`gc_match::rebuild`). [`Past`] is what the frame gathers as the ticks
//! go by and the world itself does not hold; it is gathered there too.

use gc_match::chronicle::Chronicle;
use gc_match::rebuild::Rebuild;
use gc_sim::events::Event;
use gc_sim::{PlayerId, RegimentHandle, TICKS_PER_SECOND, UnitId, World};
use gc_ui::match_kit::CatchUpBanner;

use crate::camp_marks::CampMemory;
use crate::clearing::cleared;
use crate::convert::from_fx_vec;
use crate::fog::FogView;
use crate::hamlet_marks::HamletMemory;
use crate::scars::Wear;
use crate::{Duration, Running, field};

/// What was seen of a match up to one of its ticks.
#[derive(Default)]
pub(crate) struct Past {
    /// Whose eyes the fog is seen through.
    side: PlayerId,
    tiles: u32,
    chronicle: Chronicle,
    fog: FogView,
    camps: CampMemory,
    hamlets: HamletMemory,
    /// The ground cleared of trees and scrub ([`Event::Cleared`]).
    cleared: Vec<Event>,
    /// The ground worn by those `side` saw, or by all with `reveal_all`.
    wear: Wear,
    /// How many ticks it has taken in.
    ticks: u32,
    pub(crate) reveal_all: bool,
    /// The mercenaries `side` hired on the way and what they are, for the
    /// news when they leave.
    hired: Vec<(RegimentHandle, UnitId)>,
}

impl Past {
    /// Nothing yet, of a match of so many `players` on a map `tiles` across,
    /// seen by `side`.
    pub(crate) fn new(players: usize, tiles: u32, side: PlayerId) -> Past {
        Past {
            side,
            tiles,
            wear: Wear::new(tiles as usize),
            chronicle: Chronicle::new(players),
            ..Past::default()
        }
    }

    /// Take in the tick `world` has just played.
    pub(crate) fn note(&mut self, world: &World) {
        self.ticks += 1;
        self.chronicle.observe(world);
        for &e in world.events() {
            match e {
                Event::Cleared { .. } => self.cleared.push(e),
                Event::Hired {
                    owner, regiment, ..
                } if owner == self.side => {
                    if let Some(r) = world.regiments.get(regiment) {
                        self.hired.push((regiment, r.unit));
                    }
                }
                _ => {}
            }
        }
        let (side, all) = (self.side, self.reveal_all);
        self.wear.note(world, |h| all || world.sees(side, h));
        // A second is as far as anyone sees something and forgets it again.
        if world.tick_count().is_multiple_of(TICKS_PER_SECOND) && world.fog() {
            self.look(world);
        }
    }

    fn look(&mut self, world: &World) {
        let (side, fog) = (self.side, &mut self.fog);
        fog.look(world, side, self.tiles);
        let seen = |at| fog.saw(from_fx_vec(at));
        self.camps.update(world.camps(), |c| seen(c.at));
        self.hamlets.update(
            side,
            world.hamlets(),
            |v| seen(v.at),
            |k| world.hamlet_stance(k, side),
        );
    }
}

/// A replay being wound on to a later tick.
pub(crate) struct Winding {
    rebuild: Rebuild<Past>,
}

impl Winding {
    pub(crate) fn banner(&self) -> CatchUpBanner {
        CatchUpBanner {
            rejoining: false,
            done: (self.rebuild.progress() * 1000.0) as u32,
            total: 1000,
        }
    }
}

impl Running {
    /// Wind the replay being watched on to `tick`, while the picture stands
    /// where it is.
    pub(crate) fn wind_replay(&mut self, tick: u32) {
        let Some(w) = &self.watching else { return };
        let replay = w.replay.clone();
        self.come_back();
        let past = Past {
            chronicle: self.chronicle.clone(),
            fog: self.fog.clone(),
            camps: self.camp_memory.clone(),
            hamlets: self.hamlet_memory.clone(),
            wear: self.scars.wear(),
            reveal_all: self.reveal_all,
            ..Past::new(self.parties.len(), self.heightmap.tiles, self.sandbox.side)
        };
        let from = Some(self.world.clone());
        let rebuild = Rebuild::start(replay, from, tick, past, Past::note);
        if let Some(w) = &mut self.watching {
            w.winding = Some(Winding { rebuild });
        }
    }

    /// Whether a replay is being wound on, and so stands still. When it has
    /// come to where it was wanted, it goes on from there.
    pub(crate) fn winding(&mut self) -> bool {
        let Some(w) = &mut self.watching else {
            return false;
        };
        let Some(winding) = &mut w.winding else {
            return false;
        };
        let Some(done) = winding.rebuild.poll() else {
            return true;
        };
        w.winding = None;
        match done {
            Ok((world, past)) => self.jump_to(world, past),
            Err(why) => self.refuse(format!("The replay can't be wound on to there: {why}.")),
        }
        false
    }

    /// Go on with the match on screen from `world`, a later tick of it, with
    /// `past` what was seen of it on the way there.
    fn jump_to(&mut self, world: World, past: Past) {
        self.thread.reset();
        self.world = world;
        self.sim_clock = Duration::ZERO;
        self.prev_positions.fill(None);
        self.fresh_puppets();
        self.siege.clear();
        self.spells.clear();
        self.husks.clear();
        self.arrows = field::Arrows::new(field::MAX_STUCK);
        self.aftermath.clear();
        self.tracks.reset();
        self.known.reset();
        self.last_seen.reset();
        self.take_in(past);
        // A countdown leapt over is not one running out.
        self.hud.news.countdown(&[]);
    }

    /// Know what was seen of the match up to the tick its world is at.
    pub(crate) fn take_in(&mut self, past: Past) {
        self.units.stats.clone_from_slice(self.world.units());
        self.chronicle = past.chronicle;
        self.fog = past.fog;
        self.hud.map.forget_land();
        self.camp_memory = past.camps;
        self.hamlet_memory = past.hamlets;
        (self.hired_names).extend(past.hired.into_iter().filter_map(|(h, unit)| {
            let name = self.units.names.get(usize::from(unit))?;
            Some((h, name.trim_start_matches("The ").to_string()))
        }));
        for (tile, burnt) in cleared(&past.cleared) {
            self.scars.stumps_left(self.scenery.standing(tile), burnt);
            self.scenery.fell(std::iter::once(tile));
        }
        self.scars.felled(&past.cleared, self.heightmap.tiles);
        let secs = past.ticks as f32 / TICKS_PER_SECOND as f32;
        (self.scars).take_wear(past.wear, self.heightmap.tiles, secs);
        // The titles and thrones won on the way there are no news.
        self.titles.clear();
        self.cinema.reset();
        self.was_deploying = self.world.deploying();
    }
}
