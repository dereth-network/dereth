//! ACE: Source/ACE.Server/WorldObjects/Player_Location.cs::Teleport
//! An instrument: the places the world sends characters to (portals, recall spells, what people do
//! to a player, house portals, starting places, the town commands) where a character would not
//! stand on the spot itself, because something is in the way there. One line for each.
//! Fixture: a virtual-time server on the retail dats and a world pack.

#[cfg(feature = "real-content")]
mod real {
    use std::collections::{BTreeMap, BTreeSet};
    use std::time::Instant;

    use dereth_physics::PhysHandle;
    use dereth_primitives::position::get_offset;
    use dereth_primitives::Position as PPosition;
    use empyrean_entity::enums::{EmoteType, PositionType, PropertyString, WeenieType};
    use empyrean_entity::{LandblockId, Position};
    use empyrean_world::managers::landblock_manager;
    use empyrean_world::physics::phys_ext;
    use empyrean_world::physics::weenie_object::WeenieObject;
    use empyrean_world::world_objects::world_object;
    use empyrean_world::World;

    use crate::support::real_content_bot::real::{
        create_character_with, dats, pack, Loop, PackContent,
    };

    /// What a teleport adds to the height asked for.
    const LIFT: f32 = 0.005;
    /// How far across a character may stand from the spot and still count as on it.
    const ON_THE_SPOT: f32 = 0.01;
    /// How long a landblock's generators get to make their creatures.
    const SETTLE_SECONDS: f64 = 12.0;
    /// Destination landblocks held at once.
    const BATCH: usize = 24;

    /// One place, and everything that sends a character there.
    struct Place {
        at: Position,
        ways: BTreeSet<String>,
    }

    fn all_places(w: &World) -> Vec<Place> {
        let mut places: BTreeMap<(u32, [i64; 3]), Place> = BTreeMap::new();
        let mut add = |at: Position, way: String| {
            if at.cell() == 0 {
                return;
            }
            #[allow(clippy::cast_possible_truncation)]
            let mm = |v: f32| (f64::from(v) * 1000.0).round() as i64;
            let key = (
                at.cell(),
                [mm(at.position_x), mm(at.position_y), mm(at.position_z)],
            );
            places
                .entry(key)
                .or_insert_with(|| Place {
                    at,
                    ways: BTreeSet::new(),
                })
                .ways
                .insert(way);
        };

        for (id, _) in w.content.get_all_weenie_class_names().iter() {
            let Some(weenie) = w.content.get_cached_weenie(*id) else {
                continue;
            };
            let name = weenie.get_name().unwrap_or_default();
            let id = weenie.weenie_class_id;
            if let Some(at) = weenie.get_position(PositionType::Destination) {
                let placed = w.content.get_landblock_instances_by_wcid(id).len();
                let kind = match weenie.weenie_type {
                    WeenieType::Portal => "portal".to_owned(),
                    other => format!("{other:?}").to_lowercase(),
                };
                add(at, format!("{kind} \"{name}\" ({id}, placed {placed})"));
            }
            for emote in weenie.properties_emote.iter().flat_map(|e| e.iter()) {
                for a in &emote.properties_emote_action {
                    let sends = a.r#type == EmoteType::TeleportTarget.0.cast_unsigned();
                    if let (true, Some(cell), Some(x), Some(y), Some(z)) =
                        (sends, a.obj_cell_id, a.origin_x, a.origin_y, a.origin_z)
                    {
                        let at =
                            Position::from_components(cell, x, y, z, 0.0, 0.0, 0.0, 1.0, false);
                        add(at, format!("sent by \"{name}\" ({id})"));
                    }
                }
            }
        }

        w.content.cache_all_spells();
        for (id, name) in w.content.get_all_spell_names().iter() {
            let Some(s) = w.content.get_cached_spell(*id) else {
                continue;
            };
            if let (Some(cell), Some(x), Some(y), Some(z)) = (
                s.position_obj_cell_id,
                s.position_origin_x,
                s.position_origin_y,
                s.position_origin_z,
            ) {
                let at = Position::from_components(cell, x, y, z, 0.0, 0.0, 0.0, 1.0, false);
                add(at, format!("recall \"{name}\" ({id})"));
            }
        }

        w.content.cache_all_points_of_interest();
        for (_, poi) in w.content.get_points_of_interest_cache() {
            let Some(poi) = poi else { continue };
            if let Some(at) = w
                .content
                .get_cached_weenie(poi.weenie_class_id)
                .and_then(|p| p.get_position(PositionType::Destination))
            {
                add(at, format!("town command \"{}\"", poi.name));
            }
        }
        add(
            Position::from_components(
                0x016C_01BC,
                49.206,
                -31.935,
                0.0,
                0.0,
                0.0,
                std::f32::consts::FRAC_1_SQRT_2,
                -std::f32::consts::FRAC_1_SQRT_2,
                false,
            ),
            "town command \"marketplace\"".to_owned(),
        );

        for area in &w.dats.portal_dat().char_gen().starter_areas {
            for p in &area.locations {
                let o = p.frame.origin;
                let at =
                    Position::from_components(p.cell.0, o.x, o.y, o.z, 0.0, 0.0, 0.0, 1.0, false);
                add(at, format!("start \"{}\"", area.name));
            }
        }

        w.content.cache_all_house_portals();
        for block in 0..=u16::MAX {
            for p in w
                .content
                .get_cached_house_portals_by_landblock(u32::from(block))
                .iter()
            {
                let at = Position::from_components(
                    p.obj_cell_id,
                    p.origin_x,
                    p.origin_y,
                    p.origin_z,
                    0.0,
                    0.0,
                    0.0,
                    1.0,
                    false,
                );
                add(at, "house portal".to_owned());
            }
        }
        places.into_values().collect()
    }

    /// A second body like the character's, in no cell, to put on a spot and see what it touches.
    fn probe(l: &mut Loop) -> PhysHandle {
        let w = &mut l.ts.world;
        let own = phys_ext::physics_obj(w, l.g).expect("the character's body");
        let state = phys_ext::state(w, own);
        let (setup, scale) = {
            let o = w.objects.get(l.g).expect("the character");
            (o.setup_table_id(), o.obj_scale().unwrap_or(1.0))
        };
        let h = phys_ext::make_anim_object(w, setup, true);
        let record = WeenieObject::new(w, l.g);
        phys_ext::set_weenie_obj(w, h, record);
        phys_ext::set_scale_static(w, h, scale);
        phys_ext::set_state(w, h, state);
        h
    }

    /// The bodies whose shapes a character standing at `at` reaches into.
    fn standing_there(w: &mut World, h: PhysHandle, at: &PPosition) -> Vec<PhysHandle> {
        w.physics.force_into_cell(h, at);
        let mut inside = Vec::new();
        {
            let ctx = w.physics.transition_ctx(None);
            let shadows = w
                .physics
                .get(h)
                .map_or(Vec::new(), |o| o.shadow_objects.clone());
            for shadow in &shadows {
                let Some(cell) = ctx.cells.get(&shadow.cell_id.0) else {
                    continue;
                };
                for &other in &cell.shadow_object_list {
                    if other != h
                        && !inside.contains(&other)
                        && w.physics.get(other).is_some_and(|o| !o.state.is_ethereal())
                        && w.physics.overlaps(h, other)
                    {
                        inside.push(other);
                    }
                }
            }
        }
        w.physics.leave_cell(h);
        w.physics.remove_shadows_from_cells(h);
        inside
    }

    fn called(w: &World, h: PhysHandle) -> String {
        phys_ext::weenie_obj(w, h)
            .world_object(w)
            .and_then(|g| w.objects.get(g))
            .map_or_else(
                || "scenery".to_owned(),
                |o| {
                    format!(
                        "{} ({}, {:?})",
                        o.get_property(PropertyString::Name).unwrap_or_default(),
                        o.biota.weenie_class_id,
                        o.biota.weenie_type
                    )
                },
            )
    }

    /// The place's line, or nothing where a character stands on the spot. `own` is the character's
    /// body, which is asked for and stays where it is; `h` is the [`probe`].
    fn line(w: &mut World, own: PhysHandle, h: PhysHandle, place: &Place) -> Option<String> {
        let mut asked = place.at;
        world_object::adjust_dungeon(w, &mut asked);
        asked.position_z += LIFT;
        phys_ext::get_landcell_loading(w, asked.cell());
        let spot = phys_ext::to_physics_position(&asked);
        let o = spot.frame.origin;
        let from = format!("{:08X} [{:.3} {:.3} {:.3}]", spot.cell.0, o.x, o.y, o.z);
        let ways = place.ways.iter().cloned().collect::<Vec<_>>().join("; ");

        let found = phys_ext::place_for(w, own, &spot);
        if let Some(to) = &found {
            let off = get_offset(&spot, to);
            if empyrean_common::math::hypotf(off.x, off.y) <= ON_THE_SPOT {
                return None;
            }
        }
        let there = standing_there(w, h, &spot);
        let mut names: Vec<String> = there.iter().map(|&b| called(w, b)).collect();
        if names.is_empty() {
            names.push("a wall, floor or building".to_owned());
        }
        let names = names.join(", ");
        let Some(to) = found else {
            // the room or land the spot is in, found by the body's lower sphere
            let center = w
                .physics
                .get(own)
                .and_then(|o| o.geometry.path_spheres().first().map(|s| s.center))
                .unwrap_or_default();
            let inside = w
                .physics
                .adjust_position(&spot, center)
                .is_some_and(|(_, cell)| cell.is_some());
            return Some(if inside {
                format!("NO ROOM | {ways} | {from} | there: {names}")
            } else {
                format!("OUTSIDE EVERY ROOM | {ways} | {from}")
            });
        };

        // straight there, with what stands on the spot and every creature out of the way: only
        // walls, doors and scenery count
        let mut aside = there;
        for lb in landblock_manager::get_loaded_landblocks(w) {
            if phys_ext::get_block_dist(lb.raw(), spot.cell.0) > 1 {
                continue;
            }
            let here = w.landblock_manager.landblocks.expect(lb);
            for g in here.get_all_world_objects_for_diagnostics() {
                if let Some(o) = w.objects.get(g).filter(|o| o.is_creature()) {
                    aside.extend(o.phys.filter(|b| !aside.contains(b)));
                }
            }
        }
        let open = phys_ext::let_through(w, &aside);
        let end = phys_ext::transition(w, own, &spot, &to, false).map(|t| t.sphere_path.curr_pos);
        phys_ext::restore_states(w, &open);
        let reached = end.is_some_and(|e| {
            let left = get_offset(&e, &to);
            empyrean_common::math::hypotf(left.x, left.y) < 0.05
        });
        let off = get_offset(&spot, &to);
        let t = to.frame.origin;
        Some(format!(
            "{} | {ways} | {from} | {:.2} m, {:+.2} up, to {:08X} [{:.3} {:.3} {:.3}] | there: {names}",
            if reached { "moved" } else { "MOVED, NO STRAIGHT WAY" },
            empyrean_common::math::hypotf(off.x, off.y),
            off.z,
            to.cell.0,
            t.x,
            t.y,
            t.z,
        ))
    }

    /// The pack at `ARRIVALS_WORLD`, any world's; without it the tests' own.
    fn world() -> PackContent {
        let Some(path) = std::env::var_os("ARRIVALS_WORLD") else {
            return pack();
        };
        PackContent::open(std::path::Path::new(&path))
            .unwrap_or_else(|e| panic!("the pack at {} (ARRIVALS_WORLD): {e}", path.display()))
    }

    /// Prints the places and a count. `ARRIVALS_WORLD` names another world's pack;
    /// `ARRIVALS_PART=i/n` takes the i-th (from 0) of n parts.
    #[test]
    #[ignore = "instrument: lists the destinations of the world where something is in the way; run explicitly by name"]
    #[allow(clippy::disallowed_methods)] // how long the run takes, for whoever runs it
    fn destinations_where_something_is_in_the_way() {
        let (part, parts) = std::env::var("ARRIVALS_PART")
            .ok()
            .and_then(|v| {
                let (i, n) = v.split_once('/')?;
                Some((i.parse::<usize>().ok()?, n.parse::<usize>().ok()?))
            })
            .unwrap_or((0, 1));
        let mut l = create_character_with(dats(), world(), &[44, 6, 21, 22, 24]);
        l.enter_world();
        let own = phys_ext::physics_obj(&l.ts.world, l.g).expect("the character's body");
        let h = probe(&mut l);
        let started = Instant::now();

        let mut blocks: BTreeMap<u32, Vec<Place>> = BTreeMap::new();
        for p in all_places(&l.ts.world) {
            blocks.entry(p.at.cell() >> 16).or_default().push(p);
        }
        let mine: Vec<(u32, Vec<Place>)> = blocks
            .into_iter()
            .enumerate()
            .filter(|(i, _)| i % parts == part)
            .map(|(_, b)| b)
            .collect();
        let total: usize = mine.iter().map(|(_, p)| p.len()).sum();
        println!("{total} places in {} landblocks", mine.len());

        let (mut moved, mut no_room, mut outside) = (0, 0, 0);
        for (n, batch) in mine.chunks(BATCH).enumerate() {
            let before = landblock_manager::get_loaded_landblocks(&l.ts.world);
            for (block, _) in batch {
                let id = LandblockId::new(block << 16 | 0xFFFF);
                landblock_manager::get_landblock(&mut l.ts.world, id, true, false);
            }
            l.advance(SETTLE_SECONDS);
            for (_, places) in batch {
                for p in places {
                    if let Some(line) = line(&mut l.ts.world, own, h, p) {
                        if line.starts_with("NO ROOM") {
                            no_room += 1;
                        } else if line.starts_with("OUTSIDE") {
                            outside += 1;
                        } else {
                            moved += 1;
                        }
                        println!("{line}");
                    }
                }
            }
            for id in landblock_manager::get_loaded_landblocks(&l.ts.world) {
                if !before.contains(&id) {
                    landblock_manager::add_to_destruction_queue(&mut l.ts.world, id);
                }
            }
            l.advance(0.5);
            eprintln!(
                "{} of {} landblocks, {:.0} s",
                (n * BATCH + batch.len()),
                mine.len(),
                started.elapsed().as_secs_f64()
            );
        }
        println!(
            "{total} places: {moved} moved, {no_room} with no room, {outside} outside every room"
        );
    }
}
