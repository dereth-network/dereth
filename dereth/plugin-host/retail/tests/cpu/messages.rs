//! The message stream plugins read in the retail client: every message the client receives and
//! sends, as the client handles it.

use std::sync::Mutex;

use dereth_client_sdk::net::client_session::testing::{Corpus, CorpusBlob, Direction};
use dereth_client_sdk::plugins::Package;
use dereth_plugin_host_retail::hooks::{on_frame, on_line_typed, on_message, on_sent, Hooks};
use dereth_plugin_host_retail::table::Table;

use crate::common::{screen, Fake};

fn seconds(b: &CorpusBlob) -> f64 {
    #[allow(clippy::cast_precision_loss)] // microseconds in an hour's recording
    let micros = b.t_rel_micros as f64;
    micros / 1e6
}

/// A plugin that counts the messages it hears by direction, and tells the count on `/count`.
fn counter() -> Package {
    let manifest = "id = \"test.counter\"\nname = \"Counter\"\nversion = \"0.1.0\"\napi = \"0.3\"\n\
                    contexts = [\"pregame\", \"world\"]\n\n[permissions]\nmessages = \"Counts.\"\n\n\
                    [capabilities]\nrequired = [\"messages\"]\n";
    let main = "local n = { received = 0, sent = 0 }\n\
                messages.on(\"any\", function(m) n[m.dir] = n[m.dir] + 1 end)\n\
                local enters = 0\n\
                messages.on(\"Login_SendEnterWorld\", function(m) enters = enters + 1 end)\n\
                commands.add(\"count\", \"\", function()\n\
                \tchat.print(string.format(\"received %d sent %d enters %d\", n.received, n.sent, enters))\n\
                end)\n";
    Package {
        origin: "counter".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// Behaviour: plugins.retail.a-plugin-hears-the-messages-the-client-receives-and-sends
#[test]
fn a_plugin_hears_the_messages_the_client_receives_and_sends() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![counter()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    let blobs = &Corpus::shared("melee-attack-run").blobs;
    // The plugin is loaded before the first message, as the host is at the client's start.
    on_frame(&hooks, &mut client, 0.0);
    let (mut received, mut sent, mut enters) = (0, 0, 0);
    for b in blobs.iter().take(400) {
        match b.dir {
            Direction::ServerToClient => {
                on_message(&hooks, &b.payload);
                received += 1;
            }
            Direction::ClientToServer => {
                on_sent(&hooks, &b.payload, seconds(b));
                sent += 1;
                enters += usize::from(b.opcode == 0xF657);
            }
        }
        // A frame now and then, as the client's frames come between its messages.
        on_frame(&hooks, &mut client, seconds(b));
    }
    assert!(received > 0 && sent > 0 && enters == 1);
    assert!(on_line_typed(&hooks, "/count"));
    on_frame(&hooks, &mut client, 1e4);
    let told = client.chat.last().expect("the count is told").clone();
    // Every message the host took in, both ways; the received ones it could route (a message of
    // a type the client never receives is not taken in).
    let parse = |key: &str| -> usize {
        told.split_whitespace()
            .skip_while(|w| *w != key)
            .nth(1)
            .and_then(|n| n.parse().ok())
            .unwrap_or(0)
    };
    assert_eq!(parse("sent"), sent, "{told}");
    assert_eq!(parse("enters"), enters, "{told}");
    assert!(
        parse("received") > 0 && parse("received") <= received,
        "{told}"
    );
}
