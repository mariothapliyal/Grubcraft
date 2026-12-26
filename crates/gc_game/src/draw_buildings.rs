//! What the frame draws of buildings: ghosts, decks, dams, wall lines and
//! the models of every building.

use gc_render::SoldierInstance;
use gc_sim::{BuildingId, StructureView};
use glam::{Vec2, Vec3};

use crate::convert::{from_fx_vec, fx_vec};
use crate::heart;
use crate::models::Action;
use crate::props::{self, Prop};
use crate::{
    RELIQUARY_RING_GLOW, Running, bridge_kit, bridge_span, buildings, color_of, dam_kit, ditch_kit,
    known, models, ramp_kit, scenery, siege, swing, wall_kit, wall_lines,
};

/// The tiles' handles and places folded together: a tile added or lost
/// changes it.
fn tiles_key(tiles: impl Iterator<Item = gc_sim::StructureView>) -> u64 {
    tiles.fold(0xcbf2_9ce4_8422_2325u64, |k, s| {
        let h = (u64::from(s.handle.index) << 16) | u64::from(s.handle.generation);
        let at = (u64::from(s.tile.0 as u32) << 32) | u64::from(s.tile.1 as u32);
        fold(fold(k, h), at)
    })
}

/// `value` folded into the key `k`.
fn fold(k: u64, value: u64) -> u64 {
    (k ^ value).wrapping_mul(0x0100_0000_01b3)
}

impl Running {
    /// The building K would place, or a worker lay, ghosted under the cursor.
    pub(crate) fn push_building_ghost(&mut self) {
        let Some(id) = self.laying() else {
            return;
        };
        let Some((stats, tile, why)) = self.building_placement(id) else {
            return;
        };
        let colour = color_of(&self.parties, self.sandbox.side);
        let fit = self.fit_of(&stats, tile, why);
        let modelled = (self.art.as_ref()).is_some_and(|art| art.looks.finished(id).is_some());
        let hm = &self.heightmap;
        buildings::push_ghost(
            &stats,
            tile,
            self.sandbox.building_turn,
            fit,
            colour,
            modelled,
            |x, z| hm.surface_at(x, z),
            &mut self.instances,
        );
    }

    /// A Reliquary of yours selected, or about to be laid: its two reaches
    /// as rings on the ground (12 tiles collects Tithe and refills the
    /// undead; 30 tiles is where they don't crumble).
    fn push_reliquary_reach(&mut self) {
        let side = self.sandbox.side;
        let reliquary = |id: BuildingId| {
            (self.buildings.stats.get(usize::from(id)))
                .is_some_and(|s| s.flags & gc_sim::structures::TITHE != 0)
        };
        let selected = (self.picked_structure())
            .and_then(|h| self.world.structures()?.get(h))
            .filter(|s| s.owner == side && reliquary(s.building))
            .map(|s| [s.tile.0, s.tile.1, i32::from(s.width), i32::from(s.depth)]);
        let laid = self.laying().filter(|&id| reliquary(id)).and_then(|id| {
            let (stats, tile, _) = self.building_placement(id)?;
            let (width, depth) = stats.size(self.sandbox.building_turn);
            Some([tile.0, tile.1, i32::from(width), i32::from(depth)])
        });
        for foot in selected.into_iter().chain(laid) {
            buildings::push_reliquary_rings(foot, RELIQUARY_RING_GLOW, &mut self.instances);
        }
    }

    /// The Concord's view of the field's graves, faint crossed bones sized
    /// by the corpses lying there, brighter while a contract that raises
    /// the dead is aimed. Only those in sight, and only for a side whose
    /// meter is Tithe in its own match (not a replay).
    pub(crate) fn push_graves(&mut self) {
        let side = self.sandbox.side;
        if self.watching.is_some() || self.world.meter(side) != gc_sim::Meter::Tithe {
            return;
        }
        let aiming = self.aiming_raise();
        let (fog, reveal) = (&self.fog, self.reveal_all);
        let hm = &self.heightmap;
        buildings::push_graves(
            &self.world,
            |at| reveal || fog.sees_tile((at.x.floor() as i32, at.y.floor() as i32)),
            aiming,
            self.art.as_mut(),
            |at| hm.drawn_height(at.x, at.y),
            &mut self.instances,
        );
    }

    /// The traps that have gone off, lying open a while.
    pub(crate) fn push_sprung(&mut self) {
        let Some(art) = &mut self.art else {
            return;
        };
        for (pit, sunk) in self.siege.pits() {
            let Some(model) = art.props.sprung(pit.trap) else {
                continue;
            };
            // Built over since.
            if self.known.covers(pit.at) {
                continue;
            }
            let prop = Prop {
                color: pit.color,
                lift: -sunk * art.sizes[model].height,
                still: sunk == 0.0,
                ..Prop::at(pit.at)
            };
            let ground = self.heightmap.drawn_height(pit.at.x, pit.at.y);
            props::put(art, model, prop, ground);
        }
    }

    /// The building being placed as its finished model would stand there,
    /// and its ghost's colour, for a building drawn as a model.
    fn building_ghost_view(&self) -> Option<(StructureView, [u8; 4])> {
        let id = self.laying()?;
        let (stats, tile, why) = self.building_placement(id)?;
        let turn = self.sandbox.building_turn;
        let (width, depth) = stats.size(turn);
        let mut view = buildings::footprint_view(tile, width, depth, turn);
        view.building = id;
        let fit = self.fit_of(&stats, tile, why);
        let colour = color_of(&self.parties, self.sandbox.side);
        Some((view, buildings::building_ghost_colour(fit, colour)))
    }

    /// Lay out the bridges again if a bridge tile has been added or lost, or
    /// looks otherwise (finished, worn), since last time (see
    /// [`bridge_span`]).
    pub(crate) fn settle_decks(&mut self) {
        // Every bridge tile's handle, place and look folded together, and
        // every dam tile's: any change to one changes it (a new map starts
        // it again), and only that kind is worked out again.
        let b = &self.buildings;
        let state = |s: &StructureView| bridge_span::TileState {
            building: s.building,
            finished: s.finished(),
            wear: bridge_kit::wear(s.hp, s.max_hp),
        };
        // (One walk over the map's structures: this runs every frame.)
        let (mut bridges, mut dams) = (Vec::new(), Vec::new());
        for s in (self.world.structures().into_iter())
            .flat_map(gc_sim::Structures::iter)
            .map(|s| self.known.get(s.handle).unwrap_or(s))
            .chain(self.known.gone())
        {
            if b.is_deck(s.building) {
                (if b.is_dam(s.building) {
                    &mut dams
                } else {
                    &mut bridges
                })
                .push(s);
            }
        }
        let looks = bridges.iter().fold(0u64, |k, s| {
            let s = state(s);
            let look = u64::from(s.building) << 3 | u64::from(s.finished) << 2 | s.wear as u64;
            (k ^ look).wrapping_mul(0x0100_0000_01b3)
        });
        let keys = (
            tiles_key(bridges.iter().copied()) ^ looks,
            tiles_key(dams.iter().copied()),
        );
        let bridges: Option<Vec<_>> = (keys.0 != self.decks_key.0).then(|| {
            (bridges.iter())
                .map(|s| {
                    let axis = bridge_kit::snap(buildings::kit_piece(s).1).abs();
                    bridge_span::DeckTile {
                        tile: s.tile,
                        owner: s.owner,
                        drawing: (s.drawing).and_then(|id| Some((id, self.world.drawing(id)?))),
                        axis: (axis.x as i32, axis.y as i32),
                        state: state(s),
                    }
                })
                .collect()
        });
        if keys.1 != self.decks_key.1 {
            self.settle_dams(keys.1);
        }
        let Some(tiles) = bridges else {
            return;
        };
        self.decks_key.0 = keys.0;
        let hm = &self.heightmap;
        let land = bridge_span::Land {
            bed: &|p| hm.height_at(p.x, p.y),
            water: &|p| hm.water_at(p.x, p.y),
        };
        let looks = self.art.as_ref().map(|art| &art.looks);
        let decks = bridge_span::Decks::new(&tiles, &land, |building| {
            let kit = *looks?.kit_for(building)?;
            Some((kit, self.buildings.level(building)))
        });
        // What a tile seen to fall took with it comes down.
        let old = std::mem::replace(&mut self.decks, decks);
        let Some(art) = &self.art else { return };
        if !self.siege.span_falling() {
            return;
        }
        // (Ice holds what falls on it.)
        let ice = self.world.terrain().frozen();
        let now = self.siege.time();
        for piece in old.lost(&self.decks) {
            if let Some((born, colour)) = self.siege.span_fell(piece.at) {
                let tall = art.sizes[piece.model].height;
                let (bed, water) = ((land.bed)(piece.at), (land.water)(piece.at));
                let (bed, water) = if ice {
                    (bed.max(water), f32::MIN)
                } else {
                    (bed, water)
                };
                // (The nearest may have come down a little before this did.)
                (self.siege.spans).drop(piece, tall, colour, born.max(now), bed, water);
            }
        }
    }

    /// The dams: which lane each tile is, and which way the water runs
    /// (read off the river under the dam's tiles); `key` is their tiles'.
    fn settle_dams(&mut self, key: u64) {
        let b = &self.buildings;
        let dams: Vec<(i32, i32)> = (self.world.structures().into_iter())
            .flat_map(gc_sim::Structures::iter)
            .chain(self.known.gone())
            .filter(|s| b.is_dam(s.building))
            .map(|s| s.tile)
            .collect();
        let terrain = self.world.terrain();
        self.dam_layout = dam_kit::DamLayout::new(&dams, |t| {
            let at = fx_vec(buildings::centre_of(t, 1, 1));
            let (way, _) = terrain.flow(at)?;
            Some(from_fx_vec(way.to_vec()))
        });
        self.decks_key.1 = key;
    }

    /// Work out again how the tiles of walls and field works join if one
    /// in sight has been added or lost since last time (see [`wall_lines`]).
    pub(crate) fn settle_wall_lines(&mut self) {
        let b = &self.buildings;
        let shown = self.field_buildings();
        let tiles = || (shown.iter().copied()).filter_map(|s| Some((s, b.line_kind(s.building)?)));
        let key = tiles_key(tiles().map(|(s, _)| s));
        if key == self.wall_lines_key {
            return;
        }
        let tiles: Vec<_> = tiles().collect();
        self.wall_lines =
            wall_lines::WallLines::new(&self.world, &mut self.wall_anchors, tiles.into_iter());
        self.wall_lines_key = key;
    }

    /// Work out again how the moats and banks in sight lie, and cut the
    /// ground and lay the water for them, if any has changed (after
    /// [`Running::settle_wall_lines`]).
    pub(crate) fn settle_ditches(&mut self) {
        let b = &self.buildings;
        let works: Vec<_> = (self.field_buildings().iter())
            .filter_map(|s| Some((*s, b.line_kind(s.building).filter(|_| s.finished())?)))
            .collect();
        let of = |kind| (works.iter()).filter_map(move |&(s, k)| (k == kind).then_some(s));
        let (moats, banks) = (
            || of(wall_lines::Kind::Channel),
            || of(wall_lines::Kind::Bank),
        );
        // (What the viewer knows of the water in them, or on a Siege's opening
        // flight, how it is.)
        let shown = (self.walls_revealed() && !self.reveal_all).then(|| known::moats(&self.world));
        let state = |s: &StructureView| match &shown {
            Some(all) => all.get(&s.tile).copied().unwrap_or_default(),
            None => self.known.moat(s.handle),
        };
        let water = moats().map(|s| {
            let known::Moat { wet, covered, iced } = state(&s);
            let bits = u32::from(iced) << 2 | u32::from(wet) << 1 | u32::from(covered);
            [s.tile.0 as u32, s.tile.1 as u32, bits]
        });
        // (The lines' key too: a tile's piece turns with its neighbours.)
        let key = (water.flatten().map(u64::from))
            .chain([
                tiles_key(moats()),
                tiles_key(banks()),
                self.wall_lines_key,
                u64::from(self.art.is_some()),
            ])
            .fold(tiles_key(std::iter::empty()), fold);
        if !self.ditches.stale(key) {
            return;
        }
        let kit = |s: &StructureView| {
            (self.art.as_ref()).is_some_and(|art| art.looks.ditch_kit_for(s.building).is_some())
        };
        let lines = &self.wall_lines;
        let moats: Vec<_> = (moats().filter(kit))
            .filter_map(|s| {
                let known::Moat { wet, covered, iced } = state(&s);
                Some(ditch_kit::Moat {
                    tile: s.tile,
                    wet,
                    iced,
                    covered,
                    shape: lines.shape(&s, wall_lines::Kind::Channel)?.clone(),
                })
            })
            .collect();
        let banks =
            (banks().filter(kit)).filter_map(|s| lines.shape(&s, wall_lines::Kind::Bank).cloned());
        let hm = &self.heightmap;
        self.ditches.settle(&moats, banks, |p| {
            hm.water_at(p.x, p.y) > hm.height_at(p.x, p.y)
        });
        let (mut cuts, mut water) = self.ditches.cuts(&moats);
        let asked = crate::dev_views::moats();
        cuts.extend(asked.0);
        water.extend(asked.1);
        self.renderer.set_ground_cuts(&cuts);
        self.renderer.set_channels(&water);
    }

    /// Every standing building as a box, the selected one with a rim, and
    /// every gathering spot.
    pub(crate) fn push_buildings(&mut self) {
        let haste_glow = self.haste_glow();
        let look = self.active_camera().forward();
        // (No bars on a Siege's opening or in the war scroll's paintings:
        // they are films, not the field.)
        let field = self.opening.is_none() && !self.on_stage() && !crate::dev_views::bare();
        let across = field.then(|| Vec2::new(look.x, look.z).normalize_or(Vec2::NEG_Y));
        let (hm, parties, art) = (&self.heightmap, &self.parties, &self.art);
        let siege = &self.siege;
        let ground = |x, z| hm.surface_at(x, z);
        buildings::push(
            &self.world,
            &self.buildings,
            ground,
            |p| color_of(parties, p),
            self.field_buildings().into_owned().into_iter(),
            |s| {
                let art = art.as_ref()?;
                if art.looks.kit_for(s.building).is_some() {
                    return Some(buildings::height_of(gc_sim::structures::Role::Bridge));
                }
                if let Some(kit) = art.looks.wall_kit_for(s.building) {
                    return Some(art.looks.top(kit.run()));
                }
                if art.looks.ramp_kit_for(s.building).is_some() {
                    return Some(ramp_kit::BAR_HEIGHT);
                }
                if let Some(kit) = art.looks.ditch_kit_for(s.building) {
                    return Some(art.looks.top(kit.run()));
                }
                Some(art.looks.top(art.looks.model_of(s)?))
            },
            |s| {
                art.as_ref()
                    .is_some_and(|art| art.looks.leaf_of(s.building).is_some())
            },
            |h| siege.flash(h),
            across,
            &self.decks,
            &self.wall_lines,
            &mut self.instances,
        );
        for &h in self.selected.structures() {
            buildings::push_rim(&self.world, h, ground, &mut self.instances);
            if art
                .as_ref()
                .is_none_or(|art| art.landmarks.pennant.is_none())
            {
                let colour = color_of(parties, self.sandbox.side);
                buildings::push_rally(&self.world, h, colour, &mut self.instances);
            }
        }
        if ![scenery::Model::GrubSeep, scenery::Model::MarrowVein]
            .iter()
            .all(|&m| self.scenery.draws(m))
        {
            buildings::push_nodes(&self.world, &mut self.instances);
        }
        // (The realistic look draws the Choir's lines and fields, the flow
        // along the Brood's veins and what a power hastes its own way:
        // `draw_spells.rs`.)
        let old_look = !self.spells.on();
        buildings::push_veins(
            &self.world,
            self.sandbox.side,
            self.reveal_all,
            old_look,
            |p| color_of(parties, p),
            &mut self.instances,
        );
        if old_look {
            buildings::push_tuning(
                &self.world,
                self.sandbox.side,
                self.reveal_all,
                &mut self.instances,
            );
            buildings::push_chords(
                &self.world,
                self.sandbox.side,
                self.reveal_all,
                &mut self.instances,
            );
        }
        if old_look {
            buildings::push_fields(
                &self.world,
                self.sandbox.side,
                self.reveal_all,
                self.laying_needs_power(),
                &mut self.instances,
            );
            buildings::push_haste(
                &self.world,
                self.known.in_sight(),
                haste_glow,
                &mut self.instances,
            );
        }
        if art.as_ref().is_none_or(|art| art.heart.is_none()) {
            buildings::push_heart(&self.world, parties, &mut self.instances);
        }
        self.push_reliquary_reach();
    }

    /// Whether a building that needs power is being placed: the fields of
    /// power stand out then.
    pub(crate) fn laying_needs_power(&self) -> bool {
        self.laying().is_some_and(|id| {
            (self.buildings.stats.get(usize::from(id)))
                .is_some_and(|s| s.flags & gc_sim::structures::NEEDS_POWER != 0)
        })
    }

    /// Note how every building the viewer is shown is drawn, for the blows
    /// on it and its fall (see [`siege`]).
    pub(crate) fn note_building_looks(&mut self) {
        let standing = standing!(self);
        let ground = |x, z| standing.base(Vec2::new(x, z));
        // (A slot freed by one the viewer doesn't know is gone may hold another
        // by now, whose look is the one to keep.)
        for s in self.known.gone().chain(self.known.standing()) {
            let Some(stats) = self.buildings.stats.get(usize::from(s.building)) else {
                continue;
            };
            // A kit wall stands, and falls, as one of its runs.
            let model = self.art.as_ref().and_then(|art| {
                let looks = &art.looks;
                (looks.model_of(&s))
                    .or_else(|| looks.wall_kit_for(s.building).map(wall_kit::WallKit::run))
                    .or_else(|| (looks.ditch_kit_for(s.building)).map(ditch_kit::DitchKit::run))
            });
            let top = match (model, &self.art) {
                (Some(m), Some(art)) => art.looks.top(m),
                _ => buildings::height_of(stats.role),
            };
            let (centre, base, lift) = buildings::model_spot(&s, &ground);
            // A bridge's deck may stand above the ground under it.
            let base = self.decks.floor(s.tile).map_or(base, |f| f.max(base));
            // Blows land on the model's walls, where they stand within the
            // footprint.
            let footprint = Vec2::new(f32::from(s.width), f32::from(s.depth)) / 2.0;
            // A drawn wall's models run along its line, not its turn: blows
            // land on its tile as for a slab.
            let walls = (model.zip(self.art.as_ref()))
                .filter(|_| s.line.is_none())
                .and_then(|(m, art)| art.looks.walls(m))
                // Turned a quarter, its model's walls run the other way.
                .map(|w| {
                    if s.turn % 2 == 1 {
                        Vec2::new(w.y, w.x)
                    } else {
                        w
                    }
                })
                .filter(|w| w.min_element() > 0.25)
                .map_or(footprint, |w| w.min(footprint));
            if !self.known.is_steady(s.handle) {
                self.siege.seen_again(s.handle);
            }
            self.siege.remember(siege::Look {
                handle: s.handle,
                building: s.building,
                min: centre - walls,
                max: centre + walls,
                base,
                top,
                model,
                lift,
                facing: self
                    .art
                    .as_ref()
                    .map_or(Vec2::Y, |art| art.looks.facing(&s)),
                owner: s.owner,
                colour: color_of(&self.parties, s.owner),
                stuff: siege::stuff(self.buildings.faction(s.building), stats.armour),
                role: stats.role,
                finished: s.finished(),
                hp: if s.finished() {
                    s.hp as f32 / s.max_hp.max(1) as f32
                } else {
                    1.0
                },
                takes_fire: (self.art.as_ref())
                    .and_then(|art| art.looks.wall_kit_for(s.building))
                    .is_none_or(wall_kit::WallKit::takes_fire),
                part: self.buildings.town_part(s.building),
            });
        }
    }

    /// Every standing building that has models, at its construction
    /// stage, shaken by the blows on it, the crews on tier upgrades, and
    /// fallen buildings sinking (after `Art::begin`).
    pub(crate) fn push_building_models(&mut self) {
        let ghost = self.building_ghost_view();
        let shown = self.field_buildings().into_owned();
        let picked = self.selected.structures();
        let Some(art) = &mut self.art else {
            return;
        };
        // As the skinning shader clamps it, so the lift lands where meant.
        let standing = standing!(self);
        let ground = |x, z| standing.base(Vec2::new(x, z));
        let time = self.puppets.time();
        self.gate_swings.update(shown.iter().copied(), time);
        // The building being placed: its finished model, see-through in the
        // colour that says whether it fits.
        if let Some((view, [r, g, b, _])) = ghost
            && let Some(model) = art.looks.finished(view.building)
        {
            let (centre, top, lift) = buildings::model_spot(&view, &ground);
            let at = Vec3::new(centre.x, top, centre.y);
            let still = art.clips.pose(model, Action::Idle, time);
            if let (Some(spot), Some(pose)) = (art.place(model, 1.0, at), still) {
                let ghost = SoldierInstance {
                    pos: centre.to_array(),
                    facing: art.looks.facing(&view).to_array(),
                    frames: pose.rows,
                    flags: models::pose_flags(pose, gc_render::GHOST_HIGHLIGHT, false),
                    color: [r, g, b, gc_render::TONE_NEUTRAL],
                    lift,
                    scale: 1.0,
                    ..Default::default()
                };
                // Only its shadow in view: it casts none, so nothing to show.
                if spot.on_screen {
                    art.ghost = Some((model, spot.lod, ghost));
                }
            }
        }
        for fall in self.siege.wreckage() {
            let look = fall.look;
            // (A bridge comes down in the pieces it was laid in.)
            let falls = fall.age >= 0.0 && look.role != gc_sim::structures::Role::Bridge;
            let wreck = art.wreck(look.building, look.finished);
            let Some(wreck) = wreck.filter(|_| falls) else {
                continue;
            };
            // Once all of it has come to rest it is drawn from kept meshes.
            let rest = fall.age > crate::wreck::AT_REST
                && fall.sunk == 0.0
                && fall.in_a_row.fract() == 0.0;
            let [r, g, b] = look.colour;
            let lying: Vec<_> = wreck
                .lying(
                    look.centre(),
                    look.facing,
                    fall.way,
                    fall.age,
                    fall.sunk,
                    fall.in_a_row,
                    fall.seed,
                )
                .collect();
            for l in lying {
                // (Drawn from its origin, which is not where the piece is.)
                let at = Vec3::new(look.centre().x, look.base, look.centre().y);
                let steady = art.steady[l.model].filter(|_| rest);
                let still = steady.or_else(|| art.clips.pose(l.model, Action::Idle, time));
                let (Some(spot), Some(pose)) = (art.place(l.model, 1.0, at), still) else {
                    continue;
                };
                let mut flags = models::pose_flags(pose, 0, false);
                [flags[2], flags[3]] = l.tip;
                // It lands on the ground where it comes down, which may lie
                // lower or higher than the building's floor.
                let down = (ground(l.on.x, l.on.y) - look.base) * l.landed;
                let floor = look.base + down - ground(l.pos.x, l.pos.y);
                art.buckets.push_building(
                    l.model,
                    spot,
                    SoldierInstance {
                        pos: l.pos.to_array(),
                        facing: look.facing.to_array(),
                        frames: pose.rows,
                        flags,
                        color: [r, g, b, gc_render::TONE_NEUTRAL],
                        lift: floor + l.lift,
                        scale: 1.0,
                        ..Default::default()
                    },
                    steady.is_some(),
                );
            }
        }
        let now = self.siege.time();
        for down in self.siege.spans.iter() {
            let p = down.piece();
            let at = Vec3::new(p.at.x, down.height(now), p.at.y);
            let spot = match &p.bend {
                Some(bend) => art.place_bent(p.model, bend, at),
                None => art.place(p.model, 1.0, at),
            };
            let still = art.clips.pose(p.model, Action::Idle, time);
            let (Some(spot), Some(pose)) = (spot, still) else {
                continue;
            };
            let mut figure = SoldierInstance {
                frames: pose.rows,
                flags: models::pose_flags(pose, 0, false),
                scale: 1.0,
                ..Default::default()
            };
            down.put(&mut figure, now, |p| ground(p.x, p.y));
            art.buckets.push(p.model, spot, figure);
        }
        for fall in self.siege.sinking() {
            // (Not one that breaks into pieces, once it does.)
            let breaks = self.buildings.is_bridge(fall.building)
                || (art.wreck(fall.building, fall.finished))
                    .is_some_and(crate::wreck::Wreck::breaks);
            if breaks && fall.going {
                continue;
            }
            let at = Vec3::new(fall.pos.x, ground(fall.pos.x, fall.pos.y), fall.pos.y);
            let still = art.clips.pose(fall.model, Action::Idle, time);
            if let (Some(spot), Some(pose)) = (art.place(fall.model, 1.0, at), still) {
                let [r, g, b] = fall.colour;
                let mut flags = models::pose_flags(pose, 0, false);
                if fall.tip > 0.0 {
                    // Tipped over toward its way, which the model reads in
                    // its own space (turned as it stood).
                    flags[2] = (fall.tip * 255.0).round() as u8;
                    flags[3] = scenery::fall_of(scenery::turn_of(fall.facing), fall.way);
                }
                art.buckets.push(
                    fall.model,
                    spot,
                    SoldierInstance {
                        pos: fall.pos.to_array(),
                        facing: fall.facing.to_array(),
                        frames: pose.rows,
                        flags,
                        color: [r, g, b, gc_render::TONE_NEUTRAL],
                        lift: fall.lift,
                        scale: 1.0,
                        ..Default::default()
                    },
                );
            }
        }
        // The Titan's Heart, over the middle of the map whoever is looking.
        if let Some(model) = art.heart
            && let Some(view) = self.world.heart()
        {
            let at = crate::from_fx_vec(view.at);
            let at = Vec3::new(at.x, ground(at.x, at.y), at.y);
            let beat = heart::beat(&view, &self.parties, time);
            if let Some((from, colour, radius, strength)) = beat.light(at) {
                (self.effects).regiment_light(from, colour, radius, strength, 0);
            }
            if let Some(spot) = art.place(model, 1.0, at)
                && let Some(pose) = art.clips.pose(model, beat.action, beat.seconds)
            {
                art.buckets.push(model, spot, beat.instance(at, pose));
            }
        }
        // The bridges, laid out whole.
        let decks = &self.decks;
        // Which side of each kit wall is outside.
        let table = &self.buildings;
        let mut sides = buildings::WallSides::new(&self.world, table, self.known.gone());
        let mut pieces = Vec::new();
        // How far each row of a siege ramp is built (only in a Siege).
        let rows = &mut self.ramp_rows;
        rows.refresh(self.world.ramp_sites());
        if rows.any() {
            rows.begin();
            for s in &shown {
                if art.looks.ramp_kit_for(s.building).is_some() {
                    rows.add(s);
                }
            }
        }
        let rows = &*rows;
        for s in shown {
            let [r, g, b] = color_of(&self.parties, s.owner);
            pieces.clear();
            if let Some(kit) = art.looks.ramp_kit_for(s.building) {
                kit.pieces(rows, &s, &|p: Vec2| ground(p.x, p.y), &mut pieces);
            } else if art.looks.kit_for(s.building).is_some() {
                decks.pieces(s.tile, &|p: Vec2| ground(p.x, p.y), &mut pieces);
            } else if let Some(kit) = art.looks.ditch_kit_for(s.building) {
                if let Some(shape) = buildings::joined_piece(table, &self.wall_lines, &s) {
                    let sheet = !self.renderer.draws_channels();
                    let (dug, ground) = (self.ditches.dug(s.tile), |p: Vec2| ground(p.x, p.y));
                    kit.pieces(&s, shape, dug, sheet, ground, &mut pieces);
                }
            } else if let Some(dam) = (art.looks.dam_kit_for(s.building))
                .filter(|_| s.finished())
                .zip(self.dam_layout.get(s.tile))
            {
                // One piece of the faction's dam kit a lane, on the river
                // line plane, its outer face turned out.
                let (kit, at) = dam;
                pieces.push(bridge_kit::Piece {
                    model: if at.lanes > 1 {
                        kit.piece(at.lane)
                    } else {
                        kit.whole()
                    },
                    at: Vec2::new(s.tile.0 as f32 + 0.5, s.tile.1 as f32 + 0.5),
                    facing: at.facing(),
                    lift: 0.0,
                    pitch: 0.0,
                    bend: None,
                });
            } else if let Some(kit) = art.looks.wall_kit_for(s.building) {
                // As the lines join it to its neighbours: a post at each
                // joint, an end post only where the wall stops.
                let dropped = self.known.is_dropped(s.handle);
                let mut lay = |centre: Vec2, dir: Vec2, len: f32, ends, arm| {
                    let tile = wall_kit::Tile {
                        s: &s,
                        centre,
                        dir,
                        len,
                        out: sides.out(&s, centre, dir),
                        ends,
                        arm,
                        dropped,
                    };
                    kit.pieces(&tile, &mut pieces);
                };
                match buildings::joined_piece(table, &self.wall_lines, &s) {
                    Some(shape) => {
                        let span = |from: Vec2, to: Vec2| {
                            let dir = (to - from).normalize_or(Vec2::X);
                            ((from + to) / 2.0, dir, from.distance(to))
                        };
                        let (centre, dir, len) = span(shape.from, shape.to);
                        lay(centre, dir, len, shape.ends, false);
                        for (from, to, ends) in shape.arm_spans() {
                            let (centre, dir, len) = span(from, to);
                            lay(centre, dir, len, ends, true);
                        }
                    }
                    None => {
                        let (centre, dir, len) = buildings::kit_piece(&s);
                        lay(centre, dir, len, [wall_lines::Joint::Stop; 2], false);
                    }
                }
                // (It falls the way it stood.)
                if let Some(run) = pieces.first() {
                    self.siege.stands(s.handle, run.facing);
                }
            }
            // At rest (built, unshaken, not alight) it is drawn from kept
            // meshes: the models that hold one pose are.
            let alight = siege::burns(s.hp, s.max_hp)
                && (art.looks.wall_kit_for(s.building)).is_none_or(wall_kit::WallKit::takes_fire);
            let at_rest = s.finished() && !self.siege.shaking(s.handle) && !alight;
            if !pieces.is_empty() {
                let highlight = if picked.contains(&s.handle) { 40 } else { 0 };
                let (shake, rise) = self.siege.jolt(s.handle);
                for p in &pieces {
                    // Shaken as one: every piece keeps the height it has
                    // unshaken, wherever the jolt puts it.
                    let pos = p.at + shake;
                    let lift = ground(p.at.x, p.at.y) + p.lift + rise - ground(pos.x, pos.y);
                    let at = Vec3::new(pos.x, ground(pos.x, pos.y) + lift, pos.y);
                    // (A bent piece is posed afresh: a kept mesh is straight.)
                    let steady = art.steady[p.model].filter(|_| at_rest && p.bend.is_none());
                    let spot = match &p.bend {
                        Some(bend) => art.place_bent(p.model, bend, at),
                        None => art.place(p.model, 1.0, at),
                    };
                    let (Some(spot), Some(pose)) = (
                        spot,
                        steady.or_else(|| art.clips.pose(p.model, Action::Idle, time)),
                    ) else {
                        continue;
                    };
                    let mut flags = models::pose_flags(pose, highlight, false);
                    if p.pitch != 0.0 {
                        [flags[2], flags[3]] = gc_render::pitch_bytes(p.pitch);
                    }
                    let mut piece = SoldierInstance {
                        pos: pos.to_array(),
                        facing: p.facing.to_array(),
                        frames: pose.rows,
                        flags,
                        color: [r, g, b, gc_render::TONE_NEUTRAL],
                        lift,
                        scale: 1.0,
                        ..Default::default()
                    };
                    if let Some(bend) = p.bend {
                        bend.put(&mut piece);
                    }
                    art.buckets
                        .push_building(p.model, spot, piece, steady.is_some());
                }
            } else if let Some(model) = art.looks.model_of(&s) {
                let (shake, rise) = self.siege.jolt(s.handle);
                let highlight = if picked.contains(&s.handle) { 40 } else { 0 };
                let along = !self.buildings.is_deck(s.building);
                // A still model at `pos`, `lift` above the ground there.
                let mut push = |model: usize, pos: Vec2, facing: Vec2, lift: f32, at_rest: bool| {
                    let at = Vec3::new(pos.x, ground(pos.x, pos.y) + lift, pos.y);
                    let steady = art.steady[model].filter(|_| at_rest);
                    let (Some(spot), Some(pose)) = (
                        art.view.place(art.sizes[model], at),
                        steady.or_else(|| art.clips.pose(model, Action::Idle, time)),
                    ) else {
                        return;
                    };
                    let figure = SoldierInstance {
                        pos: pos.to_array(),
                        facing: facing.to_array(),
                        frames: pose.rows,
                        flags: models::pose_flags(pose, highlight, false),
                        color: [r, g, b, gc_render::TONE_NEUTRAL],
                        lift,
                        scale: 1.0,
                        ..Default::default()
                    };
                    art.buckets
                        .push_building(model, spot, figure, steady.is_some());
                };
                // A gate's leaves rest only fully open or shut.
                let shut_or_open = !self.gate_swings.moving(s.handle);
                let leaf = art.looks.leaf_shown(&s);
                for (centre, facing, lift) in art.looks.spots(&s, model, along, &ground) {
                    let (centre, lift) = (centre + shake, lift + rise);
                    push(model, centre, facing, lift, at_rest);
                    let Some(leaf) = leaf else { continue };
                    // On the gate's floor, wherever the ground is.
                    let floor = ground(centre.x, centre.y) + lift;
                    let swing = self.gate_swings.swing(s.handle);
                    for (at, way) in buildings::leaf_spots(centre, facing, leaf.hinge, swing) {
                        let lift = floor - ground(at.x, at.y);
                        push(leaf.model, at, way, lift, at_rest && shut_or_open);
                    }
                }
            }
            let Some(worker) = art.looks.crew_of(&s) else {
                continue;
            };
            let centre = buildings::centre_of(s.tile, s.width, s.depth);
            for (k, (at, facing)) in buildings::crew_spots(centre, s.width, s.depth)
                .into_iter()
                .enumerate()
            {
                let foot = Vec3::new(at.x, ground(at.x, at.y), at.y);
                let Some(spot) = art.place(worker, 1.0, foot) else {
                    continue;
                };
                let Some(pose) = art
                    .clips
                    .pose(worker, swing(k % 2 == 0), time + k as f32 * 0.37)
                else {
                    continue;
                };
                art.buckets.push(
                    worker,
                    spot,
                    SoldierInstance {
                        pos: at.to_array(),
                        facing: facing.to_array(),
                        frames: pose.rows,
                        flags: models::pose_flags(pose, 0, false),
                        color: [r, g, b, gc_render::TONE_NEUTRAL],
                        lift: 0.0,
                        scale: 1.0,
                        ..Default::default()
                    },
                );
            }
        }
        for w in self.ambient.walkers.seen() {
            let [r, g, b] = color_of(&self.parties, w.owner);
            let foot = Vec3::new(w.pos.x, ground(w.pos.x, w.pos.y), w.pos.y);
            let Some(spot) = art.place(w.worker, 1.0, foot) else {
                continue;
            };
            let action = if w.walking {
                Action::Walk
            } else {
                Action::Idle
            };
            let Some(pose) = art.clips.pose(w.worker, action, time + w.phase * 4.0) else {
                continue;
            };
            art.buckets.push(
                w.worker,
                spot,
                SoldierInstance {
                    pos: w.pos.to_array(),
                    facing: w.facing.to_array(),
                    frames: pose.rows,
                    flags: models::pose_flags(pose, 0, false),
                    color: [r, g, b, gc_render::TONE_NEUTRAL],
                    lift: 0.0,
                    scale: 1.0,
                    ..Default::default()
                },
            );
        }
    }
}
