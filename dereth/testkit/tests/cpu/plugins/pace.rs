//! When a plugin's actions go out: the quick ones (appraisals, selections, answers) on the frame
//! they are asked for, past anything still awaiting its answer, and the ones the server holds the
//! character busy for one at a time; each settled once, when its own answer comes.

use dereth_plugin_host::Package;
use dereth_rules::slots::loc;
use dereth_rules::weenie::{bitfield, item_type};
use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::plugins::{
    PluginRun, ScriptedObject, FRAME_RATE, SCRIPTED_LATENCY, SCRIPTED_PICKUP,
    SCRIPTED_PICKUP_IN_STANCE, SCRIPTED_PLAYER, SCRIPTED_STANCE,
};

dereth_testkit::scenarios! {
    scenario_a_plugins_appraisals_go_out_together_and_hold_up_no_cast => a_plugins_appraisals_go_out_together_and_hold_up_no_cast ["plugins.actions.a-plugins-appraisals-go-out-together-and-hold-up-no-cast"],
    scenario_actions_the_server_is_busy_with_go_one_at_a_time => actions_the_server_is_busy_with_go_one_at_a_time ["plugins.actions.actions-the-server-is-busy-with-go-one-at-a-time"],
    scenario_actions_out_together_each_settle_once_as_their_answers_come => actions_out_together_each_settle_once_as_their_answers_come ["plugins.actions.actions-out-together-each-settle-once-as-their-answers-come"],
    scenario_a_plugins_selection_waits_for_what_goes_at_the_selection => a_plugins_selection_waits_for_what_goes_at_the_selection ["plugins.actions.a-plugins-selection-waits-for-what-goes-at-the-selection"],
    scenario_a_cast_behind_a_pickup_waits_for_the_pickup_to_end => a_cast_behind_a_pickup_waits_for_the_pickup_to_end ["plugins.actions.a-cast-behind-a-pickup-waits-for-the-characters-pickup-to-end"],
    scenario_a_second_pickup_waits_for_the_first_to_end => a_second_pickup_waits_for_the_first_to_end ["plugins.actions.a-second-pickup-waits-for-the-characters-first-pickup-to-end"],
    scenario_an_appraisal_during_a_pickup_goes_at_once => an_appraisal_during_a_pickup_goes_at_once ["plugins.actions.an-appraisal-during-a-pickup-goes-at-once"],
    scenario_a_cast_behind_a_pickup_in_the_magic_stance_goes_when_the_server_lets_go => a_cast_behind_a_pickup_in_the_magic_stance_goes_when_the_server_lets_go ["plugins.actions.a-cast-behind-a-pickup-in-a-stance-goes-when-the-server-lets-the-character-go"],
    scenario_with_no_body_a_cast_behind_a_pickup_goes_when_the_item_arrives => with_no_body_a_cast_behind_a_pickup_goes_when_the_item_arrives ["plugins.actions.with-no-body-a-cast-behind-a-pickup-goes-when-the-item-arrives"],
    scenario_the_character_reads_animating_while_a_stance_change_or_a_pickup_plays => the_character_reads_animating_while_a_stance_change_or_a_pickup_plays ["plugins.player.the-character-reads-animating-while-a-motion-it-was-given-plays"],
}

const CORPSE: u32 = 0x8000_0F01;
const DRUDGE: u32 = 0x8000_0F02;
const WAND: u32 = 0x8000_0F03;
const BREAD: u32 = 0x8000_0F04;
const APPLE: u32 = 0x8000_0F05;
/// A second monster, beside the first.
const LURKER: u32 = 0x8000_0F06;
/// The corpse's items.
const LOOT: [u32; 5] = [
    0x8000_0F11,
    0x8000_0F12,
    0x8000_0F13,
    0x8000_0F14,
    0x8000_0F15,
];
/// An object the server knows nothing of: its appraisal is never answered.
const UNKNOWN: u32 = 0x8000_0FFF;
const BOLT: u32 = 4001;

/// A plugin whose commands ask for actions together in one entry, each printed as it settles.
fn main_lua() -> String {
    let [a, b, c, d, e] = LOOT;
    format!(
        r#"
local function act_on(name, p)
	task.spawn(function()
		print(name, pawait(p))
	end)
end
commands.add("ready", "", function()
	task.spawn(function()
		await(items.wield({WAND}))
		await(combat.set_mode("combat"))
		print("ready")
	end)
end)
commands.add("open", "", function() act_on("open", act.use({CORPSE})) end)
commands.add("look", "", function()
	for i, id in ipairs({{ {a}, {b}, {c}, {d}, {e} }}) do
		act_on("look" .. i, act.appraise(id))
	end
end)
commands.add("look_and_cast", "", function()
	act_on("look", act.appraise({a}))
	act_on("cast", magic.cast({BOLT}, {DRUDGE}))
end)
commands.add("take_and_cast", "", function()
	act_on("take", items.move({b}))
	act_on("cast", magic.cast({BOLT}, {DRUDGE}))
end)
commands.add("eat", "", function()
	act_on("bread", act.use({BREAD}))
	act_on("apple", act.use({APPLE}))
end)
commands.add("shoot", "", function()
	act_on("shot", combat.attack({DRUDGE}, {{ power = 0.5 }}))
	act_on("select lurker", act.select({LURKER}))
end)
commands.add("cease", "", function() combat.stop() end)
commands.add("fight", "", function()
	task.spawn(function()
		await(combat.set_mode("combat"))
		act_on("attack", combat.attack({DRUDGE}, {{ power = 1.0 }}))
		act_on("select lurker", act.select({LURKER}))
	end)
end)
commands.add("take", "", function() act_on("take", items.move({e})) end)
commands.add("take_two", "", function()
	act_on("first", items.move({c}))
	act_on("second", items.move({d}))
end)
commands.add("look_a", "", function() act_on("look a", act.appraise({a})) end)
commands.add("look_b", "", function() act_on("look b", act.appraise({b})) end)
commands.add("take_and_zap", "", function()
	act_on("take", items.move({d}))
	act_on("zap", magic.cast({BOLT}))
	act_on("select corpse", act.select({CORPSE}))
end)
-- Each change of whether the character is animating, on the frame clock, from the frame it is
-- typed on.
commands.add("watch", "", function()
	local last = nil
	on("frame.facts", function()
		local now = game.player.animating
		if now ~= last then
			last = now
			print("animating", tostring(now), string.format("%.4f", os.clock()))
		end
	end)
end)
commands.add("answers", "", function()
	act_on("unknown", act.appraise({UNKNOWN}))
	act_on("known", act.appraise({c}))
	act_on("select drudge", act.select({DRUDGE}))
	act_on("select corpse", act.select({CORPSE}))
end)
"#
    )
}

fn package() -> Package {
    Package {
        origin: "pace".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.pace\"\nname = \"Pace\"\nversion = \"1.0.0\"\napi = \"0.7\"\n\n\
                  [permissions]\n\"act.interactive\" = \"Acts when typed to.\"\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), main_lua().into_bytes()),
        ]
        .into(),
    }
}

/// A scripted world with a drudge to cast at, its corpse holding five items, a wand to cast with
/// and two things to eat; the plugin loaded.
fn run() -> PluginRun {
    run_on(PluginRun::new())
}

/// [`run`]'s world, its server playing the character's pickups ([`PluginRun::with_pickup_motion`]).
fn run_with_pickups() -> PluginRun {
    run_on(PluginRun::new().with_pickup_motion())
}

fn run_on(run: PluginRun) -> PluginRun {
    let mut run = run.with_creature_spells(&[(BOLT, "Frost Bolt I")]);
    run.load(package());
    let held = |id: u32, name: &str, obj_type: u32| ScriptedObject {
        id,
        name: name.into(),
        obj_type,
        container: Some(SCRIPTED_PLAYER),
        ..ScriptedObject::default()
    };
    let mut objects = vec![
        ScriptedObject {
            id: DRUDGE,
            name: "Drudge Skulker".into(),
            obj_type: item_type::CREATURE,
            bitfield: bitfield::ATTACKABLE,
            place: Some((42.2, 33.85)),
            ..ScriptedObject::default()
        },
        ScriptedObject {
            id: LURKER,
            name: "Drudge Lurker".into(),
            obj_type: item_type::CREATURE,
            bitfield: bitfield::ATTACKABLE,
            place: Some((42.21, 33.85)),
            ..ScriptedObject::default()
        },
        ScriptedObject {
            id: CORPSE,
            name: "Corpse of Drudge Skulker".into(),
            obj_type: item_type::CONTAINER,
            bitfield: bitfield::CORPSE | bitfield::OPENABLE,
            place: Some((42.2, 33.80001)),
            ..ScriptedObject::default()
        },
        ScriptedObject {
            locations: Some(loc::HELD),
            ..held(WAND, "Wand", item_type::CASTER)
        },
        held(BREAD, "Bread", item_type::FOOD),
        held(APPLE, "Apple", item_type::FOOD),
    ];
    for (i, id) in LOOT.into_iter().enumerate() {
        objects.push(ScriptedObject {
            id,
            name: format!("Gem {i}"),
            obj_type: item_type::GEM,
            container: Some(CORPSE),
            value: 50,
            ..ScriptedObject::default()
        });
    }
    run.scripted_world("Tester", objects);
    run.advance(0.5);
    run
}

/// The requests the client sent in one frame: the frame a typed line is taken in, or, with none,
/// the next frame of the run's clock.
fn sends(run: &mut PluginRun, line: Option<&str>) -> Vec<String> {
    let before = run.sent().len();
    match line {
        Some(line) => run.type_line(line),
        // One frame on: a hair more than a frame's time, so rounding never makes it none.
        None => run.advance(1.0 / FRAME_RATE + 1e-9),
    }
    run.sent()[before..].to_vec()
}

/// The corpse opened and the wand taken up in the magic stance.
fn ready(run: &mut PluginRun) {
    run.type_line("/open");
    run.advance(1.0);
    run.type_line("/ready");
    run.advance(3.0);
    let console = run.console("test.pace");
    assert!(
        console.iter().any(|l| l == "open\ttrue\tnil") && console.iter().any(|l| l == "ready"),
        "{console:#?}"
    );
}

/// Five appraisals asked for in one entry all go out in the frame they were asked in, as the
/// client sends a corpse's appraisals together; and a cast asked for after an appraisal goes out
/// with it rather than waiting for its answer.
fn a_plugins_appraisals_go_out_together_and_hold_up_no_cast() {
    let mut run = run();
    ready(&mut run);
    let frame = sends(&mut run, Some("/look"));
    let appraisals: Vec<&String> = frame.iter().filter(|l| l.starts_with("appraise")).collect();
    assert_eq!(
        appraisals,
        LOOT.map(|id| format!("appraise {id:#x}"))
            .iter()
            .collect::<Vec<_>>(),
        "all five in the one frame: {frame:#?}"
    );
    // Past the plugin's five appraisals a second.
    run.advance(2.0);
    let frame = sends(&mut run, Some("/look_and_cast"));
    assert!(
        frame.contains(&format!("appraise {:#x}", LOOT[0]))
            && frame.contains(&format!("cast {BOLT} {DRUDGE:#x}")),
        "the cast goes with the appraisal: {frame:#?}"
    );
    run.advance(1.0);
    let console = run.console("test.pace");
    for name in ["look1", "look2", "look3", "look4", "look5", "look", "cast"] {
        let lines: Vec<&String> = console
            .iter()
            .filter(|l| l.starts_with(&format!("{name}\t")))
            .collect();
        assert!(
            lines.len() == 1 && lines[0].starts_with(&format!("{name}\ttrue\t")),
            "{name} settled once, and well: {console:#?}"
        );
    }
    note_asserted("plugins.actions.a-plugins-appraisals-go-out-together-and-hold-up-no-cast");
}

/// Actions the server holds the character busy for go one at a time: a second use waits until the
/// first is answered, and a cast asked for while an item is being taken from a corpse waits until
/// the item has arrived (the server refuses a cast while it picks something up).
fn actions_the_server_is_busy_with_go_one_at_a_time() {
    let mut run = run();
    ready(&mut run);
    let first = sends(&mut run, Some("/eat"));
    assert!(
        first.contains(&format!("use {BREAD:#x}")) && !first.contains(&format!("use {APPLE:#x}")),
        "the first use alone: {first:#?}"
    );
    let mut later = Vec::new();
    for _ in 0..60 {
        let frame = sends(&mut run, None);
        if frame.contains(&format!("use {APPLE:#x}")) {
            let console = run.console("test.pace");
            assert!(
                console.iter().any(|l| l == "bread\ttrue\tnil"),
                "the second use goes after the first is answered: {console:#?}"
            );
            later = frame;
            break;
        }
    }
    assert!(
        !later.is_empty(),
        "the second use went out: {:#?}",
        run.sent()
    );
    run.advance(1.0);

    let taken = sends(&mut run, Some("/take_and_cast"));
    let cast = format!("cast {BOLT} {DRUDGE:#x}");
    assert!(
        taken
            .iter()
            .any(|l| l.starts_with(&format!("put_item_in_container {:#x}", LOOT[1])))
            && !taken.contains(&cast),
        "the take alone: {taken:#?}"
    );
    let mut cast_sent = false;
    for _ in 0..60 {
        let frame = sends(&mut run, None);
        if frame.contains(&cast) {
            let console = run.console("test.pace");
            assert!(
                console.iter().any(|l| l == "take\ttrue\tnil"),
                "the cast goes after the item arrived: {console:#?}"
            );
            cast_sent = true;
            break;
        }
    }
    assert!(cast_sent, "the cast went out: {:#?}", run.sent());
    run.advance(1.0);
    let console = run.console("test.pace");
    for line in [
        "bread\ttrue\tnil",
        "apple\ttrue\tnil",
        "take\ttrue\tnil",
        "cast\ttrue\tnil",
    ] {
        assert_eq!(
            console.iter().filter(|l| *l == line).count(),
            1,
            "{line} once: {console:#?}"
        );
    }
    note_asserted("plugins.actions.actions-the-server-is-busy-with-go-one-at-a-time");
}

/// Actions out together each settle once, as their own answers come: an appraisal the server
/// never answers times out without holding up the one asked for after it, which settles first;
/// two selections asked for together both settle, the second once the first is done.
fn actions_out_together_each_settle_once_as_their_answers_come() {
    let mut run = run();
    ready(&mut run);
    let frame = sends(&mut run, Some("/answers"));
    assert!(
        frame.contains(&format!("appraise {UNKNOWN:#x}"))
            && frame.contains(&format!("appraise {:#x}", LOOT[2])),
        "both appraisals out at once: {frame:#?}"
    );
    run.advance(8.0);
    let console = run.console("test.pace");
    let settled: Vec<&String> = console
        .iter()
        .filter(|l| {
            ["unknown", "known", "select drudge", "select corpse"]
                .iter()
                .any(|n| l.starts_with(&format!("{n}\t")))
        })
        .collect();
    let known = settled
        .iter()
        .position(|l| l.starts_with("known\ttrue\t"))
        .unwrap_or_else(|| panic!("the known object's appraisal settled: {console:#?}"));
    let unknown = settled
        .iter()
        .position(|l| *l == "unknown\tfalse\ttimeout")
        .unwrap_or_else(|| panic!("the unanswered appraisal timed out: {console:#?}"));
    assert!(known < unknown, "settled as answered: {settled:#?}");
    assert!(
        settled.contains(&&"select drudge\ttrue\tnil".to_owned())
            && settled.contains(&&"select corpse\ttrue\tnil".to_owned()),
        "both selections settled: {settled:#?}"
    );
    assert_eq!(settled.len(), 4, "each settled once: {settled:#?}");
    note_asserted("plugins.actions.actions-out-together-each-settle-once-as-their-answers-come");
}

/// Behaviour: plugins.actions.a-plugins-selection-waits-for-what-goes-at-the-selection
#[test]
fn a_shot_waits_briefly_for_the_missile_stance_before_it_takes_the_selection() {
    use dereth_client_model::combat::{CombatMode, MISSILE_READY_STYLES, MOTION_READY};
    for case in ["moving", "changing stance", "stopped", "not ready", "gone"] {
        let mut run = run();
        let stance = &mut run.world_mut().combat;
        stance.combat_mode = CombatMode::Missile;
        if case == "changing stance" {
            stance.current_style = 0;
        } else {
            stance.current_style = MISSILE_READY_STYLES[0];
            stance.forward_command = 0;
        }
        run.type_line("/shoot");
        run.advance(0.2);
        let console = run.console("test.pace");
        assert!(
            settled(&console, "shot").is_empty() && settled(&console, "select lurker").is_empty(),
            "{case} {console:?} {:?}",
            run.sent()
        );
        match case {
            "stopped" => run.type_line("/cease"),
            "gone" => run.remove(DRUDGE),
            _ => {}
        }
        if case != "not ready" {
            let stance = &mut run.world_mut().combat;
            stance.current_style = MISSILE_READY_STYLES[0];
            stance.forward_command = MOTION_READY;
        }
        run.advance(3.0);
        let console = run.console("test.pace");
        let shots = settled(&console, "shot");
        assert_eq!(shots.len(), 1, "{case} {console:?} {:?}", run.sent());
        let expected = match case {
            "stopped" => "shot\tfalse\tstopped",
            "not ready" => "shot\tfalse\trefused by the client",
            "gone" => "shot\tfalse\ttarget_gone",
            _ => "shot\ttrue\t",
        };
        assert!(
            shots[0].starts_with(expected),
            "{case} {console:?} {:?}",
            run.sent()
        );
        assert_eq!(
            run.sent()
                .iter()
                .filter(|s| s.starts_with("missile_attack"))
                .count(),
            usize::from(matches!(case, "moving" | "changing stance")),
            "{case} {:?}",
            run.sent()
        );
        assert_eq!(
            settled(&console, "select lurker").len(),
            1,
            "{case} {console:?}"
        );
    }
}

/// The lines the plugin printed for `name`'s settling.
fn settled<'a>(console: &'a [String], name: &str) -> Vec<&'a String> {
    console
        .iter()
        .filter(|l| l.starts_with(&format!("{name}\t")))
        .collect()
}

/// A selection a plugin asks for after an action that goes at whatever is selected waits for it,
/// so the action is never turned at something else: while the plugin's own attack is out, its
/// selection of another monster stays unmade, and is made once the attack is answered; behind a
/// cast that names no target and waits its turn (an item being taken from a corpse), the
/// selection waits until the cast has gone, at what was selected when it was asked for.
fn a_plugins_selection_waits_for_what_goes_at_the_selection() {
    let mut run = run();
    run.select(DRUDGE);
    run.type_line("/fight");
    let mut attack_out = false;
    for _ in 0..150 {
        let frame = sends(&mut run, None);
        attack_out |= frame.contains(&format!("melee_attack {DRUDGE:#x}"));
        let console = run.console("test.pace");
        let attack = settled(&console, "attack");
        if attack.is_empty() {
            assert_eq!(
                run.world_mut().selected,
                Some(dereth_primitives::ObjectId(DRUDGE)),
                "the attack's target stays selected while it is out: {console:#?}"
            );
            assert!(
                settled(&console, "select lurker").is_empty(),
                "the selection waits for the attack: {console:#?}"
            );
        } else if !settled(&console, "select lurker").is_empty() {
            break;
        }
    }
    assert!(
        attack_out,
        "the swing went at its target: {:#?}",
        run.sent()
    );
    let console = run.console("test.pace");
    let attack = settled(&console, "attack");
    let select = settled(&console, "select lurker");
    assert!(
        attack.len() == 1 && attack[0].starts_with("attack\ttrue\t"),
        "the attack answered, not turned aside: {console:#?}"
    );
    assert_eq!(
        select,
        [&"select lurker\ttrue\tnil".to_owned()],
        "the selection made once, after: {console:#?}"
    );
    assert_eq!(
        run.world_mut().selected,
        Some(dereth_primitives::ObjectId(LURKER))
    );

    let mut run = self::run();
    ready(&mut run);
    run.select(DRUDGE);
    let taken = sends(&mut run, Some("/take_and_zap"));
    assert!(
        taken
            .iter()
            .any(|l| l.starts_with(&format!("put_item_in_container {:#x}", LOOT[3])))
            && !taken.iter().any(|l| l.starts_with("cast")),
        "the take alone: {taken:#?}"
    );
    let mut zap = Vec::new();
    for _ in 0..60 {
        if run.world_mut().selected != Some(dereth_primitives::ObjectId(DRUDGE)) {
            break;
        }
        zap = sends(&mut run, None)
            .into_iter()
            .filter(|l| l.starts_with("cast"))
            .collect();
        if !zap.is_empty() {
            break;
        }
    }
    assert_eq!(
        zap,
        [format!("cast {BOLT} {DRUDGE:#x}")],
        "the cast goes at what was selected when it was asked for: {:#?}",
        run.console("test.pace")
    );
    run.advance(1.0);
    let console = run.console("test.pace");
    for line in [
        "take\ttrue\tnil",
        "zap\ttrue\tnil",
        "select corpse\ttrue\tnil",
    ] {
        assert_eq!(
            console.iter().filter(|l| *l == line).count(),
            1,
            "{line} once: {console:#?}"
        );
    }
    assert_eq!(
        run.world_mut().selected,
        Some(dereth_primitives::ObjectId(CORPSE))
    );
    note_asserted("plugins.actions.a-plugins-selection-waits-for-what-goes-at-the-selection");
}

/// When, on the run's clock, the action `name` settled and when the request `sent` went out,
/// frame by frame from now until both have happened (or `frames` frames have passed).
fn settled_and_sent(
    run: &mut PluginRun,
    name: &str,
    sent: &str,
    frames: usize,
) -> (Option<f64>, Option<f64>) {
    let (mut settled_at, mut sent_at) = (None, None);
    for _ in 0..frames {
        let frame = sends(run, None);
        if settled_at.is_none() && !settled(&run.console("test.pace"), name).is_empty() {
            settled_at = Some(run.since_entry());
        }
        if sent_at.is_none() && frame.iter().any(|l| l.starts_with(sent)) {
            sent_at = Some(run.since_entry());
        }
        if settled_at.is_some() && sent_at.is_some() {
            break;
        }
    }
    (settled_at, sent_at)
}

/// A cast asked for while an item is taken from a corpse waits until the character has stood up
/// from the pickup, not only until the item has arrived: the server holds the character busy
/// through the pickup's motion and refuses a cast meanwhile, so the cast goes once the motion has
/// ended, and is not refused.
fn a_cast_behind_a_pickup_waits_for_the_pickup_to_end() {
    let mut run = run_with_pickups();
    ready(&mut run);
    let taken = sends(&mut run, Some("/take_and_cast"));
    let cast = format!("cast {BOLT} {DRUDGE:#x}");
    assert!(
        taken
            .iter()
            .any(|l| l.starts_with(&format!("put_item_in_container {:#x}", LOOT[1])))
            && !taken.contains(&cast),
        "the take alone: {taken:#?}"
    );
    let (arrived, cast_at) = settled_and_sent(&mut run, "take", &cast, 150);
    let (Some(arrived), Some(cast_at)) = (arrived, cast_at) else {
        panic!(
            "the item arrived and the cast went out: {:#?} {:#?}",
            run.console("test.pace"),
            run.sent()
        );
    };
    // The character rises for as long as it stooped; a frame's rounding aside.
    assert!(
        cast_at - arrived >= SCRIPTED_PICKUP - 1.0 / FRAME_RATE,
        "the cast waits for the character to stand: the item came at {arrived:.3}, the cast went at {cast_at:.3}"
    );
    run.advance(1.0);
    let console = run.console("test.pace");
    assert_eq!(
        settled(&console, "take"),
        [&"take\ttrue\tnil".to_owned()],
        "{console:#?}"
    );
    assert_eq!(
        settled(&console, "cast"),
        [&"cast\ttrue\tnil".to_owned()],
        "the cast is not refused as too busy: {console:#?}"
    );
    note_asserted("plugins.actions.a-cast-behind-a-pickup-waits-for-the-characters-pickup-to-end");
}

/// A second item taken from a corpse behind the first waits as a cast does: until the character
/// has stood up from the first pickup.
fn a_second_pickup_waits_for_the_first_to_end() {
    let mut run = run_with_pickups();
    ready(&mut run);
    let taken = sends(&mut run, Some("/take_two"));
    let second = format!("put_item_in_container {:#x}", LOOT[3]);
    assert!(
        taken
            .iter()
            .any(|l| l.starts_with(&format!("put_item_in_container {:#x}", LOOT[2])))
            && !taken.iter().any(|l| l.starts_with(&second)),
        "the first take alone: {taken:#?}"
    );
    let (arrived, second_at) = settled_and_sent(&mut run, "first", &second, 150);
    let (Some(arrived), Some(second_at)) = (arrived, second_at) else {
        panic!(
            "the first item arrived and the second take went out: {:#?} {:#?}",
            run.console("test.pace"),
            run.sent()
        );
    };
    assert!(
        second_at - arrived >= SCRIPTED_PICKUP - 1.0 / FRAME_RATE,
        "the second take waits for the character to stand: the first item came at {arrived:.3}, the second take went at {second_at:.3}"
    );
    run.advance(3.0);
    let console = run.console("test.pace");
    for line in ["first\ttrue\tnil", "second\ttrue\tnil"] {
        assert_eq!(
            console.iter().filter(|l| *l == line).count(),
            1,
            "{line} once: {console:#?}"
        );
    }
    note_asserted("plugins.actions.a-second-pickup-waits-for-the-characters-first-pickup-to-end");
}

/// An appraisal asked for during a pickup goes out on the frame it is asked for, while the
/// character stoops and while it rises: the server answers an appraisal whatever the character is
/// busy with.
fn an_appraisal_during_a_pickup_goes_at_once() {
    let mut run = run_with_pickups();
    ready(&mut run);
    let _ = sends(&mut run, Some("/take"));
    // Stooping: halfway to the item.
    run.advance(SCRIPTED_PICKUP / 2.0);
    assert!(
        settled(&run.console("test.pace"), "take").is_empty(),
        "the item has not arrived yet: {:#?}",
        run.console("test.pace")
    );
    let stooping = sends(&mut run, Some("/look_a"));
    assert!(
        stooping.contains(&format!("appraise {:#x}", LOOT[0])),
        "the appraisal goes while the character stoops: {stooping:#?}"
    );
    // Rising: the item has come, and the character is still getting up.
    for _ in 0..60 {
        if !settled(&run.console("test.pace"), "take").is_empty() {
            break;
        }
        let _ = sends(&mut run, None);
    }
    assert_eq!(
        settled(&run.console("test.pace"), "take"),
        [&"take\ttrue\tnil".to_owned()]
    );
    let rising = sends(&mut run, Some("/look_b"));
    assert!(
        rising.contains(&format!("appraise {:#x}", LOOT[1])),
        "the appraisal goes while the character rises: {rising:#?}"
    );
    run.advance(1.0);
    let console = run.console("test.pace");
    for name in ["look a", "look b"] {
        let lines = settled(&console, name);
        assert!(
            lines.len() == 1 && lines[0].starts_with(&format!("{name}\ttrue\t")),
            "{name} settled once, and well: {console:#?}"
        );
    }
    note_asserted("plugins.actions.an-appraisal-during-a-pickup-goes-at-once");
}

/// The item's arrival and the cast's sending behind a take from the corpse, in a run readied in
/// the magic stance.
fn take_and_cast(run: &mut PluginRun) -> (f64, f64) {
    ready(run);
    let cast = format!("cast {BOLT} {DRUDGE:#x}");
    let taken = sends(run, Some("/take_and_cast"));
    assert!(!taken.contains(&cast), "the take alone: {taken:#?}");
    let (arrived, cast_at) = settled_and_sent(run, "take", &cast, 150);
    let (Some(arrived), Some(cast_at)) = (arrived, cast_at) else {
        panic!(
            "the item arrived and the cast went out: {:#?} {:#?}",
            run.console("test.pace"),
            run.sent()
        );
    };
    (arrived, cast_at)
}

/// In the magic stance the character's pickup plays longer than at peace, and the server lets the
/// character go after the item for as long as the pickup plays at peace, whatever the stance: a
/// cast behind the pickup goes then, before the character has stood up, and is not refused.
fn a_cast_behind_a_pickup_in_the_magic_stance_goes_when_the_server_lets_go() {
    let mut run = run_with_pickups();
    let (arrived, cast_at) = take_and_cast(&mut run);
    assert_eq!(
        run.world_mut().combat.combat_mode,
        dereth_client_model::combat::CombatMode::Magic
    );
    let frame = 1.0 / FRAME_RATE;
    assert!(
        cast_at - arrived >= SCRIPTED_PICKUP - frame
            && cast_at - arrived < SCRIPTED_PICKUP_IN_STANCE - frame,
        "the cast goes when the server lets go, before the character stands: the item came at \
         {arrived:.3}, the cast went at {cast_at:.3}"
    );
    run.advance(1.0);
    let console = run.console("test.pace");
    assert_eq!(
        settled(&console, "cast"),
        [&"cast\ttrue\tnil".to_owned()],
        "the cast is not refused as too busy: {console:#?}"
    );
    note_asserted(
        "plugins.actions.a-cast-behind-a-pickup-in-a-stance-goes-when-the-server-lets-the-character-go",
    );
}

/// A client with no body for the character has no motion to read: a cast behind a pickup goes
/// when the item arrives, as it did before the motion was read (and a server still holding the
/// character busy refuses it).
fn with_no_body_a_cast_behind_a_pickup_goes_when_the_item_arrives() {
    let mut run = run_on(PluginRun::new().with_pickup_motion().without_body());
    let (arrived, cast_at) = take_and_cast(&mut run);
    assert!(
        cast_at - arrived < 1.0 / FRAME_RATE,
        "the cast goes on the item's arrival: the item came at {arrived:.3}, the cast went at \
         {cast_at:.3}"
    );
    run.advance(1.0);
    let console = run.console("test.pace");
    assert_eq!(
        settled(&console, "cast"),
        [&"cast\tfalse\tfailed (0x001D)".to_owned()],
        "{console:#?}"
    );
    note_asserted("plugins.actions.with-no-body-a-cast-behind-a-pickup-goes-when-the-item-arrives");
}

/// Each change of whether the character is animating the plugin saw: what it read, and when, on
/// the frame clock.
fn animating_edges(run: &PluginRun) -> Vec<(String, f64)> {
    run.console("test.pace")
        .iter()
        .filter_map(|l| {
            let mut f = l.strip_prefix("animating\t")?.split('\t');
            let read = f.next()?.to_owned();
            let at = f.next()?.parse().ok()?;
            Some((read, at))
        })
        .collect()
}

/// A plugin reads the character as animating while a motion its body was given plays out, and
/// not once it has: the change of stance the client sends plays from the server's answer for as
/// long as the stance takes, and a pickup in the magic stance is played as the character rises
/// with the item, for as long as the pickup plays in that stance. Standing settled, before and
/// between, it reads false.
fn the_character_reads_animating_while_a_stance_change_or_a_pickup_plays() {
    let mut run = run_on(PluginRun::new().with_pickup_motion().with_stance_motion());
    run.type_line("/watch");
    run.advance(0.5);
    // The change of stance: from peace to the magic stance, once the wand is wielded.
    run.type_line("/open");
    run.advance(1.0);
    run.type_line("/ready");
    run.advance(3.0);
    assert!(
        run.console("test.pace").iter().any(|l| l == "ready")
            && run.world_mut().combat.combat_mode == dereth_client_model::combat::CombatMode::Magic,
        "the stance changed after the wield: {:#?}",
        run.console("test.pace")
    );
    // The pickup, in the magic stance.
    let _ = sends(&mut run, Some("/take"));
    run.advance(4.0);
    let console = run.console("test.pace");
    assert!(
        console.iter().any(|l| l == "take\ttrue\tnil"),
        "{console:#?}"
    );

    let edges = animating_edges(&run);
    let reads: Vec<&str> = edges.iter().map(|(r, _)| r.as_str()).collect();
    assert_eq!(
        reads,
        ["false", "true", "false", "true", "false"],
        "settled, the stance change, settled, the pickup's rise, settled: {edges:#?}"
    );
    let frame = 1.0 / FRAME_RATE;
    let stance = edges[2].1 - edges[1].1;
    let rise = edges[4].1 - edges[3].1;
    assert!(
        (stance - SCRIPTED_STANCE).abs() <= frame + 1e-6,
        "the stance change reads animating for as long as it plays: {stance:.4} s"
    );
    assert!(
        (rise - SCRIPTED_PICKUP_IN_STANCE).abs() <= frame + 1e-6,
        "the pickup's rise reads animating for as long as it plays: {rise:.4} s"
    );
    // The stance change was played from the server's answer to it, and the pickup's rise from the
    // item's arrival, one pickup's length in the stance after the stoop began.
    assert!(
        edges[1].1 - edges[0].1 > SCRIPTED_LATENCY,
        "nothing plays before the stance is asked for: {edges:#?}"
    );

    // A client with no body for the character has no motion to read: the same stance change
    // reads settled throughout.
    let mut run = run_on(PluginRun::new().with_stance_motion().without_body());
    run.type_line("/watch");
    run.advance(0.5);
    ready(&mut run);
    let edges = animating_edges(&run);
    assert_eq!(
        edges.iter().map(|(r, _)| r.as_str()).collect::<Vec<_>>(),
        ["false"],
        "{edges:#?}"
    );
    note_asserted("plugins.player.the-character-reads-animating-while-a-motion-it-was-given-plays");
}

/// A shop, a plugin's stock order, and a dagger it may sell. The player's basket starts empty.
fn shopping(coins: i32) -> PluginRun {
    use super::tank_items::{pack, vendor, VENDOR};
    let mut objects = vendor();
    let bread = objects[2].id;
    objects[2].max_stack = None;
    let goods = pack();
    let dagger = goods[0].id;
    objects.extend(goods);
    let mut run = PluginRun::new();
    let mut p = package();
    let code = format!(
        r#"
commands.add("shop_test", "", function() act_on("shop", act.use({VENDOR})) end)
commands.add("buy_test", "", function() act_on("buy", vendor.buy({{{{id={bread},count=2}}}})) end)
commands.add("sell_test", "", function() act_on("sell", vendor.sell({{{dagger}}})) end)
commands.add("close_test", "", function() act_on("close", vendor.close()) end)
"#
    );
    p.files
        .get_mut("main.lua")
        .unwrap()
        .extend_from_slice(code.as_bytes());
    run.load(p);
    run.scripted_world("Tester", objects);
    run.set_coins(coins);
    run.place_player(
        dereth_testkit::plugins::START_NS,
        dereth_testkit::plugins::START_EW + 19.0 / 240.0,
    );
    run.advance(0.5);
    run.type_line("/shop_test");
    run.advance(1.0);
    assert!(
        run.world_mut().shop.is_open(),
        "{:?}",
        run.console("test.pace")
    );
    run
}

/// Behaviour: plugins.actions.actions-the-server-is-busy-with-go-one-at-a-time
#[test]
fn a_plugin_order_can_buy_more_than_one_nonstackable_item() {
    let mut run = shopping(1000);
    run.type_line("/buy_test");
    run.advance(1.0);
    assert_eq!(run.coins(), 980, "{:?}", run.sent());
    assert!(run.sent().iter().any(|s| s.ends_with("0x80000302x2")));
    assert!(run.world_mut().shop.buy_list.is_empty());
}

/// Behaviour: plugins.actions.actions-the-server-is-busy-with-go-one-at-a-time
#[test]
fn a_refused_plugin_purchase_leaves_no_cart_to_confirm_when_closing_the_shop() {
    let mut run = shopping(0);
    run.type_line("/buy_test");
    run.advance(1.0);
    assert!(!run.sent().iter().any(|s| s.starts_with("vendor_buy")));
    assert!(
        run.world_mut().shop.buy_list.is_empty(),
        "{:?}",
        run.console("test.pace")
    );
    run.type_line("/close_test");
    run.advance(1.0);
    assert!(
        !run.world_mut().shop.is_open(),
        "{:?}",
        run.console("test.pace")
    );
}

/// Behaviour: plugins.actions.actions-the-server-is-busy-with-go-one-at-a-time
#[test]
fn a_plugin_cannot_submit_or_clear_the_players_pending_purchase_or_sale() {
    use super::tank_items::{pack, vendor};
    use dereth_primitives::ObjectId;
    for sell in [true, false] {
        let mut run = shopping(1000);
        let pending = if sell {
            &mut run.world_mut().shop.sell_list
        } else {
            &mut run.world_mut().shop.buy_list
        };
        let row = (
            ObjectId(if sell { pack()[1].id } else { vendor()[1].id }),
            1,
        );
        pending.push(row);
        run.type_line(if sell { "/sell_test" } else { "/buy_test" });
        run.advance(1.0);
        run.type_line("/close_test");
        run.advance(0.5);
        assert!(
            !run.sent()
                .iter()
                .any(|s| s.starts_with("vendor_sell") || s.starts_with("vendor_buy")),
            "{:?}",
            run.sent()
        );
        let shop = &run.world_mut().shop;
        assert!(shop.is_open());
        assert_eq!(
            if sell {
                &shop.sell_list
            } else {
                &shop.buy_list
            },
            &[row]
        );
        let lines = run.console("test.pace");
        assert_eq!(
            lines.iter().filter(|s| s.contains("pending cart")).count(),
            2,
            "{lines:?}"
        );
    }
}

/// Behaviour: plugins.actions.actions-the-server-is-busy-with-go-one-at-a-time
#[test]
fn a_sale_waiting_on_an_inventory_request_cannot_switch_merchants() {
    use dereth_client_model::inventory::requests::InventoryRequest;
    use dereth_primitives::{ObjectId, ServerTime};
    let mut run = shopping(1000);
    run.world_mut().request_lock.record(
        ObjectId(APPLE),
        InventoryRequest::ShopEvent,
        ServerTime(0.0),
    );
    run.type_line("/sell_test");
    run.world_mut().shop.vendor_id = Some(ObjectId(UNKNOWN));
    run.world_mut().request_lock.clear();
    run.advance(1.0);
    assert!(
        !run.sent().iter().any(|s| s.starts_with("vendor_sell")),
        "{:?}",
        run.sent()
    );
    let lines = run.console("test.pace");
    assert!(
        lines.iter().any(|s| s.contains("vendor changed")),
        "{lines:?}"
    );
}

/// A plugin asks to drop, move, split, merge, give and wield an item that went a moment before.
/// Each fails and nothing is sent, so the client's one-item-at-a-time lock is not left waiting for
/// an answer that never comes: the next item is dropped as usual.
///
/// Behaviour: inventory.lock.an-inventory-request-wedges-until-answered
#[test]
fn an_item_that_is_gone_is_asked_for_nothing_and_leaves_the_next_request_free() {
    const TOKEN: u32 = 0x8000_0F21;
    const OTHER: u32 = 0x8000_0F22;
    let main = format!(
        r#"
local function act_on(name, p)
	task.spawn(function()
		print(name, pawait(p))
	end)
end
commands.add("drop", "", function() act_on("drop", items.drop({TOKEN})) end)
commands.add("move", "", function() act_on("move", items.move({TOKEN})) end)
commands.add("merge", "", function() act_on("merge", items.merge({TOKEN}, {OTHER}, 1)) end)
commands.add("give", "", function() act_on("give", items.give({TOKEN}, {DRUDGE})) end)
commands.add("wield", "", function() act_on("wield", items.wield({TOKEN})) end)
commands.add("other", "", function() act_on("other", items.drop({OTHER})) end)
"#
    );
    let mut package = package();
    package
        .files
        .insert("main.lua".to_owned(), main.into_bytes());
    let mut run = PluginRun::new();
    run.load(package);
    let held = |id: u32, name: &str| ScriptedObject {
        id,
        name: name.into(),
        obj_type: item_type::MISC,
        container: Some(SCRIPTED_PLAYER),
        ..ScriptedObject::default()
    };
    run.scripted_world(
        "Tester",
        vec![
            held(TOKEN, "Token"),
            held(OTHER, "Other"),
            ScriptedObject {
                id: DRUDGE,
                name: "Drudge".into(),
                obj_type: item_type::CREATURE,
                bitfield: bitfield::ATTACKABLE,
                place: Some((42.21, 33.81)),
                ..ScriptedObject::default()
            },
        ],
    );
    run.advance(0.5);
    run.remove(TOKEN);
    let sent = run.requests().len();
    for verb in ["drop", "move", "merge", "give", "wield"] {
        run.type_line(&format!("/{verb}"));
        run.advance(1.0);
        assert_eq!(
            run.console("test.pace").last().map(String::as_str),
            Some(format!("{verb}\tfalse\trefused by the client").as_str()),
        );
        assert!(run.world_mut().request_lock.is_idle(), "{verb}");
    }
    assert_eq!(run.requests().len(), sent, "nothing was sent");
    run.type_line("/other");
    run.advance(1.0);
    assert!(
        matches!(run.requests().last(), Some(dereth_client_model::Request::DropItem(m)) if m.item.0 == OTHER),
        "an item still held is asked for"
    );
}
