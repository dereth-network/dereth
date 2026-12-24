//! Divergence: V-phasing
//! An instrument: what phasing costs two worlds whose players run about in the same place of each:
//! the time it takes of each world's own thread, the bytes it puts on the link to the hub, and the
//! bytes a player's client receives, beside the same crowd with phasing off.
//! Fixture: two virtual-time worlds through the hub's in-process routing, isolated stores and
//! synthetic dats whose motion tables move a body, as a world that moves its players needs, on flat
//! land; or (the real-content tier) the retail files, in Holtburg among its buildings.

mod run {
    //! Divergence: V-phasing
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use dereth_network_protocol::phase::PhaseMessage;
    use dereth_network_protocol::Message;
    use empyrean_entity::enums::PropertyDataId;
    use empyrean_entity::{ObjectGuid, Position};
    use empyrean_world::federation;

    use crate::federation::{seed, Land, Net, Seed, HOME};
    use crate::instruments::position_load::run::{
        lane, on_land, run_a_step, Layout, Runner, IP_UDP, STEP,
    };
    use crate::movement::player_movement::outdoor;

    /// A crowd: how many players run about at the same place of each of the two worlds, and
    /// whether the worlds phase.
    #[derive(Debug, Clone, Copy)]
    struct Crowd {
        players: usize,
        phasing: bool,
    }

    const FIRST: u32 = 0x5000_0001;
    /// How long is measured, in virtual seconds, after the crowd has run about for a while.
    const SECS: f64 = 60.0;
    /// How long the crowd runs about before its worlds phase, and how long everybody's coming into
    /// sight at once is measured before the rest.
    const WARM_UP_SECS: f64 = 3.0;
    const COMING_SECS: f64 = 5.0;
    /// How often each crowd is measured.
    const TIMES: usize = 3;
    /// Where the lanes' south-west corner is, in meters of [`HOME`]: they run round its middle.
    const CORNER: f32 = 192.0;

    #[derive(Debug, Default, Clone)]
    struct Cost {
        /// The world thread's time in each pass.
        passes: Vec<Duration>,
        /// The bytes of phase frames to the hub and from it.
        up: usize,
        down: usize,
    }

    /// A pass of the network on every world: what each owes the hub goes to it, and what it hands
    /// back is taken, timed for each world.
    fn pass(net: &mut Net, cost: &mut [Cost]) {
        let now = net.worlds[0].ts.world.now.monotonic.as_secs_f64();
        let mut took = vec![Duration::ZERO; net.worlds.len()];
        for i in 0..net.worlds.len() {
            let w = &mut net.worlds[i];
            let slug = w.slug;
            let start = Instant::now();
            federation::tick(&mut w.ts.world);
            let frames = federation::take_frames(&mut w.ts.world, 0);
            took[i] += start.elapsed();
            for f in frames {
                if let Ok(m) = PhaseMessage::from_json(&f) {
                    cost[i].up += f.len();
                    net.hub.receive_phase(&net.registry, slug, m, now);
                } else if let Ok(m) = Message::from_json(&f) {
                    net.hub.receive(&net.registry, slug, m, now);
                }
            }
        }
        net.hub.tick(&net.registry, now);
        for (slug, m) in net.hub.take_phase(now, &|_| usize::MAX) {
            let i = net.worlds.iter().position(|w| w.slug == slug);
            let i = i.expect("one of the worlds");
            let text = m.to_json();
            cost[i].down += text.len();
            let start = Instant::now();
            federation::on_link_frame(&mut net.worlds[i].ts.world, &text);
            took[i] += start.elapsed();
        }
        for (c, t) in cost.iter_mut().zip(took) {
            c.passes.push(t);
        }
    }

    fn step(net: &mut Net, runners: &mut [Vec<Runner>], cost: &mut [Cost]) {
        for (w, its) in net.worlds.iter_mut().zip(runners.iter_mut()) {
            w.ts.advance(STEP);
            run_a_step(&mut w.ts, its);
        }
        pass(net, cost);
    }

    /// The bytes a second each player's client receives, headers and all, of `slugs`' first world.
    fn received(net: &Net, players: usize) -> u64 {
        let w = &net.worlds[0];
        let mut bytes = 0;
        for id in w.clients.values() {
            let wire = w.ts.received_wire(*id);
            bytes += wire.bytes + wire.datagrams * IP_UDP;
        }
        bytes / players as u64
    }

    /// What a crowd cost the first of its two worlds: as everybody came into sight, and after.
    struct Measured {
        coming: Cost,
        cost: Cost,
        /// How many of the other world's a player is shown, and the bytes a second its client
        /// receives.
        shown: usize,
        to_client: f64,
    }

    fn measure(crowd: Crowd, land: &Land) -> Measured {
        let of = crowd.players;
        // On the retail files the players stand on the land, which a world of the same files
        // tells.
        let ground = match land {
            Land::Files(dats) => Some(empyrean_testkit::TestServer::with_dats(Arc::clone(dats))),
            _ => None,
        };
        let place = |i: usize| -> Position {
            let (x, y, _) = lane(Layout::Crowd, i, of);
            let p = outdoor(HOME, x - CORNER, y - CORNER, 20.0);
            ground.as_ref().map_or(p, |ts| on_land(ts, p))
        };
        let seeds: Vec<(Seed, Position)> = (0..of)
            .map(|i| {
                let n = u32::try_from(i).expect("few");
                let letter = |n: u32| char::from(b'a' + u8::try_from(n % 26).expect("a letter"));
                let name = format!("Run{}{}", letter(n / 26), letter(n));
                let name: &'static str = name.leak();
                (seed(name, FIRST + n, name), place(i))
            })
            .collect();
        let mut net = Net::on(&[("aa", &seeds), ("bb", &seeds)], land);
        if ground.is_some() {
            // The runners run straight through the town's walls, as no player's client would: each
            // world takes their clients' word for where they are rather than stop them, as it
            // agrees with a client that walks round the walls.
            use empyrean_world::managers::property_manager::modify_bool;
            use empyrean_world::world_objects::player_tick::refresh_movement_options;
            for w in &mut net.worlds {
                assert!(modify_bool(&w.ts.world, "player_server_movement", false));
                refresh_movement_options(&mut w.ts.world);
            }
        }
        for slug in ["aa", "bb"] {
            net.link(slug);
            for (s, _) in &seeds {
                net.enter(slug, *s);
            }
            let w = &mut net.world(slug).ts.world;
            for (s, _) in &seeds {
                // The motion table every player has, which its look names.
                let o = w
                    .objects
                    .get_mut(ObjectGuid::new(s.guid))
                    .expect("in the world");
                o.set_property(PropertyDataId::MotionTable, 0x0900_0001);
            }
        }
        for (s, _) in &seeds {
            for w in ["aa", "bb"] {
                net.say(w, s.name, "@dn on");
            }
        }
        let mut runners: Vec<Vec<Runner>> = Vec::new();
        for w in &mut net.worlds {
            let its = seeds.iter().enumerate().map(|(i, (s, _))| {
                let client = w.clients[s.name];
                Runner::start(&mut w.ts, client, s.guid, (Layout::Crowd, i, of))
            });
            runners.push(its.collect());
        }
        let mut cost = vec![Cost::default(); 2];
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = |secs: f64| (secs / STEP) as usize;
        for _ in 0..steps(WARM_UP_SECS) {
            step(&mut net, &mut runners, &mut cost);
        }
        for w in &mut net.worlds {
            w.ts.world.federation.settings.phasing.on = crowd.phasing;
        }
        let mut coming = vec![Cost::default(); 2];
        for _ in 0..steps(COMING_SECS) {
            step(&mut net, &mut runners, &mut coming);
        }
        let mut cost = vec![Cost::default(); 2];
        let before = received(&net, of);
        for _ in 0..steps(SECS) {
            step(&mut net, &mut runners, &mut cost);
        }
        #[allow(clippy::cast_precision_loss)]
        let to_client = (received(&net, of) - before) as f64 / SECS;
        let w = &net.worlds[0].ts.world;
        let shown = w.federation.phase.shown_to(FIRST).len();
        Measured {
            coming: coming.swap_remove(0),
            cost: cost.swap_remove(0),
            shown,
            to_client,
        }
    }

    /// A crowd measured a few times over. Each time goes the same, so what one pass takes is the
    /// least it took in any of them: what other programs took of the machine is left out.
    fn line(crowd: Crowd, land: &Land) -> String {
        let mut of_it = measure(crowd, land);
        for _ in 1..TIMES {
            let again = measure(crowd, land);
            for (cost, again) in [
                (&mut of_it.coming, again.coming),
                (&mut of_it.cost, again.cost),
            ] {
                for (p, a) in cost.passes.iter_mut().zip(again.passes) {
                    *p = (*p).min(a);
                }
            }
        }
        let coming = of_it.coming.passes.into_iter().max().unwrap_or_default();
        let (shown, to_client) = (of_it.shown, of_it.to_client);
        let Cost {
            mut passes,
            up,
            down,
        } = of_it.cost;
        passes.sort_unstable();
        let spent: Duration = passes.iter().sum();
        let ms = |d: Duration| d.as_secs_f64() * 1_000.0;
        #[allow(clippy::cast_precision_loss)]
        let kb = |bytes: usize| bytes as f64 / SECS / 1_024.0;
        format!(
            "{:>4} players a world, phasing {:<3}: {shown:>3} of theirs shown; {:>6.3}% of the world's thread; a pass {:>6.3} ms in the middle, {:>6.3} at 99.9%, {:>6.3} at most, {:>6.3} as they come; link {:>5.1} KB/s up, {:>5.1} down; a client {:>5.1} KB/s",
            crowd.players,
            if crowd.phasing { "on" } else { "off" },
            spent.as_secs_f64() / SECS * 100.0,
            ms(passes[passes.len() / 2]),
            ms(passes[passes.len() * 999 / 1_000]),
            ms(passes[passes.len() - 1]),
            ms(coming),
            kb(up),
            kb(down),
            to_client / 1_024.0,
        )
    }

    /// Prints one line a crowd.
    #[test]
    #[ignore = "instrument: prints what phasing costs two worlds whose players crowd one place; run explicitly by name"]
    fn phasing_load_of_two_worlds_that_crowd_one_place() {
        for players in [10, 30, 100] {
            for phasing in [false, true] {
                println!("{}", line(Crowd { players, phasing }, &Land::Running));
            }
        }
    }

    /// The same in Holtburg on the retail files, where its houses, walls and roofs stand among
    /// the runners: each phantom is put on what stands there.
    #[cfg(feature = "real-content")]
    #[test]
    #[ignore = "instrument: prints what phasing costs two worlds whose players crowd a town; run explicitly by name"]
    fn phasing_load_of_two_worlds_that_crowd_a_town() {
        let land = Land::Files(crate::support::real_content_bot::real::dats());
        for players in [30, 100] {
            for phasing in [false, true] {
                println!("{}", line(Crowd { players, phasing }, &land));
            }
        }
    }
}
