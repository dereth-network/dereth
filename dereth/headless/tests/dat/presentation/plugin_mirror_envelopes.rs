//! A sidecar in mirror mode on the headless client, the client a sidecar runs on: the game events
//! it is sent come in their ordered-event envelopes, as they crossed the wire, through the real
//! application's own delivery of the session's events.
//! Fixture: the shipped retail DAT records, long-solo-play's recorded login into the world and the
//! first minute after it, and a sidecar on a thread of the test.

use std::collections::BTreeSet;

use dereth_client_sdk::plugin_remote::Dir;
use dereth_headless::run::Options;
use dereth_headless::{parse, run};

use super::sidecar;

/// The ordered-event envelope's type.
const ORDERED_EVENT: u32 = 0xF7B0;

/// `Login_PlayerDescription`, the game event the client gets its character from.
const PLAYER_DESCRIPTION: u32 = 0x0013;

fn dword(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Behaviour: plugins.remote.a-mirror-plugin-keeps-its-own-copy-and-its-action-is-carried-out-and-answered
/// The sidecar connects before the login, in lockstep, and hears the login and a minute of play:
/// every game event of a type that came in an envelope came in one, and many did, the player's
/// description among them.
///
/// Falsified by a client that hands its frame hook each session event on its own: the envelope,
/// told as an event of its own just before its game event, is lost, and every game event arrives
/// bare, as it did on a live server.
#[test]
fn a_sidecar_on_the_headless_client_hears_game_events_in_their_envelopes() {
    dereth_client_sdk::dat::testing::require_dats();
    let file = sidecar::endpoint_file("mirror-envelopes");
    let side = sidecar::start(&file, sidecar::manifest("test.envelopes"), |_| {
        Some(Vec::new())
    });
    let opts = Options {
        dat_dir: dereth_client_sdk::dat::testing::dat_dir(),
        plugin_listen: Some(file.clone()),
        ..Options::default()
    };
    let commands = parse(
        "plugin wait test.envelopes\n\
         login long-solo-play +Aldric\n\
         replay 60\n\
         quit\n",
    )
    .expect("the script parses");
    let mut out: Vec<u8> = Vec::new();
    let ran = run(&commands, &opts, &mut out);
    let text = String::from_utf8(out).expect("text");
    ran.unwrap_or_else(|e| panic!("{e}\n{text}"));
    let heard = side
        .join()
        .expect("the sidecar's thread")
        .unwrap_or_else(|e| panic!("{e}\n{text}"));
    let _ = std::fs::remove_dir_all(file.parent().expect("its folder"));
    // The type of each game event that came in an envelope, and of each message that came bare.
    let mut enveloped = BTreeSet::new();
    let mut bare = BTreeSet::new();
    let mut ordered = 0;
    for m in heard.frames.iter().flat_map(|f| &f.messages) {
        if m.dir != Dir::Received {
            continue;
        }
        match dword(&m.bytes, 0) {
            Some(ORDERED_EVENT) => {
                ordered += 1;
                enveloped.extend(dword(&m.bytes, 12));
            }
            Some(t) => {
                bare.insert(t);
            }
            None => {}
        }
    }
    assert!(
        ordered >= 20,
        "{ordered} game events in envelopes over {} frames",
        heard.frames.len()
    );
    let both: Vec<String> = enveloped
        .intersection(&bare)
        .map(|t| format!("0x{t:04X}"))
        .collect();
    assert!(both.is_empty(), "these came bare too: {both:?}");
    // The player's description is a game event too, ordered like the rest: it came in its
    // envelope, never bare.
    assert!(
        enveloped.contains(&PLAYER_DESCRIPTION) && !bare.contains(&PLAYER_DESCRIPTION),
        "the player's description came bare"
    );
}
