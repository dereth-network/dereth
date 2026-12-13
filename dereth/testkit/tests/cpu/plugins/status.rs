//! The status board between plugins, the capability `status`: a plugin publishes short values
//! under keys of its own, and the plugins that subscribe to it hear each change at the next frame,
//! once a key with its last value. Fixture: a scripted world, the host offering the board, and
//! test plugins that list it, each driven by its commands and printing what it hears.

use dereth_plugin_host::status::{MAX_KEY, MAX_KEYS, MAX_SUBSCRIPTIONS, MAX_VALUE};
use dereth_plugin_host::Package;
use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::plugins::PluginRun;

dereth_testkit::scenarios! {
    scenario_a_status_subscriber_hears_each_key_once_at_the_next_frame_with_its_last_value => a_status_subscriber_hears_each_key_once_at_the_next_frame_with_its_last_value ["plugins.status.a-status-subscriber-hears-each-key-once-at-the-next-frame-with-its-last-value"],
    scenario_a_status_subscriber_reads_the_board_and_stops_hearing_a_plugin_it_unsubscribes_from => a_status_subscriber_reads_the_board_and_stops_hearing_a_plugin_it_unsubscribes_from ["plugins.status.a-status-subscriber-reads-the-board-and-stops-hearing-a-plugin-it-unsubscribes-from"],
    scenario_a_plugins_status_is_withdrawn_when_it_stops_and_its_subscribers_hear_each_key_go => a_plugins_status_is_withdrawn_when_it_stops_and_its_subscribers_hear_each_key_go ["plugins.status.a-plugins-status-is-withdrawn-when-it-stops-and-its-subscribers-hear-each-key-go"],
    scenario_the_status_board_refuses_a_plugins_own_status_and_what_is_past_its_limits_by_name => the_status_board_refuses_a_plugins_own_status_and_what_is_past_its_limits_by_name ["plugins.status.the-status-board-refuses-a-plugins-own-status-and-what-is-past-its-limits-by-name"],
}

const A: &str = "test.a";
const B: &str = "test.b";

/// A plugin listing the board, driven by commands whose verbs begin with `p`: `<p>pub <key>
/// <value>` (a number, `true`, `false` or `nil`, else text), `<p>burst` (several changes in one
/// entry), `<p>sub`/`<p>unsub <plugin>`, `<p>read <plugin> <key>`, `<p>all <plugin>`, and the
/// limits' commands. It prints each change it hears, `heard <plugin> <key> <value>`, and each
/// refusal by its word.
fn board_plugin(p: &str) -> String {
    format!(
        r#"
local WORDS = {{ "bad_key", "key_too_long", "bad_value", "value_too_large", "too_many_keys",
	"too_many_subscriptions", "own_status" }}
local function try(what, fn, ...)
	local ok, err = pcall(fn, ...)
	if not ok then
		for _, w in ipairs(WORDS) do
			if string.find(tostring(err), w .. ":", 1, true) then
				err = w
			end
		end
		print(what .. " refused " .. tostring(err))
	end
	return ok
end
local function value_of(s)
	if s == "nil" then return nil end
	if s == "true" then return true end
	if s == "false" then return false end
	return tonumber(s) or s
end
on("status.changed", function(e)
	print("heard " .. e.plugin .. " " .. e.key .. " " .. tostring(e.value))
end)
commands.add("{p}pub", "", function(_, w)
	try("publish", status.publish, w[1], value_of(w[2]))
end)
commands.add("{p}burst", "", function()
	status.publish("state", "idle")
	status.publish("state", "hunt")
	status.publish("kills", 1)
	status.publish("kills", 2)
	status.publish("flash", true)
	status.publish("flash", nil)
end)
commands.add("{p}sub", "", function(_, w)
	try("subscribe", status.subscribe, w[1])
end)
commands.add("{p}unsub", "", function(_, w)
	status.unsubscribe(w[1])
end)
commands.add("{p}read", "", function(_, w)
	print("read " .. tostring(status.read(w[1], w[2])))
end)
commands.add("{p}all", "", function(_, w)
	local parts = {{}}
	for k, v in pairs(status.read_all(w[1])) do
		table.insert(parts, k .. "=" .. tostring(v))
	end
	table.sort(parts)
	print("all:" .. table.concat(parts, " "))
end)
commands.add("{p}big", "", function(_, w)
	try("publish", status.publish, "big", string.rep("x", tonumber(w[1])))
end)
commands.add("{p}bytes", "", function()
	try("publish", status.publish, "bytes", buffer.create(4))
end)
commands.add("{p}keys", "", function(_, w)
	for i = 1, tonumber(w[1]) do
		if not try("publish", status.publish, "k" .. i, i) then
			return
		end
	end
	print("published " .. w[1])
end)
commands.add("{p}subs", "", function(_, w)
	for i = 1, tonumber(w[1]) do
		if not try("subscribe", status.subscribe, "test.p" .. i) then
			return
		end
	end
	print("subscribed " .. w[1])
end)
"#
    )
}

/// One of two plugins that answer each other: on hearing the other's `n`, it publishes its own `n`
/// one higher. `/<start>` publishes the first.
fn answering(other: &str, start: &str) -> String {
    format!(
        r#"
status.subscribe("{other}")
on("status.changed", function(e)
	print("heard " .. e.plugin .. " " .. e.key .. " " .. tostring(e.value))
	if e.key == "n" and e.value ~= nil then
		status.publish("n", e.value + 1)
	end
end)
commands.add("{start}", "", function()
	status.publish("n", 1)
end)
"#
    )
}

fn package(id: &str, main: &str) -> Package {
    let manifest = format!(
        "id = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\napi = \"0.7\"\n\
         [capabilities]\noptional = [\"status\"]\n"
    );
    Package {
        origin: id.into(),
        files: [
            ("plugin.toml".to_owned(), manifest.into_bytes()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into(),
    }
}

/// A scripted world, the host offering the board, with the plugins `a` and `b` loaded (their verbs
/// beginning `a` and `b`) and `b` subscribed to `a`.
fn world() -> PluginRun {
    let mut run = PluginRun::new();
    run.load(package(A, &board_plugin("a")));
    run.load(package(B, &board_plugin("b")));
    run.scripted_world("Tester", Vec::new());
    run.advance(0.5);
    run.type_line(&format!("/bsub {A}"));
    run
}

/// The lines `plugin` printed that begin with `what`.
fn lines(run: &PluginRun, plugin: &str, what: &str) -> Vec<String> {
    run.console(plugin)
        .into_iter()
        .filter(|l| l.starts_with(what))
        .collect()
}

/// A subscriber hears a change at the frame after the one it was made in, not in it; several
/// changes of a frame are heard once a key, with the key's value at the end of the frame, and a
/// key changed and changed back within the frame not at all. Two plugins that answer each other's
/// changes go one step a frame, so they never run on within one.
fn a_status_subscriber_hears_each_key_once_at_the_next_frame_with_its_last_value() {
    let mut run = world();
    run.type_line("/apub state idle");
    assert!(
        lines(&run, B, "heard").is_empty(),
        "nothing is heard in the frame it changed in: {:?}",
        run.console(B)
    );
    run.frame();
    assert_eq!(lines(&run, B, "heard"), ["heard test.a state idle"]);
    run.type_line("/aburst");
    assert_eq!(lines(&run, B, "heard").len(), 1, "{:?}", run.console(B));
    run.frame();
    assert_eq!(
        lines(&run, B, "heard"),
        [
            "heard test.a state idle",
            "heard test.a kills 2",
            "heard test.a state hunt"
        ],
        "once a key, with its last value; a key published and withdrawn in one frame, not at all"
    );
    run.frame();
    run.frame();
    assert_eq!(
        lines(&run, B, "heard").len(),
        3,
        "each change is heard once"
    );
    // The plugin's own changes are not heard by the plugin itself.
    assert!(lines(&run, A, "heard").is_empty(), "{:?}", run.console(A));

    // Two plugins answering each other: one step a frame.
    run.load(package("test.ping", &answering("test.pong", "pingstart")));
    run.load(package("test.pong", &answering("test.ping", "pongstart")));
    run.type_line("/pingstart");
    let heard = |run: &PluginRun| {
        lines(run, "test.ping", "heard").len() + lines(run, "test.pong", "heard").len()
    };
    for step in 1..=6 {
        run.frame();
        assert_eq!(heard(&run), step, "one answer a frame, at frame {step}");
    }
    assert_eq!(
        lines(&run, "test.ping", "heard").last().map(String::as_str),
        Some("heard test.pong n 6")
    );
    note_asserted(
        "plugins.status.a-status-subscriber-hears-each-key-once-at-the-next-frame-with-its-last-value",
    );
}

/// A plugin reads another's value by key, or all of them, as they are now (nil for a key it does
/// not publish); once it unsubscribes, it hears no more of that plugin's changes, though it still
/// reads them.
fn a_status_subscriber_reads_the_board_and_stops_hearing_a_plugin_it_unsubscribes_from() {
    let mut run = world();
    run.type_line("/apub state hunt");
    run.type_line("/apub kills 3");
    run.type_line("/apub resting false");
    run.type_line(&format!("/bread {A} state"));
    run.type_line(&format!("/bread {A} mana"));
    run.type_line(&format!("/ball {A}"));
    run.type_line(&format!("/ball {B}"));
    assert_eq!(
        lines(&run, B, "read")
            .into_iter()
            .chain(lines(&run, B, "all"))
            .collect::<Vec<_>>(),
        [
            "read hunt",
            "read nil",
            "all:kills=3 resting=false state=hunt",
            "all:"
        ]
    );
    run.frame();
    let heard = lines(&run, B, "heard").len();
    assert_eq!(heard, 3, "{:?}", run.console(B));
    run.type_line(&format!("/bunsub {A}"));
    run.type_line("/apub state rest");
    run.frame();
    run.frame();
    assert_eq!(
        lines(&run, B, "heard").len(),
        heard,
        "no more is heard once unsubscribed: {:?}",
        run.console(B)
    );
    run.type_line(&format!("/bread {A} state"));
    assert_eq!(
        lines(&run, B, "read").last().map(String::as_str),
        Some("read rest")
    );
    note_asserted(
        "plugins.status.a-status-subscriber-reads-the-board-and-stops-hearing-a-plugin-it-unsubscribes-from",
    );
}

/// A plugin that stops has its values withdrawn: its subscribers hear each key go (nil) at the
/// next frame, and reading it answers nil.
fn a_plugins_status_is_withdrawn_when_it_stops_and_its_subscribers_hear_each_key_go() {
    let mut run = world();
    run.type_line("/apub state hunt");
    run.type_line("/apub kills 3");
    run.frame();
    assert_eq!(lines(&run, B, "heard").len(), 2, "{:?}", run.console(B));
    run.unload(A);
    assert_eq!(lines(&run, B, "heard").len(), 2, "heard at the next frame");
    run.frame();
    assert_eq!(
        lines(&run, B, "heard")[2..],
        ["heard test.a kills nil", "heard test.a state nil"]
    );
    run.type_line(&format!("/bread {A} state"));
    run.type_line(&format!("/ball {A}"));
    assert_eq!(lines(&run, B, "read"), ["read nil"]);
    assert_eq!(lines(&run, B, "all"), ["all:"]);
    note_asserted(
        "plugins.status.a-plugins-status-is-withdrawn-when-it-stops-and-its-subscribers-hear-each-key-go",
    );
}

/// Each refusal is named by its word: subscribing to itself (`own_status`), a key with other
/// characters (`bad_key`) or too long (`key_too_long`), a value holding bytes (`bad_value`) or too
/// large (`value_too_large`), a key past the most a plugin publishes (`too_many_keys`), and a
/// subscription past the most it holds (`too_many_subscriptions`). What is at a limit is taken.
fn the_status_board_refuses_a_plugins_own_status_and_what_is_past_its_limits_by_name() {
    let mut run = world();
    run.type_line(&format!("/bsub {B}"));
    run.type_line(&format!("/apub {} 1", "k".repeat(MAX_KEY)));
    run.type_line(&format!("/apub {} 1", "k".repeat(MAX_KEY + 1)));
    run.type_line("/apub bad/key 1");
    run.type_line("/abytes");
    // A string of n bytes is n + 2 as JSON, its quotes.
    run.type_line(&format!("/abig {}", MAX_VALUE - 2));
    run.type_line(&format!("/abig {}", MAX_VALUE - 1));
    assert_eq!(
        lines(&run, B, "subscribe refused")
            .into_iter()
            .chain(lines(&run, A, "publish refused"))
            .collect::<Vec<_>>(),
        [
            "subscribe refused own_status",
            "publish refused key_too_long",
            "publish refused bad_key",
            "publish refused bad_value",
            "publish refused value_too_large",
        ]
    );
    // `a` publishes two keys already: up to the most, then one past it.
    run.type_line(&format!("/akeys {}", MAX_KEYS - 2));
    run.type_line(&format!("/akeys {}", MAX_KEYS - 1));
    assert_eq!(
        lines(&run, A, "publish refused").last().map(String::as_str),
        Some("publish refused too_many_keys")
    );
    assert_eq!(
        lines(&run, A, "published"),
        [format!("published {}", MAX_KEYS - 2)]
    );
    // `b` subscribes to `a` already.
    run.type_line(&format!("/bsubs {}", MAX_SUBSCRIPTIONS - 1));
    run.type_line(&format!("/bunsub {A}"));
    run.type_line(&format!("/bsubs {MAX_SUBSCRIPTIONS}"));
    run.type_line(&format!("/bsub {A}"));
    assert_eq!(
        lines(&run, B, "subscribe refused"),
        [
            "subscribe refused own_status",
            "subscribe refused too_many_subscriptions"
        ]
    );
    assert_eq!(
        lines(&run, B, "subscribed"),
        [
            format!("subscribed {}", MAX_SUBSCRIPTIONS - 1),
            format!("subscribed {MAX_SUBSCRIPTIONS}")
        ]
    );
    note_asserted(
        "plugins.status.the-status-board-refuses-a-plugins-own-status-and-what-is-past-its-limits-by-name",
    );
}
