//! What a tick leaves behind it: marks on the ground, and the news and
//! sounds that go with them.

use gc_match::battle::party_name;
use gc_sim::MoraleState;
use gc_sim::events::Event;
use gc_sim::structures::TowerShot;
use gc_ui::alerts::AlertKind;
use gc_ui::news::News;
use glam::Vec2;

use crate::aftermath::Colours;
use crate::convert::{from_fx_vec, season_news};
use crate::missiles::Missile;
use crate::{
    DEBRIS_NEWS_SECONDS, JAM_NEWS_SECONDS, Running, THUNDER_REACH, aftermath, attacker_of,
    band_word, buildings, cinema, color_of, director, lying_bodies, quiet_since, siege, siege_ui,
};

/// A dam's line, at the dam.
fn dam_news(at: (i32, i32), line: String) -> News {
    let at = buildings::centre_of(at, 1, 1);
    News::new(AlertKind::Dam, line).at(at)
}

impl Running {
    /// What `shooter` throws, by its faction and what it is.
    /// (Arrows all, in the old look.)
    fn missile_of(&self, shooter: gc_sim::events::Shooter, kind: TowerShot) -> Missile {
        if !self.spells.on() {
            return Missile::Arrow;
        }
        if let Some(h) = shooter.tower() {
            let of = (self.world.structures())
                .and_then(|s| s.get(h))
                .and_then(|s| self.buildings.faction(s.building));
            return of.map_or(Missile::Arrow, |f| Missile::of_tower(f, kind));
        }
        (shooter.regiment())
            .and_then(|h| self.world.regiments.get(h))
            .map_or(Missile::Arrow, |r| self.units.missile(usize::from(r.unit)))
    }

    /// Put the marks of the tick just played on the field, as the
    /// simulation told it (so a viewer who skipped ticks, catching up or
    /// seeking, leaves none for them): the arrows of a volley that came down
    /// stay in the ground, and in the soldiers it killed; a regiment wiped
    /// out leaves its last soldiers where they stood.
    pub(crate) fn leave_marks(&mut self) {
        let mut wall_lines = self.wall_alerts();
        // Breaches and gates down in a Siege.
        let mut works_lines: Vec<News> = Vec::new();
        // (A mine's own news tells of the wall it brings down.)
        for e in self.world.events() {
            if let Event::MineSprung { at, fell: 1.., .. } = *e {
                (self.breaches).admit(false, self.world.tick_count(), from_fx_vec(at));
            }
        }
        let terrain = self.world.terrain();
        let in_wood = |p| terrain.cover(p) == gc_sim::Cover::Wood;
        let heightmap = &self.heightmap;
        // Arrows that come down in the water are lost (or on its ice, which
        // goes at the thaw from under them), and so are those that
        // land on a building (the picture has no roof or wall to stick them
        // in, and a shaft showing through a wall would look wrong).
        // Only buildings the viewer is shown, so arrows don't trace hidden
        // ones.
        let known = &self.known;
        let standing = standing!(self);
        let dry = |p: Vec2| {
            let ground = heightmap.height_at(p.x, p.y);
            (ground >= heightmap.water_at(p.x, p.y) && !known.covers(p)).then(|| standing.height(p))
        };
        // What happened while catching up online is old news.
        let old_news = self.online.is_some() && self.menu.net().catching_up();
        // Where each volley came from, as the arrows in the air are drawn, so
        // they come down where they were seen to. One pass over the volleys
        // in a tick that loosed any.
        if self
            .world
            .events()
            .iter()
            .any(|e| matches!(e, Event::Loosed { .. }))
        {
            for v in self.world.volleys() {
                let new = self.arrows.told(v.id).is_none();
                if !new {
                    continue;
                }
                let missile = self.missile_of(v.shooter, v.kind);
                self.arrows.loosed(v.id, v.from, v.shots, missile);
                let at = from_fx_vec(v.from);
                if self.spells.on() && !old_news && (self.reveal_all || self.fog.sees_at(at)) {
                    let dir = (from_fx_vec(v.aim) - at).normalize_or(glam::Vec2::X);
                    let up = self.heightmap.drawn_height(at.x, at.y) + crate::ARROW_HEIGHT;
                    let from = glam::Vec3::new(at.x, up, at.y);
                    missile.launch(self.effects.recipes(), from, dir);
                }
            }
        }
        // Buildings whose blows this tick were shown.
        let mut shown = Vec::new();
        // Soldiers who gave themselves up this tick: taken by the viewer's
        // side, and the viewer's own (see `gc_sim::prisoners`).
        let (mut took, mut lost_men) = (0u32, 0u32);
        let mut executed: Option<String> = None;
        // Why a hero of ours could not cast, and word of our town's ring.
        let mut refused = None;
        let mut town = None;
        // What the dams did this tick, told once each, and where.
        let mut dam_lines: Vec<News> = Vec::new();
        let mut weather = Vec::new();
        let mut casts = Vec::new();
        let (focus, distance) = self.view_focus();
        for e in self.world.events() {
            // Dam news marks the dam on the map.
            let side = self.sandbox.side;
            let dam_at = match *e {
                Event::Spillway { at, .. } | Event::DamBurst { at, .. } => Some(at),
                Event::DamFull { player, at } | Event::DamStrained { player, at }
                    if player == side =>
                {
                    Some(at)
                }
                _ => None,
            };
            if let Some(at) = dam_at
                && !old_news
            {
                let tick = self.world.tick_count();
                let at = buildings::centre_of(at, 1, 1);
                self.hud.note(gc_ui::alerts::AlertKind::Dam, at, tick);
            }
            match *e {
                Event::Landed {
                    volley,
                    target,
                    at,
                    lost,
                    kind,
                } => {
                    let told = (self.arrows.told(volley)).filter(|_| self.spells.on() && !old_news);
                    if let Some(flight) = self.arrows.landed(volley, at, kind, in_wood, dry) {
                        self.puppets.shot_down(target, flight.dir, lost);
                        if self.reveal_all || self.world.sees(self.sandbox.side, target) {
                            let p = from_fx_vec(at);
                            let spot = glam::Vec3::new(p.x, standing.height(p), p.y);
                            let (missile, shots) = told.unwrap_or_default();
                            if !matches!(
                                missile,
                                Missile::Arrow | Missile::Bolt | Missile::Harpoon
                            ) {
                                let n = if missile.is_light() {
                                    crate::field::ARROWS_PER_VOLLEY.min(usize::from(shots))
                                } else {
                                    missile.drawn(shots)
                                };
                                // Several share what one would do.
                                let size = if missile.is_light() {
                                    1.0
                                } else {
                                    1.0 / (n as f32).powf(0.35)
                                };
                                for k in 0..n {
                                    let p = if n == 1 { p } else { flight.at(k, 1.0) };
                                    let y = standing.height(p);
                                    let fx = self.effects.recipes();
                                    missile.burst(fx, glam::Vec3::new(p.x, y, p.y), false, size);
                                }
                                continue;
                            }
                            match kind {
                                TowerShot::Arrows => self.effects.arrows_landed(spot, lost.max(2)),
                                TowerShot::Bolt => self.effects.bolt_landed(spot),
                                TowerShot::Blast => self.effects.blast_landed(spot),
                            }
                        }
                    }
                }
                Event::Losses { regiment, lost }
                    if self.director.is_on() && self.world.regiments.get(regiment).is_some() =>
                {
                    let seen = self.reveal_all || self.world.sees(self.sandbox.side, regiment);
                    if let (true, Some(r)) = (seen, self.world.regiments.get(regiment)) {
                        self.director.note(
                            from_fx_vec(r.position),
                            f32::from(lost) * director::PER_LOSS,
                        );
                    }
                }
                Event::Morale {
                    regiment,
                    to: MoraleState::Routing,
                    ..
                } if self.director.is_on() => {
                    let seen = self.reveal_all || self.world.sees(self.sandbox.side, regiment);
                    if let (true, Some(r)) = (seen, self.world.regiments.get(regiment)) {
                        self.director.note(from_fx_vec(r.position), director::ROUT);
                    }
                }
                Event::Losses { regiment, .. } if self.world.regiments.get(regiment).is_none() => {
                    let owner = self.puppets.wiped(regiment);
                    // A viewer catching up on a match plays all of its
                    // fights at once; they are not new.
                    if let (Some(owner), Some((_, at, facing)), false) = (
                        owner,
                        self.prev_positions[regiment.index as usize].filter(|p| p.0 == regiment),
                        self.online.is_some() && self.menu.net().catching_up(),
                    ) {
                        let dead = (self.puppets.corpses())
                            .filter(|c| !c.yielded && c.pos.distance(at) <= aftermath::DEAD_RADIUS)
                            .count();
                        let tint = color_of(&self.parties, owner);
                        // The nearest foe by takes the standard.
                        let world = &self.world;
                        let victor = (world.regiments.iter())
                            .filter(|f| world.hostile(f.owner, owner) && !world.is_worker(f.handle))
                            .map(|f| (f.handle, from_fx_vec(f.position).distance(at)))
                            .filter(|&(_, d)| d <= aftermath::TAKE_RADIUS)
                            .min_by(|a, b| a.1.total_cmp(&b.1))
                            .map(|(h, _)| h);
                        let counts = world.events().iter().any(|e| {
                            matches!(*e, Event::StandardFell { regiment: r, .. } if r == regiment)
                        });
                        let colours = match victor {
                            _ if counts => Colours::Count,
                            Some(victor) => Colours::Taken(victor),
                            None => Colours::Torn,
                        };
                        (self.aftermath).wiped(regiment, at, facing, tint, dead, colours);
                        let faction = self.faction_of(owner);
                        self.aftermath.raised_by(at, faction);
                        // The crows that come stand on the bodies.
                        (self.aftermath).bodies(regiment, at, lying_bodies(&self.puppets));
                    }
                }
                Event::Contact { regiment, foe } => {
                    let seen = self.reveal_all || self.world.sees(self.sandbox.side, regiment);
                    if let (true, Some(r), Some(f)) = (
                        seen,
                        self.world.regiments.get(regiment),
                        self.world.regiments.get(foe),
                    ) && r.charge > 0
                        // Two regiments charging each other both report it:
                        // one burst.
                        && !(f.charge > 0 && foe.index < regiment.index)
                    {
                        let p = from_fx_vec(r.position).lerp(from_fx_vec(f.position), 0.5);
                        let at = glam::Vec3::new(p.x, standing.height(p), p.y);
                        self.effects.charge_hit(at);
                        self.cinema.blow(p, focus, distance, cinema::CHARGE_HIT);
                        self.director.note(p, director::CHARGE_HIT);
                    }
                }
                Event::Ambush(a) => {
                    // Your own regiments are always seen by you.
                    let seen = self.reveal_all || self.world.sees(self.sandbox.side, a.victim);
                    if let (true, Some(r)) = (seen, self.world.regiments.get(a.victim)) {
                        let at = from_fx_vec(r.position);
                        self.cinema.blow(at, focus, distance, cinema::AMBUSH);
                        self.director.note(at, director::AMBUSH);
                    }
                }
                Event::Struck { structure, by } => {
                    let side = self.sandbox.side;
                    let seen = self.reveal_all || self.world.sees(side, by);
                    // A blow under fog on a building not your side's is
                    // neither seen nor heard.
                    let friendly = (self.siege.look(structure))
                        .is_some_and(|l| !self.world.hostile(side, l.owner));
                    let hm = &self.heightmap;
                    let ground = |p: Vec2| hm.drawn_height(p.x, p.y);
                    let a = attacker_of(&self.world, &self.units, by, seen, ground);
                    if let Some(a) = a.filter(|_| seen || friendly) {
                        self.siege.struck(structure, a);
                        shown.push(structure);
                    }
                }
                // A wall's twist is shown where the regiment it answered is
                // seen, or for a wall of your side's.
                Event::Twist {
                    structure,
                    twist,
                    on,
                } => {
                    let side = self.sandbox.side;
                    let friendly = (self.siege.look(structure))
                        .is_some_and(|l| !self.world.hostile(side, l.owner));
                    let on = on.and_then(|h| self.world.regiments.get(h));
                    let seen = on.as_ref().is_some_and(|r| self.world.sees(side, r.handle));
                    if seen || friendly || self.reveal_all {
                        let front = on.map(|r| from_fx_vec(r.position));
                        self.siege.twisted(structure, twist, front);
                    }
                }
                // Nor is its fall, unless the blow that felled it was.
                Event::Fallen { structure } => {
                    let side = self.sandbox.side;
                    let look = self.siege.look(structure);
                    // One that fell out of sight stays as it was last seen
                    // till the viewer finds out.
                    if !self.reveal_all && self.unaware_of(structure) {
                        continue;
                    }
                    let friendly = look.is_some_and(|l| !self.world.hostile(side, l.owner));
                    if self.reveal_all || friendly || shown.contains(&structure) {
                        // A defender's wall or gate felled in a Siege: a
                        // breach or a gate down, told once for a run of them.
                        let mut works = None;
                        if let Some(l) = look {
                            self.cinema
                                .blow(l.centre(), focus, distance, cinema::BUILDING_FELL);
                            self.director.note(l.centre(), director::BUILDING_FELL);
                            // (The ground's marks are the match's, not the war
                            // scroll's stage's.)
                            if !self.on_stage() {
                                self.scars.scorch(l.min, l.max, 1.0);
                            }
                            let gate = l.part == crate::ambient::town::Part::Gate;
                            let wall = l.role == gc_sim::structures::Role::Wall;
                            if (gate || wall)
                                && !old_news
                                && let Some(view) = self.world.siege_view()
                                && view.defends(l.owner)
                            {
                                works = Some((gate, l.centre(), view.attacks(side)));
                            }
                        }
                        if let Some((gate, at, attacker)) = works
                            && self.breaches.admit(gate, self.world.tick_count(), at)
                        {
                            let line = if gate {
                                siege_ui::gate_news(attacker)
                            } else {
                                siege_ui::breach_news(attacker)
                            };
                            works_lines
                                .push(News::new(AlertKind::Siege, line).at(at.to_array()));
                            let sound = if gate {
                                siege::Sound::GateDown
                            } else {
                                siege::Sound::Breach
                            };
                            self.siege.cue(sound, at);
                        }
                        self.siege.fallen(structure);
                    } else {
                        self.siege.forget(structure);
                    }
                }
                // A sprung trap bursts for its own side, and for anyone who
                // sees the regiment that sprang it.
                Event::Sprung(sprung) => {
                    let side = self.sandbox.side;
                    if self.reveal_all
                        || !self.world.hostile(side, sprung.owner)
                        || self.world.sees(side, sprung.on)
                    {
                        let at = buildings::centre_of(sprung.tile, 1, 1);
                        let y = self.heightmap.drawn_height(at.x, at.y);
                        let color = color_of(&self.parties, sprung.owner);
                        self.siege
                            .sprung(sprung.structure, at, y, sprung.trap, color);
                    } else if !self.unaware_of(sprung.structure) {
                        self.siege.forget(sprung.structure);
                    }
                }
                Event::Flooded { closed } => weather.push(if closed {
                    "The rivers are in flood: the fords can't be crossed"
                } else {
                    "The rivers have gone down: the fords are open again"
                }),
                Event::Season { season } => weather.push(season_news(season)),
                Event::Ice { thick } => weather.push(if thick {
                    "The rivers have frozen hard: foot can cross anywhere, heavy troops break the ice"
                } else {
                    "The river ice is breaking up"
                }),
                // Told of where the viewer sees it, and not over and over.
                Event::IceBroke { at } => {
                    let now = self.world.tick_count();
                    if (self.reveal_all || self.fog.sees_tile(at))
                        && quiet_since(&mut self.ice_told, now, JAM_NEWS_SECONDS)
                    {
                        weather.push("The ice broke under heavy troops");
                    }
                }
                // A hero's ability goes off with a burst where it was aimed,
                // when that is seen.
                Event::Cast { hero, slot, at } if self.spells.on() => {
                    if !old_news {
                        casts.push((hero, slot, from_fx_vec(at)));
                    }
                }
                Event::Cast { at, .. } => {
                    let p = from_fx_vec(at);
                    if self.reveal_all || self.fog.sees_tile((p.x as i32, p.y as i32)) {
                        let at = glam::Vec3::new(p.x, standing.height(p), p.y);
                        self.effects.cast(at);
                    }
                }
                Event::Surrendered {
                    regiment,
                    owner,
                    captor,
                    soldiers,
                    at,
                    ..
                } => {
                    let side = self.sandbox.side;
                    if captor == side {
                        took += u32::from(soldiers);
                    } else if owner == side {
                        lost_men += u32::from(soldiers);
                    }
                    // The men kneel and fade where they gave up.
                    let seen = self.reveal_all
                        || owner == side
                        || {
                            let p = from_fx_vec(at);
                            self.fog.sees_tile((p.x.floor() as i32, p.y.floor() as i32))
                        };
                    self.puppets.surrendered(regiment, seen);
                }
                Event::Executed {
                    captor,
                    owners,
                    soldiers,
                    ..
                } => {
                    let side = self.sandbox.side;
                    if captor == side {
                        executed = Some(format!(
                            "{soldiers} prisoners put to death: their side will give no quarter now"
                        ));
                    } else if owners & gc_sim::events::owner_bit(side) != 0 {
                        executed = Some(format!(
                            "{} put {soldiers} prisoners to death: ours will never give themselves up to them",
                            party_name(&self.parties, captor)
                        ));
                    }
                }
                // A hero of ours walked to cast and found it couldn't.
                Event::CastRefused { hero, why, .. }
                    if self.world.regiments.owner(hero) == Some(self.sandbox.side) =>
                {
                    refused = Some(buildings::why(why));
                }
                // Only a side's own town is told of.
                Event::Town { player, walled } if player == self.sandbox.side => {
                    let (kind, line) = if walled {
                        (
                            AlertKind::Built,
                            "Your walls close round your hall: a Walled Town. Buildings inside take a quarter less from regiments, and your troops inside stand firmer and mend",
                        )
                    } else {
                        (
                            AlertKind::Attack,
                            "Your town's ring is breached: the Walled Town is lost until it is closed again",
                        )
                    };
                    town = Some(News::new(kind, line));
                }
                Event::FlashFlood { stage } => weather.push(match stage {
                    gc_sim::rivers::Stage::Coming => {
                        "A flash flood is coming down the river: get off the fords"
                    }
                    gc_sim::rivers::Stage::Here => {
                        "The river is over its fords: they can't be crossed"
                    }
                    gc_sim::rivers::Stage::Gone => {
                        "The river has fallen: the fords are open again"
                    }
                }),
                Event::GreatFlood { band } => weather.push(match band {
                    gc_sim::rivers::Band::Catastrophic => {
                        "A great storm has broken over the hills: a catastrophic flood is coming down the river. Get off the river and its banks"
                    }
                    _ => "A storm in the hills: a major flood is coming down the river. Keep off the fords and the low banks",
                }),
                Event::Spillway { band, at, .. } => {
                    let lead = band.lead_seconds().max(gc_sim::rivers::WARNING_SECONDS);
                    dam_lines.push(dam_news(at, format!(
                        "A spillway opens: a {} flood comes down in about {lead} s",
                        band_word(band)
                    )));
                }
                Event::DamBurst { band, at, .. } => {
                    let line = match band {
                        Some(band) => format!(
                            "A dam has burst: a {} flood is coming down now!",
                            band_word(band)
                        ),
                        None => "A dam has broken, but its reservoir was low".into(),
                    };
                    dam_lines.push(dam_news(at, line));
                }
                Event::DamFull { player, at } if player == self.sandbox.side => {
                    dam_lines.push(dam_news(at, "Your dam's reservoir is full".into()));
                }
                Event::DamStrained { player, at } if player == self.sandbox.side => {
                    let line =
                        "Your full dam is straining at a weak tile: mend it or open the spillway";
                    dam_lines.push(dam_news(at, line.into()));
                }
                Event::SweptAway { regiments } => weather.push(if regiments == 1 {
                    "The flash flood swept a regiment out of the ford: some drowned, the rest washed up downstream"
                } else {
                    "The flash flood swept regiments out of the fords: some drowned, the rest washed up downstream"
                }),
                Event::DebrisStruck { owners } => {
                    let ours = owners & gc_sim::events::owner_bit(self.sandbox.side) != 0;
                    let now = self.world.tick_count();
                    if ours && quiet_since(&mut self.debris_told, now, DEBRIS_NEWS_SECONDS) {
                        weather.push(
                            "Logs coming down the river struck our troops in the water: they are hurt and in disorder",
                        );
                    }
                }
                Event::BridgeJammed { owners } => {
                    let ours = owners & gc_sim::events::owner_bit(self.sandbox.side) != 0;
                    let now = self.world.tick_count();
                    if ours && quiet_since(&mut self.jam_told, now, JAM_NEWS_SECONDS) {
                        weather.push(
                            "Debris has jammed against one of our bridges: send workers to Clear it before the river rises",
                        );
                    }
                }
                Event::Shallows { open } => weather.push(if open {
                    "Low water: the shallows at the rivers' edges can be waded"
                } else {
                    "The water is back up: the summer fords are deep again"
                }),
                // A storm's bolt flashes the sky and thunders as far as it
                // is heard, and is drawn where it struck if that is seen.
                Event::Lightning { x, y, caught } => {
                    if caught {
                        self.sky_news.struck(x, y, self.world.tick_count());
                    }
                    let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let far = at.distance(focus) / THUNDER_REACH;
                    if far < 1.0 && !old_news {
                        self.atmosphere.strike(far);
                        if (self.reveal_all || self.fog.sees_tile((x, y)))
                            && !self.menu.settings().clarity
                            && self.viewer.is_none()
                        {
                            let ground = standing.height(at);
                            self.effects
                                .strike_at(glam::Vec3::new(at.x, ground, at.y), distance);
                        }
                    }
                }
                _ => {}
            }
        }
        // The river watch looks once a second.
        let mut watched = None;
        if self
            .world
            .tick_count()
            .is_multiple_of(gc_sim::TICKS_PER_SECOND)
        {
            let (fog, reveal) = (&self.fog, self.reveal_all);
            // A dry summer's low water is told map-wide, on its own.
            let dry = self.world.terrain().low() > 0;
            watched = (self.river_watch).look(self.world.flood().rivers(), dry, |t| {
                reveal || fog.sees_tile(t)
            });
        }
        if let Some(w) = &watched {
            weather.push(w.as_str());
        }
        let taken = |n| format!("{n} prisoner{} taken", if n == 1 { "" } else { "s" });
        let prisoners = match (took, lost_men) {
            (0, 0) => None,
            (n, 0) => Some(taken(n)),
            (0, n) => Some(format!("{n} of your soldiers surrendered")),
            (n, m) => Some(format!("{}, and {m} of yours surrendered", taken(n))),
        };
        // Kept up while catching up online, but what happened then is old
        // news.
        let mut sky = Vec::new();
        self.weather_and_fire_news(&mut sky);
        // A camp cleared, and an item the viewer's hero took.
        let camp_news = self.camp_news();
        let mut news: Vec<News> = Vec::new();
        if !old_news {
            news.extend((weather.into_iter()).map(|w| News::new(AlertKind::Weather, w)));
            news.extend(town);
            news.append(&mut wall_lines);
            news.append(&mut works_lines);
            news.extend(prisoners.map(|p| News::new(AlertKind::Rout, p)));
            news.extend(executed.map(|e| News::new(AlertKind::Player, e)));
            news.append(&mut dam_lines);
            news.extend(sky.into_iter().map(|w| News::new(AlertKind::Weather, w)));
            news.extend(camp_news);
            // Hamlets met, turning on the viewer, sacked or raising a guard.
            news.extend(self.hamlet_news());
            // Frontier sites found, taken, rescued, robbed or left.
            news.extend(self.site_news());
            // What the hamlets ask of the viewer.
            news.extend(self.plea_news());
            // Titan Events: a Tremor's beacon, a Bloodseep opening, a Bloom,
            // the Heart's beat, Shrines taken or lost.
            news.extend(self.titan_news());
            // Fallen standards: lost, taken, home or hung.
            news.extend(self.standard_news());
            // A Siege's holdings changing hands.
            news.extend(self.siege_news());
            news.extend(self.council_news());
            // Mercenary companies hired, unpaid, gone or turned.
            news.extend(self.company_news());
        }
        self.siege_title_events(old_news);
        // Old news is not refused again either.
        if let (Some(why), false) = (refused, old_news) {
            self.refuse(why.to_string());
        }
        for n in news {
            self.post(n);
        }
        if !old_news {
            self.council_lands();
        }
        for b in self.world.blows() {
            self.puppets.struck(b);
        }
        self.person_blows();
        if !old_news {
            self.tell_spells(casts);
        }
    }
}
