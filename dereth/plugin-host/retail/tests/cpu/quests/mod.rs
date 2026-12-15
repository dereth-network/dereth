//! The character's contracts and the server's quest list, as the server sends them.

use crate::common::{frames, hooks_with, replay_to, screen, Fake, USE};
use dereth_client_sdk::plugins::Package;
use dereth_client_sdk::primitives::ObjectId;
use dereth_client_sdk::protocol::events::pack_event;
use dereth_plugin_host_retail::hooks::{on_frame, on_line_typed, on_message, take_log};
use dereth_plugin_host_retail::table::Table;

/// A plugin that, on `/contracts`, prints each contract `quests.list` gives: its number, its stage
/// and its state; and on `/flags` asks for the server's quest list.
fn contract_lister() -> Package {
    let manifest = r#"
id = "test.contracts"
name = "Contracts"
version = "0.1.0"
api = "0.10"
contexts = ["world"]

[capabilities]
required = ["quests", "quests.flags"]
"#;
    let main = r#"
commands.add("flags", "", function()
    local ok, p = pcall(quests.refresh_flags)
    print("asked " .. tostring(ok) .. " " .. tostring(p))
end)
commands.add("contracts", "", function()
    local held = quests.list()
    print("held " .. #held)
    for _, c in ipairs(held) do
        print(string.format("contract %d stage %d %s", c.id, c.stage, tostring(c.state)))
    end
end)
"#;
    Package {
        origin: "contracts".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// The character's contracts as the client's own tracker keeps them reach the plugins
/// (`quests.list`): the table the server sends as the character enters
/// (`Social_SendClientContractTrackerTable`, 0x0314), then each change it sends
/// (`Social_SendClientContractTracker`, 0x0315), one taking a contract away; the host's log tells
/// each as the host decoded it off the wire, and, with a test's depth probe, what the Quest
/// Tracker sample's window lists as it changes.
/// Behaviour: plugins.retail.the-plugins-read-the-characters-contracts-in-the-retail-client
#[test]
fn the_characters_contracts_reach_the_plugins_as_the_server_sends_them() {
    use dereth_client_sdk::protocol::archive::PackedHash;
    use dereth_client_sdk::protocol::social::{
        ContractTracker, SocialSendClientContractTracker, SocialSendClientContractTrackerTable,
    };
    let table = Table::built_in().expect("the table");
    let quest_tracker = dereth_plugin_host_retail::host::package_in(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/quest-tracker"),
    )
    .expect("the Quest Tracker sample");
    let hooks = hooks_with(&table, vec![contract_lister(), quest_tracker]);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    // With a test's depth probe, the host tells what the Quest Tracker's window lists.
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    assert!(on_line_typed(&hooks, "/quests"));
    let tracker = |id: u32, stage: u32| ContractTracker {
        version: 0,
        contract_id: id,
        contract_stage: stage,
        time_when_done: 0.0,
        time_when_repeats: 0.0,
    };
    let _ = take_log(&hooks);
    r.stamp += 1;
    let m = SocialSendClientContractTrackerTable(PackedHash {
        table_size: 16,
        entries: vec![(7, tracker(7, 1)), (9, tracker(9, 2))],
    });
    on_message(
        &hooks,
        &pack_event(ObjectId(r.player), r.stamp, &m).expect("the table encodes"),
    );
    let mut now = r.time;
    frames(&hooks, &mut client, now, 2);
    now += 1.0;
    assert!(on_line_typed(&hooks, "/contracts"));
    frames(&hooks, &mut client, now, 3);
    let heard = |client: &Fake<'_>| -> Vec<String> {
        client
            .chat
            .iter()
            .filter(|l| l.contains("held ") || l.contains("contract "))
            .cloned()
            .collect()
    };
    assert_eq!(
        heard(&client),
        [
            "[Contracts] held 2",
            "[Contracts] contract 7 stage 1 available",
            "[Contracts] contract 9 stage 2 in_progress",
        ],
        "{:?}",
        client.chat
    );
    let log = take_log(&hooks);
    assert!(
        log.iter().any(|l| l
            == "quests: the server sent Social_SendClientContractTrackerTable (0x0314), 2 contracts: 7 \"(unnamed)\" stage 1; 9 \"(unnamed)\" stage 2"),
        "{log:?}"
    );
    let listed: Vec<&String> = log
        .iter()
        .filter(|l| l.starts_with("ui: look: network.dereth.questtracker list contracts: "))
        .collect();
    assert_eq!(
        listed.last().map(|l| l.as_str()),
        Some(
            "ui: look: network.dereth.questtracker list contracts: 2 rows: Contract 7; Contract 9"
        ),
        "{log:?}"
    );
    // Contract 9 taken away.
    client.chat.clear();
    r.stamp += 1;
    let m = SocialSendClientContractTracker {
        tracker: tracker(9, 2),
        delete_contract: 1,
        set_as_display_contract: 0,
    };
    on_message(
        &hooks,
        &pack_event(ObjectId(r.player), r.stamp, &m).expect("the change encodes"),
    );
    now += 1.0;
    frames(&hooks, &mut client, now, 2);
    assert!(on_line_typed(&hooks, "/contracts"));
    frames(&hooks, &mut client, now + 1.0, 3);
    assert_eq!(
        heard(&client),
        [
            "[Contracts] held 1",
            "[Contracts] contract 7 stage 1 available"
        ],
        "{:?}",
        client.chat
    );
    let log = take_log(&hooks);
    assert!(
        log.iter().any(|l| l
            == "quests: the server sent Social_SendClientContractTracker (0x0315): 9 \"(unnamed)\" stage 2, taken away"),
        "{log:?}"
    );
    assert!(
        log.iter().any(
            |l| l == "ui: look: network.dereth.questtracker list contracts: 1 rows: Contract 7"
        ),
        "{log:?}"
    );
}

/// A plugin's ask for the server's quest list (`quests.refresh_flags`) goes out as the client's own
/// typed lines, the ask and the line that bounds its answer, from the plugin's chat allowance.
/// Behaviour: plugins.retail.the-plugins-read-the-characters-contracts-in-the-retail-client
#[test]
fn a_plugins_ask_for_the_servers_quest_list_is_said_as_the_clients_own_lines() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_with(&table, vec![contract_lister()]);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    assert!(on_line_typed(&hooks, "/flags"));
    frames(&hooks, &mut client, r.time, 3);
    assert_eq!(
        client.to_client,
        ["@myquests", "@quests-end"],
        "{:?}",
        client.chat
    );
}
