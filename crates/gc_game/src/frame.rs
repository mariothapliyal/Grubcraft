//! One frame of the game: what came in, the match, the picture, the sound.

use std::time::{Duration, Instant};

use gc_platform::tagged_alloc::Tag;
use gc_platform::{logln, tagged_alloc};
use gc_render::{BoxInstance, FrameParams, SoldierInstance};
use gc_sim::{Growth, MoraleState};
use glam::{Vec2, Vec3};

use crate::art::Size;
use crate::block_stance::{block_of, stance_of};
use crate::convert::{banner_model, drawn_pose, from_fx_vec, fx_to_f32, fx_vec};
use crate::models::Action;
use crate::standards::{general_colour, mid_of, push_edges, push_standard, regiment_mark};
use crate::startup::SKIPPED_FRAME_PAUSE;
use crate::watch::{firm_ground, in_sight};
use crate::{
    BANNER_LIFT, BANNER_SIZE, BOX_ROOM_AFTER_CORPSES, COMMANDER_POLE, GENERAL_SCALE, HUMAN,
    Running, SOLDIER_HEIGHT, SPEEDS, aftermath, ambient, art, atmosphere, buildings, camera,
    cinema, cocoon, color_of, dam_kit, dev_views, effects, folk, frame_clock, known, lens, lights,
    models, motion, opening, person_body, person_ranged, profile, props, puppets, siege, sounds,
    spells, tracks,
};

/// How far a man finishing one on the ground bends his chest and head down
/// to him, as `SoldierInstance::look` pitches (127 is an eighth of a turn).
const FINISH_PITCH: i8 = 110;

/// Commander View block height and banner, in tiles.
const COMMANDER_BLOCK_HEIGHT: f32 = 0.6;
const COMMANDER_FLAG: [f32; 3] = [2.6, 1.8, 0.25];

/// The most burning tiles drawn ablaze at once: across a bigger fire,
/// every so many (each also lights the ground).
const MOST_FIRES_DRAWN: usize = 96;

/// How long the marker under an attacked regiment shows.
const ATTACK_MARK: Duration = Duration::from_millis(700);

/// The flag over a regiment of yours that no enemy can see
/// (docs/20-ambushes.md): moss green, above the treetops.
const HIDDEN_FLAG: [f32; 3] = [0.9, 0.5, 0.12];

/// The moss of a standard's cloth, duller than the plain flag's: the cloth
/// is far bigger. In grass, with no treetops to clear, it stands this much as
/// high.
const HIDDEN_CLOTH: [u8; 3] = [82, 120, 58];
const HIDDEN_IN_GRASS: f32 = 0.6;

/// A regiment's burning torches (picture only): one warm light over the
/// block, `TORCH_LIGHT_HEIGHT` tiles up, reaching `TORCH_LIGHT_RADIUS` (what
/// the simulation's torchlight reveals is 10 tiles from the block's edge; the
/// light a little less, since the nearest 24 lights share the frame), one
/// more for every `TORCH_LIGHT_SPACING` tiles of a wide front (at most
/// three); and about a quarter of the soldiers hold a flame at
/// `TORCH_HEIGHT` of their height.
const TORCH_LIGHT_HEIGHT: f32 = 1.4;
const TORCH_LIGHT_RADIUS: f32 = 7.0;
const TORCH_LIGHT_STRENGTH: f32 = 0.8;
const TORCH_LIGHT_SPACING: f32 = 9.0;
const TORCH_HEIGHT: f32 = 0.8;
const TORCH_FIRE: [u8; 3] = [255, 160, 70];

/// The Brood's glow at night (their Grub lime, `docs/24`): a faint, small
/// light over each Brood regiment that is not burning torches.
const GRUB_LIME: [u8; 3] = [150, 235, 70];
const GRUB_LIGHT_RADIUS: f32 = 4.0;
const GRUB_LIGHT_STRENGTH: f32 = 0.4;

/// Whether a soldier with this `phase` (a stable number in [0, 1)) carries
/// a lit torch: a quarter of them.
pub(super) fn torch_bearer(phase: f32) -> bool {
    (phase * 64.0) as u32 & 3 == 0
}

/// How high the hidden flag flies over the regiment, and its colour.
const HIDDEN_LIFT: f32 = 3.4;
const HIDDEN_COLOR: [u8; 4] = [95, 150, 70, 120];

/// How much the picture is sharpened in the ride and first person, where
/// ground, bark and cloth are seen a few paces off (`Cinema::sharpen`).
const EYE_LEVEL_SHARPEN: f32 = 0.7;

/// How near a building a regiment's centre stands, past half its depth, to
/// be at the wall (the simulation lets its front rank reach about two tiles
/// from it).
const WALL_REACH: f32 = 3.4;

/// How far from the tile they clear workers stand and swing, in tiles.
const CUT_REACH: f32 = 2.4;

/// How far a ram draws back between its blows, in tiles.
const RAM_DRAW: f32 = 0.5;

/// `angle` radians as a look's i8, where 127 is `full`.
pub(super) fn look_angle(angle: f32, full: f32) -> i8 {
    (angle / full * 127.0).round().clamp(-127.0, 127.0) as i8
}

impl Running {
    pub(super) fn frame(&mut self) {
        profile::zone!("frame");
        let frame_from = Instant::now();
        gc_ui::keys::show(&self.menu.settings().keys);
        // A film (`GC_FILM`, screen.rs in gc_render) is drawn slower than it
        // plays: each frame is a thirtieth (or so) of a second of the match.
        // (An online match keeps to the real clock, which paces its turns.)
        let now = if dev_views::filming() && self.online.is_none() {
            self.last_frame + Duration::from_secs(1) / dev_views::film_rate()
        } else {
            Instant::now()
        };
        let gap = now - self.last_frame;
        if self.stats.frames > 0 {
            self.stats.frame_max = self.stats.frame_max.max(gap);
        }
        let dt = gap.min(Duration::from_millis(250));
        self.last_frame = now;
        if let Some(sounds) = &mut self.sounds {
            sounds.tick_clock(gap);
        }
        // The screen's refresh rate, asked of the OS once a second (it is a
        // display mode query on a Mac), for the frame cap and the budget.
        if self
            .refresh
            .is_none_or(|(at, _)| now.duration_since(at) >= Duration::from_secs(1))
        {
            let hz = (self.window.current_monitor())
                .and_then(|m| m.refresh_rate_millihertz())
                .map_or(0, |mhz| mhz.div_ceil(1000));
            self.refresh = Some((now, hz));
        }
        self.frame_due = self.next_frame_due(now);
        let vsync = self.menu.settings().vsync;
        self.renderer.set_vsync(vsync);
        self.apply_fullscreen();
        self.update_camera(dt.as_secs_f32());
        self.stage_siege();
        self.stage_gate_march();
        self.stage_wall_scene();
        self.stage_bridge_scene();

        // Fixed-rate simulation; render interpolates between the last two
        // ticks. Pause and slow motion scale game time, not the camera.
        let game_dt = if self.paused {
            Duration::ZERO
        } else {
            dt.mul_f32(self.pace())
        };
        self.poll_loading();
        let ticks_from = Instant::now();
        self.play_match(now, game_dt);
        let ticks_took = ticks_from.elapsed();
        self.read_art_ahead();
        self.look_at_buildings();
        self.look_at_own_zone();
        self.update_post_game();
        // (While the war scroll is painted, the rest of the frame draws the
        // past instead of the match: `leave_stage` puts it back.)
        let real_dt = dt;
        let (dt, game_dt) = self.enter_stage(dt, game_dt);
        let alpha = self.alpha;
        // Riding with a regiment: its camera follows where it is drawn now.
        self.update_ride(dt.as_secs_f32());
        self.sync_look_grab();
        self.dev_view();
        let camera = self.active_camera();
        let (view_proj, eye, forward) = (camera.view_proj(), camera.eye(), camera.forward());
        let (scene_focus, scene_distance) = camera.scenery_view();
        let lens_zoom = camera.zoom_distance();
        let pixel_scale = camera.pixel_scale(self.window.inner_size().height as f32);
        // A low camera sees a long strip of ground: spend the shadow map's
        // texels on what is near it.
        self.renderer.set_shadow_range(
            (self.ride.is_some() || self.opening.is_some()).then_some(camera::RIDE_SHADOW_RANGE),
        );

        self.instances.clear();
        self.boxed.clear();
        if let Some(rect) = self.selection_box() {
            self.regiments_in_box(rect);
        }
        if self.drawing_road() {
            self.record_road();
        }
        if self.road_drawn() {
            self.push_road_preview();
        } else if let Some(order) = self.drag_order() {
            self.plan_order(order);
            self.push_order_preview();
        }
        self.push_order_marks();
        // The unit viewer shows one model on a bare field: none of the
        // battlefield is drawn behind it, nor behind the loading screen.
        let viewing = self.viewer.is_some() || self.loading.is_some();
        if !viewing {
            self.settle_wall_lines();
            self.settle_ditches();
            self.push_placement_ghost();
            self.push_building_ghost();
            self.push_wall_ghost();
            self.push_plan_ghosts();
            self.push_clearing_marks();
            self.push_power_aim();
            self.push_rumour_aim();
            self.siege.set_density(self.preset().effects_density());
            // Behind the menu its time stands still, as the particles' do.
            let siege_dt = if self.menu_open && self.online.is_none() {
                0.0
            } else {
                game_dt.as_secs_f32()
            };
            let standing = standing!(self);
            (self.siege).advance(siege_dt, |p| standing.base(p));
            self.settle_decks();
            self.note_building_looks();
            self.push_buildings();
        }
        self.puppets.advance(game_dt.as_secs_f32());
        let world = &self.world;
        self.puppets.pair(|a, b| world.hostile(a, b));
        // The simulation's time, in ticks, interpolated as the regiments are.
        let now = world.tick_count() as f32 - 1.0 + alpha;
        self.puppets.champions(world.challenge(), now);
        self.puppets.generals(world.generals(), now);
        let marked = self
            .attack_mark
            .filter(|(_, at)| at.elapsed() < ATTACK_MARK)
            .map(|(h, _)| h);
        // A selected tower's chosen target stays marked while it holds.
        let tower_target = self.picked_structure().and_then(|h| self.tower_focus(h));
        let cull = self.renderer.cull(view_proj, &self.sure_islands());
        let counts_as = pixel_scale * self.quality().spend.detail();
        if let Some(art) = &mut self.art {
            art.begin(eye, forward, counts_as, cull);
            self.renderer
                .set_contact_reach(art::contact_reach(art.man_height, counts_as));
        }
        if !viewing {
            self.push_building_models();
            self.push_landmarks();
            self.push_graves();
            self.push_sprung();
            self.push_crows();
            self.push_creatures();
        }
        self.mark_shooting();
        if viewing {
            self.renderer.set_scenery_frame(&[], &[]);
        } else {
            self.push_scenery(scene_focus, scene_distance, &cull);
        }
        let viewer = self.sandbox.side;
        if let Some(zone) = self.world.deploy_zone(viewer).filter(|_| !viewing) {
            Self::push_zone_ring(
                &mut self.instances,
                from_fx_vec(zone.center),
                fx_to_f32(zone.radius),
            );
        }
        if !viewing {
            self.push_camp_marks();
            self.push_hamlet_marks();
            self.push_last_seen();
            self.push_site_marks();
            self.push_plea_mark();
            self.push_titan_marks();
            self.push_standard_marks();
            self.push_siege_marks();
            self.push_council_marks();
        }
        // Flags and banners grow as the Commander View pulls back, so they
        // stay readable.
        let zoom = self.banner_zoom();
        let ridden = self.ride.as_ref().map(|ride| ride.regiment);
        // The hero the view is with, and only if it is at his own eye: then
        // his body is drawn round it (see `person_body`).
        let held = self.embodied();
        let third = (self.ride.as_ref()).is_some_and(|r| r.camera.is_third_person());
        let embodied = held.filter(|_| !third);
        let own = embodied.and_then(|h| self.own_body(h));
        let haste_glow = self.haste_glow();
        // From the hero's eye, soldiers of friends within a step of it are
        // not drawn (docs/46, 4.6): one shoved through the hero would fill
        // the view.
        let near_eye = embodied.and(self.take_eye());
        // Soldiers stand only where a regiment of theirs could walk (an
        // open gate is ground to them; a shut one is wall), and in plain
        // walking line of their block's centre: not up a cliff face onto
        // the plateau beside a column marching under it, nor down into the
        // ravine below, nor behind a wall the block stands beside.
        let nav = self.world.nav();
        let firm = |owner, centre: Vec2, extent: f32| firm_ground(nav, owner, centre, extent);
        // Soldiers on a finished bridge stand on its deck, as high as it is
        // drawn there. Most maps have none, and then this is one test of
        // an empty list.
        let world = &self.world;
        let terrain = world.terrain();
        let (decks, hm) = (&self.decks, &self.heightmap);
        let (dams, ditches) = (&self.dam_layout, &self.ditches);
        let standing = standing!(self);
        let wet = |p: Vec2| hm.water_at(p.x, p.y) > hm.height_at(p.x, p.y) && !standing.on_ice(p);
        let deck = |p: Vec2| {
            if !terrain.on_deck(fx_vec(p)) {
                // On an earth bank, down in a ditch, on a frozen river or
                // in a low one: all meet the ground beside them.
                let lift = standing.lift(p);
                return puppets::Stand {
                    lift,
                    joined: lift != 0.0,
                    ..puppets::Stand::ground(p)
                };
            }
            // A dam's walkway stands on the river line plane the dam is
            // drawn on (the surface), not the deck height of a bridge.
            if dams.has_at(p) {
                return puppets::Stand {
                    lift: dam_kit::DAM_TOP + standing.plane_lift(p),
                    ..puppets::Stand::ground(p)
                };
            }
            match decks.footing(p, || wet(p)) {
                Some((at, top)) => puppets::Stand {
                    at,
                    lift: top - standing.base(at),
                    joined: true,
                },
                None => puppets::Stand::ground(p),
            }
        };
        // Footsteps and wear follow the effects clock: none behind the menu
        // or while it stands still.
        let fx_dt = if self.menu_open && self.online.is_none() {
            0.0
        } else {
            game_dt.as_secs_f32() * self.effects.time_scale()
        };
        let marked_out = !self.on_stage() && !dev_views::bare();
        for r in self.world.regiments.iter().take_while(|_| !viewing) {
            // Enemies hidden in woods and tall grass aren't drawn (their
            // soldiers keep marching out of sight, below).
            let seen = self.reveal_all || self.world.sees(viewer, r.handle);
            // Fighting dirties soldiers wherever the fight is, drawn or not.
            self.aftermath
                .tend(r.handle, r.engaged, self.world.is_worker(r.handle), fx_dt);
            let (pos, facing) = drawn_pose(&self.prev_positions, self.alpha, &r);
            // The hero the view is pulled back from is drawn where the eye
            // is, ahead of the sim by what the keys have asked.
            let pos = if held == Some(r.handle) {
                pos + self.person_lead
            } else {
                pos
            };
            let friendly = !self.world.stances().hostile(viewer, r.owner);
            let [cr, cg, cb] = color_of(&self.parties, r.owner);
            let selected =
                self.selected.regiments().contains(&r.handle) || self.boxed.contains(&r.handle);
            let stats = &self.units.stats[r.unit as usize];
            let (file_spacing, rank_spacing) = stats.spacing(r.formation);
            let (file_spacing, rank_spacing) = (fx_to_f32(file_spacing), fx_to_f32(rank_spacing));
            let size = stats.block_size_in(r.formation, r.files, r.models);
            // Looked at where the block is drawn, so its ranks loosen as
            // its drawn corners cross into the trees.
            let under_trees =
                terrain.under_trees(fx_vec(pos), gc_fixed::Angle::of_vec(fx_vec(facing)), size);
            let (width, depth) = (fx_to_f32(size.0), fx_to_f32(size.1));
            // Marks of a regiment on a wall sit on the wall top.
            let up = self.mark_lift(&r);
            let marks = self.instances.len();
            // No plate under the regiment we ride with: the eye is inside it
            // and the plate would fill the view.
            if seen
                && (selected || marked == Some(r.handle) || tower_target == Some(r.handle))
                && ridden != Some(r.handle)
            {
                // Brighter than the team colour, to be seen on any ground.
                let lit = |c: u8| 255 - (255 - c) / 4 * 3;
                let color = if selected {
                    [lit(cr), lit(cg), lit(cb), 255]
                } else {
                    [255, 40, 20, 255]
                };
                let size = Vec2::new(width + 0.5, depth + 0.5);
                regiment_mark(pos, facing, size, color, up, &mut self.instances);
            }
            let stance = stance_of(&self.world, &r, stats);
            let block = block_of(&r, stats, pos, facing, under_trees, stance);
            self.puppets.faced_about(r.handle, r.abouts);
            self.puppets.set_bodies(
                r.handle,
                (self.world.men_off_slot(r.handle))
                    .map(|v| Vec2::new(fx_to_f32(v.x), fx_to_f32(v.y))),
            );
            // Manning a wall, the soldiers stand on its tiles.
            // At the head of a ladder they stand in their block, lifted to
            // the wall top, with ladders against the wall below them.
            let ladder = r
                .climber
                .then(|| buildings::ladder_props(&self.world, &self.buildings, r.handle, pos))
                .flatten();
            if let Some((_, _, top)) = ladder {
                // On a kit wall, the head of the ladder is its runs' top.
                let kit_top = (self.world.wall_tiles(r.handle).first())
                    .and_then(|&t| self.world.structures()?.get(t))
                    .and_then(|s| self.kit_top(&s));
                self.puppets
                    .stand_on_ladder(r.handle, kit_top.unwrap_or(top));
            } else if r.on_wall
                || self.puppets.on_wall(r.handle)
                || self.puppets.on_ladder(r.handle)
            {
                let slots = self.manned_slots(r.handle);
                self.puppets.stand_on_wall(r.handle, slots.into_iter());
            }
            let winding = self.world.winding(r.handle);
            self.puppets
                .wind_along(r.handle, winding.iter().map(|&p| from_fx_vec(p)));
            // Men nobody can see only keep their places (and fall): those
            // hidden, out of sight of camera and sun, or under a Commander
            // View block. The hero whose eye the view is at keeps his
            // puppets whole, or the foe before him loses his partner.
            let extent = self.puppets.extent(&block);
            let watched = seen
                && !self.commander
                && (embodied == Some(r.handle) || {
                    let ground = self.heightmap.height_at(pos.x, pos.y);
                    let up = ground + self.puppets.wall_top(r.handle);
                    let model = self.units.models.get(r.unit as usize).copied().flatten();
                    let body = (model.zip(self.art.as_ref())).map_or(
                        Size::soldier(SOLDIER_HEIGHT, SOLDIER_HEIGHT),
                        |(model, art)| art.sizes[model],
                    );
                    in_sight(&cull, pos, up, extent, body)
                });
            self.puppets.set_watched(r.handle, watched);
            // How workers clear a tile, and where its trees should fall from
            // (the regiment's centre, when the viewer sees it; else straight
            // as they stood), whether or not they are on screen.
            let clearing_style = (self.units.factions.get(usize::from(r.unit)))
                .map_or(ambient::Style::Fell, |&f| ambient::Style::of(f));
            if let Some(tile) = (self.world.clearing_tile_of(r.handle)).filter(|_| !block.routing) {
                let tile_centre = Vec2::new(tile.0 as f32 + 0.5, tile.1 as f32 + 0.5);
                let from = if seen { pos } else { tile_centre };
                self.ambient.felling.cutting(tile, from, clearing_style);
            }
            if let (true, Some((spots, facing, top))) = (seen, ladder) {
                let faction = self.units.factions.get(usize::from(r.unit));
                for at in spots {
                    if let Some(art) = self.art.as_mut()
                        && let Some(model) = faction.and_then(|f| art.props.ladders[f.index()])
                    {
                        let prop = props::Prop {
                            facing,
                            scale: props::ladder_scale(art, model, top),
                            still: true,
                            ..props::Prop::at(at)
                        };
                        let ground = self.heightmap.drawn_height(at.x, at.y);
                        if props::put(art, model, prop, ground) {
                            continue;
                        }
                    }
                    self.instances.push(BoxInstance {
                        pos: at.to_array(),
                        facing: facing.to_array(),
                        size: [0.5, top + 0.2, 0.1],
                        color: [120, 84, 48, 255],
                        lift: 0.0,
                    });
                }
            }
            if !seen {
                self.puppets.update_on(
                    &block,
                    r.owner,
                    game_dt.as_secs_f32(),
                    firm(r.owner, block.centre, extent),
                    deck,
                    |_, _| {},
                );
                continue;
            }
            // Not in a painted scene or a shot with the interface off.
            if block.disorder > 0.0 && marked_out {
                Self::push_disorder_outline(
                    &mut self.instances,
                    pos,
                    facing,
                    width,
                    depth,
                    block.disorder,
                    r.handle.index,
                );
            }
            // A regiment hasted, marching, steadfast, summoned, sung to,
            // eaten by acid or choked by spores glows round its block.
            let auras = [
                (buildings::Aura::Haste, self.world.regiment_haste(r.handle)),
                (buildings::Aura::March, self.world.regiment_march(r.handle)),
                (
                    buildings::Aura::Steadfast,
                    self.world.regiment_steadfast(r.handle),
                ),
                (
                    buildings::Aura::Spectral,
                    self.world.regiment_summoned(r.handle),
                ),
                (buildings::Aura::Sung, u16::from(r.sung)),
                (buildings::Aura::Acid, u16::from(r.acid)),
                (buildings::Aura::Spores, u16::from(r.spored)),
            ];
            // (With the effects' sheets they are drawn another way:
            // `spells.rs`.) A worker is no block to frame: a town of them
            // hurried would be a heap of squares. What harms one still shows.
            let worker = self.world.is_worker(r.handle);
            let auras = auras.map(|(aura, left)| {
                let harms = matches!(aura, buildings::Aura::Acid | buildings::Aura::Spores);
                (aura, if worker && !harms { 0 } else { left })
            });
            let old_look = !self.spells.on();
            self.spells.block(
                r.handle,
                spells::Body {
                    at: glam::Vec3::new(pos.x, self.heightmap.height_at(pos.x, pos.y) + up, pos.y),
                    facing,
                    half: Vec2::new(width, depth) * 0.5,
                    // (A hired or a borrowed one keeps its own people's light.)
                    faction: (self.units.factions.get(usize::from(r.unit)).copied())
                        .unwrap_or_else(|| self.faction_of(r.owner)),
                    auras: auras.map(|(_, left)| left),
                    cocoon: self.world.cocoon_of(r.handle).is_some(),
                },
            );
            for (aura, left) in auras {
                if left == 0 || !old_look {
                    continue;
                }
                buildings::push_regiment_aura(
                    aura,
                    pos,
                    facing,
                    (width, depth),
                    haste_glow,
                    &mut self.instances,
                );
            }
            // What flies above them flies as far above a deck, bank or ice.
            let raised = if r.on_wall { 0.0 } else { standing.lift(pos) };
            if !r.on_wall {
                let up = |p| standing.flat_lift(p);
                let everywhere = standing.afloat_anywhere();
                decks.carry(&mut self.instances, marks, &up, &wet, everywhere);
            }
            // Your regiments that no enemy can see carry a moss-green flag
            // above the treetops.
            // (Workers do without, as with the morale banner below: a dozen of
            // them cutting wood would be a dozen flags.)
            if !self.world.hostile(viewer, r.owner)
                && !self.world.is_worker(r.handle)
                && self.world.hidden(r.handle)
            {
                let [wide, high, thick] = HIDDEN_FLAG.map(|v| v * zoom);
                let lift = HIDDEN_LIFT * zoom;
                let faction = self.units.factions.get(usize::from(r.unit));
                let ground = self.heightmap.drawn_height(pos.x, pos.y);
                // The faction's own standard in moss, where it has a model.
                let planted = faction.is_some_and(|f| {
                    let Some(art) = self.art.as_mut() else {
                        return false;
                    };
                    let Some(model) = art.props.standards[f.index()] else {
                        return false;
                    };
                    let wooded = matches!(
                        (self.world.terrain()).growth(pos.x as i32, pos.y as i32),
                        Growth::Woods | Growth::Thicket
                    );
                    let short = if wooded { 1.0 } else { HIDDEN_IN_GRASS };
                    let prop = props::Prop {
                        facing,
                        scale: short * (lift + high) / props::STANDARD_POLE,
                        color: HIDDEN_CLOTH,
                        lift: raised,
                        ..props::Prop::at(pos)
                    };
                    props::put(art, model, prop, ground)
                });
                if !planted {
                    self.instances.push(BoxInstance {
                        pos: pos.to_array(),
                        facing: facing.to_array(),
                        size: [wide, high, thick],
                        color: HIDDEN_COLOR,
                        lift: lift + raised,
                    });
                }
            }
            let blink = self.started.elapsed().as_millis() % 600 < 300;
            // Workers carry no morale banner: they never rout and are not in
            // the battle line.
            let banner = match r.morale {
                _ if self.world.is_worker(r.handle) => None,
                // Drawn as a standard model with the scenery instead.
                m if !self.commander && banner_model(m).is_some_and(|b| self.scenery.draws(b)) => {
                    None
                }
                MoraleState::Steady => None,
                MoraleState::Wavering => blink.then_some([235, 170, 40, 200]),
                MoraleState::Routing => Some([245, 245, 240, 200]),
                MoraleState::Shattered => Some([110, 110, 110, 120]),
            };
            if self.commander {
                // One block per regiment with a tall banner: the flag shows
                // the team, or the morale colour when shaken.
                let first = self.instances.len();
                let shade = if selected { 255 } else { 210 };
                let tint = |c: u8| (u32::from(c) * shade / 255) as u8;
                self.instances.push(BoxInstance {
                    pos: pos.to_array(),
                    facing: facing.to_array(),
                    size: [width, COMMANDER_BLOCK_HEIGHT, depth],
                    color: [tint(cr), tint(cg), tint(cb), if selected { 90 } else { 0 }],
                    lift: 0.0,
                });
                // A pale strip along the front edge shows which way it faces.
                self.instances.push(BoxInstance {
                    pos: (pos + facing * (depth / 2.0 - 0.3)).to_array(),
                    facing: facing.to_array(),
                    size: [width, COMMANDER_BLOCK_HEIGHT + 0.1, 0.6],
                    color: [235, 230, 210, 0],
                    lift: 0.0,
                });
                let flag = banner.unwrap_or([cr, cg, cb, 0]);
                let size = COMMANDER_FLAG.map(|v| v * zoom);
                let faction = self.units.factions.get(usize::from(r.unit));
                let ground = self.heightmap.drawn_height(pos.x, pos.y);
                let stand = faction.and_then(|f| {
                    let art = self.art.as_mut()?;
                    let model = art.props.standards[f.index()]?;
                    Some((art, model, ground, raised))
                });
                // A model's cloth takes the colour only in part, so a
                // strip of it flies above as well.
                if stand.is_some() {
                    self.instances.push(BoxInstance {
                        pos: mid_of(pos, facing, size).to_array(),
                        facing: facing.to_array(),
                        size: [size[0], size[1] * 0.2, size[2]],
                        color: flag,
                        lift: COMMANDER_POLE[1] * zoom + size[1] * 0.3,
                    });
                }
                let (mid, lift) = push_standard(
                    &mut self.instances,
                    stand,
                    pos,
                    facing,
                    COMMANDER_POLE.map(|v| v * zoom),
                    size,
                    [flag[0], flag[1], flag[2]],
                );
                if self.menu.settings().high_contrast_banners {
                    push_edges(&mut self.instances, mid, facing, size, lift);
                }
                // (Its block lies over the banks of a ditch or a low river.)
                for mark in &mut self.instances[first..] {
                    mark.lift += raised.max(0.0);
                }
                // Keep the puppets marching (and falling) out of sight.
                self.puppets.update_on(
                    &block,
                    r.owner,
                    game_dt.as_secs_f32(),
                    firm(r.owner, block.centre, extent),
                    deck,
                    |_, _| {},
                );
                continue;
            }
            if let Some(color) = banner {
                self.instances.push(BoxInstance {
                    pos: pos.to_array(),
                    facing: facing.to_array(),
                    size: BANNER_SIZE,
                    color,
                    lift: BANNER_LIFT + up + raised,
                });
            }
            // A cocooned regiment is drawn as sacs, not its model.
            let cocooned = self.world.regiments.cocoon_of(r.handle).is_some();
            if !cocooned {
                self.husks.hatched(r.handle, self.puppets.time());
            }
            if embodied == Some(r.handle) && (own.is_none() || cocooned) {
                // An eye with no body to draw, or shut in a sac, but its puppets must keep
                // updating or the foe in front of it loses its partner.
                self.puppets.update_on(
                    &block,
                    r.owner,
                    game_dt.as_secs_f32(),
                    firm(r.owner, block.centre, extent),
                    deck,
                    |_, _| {},
                );
                continue;
            }
            let model =
                (self.units.models.get(r.unit as usize).copied().flatten()).filter(|_| !cocooned);
            if let (Some(model), Some(art)) = (model, self.art.as_mut()) {
                let (view, body) = (art.view, art.sizes[model]);
                let buckets = &mut art.buckets;
                let dress = &art.dress;
                let heightmap = &self.heightmap;
                let clips = &art.clips;
                let time = self.puppets.time();
                let highlight = if selected && held != Some(r.handle) {
                    70
                } else {
                    0
                };
                // Torches burn only in the dark.
                let dark = self.world.air().dark;
                let torchlit = r.torches && dark;
                // The tuning panel's multipliers (F10).
                let (torch_light, torch_flames, brood_glow) = (
                    self.atmosphere.extra(atmosphere::Extra::TorchLight),
                    self.atmosphere.extra(atmosphere::Extra::TorchFlames),
                    self.atmosphere.extra(atmosphere::Extra::BroodGlow),
                );
                let brood =
                    self.units.factions.get(usize::from(r.unit)) == Some(&gc_ai::Faction::Brood);
                let effects = &mut self.effects;
                let walked = self.world.terrain();
                // Torches give one warm light over the block, and more along
                // a wide front so a long line is lit all along; the Brood's
                // own glow (in the dark alone, and not over their torches,
                // the brighter light) is a faint lime one.
                let light = if torchlit {
                    let count = ((width / TORCH_LIGHT_SPACING).ceil() as i32).clamp(1, 3);
                    Some((
                        TORCH_FIRE,
                        TORCH_LIGHT_RADIUS,
                        TORCH_LIGHT_STRENGTH * torch_light,
                        count,
                    ))
                } else if brood && dark {
                    Some((
                        GRUB_LIME,
                        GRUB_LIGHT_RADIUS,
                        GRUB_LIGHT_STRENGTH * brood_glow,
                        1,
                    ))
                } else {
                    None
                };
                if let Some((colour, radius, strength, count)) = light {
                    // A flicker of its own for each light that stays with the
                    // regiment, so a march does not make it strobe.
                    let seed = (r.handle.index as u8).wrapping_mul(53)
                        ^ (r.handle.generation as u8).wrapping_mul(7);
                    let side = Vec2::new(facing.y, -facing.x);
                    for i in 0..count {
                        let along = (i as f32 - (count - 1) as f32 / 2.0) * TORCH_LIGHT_SPACING;
                        let at = pos + side * along;
                        effects.regiment_light(
                            glam::Vec3::new(at.x, standing.height(at) + TORCH_LIGHT_HEIGHT, at.y),
                            colour,
                            radius,
                            strength,
                            seed.wrapping_add((i as u8).wrapping_mul(29)),
                        );
                    }
                }
                let dirt = self.aftermath.dirt(r.handle);
                let engine = (self.units.breakers.get(usize::from(r.unit)))
                    .is_some_and(|b| *b != gc_sim::structures::Breaker::Regiment);
                // Soldiers at a building they attack face it: blades close
                // up to the wall and swing at it, archers shoot.
                let own_body = own.filter(|_| held == Some(r.handle));
                let siege = &mut self.siege;
                let wall = (self.world.siege_target(r.handle))
                    .and_then(|h| siege.look(h).copied())
                    .filter(|_| !block.routing && !r.engaged);
                let melee = stats.range.raw() == 0;
                let at_wall = wall
                    .is_some_and(|w| melee && !r.moving && w.gap(pos) <= depth / 2.0 + WALL_REACH);
                let lean = siege.lean(r.handle, at_wall, game_dt.as_secs_f32());
                // A ram draws back between blows and swings in to land each.
                let breaker = self.units.breakers.get(usize::from(r.unit)).copied();
                let ram = siege::Kind::of(!melee, breaker.unwrap_or_default()) == siege::Kind::Ram;
                let draw_back = siege
                    .since_struck(r.handle)
                    .filter(|_| ram && at_wall)
                    .map_or(0.0, |t| {
                        RAM_DRAW * (t.min(1.0) * std::f32::consts::PI).sin()
                    });
                // An engine is long: its nose comes to the wall, not its middle.
                let front = if engine { art.fronts[model] } else { 0.0 };
                if let Some(w) = wall {
                    siege.untouch(r.handle, w.handle);
                }
                let at_walls = wall.is_some() && !melee && siege.shooting(r.handle);
                // Where its volley is, while it stands shooting: none at
                // walls, where its men shoot round and round.
                let keeps = !r.moving && !r.engaged && !block.routing;
                let shot = (self.volleys[r.handle.index as usize].shot(r.handle, now, keeps))
                    .filter(|_| !at_walls);
                let shooting = shot.is_some() || at_walls;
                // Builders at a building going up (or being mended) turn
                // to it and swing their tools.
                let site = (self.world.building_target(r.handle))
                    .and_then(|h| self.world.structures()?.get(h))
                    .filter(|b| !block.routing && (!b.finished() || b.hp < b.max_hp))
                    .map(|b| {
                        let reach = f32::from(b.width.max(b.depth)) / 2.0 + 2.0;
                        (buildings::centre_of(b.tile, b.width, b.depth), reach)
                    });
                // Workers clearing land swing at the tile they are on.
                let cutting = self
                    .world
                    .clearing_tile_of(r.handle)
                    .filter(|_| !block.routing)
                    .map(|tile| {
                        let wood = self.world.terrain().growth(tile.0, tile.1) != Growth::Scrub;
                        (
                            tile,
                            Vec2::new(tile.0 as f32 + 0.5, tile.1 as f32 + 0.5),
                            wood,
                        )
                    });
                self.puppets.update_on(
                    &block,
                    r.owner,
                    game_dt.as_secs_f32(),
                    firm(r.owner, block.centre, extent),
                    deck,
                    |s, motion| {
                        let mut s = s;
                        if let Some(own) = own_body {
                            // Where the eye is, whatever his feet are at.
                            (s.pos, s.facing) = own.pose(s.facing);
                        } else if let Some(eye) = near_eye
                            && friendly
                            && person_ranged::hides_near_eye(eye, s.pos)
                        {
                            return;
                        }
                        // His head turns are from the way the puppets face him.
                        let puppet_facing = s.facing;
                        // At the wall: the ranks step up to it, and the front
                        // one swings.
                        let mut battering = None;
                        if let Some(w) = wall.filter(|_| s.fight.is_none() && s.speed <= 0.6) {
                            if melee && lean > 0.0 {
                                let stand =
                                    siege.stand_at(&w, s.pos, s.facing, lean, front, draw_back);
                                // (His own body stays round his eye.)
                                if own_body.is_none() {
                                    (s.pos, s.facing) = (stand.pos, stand.facing);
                                }
                                if let Some(near) = stand.swing {
                                    battering = Some(near);
                                    siege.touch(r.handle, near);
                                }
                            } else if !melee && shooting && own_body.is_none() {
                                s.facing = (w.centre() - s.pos).normalize_or(s.facing);
                            }
                        }
                        // On what bears him, or on the bed he wades on.
                        let drawn = standing.base(s.pos) + s.lift;
                        let feet = if s.lift > 0.0 {
                            drawn
                        } else {
                            heightmap.height_at(s.pos.x, s.pos.y) + ditches.stand(s.pos)
                        };
                        let at = glam::Vec3::new(s.pos.x, feet, s.pos.y);
                        let Some(spot) = view.place(body, at) else {
                            return;
                        };
                        let toward = if s.backing { -s.facing } else { s.facing };
                        // Beside a deck tile he is at the bridge's rail, over
                        // the water: he stirs neither it nor its bed.
                        let decked = |o: Vec2| walked.on_deck(fx_vec(s.pos + o * 0.7));
                        let at_rail = !decked(Vec2::ZERO)
                            && [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y]
                                .into_iter()
                                .any(decked);
                        let speed = if at_rail { 0.0 } else { s.speed };
                        effects.footstep(fx_dt, at, toward, speed, |p| {
                            let dry = walked.on_deck(fx_vec(Vec2::new(p.x, p.z)))
                                || standing.on_ice(Vec2::new(p.x, p.z));
                            if dry {
                                f32::MIN
                            } else {
                                let at = fx_vec(Vec2::new(p.x, p.z));
                                heightmap.water_at(p.x, p.z)
                                    + walked.river_level(at) as f32
                                        / gc_sim::terrain::HEIGHT_UNITS as f32
                            }
                        });
                        if torchlit && torch_bearer(s.phase) {
                            let hand = glam::Vec3::new(
                                s.pos.x - s.facing.y * 0.12,
                                drawn + body.height * TORCH_HEIGHT,
                                s.pos.y + s.facing.x * 0.12,
                            );
                            effects.torch(hand, fx_dt * torch_flames);
                        }
                        let look = models::look(s.look);
                        let ([wr, wg, wb], tone) = aftermath::worn([cr, cg, cb], look.tone, dirt);
                        let tone = models::tone_of(tone, engine);
                        // The rate keeps loops out of step; blows are timed by
                        // their own progress, so it leaves fights alone.
                        let seconds = time * look.rate + s.phase * 4.0;
                        // At the site and still: off on the way, they walk.
                        let working = site
                            .filter(|&(c, reach)| {
                                s.fight.is_none() && s.speed <= 0.25 && s.pos.distance(c) <= reach
                            })
                            .map(|(c, _)| c);
                        // At the tile they clear and still: swing at it.
                        let chopping = cutting.filter(|&(_, c, _)| {
                            s.fight.is_none() && s.speed <= 0.25 && s.pos.distance(c) <= CUT_REACH
                        });
                        let working = working.or(chopping.map(|(_, c, _)| c));
                        let facing = (working.filter(|_| own_body.is_none()))
                            .map_or(s.facing, |c| (c - s.pos).normalize_or(s.facing));
                        if let Some((_, c, wood)) = chopping {
                            let tool = at + Vec3::new(facing.x * 0.5, 0.9, facing.y * 0.5);
                            let target = Vec3::new(c.x, heightmap.height_at(c.x, c.y), c.y);
                            effects.chop(fx_dt, tool, facing, wood, clearing_style, target);
                        }
                        let volley = shot.and_then(|at| {
                            let clip = clips.clip(model, Action::Shoot)?;
                            let late = motion::VOLLEY_SPREAD * (2.0 * s.phase - 1.0);
                            motion::shot_frame(at, late, clips.release(model), clip.seconds())
                        });
                        let told = motion::Told {
                            now: time,
                            dt: game_dt.as_secs_f32(),
                            loops: seconds,
                            working: working.is_some() || battering.is_some(),
                            volley,
                            shooting: at_walls,
                            coarse: !spot.blends(),
                        };
                        let Some((pose, layers, flat)) =
                            motion::pose_of(clips, model, &s, &block, &told, motion)
                        else {
                            return;
                        };
                        // A blow bends him: round his own eye, his head stays
                        // where it is and the rest of him moves.
                        if own_body.is_some() {
                            let gone = clips.head_from_idle(model, pose, &layers);
                            let (pos, up) = person_body::hung_from_head(s.pos, facing, gone);
                            s.lift += up + standing.base(s.pos) - standing.base(pos);
                            s.pos = pos;
                        }
                        // Knocked down, his feet go where the fall puts them.
                        let feet = match s.fight {
                            Some(puppets::Move::Down(f)) => {
                                models::feet_as_posed(models::down_depth(f))
                            }
                            _ => 0,
                        };
                        // Finishing a man on the ground, he bends over him
                        // to strike down; else, near the camera, he flinches
                        // or turns his head (not when turned here to a wall,
                        // a tool or a stand on a wall top).
                        let (turn, turn_weight) = match s.head {
                            _ if s.stoop > 0.0 => ([0, FINISH_PITCH], s.stoop),
                            Some(h) if spot.lod == 0 && facing.dot(puppet_facing) > 0.99 => (
                                [
                                    look_angle(h.yaw, std::f32::consts::FRAC_PI_2),
                                    look_angle(h.pitch, std::f32::consts::FRAC_PI_4),
                                ],
                                view.detail(body.height, at),
                            ),
                            _ => ([0, 0], 0.0),
                        };
                        let turn_weight = (turn_weight * 255.0) as u8;
                        // The eye is at the height of a head at its true size.
                        let (color, scale) = if own_body.is_some() {
                            ([wr, wg, wb, tone], 1.0)
                        } else if s.general {
                            (
                                general_colour([wr, wg, wb], tone),
                                look.scale * GENERAL_SCALE,
                            )
                        } else {
                            ([wr, wg, wb, tone], look.scale)
                        };
                        buckets.push(
                            art::dressed(dress, model, s.look),
                            spot,
                            SoldierInstance {
                                pos: s.pos.to_array(),
                                facing: facing.to_array(),
                                frames: pose.rows,
                                flags: models::pose_flags(pose, highlight, flat),
                                color,
                                lift: s.lift,
                                scale,
                                feet,
                                look: turn,
                                look_weight: turn_weight,
                                layers,
                            },
                        );
                    },
                );
                continue;
            }
            let size = [
                (file_spacing * 0.6).min(0.45),
                SOLDIER_HEIGHT,
                (rank_spacing * 0.42).min(0.35),
            ];
            let color = [cr, cg, cb, if selected { 70 } else { 0 }];
            let instances = &mut self.instances;
            let time = self.puppets.time();
            let mut cocoon = (self.art.as_mut())
                .filter(|_| cocooned)
                .and_then(|art| Some((art.props.cocoon?, art, self.husks.sacs(r.handle))));
            let heightmap = &self.heightmap;
            let sac_size = ((file_spacing * 0.7).clamp(0.3, 0.6), SOLDIER_HEIGHT * 0.75);
            self.puppets.update_on(
                &block,
                r.owner,
                game_dt.as_secs_f32(),
                firm(r.owner, block.centre, extent),
                deck,
                |s, _| {
                    if let Some((model, art, sacs)) = &mut cocoon {
                        let ground = heightmap.drawn_height(s.pos.x, s.pos.y);
                        let prop = props::Prop {
                            facing: s.facing,
                            lift: s.lift,
                            scale: cocoon::swell(s.phase, time) * sac_size.0 / 0.6,
                            color: [cr, cg, cb],
                            highlight: color[3],
                            ..props::Prop::at(s.pos)
                        };
                        if props::put(art, *model, prop, ground) {
                            sacs.push(prop);
                            return;
                        }
                    }
                    if cocooned {
                        instances.extend(cocoon::sac(
                            (s.pos, s.facing),
                            s.lift,
                            s.phase,
                            time,
                            sac_size,
                            [cr, cg, cb],
                            color[3],
                        ));
                        return;
                    }
                    instances.push(BoxInstance {
                        pos: s.pos.to_array(),
                        facing: s.facing.to_array(),
                        size,
                        color,
                        lift: s.lift,
                    });
                },
            );
        }
        self.keep_arrows_in_the_fallen();
        self.look_over_the_field();
        let up_close = !self.commander && !viewing;
        if up_close {
            self.push_corpses(&cull);
        }
        self.push_husks(up_close);
        if let (Some(stage), Some(art)) = (&self.viewer, &mut self.art) {
            stage.push(art, &mut self.instances, color_of(&self.parties, HUMAN));
        }
        if let (Some(room), Some(art)) = (&self.showroom, &mut self.art) {
            let heightmap = &self.heightmap;
            let ground = |p: Vec2| heightmap.height_at(p.x, p.y);
            room.push(
                art,
                ground,
                self.puppets.time(),
                color_of(&self.parties, HUMAN),
            );
        }
        if !viewing {
            self.push_arrows(now, fx_dt);
            self.push_council_shots(now, fx_dt);
            self.push_siege(&cull, fx_dt);
            if !self.commander && self.art.as_ref().is_none_or(|a| a.crow.is_none()) {
                let standing = standing!(self);
                let (reveal, fog) = (self.reveal_all, &self.fog);
                self.aftermath.crows(
                    |p| standing.base(p),
                    |at, radius| {
                        cull.sees(at, radius) && (reveal || fog.sees_at(Vec2::new(at.x, at.z)))
                    },
                    &mut self.instances,
                    gc_render::MAX_BOX_INSTANCES - BOX_ROOM_AFTER_CORPSES,
                );
            }
            // (At a hero's eye they are bright slabs in the grass: only while
            // he gives orders.)
            if !self.in_person() || self.person_free {
                self.push_routes();
            }
            self.push_army_standards();
        } else {
            // Blows told while the unit viewer is open show nothing.
            drop(self.siege.take_particles());
        }
        if self.lens && !self.minds.is_empty() && !viewing {
            let lenses = lens::lenses(&self.minds);
            let parties = &self.parties;
            let (world, viewer, reveal) = (&self.world, self.sandbox.side, self.reveal_all);
            lens::push(
                &lenses,
                &self.minds,
                lens::scale_for(lens_zoom),
                |p| color_of(parties, p),
                |h| reveal || world.sees(viewer, h),
                &mut self.instances,
            );
        }
        if self.show_blocked && !viewing {
            self.instances.extend_from_slice(&self.blocked_marks);
        }
        // Last, with what room is left: the field's oldest arrows are the
        // least missed.
        if !self.commander && !viewing {
            self.arrows.push(
                &cull,
                self.fogged_viewer(),
                gc_render::MAX_BOX_INSTANCES,
                self.art.as_mut(),
                &mut self.instances,
            );
        }
        // Every model is in: arrows, standards and chips among them.
        if let Some(art) = &mut self.art {
            art.finish();
            if self.war_scroll.as_ref().is_some_and(|w| w.bare_stage()) {
                art.soldiers.clear();
                art.batches.clear();
            }
        }

        if self.loading.is_some() {
            self.hud.forget_hover();
            self.run_loading();
        } else if self.guide.is_some() {
            self.hud.forget_hover();
            self.run_guide();
        } else if self.post_game.is_some() && !self.menu_open {
            self.hud.forget_hover();
            self.run_post_game();
        } else if self.reading_scroll() && !self.menu_open {
            self.hud.forget_hover();
            self.run_war_scroll();
        } else if self.menu_open {
            self.hud.forget_hover();
            // A network battle goes on behind the menu.
            let offer = self.surrender_offer();
            self.menu.set_surrender(offer);
            self.run_menu();
        } else if self.opening.is_some() {
            self.hud.forget_hover();
            self.run_opening();
        } else if self.look_grabbed {
            self.run_person_hud();
        } else if self.hud_drawn() {
            self.run_hud();
        } else {
            self.hud.forget_hover();
            self.renderer.clear_ui();
        }

        let soft = self.spells.on();
        self.fog.update(
            self.last_frame,
            &mut self.renderer,
            &self.world,
            self.sandbox.side,
            self.heightmap.tiles,
            !self.reveal_all,
            soft,
        );
        // The opening flies over the land whole; what stands on it is still
        // only what the viewer may see.
        self.fog
            .draw_ground(&mut self.renderer, self.opening.is_none());
        self.refresh_camp_memory();
        self.refresh_hamlet_memory();
        self.refresh_settled_sites();
        // The land's own marks are the match's, not the past's.
        let staged = self.on_stage();
        if !staged {
            // (A Siege's opening flight shows the land of all.)
            let revealed = self.walls_revealed();
            let mut all = known::Known::default();
            let known = if revealed && !self.reveal_all {
                all.look(&self.world, &self.buildings, self.sandbox.side, true);
                &all
            } else {
                &self.known
            };
            self.river_picture.update(
                self.last_frame,
                &mut self.renderer,
                &self.world,
                self.heightmap.tiles,
                |tile| self.reveal_all || self.fog.sees_tile(tile),
            );
            self.land.update(
                self.last_frame,
                &mut self.renderer,
                &self.world,
                ((self.sandbox.side, revealed), known),
                self.heightmap.tiles,
                &self.buildings,
            );
        }
        // Dust, sparks and worn ground go with game time: still while paused
        // or behind the menu, slow in slow motion.
        let live = !self.paused && !(self.menu_open && self.online.is_none());
        let pace = if live {
            SPEEDS[self.speed] * self.film_pace()
        } else {
            0.0
        };
        let (side, reveal) = (self.sandbox.side, self.reveal_all);
        let eyes = tracks::Eyes::new(&self.world, &self.fog, side, reveal);
        if !staged {
            self.scars.update(
                self.last_frame,
                &mut self.renderer,
                &self.world,
                (side, reveal),
                (self.heightmap.tiles, pace),
                (&self.tracks, &eyes, self.siege.looks().copied()),
            );
        }
        let fx_speed = pace * self.effects.time_scale();
        self.renderer
            .set_effects_speed(fx_speed * self.stage_haste(real_dt));
        // Only soldiers the viewer sees scare the crows, so they give no
        // one away.
        let (world, viewer, reveal) = (&self.world, self.sandbox.side, self.reveal_all);
        self.aftermath.advance(
            dt.as_secs_f32() * fx_speed,
            (world.regiments.iter())
                .filter(|r| reveal || world.sees(viewer, r.handle))
                .map(|r| from_fx_vec(r.position)),
        );
        self.tend_ruins(
            dt.as_secs_f32() * fx_speed,
            live && !viewing && !self.commander,
            &cull,
        );
        if live && !viewing && !self.commander {
            self.tend_spills(dt.as_secs_f32() * fx_speed, &cull);
            self.tend_beacons(dt.as_secs_f32() * fx_speed, &cull);
        }
        // Blows behind the menu, in Commander View (where the soldiers are
        // blocks) and under the unit viewer show nothing, and don't pile up.
        if viewing || self.commander || !live {
            drop(self.puppets.drain_impacts());
        } else {
            self.show_blows(&cull);
        }
        let density = self.preset().effects_density();
        self.ambient.fell_demo(
            dt.as_secs_f32() * fx_speed,
            &mut self.camera.focus,
            &mut self.scenery,
        );
        // The demo lifts the fog too, so the villagers show.
        if self.ambient.hamlet_demo(&mut self.camera.focus) && self.online.is_none() {
            self.reveal_all = true;
        }
        let heightmap = &self.heightmap;
        let scenery = &self.scenery;
        self.ambient.felling.advance(
            dt.as_secs_f32() * fx_speed,
            &mut self.effects,
            |p| heightmap.height_at(p.x, p.y),
            |tile| scenery.occupied_at(tile),
        );
        for (at, down) in self.ambient.felling.drain_heard() {
            if let Some(sounds) = &mut self.sounds {
                sounds.felled(at, down);
            }
        }
        let (view_focus, view_distance) = self.view_focus();
        let mut sky = atmosphere::SkyView::of(&self.world);
        if self.opening.is_some() {
            sky = opening::film_sky(sky);
        }
        self.atmosphere.follow(sky);
        let mut look = self.atmosphere.look(
            dt.as_secs_f32(),
            heightmap,
            view_focus,
            view_distance,
            self.menu.settings().clarity,
        );
        // The unit viewer shows a model as made, not as the last rain left it.
        if self.viewer.is_some() {
            look = look.bare_land();
        }
        self.renderer.set_look(look);
        self.renderer
            .set_filmic(self.atmosphere.extra(atmosphere::Extra::Filmic) > 0.5);
        let wind = self.atmosphere.wind();
        self.renderer.set_wind([wind.x, wind.y]);
        // (Not from the saddle, where a bank round the eye would fill the
        // screen, nor over the unit viewer.)
        let fogless = self.ride.is_some() || self.viewer.is_some();
        // The simulation moves a bank once a second: the way it has gone
        // since is its next step's share.
        let second = gc_sim::TICKS_PER_SECOND;
        let share =
            ((self.world.tick_count() % second) as f32 + self.alpha).max(0.0) / second as f32;
        let banks = self.world.gut_fog().banks().iter().filter(|_| !fogless);
        let banks = banks.map(|b| {
            let step = crate::fx_to_f32(gc_sim::gut_fog::DRIFT_PACE) * share;
            let at = from_fx_vec(b.at);
            let at = at + (from_fx_vec(b.to) - at).clamp_length_max(step);
            let reach = gc_sim::gut_fog::BANK_TILES as f32;
            [at.x, at.y, reach, self.heightmap.surface_at(at.x, at.y)]
        });
        self.renderer.set_gut_fog(banks);
        // What the weather puts in the air, for the looks (mist banks on the
        // water, the rain and snow veils).
        let (rain, snow) = self.atmosphere.precipitation();
        self.renderer.set_air(gc_render::Air {
            mist: self.atmosphere.mist(),
            rain,
            snow,
            dust: self.atmosphere.dust(),
            // How far the view is from what it looks at, in tiles: the rain
            // the particles draw thins out with it, the veils take over.
            zoom: view_distance,
            eye: self.eye_height(),
            ride: self.ride.is_some() || self.opening.is_some(),
        });
        // The Graphics preset's share of the looks that cost more (the
        // resolution is `choose_resolution`'s).
        let quality = self.quality();
        self.renderer.set_quality(&quality);
        // Battery keeps fewer posed meshes of what stands still.
        let kept = if self.preset() == gc_ui::settings::GraphicsPreset::Battery {
            gc_render::STILL_CACHE_BYTES_BATTERY
        } else {
            gc_render::STILL_CACHE_BYTES
        };
        self.renderer.set_still_cache(kept);
        // The recipes make High's fire and Ultra's flashes by the same tier.
        self.effects.set_tier(quality.tier);
        self.siege.set_marks_tier(quality.tier);
        let sheets = self.renderer.effect_sheets();
        self.effects.set_sheets(sheets);
        self.siege.set_sheets(sheets);
        self.spells.set_on(sheets && self.renderer.spells_ready());
        if let Some(art) = &self.art {
            self.siege.set_skins(art.skins.clone());
        }
        self.renderer
            .set_full_blood(self.menu.settings().full_blood);

        // The water rises in a flood (docs/32-changing-land.md) and drops
        // in a dry summer (docs/38-living-waterways.md).
        let t = self.world.terrain();
        let rise = (t.water_line() - i32::from(t.water_level())) as f32
            / gc_sim::terrain::HEIGHT_UNITS as f32;
        self.renderer
            .set_water_level(self.heightmap.water_level() + rise);
        self.effects.set_flood(rise);
        self.effects.set_ground(look.wet, look.snow);
        // A battle that has just begun draws the bars; blows shook the screen
        // as they came in. Still while paused or behind the menu.
        // A rejoining player's catch-up replays old fights in a rush: they
        // neither shake the screen nor open a battle that began long ago.
        let deploying = self.world.deploying();
        if self.online.is_some() && self.menu.net().catching_up() {
            self.cinema.reset();
        } else if self.was_deploying && !deploying && self.match_started {
            self.cinema.battle_begins();
        }
        self.was_deploying = deploying;
        let settings = self.menu.settings();
        let preset = self.quality_override.unwrap_or(settings.graphics);
        let picture = self.cinema.frame(
            if live { dt.as_secs_f32() } else { 0.0 },
            settings.reduced_shake,
            !settings.clarity,
            self.opening.is_some() || (self.watching.is_some() && self.director.is_on()),
        );
        // Clarity keeps the picture plain: no softened edges, no shafts. The
        // shafts are for the ride camera, where the sky is in view.
        let plain = settings.clarity;
        let riding = self.ride.is_some() || self.opening.is_some();
        let tilt = if settings.tilt_shift && !plain && !riding && self.viewer.is_none() {
            1.0
        } else {
            0.0
        };
        let shafts = (riding && !plain && preset != gc_ui::settings::GraphicsPreset::Battery)
            .then(|| cinema::sun_shafts(view_proj, look.sun_dir()))
            .flatten();
        let picture = gc_render::Cinema {
            tilt,
            shafts: shafts.map_or(0.0, |(_, strength)| strength),
            sun: shafts.map_or([0.5; 2], |(uv, _)| uv),
            // The sharpen is another read of the whole picture, so Battery
            // (which keeps the GPU half idle) goes without it, as without
            // the shafts.
            sharpen: if riding && preset != gc_ui::settings::GraphicsPreset::Battery {
                EYE_LEVEL_SHARPEN
            } else {
                0.0
            },
            ..picture
        };
        self.renderer.set_cinema(picture);
        // Pollen, fireflies, leaves and whirlwinds, where the land has them;
        // not behind the menu or in the unit viewer, where nobody is looking
        // at the field.
        if live && !self.menu_open && self.viewer.is_none() {
            let sun = look.sun_dir().y;
            let (reveal, fog) = (self.reveal_all, &self.fog);
            self.ambient.touches.frame(
                dt.as_secs_f32() * fx_speed,
                view_focus,
                view_distance,
                sun,
                // Rain and snow beat them out of the air.
                match self.atmosphere.weather() {
                    (gc_render::Weather::Rain | gc_render::Weather::Snow, share) => {
                        density * (1.0 - share)
                    }
                    _ => density,
                },
                &self.heightmap,
                |tile| reveal || fog.sees_tile(tile),
                &mut self.effects,
            );
            self.ambient.touches.rises(
                dt.as_secs_f32() * fx_speed,
                view_focus,
                view_distance,
                sun,
                density,
                &self.heightmap,
                |tile| reveal || fog.sees_tile(tile),
                &mut self.effects,
            );
            let hm = &self.heightmap;
            self.ambient.caravans.dust(
                dt.as_secs_f32() * fx_speed,
                look.wet.max(look.snow),
                |p| hm.drawn_height(p.x, p.y),
                |tile| reveal || fog.sees_tile(tile),
                &mut self.effects,
            );
            ambient::caravans::dust_of(
                self.ambient.town.seen(),
                dt.as_secs_f32() * fx_speed,
                look.wet.max(look.snow),
                |p| hm.drawn_height(p.x, p.y),
                |tile| reveal || fog.sees_tile(tile),
                &mut self.effects,
            );
        }
        // Insects follow the effects clock, which stops while paused, so they
        // hang where they are; behind the menu, in the unit viewer and in
        // Commander View they are not drawn.
        if !self.menu_open && self.viewer.is_none() && !self.commander {
            self.ambient.insects.advance(
                self.puppets.time(),
                view_focus,
                view_distance,
                look.sun_dir().y,
                density,
                &self.heightmap,
            );
        } else {
            self.ambient.insects.hush();
        }
        // Smoke from hearths and lit windows on the buildings the viewer
        // sees, near enough to show.
        if live && !self.menu_open && self.viewer.is_none() && view_distance < ambient::bases::REACH
        {
            let sun = look.sun_dir().y;
            let dusk = ambient::touches::dusk_of(sun);
            let (reveal, fog) = (self.reveal_all, &self.fog);
            for s in self.known.iter() {
                let Some(look) = self.siege.look(s.handle) else {
                    continue;
                };
                let centre = look.centre();
                let at = Vec3::new(centre.x, look.base + look.top * 0.5, centre.y);
                if cull.in_view(at, look.top + 6.0)
                    && (reveal || fog.sees_tile((centre.x.floor() as i32, centre.y.floor() as i32)))
                {
                    ambient::bases::emit(
                        look,
                        dt.as_secs_f32() * fx_speed,
                        dusk,
                        view_distance,
                        &mut self.effects,
                    );
                    // Forge sparks, and lanterns on every gate and tower: lit
                    // only on a closed ring, they would tell of an enemy's.
                    ambient::town::emit(
                        look,
                        dt.as_secs_f32() * fx_speed,
                        dusk,
                        view_distance,
                        &mut self.effects,
                    );
                }
            }
        }
        // Workers walking between buildings, near the camera.
        {
            let showing = live
                && !self.menu_open
                && self.viewer.is_none()
                && view_distance < ambient::walkers::REACH;
            let homes = if showing {
                self.walker_homes(&cull, view_focus)
            } else {
                Vec::new()
            };
            let (hm, scenery) = (&self.heightmap, &self.scenery);
            self.ambient.walkers.advance(
                dt.as_secs_f32() * fx_speed,
                &homes,
                ambient::walkers::open_ground(hm, scenery),
                |a, b| (hm.height_at(b.x, b.y) - hm.height_at(a.x, a.y)).abs(),
            );
        }
        // Deer grazing near the camera, and bolting from soldiers in view.
        {
            let showing = !self.menu_open
                && self.viewer.is_none()
                && !self.commander
                && self.art.as_ref().is_some_and(|a| {
                    a.fauna.iter().any(Option::is_some)
                        || a.dove.is_some()
                        || a.folk.iter().any(Option::is_some)
                        || a.cart.is_some()
                });
            if showing {
                // Deer, goats, hares, herons, boar, jackals and doves stand on
                // ground no building or tree covers, keep away from buildings,
                // and bolt or fly from the soldiers the viewer sees (so unseen
                // armies give nothing away).
                let (world, viewer, reveal) = (&self.world, self.sandbox.side, self.reveal_all);
                // The Grubfolk's own guards worry neither villagers nor
                // carters: `armies` and `strangers` are everybody else.
                let (mut threats, mut fights) = (Vec::new(), Vec::new());
                let (mut armies, mut strangers, mut yours) = (Vec::new(), Vec::new(), Vec::new());
                for r in world.regiments.iter() {
                    if !(reveal || world.sees(viewer, r.handle)) {
                        continue;
                    }
                    let at = from_fx_vec(r.position);
                    threats.push(at);
                    if r.engaged {
                        fights.push(at);
                    }
                    if r.owner != gc_sim::GRUBFOLK {
                        let owner = r.owner;
                        armies.push(ambient::villagers::Army { at, owner });
                        strangers.push(at);
                    }
                    if r.owner == viewer {
                        yours.push(at);
                    }
                }
                let reach = ambient::wildlife::reach(view_distance)
                    + ambient::wildlife::CELL as f32
                    + ambient::wildlife::TAME;
                let towns: Vec<Vec2> = (self.known.iter())
                    .map(|s| buildings::centre_of(s.tile, s.width, s.depth))
                    .filter(|c| c.distance(view_focus) <= reach)
                    .collect();
                let step = if live {
                    dt.as_secs_f32() * fx_speed
                } else {
                    0.0
                };
                let clear = |p: Vec2| {
                    let tile = (p.x.floor() as i32, p.y.floor() as i32);
                    !scenery.occupied_at(tile) && !scenery.standing(tile).any(|s| s.tree)
                };
                let tame = |p: Vec2| {
                    towns
                        .iter()
                        .any(|c| c.distance(p) < ambient::wildlife::TAME)
                };
                self.ambient.wildlife.advance(
                    step,
                    view_focus,
                    view_distance,
                    heightmap,
                    clear,
                    tame,
                    &threats,
                );
                self.ambient.birds.advance(
                    step,
                    view_focus,
                    view_distance,
                    heightmap,
                    clear,
                    tame,
                    &threats,
                );
                let eyes = ambient::Eyes {
                    armies: &strangers,
                    fights: &fights,
                };
                let homes = folk::scene::homes(&self.ambient.hamlets, self.hamlet_memory.marks());
                let light = world.daylight();
                self.ambient.villagers.held =
                    folk::scene::held(self.parley.as_ref(), &homes, &self.ambient.hamlets, &yours);
                self.ambient.villagers.advance(
                    step,
                    view_focus,
                    view_distance,
                    &self.ambient.hamlets,
                    ambient::villagers::Day {
                        armies: &armies,
                        fights: &fights,
                        hour: folk::talk::Hour::of(light.light(), light.rising()),
                        weather: world.weather().kind,
                        stance: &|site, owner| folk::scene::stance(world, &homes, site, owner),
                        gone: &|site| homes[site].is_some_and(|h| h.razed),
                    },
                    |t| scenery.occupied_at(t),
                );
                self.ambient
                    .caravans
                    .advance(step, view_focus, view_distance, eyes, |t| {
                        scenery.occupied_at(t)
                    });
                // Carts by the stores, and between a far store and its hall.
                // (Buildings are the sites' business: `occupied_at` also
                // covers a margin round each, where the carts stand.)
                let mut sites = std::mem::take(&mut self.ambient.town.sites);
                self.town_sites(view_focus, &mut sites);
                self.ambient.town.advance(
                    step,
                    view_focus,
                    eyes,
                    heightmap,
                    &sites,
                    ambient::walkers::open_ground(heightmap, scenery),
                    |t| scenery.occupied_at(t),
                );
                self.ambient.town.sites = sites;
            } else {
                self.ambient.wildlife.hush();
                self.ambient.birds.hush();
                self.ambient.villagers.hush();
                self.ambient.caravans.hush();
                self.ambient.town.hush();
            }
        }
        // Rain, wind and the air's muffling are heard from the weather on
        // screen.
        if let Some(sounds) = &mut self.sounds {
            let (weather, fade) = self.atmosphere.weather();
            let (rain, muffle) = sounds::air_of(weather, fade);
            sounds.sky(rain, self.atmosphere.wind().length(), muffle);
        }
        let struck = self.atmosphere.take_strike();
        // The thunder that arrives is heard even with the flash out of
        // sight, but not while paused, behind the offline menu or in the
        // unit viewer.
        let thunder_volume = self.atmosphere.extra(atmosphere::Extra::ThunderVolume);
        while let Some(loud) = self.atmosphere.take_thunder() {
            if let Some(sounds) = &self.sounds
                && self.viewer.is_none()
                && !self.paused
                && !(self.menu_open && self.online.is_none())
            {
                sounds.thunder(loud, thunder_volume);
            }
        }
        // Rain and snow, the one weather clearing and the one coming in;
        // nobody is looking at the field behind the menu or in the unit
        // viewer.
        if self.viewer.is_none() && !(self.menu_open && self.online.is_none()) {
            let thin = if self.menu.settings().clarity {
                0.4
            } else {
                1.0
            };
            let wind = self.atmosphere.wind();
            // The flash lights the whole sky, but the bolt itself is left
            // out under Clarity (a bright line that blinks in an instant).
            if struck && fx_speed > 0.0 && !self.menu.settings().clarity {
                let (reveal, fog) = (self.reveal_all, &self.fog);
                let side = heightmap.tiles as f32;
                self.effects.strike(
                    view_focus,
                    view_distance,
                    self.view_heading(),
                    |p| heightmap.height_at(p.x, p.y),
                    |p| {
                        p.cmpge(Vec2::ZERO).all()
                            && p.cmplt(Vec2::splat(side)).all()
                            && (reveal || fog.sees_tile((p.x.floor() as i32, p.y.floor() as i32)))
                    },
                );
            }
            for (weather, amount) in [self.atmosphere.leaving(), self.atmosphere.weather()] {
                self.effects.weather(
                    dt.as_secs_f32() * fx_speed,
                    density * thin,
                    (weather, amount, wind),
                    view_focus,
                    view_distance,
                    |p| heightmap.surface_at(p.x, p.y),
                );
            }
        }
        // Woods on fire (the sim's burning tiles): a blaze on those the
        // viewer sees, near enough to matter, at most `MOST_FIRES_DRAWN` of
        // them (every so many across a big fire); its flames light the
        // ground.
        if fx_speed > 0.0 && !self.world.fires().is_empty() {
            let (reveal, fog) = (self.reveal_all, &self.fog);
            let fire_dt = dt.as_secs_f32() * fx_speed;
            let centre = |b: &gc_sim::Burn| Vec2::new(b.x as f32 + 0.5, b.y as f32 + 0.5);
            let near: Vec<_> = (self.world.fires().iter())
                .filter(|b| {
                    centre(b).distance_squared(view_focus) <= view_distance * view_distance
                        && (reveal || fog.sees_tile((b.x, b.y)))
                })
                .collect();
            // Thinned by a hash of the tile, so a big fire shows no stripes.
            let every = near.len().div_ceil(MOST_FIRES_DRAWN).max(1) as i32;
            for b in near {
                if (b.x * 7 + b.y * 13).rem_euclid(every) != 0 {
                    continue;
                }
                let at = centre(b);
                let tall = match b.growth {
                    gc_sim::Growth::Scrub => 0.8,
                    gc_sim::Growth::Thicket => 3.0,
                    _ => 2.4,
                };
                let ground = heightmap.height_at(at.x, at.y);
                self.effects
                    .blaze(glam::Vec3::new(at.x, ground, at.y), tall, fire_dt);
            }
        }
        // Jams set alight against a bridge's piers (docs/39, "Burning it"):
        // a low blaze on the water where the viewer sees them.
        if fx_speed > 0.0 {
            let (reveal, fog) = (self.reveal_all, &self.fog);
            let fire_dt = dt.as_secs_f32() * fx_speed;
            let standing = standing!(self);
            for p in self.world.flood().rivers().jam_fires() {
                let at = from_fx_vec(p);
                if at.distance_squared(view_focus) > view_distance * view_distance
                    || !(reveal || fog.sees_tile((at.x.floor() as i32, at.y.floor() as i32)))
                {
                    continue;
                }
                let water = standing.water_surface(at);
                self.effects
                    .blaze(glam::Vec3::new(at.x, water, at.y), 1.6, fire_dt);
            }
        }
        // Pools a tower's hit left (burning ground, acid), those the viewer
        // sees, fading out over their last second.
        if fx_speed > 0.0
            && let Some(pools) = self.world.structures().map(gc_sim::Structures::pools)
        {
            let (reveal, fog) = (self.reveal_all, &self.fog);
            let pool_dt = dt.as_secs_f32() * fx_speed;
            let fade = gc_sim::TICKS_PER_SECOND as f32;
            let reach = fx_to_f32(gc_sim::towers::POOL_REACH);
            for pool in pools {
                let at = from_fx_vec(pool.at);
                if at.distance_squared(view_focus) > view_distance * view_distance
                    || !(reveal || fog.sees_tile((at.x.floor() as i32, at.y.floor() as i32)))
                {
                    continue;
                }
                let strength = (f32::from(pool.left) / fade).min(1.0);
                let ground = heightmap.height_at(at.x, at.y);
                self.effects.pool(
                    glam::Vec3::new(at.x, ground, at.y),
                    reach,
                    pool.acid,
                    strength,
                    pool_dt,
                );
            }
        }
        self.draw_spells(dt.as_secs_f32() * fx_speed, viewing, &cull);
        let heightmap = &self.heightmap;
        let particles = self.effects.frame(
            dt.as_secs_f32() * fx_speed,
            density,
            view_focus,
            view_distance,
            |p| heightmap.height_at(p.x, p.y),
        );
        if self.effects.still() {
            self.renderer.clear_particles();
        }
        self.renderer.spawn_particles(&particles);
        // Lit windows and fires light the ground round them once it is
        // dark, but only those the viewer sees now (a point light, unlike a
        // particle, would show a fire in the fog), and not behind the unit
        // viewer or while a rejoining player's catch-up replays old fights.
        let mut glows = self.effects.take_glows();
        glows.extend(self.siege.take_glows());
        let (reveal, fog) = (self.reveal_all, &self.fog);
        let showing =
            self.viewer.is_none() && !(self.online.is_some() && self.menu.net().catching_up());
        if showing {
            lights::in_sight(&mut glows, |tile| reveal || fog.sees_tile(tile));
        } else {
            glows.clear();
        }
        // Bursts of light (Ultra) the viewer sees, with the same sight filter.
        let now_drawn = self.quality();
        let mut flashes = self.effects.take_flashes();
        let mut heats = self.effects.take_heats();
        let sees =
            |p: glam::Vec3| reveal || fog.sees_tile((p.x.floor() as i32, p.z.floor() as i32));
        if showing {
            flashes.retain(|f| sees(f.pos));
            heats.retain(|h| sees(h.pos));
            self.haze.add(flashes.iter().copied());
            // A burst of light is a flash in the eye: none under Clarity or
            // reduced shake, and the big ones are rationed (`Lights::flash`).
            let settings = self.menu.settings();
            if lights::flashes_lit(
                now_drawn.tier == gc_render::Tier::Ultra,
                settings.clarity,
                settings.reduced_shake,
            ) {
                self.lights.flash(flashes);
            }
        } else {
            heats.clear();
        }
        // The ground's memory: the marks of the feet, blows,
        // blood and fires the viewer sees now. A stamp, like a light, would
        // show an army in the fog, so only those on a tile the viewer sees are
        // kept; the unit viewer and a rejoining player's catch-up make none.
        // The map follows the camera's focus; what it leaves behind is carried
        // into the per-tile scars.
        let mut stamps = self.effects.take_stamps();
        stamps.extend(self.siege.take_stamps());
        effects::in_sight_stamps(
            &mut stamps,
            showing,
            now_drawn.shed >= gc_render::SHED_MARKS_AT,
            |tile| reveal || fog.sees_tile(tile),
        );
        // (Nor does the past leave a second set of its marks.)
        if !staged {
            self.renderer
                .stamp_ground([view_focus.x, view_focus.y], &stamps);
            self.scars.resolve(&self.renderer.take_resolved_marks());
        }
        let lights = self.lights.frame(
            dt.as_secs_f32() * fx_speed,
            glows,
            view_focus,
            view_distance,
            ambient::touches::dusk_of(look.sun_dir().y),
            lights::light_cap(now_drawn.tier == gc_render::Tier::Ultra, now_drawn.shed),
        );
        self.renderer.set_lights(&lights);
        // The air over fires and blasts, bent in the composite (High and
        // Ultra; the renderer draws none under Clarity).
        let bent = self.haze.frame(
            dt.as_secs_f32() * fx_speed,
            &heats,
            view_focus,
            view_distance,
            self.menu.settings().reduced_shake,
        );
        self.renderer.set_distortions(&bent);
        let frame = FrameParams {
            view_proj,
            camera_pos: eye,
            time_seconds: match self.still_at {
                Some(_) => self.stats.frames as f32 / 30.0,
                None => self.atmosphere_seconds(),
            },
        };
        let render_from = Instant::now();
        let outcome = {
            profile::zone!("render");
            tagged_alloc::scope(Tag::Render, || {
                let (soldiers, batches) = match &self.art {
                    Some(a) => (a.soldiers.as_slice(), a.batches.as_slice()),
                    None => (&[][..], &[][..]),
                };
                self.renderer
                    .render(&frame, &self.instances, soldiers, batches)
            })
        };
        if self.opts_gpu_times {
            use frame_clock::Part;
            let (render, waited) = (render_from.elapsed(), self.renderer.waited());
            let clock = &mut self.stats.clock;
            clock.add(Part::Ticks, ticks_took);
            clock.add(Part::Scene, render_from - frame_from - ticks_took);
            clock.add(Part::Render, render.saturating_sub(waited));
            clock.add(Part::Wait, waited);
            clock.next(self.renderer.model_bytes_copied());
        }
        if outcome == gc_render::FrameOutcome::Skipped {
            self.resume_at = Some(Instant::now() + SKIPPED_FRAME_PAUSE);
        } else {
            self.updater.drew();
            self.choose_resolution();
            self.tell_graphics_status();
        }
        self.leave_stage();
        let left_out = self.renderer.stats().dropped;
        if left_out > 0 && !self.said_left_out {
            self.said_left_out = true;
            logln!(
                "grubcraft: a frame had no room for {left_out} figures, boxes or plants, so they \
                 were not drawn (the overlay counts them; said once a match)"
            );
        }
        profile::frame_mark();
        // The panel names the selection's formation, which orders, routs and
        // control groups change.
        let formation = self.selection_formation();
        if formation != self.shown_formation {
            self.shown_formation = formation;
            self.sandbox.dirty = true;
        }
        if self.sandbox.dirty {
            self.refresh_overlay();
        }

        self.stats.frames += 1;
        self.stats.window_frames += 1;
        if self.stats.window_start.elapsed() >= Duration::from_millis(500) {
            self.window.set_title(&self.stats_line());
            // The light panel's values ease as the air does.
            if self.atmosphere.panel_open() {
                self.sandbox.dirty = true;
            }
            // What the minds are thinking changes as the battle goes.
            if !self.minds.is_empty() || self.battle.is_some() {
                self.sandbox.dirty = true;
            }
            if self.overlay || self.sandbox.dirty {
                self.refresh_overlay();
            }
            self.stats.window_frames = 0;
            self.stats.window_start = Instant::now();
            self.stats.frame_max = Duration::ZERO;
            self.stats.tick_time = Duration::ZERO;
            self.stats.tick_max = Duration::ZERO;
            self.stats.ticks = 0;
            self.stats.tick_waited = Duration::ZERO;
            self.stats.ai_time = Duration::ZERO;
        }
    }
}
