//! The login tunnel in a client that draws no world: brought up over the retail dats with no world
//! loaded, the player created as a login creates it.

use dereth_client_contract::teleport::TeleportAnimState;
use dereth_client_net::client_session::SessionEvent;
use dereth_primitives::Vec3;

use super::teleport_arrival::{create_player_at, object_step, HOME, PLAYER};
use super::*;
use crate::sim_present::SimPresentation;

/// Behaviour: world.teleport.a-client-that-draws-no-world-leaves-the-login-tunnel
///
/// **A client that draws no world plays the login tunnel and leaves it, as a client whose cells
/// were already in does.** The tunnel starts as the player is created, says the player is in
/// portal space, and ends within the frames a tunnel lasts, with no world ever loaded.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_client_that_draws_no_world_leaves_the_login_tunnel() {
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let mut app = App::<NullShell>::bring_up_with_store(
        Config {
            headless: true,
            frames: None,
            connect: false,
            sound: false,
            dat_dir: std::path::PathBuf::from("a directory that does not exist"),
            ..Config::default()
        },
        Some(store),
        |_| {
            let mut p = Platform::headless(64, 64);
            p.clock = Box::new(crate::platform::clock::FixedStepClock::new(1.0 / 60.0));
            Ok(p)
        },
        |_, _, _, _| Ok(Box::new(SimPresentation::new(64, 64))),
    )
    .expect("bring-up");
    let mut shell = NullShell;
    app.start_shell(&mut shell).expect("the shell starts");
    object_step(&mut app, &mut shell, &SessionEvent::PlayerCreated(PLAYER));
    object_step(
        &mut app,
        &mut shell,
        &create_player_at(HOME, Vec3::new(96.0, 96.0, 0.0)),
    );
    let mut frames = 0;
    while app.teleport.tunnels_played == 0 || app.teleport.anim.state != TeleportAnimState::Off {
        assert!(app.frame(&mut shell));
        frames += 1;
        assert!(
            frames < 1200,
            "the login tunnel never ended: {:?}",
            app.teleport.anim.state
        );
    }
    assert!(app.world.is_none(), "no world was loaded");
    assert!(
        app.teleport.portal_messages > 0,
        "the tunnel said the player was in portal space"
    );
}
