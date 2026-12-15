//! The selection the client and its plugins share, and who changed it.

use crate::common::{act, actor, into_world, screen, seconds, Fake};
use dereth_client_sdk::net::client_session::testing::{Corpus, Direction};
use dereth_plugin_host_retail::hooks::{
    on_frame, on_line_typed, on_message, on_sent, take_log, Hooks,
};
use dereth_plugin_host_retail::table::Table;
use std::sync::Mutex;

/// A plugin's selection goes through the client's own, and the client's selection, which the
/// player changes with a click, is the one the plugins read.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_plugins_selection_is_the_clients_and_the_players_selection_reaches_the_plugins() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let t = into_world(&hooks, &mut client, "fellowship-two-monarch");
    // Two players the recording's player can see.
    let (one, two) = (0x5000_001E_u32, 0x5000_0020_u32);
    let t = act(&hooks, &mut client, &format!("/select {one}"), t, 0);
    assert_eq!(client.selects, [one], "{:?}", client.chat);
    assert!(client.actions.is_empty(), "nothing is sent for it");
    let t = act(&hooks, &mut client, "/seltell", t + 1.0, 0);
    assert_eq!(
        client.chat.last().map(String::as_str),
        Some(&*format!("selection {one}"))
    );
    // The player clicks another.
    client.selection = two;
    on_frame(&hooks, &mut client, t + 1.0);
    act(&hooks, &mut client, "/seltell", t + 2.0, 0);
    assert_eq!(
        client.chat.last().map(String::as_str),
        Some(&*format!("selection {two}"))
    );
    assert_eq!(
        client.selects,
        [one],
        "the player's click is not the host's"
    );
}

/// A plugin that tells each change of the selection with who made it, and selects an object on its
/// command.
fn hears_the_selection() -> dereth_client_sdk::plugins::Package {
    let manifest = "id = \"test.sel\"\nname = \"Selection\"\nversion = \"0.1.0\"\napi = \"0.16\"\n\
                    contexts = [\"pregame\", \"world\"]\n";
    let main = "on(\"world.selection_changed\", function(e)\n\
                \tchat.print(\"sel \" .. tostring(e.id) .. \" \" .. e.source .. \" \" .. tostring(e.plugin))\n\
                end)\n\
                commands.add(\"pick\", \"\", function(args) act.select(tonumber(args)) end)\n";
    dereth_client_sdk::plugins::Package {
        origin: "sel".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// The host tells who changed the selection: the player, by the mouse or a key, where the client selected while it handled the player's press; a
/// plugin, where its action asked for it, naming the plugin; and the client itself for any other
/// change, one after a press that selected something else included.
/// Behaviour: plugins.retail.the-host-tells-who-changed-the-selection
#[test]
fn the_host_tells_whether_the_player_a_plugin_or_the_client_changed_the_selection() {
    use dereth_plugin_host_retail::hooks::on_player_selected;
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![hears_the_selection()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    // The recorded session, until the character is in the world.
    let mut time = 0.0;
    let mut log = Vec::new();
    for b in &Corpus::shared("fellowship-two-monarch").blobs {
        time = seconds(b);
        if b.dir == Direction::ServerToClient {
            on_message(&hooks, &b.payload);
        } else {
            on_sent(&hooks, &b.payload, time);
        }
        on_frame(&hooks, &mut client, time);
        log.extend(take_log(&hooks));
        if log.iter().any(|l| l == "session: in_world") {
            break;
        }
    }
    assert!(log.iter().any(|l| l == "session: in_world"), "{log:?}");
    // Objects the player and the client select, and the player's own character, which the
    // plugin selects (an object the world holds).
    let me = {
        let held = hooks.lock().expect("the hooks");
        held.as_ref()
            .expect("hooks")
            .game()
            .world()
            .player
            .expect("in the world")
            .0
    };
    let ids = [me, 0x5000_0101, 0x5000_0102, 0x5000_0103, me];
    let mut frame = |client: &mut Fake| {
        time += 0.05;
        on_frame(&hooks, client, time);
    };
    client.selection = 0;
    for _ in 0..3 {
        frame(&mut client);
    }
    client.chat.clear();
    // The player's click selects the first, a key of the player's the second.
    client.selection = ids[1];
    on_player_selected(&hooks, ids[1], true);
    frame(&mut client);
    client.selection = ids[2];
    on_player_selected(&hooks, ids[2], false);
    frame(&mut client);
    // The client lets the selection go, then selects the third after a press that selected
    // another.
    client.selection = 0;
    frame(&mut client);
    on_player_selected(&hooks, 0x5000_0109, true);
    client.selection = ids[3];
    frame(&mut client);
    // A plugin selects the fourth.
    assert!(on_line_typed(&hooks, &format!("/pick {}", ids[4])));
    for _ in 0..6 {
        frame(&mut client);
    }
    let told: Vec<&str> = client
        .chat
        .iter()
        .map(String::as_str)
        .filter(|l| l.starts_with("sel "))
        .collect();
    assert_eq!(
        told,
        [
            format!("sel {} mouse nil", ids[1]),
            format!("sel {} keyboard nil", ids[2]),
            "sel nil client nil".to_owned(),
            format!("sel {} client nil", ids[3]),
            format!("sel {} plugin test.sel", ids[4]),
        ],
        "{:?}",
        client.chat
    );
}
