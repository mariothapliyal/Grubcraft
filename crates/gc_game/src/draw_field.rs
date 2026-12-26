//! What the frame draws over the field: marks and rings, standards, routes,
//! the fallen, blows, siege blows and arrows.

use gc_assets::model::LODS;
use gc_render::{BoxInstance, HitStyle, SoldierInstance};
use gc_sim::PlayerId;
use gc_sim::structures::TowerShot;
use glam::{Vec2, Vec3};

use super::*;
use crate::art::Spot;
use crate::convert::{drawn_position, from_fx_vec, push_dots, spread_hash};
use crate::missiles::Missile;
use crate::props::{self, Prop};

impl Running {
    /// Update what the viewer remembers of the camps: a camp whose post is in
    /// sight shows its live state, the rest what was last seen.
    pub(crate) fn refresh_camp_memory(&mut self) {
        let (fog, reveal) = (&self.fog, self.reveal_all);
        self.camp_memory.update(self.world.camps(), |c| {
            let at = from_fx_vec(c.at);
            reveal || fog.sees_tile((at.x as i32, at.y as i32))
        });
    }

    /// Update what the viewer remembers of the hamlets: one whose middle is
    /// in sight shows its live state, the rest what was last seen.
    pub(crate) fn refresh_hamlet_memory(&mut self) {
        let (fog, reveal, side) = (&self.fog, self.reveal_all, self.sandbox.side);
        let world = &self.world;
        self.hamlet_memory.update(
            side,
            world.hamlets(),
            |v| {
                let at = from_fx_vec(v.at);
                reveal || fog.sees_tile((at.x as i32, at.y as i32))
            },
            |k| world.hamlet_stance(k, side),
        );
    }

    /// A ring at each hamlet's middle in the colour of how it counts you
    /// (the green's ring too for the one whose panel is open), and an arc
    /// of red dashes round one being sacked.
    pub(crate) fn push_hamlet_marks(&mut self) {
        let open = self.parley.as_ref().map(|p| p.hamlet);
        let tick = self.world.tick_count();
        for (k, m) in self.hamlet_memory.marks().iter().enumerate() {
            let sack = m
                .view
                .sack
                .map(|(_, since)| hamlet_marks::sack_progress(since, tick));
            hamlet_marks::push_marks(
                &mut self.instances,
                from_fx_vec(m.view.at),
                m.color(),
                open == Some(k),
                sack,
            );
        }
    }

    /// A ring at each camp's post that is not cleared, in its mood's colour,
    /// and a glowing marker where each item lies (those in sight).
    pub(crate) fn push_camp_marks(&mut self) {
        for c in self.camp_memory.views() {
            if let Some(mood) = camp_marks::mood_of(c.mood) {
                camp_marks::push_camp_ring(&mut self.instances, from_fx_vec(c.at), mood, c.boss);
            }
        }
        let time = self.puppets.time();
        for d in self.world.items_on_ground() {
            let at = from_fx_vec(d.at);
            if self.reveal_all || self.fog.sees_tile((at.x as i32, at.y as i32)) {
                let ground = self.heightmap.drawn_height(at.x, at.y);
                let art = self.art.as_mut().map(|art| (art, ground));
                camp_marks::push_item_marker(&mut self.instances, art, at, time);
            }
        }
    }

    /// Where you may deploy: a dashed amber ring on the ground.
    pub(crate) fn push_zone_ring(instances: &mut Vec<BoxInstance>, centre: Vec2, radius: f32) {
        let dashes = ((std::f32::consts::TAU * radius / ZONE_DASH_SPACING) as usize).max(8);
        let size = [ZONE_DASH, PLATE_HEIGHT, 0.25];
        camp_marks::push_dashed_ring(instances, centre, radius, dashes, size, [235, 150, 40]);
    }

    /// A ragged amber outline on the ground round a regiment out of order
    /// (pushing through friends): short dashes knocked askew, shrinking away
    /// as it re-forms (`d` from 1 down to 0). Boxes are opaque (their alpha
    /// is a glow), so the dashes fade by size, just above the selection
    /// plate so the two never fight for the same pixels.
    pub(crate) fn push_disorder_outline(
        instances: &mut Vec<BoxInstance>,
        centre: Vec2,
        facing: Vec2,
        width: f32,
        depth: f32,
        d: f32,
        seed: u32,
    ) {
        // Thin strokes in the realistic look, where thick ones read as toys.
        let (thick, color) = if gc_render::Renderer::realistic() {
            (0.05, [214, 158, 84, DISORDER_GLOW / 2])
        } else {
            (0.12, [235, 150, 40, DISORDER_GLOW])
        };
        let half = (width / 2.0 + 0.4, depth / 2.0 + 0.4);
        let corners = buildings::block_corners(centre, facing, half);
        let length = DISORDER_DASH * (0.3 + 0.7 * d);
        let seed = seed.wrapping_mul(0x9E37_79B9);
        for side in 0..4 {
            let (a, b) = (corners[side], corners[(side + 1) % 4]);
            let edge = b - a;
            let along = edge.normalize_or(facing);
            let out = Vec2::new(along.y, -along.x);
            let dashes = (edge.length() / DISORDER_DASH_SPACING).max(1.0) as usize;
            for k in 0..dashes {
                let t = (k as f32 + 0.5) / dashes as f32;
                let dash = side * 256 + k;
                let skew = Vec2::from_angle(0.5 * d * spread_hash(seed, dash, 0)).rotate(along);
                instances.push(BoxInstance {
                    pos: (a + edge * t + out * (0.25 * d * spread_hash(seed, dash, 1))).to_array(),
                    facing: [skew.y, -skew.x],
                    size: [length, PLATE_HEIGHT, thick],
                    color,
                    lift: 0.01,
                });
            }
        }
    }

    /// Each army of the side you command shows one standard over its
    /// middle, in its colour, with as many pale bars on the flag as the
    /// key it is on (none for 0), raised as the Commander View pulls back.
    pub(crate) fn push_army_standards(&mut self) {
        let side = self.sandbox.side;
        let [cr, cg, cb] = color_of(&self.parties, side);
        let zoom = self.banner_zoom();
        let faction = self.faction_of(side);
        let edged = self.menu.settings().high_contrast_banners;
        let (pole, flag) = (ARMY_POLE.map(|v| v * zoom), ARMY_FLAG.map(|v| v * zoom));
        for n in 0..self.armies.len() {
            if self.armies[n].is_none() {
                continue;
            }
            let (mut sum, mut count) = (Vec2::ZERO, 0usize);
            for &h in &self.control_groups[n] {
                if let Some(r) = self.world.regiments.get(h).filter(|r| r.owner == side) {
                    sum += drawn_position(&self.prev_positions, self.alpha, &r);
                    count += 1;
                }
            }
            if count == 0 {
                continue;
            }
            let at = sum / count as f32;
            let facing = Vec2::Y;
            let ground = self.heightmap.drawn_height(at.x, at.y);
            let stand = self.art.as_mut().and_then(|art| {
                let model = art.props.standards[faction.index()]?;
                Some((art, model, ground, 0.0))
            });
            // The bars stand out from a model's cloth, which folds.
            let modelled = stand.is_some();
            let thick = if modelled {
                0.48 * zoom
            } else {
                flag[2] + 0.05
            };
            let color = [cr, cg, cb];
            let (mid, lift) =
                push_standard(&mut self.instances, stand, at, facing, pole, flag, color);
            if edged {
                // As deep as the bars, to stand out from a model's cloth.
                let deep = if modelled {
                    [flag[0], flag[1], thick]
                } else {
                    flag
                };
                push_edges(&mut self.instances, mid, facing, deep, lift);
            }
            // Its number, in bars down the flag.
            let bars = army_label(n);
            let step = flag[1] / (bars as f32 + 1.0);
            for k in 0..bars {
                self.instances.push(BoxInstance {
                    pos: mid.to_array(),
                    facing: facing.to_array(),
                    size: [flag[0] * 0.8, step * 0.4, thick],
                    color: [240, 232, 210, 0],
                    lift: lift + step * (k as f32 + 1.0) - step * 0.2,
                });
            }
        }
    }

    /// Dotted lines along the routes of the selected regiments, on through
    /// each queued step, with a plate where each leg ends. Attack-move legs
    /// are red.
    pub(crate) fn push_routes(&mut self) {
        let mut dots = 0;
        // A brigade's shared way is drawn once (docs/42, "Standing
        // armies"): for the rest of it, only the last leg from where the
        // way ends to each one's own place.
        let mut ways: Vec<u16> = Vec::new();
        // The regiment the mouse rests on shows its route too.
        let hovered = self
            .hud
            .hover_own
            .filter(|h| !self.selected.regiments().contains(h));
        // Not the way of the hero the view is at: it runs from his own feet.
        let held = self.embodied();
        let shown =
            (self.selected.regiments().iter().copied().chain(hovered)).filter(|&h| Some(h) != held);
        for h in shown {
            let Some(r) = self.world.regiments.get(h) else {
                continue;
            };
            let [cr, cg, cb] = color_of(&self.parties, r.owner);
            let plain = [cr, cg, cb, 160];
            let [hr, hg, hb] = ORDER_HUNT_COLOR.map(|c| c.saturating_add(ORDER_QUEUED_LIFT));
            let hunt = [hr, hg, hb, 190];
            let mut from = drawn_position(&self.prev_positions, self.alpha, &r);
            // The legs, each ending in a plate: the sim's route (to a
            // march's end), then every queued march.
            // (In a brigade the route is the brigade's way, and its own
            // place lies a last leg on from that.)
            let mut route = self.world.route(h);
            let way_end = route.last().copied();
            let brigade = self.world.brigade(h).map(|b| b.number);
            if let Some(number) = brigade
                && let Some(end) = way_end
            {
                if ways.contains(&number) {
                    from = from_fx_vec(end);
                    route = &[];
                } else {
                    ways.push(number);
                }
            }
            let own = (self.world.goal(h))
                .filter(|&g| brigade.is_some() && way_end != Some(g))
                .map(|g| (from_fx_vec(g), r.hunting, true));
            // Its place is where the way drawn already ends: plate it there.
            let shared_end = (route.is_empty() && own.is_none() && way_end.is_some())
                .then_some((from, r.hunting, true));
            let queue = self.world.regiments.queued(h).unwrap_or_default();
            let marches = queue.iter().filter_map(|step| match step {
                gc_sim::orders::Step::Move { target, hunt, .. } => {
                    Some((from_fx_vec(target), hunt, true))
                }
                gc_sim::orders::Step::Attack { .. } => None,
            });
            let legs = route
                .iter()
                .enumerate()
                .map(|(k, &p)| {
                    (
                        from_fx_vec(p),
                        r.hunting,
                        own.is_none() && k + 1 == route.len(),
                    )
                })
                .chain(shared_end)
                .chain(own)
                .chain(marches);
            for (to, hunting, end) in legs {
                let color = if hunting { hunt } else { plain };
                if !push_dots(&mut self.instances, from, to, color, &mut dots) {
                    return;
                }
                if end {
                    self.instances.push(BoxInstance {
                        pos: to.to_array(),
                        facing: [0.0, 1.0],
                        size: ROUTE_END,
                        color,
                        lift: 0.0,
                    });
                }
                from = to;
            }
        }
    }

    /// The side whose fog the field is drawn through; `None` when everything
    /// shows.
    pub(crate) fn fogged_viewer(&self) -> Option<PlayerId> {
        (!self.reveal_all && self.world.fog()).then_some(self.sandbox.side)
    }

    /// The viewer's side remembers the bodies, spent arrows and torn
    /// standards it can see now, so they are still there when the fog closes
    /// over them. Before the fog's own update, which may close it; not while
    /// the fog still stands as another side, or nobody, saw it.
    pub(crate) fn look_over_the_field(&mut self) {
        let fog = &self.fog;
        let Some(side) = self.fogged_viewer().filter(|&s| fog.side() == Some(s)) else {
            return;
        };
        self.puppets.look(side, |at| fog.sees_at(at));
        self.arrows.look(side, |at| fog.sees_at(at));
        self.aftermath.look(side, |at| fog.sees_at(at));
    }

    /// The fallen lie where they fell for the whole battle: in the death pose
    /// of their model, or flat in a darker shade of their team's colour
    /// (as a plain box) without one, or when far away. Only those the camera
    /// (or the sun, for shadows) can see are drawn. A body lying down gets a
    /// level of detail coarser than a man standing at the same spot, and
    /// past the coarsest a box (not in the realistic look), so the dead of a
    /// whole battle cost little to draw. The living take the renderer's room for soldiers first.
    pub(crate) fn push_corpses(&mut self, cull: &gc_render::Cull) {
        profile::zone!("corpses");
        let living = self.art.as_ref().map_or(0, |a| a.buckets.len());
        let mut room = gc_render::MAX_SOLDIER_INSTANCES.saturating_sub(living);
        let viewer = self.fogged_viewer();
        let standing = standing!(self);
        for c in self.puppets.corpses() {
            if !viewer.is_none_or(|side| c.seen.by(side)) {
                continue;
            }
            let [r, g, b] = color_of(&self.parties, c.owner);
            // Those who fell on a bridge lie on its deck while that stands,
            // and those on a bank or in a ditch, there.
            let raised = standing.lift(c.pos);
            let ground = standing.base(c.pos) + raised;
            let model = self.units.models.get(c.unit as usize).copied().flatten();
            // Whether the model path has already found him on screen.
            let mut seen = false;
            if let (Some(model), Some(art)) = (model, self.art.as_mut()) {
                // The victim's half of the matched kill he fell to, or the
                // death clip, held on its last frame; models without one lie
                // down in their idle pose once the blow lands.
                // One killed lying down lies as he was, at the end of it.
                let age = if c.lying { f32::INFINITY } else { c.age };
                if let Some((pose, flat)) = art.clips.death(model, age, c.kill, c.look) {
                    let at = glam::Vec3::new(c.pos.x, ground, c.pos.y);
                    let Some(spot) = art.place(model, 1.0, at) else {
                        continue;
                    };
                    // Still standing, waiting for the blow, he is a man.
                    let lying = age >= 0.0 && art.view.force.is_none();
                    // (Among the realistic look's men a box is seen for what
                    // it is: there he stays a man at the coarsest.)
                    let coarsest = LODS - usize::from(gc_render::Renderer::realistic());
                    let lod = spot.lod + if lying { CORPSE_LOD_BIAS } else { 0 };
                    let spot = Spot {
                        lod: lod.min(coarsest),
                        ..spot
                    };
                    // Out of soldier room, he is drawn as a box instead.
                    if spot.lod < LODS && room > 0 {
                        room -= 1;
                        let look = models::look(c.look);
                        let ([wr, wg, wb], tone) = aftermath::worn(
                            [r, g, b],
                            look.tone,
                            if c.yielded { 0.0 } else { aftermath::DEAD_DIRT },
                        );
                        // A wrecked engine keeps its timber, as it had whole.
                        let engine = (self.units.breakers.get(usize::from(c.unit)))
                            .is_some_and(|b| *b != gc_sim::structures::Breaker::Regiment);
                        let tone = models::tone_of(tone, engine);
                        // At rest in his last pose, he is drawn from a
                        // kept mesh until he sinks.
                        let settled = c.sink == 0.0
                            && (c.pos, c.facing, c.lift) == (c.rest, c.rest_facing, c.rest_lift)
                            && models::dying_feet(age) == gc_render::FEET_AS_POSED
                            && c.from.iter().all(|l| l.weight == 0)
                            && art.clips.death(model, f32::INFINITY, c.kill, c.look)
                                == Some((pose, flat));
                        let body = SoldierInstance {
                            pos: c.pos.to_array(),
                            facing: c.facing.to_array(),
                            frames: pose.rows,
                            flags: models::pose_flags(pose, 0, flat),
                            color: [wr, wg, wb, tone],
                            lift: c.lift + raised - 0.5 * c.sink,
                            scale: look.scale,
                            feet: models::dying_feet(age),
                            layers: if spot.blends() {
                                c.from
                            } else {
                                Default::default()
                            },
                            ..Default::default()
                        };
                        let model = art.dressed(model, c.look);
                        if settled {
                            art.buckets.push_settled(model, spot, body);
                        } else {
                            art.buckets.push_dead(model, spot, body);
                        }
                        continue;
                    }
                    seen = true;
                }
            }
            if !seen && !cull.sees(glam::Vec3::new(c.pos.x, ground + 0.1, c.pos.y), 0.5) {
                continue;
            }
            // Leave room for what is drawn after the dead (arrows in the air,
            // routes, overlays).
            if self.instances.len() >= gc_render::MAX_BOX_INSTANCES - BOX_ROOM_AFTER_CORPSES {
                break;
            }
            self.instances.push(BoxInstance {
                pos: c.pos.to_array(),
                facing: c.facing.to_array(),
                size: [0.4, 0.14, SOLDIER_HEIGHT * 0.8],
                color: [r / 2, g / 2, b / 2, 0],
                lift: c.lift + raised - 0.16 * c.sink,
            });
        }
    }

    /// Arrows that killed soldiers who fell this frame stay in their bodies.
    pub(crate) fn keep_arrows_in_the_fallen(&mut self) {
        let standing = standing!(self);
        for l in self.puppets.drain_lodged() {
            // On the ground the body is drawn on (`push_corpses`).
            let ground = standing.height(l.pos);
            self.arrows.stick(l.pos, l.dir, ground, field::IN_BODY);
        }
    }

    /// Sparks, wounds and the sound of the blows soldiers landed on each
    /// other since the last frame, those the camera and the viewer's side
    /// see, at most [`BLOWS_SHOWN`] a frame.
    pub(crate) fn show_blows(&mut self, cull: &gc_render::Cull) {
        self.effects.set_full_blood(self.menu.settings().full_blood);
        // A rejoining player catching up sees the blows but doesn't hear them.
        let heard = !(self.online.is_some() && self.menu.net().catching_up());
        let mut sounded = 0;
        let (reveal, fog) = (self.reveal_all, &self.fog);
        let standing = standing!(self);
        let on_screen = self.puppets.drain_impacts().filter_map(|i| {
            let at = glam::Vec3::new(i.pos.x, standing.height(i.pos), i.pos.y);
            // A fight in the fog is neither seen nor heard.
            (cull.in_view(at, 1.0) && (reveal || fog.sees_at(i.pos))).then_some((i, at))
        });
        for (i, at) in on_screen.take(BLOWS_SHOWN) {
            let unit = usize::from(i.victim);
            let (Some(stats), Some(faction)) =
                (self.units.stats.get(unit), self.units.factions.get(unit))
            else {
                continue;
            };
            let style = match faction {
                gc_ai::Faction::EmberClans => HitStyle::Flesh,
                gc_ai::Faction::Brood => HitStyle::Ichor,
                gc_ai::Faction::Choir => HitStyle::Crystal,
                // Only the dead bleed ghost-light.
                gc_ai::Faction::CarrionConcord if self.units.undead(unit) => HitStyle::Ghost,
                gc_ai::Faction::CarrionConcord => HitStyle::Flesh,
            };
            let armoured = stats.shield || stats.melee_defence >= ARMOURED_DEFENCE;
            let chest = at + glam::Vec3::Y * (SOLDIER_HEIGHT * 0.6);
            self.effects.blow(chest, i.dir, i.hit, style, armoured);
            // The kills are heard first, if there are too many to hear.
            if heard
                && (sounded < sounds::HITS_PER_FRAME || i.hit == puppets::Hit::Killed)
                && let (Some(sounds), Some(striker)) =
                    (&self.sounds, self.units.stats.get(usize::from(i.striker)))
            {
                sounded += 1;
                let by = (self.units.factions.get(usize::from(i.striker)))
                    .map_or(0, |f| f.index() as u8);
                let weapon = sounds::Weapon::of(striker);
                sounds.blow(i.pos, i.hit, style, armoured, weapon, by);
            }
        }
    }

    /// The sieges on screen (see [`siege`]): shots at buildings, chunks,
    /// stuck arrows and rubble as boxes, and dust, smoke, fire and sparks as
    /// particles. Their sounds play here too.
    pub(crate) fn push_siege(&mut self, cull: &gc_render::Cull, dt: f32) {
        let standing = self.known.iter().map(|v| v.handle);
        let heights = standing!(self);
        self.siege.push(
            |p| heights.base(p),
            &mut self.wakes,
            gc_render::MAX_BOX_INSTANCES - BOX_ROOM_AFTER_CORPSES,
            self.art.as_mut(),
            &mut self.instances,
        );
        for (p, y) in self.siege.burning() {
            self.effects.fire_trail(Vec3::new(p.x, y, p.y), 0.3, dt);
        }
        self.siege.emit_damage(standing, |at, radius| {
            cull.in_view(at, radius) || cull.sees(at, radius)
        });
        let catching_up = self.online.is_some() && self.menu.net().catching_up();
        let particles = self.siege.take_particles();
        // Replayed blows would burst out all at once at stale spots.
        if !catching_up {
            self.renderer.spawn_particles(&particles);
        }
        for noise in self.siege.drain_noises() {
            if let Some(sounds) = self.sounds.as_ref().filter(|_| !catching_up) {
                sounds.siege(noise);
            }
        }
    }

    /// Volleys in flight: a few arrows each, arcing from the archers to where
    /// they aimed, at `now` (the simulation's time in ticks, interpolated).
    /// Arrows loosed out of a wood or into one stick in the branches as often
    /// as the simulation's trees catch them. Only a picture; the simulation
    /// decides what they hit. Those that come down stay (`leave_marks`).
    ///
    /// `dt` is the effects' clock since the last frame, for what the shots
    /// draw behind them.
    pub(crate) fn push_arrows(&mut self, now: f32, dt: f32) {
        self.wakes.clear();
        let terrain = self.world.terrain();
        // An arrow is drawn while it flies over ground in sight.
        let (reveal, fog) = (self.reveal_all, &self.fog);
        let seen = |p: Vec2| reveal || fog.sees_at(p);
        let mut models = 0;
        for v in self.world.volleys() {
            // A tower's arrows leave from the top of its model and come down
            // to the usual height by the end of the flight.
            let start = v
                .shooter
                .tower()
                .and_then(|h| self.world.structures()?.get(h))
                .and_then(|s| {
                    let drawn = self.art.as_ref().and_then(|art| {
                        let look = art.looks.model_of(&s)?;
                        Some(art.looks.top(look))
                    });
                    let role = self.buildings.stats.get(usize::from(s.building));
                    drawn.or(role.map(|b| buildings::height_of(b.role)))
                })
                .map(|top| top.max(ARROW_HEIGHT));
            let flight_ticks = (v.impact_tick - v.launch_tick).max(1) as f32;
            let flown = ((now - v.launch_tick as f32) / flight_ticks).clamp(0.0, 1.0);
            let flight = field::Flight::new(v.launch_tick, v.from, v.aim, |p| {
                terrain.cover(p) == gc_sim::Cover::Wood
            });
            let lifted = |t: f32| start.map_or(ARROW_HEIGHT, |top| top + (ARROW_HEIGHT - top) * t);
            let hm = &self.heightmap;
            // The way arrow `k` of this kind points at `t`: along the map
            // and, in radians, nose up.
            let heading = |k: Option<usize>, t: f32| {
                let place = |t: f32| {
                    let at = k.map_or_else(|| flight.from.lerp(flight.aim, t), |k| flight.at(k, t));
                    let height = hm.drawn_height(at.x, at.y) + lifted(t) + flight.arc(v.kind, t);
                    (at, height)
                };
                let (a, b) = (place((t - 0.02).max(0.0)), place((t + 0.02).min(1.0)));
                let along = (b.0 - a.0).normalize_or(flight.dir);
                (along, (b.1 - a.1).atan2(a.0.distance(b.0)))
            };
            // What a war machine or a tower's engine throws is itself.
            let (missile, shots) = (self.arrows.told(v.id))
                .filter(|_| self.spells.on())
                .unwrap_or_default();
            if !missile.is_light()
                && let Some(art) = self.art.as_mut()
                && let Some(model) = art.props.missiles[missile as usize]
            {
                let seconds = flight_ticks / gc_sim::TICKS_PER_SECOND as f32;
                // A war machine's fly high; those of one salvo a breath
                // after each other.
                let kind = match missile {
                    Missile::Bolt | Missile::Harpoon => TowerShot::Bolt,
                    Missile::Rocket => TowerShot::Arrows,
                    _ => TowerShot::Blast,
                };
                for k in 0..missile.drawn(shots) {
                    let one = missile.drawn(shots) == 1;
                    let place = |t: f32| {
                        let t = t.clamp(0.0, 1.0);
                        let at = if one {
                            flight.from.lerp(flight.aim, t)
                        } else {
                            flight.at(k, t)
                        };
                        let up = hm.drawn_height(at.x, at.y) + lifted(t) + flight.arc(kind, t);
                        Vec3::new(at.x, up + 0.15, at.y)
                    };
                    let here = place(flown);
                    let flat = Vec2::new(here.x, here.z);
                    if !seen(flat) {
                        continue;
                    }
                    let ground = |p: Vec2| hm.drawn_height(p.x, p.y);
                    let turn = now * 0.45 + k as f32;
                    missile.draw(art, model, place, flown, ground, flight.dir, turn);
                    self.wakes.extend(missile.fly(
                        self.effects.recipes(),
                        |ago| place(flown - ago / seconds),
                        now / gc_sim::TICKS_PER_SECOND as f32,
                        dt,
                    ));
                }
                continue;
            }
            // A tower's bolt or blast is one round, straight at its aim.
            if v.kind != TowerShot::Arrows {
                let at = flight.from.lerp(flight.aim, flown);
                if !seen(at) {
                    continue;
                }
                let lift = lifted(flown) + flight.arc(v.kind, flown);
                let bolt = v.kind == TowerShot::Bolt;
                if let Some(art) = self.art.as_mut()
                    && let Some(model) = art.props.missiles[if bolt {
                        Missile::Bolt
                    } else {
                        Missile::FirePot
                    } as usize]
                {
                    let (facing, pitch) = heading(None, flown);
                    // The models' origins are their middles, the boxes'
                    // lifts their bottoms. A pot does not tip.
                    let (up, pitch) = if bolt { (0.07, pitch) } else { (0.21, 0.0) };
                    let prop = Prop {
                        facing,
                        pitch,
                        lift: lift + up,
                        ..Prop::at(at)
                    };
                    if props::put(art, model, prop, hm.drawn_height(at.x, at.y)) {
                        continue;
                    }
                }
                if bolt {
                    self.instances.push(BoxInstance {
                        pos: at.to_array(),
                        facing: flight.dir.to_array(),
                        size: field::BOLT_SIZE,
                        color: field::BOLT_COLOR,
                        lift,
                    });
                } else {
                    for (size, color, up) in [
                        (field::BLAST_SIZE, field::BLAST_COLOR, 0.0),
                        (field::BLAST_FUSE_SIZE, field::BLAST_FUSE_COLOR, 0.3),
                    ] {
                        self.instances.push(BoxInstance {
                            pos: at.to_array(),
                            facing: flight.dir.to_array(),
                            size,
                            color,
                            lift: lift + up,
                        });
                    }
                }
                continue;
            }
            for k in 0..field::ARROWS_PER_VOLLEY.min(v.shots as usize) {
                // A caught arrow stops in the branches over the archers or
                // over its target, and hangs there until the volley lands.
                let t = flown.min(flight.stop(k));
                let at = flight.at(k, t);
                if !seen(at) {
                    continue;
                }
                let lift = lifted(t) + flight.arc(TowerShot::Arrows, t);
                // Those the camera does not see take none of the models' room.
                let up = hm.drawn_height(at.x, at.y) + lift;
                if (self.art.as_ref()).is_some_and(|art| {
                    !(art.view.cull).sees(glam::Vec3::new(at.x, up, at.y), field::ARROW_SIZE[2])
                }) {
                    continue;
                }
                if models < field::MAX_ARROW_MODELS
                    && let Some(art) = self.art.as_mut()
                    && let Some(model) = art.props.missiles[missile as usize].or(art.props.arrow)
                {
                    let (facing, pitch) = heading(Some(k), t);
                    let prop = Prop {
                        facing,
                        pitch,
                        lift: lift + field::ARROW_SIZE[1] * 0.5,
                        scale: missile.scale(),
                        ..Prop::at(at)
                    };
                    models += 1;
                    if props::put(art, model, prop, hm.drawn_height(at.x, at.y)) {
                        continue;
                    }
                }
                self.instances.push(BoxInstance {
                    pos: at.to_array(),
                    facing: flight.dir.to_array(),
                    size: field::ARROW_SIZE,
                    color: field::ARROW_COLOR,
                    lift,
                });
            }
        }
    }
}
