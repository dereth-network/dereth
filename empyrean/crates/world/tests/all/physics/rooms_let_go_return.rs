//! Divergence: V278
//! An object in a Holtburg building's room, seen by the server and the client together: the player
//! walks two blocks south, out of the server's create set and out of the client's nearest blocks,
//! and back. The client lets the room go and the object leaves its world; it forgets the object
//! 25 s after, as the game does. The server forgets it after 21 s (V278), so on any return after
//! that it creates the object again and the client stands it back in its room; on a return before
//! that it sends nothing, and the client, which still holds the object, stands it back itself.
//! The server's creates are the client's input, byte for byte.
//! Fixture: the retail dats in the real-content tier: the server's world over them and the
//! client's world built from them with no device.

#[cfg(feature = "real-content")]
mod real_content {
    use std::sync::Arc;
    use std::time::Duration;

    use dereth_client_net::client_session::SessionEvent;
    use dereth_client_runtime::objects::ObjectStream;
    use dereth_client_runtime::scene::SceneConfig;
    use dereth_client_runtime::world_state::WorldState;
    use dereth_physics::LandSource as _;
    use dereth_primitives::{CellId, LandblockId, LocalTime, ObjectId, ServerTime};
    use empyrean_common::clock::ClockSnapshot;
    use empyrean_common::dotnet::datetime::DotNetDateTime;
    use empyrean_dat::{DatManager, RealDats};
    use empyrean_entity::enums::PropertyDataId;
    use empyrean_entity::{ObjectGuid, Position};
    use empyrean_world::network::game_messages::game_message;
    use empyrean_world::physics::phys_ext;
    use empyrean_world::world_objects::kinds::KindData;
    use empyrean_world::world_objects::world_object::WorldObject;
    use empyrean_world::World;

    /// The portal's setup, which the client reads from the retail dats.
    const PORTAL_SETUP: u32 = 0x0200_01B3;
    const HOME: u16 = 0xA9B4;
    const SOUTH: u16 = 0xA9B2;
    const PLAYER: u32 = 0x5000_0001;
    const OBJECT: u32 = 0x7000_0001;
    /// The client's frame and the server's tick.
    const STEP: f64 = 0.05;

    fn dats() -> Arc<DatManager> {
        let dir = dereth_dat::testing::dat_dir();
        let real = RealDats::open(&dir).unwrap_or_else(|e| {
            panic!(
                "the real-content tier needs the retail dats under {} (DERETH_TEST_DAT_DIR): {e}",
                dir.display()
            )
        });
        DatManager::initialize(Arc::new(real)).expect("the retail dats initialize")
    }

    /// The server: the retail land round Holtburg, the portal's setup with a body.
    fn server() -> World {
        let mut w = World::new(
            ClockSnapshot {
                portal_year_ticks: 0.0,
                unix_time: 0.0,
                utc: DotNetDateTime::new(2026, 1, 1),
                monotonic: Duration::ZERO,
            },
            dats(),
        );
        for setup in [PORTAL_SETUP, empyrean_testkit::land::TEST_SETUP] {
            phys_ext::register_setup(&mut w, setup, empyrean_testkit::land::test_setup_geometry());
        }
        let blocks: Vec<u16> = (0xB1..=0xB5)
            .flat_map(|y| (0xA8..=0xAA).map(move |x| (x << 8) | y))
            .collect();
        for &b in &blocks {
            empyrean_world::managers::landblock_manager::get_landblock(
                &mut w,
                empyrean_entity::LandblockId::new(u32::from(b) << 16 | 0xFFFF),
                false,
                false,
            );
        }
        for &b in &blocks {
            phys_ext::load_landblock(&mut w, b);
            let adj: Vec<u16> = blocks
                .iter()
                .copied()
                .filter(|&o| {
                    o != b && phys_ext::get_block_dist(u32::from(o) << 16, u32::from(b) << 16) <= 1
                })
                .collect();
            phys_ext::set_adjacents(&mut w, b, adj);
        }
        w
    }

    fn spawn(w: &mut World, guid: u32, kind: KindData, player: bool, setup: u32, at: Position) {
        let g = ObjectGuid::new(guid);
        let mut o = WorldObject {
            guid: g,
            container: player.then(Box::default),
            creature: player.then(Box::default),
            player: player.then(Box::default),
            kind,
            ..Default::default()
        };
        o.set_property(PropertyDataId::Setup, setup);
        o.set_location(Some(at));
        o.current_landblock = Some(empyrean_entity::LandblockId::new(at.cell()));
        w.objects.insert(o).expect("a fresh guid");
        if player {
            let session = empyrean_net::SessionId {
                client_id: 1,
                generation: 1,
            };
            w.sessions.insert(
                session,
                empyrean_world::sessions::SessionData {
                    player: Some(g),
                    ..Default::default()
                },
            );
            game_message::start_capture();
        }
        assert!(
            phys_ext::add_world_object_physics(w, g),
            "{g:?} entered the world"
        );
    }

    /// The creates the server sent for the object since the last look, as the client receives
    /// them.
    fn creates_of_the_object() -> Vec<SessionEvent> {
        game_message::take_sent()
            .into_iter()
            .map(|(_, _, b)| b)
            .filter(|b| {
                b.starts_with(&0xF745u32.to_le_bytes())
                    && b.get(4..8) == Some(&OBJECT.to_le_bytes()[..])
            })
            .map(|b| SessionEvent::WorldObject {
                opcode: dereth_protocol::Opcode(0xF745),
                body: b[4..].to_vec(),
            })
            .collect()
    }

    fn server_position(p: &dereth_primitives::Position) -> Position {
        let o = p.frame.origin;
        Position::from_components(p.cell.0, o.x, o.y, o.z, 0.0, 0.0, 0.0, 1.0, false)
    }

    /// Both sides on one clock: the client's world and object stream, and the server's world.
    struct Both {
        store: Arc<dereth_dat::RetailDatStore>,
        cfg: SceneConfig,
        ws: WorldState,
        residency: dereth_client_runtime::world_build::BlockResidency,
        stream: ObjectStream,
        counters: dereth_client_runtime::world_objects::ObjectCounters,
        server: World,
        player: dereth_physics::PhysHandle,
        now: f64,
    }

    impl Both {
        fn new() -> (Self, dereth_primitives::Position) {
            let store = Arc::new(dereth_dat::testing::open_store().expect("the retail dats"));
            let cfg = SceneConfig {
                landblock: HOME,
                character: true,
                land_radius: 3,
                scenery_radius: 1,
                ..SceneConfig::default()
            };
            let (ws, residency) =
                dereth_client_runtime::world_build::load(&store, &cfg).expect("the client's world");
            let land = Arc::clone(ws.character.as_ref().expect("a body").land());
            // A room of one of Holtburg's buildings, seen from outside, and its floor.
            let room = dereth_world_data::env_cells::EnvCellLoader::new()
                .load_block(&store, HOME)
                .into_iter()
                .filter(|d| d.cell.flags & 1 != 0)
                .find_map(|d| dereth_client_runtime::travel::middle(&land, d.id))
                .expect("a room of Holtburg with a floor");
            let mut server = server();
            spawn(
                &mut server,
                OBJECT,
                KindData::WorldObject,
                false,
                PORTAL_SETUP,
                server_position(&room),
            );
            let start = Self::outdoors(&land, HOME);
            spawn(
                &mut server,
                PLAYER,
                KindData::Player,
                true,
                empyrean_testkit::land::TEST_SETUP,
                server_position(&start),
            );
            let player = phys_ext::physics_obj(&server, ObjectGuid::new(PLAYER)).expect("a body");
            let mut both = Self {
                store,
                cfg,
                ws,
                residency,
                stream: ObjectStream::new(),
                counters: Default::default(),
                server,
                player,
                now: 2.0,
            };
            both.walk(start);
            (both, room)
        }

        fn outdoors(
            land: &dereth_world_data::land_source::DatLandSource,
            block: u16,
        ) -> dereth_primitives::Position {
            let z = land
                .ground_height(LandblockId(block), 96.0, 96.0)
                .expect("the ground");
            dereth_primitives::Position::new(
                LandblockId(block).cell(1),
                dereth_primitives::Frame::new(
                    dereth_primitives::Vec3::new(96.0, 96.0, z + 0.5),
                    dereth_primitives::Quat::IDENTITY,
                ),
            )
        }

        /// One step of both: the server's look at the player's view, its creates handed to the
        /// client, and the client's frame with its object upkeep.
        fn step(&mut self) -> usize {
            self.now += STEP;
            self.server.now.portal_year_ticks = self.now;
            let _ = empyrean_world::physics::object_maint::destroy_objects(
                &mut self.server,
                self.player,
            );
            let creates = creates_of_the_object();
            for c in &creates {
                self.stream.apply_event(c, LocalTime(self.now));
            }
            self.ws.last_object_time = self.now;
            dereth_client_runtime::world_objects::sync_objects(
                &mut self.ws,
                &self.store,
                &self.cfg,
                &mut self.stream,
                &mut self.counters,
                &mut dereth_client_runtime::world_objects::NoAppearance,
            )
            .expect("the objects synchronise");
            let c = self.ws.character.as_mut().expect("a body");
            self.stream
                .sync_physics_at(&self.store, &mut c.world, LocalTime(self.now));
            c.update(LocalTime(self.now));
            self.stream.publish_physics_cells(&mut c.world);
            self.stream.use_time(
                ServerTime(self.now),
                None::<&mut dereth_client_net::client_session::Session<dereth_client_net::net::Net>>,
            );
            creates.len()
        }

        fn run(&mut self, seconds: f64) -> usize {
            let until = self.now + seconds;
            let mut creates = 0;
            while self.now < until {
                creates += self.step();
            }
            creates
        }

        /// The player goes to `to` on both sides: the server moves its body and looks at its
        /// view, the client's window follows the body and lets go what it moves out of.
        fn walk(&mut self, to: dereth_primitives::Position) {
            assert!(
                phys_ext::set_position(&mut self.server, self.player, &to),
                "the server put the player at {to:?}"
            );
            self.ws
                .character
                .as_mut()
                .expect("a body")
                .set_position_simple(to);
            if let (_, Some(actions)) =
                dereth_client_runtime::world_step::recenter(&mut self.ws, &self.cfg)
            {
                let _ = self.residency.queue(&mut self.ws, &self.cfg, &actions);
            }
            self.residency.stream(&mut self.ws, &self.store, &self.cfg);
            dereth_client_runtime::world_objects::release_objects_let_go(
                &mut self.ws,
                &mut self.stream,
            );
        }

        fn object_cell(&self) -> Option<CellId> {
            let c = self.ws.character.as_ref().expect("a body");
            let h = c.world.by_object_id(ObjectId(OBJECT))?;
            c.world.get(h)?.cell
        }

        fn object_held(&self) -> bool {
            self.stream.presence(ObjectId(OBJECT)).is_some()
        }
    }

    /// Divergence: V278
    ///
    /// **An object in a room the client let go is lost after 25 s and comes back when the player
    /// does, sent again by the server when it has forgotten it.** Away 10 s: the server still
    /// knows the object and sends nothing; the client still holds it and stands it back in its
    /// room. Away 23 s: the server has forgotten it and creates it again; the client, which still
    /// holds it, stands it in its room. Away 30 s: the client has forgotten it too, at 25 s; the
    /// server's create brings it back and it stands in its room.
    #[test]
    fn an_object_in_a_let_go_room_comes_back_when_the_player_does() {
        for away in [10.0, 23.0, 30.0] {
            let (mut both, room) = Both::new();
            let sent = both.run(1.0);
            assert_eq!(
                sent, 1,
                "away {away}: the server created the object once at the start"
            );
            assert_eq!(
                both.object_cell(),
                Some(room.cell),
                "away {away}: it stands in its room"
            );

            let land = Arc::clone(both.ws.character.as_ref().expect("a body").land());
            both.walk(Both::outdoors(&land, SOUTH));
            assert!(
                land.env_cell(room.cell).is_none(),
                "away {away}: the client let the room go"
            );
            assert_eq!(
                both.object_cell(),
                None,
                "away {away}: the object left the client's world"
            );
            let sent_away = both.run(away);
            assert_eq!(
                sent_away, 0,
                "away {away}: the server sent it while the player was away"
            );
            assert_eq!(
                both.object_held(),
                away < 25.0,
                "away {away}: the client holds the object only within its 25 s"
            );

            both.walk(Both::outdoors(&land, HOME));
            let sent_back = both.run(2.0);
            assert_eq!(
                sent_back,
                usize::from(away > 21.0),
                "away {away}: the server creates it again only once it has forgotten it"
            );
            assert!(
                both.object_held(),
                "away {away}: the client has the object again"
            );
            assert_eq!(
                both.object_cell(),
                Some(room.cell),
                "away {away}: the object stands in its room again"
            );
        }
    }
}
