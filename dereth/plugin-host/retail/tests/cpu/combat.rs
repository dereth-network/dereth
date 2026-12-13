//! Combat and spells in the retail client: a plugin's stance change, attack, stop and cast go
//! through the client's own stance key, attack buttons and spell bar paths, so the client's
//! stance, power bar and repeating attacks follow as for the player.

use std::sync::Mutex;

use dereth_client_sdk::net::client_session::testing::{Corpus, Direction};
use dereth_plugin_host_retail::hooks::{
    on_frame, on_line_typed, on_message, on_sent, take_log, Hooks,
};
use dereth_plugin_host_retail::table::Table;

use crate::common::{action_of, actor, screen, seconds, word, Fake};

const MELEE: u32 = 0x0008;
const MISSILE: u32 = 0x000A;
const STANCE: u32 = 0x0053;
const CAST: u32 = 0x004A;
const STOP: u32 = 0x01B7;

/// What the client did for the plugin, by kind: stances, attacks, stops, casts; and the stances
/// Dereth chose otherwise than the recorded player's, and the actions the client wasn't asked
/// for within five seconds: Dereth's own checks held them (an attack until the character stands
/// ready, which the recording's next messages tell; a cast until the spell table is in, which
/// the `dat` tests have), or the plugin's stance can't name the change (one fighting stance to
/// another).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Census {
    done: [usize; 4],
    stance_otherwise: usize,
    kept_back: [usize; 4],
    /// The plugin's attacks the server's answers settled: done, and failed.
    attacks_settled: (usize, usize),
}

fn height_name(h: u32) -> &'static str {
    match h {
        1 => "high",
        3 => "low",
        _ => "medium",
    }
}

/// Replay recording `name`, every recorded stance change, attack, stop and cast made by the
/// plugin instead, at the same moment.
fn replay(name: &str) -> Census {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut census = Census::default();
    // The frame clock: the recording's, or later where an action waited its turn.
    let mut late = 0.0_f64;
    for b in &Corpus::shared(name).blobs {
        let t = seconds(b).max(late);
        client.time = t;
        let kind = action_of(b).filter(|k| [MELEE, MISSILE, STANCE, CAST, STOP].contains(k));
        match (b.dir, kind) {
            (Direction::ServerToClient, _) => on_message(&hooks, &b.payload),
            (_, Some(kind)) => {
                let w = |at| word(&b.payload, at);
                let (line, k) = match kind {
                    STANCE => (
                        format!("/stance {}", if w(12) == 1 { "peace" } else { "combat" }),
                        0,
                    ),
                    MELEE | MISSILE => (
                        format!(
                            "/attack {} {} {}",
                            w(12),
                            height_name(w(16)),
                            f32::from_bits(w(20))
                        ),
                        1,
                    ),
                    STOP => ("/stop".to_owned(), 2),
                    _ => (format!("/spell {} {}", w(16), w(12)), 3),
                };
                let before = (
                    client.stances.len(),
                    client.attacks.len(),
                    client.stops,
                    client.casts.len(),
                );
                assert!(on_line_typed(&hooks, &line), "{line}");
                // The plugin host sends one action at a time, and the stance waits for the
                // character to stand ready: frames a quarter second apart, up to five seconds,
                // until the client is asked.
                for f in 0..20_u32 {
                    late = t + f64::from(f) * 0.25;
                    client.time = late;
                    on_frame(&hooks, &mut client, late);
                    let now = (
                        client.stances.len(),
                        client.attacks.len(),
                        client.stops,
                        client.casts.len(),
                    );
                    if now != before {
                        break;
                    }
                }
                let at = format!("{name}: {line} at {}: {:?}", b.idx, client.chat);
                match k {
                    0 => match client.stances.get(before.0) {
                        Some(&mode) => {
                            census.done[0] += 1;
                            if mode != w(12) {
                                census.stance_otherwise += 1;
                            }
                        }
                        None => census.kept_back[0] += 1,
                    },
                    1 => match client.attacks.get(before.1) {
                        Some(&(height, power)) => {
                            assert_eq!(height, w(16), "{at}");
                            assert!(
                                (power - f32::from_bits(w(20))).abs() <= 0.001,
                                "{at}: power {power}"
                            );
                            assert_eq!(client.selection, w(12), "{at}: the target is selected");
                            census.done[1] += 1;
                        }
                        None => census.kept_back[1] += 1,
                    },
                    2 => {
                        if client.stops > before.2 {
                            census.done[2] += 1;
                        } else {
                            census.kept_back[2] += 1;
                        }
                    }
                    _ => match client.casts.get(before.3) {
                        Some(&spell) => {
                            assert_eq!(spell, w(16), "{at}");
                            assert_eq!(client.selection, w(12), "{at}: the target is selected");
                            census.done[3] += 1;
                        }
                        None => census.kept_back[3] += 1,
                    },
                }
                // The recorded client's stance is the client's.
                if kind == STANCE {
                    client.stance = Some(w(12));
                }
                // The client sends what its own path asked for, and the host hears it go.
                on_sent(&hooks, &b.payload, late);
                // Nothing went through the client's sender for any of them.
                assert!(client.actions.is_empty(), "{at}");
                continue;
            }
            _ => on_sent(&hooks, &b.payload, t),
        }
        on_frame(&hooks, &mut client, t);
    }
    // The client's own swings, stops and stance changes aren't logged as requests not sent.
    let log = take_log(&hooks);
    assert!(
        log.iter()
            .all(|l| !l.starts_with("request not sent: Targeted")
                && !l.starts_with("request not sent: CancelAttack")
                && !l.starts_with("request not sent: ChangeCombatMode")),
        "{name}: {:?}",
        log.iter()
            .filter(|l| l.starts_with("request not sent"))
            .collect::<Vec<_>>()
    );
    let count = |line: &str| client.chat.iter().filter(|l| l.starts_with(line)).count();
    census.attacks_settled = (count("done combat.attack"), count("failed combat.attack"));
    census
}

/// Every recorded stance change, attack and stop, made by a plugin where the player made it: each
/// goes through the client's own path (a stance to the recorded stance, an attack at the recorded
/// height and power at the selected recorded target), and nothing through the client's sender.
/// Casts need the spell table, so the `dat` tests make them. The plugin's attacks settle from the
/// recorded server's answers, as in Dereth.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn stances_attacks_stops_and_casts_go_through_the_clients_own_paths() {
    let census: Vec<(&str, Census)> = [
        "melee-attack-run",
        "early-inventory-and-casting",
        "long-solo-play",
        "requested-death-vitae-salvage",
        "post-relog-attribute-training",
    ]
    .into_iter()
    .map(|name| (name, replay(name)))
    .collect();
    let c = |done, kept_back, attacks_settled| Census {
        done,
        stance_otherwise: 0,
        kept_back,
        attacks_settled,
    };
    // By recording: done and kept back, each as stances, attacks, stops, casts; then the plugin's
    // attacks settled, done and failed (refused by the recorded server, stopped by a recorded
    // stop, or refused by Dereth's own checks, whereupon the client isn't asked).
    assert_eq!(
        census,
        [
            (
                "melee-attack-run",
                c([4, 20, 14, 0], [0, 1, 0, 0], (10, 11))
            ),
            (
                "early-inventory-and-casting",
                c([2, 0, 0, 0], [0, 0, 0, 8], (0, 0))
            ),
            ("long-solo-play", c([28, 6, 33, 0], [1, 15, 0, 37], (8, 13))),
            (
                "requested-death-vitae-salvage",
                c([10, 0, 0, 0], [0, 0, 0, 16], (0, 0))
            ),
            (
                "post-relog-attribute-training",
                c([8, 1, 1, 0], [1, 1, 0, 8], (2, 0))
            ),
        ]
    );
}
