use super::*;

/// Behaviour: presentation.era.commands-follow-the-world-profile
#[test]
fn launch_commands_are_refused_locally_and_later_eras_keep_their_actions() {
    use dereth_primitives::era::EraId;
    for era in EraId::ALL {
        for command in [
            "@marketplace",
            "@mar",
            "@mp",
            "@pklite",
            "@pkarena",
            "@pklarena",
        ] {
            let mut game = dereth_client_model::World::new();
            let mut inter = Interaction::new();
            inter.era_features = era.features();
            inter.queue(
                vec![],
                vec![UiRequest::ChatLine {
                    window: 8,
                    text: command.into(),
                }],
            );
            assert!(inter
                .run_ui_requests(&mut game, false, ServerTime(1.0))
                .is_empty());
            let requests = inter.take_pending_requests();
            let lines = game.scroll.drain();
            // The arena recalls came in January 2006, after February 2005.
            let arena = command.contains("arena");
            if era == EraId::Launch || (era == EraId::Infiltration && arena) {
                assert!(requests.is_empty(), "{command}");
                assert_eq!(lines.len(), 1, "{command}");
                assert_eq!(lines[0].window, 8);
                assert_eq!(
                    lines[0].body,
                    "This command is not available in this world."
                );
                assert_eq!(inter.stats.chat_commands_refused, 1);
            } else {
                assert!(lines.is_empty(), "{command}: {lines:?}");
                assert_eq!(requests.len(), 1, "{command}");
                assert!(matches!(
                    requests[0],
                    Request::TeleToMarketplace(_)
                        | Request::EnterPkLite(_)
                        | Request::TeleToPkArena(_)
                        | Request::TeleToPklArena(_)
                ));
            }
        }
    }
}

/// Behaviour: presentation.era.commands-follow-the-world-profile
/// The client reads the systems the server announces, not the era's name: a Launch world that
/// announces the Marketplace recall has it, and an end-of-retail world that does not, has not.
#[test]
fn commands_follow_the_announced_systems_not_the_eras_name() {
    use dereth_primitives::era::{EraFeatures, EraId};
    let run = |features: EraFeatures| {
        let mut game = dereth_client_model::World::new();
        let mut inter = Interaction::new();
        inter.era_features = features;
        inter.queue(
            vec![],
            vec![UiRequest::ChatLine {
                window: 1,
                text: "@marketplace".into(),
            }],
        );
        inter.run_ui_requests(&mut game, false, ServerTime(1.0));
        inter.take_pending_requests().len()
    };
    let launch_with_marketplace = EraFeatures {
        marketplace_recall: true,
        ..EraId::Launch.features()
    };
    assert_eq!(run(launch_with_marketplace), 1);
    let eor_without_marketplace = EraFeatures {
        marketplace_recall: false,
        ..EraId::Eor.features()
    };
    assert_eq!(run(eor_without_marketplace), 0);
}

/// Behaviour: presentation.era.commands-follow-the-world-profile
#[test]
fn housing_commands_follow_the_announced_feature() {
    for housing in [false, true] {
        let mut game = dereth_client_model::World::new();
        let mut inter = Interaction::new();
        inter.era_features = dereth_primitives::era::EraFeatures {
            housing,
            apartments: housing,
            house_available: housing,
            ..dereth_primitives::era::EraId::Launch.features()
        };
        for command in ["@hr", "@hslist Cottage"] {
            inter.queue(
                vec![],
                vec![UiRequest::ChatLine {
                    window: 1,
                    text: command.into(),
                }],
            );
            inter.run_ui_requests(&mut game, false, ServerTime(1.0));
        }
        let requests = inter.take_pending_requests();
        assert_eq!(requests.len(), if housing { 2 } else { 0 });
        assert_eq!(game.scroll.drain().len(), if housing { 0 } else { 2 });
    }
}

/// Behaviour: presentation.era.commands-follow-the-world-profile
/// On a world whose `@lifestone` is no recall (Launch), `@lifestone` asks whether to kill the
/// character and sends the lifestone event only on a Yes, and `@die` is refused; a world with the
/// recall sends it at once and asks nothing.
#[test]
fn launch_lifestone_asks_to_kill_the_character_and_sends_only_on_yes() {
    use dereth_client_model::chat_cmd::LIFESTONE_DEATH_CONFIRMATION;
    use dereth_primitives::era::EraId;
    let line = |inter: &mut Interaction, game: &mut dereth_client_model::World, text: &str| {
        inter.queue(
            vec![],
            vec![UiRequest::ChatLine {
                window: 1,
                text: text.into(),
            }],
        );
        inter.run_ui_requests(game, false, ServerTime(1.0));
    };
    let mut game = dereth_client_model::World::new();
    let mut inter = Interaction::new();
    inter.era_features = EraId::Launch.features();
    line(&mut inter, &mut game, "@lifestone");
    assert!(
        inter.take_pending_requests().is_empty(),
        "nothing before the answer"
    );
    assert_eq!(
        inter.take_lifestone_death_confirmations(),
        [LIFESTONE_DEATH_CONFIRMATION]
    );
    assert!(inter.take_die_confirmations().is_empty());
    // A No sends nothing: the dialog only calls the Yes.
    assert!(inter.take_pending_requests().is_empty());
    inter.confirm_lifestone_death(&mut game);
    let requests = inter.take_pending_requests();
    assert_eq!(requests.len(), 1);
    assert!(matches!(requests[0], Request::TeleToLifestone(_)));
    // `@die` came later: refused here, with no question.
    line(&mut inter, &mut game, "@die");
    assert!(inter.take_die_confirmations().is_empty());
    assert!(inter.take_pending_requests().is_empty());
    let lines = game.scroll.drain();
    assert_eq!(
        lines.last().map(|l| l.body.as_str()),
        Some("This command is not available in this world.")
    );

    // With the recall, `@lifestone` recalls at once and `@die` asks.
    inter.era_features = EraId::Eor.features();
    line(&mut inter, &mut game, "@lifestone");
    assert!(inter.take_lifestone_death_confirmations().is_empty());
    let requests = inter.take_pending_requests();
    assert_eq!(requests.len(), 1);
    assert!(matches!(requests[0], Request::TeleToLifestone(_)));
    line(&mut inter, &mut game, "@die");
    assert_eq!(inter.take_die_confirmations().len(), 1);
}

/// Behaviour: presentation.era.commands-follow-the-world-profile
/// A Launch world lacks `@corpse`, corpse permits, `@log` and the allegiance's later
/// administration: each is refused before it sends anything, and an end-of-retail world takes
/// the same lines as commands.
#[test]
fn launch_refuses_the_later_corpse_log_and_allegiance_commands_locally() {
    use dereth_primitives::era::EraId;
    let refusal = "This command is not available in this world.";
    let commands = [
        "@corpse",
        "@permit add Bravo",
        "@consent who",
        "@allegiance motd",
        "@allegiance boot Bravo",
        "@allegiance officer list",
        "@allegiance ban list",
        "@allegiance name set The Order",
        "@ab Hello",
    ];
    // `@log` is tried only on the Launch world, and names a file in a disposable directory so a
    // broken refusal writes nowhere else.
    let dir =
        std::env::temp_dir().join(format!("dereth-launch-log-refusal-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("remove this test's old disposable directory");
    }
    std::fs::create_dir_all(&dir).expect("create disposable output directory");
    let log_path = dir.join("chat.txt");
    for era in [EraId::Launch, EraId::Eor] {
        let mut game = dereth_client_model::World::new();
        let mut inter = Interaction::new();
        inter.era_features = era.features();
        let mut lines: Vec<String> = commands.iter().map(|c| (*c).to_string()).collect();
        if era == EraId::Launch {
            lines.push(format!("@log {}", log_path.display()));
        }
        for text in &lines {
            inter.queue(
                vec![],
                vec![UiRequest::ChatLine {
                    window: 1,
                    text: text.clone(),
                }],
            );
            inter.run_ui_requests(&mut game, false, ServerTime(1.0));
        }
        let refused = game
            .scroll
            .drain()
            .into_iter()
            .filter(|l| l.body == refusal)
            .count();
        if era == EraId::Launch {
            assert_eq!(refused, lines.len(), "every one is refused");
            assert!(inter.take_pending_requests().is_empty());
            assert!(!log_path.exists(), "the refused `@log` opens no file");
        } else {
            assert_eq!(refused, 0);
        }
    }
    std::fs::remove_dir_all(&dir).expect("remove this test's disposable directory");
    // `@allegiance info` is not one of them.
    let mut game = dereth_client_model::World::new();
    let mut inter = Interaction::new();
    inter.era_features = EraId::Launch.features();
    inter.queue(
        vec![],
        vec![UiRequest::ChatLine {
            window: 1,
            text: "@allegiance info Bravo".into(),
        }],
    );
    inter.run_ui_requests(&mut game, false, ServerTime(1.0));
    assert!(game.scroll.drain().iter().all(|l| l.body != refusal));
}

/// Behaviour: presentation.era.commands-follow-the-world-profile
/// Help on a Launch world says nothing of the commands it lacks, answers `@help` on one as on an
/// unknown command, and tells `@lifestone` as the death it is there.
#[test]
fn help_on_a_launch_world_leaves_out_what_it_lacks_and_tells_lifestone_as_a_death() {
    use dereth_client_model::cmd::world_commands::LIFESTONE_DEATH_HELP;
    use dereth_primitives::era::EraId;
    let help = |era: EraId, text: &str| {
        let mut game = dereth_client_model::World::new();
        let mut inter = Interaction::new();
        inter.era_features = era.features();
        inter.queue(
            vec![],
            vec![UiRequest::ChatLine {
                window: 1,
                text: text.into(),
            }],
        );
        inter.run_ui_requests(&mut game, false, ServerTime(1.0));
        game.scroll
            .drain()
            .into_iter()
            .map(|l| l.body)
            .collect::<String>()
    };
    for name in [
        "die", "pkarena", "corpse", "permit", "consent", "log", "motd",
    ] {
        let said = help(EraId::Launch, &format!("@help {name}"));
        assert_eq!(said, "Unknown command", "{name}");
        assert_ne!(
            help(EraId::Eor, &format!("@help {name}")),
            "Unknown command",
            "{name}"
        );
    }
    let lifestone = help(EraId::Launch, "@help lifestone");
    assert!(
        lifestone.contains(LIFESTONE_DEATH_HELP.trim_end()),
        "{lifestone}"
    );
    assert!(help(EraId::Eor, "@help lifestone").contains("without killing you"));
    let death = help(EraId::Launch, "@help death");
    for gone in [
        "@permit",
        "@consent",
        "@corpse",
        "@die",
        "@pkarena",
        "@marketplace",
    ] {
        assert!(!death.contains(gone), "{gone}: {death}");
    }
    assert!(death.contains("@lifestone"), "{death}");
    let allegiance = help(EraId::Launch, "@help allegiance");
    assert!(allegiance.contains("@allegiance info"), "{allegiance}");
    for gone in [
        "@allegiance boot",
        "@allegiance officer",
        "@allegiance ban",
        "@allegiance name",
        "@allegiance motd",
        "@allegiance broadcast",
    ] {
        assert!(!allegiance.contains(gone), "{gone}: {allegiance}");
    }
    assert!(help(EraId::Eor, "@help allegiance").contains("@allegiance boot"));
}

/// Behaviour: chat.version.names-the-running-program-in-every-session
#[test]
fn the_programs_identity_outlives_the_end_of_a_character_session() {
    let mut interaction = Interaction::new();
    interaction.client_build_id = "dereth-client 9.8.7";
    interaction.on_end_character_session();
    assert_eq!(interaction.client_build_id, "dereth-client 9.8.7");
}

/// Behaviour: map.teleport.refuses-invalid-coordinates
#[test]
fn map_teleport_uses_bounded_landscape_cells_and_preserves_destination() {
    let mut world = dereth_client_model::World::new();
    let mut interaction = Interaction::new();
    for (x, y, expected) in [
        (0, 0, Some(1)),
        (7, 7, Some(0x40)),
        (0xa9, 0xb4, Some(0x1516_000d)),
        (0x7f8, 0, None),
        (0, 0x7f8, None),
        (u32::MAX, 0, None),
        (0, u32::MAX, None),
    ] {
        interaction.queue(vec![], vec![UiRequest::MapTeleport { x, y }]);
        assert!(interaction
            .run_ui_requests(&mut world, false, ServerTime(1.0))
            .is_empty());
        let requests = interaction.take_pending_requests();
        if let Some(cell) = expected {
            let [Request::AdvocateTeleport(request)] = requests.as_slice() else {
                panic!("{requests:?}")
            };
            assert_eq!(request.destination.objcell_id, cell);
            assert_eq!(
                request.destination.frame.origin,
                dereth_primitives::Vec3::new(10.0, 10.0, 0.0).into()
            );
            assert_eq!(request.destination.frame.orientation.w, 1.0);
            assert!(request.target_name.is_empty());
        } else {
            assert!(requests.is_empty(), "{x}, {y}");
        }
    }
}

/// Behaviour: chat.target-sweep
#[test]
fn chat_target_sweep_runs_without_a_panel_obeys_the_boundary_and_replaces_nameless_targets() {
    use dereth_client_contract::chat::mainchat::AutoTargetWorld;
    use dereth_client_model::chat::TalkFocus;
    let mut game = dereth_client_model::World::new();
    let mut inter = Interaction::new();
    let mut facts = AutoTargetWorld {
        player_id: 1,
        selected_id: 2,
        selected_talkable: true,
        selected_name: "First".into(),
        in_range_of_player: vec![2],
        ..Default::default()
    };
    inter.update_chat_target(&mut game, 4.0, &facts);
    assert_eq!(game.chat.last_speakable_target, Some(ObjectId(2)));
    game.chat.set_talk_focus(TalkFocus::Selected);
    facts.in_range_of_player.clear();
    inter.update_chat_target(&mut game, 4.999, &facts);
    assert_eq!(game.chat.last_speakable_target, Some(ObjectId(2)));
    inter.update_chat_target(&mut game, 5.0, &facts);
    assert_eq!(game.chat.last_speakable_target, None);
    assert_eq!(game.chat.talk_focus, TalkFocus::All);
    facts.selected_name.clear();
    facts.in_range_of_player = vec![2, 3];
    inter.update_chat_target(&mut game, 6.0, &facts);
    assert_eq!(game.chat.last_speakable_target, Some(ObjectId(2)));
    assert!(!game.chat.is_talk_focus_enabled(TalkFocus::Selected));
    facts.selected_id = 3;
    facts.selected_name = "Named".into();
    inter.update_chat_target(&mut game, 7.0, &facts);
    assert_eq!(game.chat.last_speakable_target, Some(ObjectId(3)));
    assert!(game.chat.is_talk_focus_enabled(TalkFocus::Selected));
    facts.container_id = 9;
    facts.in_range_of_player = vec![9];
    inter.update_chat_target(&mut game, 8.0, &facts);
    assert_eq!(game.chat.last_speakable_target, Some(ObjectId(3)));
    facts.in_range_of_player.clear();
    facts.owned_by_player = true;
    inter.update_chat_target(&mut game, 9.0, &facts);
    assert_eq!(game.chat.last_speakable_target, Some(ObjectId(3)));
}
/// Behaviour: chat.entry-history
#[test]
fn runtime_entry_requests_update_before_following_input_and_submission_records_once_per_window() {
    use dereth_client_contract::chat::entry::{EntryAction, ReplyTarget};
    let mut game = dereth_client_model::World::new();
    game.chat.last_teller_name = "Peer".into();
    let mut inter = Interaction::new();
    inter.queue(
        Vec::new(),
        vec![UiRequest::ChatEntry {
            window: 8,
            text: "old".into(),
            action: EntryAction::Reply {
                target: ReplyTarget::LastTeller,
                prefix: "@tell ".into(),
            },
        }],
    );
    inter.run_ui_requests(&mut game, false, ServerTime(1.0));
    let mut update = inter.take_chat_entry_updates().pop().unwrap();
    assert_eq!(update.text, "@tell Peer, ");
    assert!(inter.take_chat_entry_updates().is_empty());
    update.text.push_str("hello");
    inter.queue(
        Vec::new(),
        vec![
            UiRequest::ChatLine {
                window: 8,
                text: update.text.clone(),
            },
            UiRequest::ChatLine {
                window: 8,
                text: String::new(),
            },
            UiRequest::ChatLine {
                window: 1,
                text: "other".into(),
            },
        ],
    );
    inter.run_ui_requests(&mut game, false, ServerTime(2.0));
    assert_eq!(game.chat.entries[&8].history(), [update.text]);
    assert_eq!(game.chat.entries[&1].history(), ["other"]);
    assert!(game.chat.entries[&8].text.is_empty());
    assert_eq!(inter.stats.chat_lines_sent, 2);
}

/// Behaviour: chat.commands.tod-is-answered-by-this-client-and-never-sent
#[test]
fn typed_tod_is_answered_by_this_client_and_nothing_reaches_the_server() {
    use dereth_client_model::cmd::tod::{TimeOfDayCommand as Tod, USAGE};
    let mut game = dereth_client_model::World::new();
    let mut inter = Interaction::new();
    let typed = [
        (1, "/tod"),
        (1, "@tod 0.5"),
        (8, "/tod dusk"),
        (1, "/TOD reset"),
        (1, "@tod server"),
        (8, "@tod 1.5"),
        (1, "/tod noon please"),
    ];
    inter.queue(
        Vec::new(),
        typed
            .iter()
            .map(|(window, text)| UiRequest::ChatLine {
                window: *window,
                text: (*text).into(),
            })
            .collect(),
    );
    assert!(inter
        .run_ui_requests(&mut game, false, ServerTime(1.0))
        .is_empty());
    assert_eq!(
        inter.take_pending_requests(),
        Vec::<Request>::new(),
        "no line of @tod reaches the server"
    );
    assert_eq!(
        inter.take_time_of_day_commands(),
        vec![
            (Tod::Show, 1),
            (Tod::Set(0.5), 1),
            (Tod::Set(0.75), 8),
            (Tod::Reset, 1),
            (Tod::Reset, 1),
        ],
        "each line that reads is handed on with the window it was typed in"
    );
    assert!(inter.take_time_of_day_commands().is_empty());
    // The two that do not read are refused, one line each, in their own window, and neither is
    // the catch-all "not a valid command".
    let refusals: Vec<_> = game
        .scroll
        .drain()
        .into_iter()
        .map(|line| (line.window, line.chat_type, line.body))
        .collect();
    assert_eq!(refusals.len(), 2, "{refusals:?}");
    for ((window, chat_type, body), (want_window, names)) in
        refusals.iter().zip([(8, "\"1.5\""), (1, "Too many words")])
    {
        assert_eq!(*window, want_window, "{body}");
        assert_eq!(
            *chat_type,
            dereth_client_model::chat::text_type::LOCAL_ERROR,
            "{body}"
        );
        assert!(body.contains(names), "{body}");
        assert!(body.contains(USAGE), "{body}");
        assert!(
            !body.contains(dereth_client_model::cmd::NOT_A_VALID_COMMAND),
            "{body}"
        );
    }
    assert_eq!(inter.stats.chat_commands_refused, 2);
}

/// Behaviour: chat.commands.weather-is-answered-by-this-client-and-never-sent
#[test]
fn typed_weather_is_answered_by_this_client_and_nothing_reaches_the_server() {
    use dereth_client_model::cmd::weather::{Weather, WeatherCommand as W, USAGE};
    let mut game = dereth_client_model::World::new();
    let mut inter = Interaction::new();
    let typed = [
        (1, "/weather"),
        (1, "@weather rain"),
        (8, "/weather SNOW"),
        (1, "/WEATHER clear"),
        (1, "@weather reset"),
        (8, "@weather hail"),
        (1, "/weather rain now"),
    ];
    inter.queue(
        Vec::new(),
        typed
            .iter()
            .map(|(window, text)| UiRequest::ChatLine {
                window: *window,
                text: (*text).into(),
            })
            .collect(),
    );
    assert!(inter
        .run_ui_requests(&mut game, false, ServerTime(1.0))
        .is_empty());
    assert_eq!(
        inter.take_pending_requests(),
        Vec::<Request>::new(),
        "no line of @weather reaches the server"
    );
    assert_eq!(
        inter.take_weather_commands(),
        vec![
            (W::Show, 1),
            (W::Set(Weather::Rain), 1),
            (W::Set(Weather::Snow), 8),
            (W::Set(Weather::Clear), 1),
            (W::Set(Weather::Auto), 1),
        ],
        "each line that reads is handed on with the window it was typed in"
    );
    assert!(inter.take_weather_commands().is_empty());
    // The two that do not read are refused, one line each, in their own window, and neither is
    // the catch-all "not a valid command".
    let refusals: Vec<_> = game
        .scroll
        .drain()
        .into_iter()
        .map(|line| (line.window, line.chat_type, line.body))
        .collect();
    assert_eq!(refusals.len(), 2, "{refusals:?}");
    for ((window, chat_type, body), (want_window, names)) in refusals
        .iter()
        .zip([(8, "\"hail\""), (1, "Too many words")])
    {
        assert_eq!(*window, want_window, "{body}");
        assert_eq!(
            *chat_type,
            dereth_client_model::chat::text_type::LOCAL_ERROR,
            "{body}"
        );
        assert!(body.contains(names), "{body}");
        assert!(body.contains(USAGE), "{body}");
        assert!(
            !body.contains(dereth_client_model::cmd::NOT_A_VALID_COMMAND),
            "{body}"
        );
    }
    assert_eq!(inter.stats.chat_commands_refused, 2);
}

/// Behaviour: options.detach.only-a-game-that-can-be-found-again-offers-it
#[test]
fn typed_detach_is_carried_out_where_the_game_can_be_found_again_and_refused_elsewhere() {
    use dereth_client_contract::options::detach;
    let mut game = dereth_client_model::World::new();
    let mut inter = Interaction::new();
    for can in [false, true] {
        detach::offer(can);
        inter.queue(
            Vec::new(),
            vec![UiRequest::ChatLine {
                window: 1,
                text: "/detach".into(),
            }],
        );
        inter.run_ui_requests(&mut game, false, ServerTime(1.0));
        assert_eq!(inter.take_pending_requests(), Vec::<Request>::new());
        assert_eq!(inter.take_detach_request(), can);
        let lines = game.scroll.drain();
        let refused = lines.iter().any(|l| l.body.contains(detach::REFUSAL));
        assert_eq!(refused, !can, "{lines:?}");
    }
    assert_eq!(inter.stats.chat_commands_refused, 1);
}

/// Behaviour: chat.commands.report-and-perfcapture-are-answered-by-this-client-and-never-sent
#[test]
fn typed_report_and_perfcapture_are_answered_by_this_client_and_nothing_reaches_the_server() {
    use dereth_client_model::cmd::report::{CAPTURE_USAGE, REPORT_USAGE};
    let mut game = dereth_client_model::World::new();
    let mut inter = Interaction::new();
    let typed = [
        (1, "/report"),
        (8, "@REPORT"),
        (1, "/report now"),
        (1, "/perfcapture"),
        (8, "@perfcapture 30"),
        (8, "/perfcapture 0"),
        (1, "/perfcapture 5 10"),
    ];
    inter.queue(
        Vec::new(),
        typed
            .iter()
            .map(|(window, text)| UiRequest::ChatLine {
                window: *window,
                text: (*text).into(),
            })
            .collect(),
    );
    assert!(inter
        .run_ui_requests(&mut game, false, ServerTime(1.0))
        .is_empty());
    assert_eq!(
        inter.take_pending_requests(),
        Vec::<Request>::new(),
        "no line of @report or @perfcapture reaches the server"
    );
    assert_eq!(
        inter.take_report_requests(),
        vec![1, 8],
        "each report asked for is handed on with the window it was typed in"
    );
    assert_eq!(
        inter.take_perf_capture_requests(),
        vec![(10, 1), (30, 8)],
        "each capture that reads is handed on with its seconds and its window"
    );
    assert!(inter.take_report_requests().is_empty());
    assert!(inter.take_perf_capture_requests().is_empty());
    // The three that do not read are refused, one line each, in their own window, and none is
    // the catch-all "not a valid command".
    let refusals: Vec<_> = game
        .scroll
        .drain()
        .into_iter()
        .map(|line| (line.window, line.chat_type, line.body))
        .collect();
    assert_eq!(refusals.len(), 3, "{refusals:?}");
    for ((window, chat_type, body), (want_window, usage)) in
        refusals
            .iter()
            .zip([(1, REPORT_USAGE), (8, CAPTURE_USAGE), (1, CAPTURE_USAGE)])
    {
        assert_eq!(*window, want_window, "{body}");
        assert_eq!(
            *chat_type,
            dereth_client_model::chat::text_type::LOCAL_ERROR,
            "{body}"
        );
        assert!(body.contains(usage), "{body}");
        assert!(
            !body.contains(dereth_client_model::cmd::NOT_A_VALID_COMMAND),
            "{body}"
        );
    }
    assert_eq!(inter.stats.chat_commands_refused, 3);
}

/// Behaviour: spellbook.filter.changes-are-shared-before-the-server-replies
#[test]
fn a_spellbook_filter_change_updates_the_model_view_and_saved_module() {
    use crate::hud::{Hud, HudView};
    use dereth_client_contract::view::GameView;
    let mut game = dereth_client_model::World::new();
    let module = dereth_protocol::login::PlayerModule::default();
    game.player_system.apply_player_module(&module);
    let mut hud = Hud::new();
    hud.player_module = Some(module);
    let mut inter = Interaction::new();
    let mask = 0x1011;
    inter.queue(Vec::new(), vec![UiRequest::SetSpellbookFilter { mask }]);
    assert!(inter
        .run_ui_requests(&mut game, false, ServerTime(1.0))
        .is_empty());
    assert_eq!(game.player_system.spell_filters, mask);
    assert_eq!(
        game.player_system
            .client_packed_module()
            .unwrap()
            .spell_filters,
        mask
    );
    assert_eq!(
        HudView {
            hud: &hud,
            world: &game
        }
        .spell_filters(),
        mask
    );
    assert!(
        matches!(inter.pending_requests(), [Request::SpellbookFilterEvent(m)] if m.filter_mask == mask)
    );
}

#[test]
fn hover_cannot_replace_pending_click_and_hidden_or_absent_answers_complete_with_zero() {
    let mut game = dereth_client_model::World::new();
    let target = ObjectId(42);
    let mut weenie = dereth_client_model::weenie::Weenie::new(target);
    weenie.pwd.bitfield = 0x80; // Hidden UI flag; visibility checks use the low byte.
    game.tables.weenies.insert(target, weenie);
    game.selected = Some(ObjectId(99));
    let mut inter = Interaction::new();
    for reason in [
        SearchReason::Select,
        SearchReason::Drop,
        SearchReason::TargetedUse,
    ] {
        inter.reason = reason;
        inter.pick.set_found_object(ObjectId(17), 2);
        inter.dispatch_ui_hover(
            (100, 100),
            Some(target),
            (800, 600),
            &mut game,
            ServerTime(1.0),
        );
        assert_eq!(
            inter.reason, reason,
            "a mouse-move or frame-loop hover must not overwrite pending work"
        );
        assert_eq!(inter.pick.click_object(), (ObjectId(17), 2));
    }
    for answer in [target, ObjectId(123)] {
        inter.reason = SearchReason::Drop;
        inter.drop_item = ObjectId(456); // Absent source: refuse, but still finish the drop tail.
        inter.pick.set_found_object(answer, 3);
        inter.on_world_object_found(answer, &mut game, ServerTime(2.0));
        assert_eq!(inter.pick.click_object(), (ObjectId(0), -1));
        assert_eq!(inter.reason, SearchReason::None);
        assert_eq!(inter.drop_item, ObjectId(0));
        assert_eq!(game.selected, Some(ObjectId(99)));
        assert!(inter.pending_requests().is_empty());
    }
    game.weenie_mut(target).unwrap().pwd.bitfield = 0;
    inter.dispatch_ui_hover(
        (100, 100),
        Some(target),
        (800, 600),
        &mut game,
        ServerTime(3.0),
    );
    assert_eq!(inter.pick.click_object(), (target, -1));
    assert_eq!(
        game.selected,
        Some(ObjectId(99)),
        "positive hover remains non-selecting"
    );
}

/// Oracle: the `SearchReason` ordering and every threshold comparison in the smart-box
/// wrapper's mouse table.
#[test]
fn the_search_reasons_are_ordered_as_the_client_compares_them() {
    assert!(SearchReason::None < SearchReason::MouseOver);
    assert!(SearchReason::MouseOver < SearchReason::Select);
    assert!(SearchReason::Select < SearchReason::Examine);
    assert!(SearchReason::Examine < SearchReason::Use);
    assert!(SearchReason::Use < SearchReason::Drop);
    assert!(SearchReason::Drop < SearchReason::Drag);
    assert!(SearchReason::Drag < SearchReason::TargetedUse);
    assert_eq!(SearchReason::TargetedUse as i32, 7);
}

/// Oracle: the toolbar's message-1 handler maps element ids `0x10000192` through
/// `0x10000195` to combat-mode toggling.
#[test]
fn the_four_stance_icons_are_the_ids_the_toolbar_names() {
    for id in 0x1000_0192..=0x1000_0195u32 {
        assert!(is_combat_mode_button(ElementId(id)), "{id:#X}");
    }
    assert!(!is_combat_mode_button(ElementId(0x1000_0191)));
    assert!(!is_combat_mode_button(ElementId(0x1000_0196)));
}

/// Oracle: `crate::actions::names::ACTION_ENUM_NAMES`, the shipped `ActionMap`'s own enum table.
#[test]
fn the_action_ids_are_the_ones_the_shipped_action_map_names() {
    let name = |a: u32| crate::actions::names::enum_name_for_action(crate::actions::ActionId(a));
    assert_eq!(name(action::COMBAT_TOGGLE_COMBAT.0), "CombatToggleCombat");
    assert_eq!(name(action::COMBAT_LOW_ATTACK.0), "CombatLowAttack");
    assert_eq!(name(action::COMBAT_MEDIUM_ATTACK.0), "CombatMediumAttack");
    assert_eq!(name(action::COMBAT_HIGH_ATTACK.0), "CombatHighAttack");
    assert_eq!(name(action::SELECTION_EXAMINE.0), "SelectionExamine");
    assert_eq!(name(action::USE.0), "USE");
}

/// Oracle: `SplitState`'s contract: `split_size == max_split_size` means *move everything*;
/// there is no separate boolean.
#[test]
fn the_default_split_state_is_a_whole_stack() {
    let i = Interaction::new();
    assert!(
        dereth_client_model::World::new().split.is_whole_stack(),
        "0 >= 0, so an untouched slider moves the stack"
    );
    assert_eq!(i.search_reason(), SearchReason::None);
    assert_eq!(i.target_mode(), TargetMode::None);
}

#[test]
fn trade_split_notices_replay_in_the_order_the_batch_raised_them() {
    const SOURCE: ObjectId = ObjectId(0x7100_0001);
    const RESULT: ObjectId = ObjectId(0x7100_0002);
    fn game() -> dereth_client_model::World {
        let mut game = dereth_client_model::World::new();
        let mut result = dereth_client_model::Weenie::new(RESULT);
        result.pwd.wcid = 0xCAFE;
        result.pwd.stack_size = Some(3);
        game.tables.weenies.insert(RESULT, result);
        game.trade.pending_split = Some(dereth_client_model::trade::PendingTradeSplit {
            source: SOURCE,
            wcid: 0xCAFE,
            stack_size: 3,
        });
        game
    }

    let mut matched_first = game();
    let mut out = Notices::default();
    dereth_client_model::NoticeSink::emit(
        &mut out,
        Notice::ItemAttributesChanged {
            object: RESULT,
            kind: 1,
        },
    );
    dereth_client_model::NoticeSink::emit(
        &mut out,
        Notice::AttemptFailed {
            object: SOURCE,
            reason: 0,
        },
    );
    let mut inter = Interaction::new();
    inter.absorb(&mut matched_first, out, RecordingRequests::default());
    assert_eq!(inter.take_trade_for_dummies(), vec![RESULT]);

    let mut failed_first = game();
    let mut out = Notices::default();
    dereth_client_model::NoticeSink::emit(
        &mut out,
        Notice::AttemptFailed {
            object: SOURCE,
            reason: 0,
        },
    );
    dereth_client_model::NoticeSink::emit(
        &mut out,
        Notice::ItemAttributesChanged {
            object: RESULT,
            kind: 1,
        },
    );
    let mut inter = Interaction::new();
    inter.absorb(&mut failed_first, out, RecordingRequests::default());
    assert!(inter.take_trade_for_dummies().is_empty());
    assert!(failed_first.trade.pending_split.is_none());
}

/// Changing target mode clears a pending leave request, while setting the current mode again
/// preserves it. A generic use can therefore enter targeted-use mode without a stale request
/// canceling that transition during the next use-time update.
#[test]
fn target_mode_change_cancels_pending_leave_but_same_mode_does_not() {
    let mut i = Interaction::new();
    i.set_target_mode(TargetMode::Use);
    i.leave_target_mode = true;
    i.set_target_mode(TargetMode::UseTarget);
    i.run_leave_target_mode();
    assert_eq!(i.target_mode(), TargetMode::UseTarget);
    i.leave_target_mode = true;
    i.set_target_mode(TargetMode::UseTarget);
    i.run_leave_target_mode();
    assert_eq!(i.target_mode(), TargetMode::None);
    assert!(!i.leave_target_mode);
}

/// The make-shortcut key on the selected object: the first empty slot takes it, with the
/// add sent to the server; asked again, the object already has one and the player is told;
/// with every slot full the player is told that instead.
#[test]
fn the_make_shortcut_key_fills_the_first_empty_slot_or_says_why_not() {
    const PLAYER: ObjectId = ObjectId(0x5000_0001);
    const COAT: ObjectId = ObjectId(0x8000_0010);
    let mut game = dereth_client_model::World::new();
    game.player = Some(PLAYER);
    game.tables
        .weenies
        .insert(PLAYER, dereth_client_model::weenie::Weenie::new(PLAYER));
    let mut coat = dereth_client_model::weenie::Weenie::new(COAT);
    coat.pwd.name = "Academy Coat".to_owned();
    coat.pwd.container_id = Some(PLAYER);
    game.tables.weenies.insert(COAT, coat);
    // Slot 0 is taken by something else, so the first empty slot is 1.
    game.player_system
        .add_shortcut(dereth_protocol::login::ShortCutData {
            index: 0,
            object_id: PLAYER,
            spell_id: 0,
        });
    let lines = |game: &dereth_client_model::World| -> Vec<(u32, String)> {
        game.scroll
            .pending()
            .iter()
            .map(|f| (f.chat_type, f.body.clone()))
            .collect()
    };

    let mut inter = Interaction::new();
    inter.queue(Vec::new(), vec![UiRequest::CreateShortcut(COAT)]);
    assert!(inter
        .run_ui_requests(&mut game, false, ServerTime(1.0))
        .is_empty());
    assert_eq!(game.player_system.shortcut_at(1), Some(COAT));
    assert!(
        matches!(
            inter.pending_requests(),
            [Request::AddShortCut(m)] if m.shortcut.index == 1 && m.shortcut.object_id == COAT
        ),
        "{:?}",
        inter.pending_requests()
    );

    let mut inter = Interaction::new();
    inter.queue(Vec::new(), vec![UiRequest::CreateShortcut(COAT)]);
    inter.run_ui_requests(&mut game, false, ServerTime(2.0));
    assert!(
        inter.pending_requests().is_empty(),
        "{:?}",
        inter.pending_requests()
    );
    assert!(
        lines(&game).contains(&(
            0x1A,
            "There is already a shortcut to the Academy Coat".to_owned()
        )),
        "{:?}",
        lines(&game)
    );

    game.player_system.remove_shortcut(1);
    for n in 1..dereth_client_model::player::SHORTCUT_SLOTS {
        game.player_system
            .add_shortcut(dereth_protocol::login::ShortCutData {
                index: i32::try_from(n).unwrap(),
                object_id: PLAYER,
                spell_id: 0,
            });
    }
    let mut inter = Interaction::new();
    inter.queue(Vec::new(), vec![UiRequest::CreateShortcut(COAT)]);
    inter.run_ui_requests(&mut game, false, ServerTime(3.0));
    assert!(
        inter.pending_requests().is_empty(),
        "{:?}",
        inter.pending_requests()
    );
    assert!(
        lines(&game).contains(&(0x1A, "There are no free shortcut slots".to_owned())),
        "{:?}",
        lines(&game)
    );
}

/// A thing the client will not make a shortcut to (the shopkeeper's own, or one the pack has no
/// room for), dropped on a used slot of the bar: the shortcut that was there goes to the next empty
/// slot, and the server is told of its new place. With every other slot taken it stays.
///
/// Behaviour: shortcut.bar.a-refused-drop-moves-the-shortcut-that-was-there-to-the-next-free-slot
#[test]
fn a_refused_drop_on_a_used_slot_keeps_the_shortcut_that_was_there() {
    const PLAYER: ObjectId = ObjectId(0x5000_0001);
    const VENDOR: ObjectId = ObjectId(0x7000_0001);
    const OLD: ObjectId = ObjectId(0x8000_0010);
    const NEW: ObjectId = ObjectId(0x8000_0011);
    const OTHER: ObjectId = ObjectId(0x8000_0100);
    let last = dereth_client_model::player::SHORTCUT_SLOTS;
    // Whose the thing dropped is, the slots taken, and where the old shortcut goes from slot 3.
    for (owner, taken, to) in [
        (Some(VENDOR), vec![3], 4),
        (Some(VENDOR), vec![3, 4, 5], 6),
        (Some(VENDOR), (3..last).collect(), 0),
        (Some(VENDOR), (0..last).collect(), 3),
        (None, vec![3], 4),
    ] {
        let case = format!("owner {owner:?}, slots taken {taken:?}");
        let mut game = dereth_client_model::World::new();
        game.player = Some(PLAYER);
        game.shop.vendor_id = Some(VENDOR);
        // A pack with no room.
        let mut player = dereth_client_model::weenie::Weenie::new(PLAYER);
        player.pwd.items_capacity = Some(0);
        game.tables.weenies.insert(PLAYER, player);
        for (id, container) in [(OLD, Some(PLAYER)), (NEW, owner)] {
            let mut w = dereth_client_model::weenie::Weenie::new(id);
            w.pwd.container_id = container;
            game.tables.weenies.insert(id, w);
        }
        for n in &taken {
            game.player_system
                .add_shortcut(dereth_protocol::login::ShortCutData {
                    index: i32::try_from(*n).unwrap(),
                    object_id: if *n == 3 {
                        OLD
                    } else {
                        ObjectId(OTHER.0 + u32::try_from(*n).unwrap())
                    },
                    spell_id: 0,
                });
        }

        let mut inter = Interaction::new();
        let drop = UiRequest::DragDrop {
            item: NEW,
            target: DropTarget::ShortcutSlot(3),
        };
        inter.queue(Vec::new(), vec![drop]);
        inter.run_ui_requests(&mut game, false, ServerTime(1.0));

        assert_eq!(game.player_system.shortcut_slot_of(NEW), None, "{case}");
        assert_eq!(game.player_system.shortcut_slot_of(OLD), Some(to), "{case}");
        assert!(
            matches!(
                inter.pending_requests(),
                [Request::RemoveShortCut(off), Request::AddShortCut(on)]
                    if off.index == 3
                        && on.shortcut.object_id == OLD
                        && usize::try_from(on.shortcut.index) == Ok(to)
            ),
            "{case}: {:?}",
            inter.pending_requests()
        );
    }
}

/// A thing fixed in place, a creature and the shopkeeper's own goods get no shortcut, by the key or
/// by a drop on a slot: the player is told so, and nothing is asked of the server, a pick-up
/// included. A player passes that check, though a creature: the player's own main pack goes on the
/// bar, and for another player it is the pick-up that is refused.
///
/// Behaviour: shortcut.bar.a-thing-fixed-in-place-and-a-creature-get-no-shortcut
#[test]
fn a_thing_fixed_in_place_and_a_creature_get_no_shortcut() {
    use dereth_rules::weenie::{bitfield, item_type};
    const PLAYER: ObjectId = ObjectId(0x5000_0001);
    const VENDOR: ObjectId = ObjectId(0x7000_0001);
    const THING: ObjectId = ObjectId(0x8000_0010);
    let creature = item_type::CREATURE;
    // The object, its description bits, its type, whose it is, and whether it may be a shortcut.
    for (what, id, bits, kind, owner, eligible) in [
        ("Door", THING, bitfield::STUCK, 0, None, false),
        ("Drudge", THING, 0, creature, None, false),
        ("Statue", THING, bitfield::STUCK, creature, None, false),
        ("Lamp", THING, 0, 0, Some(VENDOR), false),
        ("Visitor", THING, bitfield::PLAYER, creature, None, true),
        ("Tester", PLAYER, bitfield::PLAYER, creature, None, true),
    ] {
        for by_key in [true, false] {
            let mut game = dereth_client_model::World::new();
            game.player = Some(PLAYER);
            game.shop.vendor_id = Some(VENDOR);
            game.tables
                .weenies
                .insert(PLAYER, dereth_client_model::weenie::Weenie::new(PLAYER));
            let mut w = dereth_client_model::weenie::Weenie::new(id);
            w.pwd.name = what.to_owned();
            w.pwd.bitfield = bits;
            w.pwd.obj_type = kind;
            w.pwd.container_id = owner;
            game.tables.weenies.insert(id, w);

            let mut inter = Interaction::new();
            let ask = if by_key {
                UiRequest::CreateShortcut(id)
            } else {
                UiRequest::DragDrop {
                    item: id,
                    target: DropTarget::ShortcutSlot(3),
                }
            };
            inter.queue(Vec::new(), vec![ask]);
            inter.run_ui_requests(&mut game, false, ServerTime(1.0));

            let case = format!("{what}, by key {by_key}");
            let told: Vec<(u32, String)> = game
                .scroll
                .pending()
                .iter()
                .map(|f| (f.chat_type, f.body.clone()))
                .collect();
            let refusal = (0x1A, format!("You cannot make a shortcut to the {what}"));
            let sent = inter.pending_requests();
            if !eligible {
                assert_eq!(told, [refusal], "{case}");
                assert!(sent.is_empty(), "{case}: {sent:?}");
            } else if id == PLAYER {
                let slot = if by_key { 0 } else { 3 };
                assert!(told.is_empty(), "{case}: {told:?}");
                assert_eq!(game.player_system.shortcut_at(slot), Some(id), "{case}");
            } else {
                assert!(
                    !told.is_empty() && !told.contains(&refusal),
                    "{case}: {told:?}"
                );
                assert!(sent.is_empty(), "{case}: {sent:?}");
            }
        }
    }
}

/// Every `PlayerOption_*` row names the option its action spells, no action or option twice.
#[test]
fn the_player_option_actions_name_their_own_options() {
    use dereth_client_contract::actions::{names::enum_name_for_action, ActionId};
    use dereth_client_model::player::options::PLAYER_OPTIONS;
    let mut actions = std::collections::BTreeSet::new();
    let mut options = std::collections::BTreeSet::new();
    for (a, o) in PLAYER_OPTION_ACTIONS {
        let want = format!("PlayerOption_{}", PLAYER_OPTIONS[o].0);
        assert_eq!(enum_name_for_action(ActionId(a)), want, "{a:#x}");
        assert!(actions.insert(a) && options.insert(o));
    }
    assert_eq!(player_option_action(0x1000_013F), Some(52));
    assert_eq!(player_option_action(0x1000_0125), Some(46));
    assert_eq!(
        player_option_action(0x1000_012F),
        Some(50),
        "show-cloak flips its option"
    );
}

/// A bound hear-PK-deaths key flips the option both ways, and each flip is saved at once as a
/// `0x0005`; a non-auto-saved option only marks the module dirty.
/// Behaviour: presentation.era.key-rows-and-option-keys-follow-the-world
/// A key bound to an option the world's page leaves out changes nothing and sends nothing; the
/// same key flips it on a world with the system, and the saved value was waiting there.
#[test]
fn an_option_key_does_nothing_where_the_world_leaves_its_row_out() {
    use dereth_client_contract::actions::{Action, ActionId};
    use dereth_client_model::player::options::option;
    use dereth_primitives::era::EraFeatures;
    const DRAG_ITEM_OPENS_TRADE: u32 = 0x1000_0088;
    let mut inter = Interaction::new();
    let mut game = dereth_client_model::World::new();
    let phys = crate::selection_geometry::SceneSelectionPhysics::default();
    game.player_system
        .options
        .set(option::DRAG_ITEM_ON_PLAYER_OPENS_SECURE_TRADE, true);
    let press = |inter: &mut Interaction, game: &mut dereth_client_model::World| {
        inter.on_actions(
            vec![Action::begin(ActionId(DRAG_ITEM_OPENS_TRADE))],
            game,
            &phys,
            0.0,
            false,
            dereth_primitives::LocalTime(1.0),
            None,
        );
        game.player_system
            .options
            .get(option::DRAG_ITEM_ON_PLAYER_OPENS_SECURE_TRADE)
    };
    inter.era_features = EraFeatures {
        trade: false,
        ..EraFeatures::ALL
    };
    assert!(press(&mut inter, &mut game), "the saved value stands");
    assert!(inter.take_pending_requests().is_empty(), "nothing is sent");
    assert_eq!(inter.stats.option_actions_toggled, 0);
    inter.era_features = EraFeatures::ALL;
    assert!(!press(&mut inter, &mut game), "with trade the key flips it");
    assert_eq!(inter.stats.option_actions_toggled, 1);
}

/// Behaviour: presentation.era.house-commands-follow-their-months
/// `@house recall` on a world with houses and no apartments answers here and sends nothing, as
/// `@hr` does; `@house open` is the houses' and still goes out.
#[test]
fn a_house_command_is_refused_locally_on_a_world_without_it() {
    use dereth_primitives::era::EraFeatures;
    let run = |features: EraFeatures, line: &str| {
        let mut game = dereth_client_model::World::new();
        let mut inter = Interaction::new();
        inter.era_features = features;
        inter.queue(
            vec![],
            vec![UiRequest::ChatLine {
                window: 1,
                text: line.into(),
            }],
        );
        inter.run_ui_requests(&mut game, false, ServerTime(1.0));
        inter.take_pending_requests().len()
    };
    let first_houses = EraFeatures {
        mansion_recall: false,
        house_available: false,
        ..EraFeatures::ALL
    };
    for line in ["@hom", "@house mansion_recall"] {
        assert_eq!(run(first_houses, line), 0, "{line}");
        assert_eq!(run(EraFeatures::ALL, line), 1, "{line}");
    }
    assert_eq!(run(first_houses, "@house available cottages"), 0);
    for line in ["@house recall", "@hr", "@house open"] {
        assert_eq!(run(first_houses, line), 1, "{line}");
    }
}

#[test]
fn a_player_option_action_flips_its_option_and_saves_an_auto_saved_one_at_once() {
    use dereth_client_contract::actions::{Action, ActionId};
    use dereth_client_model::player::options::option;
    let mut inter = Interaction::new();
    let mut game = dereth_client_model::World::new();
    let phys = crate::selection_geometry::SceneSelectionPhysics::default();
    let press = |inter: &mut Interaction, game: &mut dereth_client_model::World, id| {
        inter.on_actions(
            vec![Action::begin(ActionId(id))],
            game,
            &phys,
            0.0,
            false,
            dereth_primitives::LocalTime(1.0),
            None,
        )
    };
    let sent = |inter: &mut Interaction| -> Vec<(u32, u32)> {
        inter
            .take_pending_requests()
            .into_iter()
            .filter_map(|r| match r {
                Request::PlayerOptionChanged(e) => Some((e.option, e.value)),
                _ => None,
            })
            .collect()
    };
    assert!(game.player_system.options.hear_pk_deaths());
    assert!(press(&mut inter, &mut game, 0x1000_013F).is_empty());
    assert!(!game.player_system.options.hear_pk_deaths());
    assert_eq!(sent(&mut inter), vec![(52, 0)]);
    assert!(press(&mut inter, &mut game, 0x1000_013F).is_empty());
    assert!(game.player_system.options.hear_pk_deaths());
    assert_eq!(sent(&mut inter), vec![(52, 1)]);

    // Advanced combat UI is not saved at once: it only dirties the module.
    assert!(!game.player_system.options.get(option::ADVANCED_COMBAT_UI));
    assert!(press(&mut inter, &mut game, 0x1000_007D).is_empty());
    assert!(game.player_system.options.get(option::ADVANCED_COMBAT_UI));
    assert!(sent(&mut inter).is_empty());
    assert!(game.player_system.is_dirty());
    assert_eq!(inter.stats.option_actions_toggled, 3);

    // An action with no arm is handed back.
    let left = press(&mut inter, &mut game, 0x1000_0400);
    assert_eq!(left.len(), 1);
}

/// The four item keys of the selection map: Select Self selects the player; Give hands the
/// selected item to the creature selected before it, and refuses out loud when that is no
/// creature; Drop refuses an item the player does not carry; Move to Main Pack asks for the
/// main pack. Each is taken, whatever it then does.
#[test]
fn the_select_self_give_drop_and_main_pack_keys_act_on_the_selection() {
    use dereth_client_contract::actions::{Action, ActionId};
    use {dereth_client_model::weenie::Weenie, dereth_rules::weenie::item_type};
    const PLAYER: ObjectId = ObjectId(0x5000_0001);
    const COAT: ObjectId = ObjectId(0x8000_0010);
    const GUARD: ObjectId = ObjectId(0x8000_0020);
    const ROCK: ObjectId = ObjectId(0x8000_0030);
    let mut game = dereth_client_model::World::new();
    game.player = Some(PLAYER);
    game.tables.weenies.insert(PLAYER, Weenie::new(PLAYER));
    let mut coat = Weenie::new(COAT);
    coat.pwd.name = "Academy Coat".to_owned();
    coat.pwd.container_id = Some(PLAYER);
    game.tables.weenies.insert(COAT, coat);
    let mut guard = Weenie::new(GUARD);
    guard.pwd.name = "Town Guard".to_owned();
    guard.pwd.obj_type = item_type::CREATURE;
    game.tables.weenies.insert(GUARD, guard);
    let mut rock = Weenie::new(ROCK);
    rock.pwd.name = "Rock".to_owned();
    game.tables.weenies.insert(ROCK, rock);
    let phys = crate::selection_geometry::SceneSelectionPhysics::default();
    let mut inter = Interaction::new();
    let mut press = |game: &mut dereth_client_model::World, id: u32| {
        let left = inter.on_actions(
            vec![Action::begin(ActionId(id))],
            game,
            &phys,
            0.0,
            false,
            dereth_primitives::LocalTime(1.0),
            None,
        );
        assert!(left.is_empty(), "{id:#x} is taken");
        inter.take_pending_requests()
    };
    let said = |game: &dereth_client_model::World, text: &str| {
        game.scroll
            .pending()
            .iter()
            .any(|f| f.chat_type == 0x1A && f.body.contains(text))
    };

    game.selected = Some(ROCK);
    press(&mut game, action::SELECTION_SELF.0);
    assert_eq!(
        game.selected,
        Some(PLAYER),
        "Select Self selects the player"
    );

    // The main pack: the player has no room in it, and says so.
    game.selected = Some(ROCK);
    assert!(press(&mut game, action::SELECTION_MOVE_TO_MAIN_PACK.0).is_empty());
    assert!(said(&game, "is completely full!"));

    game.selected = Some(COAT);
    game.prev_selected = Some(GUARD);
    let sent = press(&mut game, action::SELECTION_GIVE.0);
    assert!(
        sent.iter().any(
            |r| matches!(r, Request::GiveObjectRequest(g) if g.item == COAT
                && g.target == GUARD)
        ),
        "the coat goes to the guard: {sent:?}"
    );
    assert_eq!(
        game.selected,
        Some(GUARD),
        "and the guard is selected again"
    );

    game.selected = Some(COAT);
    game.prev_selected = Some(ROCK);
    assert!(press(&mut game, action::SELECTION_GIVE.0).is_empty());
    assert!(said(
        &game,
        "You must select a creature or a character to give that to."
    ));

    game.selected = Some(ROCK);
    assert!(press(&mut game, action::SELECTION_DROP.0).is_empty());
    assert!(said(&game, "You must pick that up first"));
}

/// The previous-selection key never selects a player of another world the player has since chosen
/// not to see, nor what one holds, and leaves the selection as it was; it goes back to anything
/// else, a monster the server numbered in the same block among them, and to them again once they
/// are shown.
///
/// Behaviour: presentation.other-worlds.hidden-leaves-them-out-of-the-picture-the-radar-and-selection
#[test]
fn the_previous_selection_key_passes_over_one_the_player_chose_not_to_see() {
    use dereth_client_contract::actions::{Action, ActionId};
    use dereth_client_contract::options::other_worlds::{Look, PLAYERS_OF_OTHER_WORLDS};
    use dereth_client_contract::options::store;
    use dereth_protocol::types::{physicsdesc::flags, PhysicsDesc, PublicWeenieDesc};
    use dereth_rules::weenie::bitfield::{ATTACKABLE, PLAYER};
    const BODY: u32 = 0x0200_0001;
    const RIGHT_HAND: u32 = 1;
    const VISITOR: ObjectId = ObjectId(0x6000_0001);
    const WAND: ObjectId = ObjectId(0x6F00_0001);
    const MONSTER: ObjectId = ObjectId(0x6000_0002);
    const CHEST: ObjectId = ObjectId(0x8000_0010);
    let mut game = dereth_client_model::World::new();
    game.register_physics_setup(
        BODY,
        dereth_client_model::objects::PhysicsSetupFacts::Ready {
            holding_locations: [RIGHT_HAND].into(),
        },
    );
    for (id, name, bits, holder) in [
        (VISITOR, "Bob@coldeve", PLAYER, None),
        (WAND, "Wand", 0, Some(VISITOR)),
        (MONSTER, "Drudge Prowler", ATTACKABLE, None),
        (CHEST, "Chest", 0, None),
    ] {
        let create = dereth_protocol::objects::ObjectCreatePayload {
            id,
            physicsdesc: PhysicsDesc {
                bitfield: flags::SETUP | holder.map_or(0, |_| flags::PARENT),
                setup_id: Some(BODY),
                parent: holder.map(|h| (h, RIGHT_HAND)),
                ..PhysicsDesc::default()
            },
            wdesc: PublicWeenieDesc {
                name: name.into(),
                bitfield: bits,
                ..PublicWeenieDesc::default()
            },
            ..Default::default()
        };
        game.create_or_merge(&create, ServerTime(1.0), &mut Notices::default())
            .expect("it is made");
    }
    let phys = crate::selection_geometry::SceneSelectionPhysics::default();
    let mut inter = Interaction::new();
    let mut back_from_the_chest_to = |game: &mut dereth_client_model::World, before: ObjectId| {
        game.set_selected_object(Some(before), false, &mut Notices::default());
        game.set_selected_object(Some(CHEST), false, &mut Notices::default());
        let left = inter.on_actions(
            vec![Action::begin(ActionId(
                action::SELECTION_PREVIOUS_SELECTION.0,
            ))],
            game,
            &phys,
            0.0,
            false,
            dereth_primitives::LocalTime(1.0),
            None,
        );
        assert!(left.is_empty(), "the key is taken");
        game.selected
    };
    store::init();
    for look in [Look::Solid, Look::Faded, Look::Hidden, Look::Solid] {
        assert!(store::set_value(
            PLAYERS_OF_OTHER_WORLDS,
            dereth_client_contract::PrefValue::Int(look.value())
        ));
        for (id, theirs) in [(VISITOR, true), (WAND, true), (MONSTER, false)] {
            let want = if theirs && look.hides() { CHEST } else { id };
            assert_eq!(
                back_from_the_chest_to(&mut game, id),
                Some(want),
                "{id:?} {look:?}"
            );
        }
    }
    store::clear();
}

/// Event `0x0318` queues its one string for a message box, exactly as `0x0004` does.
#[test]
fn event_0318_raises_the_same_pop_up_as_0004() {
    use dereth_client_net::client_session::SessionEvent;
    fn ui_event<M: dereth_protocol::Message>(m: &M) -> SessionEvent {
        let mut blob = M::OPCODE.0.to_le_bytes().to_vec();
        blob.extend(dereth_protocol::write_body(m).expect("a synthetic message encodes"));
        SessionEvent::UiEvent {
            opcode: M::OPCODE,
            blob,
        }
    }
    let mut inter = Interaction::new();
    let mut game = dereth_client_model::World::new();
    apply_events(
        &mut inter,
        &[
            ui_event(&dereth_protocol::comms::CommunicationPopUpString0318 {
                message: "Welcome to the Olthoi Horde.".into(),
            }),
            ui_event(&dereth_protocol::comms::CommunicationPopUpString {
                message: "Welcome back.".into(),
            }),
        ],
        &mut game,
    );
    assert_eq!(
        inter.take_pop_up_strings(),
        vec![
            "Welcome to the Olthoi Horde.".to_owned(),
            "Welcome back.".to_owned()
        ]
    );
    assert_eq!(inter.stats.pop_up_strings, 2);
    assert_eq!(inter.stats.pop_up_strings_undecodable, 0);
}

/// A module as the server sent it, retained, with no generic-qualities bag.
fn module_world() -> dereth_client_model::World {
    let mut game = dereth_client_model::World::new();
    game.player_system
        .apply_player_module(&dereth_protocol::login::PlayerModule::default());
    game
}

/// The module the client would send, put on the wire as `0x01A1` and read back.
fn sent_and_read_back(game: &dereth_client_model::World) -> dereth_protocol::login::PlayerModule {
    use dereth_protocol::login::CharacterCharacterOptionsEvent;
    use dereth_protocol::Message as _;
    let module = game.player_system.client_packed_module().unwrap();
    let blob = dereth_protocol::actions::pack_action(1, &CharacterCharacterOptionsEvent { module })
        .unwrap();
    let mut action = dereth_protocol::actions::unpack_action(&blob).unwrap();
    CharacterCharacterOptionsEvent::read(&mut action.body)
        .unwrap()
        .module
}

fn string_of(m: &dereth_protocol::login::PlayerModule, id: u32) -> Option<String> {
    m.gameplay_options
        .as_ref()?
        .properties
        .entries
        .iter()
        .find(|(k, _)| *k == id)
        .and_then(|(_, p)| match &p.value {
            Some(dereth_protocol::property::BasePropertyValue::String(s)) => Some(s.clone()),
            _ => None,
        })
}

/// Behaviour: none (an interface's own setting kept in the player module the server stores)
#[test]
fn an_interface_text_property_rides_in_the_module_sent_and_only_under_a_text_typed_id() {
    use dereth_protocol::login::player_module_flags as f;
    use dereth_protocol::property::{property_type, BasePropertyType};
    // The id is one the game's property table types as text.
    assert_eq!(property_type(0xE5), Some(BasePropertyType::String));
    let mut game = module_world();
    let mut inter = Interaction::new();
    inter.queue(
        Vec::new(),
        vec![
            UiRequest::SetPlayerModuleString {
                property: 0xE5,
                value: "dxhb1;1;i5000000a,,s3e".into(),
            },
            // A float-typed id is refused.
            UiRequest::SetPlayerModuleString {
                property: 0x1000_0080,
                value: "no".into(),
            },
        ],
    );
    inter.run_ui_requests(&mut game, false, ServerTime(1.0));
    assert!(game.player_system.is_dirty());
    let back = sent_and_read_back(&game);
    assert_ne!(back.option_flags & f::GAMEPLAY_OPTIONS, 0);
    assert_eq!(
        string_of(&back, 0xE5).as_deref(),
        Some("dxhb1;1;i5000000a,,s3e")
    );
    assert_eq!(string_of(&back, 0x1000_0080), None);
    assert_eq!(
        game.player_system.gameplay_option_strings(),
        Some(vec![(0xE5, "dxhb1;1;i5000000a,,s3e".to_owned())])
    );
    // The server's module, read at login, gives the property back as it was sent.
    let mut next = dereth_client_model::World::new();
    next.player_system.apply_player_module(&back);
    assert_eq!(
        next.player_system.gameplay_option_strings(),
        Some(vec![(0xE5, "dxhb1;1;i5000000a,,s3e".to_owned())])
    );
}

/// Behaviour: none (an interface's own setting kept in the player module the server stores)
#[test]
fn the_classic_window_layout_and_an_interface_text_property_keep_each_other() {
    let mut game = module_world();
    // The other interface's window placement first, then the text property.
    assert!(game
        .player_system
        .set_chat_window_option(1, 0x1000_0086, 120, ServerTime(1.0)));
    assert!(game.player_system.set_gameplay_option_string(
        0xE5,
        "dxhb1;1;".into(),
        ServerTime(1.0)
    ));
    // And the other way round: a later placement change keeps the text.
    assert!(game
        .player_system
        .set_chat_window_option(2, 0x1000_0087, 40, ServerTime(2.0)));
    let back = sent_and_read_back(&game);
    assert_eq!(string_of(&back, 0xE5).as_deref(), Some("dxhb1;1;"));
    let layout = back
        .gameplay_options
        .as_ref()
        .unwrap()
        .properties
        .entries
        .iter()
        .any(|(k, _)| *k == 0x1000_008C);
    assert!(layout, "the window layout is still there");
    // A module read back from the server and changed by the other interface again keeps it too.
    let mut next = dereth_client_model::World::new();
    next.player_system.apply_player_module(&back);
    assert!(next
        .player_system
        .set_chat_window_option(1, 0x1000_0086, 200, ServerTime(3.0)));
    let again = sent_and_read_back(&next);
    assert_eq!(string_of(&again, 0xE5).as_deref(), Some("dxhb1;1;"));
}

/// Behaviour: none (an interface's own setting kept in the player module the server stores)
#[test]
fn with_no_generic_qualities_from_the_server_the_module_sent_carries_none() {
    use dereth_protocol::login::player_module_flags as f;
    let mut game = module_world();
    game.player_system
        .set_gameplay_option_string(0xE5, "dxhb1;1;".into(), ServerTime(1.0));
    let packed = game.player_system.client_packed_module().unwrap();
    assert!(packed.generic_qualities.is_none());
    assert_eq!(packed.option_flags & f::GENERIC_QUALITIES_DATA, 0);
    assert!(sent_and_read_back(&game).generic_qualities.is_none());
}

/// Behaviour: none (an interface's own setting kept in the player module the server stores)
#[test]
fn an_interface_text_property_goes_to_the_server_a_few_seconds_after_the_last_change_once_in_the_world(
) {
    let mut game = module_world();
    let mut inter = Interaction::new();
    let set = |inter: &mut Interaction, game: &mut dereth_client_model::World, at: f64| {
        inter.queue(
            Vec::new(),
            vec![UiRequest::SetPlayerModuleString {
                property: 0xE5,
                value: format!("dxhb1;{at};"),
            }],
        );
        inter.run_ui_requests(game, false, ServerTime(at));
    };
    set(&mut inter, &mut game, 10.0);
    set(&mut inter, &mut game, 11.0);
    let sent = |inter: &Interaction| inter.stats.player_modules_sent;
    // Not yet in the world: held, however long.
    inter.run_player_module_use_time(&mut game, ServerTime(30.0));
    assert_eq!(
        sent(&inter),
        0,
        "never before the character has entered the world"
    );
    game.player_system.login_complete_sent = true;
    set(&mut inter, &mut game, 40.0);
    inter.run_player_module_use_time(&mut game, ServerTime(42.0));
    assert_eq!(sent(&inter), 0, "a change two seconds ago waits");
    set(&mut inter, &mut game, 42.0);
    inter.run_player_module_use_time(&mut game, ServerTime(44.5));
    assert_eq!(sent(&inter), 0, "the wait starts again at each change");
    inter.run_player_module_use_time(&mut game, ServerTime(45.0));
    assert_eq!(sent(&inter), 1, "one save for the run of changes");
    assert!(matches!(
        inter.pending_requests(),
        [Request::CharacterOptionsEvent(_)]
    ));
    inter.run_player_module_use_time(&mut game, ServerTime(60.0));
    assert_eq!(sent(&inter), 1, "and only one");
}

/// Behaviour: plugins.chat.a-plugins-own-line-is-never-taken-for-a-command
#[test]
fn a_line_sent_on_the_players_behalf_is_never_an_extensions_command_and_stays_out_of_the_history() {
    let mut game = dereth_client_model::World::new();
    let mut inter = Interaction::new();
    inter.set_extension_verbs(vec!["go".to_owned(), "plugin".to_owned()]);
    inter.queue(
        Vec::new(),
        vec![
            UiRequest::ChatLineOnBehalf {
                window: 1,
                text: "/go now".into(),
            },
            UiRequest::ChatLineOnBehalf {
                window: 1,
                text: "\u{FF0F}plugin unload network.dereth.tank".into(),
            },
        ],
    );
    inter.run_ui_requests(&mut game, false, ServerTime(1.0));
    assert!(
        inter.take_extension_commands().is_empty(),
        "neither line is taken for a command"
    );
    assert!(
        game.chat
            .entries
            .get(&1)
            .is_none_or(|e| e.history().is_empty()),
        "nor kept in the history"
    );
    inter.queue(
        Vec::new(),
        vec![UiRequest::ChatLine {
            window: 1,
            text: "/go now".into(),
        }],
    );
    inter.run_ui_requests(&mut game, false, ServerTime(2.0));
    let typed = inter.take_extension_commands();
    assert_eq!(
        typed
            .iter()
            .map(|c| (c.verb.as_str(), c.args.as_str()))
            .collect::<Vec<_>>(),
        [("go", "now")],
        "the same line typed is the command"
    );
    assert_eq!(game.chat.entries[&1].history(), ["/go now"]);
}

/// Behaviour: presentation.era.endurance-information-follows-the-world-profile
#[test]
fn endurance_help_never_advertises_later_benefits_on_launch() {
    use dereth_primitives::EraId;
    for era in EraId::ALL {
        let mut game = dereth_client_model::World::new();
        let mut inter = Interaction::new();
        inter.era_features = era.features();
        inter.queue(
            vec![],
            vec![UiRequest::ChatLine {
                window: 8,
                text: "@endurance".into(),
            }],
        );
        inter.run_ui_requests(&mut game, false, ServerTime(1.0));
        assert!(inter.take_pending_requests().is_empty());
        let lines = game.scroll.drain();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].window, 8);
        if era == EraId::Launch {
            assert_eq!(
                lines[0].body,
                "This command is not available in this world."
            );
            assert_eq!(inter.stats.chat_commands_refused, 1);
        } else {
            assert!(lines[0].body.contains("stamina"));
            assert_eq!(inter.stats.chat_commands_refused, 0);
        }
    }
}

/// A use of something in the world made before the client has told the server it has arrived
/// from a teleport waits, and goes out once the arrival is reported, in the order it was made;
/// a use of the player's own things goes out at once; a character session that ends first sends
/// none of what it held.
///
/// Behaviour: use.portal-space.a-use-of-the-world-made-before-the-arrival-waits-for-it
#[test]
fn a_use_of_the_world_made_before_the_arrival_waits_for_it_and_the_players_own_do_not() {
    use dereth_client_model::weenie::{item_useable, Weenie};
    const PLAYER: ObjectId = ObjectId(0x5000_0001);
    const PORTAL: ObjectId = ObjectId(0x7A9B_4080);
    const POTION: ObjectId = ObjectId(0x8000_0010);
    let mut game = dereth_client_model::World::new();
    game.player = Some(PLAYER);
    game.tables.weenies.insert(PLAYER, Weenie::new(PLAYER));
    let mut portal = Weenie::new(PORTAL);
    portal.pwd.name = "Portal to Town Network".to_owned();
    portal.pwd.bitfield = dereth_rules::weenie::bitfield::STUCK;
    portal.pwd.useability = Some(item_useable::REMOTE);
    game.tables.weenies.insert(PORTAL, portal);
    let mut potion = Weenie::new(POTION);
    potion.pwd.name = "Health Potion".to_owned();
    potion.pwd.container_id = Some(PLAYER);
    potion.pwd.useability = Some(item_useable::CONTAINED);
    game.tables.weenies.insert(POTION, potion);
    let uses = |sent: &[Request]| -> Vec<ObjectId> {
        sent.iter()
            .filter_map(|r| match r {
                Request::UseEvent(m) => Some(m.object),
                _ => None,
            })
            .collect()
    };
    let mut inter = Interaction::new();
    let frame = |inter: &mut Interaction,
                 game: &mut dereth_client_model::World,
                 now: f64,
                 used: Option<ObjectId>| {
        if let Some(id) = used {
            inter.queue(vec![], vec![UiRequest::Use(id)]);
            assert!(inter
                .run_ui_requests(game, true, ServerTime(now))
                .is_empty());
        }
        frame::flush_requests(inter, game, None, true);
        uses(&inter.last_sent)
    };

    // In portal space: the portal waits, the potion does not.
    inter.note_arrival_pending(true);
    assert_eq!(frame(&mut inter, &mut game, 10.0, Some(PORTAL)), vec![]);
    assert_eq!(
        frame(&mut inter, &mut game, 10.5, Some(POTION)),
        vec![POTION]
    );
    assert_eq!(frame(&mut inter, &mut game, 11.0, None), vec![]);
    assert_eq!(inter.held_uses(), 1);

    // The arrival is reported: the portal's use goes out, once.
    inter.note_arrival_pending(false);
    assert_eq!(frame(&mut inter, &mut game, 12.0, None), vec![PORTAL]);
    assert_eq!(frame(&mut inter, &mut game, 12.5, None), vec![]);
    assert_eq!(inter.held_uses(), 0);

    // Held, and then the character leaves the world before arriving: nothing goes out.
    inter.note_arrival_pending(true);
    assert_eq!(frame(&mut inter, &mut game, 13.0, Some(PORTAL)), vec![]);
    game.player = None;
    inter.note_arrival_pending(false);
    assert_eq!(frame(&mut inter, &mut game, 14.0, None), vec![]);
    assert_eq!(inter.held_uses(), 0);
}

/// Behaviour: plugins.events.the-players-pick-in-the-world-tells-the-object-and-leaves-the-selection
#[test]
fn a_pick_for_plugins_is_kept_for_them_and_neither_selects_nor_lights_the_object() {
    let mut game = dereth_client_model::World::new();
    let target = ObjectId(42);
    game.tables
        .weenies
        .insert(target, dereth_client_model::weenie::Weenie::new(target));
    game.selected = Some(ObjectId(99));
    let mut inter = Interaction::new();
    inter.note_cursor((100, 100));
    assert!(inter.pick_for_plugins((800, 600)));
    assert_eq!(inter.reason, SearchReason::PluginPick);
    // A click's search can't take its place while it is in flight.
    assert!(!inter.pick_for_plugins((800, 600)));
    inter.pick.set_found_object(target, 1);
    inter.on_world_object_found(target, &mut game, ServerTime(1.0));
    assert_eq!(inter.reason, SearchReason::None);
    assert_eq!(game.selected, Some(ObjectId(99)));
    assert!(inter.take_pending_lighting().is_empty());
    assert!(inter.pending_requests().is_empty());
    assert_eq!(inter.take_plugin_picks(), vec![target]);
    assert!(inter.take_plugin_picks().is_empty());
    // Over nothing: no pick is told.
    assert!(inter.pick_for_plugins((800, 600)));
    inter.on_world_object_found(ObjectId(0), &mut game, ServerTime(2.0));
    assert!(inter.take_plugin_picks().is_empty());
    // Off the game's view (a window over it): no search starts.
    inter.note_pointer_over_game_view(false);
    assert!(!inter.pick_for_plugins((800, 600)));
}

/// Behaviour: plugins.events.a-selection-change-says-who-made-it
#[test]
fn a_click_in_the_world_selects_as_the_mouse_and_the_object_going_away_clears_as_the_client() {
    use dereth_client_model::selection::SelectionSource;
    let mut game = dereth_client_model::World::new();
    let target = ObjectId(42);
    game.tables
        .weenies
        .insert(target, dereth_client_model::weenie::Weenie::new(target));
    assert_eq!(game.selection_source, SelectionSource::Unknown);
    let mut inter = Interaction::new();
    inter.reason = SearchReason::Select;
    inter.pick.set_found_object(target, 1);
    inter.on_world_object_found(target, &mut game, ServerTime(1.0));
    assert_eq!(game.selected, Some(target));
    assert_eq!(game.selection_source, SelectionSource::Mouse);
    // What the client changes after the click is its own again.
    assert_eq!(game.selecting_for, SelectionSource::Client);
    game.delete_object(target, ServerTime(2.0), &mut dereth_client_model::NullSink);
    assert_eq!(game.selected, None);
    assert_eq!(game.selection_source, SelectionSource::Client);
}
