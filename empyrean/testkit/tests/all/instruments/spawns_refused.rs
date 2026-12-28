//! ACE: Source/ACE.Server/Entity/Landblock.cs::AddWorldObjectInternal
//! An instrument: the creatures the world places in rooms, one line for each that the server
//! refuses or moves off its spot, with what is in the way there and whether it would stand 5 cm
//! higher. One put over a shaft falls to its floor: that isn't a refusal, and says how far.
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
    use empyrean_entity::enums::{PropertyDataId, PropertyFloat, PropertyInt, WeenieType};
    use empyrean_entity::{LandblockId, Position};
    use empyrean_world::managers::{event_manager, landblock_manager};
    use empyrean_world::physics::phys_ext;
    use empyrean_world::physics::weenie_object::WeenieObject;
    use empyrean_world::World;

    use crate::support::real_content_bot::real::{
        create_character_with, dats, pack, Loop, PackContent,
    };

    /// How long a landblock's generators get to make their creatures.
    const SETTLE_SECONDS: f64 = 12.0;
    /// Landblocks held at once.
    const BATCH: usize = 24;
    /// How far off a creature still counts as on its spot, and as the one that was meant.
    const ON_THE_SPOT: f32 = 0.1;
    const MEANT: f32 = 6.0;
    /// How far down, and how far aside, one that fell from its spot is looked for.
    const FALLEN: f32 = 30.0;
    const ASIDE: f32 = 2.5;
    /// How much lower than its spot a creature is that fell from it, rather than being moved.
    const FELL: f32 = 1.0;

    struct Spot {
        guid: u32,
        class: u32,
        by: u32,
        at: Position,
    }

    fn off(a: &Position, b: &Position) -> f32 {
        let (x, y, z) = (
            a.position_x - b.position_x,
            a.position_y - b.position_y,
            a.position_z - b.position_z,
        );
        (x * x + y * y + z * z).sqrt()
    }

    /// The placed creatures of every room, by landblock.
    fn spots(w: &World) -> BTreeMap<u32, Vec<Spot>> {
        let all = w.content.get_all_landblock_instances();
        let mut by: BTreeMap<u32, u32> = BTreeMap::new();
        for i in &all {
            for l in &i.landblock_instance_link {
                by.insert(l.child_guid, i.weenie_class_id);
            }
        }
        let mut out: BTreeMap<u32, Vec<Spot>> = BTreeMap::new();
        for i in all.iter().filter(|i| i.obj_cell_id & 0xFFFF >= 0x100) {
            let creature = w
                .content
                .get_cached_weenie(i.weenie_class_id)
                .is_some_and(|c| c.weenie_type == WeenieType::Creature);
            if creature {
                out.entry(i.obj_cell_id >> 16).or_default().push(Spot {
                    guid: i.guid,
                    class: i.weenie_class_id,
                    by: by.get(&i.guid).copied().unwrap_or(0),
                    at: Position::from_components(
                        i.obj_cell_id,
                        i.origin_x,
                        i.origin_y,
                        i.origin_z,
                        i.angles_x,
                        i.angles_y,
                        i.angles_z,
                        i.angles_w,
                        false,
                    ),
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
    /// `SPAWNS_EVENTS=one,two` starts those events first.
    #[test]
    #[ignore = "instrument: lists the creatures in rooms that the server refuses or moves; run explicitly by name"]
    #[allow(clippy::disallowed_methods)] // how long the run takes, for whoever runs it
    fn creatures_in_rooms_that_do_not_stand_where_they_were_put() {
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
        let mine: Vec<(u32, Vec<Spot>)> = spots(&l.ts.world)
            .into_iter()
            .filter(|(b, _)| only.as_ref().is_none_or(|o| o.contains(b)))
            .enumerate()
            .filter(|(i, _)| i % parts == part)
            .map(|(_, b)| b)
            .collect();
        let total: usize = mine.iter().map(|(_, p)| p.len()).sum();
        println!("{total} creatures in {} landblocks", mine.len());
        let (mut on, mut moved, mut fallen_down, mut missing) = (0, 0, 0, 0);
        for (n, batch) in mine.chunks(BATCH).enumerate() {
            let before = landblock_manager::get_loaded_landblocks(&l.ts.world);
            for (block, _) in batch {
                let id = LandblockId::new(block << 16 | 0xFFFF);
                landblock_manager::get_landblock(&mut l.ts.world, id, true, false);
            }
            l.advance(SETTLE_SECONDS);
            for (block, spots) in batch {
                let id = LandblockId::new(block << 16 | 0xFFFF);
                let here: Vec<(u32, Position)> =
                    l.ts.world
                        .landblock_manager
                        .landblocks
                        .expect(id)
                        .get_all_world_objects_for_diagnostics()
                        .into_iter()
                        .filter_map(|g| l.ts.world.objects.get(g))
                        .filter(|o| o.is_creature())
                        .filter_map(|o| Some((o.biota.weenie_class_id, o.location()?)))
                        .collect();
                let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
                for (i, s) in spots.iter().enumerate() {
                    for (k, (class, at)) in here.iter().enumerate() {
                        let d = off(&s.at, at);
                        if *class == s.class && d < MEANT {
                            pairs.push((d, i, k));
                        }
                    }
                }
                pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut found: BTreeMap<usize, (f32, usize)> = BTreeMap::new();
                let mut taken = vec![false; here.len()];
                for (d, i, k) in pairs {
                    if !taken[k] && !found.contains_key(&i) {
                        taken[k] = true;
                        found.insert(i, (d, k));
                    }
                }
                let mut fallen: Vec<(f32, usize, usize)> = Vec::new();
                for (i, s) in spots.iter().enumerate() {
                    for (k, (class, at)) in here.iter().enumerate() {
                        let down = s.at.position_z - at.position_z;
                        let mut level = *at;
                        level.position_z = s.at.position_z;
                        if *class == s.class
                            && !taken[k]
                            && !found.contains_key(&i)
                            && (0.0..FALLEN).contains(&down)
                            && off(&s.at, &level) < ASIDE
                        {
                            fallen.push((down, i, k));
                        }
                    }
                }
                fallen.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (down, i, k) in fallen {
                    if !taken[k] && !found.contains_key(&i) {
                        taken[k] = true;
                        found.insert(i, (down, k));
                    }
                }
                for (i, s) in spots.iter().enumerate() {
                    let what = match found.get(&i) {
                        Some((d, _)) if *d <= ON_THE_SPOT => {
                            on += 1;
                            continue;
                        }
                        Some((d, k)) => {
                            let to = &here[*k].1;
                            let fell = s.at.position_z - to.position_z > FELL;
                            if fell {
                                fallen_down += 1;
                            } else {
                                moved += 1;
                            }
                            format!(
                                "{} {d:.2}\t{:.3}\t{:.3}\t{:.3}",
                                if fell { "fell" } else { "moved" },
                                to.position_x,
                                to.position_y,
                                to.position_z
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
        println!("{total} creatures: {on} on the spot, {moved} moved, {fallen_down} fell, {missing} missing");
    }
}
