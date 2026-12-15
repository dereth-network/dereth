//! The player's other retail clients on the same computer: the plugins' messages among them,
//! and no one else's.

use crate::common::{frames, replay_to, screen, Fake, USE};
use dereth_client_sdk::plugins::Package;
use dereth_plugin_host_retail::hooks::{on_frame, on_line_typed, take_log, Hooks};
use dereth_plugin_host_retail::table::Table;
use std::sync::Mutex;

/// A plugin that sends to its copies in the player's other clients (`/psay <text>`, a burst of
/// 21 with `/pburst`, one too big with `/pbig`) and prints what it hears and whom from.
fn talker(id: &str, name: &str) -> Package {
    let manifest = format!(
        r#"
id = "{id}"
name = "{name}"
version = "0.1.0"
api = "0.10"
contexts = ["world"]

[capabilities]
required = ["peers.local"]
"#
    );
    let main = r#"
commands.add("psay", "", function(args)
    print("sent " .. args .. " " .. tostring((pcall(peers.send, "t", { text = args }))))
end)
commands.add("pburst", "", function()
    local n = 0
    for i = 1, 21 do
        if pcall(peers.send, "t", { text = "burst " .. i }) then
            n = n + 1
        end
    end
    print("burst sent " .. n)
end)
commands.add("pbig", "", function()
    print("big sent " .. tostring((pcall(peers.send, "t", { text = string.rep("x", 70000) }))))
end)
on("peers.message", function(e)
    local text = e.data.text
    if #text > 40 then
        text = "big"
    end
    print("heard " .. text .. " from " .. tostring(e.from) .. " on " .. e.channel)
end)
"#;
    Package {
        origin: name.to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.into_bytes()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// A folder of its own for one test's bus.
fn bus_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("dereth-retail-peers-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// One retail client in the world with its host on the bus in `dir`, running `packages`.
struct Peer<'a> {
    hooks: &'a Mutex<Option<Hooks>>,
    client: Fake<'a>,
    now: f64,
}

impl<'a> Peer<'a> {
    fn hooks(table: &Table, dir: &std::path::Path, packages: Vec<Package>) -> Mutex<Option<Hooks>> {
        let mut hooks = Hooks::with_packages(table, None, packages).expect("hooks");
        hooks.probe_depth(true);
        hooks.peers_in(dir.to_owned());
        Mutex::new(Some(hooks))
    }

    fn enter(hooks: &'a Mutex<Option<Hooks>>, table: &Table) -> Self {
        let mut client = Fake::new(hooks);
        client.screen = Some(screen(table, "in_world"));
        on_frame(hooks, &mut client, 0.0);
        let r = replay_to(hooks, &mut client, "early-inventory-and-casting", USE);
        let mut p = Self {
            hooks,
            client,
            now: r.time,
        };
        p.frames(1);
        p
    }

    fn frames(&mut self, n: u32) {
        self.now = frames(self.hooks, &mut self.client, self.now, n);
    }

    fn say(&mut self, line: &str) {
        assert!(on_line_typed(self.hooks, line), "{line}");
        self.frames(1);
    }

    /// What its plugins printed starting with `prefix`.
    fn printed(&self, prefix: &str) -> Vec<String> {
        self.client
            .chat
            .iter()
            .filter(|l| l.contains(prefix))
            .cloned()
            .collect()
    }

    /// Frames until a printed line holds `text`; the bound only ends a hang.
    fn hears(&mut self, text: &str) -> bool {
        let give_up = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while std::time::Instant::now() < give_up {
            if self.client.chat.iter().any(|l| l.contains(text)) {
                return true;
            }
            self.frames(1);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        false
    }
}

/// Two retail clients whose hosts share a bus folder hear each other's plugin's messages, with
/// the sending character, and not their own; a client on another folder hears nothing, and
/// another plugin in the same client hears nothing of a plugin's messages. With a test's depth
/// probe each host's log says what it sent and what it heard from whom.
/// Behaviour: plugins.retail.the-plugins-talk-to-the-players-other-retail-clients-on-this-machine
#[test]
fn the_players_retail_clients_on_one_bus_hear_each_others_plugins_and_no_one_else_does() {
    let table = Table::built_in().expect("the table");
    let (shared, apart) = (bus_dir("shared"), bus_dir("apart"));
    let ha = Peer::hooks(&table, &shared, vec![talker("test.talker", "Talker")]);
    let hb = Peer::hooks(
        &table,
        &shared,
        vec![
            talker("test.talker", "Talker"),
            talker("test.other", "Other"),
        ],
    );
    let hc = Peer::hooks(&table, &apart, vec![talker("test.talker", "Talker")]);
    let mut a = Peer::enter(&ha, &table);
    let mut b = Peer::enter(&hb, &table);
    let mut c = Peer::enter(&hc, &table);
    let log_a = take_log(&ha);
    assert!(
        log_a
            .iter()
            .any(|l| l.starts_with("peers: the bus between this machine's clients is in ")),
        "{log_a:?}"
    );
    a.say("/psay from-A");
    assert!(
        b.hears("[Talker] heard from-A from "),
        "{:?}",
        b.client.chat
    );
    b.say("/psay from-B");
    assert!(
        a.hears("[Talker] heard from-B from "),
        "{:?}",
        a.client.chat
    );
    // Neither hears itself; the other plugin and the client on another folder hear nothing.
    a.frames(2);
    b.frames(2);
    c.frames(2);
    assert_eq!(a.printed("heard from-A"), Vec::<String>::new());
    assert_eq!(b.printed("heard from-B"), Vec::<String>::new());
    assert_eq!(b.printed("[Other] heard"), Vec::<String>::new());
    assert_eq!(c.printed("heard"), Vec::<String>::new());
    // The sending character, as the client has it.
    let heard = b.printed("[Talker] heard from-A from ");
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert!(!heard[0].ends_with("from nil on t"), "{heard:?}");
    // The hosts' own account.
    let log_b = take_log(&hb);
    assert!(
        log_b.iter().any(|l| l.starts_with("peers: heard t from ")
            && l.contains("(plugin test.talker)")
            && l.contains("from-A")),
        "{log_b:?}"
    );
    assert!(take_log(&ha)
        .iter()
        .any(|l| l.starts_with("peers: sent t from ") && l.contains("(plugin test.talker)")),);
    drop((a, b, c));
    drop((ha, hb, hc));
    let left = std::fs::read_dir(&shared).map(Iterator::count).unwrap_or(0);
    let _ = std::fs::remove_dir_all(&shared);
    let _ = std::fs::remove_dir_all(&apart);
    assert_eq!(left, 0, "each client's listing goes with it");
}

/// What the contract refuses a plugin's message (more than twenty a second, more than 64 KiB) is
/// refused on the retail client too, and never reaches the other clients.
/// Behaviour: plugins.retail.the-plugins-talk-to-the-players-other-retail-clients-on-this-machine
#[test]
fn a_message_the_contract_refuses_never_reaches_the_players_other_retail_clients() {
    let table = Table::built_in().expect("the table");
    let dir = bus_dir("refused");
    let ha = Peer::hooks(&table, &dir, vec![talker("test.talker", "Talker")]);
    let hb = Peer::hooks(&table, &dir, vec![talker("test.talker", "Talker")]);
    let mut a = Peer::enter(&ha, &table);
    let mut b = Peer::enter(&hb, &table);
    a.say("/pburst");
    assert_eq!(a.printed("burst sent"), ["[Talker] burst sent 20"]);
    a.say("/pbig");
    assert_eq!(a.printed("big sent"), ["[Talker] big sent false"]);
    a.frames(2);
    a.say("/psay after");
    assert!(b.hears("heard after from"), "{:?}", b.client.chat);
    let bursts = b.printed("heard burst ");
    assert_eq!(bursts.len(), 20, "{bursts:?}");
    assert!(b.printed("heard burst 21 ").is_empty());
    assert!(b.printed("heard big").is_empty());
    drop((a, b));
    drop((ha, hb));
    let _ = std::fs::remove_dir_all(&dir);
}
