//! The host's model of the game, kept from the client's messages in both directions as the
//! client handles them, against the model Dereth's own client builds from the same recordings
//! (its conformance driver, fed the recorded datagrams).

use std::collections::BTreeMap;

use dereth_client_sdk::model::World;
use dereth_client_sdk::net::client_session::testing::{Corpus, CorpusBlob, Direction};
use dereth_client_sdk::runtime::frame_hook::SessionPhase;
use dereth_plugin_host_retail::game::Game;
use dereth_testkit::plugins::PluginRun;

/// The recordings that reach the world once (Dereth's driver follows a recording's first entry).
const SESSIONS: &[&str] = &[
    "long-solo-play",
    "early-inventory-and-casting",
    "fellowship-one-vassal",
    "house-purchase-and-trade",
    "melee-attack-run",
    "short-play-with-training",
];

/// How far apart the comparisons are, in the recording's seconds after the entry.
const EVERY: f64 = 30.0;
/// The quiet a comparison waits for: no message within this many seconds either side of it, so
/// that both models have taken in the same messages whatever their clocks' small offsets.
const QUIET: f64 = 2.0;

fn seconds(b: &CorpusBlob) -> f64 {
    #[allow(clippy::cast_precision_loss)] // microseconds in an hour's recording
    let micros = b.t_rel_micros as f64;
    micros / 1e6
}

/// A message of the recording handed over as the client hands it to the host.
fn hand_over(game: &mut Game, b: &CorpusBlob) {
    let t = seconds(b);
    match b.dir {
        Direction::ServerToClient => {
            game.received(&b.payload);
            game.apply(t);
        }
        Direction::ClientToServer => game.sent(&b.payload, t),
    }
}

/// Every object of a model, by id: its public description.
fn objects(w: &World) -> BTreeMap<u32, String> {
    w.tables
        .weenies
        .iter()
        .map(|(id, o)| (id.0, format!("{:?}", o.pwd)))
        .collect()
}

/// Behaviour: plugins.retail.the-host-keeps-dereths-own-model-from-the-clients-messages
#[test]
fn the_hosts_model_matches_dereths_own_object_for_object_on_six_recordings() {
    let mut compared = 0;
    for &session in SESSIONS {
        let blobs = &Corpus::shared(session).blobs;
        let times: Vec<f64> = blobs.iter().map(seconds).collect();
        let mut game = Game::new();
        let mut next = 0;
        // Into the world, as the client went.
        let entered = loop {
            let b = blobs
                .get(next)
                .unwrap_or_else(|| panic!("{session} never reached the world"));
            hand_over(&mut game, b);
            next += 1;
            if game.facts().phase == SessionPhase::InWorld {
                break seconds(b);
            }
        };
        let mut dereth = PluginRun::new();
        dereth.login(session, None);
        let mut at = entered;
        let mut mark = entered + EVERY;
        while mark < times[times.len() - 1] {
            // The middle of the first quiet stretch after the mark.
            let Some(until) = times
                .windows(2)
                .find(|w| w[0] >= mark && w[1] - w[0] >= QUIET)
                .map(|w| (w[0] + w[1]) / 2.0)
            else {
                break;
            };
            while next < blobs.len() && times[next] <= until {
                hand_over(&mut game, &blobs[next]);
                next += 1;
            }
            game.apply(until);
            dereth.advance(until - at);
            at = until;
            mark = until + EVERY;
            let theirs = dereth.world_mut();
            assert_eq!(
                game.world().player,
                theirs.player,
                "{session} at {until:.1}: the player"
            );
            let (ours, theirs) = (objects(game.world()), objects(theirs));
            for (id, d) in &ours {
                assert_eq!(
                    Some(d),
                    theirs.get(id),
                    "{session} at {until:.1}: object {id:#010X}"
                );
            }
            assert_eq!(ours.len(), theirs.len(), "{session} at {until:.1}: objects");
            compared += 1;
        }
    }
    // The recordings' play, every half minute.
    assert!(compared >= 70, "only {compared} comparisons");
}
