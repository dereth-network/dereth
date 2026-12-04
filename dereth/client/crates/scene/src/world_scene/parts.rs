//! Part meshes, material state and vertex submission.

use super::*;

impl dereth_primitives::RenderBackend for TextureUploader<'_> {
    fn upload_mesh(&mut self, _m: &dereth_primitives::MeshData) -> dereth_primitives::MeshHandle {
        debug_assert!(false, "the terrain path submits its own vertices");
        dereth_primitives::MeshHandle(0)
    }

    fn upload_texture(&mut self, t: &dereth_primitives::TextureData) -> TextureHandle {
        // Generated landscape textures are uncached, including the separate runtime AUTOGEN copy.
        match self
            .gpu
            .upload_imgtex_keyed(dereth_render::TextureKey::UNCACHED, t)
        {
            Ok(slot) => TextureHandle(slot.0),
            Err(e) => {
                if self.error.is_none() {
                    self.error = Some(e);
                }
                TextureHandle(NO_TEXTURE)
            }
        }
    }

    fn draw(&mut self, _batch: &dereth_primitives::DrawBatch) {
        debug_assert!(false, "the terrain path submits its own draws");
    }
}
impl SceneDraw {
    /// [`Self::build_part_meshes`] for a server object or the body, with the objects' look.
    ///
    /// Each part is built wholly from one era
    /// ([`dereth_client_runtime::models::parts_for_look`]): from the look's files through the
    /// look's surface cache, with its texture changes carried onto the look's pictures, when
    /// the look may stand for it; from `world` otherwise, and every part when the look is the
    /// world's own. Each part records which cache holds its pictures. `setup` is the setup the
    /// array was built on, which tells a remodel the look draws with its own parts.
    pub(super) fn build_object_meshes(
        &mut self,
        world: &RetailDatStore,
        gpu: &mut Gpu,
        setup: Option<DataId>,
        array: &[dereth_animation::parts::PhysicsPart],
        is_player: bool,
    ) -> Result<Vec<PartLevels>, WorldError> {
        let Some((files, identity)) = self
            .land
            .objects
            .as_ref()
            .map(|l| (Arc::clone(&l.files), Arc::clone(&l.identity)))
        else {
            return self.build_part_meshes(world, gpu, array, is_player);
        };
        let chosen =
            dereth_client_runtime::models::parts_for_look(world, &files, &identity, setup, array);
        let from_look = chosen.iter().filter(|p| p.is_some()).count();
        self.stats.object_parts_from_look += from_look as u64;
        self.stats.object_parts_from_world += (chosen.len() - from_look) as u64;
        if from_look == 0 {
            self.stats.object_appearances_from_world += 1;
            return self.build_part_meshes(world, gpu, array, is_player);
        }
        self.stats.object_appearances_from_look += 1;
        // One part at a time, each through its own era's files and cache; the body's record of
        // what each part was built from is gathered across them.
        let mut parts = Vec::with_capacity(array.len());
        let mut built_from = Vec::new();
        for (part, look) in array.iter().zip(&chosen) {
            let mut built = match look {
                // A part the world draws beside the look's parts takes the look's colours
                // where the look has them, so the object is one colour across its parts.
                None => {
                    match dereth_client_runtime::models::colours_for_look(&files, &identity, part) {
                        Some((coloured, ranges)) => self.build_part_meshes_coloured(
                            world,
                            gpu,
                            std::slice::from_ref(&coloured),
                            is_player,
                            Some((&files, ranges)),
                        )?,
                        None => self.build_part_meshes(
                            world,
                            gpu,
                            std::slice::from_ref(part),
                            is_player,
                        )?,
                    }
                }
                Some(p) => {
                    // The build reads the scene's surface cache; for the look it is the
                    // look's, put in its place for the length of the build and given back
                    // whatever the build returns.
                    let lk = self.land.objects.as_mut().expect("the look is drawn");
                    let mut cache = std::mem::take(&mut lk.cache);
                    std::mem::swap(&mut self.land.bake, &mut cache);
                    let built =
                        self.build_part_meshes(&files, gpu, std::slice::from_ref(p), is_player);
                    std::mem::swap(&mut self.land.bake, &mut cache);
                    self.land.objects.as_mut().expect("the look is drawn").cache = cache;
                    let mut built = built?;
                    for b in &mut built {
                        b.from_look = true;
                    }
                    built
                }
            };
            if is_player {
                built_from.append(&mut self.character_built_from);
            }
            parts.append(&mut built);
        }
        if is_player {
            self.character_built_from = built_from;
        }
        Ok(parts)
    }

    /// The mip chains the server objects `creates` names (each its setup and description) would
    /// make one at a time in their uploads as they are built, made together across the machine's
    /// threads and kept, every thread joined before this returns: each object's build then takes
    /// them from those kept ([`crate::mip_worker::Chains::Kept`]). Returns how many were made.
    pub fn make_object_chains(
        &mut self,
        assets: &Arc<dereth_world_data::anim_assets::DatAnimAssets>,
        store: &Arc<RetailDatStore>,
        gpu: &Gpu,
        creates: &[(DataId, &dereth_protocol::types::ObjDesc)],
    ) -> usize {
        if !self.land.keep_object_chains {
            return 0;
        }
        let mut jobs = Vec::new();
        #[allow(clippy::as_conversions)]
        // LINT-OK: the image scale's shift count, as the chains' own keys cast it.
        let scale = self.land.bake.image_scale as u32;
        for &(setup, objdesc) in creates {
            let key = AppearanceKey::new(setup, objdesc);
            // An appearance already built is shared, not built again; one whose chains are all
            // still kept takes them as it is built.
            if self.object_meshes.contains_key(&key)
                || self
                    .chains_of_appearance
                    .get(&(key.clone(), scale))
                    .is_some_and(|keys| keys.iter().all(|k| self.land.mip_worker.has_chain(*k)))
            {
                continue;
            }
            let Some(parts) =
                dereth_client_runtime::world_objects::parts_of_create(assets, setup, objdesc)
            else {
                continue;
            };
            let from = jobs.len();
            self.object_chain_jobs(store, gpu, setup, &parts, false, &mut jobs);
            let keys = jobs[from..].iter().map(|(k, _, _)| *k).collect();
            self.chains_of_appearance.insert((key, scale), keys);
        }
        let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        crate::mip_worker::build_chains(&mut self.land.mip_worker, jobs, threads)
    }

    /// The mip chains building every server object and the body again would make, made together
    /// across the machine's threads and kept, every thread joined before this returns, as
    /// [`Self::make_object_chains`] makes a dispatch's. Returns how many were made.
    pub(super) fn make_all_object_chains(
        &mut self,
        ws: &WorldState,
        store: &RetailDatStore,
        gpu: &Gpu,
    ) -> usize {
        if !self.land.keep_object_chains {
            return 0;
        }
        let mut jobs = Vec::new();
        let objects: Vec<(DataId, bool, Vec<dereth_animation::parts::PhysicsPart>)> = self
            .object_draws
            .iter()
            .filter_map(|(id, o)| {
                let parts = ws
                    .objects
                    .get(id)?
                    .sim
                    .driver
                    .borrow()
                    .part_array
                    .parts
                    .clone();
                Some((o.setup, o.appearance.is_none(), parts))
            })
            .chain(
                ws.character
                    .as_ref()
                    .map(|c| (c.setup_id(), true, c.driver().part_array.parts.clone())),
            )
            .collect();
        for (setup, is_player, parts) in objects {
            self.object_chain_jobs(store, gpu, setup, &parts, is_player, &mut jobs);
        }
        let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        crate::mip_worker::build_chains(&mut self.land.mip_worker, jobs, threads)
    }

    /// The chains [`Self::build_object_meshes`] would make building `array`, in `jobs`: each part
    /// through the files and cache its build reads.
    fn object_chain_jobs(
        &mut self,
        world: &RetailDatStore,
        gpu: &Gpu,
        setup: DataId,
        array: &[dereth_animation::parts::PhysicsPart],
        is_player: bool,
        jobs: &mut Vec<ChainJob>,
    ) {
        let Some((files, identity)) = self
            .land
            .objects
            .as_ref()
            .map(|l| (Arc::clone(&l.files), Arc::clone(&l.identity)))
        else {
            self.part_chain_jobs(world, gpu, array, is_player, None, false, jobs);
            return;
        };
        let chosen = dereth_client_runtime::models::parts_for_look(
            world,
            &files,
            &identity,
            Some(setup),
            array,
        );
        if chosen.iter().all(Option::is_none) {
            self.part_chain_jobs(world, gpu, array, is_player, None, false, jobs);
            return;
        }
        for (part, look) in array.iter().zip(&chosen) {
            match look {
                None => {
                    match dereth_client_runtime::models::colours_for_look(&files, &identity, part) {
                        Some((coloured, ranges)) => self.part_chain_jobs(
                            world,
                            gpu,
                            std::slice::from_ref(&coloured),
                            is_player,
                            Some((&files, ranges)),
                            false,
                            jobs,
                        ),
                        None => self.part_chain_jobs(
                            world,
                            gpu,
                            std::slice::from_ref(part),
                            is_player,
                            None,
                            false,
                            jobs,
                        ),
                    }
                }
                Some(p) => self.part_chain_jobs(
                    &files,
                    gpu,
                    std::slice::from_ref(p),
                    is_player,
                    None,
                    true,
                    jobs,
                ),
            }
        }
    }

    /// The chains [`Self::build_part_meshes_coloured`] would make building `array` from `store`,
    /// through the look's cache (`from_look`) or the world's, in `jobs`: every level each part
    /// builds, and no part the near band leaves undrawn.
    #[allow(clippy::too_many_arguments)]
    // LINT-OK: the build's own arguments, and where the jobs go.
    fn part_chain_jobs(
        &mut self,
        store: &RetailDatStore,
        gpu: &Gpu,
        array: &[dereth_animation::parts::PhysicsPart],
        is_player: bool,
        colours: Option<(&RetailDatStore, Vec<bool>)>,
        from_look: bool,
        jobs: &mut Vec<ChainJob>,
    ) {
        let mut textures = TextureStore::with_environment_texture_detail(
            store,
            self.cfg.render.environment_texture_detail,
        );
        if let Some((look, ranges)) = colours {
            textures = textures.with_colours_from(look, ranges);
        }
        let (part_degrades, levels) = (self.cfg.part_degrades, self.cfg.part_degrade_levels);
        let land = &mut self.land;
        let cache = match land.objects.as_mut() {
            Some(look) if from_look => &mut look.cache,
            _ => &mut land.bake,
        };
        for part in array {
            if !(is_player || !part_degrades || cache.draws_at_near_band(store, part.gfxobj_id)) {
                continue;
            }
            let record = if part_degrades && levels {
                cache.degrade_record(store, part.gfxobj_id)
            } else {
                None
            };
            let gfxobjs: Vec<DataId> = match record {
                Some(info) => info
                    .degrades
                    .iter()
                    .map(|e| e.gfxobj_id)
                    .filter(|id| id.0 != 0)
                    .collect(),
                None => vec![part.gfxobj_id],
            };
            for gfxobj in gfxobjs {
                let groups = cache
                    .geometry
                    .entry(gfxobj)
                    .or_insert_with(|| build_gfxobj(store, gfxobj))
                    .clone();
                for g in &groups {
                    if let Some(job) = cache.chain_job(
                        store,
                        &textures,
                        gpu,
                        g,
                        part.surface_overrides.as_ref(),
                        &land.mip_worker,
                        jobs,
                    ) {
                        jobs.push(job);
                    }
                }
            }
        }
    }

    /// Turn a setup's part array into drawable meshes, exactly as [`Self::attach_character`]
    /// does for the body. Object space; the transform rides in the `PerDraw` block.
    ///
    /// This runs every part through the near-band guard, so the degrade guard applies to
    /// a creature's part array exactly as it does to a baked static — but
    /// the viewer-distance update consults the degrade record only for a degrading part of an
    /// object other than the player, and uses level 0 otherwise, so the
    /// **local player alone** never consults the record and draws `gfxobj[0]`, which for a
    /// marker is the marker itself. The exemption is the client's, not a convenience here.
    pub(super) fn build_part_meshes(
        &mut self,
        store: &RetailDatStore,
        gpu: &mut Gpu,
        array: &[dereth_animation::parts::PhysicsPart],
        is_player: bool,
    ) -> Result<Vec<PartLevels>, WorldError> {
        self.build_part_meshes_coloured(store, gpu, array, is_player, None)
    }

    /// [`Self::build_part_meshes`], with `colours`, the other era's files and which colour
    /// ranges of the parts' descriptions are read there
    /// ([`TextureStore::with_colours_from`]).
    pub(super) fn build_part_meshes_coloured(
        &mut self,
        store: &RetailDatStore,
        gpu: &mut Gpu,
        array: &[dereth_animation::parts::PhysicsPart],
        is_player: bool,
        colours: Option<(&RetailDatStore, Vec<bool>)>,
    ) -> Result<Vec<PartLevels>, WorldError> {
        let mut textures = TextureStore::with_environment_texture_detail(
            store,
            self.cfg.render.environment_texture_detail,
        );
        if let Some((look, ranges)) = colours {
            textures = textures.with_colours_from(look, ranges);
        }
        let mut parts: Vec<PartLevels> = Vec::new();
        // Recorded here, in the loop that actually reads `part.gfxobj_id` and hands
        // it to `build_gfxobj`, so that it is the *drawn* geometry's id and not the model's.
        // Only for the local body, which is the one array whose meshes are re-baked in place;
        // a `SceneObject` keeps its own `Arc<Vec<Vec<PartMesh>>>` per appearance.
        if is_player {
            self.character_built_from.clear();
        }
        for part in array {
            // The part draw guard `g = gfxobj[deg_level]; if (!g) return`, at
            // the near band, for everything that is not the local player. The part keeps its
            // slot and contributes **no** mesh: the index is the part index every frame's part
            // update writes into, so dropping the entry would shift the
            // whole body.
            let drawn = is_player
                || !self.cfg.part_degrades
                || self.land.bake.draws_at_near_band(store, part.gfxobj_id);
            if !drawn {
                self.land.bake.parts_not_drawn += 1;
            }
            // `part.gfxobj_id` is already the swapped one —
            // ran before this — and `part.surface_overrides` is the texture-map and shift
            // palette half, which reaches the decode through [`build_meshes`].
            //
            // A refused part takes the **empty** group list rather than an early `continue`,
            // and the loop therefore pushes exactly one entry per part whatever it decides:
            // `parts[i]` draws `part_array.parts[i]`, and skipping the push would silently
            // slide every later part's mesh onto the wrong bone. That is written as a shape
            // rather than as an assertion because no capture-driven test in this tree catches
            // it -- it was mutated and stayed green.
            if !drawn {
                if is_player {
                    self.character_built_from.push(part.gfxobj_id);
                }
                // Even a part the near-band guard refused carries its sort centre:
                // the viewer-distance update measures the distance from
                // the graphics object's sort centre whatever drawing later decides, and a probe
                // that reported `(0,0,0)` here would be reporting the bake's shortcut rather
                // than the client's value.
                let sort_center = self.land.bake.sort_center(store, part.gfxobj_id);
                // And its sphere, for the same reason. A part the near-band guard
                // refused has no meshes, so `should_draw_part` never offers it and the sphere
                // is never asked for — but reading it here keeps `spheres` and `levels` the
                // same length on every branch, which is what makes `drawing_sphere_at`'s
                // index the same index as `at`'s.
                let sphere = self.land.bake.drawing_sphere(store, part.gfxobj_id);
                parts.push(PartLevels::single(
                    part.gfxobj_id,
                    sort_center,
                    sphere,
                    Vec::new(),
                ));
                continue;
            }
            // Fills `gfxobj[i]` from
            // `degrades[i].gfxobj_id` and the viewer-distance update re-picks `i`
            // every frame, so a part with a record contributes **one mesh set per level**
            // and [`Self::refresh_part_levels`] chooses between them.
            //
            // The **local player is built with every level too**, and deliberately: the
            // exemption is the viewer-distance update's check that the object is not the player,
            // which is a decision about *selection*, not about what the graphics-object array loads.
            // Building his array one level long would put the exemption in the geometry,
            // where no test could tell it from a body that simply has no other level; built
            // this way, "the player does not degrade" is a level index a test reads.
            let record = if self.cfg.part_degrades && self.cfg.part_degrade_levels {
                self.land.bake.degrade_record(store, part.gfxobj_id)
            } else {
                None
            };
            let build = |scene: &mut Self, gfxobj: DataId, gpu: &mut Gpu| {
                let groups = build_gfxobj(store, gfxobj);
                let land = &mut scene.land;
                let chains = if land.keep_object_chains {
                    crate::mip_worker::Chains::Kept(&mut land.mip_worker)
                } else {
                    crate::mip_worker::Chains::Inline
                };
                build_meshes_with(
                    store,
                    &mut land.bake,
                    &textures,
                    gpu,
                    &groups,
                    part.surface_overrides.as_ref(),
                    None,
                    chains,
                )
                .map_err(|e| WorldError::Render(e.to_string()))
            };
            let Some(info) = record else {
                if is_player {
                    self.character_built_from.push(part.gfxobj_id);
                }
                // **The sort centre is read on this branch too.** A part with no
                // `GfxObjDegradeInfo` (the large majority) given
                // `sort_center = (0,0,0)` would have its viewer distance measured to the part's
                // **origin** rather than to the graphics object's sort centre, which the depth
                // sort then gets wrong. Viewer-distance updating reads
                // the graphics object's sort centre unconditionally.
                let sort_center = self.land.bake.sort_center(store, part.gfxobj_id);
                // Level 0's drawing sphere, the sphere mesh drawing runs
                // `viewcone_check` on. Read through the same memo as the sort centre, and out of
                // the same graphics object.
                let sphere = self.land.bake.drawing_sphere(store, part.gfxobj_id);
                parts.push(PartLevels::single(
                    part.gfxobj_id,
                    sort_center,
                    sphere,
                    build(self, part.gfxobj_id, gpu)?,
                ));
                continue;
            };
            // As on the static side: **229 of the
            // 4,131 shipped records name a level-0 mesh that is not the object pointing at
            // them**, so the id the part *carries* and the id level 0 *draws* are not always
            // the same. `character_built_from` is documented as what the mesh was baked from,
            // so it records level 0's.
            if is_player {
                self.character_built_from.push(info.degrades[0].gfxobj_id);
            }
            let mut levels = Vec::with_capacity(info.degrades.len());
            let mut spheres = Vec::with_capacity(info.degrades.len());
            for e in &info.degrades {
                // `gfxobj_id == 0` is `gfxobj[i] == NULL`: selecting that level draws
                // nothing, which is different from falling back to the previous one.
                if e.gfxobj_id.0 == 0 {
                    levels.push(Vec::new());
                    spheres.push(None);
                } else {
                    levels.push(build(self, e.gfxobj_id, gpu)?);
                    // **per level**, because mesh drawing is handed
                    // the selected level's graphics object and reads the sphere off it. A degrade level is a
                    // different mesh with a different extent, so level 0's sphere would be the
                    // wrong cone test for every other level.
                    spheres.push(self.land.bake.drawing_sphere(store, e.gfxobj_id));
                }
            }
            // The sort centre belongs to level 0's graphics object and is read before any level is picked.
            let sort_center = self
                .land
                .bake
                .sort_center(store, info.degrades[0].gfxobj_id);
            parts.push(PartLevels {
                levels,
                gfxobj: info.degrades[0].gfxobj_id,
                sort_center,
                info: Some(info),
                spheres,
                from_look: false,
            });
        }
        Ok(parts)
    }

    /// A server position, expressed in the renderer's viewer-block-relative space.
    ///
    /// The same transform [`Character::render_frame`](dereth_client_runtime::character::Character::render_frame) applies: a `Position`'s origin is
    /// landblock-local, and the scene's origin is the south-west corner of the block it was
    /// built around (the current landscape viewpoint block).
    pub(super) fn render_frame_of(&self, ws: &WorldState, pos: Position) -> Frame {
        world_step::render_frame_of(ws, self.cfg.landblock, pos)
    }

    /// [`object_shared_distance`] for the local body, measured from its render-space origin.
    pub(super) fn character_shared_distance(
        &self,
        ws: &WorldState,
        cam: Vec3,
        share: &dereth_world_render::degrade_loop::DegradeLevel,
    ) -> Option<(f32, Vec3)> {
        let c = ws.character.as_ref()?;
        let position = c.position();
        let origin = self.render_frame_of(ws, position).origin;
        dereth_world_render::objects::parts::object_viewer_distance(
            origin,
            dereth_physics::landdefs::is_outdoors(position.cell),
            cam,
            share.share_distance_2dsq(false),
        )
    }
}

/// Rebuild every chunked batch's [`StaticBatch::active`] from the levels
/// [`select_levels`] just chose.
///
/// The order of the source buffer is preserved, so a placement's level-*n* mesh is drawn where
/// its level-0 mesh was: with every placement at level 0 and no `gfxobj_id == 0` level in the
/// way, this reproduces [`StaticBatch::vertices`] exactly.
pub(super) fn assemble_batches(batches: &mut [StaticBatch], placements: &[DegradePlacement]) {
    for b in batches {
        if b.chunks.is_empty() {
            continue;
        }
        b.active.clear();
        // A cell's batch keeps which bytes are which part's as the buffer is put together.
        let mut runs: Vec<(u32, u32, u32)> = Vec::new();
        for c in &b.chunks {
            let p = if c.placement == NO_PLACEMENT {
                None
            } else {
                placements.get(c.placement as usize)
            };
            let draw = match p {
                None => c.placement == NO_PLACEMENT,
                Some(p) => p.level == c.level,
            };
            if !draw {
                continue;
            }
            let src = &b.vertices[c.start as usize..c.end as usize];
            // LINT-OK: a byte offset into one cell's or block's vertex buffer. Not a float.
            #[allow(clippy::cast_possible_truncation)]
            let start = b.active.len() as u32;
            // A billboarding placement's vertices are baked in the part's own
            // frame, so the copy *is* the transform. Everything else was baked in world space
            // and is copied byte for byte, which is what keeps a non-billboarding batch
            // identical to its bake.
            match p {
                Some(p) if p.billboards => append_billboarded(&mut b.active, src, &p.draw_pos),
                _ => b.active.extend_from_slice(src),
            }
            // LINT-OK: as above.
            #[allow(clippy::cast_possible_truncation)]
            runs.push((c.part, start, b.active.len() as u32));
        }
        b.part_runs = part_runs_of(runs.into_iter());
        // The reach sphere object-light minimization is handed
        // must be where the geometry is *drawn*. The bake-time sphere is the union of
        // `vertices`, and a billboarding placement's chunk is baked in the part's own frame,
        // so that union sits at the block origin (or spans from the origin to
        // the world-space chunks, tens of metres wide): every light would fail
        // the reach test and a potted plant, vase or brazier would stand in a
        // torch-lit room at ambient alone. The client tests each part's drawing sphere
        // placed by `draw_pos` (the view-cone check); the assembled buffer is that
        // placement applied, so its sphere is the union of the placed parts.
        b.sphere = vertex_sphere(&b.active);
    }
}

/// Copy one chunk of part-local vertices into an assembled buffer through
/// the part's draw-position frame.
///
/// The FVF is [`LAND_VERTEX_STRIDE`] = 24 bytes: `float3 position`, `D3DCOLOR diffuse`,
/// `float2 uv`. Only the position is transformed; the diffuse word
/// [`stamp_vertex_alpha`] wrote at bake time and the texture coordinates are copied
/// untouched, so a billboard keeps its per-surface alpha.
pub(super) fn append_billboarded(out: &mut Vec<u8>, src: &[u8], draw: &Frame) {
    let stride = OBJECT_VERTEX_STRIDE;
    let rot = dereth_terrain::math::l2g(draw.rotation);
    for v in src.chunks_exact(stride) {
        let f = |o: usize| f32::from_le_bytes([v[o], v[o + 1], v[o + 2], v[o + 3]]);
        let local = Vec3::new(f(0), f(4), f(8));
        let w = dereth_terrain::math::localtoglobal(draw, local);
        out.extend_from_slice(&w.x.to_le_bytes());
        out.extend_from_slice(&w.y.to_le_bytes());
        out.extend_from_slice(&w.z.to_le_bytes());
        // The normal turns with the billboard, as the D3D world matrix would turn it.
        let n = dereth_terrain::math::localtoglobalvec(rot, Vec3::new(f(12), f(16), f(20)));
        out.extend_from_slice(&n.x.to_le_bytes());
        out.extend_from_slice(&n.y.to_le_bytes());
        out.extend_from_slice(&n.z.to_le_bytes());
        out.extend_from_slice(&v[OBJECT_DIFFUSE_OFFSET..stride]);
    }
}

/// The bounding sphere of a baked buffer's positions: the centre of the axis
/// box and the farthest vertex from it. Only the object lighting's reach test reads it.
pub(super) fn vertex_sphere(vertices: &[u8]) -> (Vec3, f32) {
    let mut lo = Vec3::new(f32::MAX, f32::MAX, f32::MAX);
    let mut hi = Vec3::new(f32::MIN, f32::MIN, f32::MIN);
    let pts = vertices
        .as_chunks::<OBJECT_VERTEX_STRIDE>()
        .0
        .iter()
        .map(|v| {
            let f = |o: usize| f32::from_le_bytes([v[o], v[o + 1], v[o + 2], v[o + 3]]);
            Vec3::new(f(0), f(4), f(8))
        });
    let mut any = false;
    for p in pts.clone() {
        any = true;
        lo = Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
        hi = Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
    }
    if !any {
        return (Vec3::ZERO, 0.0);
    }
    let c = Vec3::new(
        (lo.x + hi.x) * 0.5,
        (lo.y + hi.y) * 0.5,
        (lo.z + hi.z) * 0.5,
    );
    let r = pts.map(|p| p.sub(c).mag2()).fold(0.0f32, f32::max).sqrt();
    (c, r)
}

/// What a batch actually submits this frame — the assembled subset when it is chunked, and the
/// whole baked buffer when it is not.
pub(super) fn drawn_vertices(b: &StaticBatch) -> &[u8] {
    if b.chunks.is_empty() {
        &b.vertices
    } else {
        &b.active
    }
}

/// How much of a cell's batch one cell's object draw submits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kept {
    /// Every part in it: the drawn buffer as it is.
    Whole,
    /// None of its parts.
    Nothing,
    /// Some of them, gathered into the caller's buffer.
    Some,
}

/// The runs of a cell's batch whose parts `keep` admits, in buffer order. A batch that names no
/// parts (a landblock's) is kept whole.
pub(super) fn kept_vertices(
    b: &StaticBatch,
    keep: &dyn Fn(u32) -> bool,
    out: &mut Vec<u8>,
) -> Kept {
    if b.part_runs.is_empty() {
        return Kept::Whole;
    }
    let kept = b.part_runs.iter().filter(|r| keep(r.part)).count();
    if kept == b.part_runs.len() {
        return Kept::Whole;
    }
    if kept == 0 {
        return Kept::Nothing;
    }
    let all = drawn_vertices(b);
    out.clear();
    for r in b.part_runs.iter().filter(|r| keep(r.part)) {
        out.extend_from_slice(&all[r.start as usize..r.end as usize]);
    }
    Kept::Some
}

/// Draw one **animated** part: bind the part's material, then
/// submit its meshes at its own `draw_pos`.
///
/// The part's material is bound, its surfaces installed, the object matrix set from its
/// graphics-object scale, and then mesh drawing draws the selected level's graphics object.
///
/// The material binding: with a material present it
/// sets the diffuse colour source to the material and stores `has_alpha` in
/// the material alpha mode, which surface setup reads. Both effects are here — the constant
/// colour through `draw_params.w`, the state through [`PartMesh::key_material_alpha`].
///
/// `honour` is [`SceneConfig::material_translucency`]; `counts` is
/// `(parts submitted, parts drawn through a material alpha)`. `submit` is whether the subsets
/// drawn in place go to the device: a walk that only decides queues and counts them all the same.
#[allow(clippy::too_many_arguments)] // one parameter per input the call takes
pub(super) fn draw_part(
    gpu: &mut Gpu,
    per_frame: &PerFrameConstants,
    s: &PartSubmission<'_>,
    honour: bool,
    defer: Option<u32>,
    pass: &mut PartPass,
    lights: Option<&[D3dLight]>,
    // The live `Render.MultiPassAlpha` preference, and whether to submit.
    (multi_pass_alpha, submit): (bool, bool),
) -> Result<(), RenderError> {
    use dereth_world_render::objects::alpha::{AlphaEntry, AlphaList};
    use dereth_world_render::objects::draw::classify_subset_passes;

    let (part, draw_pos, meshes) = (s.part, &s.draw_pos, s.meshes);
    pass.counts.parts += 1;
    if honour && material_texture_factor(part.material).is_some() {
        pass.counts.material += 1;
    }
    // The alpha-list append's first-of-kind flag, which is **per list per mesh**
    // and not per mesh: mesh drawing carries two flags (one for the clip list,
    // one for the blend list) and clears only the one whose branch fired.
    let (mut first_clip, mut first_blend) = (true, true);
    for (n, m) in meshes.iter().enumerate() {
        if let Some(index) = defer {
            // The alpha-delay mask is `0x0E`, so every non-opaque subset is deferred.
            // `Render.MultiPassAlpha`, read live by the polygon renderer,
            // reaches this call.
            //
            // [`dereth_world_render::objects::draw::classify_subset_passes`] answers passes,
            // not just a list, because the list
            // alone is not the answer: mesh drawing's multipass arm **falls through** to
            // the object-matrix calculation and the subset draw, so a clip-mapped subset
            // is deferred *and* drawn in place — two device passes — while the delay-mask arm
            // jumps to the loop tail and is one. At the shipped mask both arms
            // choose `AlphaList::Clip`, so wiring the preference to the list alone would change
            // nothing at all.
            let passes = classify_subset_passes(
                m.subset_mask,
                dereth_terrain::consts::S_ALPHA_DELAY_MASK,
                multi_pass_alpha,
            );
            if let Some(list) = passes.list {
                let first = match list {
                    AlphaList::Clip => std::mem::replace(&mut first_clip, false),
                    AlphaList::Blend => std::mem::replace(&mut first_blend, false),
                };
                // LINT-OK: a subset index within one part's mesh; the widest shipped graphics object
                // has a two-digit surface count. Not a float conversion.
                #[allow(clippy::cast_possible_truncation)]
                let surface_num = n as u32;
                // LINT-OK: a vertex count of one subset of one part. Not a float conversion.
                #[allow(clippy::cast_possible_truncation)]
                let verts = (m.vertices.len() / OBJECT_VERTEX_STRIDE) as u32;
                // The probe travels with the queue and is appended to the trace at
                // flush time, so the trace is in device submission order.
                pass.queued.push(QueuedSubset {
                    submission: index,
                    subset: n,
                    probe: PartSubsetDraw {
                        object: s.object,
                        placed: s.placed,
                        part: s.index,
                        subset: n,
                        cypt: s.cypt,
                        surface: m.surface,
                        mask: m.subset_mask,
                        list: Some(list),
                        first_of_kind: first,
                        outdoors: s.outdoors,
                        before_depth_clear: s.before_depth_clear,
                        // The flush sets it from the entry's own multipass flag.
                        force_alpha: false,
                    },
                });
                // LINT-OK: an index into this frame's own queue, capped at
                // `2 * ALPHA_LIST_CAP` by `AlphaLists` itself. Not a float conversion.
                #[allow(clippy::cast_possible_truncation)]
                let handle = (pass.queued.len() - 1) as u32;
                pass.lists.push(
                    list,
                    AlphaEntry {
                        // The handle indexes `PartPass::queued`, not an uploaded mesh:
                        // `dereth_client` has no mesh handles at all, because every part is
                        // drawn from a dynamic vertex buffer.
                        mesh: dereth_primitives::MeshHandle(handle),
                        surface_num,
                        // The alpha-list append records the *surface*, and the texture is
                        // rebound from it at flush time; this build reads the texture back off
                        // the `PartMesh` the entry names instead of copying the slot here.
                        texture: None,
                        first_of_kind: first,
                        world_matrix: *draw_pos,
                        // When multi-pass alpha is enabled and mask bit 3 is set, the subset is
                        // added to the alpha list with both multi-pass and clipping enabled: the first arm of
                        // `classify_subset`, and the only one that sets the flag.
                        multipass: passes.multipass,
                        range: 0..verts,
                    },
                );
                // Falls through; jumps past. Only the
                // multipass arm draws as well, and that second pass is the whole preference.
                if !passes.immediate {
                    continue;
                }
            }
        }
        // Apply the material and render the mesh subset -- the opaque subsets, and every
        // subset at all when `part_alpha_lists` is clear.
        pass.trace.push(PartSubsetDraw {
            object: s.object,
            placed: s.placed,
            part: s.index,
            subset: n,
            cypt: s.cypt,
            surface: m.surface,
            mask: m.subset_mask,
            list: None,
            first_of_kind: false,
            outdoors: s.outdoors,
            before_depth_clear: s.before_depth_clear,
            force_alpha: false,
        });
        pass.counts.immediate += 1;
        if submit {
            submit_part_mesh(gpu, per_frame, part, draw_pos, m, honour, lights, false)?;
        }
    }
    Ok(())
}

/// Shared submission for outdoor opaque/blended, indoor ordinary statics, and alpha flush.
/// The geometry accessor remains independent: picking/statistics and LOD retain every face.
/// Building mesh drawing skips nontextured subsets before either drawing or alpha enqueue.
pub(super) fn submit_static_batch(
    gpu: &mut Gpu,
    per_frame: &PerFrameConstants,
    world: &PerDrawConstants,
    batch: &StaticBatch,
    lights: Option<&[D3dLight]>,
    // Building drawing installs the building-detail surface
    // (with DESTCOLOR / INVSRCALPHA) around the two
    // part-draw calls of a building's shell and clears it afterward.
    // Every other static draw runs with no current detail surface -- part-cell drawing clears
    // it on entry -- so `None` is the rule and the shell is the exception.
    detail: Option<(TextureSlot, f32)>,
) -> Result<(), RenderError> {
    submit_static_batch_with(gpu, per_frame, world, batch, lights, detail, false)
}

/// [`submit_static_batch`] with surface setup's force-alpha argument, which only the
/// alpha-list flush of a "Multiple Pass Alpha" entry sets.
pub(super) fn submit_static_batch_with(
    gpu: &mut Gpu,
    per_frame: &PerFrameConstants,
    world: &PerDrawConstants,
    batch: &StaticBatch,
    lights: Option<&[D3dLight]>,
    detail: Option<(TextureSlot, f32)>,
    force_alpha: bool,
) -> Result<(), RenderError> {
    submit_static_vertices(
        gpu,
        per_frame,
        world,
        batch,
        drawn_vertices(batch),
        lights,
        detail,
        force_alpha,
    )
}

/// [`submit_static_batch_with`] drawing `vertices` with the batch's state: the whole drawn
/// buffer, or the runs of the parts a cell draws this time ([`kept_vertices`]).
#[allow(clippy::too_many_arguments)] // one parameter per input the call takes
pub(super) fn submit_static_vertices(
    gpu: &mut Gpu,
    per_frame: &PerFrameConstants,
    world: &PerDrawConstants,
    batch: &StaticBatch,
    vertices: &[u8],
    lights: Option<&[D3dLight]>,
    detail: Option<(TextureSlot, f32)>,
    force_alpha: bool,
) -> Result<(), RenderError> {
    if !static_subset_visible(batch) {
        return Ok(());
    }
    if vertices.is_empty() {
        return Ok(());
    }
    if let Some(slot) = batch.texture {
        gpu.bind_texture(slot, batch.sampler);
    }
    // A baked static has no material clone: the current material is cleared,
    // Diffuse and Ambient from the (white) vertex, Emissive = the surface's luminosity.
    let mut world = *world;
    if let Some(l) = lights {
        let scale = super::ac2_content::room_light::object_light_scale(l);
        bind_lights(&mut world, l, batch.luminosity, false, scale);
    }
    // Only a building's shell takes the building detail; another static takes only the detail a
    // converted world names for its surface.
    let (detail, key_detail) = super::ac2_content::detail::static_detail(
        gpu,
        batch.building_pass,
        detail,
        batch.own_detail,
        &batch.key_detail,
        &batch.key_own_detail,
    );
    if let Some((slot, tiling)) = detail {
        gpu.bind_stage1_texture(slot);
        // The lit color's scale ([`bind_lights`]) stays.
        world.detail_params = [tiling, 1.0, world.detail_params[2], 0.0];
    }
    gpu.draw_dynamic(
        // A building drawn with a detail surface installed is never queued for a second pass
        // ([`static_multipass_member`]), so the two never meet; an object's own detail is left
        // off the second pass it is queued for.
        if force_alpha {
            &batch.key_force_alpha
        } else if detail.is_some() {
            key_detail
        } else {
            &batch.key
        },
        &DrawConstants {
            alpha_ref: batch.alpha_ref,
            ..DrawConstants::default()
        },
        per_frame,
        &world,
        vertices,
    )?;
    Ok(())
}

pub(super) fn static_subset_visible(batch: &StaticBatch) -> bool {
    // Same authenticated default =1 as draw_env_cell; no invented UI preference.
    // Cell statics are ordinary objects, not environment-cell geometry, hence is_env_cell=false.
    dereth_world_render::objects::draw::should_draw_mesh_subset(
        batch.surface_type,
        true,
        false,
        batch.building_pass,
    )
}

/// Whether a static batch's own draw waits for an alpha flush: it blends without an alpha
/// test, so it writes no depth and is ordered by nothing but when it is drawn.
///
/// That holds for a `Translucent | ClipMap` surface with "Multiple Pass Alpha" on as well.
/// The client draws that subset's first pass in place, at its rank among its cell's parts,
/// and the creatures, doors and body standing in the same cells are parts drawn in the same
/// walk. This build draws those after the walk, so the first pass waits for them too:
/// drawn in the walk, it would be painted over by every object behind it.
pub(super) fn static_alpha_list_member(batch: &StaticBatch) -> bool {
    static_subset_visible(batch) && is_alpha_list_member(&batch.key)
}

/// Which list a blended static batch's own draw joins: the clip list for a clip-mapped subset
/// (`Translucent | ClipMap`), the alpha list for the rest. It is the alpha-delay mask's choice,
/// and the client makes it whether "Multiple Pass Alpha" is on or off: the option adds a second
/// pass, also on the clip list, and moves nothing to the other list.
pub(super) fn static_own_list(
    batch: &StaticBatch,
) -> dereth_world_render::objects::alpha::AlphaList {
    use dereth_world_render::objects::alpha::AlphaList;
    use dereth_world_render::objects::draw::{classify_subset_passes, subset_mask};
    classify_subset_passes(
        subset_mask(batch.surface_type),
        dereth_terrain::consts::S_ALPHA_DELAY_MASK,
        false,
    )
    .list
    .unwrap_or(AlphaList::Blend)
}

/// The other of the two lists a non-opaque subset can be appended to: the alpha-**tested**
/// cut-outs (catalogue rows 7-9), which keep their depth write.
///
/// `alpha_blend && alpha_test` and [`is_alpha_list_member`]'s `alpha_blend && !alpha_test`
/// partition the `BlockDraw::blended` bucket, which is keyed on `alpha_blend` alone.
pub(super) fn static_clip_list_member(batch: &StaticBatch) -> bool {
    static_subset_visible(batch) && batch.key.alpha_blend && batch.key.alpha_test
}

/// Whether "Multiple Pass Alpha", when on, queues this clip-mapped batch for a second pass
/// at the alpha flush as well as drawing it in place. (A blended member's first pass waits for
/// the flush too; see [`static_alpha_list_member`].)
///
/// Two things decide it besides the option: the mesh draw consults the alpha lists at all
/// (not while a detail surface is installed, which for a static is a building's shell drawn
/// with the building detail texture), and the subset's mask is the clip-mapped one, 8. An
/// `Alpha | ClipMap` surface is alpha-tested too but is mask 2, so it has one pass. A
/// `Translucent | ClipMap` surface is mask 8 and so takes both passes, although surface setup
/// draws its first one blended rather than alpha-tested.
pub(super) fn static_multipass_member(batch: &StaticBatch, detail_installed: bool) -> bool {
    use dereth_terrain::consts::S_ALPHA_DELAY_MASK;
    use dereth_world_render::objects::draw::{
        classify_subset_passes, mesh_draw_defers, subset_mask,
    };
    static_subset_visible(batch)
        && batch.key.alpha_blend
        && mesh_draw_defers(
            false,
            S_ALPHA_DELAY_MASK,
            batch.building_pass && detail_installed,
        )
        && classify_subset_passes(subset_mask(batch.surface_type), S_ALPHA_DELAY_MASK, true)
            .multipass
}

/// Which of a subset's precomputed pipeline states one draw of it uses.
///
/// Surface setup takes the force-alpha argument and the current material's alpha flag as
/// two inputs. With force alpha set the material flag cannot change the answer: the surface
/// already blends without an alpha test, which is the one case the material override leaves
/// alone. So force alpha wins, then the material, then the plain state.
pub(crate) fn part_subset_key(
    m: &PartMesh,
    material_alpha: bool,
    force_alpha: bool,
) -> &PipelineKey {
    if force_alpha {
        &m.key_force_alpha
    } else if material_alpha {
        &m.key_material_alpha
    } else {
        &m.key
    }
}

/// One subset of one part on the device, rendered with the
/// object matrix and the current material already chosen.
///
/// Separate from [`draw_part`] so that a subset drawn *in place* and the same
/// subset drawn later out of the alpha list go down through one function. Two copies would
/// be two chances to disagree about `key_material_alpha`, and the whole point of
/// deferring is that the picture is otherwise unchanged.
#[allow(clippy::too_many_arguments)] // one parameter per input the call takes
pub(super) fn submit_part_mesh(
    gpu: &mut Gpu,
    per_frame: &PerFrameConstants,
    part: &dereth_animation::parts::PhysicsPart,
    draw_pos: &Frame,
    m: &PartMesh,
    honour: bool,
    lights: Option<&[D3dLight]>,
    // Surface setup's force-alpha argument: set only when the alpha-list flush draws an entry
    // "Multiple Pass Alpha" queued.
    force_alpha: bool,
) -> Result<(), RenderError> {
    // Part submission uses `draw_pos.frame`, not
    // `pos.frame` -- the two differ exactly when draw-frame calculation billboarded the
    // part, which for `first-login-walk-jump` is 188 of 3,234 selected part-levels. Submitting
    // `pos` would leave every creature's foliage and flame billboards not facing the camera.
    // `refresh_part_levels` is what fills it; with `SceneConfig::part_billboards` clear it is
    // `part.pos`.
    let mut world = world_constants_scaled(draw_pos, part.gfxobj_scale);
    let factor = if honour {
        material_texture_factor(part.material)
    } else {
        None
    };
    if factor.is_some() {
        // Diffuse colour taken from the material: the constant replaces the vertex colour.
        world.draw_params[3] = 1.0;
    }
    // The same material binding's other two channels — the clone's
    // `Emissive` (luminosity) and `Diffuse` — which must reach the shader too.
    if honour {
        world.material_lighting = material_lighting(part.material);
    }
    // The fixed-function lights this part is drawn with, and the Emissive
    // the subset draw resolves: the surface's own luminosity when positive,
    // otherwise the clone's (the simple luminosity setter), otherwise the default material's zero.
    if let Some(l) = lights {
        let clone = if honour {
            material_lighting(part.material)[0]
        } else {
            0.0
        };
        let emissive = if m.luminosity > 0.0 {
            m.luminosity
        } else {
            clone
        };
        let scale = super::ac2_content::room_light::object_light_scale(l);
        bind_lights(&mut world, l, emissive, false, scale);
    }
    if let Some(slot) = m.texture {
        gpu.bind_texture(slot, m.sampler);
    }
    gpu.draw_dynamic(
        part_subset_key(m, factor.is_some(), force_alpha),
        &DrawConstants {
            alpha_ref: m.alpha_ref,
            texture_factor: factor.unwrap_or(0),
            ..DrawConstants::default()
        },
        per_frame,
        &world,
        &m.vertices,
    )
}

/// Material translucency setting and its alpha-state check,
/// as one answer.
///
/// ```text
/// applying translucency t: Ambient.a = Diffuse.a = Specular.a = Emissive.a = 1 - t
/// alpha-state check:        has_alpha = !(all four >= 1.0)
/// ```
///
/// So `has_alpha` is set exactly when `t > 0`, and `1 - t` is the alpha the whole part is drawn
/// at. `None` means the part has no cloned material — its material pointer is null, so the
/// renderer selects the vertex diffuse colour, i.e. the
/// vertex colour the bake wrote is used and nothing here applies.
///
/// The returned word is the `D3DRS_TEXTUREFACTOR` the shader substitutes for the vertex colour
/// when `PerDraw::draw_params.w` is 1 (`legacy.hlsl`'s `lerp(i.color, g_textureFactor, w)`),
/// which is this renderer's material-diffuse source. The RGB is the material's
/// own default `Diffuse` of (1, 1, 1); the simple-diffuse channel has no driver in this build
/// and is not applied here.
///
/// **This overrides rather than multiplies the per-vertex alpha**, because the switch
/// is a *source* selection: with a material bound the vertex colour is not consulted at all.
#[must_use]
pub(crate) fn material_texture_factor(m: Option<MaterialOverride>) -> Option<u32> {
    let m = m?;
    // The alpha-state check sees all four alphas at `1 - t`, so the flag is off at exactly t == 0.
    if m.translucency == dereth_animation::parts::DEFAULT_TRANSLUCENCY {
        return None;
    }
    // The client hands D3D the float `1 - t` and the fixed-function pipeline quantises it to
    // the 8-bit diffuse alpha. This renderer quantises here instead, through the same
    // float-to-int truncation surface setup uses for `curr_alpha` and the particle path already
    // uses for `start_trans`, so the two runtime-material channels agree byte for byte.
    let alpha = dereth_primitives::num::to_i32((1.0 - m.translucency) * 255.0).clamp(0, 255);
    #[allow(clippy::cast_sign_loss)]
    // LINT-OK: clamped to 0..=255 on the line above. Not a float conversion.
    Some(((alpha as u32) << 24) | 0x00FF_FFFF)
}

/// The bound material's `Emissive.rgb` and `Diffuse.rgb`, as
/// [`PerDrawConstants::material_lighting`] wants them: `[luminosity, diffuse, 1, 0]` for a
/// part with a material clone, all-zero (no material, the vertex colour untouched) otherwise.
///
/// The part's lighting setter writes the clone's emissive RGB from luminosity and its diffuse
/// RGB from the diffuse scalar, then current-material setup hands the clone to D3D as the lit
/// material. Unlike [`material_texture_factor`]
/// this is not gated on the translucency: a clone with default translucency and a lit
/// `SetLighting(0.99, 1.0)` is exactly what the selection blink makes.
#[must_use]
pub(crate) fn material_lighting(m: Option<MaterialOverride>) -> [f32; 4] {
    match m {
        Some(m) => [m.luminosity, m.diffuse, 1.0, 0.0],
        None => [0.0; 4],
    }
}

/// Overwrite the alpha byte of every vertex's diffuse word in an already-built buffer.
///
/// [`ObjectBaker`] appends a group's vertices long before that group's surface has been
/// resolved — resolution needs the `Gpu`, and the baker does not hold one — so the alpha is
/// stamped in [`ObjectBaker::finish`] instead of at append time. The value comes from the one
/// [`resolve_surface`] returned; nothing here recomputes surface setup.
/// # Panics
/// If `vertices` is not a whole number of 36-byte vertices — a partial trailing vertex would
/// otherwise be skipped silently, and a buffer built at the wrong stride would be stamped in
/// the wrong places with no complaint at all.
pub(crate) fn stamp_vertex_alpha(vertices: &mut [u8], alpha: u8) {
    let stride = OBJECT_VERTEX_STRIDE;
    assert_eq!(
        vertices.len() % stride,
        0,
        "{} bytes is not a whole number of {stride}-byte vertices",
        vertices.len()
    );
    let mut at = VERTEX_ALPHA_BYTE;
    while at < vertices.len() {
        vertices[at] = alpha;
        at += stride;
    }
}

/// One object's surface groups turned into drawable [`PartMesh`]es.
///
/// Shared by the body, the server's objects, the sky and the interior cells: each walks a
/// a graphics object's (or cell structure's) groups, resolves the group's surface through
/// the render path and emits the same 24-byte `XyzDiffuseTex1` vertices.
///
/// `place` is the frame folded into the vertices. `None` leaves them in **object space**, which
/// is what a part re-placed every frame by animation wants; a cell mesh, which
/// never moves inside its block, passes its own frame and is baked flat.
///
/// `overrides` is the part's clone, i.e. the `ObjDesc` half.
/// A chain to make ahead of the builds that need it: its key, the picture's one level and the
/// scale it is halved to.
type ChainJob = (
    crate::mip_worker::ChainKey,
    dereth_primitives::TextureData,
    dereth_render::texture::ImageScale,
);

pub(crate) fn build_meshes(
    store: &RetailDatStore,
    cache: &mut BakeCache,
    textures: &TextureStore<'_>,
    gpu: &mut Gpu,
    groups: &[dereth_client_runtime::models::SurfaceGroup],
    overrides: Option<&dereth_animation::parts::SurfaceOverrides>,
    place: Option<&Frame>,
) -> Result<Vec<PartMesh>, RenderError> {
    build_meshes_with(
        store,
        cache,
        textures,
        gpu,
        groups,
        overrides,
        place,
        crate::mip_worker::Chains::Inline,
    )
}

/// [`build_meshes`], with compressed textures' mip chains from `chains`. Asked of the worker, a
/// group whose chain is still being built comes back untextured and counted in
/// [`BakeCache::pending_surfaces`]; the caller discards the meshes and builds them again later.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_meshes_with(
    store: &RetailDatStore,
    cache: &mut BakeCache,
    textures: &TextureStore<'_>,
    gpu: &mut Gpu,
    groups: &[dereth_client_runtime::models::SurfaceGroup],
    overrides: Option<&dereth_animation::parts::SurfaceOverrides>,
    place: Option<&Frame>,
    mut chains: crate::mip_worker::Chains<'_>,
) -> Result<Vec<PartMesh>, RenderError> {
    let mut out = Vec::with_capacity(groups.len());
    for g in groups {
        let Some((r, alpha)) = resolve_group(
            (store, cache, textures, gpu),
            (g.surface, g.two_sided, g.tiled),
            overrides,
            chains.reborrow(),
        )?
        else {
            continue;
        };
        out.push(part_mesh(&r, g.surface, group_vertices(g, place, alpha)));
    }
    Ok(out)
}

/// A surface group's vertices written ahead of its surface ([`Self::of`]), on any thread: the
/// vertices [`build_meshes_with`] writes, all but their alpha, which the surface gives when the
/// group is finished ([`build_ready_meshes`]).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReadyGroup {
    surface: Option<DataId>,
    two_sided: bool,
    tiled: bool,
    /// The vertices, at full alpha.
    pub(crate) vertices: Vec<u8>,
}

impl ReadyGroup {
    /// `g`'s vertices, placed by `place` as [`build_meshes_with`] places them.
    pub(crate) fn of(
        g: &dereth_client_runtime::models::SurfaceGroup,
        place: Option<&Frame>,
    ) -> Self {
        Self {
            surface: g.surface,
            two_sided: g.two_sided,
            tiled: g.tiled,
            vertices: group_vertices(g, place, 0xFF),
        }
    }
}

/// [`build_meshes_with`] for groups whose vertices were written ahead ([`ReadyGroup`]), with no
/// overrides: each group's surface resolved, and its vertices given the surface's alpha. The
/// meshes are those [`build_meshes_with`] makes from the same groups.
pub(crate) fn build_ready_meshes(
    store: &RetailDatStore,
    cache: &mut BakeCache,
    textures: &TextureStore<'_>,
    gpu: &mut Gpu,
    groups: Vec<ReadyGroup>,
    mut defer: Option<&mut crate::mip_worker::MipWorker>,
) -> Result<Vec<PartMesh>, RenderError> {
    let mut out = Vec::with_capacity(groups.len());
    for g in groups {
        let Some((r, alpha)) = resolve_group(
            (store, cache, textures, gpu),
            (g.surface, g.two_sided, g.tiled),
            None,
            defer.as_deref_mut().into(),
        )?
        else {
            continue;
        };
        let mut vertices = g.vertices;
        set_vertex_alpha(&mut vertices, alpha);
        out.push(part_mesh(&r, g.surface, vertices));
    }
    Ok(out)
}

/// A group's surface (`surface`, two-sided, tiled) resolved as mesh building resolves it, and the
/// alpha its vertices take; `None` while the worker is still building the surface's mip chain.
fn resolve_group(
    (store, cache, textures, gpu): (&RetailDatStore, &mut BakeCache, &TextureStore<'_>, &mut Gpu),
    (surface, two_sided, tiled): (Option<DataId>, bool, bool),
    overrides: Option<&dereth_animation::parts::SurfaceOverrides>,
    chains: crate::mip_worker::Chains<'_>,
) -> Result<Option<(ResolvedSurface, u8)>, RenderError> {
    let appearance = cache.appearance_for(store, textures, surface, overrides);
    let key = GroupKey {
        surface,
        two_sided,
        tiled,
        appearance,
    };
    let honour = cache.surface_translucency;
    let Some(r) = cache.resolve_with(store, textures, gpu, key, chains)? else {
        return Ok(None);
    };
    // Surface setup's `curr_alpha` is per **surface group**, which is exactly
    // what `resolve` is keyed by, so the whole group's vertices take one word.
    Ok(Some((r, if honour { r.vertex_alpha } else { 0xFF })))
}

/// Give every vertex of `vertices` alpha `alpha`.
fn set_vertex_alpha(vertices: &mut [u8], alpha: u8) {
    if alpha == 0xFF {
        return;
    }
    for v in vertices.as_chunks_mut::<OBJECT_VERTEX_STRIDE>().0 {
        v[VERTEX_ALPHA_BYTE] = alpha;
    }
}

/// Group `g`'s vertices at alpha `alpha`, placed by `place`.
fn group_vertices(
    g: &dereth_client_runtime::models::SurfaceGroup,
    place: Option<&Frame>,
    alpha: u8,
) -> Vec<u8> {
    let diffuse = vertex_diffuse(alpha);
    let mut vertices = Vec::with_capacity(g.vertices.len() * OBJECT_VERTEX_STRIDE);
    let rot = place.map(|f| dereth_terrain::math::l2g(f.rotation));
    for (i, (pt, u, v)) in g.vertices.iter().enumerate() {
        let w = match place {
            Some(f) => dereth_terrain::math::localtoglobal(f, *pt),
            None => *pt,
        };
        vertices.extend_from_slice(&w.x.to_le_bytes());
        vertices.extend_from_slice(&w.y.to_le_bytes());
        vertices.extend_from_slice(&w.z.to_le_bytes());
        // The normal (`D3DFVF_NORMAL`) the vertex copy
        // copies into the `0x152` vertex; rotated with the folded frame exactly as the
        // position is placed by it, so a cell baked flat keeps its normals in the same
        // space as its positions. Missing normals (a `SurfaceGroup` built by a test
        // without them) fall to zero, which the lighting reads as "faces nothing".
        let n = g.normals.get(i).copied().unwrap_or(Vec3::ZERO);
        let n = match rot {
            Some(m) => dereth_terrain::math::localtoglobalvec(m, n),
            None => n,
        };
        vertices.extend_from_slice(&n.x.to_le_bytes());
        vertices.extend_from_slice(&n.y.to_le_bytes());
        vertices.extend_from_slice(&n.z.to_le_bytes());
        // White, at surface setup's vertex alpha. The RGB stays `0xFFFFFF` exactly as the
        // client writes it (the vertex copy's `alpha << 0x18 | 0xffffff`): with
        // the diffuse colour source set to the vertex, this white *is* the material the
        // fixed-function lighting multiplies the lights into, and an
        // env-cell mesh has the static-light burn overwrite it with
        // the burned static light each frame the pool changes. The **alpha** is the
        // surface's current alpha, not a literal.
        vertices.extend_from_slice(&diffuse.to_le_bytes());
        vertices.extend_from_slice(&u.to_le_bytes());
        vertices.extend_from_slice(&v.to_le_bytes());
    }
    vertices
}

/// The mesh of a group of `surface`, resolved to `r`, of `vertices`.
fn part_mesh(r: &ResolvedSurface, surface: Option<DataId>, vertices: Vec<u8>) -> PartMesh {
    PartMesh {
        key: r.key,
        surface_type: r.surface_type,
        key_material_alpha: r.key_material_alpha,
        key_force_alpha: r.key_force_alpha,
        key_detail: r.key_detail,
        own_detail: r.own_detail,
        key_own_detail: r.key_own_detail,
        alpha_ref: r.alpha_ref,
        texture: r.texture,
        sampler: r.sampler,
        subset_mask: r.subset_mask,
        surface,
        luminosity: r.luminosity,
        vertices,
    }
}

#[cfg(test)]
mod ready_group_tests {
    //! Behaviour: none (two ways the client builds the same cell meshes, not a retail claim)
    use super::*;
    use dereth_assets::ac2_content::room_light::{RoomCell, RoomLight, RoomLights};

    /// A cell's surface group whose vertices are written ahead, off the frame, and lit there by the
    /// world's room light, is the group built and lit on the frame, byte for byte, at the alpha
    /// its surface gives: full, half, or none, and in a room the record names or one it does not.
    #[test]
    fn a_group_written_ahead_and_lit_is_the_group_built_and_lit_on_the_frame() {
        use dereth_assets::SwVertex;
        let room: Vec<SwVertex> = [
            (Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
            (Vec3::new(4.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
            (Vec3::new(4.0, 3.0, 0.0), Vec3::new(1.0, 0.0, 0.0)),
        ]
        .into_iter()
        .zip(0..)
        .map(|((position, normal), id)| SwVertex {
            id,
            position,
            normal,
            uvs: vec![(0.0, 0.0)],
        })
        .collect();
        // Two triangles of the room's own vertices, and one corner it does not hold.
        let corners = [0, 1, 2, 2, 1, 0];
        let mut g = dereth_client_runtime::models::SurfaceGroup {
            surface: Some(DataId(0x0800_0001)),
            two_sided: false,
            tiled: true,
            vertices: corners
                .iter()
                .map(|&i: &usize| (room[i].position, 0.25, 0.75))
                .collect(),
            normals: corners.iter().map(|&i: &usize| room[i].normal).collect(),
        };
        g.vertices.push((Vec3::new(9.0, 9.0, 9.0), 1.0, 0.0));
        g.normals.push(Vec3::new(0.0, 1.0, 0.0));
        let frame = Frame::new(
            Vec3::new(10.0, 20.0, 1.0),
            dereth_primitives::Quat::new(
                std::f32::consts::FRAC_1_SQRT_2,
                0.0,
                0.0,
                std::f32::consts::FRAC_1_SQRT_2,
            ),
        );
        let record = RoomLight::decode(&RoomLight::encode(&[RoomCell {
            cell: 0xFEF1_0101,
            colors: vec![[10, 20, 30], [40, 50, 60], [70, 80, 90]],
        }]))
        .map(RoomLights::whole)
        .expect("the record reads");
        let light = |vertices: &mut Vec<u8>, cell: u32| {
            super::super::ac2_content::room_light::light_room(
                std::iter::once(vertices),
                Some(&record),
                cell,
                &room,
                &frame,
            )
        };
        for cell in [0xFEF1_0101, 0xFEF1_0102] {
            for alpha in [0xFF, 0x80, 0x00] {
                let mut on_frame = group_vertices(&g, Some(&frame), alpha);
                let lit = light(&mut on_frame, cell);
                let mut ready = ReadyGroup::of(&g, Some(&frame));
                assert_eq!(light(&mut ready.vertices, cell), lit);
                set_vertex_alpha(&mut ready.vertices, alpha);
                assert_eq!(
                    (ready.surface, ready.two_sided, ready.tiled),
                    (g.surface, g.two_sided, g.tiled)
                );
                assert_eq!(
                    ready.vertices, on_frame,
                    "room {cell:#010X} at alpha {alpha:#04X}"
                );
                let first = &on_frame[OBJECT_DIFFUSE_OFFSET..][..4];
                if lit {
                    assert_eq!(first, [30, 20, 10, alpha], "lit by its own color");
                } else {
                    assert_eq!(first, [0xFF, 0xFF, 0xFF, alpha], "left white for the burn");
                }
            }
        }
    }
}
