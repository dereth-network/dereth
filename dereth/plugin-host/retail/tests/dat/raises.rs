//! Raising an attribute, a vital and a skill through a plugin in the retail client: the
//! experience each costs is read from the installed client's tables, as Dereth's client reads it,
//! and the raise goes out through the client's own sender of game actions.
//!
//! A plugin's raise is one rank. The recorded player raised one rank or ten (the panel's second
//! button); where they raised one, the plugin's raise is their message byte for byte, and where
//! they raised ten, it is the same message for one rank, at the one-rank cost.

use std::sync::Mutex;

use dereth_client_sdk::contract::GameView;
use dereth_client_sdk::dat::RetailDatStore;
use dereth_client_sdk::net::client_session::testing::{Corpus, CorpusBlob, Direction};
use dereth_plugin_host_retail::hooks::{on_frame, on_message, on_sent, Hooks};
use dereth_plugin_host_retail::table::Table;

use crate::common::{act, action_of, actor, same_but_number, screen, seconds, word, Fake};

/// The raises' game actions: a vital, an attribute and a skill.
const VITAL: u32 = 0x0044;
const ATTRIBUTE: u32 = 0x0045;
const SKILL: u32 = 0x0046;

/// What raising a stat one rank and ten ranks costs, as the host's model has it now.
fn costs(hooks: &Mutex<Option<Hooks>>, kind: u32, id: u32) -> Option<(u32, u32)> {
    let held = hooks.lock().expect("the hooks");
    let view = held.as_ref()?.game().view();
    match kind {
        VITAL => view
            .attribute_advancement(id, true)
            .map(|a| (a.cost_to_raise, a.cost_to_raise_10)),
        ATTRIBUTE => view
            .attribute_advancement(id, false)
            .map(|a| (a.cost_to_raise, a.cost_to_raise_10)),
        _ => view
            .skill_advancement(id)
            .map(|a| (a.cost_to_raise, a.cost_to_raise_10)),
    }
}

/// Every raise the recorded player made, made instead by a plugin at the same moment, goes out as
/// the retail client's message for a one-rank raise of the same stat, each under the client's
/// next action number: byte for byte where the player raised one rank, and at the one-rank cost
/// where they raised ten.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
/// Replay recording `name` with every raise made by the plugin instead; answers how many of each
/// kind (vital, attribute, skill) were of one rank and of ten.
fn replay(name: &str, store: &RetailDatStore) -> [[usize; 2]; 3] {
    let table = Table::built_in().expect("the table");
    let mut state = Hooks::with_packages(&table, None, vec![actor()]).expect("hooks");
    state.use_tables(store);
    let hooks = Mutex::new(Some(state));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let blobs: &[CorpusBlob] = &Corpus::shared(name).blobs;
    // Each kind's raises: of one rank, and of ten.
    let (mut raised, mut late) = ([[0_usize; 2]; 3], 0.0_f64);
    for b in blobs {
        let t = seconds(b).max(late);
        client.time = t;
        match (b.dir, action_of(b)) {
            (Direction::ServerToClient, _) => on_message(&hooks, &b.payload),
            (_, Some(kind @ (VITAL | ATTRIBUTE | SKILL))) => {
                let (verb, k) = match kind {
                    VITAL => ("vital", 0),
                    ATTRIBUTE => ("raise", 1),
                    _ => ("skill", 2),
                };
                let (id, amount) = (word(&b.payload, 12), word(&b.payload, 16));
                let (one, ten) = costs(&hooks, kind, id).expect("the stat's costs");
                let ranks = if amount == one {
                    0
                } else {
                    assert_eq!(
                        amount, ten,
                        "{name}: the raise at {} is one rank or ten",
                        b.idx
                    );
                    1
                };
                let mut want = b.payload.clone();
                want[16..20].copy_from_slice(&one.to_le_bytes());
                let line = format!("/{verb} {id}");
                let before = client.actions.len();
                late = act(&hooks, &mut client, &line, t, 1);
                let sent = &client.actions[before..];
                assert_eq!(
                    sent.len(),
                    1,
                    "{name}: {line} at {}: {:?}",
                    b.idx,
                    client.chat
                );
                assert!(
                    same_but_number(&sent[0], &want, client.number),
                    "{name}: {line} at {}: sent {:02X?}, the client sent {:02X?}",
                    b.idx,
                    sent[0],
                    b.payload
                );
                raised[k][ranks] += 1;
                continue;
            }
            _ => on_sent(&hooks, &b.payload, t),
        }
        on_frame(&hooks, &mut client, t);
    }
    raised
}

/// Every raise the recorded players made, made instead by a plugin at the same moment, goes out as
/// the retail client's message for a one-rank raise of the same stat, each under the client's
/// next action number: byte for byte where the player raised one rank, and at the one-rank cost
/// where they raised ten.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn every_raise_goes_out_as_the_retail_clients_own_one_rank_raise() {
    let store = RetailDatStore::open_dir(&dereth_dat::testing::dat_dir())
        .expect("the installed data files");
    let census: Vec<(&str, [[usize; 2]; 3])> = [
        "short-play-with-training",
        "long-solo-play",
        "post-relog-attribute-training",
    ]
    .into_iter()
    .map(|name| (name, replay(name, &store)))
    .collect();
    // Of one rank and of ten, by recording: vitals, attributes, skills. Eighteen raises of one
    // rank are compared byte for byte; the bulk training session raised ten at a time.
    assert_eq!(
        census,
        [
            ("short-play-with-training", [[1, 0], [1, 1], [2, 0]]),
            ("long-solo-play", [[3, 0], [2, 0], [9, 0]]),
            (
                "post-relog-attribute-training",
                [[0, 60], [0, 114], [0, 23]]
            ),
        ]
    );
}
