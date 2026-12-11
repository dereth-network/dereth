//! Divergence: V601
//! A closed door the server holds collides in its motion table's closed pose, from both faces.
//! The Facility Hub's doors (weenie 15451, setup `0x02000C9D`) have no spheres, only their parts'
//! BSP, and the setup's placement frame has both leaves swung about 0.9 m open on the door's local
//! -y side. A server body left in that pose stopped a body 1.4 m short of a door from that side,
//! out of use reach, and let it through the doorway from the other.
//! Fixture: the retail dats and `world.pack`, the hub landblock `0x8A02` loaded from the pack, in
//! the real-content tier.

#[cfg(feature = "real-content")]
mod real_content {
    use crate::support::creature_world::real_content::*;
    use dereth_physics::V3;
    use dereth_primitives::{CellId, Frame, Quat, Vec3};
    use empyrean_world::world_objects::door;

    const HUB: u16 = 0x8A02;
    /// Turned 180 degrees (w 0, z -1): their open leaves stood to the north.
    const NORTH_FAILING: [u32; 2] = [0x78A0_20C7, 0x78A0_209C];
    /// Turned the other way (w 1): their open leaves stood to the south.
    const SOUTH_FAILING: u32 = 0x78A0_2093;
    /// A human body (heritage 1, male).
    const WALKER: u32 = 0x0200_0001;
    /// How far out each walk starts, its step, and its steps (twice the start).
    const START: f32 = 2.5;
    const STEP: f32 = 0.1;
    const STEPS: usize = 50;
    /// Walks straight at the door's centre and 0.4 m to either side, across both leaves.
    const LANES: [f32; 3] = [-0.4, 0.0, 0.4];

    fn hub() -> H {
        let mut h = world();
        lm::get_landblock(
            &mut h.w,
            LandblockId::new(u32::from(HUB) << 16 | 0xFFFF),
            false,
            false,
        );
        settle(&mut h, 5);
        h
    }

    fn settle(h: &mut H, ticks: usize) {
        for _ in 0..ticks {
            h.advance(0.1);
            h.tick();
        }
    }

    /// The door's cell and centre.
    fn door_at(h: &H, g: ObjectGuid) -> (u32, Vec3) {
        let loc = h.o(g).location().expect("the door is placed");
        (
            loc.cell(),
            Vec3::new(loc.position_x, loc.position_y, loc.position_z),
        )
    }

    /// Where a walker stops, walking at the door from `side` (+1 north, -1 south) along `lane`:
    /// its distance north (or south) of the centre, and its cylinder distance to the door.
    fn walk(h: &mut H, g: ObjectGuid, side: f32, lane: f32) -> (f32, f32) {
        let (cell, centre) = door_at(h, g);
        let body = phys_ext::make_object(&mut h.w, WALKER, 0x7100_0001, true);
        let start = centre.add(Vec3::new(lane, START * side, 0.02));
        let pos = dereth_primitives::Position::new(CellId(cell), Frame::new(start, Quat::IDENTITY));
        assert!(
            phys_ext::enter_world(&mut h.w, body, &pos),
            "{:08X}: the walker stands {START} m out",
            g.full()
        );
        for _ in 0..STEPS {
            let cur = phys_ext::position(&h.w, body).expect("a body");
            let mut next = cur;
            next.frame.origin = cur.frame.origin.add(Vec3::new(0.0, -side * STEP, 0.0));
            let Some(t) = h.w.physics.transition(body, &cur, &next, false) else {
                break;
            };
            phys_ext::set_position_internal(&mut h.w, body, &t);
        }
        let end = phys_ext::position(&h.w, body).expect("a body");
        let door_body = phys_ext::physics_obj(&h.w, g).expect("the door's body");
        let (d, b) = (
            h.w.physics.get(door_body).expect("live"),
            h.w.physics.get(body).expect("live"),
        );
        let cyl = dereth_primitives::position::cylinder_distance(
            b.radius(),
            b.height(),
            &end,
            d.radius(),
            d.height(),
            &d.position,
        );
        phys_ext::destroy_object(&mut h.w, body);
        ((end.frame.origin.y - centre.y) * side, cyl)
    }

    /// Each lane stops a walker at the same distance from both faces, within the door's use reach.
    fn assert_two_sided(h: &mut H, g: ObjectGuid) {
        let reach = h.o(g).use_radius().unwrap_or(0.6);
        for lane in LANES {
            let (north, north_cyl) = walk(h, g, 1.0, lane);
            let (south, south_cyl) = walk(h, g, -1.0, lane);
            println!(
                "{:08X} lane {lane:+.1}: north {north:.3} m (reach {north_cyl:.3}), south \
                 {south:.3} m (reach {south_cyl:.3})",
                g.full()
            );
            for (face, at, cyl) in [("north", north, north_cyl), ("south", south, south_cyl)] {
                assert!(
                    at > 0.3,
                    "{:08X} lane {lane:+.1}: a walker from the {face} passed the closed door \
                     ({at:.3} m)",
                    g.full()
                );
                assert!(
                    cyl <= reach,
                    "{:08X} lane {lane:+.1}: a walker from the {face} stops {cyl:.3} m from the \
                     door, out of its {reach} m use reach",
                    g.full()
                );
            }
            assert!(
                (north - south).abs() <= STEP + 0.01,
                "{:08X} lane {lane:+.1}: the north face stops a walker {north:.3} m out and the \
                 south {south:.3} m",
                g.full()
            );
        }
    }

    #[test]
    fn a_closed_facility_hub_door_stops_a_body_alike_from_both_faces() {
        let mut h = hub();
        for g in NORTH_FAILING.into_iter().chain([SOUTH_FAILING]) {
            let g = ObjectGuid::new(g);
            assert!(!h.o(g).is_open(), "{:08X} starts closed", g.full());
            assert_two_sided(&mut h, g);
        }
    }

    #[test]
    fn a_facility_hub_door_opened_and_closed_again_stops_a_body_alike_from_both_faces() {
        let mut h = hub();
        let g = ObjectGuid::new(NORTH_FAILING[0]);
        door::open(&mut h.w, g, ObjectGuid::INVALID);
        settle(&mut h, 30);
        let (open_north, _) = walk(&mut h, g, 1.0, 0.0);
        assert!(open_north < 0.0, "the open door lets a walker through");
        door::close(&mut h.w, g, ObjectGuid::INVALID);
        settle(&mut h, 30);
        assert!(
            !phys_ext::get_physics_state(&h.w, g, PhysicsState::Ethereal),
            "the door is solid again"
        );
        assert_two_sided(&mut h, g);
    }
}
