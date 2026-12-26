//! The art packs, and what is made again when they or the quality change.

use gc_platform::logln;

use crate::shadows::SHADOW_SIZE;
use crate::targets::{depth_map, sun_maps};
use crate::{
    Families, NearMap, Renderer, Tier, WorldViews, ground_ultra, plants, shadows, soldiers,
    soldiers_ultra, upload,
};

impl Renderer {
    /// The Ultra surface detail (`assets/detail-ultra.pak`: the fifteen
    /// classes at 512 px), embedded by the game. Nothing is uploaded until the tier is Ultra; it is layered
    /// over buildings and units in place of High's 256 px pack.
    pub fn set_detail(&mut self, pack: Option<gc_assets::detail::Detail<'static>>) {
        self.detail_pack = pack;
        self.soldier_ultra_failed = false;
        if let Some(u) = self.soldiers.ultra.take() {
            self.static_gpu_bytes -= u.bytes;
            if let Some(m) = &mut self.soldiers.models {
                m.ultra_group = None;
            }
        }
        if self.quality.tier == Tier::Ultra {
            self.refresh_soldier_ultra();
        }
    }

    /// Make or drop the Ultra soldier detail to match the tier and the
    /// models (made on Ultra, kept on High once made).
    pub(super) fn refresh_soldier_ultra(&mut self) {
        let kept = self.quality.may_reach(Tier::Ultra) && self.soldiers.ultra.is_some();
        let want = (self.quality.tier == Tier::Ultra || kept)
            && self.options.ultra_detail
            && self.detail_pack.is_some()
            && self.soldiers.models.is_some();
        if !want {
            if let Some(u) = self.soldiers.ultra.take() {
                self.static_gpu_bytes -= u.bytes;
            }
            if let Some(m) = &mut self.soldiers.models {
                m.ultra_group = None;
            }
            return;
        }
        if self.soldier_ultra_failed {
            return;
        }
        let Some(pack) = self.detail_pack else { return };
        if self.soldiers.ultra.is_none() {
            let mut up = upload::Uploader::new(&self.device, &self.queue);
            match soldiers_ultra::UltraSoldiers::new(
                &mut up,
                &pack,
                &self.soldiers.textured_layout,
                &self.soldiers.models_layout,
                self.hdr_target,
            ) {
                Ok(u) => {
                    self.static_gpu_bytes += u.bytes;
                    self.soldiers.ultra = Some(u);
                }
                Err(e) => {
                    drop(up);
                    logln!("grubcraft: Ultra detail off: {e}");
                    self.soldier_ultra_failed = true;
                    return;
                }
            }
        }
        self.soldiers.make_ultra_group(&self.device);
    }

    /// The Ultra ground textures (`assets/terrain-ultra.pak`) and the Ultra rock
    /// and bark kits (`assets/scenery-ultra.pak`), embedded by the game, as one
    /// pair that is used together, with `factions`, the ground of each
    /// faction's land, behind them. All three are uploaded here and `factions`
    /// is not held after this returns.
    pub fn set_ground_pack(
        &mut self,
        pack: Option<(
            gc_assets::ground::Ground<'static>,
            gc_assets::ground::Ground<'static>,
        )>,
        factions: Option<&gc_assets::ground::Ground<'_>>,
    ) {
        self.ground_pack = pack;
        self.ultra_failed = false;
        // A new pack replaces the arrays that were made from the old one.
        if let Some(u) = self.ultra.take() {
            self.static_gpu_bytes -= u.bytes;
            self.rebind_world();
        }
        self.refresh_ultra(factions);
        self.refresh_near();
    }

    /// Make the sun's maps again when the preset asks for another size.
    pub(super) fn refresh_sun_maps(&mut self) {
        let old = self.shadow_texture.width();
        let side = SHADOW_SIZE >> self.quality.spend.shadow_halved;
        if !self.options.shadows || side == old {
            return;
        }
        [self.shadow_texture, self.shadow_still] = sun_maps(&self.device, side);
        self.shadow_map = self.shadow_texture.create_view(&Default::default());
        self.shadow_still_view = self.shadow_still.create_view(&Default::default());
        self.static_gpu_bytes += 2 * shadows::map_bytes(side);
        self.static_gpu_bytes -= 2 * shadows::map_bytes(old);
        // The kept map is empty.
        self.land_changes += 1;
        self.rebind_world();
    }

    /// Make or drop Ultra's near shadow map (the far map's size, 8 MB) to
    /// match the Ultra ground, whose shader text reads it, and bind it.
    pub(super) fn refresh_near(&mut self) {
        let want = self.ultra.is_some()
            && self.quality.tier == Tier::Ultra
            && self.options.shadows
            && self.options.ultra_shadows;
        if want == self.near_shadow.is_some() {
            return;
        }
        if want {
            let texture = depth_map(
                &self.device,
                "near sun shadow map",
                SHADOW_SIZE,
                wgpu::TextureUsages::TEXTURE_BINDING,
            );
            let view = texture.create_view(&Default::default());
            let bytes = shadows::map_bytes(SHADOW_SIZE);
            self.near_shadow = Some(NearMap {
                _texture: texture,
                view,
                bytes,
            });
        } else {
            self.near_shadow = None;
            self.near_drawn = false;
        }
        self.rebind_world();
    }

    /// The pipeline layouts the Ultra ground is drawn with.
    fn ground_layouts(&self) -> ground_ultra::Layouts {
        let (keep, kept) = (self.kept_ground.as_ref())
            .map(|k| k.pipeline_layouts(&self.device, &self.bind_group_layout))
            .unzip();
        ground_ultra::Layouts {
            world: self.world_layout.clone(),
            keep,
            kept,
        }
    }

    /// `tier` may be drawn at soon (the frame-time governor's next step down):
    /// make what it needs beside the game, so going there is no hitch. Cheap
    /// once that has begun.
    pub fn make_ready_for(&mut self, tier: Tier) {
        if self.ultra.as_ref().is_none_or(|u| u.ready_for(tier)) {
            return;
        }
        let layouts = self.ground_layouts();
        if let Some(u) = &mut self.ultra {
            u.make_ready(&self.device, layouts, self.hdr_target, tier);
        }
    }

    /// Make or drop the Ultra ground to match the tier, with that tier's
    /// pipelines, and bind the arrays that are in use to the map's world bind
    /// groups. `factions` is for the arrays' making.
    pub(super) fn refresh_ultra(&mut self, factions: Option<&gc_assets::ground::Ground<'_>>) {
        let Some((pack, extra)) = self.ground_pack else {
            if let Some(u) = self.ultra.take() {
                self.static_gpu_bytes -= u.bytes;
                self.rebind_world();
            }
            return;
        };
        let tier = self.quality.tier;
        let made = (self.ultra.as_ref()).is_some_and(|u| u.draws_at() == tier);
        if made || self.ultra_failed {
            return;
        }
        let layouts = self.ground_layouts();
        if let Some(u) = &mut self.ultra {
            if let Err(e) = u.draw_at(&self.device, &layouts, self.hdr_target, tier) {
                logln!("grubcraft: Ultra ground off: {e}");
                self.static_gpu_bytes -= u.bytes;
                self.ultra = None;
                self.ultra_failed = true;
                self.rebind_world();
            }
            return;
        }
        let mut up = upload::Uploader::new(&self.device, &self.queue);
        match ground_ultra::UltraGround::new(
            &mut up,
            (&pack, &extra, factions),
            &layouts,
            self.hdr_target,
            tier,
            self.options.halve_maps,
        ) {
            Ok(u) => {
                drop(up);
                self.static_gpu_bytes += u.bytes;
                self.ultra = Some(u);
                self.rebind_world();
            }
            Err(e) => {
                drop(up);
                logln!("grubcraft: Ultra ground off: {e}");
                self.ultra_failed = true;
            }
        }
    }

    /// Make the map's world bind groups again, for ground arrays that changed.
    pub(super) fn rebind_world(&mut self) {
        let Some(t) = &self.terrain else { return };
        let near_map = self
            .near_shadow
            .as_ref()
            .map_or(&self.no_shadow_map, |n| &n.view);
        let bind_group = self.world_bind_group(&t.views, &self.globals, &self.shadow_map, near_map);
        let shadow_bind_group = self.world_bind_group(
            &t.views,
            &self.shadow_globals,
            &self.no_shadow_map,
            &self.no_shadow_map,
        );
        let near_bind_group = self.world_bind_group(
            &t.views,
            &self.near_globals,
            &self.no_shadow_map,
            &self.no_shadow_map,
        );
        if let Some(t) = &mut self.terrain {
            t.near_bind_group = near_bind_group;
            t.bind_group = bind_group;
            t.shadow_bind_group = shadow_bind_group;
        }
    }

    /// Upload what the soldier models share, their bone animation texture and
    /// skeletons, and take their meshes and maps from `source` as they are
    /// wanted ([`Renderer::want_models`]). `detail` is the shared surface
    /// detail layered over their textures.
    pub fn set_models(
        &mut self,
        models: &gc_assets::model::Models<'_>,
        source: std::sync::Arc<dyn Families>,
        detail: Option<&gc_assets::detail::Detail<'_>>,
    ) -> Result<(), String> {
        let limit = self.device.limits().max_texture_dimension_2d;
        if models.bone_rows() > limit {
            return Err(format!(
                "{} bone animation rows, more than this GPU's {limit}",
                models.bone_rows()
            ));
        }
        self.soldiers.models = Some(soldiers::upload(
            &self.device,
            &self.queue,
            &self.soldiers,
            models,
            source,
            detail,
            self.options.halve_maps,
        )?);
        // The kept shadow map may hold shadows of the old ones.
        self.land_changes += 1;
        // New models: the Ultra group is made for them from what is there.
        if self.soldiers.ultra.is_some() {
            self.soldiers.make_ultra_group(&self.device);
        } else if self.quality.tier == Tier::Ultra {
            self.refresh_soldier_ultra();
        }
        Ok(())
    }

    /// Read the art of `models` (their numbers) ahead of when they are drawn:
    /// a frame that draws a model whose art is not here waits for it.
    pub fn want_models(&mut self, models: impl Iterator<Item = usize>) {
        if let Some(m) = &mut self.soldiers.models {
            m.want(models);
        }
    }

    /// Let go of the art of every model but `models`, and those that come
    /// with them.
    pub fn hold_models(&mut self, models: impl Iterator<Item = usize>) {
        if let Some(m) = &mut self.soldiers.models {
            m.hold_only(models);
        }
    }

    /// Whether the art of a model that was wanted could not be read, so that
    /// nothing draws it till the next [`Renderer::hold_models`].
    pub fn models_lost(&self) -> bool {
        self.soldiers.models.as_ref().is_some_and(|m| m.lost() > 0)
    }

    /// Bytes of models' art the last frame copied to the GPU.
    pub fn model_bytes_copied(&self) -> u64 {
        self.soldiers.models.as_ref().map_or(0, |m| m.copied)
    }

    /// Upload the scenery models (trees, bushes, grass, rocks) once.
    pub fn set_scenery(&mut self, scenery: &gc_assets::scenery::Scenery<'_>) -> Result<(), String> {
        self.scenery.upload(&self.device, &self.queue, scenery)
    }

    /// Upload the leafy scenery (plants.rs), after
    /// [`Renderer::set_scenery`]: a batch's model past the scenery pack's is
    /// one of these. The `n`th one's top moves `sways[n]` tiles in a gust.
    pub fn set_plants(
        &mut self,
        models: &gc_assets::model::Models<'_>,
        sways: &[f32],
    ) -> Result<(), String> {
        let plants = plants::Plants::new(
            &self.device,
            &self.queue,
            &self.bind_group_layout,
            self.hdr_target,
            models,
            sways,
            self.options.halve_maps,
        )?;
        self.scenery.set_plants(plants);
        Ok(())
    }

    /// The world bind group of the map held in `v`, drawing as `globals` say
    /// with `shadow_map` bound: its ground arrays and the sampler that reads
    /// them are the Ultra ground's while that is made, else the plain ground's.
    pub(super) fn world_bind_group(
        &self,
        v: &WorldViews,
        globals: &wgpu::Buffer,
        shadow_map: &wgpu::TextureView,
        near_map: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        let (ground_color, ground_normal, ground_sampler) = match &self.ultra {
            Some(u) => (&u.color, &u.normal, &u.sampler),
            None => (&self.ground.color, &self.ground.normal, &self.rock_sampler),
        };
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("world"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&v.heightmap),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(shadow_map),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.shadow_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&v.fog),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&self.soft_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&v.tint),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(&self.rock.color),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::TextureView(&self.rock.normal),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: wgpu::BindingResource::Sampler(ground_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: wgpu::BindingResource::TextureView(&v.cliff),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: wgpu::BindingResource::TextureView(&v.occlusion),
                },
                wgpu::BindGroupEntry {
                    binding: 12,
                    resource: wgpu::BindingResource::TextureView(ground_color),
                },
                wgpu::BindGroupEntry {
                    binding: 13,
                    resource: wgpu::BindingResource::TextureView(ground_normal),
                },
                wgpu::BindGroupEntry {
                    binding: 14,
                    resource: wgpu::BindingResource::TextureView(&self.scenery_detail.color),
                },
                wgpu::BindGroupEntry {
                    binding: 15,
                    resource: wgpu::BindingResource::TextureView(&self.scenery_detail.normal),
                },
                wgpu::BindGroupEntry {
                    binding: 16,
                    resource: wgpu::BindingResource::TextureView(&v.land),
                },
                wgpu::BindGroupEntry {
                    binding: 17,
                    resource: wgpu::BindingResource::TextureView(&v.scar),
                },
                wgpu::BindGroupEntry {
                    binding: 18,
                    resource: wgpu::BindingResource::TextureView(&v.look),
                },
                wgpu::BindGroupEntry {
                    binding: 19,
                    resource: wgpu::BindingResource::TextureView(&v.river),
                },
                wgpu::BindGroupEntry {
                    binding: 20,
                    resource: wgpu::BindingResource::TextureView(&v.slope),
                },
                wgpu::BindGroupEntry {
                    binding: 21,
                    resource: wgpu::BindingResource::TextureView(&v.water_data),
                },
                wgpu::BindGroupEntry {
                    binding: 22,
                    resource: wgpu::BindingResource::TextureView(&v.ecology),
                },
                wgpu::BindGroupEntry {
                    binding: 23,
                    resource: wgpu::BindingResource::TextureView(&v.contact),
                },
                wgpu::BindGroupEntry {
                    binding: 24,
                    resource: wgpu::BindingResource::TextureView(&v.trample),
                },
                wgpu::BindGroupEntry {
                    binding: 25,
                    resource: wgpu::BindingResource::TextureView(near_map),
                },
                wgpu::BindGroupEntry {
                    binding: 26,
                    resource: self.near_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 27,
                    resource: wgpu::BindingResource::TextureView(&self.weather.dome),
                },
                wgpu::BindGroupEntry {
                    binding: 28,
                    resource: wgpu::BindingResource::TextureView(&self.weather.noise),
                },
            ],
        })
    }
}
