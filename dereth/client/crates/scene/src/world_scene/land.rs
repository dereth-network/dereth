//! Landblock construction and terrain submission.

use super::*;

/// One block's mesh, before its vertex lighting, from its record `lb` alone: the land surface of
/// `ground` with the height table `table`, at `spec`'s detail. A terrain type `drawn` has no
/// picture for takes its neighbours' for the surfaces alone, and the water stays the cells' own;
/// the record so filled comes back with the mesh, when it was. A pure function of its inputs, so
/// a block's mesh is the same made on the frame or off it.
pub(super) fn landblock_mesh(
    lb: &CellLandblock,
    drawn: u32,
    ground: &dereth_assets::Region,
    table: &[f32; dereth_terrain::consts::LAND_HEIGHT_TABLE_LEN],
    spec: SlotSpec,
) -> (LandblockMesh, Option<CellLandblock>) {
    let filled = dereth_terrain::land::fill::fill_undrawn_terrain(lb, drawn);
    let surface_lb = filled.as_ref().unwrap_or(lb);
    let mut mesh = generate_landblock_with_table(
        surface_lb,
        ground,
        table,
        spec.block_x,
        spec.block_y,
        spec.lod_div,
        spec.dir,
    );
    if filled.is_some() {
        (mesh.cell_water, mesh.water_type) = dereth_terrain::land::water::calc_water_on(
            lb.grid_terrain(),
            usize::from(mesh.vertex_steps),
            usize::from(mesh.side_cell_count),
        );
    }
    (mesh, filled)
}

impl LandContext {
    /// One block's vertex lighting and merged land surfaces, for `mesh` made by
    /// [`landblock_mesh`] from `surface_lb`, the record as the ground's land surface draws it:
    /// the second half of generating a block, the mesh being the first.
    ///
    /// The merge cache is shared across the whole window, so a block entering the window
    /// usually uploads only the handful of textures its own terrain pairs need.
    pub(super) fn surfaces(
        &mut self,
        store: &RetailDatStore,
        gpu: &mut Gpu,
        surface_lb: &CellLandblock,
        mut mesh: LandblockMesh,
    ) -> Result<GeneratedBlock, WorldError> {
        // `generate` recomputes the vertex lighting after every geometry rebuild.
        bake_lighting(&mut mesh, &self.lighting);

        let merge_keys: Vec<MergeKey> = mesh.cell_keys.iter().map(|&(k, _)| k).collect();
        // While the remaster draws the world, its ground takes no pictures here: the block
        // keeps its merge keys, and takes its pictures once the scene draws it again.
        if self.bake.held.is_some() {
            return Ok((mesh, Vec::new(), Vec::new(), merge_keys, Vec::new()));
        }
        if let Some(ps) = self.pal_shift.clone() {
            let cell_texture = self.pal_shift_composites(store, gpu, &ps, surface_lb, &mesh)?;
            return Ok((
                mesh,
                cell_texture,
                merge_keys.iter().map(|&k| SurfaceKey::from(k)).collect(),
                merge_keys,
                Vec::new(),
            ));
        }
        // Each square draws its own part of its cell's ground pictures.
        let surface_keys = mesh.surface_keys();
        let (cell_texture, cell_keys) = if self.composites_wanted {
            (
                self.composites(store, gpu, &surface_keys)?,
                surface_keys.clone(),
            )
        } else {
            (Vec::new(), Vec::new())
        };
        let cell_splat = if self.splat_wanted {
            self.splat_layers(store, gpu, &surface_keys)?
        } else {
            Vec::new()
        };
        Ok((mesh, cell_texture, cell_keys, merge_keys, cell_splat))
    }

    /// Each of `keys`' composite, taking one reference per cell on the shared cache.
    ///
    /// One reference per cell, and the key kept so the block can give that
    /// same reference back. Teardown visits every one of `side_cell_count²` cells,
    /// returning the link acquired at terrain selection: cache hits increment the
    /// reference count, while a newly created surface starts with one reference.
    pub(super) fn composites(
        &mut self,
        store: &RetailDatStore,
        gpu: &mut Gpu,
        keys: &[SurfaceKey],
    ) -> Result<Vec<Option<TextureSlot>>, WorldError> {
        let ground_store = self.ground_store.clone();
        let store = ground_store.as_ref().unwrap_or(store);
        // One cached texture per distinct merge key.
        let sources = DatTerrainTextures {
            textures: TextureStore::with_environment_texture_detail(
                store,
                self.bake.environment_texture_detail,
            ),
            memo: RefCell::new(&mut self.sources),
        };
        let mut cell_texture = Vec::with_capacity(keys.len());
        let mut error: Option<RenderError> = None;
        for key in keys {
            let h = if self.gpu_merge && gpu.terrain_merge_supported() {
                let resident = &mut self.gpu_merge_sources;
                let gpu_merge = &mut self.gpu_merge;
                let gpu = &mut *gpu;
                let sources = &sources;
                self.merge
                    .get_or_build_with(&self.tex_merge, *key, &mut |plan| {
                        match merge_on_device(gpu, resident, sources, plan) {
                            Ok(slot) => TextureHandle(slot.0),
                            Err(e) => {
                                // The two paths are bit-identical, so falling back loses nothing;
                                // it is for the rest of the session, so the line prints once.
                                tracing::warn!(
                                    "composing the landscape on the CPU from here on: {e}"
                                );
                                *gpu_merge = false;
                                let img =
                                    dereth_terrain::land::merge::execute_merge_plan(plan, sources);
                                let mut backend = TextureUploader {
                                    gpu: &mut *gpu,
                                    error: None,
                                };
                                dereth_primitives::RenderBackend::upload_texture(
                                    &mut backend,
                                    &dereth_primitives::TextureData {
                                        width: img.width,
                                        height: img.height,
                                        format: dereth_primitives::TextureFormat::Bgra8,
                                        levels: vec![img.into_bytes()],
                                    },
                                )
                            }
                        }
                    })
            } else {
                let mut backend = TextureUploader {
                    gpu: &mut *gpu,
                    error: None,
                };
                let h = self
                    .merge
                    .get_or_build(&self.tex_merge, *key, &mut backend, &sources);
                if let Some(e) = backend.error.take() {
                    error.get_or_insert(e);
                }
                h
            };
            cell_texture.push((h.0 != NO_TEXTURE).then_some(TextureSlot(h.0)));
        }
        if let Some(e) = error {
            return Err(WorldError::Render(e.to_string()));
        }
        Ok(cell_texture)
    }

    /// Each cell's palette-shift surface, composed on the CPU once per key and shared through
    /// the same surface cache (one reference per cell). The texture and rotation are chosen
    /// per cell at its global position, so the first cell to need a key decides its picture,
    /// as the surface cache's first request does.
    pub(super) fn pal_shift_composites(
        &mut self,
        store: &RetailDatStore,
        gpu: &mut Gpu,
        ps: &dereth_assets::region::PalShift,
        lb: &CellLandblock,
        mesh: &dereth_terrain::land::mesh::LandblockMesh,
    ) -> Result<Vec<Option<TextureSlot>>, WorldError> {
        use dereth_terrain::land::palshift;
        use {
            dereth_terrain::land::merge::cell_rotation_keys, dereth_terrain::land::merge::cell_x,
            dereth_terrain::land::merge::cell_y,
        };
        let ground_store = self.ground_store.clone();
        let store = ground_store.as_ref().unwrap_or(store);
        let lookup = dereth_assets::texture_lookup::TextureLookup::new(store, 0);
        let side = mesh.squares_per_side();
        let mut out = Vec::with_capacity(side * side);
        let mut error: Option<String> = None;
        for i in 0..side {
            for j in 0..side {
                let (keys, _) = cell_rotation_keys(
                    lb,
                    self.ground.as_deref().unwrap_or(&self.region),
                    side,
                    i,
                    j,
                );
                let choice = palshift::select(ps, &keys, cell_x(lb, i), cell_y(lb, j));
                let Some(texture) = ps.textures.get(choice.texture) else {
                    out.push(None);
                    continue;
                };
                let h = self.merge.get_or_build_keyed(choice.key, &mut || {
                    let image = lookup.resolve(texture.tex_gid).ok().and_then(|(_, rs, b)| {
                        let indices = rs.payload(&b)?.to_vec();
                        let base = rs
                            .default_palette_id
                            .and_then(|p| lookup.palette(p).ok())
                            .map(|p| p.colors_argb)
                            .unwrap_or_default();
                        let subs = palshift::sub_palettes(ps, &choice);
                        let palette = palshift::compose_palette(&base, &subs, &|id| {
                            lookup.palette(id).ok().map(|p| p.colors_argb)
                        });
                        Some((rs.width, rs.height, palshift::expand(&indices, &palette)))
                    });
                    let Some((width, height, pixels)) = image else {
                        error.get_or_insert(format!(
                            "the palette-shift texture {} does not resolve",
                            texture.tex_gid
                        ));
                        return (TextureHandle(NO_TEXTURE), 0);
                    };
                    let mut backend = TextureUploader {
                        gpu: &mut *gpu,
                        error: None,
                    };
                    let h = dereth_primitives::RenderBackend::upload_texture(
                        &mut backend,
                        &dereth_primitives::TextureData {
                            width,
                            height,
                            format: dereth_primitives::TextureFormat::Bgra8,
                            levels: vec![pixels],
                        },
                    );
                    if let Some(e) = backend.error.take() {
                        error.get_or_insert(e.to_string());
                    }
                    (h, width)
                });
                out.push((h.0 != NO_TEXTURE).then_some(TextureSlot(h.0)));
            }
        }
        if let Some(e) = error {
            return Err(WorldError::Render(e));
        }
        Ok(out)
    }

    /// Each of `keys`' splat layers, made once per merge key and shared.
    pub(super) fn splat_layers(
        &mut self,
        store: &RetailDatStore,
        gpu: &mut Gpu,
        keys: &[SurfaceKey],
    ) -> Result<Vec<Option<Arc<TerrainSplat>>>, WorldError> {
        let ground_store = self.ground_store.clone();
        let store = ground_store.as_ref().unwrap_or(store);
        let Self {
            sources,
            splat_sources,
            splats,
            tex_merge,
            merge,
            bake,
            pictures_decoded,
            ..
        } = self;
        let src = DatTerrainTextures {
            textures: TextureStore::with_environment_texture_detail(
                store,
                bake.environment_texture_detail,
            ),
            memo: RefCell::new(sources),
        };
        let decoded_before = src.memo.borrow().len();
        let mut cells = Vec::with_capacity(keys.len());
        for key in keys {
            let splat = match splats.get(key) {
                Some(s) => Arc::clone(s),
                None => {
                    let plan = dereth_terrain::land::merge::merge_plan_at(
                        tex_merge,
                        key.key,
                        merge.shift,
                        key.place,
                    );
                    // The texels a composite at this detail level would hold for a cell,
                    // before the distance reduction the splat draw leaves to the mips.
                    let size = dereth_terrain::land::merge::merged_texture_size(
                        tex_merge.base_tex_size,
                        merge.shift,
                        1,
                    );
                    let s = Arc::new(splat_of(gpu, splat_sources, &src, &plan, size)?);
                    splats.insert(*key, Arc::clone(&s));
                    s
                }
            };
            cells.push(Some(splat));
        }
        // Each picture decoded here went into the memo.
        let decoded = src.memo.borrow().len() - decoded_before;
        pictures_decoded.0 += u64::try_from(decoded).unwrap_or(u64::MAX);
        Ok(cells)
    }

    /// Dynamic scenery, buildings and static objects for one block, baked into
    /// **block-local** vertices.
    ///
    /// Block-local coordinates use the block id and an identity frame, letting the window scroll
    /// without touching a vertex. The bake is [`place_objects`], [`gather_objects`] and
    /// [`Self::finish_objects`], here one after the other on the frame.
    #[allow(clippy::too_many_arguments)]
    // LINT-OK: the block's identity is four of them (`lb`, `mesh`, `bx`, `by`) and they are
    // three different views of the same block that the callee needs separately;
    // `cell_statics` is the eighth and `part_degrades` the ninth.
    pub(super) fn bake(
        &mut self,
        store: &RetailDatStore,
        gpu: &mut Gpu,
        lb: &CellLandblock,
        mesh: &LandblockMesh,
        bx: i32,
        by: i32,
        cell_statics: bool,
        part_degrades: bool,
        degrade_levels: bool,
        static_billboards: bool,
        lod_object_guard: bool,
        // How far a piece of scenery baked at block-local (x, y, z) is drawn above it: the
        // drawn ground's offset, while the presentation draws one. The collision records are
        // taken before it is applied.
        scenery_shift: Option<&dyn Fn(f32, f32, f32) -> f32>,
    ) -> Result<BakedObjects, WorldError> {
        let knobs = ObjectKnobs {
            part_degrades,
            degrade_levels,
            static_billboards,
            lod_object_guard,
        };
        let placed = {
            let takes = |id: DataId, building: bool| {
                self.objects.as_ref().is_some_and(|l| l.takes(id, building))
            };
            place_objects(
                store,
                &self.region,
                (lb, mesh, bx, by),
                knobs,
                &takes,
                scenery_shift,
            )
        };
        let look = self.objects.as_mut().map(|l| (&*l.files, &mut l.cache));
        let mut gathered = gather_objects(store, &mut self.bake, look, &placed, knobs);
        // Counted in this cache as they were gathered.
        gathered.parts_not_drawn = 0;
        // A teleport's own block takes its cells and their meshes as the rooms thread made them.
        let (cells, rooms) = match self.arrival_rooms.take() {
            Some((block, _, cells, rooms)) if block == (bx, by) => (Some(cells), Some(rooms)),
            _ => (None, None),
        };
        let prepared = PreparedObjects {
            placed,
            gathered,
            objects_visual: self.objects.is_some(),
            textures: Vec::new(),
            cells,
            rooms,
        };
        self.finish_objects(store, gpu, (lb, bx, by), prepared, cell_statics, knobs)
    }

    /// The device's half of a block's bake, [`Self::bake`]'s last: every surface of
    /// `prepared`'s triangles resolved to its picture and its pipeline state, the interior
    /// cells, and the buildings' openings.
    pub(super) fn finish_objects(
        &mut self,
        store: &RetailDatStore,
        gpu: &mut Gpu,
        (lb, bx, by): (&CellLandblock, i32, i32),
        prepared: PreparedObjects,
        cell_statics: bool,
        knobs: ObjectKnobs,
    ) -> Result<BakedObjects, WorldError> {
        let PreparedObjects {
            placed,
            gathered,
            objects_visual,
            textures,
            cells,
            rooms,
        } = prepared;
        self.bake.forget_provisional();
        if let Some(look) = self.objects.as_mut() {
            look.cache.forget_provisional();
        }
        // The pictures decoded off the frame, for the surfaces resolved below, and their mip
        // chains for the mip worker.
        self.bake.prefetched.clear();
        for (picture, t) in textures {
            if let Some((key, chain)) = &t.chain {
                self.mip_worker.offer(*key, Arc::clone(chain));
            }
            self.bake.prefetched.insert(picture, t);
        }
        let PlacedObjects {
            lbi,
            full_detail,
            scenery,
            land_statics,
            mut cell_restrictions,
            mut emitters,
            ..
        } = placed;
        let GatheredObjects {
            sides,
            shell_placements,
            parts_not_drawn,
        } = gathered;
        // Gathered off the frame, they were counted in the bake thread's own cache.
        self.bake.parts_not_drawn += parts_not_drawn;
        let pending_before = self.bake.pending_surfaces;
        let look_pending_before = self
            .objects
            .as_ref()
            .map_or(0, |l| l.cache.pending_surfaces);
        let provisional_before = self.bake.provisional_surfaces;
        let look_provisional_before = self
            .objects
            .as_ref()
            .map_or(0, |l| l.cache.provisional_surfaces);
        let ObjectKnobs {
            part_degrades,
            degrade_levels,
            static_billboards,
            ..
        } = knobs;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        // LINT-OK: `read_landblock` already bounded both to 0..=0xFE. Not a float conversion.
        let block = ((bx as u16) << 8) | (by as u16);
        let (buildings, statics) = lbi
            .as_ref()
            .filter(|_| full_detail)
            .map_or((0, 0), |info| (info.buildings.len(), info.objects.len()));
        let mut baked: BakedGroups = (Vec::new(), Vec::new(), Vec::new());
        #[cfg(feature = "remaster")]
        let mut remaster = Vec::new();
        for (from_look, assembly) in sides {
            let (draw_store, draw_cache): (&RetailDatStore, &mut BakeCache) =
                match (from_look, self.objects.as_mut()) {
                    (true, Some(look)) => (&*look.files, &mut look.cache),
                    _ => (store, &mut self.bake),
                };
            let mut baker = ObjectBaker::resume(
                draw_store,
                draw_cache,
                part_degrades,
                degrade_levels,
                static_billboards,
                assembly,
            );
            baker.from_look = from_look;
            baker.defer = if self.defer_mips {
                Some(&mut self.mip_worker)
            } else {
                None
            };
            // LINT-OK: a placement count bounded by the block's part count. Not a float.
            #[allow(clippy::cast_possible_truncation)]
            let offset = baked.2.len() as u32;
            #[cfg(feature = "remaster")]
            {
                let mut placed = baker.placed_objects();
                for part in placed.iter_mut().flat_map(|p| p.parts.iter_mut()) {
                    if let Some(i) = part.placement.as_mut() {
                        *i += offset;
                    }
                }
                remaster.append(&mut placed);
            }
            let (mut opaque, mut blended, degrade) = baker
                .finish(gpu)
                .map_err(|e| WorldError::Render(e.to_string()))?;
            for b in opaque.iter_mut().chain(blended.iter_mut()) {
                for c in &mut b.chunks {
                    if c.placement != NO_PLACEMENT {
                        c.placement += offset;
                    }
                }
            }
            baked.0.append(&mut opaque);
            baked.1.append(&mut blended);
            baked.2.extend(degrade);
        }
        let (opaque, blended, degrade) = baked;
        // A building's rooms keep the world's look with a shell that keeps it.
        let shell_list = lbi.as_ref().map_or(&[][..], |i| &i.buildings[..]);
        let shells: Vec<bool> = shell_list
            .iter()
            .map(|b| self.objects.as_ref().is_some_and(|l| l.takes(b.id, true)))
            .collect();
        // The interior cells' own baked objects are found on the same pass that
        // builds their meshes, and their scripted ones join this block's `emitters` — a
        // dungeon brazier's flame comes exactly as a lamp post's
        // does outdoors.
        let keep = self
            .rooms_held
            .as_ref()
            .and_then(|l| l.rooms_to_hold(dereth_primitives::LandblockId(block)));
        let (env_cells, cell_statics, cell_lights) = self.bake_env_cells(
            store,
            gpu,
            (block, lb, cells, rooms),
            (shell_list, &shells),
            keep.as_ref(),
            cell_statics,
            part_degrades,
            degrade_levels,
            static_billboards,
            &mut emitters,
            &mut cell_restrictions,
        )?;
        // The outdoor portal pass into a building's interior is
        // reached only through a sorted cell's building link,
        // and building initialization creates no building object
        // on a coarse block, so there is nothing there to open. Gated with the shell.
        let building_views = lbi
            .as_ref()
            .filter(|_| full_detail)
            .map_or_else(Vec::new, |info| {
                // A shell the look draws opens through the look's own files and record.
                let look = self.objects.as_mut().map(|l| (&*l.files, &mut l.cache));
                bake_building_views(
                    (store, &mut self.bake),
                    look,
                    block,
                    info,
                    &shells,
                    &shell_placements,
                    part_degrades && degrade_levels,
                )
            });
        self.bake.prefetched.clear();
        self.bake.forget_provisional();
        if let Some(look) = self.objects.as_mut() {
            look.cache.forget_provisional();
        }
        let look_pending = self
            .objects
            .as_ref()
            .map_or(0, |l| l.cache.pending_surfaces);
        Ok(BakedObjects {
            textures_pending: self.bake.pending_surfaces != pending_before
                || look_pending != look_pending_before,
            textures_provisional: self.bake.provisional_surfaces != provisional_before
                || self
                    .objects
                    .as_ref()
                    .map_or(0, |l| l.cache.provisional_surfaces)
                    != look_provisional_before,
            objects_visual,
            opaque,
            blended,
            degrade,
            env_cells,
            building_views,
            scenery,
            buildings,
            statics,
            sim: BlockStatics {
                cell_statics,
                land_statics,
                cell_restrictions,
                statics_registered: false,
                restrictions_registered: false,
            },
            cell_lights,
            emitters,
            hosts: Vec::new(),
            hosts_spawned: 0,
            #[cfg(feature = "remaster")]
            remaster,
        })
    }

    /// Build one block's interior cells for drawing, including each cell mesh.
    ///
    /// Each cell record's polygons are triangulated against the **cell's own**
    /// surface list and composed into block-local space by the cell's placement frame. Where a
    /// bake off the frame read the cells, it made their meshes ready as far as they are without
    /// the device too ([`ReadyRooms`]), and they are finished here; while the landscape streams,
    /// the cells are let go of on a thread of their own ([`bake_worker::Discards`]) once built.
    ///
    /// The second half of a cell is its static tables,
    /// pictures, stairs and fireplaces the cell bakes in. They are baked into per-cell batches
    /// rather than into the block's, because a cell's objects are drawn only when the portal
    /// traversal reaches that cell (cell drawing's second loop,
    /// the per-cell object draw) — dropping them into `BlockDraw::opaque` would draw
    /// a dungeon's whole furniture through every wall. The frames are **not** composed with
    /// the cell's own: see [`dereth_world_data::env_cells::CellStatic`].
    ///
    /// With another era's look ([`ObjectLook`]), a room the verdicts say is the same draws
    /// from that era's record of it unless it belongs to one of `shells`' buildings whose
    /// shell keeps the world's look (`shells`: the block's buildings and whether each shell
    /// takes the look).
    #[allow(clippy::too_many_arguments)]
    // LINT-OK: the eighth is `degrade_levels`, which joins `part_degrades`
    // and `want_statics` as a `SceneConfig` control the bake has to be told about; the ninth
    // the shells' verdicts, which the rooms follow.
    #[allow(clippy::type_complexity)] // a one-off tuple, named where it is read
    pub(super) fn bake_env_cells(
        &mut self,
        store: &RetailDatStore,
        gpu: &mut Gpu,
        (block, lb, read, rooms): (
            u16,
            &CellLandblock,
            Option<Vec<dereth_world_data::env_cells::DecodedCell>>,
            Option<ReadyRooms>,
        ),
        shells: (&[dereth_assets::world::BuildInfo], &[bool]),
        keep: Option<&std::collections::BTreeSet<u32>>,
        want_statics: bool,
        part_degrades: bool,
        degrade_levels: bool,
        static_billboards: bool,
        emitters: &mut Vec<EmitterPlacement>,
        restrictions: &mut Vec<(CellId, dereth_primitives::ObjectId)>,
    ) -> Result<
        (
            Vec<EnvCellDraw>,
            Vec<dereth_world_data::env_cells::CellStatic>,
            Vec<CellLightObj>,
        ),
        WorldError,
    > {
        // The cells as a bake off the frame read them, else read now.
        let mut decoded = read.unwrap_or_else(|| self.cells.load_block(store, block));
        // A block holds the rooms its rule keeps, not every room it has: its buildings' rooms and
        // the player's, as the game holds them.
        let keeps = |d: &dereth_world_data::env_cells::DecodedCell| {
            keep.is_none_or(|k| k.contains(&d.id.0))
        };
        let kept_at: Vec<bool> = decoded.iter().map(keeps).collect();
        // Each cell's mesh made ready off the frame, where it was made for these cells in the
        // light the rooms are lit by now.
        let knobs = ObjectKnobs {
            part_degrades,
            degrade_levels,
            static_billboards,
            lod_object_guard: false,
        };
        let mut ready = rooms
            .map(|r| r.for_cells(decoded.len(), self.bake.room_light.as_ref(), knobs))
            .unwrap_or_default();
        if kept_at.iter().any(|k| !k) {
            let mut at = kept_at.iter();
            decoded.retain(|_| at.next().copied().unwrap_or(false));
            if !ready.is_empty() {
                let mut at = kept_at.iter();
                ready.retain(|_| at.next().copied().unwrap_or(false));
            }
        }
        if decoded.is_empty() {
            return Ok((Vec::new(), Vec::new(), Vec::new()));
        }
        // The interior half of the house barrier and every cell's statics are the world
        // builder's (`interior_content`); this bake draws the cells and the statics.
        let (interior_restrictions, per_cell_statics) = interior_content(&decoded, want_statics);
        restrictions.extend(interior_restrictions);
        let textures = TextureStore::with_environment_texture_detail(
            store,
            self.bake.environment_texture_detail,
        );
        // The other era's rooms: its files, and the rooms held to the world's look by their
        // shells.
        let interiors = self.objects.as_ref().and_then(|l| l.interiors.clone());
        let look_files = self.objects.as_ref().map(|l| Arc::clone(&l.files));
        let look_textures = interiors.as_deref().map(|i| {
            TextureStore::with_environment_texture_detail(i, self.bake.environment_texture_detail)
        });
        let held: HashSet<u32> = if interiors.is_some() {
            let (buildings, takes) = shells;
            dereth_world_data::env_cells::building_cells(block, buildings, &decoded)
                .into_iter()
                .zip(takes)
                .filter(|(_, takes)| !**takes)
                .flat_map(|(cells, _)| cells.into_iter().map(|c| c.0))
                .collect()
        } else {
            HashSet::new()
        };
        // The cells each static is registered in, which are the cells that draw it: the
        // static cross-cell search, over this block's own land and interior cells.
        let land = dereth_world_data::land_source::land_collision(
            &self.region.land_defs.land_grid(),
            dereth_primitives::LandblockId(block),
            lb,
            &self.table,
        )
        .map(Arc::new);
        let source = dereth_world_data::env_cells::BlockCellSource::new(
            dereth_primitives::LandblockId(block),
            land,
            &self.table,
            (&decoded, shells.0),
            &mut self.cell_bsps,
        );
        let mut out = Vec::with_capacity(decoded.len());
        // The rooms this bake draws.
        let kept: HashSet<u32> = decoded.iter().map(|d| d.id.0).collect();
        let mut all_statics: Vec<dereth_world_data::env_cells::CellStatic> = Vec::new();
        let mut all_lights: Vec<CellLightObj> = Vec::new();
        // Per static id, decoded once per block -- a dungeon
        // stands the same wall torch forty times.
        let mut setup_lights: HashMap<DataId, Vec<LightInfo>> = HashMap::new();
        let mut setup_defaults: HashMap<DataId, crate::particles::StaticDefaults> = HashMap::new();
        for (i, (d, statics)) in decoded.iter().zip(per_cell_statics).enumerate() {
            // The vertices are emitted white here and `burn_static_lighting` writes
            // the static-light burn's colour over them once the pool is
            // known; `minimize_envcell_lighting` picks the dynamic lights at draw.
            //
            // The room is the other era's record of it when the verdicts allow: its
            // geometry, the same as the world's, triangulated against that era's own surface
            // list and drawn through that era's files and cache.
            let room = match (self.objects.as_mut(), interiors.as_deref()) {
                (Some(look), Some(files))
                    if look.identity.same_room(d.id.0) && !held.contains(&d.id.0) =>
                {
                    look.cells.load_cell(files, d.id)
                }
                _ => None,
            };
            let chains = if self.chains_kept {
                crate::mip_worker::Chains::Kept(&mut self.mip_worker)
            } else if self.defer_mips {
                crate::mip_worker::Chains::Deferred(&mut self.mip_worker)
            } else {
                crate::mip_worker::Chains::Inline
            };
            let mut ready_room = ready.get_mut(i).and_then(Option::take);
            let lit = ready_room.as_ref().map(|r| r.lit);
            // The room's own light and its statics, where they were made ready with its mesh.
            #[cfg(feature = "remaster")]
            let ready_own = ready_room.as_mut().map(|r| r.own.take());
            let mut ready_statics = ready_room
                .as_mut()
                .and_then(|r| r.statics.take())
                .filter(|r| r.defaults.len() == statics.len());
            let mut meshes = match (
                &room,
                self.objects.as_mut(),
                interiors.as_deref(),
                &look_textures,
            ) {
                (Some(r), Some(look), Some(files), Some(tex)) => {
                    let groups = dereth_client_runtime::models::triangulate_cell(
                        &r.structure,
                        &r.cell.surfaces,
                    );
                    build_meshes_with(
                        files,
                        &mut look.cache,
                        tex,
                        gpu,
                        &groups,
                        None,
                        Some(&d.cell.frame),
                        chains,
                    )
                }
                _ => match ready_room {
                    Some(r) => {
                        build_ready_meshes(store, &mut self.bake, &textures, gpu, r.groups, chains)
                    }
                    None => {
                        let groups = dereth_client_runtime::models::triangulate_cell(
                            &d.structure,
                            &d.cell.surfaces,
                        );
                        build_meshes_with(
                            store,
                            &mut self.bake,
                            &textures,
                            gpu,
                            &groups,
                            None,
                            Some(&d.cell.frame),
                            chains,
                        )
                    }
                },
            }
            .map_err(|e| WorldError::Render(e.to_string()))?;
            let from_look = room.is_some();
            let base = d.id.0 & 0xFFFF_0000;
            let portals = d
                .cell
                .portals
                .iter()
                .filter_map(|p| {
                    let poly = d.structure.polygons.get(p.polygon_id as usize)?;
                    let vertices: Vec<Vec3> = poly
                        .vertex_ids
                        .iter()
                        .filter_map(|&i| d.structure.vertex_array.vertices.get(i as usize))
                        .map(|v| v.position)
                        .collect();
                    // Plane construction is the physics crate's, and the traversal needs
                    // the same plane physics uses.
                    let plane = dereth_physics::geom::Polygon::new(vertices.clone()).plane;
                    Some(EnvPortal {
                        // Portal polarity is `portal_side = ((~flags) >> 1) & 1`.
                        portal_side: u8::from((!p.flags >> 1) & 1 != 0),
                        other_cell_id: if p.other_cell_id == 0xFFFF_FFFF {
                            dereth_world_render::cells::portal_view::OUTDOORS
                        } else {
                            base | (p.other_cell_id & 0xFFFF)
                        },
                        other_portal_id: i32::from(p.other_portal_id),
                        exact_match: p.flags & 1 != 0,
                        vertices,
                        plane_normal: plane.normal,
                        plane_d: plane.d,
                    })
                })
                .collect();
            // Interior static-object initialization's draw half. One
            // `ObjectBaker` per cell, so the cell owns its own batches; `add_object` is the
            // same call landscape-static placements go through, at the
            // placement's own block-local frame and `gfxobj_scale` 1 (an environment-cell static
            // carries no scale, exactly as a landblock-record static does not). With
            // `SceneConfig::cell_statics` off the cell has no statics at all: no triangles, no
            // emitters, no bodies, and none of the furniture's textures.
            // This cell's placements land at `all_statics[statics_base + i]`
            // — the `extend_from_slice` at the end of the cell's block is what puts them
            // there — and `all_statics` is returned as `BlockStatics::cell_statics`, which is
            // the slice `init_cell_statics` hands to `CellStaticObjects::init`. So
            // `statics_base + i` is the client's `i` in `static_objects[i]`.
            let statics_base = all_statics.len();
            // In a room drawn from the other era, each piece of furniture draws wholly from
            // the era the objects' verdicts give it, through that era's files and cache: the
            // world's pieces first, then the look's, whose degrading placements follow the
            // world's in the cell's list.
            let mut statics_opaque = Vec::new();
            let mut statics_blended = Vec::new();
            let mut cell_degrade = Vec::new();
            let mut cell_parts: Vec<CellStaticPart> = Vec::new();
            #[cfg(feature = "remaster")]
            let mut cell_placed = Vec::new();
            // Static-object initialization adds each static to its cell, which registers it in
            // every cell its geometry reaches. The cell itself comes first and is left out.
            let reaches: Vec<Vec<CellId>> = statics
                .iter()
                .map(|s| static_reaches(&mut self.static_geometry, store, &source, s))
                .collect();
            // What setup creation starts on each piece: a piece whose setup names a default
            // animation is a live object drawn posed every frame, so it is not baked.
            let defaults: Vec<crate::particles::StaticDefaults> = match ready_statics
                .as_mut()
                .map(|r| std::mem::take(&mut r.defaults))
            {
                Some(defaults) => defaults,
                None => statics
                    .iter()
                    .map(|s| {
                        *setup_defaults
                            .entry(s.id)
                            .or_insert_with(|| crate::particles::static_defaults(store, s.id))
                    })
                    .collect(),
            };
            let piece_from_look = |s: &dereth_world_data::env_cells::CellStatic| {
                from_look && self.objects.as_ref().is_some_and(|l| l.takes(s.id, false))
            };
            let looks: Vec<bool> = statics.iter().map(piece_from_look).collect();
            // The world's pieces placed off the frame, where none is the look's.
            let mut placed_ahead = ready_statics
                .and_then(|r| r.assembly)
                .filter(|_| looks.iter().all(|l| !l));
            for side_look in [false, true] {
                let mine: Vec<(usize, &dereth_world_data::env_cells::CellStatic)> = statics
                    .iter()
                    .enumerate()
                    .zip(&defaults)
                    .zip(&looks)
                    .filter(|((_, d), takes)| !d.animation && **takes == side_look)
                    .map(|((s, _), _)| s)
                    .collect();
                if mine.is_empty() {
                    continue;
                }
                let (draw_store, draw_cache): (&RetailDatStore, &mut BakeCache) =
                    match (side_look, self.objects.as_mut(), look_files.as_deref()) {
                        (true, Some(look), Some(files)) => (files, &mut look.cache),
                        _ => (store, &mut self.bake),
                    };
                let ahead = placed_ahead.take().filter(|_| !side_look);
                let placed = ahead.is_some();
                let mut baker = match ahead {
                    Some(assembly) => ObjectBaker::resume(
                        draw_store,
                        draw_cache,
                        part_degrades,
                        degrade_levels,
                        static_billboards,
                        assembly,
                    ),
                    None => ObjectBaker::new(
                        draw_store,
                        draw_cache,
                        part_degrades,
                        degrade_levels,
                        static_billboards,
                    ),
                };
                baker.from_look = side_look;
                baker.defer = if self.defer_mips || self.chains_kept {
                    Some(&mut self.mip_worker)
                } else {
                    None
                };
                baker.kept_chains = self.chains_kept;
                for (i, s) in mine.into_iter().filter(|_| !placed) {
                    // LINT-OK: an index into one cell's statics. Not a float.
                    #[allow(clippy::cast_possible_truncation)]
                    baker.add_cell_static(s.id, &s.frame, i as u32);
                }
                #[cfg(feature = "remaster")]
                {
                    // LINT-OK: a placement count bounded by the cell's part count. Not a float.
                    #[allow(clippy::cast_possible_truncation)]
                    let offset = cell_degrade.len() as u32;
                    let mut placed = baker.placed_objects();
                    for part in placed.iter_mut().flat_map(|p| p.parts.iter_mut()) {
                        if let Some(i) = part.placement.as_mut() {
                            *i += offset;
                        }
                    }
                    cell_placed.append(&mut placed);
                }
                let ((mut opaque, mut blended, degrade), mut parts) = baker
                    .finish_cell(gpu)
                    .map_err(|e| WorldError::Render(e.to_string()))?;
                // LINT-OK: a placement count bounded by the cell's part count. Not a float.
                #[allow(clippy::cast_possible_truncation)]
                let offset = cell_degrade.len() as u32;
                // LINT-OK: as above.
                #[allow(clippy::cast_possible_truncation)]
                let part_offset = cell_parts.len() as u32;
                for b in opaque.iter_mut().chain(blended.iter_mut()) {
                    for c in &mut b.chunks {
                        if c.placement != NO_PLACEMENT {
                            c.placement += offset;
                        }
                        if c.part != NO_PART {
                            c.part += part_offset;
                        }
                    }
                    for r in &mut b.part_runs {
                        r.part += part_offset;
                    }
                }
                for p in &mut parts {
                    if let Some(i) = p.placement.as_mut() {
                        *i += offset;
                    }
                }
                statics_opaque.append(&mut opaque);
                statics_blended.append(&mut blended);
                cell_degrade.extend(degrade);
                cell_parts.append(&mut parts);
            }
            for (i, s) in statics.iter().enumerate() {
                if defaults[i].hosted() {
                    emitters.push(EmitterPlacement {
                        cell: s.cell,
                        setup: s.id,
                        frame: s.frame,
                        slot: StaticSlot::Cell(statics_base + i),
                        body: None,
                        // An environment-cell static carries no scale.
                        scale: 1.0,
                        animated: defaults[i].animation,
                        from_look: looks[i],
                        // An animated static is drawn from the host, by every cell it is
                        // registered in.
                        shadows: if defaults[i].animation {
                            drawn_by(&reaches[i], |c| kept.contains(&c.0))
                        } else {
                            Vec::new()
                        },
                    });
                }
                // Light initialization for the static:
                // Object creation with `(id, 0, 0)` leaves the constructor's `LIGHTING_ON_PS` set and
                // object initialization sets `STATIC_PS`, so every entry becomes a
                // light object with `state |= 1` at the object's frame, registered with the cell.
                let lights = setup_lights
                    .entry(s.id)
                    .or_insert_with(|| read_setup_lights(store, s.id));
                for info in lights.iter() {
                    all_lights.push(CellLightObj {
                        cell: d.id,
                        info: *info,
                        frame: s.frame,
                        is_static: true,
                    });
                }
            }
            all_statics.extend_from_slice(&statics);
            // A converted world's room lit as its own lights bake it, in place of the burn: lit
            // already where its mesh was made ready off the frame.
            let own_light = !from_look
                && lit.unwrap_or_else(|| {
                    super::ac2_content::room_light::light_room(
                        meshes.iter_mut().map(|m| &mut m.vertices),
                        self.bake.room_light.as_deref(),
                        d.id.0,
                        &d.structure.vertex_array.vertices,
                        &d.cell.frame,
                    )
                });
            out.push(EnvCellDraw {
                id: d.id,
                frame: d.cell.frame,
                portals,
                meshes,
                from_look,
                statics: statics_opaque,
                statics_blended,
                degrade: cell_degrade,
                objects: Box::new(CellObjects {
                    parts: cell_parts,
                    reaches,
                    ..CellObjects::default()
                }),
                own_light,
                burned_count: None,
                #[cfg(feature = "remaster")]
                remaster: super::remaster_bridge::RoomRecord::new(
                    &d.cell,
                    cell_placed,
                    ready_own.unwrap_or_else(|| {
                        super::remaster_ac2_content::room_own_light(
                            self.bake.room_light.as_deref(),
                            d.id.0,
                            &d.structure.vertex_array.vertices,
                        )
                    }),
                ),
            });
        }
        hand_out_parts(&mut out);
        drop(source);
        self.discard(decoded);
        Ok((out, all_statics, all_lights))
    }

    /// Let go of `cells`, which the frame is done with: on the discards thread while the
    /// landscape streams, where freeing a dungeon's cells would otherwise take a share of the
    /// frame; here otherwise, or where that thread cannot be started.
    fn discard(&mut self, cells: Vec<dereth_world_data::env_cells::DecodedCell>) {
        if let Some(d) = self.discards() {
            d.discard(Box::new(cells));
        }
    }

    /// Have the body's land let go of what it is done with (the cells it decodes for a block, and
    /// cells made ready that it already had) on the discards thread too, while the landscape
    /// streams.
    pub(super) fn land_lets_go_off_frame(
        &mut self,
        land: &dereth_world_data::land_source::DatLandSource,
    ) {
        if land.lets_go_elsewhere() {
            return;
        }
        if let Some(d) = self.discards() {
            land.let_go_with(d.hook());
        }
    }

    /// The discards thread while the landscape streams, started when first wanted; `None` when
    /// it does not stream, or where the thread cannot be started.
    fn discards(&mut self) -> Option<&bake_worker::Discards> {
        if !self.defer_mips || self.discards_failed {
            return None;
        }
        if self.discards.is_none() {
            self.discards = bake_worker::Discards::start();
            self.discards_failed = self.discards.is_none();
        }
        self.discards.as_ref()
    }
}

/// A block's interior cells' meshes made ready off the frame ([`Self::of`]), as far as they are
/// without the device: each cell's polygons triangulated against its own surface list, the
/// vertices placed by its frame and written, and lit by the world's room light where it names the
/// room; and, where asked, the statics each cell bakes in placed and gathered by surface. The
/// frame finishes them ([`LandContext::bake_env_cells`]) into the meshes and batches it would have
/// made from the cells itself.
#[derive(Debug)]
pub(super) struct ReadyRooms {
    /// The room light they were lit by.
    light: Option<Arc<dereth_assets::ac2_content::room_light::RoomLights>>,
    /// The switches the statics were placed with; `None` where they were not placed.
    knobs: Option<ObjectKnobs>,
    /// Each cell's, in the order of the cells they were made from.
    rooms: Vec<ReadyRoom>,
}

/// One cell's mesh made ready: its groups, and whether the room light lit them; the room's own
/// light as the remaster takes it; and its statics placed.
#[derive(Debug)]
pub(super) struct ReadyRoom {
    groups: Vec<ReadyGroup>,
    lit: bool,
    #[cfg(feature = "remaster")]
    own: super::remaster_ac2_content::RoomOwnLight,
    statics: Option<ReadyStatics>,
}

/// A cell's statics placed off the frame: what setup creation starts on each, and the pieces
/// that are baked in placed and gathered by surface, where there are any.
struct ReadyStatics {
    defaults: Vec<crate::particles::StaticDefaults>,
    assembly: Option<BakerAssembly>,
}

impl std::fmt::Debug for ReadyStatics {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReadyStatics")
            .field("defaults", &self.defaults.len())
            .field("placed", &self.assembly.is_some())
            .finish()
    }
}

impl ReadyRooms {
    /// `cells`' meshes made ready, lit by `light`; and, with `statics`, their statics placed
    /// from those files through that cache with those switches, as the frame places them.
    pub(super) fn of(
        cells: &[dereth_world_data::env_cells::DecodedCell],
        light: Option<Arc<dereth_assets::ac2_content::room_light::RoomLights>>,
        mut statics: Option<(&RetailDatStore, &mut BakeCache, ObjectKnobs)>,
    ) -> Self {
        let knobs = statics.as_ref().map(|(_, _, k)| *k);
        let per_cell = statics.as_ref().map(|_| interior_content(cells, true).1);
        // Per static id, read once per block, as the frame reads them.
        let mut setup_defaults: HashMap<DataId, crate::particles::StaticDefaults> = HashMap::new();
        let rooms = cells
            .iter()
            .enumerate()
            .map(|(k, d)| {
                let groups =
                    dereth_client_runtime::models::triangulate_cell(&d.structure, &d.cell.surfaces);
                let mut groups: Vec<ReadyGroup> = groups
                    .iter()
                    .map(|g| ReadyGroup::of(g, Some(&d.cell.frame)))
                    .collect();
                let lit = super::ac2_content::room_light::light_room(
                    groups.iter_mut().map(|g| &mut g.vertices),
                    light.as_deref(),
                    d.id.0,
                    &d.structure.vertex_array.vertices,
                    &d.cell.frame,
                );
                let placed = match (statics.as_mut(), per_cell.as_ref()) {
                    (Some((store, cache, knobs)), Some(per_cell)) => Some(ReadyStatics::of(
                        store,
                        cache,
                        *knobs,
                        &per_cell[k],
                        &mut setup_defaults,
                    )),
                    _ => None,
                };
                ReadyRoom {
                    groups,
                    lit,
                    #[cfg(feature = "remaster")]
                    own: super::remaster_ac2_content::room_own_light(
                        light.as_deref(),
                        d.id.0,
                        &d.structure.vertex_array.vertices,
                    ),
                    statics: placed,
                }
            })
            .collect();
        Self {
            light,
            knobs,
            rooms,
        }
    }

    /// The rooms' meshes one by one, with the light and the switches they were made with.
    pub(super) fn into_rooms(
        self,
    ) -> (
        Option<Arc<dereth_assets::ac2_content::room_light::RoomLights>>,
        Option<ObjectKnobs>,
        Vec<ReadyRoom>,
    ) {
        (self.light, self.knobs, self.rooms)
    }

    /// [`Self::into_rooms`]'s parts put back together, the rooms in the order of the cells they
    /// will be taken with.
    pub(super) fn from_rooms(
        light: Option<Arc<dereth_assets::ac2_content::room_light::RoomLights>>,
        knobs: Option<ObjectKnobs>,
        rooms: Vec<ReadyRoom>,
    ) -> Self {
        Self {
            light,
            knobs,
            rooms,
        }
    }

    /// Each of `cells` cells' mesh, where these were made for that many cells in `light`, the
    /// room light the rooms are lit by now; none, and every mesh made on the frame, otherwise.
    /// Their statics only where they were placed with `knobs`, the switches the frame places
    /// them with now.
    fn for_cells(
        self,
        cells: usize,
        light: Option<&Arc<dereth_assets::ac2_content::room_light::RoomLights>>,
        knobs: ObjectKnobs,
    ) -> Vec<Option<ReadyRoom>> {
        let same_light = match (self.light.as_ref(), light) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        if !same_light || self.rooms.len() != cells {
            return Vec::new();
        }
        let same_knobs = self.knobs.is_some_and(|k| {
            (k.part_degrades, k.degrade_levels, k.static_billboards)
                == (
                    knobs.part_degrades,
                    knobs.degrade_levels,
                    knobs.static_billboards,
                )
        });
        self.rooms
            .into_iter()
            .map(|mut r| {
                if !same_knobs {
                    r.statics = None;
                }
                Some(r)
            })
            .collect()
    }
}

impl ReadyStatics {
    /// A cell's `statics` placed as [`LandContext::bake_env_cells`] places them, from `store`
    /// through `cache` with `knobs`: what setup creation starts on each (read through
    /// `setup_defaults`), and every piece not drawn posed every frame placed and gathered.
    fn of(
        store: &RetailDatStore,
        cache: &mut BakeCache,
        knobs: ObjectKnobs,
        statics: &[dereth_world_data::env_cells::CellStatic],
        setup_defaults: &mut HashMap<DataId, crate::particles::StaticDefaults>,
    ) -> Self {
        let defaults: Vec<crate::particles::StaticDefaults> = statics
            .iter()
            .map(|s| {
                *setup_defaults
                    .entry(s.id)
                    .or_insert_with(|| crate::particles::static_defaults(store, s.id))
            })
            .collect();
        let mine: Vec<(usize, &dereth_world_data::env_cells::CellStatic)> = statics
            .iter()
            .enumerate()
            .zip(&defaults)
            .filter(|(_, d)| !d.animation)
            .map(|(s, _)| s)
            .collect();
        let assembly = (!mine.is_empty()).then(|| {
            let mut baker = ObjectBaker::new(
                store,
                cache,
                knobs.part_degrades,
                knobs.degrade_levels,
                knobs.static_billboards,
            );
            for (i, s) in mine {
                // LINT-OK: an index into one cell's statics. Not a float.
                #[allow(clippy::cast_possible_truncation)]
                baker.add_cell_static(s.id, &s.frame, i as u32);
            }
            let mut assembly = baker.into_assembly();
            assembly.work_out_spheres();
            assembly
        });
        Self { defaults, assembly }
    }
}

/// One entry of a block's bake list: `(object, frame, scale, building shell, drawn from the look)`.
pub(super) type BakeItem = (DataId, Frame, f32, bool, bool);

/// The switches a block's objects are baked with, from [`SceneConfig`]: see each there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ObjectKnobs {
    pub(super) part_degrades: bool,
    pub(super) degrade_levels: bool,
    pub(super) static_billboards: bool,
    pub(super) lod_object_guard: bool,
}

/// What stands on one block, as the bake places it: the world builder's placements and
/// collision records, each placement's bake item, and the lamps among them. Read from the files
/// alone, on any thread.
pub(super) struct PlacedObjects {
    pub(super) lbi: Option<LandblockInfo>,
    pub(super) full_detail: bool,
    /// How many scenery objects the block grows.
    pub(super) scenery: usize,
    pub(super) land_statics: Vec<dereth_world_data::env_cells::CellStatic>,
    pub(super) cell_restrictions: Vec<(CellId, ObjectId)>,
    pub(super) items: Vec<BakeItem>,
    pub(super) emitters: Vec<EmitterPlacement>,
}

/// A block's placements' triangles gathered by surface, before any is resolved to a picture: the
/// world's own files' side first, then another era's look's (`true`); and each building's shell
/// placement, in the block's placement numbering.
pub(super) struct GatheredObjects {
    pub(super) sides: Vec<(bool, BakerAssembly)>,
    pub(super) shell_placements: Vec<Option<u32>>,
    /// Parts a level with no geometry left out, for the counter of the cache that finishes the
    /// bake: none when that cache gathered them itself.
    pub(super) parts_not_drawn: u32,
}

/// A block's objects as far as they are made without the device.
pub(super) struct PreparedObjects {
    pub(super) placed: PlacedObjects,
    pub(super) gathered: GatheredObjects,
    /// Whether another era's look was set when they were placed.
    pub(super) objects_visual: bool,
    /// The pictures of their surfaces, decoded off the frame.
    pub(super) textures: Vec<(PictureKey, Arc<PrefetchedTexture>)>,
    /// The block's indoor cells, read off the frame; `None` for a bake on the frame, which reads
    /// them itself.
    pub(super) cells: Option<Vec<dereth_world_data::env_cells::DecodedCell>>,
    /// Their meshes, made ready off the frame with them.
    pub(super) rooms: Option<ReadyRooms>,
}

/// What stands on block `(bx, by)` (record `lb`, `mesh` its full-detail mesh, the world's
/// `region`), as the bake places it: **what the block holds is the world builder's; the bake
/// draws it.** The scenery, the landblock-information statics resolved to their land cells, the
/// collision record of each and the house restrictions all come from `land_content`, which a
/// presentation with no device calls too. Objects of every kind need full detail there, not
/// scenery alone: static-object and building initialization carry the same guard, so a block on
/// an outer ring is bare terrain.
///
/// `takes` says which placements another era's look draws. `scenery_shift` says how far a piece
/// of scenery placed at block-local (x, y, z) is drawn above it: the drawn ground's offset, while
/// the presentation draws one. The collision records are taken before it is applied.
pub(super) fn place_objects(
    store: &RetailDatStore,
    region: &dereth_assets::Region,
    (lb, mesh, bx, by): (&CellLandblock, &LandblockMesh, i32, i32),
    knobs: ObjectKnobs,
    takes: &dyn Fn(DataId, bool) -> bool,
    scenery_shift: Option<&dyn Fn(f32, f32, f32) -> f32>,
) -> PlacedObjects {
    // The bake turns the same placements into batches in the same order -- scenery, then
    // building shells, then statics -- and pairs every placement whose setup names a
    // default script or a default animation with its collision record by index: static
    // initialization creates one physics body per placement, queues its default script on
    // that same body and plays its default animation on that body's parts
    // ([`land_placements`]).
    let LandContent {
        lbi,
        full_detail,
        mut placed,
        frills_from,
        object_slots,
        land_statics,
        cell_restrictions,
    } = land_content(store, region, lb, mesh, bx, by, knobs.lod_object_guard);
    if let Some(shift) = scenery_shift {
        for p in &mut placed {
            let o = p.frame.origin;
            p.frame.origin.z += shift(o.x, o.y, o.z);
        }
    }
    // The scenery, the building shells and the statics, each drawn wholly from one era:
    // the objects' look when it is another era's and stands for the object
    // ([`ObjectLook::takes`]), the world's otherwise. Their collision records above are
    // the world's either way.
    let (items, emitters) = land_placements(
        store,
        &placed,
        frills_from,
        lbi.as_ref().filter(|_| full_detail),
        &object_slots,
        takes,
    );
    PlacedObjects {
        lbi,
        full_detail,
        scenery: placed.len(),
        land_statics,
        cell_restrictions,
        items,
        emitters,
    }
}

/// `placed`'s placements' triangles gathered by surface: the world's side through `world_store`
/// and `world`'s decode memo, the look's through `look`'s, the look's degrading placements
/// numbered after the world's. Needs no device, so it runs on any thread with a memo of its own.
pub(super) fn gather_objects(
    world_store: &RetailDatStore,
    world: &mut BakeCache,
    mut look: Option<(&RetailDatStore, &mut BakeCache)>,
    placed: &PlacedObjects,
    knobs: ObjectKnobs,
) -> GatheredObjects {
    let items = &placed.items;
    let buildings = placed
        .lbi
        .as_ref()
        .filter(|_| placed.full_detail)
        .map_or(0, |info| info.buildings.len());
    // Each building's shell placement, in the block's placement numbering, for its
    // openings to follow. Building items are pushed in `info.buildings` order.
    let mut shell_placements: Vec<Option<u32>> = vec![None; buildings];
    let building_of: Vec<Option<usize>> = items
        .iter()
        .scan(0usize, |next, it| {
            Some(it.3.then(|| {
                *next += 1;
                *next - 1
            }))
        })
        .collect();
    let not_drawn_before = world.parts_not_drawn;
    let mut sides = Vec::new();
    // The world's side first, then the look's, each through its own files and cache; the
    // look's degrading placements follow the world's, so its batches' chunks are moved up
    // by the world's count.
    let mut placements = 0u32;
    for from_look in [false, true] {
        if !items.iter().any(|it| it.4 == from_look) {
            continue;
        }
        let (draw_store, draw_cache): (&RetailDatStore, &mut BakeCache) =
            match (from_look, look.as_mut()) {
                (true, Some((files, cache))) => (*files, &mut **cache),
                _ => (world_store, &mut *world),
            };
        let mut baker = ObjectBaker::new(
            draw_store,
            draw_cache,
            knobs.part_degrades,
            knobs.degrade_levels,
            knobs.static_billboards,
        );
        baker.from_look = from_look;
        let offset = placements;
        for (i, (id, frame, scale, building, _)) in
            items.iter().enumerate().filter(|(_, it)| it.4 == from_look)
        {
            let shell = baker.add_object_kind(*id, frame, *scale, *building);
            if let Some(slot) = building_of[i].and_then(|k| shell_placements.get_mut(k)) {
                *slot = shell.map(|p| p + offset);
            }
        }
        let assembly = baker.into_assembly();
        // LINT-OK: a placement count bounded by the block's part count. Not a float.
        #[allow(clippy::cast_possible_truncation)]
        {
            placements += assembly.placement_count() as u32;
        }
        sides.push((from_look, assembly));
    }
    GatheredObjects {
        sides,
        shell_placements,
        parts_not_drawn: world.parts_not_drawn - not_drawn_before,
    }
}

/// What a block's bake bakes, and what it makes live objects of, from its outdoor placements:
/// the scenery, then the building shells, then the landblock statics.
///
/// The bake list is `(object, frame, scale, building shell, drawn from the look)` in bake order.
/// A placement whose setup names a default script or a default animation also gets an
/// [`EmitterPlacement`], paired with its collision record by index. One that names a default
/// animation is left out of the bake list, because its parts are drawn posed every frame from its
/// live part array; everything else (the great majority) stays baked. `takes` is the objects'
/// look's verdict for an id (`true` for a building shell).
///
/// A static whose land-cell lookup answered nothing is destroyed during static-object
/// initialization and never reaches registration, so it has no record to pair with and no live
/// object; it stays in the bake list as it was. So does every frill (`placed[frills_from..]`): it
/// has no collision record and is drawn as built.
pub(super) fn land_placements(
    store: &RetailDatStore,
    placed: &[dereth_terrain::scenery::PlacedScenery],
    frills_from: usize,
    info: Option<&LandblockInfo>,
    object_slots: &[Option<(CellId, usize)>],
    takes: &dyn Fn(DataId, bool) -> bool,
) -> (Vec<BakeItem>, Vec<EmitterPlacement>) {
    let mut items: Vec<BakeItem> = Vec::new();
    let mut emitters: Vec<EmitterPlacement> = Vec::new();
    for (i, p) in placed.iter().enumerate() {
        let from_look = takes(p.gfxobj, false);
        if i >= frills_from {
            items.push((p.gfxobj, p.frame, p.scale, false, from_look));
            continue;
        }
        let defaults = crate::particles::static_defaults(store, p.gfxobj);
        if !defaults.animation {
            items.push((p.gfxobj, p.frame, p.scale, false, from_look));
        }
        if defaults.hosted() {
            // A scenery placement's collision record is `land_statics[i]`.
            emitters.push(EmitterPlacement {
                cell: p.cell,
                setup: p.gfxobj,
                frame: p.frame,
                slot: StaticSlot::Land(i),
                body: None,
                scale: p.scale,
                animated: defaults.animation,
                from_look,
                shadows: Vec::new(),
            });
        }
    }
    if let Some(info) = info {
        for b in &info.buildings {
            // Building drawing sets the building-part flag only for the shell.
            // The existing baker still resolves all parts; retail draws parts[0] here.
            items.push((b.id, b.frame, 1.0, true, takes(b.id, true)));
        }
        for (o, slot) in info.objects.iter().zip(object_slots) {
            let from_look = takes(o.id, false);
            let Some((cell, index)) = *slot else {
                items.push((o.id, o.frame, 1.0, false, from_look));
                continue;
            };
            let defaults = crate::particles::static_defaults(store, o.id);
            if !defaults.animation {
                items.push((o.id, o.frame, 1.0, false, from_look));
            }
            if defaults.hosted() {
                emitters.push(EmitterPlacement {
                    cell,
                    setup: o.id,
                    frame: o.frame,
                    slot: StaticSlot::Land(index),
                    body: None,
                    scale: 1.0,
                    animated: defaults.animation,
                    from_look,
                    shadows: Vec::new(),
                });
            }
        }
    }
    (items, emitters)
}

impl PaletteComposition {
    /// Build the palette. `None` when the base palette is missing; the count is how many ranges
    /// could not be applied, which is a data or layout error rather than bad input — hence
    /// [`SceneStats::palette_range_failures`], which the acceptance test asserts is zero.
    pub(super) fn build(&self, textures: &TextureStore<'_>) -> Option<(ExpandedPalette, u32)> {
        let mut p = textures.palette(self.base)?.make_modified();
        let mut failed = 0u32;
        for (i, &(sub, offset, length)) in self.ranges.iter().enumerate() {
            // Each entry in the range is copied from the same index of the sub-palette, so
            // the source is read at the **same absolute indices**, not from the sub-palette's
            // start. Offsets and lengths are in 8-entry units, so both are multiplied by 8.
            let src = if self.from_look.get(i).copied().unwrap_or(false) {
                textures.look_palette(sub)
            } else {
                textures.palette(sub)
            };
            let Some(src) = src else {
                failed += 1;
                continue;
            };
            let start = (offset as usize) * dereth_render::palette::PALETTE_REPLICATION;
            let Some(tail) = src.0.get(start..) else {
                failed += 1;
                continue;
            };
            #[allow(clippy::cast_possible_truncation)]
            // LINT-OK: both are wire bytes widened to u32 on the way in. Not a float
            // conversion.
            let ok = p.apply_subpalette(offset as u16, length as u16, tail);
            if !ok {
                failed += 1;
            }
        }
        Some((p, failed))
    }
}

/// A ground picture as a land square lays it: the picture `id`, or, for a square that is part of a
/// cell, its part of the picture tiled `tiling` times across the cell. Alpha maps and whole-cell
/// pictures are `id` alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct PlacedSource {
    pub(super) id: DataId,
    pub(super) tiling: u32,
    pub(super) place: dereth_terrain::land::merge::Place,
    /// For a road layer's alpha map on a square that is part of its cell: the road's corners and
    /// the map's turn, whose part the square lays already turned.
    pub(super) road: Option<(u32, dereth_terrain::land::mesh::Rotation)>,
}

impl PlacedSource {
    /// The picture itself.
    pub(super) const fn whole(id: DataId) -> Self {
        Self {
            id,
            tiling: 0,
            place: dereth_terrain::land::merge::Place::WHOLE,
            road: None,
        }
    }

    /// Picture `id` tiled `tiling` times across a cell, as the square at `place` lays it.
    fn of(id: DataId, tiling: u32, place: dereth_terrain::land::merge::Place) -> Self {
        if place.is_whole() {
            Self::whole(id)
        } else {
            Self {
                id,
                tiling,
                place,
                road: None,
            }
        }
    }

    /// The alpha map overlay `o` is laid through by the square at `place`, and the turn it is
    /// walked at.
    fn map_of(
        o: &dereth_terrain::land::merge::MergeOverlay,
        place: dereth_terrain::land::merge::Place,
    ) -> (Self, dereth_terrain::land::mesh::Rotation) {
        if o.places_its_map(place) {
            let map = Self {
                id: o.alpha,
                tiling: 0,
                place,
                road: Some((o.road, o.rotation)),
            };
            (map, dereth_terrain::land::mesh::Rotation::Rot0)
        } else {
            (Self::whole(o.alpha), o.rotation)
        }
    }

    /// Its pixels from `src`.
    fn image(self, src: &dyn TerrainTextureSource) -> Option<Arc<Bgra8>> {
        let img = src.image(self.id)?;
        let placed = match self.road {
            Some((code, rotation)) => {
                dereth_terrain::land::merge::placed_road_map(&img, rotation, code, self.place)
            }
            None => dereth_terrain::land::merge::placed_picture(&img, self.tiling, self.place),
        };
        Some(placed.map_or(img, Arc::new))
    }
}

/// Build `plan`'s composite with the device's compositor, making each source it names
/// resident on first use. A missing alpha map drops its overlay and a missing texture is the
/// debug colour, exactly as [`dereth_terrain::land::merge::execute_merge_plan`] does, so the
/// result is bit-identical to the CPU composite.
pub(super) fn merge_on_device(
    gpu: &mut Gpu,
    resident: &mut HashMap<PlacedSource, Option<MergeSource>>,
    src: &dyn TerrainTextureSource,
    plan: &MergePlan,
) -> Result<TextureSlot, RenderError> {
    use dereth_terrain::land::merge::placed_tiling;
    let mut get = |key: PlacedSource| -> Result<Option<MergeSource>, RenderError> {
        if let Some(r) = resident.get(&key) {
            return Ok(*r);
        }
        let r = match key.image(src) {
            Some(img) => {
                Some(gpu.upload_merge_source(img.width, img.height, img.pixels.as_flattened())?)
            }
            None => None,
        };
        resident.insert(key, r);
        Ok(r)
    };
    let base = match plan.base {
        Some(id) => get(PlacedSource::of(id, plan.base_tiling, plan.place))?,
        None => None,
    };
    let mut overlays = Vec::with_capacity(plan.overlays.len());
    for o in &plan.overlays {
        let (map, rotation) = PlacedSource::map_of(o, plan.place);
        let Some(alpha) = get(map)? else {
            continue;
        };
        let tex = match o.tex {
            Some(id) => get(PlacedSource::of(id, o.tiling, plan.place))?,
            None => None,
        };
        overlays.push(TerrainMergeOverlay {
            alpha,
            rotation: rotation as u32,
            tex,
            tiling: placed_tiling(o.tiling, plan.place),
        });
    }
    let job = TerrainMergeJob {
        size: plan.size,
        base,
        base_tiling: placed_tiling(plan.base_tiling, plan.place),
        overlays,
    };
    gpu.merge_terrain_texture(dereth_render::TextureKey::UNCACHED, &job)
}

/// `plan`'s layers as a splat draw's textures, uploading each source as an ordinary texture
/// on first use.
pub(super) fn splat_of(
    gpu: &mut Gpu,
    resident: &mut HashMap<PlacedSource, Option<TextureSlot>>,
    src: &dyn TerrainTextureSource,
    plan: &MergePlan,
    size: u32,
) -> Result<TerrainSplat, WorldError> {
    use dereth_terrain::land::merge::placed_tiling;
    // Each source is uploaded at the texels the composite at `size` carries of it
    // (`Render.LandscapeTextureDetail`), so the setting lowers the splat draw's detail as it
    // does the composites'. A change of the setting flushes these, as it does the composites.
    let mut get = |key: PlacedSource, tiling: u32| -> Result<Option<TextureSlot>, WorldError> {
        if let Some(r) = resident.get(&key) {
            return Ok(*r);
        }
        let r = match key.image(src) {
            Some(img) => {
                let shrunk = dereth_terrain::land::merge::source_at_scale(&img, size, tiling);
                let img = shrunk.as_ref().unwrap_or(&img);
                Some(
                    gpu.upload_imgtex_keyed(
                        dereth_render::TextureKey::UNCACHED,
                        &dereth_primitives::TextureData {
                            width: img.width,
                            height: img.height,
                            format: dereth_primitives::TextureFormat::Bgra8,
                            levels: vec![img.pixels.as_flattened().to_vec()],
                        },
                    )
                    .map_err(|e| WorldError::Render(e.to_string()))?,
                )
            }
            None => None,
        };
        resident.insert(key, r);
        Ok(r)
    };
    let base_tiling = placed_tiling(plan.base_tiling, plan.place);
    let base = match plan.base {
        Some(id) => get(
            PlacedSource::of(id, plan.base_tiling, plan.place),
            base_tiling,
        )?,
        None => None,
    };
    let mut overlays = Vec::with_capacity(plan.overlays.len());
    for o in &plan.overlays {
        let (map, rotation) = PlacedSource::map_of(o, plan.place);
        let Some(alpha) = get(map, 1)? else {
            continue;
        };
        let tiling = placed_tiling(o.tiling, plan.place);
        let tex = match o.tex {
            Some(id) => get(PlacedSource::of(id, o.tiling, plan.place), tiling)?,
            None => None,
        };
        overlays.push(TerrainSplatOverlay {
            alpha,
            rotation: rotation as u32,
            tex,
            tiling,
        });
    }
    Ok(TerrainSplat {
        base,
        base_tiling,
        overlays,
    })
}

impl TerrainTextureSource for DatTerrainTextures<'_> {
    fn image(&self, id: DataId) -> Option<Arc<Bgra8>> {
        let mut memo = self.memo.borrow_mut();
        memo.entry(id)
            .or_insert_with(|| self.textures.bgra8(id).ok().map(Arc::new))
            .clone()
    }
}
impl SceneDraw {
    /// The outdoor pass: draw sky pass 0, every resident
    /// block's terrain, buildings and statics, the alpha list, then draw sky pass 1.
    ///
    /// **This is its own function because it has two callers, and retail's has
    /// two callers.** Normal world rendering reaches it directly only on
    /// the **outdoors** branch (`(viewer.objcell_id & 0xFFFF) < 0x100`); the indoor branch
    /// draws the interior, whose cell-rendering first step is: if the outside view has any
    /// views, install it as the active portal list and draw the landscape.
    /// So an indoor viewer gets the outdoor world **only** through a portal chain that
    /// reached one, and a dungeon with no outdoor portal in view gets none of it — no
    /// terrain, no scenery and **no sky**. See [`Self::draw_inside`] and
    /// [`SceneConfig::outside_view_gate`].
    ///
    /// # Errors
    /// Any failure from the runtime.
    ///
    /// # Returns
    /// The exact building-interior cells this landscape pass reached.
    pub(super) fn draw_landscape(
        &self,
        ws: &WorldState,
        gpu: &mut Gpu,
        per_frame: &PerFrameConstants,
        sky_per_frame: &PerFrameConstants,
        outside: bool,
    ) -> Result<BTreeSet<u32>, RenderError> {
        // The landscape pass runs under the sunlight-only light set
        // in normal rendering: the sun is the
        // only light every outdoor batch is drawn with. It is set above the
        // pass-0 sky, because sky drawing is inside that same bracket — the sunlight switch
        // is issued before the outdoor draw, whose first call draws sky pass 0 —
        // and the sky's meshes are lit by it like everything else
        // (the subset draw turns fixed-function lighting on unconditionally).
        let sun_set = self
            .cfg
            .object_lighting
            .then(|| self.object_light_set(Vec3::ZERO, 0.0, true));
        let sky_lights: &[D3dLight] = sun_set.as_deref().unwrap_or(&[]);
        #[cfg(feature = "remaster")]
        if let Some(log) = self.frame_walk.borrow_mut().as_mut() {
            log.landscape = true;
        }

        // --- the sky, pass 0 -----------------------------------------------------------
        // opens with sky pass 0, before any block.
        if let Some(sky) = self.sky.as_ref().filter(|_| self.submits()) {
            sky.draw(
                gpu,
                dereth_world_render::sky::SkyPass::Before,
                sky_per_frame,
                ws.camera.position,
                outside,
                sky_lights,
            )?;
        }

        // --- the outdoor portal machinery's per-frame input ----------------------------
        // Built once for the whole frame rather than per building, because a
        // building's portals reach cells of any resident block. Building drawing is reached
        // through even when that landscape is seen from an interior's outside
        // portal (cell drawing). In the villa courtyard the camera can occupy the
        // front-gate env cell while looking across outdoors into the villa's other doorway;
        // rejecting the building pass merely because that camera is indoors loses the room
        // and its door. The caller already omits landscape drawing entirely for a sealed indoor view.
        let building_pass = self.cfg.building_portals
            && self.blocks.values().any(|b| !b.building_views.is_empty())
            && self.blocks.values().any(|b| !b.env_cells.is_empty());
        let interiors = building_pass.then(|| self.traversal_cells(ws));
        // The parts of interior cells' statics registered in land cells, by land cell: each
        // land cell's object draw draws its share. Their cells are looked up through the same
        // placement map building drawing uses.
        let mut land_statics: BTreeMap<u32, Vec<(u32, u32)>> = BTreeMap::new();
        for b in self
            .blocks
            .values()
            .filter(|_| self.cfg.cell_static_shadows)
        {
            for c in &b.env_cells {
                for &(land, k) in &c.objects.outdoors {
                    land_statics.entry(land).or_default().push((c.id.0, k));
                }
            }
        }
        let crossing =
            (!land_statics.is_empty() && interiors.is_none()).then(|| self.traversal_cells(ws));
        let land_placed = interiors
            .as_ref()
            .or(crossing.as_ref())
            .filter(|_| !land_statics.is_empty())
            .map(|(_, placed)| placed);
        // A land cell's object draw under an outdoor viewer has no portal list: the screen.
        let full_view = land_placed.map(|_| {
            let (vw, vh) = gpu.size();
            let eye = self.eye_transform(ws, &self.view_params(ws, vw, vh));
            dereth_world_render::cells::clip::ViewPoly::full_screen(eye.width, eye.height, &eye)
        });
        // Cell rendering opens by clearing its drawn-cell set, so a cell reached through two
        // buildings' openings is drawn once.
        let mut drawn_cells: std::collections::HashSet<u32> = std::collections::HashSet::new();
        // Set building translucency to 0.0, the first thing building drawing does.
        // See [`Self::flush_alpha_list`].
        let mut alpha_flushed: std::collections::HashSet<(i32, i32)> =
            std::collections::HashSet::new();
        let mut alpha_pending: Vec<(i32, i32)> = Vec::new();

        // --- the landscape -------------------------------------------------------------
        let mid = ws.streamer.window.mid_width();
        let mut vertices: Vec<u8> = Vec::with_capacity(6 * LAND_VERTEX_STRIDE as usize);
        // The landscape detail surface, when `Render.LandscapeDetailTextures` made one, and the
        // camera frame its distance fade is measured in: a point's view-space depth is its
        // distance along the camera's forward (local y) axis.
        let land_detail = self.current_detail(dereth_world_render::detail::DetailClass::Landscape);
        let camera = ws.camera.frame();
        let mut detail_vertices: Vec<u8> = Vec::with_capacity(6 * LAND_VERTEX_STRIDE as usize);
        // Far to near from the viewpoint's block, which is the window's own centre unless the
        // camera stands across a block line from the player the window follows.
        let viewer_at = ws.streamer.viewer_window_index();
        let order: Vec<(u32, u32)> = block_draw_order_from(mid, viewer_at)
            .into_iter()
            .map(|i| (i / mid, i % mid))
            .collect();
        for &(xi, yi) in &order {
            let Some(slot) = ws.streamer.window.slot(xi, yi) else {
                continue;
            };
            let Some(block) = self.blocks.get(&(slot.block_x, slot.block_y)) else {
                continue;
            };
            let Some(mesh) = slot.mesh.as_ref().and_then(SlotMesh::get::<LandblockMesh>) else {
                continue;
            };
            #[cfg(feature = "remaster")]
            if let Some(log) = self.frame_walk.borrow_mut().as_mut() {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                // LINT-OK: block indices are 0..=0xFE. Not a float conversion.
                log.blocks
                    .push(((slot.block_x as u16) << 8) | (slot.block_y as u16));
            }
            // Vertices are block-local, so the viewpoint the back-face test uses has to be too.
            let viewpoint = Vec3::new(
                ws.camera.position.x - block.origin.0,
                ws.camera.position.y - block.origin.1,
                ws.camera.position.z,
            );
            let world = world_constants(&Frame::new(
                Vec3::new(block.origin.0, block.origin.1, 0.0),
                Quat::IDENTITY,
            ));
            let n = mesh.side_cell_count;
            // Which way the block lies from the viewpoint's block decides which of its cells is
            // nearest.
            #[allow(clippy::cast_possible_wrap)] // window indices, at most 51
            let dir = dereth_terrain::land::order::get_dir(
                xi as i32 - viewer_at.0 as i32,
                yi as i32 - viewer_at.1 as i32,
            );
            let step = 8 / u16::from(n).max(1);
            #[allow(clippy::cast_possible_truncation)]
            // LINT-OK: both are clamped to side_cell_count - 1 <= 7 on the line above. Not a
            // float conversion.
            let viewer_cell = (
                (u16::from(ws.streamer.viewer_cell.0) / step).min(u16::from(n) - 1) as u8,
                (u16::from(ws.streamer.viewer_cell.1) / step).min(u16::from(n) - 1) as u8,
            );
            // A walk that only decides draws no ground: it visits only the cells a building or an
            // interior's statics stand in, in the same order.
            let visited = if self.submits() {
                u64::MAX
            } else {
                cells_with_rooms(
                    block,
                    n,
                    (slot.block_x, slot.block_y),
                    interiors.is_some(),
                    land_placed.is_some().then_some(&land_statics),
                )
            };
            let order = if visited == 0 {
                Vec::new()
            } else {
                cell_draw_order(n, dir, viewer_cell)
            };
            for cell in order {
                if visited >> cell.min(63) & 1 == 0 {
                    continue;
                }
                let (ci, cj) = (
                    usize::from(cell) / usize::from(n),
                    usize::from(cell) % usize::from(n),
                );
                // The cell's squares, each with its own surface: the cell itself on the default
                // grid, `steps²` of them on a finer one.
                let steps = usize::from(mesh.vertex_steps.max(1));
                let squares = mesh.squares_per_side();
                for k in 0..steps * steps {
                    let (i, j) = (ci * steps + k / steps, cj * steps + k % steps);
                    let square = i * squares + j;
                    // Only a walk that draws rebuilds the cell's triangles.
                    let tris = if self.submits() {
                        visible_triangles(mesh, i, j, viewpoint)
                    } else {
                        Vec::new()
                    };
                    if !tris.is_empty() {
                        vertices.clear();
                        for p in &tris {
                            for v in triangle_vertices(mesh, p) {
                                vertices.extend_from_slice(&v.to_bytes());
                            }
                        }
                        // The current mode's representation, or the other one while a switch is
                        // still converting this block.
                        let has_composites = !block.cell_keys.is_empty();
                        let splat = if self.terrain_splat || !has_composites {
                            block.cell_splat.get(square).and_then(Option::as_ref)
                        } else {
                            None
                        };
                        if let Some(splat) = splat {
                            gpu.draw_terrain_splat(
                                &self.terrain_key,
                                splat,
                                per_frame,
                                &world,
                                &vertices,
                            )?;
                        } else {
                            if let Some(slot) = block.cell_texture.get(square).copied().flatten() {
                                // Sampler 1 = linear / clamp: a merged land surface covers exactly
                                // one cell and the UVs are exactly [0, 1], so wrapping would fetch
                                // across the seam.
                                gpu.bind_texture(slot, 1);
                            }
                            gpu.draw_dynamic(
                                &self.terrain_key,
                                &DrawConstants::default(),
                                per_frame,
                                &world,
                                &vertices,
                            )?;
                        }
                        // The landscape detail pass: a block at full detail draws each cell's
                        // triangles again with the detail texture right after the ground.
                        if let (Some((slot, tiling)), true) = (
                            land_detail,
                            dereth_world_render::detail::block_takes_landscape_detail(u32::from(n)),
                        ) {
                            detail_vertices.clear();
                            for p in &tris {
                                for v in triangle_vertices(mesh, p) {
                                    let eye = dereth_physics::math::globaltolocal(
                                        &camera,
                                        Vec3::new(
                                            block.origin.0 + v.pos[0],
                                            block.origin.1 + v.pos[1],
                                            v.pos[2],
                                        ),
                                    );
                                    detail_vertices.extend_from_slice(
                                        &detail_vertex(v, eye.y, tiling).to_bytes(),
                                    );
                                }
                            }
                            // Sampler 0 = linear / wrap: the detail texture repeats across the
                            // cell.
                            gpu.bind_texture(slot, 0);
                            gpu.draw_dynamic(
                                &self.terrain_detail_key,
                                &DrawConstants::default(),
                                per_frame,
                                &world,
                                &detail_vertices,
                            )?;
                        }
                    }
                }

                // Block drawing reaches a building through its owning land cell's
                // sort-cell draw: terrain first, then building drawing, while the remaining cells
                // continue far to near. Delaying every building until after all 64 terrain
                // cells lets a far opening's ALWAYS depth stamp erase nearer terrain.
                let draw_cell = cell;
                if let Some((cells, placed)) = interiors.as_ref() {
                    let has_building = block
                        .building_views
                        .iter()
                        .any(|b| b.draw_cell(n) == draw_cell);
                    if has_building && self.cfg.portal_alpha_flush {
                        self.flush_alpha_list(
                            gpu,
                            per_frame,
                            &alpha_pending,
                            &mut alpha_flushed,
                            AlphaFlush::Building,
                        )?;
                        alpha_pending.clear();
                    }
                    self.draw_building_interiors(
                        ws,
                        gpu,
                        per_frame,
                        block,
                        draw_cell,
                        n,
                        cells,
                        placed,
                        &mut drawn_cells,
                    )?;
                }
                // Then the land cell's objects: here, the interior statics that reach out into
                // it. Statics are baked only at full detail, where a draw cell is a land cell.
                if let (Some(placed), Some(full), 8) = (land_placed, full_view.as_ref(), n) {
                    #[allow(clippy::cast_sign_loss)]
                    // LINT-OK: block coordinates are 0..=0xFE. Not a float conversion.
                    let land = ((slot.block_x as u32) << 24)
                        | ((slot.block_y as u32) << 16)
                        | (u32::from(cell) + 1);
                    if let Some(parts) = land_statics.get(&land) {
                        self.draw_land_cell_statics(ws, gpu, per_frame, placed, land, parts, full)?;
                    }
                }
            }

            for batch in block.opaque.iter().filter(|_| self.submits()) {
                submit_static_batch(
                    gpu,
                    per_frame,
                    &world,
                    batch,
                    sun_set.as_deref(),
                    self.current_detail(dereth_world_render::detail::DetailClass::Building),
                )?;
            }
            // "Multiple Pass Alpha": a clip-mapped subset is drawn in place, where its cell
            // draws it, **and** queued on the clip list, so its second pass goes out with the
            // next flush (the next building's, or the frame's) ahead of everything on the
            // alpha list. Drawing the first pass here, inside the walk, is what lets a
            // building's own flush carry the second.
            //
            // A `Translucent | ClipMap` subset's first pass blends and writes no depth, so it is
            // not drawn here: the client draws it among its cell's objects, and this build draws
            // the objects after the walk, so it waits on the alpha list with the other blended
            // batches. Its second pass is queued here all the same.
            if self.cfg.render.multi_pass_alpha {
                let detail =
                    self.current_detail(dereth_world_render::detail::DetailClass::Building);
                let mut queued = false;
                let mut stats = self.frame_landscape_alpha.get();
                for batch in block
                    .blended
                    .iter()
                    .filter(|b| static_multipass_member(b, detail.is_some()))
                {
                    if batch.key.alpha_test {
                        if self.submits() {
                            submit_static_batch(
                                gpu,
                                per_frame,
                                &world,
                                batch,
                                sun_set.as_deref(),
                                detail,
                            )?;
                        }
                        // What the walk put down, by the batch's own state.
                        stats.clip += usize::from(batch.key.alpha_test);
                        stats.blend_in_walk += usize::from(!batch.key.alpha_test);
                    }
                    queued = true;
                }
                self.frame_landscape_alpha.set(stats);
                if queued {
                    self.frame_multipass_pending
                        .borrow_mut()
                        .push((slot.block_x, slot.block_y));
                }
            }
            // This block's translucency is now "queued": the next building's
            // `FlushAlphaList(0.0)` is what draws it, and the frame's own is what draws the
            // rest.
            alpha_pending.push((slot.block_x, slot.block_y));
        }

        // --- the alpha-tested list -----------------------------------------------------
        // `BlockDraw::blended` is keyed on `alpha_blend` alone, so
        // it holds **both** lists: the alpha-tested cut-outs (catalogue rows 7-9, depth write
        // **kept**) and the blended ones (rows 3-6 and 10-13, depth write off). Drawing the
        // bucket as one loop in bake order would interleave them.
        //
        // The two halves are separated here. The alpha-tested half stays
        // in the landscape pass, drawn in place — a standing deviation, and a harmless one:
        // an alpha-tested surface writes depth, so where it sits
        // among the other depth-writing draws cannot change which of them is in front. The
        // blended half does not write depth and is ordered by nothing but when it is drawn, so
        // it goes on the queue below and is drawn at the frame's flush.
        //
        // Drawing the alpha-tested half first is the client's own flush order — that list to
        // exhaustion, then the blended one — and it explains the observed case of
        // distant tree foliage painting over a near plant: the trees are alpha-tested and the
        // plant is not.
        for &(xi, yi) in &order {
            let Some(slot) = ws.streamer.window.slot(xi, yi) else {
                continue;
            };
            let Some(block) = self.blocks.get(&(slot.block_x, slot.block_y)) else {
                continue;
            };
            // With "Multiple Pass Alpha" on, the alpha-tested clip-mapped batches were drawn
            // inside the walk; what is left here is the alpha-tested rest (an `Alpha | ClipMap`
            // surface, a shell under the building detail texture).
            let detail = self.current_detail(dereth_world_render::detail::DetailClass::Building);
            let in_walk = |b: &StaticBatch| {
                self.cfg.render.multi_pass_alpha && static_multipass_member(b, detail.is_some())
            };
            let here = |b: &&StaticBatch| static_clip_list_member(b) && !in_walk(b);
            if !block.blended.iter().any(|b| here(&b)) {
                continue;
            }
            let world = world_constants(&Frame::new(
                Vec3::new(block.origin.0, block.origin.1, 0.0),
                Quat::IDENTITY,
            ));
            let mut stats = self.frame_landscape_alpha.get();
            for batch in block.blended.iter().filter(here) {
                if self.submits() {
                    submit_static_batch(
                        gpu,
                        per_frame,
                        &world,
                        batch,
                        sun_set.as_deref(),
                        self.current_detail(dereth_world_render::detail::DetailClass::Building),
                    )?;
                }
                stats.clip += 1;
                // How many of the frame flush's blended batches were already on the screen
                // when this alpha-tested one went down. See [`LandscapeAlphaStats`].
                stats.blend_before_clip = stats.blend_before_clip.max(stats.blend);
            }
            self.frame_landscape_alpha.set(stats);
        }

        // --- the blended list, queued --------------------------------------------------
        // This pass does **not** flush. The landscape walk has no
        // flush in it at all: the flushes are the per-building one above and then the
        // caller's, once the objects are down. In the client those objects are the land
        // cells' own, drawn inside the block walk, so every opaque creature standing in an
        // outdoor cell is already on the screen with its depth written before a single
        // blended leaf is.
        //
        // Drawing the queue here instead put the landscape's translucency **under** the
        // objects, and a blended surface writes no depth (catalogue rows 3-6 and 10-13), so an
        // object standing behind a plant passed `ZFunc::Less` where its leaves were and
        // painted over them. See [`Self::flush_pending_alpha_list`].
        self.frame_alpha_pending
            .borrow_mut()
            .extend(alpha_pending.iter().copied());

        // --- the sky, pass 1 -----------------------------------------------------------
        // closes with sky pass 1, after the blocks and their alpha list
        // and before `WorldObjects` draws the objects — which is why a nearby NPC still covers the
        // weather layer even though the layer was painted with `DEPTHTEST_ALWAYS`.
        if let Some(sky) = self.sky.as_ref().filter(|_| self.submits()) {
            sky.draw(
                gpu,
                dereth_world_render::sky::SkyPass::After,
                sky_per_frame,
                ws.camera.position,
                outside,
                sky_lights,
            )?;
        }

        // Building drawing's own cell walk — the interiors an outdoor viewer
        // sees through a building's openings. `drawn_cells` is that walk's
        // set, so it is exactly the cells this pass put on the screen. See
        // [`Self::frame_drawn_cells`].
        if let Some(seen) = self.frame_drawn_cells.borrow_mut().as_mut() {
            seen.extend(drawn_cells.iter().copied());
        }
        Ok(drawn_cells.into_iter().collect())
    }
}

/// The cells other than its own the static `s` is registered in, over the cells `land` holds,
/// with the rooms the search came to that `land` does not hold ([`CellObjects::reaches`]). A
/// land cell counts only where it is held, and only of the static's own block.
pub(super) fn static_reaches(
    // ORDER-OK: a memo keyed by setup id, only ever looked up.
    memo: &mut HashMap<DataId, Option<Arc<dereth_physics::SetupGeometry>>>,
    store: &RetailDatStore,
    land: &dyn dereth_physics::LandSource,
    s: &dereth_world_data::env_cells::CellStatic,
) -> Vec<CellId> {
    let geometry = memo
        .entry(s.id)
        .or_insert_with(|| {
            let mut stats = dereth_world_data::setup::SetupPartStats::default();
            dereth_world_data::env_cells::static_geometry(store, s.id, &mut stats).map(Arc::new)
        })
        .clone();
    let Some(geometry) = geometry else {
        return Vec::new();
    };
    dereth_world_data::env_cells::static_cross_cells(land, &geometry, s)
        .into_iter()
        .filter(|(c, held)| {
            *c != s.cell
                && c.landblock() == s.cell.landblock()
                && (*held || !dereth_physics::landdefs::is_outdoors(*c))
        })
        .map(|(c, _)| c)
        .collect()
}

/// Of the cells a static reaches, those that draw it: the land cells, and the rooms `drawn`
/// admits. A room its block does not draw gets no part to draw.
pub(super) fn drawn_by(reaches: &[CellId], drawn: impl Fn(CellId) -> bool) -> Vec<CellId> {
    reaches
        .iter()
        .copied()
        .filter(|c| dereth_physics::landdefs::is_outdoors(*c) || drawn(*c))
        .collect()
}

/// Hand every part of the statics of `rooms`, one block's, to each cell its static is
/// registered in: another room takes it as a guest, and a land cell outside through the room's
/// own list of what it has outdoors. What was handed out before is let go first.
pub(super) fn hand_out_parts(rooms: &mut [EnvCellDraw]) {
    // ORDER-OK: a lookup by cell id.
    let index: HashMap<u32, usize> = rooms.iter().enumerate().map(|(i, c)| (c.id.0, i)).collect();
    for room in &mut *rooms {
        room.objects.guests.clear();
        room.objects.outdoors.clear();
    }
    for home in 0..rooms.len() {
        let home_id = rooms[home].id.0;
        if rooms[home].objects.reaches.iter().all(Vec::is_empty) {
            continue;
        }
        let reaches = std::mem::take(&mut rooms[home].objects.reaches);
        for k in 0..rooms[home].objects.parts.len() {
            let object = rooms[home].objects.parts[k].object as usize;
            // LINT-OK: an index into one cell's parts. Not a float.
            #[allow(clippy::cast_possible_truncation)]
            let k = k as u32;
            for cell in reaches.get(object).into_iter().flatten() {
                if dereth_physics::landdefs::is_outdoors(*cell) {
                    rooms[home].objects.outdoors.push((cell.0, k));
                } else if let Some(&i) = index.get(&cell.0) {
                    rooms[i].objects.guests.push((home_id, k));
                }
            }
        }
        rooms[home].objects.reaches = reaches;
    }
}

/// The cells of `block`, meshed `n` cells a side and standing at `(x, y)`, the landscape walk has
/// work in besides the ground, a bit a cell: those its buildings are drawn from while the
/// interiors seen through their openings are drawn (`buildings`), and at full detail those
/// holding the statics of interiors that reach out into them (`land_statics`).
fn cells_with_rooms(
    block: &BlockDraw,
    n: u8,
    (x, y): (i32, i32),
    buildings: bool,
    land_statics: Option<&BTreeMap<u32, Vec<(u32, u32)>>>,
) -> u64 {
    let mut bits = 0u64;
    if buildings {
        for b in &block.building_views {
            bits |= 1u64 << b.draw_cell(n).min(63);
        }
    }
    if let (Some(statics), 8) = (land_statics, n) {
        #[allow(clippy::cast_sign_loss)]
        // LINT-OK: block coordinates are 0..=0xFE. Not a float conversion.
        let base = ((x as u32) << 24) | ((y as u32) << 16);
        for land in statics.range(base + 1..=base + 64).map(|(k, _)| *k) {
            bits |= 1u64 << ((land - base - 1) & 63);
        }
    }
    bits
}

#[cfg(test)]
mod ready_rooms_tests {
    //! Behaviour: none (when cell meshes made off the frame are taken; not a retail claim)
    use super::*;
    use dereth_assets::ac2_content::room_light::{RoomCell, RoomLight, RoomLights};

    /// The switches statics are placed with here.
    const KNOBS: ObjectKnobs = ObjectKnobs {
        part_degrades: true,
        degrade_levels: true,
        static_billboards: false,
        lod_object_guard: false,
    };

    fn rooms(light: Option<&Arc<RoomLights>>, cells: usize) -> ReadyRooms {
        ReadyRooms {
            light: light.cloned(),
            knobs: Some(KNOBS),
            rooms: (0..cells)
                .map(|_| ReadyRoom {
                    groups: Vec::new(),
                    lit: true,
                    #[cfg(feature = "remaster")]
                    own: None,
                    statics: Some(ReadyStatics {
                        defaults: Vec::new(),
                        assembly: None,
                    }),
                })
                .collect(),
        }
    }

    /// Cell meshes made ready off the frame are taken for the cells they were made for, in the
    /// room light they were lit by; made in another room light, or none where there is one now,
    /// or for another count of cells, none is taken and the frame makes every mesh itself. Their
    /// statics are taken with them only where they were placed with the switches the frame places
    /// them with now.
    #[test]
    fn ready_rooms_are_taken_only_for_their_own_cells_in_their_own_light() {
        let record = || {
            Arc::new(
                RoomLight::decode(&RoomLight::encode(&[RoomCell {
                    cell: 0xFEF1_0101,
                    colors: vec![[1, 2, 3]],
                }]))
                .map(RoomLights::whole)
                .expect("the record reads"),
            )
        };
        let (light, other) = (record(), record());
        let taken = |r: ReadyRooms, cells, now| r.for_cells(cells, now, KNOBS).len();
        assert_eq!(taken(rooms(Some(&light), 3), 3, Some(&light)), 3);
        assert_eq!(taken(rooms(None, 3), 3, None), 3);
        assert_eq!(
            taken(rooms(Some(&light), 3), 3, Some(&other)),
            0,
            "another light"
        );
        assert_eq!(taken(rooms(None, 3), 3, Some(&light)), 0, "a light since");
        assert_eq!(taken(rooms(Some(&light), 3), 3, None), 0, "no light since");
        assert_eq!(
            taken(rooms(Some(&light), 3), 4, Some(&light)),
            0,
            "other cells"
        );
        let all = rooms(Some(&light), 2).for_cells(2, Some(&light), KNOBS);
        assert!(all
            .iter()
            .all(|r| r.as_ref().is_some_and(|r| r.lit && r.statics.is_some())));
        let other_knobs = ObjectKnobs {
            static_billboards: true,
            ..KNOBS
        };
        let rooms_only = rooms(Some(&light), 2).for_cells(2, Some(&light), other_knobs);
        assert!(
            rooms_only
                .iter()
                .all(|r| r.as_ref().is_some_and(|r| r.lit && r.statics.is_none())),
            "placed with other switches, the statics are placed again"
        );
    }
}
