//! Mopping up: searching for and hunting what is left of a beaten enemy.

use super::*;

/// Looking for an army it can't see ([`Captain::seek_army`]).
#[derive(Clone, Debug, Default)]
pub(super) struct Seeking {
    /// Since when no enemy standing has been in sight.
    since: Option<u32>,
    /// Where the army stood when it first had to look: the enemy's side of
    /// the map is across from it.
    home: Option<Vec2>,
    /// Where it is going, and the tick it gives that up.
    pub(super) goal: Option<(Vec2, u32)>,
    /// Places it has been to and found empty, since it last saw anyone.
    empty: Vec<Vec2>,
}

/// The army has looked at a place once its line is this near it, tiles.
const LOOKED_AT: f32 = 12.0;
/// Two places this near each other are one to look at, tiles.
const SAME_PLACE: f32 = 25.0;

impl Captain {
    /// Nobody left standing against us: hunters chase routers, everyone
    /// else stands in formation.
    pub(super) fn mop_up(
        &mut self,
        ctx: &mut Ctx,
        ours: &[&Seen],
        foes: &[&Seen],
        wants: &mut Vec<Want>,
    ) {
        if self.relayout && self.started {
            self.layout(ctx);
        }
        // Time spent here isn't time spent waiting for an enemy in sight.
        self.waiting_since = None;
        self.river_quiet_since = None;
        self.stop_bridgehead_clocks();
        let our_c = centroid(ours);
        let sweep = self.search_for(ctx, ours, our_c);
        let pace = if sweep.is_none() {
            self.seek_army(ctx, ours, our_c)
        } else {
            0.0
        };
        let mut sweepers: u16 = 0;
        for k in 0..self.members.len() {
            let m = self.members[k];
            let Some(r) = ctx.view.get(m.handle) else {
                continue;
            };
            // Ambushers stay hidden while nothing is in sight.
            if r.broken() || r.engaged || m.lost || m.role == Role::Ambusher {
                continue;
            }
            let mut m = m;
            // Fast troops chase; so does everyone at the easiest level.
            let hunts = m.class != Class::Ranged
                && (m.class == Class::Shock || ctx.knobs.slip_percent >= 30)
                && self.hunt(ctx, &mut m, r, our_c, foes, wants);
            if !hunts && self.started {
                m.target = None;
                let (to, facing) = match sweep {
                    // Abreast across the place, so whoever comes nearest
                    // the hiding place spots it: the first on it, then one
                    // gap right, one left, two right, ...
                    Some((spot, dir)) => {
                        let side = if sweepers % 2 == 1 { 1.0 } else { -1.0 };
                        let across = side * SWEEP * f32::from(sweepers.div_ceil(2));
                        sweepers += 1;
                        (place_at(ctx, spot, dir, Vec2::new(across, 0.0)), dir)
                    }
                    None => (self.place(ctx, m.slot), self.forward),
                };
                wants.push(slot_move(m.handle, to, facing, pace));
            }
            self.members[k] = m;
        }
    }

    /// With nothing standing in sight: an enemy it lost sight of may have
    /// rallied where it vanished (in a wood, as often as not), and the
    /// battle isn't over until it is found. Where to look, and which way
    /// to sweep, if there is anyone to look for. Only for what is left of
    /// a beaten army, or one it has gone to fetch: a whole army that steps
    /// into a wood is waiting there for it to walk in
    /// ([`Captain::seek_army`] goes after that one in the end).
    pub(super) fn search_for(
        &mut self,
        ctx: &mut Ctx,
        ours: &[&Seen],
        our_c: Vec2,
    ) -> Option<(Vec2, Vec2)> {
        let view = ctx.view;
        let unseen = || {
            view.last_seen()
                .filter(|f| f.morale != MoraleState::Shattered)
        };
        let mine = Force::of(view, ours.iter().copied()).soldiers;
        if !self.fetching && Force::of(view, unseen()).soldiers > mine * FINISH_SHARE {
            self.search = None;
            return None;
        }
        // Seen again since, or gone from the field: nothing to look for there.
        self.search
            .take_if(|&mut (h, at)| !unseen().any(|f| f.handle == h && f.pos == at));
        if let Some(looked) = self.search.take_if(|&mut (_, at)| {
            let there = place_at(ctx, at, self.forward, Vec2::ZERO);
            ours.iter().any(|r| r.pos.distance(there) < SEARCHED)
        }) {
            self.searched.push(looked);
        }
        if self.search.is_none() {
            let searched = &self.searched;
            self.search = unseen()
                .filter(|f| !searched.contains(&(f.handle, f.pos)))
                .min_by(|a, b| a.pos.distance(our_c).total_cmp(&b.pos.distance(our_c)))
                .map(|f| (f.handle, f.pos));
            if self.search.is_some() {
                ctx.journal.note(
                    view.tick,
                    "Looking for them where they were last seen".to_string(),
                );
            }
        }
        let (_, spot) = self.search?;
        Some((spot, (spot - our_c).normalize_or(self.forward)))
    }

    /// An army it can't see, behind a hill or in a wood, may be waiting for
    /// it as it waits for them, and two armies either side of a ridge would
    /// stand there for ever. After as long as its general has patience for
    /// (longer with an ambush laid), it marches in line to where they were
    /// last seen; having found nobody there, or never having seen them, to
    /// the far side of the map, its middle and its quarters in turn. The
    /// pace to march at (the slowest regiment's), 0 while it stands.
    fn seek_army(&mut self, ctx: &mut Ctx, ours: &[&Seen], our_c: Vec2) -> f32 {
        let (view, now) = (ctx.view, ctx.view.tick);
        let tiles = ctx.terrain.map_tiles() as f32;
        // Routers in sight are chased, and the line stands till they rally;
        // once on the march it keeps together and goes on.
        let routers = self.seeking.goal.is_none()
            && (view.regiments.iter()).any(|r| view.hostile(ctx.party, r.owner));
        if !self.roams || !view.enemy_stands || routers || tiles <= 0.0 {
            self.seeking.since = None;
            return 0.0;
        }
        let since = *self.seeking.since.get_or_insert(now);
        let home = *self.seeking.home.get_or_insert(our_c);
        let line = line_centre(&self.members, ours, our_c);
        let p = ctx.persona;
        let patience = (6.0 + 20.0 * p.patience() - 5.0 * p.aggression()).max(3.0)
            + if self.lying_in_wait() {
                ambush::WAIT_LONGER
            } else {
                0.0
            };
        if self.seeking.goal.is_none() && ((now - since) as f32) < patience * TICKS {
            return 0.0;
        }
        let pace = (ours.iter()).map(|r| view.pace(r)).fold(f32::MAX, f32::min);
        if let Some((at, until)) = self.seeking.goal {
            let there = place_at(ctx, at, self.forward, Vec2::ZERO);
            if line.distance(there) > LOOKED_AT && now < until {
                return pace;
            }
            self.seeking.empty.push(at);
        }
        let empty = &self.seeking.empty;
        let fresh = |at: Vec2| empty.iter().all(|e| e.distance(at) > SAME_PLACE);
        let unseen: Vec<&Seen> = view
            .last_seen()
            .filter(|f| !f.broken() && fresh(f.pos))
            .collect();
        let known = (!unseen.is_empty())
            .then(|| nearest_army(ctx.party, our_c, &unseen))
            .filter(|&at| fresh(at))
            // Their middle holds nobody: they stood apart.
            .or_else(|| {
                (unseen.iter().map(|f| f.pos))
                    .min_by(|a, b| a.distance(our_c).total_cmp(&b.distance(our_c)))
            });
        let share = |x: f32, y: f32| Vec2::new(x, y) * tiles;
        let places = [
            Vec2::splat(tiles) - home,
            share(0.5, 0.5),
            share(0.25, 0.25),
            share(0.75, 0.25),
            share(0.75, 0.75),
            share(0.25, 0.75),
        ];
        let goal = known.or_else(|| places.into_iter().find(|&at| fresh(at)));
        let Some(goal) = goal else {
            // All looked at, and nobody met: round again.
            self.seeking.empty.clear();
            self.seeking.goal = None;
            return pace;
        };
        let goal = ctx.terrain.clamp(goal, 8.0);
        // Twice as long as the straight way takes, and some more.
        let time = 2.0 * goal.distance(line) / pace.max(0.5) + 20.0;
        self.seeking.goal = Some((goal, now + (time * TICKS) as u32));
        self.leave_hiding();
        self.started = true;
        self.forward = (goal - line).normalize_or(self.forward);
        self.anchor = goal;
        self.leave_cover();
        self.layout(ctx);
        let what = if known.is_some() {
            "Nobody in sight: marching to where they were last seen"
        } else {
            "Nobody in sight: marching to find them"
        };
        ctx.journal.note(now, what.to_string());
        pace
    }

    /// The enemy is in sight: a line on its way to look for them halts where
    /// it is, and fights from there.
    pub(super) fn found_them(&mut self, ctx: &Ctx, ours: &[&Seen]) {
        let marching = self.seeking.goal.is_some();
        let home = self.seeking.home;
        self.seeking = Seeking {
            home,
            ..Seeking::default()
        };
        if marching {
            // Met anew: those it sees now are the first of them again.
            (self.met_at, self.most_seen) = (None, 0.0);
            let line = line_centre(&self.members, ours, centroid(ours));
            self.anchor = ctx.terrain.clamp(line, 4.0);
            self.posture = Posture::Hold;
            self.standoff_since = ctx.view.tick;
            self.leave_cover();
            self.relayout = true;
        }
    }

    /// Chase the nearest router within the leash. Returns whether it hunts.
    pub(super) fn hunt(
        &self,
        ctx: &Ctx,
        m: &mut Member,
        r: &Seen,
        our_c: Vec2,
        foes: &[&Seen],
        wants: &mut Vec<Want>,
    ) -> bool {
        let leash = ctx.knobs.hunt_leash;
        let quarry = foes
            .iter()
            // Routers can rally; shattered regiments are out for good.
            .filter(|f| f.morale == MoraleState::Routing)
            .filter(|f| f.pos.distance(our_c) <= leash)
            .min_by(|a, b| a.pos.distance(r.pos).total_cmp(&b.pos.distance(r.pos)));
        match quarry {
            Some(q) => {
                if m.role != Role::Hunter {
                    m.home = if m.role == Role::Recover {
                        m.home
                    } else {
                        m.role
                    };
                    m.role = Role::Hunter;
                }
                m.target = Some(q.handle);
                wants.push(Want {
                    regiment: m.handle,
                    act: Act::Attack(q.handle),
                    priority: 2,
                    group: 0,
                });
                true
            }
            None => {
                if m.role == Role::Hunter {
                    m.role = m.home;
                    m.target = None;
                }
                false
            }
        }
    }
}
