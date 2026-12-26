//! What the weather does to the land: fires, floods and flash floods, fords
//! shut, men swept away, and rivers frozen.

use alloc::vec::Vec;

use gc_fixed::{Fx, FxVec2};

use crate::nav::{LivingBatch, Load};
use crate::{
    Burn, Order, RegimentHandle, TICKS_PER_SECOND, WeatherKind, World, bridges, fire, flood,
    morale, rivers, sky,
};

impl World {
    /// Whether the ground is dry enough for woods to catch (see
    /// [`crate::Command::Burn`]).
    pub fn weather_lets_fire(&self) -> bool {
        self.sky.wet() < fire::DAMP_WET
    }

    /// Whether `regiment` touches burning woods (see [`fire`]): it burns,
    /// and is never hidden.
    pub fn in_fire(&self, regiment: RegimentHandle) -> bool {
        self.regiments
            .resolve(regiment)
            .is_some_and(|i| self.vision.in_fire(i))
    }

    /// The tiles burning now, by row then column (see [`fire`]).
    pub fn fires(&self) -> &[Burn] {
        self.fires.burning()
    }

    /// One tick of the fires, a storm's lightning first (before the fallen are taken off the field,
    /// so those the fire kills fall with the rest): the tiles that burn out
    /// go through the ground change as burnt.
    pub(super) fn burn(&mut self) {
        let strike =
            (self.fires).lightning(self.tick, &self.terrain, self.sky.weather(), self.sky.wet());
        if let Some((x, y, caught)) = strike
            && !self.scratch
        {
            self.events.lightning(x, y, caught);
        }
        self.fires.update(
            self.tick,
            &self.terrain,
            self.sky.weather(),
            self.sky.wet(),
            self.sky
                .season(self.tick)
                .map_or(100, |s| s.season.fire_percent()),
            &mut self.regiments,
            &self.units,
        );
        if !self.scratch {
            for &(x, y) in &self.fires.kindled {
                self.events.kindled(x, y);
            }
        }
        self.fires.kindled.clear();
        if !self.fires.burnt.is_empty() {
            let burnt = core::mem::take(&mut self.fires.burnt);
            // Woods burnt out on a bank may topple into the river.
            for &(x, y) in &burnt {
                (self.flood.rivers).topple(&self.terrain, x, y, self.tick);
            }
            self.change_ground(burnt.iter().map(|&(x, y)| (x, y, true)));
            // Put back, so the list keeps its room.
            self.fires.burnt = burnt;
            self.fires.burnt.clear();
        }
    }

    /// One second of the rivers (see [`flood`]): the water rises or goes
    /// down with the ground's wetness, and the fords shut or open with it;
    /// and the rivers' own water (see [`rivers`]) takes the rain and runs
    /// on down them. Returns any summer-ford exposure change for
    /// [`World::flash`] to apply in one batched nav update.
    pub(super) fn rivers(&mut self) -> Option<bool> {
        let at = self.sky.season(self.tick);
        let weather = self.sky.weather();
        let (snow, rain) = match weather.kind {
            WeatherKind::Snow => (weather.strength, 0),
            WeatherKind::Rain => (0, weather.strength),
            _ => (0, 0),
        };
        let wet = self.sky.wet();
        let turn = (self.flood).second(&mut self.terrain, wet, at, snow, rain, !self.scratch);
        // The walkable grid follows in `World::flash`, once the rivers'
        // own fords are weighed.
        self.flood_fords = turn.fords;
        if let Some(open) = turn.shallows {
            self.events.shallows(open);
        }
        turn.shallows
    }

    /// One tick of the rivers' fronts and fords (see [`rivers`]): a storm
    /// among the spells begun since `begun` may set a flash flood off,
    /// fronts run on down their rivers, and fords shut and open with the
    /// water over them; then the walkable grid is brought to it in one
    /// batched pass together with any `exposed` shallows or `frozen` ford
    /// transition from this tick. Every ford is shut while a rain flood is
    /// up; as it goes, the fords the rivers hold stay shut. A rehearsal
    /// sets no front off, but a running one runs on in it, and it never
    /// changes the walkable grid it shares for floods.
    pub(super) fn flash(&mut self, begun: usize, exposed: Option<bool>, frozen: Option<bool>) {
        let flood = self.flood_fords.take();
        let mut river = None;
        if self.flood.rivers.any() {
            river = self.run_rivers(begun);
        }
        let exposed_runs: Vec<[i32; 4]>;
        let exposed_batch = match exposed {
            Some(open) => {
                let mut tiles: Vec<_> = self
                    .flood
                    .shallows()
                    .filter(|&(x, y)| open || !self.flood.passable_deep(x, y))
                    .map(|(x, y)| (y, x))
                    .collect();
                if tiles.is_empty() {
                    None
                } else {
                    tiles.sort_unstable();
                    exposed_runs = flood::runs_of(&tiles);
                    Some((&exposed_runs[..], open))
                }
            }
            None => None,
        };
        let mut batch = LivingBatch {
            exposed: exposed_batch,
            frozen,
            ..Default::default()
        };
        if self.scratch {
            if !batch.is_empty() {
                self.nav.apply_living_batch(&batch, &self.regiments);
            }
            return;
        }
        let mut map_flood_on = false;
        let mut map_flood_off = false;
        let mut open: Vec<[i32; 4]> = Vec::new();
        let mut river_shut: Vec<[i32; 4]> = Vec::new();
        let mut river_open: Vec<[i32; 4]> = Vec::new();
        match flood {
            Some(true) => {
                map_flood_on = true;
                self.events.flooded(true);
            }
            Some(false) => {
                let rivers = &self.flood.rivers;
                if rivers.shut() {
                    let fords: Vec<_> = (self.flood.fords())
                        .filter(|&(x, y)| !rivers.shuts(x, y))
                        .map(|(x, y)| (y, x))
                        .collect();
                    open = flood::runs_of(&fords);
                } else {
                    map_flood_off = true;
                }
                self.events.flooded(false);
                if self.flood.rivers.shut() {
                    self.events.flash(rivers::Stage::Here);
                }
            }
            None if !self.flood.closed() => {
                self.flood.rivers.extend_changed_runs(true, &mut river_shut);
                self.flood
                    .rivers
                    .extend_changed_runs(false, &mut river_open);
                if let Some(stage) = river {
                    self.events.flash(stage);
                }
            }
            None => {}
        }
        self.bare_beds();
        self.fill_moats();
        for high in [true, false] {
            let runs = self.flood.rivers.changed_high_runs(high);
            (self.nav).set_barred_all(Load::Engine, runs, high, &self.regiments);
        }
        // The floodplain shuts and opens whatever the map-wide flood does.
        self.flood
            .rivers
            .extend_changed_plain_runs(true, &mut river_shut);
        self.flood
            .rivers
            .extend_changed_plain_runs(false, &mut river_open);
        if map_flood_on {
            batch.flooded_on[0] = self.flood.runs();
        }
        if map_flood_off {
            batch.flooded_off[0] = self.flood.runs();
        } else if !open.is_empty() {
            batch.flooded_off[0] = &open;
        }
        batch.flooded_on[1] = &river_shut;
        batch.flooded_off[1] = &river_open;
        if !batch.is_empty() {
            self.nav.apply_living_batch(&batch, &self.regiments);
        }
    }

    /// Bring the walkable grid to the deep river the dams' low water bared
    /// this tick, or went deep again over (see [`rivers::low`]).
    fn bare_beds(&mut self) {
        for open in [true, false] {
            let tiles = self.flood.rivers.changed_beds(open);
            self.expose(tiles, open);
        }
    }

    /// Open the deep water on `tiles`, as `(y, x)`, on the walkable grid,
    /// or shut it again but where something else still makes it passable
    /// (see [`flood::Flood::passable_deep`]).
    fn expose(&mut self, mut tiles: Vec<(i32, i32)>, open: bool) {
        if !open {
            tiles.retain(|&(y, x)| !self.flood.passable_deep(x, y));
        }
        if tiles.is_empty() {
            return;
        }
        tiles.sort_unstable();
        (self.nav).set_exposed_all(&flood::runs_of(&tiles), open, &self.regiments);
    }

    /// The rivers' part of [`World::flash`]: storms, fronts and fords, and
    /// the terrain's copy of the water. Returns whether the rivers first
    /// shut a ford or opened the last.
    fn run_rivers(&mut self, begun: usize) -> Option<rivers::Stage> {
        if !self.scratch {
            let season = self.sky.season(self.tick).map(|s| s.season);
            let (frozen, wet) = (self.terrain.frozen(), self.sky.wet());
            let (rise, snowpack) = (self.terrain.rise(), self.flood.snowpack());
            for spell in self.sky.spells_since(begun) {
                let band = (self.flood.rivers).storm(spell, season, frozen, wet, rise, snowpack);
                if let Some(band) = band.filter(|&b| b >= rivers::Band::Major) {
                    self.events.great_flood(band);
                }
            }
        }
        let second = self.tick.is_multiple_of(TICKS_PER_SECOND);
        if second {
            self.weigh_dams();
        }
        // (The dikes first: the turn tells what shut and opened by them.)
        if second && let Some(c) = &self.conquest {
            (self.flood.rivers).set_piers(c.structures.piers(), &self.terrain);
            (self.flood.rivers).set_dikes(&c.structures, &self.terrain);
        }
        let lift = self.water_lift();
        let turn = self.flood.rivers.tick(lift, second);
        let (coming, stage, water) = (turn.coming, turn.stage, turn.water);
        if water && let Some(copy) = self.terrain.rivers_mut() {
            self.flood.rivers.write_water(copy);
        }
        if second && !self.weather_lets_fire() {
            self.flood.rivers.douse_jams();
        }
        let snags = (self.flood.rivers).drift(&self.terrain, lift, self.tick, second);
        let jammed = self.flood.rivers.take_jammed();
        if jammed != 0 && !self.scratch {
            self.events.bridge_jammed(jammed);
        }
        if snags && let Some(copy) = self.terrain.rivers_mut() {
            self.flood.rivers.write_snags(copy);
        }
        if coming && !self.scratch {
            self.events.flash(rivers::Stage::Coming);
        }
        stage
    }

    /// One second of the summer fords gone deep again (with seasons), and
    /// the river beds a dam had bared: regiments still standing in their
    /// deep water (or a siege engine in a ford now too high for it) with
    /// nowhere else to go (no order, or a chase, and not fighting, as in a shut ford) are
    /// ordered to the nearest bank where their block fits.
    pub(super) fn wade_out(&mut self) {
        let rivers = &self.flood.rivers;
        let wet = (self.conquest.as_ref()).is_some_and(|c| c.structures.moated());
        // (A river bed may shut on a fight long over once its water is
        // back, so a map with beds is always looked over.)
        if self.season().is_none() && !rivers.has_beds() && !wet && !self.nav.bars_any() {
            return;
        }
        let mut stuck = core::mem::take(&mut self.stranded);
        stuck.clear();
        let r = &self.regiments;
        stuck.extend((0..r.alive.len()).filter(|&i| {
            let p = r.position[i];
            r.alive[i]
                && r.models[i] > 0
                && (r.target[i].is_none() || r.attack_target[i].is_some())
                && r.foe(i).is_none()
                && !self.terrain.on_deck(p)
                && self.nav.blocked(r.tread(i), p)
                && (self.flood.deep_again(p.x.floor_int(), p.y.floor_int())
                    || wet && self.moat_at(p)
                    || !self.nav.blocked(r.owner[i], p))
        }));
        self.send_to_bank(stuck);
    }

    /// One second of the regiments caught in shut fords (see
    /// [`flood::Flood::sweep`]): those with nowhere else to go are ordered
    /// to the nearest bank where their block fits.
    pub(super) fn sweep_fords(&mut self) {
        self.sweep_away();
        let mut stuck = core::mem::take(&mut self.stranded);
        self.flood
            .sweep(&mut self.regiments, &self.terrain, &mut stuck);
        self.send_to_bank(stuck);
    }

    /// One second of a flash flood (see [`rivers`]): a regiment in a ford
    /// the river has shut, or on the bed a dam had bared, with a front over it, is swept away. The front
    /// carries it down the river ([`rivers::CARRY_TILES`]);
    /// [`rivers::DROWN_PERCENT`] of it
    /// drowns, and the rest wash up on the nearest bank there, in
    /// disorder and shaken.
    /// A rehearsal leaves its troops in the fords: it shares a walkable
    /// grid it never shuts them on, so they could wash up in another.
    fn sweep_away(&mut self) {
        if self.scratch || !self.flood.rivers.running() {
            return;
        }
        let mut swept = 0u16;
        for i in 0..self.regiments.alive.len() {
            let r = &self.regiments;
            if !r.alive[i] || r.models[i] == 0 || r.on_wall[i] {
                continue;
            }
            let p = r.position[i];
            let (x, y) = (p.x.floor_int(), p.y.floor_int());
            if !self.flood.rivers.carries(x, y) || self.terrain.on_deck(p) {
                continue;
            }
            let (tread, h) = (r.tread(i), r.handle(i));
            let drown = u32::from(r.models[i]) * rivers::DROWN_PERCENT / 100;
            self.regiments.kill_last(i, drown as usize);
            swept = swept.saturating_add(1);
            // Out of any fight, and off any work.
            self.regiments.vanish_from_fight(i);
            self.leave_off(h);
            self.regiments.disorder(i);
            morale::shake(
                &mut self.regiments,
                i,
                rivers::SWEPT_AWAY_MORALE,
                morale::WHY_WATER,
            );
            let (cx, cy) = self.flood.rivers.carried(&self.terrain, x, y);
            let to = FxVec2::new(Fx::from_int(cx) + Fx::HALF, Fx::from_int(cy) + Fx::HALF);
            // Washed up there, or failing any bank near it, back by the ford.
            let World {
                nav,
                brigades,
                regiments: regs,
                units,
                ..
            } = self;
            let bank = bridges::wash_up(nav, brigades, regs, units, i, to);
            if !nav.walkable(tread, bank) {
                bridges::wash_up(nav, brigades, regs, units, i, p);
            }
        }
        // One event for them all, so the event list's room holds.
        if swept > 0 {
            self.events.swept_away(swept);
        }
    }

    /// The regiments `stuck` go to the nearest bank where their block
    /// fits, as a player's move order would, leaving off any work; the
    /// list is kept for its room.
    fn send_to_bank(&mut self, stuck: Vec<usize>) {
        for &i in &stuck {
            let (h, here) = (self.regiments.handle(i), self.regiments.position[i]);
            let berth = self.regiments.berth(&self.units, i);
            let bank = self.nav.settle(self.regiments.tread(i), here, berth);
            if bank == here {
                continue;
            }
            let order = Order {
                target: bank,
                facing: None,
                files: 0,
                pace: Fx::ZERO,
            };
            // It takes its march up again from the bank.
            let wait = self.brigades.let_go(&mut self.regiments, i);
            if self.regiments.order(h, order) {
                // Its march is now to the bank, and hunts nobody.
                self.regiments.on_hunt(i, None);
                self.regiments.set_wait(i, wait);
                self.leave_off(h);
            }
        }
        self.stranded = stuck;
    }

    /// The season's rules (see [`sky::Season`]), worked out from the tick
    /// each second: how fast Grub is gathered, and in a winter with no
    /// flood, the water frozen over (fire asks the sky itself). Tells of
    /// each new season after the first spring. Returns any frozen-ford
    /// transition for [`World::flash`] to apply in one batched nav update.
    pub(super) fn seasons(&mut self) -> Option<bool> {
        let at = self.sky.season(self.tick)?;
        let season = at.season;
        if at.into < TICKS_PER_SECOND
            && (at.year, season) != (0, sky::Season::Spring)
            && !self.scratch
        {
            self.events.season(season);
        }
        if let Some(c) = &mut self.conquest {
            c.economy.set_season(season.grub_percent());
        }
        let winter = season == sky::Season::Winter;
        let still = self.terrain.rise() == 0 && !self.flood.rivers.restless();
        let frozen = winter && still;
        let changed = (frozen != self.terrain.frozen()).then_some(frozen);
        self.terrain.set_frozen(frozen);
        self.freeze_rivers(winter, still);
        changed
    }

    /// One second of the deep rivers' ice (see [`crate::ice`]): it comes to bear
    /// troops or breaks up, holes freeze over, and heavy regiments on it go
    /// through. (A rehearsal leaves it as it found it: it shares the
    /// walkable grid.)
    fn freeze_rivers(&mut self, winter: bool, still: bool) {
        if self.scratch {
            return;
        }
        let snow = self.sky.weather().kind == WeatherKind::Snow;
        let ice = &mut self.flood.ice;
        let mut broken = Vec::new();
        if let Some(thick) = ice.second(winter, snow, still) {
            let tiles = ice.frozen().to_vec();
            let runs = flood::runs_of(&tiles);
            for load in [Load::Heavy, Load::Engine] {
                (self.nav).set_barred_all(load, &runs, thick, &self.regiments);
            }
            self.expose(tiles.clone(), thick);
            self.events.ice(thick);
            if !thick {
                broken = tiles;
            }
        } else if ice.thick() {
            let mut closed = Vec::new();
            ice.freeze_holes(&mut closed);
            self.expose(closed, true);
            broken = self.flood.ice.crack(&self.regiments, &self.terrain);
            if let Some(&(y, x)) = broken.first() {
                self.expose(broken.clone(), false);
                self.events.ice_broke((x, y));
            }
        }
        if !broken.is_empty() {
            // Those on it go in, and struggle out.
            let on = |x: i32, y: i32| broken.binary_search(&(y, x)).is_ok();
            let brigades = &mut self.brigades;
            bridges::drop_where(
                on,
                &self.nav,
                brigades,
                &mut self.regiments,
                &self.units,
                |p| p,
            );
        }
    }

    /// Where the year stands (`None` in a match with no seasons): the
    /// season, how far into it, and which year.
    pub fn season(&self) -> Option<sky::SeasonAt> {
        self.sky.season(self.tick)
    }

    /// The rivers' fords, and whether a flood has shut them (how far it
    /// has raised the water is [`crate::Terrain::rise`]).
    pub fn flood(&self) -> &flood::Flood {
        &self.flood
    }

    /// Where a raft tipped into river tile `(x, y)` would drift now: the
    /// first bridge pier within `most` tiles down the river, and how long
    /// it would take (see [`rivers::Rivers::drifts_to`]). Read only.
    pub fn raft_drift(&self, x: i32, y: i32, most: u16) -> Option<rivers::debris::piers::Drift> {
        let lift = self.water_lift();
        (self.flood.rivers).drifts_to(&self.terrain, x, y, lift, most)
    }

    /// Whether a raft tipped into river tile `(x, y)` would drift onto a
    /// tile `hits` picks within `most` tiles: the tiles and seconds to it
    /// (see [`rivers::Rivers::drifts_onto`]). Read only.
    pub fn raft_drifts_onto(
        &self,
        x: i32,
        y: i32,
        most: u16,
        hits: impl Fn(i32, i32) -> bool,
    ) -> Option<(u16, u32)> {
        let lift = self.water_lift();
        (self.flood.rivers).drifts_onto(&self.terrain, x, y, lift, most, hits)
    }

    /// The tile a Burn order to regiment `h` would set alight now: the
    /// nearest of the woods and grass its block touches and the unlit jams
    /// against bridges in its reach (as [`crate::Command::Burn`] picks). Read
    /// only; none for a regiment that isn't there.
    pub fn burn_target(&self, h: RegimentHandle) -> Option<(i32, i32)> {
        let i = self.regiments.resolve(h)?;
        (self.fires).tinder(
            &self.terrain,
            &self.regiments,
            &self.units,
            i,
            self.flood.rivers.unlit_jams(),
        )
    }

    /// How far the water stands above the land's lowest, for the
    /// debris' drift: the terrain's rise over its low.
    fn water_lift(&self) -> i32 {
        i32::from(self.terrain.rise()) - i32::from(self.terrain.low())
    }

    /// Whether regiment `h` is caught in a ford the flood has shut.
    pub fn swept(&self, h: RegimentHandle) -> bool {
        (self.regiments.resolve(h))
            .is_some_and(|i| self.flood.sweeps(self.regiments.position[i], &self.terrain))
    }
}
