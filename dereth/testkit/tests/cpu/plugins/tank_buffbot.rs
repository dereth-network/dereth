//! The Tank sample's errands of its own: buffs asked of a buffbot (another player's character that
//! buffs whoever tells it a word) when they run low, and the corpse a death leaves gone back to
//! and taken again, each run from `dereth/plugins/tank` in a scripted world on the run's own clock.

use dereth_rules::weenie::{bitfield, item_type};
use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::plugins::{
    ui_event, PluginRun, ScriptedObject, SCRIPTED_PLAYER, START_EW, START_NS,
};

use super::tank::{logged, monster, tank, TANK};

dereth_testkit::scenarios! {
    scenario_the_tank_asks_its_buffbot_for_buffs_when_they_run_low_and_waits_for_them => the_tank_asks_its_buffbot_for_buffs_when_they_run_low_and_waits_for_them ["plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them"],
    scenario_the_tank_gives_up_on_a_buffbot_that_is_absent_or_silent_and_carries_on => the_tank_gives_up_on_a_buffbot_that_is_absent_or_silent_and_carries_on ["plugins.samples.the-tank-gives-up-on-a-buffbot-that-is-absent-or-silent-and-carries-on"],
    scenario_the_tank_renews_its_buffbots_buffs_on_a_vendor_trip_when_they_would_run_low_before_the_next => the_tank_renews_its_buffbots_buffs_on_a_vendor_trip_when_they_would_run_low_before_the_next ["plugins.samples.the-tank-renews-its-buffbots-buffs-on-a-vendor-trip-when-they-would-run-low-before-the-next"],
    scenario_the_tank_goes_back_to_its_corpse_after_a_death_and_takes_everything_again => the_tank_goes_back_to_its_corpse_after_a_death_and_takes_everything_again ["plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again"],
}

const BUD: u32 = 0x5000_0010;
fn asks_for_buffs(run: &PluginRun) -> usize {
    run.sent()
        .iter()
        .filter(|s| *s == "tell Bud: buffs")
        .count()
}

fn wait_for_request(run: &mut PluginRun, number: usize, seconds: u32) {
    for _ in 0..seconds * 2 {
        if asks_for_buffs(run) >= number {
            break;
        }
        run.advance(0.5);
    }
    assert_eq!(asks_for_buffs(run), number, "{:?}", run.console(TANK));
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_missing_bot_cannot_send_a_hunter_back_without_its_known_buffs() {
    for learned in [true, false] {
        let mut run = with_buffbot(24.0);
        if learned {
            buff_lands(&mut run, 1133, 1800.0);
            run.type_line("/tank buffbot learn");
            buff_lands(&mut run, 1133, 70.0);
        } else {
            run.type_line("/tank set BuffbotMinimum 1");
        }
        run.remove(BUD);
        run.type_line("/tank start");
        run.advance(85.0);
        assert!(
            run.player_place().unwrap().1 > START_EW + 18.0 / 240.0,
            "{:?}",
            run.console(TANK)
        );
        assert!(logged(&run, "0/1 ready"), "{:?}", run.console(TANK));
        assert_eq!(asks_for_buffs(&run), 0);
        run.type_line("/tank set WaitForBuffs false");
        until(
            &mut run,
            "buffbot trip: continuing with the current buffs",
            20.0,
        );
        no_errors(&run);
    }
}

/// A visit that cannot finish (the bot gone, its known buffs still missing) is not waited on for
/// ever: past `BuffbotWaitMinutes` the run stops for good and the character logs out.
/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_buffbot_visit_that_cannot_finish_stops_the_run_for_good_after_a_while() {
    let mut run = with_buffbot(24.0);
    let_it_log_out(&mut run);
    buff_lands(&mut run, 1133, 1800.0);
    run.type_line("/tank buffbot learn");
    buff_lands(&mut run, 1133, 70.0);
    run.remove(BUD);
    run.type_line("/tank set BuffbotWaitMinutes 2");
    run.type_line("/tank set BuffbotRetryMinutes 1");
    run.type_line("/tank start");
    until(
        &mut run,
        "stopped for good: the buffbot visit could not finish in 2 min",
        600.0,
    );
    run.advance(1.0);
    logged_out_saying(&run, "unavailable buffbot");
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn another_caster_covering_a_known_missing_category_can_release_the_wait() {
    let mut run = with_buffbot(24.0);
    buff_lands(&mut run, 1133, 1800.0);
    run.type_line("/tank buffbot learn");
    buff_lands(&mut run, 1133, 70.0);
    run.type_line("/tank start");
    wait_for_request(&mut run, 1, 30);
    bud_says(&mut run, "Please ask again later.");
    run.advance(5.0);
    assert!(logged(&run, "0/1 ready"));
    run.receive_buff(0x5000_1234, 1133, 1800.0);
    run.advance(35.0);
    assert!(
        (run.player_place().unwrap().1 - START_EW).abs() * 240.0 < 10.0,
        "{:?}",
        run.console(TANK)
    );
    assert_eq!(asks_for_buffs(&run), 1);
    assert!(logged(&run, "required buffs are active"));
    assert!(!logged(&run, "buffed by Bud"));
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn buffs_received_before_any_request_never_teach_a_missing_bot_new_categories() {
    let mut run = with_buffbot(2.0);
    run.type_line("/tank set Buffbot Missing");
    run.type_line("/tank set BuffbotMinimum 1");
    run.type_line("/tank start");
    run.advance(18.0);
    assert!(logged(&run, "0/1 ready"), "{:?}", run.console(TANK));
    run.receive_buff(0x5000_1234, 1133, 1800.0);
    run.advance(32.0);
    assert!(
        !logged(&run, "buffed by Missing"),
        "{:?}",
        run.console(TANK)
    );
    assert!(!logged(&run, "buffbot trip:"));
    assert_eq!(asks_for_buffs(&run), 0);
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_silent_request_does_not_repeat_when_another_player_already_filled_the_gap() {
    let mut run = with_buffbot(24.0);
    buff_lands(&mut run, 1133, 1800.0);
    run.type_line("/tank buffbot learn");
    buff_lands(&mut run, 1133, 70.0);
    run.type_line("/tank start");
    wait_for_request(&mut run, 1, 30);
    run.receive_buff(0x5000_1234, 1133, 1800.0);
    run.advance(45.0);
    assert_eq!(asks_for_buffs(&run), 1, "{:?}", run.console(TANK));
    assert!(logged(&run, "required buffs are active"));
    assert!(!logged(&run, "buffed by Bud"));
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_resumed_cast_list_defers_an_imminent_repeat_request() {
    let mut run = with_buffbot(2.0);
    run.type_line("/tank set BuffbotMinimum 3");
    run.type_line("/tank set BuffbotQuietSeconds 10");
    run.type_line("/tank start");
    wait_for_request(&mut run, 1, 10);
    buff_lands(&mut run, 1133, 1800.0);
    run.advance(28.0);
    assert_eq!(asks_for_buffs(&run), 1);
    buff_lands(&mut run, 2215, 1800.0);
    run.advance(6.0);
    assert_eq!(asks_for_buffs(&run), 1, "{:?}", run.console(TANK));
    buff_lands(&mut run, 2, 1800.0);
    until(&mut run, "buffed by Bud; 3 buffs landed", 15.0);
    assert_eq!(asks_for_buffs(&run), 1);
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn an_uncounted_done_message_does_not_cut_short_the_first_set() {
    let mut run = with_buffbot(2.0);
    run.type_line("/tank set BuffbotQuietSeconds 12");
    run.type_line("/tank start");
    wait_for_request(&mut run, 1, 10);
    buff_lands(&mut run, 1133, 1800.0);
    bud_says(&mut run, "Done with that school. More to follow.");
    run.advance(7.0);
    assert!(!logged(&run, "buffed by Bud"), "{:?}", run.console(TANK));
    buff_lands(&mut run, 2215, 1800.0);
    until(&mut run, "buffed by Bud; 2 buffs landed", 18.0);
    assert_eq!(asks_for_buffs(&run), 1);
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_partial_rebuff_keeps_the_learned_set_and_waits_near_the_bot_for_the_missing_spell() {
    let mut run = with_buffbot(24.0);
    run.type_line("/tank start");
    wait_for_request(&mut run, 1, 40);
    buff_lands(&mut run, 1133, 1800.0);
    buff_lands(&mut run, 2215, 1800.0);
    bud_says(&mut run, "Done: 2 buffs cast on you.");
    until(&mut run, "buffbot trip: buffed by Bud", 35.0);
    // A later visit renews just one category, even though the bot reports success.
    buff_lands(&mut run, 1133, 70.0);
    buff_lands(&mut run, 2215, 70.0);
    wait_for_request(&mut run, 2, 40);
    buff_lands(&mut run, 2215, 1800.0);
    bud_says(&mut run, "Done: 2 buffs cast on you.");
    run.advance(5.0);
    assert!(logged(&run, "1/2 ready"), "{:?}", run.console(TANK));
    assert!(
        logged(&run, "missing Armor Self I"),
        "{:?}",
        run.console(TANK)
    );
    let near = |run: &PluginRun| (run.player_place().unwrap().1 - START_EW) * 240.0 > 18.0;
    assert!(near(&run));
    wait_for_request(&mut run, 3, 35);
    // The bot may only cast what was missing. A completion tell is unnecessary.
    buff_lands(&mut run, 1133, 1800.0);
    run.advance(34.0);
    assert!(!near(&run), "{:?}", run.console(TANK));
    assert_eq!(asks_for_buffs(&run), 3);
    // The other category is still part of the renewal schedule.
    buff_lands(&mut run, 2215, 70.0);
    wait_for_request(&mut run, 4, 40);
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn an_incomplete_first_visit_waits_for_late_buffs_and_does_not_learn_a_partial_set() {
    use dereth_plugin_host::PluginFiles;
    for how in ["announced", "minimum", "partial"] {
        let (mut run, mut files) = tank(vec![buffbot_at(24.0)]);
        run.select(BUD);
        for cmd in [
            "/tank buffbot set",
            "/tank monitor on",
            "/tank set EnableBuffing false",
            "/tank set BuffbotQuietSeconds 5",
        ] {
            run.type_line(cmd);
        }
        if how == "minimum" {
            run.type_line("/tank set BuffbotMinimum 2");
        }
        run.type_line("/tank start");
        wait_for_request(&mut run, 1, 40);
        if how == "announced" {
            bud_says(&mut run, "Buffing you now: buffs, 2 spells.");
        }
        buff_lands(&mut run, 1133, 1800.0);
        if how == "partial" {
            bud_says(&mut run, "Done: 1 of 2 buffs; not cast: Strength.");
        }
        // A spell from some other nearby caster doesn't count toward this order.
        run.receive_buff(0x5000_1234, 2, 1800.0);
        run.advance(7.0);
        let path = files
            .list(TANK)
            .into_iter()
            .find(|p| p.starts_with("monitor/"))
            .unwrap();
        let sample = |files: &mut dereth_testkit::plugins::SharedFiles| -> serde_json::Value {
            serde_json::from_slice(&files.read(TANK, &path).unwrap()).unwrap()
        };
        let report = sample(&mut files);
        assert_eq!(report["buff_visits"], 0, "{how}: {report}");
        assert_eq!(report["buff_ready"], 1, "{how}: {report}");
        assert_eq!(report["buff_expected"], 2, "{how}: {report}");
        assert!(run.player_place().unwrap().1 > START_EW + 18.0 / 240.0);
        buff_lands(&mut run, 2215, 1800.0);
        until(&mut run, "buffbot trip: buffed by Bud", 32.0);
        run.advance(2.0);
        let report = sample(&mut files);
        assert_eq!(report["buff_visits"], 1, "{how}: {report}");
        assert_eq!(report["bot_buffs"], 2, "{how}: {report}");
        assert_eq!(report["trip_kind"], "buff", "{how}: {report}");
        assert_eq!(report["trip_issue"], false, "{how}: {report}");
        assert!(
            report["last_trip"].as_str().unwrap().contains("2/2 ready"),
            "{how}: {report}"
        );
        assert_eq!(report["buff_ready"], 2, "{how}: {report}");
        assert_eq!(asks_for_buffs(&run), 1, "{how}: {:?}", run.console(TANK));
        no_errors(&run);
    }
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_failed_rebuff_waits_at_the_bot_without_spamming_and_recovers_when_the_last_buff_arrives() {
    let mut run = with_buffbot(24.0);
    run.type_line("/tank set BuffbotRetryMinutes 2");
    run.type_line("/tank start");
    wait_for_request(&mut run, 1, 40);
    buff_lands(&mut run, 1133, 1800.0);
    bud_says(&mut run, "Done: 1 of 2 buffs.");
    wait_for_request(&mut run, 2, 40);
    bud_says(&mut run, "Done: 0 of 2 buffs.");
    run.advance(60.0);
    assert_eq!(asks_for_buffs(&run), 2);
    assert!(
        !logged(&run, "buffbot trip: buffed by"),
        "{:?}",
        run.console(TANK)
    );
    assert!(run.player_place().unwrap().1 > START_EW + 18.0 / 240.0);
    buff_lands(&mut run, 2215, 1800.0);
    until(&mut run, "buffbot trip: buffed by Bud", 32.0);
    assert_eq!(asks_for_buffs(&run), 2);
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_known_suit_can_be_learned_without_chat_and_a_new_request_has_its_own_suit() {
    let mut run = with_buffbot(24.0);
    for spell in [1133, 2215] {
        buff_lands(&mut run, spell, 1800.0);
    }
    run.receive_buff(0x5000_1234, 2, 1800.0);
    run.type_line("/tank buffbot learn");
    run.type_line("/tank set BuffbotQuietSeconds 5");
    run.type_line("/tank start");
    run.advance(10.0);
    assert!(
        !run.sent().iter().any(|s| s.starts_with("tell Bud:")),
        "{:?}",
        run.sent()
    );
    run.receive_buff(0x5000_1234, 2, 30.0);
    run.advance(8.0);
    assert_eq!(asks_for_buffs(&run), 0);
    for spell in [1133, 2215] {
        buff_lands(&mut run, spell, 120.0);
    }
    wait_for_request(&mut run, 1, 35);
    buff_lands(&mut run, 1133, 1800.0);
    run.advance(8.0);
    assert!(
        !logged(&run, "buffbot trip: buffed by"),
        "{:?}",
        run.console(TANK)
    );
    assert!(logged(&run, "1/2 ready"), "{:?}", run.console(TANK));
    buff_lands(&mut run, 2215, 1800.0);
    until(&mut run, "buffbot trip: buffed by Bud", 32.0);
    assert_eq!(asks_for_buffs(&run), 1);
    run.type_line("/tank set BuffbotRequest melee");
    until(&mut run, "buffbot: asked Bud for melee", 35.0);
    buff_lands(&mut run, 2, 1800.0);
    run.advance(30.0);
    assert!(
        logged(&run, "buffed by Bud; 1 buffs landed"),
        "{:?}",
        run.console(TANK)
    );
    run.type_line("/tank set BuffbotRequest buffs");
    run.advance(8.0);
    assert_eq!(asks_for_buffs(&run), 1);
    buff_lands(&mut run, 1133, 120.0);
    wait_for_request(&mut run, 2, 35);
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_gap_in_client_frames_is_not_a_quiet_end_to_the_casts() {
    let mut run = with_buffbot(24.0);
    run.type_line("/tank set BuffbotQuietSeconds 5");
    run.type_line("/tank start");
    wait_for_request(&mut run, 1, 35);
    buff_lands(&mut run, 1133, 1800.0);
    run.advance(1.0);
    let mut run = run.with_frame_rate(0.0625);
    run.advance(16.0);
    let mut run = run.with_frame_rate(10.0);
    run.advance(0.7);
    assert!(!logged(&run, "buffed by Bud"), "{:?}", run.console(TANK));
    buff_lands(&mut run, 2215, 1800.0);
    until(&mut run, "buffed by Bud; 2 buffs landed", 11.0);
    assert_eq!(asks_for_buffs(&run), 1);
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_minimum_is_only_a_floor_for_a_bot_that_keeps_casting_and_never_says_done() {
    let mut run = with_buffbot(2.0);
    run.type_line("/tank set BuffbotMinimum 1");
    run.type_line("/tank set BuffbotQuietSeconds 12");
    run.type_line("/tank start");
    wait_for_request(&mut run, 1, 8);
    buff_lands(&mut run, 1133, 1800.0);
    run.advance(7.0);
    assert!(!logged(&run, "buffed by Bud"), "{:?}", run.console(TANK));
    buff_lands(&mut run, 2215, 1800.0);
    until(&mut run, "buffed by Bud; 2 buffs landed", 18.0);
    no_errors(&run);
}

/// The buffbot stands this far east of where the character starts, meters.
const BUD_EAST: f64 = 80.0;

/// The buffbot's character.
fn buffbot_at(east: f64) -> ScriptedObject {
    ScriptedObject {
        id: BUD,
        name: "Bud".into(),
        obj_type: item_type::CREATURE,
        bitfield: bitfield::PLAYER,
        place: Some((START_NS, START_EW + east / 240.0)),
        ..ScriptedObject::default()
    }
}

/// A tell to the character from the buffbot.
fn bud_says(run: &mut PluginRun, said: &str) {
    run.receive_tell(BUD, "Bud", said);
}

/// The buffbot's buff `spell` (a scripted spell, its own category) lands on the character,
/// lasting `secs`.
fn buff_lands(run: &mut PluginRun, spell: u32, secs: f64) {
    run.receive_buff(BUD, spell, secs);
}

/// Run until the Tank's console has `line`, at most `secs` seconds of the run's clock.
/// The world played lets a plugin log the character out.
fn let_it_log_out(run: &mut PluginRun) {
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\nsession = \"allow\"\n",
        )
        .expect("a policy"),
    );
}

/// The character logged out, the character screen saying `why`.
fn logged_out_saying(run: &PluginRun, why: &str) {
    let moves = run.moves();
    assert!(moves.iter().any(|m| m == "log_off"), "{moves:?}");
    let notice = format!("notice Tank: Logged out after stopping: {why}");
    assert!(moves.contains(&notice), "{moves:?}");
}

fn until(run: &mut PluginRun, line: &str, secs: f64) {
    let mut t = 0.0;
    while t < secs && !logged(run, line) {
        run.advance(0.5);
        t += 0.5;
    }
    assert!(logged(run, line), "{line:?}: {:#?}", run.console(TANK));
}

fn at(run: &PluginRun, s: &str) -> usize {
    run.console(TANK)
        .iter()
        .position(|l| l.contains(s))
        .unwrap_or_else(|| panic!("{s:?} not in {:#?}", run.console(TANK)))
}

fn no_errors(run: &PluginRun) {
    let console = run.console(TANK);
    assert!(
        !console.iter().any(|l| l.contains(" error: ")),
        "{console:#?}"
    );
}

/// A Tank whose buffbot is Bud, set from the selection beside it, standing `east` meters off; the
/// macro neither fights nor walks a route.
fn with_buffbot(east: f64) -> PluginRun {
    let (mut run, _) = tank(vec![buffbot_at(east)]);
    for line in [
        "/tank set EnableCombat false",
        "/tank set EnableBuffing false",
        "/tank set EnableLooting false",
        "/tank set BuffbotMinutes 10",
    ] {
        run.type_line(line);
    }
    run.place_player(START_NS, START_EW + (east - 3.0) / 240.0);
    run.select(BUD);
    run.type_line("/tank buffbot set");
    run.place_player(START_NS, START_EW);
    run
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn the_buffbot_walk_stops_in_casting_range_even_if_the_saved_spot_is_farther_on() {
    let mut run = with_buffbot(BUD_EAST);
    run.type_line("/tank start");
    until(&mut run, "travelling to Bud", 5.0);
    // A new stand by the entrance comes into view during the journey.
    // Forcing a walk to the old stand would walk straight past the bot.
    run.move_object(BUD, START_NS, START_EW + 16.0 / 240.0);
    wait_for_request(&mut run, 1, 8);
    let east = (run.player_place().unwrap().1 - START_EW) * 240.0;
    assert!((12.0..=20.0).contains(&east), "asked at {east} m");
    run.advance(4.0);
    assert_eq!(asks_for_buffs(&run), 1);
    assert_eq!(east, (run.player_place().unwrap().1 - START_EW) * 240.0);
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_buffbot_return_continues_the_unfinished_leg_even_when_the_previous_point_is_closer() {
    for manual in [false, true] {
        let mut run = with_buffbot(BUD_EAST);
        for line in [
            "/tank set BuffbotMinutes 0",
            "/tank route new once",
            "/tank route add",
            "/tank route add 42.2N 33.4E",
            "/tank start",
        ] {
            run.type_line(line);
        }
        for _ in 0..80 {
            run.advance(0.2);
            if run.player_place().unwrap().1 < START_EW - 14.0 / 240.0 {
                break;
            }
        }
        let left = run.player_place().unwrap().1;
        assert!(
            (14.0..30.0).contains(&((START_EW - left) * 240.0)),
            "{:?}",
            run.console(TANK)
        );
        run.type_line(if manual {
            "/tank buffbot"
        } else {
            "/tank set BuffbotMinutes 10"
        });
        until(&mut run, "buffbot: asked Bud for buffs", 60.0);
        buff_lands(&mut run, 2, 1800.0);
        run.advance(1.0);
        bud_says(&mut run, "Done: 1 buff cast on you.");
        until(&mut run, "buffbot trip: buffed by Bud", 60.0);
        let back = run.player_place().unwrap().1;
        assert!(
            (back - left).abs() * 240.0 < 12.0,
            "{manual} {:?} {:?}",
            run.player_place(),
            run.console(TANK)
        );
        run.advance(2.0);
        assert!(
            run.player_place().unwrap().1 < back - 1.0 / 240.0,
            "{manual} {:?} {:?}",
            run.player_place(),
            run.console(TANK)
        );
        no_errors(&run);
    }
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn the_hunt_page_sets_the_request_and_clears_the_bot_without_replacing_it_by_accident() {
    let (mut run, _) = tank(vec![buffbot_at(2.0)]);
    run.select(BUD);
    run.type_line("/tank buffbot set Absent");
    assert!(run.ui_dump().contains("No buffbot selected"));
    run.click(TANK, "setup.quick_bot");
    run.set(TANK, "setup.quick:BuffbotRequest", "buff me".into());
    run.set(TANK, "setup.quick:BuffbotMinutes", 0.into());
    assert!(run.ui_dump().contains("Manual visits"));
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank start");
    run.advance(5.0);
    assert!(!run.sent().iter().any(|s| s.starts_with("tell Bud:")));
    run.set(TANK, "setup.quick:BuffbotMinutes", 10.into());
    until(&mut run, "buffbot: asked Bud for buff me", 10.0);
    assert!(run.sent().iter().any(|s| s == "tell Bud: buff me"));
    run.type_line("/tank stop");
    run.click(TANK, "setup.clear_bot");
    assert!(run.ui_dump().contains("No buffbot selected"));
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_completion_tell_from_the_selected_staff_character_ends_the_visit() {
    use dereth_plugin_host::PluginFiles;
    let (mut run, mut files) = tank(vec![buffbot_at(2.0)]);
    run.select(BUD);
    run.type_line("/tank buffbot set");
    run.type_line("/tank monitor on");
    run.type_line("/tank set BuffbotQuietSeconds 0");
    run.type_line("/tank start");
    until(&mut run, "buffbot: asked Bud for buffs", 8.0);
    buff_lands(&mut run, 1133, 1800.0);
    run.receive_tell(BUD, "+Bud", "Done: 1 buff cast on you.");
    until(&mut run, "buffbot trip: buffed by Bud", 8.0);
    run.scripted_logout();
    let path = files.list(TANK).pop().expect("status");
    let last: serde_json::Value =
        serde_json::from_slice(&files.read(TANK, &path).unwrap()).unwrap();
    assert_eq!(last["phase"], "offline");
    assert_eq!(last["buff_visits"], 1);
    assert_eq!(last["bot_buffs"], 1);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_named_buffbot_can_appear_after_the_trip_starts_and_be_found_again_from_far_away() {
    let (mut run, _) = tank(Vec::new());
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank set Buffbot Bud");
    run.type_line("/tank start");
    until(&mut run, "buffbot trip to Bud", 5.0);
    run.advance(2.0);
    assert!(!logged(&run, "its place is not known"));
    run.spawn(vec![buffbot_at(2.0)]);
    until(&mut run, "buffbot: asked Bud for buffs", 8.0);
    buff_lands(&mut run, 1133, 1800.0);
    bud_says(&mut run, "Done: 1 buff cast on you.");
    until(&mut run, "buffbot trip: buffed by Bud", 8.0);
    // The first visit must have saved an approach. Now Bud is out of sight.
    run.place_player(START_NS, START_EW + 90.0 / 240.0);
    run.type_line("/tank buffbot");
    run.advance(50.0);
    assert_eq!(
        run.sent()
            .iter()
            .filter(|s| s.as_str() == "tell Bud: buffs")
            .count(),
        2,
        "{:?}",
        run.console(TANK)
    );
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-gives-up-on-a-buffbot-that-is-absent-or-silent-and-carries-on
#[test]
fn a_buffbot_configured_by_name_that_never_appears_does_not_hold_the_hunter() {
    let (mut run, _) = tank(Vec::new());
    run.type_line("/tank set Buffbot Bud");
    run.type_line("/tank start");
    until(&mut run, "its place is not known", 15.0);
    run.advance(30.0);
    assert!(!run.sent().iter().any(|s| s.starts_with("tell ")));
    assert_eq!(
        run.console(TANK)
            .iter()
            .filter(|s| s.contains("buffbot trip to Bud"))
            .count(),
        1
    );
    no_errors(&run);
}

const MITE: u32 = 0x8000_0080;

fn fighting_beside_bud() -> PluginRun {
    let (mut run, _) = tank(vec![
        buffbot_at(2.0),
        monster(MITE, "Mite", START_NS + 1.0 / 240.0, START_EW),
    ]);
    run.select(BUD);
    for line in [
        "/tank buffbot set",
        "/tank set EnableBuffing false",
        "/tank start",
    ] {
        run.type_line(line);
    }
    until(&mut run, "buffbot: asked Bud for buffs", 3.0);
    run
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn waiting_for_the_buffbot_never_pulls_a_bystander_or_walks_around_a_wall() {
    for blocked in [false, true] {
        let distance = if blocked { 2.0 } else { 7.0 };
        let (mut run, _) = tank(vec![
            buffbot_at(2.0),
            monster(MITE, "Mite", START_NS + distance / 240.0, START_EW),
        ]);
        if blocked {
            let ns = START_NS + 1.0 / 240.0;
            run.wall((ns, START_EW - 3.0 / 240.0), (ns, START_EW + 3.0 / 240.0));
        }
        run.select(BUD);
        run.type_line("/tank buffbot set");
        run.type_line("/tank set EnableBuffing false");
        run.type_line("/tank set AttackDistance 25");
        run.type_line("/tank start");
        wait_for_request(&mut run, 1, 5);
        run.advance(8.0);
        assert!(!logged(&run, "target Mite"), "{:?}", run.console(TANK));
        assert!(!run.sent().iter().any(|s| s.starts_with("melee_attack")));
        let (ns, ew, _) = run.player_place().unwrap();
        assert!(dereth_primitives::num::math::hypot(ns - START_NS, ew - START_EW) * 240.0 < 1.0);
        no_errors(&run);
    }
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_melee_hunter_answers_a_launcher_after_surviving_the_first_hit_at_the_bot() {
    use dereth_protocol::combat::DefenderNotification;
    for blocked in [false, true] {
        let mut objects = vec![
            buffbot_at(2.0),
            monster(MITE, "Launcher", START_NS + 7.0 / 240.0, START_EW),
        ];
        for n in 0..8 {
            objects.push(ScriptedObject {
                ints: vec![(89, 2), (90, 25)],
                ..super::tank::held(0x8000_5400 + n, "Potion of Healing", item_type::FOOD)
            });
        }
        let (mut run, _) = tank(objects);
        if blocked {
            let ns = START_NS + 2.0 / 240.0;
            run.wall((ns, START_EW - 3.0 / 240.0), (ns, START_EW + 3.0 / 240.0));
        }
        run.set_vitals((357, 357), (300, 300), (300, 300));
        run.select(BUD);
        for line in [
            "/tank buffbot set",
            "/tank set EnableBuffing false",
            "/tank start",
        ] {
            run.type_line(line);
        }
        wait_for_request(&mut run, 1, 5);
        assert!(!logged(&run, "target Launcher"));
        run.server_says(&[ui_event(&DefenderNotification {
            attacker_name: "Launcher".into(),
            damage_type: 4,
            damage: 164,
            damage_location: 1,
            percent: 164.0 / 357.0,
            ..DefenderNotification::default()
        })]);
        run.set_vitals((178, 357), (300, 300), (300, 300));
        // The server restores 25 points in response to the first potion.
        for _ in 0..60 {
            if run.sent().iter().any(|s| s.starts_with("use 0x800054")) {
                break;
            }
            run.advance(0.05);
        }
        run.set_vitals((203, 357), (300, 300), (300, 300));
        run.advance(3.0);
        let sent = run.sent();
        let heal = sent
            .iter()
            .position(|s| s.starts_with("use 0x800054"))
            .expect("first dose");
        let attack = sent.iter().position(|s| s.starts_with("melee_attack"));
        assert_eq!(
            attack.is_some(),
            !blocked,
            "{sent:?} {:?}",
            run.console(TANK)
        );
        if let Some(attack) = attack {
            assert!(attack > heal);
            assert_eq!(
                sent[..attack]
                    .iter()
                    .filter(|s| s.starts_with("use 0x800054"))
                    .count(),
                1,
                "{sent:?}"
            );
        }
        no_errors(&run);
    }
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_mage_stays_by_the_bot_and_answers_an_actual_attacker_at_range() {
    use dereth_protocol::combat::DefenderNotification;
    let (mut run, _) = tank(vec![
        buffbot_at(2.0),
        super::tank::wand(),
        monster(MITE, "Mite", START_NS + 7.0 / 240.0, START_EW),
    ]);
    run.select(BUD);
    for line in [
        "/tank buffbot set",
        "/tank set CombatStyle war",
        "/tank set EnableBuffing false",
        "/tank start",
    ] {
        run.type_line(line);
    }
    wait_for_request(&mut run, 1, 6);
    run.advance(2.0);
    assert!(!logged(&run, "target Mite"), "{:?}", run.console(TANK));
    run.server_says(&[ui_event(&DefenderNotification {
        attacker_name: "Mite".into(),
        damage_type: 4,
        damage: 5,
        damage_location: 1,
        percent: 0.05,
        ..DefenderNotification::default()
    })]);
    run.advance(3.0);
    assert!(
        run.sent().iter().any(|s| s.starts_with("cast ")),
        "{:?} {:?}",
        run.console(TANK),
        run.sent()
    );
    let (ns, ew, _) = run.player_place().unwrap();
    assert!(dereth_primitives::num::math::hypot(ns - START_NS, ew - START_EW) * 240.0 < 1.0);
    assert_eq!(asks_for_buffs(&run), 1);
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_hunter_beside_its_buffbot_can_request_and_receive_buffs_while_fighting() {
    let mut run = fighting_beside_bud();
    buff_lands(&mut run, 1133, 1800.0);
    bud_says(&mut run, "Done: 1 buff cast on you.");
    until(&mut run, "1 buffs landed", 8.0);
    let sent = run.sent();
    assert!(
        sent.iter()
            .any(|s| s.starts_with("melee_attack 0x80000080")),
        "{sent:?}"
    );
    assert_eq!(
        sent.iter()
            .filter(|s| s.as_str() == "tell Bud: buffs")
            .count(),
        1,
        "{sent:?}"
    );
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-gives-up-on-a-buffbot-that-is-absent-or-silent-and-carries-on
#[test]
fn a_buffbot_reporting_no_success_during_a_fight_gets_one_retry_afterward() {
    let mut run = fighting_beside_bud();
    let requests = |run: &PluginRun| {
        run.sent()
            .iter()
            .filter(|s| s.as_str() == "tell Bud: buffs")
            .count()
    };
    let failed = "Done: 0 of 3 buffs; not cast: Strength, Endurance, Coordination.";
    bud_says(&mut run, failed);
    run.advance(10.0);
    assert_eq!(requests(&run), 1);
    run.remove(MITE);
    run.advance(3.0);
    assert_eq!(requests(&run), 2, "{:?}", run.console(TANK));
    bud_says(&mut run, failed);
    run.advance(20.0);
    assert_eq!(requests(&run), 2);
    assert!(logged(&run, "0 buffs landed"));
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-gives-up-on-a-buffbot-that-is-absent-or-silent-and-carries-on
#[test]
fn a_bot_reporting_zero_success_right_after_login_gets_one_retry_but_a_refusal_gets_none() {
    for (message, count) in [("Done: 0 of 3 buffs.", 2), ("Please ask again later.", 1)] {
        let mut run = with_buffbot(2.0);
        run.type_line("/tank start");
        until(&mut run, "buffbot: asked Bud", 8.0);
        bud_says(&mut run, message);
        run.advance(12.0);
        bud_says(&mut run, message);
        run.advance(25.0);
        assert_eq!(
            run.sent()
                .iter()
                .filter(|s| s.as_str() == "tell Bud: buffs")
                .count(),
            count,
            "{message}: {:?}",
            run.console(TANK)
        );
        no_errors(&run);
    }
}

/// With no buffs from its buffbot yet, the running Tank goes to it (a journey: it stands 80 m
/// off), tells it the request, waits while it is told its place in line, keeps the buffs that land
/// until "Done", and goes back; a buff of those running under BuffbotMinutes sends it again. Dead
/// while it waits there, it asks again where it comes back to life, and stays there after.
fn the_tank_asks_its_buffbot_for_buffs_when_they_run_low_and_waits_for_them() {
    let mut run = with_buffbot(BUD_EAST);
    run.type_line("/tank set StopMacroOnDeath false");
    run.type_line("/tank start");
    until(
        &mut run,
        "buffbot trip to Bud (no buffs from Bud yet), 80 m away",
        5.0,
    );
    until(&mut run, "buffbot: asked Bud for buffs", 60.0);
    assert!(
        run.sent().contains(&"tell Bud: buffs".to_owned()),
        "{:?}",
        run.sent()
    );
    let (ns, ew, _) = run.player_place().expect("placed");
    let (dn, de) = (ns - START_NS, ew - (START_EW + BUD_EAST / 240.0));
    let from_bud = (dn * dn + de * de).sqrt() * 240.0;
    assert!(from_bud <= 5.0, "beside the buffbot: {from_bud:.1} m");
    bud_says(&mut run, "I am busy; you are number 2 in line.");
    until(&mut run, "buffbot: number 2 in line", 5.0);
    // Its buffs land, then it says it is done.
    bud_says(&mut run, "Buffing you now: buffs, 2 spells.");
    buff_lands(&mut run, 2, 1800.0);
    buff_lands(&mut run, 1133, 1800.0);
    run.advance(1.0);
    bud_says(&mut run, "Done: 2 buffs cast on you.");
    until(&mut run, "buffbot trip: buffed by Bud", 60.0);
    assert!(logged(&run, "buffbot: buffed by Bud; 2 buffs landed"));
    assert!(
        at(&run, "buffbot: number 2 in line") < at(&run, "buffbot: Done: 2 buffs cast on you.")
    );
    let (ns, ew, _) = run.player_place().expect("placed");
    let (dn, de) = (ns - START_NS, ew - START_EW);
    let from_start = (dn * dn + de * de).sqrt() * 240.0;
    assert!(from_start <= 10.0, "back where it left: {from_start:.1} m");
    // Not due while the buffs last.
    run.advance(5.0);
    assert_eq!(
        run.console(TANK)
            .iter()
            .filter(|l| l.contains("buffbot trip to"))
            .count(),
        1,
        "{:#?}",
        run.console(TANK)
    );
    // One of them runs low: off again.
    buff_lands(&mut run, 1133, 200.0);
    until(
        &mut run,
        "buffbot trip to Bud (Armor Self I has 3 min left)",
        5.0,
    );
    // Dead while it waits beside the buffbot: what landed went with the death, so it asks again
    // where it comes back to life, and stays there when it is done.
    let asks = |run: &PluginRun| {
        run.sent()
            .iter()
            .filter(|s| *s == "tell Bud: buffs")
            .count()
    };
    let mut t = 0.0;
    while t < 60.0 && asks(&run) < 2 {
        run.advance(0.5);
        t += 0.5;
    }
    assert_eq!(asks(&run), 2, "{:#?}", run.console(TANK));
    run.die();
    run.teleport(START_NS, START_EW + (BUD_EAST - 6.0) / 240.0);
    let mut t = 0.0;
    while t < 30.0 && asks(&run) < 3 {
        run.advance(0.5);
        t += 0.5;
    }
    assert_eq!(
        asks(&run),
        3,
        "asked again after the death: {:#?}",
        run.console(TANK)
    );
    let back_trips = |run: &PluginRun| {
        run.console(TANK)
            .iter()
            .filter(|l| l.contains("travelling back from Bud"))
            .count()
    };
    let before = back_trips(&run);
    buff_lands(&mut run, 2, 1800.0);
    bud_says(&mut run, "Done: 1 buffs cast on you.");
    until(&mut run, "buffbot trip: buffed by Bud", 10.0);
    run.advance(5.0);
    assert_eq!(back_trips(&run), before, "no way back after the death");
    no_errors(&run);
    note_asserted(
        "plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them",
    );
}

/// A buffbot that does not answer is asked three times, half a minute apart, then given up on, and
/// one that is not where it was is waited for a minute: either way the Tank goes back and carries
/// on, and asks again only after BuffbotRetryMinutes.
fn the_tank_gives_up_on_a_buffbot_that_is_absent_or_silent_and_carries_on() {
    let mut run = with_buffbot(20.0);
    run.type_line("/tank set BuffbotRetryMinutes 5");
    run.type_line("/tank start");
    until(
        &mut run,
        "buffbot: Bud did not answer; 0 buffs landed",
        120.0,
    );
    assert_eq!(
        run.sent()
            .iter()
            .filter(|s| *s == "tell Bud: buffs")
            .count(),
        3,
        "asked three times: {:?}",
        run.sent()
    );
    until(&mut run, "buffbot trip: Bud did not answer", 30.0);
    // Not again for five minutes.
    run.advance(60.0);
    assert_eq!(
        run.console(TANK)
            .iter()
            .filter(|l| l.contains("buffbot trip to"))
            .count(),
        1,
        "{:#?}",
        run.console(TANK)
    );
    // Gone from its place: waited for at the place, then given up on.
    run.remove(BUD);
    run.advance(250.0);
    until(&mut run, "buffbot: Bud is not where it was", 90.0);
    until(&mut run, "buffbot trip: Bud is not where it was", 30.0);
    assert_eq!(run.status(TANK), "running");
    no_errors(&run);
    note_asserted(
        "plugins.samples.the-tank-gives-up-on-a-buffbot-that-is-absent-or-silent-and-carries-on",
    );
}

/// On a vendor trip, buffs from the buffbot with under twice BuffbotMinutes left are renewed while
/// the character is in town: from the vendor it goes on to the buffbot, and from there back to
/// where the vendor trip set out (300 m off). With longer left, the vendor trip goes back as it is;
/// and a buffbot trip under way when the vendor trip comes up goes on from the vendor.
fn the_tank_renews_its_buffbots_buffs_on_a_vendor_trip_when_they_would_run_low_before_the_next() {
    use super::tank_items::{data, pack, selling_profile, vendor, VENDOR};
    let files = data(&[("profiles/sell.utl", &selling_profile())]);
    let mut objects = vendor();
    objects.extend(pack());
    objects.push(buffbot_at(BUD_EAST));
    let mut run = super::tank::tank_in(PluginRun::new(), &files, objects);
    for line in [
        "/tank set EnableCombat false",
        "/tank set EnableBuffing false",
        "/tank set EnableLooting false",
        "/tank set BuffbotMinutes 10",
        "/tank set Weapon Long Sword",
        "/tank profile sell.utl",
    ] {
        run.type_line(line);
    }
    run.place_player(START_NS, START_EW + (BUD_EAST - 3.0) / 240.0);
    run.select(BUD);
    run.type_line("/tank buffbot set");
    run.place_player(START_NS, START_EW);
    run.select(VENDOR);
    run.type_line("/tank vendor set");
    // Hunting 300 m north; buffed first, one buff lasting fifteen minutes.
    let hunt = (START_NS + 300.0 / 240.0, START_EW);
    run.place_player(hunt.0, hunt.1);
    run.type_line("/tank start");
    until(&mut run, "buffbot: asked Bud for buffs", 240.0);
    assert!(
        !run.sent().iter().any(|action| action.starts_with("wield ")),
        "combat is off: {:?}",
        run.sent()
    );
    buff_lands(&mut run, 2, 900.0);
    buff_lands(&mut run, 1133, 3600.0);
    bud_says(&mut run, "Done: 2 buffs cast on you.");
    until(&mut run, "buffbot trip: buffed by Bud", 240.0);
    let from_hunt = |run: &PluginRun| {
        let (ns, ew, _) = run.player_place().expect("placed");
        ((ns - hunt.0).powi(2) + (ew - hunt.1).powi(2)).sqrt() * 240.0
    };
    assert!(from_hunt(&run) <= 10.0, "back: {:.1} m", from_hunt(&run));
    // To the vendor: the fifteen-minute buff, now under twenty, is renewed on the way back.
    run.type_line("/tank vendor");
    until(&mut run, "vendor trip: on to the buffbot", 240.0);
    assert!(logged(&run, "sold 2 (Rusty Dagger, Rusty Dagger)"));
    let asks = |run: &PluginRun| {
        run.sent()
            .iter()
            .filter(|s| *s == "tell Bud: buffs")
            .count()
    };
    let mut t = 0.0;
    while t < 120.0 && asks(&run) < 2 {
        run.advance(0.5);
        t += 0.5;
    }
    assert_eq!(asks(&run), 2, "{:#?}", run.console(TANK));
    buff_lands(&mut run, 2, 3600.0);
    bud_says(&mut run, "Done: 1 buffs cast on you.");
    // Ask for the next trip while still walking back. That stretch of road is not the hunt.
    let mut t = 0.0;
    while t < 240.0 && from_hunt(&run) > 100.0 {
        run.advance(0.5);
        t += 0.5;
    }
    assert!(
        (90.0..=100.0).contains(&from_hunt(&run)),
        "partway back: {:.1} m: {:#?}",
        from_hunt(&run),
        run.console(TANK)
    );
    assert!(!logged(&run, "travelling back from Tester the Shopkeeper"));
    // An hour left: the vendor trip goes back by itself.
    run.type_line("/tank vendor");
    until(
        &mut run,
        "vendor trip: back from Tester the Shopkeeper",
        480.0,
    );
    assert_eq!(asks(&run), 2, "{:#?}", run.console(TANK));
    assert!(from_hunt(&run) <= 10.0, "back: {:.1} m", from_hunt(&run));
    // A buffbot trip under way when the vendor trip comes up goes on from the vendor, and back
    // from the buffbot to where it set out.
    let count =
        |run: &PluginRun, s: &str| run.console(TANK).iter().filter(|l| l.contains(s)).count();
    run.type_line("/tank vendor");
    run.type_line("/tank buffbot");
    let mut t = 0.0;
    while t < 240.0 && count(&run, "vendor trip: on to the buffbot") < 2 {
        run.advance(0.5);
        t += 0.5;
    }
    assert_eq!(
        count(&run, "vendor trip: on to the buffbot"),
        2,
        "{:#?}",
        run.console(TANK)
    );
    let mut t = 0.0;
    while t < 120.0 && asks(&run) < 3 {
        run.advance(0.5);
        t += 0.5;
    }
    assert_eq!(asks(&run), 3, "{:#?}", run.console(TANK));
    bud_says(&mut run, "Done: 0 buffs cast on you.");
    let mut t = 0.0;
    while t < 240.0 && from_hunt(&run) > 10.0 {
        run.advance(0.5);
        t += 0.5;
    }
    assert!(from_hunt(&run) <= 10.0, "back: {:.1} m", from_hunt(&run));
    assert_eq!(count(&run, "travelling back from Tester the Shopkeeper"), 1);
    assert_eq!(run.status(TANK), "running");
    no_errors(&run);
    note_asserted("plugins.samples.the-tank-renews-its-buffbots-buffs-on-a-vendor-trip-when-they-would-run-low-before-the-next");
}

/// After a death the character comes back to life at its life stone, 400 m away in another
/// landblock: the Tank travels back toward where it fell (a journey, stopped once in the corpse's
/// landblock), walks on from there, stopping to fight the monster on the way, opens
/// the corpse of its own name and takes back everything in it (what its loot profile would leave
/// too), and carries on; a death the game says left nothing is not gone back for, and three
/// deaths in a row on the way back give the recovery up.
fn the_tank_goes_back_to_its_corpse_after_a_death_and_takes_everything_again() {
    const CORPSE: u32 = 0x8000_00E0;
    const COINS: u32 = 0x8000_00E1;
    const JUNK: u32 = 0x8000_00E2;
    const KILLER: u32 = 0x8000_00E3;
    let (mut run, _) = tank(Vec::new());
    let_it_log_out(&mut run);
    for line in [
        "/tank set EnableBuffing false",
        "/tank set EnableLooting false",
        "/tank set StopMacroOnDeath false",
    ] {
        run.type_line(line);
    }
    run.type_line("/tank start");
    run.advance(1.0);
    run.die();
    // Back to life at the life stone, the corpse where it fell, and a monster on the way to it.
    run.teleport(START_NS + 400.0 / 240.0, START_EW);
    run.spawn(vec![monster(
        KILLER,
        "Drudge Skulker",
        START_NS + 60.0 / 240.0,
        START_EW,
    )]);
    run.spawn(vec![
        ScriptedObject {
            id: CORPSE,
            name: "Corpse of Tester".into(),
            obj_type: item_type::CONTAINER,
            bitfield: bitfield::CORPSE | bitfield::OPENABLE | bitfield::STUCK,
            place: Some((START_NS, START_EW)),
            ..ScriptedObject::default()
        },
        ScriptedObject {
            id: COINS,
            name: "Pyreal".into(),
            obj_type: item_type::MONEY,
            container: Some(CORPSE),
            stack: Some(250),
            ..ScriptedObject::default()
        },
        ScriptedObject {
            id: JUNK,
            name: "Rusty Dagger".into(),
            obj_type: item_type::MELEE_WEAPON,
            container: Some(CORPSE),
            ..ScriptedObject::default()
        },
    ]);
    until(&mut run, "target Drudge Skulker", 200.0);
    assert!(logged(&run, "alive again: back for the corpse first"));
    assert!(logged(&run, "travelling back to the corpse"));
    assert!(
        !logged(&run, "corpse: recovered"),
        "the monster first: {:#?}",
        run.console(TANK)
    );
    // It falls.
    run.remove(KILLER);
    until(&mut run, "corpse: recovered", 120.0);
    assert_eq!(run.container_of(COINS), Some(SCRIPTED_PLAYER));
    assert_eq!(run.container_of(JUNK), Some(SCRIPTED_PLAYER));
    // A death that left nothing: nothing to go back for.
    run.die();
    run.server_says(&[ui_event(
        &dereth_protocol::comms::CommunicationTextboxString {
            text: "You have retained all your items. You do not need to recover your corpse!"
                .into(),
            text_type: 0,
        },
    )]);
    run.teleport(START_NS + 400.0 / 240.0, START_EW);
    until(&mut run, "corpse: nothing was left in it", 15.0);
    run.advance(15.0);
    assert_eq!(
        run.console(TANK)
            .iter()
            .filter(|l| l.contains("travelling back to the corpse"))
            .count(),
        1
    );
    // Dead again and again on the way back: after three deaths in a row on the way, the
    // recovery is given up.
    for _ in 0..4 {
        run.die();
        run.advance(2.0);
    }
    until(
        &mut run,
        "corpse: given up after dying 3 times on the way back",
        5.0,
    );
    // Without what it fell with, the run stops for good.
    until(&mut run, "stopped for good: gave up the corpse", 30.0);
    run.advance(1.0);
    logged_out_saying(&run, "failed corpse recovery");
    no_errors(&run);
    note_asserted(
        "plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again",
    );
}

/// Badly hurt at the hunt with nothing to heal with, the Tank goes to its buffbot to recover rather
/// than rest where the next monster finds it, and rests beside the bot before it walks back.
/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn badly_hurt_with_nothing_to_heal_with_the_tank_recovers_beside_its_buffbot() {
    let mut run = with_buffbot(BUD_EAST);
    run.type_line("/tank set EnableCombat true");
    run.set_vitals((145, 145), (100, 100), (100, 100));
    run.type_line("/tank start");
    // A first visit, so its buffs are known and not due.
    until(&mut run, "buffbot: asked Bud for buffs", 60.0);
    buff_lands(&mut run, 2, 1800.0);
    run.advance(1.0);
    bud_says(&mut run, "Done: 1 buffs cast on you.");
    until(&mut run, "buffbot trip: buffed by Bud", 60.0);
    // A monster about, keeping some way off but not at hand (and following), keeps it from
    // neither.
    const DRUDGE: u32 = 0x8000_0120;
    run.spawn(vec![monster(
        DRUDGE,
        "Drudge",
        START_NS + 14.0 / 240.0,
        START_EW,
    )]);
    run.set_vitals((58, 145), (100, 100), (100, 100));
    let trip = "buffbot trip to Bud (nothing to heal with at 40% health; recovering there)";
    let mut t = 0.0;
    while t < 40.0 && !logged(&run, trip) {
        let (ns, ew, _) = run.player_place().expect("placed");
        run.move_object(DRUDGE, ns + 14.0 / 240.0, ew);
        run.advance(0.5);
        t += 0.5;
    }
    assert!(logged(&run, trip), "{:#?}", run.console(TANK));
    run.remove(DRUDGE);
    let (left_ns, left_ew, _) = run.player_place().expect("placed");
    let asks = |run: &PluginRun| {
        run.sent()
            .iter()
            .filter(|s| *s == "tell Bud: buffs")
            .count()
    };
    let mut t = 0.0;
    while t < 60.0 && asks(&run) < 2 {
        run.advance(0.5);
        t += 0.5;
    }
    assert_eq!(asks(&run), 2, "{:#?}", run.console(TANK));
    buff_lands(&mut run, 2, 1800.0);
    run.advance(1.0);
    bud_says(&mut run, "Done: 1 buffs cast on you.");
    until(&mut run, "buffbot: buffed by Bud; 1 buffs landed", 10.0);
    until(&mut run, "resting at H 40%", 10.0);
    run.advance(30.0);
    assert_eq!(
        run.console(TANK)
            .iter()
            .filter(|l| l.contains("buffbot trip: buffed by Bud"))
            .count(),
        1,
        "still resting beside the bot: {:#?}",
        run.console(TANK)
    );
    let (ns, ew, _) = run.player_place().expect("placed");
    let (dn, de) = (ns - START_NS, ew - (START_EW + BUD_EAST / 240.0));
    assert!(
        (dn * dn + de * de).sqrt() * 240.0 <= 5.0,
        "beside the buffbot"
    );
    run.set_vitals((130, 145), (100, 100), (100, 100));
    let mut t = 0.0;
    while t < 60.0
        && run
            .console(TANK)
            .iter()
            .filter(|l| l.contains("buffbot trip: buffed by Bud"))
            .count()
            < 2
    {
        run.advance(0.5);
        t += 0.5;
    }
    let (ns, ew, _) = run.player_place().expect("placed");
    let (dn, de) = (ns - left_ns, ew - left_ew);
    let from_start = (dn * dn + de * de).sqrt() * 240.0;
    assert!(
        from_start <= 10.0,
        "back where it left: {from_start:.1} m {:#?}",
        run.console(TANK)
    );
    no_errors(&run);
}

/// Back to life at part health with nothing to heal with, the Tank recovers where it came back
/// to life before it goes back to where it fell; at the corpse it takes its weapon back before
/// anything else, and a blow once the weapon is out stops the looting for the fight.
/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn back_to_life_hurt_the_tank_recovers_first_and_takes_its_weapon_back_before_the_rest() {
    const CORPSE: u32 = 0x8000_00F0;
    const COINS: u32 = 0x8000_00F1;
    const SWORD: u32 = 0x8000_00F2;
    let (mut run, _) = tank(Vec::new());
    for line in [
        "/tank set EnableBuffing false",
        "/tank set EnableLooting false",
        "/tank set StopMacroOnDeath false",
    ] {
        run.type_line(line);
    }
    run.set_vitals((145, 145), (100, 100), (100, 100));
    run.type_line("/tank start");
    run.advance(1.0);
    run.die();
    run.teleport(START_NS + 400.0 / 240.0, START_EW);
    run.set_vitals((70, 145), (100, 100), (100, 100));
    run.spawn(vec![
        ScriptedObject {
            id: CORPSE,
            name: "Corpse of Tester".into(),
            obj_type: item_type::CONTAINER,
            bitfield: bitfield::CORPSE | bitfield::OPENABLE | bitfield::STUCK,
            place: Some((START_NS, START_EW)),
            ..ScriptedObject::default()
        },
        ScriptedObject {
            id: COINS,
            name: "Pyreal".into(),
            obj_type: item_type::MONEY,
            container: Some(CORPSE),
            stack: Some(250),
            ..ScriptedObject::default()
        },
        ScriptedObject {
            id: SWORD,
            name: "Long Sword".into(),
            obj_type: item_type::MELEE_WEAPON,
            container: Some(CORPSE),
            ..ScriptedObject::default()
        },
    ]);
    until(&mut run, "resting at", 30.0);
    run.advance(20.0);
    assert!(
        !logged(&run, "travelling back to the corpse"),
        "{:#?}",
        run.console(TANK)
    );
    run.set_vitals((140, 145), (100, 100), (100, 100));
    until(&mut run, "travelling back to the corpse", 30.0);
    // Hit as the corpse is opened.
    let open = format!("use {CORPSE:#x}");
    let mut t = 0.0;
    while t < 200.0 && !run.sent().contains(&open) {
        run.advance(0.1);
        t += 0.1;
    }
    run.set_vitals((120, 145), (100, 100), (100, 100));
    until(
        &mut run,
        "corpse: attacked while looting it; fighting first",
        10.0,
    );
    assert_eq!(
        run.container_of(SWORD),
        Some(SCRIPTED_PLAYER),
        "the weapon first"
    );
    assert_eq!(
        run.container_of(COINS),
        Some(CORPSE),
        "the rest after the fight"
    );
    until(&mut run, "corpse: recovered", 60.0);
    assert_eq!(run.container_of(COINS), Some(SCRIPTED_PLAYER));
}

/// What the character wore when it died (armor, jewelry), taken back from the corpse, is worn
/// again.
/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn what_the_character_wore_is_worn_again_once_the_corpse_gives_it_back() {
    const CORPSE: u32 = 0x8000_0110;
    const PLATE: u32 = 0x8000_0111;
    let plate = |container: Option<u32>, worn: bool| ScriptedObject {
        id: PLATE,
        name: "Breastplate".into(),
        obj_type: item_type::ARMOR,
        locations: Some(0x0000_0200),
        container,
        worn,
        ..ScriptedObject::default()
    };
    let (mut run, _) = tank(vec![plate(None, true)]);
    for line in [
        "/tank set EnableBuffing false",
        "/tank set EnableLooting false",
        "/tank set StopMacroOnDeath false",
    ] {
        run.type_line(line);
    }
    run.set_vitals((145, 145), (100, 100), (100, 100));
    run.type_line("/tank start");
    run.advance(1.0);
    run.die();
    // The death takes the breastplate off into the corpse, and the character comes back to life away.
    run.remove(PLATE);
    run.teleport(START_NS + 400.0 / 240.0, START_EW);
    run.set_vitals((145, 145), (100, 100), (100, 100));
    run.spawn(vec![
        ScriptedObject {
            id: CORPSE,
            name: "Corpse of Tester".into(),
            obj_type: item_type::CONTAINER,
            bitfield: bitfield::CORPSE | bitfield::OPENABLE | bitfield::STUCK,
            place: Some((START_NS, START_EW)),
            ..ScriptedObject::default()
        },
        plate(Some(CORPSE), false),
    ]);
    until(&mut run, "corpse: recovered", 300.0);
    until(&mut run, "corpse: wearing Breastplate again", 10.0);
    let wield = format!("wield {PLATE:#x}");
    assert!(
        run.sent().iter().any(|s| s.starts_with(&wield)),
        "{:?}",
        run.sent()
    );
}

/// Monsters standing over the corpse, with nothing to heal with: the Tank waits off to the side
/// for them to thin rather than walk in among them; once they go it takes the corpse back, and
/// if they stay three minutes it stops.
/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn the_tank_waits_for_monsters_over_its_corpse_to_thin_and_stops_if_they_stay() {
    const CORPSE: u32 = 0x8000_0100;
    const COINS: u32 = 0x8000_0101;
    const GUARDS: [u32; 2] = [0x8000_0102, 0x8000_0103];
    for leave in [true, false] {
        let (mut run, _) = tank(Vec::new());
        let_it_log_out(&mut run);
        for line in [
            "/tank set EnableBuffing false",
            "/tank set EnableLooting false",
            "/tank set EnableCombat false",
            "/tank set StopMacroOnDeath false",
        ] {
            run.type_line(line);
        }
        run.type_line("/tank start");
        run.advance(1.0);
        run.die();
        run.teleport(START_NS + 100.0 / 240.0, START_EW);
        run.spawn(vec![
            ScriptedObject {
                id: CORPSE,
                name: "Corpse of Tester".into(),
                obj_type: item_type::CONTAINER,
                bitfield: bitfield::CORPSE | bitfield::OPENABLE | bitfield::STUCK,
                place: Some((START_NS, START_EW)),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: COINS,
                name: "Pyreal".into(),
                obj_type: item_type::MONEY,
                container: Some(CORPSE),
                stack: Some(250),
                ..ScriptedObject::default()
            },
            monster(GUARDS[0], "Banderling", START_NS + 3.0 / 240.0, START_EW),
            monster(GUARDS[1], "Banderling", START_NS, START_EW + 4.0 / 240.0),
        ]);
        until(
            &mut run,
            "corpse: 2 monsters stand over it; waiting for them to thin",
            120.0,
        );
        run.advance(10.0);
        assert!(!run.sent().contains(&format!("use {CORPSE:#x}")));
        if leave {
            run.remove(GUARDS[0]);
            until(&mut run, "corpse: recovered", 60.0);
            assert_eq!(run.container_of(COINS), Some(SCRIPTED_PLAYER));
        } else {
            until(&mut run, "the corpse lies among 2 monsters", 200.0);
            assert!(!run.sent().contains(&format!("use {CORPSE:#x}")));
            run.advance(1.0);
            logged_out_saying(&run, "failed corpse recovery");
        }
    }
}

/// A player of another world selected and set as the buffbot is refused, with why: no spell of its
/// reaches the character, so the Tank would walk to it and wait for nothing.
/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_player_of_another_world_is_not_taken_for_the_buffbot() {
    const VISITOR: u32 = 0x6000_0001;
    let (mut run, _) = tank(vec![ScriptedObject {
        id: VISITOR,
        name: "Bud@coldeve".into(),
        ..buffbot_at(3.0)
    }]);
    run.select(VISITOR);
    run.type_line("/tank buffbot set");
    run.advance(0.5);
    assert!(
        run.printed()
            .iter()
            .any(|l| l == "[Tank] a player of another world can't buff you"),
        "{:?}",
        run.printed()
    );
    no_errors(&run);
}

/// A buffbot the client still knows by its id but whose place it does not know (the object's
/// distance answers nil) is not taken for one standing near: the Tank goes to where it was set,
/// without an error.
/// Behaviour: plugins.samples.the-tank-gives-up-on-a-buffbot-that-is-absent-or-silent-and-carries-on
#[test]
fn the_tank_takes_a_buffbot_it_knows_by_id_but_cannot_place_for_one_not_seen() {
    let mut run = with_buffbot(20.0);
    run.remove(BUD);
    run.spawn(vec![ScriptedObject {
        place: None,
        ..buffbot_at(20.0)
    }]);
    run.type_line("/tank start");
    until(
        &mut run,
        "buffbot trip to Bud (no buffs from Bud yet), 20 m away",
        5.0,
    );
    run.advance(10.0);
    assert_eq!(run.status(TANK), "running");
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_bot_without_tells_finishes_after_its_last_cast_and_a_short_buff_does_not_trigger_a_loop() {
    let mut run = with_buffbot(20.0);
    run.type_line("/tank set BuffbotQuietSeconds 5");
    run.type_line("/tank start");
    until(&mut run, "buffbot: asked Bud for buffs", 60.0);
    run.receive_buff(0x5000_1234, 2, 1800.0);
    run.advance(8.0);
    assert!(!logged(&run, "buffed by Bud"), "{:?}", run.console(TANK));
    buff_lands(&mut run, 1133, 240.0);
    run.advance(3.0);
    buff_lands(&mut run, 2215, 240.0);
    run.advance(3.0);
    assert!(!logged(&run, "buffed by Bud"), "{:?}", run.console(TANK));
    until(&mut run, "buffed by Bud; 2 buffs landed", 4.0);
    until(&mut run, "buffbot trip: buffed by Bud", 25.0);
    run.advance(30.0);
    assert_eq!(
        run.sent()
            .iter()
            .filter(|l| *l == "tell Bud: buffs")
            .count(),
        1,
        "{:?}",
        run.console(TANK)
    );
    buff_lands(&mut run, 1133, 30.0);
    until(
        &mut run,
        "buffbot trip to Bud (Armor Self I has 0 min left)",
        5.0,
    );
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn checking_a_learned_set_reports_expiring_missing_and_replaced_buffs_without_requesting_a_trip() {
    use dereth_plugin_host::PluginFiles;
    let (mut run, mut files) = tank(vec![buffbot_at(2.0)]);
    run.select(BUD);
    run.type_line("/tank buffbot set");
    for spell in [1133, 2215, 2] {
        buff_lands(&mut run, spell, 1800.0);
    }
    run.type_line("/tank buffbot learn");
    run.type_line("/tank monitor on");
    run.advance(3.0);
    let path = files
        .list(TANK)
        .into_iter()
        .find(|p| p.starts_with("monitor/"))
        .unwrap();
    let sample = |files: &mut dereth_testkit::plugins::SharedFiles| -> serde_json::Value {
        serde_json::from_slice(&files.read(TANK, &path).unwrap()).unwrap()
    };
    let complete = sample(&mut files);
    assert_eq!(complete["buff_ready"], 3, "{complete}");
    assert!(
        (1195..=1200).contains(&complete["buff_next"].as_i64().unwrap()),
        "{complete}"
    );
    assert_eq!(complete["buff_set"].as_array().unwrap().len(), 3);
    buff_lands(&mut run, 2215, 120.0);
    run.server_says(&[ui_event(
        &dereth_protocol::qualities::MagicRemoveEnchantment {
            layered_spell_id: 1133,
        },
    )]);
    run.receive_buff(0x5000_1234, 2, 1700.0);
    run.advance(4.0);
    run.type_line("/tank buffbot status");
    run.type_line("/tank buffbot stats");
    run.advance(2.0);
    let partial = sample(&mut files);
    assert_eq!(partial["buff_ready"], 1, "{partial}");
    assert_eq!(partial["buff_expected"], 3);
    assert_eq!(partial["buff_next"], 0);
    let details = &partial["buff_set"];
    assert_eq!(
        details[0],
        serde_json::json!(["Armor Self I", 0, "missing"])
    );
    assert_eq!(details[1][0], "Blade Protection Self I");
    assert_eq!(details[1][2], "renew");
    assert_eq!(details[2][0], "Strength Other I");
    assert_eq!(details[2][2], "covered");
    assert!((110..=120).contains(&details[1][1].as_i64().unwrap()));
    let text = run.printed().join("\n");
    for fragment in [
        "1/3 ready",
        "Armor Self I",
        "Blade Protection Self I",
        "Strength Other I",
        "covered",
    ] {
        assert!(text.contains(fragment), "missing {fragment} in {text}");
    }
    assert_eq!(asks_for_buffs(&run), 0);
    run.type_line("/tank set BuffbotMinutes 0");
    run.advance(3.0);
    let manual = sample(&mut files);
    assert!(manual.get("buff_next").is_none(), "{manual}");
    assert_eq!(manual["buff_ready"], 2);
    run.type_line("/tank buffbot clear");
    run.advance(3.0);
    let cleared = sample(&mut files);
    assert!(cleared.get("buff_set").is_none(), "{cleared}");
    assert!(cleared.get("buff_expected").is_none(), "{cleared}");
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn trip_history_preserves_partial_buffs_and_the_late_arrival_through_logout_without_private_tells()
{
    let mut run = with_buffbot(24.);
    run.type_line("/tank start");
    wait_for_request(&mut run, 1, 40);
    buff_lands(&mut run, 1133, 1800.);
    bud_says(&mut run, "Done: 1 of 2 buffs. PRIVATE TELL");
    wait_for_request(&mut run, 2, 40);
    bud_says(&mut run, "Done: 0 of 2 buffs.");
    run.advance(8.);
    buff_lands(&mut run, 2215, 1800.);
    until(&mut run, "buffbot trip: buffed by Bud", 38.);
    run.scripted_logout();
    run.scripted_world("Tester", Vec::new());
    run.advance(0.6);
    let before = run.printed().len();
    run.type_line("/tank trips");
    run.advance(0.6);
    let lines = run.printed()[before..].join("\n");
    for piece in [
        "Bud",
        "1/2 ready",
        "retry",
        "waiting",
        "2/2 ready",
        "2 landed",
    ] {
        assert!(lines.contains(piece), "{piece} {lines}");
    }
    assert!(!lines.contains("PRIVATE"));
    run.click(TANK, "main.activity");
    run.set(TANK, "activity.trips", true.into());
    run.advance(0.6);
    let view = run.ui_dump();
    assert!(view.contains("2/2 ready"), "{:?}", run.console(TANK));
    assert!(!view.contains("PRIVATE"));
    run.scripted_logout();
    run.scripted_world("Someone Else", Vec::new());
    run.advance(0.6);
    let before = run.printed().len();
    run.type_line("/tank log 30");
    assert!(!run.printed()[before..]
        .iter()
        .any(|line| line.contains("Bud")));
    run.type_line("/tank trips");
    assert!(
        run.printed().last().unwrap().contains("No trips"),
        "{:?}",
        run.printed()
    );
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn trip_history_reports_a_local_update_gap_and_an_interrupted_request_without_exporting_status() {
    let mut run = with_buffbot(5.);
    run.type_line("/tank set BuffbotMinimum 4");
    run.type_line("/tank start");
    wait_for_request(&mut run, 1, 20);
    buff_lands(&mut run, 1133, 1800.);
    run.advance(1.);
    let mut run = run.with_frame_rate(0.0625);
    run.advance(16.);
    let mut run = run.with_frame_rate(10.);
    run.advance(1.);
    run.type_line("/tank stop");
    run.type_line("/tank trips 2");
    run.advance(0.4);
    let lines = run.printed().join("\n");
    for part in ["1/4 ready", "update gap", "stopped"] {
        assert!(lines.contains(part), "{part} {lines}");
    }
    for invalid in ["0", "2.5", "many", "4 more", "31"] {
        run.type_line(&format!("/tank trips {invalid}"));
        assert!(
            run.printed().last().unwrap().contains("/tank trips"),
            "{invalid}"
        );
    }
    no_errors(&run);
}

fn coverage_row(run: &mut PluginRun, row: i64) {
    run.host()
        .ui_input(
            TANK,
            "coverage",
            dereth_plugin_host::UiInput::Select {
                node: "coverage_spells".into(),
                rows: vec![row],
                column: None,
            },
        )
        .expect("select a learned spell");
    run.frame();
}

fn covered_by_bud() -> PluginRun {
    let mut run = with_buffbot(24.);
    for spell in [1133, 2215] {
        buff_lands(&mut run, spell, 1800.);
    }
    run.type_line("/tank buffbot learn");
    run.click(TANK, "main.setup");
    run.click(TANK, "setup.buffbot_status");
    run.advance(0.5);
    assert!(
        run.ui_dump().contains("2/2 ready"),
        "{:?}",
        run.console(TANK)
    );
    run
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_chosen_buff_set_ignores_optional_spells_and_incorrect_totals_but_waits_for_every_required_spell(
) {
    let mut run = covered_by_bud();
    coverage_row(&mut run, 2);
    run.click(TANK, "coverage.coverage_optional");
    buff_lands(&mut run, 2215, 45.);
    run.type_line("/tank start");
    run.advance(10.);
    assert_eq!(asks_for_buffs(&run), 0);
    let ui = run.ui_dump();
    assert!(ui.contains("1/1 ready") && ui.contains("Optional"), "{ui}");
    buff_lands(&mut run, 1133, 45.);
    wait_for_request(&mut run, 1, 30);
    buff_lands(&mut run, 2, 1800.);
    bud_says(&mut run, "Done: 44 buffs cast on you.");
    run.advance(6.);
    assert!(
        logged(&run, "0/1 ready, missing Armor Self I"),
        "{:?}",
        run.console(TANK)
    );
    assert!((run.player_place().unwrap().1 - START_EW) * 240.0 > 15.);
    buff_lands(&mut run, 1133, 1800.);
    until(&mut run, "buffbot trip: buffed by Bud", 40.);
    assert_eq!(asks_for_buffs(&run), 1);
    // A new family was seen during this visit. It must stay optional as well.
    buff_lands(&mut run, 2, 45.);
    run.advance(10.);
    assert_eq!(asks_for_buffs(&run), 1);
    run.type_line("/tank stop");
    run.click(TANK, "coverage.coverage_mode");
    run.advance(2.);
    run.type_line("/tank buffbot status");
    assert!(
        run.printed().join("\n").contains("1/3 ready"),
        "{:?}",
        run.printed()
    );
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_required_spell_cannot_be_replaced_by_extras_and_the_minimum_still_applies() {
    use dereth_plugin_host::PluginFiles;
    let (mut run, mut files) = tank(vec![buffbot_at(2.)]);
    run.select(BUD);
    run.type_line("/tank buffbot set");
    for spell in [1133, 2215, 2] {
        buff_lands(&mut run, spell, 1800.);
    }
    run.type_line("/tank buffbot learn");
    run.type_line("/tank set BuffbotMinimum 2");
    run.click(TANK, "main.setup");
    run.click(TANK, "setup.buffbot_status");
    for row in [3, 2] {
        coverage_row(&mut run, row);
        run.click(TANK, "coverage.coverage_optional");
    }
    run.type_line("/tank monitor on");
    run.advance(2.);
    let path = files
        .list(TANK)
        .into_iter()
        .find(|p| p.starts_with("monitor/"))
        .unwrap();
    let mut sample = || -> serde_json::Value {
        serde_json::from_slice(&files.read(TANK, &path).unwrap()).unwrap()
    };
    assert_eq!(sample()["buff_expected"], 2);
    buff_lands(&mut run, 1133, 90.);
    run.advance(2.);
    let partial = sample();
    assert_eq!(partial["buff_ready"], 1, "{partial}");
    assert_eq!(partial["buff_required"], 1);
    assert_eq!(partial["buff_missing"], "Armor Self I");
    buff_lands(&mut run, 1133, 1800.);
    buff_lands(&mut run, 2215, 75.);
    buff_lands(&mut run, 2, 900.);
    run.advance(3.);
    let ready = sample();
    assert_eq!(ready["buff_ready"], 2, "{ready}");
    assert!(
        (290..=300).contains(&ready["buff_next"].as_i64().unwrap()),
        "{ready}"
    );
    assert_eq!(ready["buff_set"][1][0], "Strength Other I");
    buff_lands(&mut run, 2, 90.);
    run.advance(2.);
    assert_eq!(sample()["buff_ready"], 1);
    coverage_row(&mut run, 2);
    run.click(TANK, "coverage.coverage_require");
    run.advance(2.);
    assert_eq!(sample()["buff_missing"], "Blade Protection Self I");
    run.type_line("/tank set BuffbotMinimum 0");
    run.advance(3.);
    assert_eq!(sample()["buff_expected"], 2);
    assert_eq!(asks_for_buffs(&run), 0);
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_character_keeps_its_required_spells_for_only_the_selected_bot_and_request_after_login() {
    let mut run = covered_by_bud();
    coverage_row(&mut run, 2);
    run.click(TANK, "coverage.coverage_optional");
    run.scripted_logout();
    run.scripted_world("Tester", vec![buffbot_at(24.)]);
    run.advance(1.);
    run.type_line("/tank buffbot status");
    assert!(
        run.printed()
            .last()
            .is_some_and(|s| s.contains("Armor Self I") && !s.contains("Blade Protection")),
        "{:?}",
        run.printed()
    );
    run.click(TANK, "main.setup");
    run.click(TANK, "setup.buffbot_status");
    coverage_row(&mut run, 2);
    run.type_line("/tank set BuffbotRequest melee");
    run.advance(2.);
    assert!(
        run.ui_dump().contains("No buffs learned"),
        "{:?}",
        run.console(TANK)
    );
    run.type_line("/tank set BuffbotRequest buffs");
    run.advance(2.);
    assert!(run.ui_dump().contains("0/1 ready"));
    run.type_line("/tank set Buffbot Different");
    run.advance(2.);
    assert!(run.ui_dump().contains("No buffs learned"));
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn locking_the_whole_list_keeps_the_highlighted_spell_and_ignores_later_extras() {
    let mut run = covered_by_bud();
    coverage_row(&mut run, 1);
    run.click(TANK, "coverage.coverage_mode");
    run.advance(2.);
    let ui = run.ui_dump();
    assert!(ui.contains("2/2 ready • Custom"), "{ui}");
    buff_lands(&mut run, 1133, 75.);
    run.type_line("/tank start");
    wait_for_request(&mut run, 1, 30);
    buff_lands(&mut run, 2, 1800.);
    buff_lands(&mut run, 1133, 1800.);
    bud_says(&mut run, "Done: 5 buffs.");
    until(&mut run, "buffbot trip: buffed by Bud", 40.);
    buff_lands(&mut run, 2, 90.);
    run.advance(10.);
    assert_eq!(asks_for_buffs(&run), 1);
    assert!(run.ui_dump().contains("2/2 ready • Custom"));
    run.click(TANK, "coverage.coverage_mode");
    wait_for_request(&mut run, 2, 30);
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_player_can_release_a_long_wait_by_making_the_unavailable_spell_optional() {
    let mut run = covered_by_bud();
    buff_lands(&mut run, 2215, 60.);
    run.type_line("/tank start");
    for ask in 1..=2 {
        wait_for_request(&mut run, ask, 45);
        bud_says(&mut run, "Done: 2 buffs cast on you.");
    }
    until(&mut run, "Waiting here for", 15.);
    run.advance(2.);
    coverage_row(&mut run, 2);
    run.click(TANK, "coverage.coverage_optional");
    until(&mut run, "buffbot trip: required buffs are active", 35.);
    assert_eq!(asks_for_buffs(&run), 2);
    assert!(run.ui_dump().contains("1/1 ready • Custom"));
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn the_buffbot_wait_limit_never_treats_casts_in_progress_as_a_finished_set() {
    let mut run = with_buffbot(2.);
    for line in [
        "/tank set BuffbotWaitSeconds 30",
        "/tank set BuffbotQuietSeconds 12",
        "/tank start",
    ] {
        run.type_line(line);
    }
    wait_for_request(&mut run, 1, 10);
    run.advance(12.);
    buff_lands(&mut run, 1133, 1800.);
    run.advance(10.);
    buff_lands(&mut run, 2215, 1800.);
    run.advance(10.);
    assert!(!logged(&run, "buffed by Bud"), "{:?}", run.console(TANK));
    buff_lands(&mut run, 2, 1800.);
    until(&mut run, "buffed by Bud; 3 buffs landed", 16.);
    assert_eq!(asks_for_buffs(&run), 1);
    no_errors(&run);
}

fn remove_buff(run: &mut PluginRun, spell: u32) {
    run.server_says(&[ui_event(
        &dereth_protocol::qualities::MagicRemoveEnchantment {
            layered_spell_id: spell,
        },
    )]);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn choosing_an_active_blessing_requires_its_family_without_crediting_casts_to_the_wrong_bot() {
    for provider in [SCRIPTED_PLAYER, 0x5000_1234] {
        let mut run = with_buffbot(2.);
        run.receive_buff(provider, 1133, 1800.);
        run.receive_buff(provider, 2215, 1800.);
        run.receive_buff(provider, 23, 1800.);
        run.type_line("/tank set BuffbotQuietSeconds 5");
        run.click(TANK, "main.setup");
        run.click(TANK, "setup.buffbot_status");
        run.advance(0.5);
        run.click(TANK, "coverage.coverage_active");
        run.advance(0.25);
        let ui = run.ui_dump();
        assert!(
            ui.contains("Armor Self I")
                && ui.contains("Blade Protection Self I")
                && !ui.contains("Imperil Other I"),
            "{ui}"
        );
        coverage_row(&mut run, 1);
        run.advance(1.5);
        run.click(TANK, "coverage.coverage_require");
        run.type_line("/tank buffbot status");
        let printed = run.printed().join("\n");
        assert!(
            printed.contains("1/1 ready")
                && printed.contains("Armor Self I")
                && !printed.contains("Blade Protection Self I"),
            "{printed}"
        );
        run.type_line("/tank start");
        run.advance(4.);
        assert_eq!(asks_for_buffs(&run), 0);
        remove_buff(&mut run, 1133);
        wait_for_request(&mut run, 1, 15);
        bud_says(&mut run, "Welcome. You have received your blessing.");
        run.receive_buff(provider, 2215, 3600.);
        run.advance(8.);
        assert!(
            !logged(&run, "buffbot trip: required buffs are active"),
            "{:?}",
            run.console(TANK)
        );
        run.receive_buff(provider, 1133, 1800.);
        until(&mut run, "required buffs are active; 0 buffs landed", 10.);
        assert_eq!(asks_for_buffs(&run), 1);
        no_errors(&run);
    }
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn an_expired_active_blessing_cannot_select_a_different_effect_in_the_same_row() {
    let mut run = covered_by_bud();
    run.receive_buff(SCRIPTED_PLAYER, 1, 1800.);
    run.receive_buff(SCRIPTED_PLAYER, 2, 1800.);
    run.click(TANK, "coverage.coverage_active");
    run.advance(1.5);
    coverage_row(&mut run, 3);
    remove_buff(&mut run, 2);
    run.advance(1.5);
    run.click(TANK, "coverage.coverage_require");
    run.type_line("/tank buffbot status");
    let printed = run.printed().join("\n");
    assert!(
        printed.contains("2/2 ready") && !printed.contains("Strength"),
        "{printed}"
    );
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_lower_rank_in_the_same_family_only_counts_when_the_player_allows_it() {
    for how in ["another caster", "same bot", "any rank", "unpin", "default"] {
        let mut run = with_buffbot(2.);
        buff_lands(&mut run, 2087, 1800.);
        run.type_line("/tank buffbot learn");
        run.type_line("/tank set BuffbotQuietSeconds 5");
        run.click(TANK, "main.setup");
        run.click(TANK, "setup.buffbot_status");
        run.advance(0.5);
        coverage_row(&mut run, 1);
        if how != "default" {
            run.click(TANK, "coverage.coverage_rank");
            run.advance(0.5);
            assert!(
                run.ui_dump().contains("Any rank"),
                "{:?}",
                run.console(TANK)
            );
            if how == "any rank" {
                run.click(TANK, "coverage.coverage_rank");
            }
            if how == "unpin" {
                run.click(TANK, "coverage.coverage_mode");
            }
        }
        remove_buff(&mut run, 2087);
        run.receive_buff(SCRIPTED_PLAYER, 1, 3600.);
        run.advance(2.);
        run.type_line("/tank buffbot status");
        run.type_line("/tank start");
        if matches!(how, "default" | "any rank" | "unpin") {
            run.advance(12.);
            assert_eq!(asks_for_buffs(&run), 0, "{how}: {:?}", run.console(TANK));
        } else {
            let text = run.printed().join("\n");
            assert!(
                text.contains("0/1 ready") && text.contains("weak"),
                "{text}"
            );
            wait_for_request(&mut run, 1, 12);
            let who = if how == "same bot" { BUD } else { 0x5000_1234 };
            run.receive_buff(who, 1, 7200.);
            bud_says(&mut run, "Done: 1 buff cast on you.");
            run.advance(6.);
            assert!(logged(&run, "0/1 ready"), "{how}: {:?}", run.console(TANK));
            assert!(!logged(&run, "buffed by Bud"), "{:?}", run.console(TANK));
            run.receive_buff(who, 2087, 1800.);
            until(
                &mut run,
                if who == BUD {
                    "buffed by Bud"
                } else {
                    "required buffs are active"
                },
                12.,
            );
            assert_eq!(asks_for_buffs(&run), 1);
            run.type_line("/tank buffbot status");
            assert!(
                run.printed().join("\n").contains("1/1 ready"),
                "{:?}",
                run.printed()
            );
        }
        no_errors(&run);
    }
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_cast_under_a_longer_effect_keeps_a_silent_request_open_and_can_be_learned() {
    let mut run = with_buffbot(2.);
    run.type_line("/tank set BuffbotQuietSeconds 5");
    run.receive_buff(SCRIPTED_PLAYER, 1, 7200.);
    run.type_line("/tank start");
    wait_for_request(&mut run, 1, 8);
    buff_lands(&mut run, 1133, 1800.);
    run.advance(3.8);
    buff_lands(&mut run, 2087, 1800.);
    run.advance(3.5);
    assert!(!logged(&run, "buffed by Bud"), "{:?}", run.console(TANK));
    buff_lands(&mut run, 2215, 1800.);
    until(&mut run, "buffed by Bud; 3 buffs landed", 11.);
    run.type_line("/tank buffbot learn");
    assert!(
        run.printed()
            .join("\n")
            .contains("learned 3 active buffs from Bud"),
        "{:?}",
        run.printed()
    );
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn exposing_a_preexisting_spell_during_a_request_is_not_a_new_cast() {
    let mut run = with_buffbot(2.);
    run.type_line("/tank set BuffbotQuietSeconds 5");
    run.receive_buff(SCRIPTED_PLAYER, 1, 7200.);
    buff_lands(&mut run, 2087, 1800.);
    run.type_line("/tank start");
    wait_for_request(&mut run, 1, 8);
    remove_buff(&mut run, 1);
    run.advance(7.);
    assert!(!logged(&run, "buffed by Bud"), "{:?}", run.console(TANK));
    buff_lands(&mut run, 1133, 1800.);
    until(&mut run, "buffed by Bud; 1 buff", 11.);
    run.type_line("/tank buffbot status");
    assert!(run.printed().join("\n").contains("1/1 ready"));
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_named_buff_can_be_required_before_the_first_visit_even_if_the_bot_reports_success() {
    for query in ["miGht of THE Lugians", "2087"] {
        let mut run = with_buffbot(2.);
        run.type_line(&format!("/tank buffbot require {query}"));
        run.type_line("/tank buffbot require Armor Self I");
        run.type_line("/tank buffbot require 1133");
        run.type_line("/tank buffbot status");
        let text = run.printed().join("\n");
        assert!(
            text.contains("0/2 ready") && text.contains("Might of the Lugians (7+)"),
            "{text}"
        );
        run.scripted_logout();
        run.scripted_world("Tester", vec![buffbot_at(2.)]);
        run.advance(0.5);
        run.type_line("/tank set BuffbotQuietSeconds 5");
        run.type_line("/tank start");
        wait_for_request(&mut run, 1, 12);
        buff_lands(&mut run, 1133, 1800.);
        buff_lands(&mut run, 1, 1800.);
        bud_says(&mut run, "Done: 2 buffs cast on you.");
        run.advance(6.);
        assert!(logged(&run, "1/2 ready"), "{:?}", run.console(TANK));
        assert!(!logged(&run, "buffed by Bud"));
        run.receive_buff(SCRIPTED_PLAYER, 2087, 1800.);
        until(&mut run, "buffed by Bud", 15.);
        assert_eq!(asks_for_buffs(&run), 1);
        run.type_line("/tank buffbot status");
        assert!(run.printed().join("\n").contains("2/2 ready"));
        no_errors(&run);
    }
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn naming_a_buff_leaves_auto_learning_and_a_larger_announced_order_in_force() {
    let mut run = with_buffbot(2.);
    run.type_line("/tank buffbot require Armor Self I");
    run.type_line("/tank buffbot status");
    assert!(run.printed().join("\n").contains("0/1 ready"));
    run.type_line("/tank set BuffbotQuietSeconds 5");
    run.type_line("/tank start");
    wait_for_request(&mut run, 1, 12);
    buff_lands(&mut run, 1133, 1800.);
    bud_says(&mut run, "Done: 1 of 3 buffs cast on you.");
    run.advance(5.);
    assert!(logged(&run, "1/3 ready"), "{:?}", run.console(TANK));
    buff_lands(&mut run, 2, 1800.);
    run.advance(6.);
    assert!(!logged(&run, "buffed by Bud"));
    buff_lands(&mut run, 2215, 1800.);
    until(&mut run, "buffed by Bud", 15.);
    assert_eq!(asks_for_buffs(&run), 1);
    run.type_line("/tank buffbot status");
    assert!(run.printed().join("\n").contains("3/3 ready"));
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_buff_named_in_setup_can_be_removed_and_a_hostile_spell_cannot_hold_up_a_hunt() {
    let mut run = with_buffbot(2.);
    run.click(TANK, "main.setup");
    run.click(TANK, "setup.buffbot_status");
    run.advance(0.5);
    for bad in ["Imperil Other I", "27", "99999999999999", "Unknown spell"] {
        run.set(TANK, "coverage.coverage_name", bad.into());
        run.click(TANK, "coverage.coverage_add");
        run.advance(1.5);
        let view = run.ui_dump();
        assert!(
            view.contains("0/0 ready") && view.contains("timed buff"),
            "{bad} {view}"
        );
    }
    run.set(TANK, "coverage.coverage_name", "Armor Self I".into());
    run.click(TANK, "coverage.coverage_add");
    run.advance(0.5);
    assert!(run.ui_dump().contains("0/1 ready"));
    coverage_row(&mut run, 1);
    run.click(TANK, "coverage.coverage_optional");
    run.advance(1.5);
    assert!(run.ui_dump().contains("0/0 ready"), "{}", run.ui_dump());
    assert_eq!(asks_for_buffs(&run), 0);
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_buff_with_different_families_under_one_name_needs_a_spell_id() {
    let blank = PluginRun::new().with_buffs_for_others(&[
        (30127, "Guidance Other I", 4),
        (30128, "Guidance Other I", 4),
    ]);
    let mut run = super::tank::tank_in(blank, &Default::default(), vec![buffbot_at(2.)]);
    run.select(BUD);
    run.type_line("/tank buffbot set");
    run.type_line("/tank buffbot require Guidance Other I");
    run.type_line("/tank buffbot status");
    let printed = run.printed().join("\n");
    assert!(
        printed.contains("0/0 ready") && printed.contains("30127 or 30128"),
        "{printed}"
    );
    run.type_line("/tank buffbot require 30128");
    run.receive_buff(BUD, 30127, 1800.);
    run.type_line("/tank buffbot status");
    assert!(run.printed().join("\n").contains("0/1 ready"));
    run.receive_buff(BUD, 30128, 1800.);
    run.type_line("/tank buffbot status");
    assert!(run.printed().join("\n").contains("1/1 ready"));
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_server_applied_short_buff_sets_its_own_renewal_time_without_teaching_unrequested_spells() {
    let mut run = with_buffbot(2.);
    run.type_line("/tank set BuffbotQuietSeconds 5");
    run.type_line("/tank buffbot require Might of the Lugians");
    run.type_line("/tank start");
    wait_for_request(&mut run, 1, 12);
    run.receive_buff(SCRIPTED_PLAYER, 1133, 180.);
    run.receive_buff(SCRIPTED_PLAYER, 2087, 180.);
    run.advance(15.);
    run.type_line("/tank buffbot status");
    let printed = run.printed().join("\n");
    assert!(
        printed.contains("1/1 ready") && printed.contains("Rebuff in 1m"),
        "{printed}"
    );
    assert!(
        logged(&run, "required buffs are active; 0 buffs landed"),
        "{:?}",
        run.console(TANK)
    );
    run.receive_buff(SCRIPTED_PLAYER, 2087, 98.);
    run.advance(5.);
    assert_eq!(asks_for_buffs(&run), 1);
    run.receive_buff(SCRIPTED_PLAYER, 2087, 85.);
    wait_for_request(&mut run, 2, 6);
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_buff_coming_due_during_a_long_rest_moves_the_rest_to_the_bot_when_safe() {
    let mut run = with_buffbot(20.);
    run.type_line("/tank set EnableCombat true");
    run.type_line("/tank set BuffbotQuietSeconds 5");
    buff_lands(&mut run, 1133, 1800.);
    run.type_line("/tank buffbot learn");
    run.set_vitals((63, 100), (100, 100), (100, 100));
    run.type_line("/tank start");
    until(&mut run, "resting at", 5.);
    assert_eq!(asks_for_buffs(&run), 0);
    buff_lands(&mut run, 1133, 250.);
    until(
        &mut run,
        "buffbot trip to Bud (Armor Self I has 4 min left)",
        5.,
    );
    wait_for_request(&mut run, 1, 20);
    buff_lands(&mut run, 1133, 1800.);
    until(&mut run, "buffed by Bud; 1 buff", 12.);
    run.advance(10.);
    let from_here = |run: &PluginRun| (run.player_place().unwrap().1 - START_EW) * 240.;
    assert!(
        (from_here(&run) - 20.).abs() <= 5.,
        "{:?}",
        run.console(TANK)
    );
    run.set_vitals((81, 100), (100, 100), (100, 100));
    until(&mut run, "buffbot trip: buffed by Bud", 20.);
    assert!(from_here(&run).abs() <= 10.);
    assert_eq!(asks_for_buffs(&run), 1);
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn visit_reports_separate_the_promised_count_fresh_effects_and_earlier_coverage() {
    use dereth_plugin_host::PluginFiles;
    let (mut run, mut files) = tank(vec![buffbot_at(2.)]);
    run.select(BUD);
    run.type_line("/tank buffbot set");
    for spell in [1133, 2215, 2] {
        buff_lands(&mut run, spell, 1800.);
    }
    run.type_line("/tank buffbot learn");
    remove_buff(&mut run, 2215);
    buff_lands(&mut run, 1133, 50.);
    run.type_line("/tank monitor on");
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank set BuffbotQuietSeconds 10");
    run.type_line("/tank start");
    wait_for_request(&mut run, 1, 12);
    bud_says(&mut run, "Buffing you now: PRIVATE, 3 spells.");
    buff_lands(&mut run, 1133, 1800.);
    run.advance(3.);
    let path = files
        .list(TANK)
        .into_iter()
        .find(|p| p.starts_with("monitor/"))
        .unwrap();
    let mut report = || -> serde_json::Value {
        serde_json::from_slice(&files.read(TANK, &path).unwrap()).unwrap()
    };
    let partial = report();
    assert_eq!(partial["buff_announced"], 3, "{partial}");
    assert_eq!(partial["buff_landed"], 1);
    assert_eq!(partial["buff_kept"], 1);
    assert_eq!(partial["buff_other"], 0);
    assert_eq!(partial["buff_ready"], 2);
    assert!(!partial.to_string().contains("PRIVATE"));
    run.receive_buff(SCRIPTED_PLAYER, 2215, 1800.);
    run.advance(3.);
    let covered = report();
    assert_eq!(covered["buff_landed"], 1);
    assert_eq!(covered["buff_kept"], 1);
    assert_eq!(covered["buff_other"], 1);
    assert_eq!(covered["buff_ready"], 3);
    run.type_line("/tank buffbot status");
    let text = run.printed().join("\n");
    assert!(
        text.contains("3 announced")
            && text.contains("1 landed")
            && text.contains("1 already active"),
        "{text}"
    );
    run.advance(15.);
    let done = report();
    for field in ["buff_announced", "buff_landed", "buff_kept", "buff_other"] {
        assert!(done.get(field).is_none(), "{field} {done}");
    }
    let receipt = done["last_trip"].as_str().unwrap();
    assert!(
        receipt.contains("1 already active")
            && receipt.contains("3 announced")
            && receipt.contains("1 landed"),
        "{receipt}"
    );
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn the_hunter_can_require_a_full_server_applied_set_at_once_and_wait_for_every_family() {
    for ui in [false, true] {
        let mut run = with_buffbot(2.);
        run.type_line("/tank set BuffbotQuietSeconds 5");
        run.receive_buff(SCRIPTED_PLAYER, 1133, 1800.);
        run.receive_buff(SCRIPTED_PLAYER, 2215, 1800.);
        run.receive_buff(SCRIPTED_PLAYER, 23, 1800.);
        run.advance(0.5);
        if ui {
            run.click(TANK, "main.setup");
            run.click(TANK, "setup.buffbot_status");
            run.click(TANK, "coverage.coverage_active");
            run.advance(0.5);
            assert!(run.ui_dump().contains("Require 2 active"));
            run.click(TANK, "coverage.coverage_all");
        } else {
            run.type_line("/tank buffbot require active");
        }
        run.type_line("/tank buffbot status");
        let text = run.printed().join("\n");
        assert!(
            text.contains("2/2 ready")
                && text.contains("Armor Self I")
                && text.contains("Blade Protection Self I")
                && !text.contains("Imperil Other I"),
            "{text}"
        );
        remove_buff(&mut run, 1133);
        remove_buff(&mut run, 2215);
        run.type_line("/tank start");
        wait_for_request(&mut run, 1, 10);
        run.receive_buff(SCRIPTED_PLAYER, 2215, 1800.);
        bud_says(&mut run, "Done: 1 buff.");
        run.advance(8.);
        assert!(!logged(&run, "buffbot trip: required buffs are active"));
        run.receive_buff(SCRIPTED_PLAYER, 1133, 1800.);
        until(&mut run, "required buffs are active; 0 buffs landed", 12.);
        assert_eq!(asks_for_buffs(&run), 1);
        no_errors(&run);
    }
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn requiring_active_buffs_keeps_a_missing_rank_requirement_and_uses_the_set_again_after_login() {
    let mut run = with_buffbot(2.);
    run.type_line("/tank buffbot require 2087");
    run.receive_buff(SCRIPTED_PLAYER, 1133, 1800.);
    run.advance(0.5);
    run.type_line("/tank buffbot require active");
    run.type_line("/tank buffbot require active");
    run.scripted_logout();
    run.scripted_world("Tester", vec![]);
    run.advance(0.5);
    run.receive_buff(SCRIPTED_PLAYER, 1133, 1800.);
    run.advance(0.5);
    let before = run.printed().len();
    run.type_line("/tank buffbot status");
    let text = run.printed()[before..].join("\n");
    assert!(
        text.contains("1/2 ready")
            && text.contains("Might of the Lugians (7+)")
            && text.contains("Armor Self I"),
        "{text}"
    );
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_buff_that_lands_after_the_player_reviews_the_active_list_needs_another_look() {
    let mut run = with_buffbot(2.);
    run.receive_buff(SCRIPTED_PLAYER, 1133, 1800.);
    run.click(TANK, "main.setup");
    run.click(TANK, "setup.buffbot_status");
    run.click(TANK, "coverage.coverage_active");
    run.advance(0.25);
    assert!(run.ui_dump().contains("Require 1 active"));
    run.receive_buff(SCRIPTED_PLAYER, 2215, 1800.);
    run.click(TANK, "coverage.coverage_all");
    run.advance(0.2);
    let view = run.ui_dump();
    assert!(
        view.contains("Require 2 active") && view.contains("Check the list again."),
        "{:?}",
        run.console(TANK)
    );
    run.click(TANK, "coverage.coverage_all");
    run.type_line("/tank buffbot status");
    assert!(run.printed().join("\n").contains("2/2 ready"));
    no_errors(&run);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_permanent_item_cannot_hide_a_timed_buff_from_the_active_list_or_its_rank_choice() {
    for how in ["command", "all", "one", "rank", "expired"] {
        let mut run = with_buffbot(2.);
        run.receive_buff(0x8000_0024, 1, -1.);
        run.receive_buff(0x8000_0024, 1133, -1.);
        run.receive_buff(SCRIPTED_PLAYER, 2087, 1800.);
        run.advance(0.5);
        if how == "command" {
            run.type_line("/tank buffbot require active");
        } else {
            run.click(TANK, "main.setup");
            run.click(TANK, "setup.buffbot_status");
            run.click(TANK, "coverage.coverage_active");
            run.advance(0.5);
            let view = run.ui_dump();
            assert!(
                view.contains("Require 1 active") && view.contains("Might of the Lugians"),
                "{how} {view}"
            );
            coverage_row(&mut run, 1);
            if how == "expired" {
                remove_buff(&mut run, 2087);
            }
            run.click(
                TANK,
                match how {
                    "all" => "coverage.coverage_all",
                    "rank" => "coverage.coverage_rank",
                    _ => "coverage.coverage_require",
                },
            );
        }
        run.type_line("/tank buffbot status");
        let text = run.printed().join("\n");
        if how == "expired" {
            assert!(!text.contains("1/1 ready"), "{how} {text}");
        } else {
            assert!(
                text.contains("1/1 ready")
                    && text.contains("Might of the Lugians")
                    && !text.contains("Armor Self I"),
                "{how} {text}"
            );
            remove_buff(&mut run, 2087);
            run.advance(0.5);
            let before = run.printed().len();
            run.type_line("/tank buffbot status");
            let status = run.printed()[before..].join("\n");
            if how == "rank" {
                assert!(
                    status.contains("0/1 ready") && status.contains("weak"),
                    "{how} {status}"
                );
            } else {
                assert!(status.contains("1/1 ready"), "{how} {status}");
                remove_buff(&mut run, 1);
            }
            run.type_line("/tank start");
            wait_for_request(&mut run, 1, 12);
        }
        no_errors(&run);
    }
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn requiring_the_active_ranks_remembers_the_strongest_timed_spell_and_leaves_optional_families_alone(
) {
    for how in ["command", "popout", "existing", "optional", "changed"] {
        let mut run = with_buffbot(2.);
        if how == "optional" {
            buff_lands(&mut run, 1133, 1800.);
            buff_lands(&mut run, 2215, 1800.);
            run.type_line("/tank buffbot learn");
            run.click(TANK, "main.setup");
            run.click(TANK, "setup.buffbot_status");
            run.advance(0.5);
            coverage_row(&mut run, 2);
            run.click(TANK, "coverage.coverage_optional");
        }
        run.receive_buff(SCRIPTED_PLAYER, 1, 7200.);
        run.receive_buff(SCRIPTED_PLAYER, 2087, 1800.);
        run.receive_buff(SCRIPTED_PLAYER, 1133, 1800.);
        run.advance(0.5);
        if how == "existing" {
            run.type_line("/tank buffbot require active");
        }
        if matches!(how, "popout" | "changed" | "existing") {
            run.click(TANK, "main.setup");
            run.click(TANK, "setup.buffbot_status");
            run.click(TANK, "coverage.coverage_active");
            run.advance(0.25);
            assert!(run.ui_dump().contains("With ranks"), "{how}");
            if how == "changed" {
                remove_buff(&mut run, 2087);
            }
            run.click(TANK, "coverage.coverage_rank");
            if how == "changed" {
                assert!(
                    run.ui_dump().contains("Check the list again."),
                    "{:?}",
                    run.console(TANK)
                );
                run.type_line("/tank buffbot status");
                assert!(!run.printed().join("\n").contains("2/2 ready"));
                no_errors(&run);
                continue;
            }
        } else {
            run.type_line("/tank buffbot require active ranks");
        }
        run.type_line("/tank buffbot status");
        let ready = run.printed().join("\n");
        assert!(
            ready.contains("2/2 ready") && ready.contains("Might of the Lugians (7+)"),
            "{how} {ready}"
        );
        run.scripted_logout();
        run.scripted_world("Tester", vec![]);
        run.advance(0.5);
        run.receive_buff(SCRIPTED_PLAYER, 1, 7200.);
        run.receive_buff(SCRIPTED_PLAYER, 1133, 1800.);
        // A second import from an incomplete renewal cannot lower the floor.
        run.type_line("/tank buffbot require active ranks");
        let before = run.printed().len();
        run.type_line("/tank buffbot status");
        let weaker = run.printed()[before..].join("\n");
        assert!(
            weaker.contains("1/2 ready")
                && weaker.contains("weak")
                && weaker.contains("Might of the Lugians (7+)"),
            "{how} {weaker}"
        );
        no_errors(&run);
    }
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_failed_manual_visit_delays_the_next_request_without_waiving_hunt_requirements() {
    for case in ["late", "retry", "optional"] {
        let mut run = with_buffbot(2.0);
        run.type_line("/tank set BuffbotRetryMinutes 2");
        buff_lands(&mut run, 1133, 1800.0);
        buff_lands(&mut run, 2215, 1800.0);
        run.type_line("/tank buffbot learn");
        buff_lands(&mut run, 1133, 70.0);
        run.type_line("/tank buffbot");
        wait_for_request(&mut run, 1, 10);
        bud_says(&mut run, "Please ask again later.");
        until(&mut run, "the buffbot trip is done", 10.0);
        if case == "optional" {
            run.type_line("/tank set WaitForBuffs false");
        }
        run.type_line("/tank hunt 42.2N 34.4E");
        run.advance(50.0);
        assert_eq!(asks_for_buffs(&run), 1, "{case}: {:?}", run.sent());
        assert_eq!(
            logged(&run, "travelling to 42.2N 34.4E"),
            case == "optional",
            "{case}: {:?}",
            run.console(TANK)
        );
        if case != "optional" {
            assert!((run.player_place().unwrap().1 - START_EW).abs() * 240.0 < 5.0);
            if case == "retry" {
                run.advance(55.0);
                assert_eq!(asks_for_buffs(&run), 1);
                wait_for_request(&mut run, 2, 25);
            }
            buff_lands(&mut run, 1133, 1800.0);
        }
        until(&mut run, "hunting at 42.2N 34.4E", 80.0);
        assert_eq!(asks_for_buffs(&run), if case == "retry" { 2 } else { 1 });
        no_errors(&run);
    }
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_larger_buff_order_with_an_observed_cast_survives_an_interrupted_visit() {
    for case in ["logout", "stop", "later", "unconfirmed", "locked"] {
        let mut run = with_buffbot(2.0);
        buff_lands(&mut run, 1133, 1800.0);
        run.type_line("/tank buffbot learn");
        if case == "locked" {
            run.click(TANK, "main.setup");
            run.click(TANK, "setup.buffbot_status");
            run.click(TANK, "coverage.coverage_mode");
        }
        buff_lands(&mut run, 1133, 90.0);
        run.type_line("/tank start");
        wait_for_request(&mut run, 1, 10);
        let later = case == "later";
        let count = if later { 3 } else { 2 };
        bud_says(
            &mut run,
            &format!("Buffing you now: buffs, {count} spells."),
        );
        if case != "unconfirmed" {
            buff_lands(&mut run, 1133, 1800.0);
        }
        run.advance(2.0);
        if later {
            buff_lands(&mut run, 2215, 1800.0);
            run.advance(1.0);
        }
        if case == "stop" {
            run.type_line("/tank stop");
        } else {
            run.scripted_logout();
            run.scripted_world("Tester", vec![buffbot_at(2.0)]);
            run.advance(1.0);
            buff_lands(&mut run, 1133, 1800.0);
        }
        if later {
            buff_lands(&mut run, 2215, 1800.0);
        }
        let missing = matches!(case, "logout" | "stop" | "later");
        let before = run.printed().len();
        run.type_line("/tank buffbot status");
        let text = run.printed()[before..].join("\n");
        assert!(
            text.contains(if later {
                "2/3 ready"
            } else if missing {
                "1/2 ready"
            } else {
                "1/1 ready"
            }),
            "{case}: {text}"
        );
        let asked = asks_for_buffs(&run);
        run.type_line("/tank hunt 42.2N 34.4E");
        run.advance(8.0);
        assert_eq!(
            asks_for_buffs(&run),
            asked + usize::from(missing),
            "{case}: {:?}",
            run.console(TANK)
        );
        assert_eq!(logged(&run, "travelling to 42.2N 34.4E"), !missing);
        if missing {
            buff_lands(&mut run, if later { 2 } else { 2215 }, 1800.0);
            until(&mut run, "hunting at 42.2N 34.4E", 80.0);
        }
        no_errors(&run);
    }
}
