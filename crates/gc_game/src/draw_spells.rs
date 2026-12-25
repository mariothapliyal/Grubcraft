//! Handing the field to [`crate::spells`]: who a cast reaches, who has been
//! moved by a power, and what powers do to buildings (Conquest).

use gc_render::{Band, Mark, Ribbon, Rim, Sigil};
use gc_sim::{RegimentHandle, Structures};
use glam::{Vec2, Vec3, Vec3Swizzles};

use gc_sim::structures::Role;

use crate::convert::from_fx_vec;
use crate::siege::Style;
use crate::spells::{ACID_HEART, BRUISE, GLASS, GRUB, ICE, LEAP_TILES, VIOLET};
use crate::{Running, buildings, fx_to_f32, power_edge, spells};

impl Running {
    /// The abilities cast this tick (hero, slot and where) that the viewer
    /// sees, and the regiments no legs could have taken where they are.
    pub(crate) fn tell_spells(&mut self, casts: Vec<(RegimentHandle, u8, Vec2)>) {
        if !self.spells.on() {
            return;
        }
        let world = &self.world;
        let standing = standing!(self);
        let ground = |p: Vec2| Vec3::new(p.x, standing.height(p), p.y);
        let sees = |p: Vec2| {
            self.reveal_all || self.fog.sees_tile((p.x.floor() as i32, p.y.floor() as i32))
        };
        let was = |h: RegimentHandle| {
            (self.prev_positions.get(h.index as usize).copied().flatten())
                .filter(|p| p.0 == h)
                .map(|p| p.1)
        };
        let mut cast_by = Vec::new();
        for (hero, slot, at) in casts {
            cast_by.push(hero);
            let Some(h) = world.hero_of(hero) else {
                continue;
            };
            let Some(kit) = h.kit.map(|k| k.kit) else {
                continue;
            };
            let stands = from_fx_vec(h.at);
            let from = was(hero).unwrap_or(stands);
            if !(sees(at) || sees(from)) {
                continue;
            }
            let on = spells::reach(kit, slot).map_or_else(Vec::new, |(tiles, friends)| {
                let mut near: Vec<_> = (world.regiments.iter())
                    .filter(|r| {
                        r.handle != hero
                            && world.hostile(h.owner, r.owner) != friends
                            && (self.reveal_all || world.sees(self.sandbox.side, r.handle))
                    })
                    .map(|r| {
                        let size = self.units.stats[usize::from(r.unit)].block_size_in(
                            r.formation,
                            r.files,
                            r.models,
                        );
                        let half = fx_to_f32(size.0).max(fx_to_f32(size.1)) * 0.5;
                        (from_fx_vec(r.position).distance(at) - half, r.handle)
                    })
                    .filter(|&(d, _)| d <= tiles)
                    .collect();
                near.sort_by(|a, b| a.0.total_cmp(&b.0));
                near.into_iter().map(|(_, h)| h).collect()
            });
            // A symphony plays in its own halls, a crash falls on the
            // enemies'.
            let halls = match (kit, slot) {
                (gc_sim::abilities::Kit::Maestro, 1) => Some(false),
                (gc_sim::abilities::Kit::Magnate, 1) => Some(true),
                _ => None,
            };
            let halls = halls.map_or_else(Vec::new, |enemies| {
                (world.structures().into_iter().flat_map(Structures::iter))
                    .filter(|s| {
                        let role = self.buildings.stats[usize::from(s.building)].role;
                        let fits = if enemies {
                            world.hostile(h.owner, s.owner)
                                && role == gc_sim::structures::Role::Main
                        } else {
                            s.owner == h.owner
                                && self.buildings.stats[usize::from(s.building)]
                                    .tunes
                                    .is_some()
                        };
                        fits && sees(buildings::centre_of(s.tile, s.width, s.depth))
                    })
                    .map(|s| {
                        let mid = buildings::centre_of(s.tile, s.width, s.depth);
                        (ground(mid), f32::from(s.width.max(s.depth)) * 0.5)
                    })
                    .take(12)
                    .collect()
            });
            self.spells.cast(spells::Told {
                kit,
                slot,
                hero,
                from: ground(from),
                at: ground(at),
                on,
                halls,
            });
        }
        // (Set down where they are told to be, before a battle begins.)
        if world.deploying() {
            return;
        }
        for r in world.regiments.iter() {
            let Some(from) = was(r.handle).filter(|_| !cast_by.contains(&r.handle)) else {
                continue;
            };
            let to = from_fx_vec(r.position);
            if from.distance_squared(to) < LEAP_TILES * LEAP_TILES
                || !(sees(from) || sees(to))
                || !(self.reveal_all || world.sees(self.sandbox.side, r.handle))
            {
                continue;
            }
            let size =
                self.units.stats[usize::from(r.unit)].block_size_in(r.formation, r.files, r.models);
            let half = Vec2::new(fx_to_f32(size.0), fx_to_f32(size.1)) * 0.5;
            self.spells.moved(r.handle, ground(from), ground(to), half);
        }
    }

    /// Lay out the frame's spells, `dt` seconds of the effects' clock after
    /// the last: none while `viewing` something other than the field.
    pub(crate) fn draw_spells(&mut self, dt: f32, viewing: bool, cull: &gc_render::Cull) {
        let (downs, grown) = (self.siege.take_downs(), self.siege.take_grown());
        if viewing || !self.spells.on() || self.catching_up() {
            self.wakes.clear();
            self.renderer.set_spells(&[], &[]);
            return;
        }
        let standing = standing!(self);
        let ground = |p: Vec2| standing.height(p);
        let foot = |l: &crate::siege::Look| Vec3::new(l.centre().x, l.base, l.centre().y);
        for l in downs {
            // Under a stone hall's roof there is a fire lit; a wall is only
            // stone.
            let style = match l.stuff.style {
                Style::Stone if l.role != Role::Wall => Style::Timber,
                style => style,
            };
            self.spells.fell(foot(&l), (l.max - l.min) * 0.5, style);
        }
        for l in grown {
            self.spells.grew(foot(&l), (l.max - l.min) * 0.5);
        }
        let now = self.atmosphere_seconds();
        let mut threads = self.choir_lines(now);
        threads.append(&mut self.wakes);
        let sites = self.building_marks(now, |at, r| cull.sees(at.extend(ground(at)).xzy(), r));
        let (sigils, ribbons) = self.spells.frame(
            self.effects.recipes(),
            dt,
            &ground,
            threads,
            sites,
            |at, r| cull.sees(at, r),
        );
        self.renderer.set_spells(sigils, ribbons);
    }

    /// The split sacs that lie where a regiment of the Brood hatched, if the
    /// field is `seen` up close.
    pub(crate) fn push_husks(&mut self, seen: bool) {
        // (Asked for either way: it is also how they are forgotten.)
        let husks = self.husks.lying(self.puppets.time()).filter(|_| seen);
        let Some((model, art)) = (self.art.as_mut()).and_then(|art| Some((art.props.husk?, art)))
        else {
            return;
        };
        let standing = standing!(self);
        for prop in husks {
            let ground = standing.base(prop.pos);
            crate::props::put(art, model, prop, ground);
        }
    }

    /// The clock everything in the air moves by.
    pub(crate) fn atmosphere_seconds(&self) -> f32 {
        self.last_frame
            .saturating_duration_since(self.started)
            .as_secs_f32()
    }

    /// The Choir's chords, links and tuning beams, as threads of light from
    /// crystal to crystal: only its own side's, as `buildings::push_chords`
    /// says.
    fn choir_lines(&self, now: f32) -> Vec<Ribbon> {
        let (side, all) = (self.sandbox.side, self.reveal_all);
        let hm = &self.heightmap;
        let over = |p: gc_fixed::FxVec2, up: f32| {
            let p = from_fx_vec(p);
            Vec3::new(p.x, hm.height_at(p.x, p.y) + up, p.y)
        };
        let line = |from: Vec3, to: Vec3, half, strength, color| Ribbon {
            from,
            to,
            bend: Vec3::Y * (from.distance(to) * 0.05),
            half,
            band: Band::Thread,
            color,
            heart: GLASS,
            age: now % 600.0,
            grow: 1.1,
            strength,
            seed: from.x as i32 as u8,
        };
        let links = (self.world.links().iter())
            .filter(|l| all || l.owner == side)
            .map(|l| {
                let [from, to] = l.at.map(|p| over(p, 2.6));
                if l.harmony > 0 {
                    let more = f32::from(l.harmony) / 100.0;
                    line(from, to, 0.5, (0.75 + more * 0.25).min(1.0), VIOLET)
                } else {
                    line(from, to, 0.28, 0.5, ICE)
                }
            });
        let tuned = (self.world.structures().zip(self.world.economy()))
            .into_iter()
            .flat_map(|(structures, economy)| {
                economy
                    .nodes()
                    .filter_map(|n| Some((structures.get(n.tuner?)?, n.at)))
                    .filter(|(s, _)| all || s.owner == side)
                    .collect::<Vec<_>>()
            })
            .map(|(s, node)| {
                let mid = buildings::centre_of(s.tile, s.width, s.depth);
                let from = Vec3::new(mid.x, hm.height_at(mid.x, mid.y) + 2.2, mid.y);
                line(from, over(node, 0.5), 0.36, 0.95, ICE)
            });
        links.chain(tuned).collect()
    }

    /// The guts that carry the Brood's Grub home, the veins that feed each of
    /// its buildings as it grows, the light running round each building that a
    /// power hastes, of those shown, and the outline of the Choir's fields of
    /// power: as [`buildings::push_fields`] says whose and when they stand out.
    fn building_marks(&self, now: f32, sees: impl Fn(Vec2, f32) -> bool) -> Vec<Sigil> {
        let Some(structures) = self.world.structures() else {
            return Vec::new();
        };
        let shown = buildings::shown_to(&self.buildings, self.sandbox.side, self.reveal_all);
        let mut marks: Vec<_> =
            (buildings::vein_flows(&self.world, self.sandbox.side, self.reveal_all).iter())
                .filter_map(|flow| {
                    let way = flow.to? - flow.from;
                    Some(Sigil {
                        at: flow.from + way * 0.5,
                        // (Room for its winding and its roots.)
                        half: Vec2::new(1.4, way.length() * 0.5),
                        dir: way.try_normalize()?,
                        mark: Mark::Gut,
                        rim: Rim::Seethe,
                        color: flow.colour(crate::color_of(&self.parties, flow.owner)),
                        heart: if flow.cut { [0; 3] } else { GRUB },
                        age: now % 600.0,
                        grow: 1.0,
                        strength: 1.0,
                        seed: flow.from.x as i32 as u8,
                    })
                })
                .collect();
        for s in structures.iter() {
            let grows = !s.finished()
                && s.line.is_none()
                && self.buildings.faction(s.building) == Some(gc_data::Faction::Brood);
            let hasted = self.world.structure_haste(s.handle) > 0;
            if !(grows || hasted) || !shown(&s) {
                continue;
            }
            let half = Vec2::new(f32::from(s.width), f32::from(s.depth)) * 0.5;
            let mark = Sigil {
                at: buildings::centre_of(s.tile, s.width, s.depth),
                half: half + 1.0,
                dir: Vec2::Y,
                mark: Mark::Rim,
                rim: Rim::Current,
                color: ICE,
                heart: GLASS,
                age: now % 600.0,
                grow: 1.0,
                strength: 1.0,
                seed: s.handle.index as u8,
            };
            if hasted {
                marks.push(mark);
            }
            if grows {
                marks.push(Sigil {
                    half: Vec2::splat(half.max_element() + 1.8),
                    mark: Mark::Veins,
                    rim: Rim::Fire,
                    color: BRUISE,
                    heart: ACID_HEART,
                    grow: 0.35 + 0.7 * f32::from(s.built_percent) / 100.0,
                    strength: 0.8,
                    ..mark
                });
            }
        }
        let strength = if self.laying_needs_power() { 1.0 } else { 0.7 };
        let fields: Vec<_> = (self.world.power_fields())
            .filter(|f| self.reveal_all || f.owner == self.sandbox.side)
            .collect();
        for (i, f) in fields.iter().enumerate() {
            let [x, y, w, d] = f.foot.map(|v| v as f32);
            let half = Vec2::new(w, d) * 0.5;
            let (at, out) = (Vec2::new(x, y) + half, half + f.reach as f32);
            if !sees(at, out.length() + 2.0) {
                continue;
            }
            let parts = power_edge::open_edge(&fields, i).into_iter();
            marks.extend(parts.map(|part| Sigil {
                at,
                half: out,
                dir: part,
                mark: Mark::Field,
                rim: Rim::Sound,
                color: ICE,
                heart: GLASS,
                age: now % 600.0,
                grow: f.reach as f32,
                strength,
                seed: f.building.index as u8,
            }));
        }
        marks
    }
}
