//! Spells cast through a plugin in the retail client: with the installed client's spell table, a
//! plugin's cast goes through the client's own spell bar path, at the selected target.

use std::sync::Mutex;

use dereth_client_sdk::dat::RetailDatStore;
use dereth_client_sdk::net::client_session::testing::{Corpus, Direction};
use dereth_plugin_host_retail::hooks::{on_frame, on_line_typed, on_message, on_sent, Hooks};
use dereth_plugin_host_retail::table::Table;

use crate::common::{action_of, actor, screen, seconds, word, Fake};

const CAST: u32 = 0x004A;
const STANCE: u32 = 0x0053;

/// Replay `name`, every recorded targeted cast made by the plugin instead: how many went through
/// the client's spell bar path with the recorded spell at the selected recorded target, and how
/// many Dereth's own checks held for five seconds.
fn replay(name: &str, store: &RetailDatStore) -> (usize, usize) {
    let table = Table::built_in().expect("the table");
    let mut state = Hooks::with_packages(&table, None, vec![actor()]).expect("hooks");
    state.use_tables(store);
    let hooks = Mutex::new(Some(state));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let (mut cast, mut held, mut late) = (0, 0, 0.0_f64);
    for b in &Corpus::shared(name).blobs {
        let t = seconds(b).max(late);
        client.time = t;
        match (b.dir, action_of(b)) {
            (Direction::ServerToClient, _) => on_message(&hooks, &b.payload),
            (_, Some(CAST)) => {
                let (target, spell) = (word(&b.payload, 12), word(&b.payload, 16));
                let before = client.casts.len();
                assert!(on_line_typed(&hooks, &format!("/spell {spell} {target}")));
                for f in 0..20_u32 {
                    late = t + f64::from(f) * 0.25;
                    client.time = late;
                    on_frame(&hooks, &mut client, late);
                    if client.casts.len() > before {
                        break;
                    }
                }
                match client.casts.get(before) {
                    Some(&s) => {
                        assert_eq!(s, spell, "{name} at {}", b.idx);
                        assert_eq!(client.selection, target, "{name} at {}", b.idx);
                        cast += 1;
                    }
                    None => held += 1,
                }
                on_sent(&hooks, &b.payload, late);
                assert!(client.actions.is_empty(), "nothing through the sender");
                continue;
            }
            (_, Some(STANCE)) => {
                // The recorded client's stance is the client's.
                client.stance = Some(word(&b.payload, 12));
                on_sent(&hooks, &b.payload, t);
            }
            _ => on_sent(&hooks, &b.payload, t),
        }
        on_frame(&hooks, &mut client, t);
    }
    (cast, held)
}

/// Every recorded targeted cast, made by a plugin where the player made it, goes through the
/// client's own spell bar path: the recorded spell, at the recorded target, selected first; none
/// through the client's sender.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_plugins_cast_goes_through_the_clients_spell_bar_at_the_selected_target() {
    let store = RetailDatStore::open_dir(&dereth_dat::testing::dat_dir())
        .expect("the installed data files");
    let census: Vec<(&str, (usize, usize))> = [
        "early-inventory-and-casting",
        "requested-death-vitae-salvage",
        "long-solo-play",
        "post-relog-attribute-training",
    ]
    .into_iter()
    .map(|name| (name, replay(name, &store)))
    .collect();
    // Cast, and held: a cast waits for the last one's end, which the recording's next messages
    // tell, so a recorded cast close behind another is held past the five seconds here.
    assert_eq!(
        census,
        [
            ("early-inventory-and-casting", (8, 0)),
            ("requested-death-vitae-salvage", (6, 10)),
            ("long-solo-play", (27, 10)),
            ("post-relog-attribute-training", (6, 2)),
        ]
    );
}
