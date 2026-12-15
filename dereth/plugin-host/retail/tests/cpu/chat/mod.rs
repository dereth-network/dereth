//! A plugin's chat lines, within its allowance and never a command, and the main chat's kept
//! lines.

use crate::common::{frames, hooks_with, replay_to, screen, Fake, USE};
use dereth_client_sdk::plugins::Package;
use dereth_plugin_host_retail::hooks::{on_frame, on_line_typed, take_log};
use dereth_plugin_host_retail::table::Table;

/// A plugin that, on `/sayall`, sends four lines at once, printing whether each was taken, the
/// first a command it claims only after sending it.
fn sayer() -> Package {
    let manifest = r#"
id = "test.sayer"
name = "Sayer"
version = "0.1.0"
api = "0.10"
contexts = ["world"]
"#;
    let main = r#"
commands.add("sayall", "", function()
    for i, line in ipairs({ "/later now", "hello", "again", "one too many" }) do
        print("send " .. i .. " " .. tostring((pcall(chat.say, line))))
    end
    commands.add("later", "", function(args)
        print("later ran " .. args)
    end)
end)
"#;
    Package {
        origin: "sayer".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// The lines a plugin sends in the chat go out through the client's own path for a typed line,
/// held to the plugin's chat allowance (three in any three seconds) and refused when they name a
/// plugin's command (a refused line is never said), and none is taken for a command, even one the
/// plugin claimed after sending it.
/// Behaviour: plugins.retail.a-plugins-chat-lines-are-said-and-never-taken-for-a-command
#[test]
fn a_plugins_chat_lines_are_said_within_its_allowance_and_never_taken_for_a_command() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_with(&table, vec![sayer()]);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    client.to_client.clear();
    assert!(on_line_typed(&hooks, "/sayall"));
    frames(&hooks, &mut client, r.time, 3);
    assert_eq!(
        client.to_client,
        ["/later now", "hello", "again"],
        "{:?}",
        client.chat
    );
    let printed: Vec<&String> = client
        .chat
        .iter()
        .filter(|l| l.starts_with("[Sayer]"))
        .collect();
    assert_eq!(
        printed,
        [
            "[Sayer] send 1 true",
            "[Sayer] send 2 true",
            "[Sayer] send 3 true",
            "[Sayer] send 4 false"
        ],
        "{:?}",
        client.chat
    );
    // Once the command is claimed, a line naming it is refused, and never said; the allowance has
    // come back meanwhile.
    client.to_client.clear();
    client.chat.clear();
    assert!(on_line_typed(&hooks, "/sayall"));
    frames(&hooks, &mut client, r.time + 10.0, 3);
    assert_eq!(
        client.to_client,
        ["hello", "again", "one too many"],
        "{:?}",
        client.chat
    );
    assert!(
        client.chat.iter().any(|l| l == "[Sayer] send 1 false"),
        "{:?}",
        client.chat
    );
}

/// With a test's depth probe, the host tells the lines the main chat's bar keeps to bring back
/// (read only, as the client keeps them) as they change, looked for at each frame: before the
/// interface has the chat it says which step of finding it failed, and once the chat is there,
/// which chat it read. A plugin's line said leaves them as they were, as the client's own path for
/// a line puts a line there only when the player enters it.
/// Behaviour: plugins.retail.a-plugins-chat-lines-are-said-and-never-taken-for-a-command
#[test]
fn the_main_chats_kept_lines_are_told_with_a_tests_probe_and_a_plugins_line_is_not_among_them() {
    use dereth_plugin_host_retail::hooks::ChatBar;
    let bar = |element: u32, count: u32, newest: &str| ChatBar {
        element,
        count,
        newest: Some(newest.to_owned()),
    };
    let table = Table::built_in().expect("the table");
    let hooks = hooks_with(&table, vec![sayer()]);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    let _ = take_log(&hooks);
    // Not there at first: the step that failed is told, once.
    frames(&hooks, &mut client, r.time, 2);
    // Then the chat is made, and found at the next frame.
    client.history = Ok(bar(0x1000_0601, 2, "/hello"));
    frames(&hooks, &mut client, r.time + 2.0, 1);
    assert!(on_line_typed(&hooks, "/sayall"));
    frames(&hooks, &mut client, r.time + 3.0, 3);
    assert_eq!(client.to_client, ["/later now", "hello", "again"]);
    let told: Vec<String> = take_log(&hooks)
        .into_iter()
        .filter(|l| l.starts_with("chat: "))
        .collect();
    assert_eq!(
        told,
        [
            "chat: the main chat's bar was not found: the interface has no elements yet",
            "chat: the main chat's bar (element 10000601) keeps 2 lines to bring back, the newest \"/hello\""
        ]
    );
    // Told again only as it changes.
    client.history = Ok(bar(0x1000_0601, 3, "/hi"));
    frames(&hooks, &mut client, r.time + 7.0, 1);
    client.history = Err("no element 1000000E; no element 10000601".to_owned());
    frames(&hooks, &mut client, r.time + 9.0, 1);
    let told: Vec<String> = take_log(&hooks)
        .into_iter()
        .filter(|l| l.starts_with("chat: "))
        .collect();
    assert_eq!(
        told,
        [
            "chat: the main chat's bar (element 10000601) keeps 3 lines to bring back, the newest \"/hi\"",
            "chat: the main chat's bar was not found: no element 1000000E; no element 10000601"
        ]
    );
}
