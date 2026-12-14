//! A sidecar and the session on the headless client: it logs the character out with
//! `session.logout`, as any plugin may, and with `--exit-with-plugin` its going ends the run.
//! Fixture: the shipped retail DAT records, long-solo-play's recorded login into the world and
//! the minutes after it, and a sidecar on a thread of the test.

use dereth_client_sdk::plugin_api::Value;
use dereth_client_sdk::plugin_remote::{Dir, MirrorFrame};
use dereth_headless::run::Options;
use dereth_headless::{parse, run};

use super::sidecar;

/// The player's character's creation, the first the client is told of it in the world.
const PLAYER_CREATE: u32 = 0xF746;
/// The client's log-off.
const LOG_OFF: u32 = 0xF653;

fn kinds(f: &MirrorFrame, dir: Dir) -> impl Iterator<Item = u32> + '_ {
    f.messages
        .iter()
        .filter(move |m| m.dir == dir)
        .filter_map(|m| Some(u32::from_le_bytes(m.bytes.get(..4)?.try_into().ok()?)))
}

fn options(file: &std::path::Path) -> Options {
    Options {
        dat_dir: dereth_client_sdk::dat::testing::dat_dir(),
        plugin_listen: Some(file.to_path_buf()),
        ..Options::default()
    }
}

/// Behaviour: plugins.remote.a-plugin-in-its-own-process-logs-the-character-out
/// Thirty frames into the world the sidecar asks for `session.logout`: it is answered with the
/// action's id, and the client's log-off goes out among the messages it sent.
///
/// Falsified by a host that does not carry out a pre-game operation for a plugin in its own
/// process: the call fails, and no log-off is sent.
#[test]
fn a_sidecar_logs_the_character_out() {
    dereth_client_sdk::dat::testing::require_dats();
    let file = sidecar::endpoint_file("sidecar-logout");
    let mut in_world = None;
    let side = sidecar::start(&file, sidecar::manifest("test.logout"), move |f| {
        if in_world.is_none() && kinds(f, Dir::Received).any(|k| k == PLAYER_CREATE) {
            in_world = Some(f.n);
        }
        Some(if in_world.is_some_and(|n| f.n == n + 30) {
            vec![(
                "act.request".to_owned(),
                Value::map()
                    .with("action", "session.logout")
                    .with("args", Value::map()),
            )]
        } else {
            Vec::new()
        })
    });
    let commands = parse(
        "plugin wait test.logout\n\
         login long-solo-play +Aldric\n\
         replay 30\n\
         quit\n",
    )
    .expect("the script parses");
    let mut out: Vec<u8> = Vec::new();
    let ran = run(&commands, &options(&file), &mut out);
    let text = String::from_utf8(out).expect("text");
    ran.unwrap_or_else(|e| panic!("{e}\n{text}"));
    let heard = side
        .join()
        .expect("the sidecar's thread")
        .unwrap_or_else(|e| panic!("{e}\n{text}"));
    let _ = std::fs::remove_dir_all(file.parent().expect("its folder"));
    assert!(
        matches!(heard.answers.as_slice(), [(1, Ok(Value::Int(_)))]),
        "{:?}",
        heard.answers
    );
    let asked_at = heard
        .frames
        .iter()
        .position(|f| kinds(f, Dir::Received).any(|k| k == PLAYER_CREATE))
        .expect("the character entered the world")
        + 30;
    let logged_off = heard.frames[asked_at..]
        .iter()
        .any(|f| kinds(f, Dir::Sent).any(|k| k == LOG_OFF));
    assert!(logged_off, "no log-off was sent after the sidecar asked");
}

/// Behaviour: plugins.remote.the-headless-client-ends-with-the-sidecar-it-was-told-to-end-with
/// With `--exit-with-plugin`, the sidecar goes a hundred frames into the world: the run ends
/// there, before the replay's minute is done, saying so, as a `quit` would end it.
///
/// Falsified by a client that runs on without the plugin: the replay goes on to its end.
#[test]
fn the_headless_client_ends_when_its_sidecar_goes() {
    dereth_client_sdk::dat::testing::require_dats();
    let file = sidecar::endpoint_file("sidecar-exit");
    let mut in_world = None;
    let side = sidecar::start(&file, sidecar::manifest("test.leaving"), move |f| {
        if in_world.is_none() && kinds(f, Dir::Received).any(|k| k == PLAYER_CREATE) {
            in_world = Some(f.n);
        }
        if in_world.is_some_and(|n| f.n >= n + 100) {
            None
        } else {
            Some(Vec::new())
        }
    });
    let commands = parse(
        "plugin wait test.leaving\n\
         login long-solo-play +Aldric\n\
         replay 60\n\
         quit\n",
    )
    .expect("the script parses");
    let opts = Options {
        exit_with_plugin: Some("test.leaving".into()),
        ..options(&file)
    };
    let mut out: Vec<u8> = Vec::new();
    let ran = run(&commands, &opts, &mut out);
    let text = String::from_utf8(out).expect("text");
    ran.unwrap_or_else(|e| panic!("{e}\n{text}"));
    side.join()
        .expect("the sidecar's thread")
        .unwrap_or_else(|e| panic!("{e}\n{text}"));
    let _ = std::fs::remove_dir_all(file.parent().expect("its folder"));
    assert!(
        text.lines()
            .any(|l| l.starts_with("plugin test.leaving went")),
        "{text}"
    );
    assert!(
        !text
            .lines()
            .any(|l| l.starts_with("replay ") || l.starts_with("quit ")),
        "{text}"
    );
    assert!(opts.stop.load(std::sync::atomic::Ordering::Relaxed));
}
