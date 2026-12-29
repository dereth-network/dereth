//! ACE: Source/ACE.Server/Entity/Landblock.cs::AddWorldObjectInternal
//! An instrument: the creatures the world places in rooms, or outdoors, one line for each that the
//! server refuses or puts off its spot, with what is in the way there and whether it would stand
//! 5 cm higher. One put over a shaft falls to its floor: that isn't a refusal, and says how far.
//! Where a creature was put is told from where it stands by then, as many walk about.
//! Fixture: a virtual-time server on the retail dats and a world pack.

#[cfg(feature = "real-content")]
mod real {
    use std::collections::BTreeMap;
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Instant;

    use dereth_physics::PhysHandle;
    use dereth_primitives::position::get_offset;
    use dereth_primitives::Position as PPosition;
    use empyrean_dat::{DatManager, RealDats};
    use empyrean_entity::enums::{
        PropertyDataId, PropertyFloat, PropertyInt, RegenLocationType, WeenieType,
    };
    use empyrean_entity::{LandblockId, Position};
    use empyrean_world::managers::{event_manager, landblock_manager};
    use empyrean_world::physics::phys_ext;
    use empyrean_world::physics::weenie_object::WeenieObject;
    use empyrean_world::World;

    use crate::support::real_content_bot::real::{
        create_character_with, dats, pack, Loop, PackContent,
    };

    /// How long a landblock's generators get to make their creatures. Those that wait for a time of
    /// day look at the clock minutes apart: `SPAWNS_SETTLE` gives them longer.
    const SETTLE_SECONDS: f64 = 12.0;
    /// Landblocks held at once.
    const BATCH: usize = 24;
    /// How far off a creature still counts as on its spot, and as the one that was meant.
    const ON_THE_SPOT: f32 = 0.1;
    const MEANT: f32 = 6.0;
    /// How far aside one that fell from its spot may stand; one further off walked.
    const ASIDE: f32 = 2.5;
    /// How much lower than its spot a creature is that fell from it, rather than being moved.
    const FELL: f32 = 1.0;

    struct Spot {
        guid: u32,
        class: u32,
        by: u32,
        at: Position,
        /// It comes up somewhere around its spawner, `at`, and not on a spot of its own.
        scattered: bool,
    }

    /// How far a place is from another, aside and in all, across the edges of landblocks too.
    fn off(a: &Position, b: &Position) -> (f32, f32) {
        let o = get_offset(
            &phys_ext::to_physics_position(a),
            &phys_ext::to_physics_position(b),
        );
        let aside = empyrean_common::math::hypotf(o.x, o.y);
        (aside, empyrean_common::math::hypotf(aside, o.z))
    }

    /// Whether a class puts what it brings up at random places around itself.
    fn scatters(w: &World, class: u32) -> bool {
        w.content.get_cached_weenie(class).is_some_and(|c| {
            c.properties_generator
                .iter()
                .flat_map(|g| g.iter())
                .any(|p| p.where_create.contains(RegenLocationType::Scatter))
        })
    }

    /// The placed creatures of every room, or of all the land, by landblock.
    fn spots(w: &World, outdoors: bool) -> BTreeMap<u32, Vec<Spot>> {
        let all = w.content.get_all_landblock_instances();
        let mut by: BTreeMap<u32, usize> = BTreeMap::new();
        for (k, i) in all.iter().enumerate() {
            for l in &i.landblock_instance_link {
                by.insert(l.child_guid, k);
            }
        }
        let mut out: BTreeMap<u32, Vec<Spot>> = BTreeMap::new();
        for i in all
            .iter()
            .filter(|i| (i.obj_cell_id & 0xFFFF < 0x100) == outdoors)
        {
            let creature = w
                .content
                .get_cached_weenie(i.weenie_class_id)
                .is_some_and(|c| c.weenie_type == WeenieType::Creature);
            if creature {
                let by = by.get(&i.guid).map(|&k| &all[k]);
                let scatters = by.filter(|by| scatters(w, by.weenie_class_id));
                let at = scatters.unwrap_or(i);
                out.entry(i.obj_cell_id >> 16).or_default().push(Spot {
                    guid: i.guid,
                    class: i.weenie_class_id,
                    by: by.map_or(0, |by| by.weenie_class_id),
                    at: Position::from_components(
                        at.obj_cell_id,
                        at.origin_x,
                        at.origin_y,
                        at.origin_z,
                        at.angles_x,
                        at.angles_y,
                        at.angles_z,
                        at.angles_w,
                        false,
                    ),
                    scattered: scatters.is_some(),
                });
            }
        }
        out
    }

    /// A body like the class's, in no cell.
    fn probe(l: &mut Loop, class: u32) -> Option<PhysHandle> {
        let w = &mut l.ts.world;
        let weenie = w.content.get_cached_weenie(class)?;
        let setup = weenie.get_property(PropertyDataId::Setup)?;
        #[allow(clippy::cast_possible_truncation)]
        let scale = weenie
            .get_property(PropertyFloat::DefaultScale)
            .unwrap_or(1.0) as f32;
        let state = weenie.get_property(PropertyInt::PhysicsState);
        let h = phys_ext::make_anim_object(w, setup, true);
        let record = WeenieObject::new(w, l.g);
        phys_ext::set_weenie_obj(w, h, record);
        phys_ext::set_scale_static(w, h, scale);
        if let Some(own) = phys_ext::physics_obj(w, l.g).filter(|_| state.is_some()) {
            let state = phys_ext::state(w, own);
            phys_ext::set_state(w, h, state);
        }
        Some(h)
    }

    /// Where the body would come to stand if it were put `up` over the spot.
    fn tried(w: &mut World, h: PhysHandle, at: &Position, up: f32) -> String {
        let mut at = *at;
        at.position_z += up;
        let spot: PPosition = phys_ext::to_physics_position(&at);
        phys_ext::place_for(w, h, &spot).map_or_else(
            || "no".to_owned(),
            |to| {
                let o = get_offset(&spot, &to);
                format!("{:.2}", empyrean_common::math::hypotf(o.x, o.y))
            },
        )
    }

    fn world() -> PackContent {
        let Some(path) = std::env::var_os("SPAWNS_WORLD") else {
            return pack();
        };
        PackContent::open(Path::new(&path))
            .unwrap_or_else(|e| panic!("the pack at {} (SPAWNS_WORLD): {e}", path.display()))
    }

    /// The data files the world is drawn from: the tests' own, or the ones named.
    fn files() -> Arc<DatManager> {
        let Some(dir) = std::env::var_os("SPAWNS_DATS") else {
            return dats();
        };
        let mut files =
            RealDats::open(Path::new(&dir)).unwrap_or_else(|e| panic!("SPAWNS_DATS: {e}"));
        if let Some(overlay) = std::env::var_os("SPAWNS_OVERLAY") {
            files = files
                .with_overlay(Path::new(&overlay))
                .unwrap_or_else(|e| panic!("SPAWNS_OVERLAY: {e}"));
        }
        DatManager::initialize(Arc::new(files)).expect("the data files initialize")
    }

    /// `SPAWNS_WORLD` names another world's pack, `SPAWNS_DATS` the folder of the data files it is
    /// played on and `SPAWNS_OVERLAY` the folder of its own files over them. `SPAWNS_PART=i/n`
    /// takes the i-th (from 0) of n parts, `SPAWNS_ONLY=0191,02E1` those landblocks, and
    /// `SPAWNS_EVENTS=one,two` starts those events first. `SPAWNS_SETTLE=600`
    /// waits so many seconds for the creatures instead of twelve. `SPAWNS_OUTDOORS=1` takes the creatures
    /// placed on the land instead of those in rooms.
    #[test]
    #[ignore = "instrument: lists the placed creatures that the server refuses or moves; run explicitly by name"]
    #[allow(clippy::disallowed_methods)] // how long the run takes, for whoever runs it
    fn placed_creatures_that_do_not_stand_where_they_were_put() {
        let (part, parts) = std::env::var("SPAWNS_PART")
            .ok()
            .and_then(|v| {
                let (i, n) = v.split_once('/')?;
                Some((i.parse::<usize>().ok()?, n.parse::<usize>().ok()?))
            })
            .unwrap_or((0, 1));
        let only: Option<Vec<u32>> = std::env::var("SPAWNS_ONLY").ok().map(|v| {
            v.split(',')
                .filter_map(|b| u32::from_str_radix(b, 16).ok())
                .collect()
        });
        let settle = std::env::var("SPAWNS_SETTLE")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(SETTLE_SECONDS);
        let mut l = create_character_with(files(), world(), &[]);
        l.enter_world();
        for event in std::env::var("SPAWNS_EVENTS")
            .iter()
            .flat_map(|v| v.split(','))
        {
            assert!(
                event_manager::start_event(&mut l.ts.world, event, None, None),
                "the world has the event {event}"
            );
        }
        let started = Instant::now();
        let mine: Vec<(u32, Vec<Spot>)> =
            spots(&l.ts.world, std::env::var_os("SPAWNS_OUTDOORS").is_some())
                .into_iter()
                .filter(|(b, _)| only.as_ref().is_none_or(|o| o.contains(b)))
                .enumerate()
                .filter(|(i, _)| i % parts == part)
                .map(|(_, b)| b)
                .collect();
        let total: usize = mine.iter().map(|(_, p)| p.len()).sum();
        println!("{total} creatures in {} landblocks", mine.len());
        let (mut on, mut walked, mut moved, mut fallen_down, mut missing) = (0, 0, 0, 0, 0);
        for (n, batch) in mine.chunks(BATCH).enumerate() {
            let before = landblock_manager::get_loaded_landblocks(&l.ts.world);
            // A landblock nobody is in is given up after five minutes unless it is held.
            let held = settle > 60.0;
            for (block, _) in batch {
                let id = LandblockId::new(block << 16 | 0xFFFF);
                landblock_manager::get_landblock(&mut l.ts.world, id, true, held);
            }
            l.advance(settle);
            // Every creature there: its number, its class, where it was put and where it is by now.
            let here: Vec<(u32, u32, Position, Position)> =
                landblock_manager::get_loaded_landblocks(&l.ts.world)
                    .into_iter()
                    .filter_map(|id| l.ts.world.landblock_manager.landblocks.get(id))
                    .flat_map(|b| b.get_all_world_objects_for_diagnostics())
                    .filter_map(|g| l.ts.world.objects.get(g))
                    .filter(|o| o.is_creature())
                    .filter_map(|o| {
                        Some((
                            o.guid.full(),
                            o.biota.weenie_class_id,
                            o.home()?,
                            o.location()?,
                        ))
                    })
                    .collect();
            let mut taken = vec![false; here.len()];
            for (block, spots) in batch {
                let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
                for (i, s) in spots.iter().enumerate() {
                    for (k, (guid, class, put, _)) in here.iter().enumerate() {
                        if *class == s.class {
                            let (_, d) = off(&s.at, put);
                            if d < MEANT || *guid == s.guid {
                                pairs.push((d, i, k));
                            }
                        }
                    }
                }
                pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut found: BTreeMap<usize, (f32, usize)> = BTreeMap::new();
                for (d, i, k) in pairs {
                    if !taken[k] && !found.contains_key(&i) {
                        taken[k] = true;
                        found.insert(i, (d, k));
                    }
                }
                for (i, s) in spots.iter().enumerate() {
                    let what = match found.get(&i) {
                        Some((d, k)) => {
                            let (_, _, put, now) = &here[*k];
                            let down = s.at.position_z - now.position_z;
                            let fell = down > FELL && off(put, now).0 < ASIDE;
                            if s.scattered || (!fell && *d <= ON_THE_SPOT) {
                                on += 1;
                                walked += usize::from(off(put, now).0 > ON_THE_SPOT);
                                continue;
                            }
                            let (what, far, to) = if fell {
                                fallen_down += 1;
                                ("fell", down, now)
                            } else {
                                moved += 1;
                                ("moved", *d, put)
                            };
                            format!(
                                "{what} {far:.2}\t{:.3}\t{:.3}\t{:.3}",
                                to.position_x, to.position_y, to.position_z
                            )
                        }
                        None => {
                            missing += 1;
                            "missing\t\t\t".to_owned()
                        }
                    };
                    let Some(h) = probe(&mut l, s.class) else {
                        continue;
                    };
                    let w = &mut l.ts.world;
                    let there = tried(w, h, &s.at, 0.0);
                    let higher = tried(w, h, &s.at, 0.05);
                    println!(
                        "SPOT\t{:04X}\t{:08X}\t{}\t{}\t{:04X}\t{:.3}\t{:.3}\t{:.3}\t{what}\t{there}\t{higher}",
                        block,
                        s.guid,
                        s.class,
                        s.by,
                        s.at.cell() & 0xFFFF,
                        s.at.position_x,
                        s.at.position_y,
                        s.at.position_z,
                    );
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
                n * BATCH + batch.len(),
                mine.len(),
                started.elapsed().as_secs_f64()
            );
        }
        println!(
            "{total} creatures: {on} on the spot ({walked} of them walked off since), \
             {moved} moved, {fallen_down} fell, {missing} missing"
        );
    }
}
