use super::*;

/// Behaviour: plugins.nav.an-unloaded-or-suspended-plugin-lets-go-of-the-character
#[test]
fn pending_logout_discards_frame_actions_and_keeps_the_plugins_display_updates() {
    use crate::frame_hook::{HookOutput, NavRequest};
    let mut output = HookOutput {
        requests: vec![dereth_client_contract::UiRequest::CombatAbortAttack],
        request_marks: vec![None],
        nav: vec![NavRequest::Face(90.0)],
        travel: vec![crate::travel::TravelRequest::LearnRecalls { id: 1 }],
        verbs: Some(vec!["tank".to_owned()]),
        light_floor: 0x0030_3030,
        ..HookOutput::default()
    };
    output.release_character();
    assert!(output.requests.is_empty() && output.request_marks.is_empty());
    assert!(output.nav.is_empty() && output.travel.is_empty());
    assert_eq!(output.verbs, Some(vec!["tank".to_owned()]));
    assert_eq!(output.light_floor, 0x0030_3030);
}

/// Behaviour: presentation.era.commands-follow-the-world-profile
#[test]
fn navigation_offers_only_the_recall_commands_the_world_announces() {
    use dereth_primitives::era::{EraFeatures, EraId};
    let mut world = dereth_client_model::World::new();
    world.player = Some(dereth_primitives::ObjectId(1));
    let has = |features: EraFeatures, recall: dereth_navigation::Recall| {
        crate::travel::feed::character(&world, None, features)
            .recall_commands
            .iter()
            .any(|(r, _)| *r == recall)
    };
    for era in EraId::ALL {
        let later = era != EraId::Launch;
        let f = era.features();
        assert_eq!(has(f, dereth_navigation::Recall::Lifestone), later, "{era}");
        assert_eq!(
            has(f, dereth_navigation::Recall::Marketplace),
            later,
            "{era}"
        );
    }
    // The announcement decides, not the era's name.
    let launch_with_recalls = EraFeatures {
        lifestone_recall: true,
        marketplace_recall: true,
        ..EraId::Launch.features()
    };
    assert!(has(
        launch_with_recalls,
        dereth_navigation::Recall::Lifestone
    ));
    assert!(has(
        launch_with_recalls,
        dereth_navigation::Recall::Marketplace
    ));
    let eor_without = EraFeatures {
        lifestone_recall: false,
        marketplace_recall: false,
        ..EraId::Eor.features()
    };
    assert!(!has(eor_without, dereth_navigation::Recall::Lifestone));
    assert!(!has(eor_without, dereth_navigation::Recall::Marketplace));
}

/// The landblock line prints when any number in it moves under a held block.
#[test]
fn the_landblock_line_prints_when_any_number_in_it_moves_under_a_held_block() {
    use crate::present::SceneCensus;
    let block = (0xA9, 0xB4);
    let base = SceneCensus::default();
    let quiet = ViewerBlockReport::new(block, &base);

    // Every one of the six printed counters, on its own, with the block never moving. Each
    // closure is a landblock finishing its mesh under a player who has not walked anywhere.
    type BumpScene = fn(&mut SceneCensus);
    let held: [(&str, BumpScene); 6] = [
        ("blocks_meshed", |s| s.blocks_meshed += 1),
        ("terrain_surfaces", |s| s.terrain_surfaces += 1),
        ("scenery_objects", |s| s.scenery_objects += 1),
        ("buildings", |s| s.buildings += 1),
        ("static_objects", |s| s.static_objects += 1),
        ("object_triangles", |s| s.object_triangles += 1),
    ];
    for (name, bump) in held {
        let mut s = base;
        bump(&mut s);
        assert_ne!(
            quiet,
            ViewerBlockReport::new(block, &s),
            "{name} climbed and the landblock line stayed silent"
        );
    }
    // And the term it has always carried.
    assert_ne!(
        quiet,
        ViewerBlockReport::new((0xA9, 0xB5), &base),
        "the crossing itself"
    );
}

/// **`last_viewer_cell`.** The key was the cell; the line also prints `env_cell_counts().1`,
/// which streams and is asked of the *camera's* cell rather than the body's.
///
/// Falsified by: keying on the cell alone.
#[test]
fn the_viewer_cell_line_prints_when_the_interior_batch_count_moves_under_a_held_cell() {
    // An **interior** cell: `is_outdoors` is `(id & 0xFFFF) < 0x100`, so 0x0129 is indoors.
    let cell = dereth_primitives::CellId(0xA9B4_0129);
    let quiet = ViewerCellReport::new(cell, 0);
    assert!(
        !quiet.outdoors,
        "the fixture cell is indoors, which is what the line prints"
    );

    // The body has not moved a millimetre; the block carrying its cell finished meshing.
    assert_ne!(
        quiet,
        ViewerCellReport::new(cell, 7),
        "the interior batch count arrived and the line stayed silent"
    );
    // The two terms the line has always carried, through the same constructor the frame uses.
    let outdoor = dereth_primitives::CellId(0xA9B4_0001);
    assert_ne!(quiet, ViewerCellReport::new(outdoor, 0));
    assert!(
        ViewerCellReport::new(outdoor, 0).outdoors,
        "is_outdoors is not being consulted, so the line's own word is a constant"
    );
}

/// **`last_object_count`.** The key was the drawn count; eleven other printed numbers can move
/// while it holds still, and the first arm below is the one that actually happens — a sync in
/// which as many objects left as arrived.
///
/// Falsified by: keying on `drawn` alone (every arm fails), or by dropping the magnitude on the
/// two message-rate counters (the last arm fails and the line floods).
#[test]
fn the_object_census_prints_when_creates_and_removes_move_together() {
    use crate::objects::ObjectStats;
    use crate::present::SceneCensus;
    let w = SceneCensus::default();
    let s = ObjectStats::default();
    let quiet = ObjectReport::new(4, &w, &s).key();

    // One object created and one removed in the same sync: the count is unchanged and the
    // line used to stay silent over it.
    let churn = ObjectStats {
        creates: 1,
        removes: 1,
        ..s
    };
    assert_ne!(
        quiet,
        ObjectReport::new(4, &w, &churn).key(),
        "a create and a remove cancelled in the count and the census stayed silent"
    );

    // Each of the other printed numbers that leaves the count alone, **on its own**.
    //
    // `creates` and `removes` are in this list as well as in the churn arm above, and that is
    // not redundancy: a mutation blanking `creates` in the constructor SURVIVED the churn arm,
    // because that arm moves both counters at once and `removes` alone still moved the key.
    // The station confounded two variables; this is it rebuilt on one. `drawn` is a
    // parameter here, so a create with no matching remove can be driven with the count held.
    type BumpBoth = fn(&mut SceneCensus, &mut ObjectStats);
    let held: [(&str, BumpBoth); 10] = [
        ("creates", |_, s| s.creates += 1),
        ("removes", |_, s| s.removes += 1),
        ("merges", |_, s| s.merges += 1),
        ("recreates", |_, s| s.recreates += 1),
        ("parent_events", |_, s| s.parent_events += 1),
        ("container_exits_offered", |_, s| {
            s.container_exits_offered += 1
        }),
        ("server_objects_animated", |w, _| {
            w.server_objects_animated += 1
        }),
        ("server_objects_held", |w, _| w.server_objects_held += 1),
        ("server_object_setups", |w, _| w.server_object_setups += 1),
        ("server_object_triangles", |w, _| {
            w.server_object_triangles += 1
        }),
    ];
    for (name, bump) in held {
        let (mut w2, mut s2) = (w, s);
        bump(&mut w2, &mut s2);
        assert_ne!(
            quiet,
            ObjectReport::new(4, &w2, &s2).key(),
            "{name} climbed and the object census stayed silent"
        );
    }
    // And the term it has always carried.
    assert_ne!(
        quiet,
        ObjectReport::new(5, &w, &s).key(),
        "the drawn count itself"
    );

    // The two message-rate counters: announced on the first one and at every power of two,
    // silent in between. Both halves matter -- never silent, and never a line per frame.
    let mut printed = 0u32;
    let mut last = Some(quiet);
    for n in 0..=1024u64 {
        let r = ObjectReport::new(
            4,
            &w,
            &ObjectStats {
                position_updates: n,
                ..s
            },
        );
        if last != Some(r.key()) {
            last = Some(r.key());
            printed += 1;
            assert_eq!(
                r.position_updates, n,
                "the print carries the raw value, not the key's"
            );
        }
    }
    assert_eq!(
        printed, 11,
        "1,025 position updates must announce at 1, 2, 4 .. 1024 and nowhere else"
    );
    assert!(
        ObjectReport::new(
            4,
            &w,
            &ObjectStats {
                movement_updates: 1,
                ..s
            }
        )
        .key()
            != quiet,
        "the first movement update was never announced at all"
    );
}

/// **`net_error_reported`.** It was a `bool` over a printed *code*, so the second distinct
/// error was silent -- and the second one is the interesting one, because it is what the
/// reconnection did.
///
/// Falsified by: `last.is_none()` (the old latch: the third arm fails), or by returning `true`
/// unconditionally (the second arm fails and the line prints every frame the error is live).
#[test]
fn the_net_error_line_prints_the_second_distinct_error_and_not_a_repeat() {
    use dereth_transport::conn::NetErrorCode;
    // Two real connection-error codes, in the order a dropped session
    // then a refused re-login produces them.
    let first = NetErrorCode::ClientTimedOutServer;
    let second = NetErrorCode::PlayerAlreadyLoggedOn;
    assert_ne!(
        first, second,
        "the two arms below are the same code; this asserts nothing"
    );

    let mut last: Option<NetErrorCode> = None;
    let mut printed: Vec<NetErrorCode> = Vec::new();
    for code in [first, first, first, second, second, first] {
        if should_report_net_error(last, code) {
            last = Some(code);
            printed.push(code);
        }
    }
    assert_eq!(
        printed,
        vec![first, second, first],
        "each distinct error prints once and a repeat is silent"
    );
}

// Oracle: the original fixed window class and non-resizable window style.
#[test]
fn the_documented_window_style_has_no_resize_and_no_maximise() {
    assert_eq!(style::WINDOWED, 0x12CA_0000);
    const WS_THICKFRAME: u32 = 0x0004_0000;
    const WS_MAXIMIZEBOX: u32 = 0x0001_0000;
    assert_eq!(style::WINDOWED & WS_THICKFRAME, 0);
    assert_eq!(style::WINDOWED & WS_MAXIMIZEBOX, 0);
    assert_eq!(style::EX_STYLE, 0);
    assert_eq!(RETAIL_WINDOW_CLASS, "Turbine Device Class");
}

/// Drawing the February 2005 world beside the modern interface files, the client answers the
/// DDD interrogation (`0xF7E6`) with the world it draws: the 2005 portal and cell files as one
/// run of their header iterations (2112 and 1593), and the later language file's own list.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail and February 2005 dats: --features retail-dats"
)]
fn a_client_drawing_the_february_2005_world_answers_ddd_with_that_worlds_iterations() {
    let old = dereth_dat::testing::classic_dat_dir().unwrap_or_else(|| {
        panic!(
            "{}",
            dereth_dat::testing::classic_shortfall().unwrap_or_default()
        )
    });
    let store =
        dereth_dat::RetailDatStore::open_classic_with_modern(&old, &dereth_dat::testing::dat_dir())
            .expect("the two dat sets");
    let r = ddd_interrogation_response(&store, 0, true, None);
    let by = |ty: u32, id: u32| {
        r.iters_with_keys
            .iter()
            .find(|l| (l.dat_file_type, l.dat_file_id) == (ty, id))
            .map(|l| (l.iterations.iterations, l.iterations.ints.clone()))
    };
    assert_eq!(by(0, 1), Some((2112, vec![-2112, 1])), "portal");
    assert_eq!(by(1, 2), Some((1593, vec![-1593, 1])), "cell");
    let local = by(1, 3).expect("the language file");
    assert!(local.0 > 0, "the later language file's own list");
}

/// A store the platform opened itself is the one the application reads: bring-up never looks
/// at `dat_dir`, which here names nothing.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_store_opened_by_the_platform_is_the_one_the_app_reads() {
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let cfg = Config {
        headless: true,
        frames: None,
        connect: false,
        sound: false,
        dat_dir: std::path::PathBuf::from("a directory that does not exist"),
        ..Config::default()
    };
    let app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(std::sync::Arc::clone(&store)),
        |_| Ok(Platform::headless(64, 64)),
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
    )
    .expect("bring-up takes the store it is given");
    assert!(std::sync::Arc::ptr_eq(app.probe().dat_store(), &store));
}

/// Behaviour: none (a host may attach one socket-free transport endpoint).
/// A windowed App takes a relay-fed endpoint, which the replay attachment refuses it, and a
/// second endpoint is handed back while the first is attached.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_windowed_app_takes_one_relay_endpoint() {
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let cfg = Config {
        headless: false,
        frames: None,
        connect: false,
        sound: false,
        dat_dir: std::path::PathBuf::from("a directory that does not exist"),
        ..Config::default()
    };
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(store),
        |_| Ok(Platform::headless(64, 64)),
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
    )
    .expect("bring-up");
    let endpoint = || {
        crate::net::ClientNetwork::new("127.0.0.1", 9000, "account", "password", 1)
            .expect("an endpoint")
    };
    assert!(
        app.attach_replay_network(endpoint()).is_err(),
        "the replay attachment is for a headless run"
    );
    assert!(app.attach_relay_network(endpoint()).is_ok());
    assert!(
        app.replay_network_mut().is_some(),
        "the endpoint is socket-free"
    );
    assert!(
        app.attach_relay_network(endpoint()).is_err(),
        "one link at a time"
    );
}

/// Behaviour: none (tooling: the scripted world entry with no interface).
/// With no interface, `--enter-world` takes the character the list names only once the server has
/// finished updating the data files, as the screens' own Log In waits.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_scripted_entry_with_no_interface_waits_for_the_data_files_to_be_updated() {
    use dereth_client_net::client_session::{DddEvent, SessionEvent};
    use dereth_protocol::login::{CharacterIdentity, LoginCharacterSet};
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let cfg = Config {
        headless: true,
        frames: None,
        connect: false,
        sound: false,
        enter_world: true,
        start_char: "builder".into(),
        dat_dir: std::path::PathBuf::from("a directory that does not exist"),
        ..Config::default()
    };
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(store),
        |_| Ok(Platform::headless(64, 64)),
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
    )
    .expect("bring-up");
    let net = crate::net::ClientNetwork::new("127.0.0.1", 9000, "builder", "password", 1)
        .expect("an endpoint");
    assert!(app.attach_replay_network(net).is_ok());
    let mut shell = NullShell;
    let one = |gid: u32, name: &str| CharacterIdentity {
        gid: dereth_primitives::ObjectId(gid),
        name: name.into(),
        seconds_greyed_out: 0,
    };
    let set = LoginCharacterSet {
        characters: vec![one(0x5000_0001, "Other"), one(0x5000_0002, "Builder")],
        account: "builder".into(),
        ..LoginCharacterSet::default()
    };
    app.process_logon_event_queue(&mut shell, vec![SessionEvent::CharacterSet(Box::new(set))]);
    app.process_logon_event_queue(&mut shell, Vec::new());
    assert_eq!(
        app.script,
        EnterWorldScript::AwaitingCharacterSet,
        "not while the files are being updated"
    );
    assert_eq!(app.host_state().entered_character, None);
    app.process_logon_event_queue(&mut shell, vec![SessionEvent::Ddd(DddEvent::End)]);
    assert_eq!(app.script, EnterWorldScript::Entering);
    assert_eq!(
        app.host_state().entered_character.as_deref(),
        Some("Builder")
    );
}

/// The character a scripted entry with no interface (or the classic one, which leaves the entry to
/// the runtime) enters on an account holding `names`, with `-u start` and `-r create`.
fn entered_with_no_interface(names: &[&str], start: &str, create: &str) -> Option<String> {
    use dereth_client_net::client_session::{DddEvent, SessionEvent};
    use dereth_protocol::login::{CharacterIdentity, LoginCharacterSet};
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let cfg = Config {
        headless: true,
        frames: None,
        connect: false,
        sound: false,
        enter_world: true,
        start_char: start.into(),
        create_char: create.into(),
        dat_dir: std::path::PathBuf::from("a directory that does not exist"),
        ..Config::default()
    };
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(store),
        |_| Ok(Platform::headless(64, 64)),
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
    )
    .expect("bring-up");
    let net = crate::net::ClientNetwork::new("127.0.0.1", 9000, "admin", "password", 1)
        .expect("an endpoint");
    assert!(app.attach_replay_network(net).is_ok());
    let mut shell = NullShell;
    let set = LoginCharacterSet {
        characters: names
            .iter()
            .zip(0x5000_0001u32..)
            .map(|(name, gid)| CharacterIdentity {
                gid: dereth_primitives::ObjectId(gid),
                name: (*name).into(),
                seconds_greyed_out: 0,
            })
            .collect(),
        account: "admin".into(),
        ..LoginCharacterSet::default()
    };
    app.process_logon_event_queue(
        &mut shell,
        vec![
            SessionEvent::CharacterSet(Box::new(set)),
            SessionEvent::Ddd(DddEvent::End),
        ],
    );
    assert_eq!(app.script, EnterWorldScript::Entering);
    app.host_state().entered_character.clone()
}

/// Behaviour: none (tooling: the character a scripted run enters).
/// A privileged account's characters are listed with a mark before the name. With no interface to
/// drive, `-u Builder` and `-r Builder` each enter `+Builder` rather than the list's first; nothing
/// here makes a character, so `-r` enters the one the account has.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_scripted_entry_with_no_interface_enters_the_marked_character_of_the_name() {
    let names = ["Other", "+Builder"];
    assert_eq!(
        entered_with_no_interface(&names, "builder", "").as_deref(),
        Some("+Builder"),
        "-u"
    );
    assert_eq!(
        entered_with_no_interface(&names, "", "Builder").as_deref(),
        Some("+Builder"),
        "-r"
    );
}

/// Behaviour: none (tooling: the character a scripted run enters).
/// Only the mark is set aside: `+Builder2` is not `Builder`, so a run naming `Builder` enters the
/// list's first, as it does for any name the account does not have.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_scripted_entry_with_no_interface_does_not_take_a_longer_name_for_the_one_named() {
    let names = ["Other", "+Builder2"];
    assert_eq!(
        entered_with_no_interface(&names, "Builder", "").as_deref(),
        Some("Other")
    );
    assert_eq!(
        entered_with_no_interface(&names, "", "Builder").as_deref(),
        Some("Other")
    );
}

/// Behaviour: none (tooling: a playtest's entry, which a world builder's Play As and a playtest's
/// own script start the client with).
/// A playtest (`--playtest`) enters the world as `--enter-world` does and stays there: nothing logs
/// it off as the session becomes playable, nor hours after, where `--enter-world` alone logs off at
/// once.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_playtest_stays_in_the_world_where_a_scripted_entry_logs_off_at_once() {
    use dereth_client_net::client_session::{DddEvent, SessionEvent, SessionState};
    use dereth_protocol::login::{CharacterIdentity, LoginCharacterSet};
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    for (switch, stays) in [("--playtest", true), ("--enter-world", false)] {
        let parsed = Config::from_args_and_prefs_with(
            &[switch.to_owned()],
            &crate::config::Preferences::default(),
        )
        .expect("the switch");
        assert!(parsed.enter_world, "{switch} enters the world");
        assert_eq!(parsed.scripted_run_ends(), !stays, "{switch}");
        let cfg = Config {
            headless: true,
            frames: None,
            connect: false,
            sound: false,
            enter_world: parsed.enter_world,
            hosted_entry: parsed.hosted_entry,
            start_char: "builder".into(),
            dat_dir: std::path::PathBuf::from("a directory that does not exist"),
            ..Config::default()
        };
        let mut app = App::<NullShell>::bring_up_with_store(
            cfg,
            Some(std::sync::Arc::clone(&store)),
            |_| Ok(Platform::headless(64, 64)),
            |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
        )
        .expect("bring-up");
        let net = crate::net::ClientNetwork::new("127.0.0.1", 9000, "builder", "password", 1)
            .expect("an endpoint");
        assert!(app.attach_replay_network(net).is_ok());
        let mut shell = NullShell;
        let set = LoginCharacterSet {
            characters: vec![CharacterIdentity {
                gid: dereth_primitives::ObjectId(0x5000_0001),
                name: "Builder".into(),
                seconds_greyed_out: 0,
            }],
            account: "builder".into(),
            ..LoginCharacterSet::default()
        };
        app.process_logon_event_queue(
            &mut shell,
            vec![
                SessionEvent::CharacterSet(Box::new(set)),
                SessionEvent::Ddd(DddEvent::End),
            ],
        );
        assert_eq!(app.script, EnterWorldScript::Entering, "{switch}");
        app.process_logon_event_queue(
            &mut shell,
            vec![SessionEvent::StateChanged(SessionState::Playable)],
        );
        if !stays {
            assert_eq!(app.script, EnterWorldScript::LoggingOff, "{switch}");
            continue;
        }
        assert_eq!(
            app.script,
            EnterWorldScript::Entering,
            "{switch}: in the world"
        );
        // Hours in the world, past any stay a scripted run could name.
        app.timer.local_time += 6.0 * 3600.0;
        app.process_logon_event_queue(&mut shell, Vec::new());
        assert_eq!(
            app.script,
            EnterWorldScript::Entering,
            "{switch}: still there"
        );
        assert!(app.playable_at.is_some(), "{switch}: still playable");
    }
}

mod backdrop_vista;
mod bulk_patch;
mod detached;
mod found_as_drawn;
mod interface_scale;
mod land_sounds;
mod login_tunnel;
mod other_worlds;
mod patch_objects;
mod patch_rebuild;
mod places_learned;
mod plugin_notice;
mod position_hold;
mod refused_records;
mod relayed_patch;
mod rooms_held;
mod rooms_lost;
mod silent_blind;
mod teleport_arrival;
mod travel_feed;
mod travel_rounds;
mod world_lists;
mod world_refusal;
mod world_watch;

/// A frame drawn while the window is the active one is paced by the Max FPS, and one drawn while
/// it is not by the Max Background FPS, and a change to either reaches the very next
/// frame.
///
/// Behaviour: frame.pace.the-active-window-and-the-background-each-have-a-frame-rate-limit
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_frame_is_paced_by_the_active_window_s_limit_or_the_background_s() {
    use crate::platform::clock::Pacer;
    use dereth_client_contract::options::{frame_rate, store};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The frame pace, keeping the spacing each frame asked for and never sleeping.
    struct Told(Rc<RefCell<Vec<u64>>>);
    impl Pacer for Told {
        fn frame_sleep(&mut self, spacing_us: u64) -> u64 {
            self.0.borrow_mut().push(spacing_us);
            0
        }
    }

    let store_ = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let told = Rc::new(RefCell::new(Vec::new()));
    let pacer = Told(Rc::clone(&told));
    let cfg = Config {
        headless: true,
        frames: None,
        connect: false,
        sound: false,
        dat_dir: std::path::PathBuf::from("a directory that does not exist"),
        ..Config::default()
    };
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(store_),
        move |_| {
            Ok(Platform {
                pacer: Box::new(pacer),
                ..Platform::headless(64, 64)
            })
        },
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
    )
    .expect("bring-up");
    let mut shell = NullShell;
    store::init();
    let mut frame = |active: bool, name: &str, fps: i32| {
        assert!(store::set_value(
            name,
            dereth_client_contract::PrefValue::Int(fps)
        ));
        app.pump.state.is_active_app = active;
        assert!(app.frame(&mut shell));
    };
    frame(false, frame_rate::MAX_BACKGROUND_FRAME_RATE, 10);
    frame(false, frame_rate::MAX_BACKGROUND_FRAME_RATE, 30);
    frame(true, frame_rate::MAX_FRAME_RATE, 0);
    frame(true, frame_rate::MAX_FRAME_RATE, 144);
    frame(false, frame_rate::MAX_BACKGROUND_FRAME_RATE, 0);
    assert_eq!(
        *told.borrow(),
        [99_000, 33_333, 0, 6_944, 0],
        "each frame by its own window's limit, as set just before it"
    );
    store::clear();
}

/// `--set-at` sets Horizon's status-bar options and the frame rate limits in the words the profile
/// keeps them in.
///
/// Behaviour: none (tooling: `--set-at`).
#[test]
fn set_at_takes_the_status_bar_options_in_the_profile_s_words() {
    use dereth_client_contract::options::{frame_rate, status_bars, store};
    use dereth_client_contract::PrefValue;
    store::init();
    assert_eq!(
        scripted_preference("Display.StatusBarColors=Classic"),
        Some((status_bars::STATUS_BAR_COLORS, PrefValue::Int(1)))
    );
    assert_eq!(
        scripted_preference("display.largestatusbarnumbers=False"),
        Some((
            status_bars::LARGE_STATUS_BAR_NUMBERS,
            PrefValue::Bool(false)
        ))
    );
    assert_eq!(scripted_preference("Display.StatusBarColors=Pastel"), None);
    assert_eq!(
        scripted_preference("Display.MaxFrameRate=Unlimited"),
        Some((frame_rate::MAX_FRAME_RATE, PrefValue::Int(0)))
    );
    assert_eq!(
        scripted_preference("Display.MaxBackgroundFrameRate=144"),
        Some((frame_rate::MAX_BACKGROUND_FRAME_RATE, PrefValue::Int(144)))
    );
    assert_eq!(scripted_preference("Display.MaxFrameRate=75"), None);
    store::clear();
}

/// A window just opened is the active one, whether or not it has the focus: before the window
/// system says anything of the focus, its frames are paced as the active window's, as the final
/// client's were when it was launched behind other windows. Told it lost the focus, it goes to
/// the background pace; opened minimized, it starts there.
///
/// Behaviour: frame.pace.a-window-opened-behind-others-starts-at-the-active-pace
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_window_just_opened_is_paced_as_the_active_one_until_it_is_told_otherwise() {
    use crate::platform::clock::Pacer;
    use dereth_client_contract::options::frame_rate;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The frame pace, keeping the spacing each frame asked for and never sleeping.
    struct Told(Rc<RefCell<Vec<u64>>>);
    impl Pacer for Told {
        fn frame_sleep(&mut self, spacing_us: u64) -> u64 {
            self.0.borrow_mut().push(spacing_us);
            0
        }
    }

    let store_ = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let opened = |told: &Rc<RefCell<Vec<u64>>>| {
        let pacer = Told(Rc::clone(told));
        let cfg = Config {
            headless: false,
            frames: None,
            connect: false,
            sound: false,
            dat_dir: std::path::PathBuf::from("a directory that does not exist"),
            ..Config::default()
        };
        App::<NullShell>::bring_up_with_store(
            cfg,
            Some(std::sync::Arc::clone(&store_)),
            move |_| {
                Ok(Platform {
                    pacer: Box::new(pacer),
                    ..Platform::headless(64, 64)
                })
            },
            |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
        )
        .expect("bring-up")
    };
    let mut shell = NullShell;
    let active = frame_rate::spacing_us(frame_rate::DEFAULT);
    let background = frame_rate::ORIGINAL_SPACING_US;

    let told = Rc::new(RefCell::new(Vec::new()));
    let mut app = opened(&told);
    for _ in 0..2 {
        assert!(app.frame(&mut shell));
    }
    app.handle_window_event(&mut shell, &HostEvent::Focused(false), 0);
    assert!(app.frame(&mut shell));
    assert_eq!(
        *told.borrow(),
        [active, active, background],
        "the active pace from the first frame, the background's once the focus is lost"
    );

    let told = Rc::new(RefCell::new(Vec::new()));
    let mut app = opened(&told);
    app.handle_window_event(
        &mut shell,
        &HostEvent::Resized {
            width: 0,
            height: 0,
        },
        0,
    );
    assert!(app.frame(&mut shell));
    assert_eq!(*told.borrow(), [background], "opened minimized");
}

/// A minimized window, which the host reports as having no extent, draws and presents nothing
/// while the world goes on running: the clock and the world's own step advance every frame. Its
/// frames are paced by the background limit, even when the window has not let go of being the
/// active one, and rest to about sixty a second with no limit. The first frame after it is
/// restored is drawn.
///
/// Behaviour: frame.minimized.a-minimized-window-draws-nothing-and-the-world-runs-on
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_minimized_window_draws_nothing_and_keeps_its_pace_until_it_is_restored() {
    use crate::platform::clock::Pacer;
    use dereth_client_contract::options::{frame_rate, store};
    use dereth_client_contract::PrefValue;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The spacing each frame's pace was asked for, never sleeping.
    struct Told(Rc<RefCell<Vec<u64>>>);
    impl Pacer for Told {
        fn frame_sleep(&mut self, spacing_us: u64) -> u64 {
            self.0.borrow_mut().push(spacing_us);
            0
        }
    }

    let store_ = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let told = Rc::new(RefCell::new(Vec::new()));
    let pacer = Told(Rc::clone(&told));
    let cfg = Config {
        headless: true,
        frames: None,
        connect: false,
        sound: false,
        dat_dir: std::path::PathBuf::from("a directory that does not exist"),
        ..Config::default()
    };
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(store_),
        move |_| {
            Ok(Platform {
                pacer: Box::new(pacer),
                ..Platform::headless(64, 64)
            })
        },
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
    )
    .expect("bring-up");
    let mut shell = NullShell;
    let counts = |app: &App<NullShell>| {
        app.present
            .as_any()
            .downcast_ref::<crate::present::NullPresentation>()
            .unwrap()
            .counts()
    };
    store::init();
    assert!(store::set_value(
        frame_rate::MAX_BACKGROUND_FRAME_RATE,
        PrefValue::Int(0)
    ));
    app.pump.state.is_active_app = true;
    assert!(app.frame(&mut shell));
    let shown = counts(&app);
    assert_eq!((shown.start_frame, shown.end_frame), (1, 1));

    let minimized = HostEvent::Resized {
        width: 0,
        height: 0,
    };
    app.handle_window_event(&mut shell, &minimized, 0);
    // As a host whose minimize leaves the window the active one: it is paced as the background.
    app.pump.state.is_active_app = true;
    let mut minimized_frame = |app: &mut App<NullShell>| {
        let clock = app.timer.local_time;
        let steps = app.probe().position_use_times();
        assert!(app.frame(&mut shell));
        assert!(app.timer.local_time > clock, "the clock stood still");
        assert!(
            app.probe().position_use_times() > steps,
            "the world's step did not run"
        );
        assert!(!app.last_frame_drawn());
    };
    minimized_frame(&mut app);
    minimized_frame(&mut app);
    assert!(app.hook_screen_facts(&mut NullShell).minimized);
    // The default: ten frames a second in the background, drawn or not.
    assert!(store::set_value(
        frame_rate::MAX_BACKGROUND_FRAME_RATE,
        PrefValue::Int(10)
    ));
    minimized_frame(&mut app);
    let while_minimized = counts(&app);
    assert_eq!(
        (
            while_minimized.prepare_graphics_device,
            while_minimized.start_frame,
            while_minimized.set_game_viewport,
            while_minimized.draw_scene,
            while_minimized.end_frame,
        ),
        (
            shown.prepare_graphics_device,
            shown.start_frame,
            shown.set_game_viewport,
            shown.draw_scene,
            shown.end_frame,
        ),
        "a minimized window was drawn or presented"
    );
    assert_eq!(while_minimized.skip_frame, 3);
    assert_eq!(app.frames_drawn(), 1);

    let restored = HostEvent::Resized {
        width: 64,
        height: 64,
    };
    app.handle_window_event(&mut NullShell, &restored, 0);
    assert!(!app.hook_screen_facts(&mut NullShell).minimized);
    assert!(app.frame(&mut NullShell));
    assert!(
        app.last_frame_drawn(),
        "the frame after the restore is drawn"
    );
    assert_eq!(app.frames_drawn(), 2);
    assert_eq!(counts(&app).end_frame, 2);
    // Active and shown, no limit; minimized, the background's: none, so it rests; then ten a
    // second; restored, and the active one, no limit again.
    assert_eq!(*told.borrow(), [0, 17_000, 17_000, 99_000, 0]);
    store::clear();
}

/// A run on a world the launcher names starts in the interface the player last chose in game
/// there, else in the launcher's default; a switch made in game is kept for that world alone when
/// the client saves, and the switch to the interface the run started in is not one. A world kept
/// in the classic interface starts in the default, and says so, when the Classic files are not
/// here.
///
/// Behaviour: none (the launcher's interface for every world, and each world's own)
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_world_starts_in_its_own_interface_or_the_default_and_keeps_a_switch_made_in_game() {
    use dereth_client_contract::options::interface::{kept_for_world, Interface};
    use dereth_client_contract::options::store;
    use dereth_client_contract::persist::preferences::UserPreferences;
    let data = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let classic_files = data.classic_files().is_some();
    let folder = std::env::temp_dir().join(format!("world-interface-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let profile = folder.join("UserPreferences.ini");
    let start = |world: &str, default: Interface| {
        let cfg = Config {
            headless: true,
            frames: None,
            connect: false,
            sound: false,
            dat_dir: std::path::PathBuf::from("a directory that does not exist"),
            preferences_file: profile.clone(),
            interface: Some(default),
            world_slug: Some(world.to_owned()),
            ..Config::default()
        };
        let mut app = App::<NullShell>::bring_up_with_store(
            cfg,
            Some(std::sync::Arc::clone(&data)),
            |_| Ok(Platform::headless(64, 64)),
            |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
        )
        .expect("bring-up");
        store::init();
        app.start_preferences();
        app
    };
    let kept = || UserPreferences::parse(&std::fs::read_to_string(&profile).unwrap()).unwrap();
    std::fs::write(
        &profile,
        "[UI]
Interface=Modern
[WorldInterface]
ac1999=Horizon
",
    )
    .unwrap();

    // A world with its own choice starts in it; one without starts in the default.
    let app = start("ac1999", Interface::Modern);
    assert_eq!(Interface::chosen(), Interface::Horizon);
    app.shutdown(&mut NullShell);
    let mut app = start("eor", Interface::Classic);
    assert_eq!(Interface::chosen(), Interface::Classic);
    // The run shows the interface it started in, then the player switches in game.
    app.note_interface_shown(Interface::Classic);
    app.shutdown(&mut NullShell);
    assert_eq!(
        kept_for_world(&kept(), "eor"),
        None,
        "no switch, nothing kept"
    );
    let mut app = start("eor", Interface::Classic);
    app.note_interface_shown(Interface::Classic);
    app.note_interface_shown(Interface::Modern);
    store::set_value(
        dereth_client_contract::options::interface::INTERFACE,
        dereth_client_contract::PrefValue::Int(Interface::Modern.value()),
    );
    app.shutdown(&mut NullShell);
    assert_eq!(kept_for_world(&kept(), "eor"), Some(Interface::Modern));
    assert_eq!(kept_for_world(&kept(), "ac1999"), Some(Interface::Horizon));
    let app = start("eor", Interface::Horizon);
    assert_eq!(
        Interface::chosen(),
        Interface::Modern,
        "kept over a new default"
    );
    app.shutdown(&mut NullShell);

    // A world kept in the classic interface, with and without the Classic files.
    std::fs::write(
        &profile,
        "[WorldInterface]
ac1999=Classic
",
    )
    .unwrap();
    let mut app = start("ac1999", Interface::Horizon);
    // Said in the chat, not on the status line, which a chat window leaves out.
    let said = app.objects.world.scroll.drain().into_iter().any(|l| {
        l.chat_type != dereth_client_model::scroll::LOCAL_ERROR_TYPE
            && l.body
                .contains("Classic needs Classic data files: starting in Horizon.")
    });
    if classic_files {
        assert_eq!(Interface::chosen(), Interface::Classic);
        assert!(!said);
    } else {
        assert_eq!(Interface::chosen(), Interface::Horizon);
        assert!(said, "the chat says why");
    }
    app.shutdown(&mut NullShell);
    assert_eq!(
        kept_for_world(&kept(), "ac1999"),
        Some(Interface::Classic),
        "the world's own choice is kept for when the files are back"
    );
    store::clear();
    let _ = std::fs::remove_dir_all(&folder);
}

/// A window that draws full screen at a share of its screen's pixels offers the render scale: the
/// preferences, once read, hold it at the share the window starts at, whatever the profile says. A
/// window that cannot leaves it out.
///
/// Behaviour: window.full-screen.in-a-browser-the-render-scale-is-a-client-option
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_window_that_draws_at_a_share_of_its_screen_offers_the_render_scale_at_its_start() {
    use crate::platform::window::WindowHost;
    use dereth_client_contract::options::{render_scale, store};

    /// A window that draws full screen at the share it holds, where it holds one.
    struct Scaled(Option<u32>, bool);
    impl WindowHost for Scaled {
        fn client_size(&self) -> (u32, u32) {
            (64, 64)
        }
        fn screen_metrics(
            &self,
            _frame: (i32, i32, i32),
        ) -> dereth_client_contract::window::ScreenMetrics {
            crate::platform::window::headless_screen_metrics()
        }
        fn render_scale(&self) -> Option<u32> {
            self.0
        }
        fn profile_keeps_render_scale(&self) -> bool {
            self.1
        }
    }

    let data = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let folder = std::env::temp_dir().join(format!("render-scale-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let profile = folder.join("UserPreferences.ini");
    std::fs::write(&profile, "[Display]\r\nRenderScale=50\r\n").unwrap();
    for (share, in_profile, held) in [
        (Some(67), false, Some(67)),
        (None, false, None),
        (Some(100), true, Some(50)),
    ] {
        let cfg = Config {
            headless: true,
            frames: None,
            connect: false,
            sound: false,
            dat_dir: std::path::PathBuf::from("a directory that does not exist"),
            preferences_file: profile.clone(),
            ..Config::default()
        };
        let mut app = App::<NullShell>::bring_up_with_store(
            cfg,
            Some(std::sync::Arc::clone(&data)),
            move |_| {
                Ok(Platform {
                    window: Box::new(Scaled(share, in_profile)),
                    ..Platform::headless(64, 64)
                })
            },
            |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
        )
        .expect("bring-up");
        store::init();
        app.start_preferences();
        assert_eq!(render_scale::offered(), held.is_some());
        assert_eq!(
            store::inq_value(render_scale::RENDER_SCALE),
            held.map(dereth_client_contract::PrefValue::Int)
        );
        store::clear();
    }
    let _ = std::fs::remove_dir_all(&folder);
}

/// A character's own settings are saved as it leaves, before anything else of the profile is, and
/// come back into force when it enters again, each handed to whatever follows it; the character
/// between the two has everyone's.
///
/// Behaviour: options.client-page.a-character-has-settings-of-its-own
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "needs the retail dats (clients/00.00.11.6096): --features retail-dats"
)]
fn a_characters_settings_are_saved_as_it_leaves_and_come_back_with_it() {
    use dereth_client_contract::options::character_settings::{take_moved, USE_CHARACTER_SETTINGS};
    use dereth_client_contract::options::{names::SOUND_VOLUME, store};
    use dereth_client_contract::PrefValue;
    let folder = std::env::temp_dir().join(format!("character-settings-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let store_of_dats = bulk_patch::retail_store();
    let mut app = bulk_patch::app(&store_of_dats, &folder, folder.join("overlay"), false);
    let profile = app.cfg.preferences_file.clone();
    std::fs::write(&profile, "[Sound]\r\nSoundVolume=0.90\r\n").unwrap();
    store::init();
    app.start_preferences();
    app.settings_follow(Some("Asha".into()), "Frostfell");
    assert!(store::set_value(
        USE_CHARACTER_SETTINGS,
        PrefValue::Bool(true)
    ));
    assert!(store::set_value(SOUND_VOLUME, PrefValue::Float(0.3)));
    app.settings_follow(None, "Frostfell");
    assert_eq!(take_moved(), [(SOUND_VOLUME, PrefValue::Float(0.9))]);
    assert_eq!(
        std::fs::read_to_string(&profile).unwrap(),
        "[Sound]\r\nSoundVolume=0.90\r\n[Character/Frostfell/Asha]\r\n\
         UseCharacterSettings=True\r\nSound.SoundVolume=0.30\r\n"
    );
    for (name, volume) in [("Bron", 0.9), ("Asha", 0.3)] {
        app.settings_follow(Some(name.into()), "Frostfell");
        assert_eq!(
            store::inq_value(SOUND_VOLUME),
            Some(PrefValue::Float(volume)),
            "{name}"
        );
    }
    assert_eq!(take_moved(), [(SOUND_VOLUME, PrefValue::Float(0.3))]);
    store::clear();
    let _ = std::fs::remove_dir_all(&folder);
}

/// A landscape or remaster option set while playing is recorded in the next world's scene;
/// an option the store holds is read back from it instead, and is not.
///
/// Behaviour: remaster.options.a-live-fidelity-change-is-kept-for-the-next-world
#[test]
#[cfg(feature = "fidelity")]
fn a_live_fidelity_or_landscape_change_is_kept_for_the_next_world() {
    use dereth_client_contract::options::{landscape, names::fidelity};
    for name in fidelity::NAMES {
        assert!(kept_for_the_next_world(name), "{name}");
    }
    assert!(kept_for_the_next_world(landscape::GROUND));
    assert!(!kept_for_the_next_world("Render.ScreenBrightness"));
    let mut next = crate::scene::SceneConfig::default();
    assert!(next.render.set_named(
        fidelity::REMASTER,
        &dereth_client_contract::PrefValue::Bool(true)
    ));
    assert!(next.render.fidelity.remaster());
    assert!(!with_stored_options(next)
        .render
        .fidelity
        .eq(&Default::default()));
}

/// A front end whose screen is the world or one before it, drawn at the player's own size or
/// held at the login size, as the test says.
#[derive(Debug, Default)]
struct Screens {
    world: bool,
    own_size: bool,
}

impl Shell for Screens {
    type Hud = crate::shell::PlainHud;
    type Present = dyn crate::present::Presentation;
    fn has_ui(&self) -> bool {
        true
    }
    fn in_gameplay(&self) -> bool {
        self.world
    }
    fn keeps_login_size(&self) -> bool {
        !self.own_size
    }
}

/// A client whose saved setting asks for full screen, brought up at the screen `shell` says.
fn full_screen_client(shell: &mut Screens) -> App<Screens> {
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let mut cfg = Config {
        headless: true,
        frames: None,
        connect: false,
        sound: false,
        dat_dir: std::path::PathBuf::from("a directory that does not exist"),
        ..Config::default()
    };
    cfg.display.full_screen = true;
    let mut app = App::<Screens>::bring_up_with_store(
        cfg,
        Some(store),
        |_| Ok(Platform::headless(800, 600)),
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(800, 600))),
    )
    .expect("bring-up");
    show(&mut app, shell);
    app
}

/// The screen `shell` says is shown: the edge a front end follows, and what the window wears
/// after it.
fn show(app: &mut App<Screens>, shell: &mut Screens) {
    app.follow_screen_forced_resolution(shell);
    app.follow_gameplay_full_screen(shell);
    app.apply_changed_display_presentation(shell);
}

/// Alt and Enter, as the window's loop takes them: latched, then the loop's own epilogue.
fn alt_enter(app: &mut App<Screens>, shell: &mut Screens) {
    app.pump.state.toggle_full_screen_mode = true;
    let _ = app.do_event_loop(shell);
}

/// The options' full-screen box, ticked or not.
fn tick(app: &mut App<Screens>, shell: &mut Screens, on: bool) {
    use dereth_client_contract::{options::names::DISPLAY_FULL_SCREEN, PrefValue, UiRequest};
    let rest = app.apply_display_preference_requests(
        shell,
        vec![UiRequest::SetPreference(
            DISPLAY_FULL_SCREEN,
            PrefValue::Bool(on),
        )],
    );
    assert!(rest.is_empty(), "the box is the display's to take");
    app.apply_changed_display_presentation(shell);
}

/// Behaviour: presentation.window.a-screen-held-at-the-login-size-cannot-be-dragged
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_window_is_held_only_on_a_screen_that_keeps_the_login_size() {
    struct Told(std::rc::Rc<std::cell::Cell<Option<bool>>>);
    impl crate::platform::window::WindowHost for Told {
        fn screen_metrics(
            &self,
            _frame: (i32, i32, i32),
        ) -> dereth_client_contract::window_proc::ScreenMetrics {
            crate::platform::window::headless_screen_metrics()
        }
        fn client_size(&self) -> (u32, u32) {
            (800, 600)
        }
        fn hold_at_login_size(&self, held: bool) {
            self.0.set(Some(held));
        }
    }
    let told = std::rc::Rc::new(std::cell::Cell::new(None));
    let mut shell = Screens::default();
    let mut app = full_screen_client(&mut shell);
    app.window = Box::new(Told(told.clone()));
    let _ = app.do_event_loop(&mut shell);
    assert_eq!(told.get(), Some(true), "the login screen holds it");
    shell.world = true;
    let _ = app.do_event_loop(&mut shell);
    assert_eq!(told.get(), Some(false), "the world does not");
    shell.world = false;
    shell.own_size = true;
    let _ = app.do_event_loop(&mut shell);
    assert_eq!(told.get(), Some(false), "nor a screen at the player's size");
}

/// Behaviour: window.full-screen.screens-drawn-at-the-players-own-size-are-full-screen-before-the-world-too
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn screens_before_the_world_drawn_at_the_players_size_are_full_screen_and_a_switch_there_is_kept() {
    // Character select drawn at the player's own size, as Horizon draws it.
    let mut own = Screens {
        world: false,
        own_size: true,
    };
    let mut app = full_screen_client(&mut own);
    assert!(app.applied_full_screen, "the setting applies at once");
    alt_enter(&mut app, &mut own);
    assert!(!app.applied_full_screen, "the switch key works there");
    own.world = true;
    show(&mut app, &mut own);
    assert!(
        !app.applied_full_screen,
        "a switch made at character select is kept into the world"
    );
    alt_enter(&mut app, &mut own);
    assert!(app.applied_full_screen);
    own.world = false;
    show(&mut app, &mut own);
    assert!(app.applied_full_screen, "and back out of it");
    tick(&mut app, &mut own, false);
    assert!(!app.applied_full_screen, "the box works there");
    tick(&mut app, &mut own, true);
    assert!(app.applied_full_screen);
    assert!(app.config().display.full_screen, "the setting is kept");

    // Character select held at the login size, as the modern and classic interfaces hold it.
    let mut login = Screens::default();
    let mut app = full_screen_client(&mut login);
    assert!(!app.applied_full_screen, "a window there");
    alt_enter(&mut app, &mut login);
    assert!(!app.applied_full_screen, "the switch key is refused");
    tick(&mut app, &mut login, true);
    assert!(!app.applied_full_screen, "the box waits for the world");
    login.world = true;
    show(&mut app, &mut login);
    assert!(app.applied_full_screen, "the world takes the setting");
    login.world = false;
    show(&mut app, &mut login);
    assert!(!app.applied_full_screen, "and leaving gives it back");

    // An interface drawn at the player's size switched in before the world takes the setting;
    // one held at the login size switched in after it gives the window back.
    login.own_size = true;
    show(&mut app, &mut login);
    assert!(app.applied_full_screen);
    login.own_size = false;
    show(&mut app, &mut login);
    assert!(!app.applied_full_screen);
}

/// A window that says when it closes.
#[derive(Debug)]
struct ClosingWindow {
    inner: NullWindow,
    drop_log: std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
}

impl Drop for ClosingWindow {
    fn drop(&mut self) {
        self.drop_log.borrow_mut().push("window");
    }
}

impl WindowHost for ClosingWindow {
    fn client_size(&self) -> (u32, u32) {
        self.inner.client_size()
    }
    fn screen_metrics(
        &self,
        frame_metrics: (i32, i32, i32),
    ) -> dereth_client_contract::window::ScreenMetrics {
        self.inner.screen_metrics(frame_metrics)
    }
}

/// Behaviour: none (the order the host's objects go in at exit).
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail data")]
fn at_exit_the_device_goes_before_the_window_it_presents_to() {
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap());
    let cfg = Config {
        headless: true,
        connect: false,
        sound: false,
        ..Config::default()
    };
    let drop_log = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let (window_log, device_log) = (drop_log.clone(), drop_log.clone());
    let app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(store),
        move |_| {
            let mut platform = Platform::headless(64, 64);
            platform.window = Box::new(ClosingWindow {
                inner: NullWindow::new(64, 64),
                drop_log: window_log,
            });
            Ok(platform)
        },
        move |_, _, _, _| {
            let mut device = crate::present::NullPresentation::new(64, 64);
            device.drop_log = Some(device_log);
            Ok(Box::new(device))
        },
    )
    .unwrap();
    let mut shell = NullShell;
    let log = app.shutdown(&mut shell);
    assert_eq!(log.order(), crate::shutdown::Step::ORDER);
    assert_eq!(*drop_log.borrow(), ["device", "window"]);
}

/// Behaviour: none (hosting a connected simulation behind another view).
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail data")]
fn a_host_can_advance_a_session_without_presenting_over_its_other_view() {
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap());
    let cfg = Config {
        headless: true,
        connect: false,
        sound: false,
        ..Config::default()
    };
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(store),
        |_| Ok(Platform::headless(64, 64)),
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
    )
    .unwrap();
    let mut shell = NullShell;
    assert!(app.frame_with_drawing(&mut shell, false));
    assert_eq!(app.frames_drawn(), 0);
    assert!(!app.last_frame_drawn());
    assert!(app.timer.local_time > 0.0);
    assert!(app.frame(&mut shell));
    assert_eq!(app.frames_drawn(), 1);
    assert!(app.last_frame_drawn());
    let (mut present, log) = app.shutdown_retaining_presentation(&mut shell);
    let device = present
        .as_any_mut()
        .downcast_mut::<crate::present::NullPresentation>()
        .unwrap();
    assert_eq!(device.counts().start_frame, 1);
    assert_eq!(device.counts().end_frame, 1);
    // The frame not drawn settled with the device in place of the bracket, so what it uploaded and
    // released does not wait for a drawn frame.
    assert_eq!(device.counts().skip_frame, 1);
    assert_eq!(device.counts().wait_idle, 1);
    assert_eq!(log.order(), crate::shutdown::Step::ORDER);
}

/// `--frames n` ends a run after n frames whether or not they were drawn, and `--capture-at` takes
/// no picture of a frame that was not drawn, where the one still held is an older frame's.
///
/// Behaviour: none (tooling: `--frames` and `--capture-at`).
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail data")]
fn frames_and_captures_are_counted_by_frames_run_and_pictures_drawn() {
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap());
    let folder = std::env::temp_dir().join(format!("capture-not-drawn-{}", std::process::id()));
    let cfg = Config {
        headless: true,
        connect: false,
        sound: false,
        frames: Some(3),
        capture_at: vec![(1, folder.join("one.png")), (2, folder.join("two.png"))],
        ..Config::default()
    };
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(store),
        |_| Ok(Platform::headless(64, 64)),
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
    )
    .unwrap();
    let mut shell = NullShell;
    let captures = |app: &App<NullShell>| {
        app.present
            .as_any()
            .downcast_ref::<crate::present::NullPresentation>()
            .unwrap()
            .counts()
            .capture_png
    };
    // Frame 1 is not drawn, so frame 2 has no picture of it to take.
    assert!(app.frame_with_drawing(&mut shell, false));
    assert!(app.frame(&mut shell));
    assert_eq!(captures(&app), 0, "a frame not drawn was captured");
    // Frame 2 was drawn: frame 3 takes its picture, and is the last of the three.
    assert!(
        !app.frame_with_drawing(&mut shell, false),
        "three frames ran"
    );
    assert_eq!(captures(&app), 1);
    assert_eq!(app.frames_drawn(), 1);
}

/// The world drawn behind the screens before the player is in it is stepped every frame, as the
/// player's own world is, so what moves with time there (the rain and snow, the clouds, the water,
/// the scenery) moves behind character select too. It runs on a clock of its own from when it is
/// built: the server's time arriving does not move its hour. And it stays put: a held key does
/// not move its camera, and the interface turning it every frame does not walk the window across
/// the land.
///
/// Behaviour: none (the backdrop is a screen of this client's own interface)
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_world_behind_character_select_moves_on_its_own_clock_and_stays_put() {
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let cfg = Config {
        headless: true,
        connect: false,
        sound: false,
        ..Config::default()
    };
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(store),
        |_| Ok(Platform::headless(64, 64)),
        |_, _, _, _| Ok(Box::new(crate::sim_present::SimPresentation::new(64, 64))),
    )
    .expect("bring-up");
    app.defer_static_scene(crate::scene::SceneConfig {
        landblock: 0xA9B4,
        character: false,
        ..crate::scene::SceneConfig::default()
    });
    // What the backdrop's world holds: its next environment tick, its scenery's last physics
    // tick, its hour, the block its window is centered on and where its camera stands in it.
    let world = |app: &App<NullShell>| {
        let ws = app.world.as_ref().expect("the backdrop's world");
        (
            ws.next_tick,
            ws.last_bodyless_tick,
            ws.clock.present_time_of_day,
            ws.viewer_block(),
            ws.camera.position,
        )
    };
    let mut shell = NullShell;
    // A frame as the interface draws it: the backdrop shown and turned, then the frame.
    let frame = |app: &mut App<NullShell>, shell: &mut NullShell, turn: f32| {
        assert!(app.show_backdrop(0xA9B4, turn, 0.0), "the backdrop is up");
        assert!(app.frame(shell));
    };
    assert!(app.show_backdrop(0xA9B4, 0.0, 0.0), "the backdrop is up");
    let built = world(&app);
    assert_eq!(built.0, 0.0, "nothing has stepped it yet");
    frame(&mut app, &mut shell, 0.0);
    let first = world(&app);

    // The server's time arrives, far from the process's own, and a movement key is held.
    app.timer.set_time(&*app.clock, 1.0e6);
    app.input.forward = true;
    for i in 1..60u8 {
        frame(&mut app, &mut shell, f32::from(i) * 0.01);
    }

    let stepped = world(&app);
    assert!(
        stepped.0 > 0.0 && stepped.1 > 0.0,
        "the backdrop was never stepped: its scenery and its sky's ticks stand where it was built"
    );
    assert!(
        stepped.0 < 10.0,
        "the backdrop's clock follows the game's ({}), not its own",
        stepped.0
    );
    assert!(
        (stepped.2 - built.2).abs() < 1e-3,
        "the hour moved from {} to {}",
        built.2,
        stepped.2
    );
    assert_eq!(
        stepped.3, first.3,
        "the backdrop's window walked across the land"
    );
    assert_eq!(stepped.4, first.4, "the backdrop's camera moved");
}

/// The world's scene is told each frame whether the world is hidden, beside the presentation:
/// hidden while the teleport animation hides it (the portal tunnel), shown otherwise, so a scene
/// can build what nobody sees differently while it is.
///
/// Behaviour: none (how this client's runtime tells its scene what the presentation is told)
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_worlds_scene_is_told_each_frame_whether_the_world_is_hidden() {
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let cfg = Config {
        headless: true,
        connect: false,
        sound: false,
        ..Config::default()
    };
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(store),
        |_| Ok(Platform::headless(64, 64)),
        |_, _, _, _| Ok(Box::new(crate::sim_present::SimPresentation::new(64, 64))),
    )
    .expect("bring-up");
    app.defer_static_scene(crate::scene::SceneConfig {
        landblock: 0xA9B4,
        character: false,
        ..crate::scene::SceneConfig::default()
    });
    let told = |app: &App<NullShell>| {
        app.present
            .as_any()
            .downcast_ref::<crate::sim_present::SimPresentation>()
            .expect("the sim presentation")
            .world_hidden()
    };
    assert!(app.show_backdrop(0xA9B4, 0.0, 0.0), "the backdrop is up");
    assert!(app.frame(&mut NullShell));
    assert_eq!(told(&app), Some(false), "a screen that draws the world");
    // The tunnel's hiding, as the animation sets it on entering portal space.
    app.teleport.anim.world_hidden = true;
    app.teleport_use_time(&NullShell);
    assert_eq!(told(&app), Some(true), "the tunnel hides it");
    app.teleport.anim.world_hidden = false;
    assert!(app.frame(&mut NullShell));
    assert_eq!(told(&app), Some(false), "and it is shown again");
}

/// The date and the time an interface's map shows are in the HUD from the first frame with a world,
/// read from the clock the sky runs on, whichever interface is up: none waits for another to have
/// copied them there. A frame with no interface at all still has them.
///
/// Behaviour: none (the HUD every interface of this client reads)
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_huds_date_and_time_are_the_worlds_clock_from_the_first_frame() {
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let cfg = Config {
        headless: true,
        connect: false,
        sound: false,
        ..Config::default()
    };
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(store),
        |_| Ok(Platform::headless(64, 64)),
        |_, _, _, _| Ok(Box::new(crate::sim_present::SimPresentation::new(64, 64))),
    )
    .expect("bring-up");
    app.defer_static_scene(crate::scene::SceneConfig {
        landblock: 0xA9B4,
        character: false,
        ..crate::scene::SceneConfig::default()
    });
    assert!(app.show_backdrop(0xA9B4, 0.0, 0.0), "the world is up");
    assert_eq!(app.hud.game_date_time, None, "nothing has run a frame yet");
    let mut shell = NullShell;
    assert!(app.frame(&mut shell));
    let clock = app
        .world
        .as_ref()
        .and_then(crate::world_state::WorldState::game_date_time);
    assert!(clock.is_some(), "the world's clock names a day and an hour");
    assert_eq!(app.hud.game_date_time, clock);
    // The server's time arrives: the next frame's date and time are its.
    app.timer.set_time(&*app.clock, 1.0e6);
    assert!(app.frame(&mut shell));
    let clock = app
        .world
        .as_ref()
        .and_then(crate::world_state::WorldState::game_date_time);
    assert_eq!(app.hud.game_date_time, clock);
}

/// The world drawn behind the screens before the player is in it is a fair day at a pleasant hour,
/// whatever day the calendar starts on: no rain, no cloud, the sun up.
///
/// Behaviour: none (the backdrop is a screen of this client's own interface)
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_world_behind_character_select_is_a_clear_day_at_mid_morning() {
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let cfg = Config {
        headless: true,
        connect: false,
        sound: false,
        ..Config::default()
    };
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(store),
        |_| Ok(Platform::headless(64, 64)),
        |_, _, _, _| Ok(Box::new(crate::sim_present::SimPresentation::new(64, 64))),
    )
    .expect("bring-up");
    app.defer_static_scene(crate::scene::SceneConfig {
        landblock: 0xA9B4,
        character: false,
        ..crate::scene::SceneConfig::default()
    });
    let mut shell = NullShell;
    assert!(app.show_backdrop(0xA9B4, 0.0, 0.0), "the backdrop is up");
    for _ in 0..30 {
        assert!(app.frame(&mut shell));
    }
    let ws = app.world.as_ref().expect("the backdrop's world");
    assert_eq!(
        crate::weather::days_own(ws),
        "clear",
        "the backdrop's day is {:?}",
        ws.clock.present_day_name()
    );
    let hour = ws.clock.present_time_of_day;
    assert!(
        (0.35..0.45).contains(&hour),
        "the backdrop's hour is {hour}"
    );
}

/// The camera behind character select holds its height: over two hundred frames, the interface
/// turning it each one and the window re-centering on it once, its eye stays where the backdrop
/// was built, to the bit.
///
/// Behaviour: none (the backdrop is a screen of this client's own interface)
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_camera_behind_character_select_holds_its_height() {
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let cfg = Config {
        headless: true,
        connect: false,
        sound: false,
        ..Config::default()
    };
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(store),
        |_| Ok(Platform::headless(64, 64)),
        |_, _, _, _| Ok(Box::new(crate::sim_present::SimPresentation::new(64, 64))),
    )
    .expect("bring-up");
    app.defer_static_scene(crate::scene::SceneConfig {
        landblock: 0xA9B4,
        character: false,
        ..crate::scene::SceneConfig::default()
    });
    let mut shell = NullShell;
    let eye = |app: &App<NullShell>| {
        app.world
            .as_ref()
            .expect("the backdrop's world")
            .camera
            .position
            .z
    };
    assert!(app.show_backdrop(0xA9B4, 0.0, 0.0), "the backdrop is up");
    let built = eye(&app);
    for i in 0..200u8 {
        let turn = 0.45 * dereth_primitives::num::math::sinf(f32::from(i) * 0.05);
        assert!(app.show_backdrop(0xA9B4, turn, 0.0), "the backdrop is up");
        assert!(app.frame(&mut shell));
        assert_eq!(eye(&app).to_bits(), built.to_bits(), "frame {i}");
    }
}

/// `--set-at` takes the remaster's boxes as the preferences file spells them (`True`, `False`, a
/// share as `75%`), and as the numbers `--fidelity` takes, and hands the store a box as the
/// boolean it holds, so the page and the saved profile follow it.
///
/// Behaviour: none (a capture tool's switch)
#[test]
#[cfg(feature = "fidelity")]
fn set_at_reads_the_remasters_boxes_as_the_preferences_file_spells_them() {
    use dereth_client_contract::options::names::fidelity;
    use dereth_client_contract::PrefValue;
    for (raw, name, want) in [
        (
            "Fidelity.Remaster=True",
            fidelity::REMASTER,
            PrefValue::Bool(true),
        ),
        (
            "fidelity.remaster=false",
            fidelity::REMASTER,
            PrefValue::Bool(false),
        ),
        (
            "Fidelity.Remaster=1",
            fidelity::REMASTER,
            PrefValue::Bool(true),
        ),
        (
            "Fidelity.RemasterDlss=0",
            fidelity::REMASTER_DLSS,
            PrefValue::Bool(false),
        ),
        (
            "Fidelity.RemasterScale=75%",
            fidelity::REMASTER_SCALE,
            PrefValue::Int(75),
        ),
        (
            "Fidelity.RemasterGodRays=High",
            fidelity::REMASTER_GOD_RAYS,
            PrefValue::Int(2),
        ),
        (
            "Fidelity.RemasterReflections=Full",
            fidelity::REMASTER_REFLECTIONS,
            PrefValue::Int(1),
        ),
    ] {
        assert_eq!(
            scripted_preference(raw),
            Some((name, want.clone())),
            "{raw}"
        );
    }
    // The store takes what it is handed for a box.
    dereth_client_contract::options::store::init();
    assert!(dereth_client_contract::options::store::set_value(
        fidelity::REMASTER_DLSS,
        PrefValue::Bool(true)
    ));
    assert_eq!(
        dereth_client_contract::options::store::inq_value(fidelity::REMASTER_DLSS),
        Some(PrefValue::Bool(true))
    );
    assert_eq!(scripted_preference("Fidelity.Remaster=lots"), None);
}

/// Behaviour: none (this client's own map names, not a behaviour of the retail client).
/// Online, the maps name the towns and landmarks a server publishes only when it says they are the
/// world's own: a retail world's maps keep the names its data gives them, and a world that names
/// its own has those on both maps, its houses kept, until the server publishes places that are
/// not its own names.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_maps_name_a_worlds_own_places_from_its_server_and_a_retail_worlds_from_its_data() {
    use dereth_client_contract::panels::map::MapPlaceKind;
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let cfg = Config {
        headless: true,
        frames: None,
        connect: false,
        sound: false,
        dat_dir: std::path::PathBuf::from("a directory that does not exist"),
        ..Config::default()
    };
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(store),
        |_| Ok(Platform::headless(64, 64)),
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
    )
    .expect("bring-up");
    app.read_map_places_now();
    let data = app.map_places.clone().expect("the data's places");
    assert!(
        data.iter().any(|p| p.name == "Holtburg"),
        "the notes name it"
    );
    let houses = data
        .iter()
        .filter(|p| !matches!(p.kind, MapPlaceKind::Town | MapPlaceKind::Landmark))
        .count();
    assert!(houses > 0, "the data's houses");
    assert_eq!(app.hud.era.own_places, None);

    let retail = "dereth-places-store\t1\nworld\tServer\n\
place\ttown\tpublished\t-\tNowhere\t0xA9B40011 40.000 10.000 0.000\t0\t0\t-\t-\n\
place\tlifestone\tpublished\t509\tLife Stone\t0xA9B40011 10.000 10.000 0.000\t0\t0\t-\t-\n";
    let own = "dereth-places-store\t1\nworld\tServer\nnaming\town\n\
place\ttown\tpublished\t-\tKehan\t0x76970012 54.000 38.000 58.350\t0\t0\t-\t-\n\
place\tlandmark\tpublished\t-\tDrudge Windmill\t0x769C001A 94.000 38.000 74.925\t0\t0\t-\t-\n";

    assert_eq!(app.travel.take_published(retail), Ok(2));
    app.name_own_places();
    let shown = app.map_places.clone().expect("the map's places");
    assert!(
        std::sync::Arc::ptr_eq(&shown, &data),
        "a retail world's maps are the data's"
    );
    assert_eq!(app.hud.era.own_places, None, "and its map page the notes");

    assert_eq!(app.travel.take_published(own), Ok(2));
    app.name_own_places();
    let shown = app.map_places.clone().expect("the map's places");
    let named: Vec<&str> = shown
        .iter()
        .filter(|p| matches!(p.kind, MapPlaceKind::Town | MapPlaceKind::Landmark))
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(
        named,
        ["Kehan", "Drudge Windmill"],
        "the server's own names"
    );
    assert_eq!(shown.len(), 2 + houses, "the houses kept");
    let page: Vec<String> = app
        .hud
        .era
        .own_places
        .as_ref()
        .expect("the map page's own names")
        .0
        .iter()
        .map(|p| p.name.clone())
        .collect();
    assert_eq!(page, ["Kehan", "Drudge Windmill"]);
    app.name_own_places();
    assert!(
        std::sync::Arc::ptr_eq(&shown, app.map_places.as_ref().expect("kept")),
        "named once"
    );

    assert_eq!(app.travel.take_published(retail), Ok(2));
    app.name_own_places();
    assert!(std::sync::Arc::ptr_eq(
        app.map_places.as_ref().expect("the data's again"),
        &data
    ));
    assert_eq!(app.hud.era.own_places, None);
}

/// Behaviour: none (this client's own map names, not a behaviour of the retail client).
/// A client the server patched has the world's data files but not its own places document: the
/// document the server sends names the world's towns and landmarks on both maps, as the overlay
/// folder's would. One that does not read as a places document changes nothing. The names are
/// that world's alone: a second world that sends none has the game's notes again, and one that
/// sends its own in the same frame as its name has those.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_maps_name_the_towns_of_the_places_document_the_server_sends_a_client_it_patched() {
    use dereth_client_net::client_session::{DddEvent, SessionEvent};
    use dereth_protocol::admin::WorldPlaces;
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let cfg = Config {
        headless: true,
        frames: None,
        connect: false,
        sound: false,
        dat_dir: std::path::PathBuf::from("a directory that does not exist"),
        ..Config::default()
    };
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(store),
        |_| Ok(Platform::headless(64, 64)),
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
    )
    .expect("bring-up");
    let net = crate::net::ClientNetwork::new("127.0.0.1", 9000, "builder", "password", 1)
        .expect("an endpoint");
    assert!(app.attach_replay_network(net).is_ok());
    let place_doc = |document: &str| {
        SessionEvent::Ddd(DddEvent::WorldPlaces(Box::new(WorldPlaces {
            document: document.to_owned(),
        })))
    };
    let places = |document: &str| vec![place_doc(document)];
    let world = |name: &str| SessionEvent::WorldInfo {
        connections: 1,
        max_connections: 100,
        name: name.to_owned(),
    };
    app.process_logon_event_queue(&mut NullShell, vec![world("New Dereth")]);
    app.process_logon_event_queue(&mut NullShell, places("not a places document"));
    app.name_own_places();
    assert_eq!(app.hud.era.own_places, None, "nothing named");

    // The world's own document, as its overlay folder holds it: no naming line of its own.
    let own = "dereth-places-store\t1\nworld\tNew Dereth\n\
place\ttown\tpublished\t-\tKehan\t0x76970012 54.000 38.000 58.350\t0\t0\t-\t-\n\
place\tlifestone\tpublished\t-\tLife Stone\t0x76970012 60.000 38.000 58.350\t0\t0\t-\t-\n\
place\tlandmark\tpublished\t-\tDrudge Windmill\t0x769C001A 94.000 38.000 74.925\t0\t0\t-\t-\n";
    app.process_logon_event_queue(&mut NullShell, places(own));
    app.name_own_places();
    let page: Vec<String> = app
        .hud
        .era
        .own_places
        .as_ref()
        .expect("the world's own names")
        .0
        .iter()
        .map(|p| p.name.clone())
        .collect();
    assert_eq!(page, ["Kehan", "Drudge Windmill"]);
    assert_eq!(
        app.travel.published_own_places(),
        app.hud.era.own_places.as_ref(),
        "the maps' names are the server's"
    );

    // The same world named again keeps them.
    app.process_logon_event_queue(&mut NullShell, vec![world("New Dereth")]);
    app.name_own_places();
    assert!(app.hud.era.own_places.is_some(), "still that world's");

    // A retail world after it sends none: its maps name the game's notes again.
    app.process_logon_event_queue(&mut NullShell, vec![world("Retail")]);
    app.name_own_places();
    assert_eq!(app.travel.published_own_places(), None);
    assert_eq!(app.hud.era.own_places, None, "the notes again");

    // A world naming itself and sending its places in one frame keeps its own.
    let theirs = own.replace("Kehan", "Holtburg");
    app.process_logon_event_queue(&mut NullShell, vec![world("Another"), place_doc(&theirs)]);
    app.name_own_places();
    let page: Vec<String> = app
        .hud
        .era
        .own_places
        .as_ref()
        .expect("that world's own names")
        .0
        .iter()
        .map(|p| p.name.clone())
        .collect();
    assert_eq!(page, ["Holtburg", "Drudge Windmill"]);
}

/// A world whose files name more creature types than retail's (New Dereth's creature families are
/// types of their own) names them in the creature pane once the client reads through its files,
/// though the client started on retail's.
///
/// Behaviour: none (this client's own world overlays: a world's reopened files name its creatures)
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_creature_type_a_worlds_files_add_is_named_once_the_client_reads_through_them() {
    use dereth_assets::Decode as _;
    use dereth_client_contract::GameView as _;
    use dereth_dat::overlay::{OverlayDir, OverlayWriter};
    use dereth_primitives::ObjectId;
    use dereth_protocol::{archive::PackedHash, types::appraisal::AppraisalProfile};
    let store = dereth_dat::testing::open_store_or_fail();
    let types = crate::hud::CREATURE_TYPE_ENUM_MAPPER;
    let mut table = dereth_assets::tables::EnumMapper::decode_payload(
        types,
        &store.read_portal(types).expect("retail's creature types"),
    )
    .expect("a names table");
    let family = table
        .id_to_string
        .iter()
        .map(|(k, _)| *k)
        .max()
        .unwrap_or(0)
        + 1;
    table.id_to_string.push((family, "Gigurath".into()));

    let scratch = dereth_dat::testing::ScratchDir::new("creature-type-names").expect("scratch");
    let dir = OverlayDir::new(&scratch.path().join("world")).expect("an overlay folder");
    let base = store.portal().base();
    let mut w = OverlayWriter::open_or_create(
        &dir.container(dereth_dat::ModernDat::Portal),
        &base,
        "portal.dat",
        "a world",
        1,
    )
    .expect("the overlay");
    w.save(&base, types, &table.encode(), 1, 1_000_000, 1)
        .expect("the world's creature types");
    w.flush(1).expect("flushed");
    drop(w);
    let world_files = store
        .clone()
        .with_overlay(&dir, Some("a world"))
        .expect("the overlay opens over the portal");

    let cfg = Config {
        headless: true,
        frames: None,
        connect: false,
        sound: false,
        dat_dir: std::path::PathBuf::from("a directory that does not exist"),
        ..Config::default()
    };
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(std::sync::Arc::new(store)),
        |_| Ok(Platform::headless(64, 64)),
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
    )
    .expect("bring-up");
    let id = ObjectId(0x8000_0001);
    app.objects
        .world
        .tables
        .weenies
        .insert(id, dereth_client_model::Weenie::new(id));
    let mut profile = AppraisalProfile {
        creature_profile: Some(Default::default()),
        ..AppraisalProfile::default()
    };
    profile.tables.ints = Some(PackedHash {
        table_size: 8,
        entries: vec![(2, i32::try_from(family).expect("a type"))],
    });
    app.objects.world.appraisal.set(id, profile);
    let named = |app: &App<NullShell>| {
        crate::hud::HudView {
            hud: &app.hud,
            world: &app.objects.world,
        }
        .appraisal(id)
        .expect("an appraisal")
        .creature_display_name
    };
    assert_eq!(named(&app), None, "retail's files have no such type");

    app.adopt_store(std::sync::Arc::new(world_files));
    assert_eq!(named(&app).as_deref(), Some("Gigurath"));
}

/// A modal box host that keeps what it was asked to show.
struct RecordingDialog(std::rc::Rc<std::cell::RefCell<Vec<crate::connect_failure::ErrorPopup>>>);

impl crate::platform::dialog::ErrorDialogHost for RecordingDialog {
    fn show_modal(&mut self, popup: &crate::connect_failure::ErrorPopup) {
        self.0.borrow_mut().push(popup.clone());
    }
}

/// A data record the client cannot save ends the game as the final client's does: the frame that
/// applies it shows one box with string 207, the loop ends, and the run keeps the reason for its
/// error exit. Records after it are not written.
///
/// Behaviour: net.dat-patch.a-record-that-cannot-be-saved-ends-the-game
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail data")]
fn a_record_that_cannot_be_saved_ends_the_run_with_string_207() {
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap());
    let cfg = Config {
        headless: true,
        connect: false,
        sound: false,
        ..Config::default()
    };
    let shown = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let dialog = RecordingDialog(shown.clone());
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(store),
        move |_| {
            let mut platform = Platform::headless(64, 64);
            platform.dialog = Box::new(dialog);
            Ok(platform)
        },
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
    )
    .unwrap();
    let mut shell = NullShell;
    assert!(app.frame(&mut shell), "the first frame draws");
    // A record for a file no type names, then one that would be written.
    let record = |dat_file_type: u32, id: u32| crate::app::WaitingRecord {
        record: Box::new(dereth_protocol::admin::DddData {
            dat_file_type,
            dat_file_id: 3,
            resource_type: 0x21,
            resource_id: id,
            iteration: 2,
            compressed: 0,
            version: 1,
            data_size: 44,
            data: vec![7; 40],
        }),
        joined: false,
    };
    app.waiting_records.push_back(record(9, 0x2100_0001));
    app.waiting_records.push_back(record(1, 0x2100_0002));
    let more = app.frame(&mut shell);
    assert!(!more, "the loop ends on the frame the save failed");
    assert_eq!(app.state, AppState::ShuttingDown);
    assert_eq!(
        app.ended_on_record(),
        Some((
            crate::ddd::DddEnding::FailedSave,
            "no dat file is open for (0x9, 3)"
        )),
        "the reason kept"
    );
    assert_eq!(app.waiting_records.len(), 1, "nothing after it is written");
    let popups = shown.borrow().clone();
    assert_eq!(popups.len(), 1, "one box: {popups:?}");
    assert_eq!(popups[0].caption, crate::corestrings::CAPTION_ERROR);
    assert_eq!(
        popups[0].text,
        "Failed to save data. Out of disk space? The game will now end."
    );
}

/// A frame whose end finds the graphics device gone ends the loop: the player is shown one box
/// saying the device was lost, with the device's reason under it, and the run keeps the reason for
/// its error exit. A frame that fails for any other reason ends the loop without either.
///
/// Behaviour: presentation.device-lost.the-player-is-told-and-the-run-ends-in-an-error
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail data")]
fn a_lost_device_ends_the_run_with_the_box_and_the_reason() {
    let run = |failure: crate::present::PresentError| {
        let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap());
        let cfg = Config {
            headless: true,
            connect: false,
            sound: false,
            ..Config::default()
        };
        let shown = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let dialog = RecordingDialog(shown.clone());
        let mut app = App::<NullShell>::bring_up_with_store(
            cfg,
            Some(store),
            move |_| {
                let mut platform = Platform::headless(64, 64);
                platform.dialog = Box::new(dialog);
                Ok(platform)
            },
            |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
        )
        .unwrap();
        let mut shell = NullShell;
        assert!(app.frame(&mut shell), "the first frame draws");
        app.present
            .as_any_mut()
            .downcast_mut::<crate::present::NullPresentation>()
            .unwrap()
            .end_frame_fails = Some(failure);
        let more = app.frame(&mut shell);
        let lost = app.device_lost().map(str::to_owned);
        let popups = shown.borrow().clone();
        (more, lost, popups, app.state)
    };

    let reason = "Present: DXGI_ERROR_DEVICE_REMOVED; removal reason DXGI_ERROR_DEVICE_HUNG";
    let (more, lost, popups, state) = run(crate::present::PresentError::device_lost(reason));
    assert!(!more, "the loop ends on the frame the device was lost");
    assert_eq!(state, AppState::ShuttingDown);
    assert_eq!(lost.as_deref(), Some(reason));
    assert_eq!(popups.len(), 1, "one box: {popups:?}");
    assert_eq!(popups[0].caption, crate::corestrings::CAPTION_ERROR);
    assert_eq!(
        popups[0].text,
        format!("The graphics device was lost, and the game has to close.\n\n{reason}")
    );
    assert_eq!(
        crate::device_lost::exit_message(reason),
        format!("the graphics device was lost: {reason}")
    );

    // Any other failure keeps its own ending: the loop stops, and nothing says the device was lost.
    let (more, lost, popups, _) = run(crate::present::PresentError::new("Close: E_INVALIDARG"));
    assert!(!more);
    assert_eq!(lost, None);
    assert!(popups.is_empty(), "{popups:?}");
}

/// Two clients on one profile: one changes an option and closes, the other, which read the
/// profile before that, changes another and closes after it. The profile has both changes, the
/// interface each chose for its world, and still the resolution neither could show.
///
/// Behaviour: options.preferences-file.a-client-saves-only-what-changed-in-it
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_setting_changed_in_one_client_is_kept_when_another_closes_later() {
    use dereth_client_contract::options::interface::{kept_for_world, Interface};
    use dereth_client_contract::options::store;
    use dereth_client_contract::persist::preferences::UserPreferences;
    use dereth_client_contract::PrefValue;
    let data = std::sync::Arc::new(dereth_dat::testing::open_store().expect("the retail dats"));
    let folder = std::env::temp_dir().join(format!("two-clients-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let profile = folder.join("UserPreferences.ini");
    std::fs::write(
        &profile,
        "[Sound]\nSoundVolume=0.90\n[Camera]\nStiffness=0.45\n[Display]\nResolution=3441x1441\n",
    )
    .unwrap();
    // Each client has a thread, and with it an option store, of its own: `run` starts one, says
    // so, waits for its turn to close, and closes after its change.
    let run = |world: &'static str, name: &'static str, value: f32| {
        let (data, profile) = (std::sync::Arc::clone(&data), profile.clone());
        let (started, has_started) = std::sync::mpsc::channel();
        let (close, may_close) = std::sync::mpsc::channel::<()>();
        let client = std::thread::spawn(move || {
            let cfg = Config {
                headless: true,
                frames: None,
                connect: false,
                sound: false,
                dat_dir: std::path::PathBuf::from("a directory that does not exist"),
                preferences_file: profile,
                interface: Some(Interface::Horizon),
                world_slug: Some(world.to_owned()),
                ..Config::default()
            };
            let mut app = App::<NullShell>::bring_up_with_store(
                cfg,
                Some(data),
                |_| Ok(Platform::headless(64, 64)),
                |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
            )
            .expect("bring-up");
            store::init();
            app.start_preferences();
            started.send(()).unwrap();
            may_close.recv().unwrap();
            app.note_interface_shown(Interface::Modern);
            assert!(store::set_value(name, PrefValue::Float(value)));
            app.shutdown(&mut NullShell);
        });
        has_started.recv().expect("started");
        (client, close)
    };
    let (first, close_first) = run("eor", "Sound.SoundVolume", 0.3);
    let (second, close_second) = run("ac1999", "Camera.Stiffness", 0.8);
    close_first.send(()).unwrap();
    first.join().unwrap();
    close_second.send(()).unwrap();
    second.join().unwrap();
    let kept = UserPreferences::parse(&std::fs::read_to_string(&profile).unwrap()).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(kept.get("Sound.SoundVolume"), Some("0.30"));
    assert_eq!(kept.get("Camera.Stiffness"), Some("0.80"));
    assert_eq!(kept.get("Display.Resolution"), Some("3441x1441"));
    for world in ["eor", "ac1999"] {
        assert_eq!(kept_for_world(&kept, world), Some(Interface::Modern));
    }
}
