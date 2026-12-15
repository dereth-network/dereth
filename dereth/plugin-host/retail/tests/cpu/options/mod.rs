//! The client's options, set by plugins through the client's own setter and read back.

use crate::common::{actor, frames, hooks_with, into_world, screen, Fake};
use dereth_plugin_host_retail::hooks::{on_frame, on_line_typed, take_log, Hooks};
use dereth_plugin_host_retail::table::Table;
use std::sync::Mutex;

/// The default option words, as Dereth's model has them: Coordinates on Radar on.
const DEFAULT_OPTIONS: (u32, u32) = (
    dereth_client_sdk::model::player::options::DEFAULT_OPTIONS,
    dereth_client_sdk::model::player::options::DEFAULT_OPTIONS2,
);
/// Coordinates on Radar's number.
const COORDINATES_ON_RADAR: u32 = 20;

/// A plugin's on/off option goes to the client's own setter, as the options panel's checkbox
/// does, under the option's number (the number the client sends when it saves the option), and
/// the plugin's promise settles once the client's own copy shows it; the options plugins read are
/// the client's, so a change the player makes in the client's own panel reaches them too.
/// Behaviour: plugins.retail.a-plugins-option-goes-through-the-clients-own-setter
#[test]
fn a_plugins_option_goes_through_the_clients_own_setter_and_is_read_back() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_with(&table, vec![actor()]);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    client.options = Some(DEFAULT_OPTIONS);
    let now = into_world(&hooks, &mut client, "early-inventory-and-casting");
    assert!(on_line_typed(&hooks, "/opt coordinates_on_radar off"));
    let now = frames(&hooks, &mut client, now, 3);
    assert_eq!(client.options_set, [(COORDINATES_ON_RADAR, false)]);
    assert!(
        !client
            .player_options_now()
            .get(COORDINATES_ON_RADAR as usize),
        "the client's copy"
    );
    assert!(
        client.chat.iter().any(|l| l == "done character.set_option"),
        "{:?}",
        client.chat
    );
    // Nothing goes out through the client's sender: the client sends the option itself.
    assert!(client.actions.is_empty());
    assert!(on_line_typed(&hooks, "/optread coordinates_on_radar"));
    let now = frames(&hooks, &mut client, now, 1);
    assert!(
        client
            .chat
            .iter()
            .any(|l| l == "option coordinates_on_radar false"),
        "{:?}",
        client.chat
    );
    // The player turns it back on in the client's own panel: the plugins read it so.
    client.options = Some(DEFAULT_OPTIONS);
    assert!(on_line_typed(&hooks, "/optread coordinates_on_radar"));
    frames(&hooks, &mut client, now, 1);
    assert!(
        client
            .chat
            .iter()
            .any(|l| l == "option coordinates_on_radar true"),
        "{:?}",
        client.chat
    );
    let log = take_log(&hooks).join("\n");
    assert!(log.contains("option 20 false"), "{log}");
}

/// An option the client's setter does not take is not settled as done: the plugin's promise
/// fails as it times out, since the client's own copy never shows it.
/// Behaviour: plugins.retail.a-plugins-option-goes-through-the-clients-own-setter
#[test]
fn an_option_the_client_does_not_take_is_not_settled_as_done() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_with(&table, vec![actor()]);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    client.options = Some(DEFAULT_OPTIONS);
    client.options_refused = true;
    let now = into_world(&hooks, &mut client, "early-inventory-and-casting");
    assert!(on_line_typed(&hooks, "/opt coordinates_on_radar off"));
    frames(&hooks, &mut client, now, 5);
    assert_eq!(client.options_set, [(COORDINATES_ON_RADAR, false)]);
    assert!(
        client
            .chat
            .iter()
            .any(|l| l == "failed character.set_option timeout"),
        "{:?}",
        client.chat
    );
}

/// Every on/off option a plugin names reaches the client's setter under the number the client
/// itself gives it.
/// Behaviour: plugins.retail.a-plugins-option-goes-through-the-clients-own-setter
#[test]
fn every_option_reaches_the_clients_setter_under_its_own_number() {
    use dereth_client_sdk::model::player::options::PLAYER_OPTIONS;
    let table = Table::built_in().expect("the table");
    let hooks = hooks_with(&table, vec![actor()]);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    client.options = Some(DEFAULT_OPTIONS);
    let mut now = into_world(&hooks, &mut client, "early-inventory-and-casting");
    let mut want = Vec::new();
    for o in dereth_client_sdk::contract::view::PlayerOption::ALL {
        let name = dereth_client_sdk::plugins::actions::option_name(o);
        let number = dereth_client_sdk::runtime::hud::option_ordinal(o);
        let on = !client.player_options_now().get(number);
        assert!(on_line_typed(
            &hooks,
            &format!("/opt {name} {}", if on { "on" } else { "off" })
        ));
        // Frames a quarter of a second apart: the session, with no messages from the server,
        // would end after two minutes.
        for _ in 0..2 {
            now += 0.25;
            client.time = now;
            on_frame(&hooks, &mut client, now);
        }
        want.push((u32::try_from(number).expect("small"), on));
        assert_eq!(
            client.player_options_now().get(number),
            on,
            "{name}: {:?} {:?}",
            client.options_set,
            client.chat
        );
    }
    // Each a number of its own, among the client's options.
    let mut numbers: Vec<u32> = want.iter().map(|(n, _)| *n).collect();
    numbers.sort_unstable();
    numbers.dedup();
    assert_eq!(numbers.len(), want.len());
    assert!(numbers.iter().all(|&n| (n as usize) < PLAYER_OPTIONS.len()));
    assert_eq!(client.options_set, want);
}

/// Where the client's setter of options wasn't found, a plugin's option fails at once as
/// `unavailable`, with why, and nothing reaches the client.
/// Behaviour: plugins.retail.a-plugins-option-goes-through-the-clients-own-setter
#[test]
fn without_the_clients_option_setter_an_option_fails_at_once_with_why() {
    let table = Table::built_in().expect("the table");
    let mut state = Hooks::with_packages(&table, None, vec![actor()]).expect("hooks");
    state.missing(
        &["character.set_option"],
        "set-option was not found in the client",
    );
    let hooks = Mutex::new(Some(state));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    client.options = Some(DEFAULT_OPTIONS);
    let now = into_world(&hooks, &mut client, "early-inventory-and-casting");
    assert!(on_line_typed(&hooks, "/opt coordinates_on_radar off"));
    frames(&hooks, &mut client, now, 2);
    assert!(
        client.chat.contains(
            &"failed character.set_option unavailable (set-option was not found in the client)"
                .to_owned()
        ),
        "{:?}",
        client.chat
    );
    assert!(client.options_set.is_empty());
}
