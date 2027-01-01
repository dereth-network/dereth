//! Building views, object batches and mesh cache residency.

use super::land::{ObjectKnobs, ReadyRooms};
use super::*;

/// Sutherland–Hodgman against the single plane `w > ε`, in homogeneous clip space.
///
/// The one plane cannot skip, and the only one
/// [`WorldScene::building_portal_screen_polygons`] needs: an opening entirely off the side of
/// the screen projects to a polygon off the side of the screen, which the pixel mask simply
/// does not reach, but one straddling the eye plane projects to nonsense unless it is cut.
pub(super) fn clip_to_near_plane(poly: &[glam::Vec4]) -> Vec<glam::Vec4> {
    const EPS: f32 = 1.0e-4;
    let mut out = Vec::with_capacity(poly.len() + 2);
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let (ain, bin) = (a.w > EPS, b.w > EPS);
        if ain {
            out.push(a);
        }
        if ain != bin {
            let t = (EPS - a.w) / (b.w - a.w);
            out.push(a + (b - a) * t);
        }
    }
    out
}

/// The portal half of building initialization.
///
/// Building data keeps `BuildInfo::portals` as the outdoor portal list and wraps
/// `BuildInfo::id` in a one-part setup whose graphics object carries the **drawing** BSP. This
/// method joins the two: each entry is `(polygon index, portal_index)`.
///
/// Three polarity details are the same three as for a cell portal:
/// `portal_side = ((~flags) >> 1) & 1`, `other_cell_id` is the **low 16 bits** and needs the
/// landblock base OR-ed in, and a portal index is an index and not an id.
///
/// **One set of openings per degrade level.** The shell part takes each level's graphics
/// object from its degrade record, and the openings drawn are those of the level the shell
/// draws, so each level's drawing BSP is read here (see [`level_openings`]). With
/// `per_level` clear (the scene's degrade switches off) or no record, the building has the one
/// level-0 entry, as the shell bake does. `shell_placements[i]` is the degrade placement of
/// `info.buildings[i]`'s shell part, as the block's object bake numbered it.
///
/// **The openings come from the files that drew the shell.** A shell the objects' look takes
/// (`from_look[i]`) is baked from the look's files and record, and its placement's level
/// indexes that record, so its openings are read through `look` too; every other shell's come
/// from the world's files and cache.
///
/// A `BuildInfo` none of whose levels has a drawing BSP with a portal node yields nothing:
/// that is a building with no interior, which is most of the world's walls and bridges.
pub(super) fn bake_building_views(
    (store, cache): (&RetailDatStore, &mut BakeCache),
    mut look: Option<(&RetailDatStore, &mut BakeCache)>,
    block: u16,
    info: &LandblockInfo,
    from_look: &[bool],
    shell_placements: &[Option<u32>],
    per_level: bool,
) -> Vec<BuildingView> {
    use dereth_world_render::cells::portal_view::BuildingPortal as BldPortal;

    let base = u32::from(block) << 16;
    // Shared by graphics object within one set of files: a level that reuses another level's
    // mesh, or a shell that appears twice in the block, is decoded once.
    let mut by_gfxobj: HashMap<(bool, DataId), Option<Arc<LevelOpenings>>> = HashMap::new();
    let mut out = Vec::new();
    for (i, b) in info.buildings.iter().enumerate() {
        if b.portals.is_empty() {
            continue;
        }
        let shell_from_look = from_look.get(i).copied().unwrap_or(false) && look.is_some();
        let (files, files_cache): (&RetailDatStore, &mut BakeCache) =
            match (shell_from_look, look.as_mut()) {
                (true, Some((look_files, look_cache))) => (*look_files, &mut **look_cache),
                _ => (store, &mut *cache),
            };
        let record = if per_level {
            files_cache.degrade_record(files, b.id)
        } else {
            None
        };
        let ids: Vec<DataId> = record.as_ref().map_or_else(
            || vec![b.id],
            |r| r.degrades.iter().map(|e| e.gfxobj_id).collect(),
        );
        let levels: Vec<Option<Arc<LevelOpenings>>> = ids
            .iter()
            .map(|&id| {
                by_gfxobj
                    .entry((shell_from_look, id))
                    .or_insert_with(|| level_openings(files, id).map(Arc::new))
                    .clone()
            })
            .collect();
        if levels.iter().all(Option::is_none) {
            continue;
        }
        let portals = b
            .portals
            .iter()
            .map(|p| BldPortal {
                portal_side: u8::from((!p.flags >> 1) & 1 != 0),
                other_cell_id: base | u32::from(p.other_cell_id),
                other_portal_id: i32::from(p.other_portal_id),
                stab_list: p
                    .stab_list
                    .iter()
                    .map(|&c| CellId(base | u32::from(c)))
                    .collect(),
            })
            .collect();
        out.push(BuildingView {
            cell_index: outside_cell_index(b.frame.origin.x, b.frame.origin.y),
            frame: b.frame,
            levels,
            // Only a shell baked with its record has a placement to follow.
            shell_placement: record.and(shell_placements.get(i).copied().flatten()),
            portals,
        });
    }
    out
}

/// One shell level's openings: the graphics object's drawing BSP and the polygons its portal
/// nodes name. `None` for a level that opens nothing: graphics object id 0 (the level draws
/// nothing at all), no drawing BSP, or no portal node in it, which is what most degraded
/// shells are.
pub(super) fn level_openings(store: &RetailDatStore, id: DataId) -> Option<LevelOpenings> {
    if id.0 == 0 {
        return None;
    }
    let bytes = store.read_typed(DbType::GfxObj, id).ok()?;
    let g = dereth_assets::GfxObj::decode_payload_in(store.era_of(id), id, &bytes).ok()?;
    let bsp = g.drawing_bsp.clone()?;
    // Only the polygons the BSP's portal nodes name; a 226-polygon shell names two.
    let mut portal_polygons: BTreeMap<usize, BuildingPortalPolygon> = BTreeMap::new();
    for node in &bsp.nodes {
        for &(poly, _) in &node.in_portals {
            let Ok(i) = usize::try_from(poly) else {
                continue;
            };
            let Some(p) = g.polygons.get(i) else { continue };
            let vertices: Vec<Vec3> = p
                .vertex_ids
                .iter()
                .filter_map(|&v| g.vertex_array.vertices.get(v as usize))
                .map(|v| v.position)
                .collect();
            if vertices.len() < 3 {
                continue;
            }
            // Plane construction is the physics crate's, and the sidedness test has to read the same
            // plane that the physics side does.
            let plane = dereth_physics::geom::Polygon::new(vertices.clone()).plane;
            portal_polygons.insert(
                i,
                BuildingPortalPolygon {
                    plane_normal: plane.normal,
                    plane_d: plane.d,
                    vertices,
                },
            );
        }
    }
    (!portal_polygons.is_empty()).then_some(LevelOpenings {
        bsp,
        portal_polygons,
    })
}

impl std::fmt::Debug for BakeCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BakeCache")
            .field("surfaces", &self.surfaces.len())
            .field("slots", &self.by_slot.len())
            .finish_non_exhaustive()
    }
}

impl Default for BakeCache {
    fn default() -> Self {
        Self {
            parts: HashMap::new(),
            geometry: HashMap::new(),
            surface_blends: HashMap::new(),
            surfaces: HashMap::new(),
            provisional: HashMap::new(),
            links: HashMap::new(),
            by_slot: HashMap::new(),
            key_clip_map: HashMap::new(),
            palettised: HashMap::new(),
            draws: HashMap::new(),
            degrades: HashMap::new(),
            sort_centers: HashMap::new(),
            drawing_spheres: HashMap::new(),
            level_spheres: HashMap::new(),
            parts_not_drawn: 0,
            palette_range_failures: 0,
            palette_missing: 0,
            // The `TextureScale` preference's initial value is
            // `FULL_RES`; `Render.EnvironmentTextureDetail`'s registered default is 1,
            // which `max(v,1)-1` also makes `FULL_RES`, so the two agree on a fresh install.
            image_scale: dereth_render::texture::ImageScale::FullRes,
            dressed: Arc::default(),
            pending_surfaces: 0,
            surface_detail: None,
            room_light: None,
            provisional_surfaces: 0,
            provisional_pictures: 0,
            environment_texture_detail:
                dereth_client_runtime::render_prefs::RenderPreferences::default()
                    .environment_texture_detail,
            last_texture_built: None,
            texture_uploads: 0,
            texture_upload_texels: 0,
            texture_source_texels: 0,
            textures_downscaled: 0,
            textures_uploaded: 0,
            unowned_releases: 0,
            prefetched: HashMap::new(),
            prefetched_used: 0,
            held: None,
            texture_key_hits: 0,
            solid_texel_key_hits: 0,
            solid_texels_uploaded: 0,
            solid_colour_words: std::collections::BTreeSet::new(),
            clipmap_key_conflicts: 0,
            clipmap_conflicts: Vec::new(),
            surfaces_resolved: 0,
            surfaces_translucent: 0,
            // The client always writes surface setup's `curr_alpha`; the switch is a control
            // for the differential, so the default is the client's own behaviour and a
            // `BakeCache` nobody configures honours translucency.
            surface_translucency: true,
        }
    }
}

impl BakeCache {
    /// [`dereth_client_runtime::models::draws_at_near_band`], memoised per graphics object.
    pub(crate) fn draws_at_near_band(&mut self, store: &RetailDatStore, gfxobj: DataId) -> bool {
        *self
            .draws
            .entry(gfxobj)
            .or_insert_with(|| dereth_client_runtime::models::draws_at_near_band(store, gfxobj))
    }

    /// The `GfxObjDegradeInfo` named by a graphics object's `flags & 8`, memoised and shared.
    ///
    /// `None` for an object with no record — the native null-record arm makes a one-entry
    /// `gfxobj[]` holding the object itself —
    /// and also for a record with a single level, which cannot switch and is cheaper drawn as
    /// ordinary geometry.
    pub(crate) fn degrade_record(
        &mut self,
        store: &RetailDatStore,
        gfxobj: DataId,
    ) -> Option<Arc<dereth_assets::motion::GfxObjDegradeInfo>> {
        self.degrades
            .entry(gfxobj)
            .or_insert_with(|| {
                let bytes = store.read_typed(DbType::GfxObj, gfxobj).ok()?;
                let obj =
                    dereth_assets::GfxObj::decode_payload_in(store.era_of(gfxobj), gfxobj, &bytes)
                        .ok()?;
                let did = obj.did_degrade?;
                let bytes = store.read_typed(DbType::DegradeInfo, did).ok()?;
                let info = dereth_assets::GfxObjDegradeInfo::decode_payload_in(
                    store.era_of(did),
                    did,
                    &bytes,
                )
                .ok()?;
                (info.degrades.len() > 1).then(|| Arc::new(info))
            })
            .clone()
    }

    /// A graphics object's level-zero sort centre,
    /// memoised. The viewer-distance update reads
    /// the graphics object's sort centre, i.e. the **level-0** mesh's, before it picks a level.
    pub(crate) fn sort_center(&mut self, store: &RetailDatStore, gfxobj: DataId) -> Vec3 {
        *self.sort_centers.entry(gfxobj).or_insert_with(|| {
            let Ok(bytes) = store.read_typed(DbType::GfxObj, gfxobj) else {
                return Vec3::ZERO;
            };
            dereth_assets::GfxObj::decode_payload_in(store.era_of(gfxobj), gfxobj, &bytes)
                .map_or(Vec3::ZERO, |o| o.sort_center)
        })
    }

    /// A graphics object's drawing sphere,
    /// memoised exactly as [`Self::sort_center`] is.
    ///
    /// It goes through [`dereth_world_data::setup::drawing_sphere`] — the **one** transcription
    /// of the sphere at the root of the drawing tree — rather than repeating
    /// `drawing_bsp.nodes[0].sphere` here. The collision setup in `object_physics` and the
    /// selection ray in `pick.rs` read it too: one fork with three readers, so a wrong
    /// answer is wrong in all three places at once and a mutation of it reddens all three.
    ///
    /// `None` is a real state and not a decode failure: a graphics object stores a sphere only
    /// when there is a drawing BSP to take one from.
    pub(crate) fn drawing_sphere(
        &mut self,
        store: &RetailDatStore,
        gfxobj: DataId,
    ) -> Option<(Vec3, f32)> {
        *self.drawing_spheres.entry(gfxobj).or_insert_with(|| {
            let bytes = store.read_typed(DbType::GfxObj, gfxobj).ok()?;
            let o = dereth_assets::GfxObj::decode_payload_in(store.era_of(gfxobj), gfxobj, &bytes)
                .ok()?;
            dereth_world_data::setup::drawing_sphere(&o).map(|s| (s.center, s.radius))
        })
    }

    /// Surface setup's answer, memoised. It depends only on the surface record and the two polygon
    /// flags, so a wall texture shared by forty interior cells is uploaded once.
    ///
    /// The device's descriptor heap is finite (32,768 pairs); a town's env cells alone
    /// exhaust a 2,048-texture heap without this, and the failure
    /// is `descriptor heap exhausted` several blocks into a walk rather than at load.
    /// **Every call takes one link**, hit or miss, when the answer carries a texture. That is
    /// the keyed texture cache's shape: *"if the key is non-zero and already in the texture
    /// table, take a reference and return it"*. The caller owns that link
    /// and must return it through [`Self::release_group_texture`] when the mesh it built goes
    /// away, or hold it for the life of the scene (which is what the terrain, the statics and
    /// the local body do, and what [`WorldScene::release_textures`] settles at teardown).
    pub(crate) fn resolve(
        &mut self,
        store: &RetailDatStore,
        textures: &TextureStore<'_>,
        gpu: &mut Gpu,
        key: GroupKey,
    ) -> Result<ResolvedSurface, RenderError> {
        let r = self.resolve_with(store, textures, gpu, key, crate::mip_worker::Chains::Inline)?;
        Ok(r.expect("a resolve that defers nothing is never pending"))
    }

    /// [`Self::resolve`], with a compressed texture's mip chain from `chains`: asked of the worker
    /// rather than built here ([`crate::mip_worker::Chains::Deferred`]), or taken from those it
    /// keeps ([`crate::mip_worker::Chains::Kept`]). `None` when that chain is still being built:
    /// nothing is remembered and no link is taken, so the caller throws its work away and
    /// resolves the surface again later. See [`crate::mip_worker`].
    pub(crate) fn resolve_with(
        &mut self,
        store: &RetailDatStore,
        textures: &TextureStore<'_>,
        gpu: &mut Gpu,
        key: GroupKey,
        chains: crate::mip_worker::Chains<'_>,
    ) -> Result<Option<ResolvedSurface>, RenderError> {
        if let Some(r) = self.surfaces.get(&key).copied() {
            if let Some(slot) = r.texture {
                *self.links.entry(slot.0).or_insert(0) += 1;
            }
            return Ok(Some(r));
        }
        // Drawn by its provisional texture earlier in this bake: the same again, as a resolve of
        // it would come out while its chain is still being built, and counted as one. Only a
        // bake that leaves chains to the worker draws provisionally.
        if let Some(r) = self
            .provisional
            .get(&key)
            .copied()
            .filter(|_| chains.defers())
        {
            if let Some(slot) = r.texture {
                *self.links.entry(slot.0).or_insert(0) += 1;
            }
            self.provisional_surfaces += 1;
            return Ok(Some(r));
        }
        // `image_scale` is at the moment
        // the device texture is created, and `built` is what actually went to the device.
        let mut built = None;
        // The picture a bake off the frame decoded at this detail and scale.
        let prefetched = key
            .surface
            .filter(|_| !self.prefetched.is_empty())
            .and_then(|surface| {
                self.prefetched.get(&PictureKey {
                    surface,
                    appearance: key.appearance.clone(),
                })
            })
            .filter(|p| p.made_at == (self.environment_texture_detail, self.image_scale))
            .cloned();
        self.prefetched_used += u64::from(prefetched.is_some());
        let Some(r) = resolve_surface(
            store,
            textures,
            gpu,
            &key,
            self.image_scale,
            &mut built,
            chains,
            prefetched.as_deref(),
            self.held,
            key.surface
                .and_then(|id| self.surface_detail.as_ref()?.of(id)),
        )?
        else {
            self.pending_surfaces += 1;
            return Ok(None);
        };
        if let Some((w, h, src_w, src_h)) = built {
            self.last_texture_built = Some((w, h, self.image_scale as u32));
            self.texture_uploads += 1;
            self.texture_upload_texels += u64::from(w) * u64::from(h);
            self.texture_source_texels += u64::from(src_w) * u64::from(src_h);
            if (w, h) != (src_w, src_h) {
                self.textures_downscaled += 1;
            }
        }
        self.provisional_surfaces += u64::from(r.provisional);
        self.palette_range_failures += r.palette_failures;
        self.palette_missing += u32::from(r.palette_missing);
        // Counted on the **miss** path: this is a census of distinct surface
        // groups, not of draws.
        self.surfaces_resolved += 1;
        self.surfaces_translucent += u32::from(r.vertex_alpha != 0xFF);
        if let Some(slot) = r.texture {
            // `upload_texture_keyed` has already answered
            // the combined-texture creation's question. If it handed back a slot this memo
            // already owns, it incremented the image texture's reference — but this memo
            // deliberately holds exactly **one** image-texture link per slot however many
            // groups name it (which is
            // what [`WorldScene::release_textures`] balances against), so the extra reference
            // goes straight back and the group's link is counted here instead.
            match self.by_slot.entry(slot.0) {
                std::collections::hash_map::Entry::Occupied(mut e) => {
                    gpu.release_texture(slot);
                    e.get_mut().push(key.clone());
                    // Two counters, not one: see [`ResolvedSurface::solid_texel`]. A single
                    // total over both transcriptions cannot fail when one of them is
                    // unwired.
                    if r.solid_texel {
                        self.solid_texel_key_hits += 1;
                    } else {
                        self.texture_key_hits += 1;
                    }
                    *self.links.entry(slot.0).or_insert(0) += 1;
                }
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(vec![key.clone()]);
                    self.links.insert(slot.0, 1);
                    self.textures_uploaded += 1;
                    // Its own counter, on the miss arm, so the declared
                    // deviation's population is a measurement rather than an assumption. One
                    // counter per transcription: the textured half is counted by
                    // `textures_uploaded` minus this.
                    if r.solid_texel {
                        self.solid_texels_uploaded += 1;
                        // The *word*, as distinct from the *upload*. `texture_key`
                        // for this arm is `TextureKey::solid_color(argb)`, so its payload is
                        // the colour word the solid-colour texture setter would have been handed.
                        self.solid_colour_words
                            .insert(u32::try_from(r.texture_key.raw() & 0xFFFF_FFFF).unwrap_or(0));
                    }
                }
            }
            if !r.texture_key.is_uncached() {
                match self.key_clip_map.entry(r.texture_key) {
                    std::collections::hash_map::Entry::Occupied(e) => {
                        if *e.get() != r.clip_map {
                            self.clipmap_key_conflicts += 1;
                            // Keep the first few, with the texture id the
                            // group named, so the difference the bit makes can be measured
                            // rather than assumed either way.
                            if self.clipmap_conflicts.len() < CLIPMAP_CONFLICT_SAMPLE {
                                self.clipmap_conflicts.push(ClipMapConflict {
                                    texture: key.appearance.texture.or(key.surface),
                                    surface: key.surface,
                                    first_clip_map: *e.get(),
                                    second_clip_map: r.clip_map,
                                });
                            }
                        }
                    }
                    std::collections::hash_map::Entry::Vacant(e) => {
                        e.insert(r.clip_map);
                    }
                }
            }
        }
        // A provisional texture is resolved again by the next bake: by then its chain may be done.
        if r.provisional {
            self.provisional_pictures += 1;
            self.provisional.insert(key, r);
        } else {
            self.surfaces.insert(key, r);
        }
        Ok(Some(r))
    }

    /// A bake starts or ends: groups drawn provisionally by an earlier one are resolved anew.
    pub(crate) fn forget_provisional(&mut self) {
        self.provisional.clear();
    }

    /// Return one of the links [`Self::resolve`] handed out.
    ///
    /// Retail decrements only while the count is above the cache's own
    /// link and frees the object once it is not. This build's memo holds no link of
    /// its own, so the equivalent edge is **zero**: the last consumer's release frees the entry.
    ///
    /// Retail would then put the object on a per-type free list
    /// bounded by a per-type maximum (`DB_TYPE_SURFACE` 200, `DB_TYPE_SURFACETEXTURE`
    /// 400, `DB_TYPE_GFXOBJ` 200), trimming
    /// the **oldest** by timestamp when the free count *exceeds* the cap
    /// only when the free count is strictly greater than the cap. **That retention is
    /// handled separately here**: retail's caps are per
    /// *dat record*, and this memo's unit
    /// is a resolved surface *group*, which has no counterpart on that side and therefore no
    /// cap to copy. Retaining nothing is the strict end of the same edge.
    ///
    /// Returns `true` when the entry left the cache and its descriptor pair was handed back.
    pub(crate) fn release_group_texture(&mut self, gpu: &mut Gpu, slot: TextureSlot) -> bool {
        let Some(n) = self.links.get_mut(&slot.0) else {
            // A slot this cache never owned: a handle from a previous device, or a double
            // release. Tolerated and counted rather than fatal, exactly as
            // `Gpu::release_texture` treats the same case, because every caller is a teardown.
            self.unowned_releases += 1;
            return false;
        };
        *n -= 1;
        if *n > 0 {
            return false;
        }
        self.links.remove(&slot.0);
        // Every memo entry that named this texture goes with it. They are
        // one image texture between them, so the last consumer of the last of them is the last
        // consumer of all of them.
        for key in self.by_slot.remove(&slot.0).unwrap_or_default() {
            if let Some(r) = self.surfaces.remove(&key) {
                self.key_clip_map.remove(&r.texture_key);
            }
        }
        self.textures_uploaded = self.textures_uploaded.saturating_sub(1);
        gpu.release_texture(slot);
        true
    }

    /// Forget what every surface resolved to, so each resolves again on its next use, with the
    /// held texel or with its own picture as [`Self::held`] now says. The links already taken
    /// stay counted, and each texture goes back to the device when its last consumer gives it
    /// back, as before.
    #[cfg(feature = "remaster")]
    pub(super) fn forget_surfaces(&mut self) {
        self.surfaces.clear();
        self.key_clip_map.clear();
        for keys in self.by_slot.values_mut() {
            keys.clear();
        }
    }

    /// Forget what every surface in one of the colors `palettes` resolved to, so each resolves
    /// again on its next use. The links already taken stay counted, as in a full forgetting.
    pub(super) fn forget_palettes(&mut self, palettes: &BTreeSet<DataId>) {
        let named = |k: &GroupKey| {
            k.appearance.palette.as_ref().is_some_and(|p| {
                let mut ranges = p.ranges.iter();
                palettes.contains(&p.base) || ranges.any(|(id, _, _)| palettes.contains(id))
            })
        };
        self.surfaces.retain(|k, _| !named(k));
        self.provisional.retain(|k, _| !named(k));
        for keys in self.by_slot.values_mut() {
            keys.retain(|k| !named(k));
        }
    }

    /// How many consumers hold a slot, for the tests.
    #[cfg(test)]
    pub(crate) fn link_count(&self, slot: TextureSlot) -> Option<u32> {
        self.links.get(&slot.0).copied()
    }

    /// Whether a shift palette can change anything about this surface's texture, memoised.
    ///
    /// Palette application refuses anything that is not `PFID_P8` or `PFID_INDEX16`,
    /// so a surface record backed by a DXT image is untouched by an `ObjDesc`'s palette — and
    /// keying its cache entry by the palette anyway would upload one copy of it per outfit.
    /// The descriptor heap is finite (32,768 pairs); that is not a saving to
    /// leave on the table.
    pub(super) fn palettised(&mut self, textures: &TextureStore<'_>, id: DataId) -> bool {
        if let Some(hit) = self.palettised.get(&id) {
            return *hit;
        }
        let v = textures.is_palettised(id).unwrap_or(false);
        self.palettised.insert(id, v);
        v
    }

    /// The effective [`SurfaceAppearance`] for one surface record under one part's overrides.
    ///
    /// Texture-id substitution keys on the surface's **original**
    /// `SurfaceTexture` id, while palette application applies the shift palette
    /// to every surface the part owns. Both are dropped here when they cannot change a pixel,
    /// so that an unaffected surface keeps sharing one cache entry across every object.
    pub(crate) fn appearance_for(
        &mut self,
        store: &RetailDatStore,
        textures: &TextureStore<'_>,
        surface: Option<DataId>,
        overrides: Option<&dereth_animation::parts::SurfaceOverrides>,
    ) -> SurfaceAppearance {
        let (Some(sid), Some(ov)) = (surface, overrides) else {
            return SurfaceAppearance::default();
        };
        let Some(decoded) = read_surface(store, sid) else {
            return SurfaceAppearance::default();
        };
        let orig = decoded.orig_texture_id;
        let texture = orig.and_then(|o| {
            ov.texture_maps
                .iter()
                .find(|(old, _)| *old == o)
                .map(|(_, n)| *n)
        });
        let effective = texture.or(orig);
        let palette = match (ov.shift_palette, effective) {
            (Some(pal), Some(tex)) if self.palettised(textures, tex) => Some(PaletteComposition {
                base: pal,
                ranges: ov
                    .subpalettes
                    .iter()
                    .map(|r| (r.palette_set, r.offset, r.length))
                    .collect(),
                from_look: textures.look_ranges().to_vec(),
            }),
            _ => None,
        };
        SurfaceAppearance { texture, palette }
    }

    /// The pictures resolved already, which a bake off the frame needs not decode: every
    /// surface's own, and those of the models a tool dresses, where there are any.
    pub(super) fn pictures_known(&self) -> HashSet<PictureKey> {
        self.surfaces
            .keys()
            .filter(|k| !self.dressed.is_empty() || k.appearance == SurfaceAppearance::default())
            .filter_map(|k| {
                Some(PictureKey {
                    surface: k.surface?,
                    appearance: k.appearance.clone(),
                })
            })
            .collect()
    }

    /// The mip chain resolving `group`'s surface (with `overrides`) would make in its upload, as a
    /// job for [`crate::mip_worker::build_chains`]: its key, the picture's one level and the scale
    /// it is halved to. `None` where the resolve makes none: a surface this cache has resolved
    /// already, a picture held back for the remaster, one the device holds or `worker` keeps, a
    /// palettised or uncached picture, one already in `queued`, or one that needs no chain. Only
    /// a block-compressed picture is read.
    #[allow(clippy::too_many_arguments)]
    // LINT-OK: the resolve's own inputs, and the jobs already found.
    pub(crate) fn chain_job(
        &mut self,
        store: &RetailDatStore,
        textures: &TextureStore<'_>,
        gpu: &Gpu,
        group: &dereth_client_runtime::models::SurfaceGroup,
        overrides: Option<&dereth_animation::parts::SurfaceOverrides>,
        worker: &crate::mip_worker::MipWorker,
        queued: &[(
            crate::mip_worker::ChainKey,
            dereth_primitives::TextureData,
            dereth_render::texture::ImageScale,
        )],
    ) -> Option<(
        crate::mip_worker::ChainKey,
        dereth_primitives::TextureData,
        dereth_render::texture::ImageScale,
    )> {
        let appearance = self.appearance_for(store, textures, group.surface, overrides);
        let key = GroupKey {
            surface: group.surface,
            two_sided: group.two_sided,
            tiled: group.tiled,
            appearance,
        };
        if self.surfaces.contains_key(&key) || self.held.is_some() {
            return None;
        }
        let texture_id = key.appearance.texture.or(key.surface)?;
        // Only a block-compressed picture gets a chain; any other is not decoded. A shift palette
        // changes a palettised picture only, so the key is the one the resolve uploads under.
        let (rsid, rs, bytes) = textures.resolve(texture_id).ok()?;
        if !matches!(
            dereth_render::PixelFormatId::from_raw(rs.format),
            dereth_render::PixelFormatId::Dxt1
                | dereth_render::PixelFormatId::Dxt2
                | dereth_render::PixelFormatId::Dxt3
                | dereth_render::PixelFormatId::Dxt4
                | dereth_render::PixelFormatId::Dxt5
        ) {
            return None;
        }
        let (texture_key, _) = super::appearance::resolved_key(rsid, &rs, false);
        if texture_key.is_uncached() || gpu.has_texture_key(texture_key) {
            return None;
        }
        #[allow(clippy::as_conversions)]
        // LINT-OK: the image scale's shift count, as its own casts elsewhere.
        let chain_key = (texture_key.raw(), self.image_scale as u32);
        if worker.has_chain(chain_key) || queued.iter().any(|(k, _, _)| *k == chain_key) {
            return None;
        }
        let clip_map = key
            .surface
            .and_then(|id| read_surface(store, id))
            .is_some_and(|s| {
                s.surface_type & dereth_render::surface::surface_type::BASE1_CLIPMAP != 0
            });
        let data = textures
            .texture_data_resolved(rsid, &rs, &bytes, clip_map, None)
            .ok()?;
        crate::mip_worker::MipWorker::needs_chain(&data).then_some((
            chain_key,
            data,
            self.image_scale,
        ))
    }
}
impl SceneDraw {
    /// One window slot: landblock fetch and generation, and — for a slot that is new rather
    /// than merely resized — dynamic-object, building, and static-object initialization.
    /// `prepared` is the block's record, mesh and objects baked off the frame
    /// ([`bake_worker`]), when they were: the build finishes them in place of baking them.
    #[allow(clippy::too_many_arguments)]
    // LINT-OK: the seventh is what was baked off the frame for the slot.
    pub(super) fn build_slot(
        &mut self,
        ws: &mut WorldState,
        store: &RetailDatStore,
        gpu: &mut Gpu,
        xi: u32,
        yi: u32,
        work: SlotWork,
        prepared: Option<Box<bake_worker::BakeDone>>,
    ) -> Result<(), WorldError> {
        let Some(slot) = ws.streamer.window.slot(xi, yi) else {
            return Ok(());
        };
        let spec = SlotSpec {
            block_x: slot.block_x,
            block_y: slot.block_y,
            lod_div: slot.lod_div,
            dir: slot.trans_dir,
        };
        let (bx, by) = (spec.block_x, spec.block_y);
        let _build = tracing::debug_span!("build_landblock", bx, by, lod = spec.lod_div).entered();
        let (lb, mesh, filled, prepared) = match prepared {
            Some(done) => {
                let done = *done;
                (
                    done.lb,
                    done.mesh,
                    done.filled,
                    Some((done.objects, done.key)),
                )
            }
            None => {
                let Some(lb) =
                    read_landblock_on(store, &self.land.region.land_defs.land_grid(), bx, by)
                else {
                    // Landblock lookup returns no record for a block the dat does not
                    // carry -- the world edge. Nothing is drawn there and nothing is an error.
                    // The block still has to hand its bake's links back, exactly as one
                    // that scrolled off the edge does.
                    if let Some(b) = self.blocks.remove(&(bx, by)) {
                        self.released_blocks.push(b);
                        self.release_departed_blocks(gpu);
                    }
                    return Ok(());
                };
                let (mesh, filled) = land::landblock_mesh(
                    &lb,
                    self.land.drawn,
                    self.land.ground.as_deref().unwrap_or(&self.land.region),
                    &self.land.table,
                    spec,
                );
                (lb, mesh, filled, None)
            }
        };
        // While the landscape streams over several frames, the block waits for the splat draw's
        // pictures it needs to be decoded off the frame, and keeps what was baked for it; all
        // but the viewer's own block while the world is drawn or the tunnel shown, which is built
        // now, as its objects are baked now.
        if self.cfg.stream_budget.is_some()
            && ((self.world_hidden && !self.tunnel_shown)
                || ws.streamer.window.viewer_block() != Some((bx, by)))
        {
            let waiting = self.land.splat_pictures_waiting(store, &mesh);
            if !waiting.is_empty() {
                if let Some((objects, key)) = prepared {
                    self.land.bakes_done.insert(
                        (bx, by),
                        bake_worker::BakeDone {
                            key,
                            lb,
                            filled,
                            mesh,
                            objects,
                            // Taken in already, as a block's whose objects are still to come.
                            physics_cells: None,
                        },
                    );
                }
                self.awaiting_pictures.insert((bx, by), waiting);
                self.want(ws, xi, yi, work);
                return Ok(());
            }
        }
        let (mesh, cell_texture, cell_keys, merge_keys, cell_splat) =
            self.land
                .surfaces(store, gpu, filled.as_ref().unwrap_or(&lb), mesh)?;
        // Kept before `set_mesh` takes the mesh.
        let side_cell_count = mesh.side_cell_count;

        // Only this bake's requests are wanted below.
        self.land.mip_worker.take_requested();
        let wants_objects = self.wants_objects(ws, xi, yi);
        let previous = self.blocks.remove(&(bx, by));
        // `previous` is either reused whole by the `SlotWork::Mesh` arm below
        // — a re-mesh is a size change, which rebuilds the terrain arrays and keeps the
        // block's objects, so its links stay taken — or thrown away, and a bake that is thrown
        // away has to give its links back before the replacement takes its own. This is the
        // *in-place* half of the same edge `release_departed_blocks` runs for a scroll, and it
        // is the one a `--scenery-radius` change and a re-bake go through.
        // **The third clause is what keeps scenery on a re-entered block.**
        // A bake taken on an outer LOD ring contains **no scenery** —
        // `dereth_world_render::scenery::generate_scenery` opens with the same full-detail
        // guard — and the empty bake must not survive the block's promotion back to
        // full detail. Without this, a block that entered the window coarse keeps its
        // scenery-free bake for the life of the session: `scenery_objects` 333 -> 0 over one
        // out-and-back walk, never recovering, while `static_objects` (which the guard does not
        // gate here) comes back every time and hides it.
        //
        // **The test is `!=`, in BOTH directions, and that is retail and not a choice.**
        // A landblock size-change notification destroys the block's objects on the
        // demotion out of full detail, and rebuilds
        // them only for a block that is at full detail with no static objects (see
        // [`SlotWork`]). A promotion-only rule breaks the invariant the full-detail guard exists to
        // state — *scenery if and only if full
        // detail* — because a block baked at 8 and demoted to 4 then carries 14 to 167 scenery
        // objects on a four-cell mesh. The two halves are one rule.
        //
        // **Declared cost.** At `scenery_radius: 2`, the only shipped configuration in
        // which a resident block can be both baking objects and on a coarse ring, this moves
        // one pixel of 307,200, 53.8 to 54.6 px from the nearest building opening, in pixel
        // differentials whose tolerances were taken over the stale bake.
        let reuse = matches!(work, SlotWork::Mesh)
            && wants_objects
            && previous
                .as_ref()
                .is_some_and(|b| b.baked && b.baked_side_cell_count == mesh.side_cell_count);
        // A bake thrown away gives its links back once the replacement has taken its own, as the
        // terrain's do below: a texture the two share is never taken to zero, freed and made
        // again. The counts are the same either way; only the peak differs.
        let previous = match previous {
            Some(b) if !reuse => {
                self.released_blocks.push(b);
                None
            }
            // **The reuse arm returns its TERRAIN links even though it keeps its
            // objects.** `generate` above has already run and taken a fresh reference for
            // every cell of the new mesh; the references the *previous* mesh took are about to
            // be dropped on the floor when `cell_keys` is replaced below. This is the one
            // release site the object half does not have, because an object bake survives
            // a re-mesh (a size change keeps it at an unchanged detail level) and a
            // *terrain* bake never does — `generate` is unconditional.
            //
            // The new references are taken **before** the old ones are returned, deliberately
            // so that a surface the two meshes share is never taken to
            // zero and re-uploaded. Retail's order is the opposite (destroy, then
            // `generate`), which costs it exactly that re-upload; the counts are identical
            // either way and only the peak differs.
            Some(mut b) => {
                self.stats.blocks_remeshed_in_place += 1;
                let keys = std::mem::take(&mut b.cell_keys);
                self.release_block_terrain(gpu, &keys);
                Some(b)
            }
            None => None,
        };
        let built = match (work, previous) {
            // A resize or a restitch keeps the block's objects — **and this arm is reachable
            // only because `reuse` above has already established that the detail level did not
            // change.** A size change does not rebuild only the terrain arrays; it is at an
            // unchanged `side_cell_count` that
            // retail's objects genuinely are untouched: no size change fires,
            // and the next visibility refresh finds the block's static objects and only
            // re-drops the scene objects' heights and re-crosses their cells.
            (SlotWork::Mesh, Some(b)) if wants_objects && b.baked => BakedObjects {
                opaque: b.opaque,
                blended: b.blended,
                degrade: b.degrade,
                env_cells: b.env_cells,
                building_views: b.building_views,
                scenery: b.scenery,
                buildings: b.buildings,
                statics: b.statics,
                sim: b.sim,
                cell_lights: b.cell_lights,
                emitters: b.emitters,
                hosts: b.hosts,
                hosts_spawned: b.hosts_spawned,
                textures_pending: false,
                textures_provisional: false,
                objects_visual: b.objects_visual,
                #[cfg(feature = "remaster")]
                remaster: b.remaster_placements,
            },
            _ if wants_objects => match prepared {
                // Baked off the frame: finished here.
                Some((objects, _)) => {
                    self.land.objects_baked.1 += 1;
                    let knobs = self.object_knobs(gpu);
                    self.land.finish_objects(
                        store,
                        gpu,
                        (&lb, bx, by),
                        objects,
                        self.cfg.cell_statics,
                        knobs,
                    )?
                }
                None => {
                    self.land.objects_baked.0 += 1;
                    let scenery_shift: Option<&dyn Fn(f32, f32, f32) -> f32> = None;
                    self.land.bake(
                        store,
                        gpu,
                        &lb,
                        &mesh,
                        bx,
                        by,
                        self.cfg.cell_statics,
                        self.cfg.part_degrades,
                        self.cfg.degrade_levels,
                        self.cfg.static_billboards,
                        self.cfg.lod_object_guard,
                        scenery_shift,
                    )?
                }
            },
            _ => BakedObjects::default(),
        };

        // A bake that left a texture's mip chain to the worker is handed back whole: its links go
        // back, the block is kept for now as terrain alone -- the state an outer-ring block is
        // in -- and it is queued to bake again once every chain it asked for is done. See
        // [`crate::mip_worker`].
        let (built, baked) = if built.textures_pending {
            let (outside, inside) = Self::baked_texture_slots(&built);
            for (slot, from_look) in outside.into_iter().chain(inside) {
                self.release_look_texture(gpu, slot, from_look);
            }
            let waiting = self.land.mip_worker.take_requested();
            self.awaiting.insert((bx, by), waiting);
            self.pending.insert((bx, by), SlotWork::Full);
            (BakedObjects::default(), false)
        } else {
            // A bake that drew some pictures by their provisional textures is kept and drawn,
            // and queued to bake again once their chains are done, when each takes its chain.
            // Not a block still loading: the portal tunnel does not wait for it.
            if built.textures_provisional {
                let waiting = self.land.mip_worker.take_requested();
                self.awaiting.insert((bx, by), waiting);
                self.pending.insert((bx, by), SlotWork::Full);
                self.upgrading.insert((bx, by));
                // The viewer's own block is baked again on the frame: its rooms are made off it
                // meanwhile.
                if ws.streamer.window.viewer_block() == Some((bx, by)) {
                    if let Some(from) = self.current_bake_from() {
                        self.ask_arrival_rooms((bx, by), from);
                    }
                }
            }
            (built, wants_objects)
        };
        ws.streamer.window.set_mesh(xi, yi, SlotMesh::new(mesh));
        self.stats.blocks_built += 1;
        self.blocks.insert(
            (bx, by),
            BlockDraw {
                origin: ws.streamer.window.block_frame_origin(xi, yi),
                terrain: lb.grid_terrain().into(),
                cell_texture,
                // The references `generate` just took, so that whichever of the
                // two release sites this block eventually leaves through can give them back.
                cell_keys,
                merge_keys,
                cell_splat,
                opaque: built.opaque,
                blended: built.blended,
                degrade: built.degrade,
                // A block re-meshed by an LOD change keeps its batches and its placements, so
                // it also keeps its assembly; a freshly baked one has none yet. Either way the
                // next `refresh_degrade_levels` is what fills it, and it runs before any draw.
                degrade_assembled: false,
                levels_chosen: None,
                levels_serial: 0,
                env_cells: built.env_cells,
                cells_serial: super::next_cells_serial(),
                building_views: built.building_views,
                baked,
                // What the bake above was taken at, so the next `SlotWork::Mesh`
                // can tell a re-stitch from a change of detail level.
                baked_side_cell_count: side_cell_count,
                scenery: built.scenery,
                buildings: built.buildings,
                statics: built.statics,
                sim: built.sim,
                cell_lights: built.cell_lights,
                emitters: built.emitters,
                // Spawned on the next `sync_objects`; a `MotionDriver` needs the shared store.
                hosts: built.hosts,
                hosts_spawned: built.hosts_spawned,
                objects_visual: built.objects_visual,
                #[cfg(feature = "remaster")]
                remaster_generation: next_remaster_generation(),
                #[cfg(feature = "remaster")]
                remaster_placements: built.remaster,
            },
        );
        self.release_departed_blocks(gpu);
        Ok(())
    }

    // The residency window and the viewpoint belong to
    // [`dereth_client_runtime::world_stream::WorldStreamer`]: the `LandblockWindow` and the viewer's
    // cell index live on it, and so do the nine reads below. These are the scene's call
    // sites; `recenter`'s one presentation act -- handing the window's `SlotAction`s to the
    // bake queue -- is done here, which is why it is the one that does not simply forward.

    /// Whether the window holds `block` with its static objects: only then may the server's
    /// objects enter it. A block it holds beyond the scenery radius grows none, and an object put
    /// down there would stand on whatever lies under its missing statics and keep that spot when
    /// they come.
    pub(super) fn has_its_statics(&self, block: (i32, i32)) -> bool {
        self.blocks.get(&block).is_some_and(|b| b.baked)
    }

    /// Draw the rooms the body's land holds, and no others, as the game draws only the rooms it
    /// holds: on a change of the rooms held (the player's room and the rooms it sees, a block's
    /// buildings' rooms let go in a dungeon and taken back on leaving it), or of a block's build.
    ///
    /// A room the land no longer holds is taken out of its block's drawing with its lights, its
    /// statics' placements and what they play, and kept a while ([`KeptDraws`]); one it holds that
    /// no block draws is put in, taken back from those kept or made on the frame, its statics given
    /// their bodies and their scripts played, and its house barrier written. A block the land is
    /// still taking its rooms in for, made off the frame, is left as its bake made it until the
    /// land has them.
    pub(super) fn hold_the_rooms_held(
        &mut self,
        ws: &mut WorldState,
        store: &RetailDatStore,
        gpu: &mut Gpu,
    ) -> Result<(), WorldError> {
        let Some(land) = ws.character.as_ref().map(|c| Arc::clone(c.land())) else {
            return Ok(());
        };
        self.trim_kept_rooms(ws.last_object_time, gpu);
        self.take_rooms_made_ahead(&land);
        self.draw_rooms_ahead(store, gpu, ws.last_object_time)?;
        let key = self.rooms_check_key(&land);
        if self.rooms_checked == Some(key) {
            self.rooms_statics_made(&land);
            return Ok(());
        }
        // In the order of their numbers, so that every load makes and draws them in the same order.
        let held: BTreeSet<u32> = land.held_rooms().into_iter().map(|c| c.0).collect();
        // The rooms no longer held, out of their blocks and kept.
        let now = ws.last_object_time;
        // The rooms put in and taken out, by block.
        // ORDER-OK: the sets are only ever asked whether they hold a room.
        let mut changed: BTreeMap<(i32, i32), HashSet<u32>> = BTreeMap::new();
        let keys: Vec<(i32, i32)> = self.blocks.keys().copied().collect();
        for k in &keys {
            let Some(id) = block_landblock(*k) else {
                continue;
            };
            let Some(b) = self.blocks.get_mut(k) else {
                continue;
            };
            if b.baked && !land.rooms_settled(id) {
                continue;
            }
            let dead: Vec<CellId> = b
                .env_cells
                .iter()
                .map(|c| c.id)
                .filter(|c| !held.contains(&c.0))
                .collect();
            for room in dead {
                if let Some(r) = take_room_out(b, room) {
                    self.stats.rooms_undrawn += 1;
                    self.kept_rooms.keep(room.0, *k, r, now);
                    changed.entry(*k).or_default().insert(room.0);
                }
            }
        }
        self.free_evicted_rooms(gpu);
        // The rooms held that no block draws: kept, or made now.
        let drawn: HashSet<u32> = self
            .blocks
            .values()
            .flat_map(|b| b.env_cells.iter().map(|c| c.id.0))
            .collect();
        let mut put_in = false;
        let mut wanted: BTreeMap<(i32, i32), Vec<CellId>> = BTreeMap::new();
        for id in &held {
            if drawn.contains(id) {
                continue;
            }
            let c = CellId(*id);
            let block = c.landblock().0;
            let k = (i32::from(block >> 8), i32::from(block & 0xFF));
            if self.pending.contains_key(&k) || !self.blocks.contains_key(&k) {
                continue;
            }
            wanted.entry(k).or_default().push(c);
        }
        for (k, rooms) in wanted {
            let mut made_now = Vec::new();
            let mut back = Vec::new();
            for room in rooms {
                if let Some(r) = self.ready_draws.take(room.0) {
                    self.stats.rooms_drawn_made_ahead += r.draws.len() as u64;
                    back.push(r);
                    continue;
                }
                // Made ahead and not yet made ready to draw: made ready now, from what the
                // thread made, rather than made again.
                if let Some(r) = self.draw_one_made_ahead(store, gpu, room.0)? {
                    self.stats.rooms_drawn_made_ahead += r.draws.len() as u64;
                    back.push(r);
                    continue;
                }
                match self.kept_rooms.take(room.0) {
                    Some(r) => {
                        self.stats.rooms_drawn_back += r.draws.len() as u64;
                        back.push(r);
                    }
                    None => made_now.push(room),
                }
            }
            if !made_now.is_empty() {
                if let Some(r) = self.make_rooms(store, gpu, k, &made_now)? {
                    self.stats.rooms_held_for_the_player += r.draws.len() as u64;
                    back.push(r);
                }
            }
            let rooms = changed.entry(k).or_default();
            for r in back {
                rooms.extend(r.draws.iter().map(|d| d.id.0));
                self.put_rooms_in(ws, store, k, r);
                put_in = true;
            }
        }
        for (k, rooms) in &changed {
            self.draw_what_reaches_into(store, &*land, *k, rooms);
        }
        // A block whose statics were not made yet makes them now, the rooms put in among them.
        if put_in {
            self.init_cell_statics(ws, store);
            self.init_cell_restrictions(ws);
        }
        self.stats.rooms_kept = self.kept_rooms.len();
        self.rooms_checked = Some(self.rooms_check_key(&land));
        // What stood in the world already and reaches into the rooms taken in.
        if let Some(c) = ws.character.as_mut() {
            c.world.register_in_cells_come_in();
        }
        self.rooms_statics_made(&land);
        self.ask_rooms_ahead(ws, store, &land);
        Ok(())
    }

    /// A share of the rooms made ahead made ready to draw on this frame, a few a frame
    /// ([`ROOMS_DRAWN_AHEAD_A_FRAME`]), so the step that takes them in only puts them in: the
    /// same work, spread over the frames before the step.
    fn draw_rooms_ahead(
        &mut self,
        store: &RetailDatStore,
        gpu: &mut Gpu,
        now: f64,
    ) -> Result<(), WorldError> {
        for _ in 0..ROOMS_DRAWN_AHEAD_A_FRAME {
            let Some(id) = self.made_ahead.first() else {
                break;
            };
            let block = CellId(id).landblock().0;
            let k = (i32::from(block >> 8), i32::from(block & 0xFF));
            if let Some(out) = self.draw_one_made_ahead(store, gpu, id)? {
                self.stats.rooms_made_ahead_on_frames += out.draws.len() as u64;
                self.ready_draws.keep(id, k, out, now);
            }
        }
        if self.made_ahead.first().is_none() {
            self.ahead_pictures.clear();
        }
        self.free_evicted_rooms(gpu);
        Ok(())
    }

    /// Room `id`, made ahead, made ready to draw from what the rooms-ahead thread made; `None`
    /// where none was made ahead for it, or what was made no longer fits (another land's, or its
    /// block not in the scene).
    fn draw_one_made_ahead(
        &mut self,
        store: &RetailDatStore,
        gpu: &mut Gpu,
        id: u32,
    ) -> Result<Option<RoomsOut>, WorldError> {
        let Some((f, d, r, light, knobs)) = self.made_ahead.take(id) else {
            return Ok(None);
        };
        let from = self.current_bake_from();
        if !from.as_ref().is_some_and(|from| Arc::ptr_eq(&f, from)) {
            return Ok(None);
        }
        let block = d.id.landblock().0;
        let k = (i32::from(block >> 8), i32::from(block & 0xFF));
        if !self.blocks.contains_key(&k) {
            return Ok(None);
        }
        let ready = ReadyRooms::from_rooms(light, knobs, vec![r]);
        self.make_rooms_from(store, gpu, k, d.id.landblock(), vec![d], Some(ready))
    }

    /// What the rooms-ahead thread has made, taken: each room's mesh kept for the step that takes
    /// it in, and its geometry handed to the body's land.
    fn take_rooms_made_ahead(&mut self, land: &dereth_world_data::land_source::DatLandSource) {
        let Some(worker) = self.land.rooms_ahead.as_ref() else {
            return;
        };
        for made in worker.take() {
            self.keep_made_ahead(land, made);
        }
    }

    fn keep_made_ahead(
        &mut self,
        land: &dereth_world_data::land_source::DatLandSource,
        (asked, from, pictures, rooms, light, knobs): bake_worker::RoomsAheadMade,
    ) {
        self.rooms_ahead_answered = self.rooms_ahead_answered.max(asked);
        for (picture, t) in pictures {
            self.ahead_pictures.insert(picture, Arc::new(t));
        }
        land.offer_rooms_ahead(
            rooms
                .iter()
                .map(|(d, g, _)| (d.id.0, Arc::clone(g)))
                .collect(),
        );
        for (d, _, r) in rooms {
            self.made_ahead
                .keep(d.id.0, (Arc::clone(&from), d, r, light.clone(), knobs));
        }
    }

    /// Ask the rooms-ahead thread for the rooms the player may step into next: the rooms each
    /// neighbour of the player's room sees, and the neighbour, that are not held, kept or made
    /// ahead already. Asked again on each change of the player's room.
    fn ask_rooms_ahead(
        &mut self,
        ws: &WorldState,
        store: &RetailDatStore,
        land: &dereth_world_data::land_source::DatLandSource,
    ) {
        if !self.cfg.rooms_made_ahead || !land.rooms_by_sight() || self.land.objects.is_some() {
            return;
        }
        let Some(cell) = ws.character.as_ref().map(|c| c.position().cell) else {
            return;
        };
        if cell.0 & 0xFFFF < 0x100 || self.rooms_ahead_for == Some(cell) {
            return;
        }
        let Some(own) = dereth_physics::LandSource::env_cell(land, cell) else {
            return;
        };
        self.rooms_ahead_for = Some(cell);
        self.rooms_ahead_next.clear();
        let base = cell.0 & 0xFFFF_0000;
        let mut wanted: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
        for p in &own.portals {
            if p.other_cell_id == 0xFFFF_FFFF {
                continue;
            }
            let next = if p.other_cell_id <= 0xFFFF {
                base | p.other_cell_id
            } else {
                p.other_cell_id
            };
            self.rooms_ahead_next.insert(next);
            wanted.insert(next);
            if let Some(g) = dereth_physics::LandSource::env_cell(land, CellId(next)) {
                wanted.extend(g.stab_list.iter().map(|c| c.0));
            }
        }
        let drawn: HashSet<u32> = self
            .blocks
            .values()
            .flat_map(|b| b.env_cells.iter().map(|c| c.id.0))
            .collect();
        // A kept drawing the next step may want is kept afresh: otherwise its time can run out
        // before the step, and it is made again on the step's frame.
        for k in &wanted {
            self.kept_rooms.keep_afresh(*k, ws.last_object_time);
        }
        let rooms: Vec<CellId> = wanted
            .into_iter()
            // A room the land still keeps is read, not drawn: its drawing is made ahead too.
            .filter(|k| {
                !drawn.contains(k)
                    && !self.kept_rooms.holds(*k)
                    && !self.ready_draws.holds(*k)
                    && !self.made_ahead.holds(*k)
            })
            .map(CellId)
            .collect();
        if rooms.is_empty() {
            return;
        }
        if self.land.rooms_ahead.is_none() && !self.land.rooms_ahead_failed {
            self.land.rooms_ahead = bake_worker::RoomsAheadWorker::start();
            self.land.rooms_ahead_failed = self.land.rooms_ahead.is_none();
        }
        let knobs = ObjectKnobs {
            part_degrades: self.cfg.part_degrades,
            degrade_levels: self.cfg.degrade_levels,
            static_billboards: self.cfg.static_billboards,
            lod_object_guard: self.cfg.lod_object_guard,
        };
        let from = self.bake_from(store, knobs);
        let mut known = self.land.bake.pictures_known();
        known.extend(self.ahead_pictures.keys().cloned());
        if let Some(worker) = self.land.rooms_ahead.as_ref() {
            let block = cell.landblock().0;
            self.stats.rooms_asked_ahead += 1;
            worker.ask(
                (i32::from(block >> 8), i32::from(block & 0xFF)),
                rooms,
                from,
                self.stats.rooms_asked_ahead,
                Arc::new(known),
            );
        }
    }

    /// A step into a room next to the one the rooms ahead were asked for, taken before the
    /// rooms-ahead thread answered, waits for its answer: otherwise the land reads those rooms and
    /// the frame makes them again beside the thread, which was making the same rooms (on a slow
    /// machine one step's frame made a hundred rooms so, for nearly two seconds). The thread is
    /// partway through them, so the wait is never longer than the frame's own making.
    pub(super) fn wait_for_the_steps_rooms(&mut self, ws: &WorldState) {
        if self.rooms_ahead_answered >= self.stats.rooms_asked_ahead {
            return;
        }
        let Some(cell) = ws.character.as_ref().map(|c| c.position().cell) else {
            return;
        };
        if self.rooms_ahead_for == Some(cell) || !self.rooms_ahead_next.contains(&cell.0) {
            return;
        }
        self.stats.steps_waited_for_rooms_ahead += 1;
        self.wait_for_rooms_made_ahead(ws);
    }

    /// Wait for the rooms-ahead thread to make what it was asked for last, and take it: for a
    /// caller that must know the rooms are there before the player steps (the tests).
    pub fn wait_for_rooms_made_ahead(&mut self, ws: &WorldState) {
        let Some(land) = ws.character.as_ref().map(|c| Arc::clone(c.land())) else {
            return;
        };
        self.take_rooms_made_ahead(&land);
        // The ask made last always runs; one it took the place of never answers.
        while self.rooms_ahead_answered < self.stats.rooms_asked_ahead {
            let Some(made) = self.land.rooms_ahead.as_ref().and_then(|w| w.wait()) else {
                return;
            };
            self.keep_made_ahead(&land, made);
        }
    }

    /// The rooms the land took in that wait for their static objects have them once their block
    /// draws them with its statics made, or where no block of the scene could make any.
    fn rooms_statics_made(&self, land: &dereth_world_data::land_source::DatLandSource) {
        let ahead = land.rooms_ahead();
        if ahead.is_empty() {
            return;
        }
        let made: Vec<CellId> = ahead
            .into_iter()
            .filter(|r| {
                let block = r.landblock().0;
                let k = (i32::from(block >> 8), i32::from(block & 0xFF));
                match self.blocks.get(&k) {
                    None => !self.pending.contains_key(&k),
                    Some(b) => {
                        (b.sim.statics_registered || !self.cfg.cell_statics)
                            && b.env_cells.iter().any(|c| c.id == *r)
                    }
                }
            })
            .collect();
        land.statics_made_for(&made);
    }

    /// What [`Self::hold_the_rooms_held`] last looked at: the land's rooms held, and the blocks
    /// and their builds.
    fn rooms_check_key(
        &self,
        land: &dereth_world_data::land_source::DatLandSource,
    ) -> (u64, u64, usize) {
        (land.held_serial(), self.rooms_drawn(), self.blocks.len())
    }

    /// The rooms the blocks draw, as one number: another once a block is built, or a room is put
    /// in or taken out.
    pub(super) fn rooms_drawn(&self) -> u64 {
        self.blocks
            .values()
            .fold(0u64, |a, b| a.wrapping_mul(31).wrapping_add(b.cells_serial))
    }

    /// Whether [`Self::hold_the_rooms_held`] has rooms to put in or take out on this frame yet.
    pub(super) fn rooms_to_change(&self, ws: &WorldState) -> bool {
        ws.character
            .as_ref()
            .is_some_and(|c| self.rooms_checked != Some(self.rooms_check_key(c.land())))
    }

    /// Rooms `rooms` of block `k` made on the frame, as a bake of the block would make them, its
    /// pictures made now. `None` for a block the files do not hold.
    fn make_rooms(
        &mut self,
        store: &RetailDatStore,
        gpu: &mut Gpu,
        k: (i32, i32),
        rooms: &[CellId],
    ) -> Result<Option<RoomsOut>, WorldError> {
        let Some(block) = block_landblock(k) else {
            return Ok(None);
        };
        // The rooms made ahead, from what the frame would make them from now, with their meshes;
        // the rest read and made on the frame.
        let from = self.current_bake_from();
        let mut ahead = Vec::new();
        let mut light = None;
        let mut knobs = None;
        let mut picked: Vec<dereth_world_data::env_cells::DecodedCell> = Vec::new();
        for c in rooms {
            match self.made_ahead.take(c.0) {
                Some((f, d, r, l, kn))
                    if from.as_ref().is_some_and(|from| Arc::ptr_eq(&f, from)) =>
                {
                    light = l;
                    knobs = kn;
                    ahead.push((d, r));
                }
                _ => {
                    if let Some(d) = self.land.cells.load_cell(store, *c) {
                        picked.push(d);
                    }
                }
            }
        }
        let made_ahead = if ahead.is_empty() {
            None
        } else {
            self.stats.rooms_taken_made_ahead += ahead.len() as u64;
            let (cells, ready): (Vec<_>, Vec<_>) = ahead.into_iter().unzip();
            Some((cells, ReadyRooms::from_rooms(light, knobs, ready)))
        };
        let mut out: Option<RoomsOut> = None;
        if let Some((cells, ready)) = made_ahead {
            out = self.make_rooms_from(store, gpu, k, block, cells, Some(ready))?;
        }
        if picked.is_empty() {
            return Ok(out);
        }
        let more = self.make_rooms_from(store, gpu, k, block, picked, None)?;
        Ok(match (out, more) {
            (Some(mut a), Some(b)) => {
                a.append(b);
                Some(a)
            }
            (a, b) => a.or(b),
        })
    }

    /// Rooms `picked` of block `k` made on the frame, their meshes taken from `ready` where they
    /// were made ahead.
    fn make_rooms_from(
        &mut self,
        store: &RetailDatStore,
        gpu: &mut Gpu,
        k: (i32, i32),
        block: dereth_primitives::LandblockId,
        picked: Vec<dereth_world_data::env_cells::DecodedCell>,
        ready: Option<ReadyRooms>,
    ) -> Result<Option<RoomsOut>, WorldError> {
        let Some(lb) = read_landblock_on(store, &self.land.region.land_defs.land_grid(), k.0, k.1)
        else {
            return Ok(None);
        };
        let info = dereth_client_runtime::world_build::read_lbi(store, k.0, k.1);
        let shell_list = info.as_ref().map_or(&[][..], |i| &i.buildings[..]);
        let shells: Vec<bool> = shell_list
            .iter()
            .map(|b| {
                self.land
                    .objects
                    .as_ref()
                    .is_some_and(|l| l.takes(b.id, true))
            })
            .collect();
        // Made whole on the frame: there is no bake of the block to queue again for pictures
        // still being made. The pictures made ahead for these rooms are taken rather than made.
        let defer = std::mem::replace(&mut self.land.defer_mips, false);
        // Pictures made ahead bring their chains, which the worker keeps for the upload to take.
        self.land.chains_kept = ready.is_some();
        self.land.bake.prefetched.clear();
        if ready.is_some() {
            for (picture, t) in &self.ahead_pictures {
                if let Some((key, chain)) = &t.chain {
                    self.land.mip_worker.offer(*key, Arc::clone(chain));
                }
                self.land
                    .bake
                    .prefetched
                    .insert(picture.clone(), Arc::clone(t));
            }
        }
        let (mut emitters, mut restrictions) = (Vec::new(), Vec::new());
        let made = self.land.bake_env_cells(
            store,
            gpu,
            (block.0, &lb, Some(picked), ready),
            (shell_list, &shells),
            None,
            self.cfg.cell_statics,
            self.cfg.part_degrades,
            self.cfg.degrade_levels,
            self.cfg.static_billboards,
            &mut emitters,
            &mut restrictions,
        );
        self.land.defer_mips = defer;
        self.land.chains_kept = false;
        self.land.bake.prefetched.clear();
        self.land.bake.forget_provisional();
        if let Some(look) = self.land.objects.as_mut() {
            look.cache.forget_provisional();
        }
        let (draws, statics, lights) = made?;
        Ok(Some(RoomsOut {
            draws,
            lights,
            statics,
            emitters,
            restrictions,
        }))
    }

    /// Rooms `r` put into block `k`'s drawing, their statics given bodies and their house
    /// barriers written in the body's world.
    fn put_rooms_in(
        &mut self,
        ws: &mut WorldState,
        store: &RetailDatStore,
        k: (i32, i32),
        r: RoomsOut,
    ) {
        let Some(b) = self.blocks.get_mut(&k) else {
            let mut gone = vec![r];
            self.release_rooms(&mut gone);
            return;
        };
        let RoomsOut {
            mut draws,
            lights,
            statics,
            emitters,
            restrictions,
        } = r;
        let first_static = b.sim.cell_statics.len();
        let first_emitter = b.emitters.len();
        b.sim.cell_statics.extend(statics);
        for mut e in emitters {
            if let crate::particles::StaticSlot::Cell(i) = e.slot {
                e.slot = crate::particles::StaticSlot::Cell(first_static + i);
            }
            e.body = None;
            b.emitters.push(e);
        }
        // Their statics' drawn buffers put together at the levels their placements stand at.
        // The block's levels chosen next put together only the rooms whose levels change, so a
        // room made since, whose statics all stand at the level they were made at, would
        // otherwise draw none of the statics that degrade.
        for d in &mut draws {
            assemble_batches(&mut d.statics, &d.degrade);
            assemble_batches(&mut d.statics_blended, &d.degrade);
        }
        b.env_cells.extend(draws);
        b.cell_lights.extend(lights);
        b.sim.cell_restrictions.extend(restrictions.iter().copied());
        b.cells_serial = super::next_cells_serial();
        b.levels_chosen = None;
        #[cfg(feature = "remaster")]
        {
            b.remaster_generation = next_remaster_generation();
        }
        // The body's world: their statics' bodies and their house barriers.
        let WorldState {
            character,
            cell_static_objects,
            ..
        } = ws;
        let Some(c) = character.as_mut() else {
            return;
        };
        if self.cfg.cell_statics && b.sim.statics_registered {
            cell_static_objects.mesh_collision = self.cfg.mesh_collision;
            let bodies =
                cell_static_objects.init(store, &mut c.world, &b.sim.cell_statics[first_static..]);
            for e in &mut b.emitters[first_emitter..] {
                if let crate::particles::StaticSlot::Cell(i) = e.slot {
                    e.body = bodies.get(i - first_static).copied().flatten();
                }
            }
        }
        if b.sim.restrictions_registered {
            for &(cell, obj) in &restrictions {
                c.world.set_cell_restriction(cell, Some(obj));
            }
        }
        // What their statics play, brought to life now where the block's are already (else at
        // the next object sync, with the block's).
        if b.hosts_spawned >= first_emitter {
            if let Some(assets) = ws.anim_assets.as_ref() {
                b.hosts_spawned = b.emitters.len();
                let assets: Arc<dyn dereth_animation::data::AnimAssets> = Arc::clone(assets) as _;
                #[allow(clippy::cast_precision_loss)] // a block index, 0..=254
                let origin = (
                    k.0 as f32 * dereth_terrain::consts::BLOCK_LENGTH,
                    k.1 as f32 * dereth_terrain::consts::BLOCK_LENGTH,
                );
                for slot in first_emitter..b.emitters.len() {
                    if let Some(host) = crate::particles::EmitterHost::spawn(
                        &assets,
                        &b.emitters[slot],
                        slot,
                        origin,
                    ) {
                        b.hosts.push(host);
                    }
                }
            }
        }
    }

    /// Have the rooms of block `k` draw every static that reaches into them, now that the rooms
    /// `changed` have been put in or taken out: the game finds the cells an object is in again
    /// when it sets up the object's room, and when a cell the object was in, or could not be put
    /// in, comes or goes. The search is made again for each static of those rooms, one made ahead
    /// having been searched for without the rooms around it, and for each whose last search came
    /// to one of them, which may have come to others through it.
    fn draw_what_reaches_into(
        &mut self,
        store: &RetailDatStore,
        land: &dyn dereth_physics::LandSource,
        k: (i32, i32),
        // ORDER-OK: only ever asked whether it holds a room.
        changed: &HashSet<u32>,
    ) {
        let Some(b) = self.blocks.get_mut(&k) else {
            return;
        };
        if changed.is_empty() {
            return;
        }
        // ORDER-OK: a lookup by cell id.
        let index: HashMap<u32, usize> = b
            .env_cells
            .iter()
            .enumerate()
            .map(|(i, c)| (c.id.0, i))
            .collect();
        // Each of the block's room statics as its room and its place among that room's.
        // ORDER-OK: a count by cell id, only ever looked up.
        let mut counted: HashMap<u32, usize> = HashMap::new();
        let places: Vec<(Option<usize>, usize)> = b
            .sim
            .cell_statics
            .iter()
            .map(|s| {
                let n = counted.entry(s.cell.0).or_default();
                *n += 1;
                (index.get(&s.cell.0).copied(), *n - 1)
            })
            .collect();
        for (s, &(room, nth)) in b.sim.cell_statics.iter().zip(&places) {
            let Some(reaches) = room.and_then(|r| b.env_cells[r].objects.reaches.get_mut(nth))
            else {
                continue;
            };
            if changed.contains(&s.cell.0) || reaches.iter().any(|c| changed.contains(&c.0)) {
                *reaches =
                    super::land::static_reaches(&mut self.land.static_geometry, store, land, s);
            }
        }
        super::land::hand_out_parts(&mut b.env_cells);
        for e in b.emitters.iter_mut().filter(|e| e.animated) {
            let crate::particles::StaticSlot::Cell(i) = e.slot else {
                continue;
            };
            let Some(&(Some(room), nth)) = places.get(i) else {
                continue;
            };
            if let Some(reaches) = b.env_cells[room].objects.reaches.get(nth) {
                e.shadows = super::land::drawn_by(reaches, |c| index.contains_key(&c.0));
            }
        }
    }

    /// Free the kept rooms past what is kept: their pictures' links given back.
    fn trim_kept_rooms(&mut self, now: f64, gpu: &mut Gpu) {
        self.kept_rooms.use_time(now);
        self.free_evicted_rooms(gpu);
    }

    /// The rooms [`KeptDraws`] has let go of, their pictures' links given back.
    fn free_evicted_rooms(&mut self, gpu: &mut Gpu) {
        let mut gone = self.kept_rooms.take_evicted();
        gone.extend(self.ready_draws.take_evicted());
        if gone.is_empty() {
            return;
        }
        // A room the next step may want can be among them: what is made ahead is asked again.
        self.rooms_ahead_for = None;
        self.release_rooms_on(gpu, &mut gone);
    }

    /// Give back the links of every room kept: the scene's drawing goes.
    pub(super) fn release_kept_rooms(&mut self, gpu: &mut Gpu) {
        let mut gone = self.kept_rooms.take_all();
        gone.extend(self.ready_draws.take_all());
        self.release_rooms_on(gpu, &mut gone);
    }

    fn release_rooms_on(&mut self, gpu: &mut Gpu, gone: &mut Vec<RoomsOut>) {
        let draws: Vec<EnvCellDraw> = gone.drain(..).flat_map(|r| r.draws).collect();
        let (_, inside) = Self::slots_of(&[], &[], &draws);
        for (slot, from_look) in inside {
            self.stats.block_texture_releases += 1;
            if self.release_look_texture(gpu, slot, from_look) {
                self.stats.block_textures_freed += 1;
            }
        }
    }

    /// Rooms put in for a block no longer there go with the next release.
    fn release_rooms(&mut self, gone: &mut Vec<RoomsOut>) {
        self.kept_rooms.evicted.append(gone);
    }

    pub(super) fn wants_objects(&self, ws: &WorldState, xi: u32, yi: u32) -> bool {
        ws.streamer
            .wants_objects(xi, yi, self.cfg.land_radius, self.cfg.scenery_radius)
    }

    /// Queue `work` for the block in window slot `(xi, yi)`. A full build already covers a
    /// re-mesh, so `Full` is never downgraded.
    pub(super) fn want(&mut self, ws: &WorldState, xi: u32, yi: u32, work: SlotWork) {
        let Some(slot) = ws.streamer.window.slot(xi, yi) else {
            return;
        };
        self.pending
            .entry((slot.block_x, slot.block_y))
            .and_modify(|w| {
                if work == SlotWork::Full {
                    *w = SlotWork::Full;
                }
            })
            .or_insert(work);
    }

    /// The window slot currently holding `block`, if it is still in the window.
    pub(super) fn slot_of_block(
        &self,
        ws: &WorldState,
        (bx, by): (i32, i32),
    ) -> Option<(u32, u32)> {
        let (vx, vy) = ws.streamer.window.viewer_block()?;
        #[allow(clippy::cast_possible_wrap)]
        // LINT-OK: the window radius, at most 25. Not a float conversion.
        let r = ws.streamer.window.mid_radius() as i32;
        let (xi, yi) = (
            u32::try_from(bx - vx + r).ok()?,
            u32::try_from(by - vy + r).ok()?,
        );
        let slot = ws.streamer.window.slot(xi, yi)?;
        ((slot.block_x, slot.block_y) == (bx, by)).then_some((xi, yi))
    }

    /// Whether a block the player can reach -- one inside the scenery radius, where
    /// objects, interiors and their collision live, or in a dungeon the player's own block alone
    /// ([`WorldState::holds_the_tunnel`]) -- is still waiting to be built. The portal tunnel is
    /// held while this is true; blocks further out may keep streaming in after it ends.
    #[must_use]
    pub fn loading_near_viewer(&self, ws: &WorldState) -> bool {
        self.pending
            .keys()
            .filter(|b| !self.upgrading.contains(b))
            .filter_map(|&b| self.slot_of_block(ws, b))
            .any(|(xi, yi)| {
                ws.holds_the_tunnel(xi, yi, self.cfg.land_radius, self.cfg.scenery_radius)
            })
    }

    pub(super) fn recenter(&mut self, ws: &mut WorldState) -> RenderSpace {
        let (space, actions) = world_step::recenter(ws, &self.cfg);
        // `Some` only on the path that actually scrolled the window. `queue` derives its
        // departed set from the actions it is handed, so handing it an empty list would
        // release every resident block -- which is why the streamer distinguishes "no
        // actions" from "did not scroll".
        if let Some(actions) = actions {
            self.queue(ws, &actions);
        }
        space
    }

    /// How many surfaces of the blocks' objects have been resolved with a picture decoded off
    /// the frame, for the tests.
    #[must_use]
    pub fn pictures_decoded_off_frame(&self) -> u64 {
        self.land.bake.prefetched_used
    }

    /// How many of the splat draw's pictures have been decoded on the frame, and how many off
    /// it, for the tests.
    #[must_use]
    pub fn splat_pictures_decoded(&self) -> (u64, u64) {
        self.land.pictures_decoded
    }

    /// How many blocks currently have geometry, for the tests.
    #[must_use]
    pub fn resident_blocks(&self) -> usize {
        self.blocks.len()
    }

    /// A digest of every resident block's baked objects, for the tests that compare two bakes:
    /// each batch's surface, its vertices and which placement and level each run of them is,
    /// each degrading placement's centre, and each interior cell's meshes and statics, block by
    /// block. The pictures' device slots are left out, since two devices number them as they
    /// come, and so are the colors the static-light burn writes over a cell's vertices, which
    /// follow the lights resident when the scene was last updated.
    #[must_use]
    pub fn baked_objects_digest(&self) -> u64 {
        use std::hash::{Hash as _, Hasher as _};
        let mut h = std::hash::DefaultHasher::new();
        for (block, b) in &self.blocks {
            block.hash(&mut h);
            b.baked.hash(&mut h);
            for batch in b.opaque.iter().chain(&b.blended) {
                batch.key.hash(&mut h);
                batch.texture.is_some().hash(&mut h);
                batch.surface_type.hash(&mut h);
                batch.building_pass.hash(&mut h);
                batch.alpha_ref.hash(&mut h);
                batch.vertices.hash(&mut h);
                for c in &batch.chunks {
                    (c.placement, c.level, c.start, c.end, c.part).hash(&mut h);
                }
            }
            for p in &b.degrade {
                for v in [p.centre.x, p.centre.y, p.centre.z, p.scale_z] {
                    v.to_bits().hash(&mut h);
                }
            }
            for c in &b.env_cells {
                c.id.hash(&mut h);
                c.own_light.hash(&mut h);
                for batch in c.statics.iter().chain(&c.statics_blended) {
                    batch.key.hash(&mut h);
                    batch.texture.is_some().hash(&mut h);
                    batch.surface_type.hash(&mut h);
                    batch.alpha_ref.hash(&mut h);
                    batch.vertices.hash(&mut h);
                    for k in &batch.chunks {
                        (k.placement, k.level, k.start, k.end, k.part).hash(&mut h);
                    }
                }
                for p in &c.objects.parts {
                    (p.object, p.setup, p.placement).hash(&mut h);
                }
                c.degrade.len().hash(&mut h);
                for m in &c.meshes {
                    m.key.hash(&mut h);
                    m.texture.is_some().hash(&mut h);
                    m.surface_type.hash(&mut h);
                    m.surface.hash(&mut h);
                    m.alpha_ref.hash(&mut h);
                    for v in m.vertices.as_chunks::<OBJECT_VERTEX_STRIDE>().0 {
                        if c.own_light {
                            v.hash(&mut h);
                        } else {
                            v[..OBJECT_DIFFUSE_OFFSET].hash(&mut h);
                            v[VERTEX_ALPHA_BYTE..].hash(&mut h);
                        }
                    }
                }
            }
        }
        h.finish()
    }

    // -----------------------------------------------------------------------------------
    // **Queue instrumentation.** The six queues this scene defers to a later frame phase.
    // Every one is drained inside `App::frame`, so a settled frame reads zero; a length that
    // never comes back down is a drain that stopped running — which on
    // [`Self::released_blocks`] or [`Self::released_interiors`] is a landblock's bake and
    // interior cells never being handed back at all, i.e. exactly the growth
    // the frame-state latch exists to prevent.
    //
    // Reported one queue at a time rather than as a sum because they fail for six different
    // reasons and a growth station has to name which drain stopped.
    // -----------------------------------------------------------------------------------

    /// What making the server objects' mip chains has counted
    /// ([`crate::mip_worker::Chains::Kept`]).
    #[must_use]
    pub fn kept_chain_stats(&self) -> crate::mip_worker::KeptChainStats {
        self.land.mip_worker.kept_stats()
    }

    /// A digest of the body's drawing: each part's meshes, level by level, with every byte of
    /// every level of each mesh's picture as the device holds it.
    ///
    /// # Errors
    /// The device's own, reading a picture back.
    pub fn body_digest(&self, gpu: &mut Gpu) -> Result<u64, RenderError> {
        use std::hash::{Hash as _, Hasher as _};
        let mut h = std::hash::DefaultHasher::new();
        for part in &self.character_parts {
            for mesh in part.all() {
                mesh.key.hash(&mut h);
                mesh.vertices.hash(&mut h);
                let Some(slot) = mesh.texture else {
                    false.hash(&mut h);
                    continue;
                };
                true.hash(&mut h);
                for level in 0u16.. {
                    let Ok(t) = gpu.capture_texture_level_data(slot, level) else {
                        break;
                    };
                    (t.format as u32, t.width, t.height, &t.levels).hash(&mut h);
                }
            }
        }
        Ok(h.finish())
    }

    /// How many of the resident blocks' object batches another era's look draws.
    #[must_use]
    pub fn baked_batches_from_look(&self) -> usize {
        self.blocks
            .values()
            .flat_map(|b| b.opaque.iter().chain(&b.blended))
            .filter(|batch| batch.from_look)
            .count()
    }

    /// A digest of the sky's pictures as the device holds them: every byte of every level of
    /// each sky mesh's picture, graphics id by graphics id. `None` with no sky.
    ///
    /// # Errors
    /// The device's own, reading a picture back.
    pub fn sky_pictures_digest(&self, gpu: &mut Gpu) -> Result<Option<u64>, RenderError> {
        use std::hash::{Hash as _, Hasher as _};
        let Some(sky) = self.sky.as_ref() else {
            return Ok(None);
        };
        let mut h = std::hash::DefaultHasher::new();
        for slot in sky.textures() {
            let Some(slot) = slot else {
                false.hash(&mut h);
                continue;
            };
            true.hash(&mut h);
            for level in 0u16.. {
                let Ok(t) = gpu.capture_texture_level_data(slot, level) else {
                    break;
                };
                (t.format as u32, t.width, t.height, &t.levels).hash(&mut h);
            }
        }
        Ok(Some(h.finish()))
    }

    /// How many mip chains the scene keeps at each image scale.
    #[must_use]
    pub fn kept_chains_by_scale(&self) -> std::collections::BTreeMap<u32, usize> {
        self.land.mip_worker.kept_by_scale()
    }

    /// A digest of the pictures every resident block's baked objects draw, as the device holds
    /// them, for the tests that compare two bakes: every byte of every level of each batch's
    /// picture, in [`Self::baked_objects_digest`]'s order, and each interior cell's.
    ///
    /// # Errors
    /// The device's own, reading a picture back.
    pub fn baked_pictures_digest(&self, gpu: &mut Gpu) -> Result<u64, RenderError> {
        use std::hash::{Hash as _, Hasher as _};
        let mut h = std::hash::DefaultHasher::new();
        let mut picture = |slot: Option<TextureSlot>, h: &mut std::hash::DefaultHasher| {
            let Some(slot) = slot else {
                false.hash(h);
                return;
            };
            true.hash(h);
            for level in 0u16.. {
                let Ok(t) = gpu.capture_texture_level_data(slot, level) else {
                    break;
                };
                (t.format as u32, t.width, t.height, &t.levels).hash(h);
            }
        };
        for (block, b) in &self.blocks {
            block.hash(&mut h);
            for batch in b.opaque.iter().chain(&b.blended) {
                picture(batch.texture, &mut h);
            }
            for c in &b.env_cells {
                c.id.hash(&mut h);
                for batch in c.statics.iter().chain(&c.statics_blended) {
                    picture(batch.texture, &mut h);
                }
                for m in &c.meshes {
                    picture(m.texture, &mut h);
                }
            }
        }
        Ok(h.finish())
    }

    /// How many mip chains the scene keeps for the session, and their bytes.
    #[must_use]
    pub fn kept_chain_bytes(&self) -> (usize, usize) {
        self.land.mip_worker.kept_bytes()
    }

    /// Whether the server objects', the body's and the emitters' pictures take their mip chains
    /// from those the scene keeps, made together ahead of a dispatch's new objects (the default),
    /// or each builds its own in its upload.
    pub fn keep_object_chains(&mut self, on: bool) {
        self.land.keep_object_chains = on;
    }

    /// Each server object the scene draws, and the appearance it draws with, in id order.
    #[must_use]
    pub fn drawn_object_appearances(&self) -> Vec<(ObjectId, String)> {
        self.object_draws
            .iter()
            .map(|(id, o)| (*id, format!("{:?}", o.appearance)))
            .collect()
    }

    /// A digest of every server object's drawing, for the tests that compare two ways of building
    /// it: each object and the appearance it draws, and each appearance's meshes, level by level,
    /// with every byte of every level of each mesh's picture as the device holds it.
    ///
    /// # Errors
    /// The device's own, reading a picture back.
    pub fn server_object_digest(&self, gpu: &mut Gpu) -> Result<u64, RenderError> {
        use std::hash::{Hash as _, Hasher as _};
        let mut h = std::hash::DefaultHasher::new();
        for (id, o) in &self.object_draws {
            id.hash(&mut h);
            format!("{:?}", o.appearance).hash(&mut h);
        }
        for (key, meshes) in &self.object_meshes {
            format!("{key:?}").hash(&mut h);
            for part in meshes.iter() {
                for mesh in part.all() {
                    mesh.key.hash(&mut h);
                    mesh.alpha_ref.hash(&mut h);
                    mesh.subset_mask.hash(&mut h);
                    mesh.vertices.hash(&mut h);
                    let Some(slot) = mesh.texture else {
                        false.hash(&mut h);
                        continue;
                    };
                    true.hash(&mut h);
                    for level in 0u16.. {
                        let Ok(t) = gpu.capture_texture_level_data(slot, level) else {
                            break;
                        };
                        (t.format as u32, t.width, t.height, &t.levels).hash(&mut h);
                    }
                }
            }
        }
        Ok(h.finish())
    }

    /// How many surface resolves waited on the mip worker, ever: left pending, or drawn by
    /// their provisional textures meanwhile. See [`crate::mip_worker`].
    #[must_use]
    pub fn deferred_surfaces(&self) -> u64 {
        self.land.bake.pending_surfaces + self.land.bake.provisional_surfaces
    }

    /// How many surfaces were drawn by their provisional textures while their chains were built,
    /// ever ([`dereth_render::TextureKey::provisional`]).
    #[must_use]
    pub fn provisional_surfaces(&self) -> u64 {
        self.land.bake.provisional_surfaces
    }

    /// Of [`Self::provisional_surfaces`], how many read their picture and handed it to the
    /// device; the rest took what their bake had resolved them to already.
    #[must_use]
    pub fn provisional_pictures(&self) -> u64 {
        self.land.bake.provisional_pictures
    }

    /// Window slots [`Self::stream`] still owes geometry.
    #[must_use]
    pub fn pending_slot_count(&self) -> usize {
        self.pending.len()
    }

    /// Departed bakes waiting to hand their texture links back.
    #[must_use]
    pub fn released_block_count(&self) -> usize {
        self.released_blocks.len()
    }

    /// `(width, height)` of the merged terrain surface the texture merger last composited.
    /// This is
    /// `Render.LandscapeTextureDetail`'s whole observable effect.
    #[must_use]
    pub const fn last_terrain_surface_built(&self) -> Option<(u32, u32, u32)> {
        self.land.merge.last_built
    }

    /// `(width, height, scale)` of the last object texture created — the
    /// observable result of `Render.EnvironmentTextureDetail`.
    #[must_use]
    pub const fn last_object_texture_built(&self) -> Option<(u32, u32, u32)> {
        self.land.bake.last_texture_built
    }

    /// `(uploads, texels uploaded, texels at the source extent, uploads actually downscaled)`
    /// through the object-texture path, cumulative over the session.
    ///
    /// The population `Render.EnvironmentTextureDetail` has to be measured
    /// against, because a single sample can land on the one arm
    /// `dereth_render::texture::scale_surface` declines to resample. The **pair** of texel sums
    /// is what separates "the scale moved" from "the population moved": they are equal by
    /// construction at `FULL_RES`, whatever mix of surfaces the rebuild happened to touch.
    #[must_use]
    pub const fn object_texture_census(&self) -> (u64, u64, u64, u64) {
        (
            self.land.bake.texture_uploads,
            self.land.bake.texture_upload_texels,
            self.land.bake.texture_source_texels,
            self.land.bake.textures_downscaled,
        )
    }

    /// [`dereth_client_runtime::render_prefs::RenderPreferences`]'s shadow bank, i.e. what the last preference
    /// poll believes the renderer is running at.
    /// A test that could only read [`Self::cfg`] back would be reading the
    /// value the options page wrote, not the one the renderer acted on.
    #[must_use]
    pub const fn render_shadow(&self) -> dereth_client_runtime::render_prefs::RenderPreferences {
        self.render_shadow
    }

    /// **One block's** bake: the two populations counted
    /// separately, the detail level they were taken at, and whether the bake ran at all.
    /// `None` when the block is not resident.
    ///
    /// [`SceneStats::scenery_objects`] is a sum over the window, and a sum cannot say whether
    /// a *particular* block re-baked when it scrolled inward.
    /// [`BlockBake::baked`] is the field that makes a zero a measurement: without it, "this
    /// block's scenery was refused by the full-detail guard" and "this slot is outside
    /// `SceneConfig::scenery_radius` and bakes nothing at all" read identically.
    #[must_use]
    pub fn block_bake(&self, block: (i32, i32)) -> Option<BlockBake> {
        self.blocks.get(&block).map(|b| BlockBake {
            scenery: b.scenery,
            statics: b.statics,
            buildings: b.buildings,
            side_cell_count: b.baked_side_cell_count,
            baked: b.baked,
        })
    }

    /// Every meshed window slot as
    /// `(xi, yi, (block_x, block_y), side_cell_count, the ring's side_cell_count)`.
    ///
    /// The last two are what a seam looks like from a test: a block that scrolled into a
    /// different ring and kept the detail of the one it left.
    #[must_use]
    pub fn window_rings(&self, ws: &WorldState) -> Vec<WindowRing> {
        let w = ws.streamer.window.mid_width();
        let expected = ws.streamer.window.ring_map();
        let mut out = Vec::new();
        for xi in 0..w {
            for yi in 0..w {
                let Some(slot) = ws.streamer.window.slot(xi, yi) else {
                    continue;
                };
                let Some(mesh) = slot.mesh.as_ref().and_then(SlotMesh::get::<LandblockMesh>) else {
                    continue;
                };
                #[allow(clippy::cast_possible_wrap)]
                // LINT-OK: window indices, bounded by mid_width <= 31. Not a float conversion.
                let (a, b) = (xi as i32, yi as i32);
                out.push(WindowRing {
                    xi: a,
                    yi: b,
                    block: (slot.block_x, slot.block_y),
                    side_cell_count: mesh.side_cell_count,
                    expected_side_cell_count: expected[(w * xi + yi) as usize],
                });
            }
        }
        out
    }
}

impl AppearanceKey {
    pub(super) fn new(setup: DataId, od: &dereth_protocol::types::ObjDesc) -> Self {
        Self {
            setup,
            palette: od.palette_id,
            subpalettes: od
                .subpalettes
                .iter()
                .map(|x| (x.sub_id, x.offset, x.num_colors))
                .collect(),
            textures: od
                .texture_changes
                .iter()
                .map(|x| (x.part_index, x.old_tex_id, x.new_tex_id))
                .collect(),
            parts: od
                .anim_part_changes
                .iter()
                .map(|x| (x.part_index, x.part_id))
                .collect(),
        }
    }
}

/// The landblock of window block `(x, y)`.
fn block_landblock((x, y): (i32, i32)) -> Option<dereth_primitives::LandblockId> {
    let x = u16::try_from(x).ok().filter(|v| *v <= 0xFE)?;
    let y = u16::try_from(y).ok().filter(|v| *v <= 0xFE)?;
    Some(dereth_primitives::LandblockId((x << 8) | y))
}

/// Rooms out of a block's drawing, or made for it: their drawing, their lights, their statics'
/// placements, the placements among those that play a script (each naming its static by its
/// place in `statics`), and their house barriers.
#[derive(Debug, Default)]
pub(super) struct RoomsOut {
    draws: Vec<EnvCellDraw>,
    lights: Vec<CellLightObj>,
    statics: Vec<dereth_world_data::env_cells::CellStatic>,
    emitters: Vec<EmitterPlacement>,
    restrictions: Vec<(CellId, dereth_primitives::ObjectId)>,
}

impl RoomsOut {
    /// `other` after these: its statics' places among them moved past these.
    fn append(&mut self, other: RoomsOut) {
        let first = self.statics.len();
        self.draws.extend(other.draws);
        self.lights.extend(other.lights);
        self.statics.extend(other.statics);
        for mut e in other.emitters {
            if let crate::particles::StaticSlot::Cell(i) = e.slot {
                e.slot = crate::particles::StaticSlot::Cell(first + i);
            }
            self.emitters.push(e);
        }
        self.restrictions.extend(other.restrictions);
    }
}

/// One room made ahead: what it was made from, the room read, its mesh made ready, and the light
/// and switches that was made with.
pub(super) type MadeAheadRoom = (
    Arc<super::bake_worker::BakeFrom>,
    dereth_world_data::env_cells::DecodedCell,
    super::land::ReadyRoom,
    Option<Arc<dereth_assets::ac2_content::room_light::RoomLights>>,
    Option<super::land::ObjectKnobs>,
);

/// The rooms made ahead and not yet taken in, at most
/// [`dereth_world_data::land_source::ROOMS_READ_AHEAD_MOST`]: past that, the one made longest ago
/// goes.
#[derive(Default)]
pub(super) struct MadeAhead {
    rooms: BTreeMap<u32, (u64, MadeAheadRoom)>,
    next: u64,
}

impl std::fmt::Debug for MadeAhead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MadeAhead")
            .field("rooms", &self.rooms.len())
            .finish()
    }
}

impl MadeAhead {
    fn keep(&mut self, id: u32, room: MadeAheadRoom) {
        self.next += 1;
        self.rooms.insert(id, (self.next, room));
        while self.rooms.len() > dereth_world_data::land_source::ROOMS_READ_AHEAD_MOST {
            let Some(oldest) = self
                .rooms
                .iter()
                .min_by_key(|(_, (seq, _))| *seq)
                .map(|(k, _)| *k)
            else {
                break;
            };
            self.rooms.remove(&oldest);
        }
    }

    fn take(&mut self, id: u32) -> Option<MadeAheadRoom> {
        self.rooms.remove(&id).map(|(_, r)| r)
    }

    fn holds(&self, id: u32) -> bool {
        self.rooms.contains_key(&id)
    }

    /// The room made ahead longest ago.
    fn first(&self) -> Option<u32> {
        self.rooms
            .iter()
            .min_by_key(|(_, (seq, _))| *seq)
            .map(|(k, _)| *k)
    }
}

/// How many rooms made ahead are made ready to draw on one frame.
pub(super) const ROOMS_DRAWN_AHEAD_A_FRAME: usize = 8;

/// Room `room` taken out of block `b`'s drawing, with what is its: its lights, its statics'
/// placements and the scripts they play (their hosts stopped), and its house barrier. `None`
/// where the block does not draw it.
fn take_room_out(b: &mut BlockDraw, room: CellId) -> Option<RoomsOut> {
    let at = b.env_cells.iter().position(|c| c.id == room)?;
    let draw = b.env_cells.remove(at);
    let (lights, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut b.cell_lights)
        .into_iter()
        .partition(|l| l.cell == room);
    b.cell_lights = rest;
    // Its statics out of the block's list, the rest renumbered.
    let mut new_index: Vec<Option<usize>> = Vec::with_capacity(b.sim.cell_statics.len());
    let mut theirs_index: Vec<Option<usize>> = Vec::with_capacity(b.sim.cell_statics.len());
    let mut statics = Vec::new();
    let mut kept = Vec::new();
    for s in std::mem::take(&mut b.sim.cell_statics) {
        if s.cell == room {
            new_index.push(None);
            theirs_index.push(Some(statics.len()));
            statics.push(s);
        } else {
            new_index.push(Some(kept.len()));
            theirs_index.push(None);
            kept.push(s);
        }
    }
    b.sim.cell_statics = kept;
    // Its scripts out of the block's, the rest renumbered, and their hosts with them.
    let mut emitter_index: Vec<Option<usize>> = Vec::with_capacity(b.emitters.len());
    let mut emitters = Vec::new();
    let mut staying = Vec::new();
    for mut e in std::mem::take(&mut b.emitters) {
        let mine = e.cell == room
            || matches!(e.slot, crate::particles::StaticSlot::Cell(i) if theirs_index.get(i).copied().flatten().is_some());
        if mine {
            if let crate::particles::StaticSlot::Cell(i) = e.slot {
                e.slot = crate::particles::StaticSlot::Cell(
                    theirs_index.get(i).copied().flatten().unwrap_or(0),
                );
            }
            e.body = None;
            emitter_index.push(None);
            emitters.push(e);
        } else {
            if let crate::particles::StaticSlot::Cell(i) = e.slot {
                e.slot = crate::particles::StaticSlot::Cell(
                    new_index.get(i).copied().flatten().unwrap_or(0),
                );
            }
            emitter_index.push(Some(staying.len()));
            staying.push(e);
        }
    }
    b.emitters = staying;
    // Of those already offered a host, the ones staying: the next spawn starts after them.
    b.hosts_spawned = emitter_index
        .iter()
        .take(b.hosts_spawned)
        .filter(|i| i.is_some())
        .count();
    b.hosts.retain_mut(
        |h| match emitter_index.get(h.placement).copied().flatten() {
            Some(i) => {
                h.placement = i;
                true
            }
            None => false,
        },
    );
    let (restrictions, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut b.sim.cell_restrictions)
        .into_iter()
        .partition(|(c, _)| *c == room);
    b.sim.cell_restrictions = rest;
    b.cells_serial = super::next_cells_serial();
    b.levels_chosen = None;
    #[cfg(feature = "remaster")]
    {
        b.remaster_generation = next_remaster_generation();
    }
    Some(RoomsOut {
        draws: vec![draw],
        lights,
        statics,
        emitters,
        restrictions,
    })
}

/// Rooms taken out of the drawing and kept, as the game keeps a released room a while: one drawn
/// again soon is put back rather than made again. At most
/// [`dereth_world_data::land_source::KEPT_ROOMS_MOST`], and past
/// [`dereth_world_data::land_source::KEPT_ROOMS_SETTLED`] each goes once it has been kept
/// [`dereth_world_data::land_source::KEPT_ROOMS_SECONDS`], one at a time; what goes waits in
/// [`Self::evicted`] for its links to be given back.
#[derive(Debug, Default)]
pub(super) struct KeptDraws {
    rooms: BTreeMap<u32, (u64, f64, RoomsOut)>,
    order: BTreeMap<u64, u32>,
    next: u64,
    evicted: Vec<RoomsOut>,
    /// The most kept, where it is not [`dereth_world_data::land_source::KEPT_ROOMS_MOST`].
    most: Option<usize>,
}

impl KeptDraws {
    /// Rooms made ahead and not drawn yet, kept the same way but at most `most`, and never for
    /// time alone.
    pub(super) fn made_ahead(most: usize) -> Self {
        Self {
            most: Some(most),
            ..Self::default()
        }
    }

    fn keep(&mut self, id: u32, _block: (i32, i32), r: RoomsOut, now: f64) {
        let most = self
            .most
            .unwrap_or(dereth_world_data::land_source::KEPT_ROOMS_MOST);
        if let Some((seq, _, old)) = self.rooms.remove(&id) {
            self.order.remove(&seq);
            self.evicted.push(old);
        }
        self.next += 1;
        self.rooms.insert(id, (self.next, now, r));
        self.order.insert(self.next, id);
        while self.rooms.len() > most {
            if let Some((_, oldest)) = self.order.pop_first() {
                if let Some((_, _, r)) = self.rooms.remove(&oldest) {
                    self.evicted.push(r);
                }
            }
        }
    }

    /// Room `id`, if kept, counted as let go at `now`: the last to go.
    fn keep_afresh(&mut self, id: u32, now: f64) {
        let Some(entry) = self.rooms.get_mut(&id) else {
            return;
        };
        self.order.remove(&entry.0);
        self.next += 1;
        entry.0 = self.next;
        entry.1 = now;
        self.order.insert(self.next, id);
    }

    fn take(&mut self, id: u32) -> Option<RoomsOut> {
        let (seq, _, r) = self.rooms.remove(&id)?;
        self.order.remove(&seq);
        Some(r)
    }

    fn use_time(&mut self, now: f64) {
        use dereth_world_data::land_source::{KEPT_ROOMS_SECONDS, KEPT_ROOMS_SETTLED};
        if self.rooms.len() <= KEPT_ROOMS_SETTLED {
            return;
        }
        let Some((&seq, &id)) = self.order.first_key_value() else {
            return;
        };
        if self
            .rooms
            .get(&id)
            .is_some_and(|(_, at, _)| at + KEPT_ROOMS_SECONDS < now)
        {
            self.order.remove(&seq);
            if let Some((_, _, r)) = self.rooms.remove(&id) {
                self.evicted.push(r);
            }
        }
    }

    fn take_evicted(&mut self) -> Vec<RoomsOut> {
        std::mem::take(&mut self.evicted)
    }

    pub(super) fn take_all(&mut self) -> Vec<RoomsOut> {
        self.order.clear();
        let mut out = self.take_evicted();
        out.extend(
            std::mem::take(&mut self.rooms)
                .into_values()
                .map(|(_, _, r)| r),
        );
        out
    }

    /// How many rooms are kept.
    pub(super) fn len(&self) -> usize {
        self.rooms.len()
    }

    /// Whether room `id` is kept.
    pub(super) fn holds(&self, id: u32) -> bool {
        self.rooms.contains_key(&id)
    }
}
