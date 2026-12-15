//! The player's keys as the plugins reach them (`bindings`), on the retail client's own key map,
//! over a fake client's: the plugin contract's own cases for key bindings and for plugin command
//! keys run as their expectations say; the host's key prompt takes the next key the player
//! presses before the game hears it, never the release of a key pressed before; a key is given
//! the way the game's key page gives one; the game's key page open holds every change off; and
//! the host's handler of every key is never left set.

use std::collections::BTreeMap;
use std::sync::Mutex;

use dereth_client_sdk::contract::actions::names::action_for_enum_name;
use dereth_client_sdk::plugins::Package;
use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
use dereth_plugin_host_retail::hooks::{
    on_frame, on_key_press, on_line_typed, on_typed, take_log, Hooks,
};
use dereth_plugin_host_retail::keys::{Catalogue, Catcher, Device, Press, Row, CTRL, DO_NOTHING};
use dereth_plugin_host_retail::table::Table;

use crate::common::{enter_world, Fake, FakeKeys};

/// The shortcut bar's input map, and the movement keys', which share keys with it.
const QUICKSLOTS: u32 = 0x1000_000C;
const MOVEMENT: u32 = 4;
/// Keys' places on the keyboard.
const ESC: u32 = 0x01;
const FIVE: u32 = 0x06;
const SIX: u32 = 0x07;
const SEVEN: u32 = 0x08;
const W: u32 = 0x11;
const F5: u32 = 0x3F;
const F6: u32 = 0x40;
const CONTROL: u32 = 0x1D;

fn action(name: &str) -> u32 {
    action_for_enum_name(name).expect("a known action").0
}

/// The action map the tests' client has: the shortcuts 5 to 7 a player may give keys, in the
/// shortcut bar's map, which shares keys with the movement keys', whose Walk Forward the player
/// may not change.
fn catalogue() -> Catalogue {
    let rows = ["UseQuickSlot_5", "UseQuickSlot_6", "UseQuickSlot_7"]
        .into_iter()
        .map(|n| Row {
            name: n.to_owned(),
            action: action(n),
            map: QUICKSLOTS,
        })
        .collect();
    let sharing = BTreeMap::from([
        (QUICKSLOTS, vec![QUICKSLOTS, MOVEMENT]),
        (MOVEMENT, vec![MOVEMENT, QUICKSLOTS]),
    ]);
    Catalogue::new(rows, sharing, &[MOVEMENT])
}

/// The client's keys: 5 and 6 on their shortcuts, W on Walk Forward.
fn keymap() -> FakeKeys {
    let mut k = FakeKeys::default();
    k.maps.insert(
        QUICKSLOTS,
        vec![
            (FakeKeys::key(FIVE, 0), action("UseQuickSlot_5")),
            (FakeKeys::key(SIX, 0), action("UseQuickSlot_6")),
        ],
    );
    k.maps.insert(
        MOVEMENT,
        vec![(FakeKeys::key(W, 0), action("MovementForward"))],
    );
    k.sharing.insert(QUICKSLOTS, vec![QUICKSLOTS, MOVEMENT]);
    k.sharing.insert(MOVEMENT, vec![MOVEMENT, QUICKSLOTS]);
    k
}

/// The hooks of a client whose key map was found, running `packages`, the action map read.
fn hooks_with(packages: Vec<Package>) -> Hooks {
    let table = Table::built_in().expect("the table");
    let mut h = Hooks::with_packages(&table, None, packages).expect("hooks");
    h.keys_found(true);
    h.use_key_catalogue(catalogue());
    h
}

/// A plugin case of the contract's own, from its folder.
fn case(name: &str) -> Package {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../docs/plugins/conformance/core")
        .join(name);
    dereth_plugin_host_retail::host::package_in(&dir).expect(name)
}

/// The console lines a case expects, from its expectations, as the chat shows them: a tab between
/// the parts as a space, and nothing after the last.
fn expected_console(name: &str) -> Vec<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../docs/plugins/conformance/core")
        .join(name)
        .join("expect.toml");
    let text = std::fs::read_to_string(&path).expect("the case's expectations");
    let doc: toml::Table = text.parse().expect("they read");
    doc["expect"]["console"]
        .as_array()
        .expect("its console")
        .iter()
        .map(|v| {
            v.as_str()
                .expect("a line")
                .replace('\t', " ")
                .trim_end()
                .to_owned()
        })
        .collect()
}

/// What the plugins printed in the chat since `from`, each without the plugin's name before it;
/// the host's own lines (a plugin loaded) left out.
fn printed(client: &Fake<'_>, from: usize) -> Vec<String> {
    client.chat[from..]
        .iter()
        .filter(|l| !l.starts_with("[Plugins]"))
        .filter_map(|l| l.split_once("] ").map(|(_, rest)| rest.to_owned()))
        .collect()
}

/// A tests' world: the character in it, the client's key map found.
struct World<'a> {
    hooks: &'a Mutex<Option<Hooks>>,
    client: Fake<'a>,
    t: f64,
}

impl<'a> World<'a> {
    fn enter(hooks: &'a Mutex<Option<Hooks>>, table: &Table) -> Self {
        let mut client = Fake::new(hooks);
        client.keymap = Some(keymap());
        let at = Position::new(
            CellId(0xA9B4_0019),
            Frame::new(Vec3::new(80.0, 20.0, 94.0), Quat::IDENTITY),
        );
        let (t, _) = enter_world(hooks, &mut client, table, at);
        Self { hooks, client, t }
    }

    /// `n` frames, a tenth of a second apart.
    fn frames(&mut self, n: u32) {
        for _ in 0..n {
            self.t += 0.1;
            self.client.time = self.t;
            on_frame(self.hooks, &mut self.client, self.t);
        }
    }

    /// A line typed in the chat bar, as the player enters it.
    fn say(&mut self, line: &str) {
        assert!(on_line_typed(self.hooks, line), "{line} is a plugin's");
        self.frames(6);
    }

    /// The player's key at `offset`, pressed and let go with `held` held round it, through the
    /// client's own key path, a second after the last step and a second before the next.
    fn key(&mut self, offset: u32, held: &[u32]) {
        self.frames(10);
        for &h in held {
            self.client_key(h, true);
        }
        self.client_key(offset, true);
        self.client_key(offset, false);
        for &h in held.iter().rev() {
            self.client_key(h, false);
        }
        self.frames(10);
    }

    fn client_key(&mut self, offset: u32, down: bool) {
        use dereth_plugin_host_retail::hooks::Client as _;
        // The window hands a key to the plugins' command keys first.
        let press = Press {
            device: Device::Keyboard,
            offset,
            meta: 0,
            down,
        };
        if !on_key_press(self.hooks, press, false) {
            self.client.test_key(offset, down);
        }
    }

    fn keys(&mut self) -> &mut FakeKeys {
        self.client.keymap.as_mut().expect("its key map")
    }
}

/// The contract's case for key bindings, run as its steps say against the client's own key map,
/// prints what its expectations say: the keys read by name, nothing asked or given without the
/// player's gesture, the prompt's key with a token, what it would be taken from, the key given and
/// taken off, a key the game keeps refused, and Esc cancelling. The client's key map ends as the
/// key page would leave it: 6 on the fifth shortcut and off the sixth, 5 bound to nothing; each
/// change told to the key page's rows, and the host's handler set once for each prompt and let go.
/// Behaviour: plugins.retail.a-plugin-reads-and-changes-the-players-keys-on-the-clients-own-key-map
#[test]
fn the_contracts_key_bindings_case_runs_as_its_expectations_say_on_the_clients_own_key_map() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(hooks_with(vec![case("bindings")])));
    let mut w = World::enter(&hooks, &table);
    let from = 0;
    w.frames(10);
    w.say("/keys");
    w.key(SIX, &[]);
    w.key(W, &[]);
    w.key(ESC, &[]);
    w.frames(20);
    assert_eq!(printed(&w.client, from), expected_console("bindings"));
    let k = w.keys();
    assert_eq!(
        k.maps[&QUICKSLOTS],
        [
            (FakeKeys::key(SIX, 0), action("UseQuickSlot_5")),
            (FakeKeys::key(FIVE, 0), DO_NOTHING),
        ]
    );
    assert_eq!(
        k.refreshed,
        [FakeKeys::key(SIX, 0), FakeKeys::key(FIVE, 0)],
        "each change is told to the key page's rows"
    );
    assert_eq!(
        k.catches.iter().filter(|&&on| on).count(),
        3,
        "one set for each prompt"
    );
    assert_eq!(k.catcher, Some(Catcher::Nobody), "and let go after");
    assert!(
        k.to_game.is_empty(),
        "no key reached the game: {:?}",
        k.to_game
    );
}

/// The contract's case for plugin command keys, run as its steps say, prints what its
/// expectations say: a key given to a command runs it as the player typing it would (a gesture),
/// the action that had the key reads it as taken, and taken off again it runs nothing. The key the
/// command has is kept from the client, its release too, and the client's key map still gives the
/// game's action its key: only the host stands in front of it.
/// Behaviour: plugins.retail.a-key-given-to-a-plugins-command-runs-it-and-the-game-never-hears-it
#[test]
fn the_contracts_command_keys_case_runs_as_its_expectations_say_and_the_game_never_hears_the_key() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(hooks_with(vec![case("command-keys")])));
    let mut w = World::enter(&hooks, &table);
    w.frames(10);
    w.say("/give");
    w.key(F5, &[]);
    // F5 now runs the command: kept from the client, its release too.
    w.key(F5, &[]);
    w.key(ESC, &[]);
    w.say("/give2");
    w.key(FIVE, &[]);
    w.key(F5, &[]);
    w.frames(20);
    assert_eq!(printed(&w.client, 0), expected_console("command-keys"));
    let k = w.keys();
    // The last F5, given to no command any more, went on to the game; the first never did.
    assert_eq!(k.to_game, [(F5, true), (F5, false)]);
    assert_eq!(
        k.of(action("UseQuickSlot_5"), QUICKSLOTS),
        [FakeKeys::key(FIVE, 0)],
        "the game's own key map keeps its key"
    );
    let held = hooks.lock().expect("the hooks");
    let commands = held.as_ref().expect("the hooks").keys().command_keys();
    assert_eq!(commands.len(), 1);
    assert_eq!(
        commands.values().next().expect("one")[0].key,
        FakeKeys::key(FIVE, 0)
    );
}

/// A plugin that asks for a key on `/cap` and tells what it got, gives it to the action named
/// after `/bind`, reads an action's keys on `/of`, and asks what giving the key to an action would
/// do on `/check`.
fn asker() -> Package {
    let manifest = "id = \"test.keys\"\nname = \"Keys\"\nversion = \"0.1.0\"\napi = \"0.10\"\n\
                    [permissions]\n\"act.interactive\" = \"Gives your keys when you ask.\"\n";
    let main = "local token\n\
                commands.add(\"cap\", \"\", function()\n\
                  task.spawn(function()\n\
                    local k = await(bindings.capture())\n\
                    if k then token = k.token print(\"pressed\", k.key) else print(\"cancelled\") end\n\
                  end)\n\
                end)\n\
                commands.add(\"bind\", \"\", function(args)\n\
                  task.spawn(function()\n\
                    local ok, r = pawait(bindings.bind(args, token))\n\
                    print(\"bind\", ok, type(r) == \"table\" and table.concat(r, \",\") or tostring(r))\n\
                  end)\n\
                end)\n\
                commands.add(\"of\", \"\", function(args) print(\"of\", table.concat(bindings.of(args), \",\")) end)\n\
                commands.add(\"check\", \"\", function(args) print(\"check\", bindings.check(args, token).state) end)\n";
    Package {
        origin: "keys".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// Only a key pressed after the prompt is up is the player's answer: the release of a key held
/// from before (the Enter that typed the command, say) is passed over, and the next key pressed
/// and let go is taken, with the keys held as it went down. Meanwhile the game hears no key and
/// no character is typed; once the key is taken both reach the client again.
/// Behaviour: plugins.retail.the-key-prompt-takes-the-players-next-key-before-the-game-hears-it
#[test]
fn the_prompt_takes_the_next_key_pressed_not_the_release_of_one_held_from_before() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(hooks_with(vec![asker()])));
    let mut w = World::enter(&hooks, &table);
    w.frames(10);
    // 7 goes down before the prompt, and the game hears it.
    w.client_key(SEVEN, true);
    w.say("/cap");
    assert_eq!(
        w.keys().catcher,
        Some(Catcher::Host),
        "the prompt has every key"
    );
    assert!(on_typed(&hooks), "and keeps typed characters");
    // Its release, while the prompt is up, is not the answer.
    w.client_key(SEVEN, false);
    w.frames(4);
    assert!(!w.client.chat.iter().any(|l| l.contains("pressed")));
    w.key(F6, &[CONTROL]);
    assert!(
        w.client.chat.iter().any(|l| l.ends_with("pressed Ctrl+F6")),
        "{:?}",
        w.client.chat
    );
    assert_eq!(
        w.keys().to_game,
        [(SEVEN, true)],
        "the game heard only the press before"
    );
    assert_eq!(w.keys().catcher, Some(Catcher::Nobody));
    assert!(!on_typed(&hooks), "typed characters reach the client again");
    let log = take_log(&hooks).join("\n");
    assert!(
        log.contains("bindings: the player pressed Ctrl+F6 for a plugin"),
        "{log}"
    );
}

/// A key given to an action whose row already shows as many keys as a row of the key page holds
/// takes the place of its first, which is bound to nothing; the key comes off what had it, in
/// every map that shares keys; and the client is told each change for its key page's rows.
/// Behaviour: plugins.retail.a-plugin-reads-and-changes-the-players-keys-on-the-clients-own-key-map
#[test]
fn a_key_given_to_a_full_row_takes_the_place_of_its_first_which_is_bound_to_nothing() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(hooks_with(vec![asker()])));
    let mut w = World::enter(&hooks, &table);
    let five = action("UseQuickSlot_5");
    w.keys()
        .maps
        .get_mut(&QUICKSLOTS)
        .expect("the map")
        .extend([(FakeKeys::key(F5, 0), five), (FakeKeys::key(F6, 0), five)]);
    w.frames(10);
    w.say("/of UseQuickSlot_5");
    w.say("/cap");
    w.key(SIX, &[]);
    w.say("/bind UseQuickSlot_5");
    w.say("/of UseQuickSlot_5");
    w.say("/of UseQuickSlot_6");
    let lines = printed(&w.client, 0);
    let tail: Vec<&str> = lines.iter().map(String::as_str).collect();
    assert!(
        tail.ends_with(&[
            "of 5,F5,F6",
            "pressed 6",
            "bind true UseQuickSlot_6",
            "of F5,F6,6",
            "of",
        ]),
        "{tail:?}"
    );
    assert_eq!(
        w.keys().maps[&QUICKSLOTS],
        [
            (FakeKeys::key(F5, 0), five),
            (FakeKeys::key(F6, 0), five),
            (FakeKeys::key(FIVE, 0), DO_NOTHING),
            (FakeKeys::key(SIX, 0), five),
        ]
    );
}

/// While the game's key page waits for a key of its own, the host's prompt waits for it to let
/// go of the keys; and while the key page is on the screen no key is given or taken off, so the
/// page can't undo it.
/// Behaviour: plugins.retail.a-plugin-reads-and-changes-the-players-keys-on-the-clients-own-key-map
#[test]
fn the_prompt_waits_for_the_games_key_page_and_no_key_changes_while_the_page_is_open() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(hooks_with(vec![asker()])));
    let mut w = World::enter(&hooks, &table);
    w.frames(10);
    w.keys().catcher = Some(Catcher::Other);
    w.say("/cap");
    assert_eq!(
        w.keys().catcher,
        Some(Catcher::Other),
        "the key page keeps the keys"
    );
    let log = take_log(&hooks).join("\n");
    assert!(
        log.contains("the key prompt waits: the game's key page is taking a key"),
        "{log}"
    );
    // The key page lets go; the prompt takes the keys.
    w.keys().catcher = Some(Catcher::Nobody);
    w.frames(2);
    assert_eq!(w.keys().catcher, Some(Catcher::Host));
    w.key(SIX, &[]);
    w.keys().page = true;
    w.say("/bind UseQuickSlot_5");
    assert!(
        printed(&w.client, 0)
            .iter()
            .any(|l| l == "bind false the game's key page is open"),
        "{:?}",
        printed(&w.client, 0)
    );
    assert_eq!(
        w.keys().of(action("UseQuickSlot_5"), QUICKSLOTS),
        [FakeKeys::key(FIVE, 0)]
    );
    w.keys().page = false;
    w.say("/bind UseQuickSlot_5");
    assert_eq!(
        w.keys().of(action("UseQuickSlot_5"), QUICKSLOTS),
        [FakeKeys::key(FIVE, 0), FakeKeys::key(SIX, 0)]
    );
}

/// The host's handler of every key, found set with no key asked for, is let go at the frame; and
/// so it is when the host stops.
/// Behaviour: plugins.retail.the-key-prompt-takes-the-players-next-key-before-the-game-hears-it
#[test]
fn the_hosts_handler_of_every_key_is_never_left_set() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(hooks_with(vec![asker()])));
    let mut w = World::enter(&hooks, &table);
    w.frames(4);
    w.keys().catcher = Some(Catcher::Host);
    w.frames(1);
    assert_eq!(w.keys().catcher, Some(Catcher::Nobody));
    let log = take_log(&hooks).join("\n");
    assert!(
        log.contains("the host's key handler was left set and is let go"),
        "{log}"
    );
}

/// A key given to a plugin's command does nothing while the player types into one of the
/// client's lines, which hears it as text; and it is kept in the host's own folder, so a host
/// started again runs the command on it.
/// Behaviour: plugins.retail.a-key-given-to-a-plugins-command-runs-it-and-the-game-never-hears-it
#[test]
fn a_command_key_is_kept_across_starts_and_left_alone_while_the_player_types() {
    let folder =
        std::env::temp_dir().join(format!("dereth-retail-command-keys-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let table = Table::built_in().expect("the table");
    let file = folder
        .join(dereth_plugin_host_retail::host::OWN_DIR)
        .join(dereth_plugin_host_retail::keys::COMMAND_KEYS_FILE);
    {
        let mut h = hooks_with(vec![case("command-keys")]);
        h.keep_in(folder.clone());
        let hooks = Mutex::new(Some(h));
        let mut w = World::enter(&hooks, &table);
        w.frames(10);
        w.say("/give");
        w.key(F5, &[]);
        w.frames(10);
        assert!(
            file.exists(),
            "the command keys are kept in {}",
            file.display()
        );
    }
    let mut h = hooks_with(vec![case("command-keys")]);
    h.keep_in(folder.clone());
    let hooks = Mutex::new(Some(h));
    let mut w = World::enter(&hooks, &table);
    w.frames(10);
    let f5 = |down| Press {
        device: Device::Keyboard,
        offset: F5,
        meta: 0,
        down,
    };
    // Typing in the chat bar: F5 is the client's.
    assert!(!on_key_press(&hooks, f5(true), true));
    assert!(!on_key_press(&hooks, f5(false), false));
    // Not typing: the command runs.
    let from = w.client.chat.len();
    assert!(on_key_press(&hooks, f5(true), false));
    assert!(on_key_press(&hooks, f5(false), false));
    w.frames(6);
    assert_eq!(printed(&w.client, from), ["go 2 true"]);
    let _ = std::fs::remove_dir_all(&folder);
}

/// Without the client's key map the host does not offer `bindings`, and says why.
/// Behaviour: plugins.retail.a-plugin-reads-and-changes-the-players-keys-on-the-clients-own-key-map
#[test]
fn without_the_clients_key_map_bindings_is_not_offered() {
    let table = Table::built_in().expect("the table");
    let mut h = Hooks::with_packages(&table, None, Vec::new()).expect("hooks");
    h.keys_found(false);
    h.use_key_catalogue(catalogue());
    let hooks = Mutex::new(Some(h));
    let mut client = Fake::new(&hooks);
    on_frame(&hooks, &mut client, 0.0);
    let held = hooks.lock().expect("the hooks");
    let caps = &held
        .as_ref()
        .expect("the hooks")
        .host()
        .expect("the host")
        .plugins()
        .config()
        .capabilities;
    assert!(!caps.contains(&dereth_client_sdk::plugin_api::HostCapability::Bindings));
    drop(held);
    let log = take_log(&hooks).join("\n");
    assert!(
        log.contains("the client's key map was not all found: bindings is not offered"),
        "{log}"
    );
    let mut h = hooks_with(Vec::new());
    h.keys_found(true);
    let hooks = Mutex::new(Some(h));
    let mut client = Fake::new(&hooks);
    on_frame(&hooks, &mut client, 0.0);
    let held = hooks.lock().expect("the hooks");
    assert!(held.as_ref().and_then(Hooks::host).is_some_and(|h| h
        .plugins()
        .config()
        .capabilities
        .contains(&dereth_client_sdk::plugin_api::HostCapability::Bindings)));
    let _ = CTRL;
}
