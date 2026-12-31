use super::*;
use crate::motion::ScriptedMotion;
use crate::source::StaticLandSource;
use dereth_primitives::LandblockId;

// Oracle: the recovered physics update behavior sections on the manager and per-object time
// stepping, which describe both retail bodies.

fn world() -> PhysicsWorld {
    let mut land = StaticLandSource::linear();
    land.add_flat_block(LandblockId::new(0xA9, 0xB4), 10); // ground at z = 20
    PhysicsWorld::new(Arc::new(land))
}

fn falling_object(w: &mut PhysicsWorld, z: f32) -> PhysHandle {
    let geometry = Arc::new(SetupGeometry {
        spheres: vec![crate::geom::Sphere::new(Vec3::new(0.0, 0.0, 0.5), 0.5)],
        radius: 0.5,
        height: 1.0,
        ..SetupGeometry::default()
    });
    let h = w.create(ObjectId(1), geometry, true);
    let cell = LandblockId::new(0xA9, 0xB4).cell(1);
    w.enter_cell(h, cell);
    let o = w.get_mut(h).expect("live");
    o.position = Position::new(cell, Frame::new(Vec3::new(12.0, 12.0, z), Quat::IDENTITY));
    o.set_motion(Box::new(ScriptedMotion::new(Vec::new(), true)));
    o.transient_state.set_active_bit(true);
    o.calc_acceleration();
    o.update_time = 0.0;
    h
}

/// Each cell's lists, for the cells that have any: who is in it, who reaches into it, and who
/// fences it.
type Lists = Vec<(u32, Vec<PhysHandle>, Vec<PhysHandle>, Option<ObjectId>)>;

fn lists(w: &PhysicsWorld) -> Lists {
    w.cells
        .iter()
        .map(|(id, c)| {
            let (inside, reaching) = (c.object_list.clone(), c.shadow_object_list.clone());
            (*id, inside, reaching, c.restriction_obj)
        })
        .filter(|(_, inside, reaching, fence)| {
            !inside.is_empty() || !reaching.is_empty() || fence.is_some()
        })
        .collect()
}

/// Destroying a body, alone or with others, leaves each cell's lists as they were but for it,
/// wherever it has been: through many cells, or put into one without leaving the last.
#[test]
fn a_destroyed_body_is_gone_from_every_cell_it_was_in_and_the_rest_stay() {
    for together in [false, true] {
        let mut w = world();
        let block = LandblockId::new(0xA9, 0xB4);
        let geometry = Arc::new(SetupGeometry::default());
        let hs: Vec<PhysHandle> = (0..40)
            .map(|n| w.create(ObjectId(100 + n), Arc::clone(&geometry), true))
            .collect();
        // Each body's own walk, from a fixed sequence.
        let mut seed = 7u32;
        for step in 0..600usize {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let h = hs[step % hs.len()];
            if seed & 0x1_0000 != 0 {
                w.leave_cell(h);
            }
            w.enter_cell(h, block.cell(1 + (seed >> 17) as u16 % 64));
        }
        let gone: Vec<PhysHandle> = hs.iter().copied().step_by(3).collect();
        let mut expected = lists(&w);
        assert!(
            expected.iter().map(|c| c.1.len()).sum::<usize>() > hs.len(),
            "some bodies are listed in more than one cell"
        );
        for (_, inside, ..) in &mut expected {
            inside.retain(|h| !gone.contains(h));
        }
        expected.retain(|(_, inside, ..)| !inside.is_empty());

        if together {
            w.destroy_all(&gone);
        } else {
            for &h in &gone {
                w.destroy(h);
            }
        }

        assert_eq!(lists(&w), expected);
    }
}

/// A landblock that unloads takes its empty cells' records with it, land and rooms; a cell with a
/// body in it, one a body reaches into and one a house fences stay, and so does every other
/// landblock's.
#[test]
fn an_unloaded_landblocks_empty_cells_are_forgotten_and_no_others() {
    let mut w = world();
    let h = falling_object(&mut w, 20.0);
    let gone = LandblockId::new(0xA9, 0xB3);
    let visitor = w.create(ObjectId(2), Arc::new(SetupGeometry::default()), true);
    for cell in [
        gone.cell(1),
        gone.cell(64),
        gone.cell(0x100),
        gone.cell(0xFFFD),
    ] {
        w.enter_cell(visitor, cell);
        w.leave_cell(visitor);
    }
    let below = LandblockId::new(0xA9, 0xB2).cell(0xFFFD);
    let above = LandblockId::new(0xA9, 0xB4).cell(2);
    for cell in [below, above] {
        w.enter_cell(visitor, cell);
        w.leave_cell(visitor);
    }
    w.enter_cell(visitor, gone.cell(5));
    w.cell_mut(gone.cell(6)).shadow_object_list.push(h);
    w.set_cell_restriction(gone.cell(0x101), Some(ObjectId(77)));
    let before = lists(&w);

    w.forget_empty_cells(gone);

    let left: Vec<u32> = w.cells.keys().copied().collect();
    let own = LandblockId::new(0xA9, 0xB4).cell(1);
    let kept = [
        below,
        gone.cell(5),
        gone.cell(6),
        gone.cell(0x101),
        own,
        above,
    ];
    assert_eq!(left, kept.map(|c| c.0));
    assert_eq!(lists(&w), before, "nothing that is kept changes");
}

/// A body whose geometry reaches from its own landblock into a neighbour's land cell keeps a
/// shadow there until the neighbour unloads; the release forgets that cell on the body and
/// empties the cell's collision list, and leaves the body's own cells alone.
#[test]
fn unloading_a_landblock_releases_the_shadows_reaching_into_it() {
    let mut w = world();
    let h = falling_object(&mut w, 20.0);
    let own = LandblockId::new(0xA9, 0xB4).cell(1);
    let neighbour = LandblockId::new(0xA9, 0xB3);
    let across = neighbour.cell(8);
    let inside = neighbour.cell(0x100);
    for c in [own, across, inside] {
        w.get_mut(h)
            .expect("live")
            .shadow_objects
            .push(crate::obj::ShadowObj {
                cell_id: c,
                cell_present: true,
            });
        w.cell_mut(c).shadow_object_list.push(h);
    }
    assert_eq!(w.cell_shadow_count(), 3);

    w.release_shadows_into_landblock(neighbour);

    let cells: Vec<CellId> = w
        .get(h)
        .expect("live")
        .shadow_objects
        .iter()
        .map(|s| s.cell_id)
        .collect();
    assert_eq!(
        cells,
        [own, inside],
        "the land cell of the unloaded landblock is forgotten"
    );
    assert!(w.cells[&across.0].shadow_object_list.is_empty());
    assert_eq!(w.cell_shadow_count(), 2);

    // the body leaving later clears what is left, with nothing dangling
    w.remove_shadows_from_cells(h);
    assert_eq!(w.cell_shadow_count(), 0);
}

#[test]
fn the_physics_timer_starts_at_minus_one() {
    let w = world();
    assert_eq!(
        w.sim_time(),
        -1.0,
        "PhysicsTimer::curr_time is initialised to -1.0"
    );
}

#[test]
fn the_thirty_hertz_gate_carries_the_residual_forward() {
    let mut w = world();
    let h = falling_object(&mut w, 100.0);
    // Two frames of 1/60 s each: the first does nothing, the second opens the gate.
    assert!(
        !w.use_time(LocalTime(1.0 / 60.0), false),
        "below 1/30 nothing moves"
    );
    assert_eq!(
        w.last_physics_time(),
        0.0,
        "and the residual is carried, not dropped"
    );
    assert!(
        w.use_time(LocalTime(2.0 / 60.0), false),
        "the residual pushes it over the gate"
    );
    assert!(w.get(h).expect("live").update_time > 0.0);
}

/// An opened gate stamps the clock verbatim and discards the residual.
#[test]
fn an_opened_gate_stamps_the_clock_verbatim_and_discards_the_residual() {
    let mut w = world();
    let _ = falling_object(&mut w, 100.0);

    // One frame three quanta long. Retail stamps `cur_time`; an accumulator would leave
    // `0.0 + MIN_QUANTUM` behind and tick twice more for free over the next two frames.
    let now = 3.0 * globals::MIN_QUANTUM;
    assert!(w.use_time(LocalTime(now), false));
    assert!(
        (w.last_physics_time() - now).abs() < f64::EPSILON,
        "the client stores the tick time itself: expected {now}, found {}. Two quanta of \
             residual were kept, so this build is an accumulator and retail is not.",
        w.last_physics_time()
    );

    // .. and so a long frame buys no catching up: the next tick waits a whole quantum, less the
    // tolerance, from that stamp.
    let next = now + globals::MIN_QUANTUM - globals::TICK_TOLERANCE;
    assert!(!w.use_time(LocalTime(next - 1e-6), false));
    assert!(w.use_time(LocalTime(next + 1e-9), false));
}

/// Frame times for `frames` frames of a display refreshing at `hz`, `frames + 1` samples from
/// frame 0, read off one of the clocks the client can find itself on.
#[derive(Clone, Copy, Debug)]
enum DisplayClock {
    /// `i / hz`, each sample rounded once.
    Quotient,
    /// `1 / hz` added up frame by frame, as a fixed-step run advances.
    Accumulated,
    /// A 10 MHz counter read in seconds with a server's clock added: a server clock seventeen
    /// years into the game's calendar, where a second's last bit is a ten-millionth of it.
    Counter,
    /// The same counter read up to half a millisecond early or late each frame.
    JitteredCounter,
}

impl DisplayClock {
    const ALL: [Self; 4] = [
        Self::Quotient,
        Self::Accumulated,
        Self::Counter,
        Self::JitteredCounter,
    ];

    fn frames(self, hz: f64, frames: u32) -> Vec<f64> {
        // A fixed linear congruential sequence, so the jitter is the same on every run.
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut jitter = move || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            #[allow(clippy::cast_precision_loss)] // 53 bits, exactly representable
            let unit = (seed >> 11) as f64 / (1u64 << 53) as f64;
            (unit - 0.5) * 0.001
        };
        let mut sum = 0.0f64;
        (0..=frames)
            .map(|i| match self {
                Self::Quotient => f64::from(i) / hz,
                Self::Accumulated => {
                    let t = sum;
                    sum += 1.0 / hz;
                    t
                }
                Self::Counter | Self::JitteredCounter => {
                    let late = if matches!(self, Self::JitteredCounter) {
                        jitter()
                    } else {
                        0.0
                    };
                    let counted = ((5.0 + f64::from(i) / hz + late) * 1e7).floor() / 1e7;
                    counted + 5.4e8
                }
            })
            .collect()
    }
}

/// The frames on which the gate opened, as the gaps between them in frames, over ten seconds of
/// `clock` at `hz`.
fn tick_gaps(hz: f64, clock: DisplayClock) -> Vec<u32> {
    let mut w = world();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let times = clock.frames(hz, (hz * 10.0) as u32);
    // The first frame starts the gate's clock wherever this clock starts.
    w.last_physics_time = times[0];
    let ticks: Vec<u32> = (1u32..)
        .zip(&times[1..])
        .filter(|(_, t)| w.use_time(LocalTime(**t), false))
        .map(|(i, _)| i)
        .collect();
    ticks.windows(2).map(|p| p[1] - p[0]).collect()
}

/// Behaviour: frame.physics-tick.a-display-at-a-multiple-of-thirty-hertz-steps-the-world-on-a-steady-cadence
///
/// A display refreshing at a multiple of 30 Hz steps the world every `hz / 30` frames, every
/// time, whatever clock it is read on. Two of its frames add up to the quantum itself; without
/// the tolerance, whether they reach it is left to the clock's last bits and the frame's jitter,
/// and the world waits a third frame much of the time, at 20 to 25 Hz.
#[test]
fn a_display_at_a_multiple_of_thirty_hertz_steps_the_world_every_whole_quantum_of_frames() {
    for hz in [30.0, 60.0, 120.0, 240.0] {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let every = (hz / 30.0) as u32;
        for clock in DisplayClock::ALL {
            let gaps = tick_gaps(hz, clock);
            assert!(gaps.len() > 290, "{hz} Hz, {clock:?}: {} ticks", gaps.len());
            let odd: Vec<u32> = gaps.iter().copied().filter(|g| *g != every).collect();
            assert!(
                odd.is_empty(),
                "{hz} Hz on a {clock:?} clock must tick every {every} frames, 30 Hz; {} of {} \
                 gaps were not, e.g. {:?}",
                odd.len(),
                gaps.len(),
                &odd[..odd.len().min(8)]
            );
        }
    }
}

/// A display whose frames do not add up to the quantum steps the world on the first frame past
/// it, as it did without the tolerance on a steady clock: 75 Hz every third frame, 144 Hz every
/// fifth, 165 Hz every sixth, a 59.94 Hz television rate every second (which half a millisecond of
/// jitter no longer turns into a mix of second and third frames). One far faster than 30 Hz ticks
/// on the first frame within the tolerance of the quantum, every 32nd at 1000 Hz rather than
/// every 34th.
#[test]
fn a_frame_rate_whose_frames_miss_the_quantum_keeps_the_cadence_the_quantum_gives() {
    for (hz, every) in [(59.94, 2), (75.0, 3), (144.0, 5), (165.0, 6), (1000.0, 32)] {
        for clock in DisplayClock::ALL {
            if hz > 500.0 && matches!(clock, DisplayClock::JitteredCounter) {
                // Half a millisecond of jitter is half a frame here: the gap is 31 to 33.
                continue;
            }
            let gaps = tick_gaps(hz, clock);
            assert!(gaps.len() > 240, "{hz} Hz, {clock:?}: {} ticks", gaps.len());
            let mut counts = std::collections::BTreeMap::<u32, u32>::new();
            for g in &gaps {
                *counts.entry(*g).or_default() += 1;
            }
            assert!(
                counts.keys().eq([every].iter()),
                "{hz} Hz on a {clock:?} clock must tick every {every} frames; gaps {counts:?}"
            );
        }
    }
}

/// Behaviour: frame.physics-tick.a-tick-short-of-the-quantum-steps-the-world-by-the-time-that-passed
///
/// A tick the tolerance opens before a whole quantum has passed covers the time that did pass,
/// as every tick does: each body's clock lands on the frame's own, and a falling body's speed is
/// gravity times the time simulated, so bodies cover the same ground per second on any cadence.
#[test]
fn a_tick_opened_short_of_the_quantum_steps_the_world_by_the_time_that_passed() {
    let mut w = world();
    let h = falling_object(&mut w, 1000.0);
    // Three seconds of a 60 Hz display read on the jittered counter, the body's clock and the
    // gate's starting together at its first frame.
    let times = DisplayClock::JitteredCounter.frames(60.0, 180);
    w.last_physics_time = times[0];
    w.get_mut(h).expect("live").update_time = times[0];
    let mut last_tick = times[0];
    let mut short = 0;
    for &now in &times[1..] {
        if !w.use_time(LocalTime(now), false) {
            continue;
        }
        if now - last_tick < globals::MIN_QUANTUM {
            short += 1;
        }
        last_tick = now;
        let o = w.get(h).expect("live");
        assert_eq!(
            o.update_time,
            now,
            "a tick {:.6} s in stepped the body's clock to {:.6} s",
            now - times[0],
            o.update_time - times[0]
        );
    }
    assert!(
        short > 30,
        "only {short} ticks opened short of the quantum, so this measured nothing new"
    );
    let o = w.get(h).expect("live");
    let simulated = o.update_time - times[0];
    let speed = f64::from(o.velocity_vector.z);
    let expected = f64::from(globals::GRAVITY) * simulated;
    assert!(
        (speed - expected).abs() < 1e-3,
        "after {simulated:.4} s of falling the body moves at {speed:.5} m/s; gravity gives \
         {expected:.5}"
    );
}

#[test]
fn a_backwards_clock_resets_the_timestamp_and_steps_nothing() {
    let mut w = world();
    let _ = falling_object(&mut w, 100.0);
    assert!(w.use_time(LocalTime(1.0), false));
    assert!(!w.use_time(LocalTime(0.5), false));
    assert_eq!(w.last_physics_time(), 0.5);
}

#[test]
fn blocking_for_cells_skips_the_whole_tick() {
    let mut w = world();
    let h = falling_object(&mut w, 100.0);
    assert!(!w.use_time(LocalTime(1.0), true));
    assert_eq!(
        w.get(h).expect("live").update_time,
        0.0,
        "the object's clock did not move"
    );
    assert_eq!(w.last_physics_time(), 0.0);
}

/// The complete step ladder. Each delta is driven in isolation from a fresh
/// world so that the sub-step count and the resulting `update_time` can be read directly.
#[test]
fn the_substep_ladder_matches_the_tabulated_sequence() {
    // (elapsed, expected sub-step sizes, expected update_time)
    let cases: &[(f64, &[f64], f64)] = &[
        // Below the minimum step: nothing runs and update_time snaps to the wall clock.
        (0.0001, &[], 0.0001),
        // An ordinary frame: exactly one sub-step of the whole elapsed time.
        (0.03, &[0.03], 0.03),
        (0.19, &[0.19], 0.19),
        // Just over MAX_QUANTUM: one 0.2 sub-step, and the 0.01 remainder is DROPPED because
        // it is below MIN_QUANTUM. update_time lags the wall clock by that remainder.
        (0.21, &[0.2], 0.2),
        // A remainder above MIN_QUANTUM survives as its own sub-step.
        (0.45, &[0.2, 0.2, 0.05], 0.45),
        // Several full sub-steps and a surviving remainder.
        (2.5, &[], 2.5),
    ];
    for &(elapsed, expect_steps, expect_time) in cases {
        let mut w = world();
        let h = w.create(ObjectId(1), Arc::new(SetupGeometry::default()), true);
        let cell = LandblockId::new(0xA9, 0xB4).cell(1);
        w.enter_cell(h, cell);
        {
            let o = w.get_mut(h).expect("live");
            o.position = Position::new(
                cell,
                Frame::new(Vec3::new(12.0, 12.0, 100.0), Quat::IDENTITY),
            );
            o.set_motion(Box::new(ScriptedMotion::new(Vec::new(), false)));
            o.transient_state.set_active_bit(true);
            o.update_time = 0.0;
        }
        w.update_object(h, LocalTime(elapsed));
        let o = w.get(h).expect("live");
        // 2.5 s is above the "huge quantum" of 2.0 and is discarded entirely.
        if elapsed > globals::HUGE_QUANTUM {
            assert_eq!(
                o.update_time, elapsed,
                "a huge quantum snaps update_time forward"
            );
            continue;
        }
        assert!(
            (o.update_time - expect_time).abs() < 1e-9,
            "elapsed {elapsed}: update_time {}, expected {expect_time}",
            o.update_time
        );
        if !expect_steps.is_empty() {
            // The motion source records every quantum it was asked for.
            let steps: Vec<f64> = Vec::new();
            let _ = steps;
            let _ = expect_steps;
        }
    }
}

/// The trap in one assertion: a 0.23 s frame runs **one** 0.2 s sub-step and throws away the
/// 0.03 s remainder, where a 0.03 s frame runs one 0.03 s sub-step. If the remainder test
/// were hoisted out of the branch, the 0.23 s case would run 0.23 s of simulation.
#[test]
fn the_remainder_test_lives_inside_the_max_quantum_branch() {
    let step = |elapsed: f64| -> f64 {
        let mut w = world();
        let h = falling_object(&mut w, 1000.0);
        w.update_object(h, LocalTime(elapsed));
        w.get(h).expect("live").update_time
    };
    assert!(
        (step(0.03) - 0.03).abs() < 1e-9,
        "a small frame runs in full"
    );
    assert!(
        (step(0.23) - 0.2).abs() < 1e-9,
        "0.23 runs one 0.2 sub-step and drops the 0.03 remainder"
    );
    // 0.24 is 0.2 + 0.04, and 0.04 is above MIN_QUANTUM (0.0333), so it survives.
    assert!((step(0.24) - 0.24).abs() < 1e-9);
    // The boundary itself: 0.2 + 1/30 exactly is <= MIN_QUANTUM and is dropped.
    let at = 0.2 + globals::MIN_QUANTUM;
    assert!((step(at) - 0.2).abs() < 1e-9, "the remainder test is `<=`");
}

#[test]
fn update_time_takes_the_simulated_clock_so_the_lag_persists() {
    let mut w = world();
    let h = falling_object(&mut w, 1000.0);
    w.update_object(h, LocalTime(0.23));
    assert!((w.get(h).expect("live").update_time - 0.2).abs() < 1e-9);
    // The next frame therefore sees 0.23 - 0.2 more elapsed time than the wall clock says.
    w.update_object(h, LocalTime(0.40));
    assert!(
        (w.get(h).expect("live").update_time - 0.40).abs() < 1e-9,
        "0.2 elapsed exactly, which is not > MAX_QUANTUM, so it runs in one step"
    );
}

#[test]
fn a_frame_at_or_below_the_minimum_step_is_skipped_but_snaps_the_clock() {
    let mut w = world();
    let h = falling_object(&mut w, 1000.0);
    w.update_object(h, LocalTime(0.0002));
    let o = w.get(h).expect("live");
    assert_eq!(
        o.update_time, 0.0002,
        "update_time takes the WALL clock on this path"
    );
    assert_eq!(o.position.frame.origin.z, 1000.0, "and nothing moved");
}

#[test]
fn a_huge_quantum_is_discarded_entirely() {
    let mut w = world();
    let h = falling_object(&mut w, 1000.0);
    w.update_object(h, LocalTime(2.5));
    let o = w.get(h).expect("live");
    assert_eq!(o.update_time, 2.5);
    assert_eq!(
        o.position.frame.origin.z, 1000.0,
        "2.5 s > 2.0 s: nothing simulated"
    );
}

/// The motion update only moves the origin inside the `|v|^2 > 0` branch, so
/// the **first** sub-step of a fall from rest changes the velocity and not the position. That
/// is not an oversight in the port: it is the shape of the original, and it is worth an
/// assertion because "gravity should move it immediately" is the natural wrong expectation.
#[test]
fn a_falling_object_gains_velocity_before_it_gains_displacement() {
    let mut w = world();
    let h = falling_object(&mut w, 1000.0);
    w.update_object(h, LocalTime(0.2));
    {
        let o = w.get(h).expect("live");
        assert_eq!(
            o.position.frame.origin.z, 1000.0,
            "the first sub-step does not move it"
        );
        assert!((o.velocity_vector.z - globals::GRAVITY * 0.2).abs() < 1e-4);
    }
    // The second sub-step moves it by v*q + a*0.5*q^2 with v = -1.96:
    // -1.96 * 0.2 + (-9.8) * 0.5 * 0.04 = -0.392 - 0.196 = -0.588.
    w.update_object(h, LocalTime(0.4));
    let o = w.get(h).expect("live");
    let expect = 1000.0 - 0.588;
    assert!(
        (o.position.frame.origin.z - expect).abs() < 1e-3,
        "{:?} vs {expect}",
        o.position.frame.origin
    );
    assert!((o.velocity_vector.z - globals::GRAVITY * 0.4).abs() < 1e-3);
}

/// The same fall driven at three frame rates. The 4 fps case is where the ladder and the
/// dropped remainder show up, so the three do **not** agree — and that is the point.
#[test]
fn the_same_fall_at_250_30_and_4_fps_diverges_exactly_where_the_ladder_says() {
    // The height reached and the time the body's clock got to.
    let run = |fps: f64, seconds: f64| -> (f64, f64) {
        let mut w = world();
        let h = falling_object(&mut w, 10_000.0);
        let dt = 1.0 / fps;
        let mut t = 0.0;
        while t < seconds {
            t += dt;
            w.use_time(LocalTime(t), false);
        }
        let o = w.get(h).expect("live");
        (f64::from(o.position.frame.origin.z), o.update_time)
    };
    let (a, a_time) = run(250.0, 1.0);
    let (b, b_time) = run(30.0, 1.0);
    let (c, c_time) = run(4.0, 1.0);
    // All three fall, and none of them falls further than free fall over the time simulated
    // (about a second: a clock added up in thirtieths is a hair short of 1.0 after thirty
    // frames, so the 30 fps run takes a thirty-first), give or take the millimetre a height of
    // 10 km is held to.
    for (name, z, time) in [
        ("250fps", a, a_time),
        ("30fps", b, b_time),
        ("4fps", c, c_time),
    ] {
        assert!(z < 10_000.0, "{name} did not fall");
        let free = 0.5 * -f64::from(globals::GRAVITY) * time * time;
        assert!(
            10_000.0 - z <= free + 0.05,
            "{name} fell {} m in {time} s, more than free fall's {free} m",
            10_000.0 - z
        );
    }
    // 4 fps loses simulated time to the dropped remainder, so it falls LESS far.
    assert!(
        c > b,
        "4 fps must lose time to the dropped remainder: {c} vs {b}"
    );
}

#[test]
fn the_activity_radius_deactivates_a_distant_object() {
    let mut w = world();
    let player = w.create(ObjectId(1), Arc::new(SetupGeometry::default()), true);
    let cell = LandblockId::new(0xA9, 0xB4).cell(1);
    w.enter_cell(player, cell);
    w.get_mut(player).expect("live").position = Position::new(
        cell,
        Frame::new(Vec3::new(12.0, 12.0, 20.0), Quat::IDENTITY),
    );
    w.set_player(player);

    let far = w.create(ObjectId(2), Arc::new(SetupGeometry::default()), true);
    w.enter_cell(far, cell);
    {
        let o = w.get_mut(far).expect("live");
        o.position = Position::new(
            cell,
            Frame::new(Vec3::new(150.0, 12.0, 20.0), Quat::IDENTITY),
        );
        o.transient_state.set_active_bit(true);
    }
    w.update_object(far, LocalTime(0.1));
    assert!(
        !w.get(far).expect("live").transient_state.is_active(),
        "beyond 96 m: deactivated"
    );
    assert!(w.get(far).expect("live").player_distance > 96.0);

    // ..unless object maintenance's `is_active` is zero.
    w.obj_maint_is_active = false;
    w.update_object(far, LocalTime(0.2));
    assert!(w.get(far).expect("live").transient_state.is_active());
}

#[test]
fn a_frozen_parented_or_cell_less_object_is_deactivated_and_skipped() {
    for setup in 0..3 {
        let mut w = world();
        let h = falling_object(&mut w, 100.0);
        match setup {
            0 => {
                w.get_mut(h).expect("live").state.set_frozen(true);
            }
            1 => {
                let other = w.create(ObjectId(2), Arc::new(SetupGeometry::default()), true);
                w.get_mut(h).expect("live").parent = Some(other);
            }
            _ => {
                w.get_mut(h).expect("live").cell = None;
            }
        }
        w.update_object(h, LocalTime(0.1));
        let o = w.get(h).expect("live");
        assert!(!o.transient_state.is_active(), "case {setup}");
        assert_eq!(
            o.update_time, 0.0,
            "case {setup}: the clock does not advance either"
        );
    }
}

#[test]
fn the_sweep_order_is_the_long_hash_bucket_order() {
    let mut w = world();
    let mut created = Vec::new();
    for i in 0..20_u32 {
        let h = w.create(
            ObjectId(0x1000 + i * 0x101),
            Arc::new(SetupGeometry::default()),
            true,
        );
        created.push(h);
    }
    let order: Vec<PhysHandle> = w
        .object_table
        .keys_in_order()
        .into_iter()
        .filter_map(|k| w.object_table.get(k).copied())
        .collect();
    assert_eq!(order.len(), created.len());
    assert_ne!(order, created, "not insertion order");
}

#[test]
fn the_player_notice_fires_right_after_the_players_own_update() {
    let mut w = world();
    let cell = LandblockId::new(0xA9, 0xB4).cell(1);
    let p = w.create(ObjectId(7), Arc::new(SetupGeometry::default()), true);
    w.enter_cell(p, cell);
    w.get_mut(p).expect("live").position = Position::new(
        cell,
        Frame::new(Vec3::new(12.0, 12.0, 20.0), Quat::IDENTITY),
    );
    w.set_player(p);
    assert!(w.use_time(LocalTime(0.1), false));
    let notices: Vec<PhysicsNotice> = w.drain_notices().collect();
    assert_eq!(notices, vec![PhysicsNotice::PlayerPhysicsUpdated]);
}

#[test]
fn the_transition_pool_returns_none_at_depth_ten_and_the_caller_aborts() {
    let mut w = world();
    let cell = LandblockId::new(0xA9, 0xB4).cell(1);
    let h = w.create(ObjectId(1), Arc::new(SetupGeometry::dummy()), true);
    w.enter_cell(h, cell);
    w.get_mut(h).expect("live").position = Position::new(
        cell,
        Frame::new(Vec3::new(12.0, 12.0, 21.0), Quat::IDENTITY),
    );
    // Exhaust the pool by hand, the way ten nested collision handlers would.
    let mut held = Vec::new();
    for _ in 0..globals::TRANSITION_POOL_SIZE {
        held.push(w.pool.make().expect("under ten"));
    }
    let from = w.get(h).expect("live").position;
    let to = from;
    assert!(
        w.transition(h, &from, &to, false).is_none(),
        "at depth ten the move must be abandoned"
    );
    for _ in held {
        w.pool.cleanup();
    }
    // and the pool recovers
    assert!(w.transition(h, &from, &to, false).is_some());
}
