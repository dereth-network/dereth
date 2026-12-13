//! The character's contracts for plugins (`quests`): the spec's `quests` and `quests-flags`
//! conformance cases, each run in a scripted world whose contract table the case gives, and the
//! Quest Tracker sample over them, in a scripted world on a game clock the test sets.

use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::conformance::assert_case;
use dereth_testkit::plugins::{read_package, PluginRun, ScriptedContract, ScriptedTracker};

use super::inventory::SharedStorage;
use super::samples;

dereth_testkit::scenarios! {
    scenario_a_plugin_abandons_a_contract_only_from_a_gesture_and_hears_it_go => a_plugin_abandons_a_contract_only_from_a_gesture_and_hears_it_go ["plugins.quests.a-plugin-abandons-a-contract-only-from-a-gesture-and-hears-it-go"],
    scenario_a_plugin_hears_each_frames_changes_to_the_contracts_as_one_event => a_plugin_hears_each_frames_changes_to_the_contracts_as_one_event ["plugins.quests.a-plugin-hears-each-frames-changes-to-the-contracts-as-one-event"],
    scenario_a_plugin_reads_the_characters_contracts_with_the_games_text_for_them => a_plugin_reads_the_characters_contracts_with_the_games_text_for_them ["plugins.quests.a-plugin-reads-the-characters-contracts-with-the-games-text-for-them"],
    scenario_a_contracts_timers_count_down_on_the_games_clock_from_the_servers_word => a_contracts_timers_count_down_on_the_games_clock_from_the_servers_word ["plugins.quests.a-contracts-timers-count-down-on-the-games-clock-from-the-servers-word"],
    scenario_a_plugin_reads_the_servers_quest_flags_asked_for_once_and_kept_out_of_the_chat => a_plugin_reads_the_servers_quest_flags_asked_for_once_and_kept_out_of_the_chat ["plugins.quest-flags.a-plugin-reads-the-servers-quest-flags-asked-for-once-and-kept-out-of-the-chat"],
    scenario_a_server_that_does_not_share_its_quest_flags_answers_as_a_state => a_server_that_does_not_share_its_quest_flags_answers_as_a_state ["plugins.quest-flags.a-server-that-does-not-share-its-quest-flags-answers-as-a-state"],
    scenario_a_server_that_answers_nothing_is_taken_as_not_sharing_its_quest_flags => a_server_that_answers_nothing_is_taken_as_not_sharing_its_quest_flags ["plugins.quest-flags.a-server-that-answers-nothing-is-taken-as-not-sharing-its-quest-flags"],
    scenario_an_answer_naming_no_command_is_no_end_of_the_quest_flags => an_answer_naming_no_command_is_no_end_of_the_quest_flags ["plugins.quest-flags.an-answer-naming-no-command-is-no-end-of-the-quest-flags"],
    scenario_the_quest_flag_expressions_read_the_hosts_flags_as_they_read_the_chat => the_quest_flag_expressions_read_the_hosts_flags_as_they_read_the_chat ["plugins.quest-flags.the-quest-flag-expressions-read-the-hosts-flags-as-they-read-the-chat"],
    scenario_the_quest_trackers_server_tab_lists_the_servers_quests_ready_first_and_its_flags_apart => the_quest_trackers_server_tab_lists_the_servers_quests_ready_first_and_its_flags_apart ["plugins.samples.the-quest-trackers-server-tab-lists-the-servers-quests-ready-first-and-its-flags-apart"],
    scenario_the_quest_tracker_lists_the_ready_contracts_first_and_counts_down_the_rest => the_quest_tracker_lists_the_ready_contracts_first_and_counts_down_the_rest ["plugins.samples.the-quest-tracker-lists-the-ready-contracts-first-and-counts-down-the-rest"],
    scenario_the_quest_tracker_abandons_a_contract_only_on_a_second_press => the_quest_tracker_abandons_a_contract_only_on_a_second_press ["plugins.samples.the-quest-tracker-abandons-a-contract-only-on-a-second-press"],
    scenario_the_quest_tracker_shows_the_other_characters_timers_as_last_seen => the_quest_tracker_shows_the_other_characters_timers_as_last_seen ["plugins.samples.the-quest-tracker-shows-the-other-characters-timers-as-last-seen"],
}

const TRACKER: &str = "network.dereth.questtracker";

/// The game's clock at the start: Unix seconds.
const NOW: i64 = 1_764_300_000;

/// No timer running.
const NONE: Option<f64> = None;

fn no_errors(run: &PluginRun) {
    let console = run.console(TRACKER);
    assert!(
        !console.iter().any(|l| l.starts_with("error")),
        "{console:#?}"
    );
    assert_eq!(run.status(TRACKER), "running", "{console:#?}");
}

fn contract(id: u32, name: &str, repeats: bool) -> ScriptedContract {
    ScriptedContract {
        id,
        name: name.into(),
        description: format!("{name}, the long way."),
        start: "Ilsa".into(),
        repeats,
        ..ScriptedContract::default()
    }
}

fn held(id: u32, stage: u32, repeats_in: Option<f64>) -> ScriptedTracker {
    ScriptedTracker {
        id,
        stage,
        repeats_in,
        ..ScriptedTracker::default()
    }
}

/// The game's contract table: a repeatable hunt, a contract done once, a daily patrol and a kill
/// task with steps.
fn table() -> Vec<ScriptedContract> {
    vec![
        contract(7, "Rat Hunt", true),
        contract(8, "Bone Collector", false),
        contract(10, "Daily Patrol", true),
        ScriptedContract {
            progress: "Kills: %d".into(),
            ..contract(11, "Mite Task", true)
        },
    ]
}

/// A Quest Tracker run of `character`, its stores in `storage`, the server sending `held` after
/// the character enters the world, on the game's clock at [`NOW`]; its window open.
fn tracker(storage: &SharedStorage, character: &str, held: &[ScriptedTracker]) -> PluginRun {
    let mut run = PluginRun::new()
        .with_contracts(table())
        .with_storage(Box::new(storage.clone()));
    run.load(read_package(&samples().join("quest-tracker")));
    run.set_unix_time(NOW);
    run.scripted_world(character, Vec::new());
    run.send_contract_table(held);
    run.advance(0.5);
    run.type_line("/quests");
    run.advance(0.5);
    run
}

/// List `id`'s rows in the window's dump.
fn rows(run: &PluginRun, id: &str) -> String {
    let dump = run.ui_dump();
    dump.lines()
        .find(|l| l.trim_start().starts_with(&format!("list #{id} ")))
        .and_then(|l| l.split_once("rows=").map(|(_, r)| r.to_owned()))
        .unwrap_or_else(|| panic!("no list {id} in\n{dump}"))
}

/// Label `id`'s text in the window's dump.
fn label(run: &PluginRun, id: &str) -> String {
    let dump = run.ui_dump();
    dump.lines()
        .find(|l| l.trim_start().starts_with(&format!("label #{id} ")))
        .unwrap_or_else(|| panic!("no label {id} in\n{dump}"))
        .trim()
        .to_owned()
}

/// Five contracts: one not taken (with no record in the game's data), two waiting to be done
/// again, one under way at a step and one done for good. The window lists the one ready first,
/// then the two waiting, the nearer first, with their countdowns, then the one under way at its
/// step, then the one done; a waiting one comes ready when its time is up on the game's clock; the
/// filter keeps the names that hold its words, and the order by name is the names'. The Character
/// tab names the character's society and rank and its enlightenment.
fn the_quest_tracker_lists_the_ready_contracts_first_and_counts_down_the_rest() {
    let storage = SharedStorage::default();
    let mut run = tracker(
        &storage,
        "Tester",
        &[
            held(7, 3, Some(5000.0)),
            held(8, 3, NONE),
            held(10, 3, Some(300.0)),
            held(11, 6, NONE),
            held(12, 1, NONE),
        ],
    );
    no_errors(&run);
    assert_eq!(
        rows(&run, "contracts"),
        r##"[["Contract 12",{"color":"#80E080","text":"Ready"}],["Daily Patrol","5m 00s"],["Rat Hunt","1h 23m"],["Mite Task","step 2"],["Bone Collector","done"]] selected=null"##
    );
    run.advance(300.0);
    assert_eq!(
        rows(&run, "contracts"),
        r##"[["Contract 12",{"color":"#80E080","text":"Ready"}],["Daily Patrol",{"color":"#80E080","text":"Ready"}],["Rat Hunt","1h 18m"],["Mite Task","step 2"],["Bone Collector","done"]] selected=null"##
    );
    run.set(TRACKER, "main.filter", "RAT".into());
    run.advance(0.5);
    assert_eq!(
        rows(&run, "contracts"),
        r#"[["Rat Hunt","1h 18m"]] selected=null"#
    );
    run.set(TRACKER, "main.filter", "".into());
    run.set(TRACKER, "main.sort", "Name".into());
    run.advance(0.5);
    assert_eq!(
        rows(&run, "contracts"),
        r##"[["Bone Collector","done"],["Contract 12",{"color":"#80E080","text":"Ready"}],["Daily Patrol",{"color":"#80E080","text":"Ready"}],["Mite Task","step 2"],["Rat Hunt","1h 18m"]] selected=null"##
    );
    // The server sends the kill task again a step on.
    run.send_contract(held(11, 7, NONE));
    run.advance(0.5);
    // The Character tab: the society the character belongs to and its rank there, and its
    // enlightenment, from its own properties.
    run.set_player_int(281, 2);
    run.set_player_int(288, 12);
    run.set_player_int(390, 3);
    run.advance(1.1);
    assert_eq!(
        label(&run, "society"),
        r#"label #society text="Eldrytch Web, rank 12""#
    );
    assert_eq!(
        label(&run, "enlightenment"),
        r#"label #enlightenment text="Enlightenment: 3""#
    );
    assert_eq!(
        rows(&run, "contracts"),
        r##"[["Bone Collector","done"],["Contract 12",{"color":"#80E080","text":"Ready"}],["Daily Patrol",{"color":"#80E080","text":"Ready"}],["Mite Task","step 3"],["Rat Hunt","1h 18m"]] selected=null"##
    );
    no_errors(&run);
    note_asserted(
        "plugins.samples.the-quest-tracker-lists-the-ready-contracts-first-and-counts-down-the-rest",
    );
}

/// Abandon is pressed twice: the first press only asks again, and sends nothing; the second sends
/// the abandon, and the contract leaves the list once the server takes it away.
fn the_quest_tracker_abandons_a_contract_only_on_a_second_press() {
    let storage = SharedStorage::default();
    let mut run = tracker(&storage, "Tester", &[held(7, 2, NONE), held(8, 2, NONE)]);
    run.choose(TRACKER, "main.contracts", vec![1]);
    run.advance(0.2);
    assert_eq!(
        label(&run, "description"),
        r#"label #description text="Bone Collector, the long way.""#
    );
    run.click(TRACKER, "main.abandon");
    run.advance(0.5);
    assert_eq!(run.sent(), Vec::<String>::new());
    assert!(
        run.ui_dump().contains("Press again to abandon"),
        "{}",
        run.ui_dump()
    );
    run.click(TRACKER, "main.abandon");
    run.advance(0.5);
    assert_eq!(run.sent(), ["abandon_contract 8"]);
    assert_eq!(
        rows(&run, "contracts"),
        r#"[["Rat Hunt","under way"]] selected=null"#
    );
    no_errors(&run);
    note_asserted("plugins.samples.the-quest-tracker-abandons-a-contract-only-on-a-second-press");
}

/// One character's contracts are kept for the world as last seen, and another character's window
/// lists those that are ready or waiting, the ready ones first, with countdowns on the game's
/// clock; the character's own are not among them.
fn the_quest_tracker_shows_the_other_characters_timers_as_last_seen() {
    let storage = SharedStorage::default();
    let mut alt = tracker(
        &storage,
        "Alt",
        &[
            held(7, 3, Some(5000.0)),
            held(10, 3, NONE),
            held(8, 3, NONE),
        ],
    );
    no_errors(&alt);
    alt.unload(TRACKER);
    let mut run = tracker(&storage, "Tester", &[held(11, 2, NONE)]);
    assert_eq!(
        rows(&run, "others"),
        r##"[["Alt","Daily Patrol",{"color":"#80E080","text":"Ready"}],["Alt","Rat Hunt","1h 23m"]]"##
    );
    run.advance(60.0);
    assert_eq!(
        rows(&run, "others"),
        r##"[["Alt","Daily Patrol",{"color":"#80E080","text":"Ready"}],["Alt","Rat Hunt","1h 22m"]]"##
    );
    no_errors(&run);
    note_asserted(
        "plugins.samples.the-quest-tracker-shows-the-other-characters-timers-as-last-seen",
    );
}

/// The Server tab: on Refresh, the server's list, the timed quests ready first, then by when each
/// is ready, then those done for good, solves out of the most there may be, the one-time flags
/// apart; the answer kept out of the chat. A server that does not share its list is said so in
/// one line.
fn the_quest_trackers_server_tab_lists_the_servers_quests_ready_first_and_its_flags_apart() {
    use dereth_testkit::plugins::UnknownCommands;
    let lines = [
        format!(
            "killtaskmites - 2 solves ({})\"Kill 10 mites\" -1 3600",
            NOW - 7200
        ),
        format!(
            "pathwardentoken - 1 solves ({})\"Pathwarden\" 1 0",
            NOW - 86_400
        ),
        format!("bluesquire - 10 solves ({})\"\" 10 600", NOW - 60),
        format!("rarenet - 3 solves ({})\"Rare net\" -1 72000", NOW - 64_800),
        format!("drudgeslayer - 1 solves ({})\"\" -1 1200", NOW - 900),
    ];
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let server = |lines: &[&str], unknown| {
        let mut run = PluginRun::new()
            .with_contracts(table())
            .with_quest_list(lines, 0.0, unknown);
        run.load(read_package(&samples().join("quest-tracker")));
        run.set_unix_time(NOW);
        run.scripted_world("Tester", Vec::new());
        run.advance(0.5);
        run.type_line("/quests");
        run.advance(0.5);
        run
    };
    let mut run = server(&lines, UnknownCommands::Named);
    assert_eq!(
        label(&run, "server_status"),
        r#"label #server_status grow=1 text="Press Refresh to ask the server.""#
    );
    run.click(TRACKER, "main.refresh");
    run.advance(1.0);
    no_errors(&run);
    assert_eq!(
        run.hidden().len(),
        6,
        "the list and its end kept out of the chat"
    );
    assert_eq!(
        rows(&run, "server_timers"),
        r##"[["killtaskmites","2",{"color":"#80E080","text":"Ready"}],["drudgeslayer","1","4m 59s"],["rarenet","3","1h 59m"],["bluesquire","10 / 10","done"]]"##
    );
    // The flag with the day it was solved, in the player's own time zone.
    let flags = rows(&run, "server_flags");
    assert!(
        flags.starts_with(r#"[["pathwardentoken","2025-11-2"#) && flags.matches('[').count() == 2,
        "{flags}"
    );
    assert_eq!(
        label(&run, "server_status"),
        r#"label #server_status grow=1 text="4 timed, 1 flags.""#
    );
    let mut run = server(
        &["The command \"myquests\" is not currently enabled on this server."],
        UnknownCommands::Named,
    );
    run.click(TRACKER, "main.refresh");
    run.advance(1.0);
    assert_eq!(
        label(&run, "server_status"),
        r#"label #server_status grow=1 text="This server does not share its quest list.""#
    );
    no_errors(&run);
    note_asserted(
        "plugins.samples.the-quest-trackers-server-tab-lists-the-servers-quests-ready-first-and-its-flags-apart",
    );
}

fn quests(case: &str, id: &'static str) {
    assert_case("quests", case);
    note_asserted(id);
}

fn a_plugin_reads_the_characters_contracts_with_the_games_text_for_them() {
    quests(
        "list",
        "plugins.quests.a-plugin-reads-the-characters-contracts-with-the-games-text-for-them",
    );
}

fn a_contracts_timers_count_down_on_the_games_clock_from_the_servers_word() {
    quests(
        "timers",
        "plugins.quests.a-contracts-timers-count-down-on-the-games-clock-from-the-servers-word",
    );
}

fn a_plugin_hears_each_frames_changes_to_the_contracts_as_one_event() {
    quests(
        "changes",
        "plugins.quests.a-plugin-hears-each-frames-changes-to-the-contracts-as-one-event",
    );
}

fn a_plugin_abandons_a_contract_only_from_a_gesture_and_hears_it_go() {
    assert_case("quests", "abandon");
    // On a world whose game has no contracts, an abandon fails at once as unavailable, and
    // nothing is sent.
    let main = r#"
commands.add("abandon", "", function()
	task.spawn(function()
		print("abandon", pawait(quests.abandon(7)))
	end)
end)
"#;
    let mut run = PluginRun::new()
        .with_era(dereth_primitives::EraId::Infiltration)
        .with_contracts(vec![contract(7, "Rat Hunt", true)]);
    run.load(dereth_plugin_host::Package {
        origin: "era".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.era\"\nname = \"Era\"\nversion = \"1.0.0\"\napi = \"0.10\"\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into(),
    });
    run.scripted_world("Tester", Vec::new());
    run.send_contract_table(&[held(7, 2, NONE)]);
    run.advance(0.5);
    run.type_line("/abandon");
    run.advance(0.5);
    assert_eq!(
        run.console("test.era"),
        ["abandon\tfalse\tunavailable (this world has no contracts)"]
    );
    assert_eq!(run.sent(), Vec::<String>::new());
    note_asserted(
        "plugins.quests.a-plugin-abandons-a-contract-only-from-a-gesture-and-hears-it-go",
    );
}

fn a_plugin_reads_the_servers_quest_flags_asked_for_once_and_kept_out_of_the_chat() {
    assert_case("quests-flags", "shared");
    note_asserted(
        "plugins.quest-flags.a-plugin-reads-the-servers-quest-flags-asked-for-once-and-kept-out-of-the-chat",
    );
}

fn a_server_that_does_not_share_its_quest_flags_answers_as_a_state() {
    assert_case("quests-flags", "not-shared");
    note_asserted(
        "plugins.quest-flags.a-server-that-does-not-share-its-quest-flags-answers-as-a-state",
    );
}

fn a_server_that_answers_nothing_is_taken_as_not_sharing_its_quest_flags() {
    assert_case("quests-flags", "no-answer");
    note_asserted(
        "plugins.quest-flags.a-server-that-answers-nothing-is-taken-as-not-sharing-its-quest-flags",
    );
}

fn an_answer_naming_no_command_is_no_end_of_the_quest_flags() {
    assert_case("quests-flags", "unnamed-end");
    note_asserted("plugins.quest-flags.an-answer-naming-no-command-is-no-end-of-the-quest-flags");
}

/// The quest-flag expressions over the host's flags (the `quests-flags/expressions` case), and the
/// same expressions on a host without `quests.flags`, reading the list from the chat as they
/// always have: the same answers once the first list is in. Where they differ shows the host's
/// flags are the ones read: asked again, the chat's reading stops refreshing at the list's first
/// line and keeps a flag the server no longer lists, where the host's waits for the list's end and
/// forgets it.
fn the_quest_flag_expressions_read_the_hosts_flags_as_they_read_the_chat() {
    let kept = assert_case("quests-flags", "expressions").console;
    let dir = dereth_testkit::conformance::case("quests-flags", "expressions").dir;
    let main = std::fs::read(dir.join("main.lua")).expect("the case's plugin");
    let mut run = PluginRun::with_config(|c| {
        c.capabilities
            .retain(|x| *x != dereth_plugin_api::HostCapability::QuestsFlags);
    })
    .with_quest_list(
        &[
            "pathwardentoken - 1 solves (1764200000)\"Pathwarden Token\" 1 0",
            "killtaskmites - 7 solves (4000000000)\"Kill mites\" 10 3600",
            "bare - 3 solves (500)",
        ],
        1.0,
        dereth_testkit::plugins::UnknownCommands::Named,
    );
    run.load(dereth_plugin_host::Package {
        origin: "chat".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.chat\"\nname = \"Chat\"\nversion = \"1.0.0\"\napi = \"0.10\"\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), main),
        ]
        .into(),
    });
    // The case's steps, on the case's clock.
    run.scripted_world("Tester", Vec::new());
    run.advance(1.0);
    run.type_line("/before");
    run.advance(3.0);
    run.type_line("/after");
    run.advance(0.5);
    run.answer_quest_list(&[
        "pathwardentoken - 1 solves (1764200000)\"Pathwarden Token\" 1 0".to_owned(),
        "killtaskmites - 7 solves (4000000000)\"Kill mites\" 10 3600".to_owned(),
    ]);
    run.advance(0.5);
    run.type_line("/again");
    run.advance(0.6);
    run.type_line("/during");
    run.advance(1.4);
    run.type_line("/later");
    run.advance(1.0);
    let read = run.console("test.chat");
    assert_eq!(read.len(), 5, "{read:#?}");
    assert_eq!(read[0], kept[0]);
    assert_eq!(
        read[2], kept[2],
        "the same answers once the first list is in"
    );
    assert_eq!(
        read[3], "during\tFalse True True False True 1 0 1 7 10 0 0",
        "the chat's reading stops refreshing at the list's first line"
    );
    assert_eq!(
        read[4], "later\tFalse True True False True 1 0 1 7 10 0 0",
        "and keeps the flag the server no longer lists"
    );
    note_asserted(
        "plugins.quest-flags.the-quest-flag-expressions-read-the-hosts-flags-as-they-read-the-chat",
    );
}
