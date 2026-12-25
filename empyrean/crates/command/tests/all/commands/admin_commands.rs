//! Vectors: empyrean/fixtures/vectors/commands/admin_*
//! Admin command helpers (enum/bool parse, HUD line, wildcard, culture order, environ list,
//! shutdown broadcast) equal ACE's compiled output; world open/close, shutdown, stat, watchmen,
//! properties, exit, event and dat-export usage behave as ACE on the console.
//! Fixture: checked-in ACE JSON vectors and the local case adapters.

use empyrean_command::command_handler::CommandHandler;
use empyrean_command::command_manager;
use empyrean_command::handlers::{
    admin_commands as ac, admin_shard_commands as asc, admin_stat_commands as ast,
};
use empyrean_common::dotnet::TimeSpan;
use empyrean_common::vectors::{self, i64_of, u64_of};
use empyrean_entity::enums::WeenieType;
use empyrean_testkit::TestServer;
use empyrean_world::managers::server_manager;
use empyrean_world::managers::world_manager::WorldStatusState;

pub fn handler_of(method: &str) -> Option<&'static str> {
    let table: [(&str, &str); 115] = [
        ("HandleAdminvision", "admin_commands::handle_adminvision"),
        ("HandleAdminui", "admin_commands::handle_adminui"),
        (
            "HandleDeleteSelected",
            "admin_commands::handle_delete_selected",
        ),
        ("HandleDraw", "admin_commands::handle_draw"),
        ("HandleFinger", "admin_commands::handle_finger"),
        ("HandleFreeze", "admin_commands::handle_freeze"),
        ("HandleUnFreeze", "admin_commands::handle_un_freeze"),
        ("HandleGag", "admin_commands::handle_gag"),
        ("HandleUnGag", "admin_commands::handle_un_gag"),
        ("HandleHome", "admin_commands::handle_home"),
        ("HandleMRT", "admin_commands::handle_mrt"),
        ("HandleLimbo", "admin_commands::handle_limbo"),
        ("HandleMyIID", "admin_commands::handle_my_iid"),
        ("HandleMyServer", "admin_commands::handle_my_server"),
        ("HandlePk", "admin_commands::handle_pk"),
        (
            "HandleQuerypluginlist",
            "admin_commands::handle_querypluginlist",
        ),
        ("HandleQueryplugin", "admin_commands::handle_queryplugin"),
        ("HandleRepeat", "admin_commands::handle_repeat"),
        ("HandleRegen", "admin_commands::handle_regen"),
        ("HandleSave", "admin_commands::handle_save"),
        ("HandleServerlist", "admin_commands::handle_serverlist"),
        ("HandleSnoop", "admin_commands::handle_snoop"),
        ("HandleSmite", "admin_commands::handle_smite"),
        ("HandleTeleto", "admin_commands::handle_teleto"),
        ("HandleTeleToMe", "admin_commands::handle_tele_to_me"),
        ("HandleTeleReturn", "admin_commands::handle_tele_return"),
        ("HandleTeleAllTo", "admin_commands::handle_tele_all_to"),
        ("HandleTeleportPoi", "admin_commands::handle_teleport_poi"),
        ("HandleTeleportLOC", "admin_commands::handle_teleport_loc"),
        ("HandleTime", "admin_commands::handle_time"),
        ("HandleTrophies", "admin_commands::handle_trophies"),
        ("HandleUnlock", "admin_commands::handle_unlock"),
        ("HandleGamecast", "admin_commands::handle_gamecast"),
        ("HandleAddSpell", "admin_commands::handle_add_spell"),
        ("HandleRemoveSpell", "admin_commands::handle_remove_spell"),
        ("HandleAdminhouse", "admin_commands::handle_adminhouse"),
        ("HandleBornAgain", "admin_commands::handle_born_again"),
        ("HandleCopychar", "admin_commands::handle_copychar"),
        ("HandleCreate", "admin_commands::handle_create"),
        (
            "HandleCreateLiveOps",
            "admin_commands::handle_create_live_ops",
        ),
        ("HandleCreateNamed", "admin_commands::handle_create_named"),
        ("HandleCI", "admin_commands::handle_ci"),
        ("HandleCrack", "admin_commands::handle_crack"),
        ("HandleDeathxp", "admin_commands::handle_deathxp"),
        ("Handlede_n", "admin_commands::handlede_n"),
        (
            "Handledirect_emote_name",
            "admin_commands::handledirect_emote_name",
        ),
        ("Handlede_s", "admin_commands::handlede_s"),
        (
            "Handledirect_emote_select",
            "admin_commands::handledirect_emote_select",
        ),
        ("HandleDispel", "admin_commands::handle_dispel"),
        ("HandleEvent", "admin_commands::handle_event"),
        ("HandleFumble", "admin_commands::handle_fumble"),
        ("HandleGod", "admin_commands::handle_god"),
        ("HandleUngod", "admin_commands::handle_ungod"),
        ("HandleMagicGod", "admin_commands::handle_magic_god"),
        ("HandleModifyVital", "admin_commands::handle_modify_vital"),
        ("HandleModifySkill", "admin_commands::handle_modify_skill"),
        (
            "HandleModifyAttribute",
            "admin_commands::handle_modify_attribute",
        ),
        ("HandleHeal", "admin_commands::handle_heal"),
        ("HandleHousekeep", "admin_commands::handle_housekeep"),
        ("HandleIDlist", "admin_commands::handle_i_dlist"),
        (
            "HandleGameCastLocalEmote",
            "admin_commands::handle_game_cast_local_emote",
        ),
        ("HandleLocation", "admin_commands::handle_location"),
        ("HandleMorph", "admin_commands::handle_morph"),
        ("Handleqst", "admin_commands::handleqst"),
        ("HandleRaise", "admin_commands::handle_raise"),
        ("HandleRename", "admin_commands::handle_rename"),
        ("Handlesetadvclass", "admin_commands::handlesetadvclass"),
        ("HandleSpendxp", "admin_commands::handle_spendxp"),
        ("Handletrainskill", "admin_commands::handletrainskill"),
        ("Handlereloadsysmsg", "admin_commands::handlereloadsysmsg"),
        (
            "HandleGameCastLocal",
            "admin_commands::handle_game_cast_local",
        ),
        ("HandleSticky", "admin_commands::handle_sticky"),
        ("Handleuserlimit", "admin_commands::handleuserlimit"),
        ("Handlewatchmen", "admin_commands::handlewatchmen"),
        (
            "HandleGameCastEmote",
            "admin_commands::handle_game_cast_emote",
        ),
        ("HandleWe", "admin_commands::handle_we"),
        ("Handledumpattackers", "admin_commands::handledumpattackers"),
        ("Handleknownobjs", "admin_commands::handleknownobjs"),
        ("Handlelbinterval", "admin_commands::handlelbinterval"),
        ("Handlelbthresh", "admin_commands::handlelbthresh"),
        ("Handleradar", "admin_commands::handleradar"),
        ("HandleRaresDump", "admin_commands::handle_rares_dump"),
        (
            "Handlestormnumstormed",
            "admin_commands::handlestormnumstormed",
        ),
        ("Handlestormthresh", "admin_commands::handlestormthresh"),
        ("HandleDisplayProps", "admin_commands::handle_display_props"),
        (
            "HandleModifyServerBoolProperty",
            "admin_commands::handle_modify_server_bool_property",
        ),
        (
            "HandleFetchServerBoolProperty",
            "admin_commands::handle_fetch_server_bool_property",
        ),
        (
            "HandleModifyServerLongProperty",
            "admin_commands::handle_modify_server_long_property",
        ),
        (
            "HandleFetchServerLongProperty",
            "admin_commands::handle_fetch_server_long_property",
        ),
        (
            "HandleModifyServerFloatProperty",
            "admin_commands::handle_modify_server_float_property",
        ),
        (
            "HandleFetchServerFloatProperty",
            "admin_commands::handle_fetch_server_float_property",
        ),
        (
            "HandleModifyServerStringProperty",
            "admin_commands::handle_modify_server_string_property",
        ),
        (
            "HandleFetchServerStringProperty",
            "admin_commands::handle_fetch_server_string_property",
        ),
        (
            "HandleModifyPropertyDescription",
            "admin_commands::handle_modify_property_description",
        ),
        (
            "HandleResyncServerProperties",
            "admin_commands::handle_resync_server_properties",
        ),
        (
            "HandleFixAllegiances",
            "admin_commands::handle_fix_allegiances",
        ),
        (
            "HandleShowAllegiances",
            "admin_commands::handle_show_allegiances",
        ),
        (
            "HandleGetEnchantments",
            "admin_commands::handle_get_enchantments",
        ),
        ("HandleCM", "admin_commands::handle_cm"),
        ("HandleCISalvage", "admin_commands::handle_ci_salvage"),
        (
            "HandleSetLBEnviron",
            "admin_commands::handle_set_lb_environ",
        ),
        (
            "HandleSetGlobalEnviron",
            "admin_commands::handle_set_global_environ",
        ),
        ("HandleMoveToMe", "admin_commands::handle_move_to_me"),
        (
            "HandleReloadLootTables",
            "admin_commands::handle_reload_loot_tables",
        ),
        (
            "HandleCancelShutdown",
            "admin_shard_commands::handle_cancel_shutdown",
        ),
        (
            "HandleSetShutdownInterval",
            "admin_shard_commands::handle_set_shutdown_interval",
        ),
        (
            "ShutdownServerNow",
            "admin_shard_commands::shutdown_server_now",
        ),
        ("ShutdownServer", "admin_shard_commands::shutdown_server"),
        ("HandleHelp", "admin_shard_commands::handle_help"),
        ("HandleAllStats", "admin_stat_commands::handle_all_stats"),
        (
            "HandleServerStatus",
            "admin_stat_commands::handle_server_status",
        ),
        (
            "HandleServerPerformance",
            "admin_stat_commands::handle_server_performance",
        ),
        (
            "HandleLandblockStats",
            "admin_stat_commands::handle_landblock_stats",
        ),
        (
            "HandleLBGroupStats",
            "admin_stat_commands::handle_lb_group_stats",
        ),
        ("HandleGCStatus", "admin_stat_commands::handle_gc_status"),
    ];
    table.iter().find(|(m, _)| *m == method).map(|(_, h)| *h)
}

/// `(value, defined)` of one of the admin handlers' `Enum.TryParse` calls.
fn parse_enum(name: &str, s: &str, ignore_case: bool) -> Option<(i64, bool)> {
    match name {
        "SpellId" => {
            ac::try_parse_spell_id(s, ignore_case).map(|e| (i64::from(e.0), e.is_defined()))
        }
        "AccessLevel" => {
            ac::try_parse_access_level(s, ignore_case).map(|e| (i64::from(e.0), e.is_defined()))
        }
        "EnvironChangeType" => ac::try_parse_environ_change_type(s, ignore_case)
            .map(|e| (i64::from(e.0), e.is_defined())),
        "MaterialType" => {
            ac::try_parse_material_type(s, ignore_case).map(|e| (i64::from(e.0), e.is_defined()))
        }
        "PropertyAttribute2nd" => ac::try_parse_property_attribute_2nd(s, ignore_case)
            .map(|e| (i64::from(e.0), e.is_defined())),
        "PropertyAttribute" => ac::try_parse_property_attribute(s, ignore_case)
            .map(|e| (i64::from(e.0), e.is_defined())),
        "Skill" => ac::try_parse_skill(s, ignore_case).map(|e| (i64::from(e.0), e.is_defined())),
        "SkillAdvancementClass" => ac::try_parse_skill_advancement_class(s, ignore_case)
            .map(|e| (i64::from(e.0), e.is_defined())),
        _ => panic!("unknown enum {name}"),
    }
}

#[test]
fn enum_try_parse_matches_net() {
    let file = vectors::load_named("commands", "admin_enum_try_parse");
    for case in &file.cases {
        let name = case.input["enum"].as_str().unwrap();
        let s = case.input["s"].as_str().unwrap();
        let ignore_case = case.input["ignore_case"].as_bool().unwrap();
        let got = parse_enum(name, s, ignore_case);
        let o = &case.output;
        assert!(vectors::throws(o).is_none(), "{name} {s:?}: .NET threw");
        if o["ok"].as_bool().unwrap() {
            let (value, defined) = got.unwrap_or_else(|| panic!("{name} {s:?}: .NET parsed it"));
            assert_eq!(value, i64_of(&o["value"]).unwrap(), "{name} {s:?}: value");
            assert_eq!(
                defined,
                o["defined"].as_bool().unwrap(),
                "{name} {s:?}: defined"
            );
        } else {
            assert_eq!(got, None, "{name} {s:?}: .NET failed");
        }
    }
    assert!(!file.cases.is_empty(), "the recorded cases are present");
}

#[test]
fn verify_create_weenie_type_matches_ace() {
    let file = vectors::load_named("commands", "admin_verify_create_weenie_type");
    for case in &file.cases {
        let t = u32::try_from(u64_of(&case.input["weenie_type"]).unwrap()).unwrap();
        assert_eq!(
            ac::verify_create_weenie_type(WeenieType(t)),
            case.output.as_bool().unwrap(),
            "{t}"
        );
    }
    assert!(!file.cases.is_empty(), "the recorded cases are present");
}

#[test]
fn environ_list_msg_matches_ace() {
    let file = vectors::load_named("commands", "admin_environ_list_msg");
    assert_eq!(
        ac::environ_list_msg(),
        file.cases[0].output.as_str().unwrap()
    );
}

#[test]
fn shutdown_broadcast_matches_ace() {
    let file = vectors::load_named("commands", "admin_shutdown");
    for case in &file.cases {
        let interval = u32::try_from(u64_of(&case.input["interval"]).unwrap()).unwrap();
        let parameters: Vec<String> = case.input["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap().to_owned())
            .collect();
        let sdt = TimeSpan::from_seconds(f64::from(interval));
        let generic = asc::shutdown_broadcast_text(sdt, parameters.is_empty(), "System");
        let text = if parameters.is_empty() {
            generic
        } else {
            format!("Broadcast from System> {}\n{generic}", parameters.join(" "))
        };
        let chats = case.output["chats"].as_array().unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(
            text,
            chats[0]["text"].as_str().unwrap(),
            "{interval} {parameters:?}"
        );
        assert_eq!(chats[0]["type"].as_u64(), Some(20), "WorldBroadcast");
        assert_eq!(
            format!(
                "The server will shut down in {}",
                asc::time_remaining_text(sdt)
            ),
            case.output["remaining"].as_str().unwrap(),
            "{interval}"
        );
    }
    assert!(!file.cases.is_empty(), "the recorded cases are present");
}

#[test]
fn set_shutdown_interval_from_the_console_matches_ace() {
    let mut ts = TestServer::new();
    let file = vectors::load_named("commands", "admin_set_shutdown_interval");
    for case in &file.cases {
        let s = case.input["s"].as_str().unwrap();
        server_manager::set_shutdown_interval(&mut ts.world, 60);
        command_manager::start_console_capture();
        asc::handle_set_shutdown_interval(&mut ts.world, None, &[s.to_owned()]);
        let console = command_manager::take_console_output();
        // ServerManager.SetShutdownInterval's own log line is not the handler's console output
        let expected: Vec<&str> = case.output["console"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l.as_str().unwrap())
            .filter(|l| !l.starts_with("Server shutdown interval reset"))
            .collect();
        assert_eq!(console, expected, "{s:?}");
        assert_eq!(
            u64::from(ts.world.server_manager.shutdown_interval),
            u64_of(&case.output["interval"]).unwrap(),
            "{s:?}"
        );
    }
}

#[test]
fn bool_parse_matches_net() {
    let file = vectors::load_named("commands", "admin_bool_parse");
    for case in &file.cases {
        let s = case.input["s"].as_str().unwrap();
        match ac::dotnet_bool_parse(s) {
            Ok(v) => assert_eq!(Some(v), case.output["value"].as_bool(), "{s:?}"),
            Err(_) => {
                assert_eq!(
                    vectors::throws(&case.output),
                    Some("System.FormatException"),
                    "{s:?}"
                )
            }
        }
    }
}

#[test]
fn hud_line_matches_net() {
    let file = vectors::load_named("commands", "admin_hud_line");
    for case in &file.cases {
        let i = &case.input;
        let got = ac::hud_line(
            i["label"].as_str().unwrap(),
            i32::try_from(i64_of(&i["sold"]).unwrap()).unwrap(),
            vectors::f64_of(&i["total"]).unwrap(),
            vectors::f64_of(&i["avail"]).unwrap(),
        );
        assert_eq!(got, case.output.as_str().unwrap(), "{i}");
    }
}

#[test]
fn culture_order_matches_net() {
    let file = vectors::load_named("commands", "admin_culture_order");
    for case in &file.cases {
        let mut names: Vec<String> = case.input["names"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_str().unwrap().to_owned())
            .collect();
        names.sort_by(|a, b| ac::culture_compare(a, b));
        let expected: Vec<&str> = case
            .output
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_str().unwrap())
            .collect();
        assert_eq!(names, expected);
    }
}

#[test]
fn wildcard_match_matches_net() {
    let file = vectors::load_named("commands", "admin_wildcard_match");
    for case in &file.cases {
        let (text, filter) = (
            case.input["text"].as_str().unwrap(),
            case.input["filter"].as_str().unwrap(),
        );
        assert_eq!(
            ac::wildcard_is_match(text, filter),
            case.output.as_bool().unwrap(),
            "{text:?} ~ {filter:?}"
        );
    }
}

/// The console lines one console command wrote.
fn console(ts: &mut TestServer, handler: CommandHandler, parameters: &[&str]) -> Vec<String> {
    let parameters: Vec<String> = parameters.iter().map(|p| (*p).to_owned()).collect();
    command_manager::start_console_capture();
    handler(&mut ts.world, None, &parameters);
    command_manager::take_console_output()
}

#[test]
fn world_open_and_close_from_the_console() {
    let mut ts = TestServer::new();
    ts.world.world_manager.world_status = WorldStatusState::Open;
    let usage = "\nPlease specify state to change\n@world [open | close] <boot>\nIf closing world, using @world close boot will force players to logoff immediately";
    assert_eq!(
        console(&mut ts, asc::handle_help, &[]),
        [format!("World is currently Open{usage}")]
    );
    assert_eq!(
        console(&mut ts, asc::handle_help, &["OPEN"]),
        ["World is already open."]
    );
    assert_eq!(
        console(&mut ts, asc::handle_help, &["close"]),
        ["Closing world..."]
    );
    assert_eq!(
        ts.world.world_manager.world_status,
        WorldStatusState::Closed
    );
    assert_eq!(
        console(&mut ts, asc::handle_help, &["close", "boot"]),
        ["World is already closed."]
    );
    assert_eq!(
        console(&mut ts, asc::handle_help, &["open"]),
        ["Opening world to players..."]
    );
    assert_eq!(ts.world.world_manager.world_status, WorldStatusState::Open);
    assert_eq!(
        console(&mut ts, asc::handle_help, &["close", "BOOT"]),
        ["Closing world, and booting all online players."]
    );
    assert_eq!(
        console(&mut ts, asc::handle_help, &["sideways"]),
        [format!("World is currently Closed{usage}")]
    );
}

#[test]
fn shutdown_from_the_console_starts_the_shutdown_once() {
    let mut ts = TestServer::new();
    server_manager::set_shutdown_interval(&mut ts.world, 300);
    assert!(console(&mut ts, asc::shutdown_server, &["patch", "day"]).is_empty());
    assert!(ts.world.server_manager.shutdown_initiated);
    assert_eq!(
        ts.world.server_manager.shutdown_time,
        ts.world.now.utc.add_seconds(300.0)
    );
    assert_eq!(
        console(&mut ts, asc::shutdown_server, &[]),
        ["Shutdown is already in progress."]
    );
    assert!(console(&mut ts, asc::handle_cancel_shutdown, &[]).is_empty());
    assert!(!ts.world.server_manager.shutdown_initiated);
    // stop-now: interval 0, then the shutdown
    assert!(console(&mut ts, asc::shutdown_server_now, &[]).is_empty());
    assert_eq!(ts.world.server_manager.shutdown_interval, 0);
    assert!(ts.world.server_manager.shutdown_initiated);
}

#[test]
fn stat_reports_from_the_console() {
    let mut ts = TestServer::new();
    let _ = TestServer::take_not_ported();
    assert_eq!(
        console(&mut ts, ast::handle_server_performance, &[]),
        ["Server Performance Monitor not running. To start use /serverperformance start"]
    );
    assert_eq!(
        console(&mut ts, ast::handle_server_performance, &["START"]),
        ["Server Performance Monitor started"]
    );
    assert!(ts.world.performance.is_running);
    assert_eq!(
        console(
            &mut ts,
            ast::handle_server_performance,
            &["stop", "cumulative"]
        ),
        ["Cumulative Server Performance Monitor stopped"]
    );
    assert_eq!(
        console(&mut ts, ast::handle_server_performance, &["stop"]),
        ["Server Performance Monitor stopped"]
    );
    // three parameters: none of the switches, and the monitor is stopped
    assert_eq!(
        console(
            &mut ts,
            ast::handle_server_performance,
            &["start", "cumulative", "x"]
        ),
        ["Server Performance Monitor not running. To start use /serverperformance start"]
    );
    let lb = console(&mut ts, ast::handle_landblock_stats, &[]);
    assert_eq!(
        lb,
        [concat!(
        "Most Busy Landblock - By Average\n",
        "~5m Hits   Avg  Long  Last - ~1h Hits   Avg  Long  Last - Location   Players  Creatures\n",
        "Most Busy Landblock - By Longest\n",
        "~5m Hits   Avg  Long  Last - ~1h Hits   Avg  Long  Last - Location   Players  Creatures\n",
    )]
    );
    let groups = console(&mut ts, ast::handle_lb_group_stats, &[]);
    assert_eq!(groups.len(), 1);
    assert!(groups[0].starts_with("TickPhysicsEfficiencyTracker:   0 %, TickMultiThreadedWorkEfficiencyTracker:   0 %\nLargest Landblock Groups\n"), "{groups:?}");
    let gc = console(&mut ts, ast::handle_gc_status, &[]);
    assert!(gc[0].starts_with("GC.GetTotalMemory: 0 MB"), "{gc:?}");
}

#[test]
fn watchmen_lists_accounts_by_access_level() {
    let mut ts = TestServer::new();
    {
        let mut auth = ts.world.auth.lock();
        for (name, level) in [("u62one", 5u32), ("u62two", 5), ("u62three", 2)] {
            let mut a = auth
                .create_account(
                    name,
                    "pw",
                    empyrean_entity::enums::AccessLevel::Player,
                    std::net::Ipv4Addr::LOCALHOST.into(),
                )
                .expect("a new account");
            a.access_level = level;
            auth.update_account(&a);
        }
    }
    assert_eq!(
        console(&mut ts, ac::handlewatchmen, &["admin"]),
        ["The following accounts have been granted Admin rights:\nu62one\nu62two\n"]
    );
    assert_eq!(
        console(&mut ts, ac::handlewatchmen, &["2"]),
        ["The following accounts have been granted Sentinel rights:\nu62three\n"]
    );
    // no parameter: Advocate; a failed parse: default(AccessLevel), Player; an undefined number: Advocate
    assert_eq!(
        console(&mut ts, ac::handlewatchmen, &[]),
        ["There are no accounts with Advocate rights."]
    );
    assert_eq!(
        console(&mut ts, ac::handlewatchmen, &["nobody"]),
        ["There are no accounts with Player rights."]
    );
    assert_eq!(
        console(&mut ts, ac::handlewatchmen, &["77"]),
        ["There are no accounts with Advocate rights."]
    );
}

#[test]
fn server_properties_from_the_console() {
    let mut ts = TestServer::new();
    assert_eq!(
        console(
            &mut ts,
            ac::handle_modify_server_bool_property,
            &["world_closed", "maybe"]
        ),
        ["Please input a valid bool"]
    );
    assert_eq!(
        console(
            &mut ts,
            ac::handle_modify_server_bool_property,
            &["no_such_bool", "true"]
        ),
        ["Unknown bool property was not updated. Type showprops for a list of properties."]
    );
    assert_eq!(
        console(
            &mut ts,
            ac::handle_modify_server_bool_property,
            &["world_closed", " TRUE "]
        ),
        ["Bool property successfully updated!"]
    );
    let fetched = console(
        &mut ts,
        ac::handle_fetch_server_bool_property,
        &["world_closed"],
    );
    assert_eq!(fetched.len(), 1);
    assert!(
        fetched[0].starts_with("world_closed - ") && fetched[0].ends_with(": True"),
        "{fetched:?}"
    );
    assert_eq!(
        console(
            &mut ts,
            ac::handle_modify_server_long_property,
            &["max_chars_per_account", "x"]
        ),
        ["Please input a valid long"]
    );
    assert_eq!(
        console(
            &mut ts,
            ac::handle_modify_server_long_property,
            &["max_chars_per_account", "7"]
        ),
        ["Long property successfully updated!"]
    );
    assert!(console(
        &mut ts,
        ac::handle_fetch_server_long_property,
        &["max_chars_per_account"]
    )[0]
    .ends_with(": 7"));
    assert_eq!(
        console(
            &mut ts,
            ac::handle_modify_property_description,
            &["NUMBER", "x", "y"]
        ),
        ["Please pick from STRING, BOOL, DOUBLE, or LONG"]
    );
}

/// Console exit shuts the server down now.
#[test]
fn console_exit_shuts_the_server_down_now() {
    let mut ts = TestServer::new();
    server_manager::set_shutdown_interval(&mut ts.world, 300);
    let _ = TestServer::take_not_ported();
    let _ = console(
        &mut ts,
        empyrean_command::handlers::console_commands::exit,
        &[],
    );
    assert!(TestServer::take_not_ported().is_empty(), "no pointer hit");
    assert_eq!(ts.world.server_manager.shutdown_interval, 0);
    assert!(ts.world.server_manager.shutdown_initiated);
}

#[test]
fn an_event_that_cannot_start_says_so_on_the_console() {
    // V360/V362 (a fix): ACE wrote the failure to the session only, and threw from the console
    let mut ts = TestServer::new();
    assert_eq!(
        console(&mut ts, ac::handle_event, &["start", "nosuchevent"]),
        ["Unable to start event named nosuchevent ."]
    );
}

#[test]
fn a_dat_export_with_the_wrong_parameter_count_prints_its_usage_and_stops() {
    // V363 (a fix): ACE printed the usage and went on to export into the first parameter
    use empyrean_command::handlers::console_commands as cc;
    let mut ts = TestServer::new();
    for (handler, name) in [
        (cc::export_cell_dat_contents as CommandHandler, "cell"),
        (cc::export_portal_dat_contents, "portal"),
        (cc::export_language_dat_contents, "language"),
    ] {
        let usage = format!("{name}-export <export-directory-without-spaces>");
        assert_eq!(
            console(&mut ts, handler, &["one", "two"]),
            std::slice::from_ref(&usage)
        );
        assert_eq!(console(&mut ts, handler, &[]), [usage]);
    }
}

/// `@teleloc` reads its rotation as `qw qx qy qz`, the order `@loc` prints it in, so a line `@loc`
/// printed puts the body back facing the same way. A turn about the vertical axis by +θ faces
/// the body θ counterclockwise from north: `0.707107 0 0 -0.707107` faces east.
#[test]
fn teleloc_reads_its_rotation_in_the_order_loc_prints_it() {
    use empyrean_world::world_objects::creature_navigation::a_frame_get_heading;
    let teleloc = |line: &str| {
        let parameters: Vec<String> = line.split(' ').map(str::to_owned).collect();
        ac::teleloc_position(&parameters)
            .expect("parses")
            .expect("a position")
    };

    let p = teleloc("0x7F0401AD [12.5 -28.25 0.5] 0.5 0.1 0.2 0.3");
    assert_eq!(
        (p.rotation_w, p.rotation_x, p.rotation_y, p.rotation_z),
        (0.5, 0.1, 0.2, 0.3)
    );

    // the command's own example, which is `@loc`'s output
    let loc = "0x7F0401AD [12.319900 -28.482000 0.005000] -0.338946 0.000000 0.000000 -0.940806";
    assert_eq!(teleloc(loc).to_loc_string(), loc);

    // without a rotation the body faces north
    let p = teleloc("0x7F0401AD 12.5 -28.25 0.5");
    assert_eq!(
        (p.rotation_w, p.rotation_x, p.rotation_y, p.rotation_z),
        (1.0, 0.0, 0.0, 0.0)
    );

    for (rotation, heading) in [
        ("1 0 0 0", 0.0),
        ("0.707107 0 0 -0.707107", 90.0),
        ("0 0 0 1", 180.0),
        ("0.707107 0 0 0.707107", 270.0),
    ] {
        let p = teleloc(&format!("0x7F0401AD 12.5 -28.25 0.5 {rotation}"));
        let faces = a_frame_get_heading(p.rotation());
        assert!(
            (faces - heading).abs() < 0.01,
            "{rotation} faces {faces}, not {heading}"
        );
    }
}

/// The admin's session in the god-mode tests.
const GOD_SESSION: empyrean_net::SessionId = empyrean_net::SessionId {
    client_id: 1,
    generation: 1,
};

/// A world of `era` holding one player in the game on [`GOD_SESSION`]: level 12 with 7 skill credits
/// and its experience, the six attributes and three vitals, and `skills` as (skill, advancement
/// class, ranks, experience, initial level).
fn god_world(
    era: empyrean_common::era::EraId,
    skills: &[(u32, u32, u16, u32, u32)],
) -> (empyrean_world::World, empyrean_entity::ObjectGuid) {
    use empyrean_common::dotnet::DotNetDict;
    use empyrean_common::era::EraExt;
    use empyrean_entity::enums::{
        PropertyAttribute, PropertyAttribute2nd, PropertyInt, PropertyInt64, PropertyString, Skill,
        SkillAdvancementClass,
    };
    use empyrean_entity::models::{PropertiesAttribute, PropertiesAttribute2nd, PropertiesSkill};
    use empyrean_world::world_objects::world_object::CtorEnv;

    let now = empyrean_common::clock::ClockSnapshot::take(
        &empyrean_common::clock::VirtualClock::default(),
        0.0,
    );
    let dats = empyrean_testkit::dats::with_stat_tables(empyrean_dat::FakeDats::new())
        .build()
        .expect("fake dats");
    let mut w = empyrean_world::World::new(now, dats);
    w.era = era.rules();

    let mut biota = empyrean_entity::Biota {
        id: 0x5000_0001,
        weenie_class_id: 1,
        weenie_type: WeenieType::Creature,
        ..Default::default()
    };
    biota.set_property(PropertyString::Name, "Aldric".to_owned());
    biota.set_property(
        empyrean_entity::enums::PropertyDataId::CombatTable,
        0x3000_0000,
    );
    biota.set_property(PropertyInt::Level, 12);
    biota.set_property(PropertyInt::AvailableSkillCredits, 7);
    biota.set_property(PropertyInt64::TotalExperience, 98_765);
    biota.set_property(PropertyInt64::AvailableExperience, 4_321);
    let mut attributes = DotNetDict::new();
    for a in 1..=6u16 {
        attributes.insert(
            PropertyAttribute(a),
            PropertiesAttribute {
                init_level: 40 + u32::from(a),
                level_from_cp: u32::from(a),
                cp_spent: 100 * u32::from(a),
            },
        );
    }
    biota.properties_attribute = Some(attributes);
    let mut vitals = DotNetDict::new();
    for v in [1u16, 3, 5] {
        vitals.insert(
            PropertyAttribute2nd(v),
            PropertiesAttribute2nd {
                init_level: 0,
                level_from_cp: u32::from(v),
                cp_spent: 10 * u32::from(v),
                current_level: 30,
            },
        );
    }
    biota.properties_attribute_2nd = Some(vitals);
    let mut held = DotNetDict::new();
    for &(skill, sac, ranks, experience, init) in skills {
        held.insert(
            Skill(i32::try_from(skill).expect("a skill")),
            PropertiesSkill {
                level_from_pp: ranks,
                sac: SkillAdvancementClass(sac),
                pp: experience,
                init_level: init,
                ..PropertiesSkill::default()
            },
        );
    }
    biota.properties_skill = Some(held);

    let character = empyrean_store::models::shard::Character {
        id: 0x5000_0001,
        account_id: 1,
        name: "Aldric".to_owned(),
        ..Default::default()
    };
    let p = CtorEnv::with_world(&w, |env| {
        empyrean_world::world_objects::player::player_from_biota_with_character(
            env,
            empyrean_world::dispatch::Class::Player,
            biota,
            Vec::new(),
            Vec::new(),
            character,
            Some(GOD_SESSION),
        )
    });
    let guid = p.guid;
    w.objects.insert(p).expect("a fresh guid");
    let mut session = empyrean_world::sessions::SessionData::default();
    session.set_player(Some(guid));
    session.set_account(
        1,
        "acct".to_owned(),
        empyrean_entity::enums::AccessLevel::Admin,
    );
    w.sessions.insert(GOD_SESSION, session);
    (w, guid)
}

/// Runs the database's answers, as the world's tick does.
fn answer_saves(w: &mut empyrean_world::World) {
    for callback in w.shard.take_completed() {
        callback(w);
    }
}

/// The character's skill records, credits, level and experience, attributes and vitals.
fn god_record(w: &empyrean_world::World, guid: empyrean_entity::ObjectGuid) -> String {
    use empyrean_entity::enums::{PropertyInt, PropertyInt64};
    let o = w.objects.get(guid).expect("the player");
    let b = &o.biota;
    format!(
        "credits {:?} level {:?} total {:?} unassigned {:?}\nskills {:?}\nattributes {:?}\nvitals {:?}",
        o.get_property(PropertyInt::AvailableSkillCredits),
        o.get_property(PropertyInt::Level),
        o.get_property(PropertyInt64::TotalExperience),
        o.get_property(PropertyInt64::AvailableExperience),
        b.properties_skill
            .as_ref()
            .expect("skills")
            .iter()
            .map(|(k, s)| (k.0, s.sac.0, s.level_from_pp, s.pp, s.init_level))
            .collect::<Vec<_>>(),
        b.properties_attribute
            .as_ref()
            .expect("attributes")
            .iter()
            .map(|(k, a)| (k.0, a.init_level, a.level_from_cp, a.cp_spent))
            .collect::<Vec<_>>(),
        b.properties_attribute_2nd
            .as_ref()
            .expect("vitals")
            .iter()
            .map(|(k, v)| (k.0, v.init_level, v.level_from_cp, v.cp_spent))
            .collect::<Vec<_>>(),
    )
}

/// Divergence: V522
/// A February 2005 character goes into god mode and comes back with every skill as it was, the
/// weapon skills the end of retail retired (Sword among them) included, and its credits, level
/// and experience.
#[test]
fn a_february_2005_character_returns_from_god_mode_with_every_skill_and_its_credits() {
    use empyrean_entity::enums::{PropertyInt, Skill, SkillAdvancementClass};
    let era = empyrean_common::era::EraId::Infiltration;
    let era_skills = empyrean_common::era::EraExt::rules(era)
        .creation_skills
        .expect("the era's skills");
    // every skill of the era, Sword specialized and Healing trained, and Two Handed Combat, which
    // a character there holds untrained
    let skills: Vec<(u32, u32, u16, u32, u32)> = era_skills
        .iter()
        .copied()
        .chain([41])
        .map(|s| match s {
            11 => (s, 3, 50, 123_456, 10),
            21 => (s, 2, 12, 3_456, 0),
            _ => (s, 1, 0, 0, 0),
        })
        .collect();
    let (mut w, guid) = god_world(era, &skills);
    let before = god_record(&w, guid);

    ac::handle_god(&mut w, Some(GOD_SESSION), &[]);
    answer_saves(&mut w);
    let o = w.objects.get(guid).expect("the player");
    assert!(
        o.god_state().is_some_and(|g| g.starts_with("1=")),
        "in god mode"
    );
    let sword = o
        .biota
        .properties_skill
        .as_ref()
        .expect("skills")
        .get(&Skill::Sword)
        .expect("Sword");
    assert_eq!(
        (sword.sac, sword.level_from_pp),
        (SkillAdvancementClass::Specialized, 226),
        "Sword is raised"
    );
    assert_eq!(o.get_property(PropertyInt::AvailableSkillCredits), Some(0));

    ac::handle_ungod(&mut w, Some(GOD_SESSION), &[]);
    answer_saves(&mut w);
    let o = w.objects.get(guid).expect("the player");
    assert_eq!(o.god_state(), None, "out of god mode");
    assert_eq!(god_record(&w, guid), before);
}

/// Divergence: V522
/// In an era of its own skill set the saved god state is checked by its shape: the fixed keys,
/// the six attributes and the three vitals where they belong, and five entries a skill. At the
/// end of retail it must have ACE's 240 entries.
#[test]
fn a_god_state_missing_a_vital_or_of_another_length_is_refused() {
    // the flag, the date, credits and level, experience, then attributes and vitals
    let mut head: Vec<String> = [
        "1", "date", "24", "7", "25", "12", "1", "98765", "2", "4321",
    ]
    .map(str::to_owned)
    .to_vec();
    for a in 1..=6 {
        head.extend([a.to_string(), "41".into(), "1".into(), "100".into()]);
    }
    let vitals = |keys: &[u32]| -> Vec<String> {
        keys.iter()
            .flat_map(|k| {
                [
                    k.to_string(),
                    "0".into(),
                    "1".into(),
                    "10".into(),
                    "30".into(),
                ]
            })
            .collect()
    };
    let skill = |k: u32| {
        [
            k.to_string(),
            "0".into(),
            "1".into(),
            "0".into(),
            "0".into(),
        ]
    };
    let state = |vital_keys: &[u32], skills: &[u32]| -> String {
        let mut e = head.clone();
        e.extend(vitals(vital_keys));
        e.extend(skills.iter().flat_map(|&k| skill(k)));
        e.push(String::new());
        e.join("=")
    };
    let ok = |s: &str, every: bool| {
        ac::god_state_is_well_formed(&s.split('=').collect::<Vec<_>>(), every)
    };

    let all: Vec<u32> = (1..=38).collect();
    assert!(ok(&state(&[1, 3, 5], &all), false), "ACE's 240");
    assert!(!ok(&state(&[1, 3, 5], &all[..36]), false), "ACE wants 240");
    assert!(ok(&state(&[1, 3, 5], &all[..36]), true), "36 skills");
    assert!(
        ok(&state(&[5, 1, 3], &[]), true),
        "no skills, vitals in any order"
    );
    // a vital missing makes a string five entries short, which a skill's count alone would pass
    assert!(!ok(&state(&[1, 3], &[6, 7, 8]), true), "a vital missing");
    assert!(!ok(&state(&[1, 3, 3], &[6]), true), "a vital twice");
    let mut cut = state(&[1, 3, 5], &[6, 7]);
    cut.truncate(cut.len() - 1);
    cut.push('0');
    assert!(!ok(&cut, true), "no trailing entry");
}

/// Divergence: V-modifyskill-without-the-skill
///
/// `@modifyskill` on a player who doesn't have the skill answers with a line, and
/// the skill is not added.
#[test]
fn modifyskill_on_a_player_without_the_skill_says_so() {
    use empyrean_entity::enums::Skill;
    use empyrean_world::network::game_messages::game_message::{start_capture, take_sent};
    let _table = super::command_manager::initialized_table();
    let mut ts = TestServer::new();
    let me = super::playtest_character::in_world(&mut ts, "Unskilled");
    let session = ts.world.sessions.iter().next().expect("a session").0;
    ts.world
        .objects
        .get_mut(me)
        .expect("in the world")
        .set_requested_appraisal_target(Some(me.full()));
    let known = |ts: &TestServer| {
        ts.world
            .objects
            .get(me)
            .expect("in the world")
            .skills()
            .contains_key(&Skill::FinesseWeapons)
    };
    let answer = |ts: &mut TestServer| {
        start_capture();
        let parameters = ["FinesseWeapons".to_owned(), "400".to_owned()];
        ac::handle_modify_skill(&mut ts.world, Some(session), &parameters);
        take_sent()
            .into_iter()
            .map(|(_, _, body)| String::from_utf8_lossy(&body).into_owned())
            .collect::<Vec<_>>()
    };
    assert!(!known(&ts), "a new character without the skill");
    let said = answer(&mut ts);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains("Unskilled doesn't have the Finesse Weapons skill."),
        "{said:?}"
    );
    assert!(!known(&ts), "nothing is added");
}
