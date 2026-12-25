//! What the frame draws of the living land: scenery and wood piles, hamlets,
//! ruins, crows, creatures, and the homes its walkers come from.

use gc_render::SoldierInstance;
use gc_sim::MoraleState;
use gc_sim::rivers::debris::Kind;
use glam::{Vec2, Vec3};

use crate::ambient::yards::{Placed, Thing};
use crate::convert::{banner_model, drawn_pose, from_fx_vec};
use crate::models::Action;
use crate::props::{self, Prop};
use crate::{
    CROW_SCALE, Duration, Instant, RUIN_CHECK, Running, ambient, buildings, color_of, ground_of,
    land, lying_bodies, models, river_debris, scenery,
};

/// What stands about the yards is drawn this far from the camera's ground
/// point, in tiles, and settled for this much further, so that it need not be
/// settled again until the camera has moved that far.
const YARDS_REACH: f32 = 90.0;
const YARDS_SLACK: f32 = 6.0;
/// And stands this far from the middle of a seep or a vein.
const NODE_CLEAR: f32 = 2.2;
/// The Choir's chips among `props::Props::chips`.
const CRYSTAL_CHIPS: usize = 3;

/// What stands about the yards in view, as last settled.
#[derive(Default)]
pub(crate) struct Yards {
    last: Option<Instant>,
    focus: Vec2,
    placed: Vec<Placed>,
}

impl Running {
    /// Hand the renderer the scenery near the camera, minus what stands
    /// under a building the viewer can see.
    pub(crate) fn push_scenery(&mut self, focus: Vec2, distance: f32, cull: &gc_render::Cull) {
        let shown = buildings::shown_to(&self.buildings, self.sandbox.side, self.reveal_all);
        let rects = self.world.structures().into_iter().flat_map(|all| {
            all.iter()
                .filter(shown)
                .map(|s| (s.tile.0, s.tile.1, s.width, s.depth))
        });
        self.scenery.set_footprints(rects);
        if self.fell_at == Some(self.stats.frames) {
            let (fx, fy) = (focus.x as i32, focus.y as i32);
            self.scenery.fell(
                (fy - 12..=fy + 12)
                    .flat_map(|y| (fx - 12..=fx + 12).map(move |x| (x, y)))
                    .filter(|&(x, y)| (x - fx).pow(2) + (y - fy).pow(2) <= 144),
            );
        }
        self.furnish_yards(focus, distance);
        let map = &self.heightmap;
        let nodes = self
            .world
            .economy()
            .into_iter()
            .flat_map(gc_sim::Economy::nodes);
        // An open Bloodseep is a landmark, where the pack has its model.
        let titan = self.world.titan();
        let own = self.own_seeps();
        let nodes = nodes.filter(move |n| !(own && titan.seeps().any(|s| s.node == n.index)));
        let nodes = nodes.map(|n| buildings::node_look(&n, |p| ground_of(map, p)));
        // Shaken regiments plant a morale standard at their centre (the
        // Commander View has its own flags).
        let viewer = self.sandbox.side;
        let (prev, alpha, world, parties) =
            (&self.prev_positions, self.alpha, &self.world, &self.parties);
        let standing = standing!(self);
        let banners = world
            .regiments
            .iter()
            .filter(|_| !self.commander)
            .filter(|r| self.reveal_all || world.sees(viewer, r.handle))
            .filter(|r| !world.is_worker(r.handle))
            .filter_map(|r| {
                let model = banner_model(r.morale)?;
                let (pos, facing) = drawn_pose(prev, alpha, &r);
                // On a bridge, planted in its deck; on a frozen river, in
                // the ice.
                let foot = standing.height(pos);
                let turn = scenery::turn_of(facing);
                let team = color_of(parties, r.owner);
                let tint = match r.morale {
                    // The white rag of flight keeps its own colour.
                    MoraleState::Routing => [128; 3],
                    MoraleState::Shattered => team.map(|c| c / 3),
                    _ => team.map(|c| c / 2),
                };
                Some(scenery::Extra {
                    model,
                    at: Vec3::new(pos.x, foot, pos.y),
                    turn,
                    scale: 1.0,
                    tint,
                    phase: turn,
                    lean: 0,
                    fall: 0,
                })
            });
        let falling = self.ambient.felling.extras(|p| ground_of(map, p));
        // The realistic look's own models, in place of the scenery's.
        let props = self.art.as_ref().map(|a| a.props).unwrap_or_default();
        let viewer_of_standards = self.fogged_viewer();
        let carried = self.aftermath.trophies(
            |h| {
                let r = world.regiments.get(h)?;
                (!self.commander && (self.reveal_all || world.sees(viewer, h)))
                    .then(|| drawn_pose(prev, alpha, &r))
            },
            |p| standing.height(p),
        );
        let mut banners: Vec<scenery::Extra> = banners.chain(carried).collect();
        if let Some(art) = self.art.as_mut() {
            banners.retain(|b| {
                let Some((model, prop)) = props.banner(b) else {
                    return true;
                };
                let ground = standing.base(prop.pos);
                let prop = Prop {
                    lift: b.at.y - ground,
                    ..prop
                };
                !props::put(art, model, prop, ground)
            });
            for p in self.aftermath.planted(viewer_of_standards) {
                if let Some(model) = props.fallen[p.faction.index()] {
                    let prop = Prop {
                        facing: p.facing,
                        scale: p.size,
                        color: p.tint.map(|c| (u16::from(c) * 2 / 3) as u8),
                        ..Prop::at(p.at)
                    };
                    props::put(
                        art,
                        model,
                        prop,
                        self.heightmap.drawn_height(p.at.x, p.at.y),
                    );
                }
            }
            let (reveal, fog) = (self.reveal_all, &self.fog);
            if let Some(model) = props.raft {
                let rafts = world.flood().rivers().debris_seen();
                for (at, way, y) in river_debris::rafts(
                    rafts,
                    |p| standing.water_surface(crate::from_fx_vec(p)),
                    |tile| reveal || fog.sees_tile(tile),
                ) {
                    let ground = standing.base(at);
                    let prop = Prop {
                        facing: way,
                        lift: y - ground,
                        ..Prop::at(at)
                    };
                    props::put(art, model, prop, ground);
                }
            }
        }
        let logs = {
            let (reveal, fog) = (self.reveal_all, &self.fog);
            river_debris::extras(
                world
                    .flood()
                    .rivers()
                    .debris_seen()
                    .filter(move |p| props.raft.is_none() || p.kind != Kind::Raft),
                move |p| standing.water_surface(crate::from_fx_vec(p)),
                self.scenery.height_of(river_debris::LOG_MODEL),
                move |tile| reveal || fog.sees_tile(tile),
            )
        };
        let fallen = self
            .aftermath
            .planted(viewer_of_standards)
            .filter(move |p| props.fallen[p.faction.index()].is_none())
            .map(|p| p.extra(ground_of(map, p.at)));
        let piled = self.wood_piles(focus, distance);
        let mut yards = Vec::with_capacity(self.yards.placed.len());
        for p in &self.yards.placed {
            let ground = ground_of(map, p.at);
            if let Some(extra) = p.extra(ground) {
                yards.push(extra);
            } else if let Some(art) = self.art.as_mut() {
                let model = match p.thing {
                    Thing::Grave(dead) => props.grave(dead),
                    Thing::Torch => props.torch,
                    Thing::Shard(k) => props.chips[CRYSTAL_CHIPS][usize::from(k)],
                    Thing::Scenery(_) | Thing::Headstone => None,
                };
                if let Some(model) = model {
                    props::put(art, model, p.prop(), ground);
                }
            }
        }
        let hamlets: Vec<scenery::Extra> = if self.commander {
            Vec::new()
        } else {
            let reach = scenery::stump_reach(distance);
            let built = |t| self.scenery.occupied_at(t);
            self.ambient.hamlets.near(focus, reach, built).collect()
        };
        let stumps = (!self.commander)
            .then(|| {
                let reach = scenery::stump_reach(distance);
                self.scars.stumps(focus, reach, |p| ground_of(map, p))
            })
            .into_iter()
            .flatten();
        self.scenery.set_extras(
            nodes
                .chain(banners)
                .chain(falling)
                .chain(logs)
                .chain(fallen)
                .chain(stumps)
                .chain(piled)
                .chain(yards)
                .chain(hamlets),
        );
        self.scenery.set_spend(self.quality().spend);
        let (instances, batches) = self.scenery.frame(focus, distance, !self.commander, cull);
        self.renderer.set_scenery_frame(instances, batches);
        // The shade the trees, rocks and buildings near the camera leave in
        // the ambient light (High and Ultra): redrawn only when they change
        // or the camera leaves the square it covers.
        let version = self.scenery.version();
        if let Some(origin) = self.renderer.contacts_wanted([focus.x, focus.y], version) {
            self.scenery.occluders(origin, &mut self.occluders);
            self.renderer.set_contacts(origin, version, &self.occluders);
        }
    }

    /// Settle what stands about the yards near `focus` and along the edges of
    /// the lands (`ambient::yards`), a couple of times a second and when the
    /// camera has moved some way.
    fn furnish_yards(&mut self, focus: Vec2, distance: f32) {
        if self.commander || self.viewer.is_some() || !gc_render::Renderer::realistic() {
            self.yards.placed.clear();
            return;
        }
        let now = self.last_frame;
        let fresh =
            (self.yards.last).is_some_and(|t| now.duration_since(t) < Duration::from_millis(500));
        if fresh && self.yards.focus.distance(focus) < YARDS_SLACK {
            return;
        }
        // (A little past where it is drawn, for the way the camera goes.)
        let reach = YARDS_REACH.min(scenery::stump_reach(distance)) + YARDS_SLACK;
        let reveal = self.reveal_all;
        let shown = buildings::shown_to(&self.buildings, self.sandbox.side, reveal);
        let mut looks = Vec::new();
        for s in (self.world.structures().into_iter()).flat_map(gc_sim::Structures::iter) {
            let Some(look) = self.siege.look(s.handle).filter(|_| shown(&s)) else {
                continue;
            };
            if look.centre().distance(focus) <= reach + 8.0 {
                let kind = (self.buildings.faction(s.building)).map_or(0, land::kind_of);
                looks.push((look, kind, buildings::facing_of(s.turn)));
            }
        }
        let hm = &self.heightmap;
        // Seeps and veins, which the land grows round.
        let nodes: Vec<Vec2> = (self.world.economy().into_iter())
            .flat_map(gc_sim::Economy::nodes)
            .map(|n| crate::from_fx_vec(n.at))
            .filter(|p| p.distance(focus) <= reach + 8.0)
            .collect();
        let free = |p: Vec2| {
            !nodes.iter().any(|n| n.distance(p) < NODE_CLEAR)
                && hm.height_at(p.x, p.y) > hm.water_at(p.x, p.y) + ambient::walkers::SHORE
                && !looks.iter().any(|(l, ..)| l.gap(p) < ambient::yards::CLEAR)
        };
        let ground = |p: Vec2| ground_of(hm, p);
        let mut wanted = Vec::new();
        for (look, kind, facing) in &looks {
            if look.centre().distance(focus) <= reach {
                wanted.extend(ambient::yards::about(look, *kind, *facing, ground, free));
            }
        }
        let edge = (self.land.edges(focus, reach))
            .filter_map(|(tile, kind, cover, out)| ambient::yards::at_edge(tile, kind, cover, out));
        wanted.extend(edge);
        // Off the crops, and what then stands in another left out.
        let mut placed: Vec<Placed> = Vec::with_capacity(wanted.len());
        for p in wanted {
            let Some(p) = p.off_the_crops(|at| self.land.field_at(at)) else {
                continue;
            };
            if ambient::yards::stands(p.at, ground)
                && free(p.at)
                && !placed.iter().any(|q| q.crosses(&p))
            {
                placed.push(p);
            }
        }
        self.yards = Yards {
            last: Some(now),
            focus,
            placed,
        };
    }

    /// The stacks and heaps of logs against the finished halls and
    /// workshops the viewer can see near `focus` (docs/34 stage 3d).
    fn wood_piles(&self, focus: Vec2, distance: f32) -> Vec<scenery::Extra> {
        if self.commander || self.viewer.is_some() {
            return Vec::new();
        }
        let reach = scenery::stump_reach(distance);
        let (reveal, fog) = (self.reveal_all, &self.fog);
        let shown = buildings::shown_to(&self.buildings, self.sandbox.side, reveal);
        let mut looks = Vec::new();
        for s in (self.world.structures().into_iter()).flat_map(gc_sim::Structures::iter) {
            let Some(look) = self.siege.look(s.handle).filter(|_| shown(&s)) else {
                continue;
            };
            let centre = look.centre();
            if centre.distance(focus) <= reach + 8.0 {
                looks.push((look, buildings::facing_of(s.turn)));
            }
        }
        let hm = &self.heightmap;
        let free = |p: Vec2| {
            let tile = (p.x.floor() as i32, p.y.floor() as i32);
            hm.height_at(p.x, p.y) > hm.water_at(p.x, p.y) + ambient::walkers::SHORE
                && (reveal || fog.sees_tile(tile))
                && !looks.iter().any(|(l, _)| l.gap(p) < ambient::piles::CLEAR)
        };
        let mut out = Vec::new();
        for (look, facing) in &looks {
            if look.centre().distance(focus) <= reach {
                out.extend(ambient::piles::extras(
                    look,
                    *facing,
                    |p| ground_of(hm, p),
                    free,
                ));
            }
        }
        out
    }

    /// Burn the scenery of each hamlet the viewer last saw sacked or razed,
    /// and rebuild it once the viewer has seen it standing again, so a sacked
    /// hamlet looks burnt for its five minutes and a razed Bazaar stays so.
    /// Read from what the viewer remembers, never the live state under fog.
    /// The roofs of a newly burnt hamlet take crows, as any ruin does.
    fn follow_hamlet_sim(&mut self) {
        let marks: Vec<(usize, bool)> = (self.hamlet_memory.marks().iter())
            .filter_map(|m| {
                let site = self.ambient.hamlets.site_at(from_fx_vec(m.view.at))?;
                Some((site, m.ruined()))
            })
            .collect();
        let (map, scenery) = (&self.heightmap, &self.scenery);
        for (i, burnt) in marks {
            if !self.ambient.hamlets.follow_sim(i, burnt) {
                continue;
            }
            let hamlets = &self.ambient.hamlets;
            let roofs = hamlets.roofs(
                i,
                |m| scenery.height_of(m),
                |p| ground_of(map, p),
                |t| scenery.occupied_at(t),
            );
            let (centre, reach) = (hamlets.centre(i), hamlets.reach(i));
            self.aftermath.roost(centre, reach, roofs.into_iter());
        }
    }

    /// What the dead leave in the land, `dt` seconds of effects time on:
    /// once a second, a hamlet with enough of the fallen the viewer has seen
    /// among its houses is ruined and crows come to roost on it, and a crow
    /// whose body has sunk away (to make room for newer dead) comes down to
    /// the ground. Then, when `showing`, the smoke of the ruins that still
    /// smoulder, on screen and in sight.
    pub(crate) fn tend_ruins(&mut self, dt: f32, showing: bool, cull: &gc_render::Cull) {
        self.ambient.hamlets.age(dt);
        self.ruin_clock += dt;
        let due = self.ruin_clock >= RUIN_CHECK;
        let ruins = due && self.ambient.hamlets.any_standing();
        let bodies = due && self.aftermath.on_bodies();
        if due {
            self.ruin_clock = 0.0;
        }
        if due {
            // A burnt house built over since is hidden: its crow goes to the
            // green.
            let scenery = &self.scenery;
            (self.aftermath)
                .unroof(|p| scenery.occupied_at((p.x.floor() as i32, p.y.floor() as i32)));
        }
        if due {
            self.follow_hamlet_sim();
        }
        if ruins || bodies {
            let lying: Vec<Vec2> = lying_bodies(&self.puppets).collect();
            if bodies {
                self.aftermath.keep_bodies(&lying);
            }
            // A viewer catching up on an online match ruins nothing while
            // the fights already played go by (the dead still lie there
            // after, so the first count once it has caught up does it).
            if ruins && !(self.online.is_some() && self.menu.net().catching_up()) {
                // Only the dead in a hamlet still standing count, and only
                // those the viewer has seen.
                let (reveal, fog) = (self.reveal_all, &self.fog);
                let hamlets = &self.ambient.hamlets;
                let seen: Vec<Vec2> = (lying.into_iter())
                    .filter(|&p| hamlets.in_standing(p))
                    .filter(|p| reveal || fog.sees_tile((p.x.floor() as i32, p.y.floor() as i32)))
                    .collect();
                let (map, scenery) = (&self.heightmap, &self.scenery);
                for i in self.ambient.hamlets.ruin_where(&seen) {
                    let hamlets = &self.ambient.hamlets;
                    let roofs = hamlets.roofs(
                        i,
                        |m| scenery.height_of(m),
                        |p| ground_of(map, p),
                        |t| scenery.occupied_at(t),
                    );
                    let (centre, reach) = (hamlets.centre(i), hamlets.reach(i));
                    self.aftermath.roost(centre, reach, roofs.into_iter());
                }
            }
        }
        if !showing || dt <= 0.0 {
            return;
        }
        let (reveal, fog) = (self.reveal_all, &self.fog);
        let hamlets = &self.ambient.hamlets;
        for i in 0..hamlets.len() {
            for (at, r, done) in hamlets.smouldering(i, |t| self.scenery.occupied_at(t)) {
                let tile = (at.x.floor() as i32, at.z.floor() as i32);
                if !cull.in_view(at, r + 4.0) || !(reveal || fog.sees_tile(tile)) {
                    continue;
                }
                // From the charred wall to one side, so a crow on the
                // ridge sits clear of it, dying down as it burns out.
                let side = Vec3::new(r * 0.45, 0.6, r * 0.2);
                self.effects.hearth(at + side, r * 0.5 * (1.0 - done), dt);
            }
        }
    }

    /// The crows over a battlefield, once the soldiers have moved on, with
    /// the crow model (when the pack has it; else they are boxes). Every
    /// match has them, not only Conquest.
    pub(crate) fn push_crows(&mut self) {
        let Some(art) = &mut self.art else {
            return;
        };
        let hm = &self.heightmap;
        let ground = |x, z| hm.drawn_height(x, z);
        let time = self.puppets.time();
        if let Some(crow) = art.crow
            && !self.commander
            && self.viewer.is_none()
        {
            let size = CROW_SCALE * art.animals.crow;
            let mut birds = Vec::new();
            let (reveal, fog) = (self.reveal_all, &self.fog);
            self.aftermath.birds(
                |p| ground(p.x, p.y),
                |at, radius| {
                    art.view.cull.sees(at, radius) && (reveal || fog.sees_at(Vec2::new(at.x, at.z)))
                },
                &mut birds,
                usize::MAX,
            );
            for b in birds {
                let foot = Vec3::new(b.pos.x, ground(b.pos.x, b.pos.y) + b.lift, b.pos.y);
                let Some(spot) = art.place(crow, size, foot) else {
                    continue;
                };
                let (action, rate) = if b.aloft > 0.05 {
                    (Action::Cheer, ambient::birds::FLAP_RATE * 0.8)
                } else {
                    (Action::Idle, 1.0)
                };
                let Some(pose) = art.clips.pose(crow, action, (time + b.phase * 4.0) * rate) else {
                    continue;
                };
                art.buckets.push(
                    crow,
                    spot,
                    SoldierInstance {
                        pos: b.pos.to_array(),
                        facing: b.facing.to_array(),
                        frames: pose.rows,
                        flags: models::pose_flags(pose, 0, false),
                        color: [255, 255, 255, gc_render::TONE_NEUTRAL],
                        lift: b.lift,
                        scale: size,
                        ..Default::default()
                    },
                );
            }
        }
    }

    /// The living things of the ambient pass that are on the ground and in
    /// the air: deer, goats, hares, insects, doves, the villagers of the
    /// hamlets and the caravans between them, as soldier instances. In every kind of match
    /// that makes them (the hamlets are Conquest's; the rest are on any
    /// land).
    pub(crate) fn push_creatures(&mut self) {
        let Some(art) = &mut self.art else {
            return;
        };
        let hm = &self.heightmap;
        let ground = |x, z| hm.drawn_height(x, z);
        let time = self.puppets.time();
        {
            let (reveal, fog) = (self.reveal_all, &self.fog);
            for d in self.ambient.wildlife.seen() {
                // An animal whose model the pack lacks is not drawn.
                let deer = d.kind == ambient::wildlife::Species::Deer;
                let stag = art.stag.filter(|_| deer && d.first);
                let Some(model) = stag.or(art.fauna[d.kind.index()]) else {
                    continue;
                };
                let tile = (d.pos.x.floor() as i32, d.pos.y.floor() as i32);
                if !(reveal || fog.sees_tile(tile)) {
                    continue;
                }
                let foot = Vec3::new(d.pos.x, ground(d.pos.x, d.pos.y) + d.lift, d.pos.y);
                let size = art.animals.of(d.kind);
                let Some(spot) = art.place(model, d.scale * size, foot) else {
                    continue;
                };
                // Shorter legs take more steps over the same ground.
                let (action, rate) = match d.doing {
                    ambient::wildlife::Doing::Graze => (Action::Cheer, 1.0),
                    ambient::wildlife::Doing::Stand => (Action::Idle, 1.0),
                    ambient::wildlife::Doing::Walk => (Action::Walk, 1.0 / size),
                    ambient::wildlife::Doing::Bolt => {
                        (Action::Run, ambient::wildlife::RUN_RATE / size)
                    }
                    // A heron's Run clip is its wing beat.
                    ambient::wildlife::Doing::Fly => (Action::Run, 1.0),
                };
                let Some(pose) = art.clips.pose(model, action, (time + d.phase * 4.0) * rate)
                else {
                    continue;
                };
                art.buckets.push(
                    model,
                    spot,
                    SoldierInstance {
                        pos: d.pos.to_array(),
                        facing: d.facing.to_array(),
                        frames: pose.rows,
                        flags: models::pose_flags(pose, 0, false),
                        color: [255, 255, 255, gc_render::TONE_NEUTRAL],
                        lift: d.lift,
                        scale: d.scale * size,
                        ..Default::default()
                    },
                );
            }
        }
        if let Some(bugs) = art.insects {
            let (reveal, fog) = (self.reveal_all, &self.fog);
            for i in self.ambient.insects.seen() {
                let tile = (i.pos.x.floor() as i32, i.pos.y.floor() as i32);
                if !(reveal || fog.sees_tile(tile)) {
                    continue;
                }
                let model = bugs[i.kind.index()];
                let foot = Vec3::new(i.pos.x, ground(i.pos.x, i.pos.y) + i.alt, i.pos.y);
                let Some(spot) = art.place(model, i.scale, foot) else {
                    continue;
                };
                let (action, rate) = if i.beating {
                    (Action::Cheer, i.kind.beat_rate())
                } else {
                    (Action::Idle, 1.0)
                };
                let Some(pose) = art.clips.pose(model, action, (time + i.phase) * rate) else {
                    continue;
                };
                art.buckets.push(
                    model,
                    spot,
                    SoldierInstance {
                        pos: i.pos.to_array(),
                        facing: i.facing.to_array(),
                        frames: pose.rows,
                        flags: models::pose_flags(pose, 0, false),
                        color: [255, 255, 255, gc_render::TONE_NEUTRAL],
                        lift: i.alt,
                        scale: i.scale,
                        ..Default::default()
                    },
                );
            }
        }
        if let Some(dove) = art.dove {
            let size = art.animals.dove;
            let (reveal, fog) = (self.reveal_all, &self.fog);
            for d in self.ambient.birds.seen() {
                let tile = (d.pos.x.floor() as i32, d.pos.y.floor() as i32);
                if !(reveal || fog.sees_tile(tile)) {
                    continue;
                }
                let base = ground(d.pos.x, d.pos.y);
                let foot = Vec3::new(d.pos.x, base + d.alt, d.pos.y);
                let Some(spot) = art.place(dove, d.scale * size, foot) else {
                    continue;
                };
                let (action, rate) = match d.doing {
                    ambient::birds::Doing::Stand => (Action::Idle, 1.0),
                    ambient::birds::Doing::Strut => (Action::Walk, 1.0 / size),
                    ambient::birds::Doing::Fly => (Action::Cheer, ambient::birds::FLAP_RATE),
                };
                let Some(pose) = art.clips.pose(dove, action, (time + d.phase * 4.0) * rate) else {
                    continue;
                };
                art.buckets.push(
                    dove,
                    spot,
                    SoldierInstance {
                        pos: d.pos.to_array(),
                        facing: d.facing.to_array(),
                        frames: pose.rows,
                        flags: models::pose_flags(pose, 0, false),
                        color: [255, 255, 255, gc_render::TONE_NEUTRAL],
                        lift: d.alt,
                        scale: d.scale * size,
                        ..Default::default()
                    },
                );
            }
        }
        {
            use crate::folk::people::Job;
            let (reveal, fog) = (self.reveal_all, &self.fog);
            for v in self.ambient.villagers.seen() {
                let tile = (v.pos.x.floor() as i32, v.pos.y.floor() as i32);
                if !(reveal || fog.sees_tile(tile)) {
                    continue;
                }
                let Some(model) = art.folk[v.job.index()] else {
                    continue;
                };
                let foot = Vec3::new(v.pos.x, ground(v.pos.x, v.pos.y), v.pos.y);
                let size = match v.job {
                    Job::Dog => art.animals.dog,
                    _ => 1.0,
                };
                let Some(spot) = art.place(model, size, foot) else {
                    continue;
                };
                let action = crate::folk::scene::action(&art.clips, model, v.doing);
                let rate = match action {
                    Action::Walk | Action::Run => 1.0 / size,
                    _ => 1.0,
                };
                let Some(pose) = art.clips.pose(model, action, (time + v.phase) * rate) else {
                    continue;
                };
                art.buckets.push(
                    model,
                    spot,
                    SoldierInstance {
                        pos: v.pos.to_array(),
                        facing: v.facing.to_array(),
                        frames: pose.rows,
                        flags: models::pose_flags(pose, 0, false),
                        color: [255, 255, 255, gc_render::TONE_NEUTRAL],
                        lift: 0.0,
                        scale: size,
                        ..Default::default()
                    },
                );
            }
        }
        {
            use crate::folk::people::Job;
            use ambient::caravans::Piece;
            let (reveal, fog) = (self.reveal_all, &self.fog);
            let town = self.ambient.town.seen();
            for c in self.ambient.caravans.seen().iter().chain(town) {
                let tile = (c.pos.x.floor() as i32, c.pos.y.floor() as i32);
                if !(reveal || fog.sees_tile(tile)) {
                    continue;
                }
                let model = match c.piece {
                    Piece::Cart => art.cart,
                    Piece::Drover => art.folk[Job::Farmer.index()],
                    Piece::Porter => art.folk[Job::Porter.index()],
                };
                let Some(model) = model else {
                    continue;
                };
                // A drover with no cart to lead is not drawn.
                if c.piece == Piece::Drover && art.cart.is_none() {
                    continue;
                }
                let foot = Vec3::new(c.pos.x, ground(c.pos.x, c.pos.y), c.pos.y);
                let Some(spot) = art.place(model, 1.0, foot) else {
                    continue;
                };
                let (action, rate) = if c.moving {
                    (Action::Walk, c.rate)
                } else {
                    (Action::Idle, 1.0)
                };
                let Some(pose) = art.clips.pose(model, action, (time + c.phase) * rate) else {
                    continue;
                };
                // The cart (the ox too) is pitched to the slope it is on; the
                // people keep upright.
                let mut flags = models::pose_flags(pose, 0, false);
                if c.piece == Piece::Cart {
                    let tilt = ambient::caravans::tilt_of(|p| ground(p.x, p.y), c.pos, c.facing);
                    [flags[2], flags[3]] = gc_render::pitch_bytes(tilt);
                }
                art.buckets.push(
                    model,
                    spot,
                    SoldierInstance {
                        pos: c.pos.to_array(),
                        facing: c.facing.to_array(),
                        frames: pose.rows,
                        flags,
                        color: [255, 255, 255, gc_render::TONE_NEUTRAL],
                        lift: 0.0,
                        scale: 1.0,
                        ..Default::default()
                    },
                );
            }
        }
    }

    /// The buildings the viewer sees near `focus`, as the town's carts see
    /// them: what stores they park beside and go to, and what is in the way.
    pub(crate) fn town_sites(&self, focus: Vec2, out: &mut Vec<ambient::town::Site>) {
        let (reveal, fog) = (self.reveal_all, &self.fog);
        let shown = buildings::shown_to(&self.buildings, self.sandbox.side, reveal);
        let reach = ambient::town::RUN_REACH + 16.0;
        out.clear();
        out.extend(
            (self.world.structures().into_iter())
                .flat_map(gc_sim::Structures::iter)
                .filter(|s| shown(s))
                .filter_map(|s| {
                    let look = self.siege.look(s.handle)?;
                    let c = look.centre();
                    (c.distance(focus) <= reach).then_some(ambient::town::Site {
                        id: ambient::id_of(s.handle),
                        owner: look.owner,
                        role: look.role,
                        part: look.part,
                        finished: look.finished,
                        visible: reveal || fog.sees_tile((c.x.floor() as i32, c.y.floor() as i32)),
                        min: look.min,
                        max: look.max,
                    })
                }),
        );
    }

    /// The buildings walkers start from, go to and walk round: those the
    /// viewer sees within [`ambient::walkers::REACH`] of `focus`, with the
    /// ones on screen the only ones to live at or be visited.
    pub(crate) fn walker_homes(
        &self,
        cull: &gc_render::Cull,
        focus: Vec2,
    ) -> Vec<ambient::walkers::Home> {
        use gc_sim::structures::Role;
        let Some(art) = &self.art else {
            return Vec::new();
        };
        let (reveal, fog) = (self.reveal_all, &self.fog);
        let shown = buildings::shown_to(&self.buildings, self.sandbox.side, reveal);
        let mut homes = Vec::new();
        for s in (self.world.structures().into_iter()).flat_map(gc_sim::Structures::iter) {
            let centre = buildings::centre_of(s.tile, s.width, s.depth);
            if !shown(&s)
                || centre.distance(focus)
                    > ambient::walkers::REACH + ambient::walkers::OBSTACLE_MARGIN
            {
                continue;
            }
            let half = Vec2::new(f32::from(s.width), f32::from(s.depth)) / 2.0;
            let facing = buildings::facing_of(s.turn);
            let door = centre + facing * (facing.abs().dot(half) + ambient::walkers::DOOR);
            let look = self.siege.look(s.handle);
            let role = look.map(|l| l.role);
            let on_screen = look.is_some_and(|l| {
                let at = Vec3::new(centre.x, l.base + l.top * 0.5, centre.y);
                cull.in_view(at, l.top + 6.0)
                    && (reveal || fog.sees_tile((centre.x.floor() as i32, centre.y.floor() as i32)))
            });
            let done = s.finished() && on_screen;
            let worker = art.looks.worker_of(s.building);
            homes.push(ambient::walkers::Home {
                id: ambient::id_of(s.handle),
                owner: s.owner,
                lives: done
                    && matches!(
                        role,
                        Some(
                            Role::Main
                                | Role::Outpost
                                | Role::Economy
                                | Role::Production
                                | Role::Tech
                                | Role::Heroes
                        )
                    )
                    && worker.is_some(),
                visit: done
                    && !matches!(
                        role,
                        Some(
                            Role::Wall
                                | Role::Defence
                                | Role::Bridge
                                | Role::Dam
                                | Role::Ramp
                                | Role::Stakes
                                | Role::Barricade
                                | Role::Bank
                                | Role::Channel
                                | Role::Trap
                        )
                    ),
                worker: worker.unwrap_or(0),
                centre,
                half,
                door,
            });
        }
        homes
    }
}
