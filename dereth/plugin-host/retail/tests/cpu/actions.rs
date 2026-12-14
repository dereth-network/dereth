//! The plugins' actions in the retail client: Dereth's interaction step makes the requests, and
//! those the client keeps no state of its own for go out through the client's own sender of game
//! actions, under its own action numbers, as the bytes Dereth's client sends. An action the host
//! can't carry out yet fails at once as `unavailable`.
//!
//! The server's questions to the player and its audit of the plugins: a question that is a
//! plugin's to answer by Dereth's own rule opens no dialog and is answered through the client's
//! own sender, every other question goes on to the client's own dialog, and the audit is answered
//! with Dereth's own answer, never the client's.

use std::sync::Mutex;

use dereth_client_sdk::model::questions::Ender;
use dereth_client_sdk::model::Request;
use dereth_client_sdk::net::client_session::testing::{Corpus, CorpusBlob, Direction};
use dereth_client_sdk::net::client_session::SessionEvent;
use dereth_client_sdk::plugins::{Package, PluginHook};
use dereth_client_sdk::primitives::ObjectId;
use dereth_client_sdk::protocol::actions::{pack_action, unpack_action};
use dereth_client_sdk::protocol::admin::{AdminQueryPlugin, AdminQueryPluginList};
use dereth_client_sdk::protocol::comms::{
    CharacterConfirmationDone, CharacterConfirmationRequest, CharacterConfirmationResponse,
};
use dereth_client_sdk::protocol::events::pack_event;
use dereth_client_sdk::protocol::social::FellowshipCreate;
use dereth_client_sdk::protocol::{write_blob, Message, Opcode};
use dereth_client_sdk::runtime::frame_hook::{audit_reply, AuditReply};
use dereth_client_sdk::runtime::requests;
use dereth_plugin_host_retail::game::Game;
use dereth_plugin_host_retail::hooks::{
    on_audit, on_frame, on_line_typed, on_message, on_question, on_sent, stamped, take_log,
    AuditAsked, Hooks, LOG_MESSAGES_FOR,
};
use dereth_plugin_host_retail::host::{Host, Seen};
use dereth_plugin_host_retail::table::Table;

use crate::common::{act, action_of, actor, same_but_number, screen, seconds, word, Fake};

/// The fellowship's game actions.
const CREATE: u32 = 0x00A2;
const QUIT: u32 = 0x00A3;
const RECRUIT: u32 = 0x00A5;
const NEW_LEADER: u32 = 0x0290;

/// Replay the recording `name`'s server messages until the player is in the world.
fn into_world(hooks: &Mutex<Option<Hooks>>, client: &mut Fake<'_>, name: &str) -> f64 {
    for b in &Corpus::shared(name).blobs {
        let t = seconds(b);
        if b.dir == Direction::ServerToClient {
            on_message(hooks, &b.payload);
        } else {
            on_sent(hooks, &b.payload, t);
        }
        on_frame(hooks, client, t);
        let held = hooks.lock().expect("the hooks");
        if held
            .as_ref()
            .is_some_and(|h| h.game().world().player.is_some())
        {
            return t;
        }
    }
    panic!("{name} never put the player in the world");
}

/// The fellowship's actions, made by a plugin where the recorded player made them, go out as the
/// bytes the retail client sent, each under the client's next action number: a fellowship made,
/// players recruited, the leadership handed on, and the fellowship left (a leader leaving hands
/// the leadership on first, as the client does).
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn the_fellowships_actions_go_out_as_the_retail_clients_own_bytes() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let blobs = &Corpus::shared("fellowship-two-monarch").blobs;
    let mut compared = Vec::new();
    let mut i = 0;
    // The frame clock: a recording's time, or later where an action waited for the one before.
    let mut late = 0.0_f64;
    while i < blobs.len() {
        let b = &blobs[i];
        let t = seconds(b).max(late);
        client.time = t;
        match (b.dir, action_of(b)) {
            (Direction::ServerToClient, _) => on_message(&hooks, &b.payload),
            (_, Some(kind @ (CREATE | RECRUIT | NEW_LEADER | QUIT))) => {
                // A leader's leave is the hand-over and the leave together.
                let leave =
                    kind == NEW_LEADER && blobs.get(i + 1).and_then(action_of) == Some(QUIT);
                let mut body = unpack_action(&b.payload).expect("an action").body;
                let line = match kind {
                    CREATE => format!(
                        "/fcreate {}",
                        FellowshipCreate::read(&mut body).expect("a create").name
                    ),
                    QUIT => "/fquit".to_owned(),
                    _ if leave => "/fquit".to_owned(),
                    RECRUIT => format!("/frecruit {}", word(&b.payload, 12)),
                    _ => format!("/fleader {}", word(&b.payload, 12)),
                };
                let want: Vec<&CorpusBlob> = blobs[i..=i + usize::from(leave)].iter().collect();
                let before = client.actions.len();
                late = act(&hooks, &mut client, &line, t, want.len());
                let sent = &client.actions[before..];
                assert_eq!(
                    sent.len(),
                    want.len(),
                    "{line} at {}: {:?}",
                    b.idx,
                    client.chat
                );
                let first = client.number + 1 - u32::try_from(want.len()).unwrap();
                for (k, (s, w)) in sent.iter().zip(&want).enumerate() {
                    assert!(
                        same_but_number(s, &w.payload, first + u32::try_from(k).unwrap()),
                        "{line} at {}: sent {s:02X?}, the client sent {:02X?}",
                        w.idx,
                        w.payload
                    );
                }
                compared.push(line);
                i += want.len();
                continue;
            }
            _ => on_sent(&hooks, &b.payload, t),
        }
        on_frame(&hooks, &mut client, t);
        i += 1;
    }
    // Every one of the recording's fellowship actions was made by the plugin.
    assert_eq!(compared.len(), 12, "{compared:?}");
}

/// A fellowship action the client's own checks would not send fails at once as `refused by the
/// client`, with nothing sent, never waiting out its time: a recruit while the character is in no
/// fellowship, a recruit of a player the client doesn't know (someone out of sight), and the
/// leadership handed to someone not in the fellowship. A recruit of a player it knows, in a
/// fellowship, goes.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_fellowship_action_the_client_would_not_send_fails_at_once_as_refused_by_the_client() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let blobs = &Corpus::shared("fellowship-two-monarch").blobs;
    let first_recruit = blobs
        .iter()
        .position(|b| action_of(b) == Some(RECRUIT))
        .expect("a recruit");
    let target = word(&blobs[first_recruit].payload, 12);
    let unknown = 0x5000_0BAD_u32;
    // Typed, then frames until the plugin hears how it ended: it fails within a frame or two.
    let refused = |hooks: &Mutex<Option<Hooks>>, client: &mut Fake<'_>, line: &str, t: f64| {
        let before = client.actions.len();
        client.chat.clear();
        assert!(on_line_typed(hooks, line), "{line}");
        for k in 1..=3 {
            let now = t + 0.1 * f64::from(k);
            client.time = now;
            on_frame(hooks, client, now);
        }
        assert_eq!(client.actions.len(), before, "{line}: nothing sent");
        client.chat.clone()
    };
    let mut late = 0.0_f64;
    let mut i = 0;
    while i < first_recruit {
        let b = &blobs[i];
        let t = seconds(b).max(late);
        client.time = t;
        match (b.dir, action_of(b)) {
            (Direction::ServerToClient, _) => on_message(&hooks, &b.payload),
            (_, Some(CREATE)) => {
                // In no fellowship yet: a recruit is refused by the client.
                let chat = refused(&hooks, &mut client, &format!("/frecruit {target}"), t);
                assert!(
                    chat.iter()
                        .any(|l| l == "failed social.fellowship_recruit refused by the client"),
                    "{chat:?}"
                );
                let mut body = unpack_action(&b.payload).expect("an action").body;
                let name = FellowshipCreate::read(&mut body).expect("a create").name;
                late = act(&hooks, &mut client, &format!("/fcreate {name}"), t + 0.5, 1);
                i += 1;
                continue;
            }
            _ => on_sent(&hooks, &b.payload, t),
        }
        on_frame(&hooks, &mut client, t);
        i += 1;
    }
    let t = seconds(&blobs[first_recruit]).max(late);
    // In a fellowship: a player the client doesn't know, and the leadership to a non-member.
    for (line, action) in [
        (format!("/frecruit {unknown}"), "social.fellowship_recruit"),
        (format!("/fleader {unknown}"), "social.fellowship_leader"),
        (format!("/fleader {target}"), "social.fellowship_leader"),
    ] {
        let chat = refused(&hooks, &mut client, &line, t);
        assert!(
            chat.iter()
                .any(|l| *l == format!("failed {action} refused by the client")),
            "{line}: {chat:?}"
        );
    }
    // A player it knows: the recruit goes.
    let before = client.actions.len();
    act(
        &hooks,
        &mut client,
        &format!("/frecruit {target}"),
        t + 1.0,
        1,
    );
    assert_eq!(client.actions.len(), before + 1, "{:?}", client.chat);
    assert_eq!(word(&client.actions[before], 8), RECRUIT);
}

/// An action the host can't carry out (recipe queries, where the server offered no answers)
/// fails at once as `unavailable`, and nothing is sent.
/// Behaviour: plugins.retail.recipe-queries-are-offered-only-where-the-server-answers-them
#[test]
fn an_action_the_host_cannot_carry_out_fails_at_once_as_unavailable() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    act(&hooks, &mut client, "/recipe 1342177311", 0.1, 1);
    on_frame(&hooks, &mut client, 0.2);
    assert!(
        client
            .chat
            .contains(&"failed craft.recipes unavailable".to_owned()),
        "{:?}",
        client.chat
    );
    assert!(client.actions.is_empty());
}

/// Without the client's sender (or its allocator), the actions that need it fail at once as
/// `unavailable`, with why, and no number is taken.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn without_the_clients_sender_its_actions_fail_at_once_with_why() {
    let table = Table::built_in().expect("the table");
    let mut state = Hooks::with_packages(&table, None, vec![actor()]).expect("hooks");
    state.sender_missing("the client's allocator was not found");
    let hooks = Mutex::new(Some(state));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    act(&hooks, &mut client, "/fcreate Of The ring", 0.1, 1);
    on_frame(&hooks, &mut client, 0.2);
    assert!(
        client.chat.contains(
            &"failed social.fellowship_create unavailable (the client's allocator was not found)"
                .to_owned()
        ),
        "{:?}",
        client.chat
    );
    assert!(client.actions.is_empty());
    assert_eq!(client.number, 0);
}

/// An action the client's sender refuses gives its number back, so the next action carries it,
/// as the client's own senders do.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn an_action_the_clients_sender_refuses_gives_its_number_back() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let t = into_world(&hooks, &mut client, "fellowship-two-monarch");
    let base = client.number;
    client.refuse = true;
    let t = act(&hooks, &mut client, "/fcreate Of The ring", t, 1);
    assert_eq!(client.number, base, "the number was given back");
    assert!(client.actions.is_empty());
    client.refuse = false;
    // The refused action timed out; the next goes under the number given back.
    act(&hooks, &mut client, "/fquit", t + 1.0, 1);
    assert_eq!(client.actions.len(), 1, "{:?}", client.chat);
    assert_eq!(word(&client.actions[0], 4), base + 1);
}

/// A plugin's selection goes through the client's own, and the client's selection, which the
/// player changes with a click, is the one the plugins read.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_plugins_selection_is_the_clients_and_the_players_selection_reaches_the_plugins() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let t = into_world(&hooks, &mut client, "fellowship-two-monarch");
    // Two players the recording's player can see.
    let (one, two) = (0x5000_001E_u32, 0x5000_0020_u32);
    let t = act(&hooks, &mut client, &format!("/select {one}"), t, 0);
    assert_eq!(client.selects, [one], "{:?}", client.chat);
    assert!(client.actions.is_empty(), "nothing is sent for it");
    let t = act(&hooks, &mut client, "/seltell", t + 1.0, 0);
    assert_eq!(
        client.chat.last().map(String::as_str),
        Some(&*format!("selection {one}"))
    );
    // The player clicks another.
    client.selection = two;
    on_frame(&hooks, &mut client, t + 1.0);
    act(&hooks, &mut client, "/seltell", t + 2.0, 0);
    assert_eq!(
        client.chat.last().map(String::as_str),
        Some(&*format!("selection {two}"))
    );
    assert_eq!(
        client.selects,
        [one],
        "the player's click is not the host's"
    );
}

/// The recorded players' uses, appraisals, uses of one item on another and gives, each made by a
/// plugin where the player made it instead: a use and an appraisal go through the client's own
/// paths with the same object, and the other two go out through the client's sender as the
/// retail client's own bytes, apart from the action number.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn uses_appraisals_and_gives_go_the_clients_own_ways_with_the_retail_clients_bytes() {
    /// Uses, appraisals, uses on a target, gives.
    const USE: u32 = 0x0036;
    const APPRAISE: u32 = 0x00C8;
    const USE_ON: u32 = 0x0035;
    const GIVE: u32 = 0x00CD;
    let table = Table::built_in().expect("the table");
    let mut census = Vec::new();
    for name in ["early-inventory-and-casting", "long-solo-play"] {
        let hooks = Mutex::new(Some(
            Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
        ));
        let mut client = Fake::new(&hooks);
        client.screen = Some(screen(&table, "in_world"));
        on_frame(&hooks, &mut client, 0.0);
        let mut done = [0_usize; 4];
        let mut late = 0.0_f64;
        for b in &Corpus::shared(name).blobs {
            let t = seconds(b).max(late);
            client.time = t;
            let kind = action_of(b);
            match (b.dir, kind) {
                (Direction::ServerToClient, _) => on_message(&hooks, &b.payload),
                (_, Some(USE | APPRAISE)) => {
                    let id = word(&b.payload, 12);
                    let (line, k) = if kind == Some(USE) {
                        (format!("/use {id}"), 0)
                    } else {
                        (format!("/appraise {id}"), 1)
                    };
                    let (uses, examined) = (client.uses.len(), client.examined.len());
                    for k in 0..16_u32 {
                        if k == 0 {
                            assert!(on_line_typed(&hooks, &line));
                        }
                        late = t + f64::from(k);
                        client.time = late;
                        on_frame(&hooks, &mut client, late);
                        if client.uses.len() > uses || client.examined.len() > examined {
                            break;
                        }
                    }
                    let got = if k == 0 {
                        &client.uses[uses..]
                    } else {
                        &client.examined[examined..]
                    };
                    assert_eq!(got, [id], "{name}: {line} at {}: {:?}", b.idx, client.chat);
                    // The client sends it, and the host hears it go.
                    on_sent(&hooks, &b.payload, late);
                    done[k] += 1;
                    continue;
                }
                (_, Some(USE_ON | GIVE)) => {
                    let line = if kind == Some(USE_ON) {
                        format!("/useon {} {}", word(&b.payload, 12), word(&b.payload, 16))
                    } else {
                        format!(
                            "/give {} {} {}",
                            word(&b.payload, 16),
                            word(&b.payload, 12),
                            word(&b.payload, 20)
                        )
                    };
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
                        same_but_number(&sent[0], &b.payload, client.number),
                        "{name}: {line} at {}: sent {:02X?}, the client sent {:02X?}",
                        b.idx,
                        sent[0],
                        b.payload
                    );
                    done[if kind == Some(USE_ON) { 2 } else { 3 }] += 1;
                    continue;
                }
                _ => on_sent(&hooks, &b.payload, t),
            }
            on_frame(&hooks, &mut client, t);
        }
        census.push((name, done));
    }
    // Every recorded use, appraisal, use on a target and give: 77, 24, 7 and 9.
    assert_eq!(
        census,
        [
            ("early-inventory-and-casting", [8, 4, 2, 3]),
            ("long-solo-play", [69, 20, 5, 6]),
        ]
    );
}

/// Each line of the host's log is written after the time of day, to the millisecond, as a live
/// run's own log writes its lines, so the two line up.
/// Behaviour: none (the host's own log, for a live run's diagnosis)
#[test]
fn a_host_log_line_is_written_after_the_time_of_day_to_the_millisecond() {
    assert_eq!(
        stamped(9, 5, 7, 42, "run lock true"),
        "09:05:07.042 run lock true"
    );
    assert_eq!(stamped(23, 59, 59, 999, ""), "23:59:59.999 ");
}

/// Where a live run asks for the messages, for a while after the host hands the client an action
/// the host's log tells every message both ways by type (a game action's and a game event's own
/// type too), never their bytes; outside that while, after the first seconds, it tells none.
/// Behaviour: none (the host's own log, for a live run's diagnosis)
#[test]
fn after_an_action_the_hosts_log_tells_each_message_both_ways_by_type() {
    let table = Table::built_in().expect("the table");
    let mut state = Hooks::with_packages(&table, None, vec![actor()]).expect("hooks");
    state.log_messages(true);
    let hooks = Mutex::new(Some(state));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let t = into_world(&hooks, &mut client, "fellowship-two-monarch").max(LOG_MESSAGES_FOR + 1.0);
    on_frame(&hooks, &mut client, t);
    let _ = take_log(&hooks);
    let use_event = |id: u32| {
        let mut b = 0xF7B1_u32.to_le_bytes().to_vec();
        b.extend(7_u32.to_le_bytes());
        b.extend(0x00C8_u32.to_le_bytes());
        b.extend(id.to_le_bytes());
        b
    };
    let use_done = {
        let mut b = 0xF7B0_u32.to_le_bytes().to_vec();
        b.extend(0x5000_001F_u32.to_le_bytes());
        b.extend(9_u32.to_le_bytes());
        b.extend(0x01C7_u32.to_le_bytes());
        b.extend(0_u32.to_le_bytes());
        b
    };
    // Before any action, the messages aren't told.
    on_sent(&hooks, &use_event(0x5000_001E), t);
    on_message(&hooks, &use_done);
    on_frame(&hooks, &mut client, t + 0.1);
    assert!(
        take_log(&hooks).iter().all(|l| !l.contains("message")),
        "nothing told before an action"
    );
    // An appraisal: the client's own send and the server's answer are told.
    assert!(on_line_typed(
        &hooks,
        &format!("/appraise {}", 0x5000_001E_u32)
    ));
    for k in 0..16_u32 {
        on_frame(&hooks, &mut client, t + 0.2 + f64::from(k) * 0.01);
        if !client.examined.is_empty() {
            break;
        }
    }
    assert_eq!(client.examined, [0x5000_001E], "{:?}", client.chat);
    on_sent(&hooks, &use_event(0x5000_001E), t + 0.3);
    on_message(&hooks, &use_done);
    on_frame(&hooks, &mut client, t + 0.4);
    let log = take_log(&hooks);
    assert!(
        log.contains(&"sent message F7B1 action 00C8, 16 bytes".to_owned()),
        "{log:?}"
    );
    assert!(
        log.contains(&"received message F7B0 event 01C7, 20 bytes".to_owned()),
        "{log:?}"
    );
    assert!(
        log.iter()
            .filter(|l| l.contains("message"))
            .all(|l| !l.contains("5000001E") && !l.contains("5000001e")),
        "the message lines carry no ids, no bytes: {log:?}"
    );
    // Long after, nothing more.
    on_frame(&hooks, &mut client, t + 30.0);
    on_sent(&hooks, &use_event(0x5000_001E), t + 30.1);
    on_frame(&hooks, &mut client, t + 30.2);
    assert!(take_log(&hooks).iter().all(|l| !l.contains("message")));
}

/// The game actions of a use, a use on a target and a question's answer.
const USE: u32 = 0x0036;
const USE_ON: u32 = 0x0035;
const ANSWER: u32 = 0x0275;
/// A game event's envelope.
const GAME_EVENT: u32 = 0xF7B0;

/// A recorded session replayed into the hooks, up to the first action of a kind the player sent.
struct Replay {
    /// The player, and the last game event's number: a question made up after it comes next.
    player: u32,
    stamp: u32,
    /// The action the player sent there, whole, and when.
    action: Vec<u8>,
    time: f64,
}

/// Replay recording `name`'s messages both ways into `hooks` up to the first game action of kind
/// `kind` the player sent, which is not handed over.
fn replay_to(hooks: &Mutex<Option<Hooks>>, client: &mut Fake<'_>, name: &str, kind: u32) -> Replay {
    let mut stamp = 0;
    for b in &Corpus::shared(name).blobs {
        let t = seconds(b);
        client.time = t;
        if b.dir == Direction::ServerToClient {
            if b.payload.len() >= 12 && word(&b.payload, 0) == GAME_EVENT {
                stamp = stamp.max(word(&b.payload, 8));
            }
            on_message(hooks, &b.payload);
        } else if action_of(b) == Some(kind) {
            let player = hooks
                .lock()
                .expect("the hooks")
                .as_ref()
                .and_then(|h| h.game().world().player)
                .expect("the player is in the world");
            return Replay {
                player: player.0,
                stamp,
                action: b.payload.clone(),
                time: t,
            };
        } else {
            on_sent(hooks, &b.payload, t);
        }
        on_frame(hooks, client, t);
    }
    panic!("{name} has no action {kind:04X}");
}

/// The hooks running the test's plugin, in the world of a fake client, unhurried: a plugin's call
/// is never cut short by its time budget on a loaded machine.
fn hooks_with(table: &Table, packages: Vec<Package>) -> Mutex<Option<Hooks>> {
    let mut hooks = Hooks::with_packages(table, None, packages).expect("hooks");
    hooks.unhurried();
    Mutex::new(Some(hooks))
}

/// The server asks question `context` of kind `kind`, as the next game event after `r`'s.
fn ask(hooks: &Mutex<Option<Hooks>>, r: &mut Replay, kind: i32, context: u32, text: &str) {
    r.stamp += 1;
    let m = CharacterConfirmationRequest {
        confirmation_type: kind,
        context_id: context,
        text: text.to_owned(),
    };
    on_message(
        hooks,
        &pack_event(ObjectId(r.player), r.stamp, &m).expect("the question encodes"),
    );
}

/// The server tells the use done, as the next game event after `r`'s: it does so right after it
/// asks a question about the use.
fn use_done(hooks: &Mutex<Option<Hooks>>, r: &mut Replay) {
    r.stamp += 1;
    let mut e = Vec::new();
    for w in [GAME_EVENT, r.player, r.stamp, Opcode::ITEM_USE_DONE.0, 0] {
        e.extend_from_slice(&w.to_le_bytes());
    }
    on_message(hooks, &e);
}

/// Run frames a second apart from `from` for `seconds` seconds; answers the time of the last.
fn frames(hooks: &Mutex<Option<Hooks>>, client: &mut Fake<'_>, from: f64, seconds: u32) -> f64 {
    let mut now = from;
    for k in 1..=seconds {
        now = from + f64::from(k);
        client.time = now;
        on_frame(hooks, client, now);
    }
    now
}

/// The answers to questions the client's sender took, each with its action number.
fn answers(client: &Fake<'_>) -> Vec<(u32, Vec<u8>)> {
    client
        .actions
        .iter()
        .filter(|a| word(a, 8) == ANSWER)
        .map(|a| (word(a, 4), a.clone()))
        .collect()
}

/// The bytes Dereth's client sends to answer question `context` of kind `kind`, under `number`.
fn dereths_answer(kind: i32, context: u32, yes: bool, number: u32) -> Vec<u8> {
    let r = Request::ConfirmationResponse(CharacterConfirmationResponse {
        confirmation_type: kind,
        context_id: context,
        accepted: i32::from(yes),
    });
    requests::encode(&r, number)
        .expect("a game action")
        .expect("it encodes")
}

/// A question right after a plugin's own use (a Yes/No question) and one right after its own use
/// of one item on another (a craft question) are the plugin's: the client is told not to open its
/// dialog, the plugin hears each, and its answer goes out through the client's sender as the
/// bytes Dereth's client sends.
/// Behaviour: plugins.retail.a-question-a-plugin-answers-opens-no-dialog-in-the-retail-client
#[test]
fn a_question_after_a_plugins_own_use_opens_no_dialog_and_its_answer_goes_out() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_with(&table, vec![actor()]);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);

    // The plugin uses the item the player used, through the client's own path, and the client
    // sends it.
    let item = word(&r.action, 12);
    assert!(on_line_typed(&hooks, "/answer no"));
    assert!(on_line_typed(&hooks, &format!("/use {item}")));
    let mut now = r.time;
    for _ in 0..4 {
        now += 1.0;
        client.time = now;
        on_frame(&hooks, &mut client, now);
    }
    assert_eq!(client.uses, [item], "{:?}", client.chat);
    on_sent(&hooks, &r.action, now);
    // The server asks; the client's handler takes the question and is told not to show it.
    ask(
        &hooks,
        &mut r,
        7,
        41,
        "Are you sure you want to use the gem?",
    );
    assert!(on_question(&hooks, 7, 41, now + 0.1));
    use_done(&hooks, &mut r);
    frames(&hooks, &mut client, now, 3);
    assert!(
        client.chat.iter().any(|l| l == "asked game 41"),
        "{:?}",
        client.chat
    );
    let sent = answers(&client);
    assert_eq!(sent.len(), 1, "{:?}", client.chat);
    assert_eq!(sent[0].1, dereths_answer(7, 41, false, sent[0].0));
    assert!(
        client.chat.iter().any(|l| l == "done act.confirm"),
        "{:?}",
        client.chat
    );

    let log = take_log(&hooks).join("\n");
    assert!(
        log.contains("question of kind 7 (41): a plugin's to answer, no dialog"),
        "{log}"
    );

    // A craft question about the plugin's own combine of the items the player combined, answered
    // yes.
    let hooks = hooks_with(&table, vec![actor()]);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE_ON);
    let (a, b) = (word(&r.action, 12), word(&r.action, 16));
    assert!(on_line_typed(&hooks, "/answer yes"));
    let now = act(&hooks, &mut client, &format!("/useon {a} {b}"), r.time, 1);
    assert_eq!(client.actions.len(), 1, "{:?}", client.chat);
    assert_eq!(word(&client.actions[0], 8), USE_ON);
    ask(
        &hooks,
        &mut r,
        5,
        42,
        "You determine that you have a 38 percent chance to succeed.",
    );
    assert!(on_question(&hooks, 5, 42, now + 0.1));
    use_done(&hooks, &mut r);
    frames(&hooks, &mut client, now, 3);
    assert!(
        client.chat.iter().any(|l| l == "asked craft 42"),
        "{:?}",
        client.chat
    );
    let sent = answers(&client);
    assert_eq!(sent.len(), 1, "{:?}", client.chat);
    assert_eq!(sent[0].1, dereths_answer(5, 42, true, sent[0].0));
}

/// A question that is a plugin's and that the plugin leaves unanswered is answered No through
/// the client's sender once it has waited ten seconds, well inside the server's own wait.
/// Behaviour: plugins.retail.a-question-a-plugin-answers-opens-no-dialog-in-the-retail-client
#[test]
fn a_plugins_question_left_unanswered_is_answered_no_after_ten_seconds() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_with(&table, vec![actor()]);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    let item = word(&r.action, 12);
    assert!(on_line_typed(&hooks, &format!("/use {item}")));
    let now = frames(&hooks, &mut client, r.time, 2);
    on_sent(&hooks, &r.action, now);
    ask(
        &hooks,
        &mut r,
        6,
        7,
        "This action will augment your character.",
    );
    assert!(on_question(&hooks, 6, 7, now + 0.1));
    use_done(&hooks, &mut r);
    let at = frames(&hooks, &mut client, now, 9);
    assert!(answers(&client).is_empty(), "answered before ten seconds");
    frames(&hooks, &mut client, at, 4);
    let sent = answers(&client);
    assert_eq!(sent.len(), 1, "{:?}", client.chat);
    assert_eq!(sent[0].1, dereths_answer(6, 7, false, sent[0].0));
}

/// A question no plugin caused goes on to the client's own dialog, the plugins don't hear it and
/// nothing answers it: one with no give or use of a plugin's before it, one after the player's
/// own use that followed the plugin's, and one more than thirty seconds after the plugin's use.
/// Behaviour: plugins.retail.a-question-a-plugin-answers-opens-no-dialog-in-the-retail-client
#[test]
fn a_question_no_plugin_caused_goes_to_the_clients_own_dialog() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_with(&table, vec![actor()]);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    assert!(on_line_typed(&hooks, "/answer yes"));
    // No plugin acted: the player's own use, then its question.
    on_sent(&hooks, &r.action, r.time);
    ask(&hooks, &mut r, 7, 51, "Are you sure?");
    assert!(!on_question(&hooks, 7, 51, r.time + 0.1));
    use_done(&hooks, &mut r);
    let mut now = frames(&hooks, &mut client, r.time, 2);
    // The plugin's use, then the player's own use of something else, then a question.
    let item = word(&r.action, 12);
    assert!(on_line_typed(&hooks, &format!("/use {item}")));
    now = frames(&hooks, &mut client, now, 2);
    assert_eq!(client.uses, [item]);
    on_sent(&hooks, &r.action, now);
    let mut own = r.action.clone();
    own[12..16].copy_from_slice(&r.player.to_le_bytes());
    on_sent(&hooks, &own, now + 0.5);
    ask(&hooks, &mut r, 7, 52, "Are you sure?");
    assert!(!on_question(&hooks, 7, 52, now + 0.6));
    use_done(&hooks, &mut r);
    now = frames(&hooks, &mut client, now, 15);
    // The plugin's use, and a question long after it.
    assert!(on_line_typed(&hooks, &format!("/use {item}")));
    now = frames(&hooks, &mut client, now, 2);
    assert_eq!(client.uses, [item, item]);
    on_sent(&hooks, &r.action, now);
    now = frames(&hooks, &mut client, now, 31);
    ask(&hooks, &mut r, 7, 53, "Are you sure?");
    assert!(!on_question(&hooks, 7, 53, now + 0.1));
    frames(&hooks, &mut client, now, 15);
    assert!(
        !client.chat.iter().any(|l| l.starts_with("asked ")),
        "{:?}",
        client.chat
    );
    assert!(answers(&client).is_empty());
}

/// Every question in the recorded sessions (allegiance and fellowship questions, which the
/// player answered in the client's own dialog) goes on to the client's own dialog, and the host
/// answers none.
/// Behaviour: plugins.retail.a-question-a-plugin-answers-opens-no-dialog-in-the-retail-client
#[test]
fn every_recorded_question_goes_to_the_clients_own_dialog() {
    let table = Table::built_in().expect("the table");
    let mut asked = Vec::new();
    for name in [
        "fellowship-one-vassal",
        "fellowship-three-vassal",
        "fellowship-two-monarch",
        "house-purchase-and-trade",
        "long-movement-run",
        "requested-death-vitae-salvage",
    ] {
        let hooks = hooks_with(&table, vec![actor()]);
        let mut client = Fake::new(&hooks);
        client.screen = Some(screen(&table, "in_world"));
        on_frame(&hooks, &mut client, 0.0);
        assert!(on_line_typed(&hooks, "/answer yes"));
        for b in &Corpus::shared(name).blobs {
            let t = seconds(b);
            client.time = t;
            if b.dir == Direction::ServerToClient {
                on_message(&hooks, &b.payload);
                let p = &b.payload;
                if p.len() >= 24
                    && word(p, 0) == GAME_EVENT
                    && word(p, 12) == CharacterConfirmationRequest::OPCODE.0
                {
                    let (kind, context) = (word(p, 16), word(p, 20));
                    assert!(
                        !on_question(&hooks, kind, context, t),
                        "{name}: question {context} of kind {kind}"
                    );
                    asked.push(kind);
                }
            } else {
                on_sent(&hooks, &b.payload, t);
            }
            on_frame(&hooks, &mut client, t);
        }
        assert!(answers(&client).is_empty(), "{name}");
    }
    // Three fellowship questions, nine allegiance questions.
    asked.sort_unstable();
    assert_eq!(asked, [[1; 9].as_slice(), &[4; 3]].concat());
}

/// Where the client's handler of questions wasn't hooked, the client shows every question itself:
/// none is held for a plugin, nothing answers one, and answering one is unavailable.
/// Behaviour: plugins.retail.a-question-a-plugin-answers-opens-no-dialog-in-the-retail-client
#[test]
fn without_the_clients_question_handler_every_question_is_the_clients() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_with(&table, vec![actor()]);
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .questions_not_held("confirmation-asked was not hooked");
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    let item = word(&r.action, 12);
    assert!(on_line_typed(&hooks, "/answer yes"));
    assert!(on_line_typed(&hooks, &format!("/use {item}")));
    let now = frames(&hooks, &mut client, r.time, 2);
    on_sent(&hooks, &r.action, now);
    ask(&hooks, &mut r, 7, 61, "Are you sure?");
    assert!(!on_question(&hooks, 7, 61, now + 0.1));
    frames(&hooks, &mut client, now, 15);
    assert!(
        !client.chat.iter().any(|l| l.starts_with("asked ")),
        "{:?}",
        client.chat
    );
    assert!(answers(&client).is_empty());
}

/// A plugin that hears the questions put to the character and answers one on a command, and tells
/// in the chat each question it hears and how each answer ended.
fn answerer() -> Package {
    let manifest = "id = \"test.answerer\"\nname = \"Answerer\"\nversion = \"0.1.0\"\napi = \"0.16\"\n\
                    contexts = [\"pregame\", \"world\"]\n\n[permissions]\n\"auto.social\" = \"Answers.\"\n";
    let main = "on(\"social.question\", function(e) chat.print(\"asked \" .. e.type .. \" \" .. tostring(e.question)) end)\n\
                on(\"social.question_ended\", function(e) chat.print(\"ended \" .. tostring(e.question) .. \" \" .. tostring(e.by)) end)\n\
                commands.add(\"qans\", \"\", function(args, w) task.spawn(function() local ok, why = pawait(social.answer(tonumber(w[1]), w[2] == \"yes\")) chat.print(\"answered \" .. w[1] .. \" \" .. tostring(ok) .. \" \" .. tostring(why)) end) end)\n";
    Package {
        origin: "answerer".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// The hooks running the answerer.
fn with_answerer(table: &Table) -> Mutex<Option<Hooks>> {
    hooks_with(table, vec![answerer()])
}

/// The server takes back question `context` of kind `kind`, as the next game event after `r`'s.
fn take_back(hooks: &Mutex<Option<Hooks>>, r: &mut Replay, kind: i32, context: u32) {
    r.stamp += 1;
    let m = CharacterConfirmationDone {
        confirmation_type: kind,
        context_id: context,
    };
    on_message(
        hooks,
        &pack_event(ObjectId(r.player), r.stamp, &m).expect("the take-back encodes"),
    );
}

/// A plugin answers a fellowship invitation the game shows in its own box: its answer goes out
/// through the client's sender as the bytes Dereth's client sends, once, the box closes the
/// client's own way with nothing more sent, the player is told which plugin answered and the
/// host's log says the box closed. A second answer is refused.
/// Behaviour: plugins.retail.a-question-put-to-the-character-a-plugin-answers-closes-the-games-box
#[test]
fn a_plugins_answer_to_a_question_put_to_the_character_goes_once_and_the_games_box_closes() {
    let table = Table::built_in().expect("the table");
    let hooks = with_answerer(&table);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    ask(
        &hooks,
        &mut r,
        4,
        0x95,
        "Bob invites you to join his fellowship.",
    );
    // The game shows its own box for it.
    assert!(!on_question(&hooks, 4, 0x95, r.time + 0.1));
    let mut now = frames(&hooks, &mut client, r.time, 1);
    assert!(
        client.chat.iter().any(|l| l == "asked fellowship 149"),
        "{:?}",
        client.chat
    );
    assert!(client.taken_back.is_empty());
    take_log(&hooks);

    assert!(on_line_typed(&hooks, "/qans 149 yes"));
    now = frames(&hooks, &mut client, now, 2);
    let sent = answers(&client);
    assert_eq!(sent.len(), 1, "{:?}", client.chat);
    assert_eq!(sent[0].1, dereths_answer(4, 0x95, true, sent[0].0));
    assert_eq!(client.taken_back, [(4, 0x95)]);
    assert!(
        client.chat.iter().any(|l| l == "answered 149 true nil"),
        "{:?}",
        client.chat
    );
    assert!(
        client
            .chat
            .iter()
            .any(|l| l.contains("Answerer answered Yes: Bob invites you")),
        "{:?}",
        client.chat
    );
    let log = take_log(&hooks).join("\n");
    assert!(
        log.contains("question 149 (kind 4): answered by a plugin, the game's box closed"),
        "{log}"
    );

    // The client tells its own sender's answer as sent; it's the plugin's, already counted.
    on_sent(&hooks, &sent[0].1, now);
    assert!(on_line_typed(&hooks, "/qans 149 no"));
    frames(&hooks, &mut client, now, 2);
    assert_eq!(answers(&client).len(), 1);
    assert_eq!(client.taken_back, [(4, 0x95)]);
    assert!(
        client
            .chat
            .iter()
            .any(|l| l == "answered 149 false no_such_question"),
        "{:?}",
        client.chat
    );
}

/// A plugin's answer can come in the frame the question arrives, before the client has made its
/// own box for it: the answer goes at once, and the box is closed the client's own way once it is
/// up, not before (a take-back then would find nothing and leave the box to come). One that never
/// comes is waited for ten seconds, then dropped and said; and the player's own answer from a box
/// left up is not taken as a second answer: no plugin hears the question end again, and the host
/// sends nothing more. A box of a question that has ended isn't kept for the next question of the
/// same number.
/// Behaviour: plugins.retail.a-question-put-to-the-character-a-plugin-answers-closes-the-games-box
#[test]
fn a_plugins_answer_before_the_clients_box_closes_the_box_once_it_is_up() {
    let table = Table::built_in().expect("the table");
    let hooks = with_answerer(&table);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    ask(
        &hooks,
        &mut r,
        4,
        0x95,
        "Bob invites you to join his fellowship.",
    );
    // The plugin answers before the client shows its box: the answer goes, the box isn't there.
    let mut now = frames(&hooks, &mut client, r.time, 1);
    assert!(on_line_typed(&hooks, "/qans 149 yes"));
    now = frames(&hooks, &mut client, now, 2);
    assert_eq!(answers(&client).len(), 1, "{:?}", client.chat);
    assert!(client.taken_back.is_empty(), "taken back before the box");
    take_log(&hooks);
    // The client's box comes: it is closed at the next frame, once.
    assert!(!on_question(&hooks, 4, 0x95, now + 0.1));
    now = frames(&hooks, &mut client, now, 2);
    assert_eq!(client.taken_back, [(4, 0x95)]);
    let log = take_log(&hooks).join("\n");
    assert!(
        log.contains("question 149 (kind 4): answered by a plugin, the game's box closed"),
        "{log}"
    );

    // Another, whose box never comes: dropped after ten seconds, and said.
    ask(&hooks, &mut r, 7, 0x9A, "Do you accept the reward?");
    now = frames(&hooks, &mut client, now, 1);
    assert!(on_line_typed(&hooks, "/qans 154 yes"));
    now = frames(&hooks, &mut client, now, 9);
    assert_eq!(client.taken_back, [(4, 0x95)]);
    assert!(
        client.chat.iter().any(|l| l == "ended 154 plugin"),
        "{:?}",
        client.chat
    );
    assert!(!take_log(&hooks).iter().any(|l| l.contains("never came")));
    now = frames(&hooks, &mut client, now, 3);
    let log = take_log(&hooks).join("\n");
    assert!(
        log.contains("question 154 (kind 7): answered by a plugin; the client's box never came"),
        "{log}"
    );
    // A box that comes after that is the client's alone: nothing takes it back.
    assert!(!on_question(&hooks, 7, 0x9A, now + 0.1));
    now = frames(&hooks, &mut client, now, 2);
    assert_eq!(client.taken_back, [(4, 0x95)]);
    // The player answers it: not a second answer of the host's, and no plugin hears it end again.
    client.chat.clear();
    let sent_before = answers(&client).len();
    on_sent(&hooks, &dereths_answer(7, 0x9A, false, 9), now);
    now = frames(&hooks, &mut client, now, 2);
    assert_eq!(answers(&client).len(), sent_before);
    assert!(
        !client.chat.iter().any(|l| l.starts_with("ended 154")),
        "{:?}",
        client.chat
    );
    // The same question asked again (a number the server uses again): its box is a new one, and
    // the plugin's answer before it closes it only once it is up.
    ask(&hooks, &mut r, 7, 0x9A, "Do you accept the reward?");
    now = frames(&hooks, &mut client, now, 1);
    assert!(on_line_typed(&hooks, "/qans 154 yes"));
    now = frames(&hooks, &mut client, now, 2);
    assert_eq!(client.taken_back, [(4, 0x95)]);
    assert!(!on_question(&hooks, 7, 0x9A, now + 0.1));
    frames(&hooks, &mut client, now, 2);
    assert_eq!(client.taken_back, [(4, 0x95), (7, 0x9A)]);
}

/// Where the client tells when it makes a kind's box (a fellowship invitation's), the box is up
/// then, not when the client handles the question, which comes first: a plugin's answer in the
/// frame the question is handled waits for the box's making, and is closed after it; one whose
/// making never comes is dropped after ten seconds. Run 6's order: the question handled and
/// answered in one frame, the box made after.
/// Behaviour: plugins.retail.a-question-put-to-the-character-a-plugin-answers-closes-the-games-box
#[test]
fn a_fellowship_invitations_box_is_closed_once_the_client_has_made_it() {
    use dereth_plugin_host_retail::hooks::on_box_made;
    let table = Table::built_in().expect("the table");
    let hooks = with_answerer(&table);
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .box_made_told(4);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    ask(
        &hooks,
        &mut r,
        4,
        1,
        "Corwin has invited you to join their fellowship.",
    );
    // The client handles the question; the plugin answers in the same frame.
    assert!(!on_question(&hooks, 4, 1, r.time + 0.1));
    assert!(on_line_typed(&hooks, "/qans 1 yes"));
    let mut now = frames(&hooks, &mut client, r.time, 2);
    assert_eq!(answers(&client).len(), 1, "{:?}", client.chat);
    assert!(
        client.taken_back.is_empty(),
        "closed before the box was made"
    );
    // The box is made: closed at the next frame.
    on_box_made(&hooks, 4, 1);
    now = frames(&hooks, &mut client, now, 1);
    assert_eq!(client.taken_back, [(4, 1)]);
    let log = take_log(&hooks).join("\n");
    assert!(
        log.contains("question 1 (kind 4): the client's box is up"),
        "{log}"
    );
    assert!(
        log.contains("question 1 (kind 4): answered by a plugin, the game's box closed"),
        "{log}"
    );
    // Another invitation whose box is never made: dropped after ten seconds.
    ask(
        &hooks,
        &mut r,
        4,
        2,
        "Bob has invited you to join their fellowship.",
    );
    assert!(!on_question(&hooks, 4, 2, now + 0.1));
    assert!(on_line_typed(&hooks, "/qans 2 yes"));
    frames(&hooks, &mut client, now, 12);
    assert_eq!(client.taken_back, [(4, 1)]);
    let log = take_log(&hooks).join("\n");
    assert!(
        log.contains("question 2 (kind 4): answered by a plugin; the client's box never came"),
        "{log}"
    );
}

/// The player answers a question put to the character in the game's own box first: it ends as
/// the player's, so a plugin's later answer is refused, nothing more is sent and no box is taken
/// back.
/// Behaviour: plugins.retail.a-question-put-to-the-character-a-plugin-answers-closes-the-games-box
#[test]
fn the_players_own_answer_comes_first_and_a_plugins_later_answer_is_refused() {
    let table = Table::built_in().expect("the table");
    let hooks = with_answerer(&table);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    ask(
        &hooks,
        &mut r,
        1,
        0x96,
        "Alice would like to swear allegiance to you.",
    );
    assert!(!on_question(&hooks, 1, 0x96, r.time + 0.1));
    let now = frames(&hooks, &mut client, r.time, 1);
    assert!(
        client.chat.iter().any(|l| l == "asked allegiance 150"),
        "{:?}",
        client.chat
    );
    // The player's No, from the game's box, as the client sends it.
    on_sent(&hooks, &dereths_answer(1, 0x96, false, 7), now);
    assert!(on_line_typed(&hooks, "/qans 150 yes"));
    frames(&hooks, &mut client, now, 2);
    assert!(answers(&client).is_empty(), "{:?}", client.chat);
    assert!(client.taken_back.is_empty());
    assert!(
        client
            .chat
            .iter()
            .any(|l| l == "answered 150 false no_such_question"),
        "{:?}",
        client.chat
    );
    let held = hooks.lock().expect("the hooks");
    let ended = &held
        .as_ref()
        .expect("hooks")
        .game()
        .world()
        .character_questions;
    assert!(ended.get(0x96).is_none());
    let last = ended.ended.back().expect("it ended");
    assert_eq!(
        (last.context, last.by, last.yes),
        (0x96, Ender::Player, Some(false))
    );
}

/// The server takes back a question put to the character: a plugin's later answer is refused,
/// nothing is sent and the host takes back no box (the client closed its own).
/// Behaviour: plugins.retail.a-question-put-to-the-character-a-plugin-answers-closes-the-games-box
#[test]
fn a_question_the_server_takes_back_is_not_answered_or_taken_back_again() {
    let table = Table::built_in().expect("the table");
    let hooks = with_answerer(&table);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    ask(&hooks, &mut r, 7, 0x98, "Do you wish to leave?");
    assert!(!on_question(&hooks, 7, 0x98, r.time + 0.1));
    let mut now = frames(&hooks, &mut client, r.time, 1);
    assert!(
        client.chat.iter().any(|l| l == "asked yes_no 152"),
        "{:?}",
        client.chat
    );
    take_back(&hooks, &mut r, 7, 0x98);
    now = frames(&hooks, &mut client, now, 1);
    assert!(on_line_typed(&hooks, "/qans 152 yes"));
    frames(&hooks, &mut client, now, 2);
    assert!(answers(&client).is_empty(), "{:?}", client.chat);
    assert!(client.taken_back.is_empty());
    assert!(
        client
            .chat
            .iter()
            .any(|l| l == "answered 152 false no_such_question"),
        "{:?}",
        client.chat
    );
}

/// A question of a kind no plugin may answer (a craft question the player's own combine caused)
/// isn't kept: the plugins don't hear it, an answer to it is refused, and nothing is sent or
/// taken back.
/// Behaviour: plugins.retail.a-question-put-to-the-character-a-plugin-answers-closes-the-games-box
#[test]
fn a_question_of_a_kind_no_plugin_may_answer_is_not_kept() {
    let table = Table::built_in().expect("the table");
    let hooks = with_answerer(&table);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    ask(&hooks, &mut r, 5, 0x99, "You have a 38 percent chance.");
    assert!(!on_question(&hooks, 5, 0x99, r.time + 0.1));
    let now = frames(&hooks, &mut client, r.time, 1);
    assert!(on_line_typed(&hooks, "/qans 153 yes"));
    frames(&hooks, &mut client, now, 2);
    assert!(
        !client.chat.iter().any(|l| l.starts_with("asked ")),
        "{:?}",
        client.chat
    );
    assert!(answers(&client).is_empty(), "{:?}", client.chat);
    assert!(client.taken_back.is_empty());
    assert!(
        client
            .chat
            .iter()
            .any(|l| l == "answered 153 false no_such_question"),
        "{:?}",
        client.chat
    );
}

/// Where the client's take-back of a question wasn't found, a plugin's answer still goes, once,
/// and the host's log says the game's box stays up.
/// Behaviour: plugins.retail.a-question-put-to-the-character-a-plugin-answers-closes-the-games-box
#[test]
fn without_the_clients_take_back_a_plugins_answer_goes_and_the_box_stays() {
    let table = Table::built_in().expect("the table");
    let hooks = with_answerer(&table);
    let mut client = Fake::new(&hooks);
    client.no_take_back = true;
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    ask(
        &hooks,
        &mut r,
        4,
        0x95,
        "Bob invites you to join his fellowship.",
    );
    assert!(!on_question(&hooks, 4, 0x95, r.time + 0.1));
    let now = frames(&hooks, &mut client, r.time, 1);
    take_log(&hooks);
    assert!(on_line_typed(&hooks, "/qans 149 yes"));
    frames(&hooks, &mut client, now, 2);
    let sent = answers(&client);
    assert_eq!(sent.len(), 1, "{:?}", client.chat);
    assert_eq!(sent[0].1, dereths_answer(4, 0x95, true, sent[0].0));
    assert!(client.taken_back.is_empty());
    let log = take_log(&hooks).join("\n");
    assert!(
        log.contains(
            "question 149 (kind 4): answered by a plugin; the game's box stays (the client's take-back was not found)"
        ),
        "{log}"
    );
}

/// Dereth's own answer to the audit message `m` for `packages`, loaded, as its client sends it
/// under `number`.
fn dereths_audit<M: Message>(packages: Vec<Package>, m: &M, number: u32) -> Vec<u8> {
    let mut host = Host::new(packages);
    // The plugins load at the host's first frame.
    let game = Game::new();
    let (view, places) = (game.view(), game.places());
    host.frame(
        0.0,
        &[],
        Seen {
            facts: game.facts(),
            world: game.world(),
            view: &view,
            places: &places,
            world_name: None,
            account: None,
            chat: &[],
            outcomes: &[],
            messages: &[],
            player_input: false,
            server_time: None,
            screen: None,
            travel: None,
        },
    );
    let hook = PluginHook {
        host: host.into_plugins(),
    };
    let event = SessionEvent::UiEvent {
        opcode: M::OPCODE,
        blob: write_blob(m).expect("it encodes"),
    };
    match audit_reply(&event, Some(&hook)).expect("an audit message") {
        AuditReply::List(a) => pack_action(number, &a),
        AuditReply::One(a) => pack_action(number, &a),
    }
    .expect("the answer encodes")
}

/// The server's audit of the plugins, the list and one plugin by its id, by its name and by a
/// name no plugin has, is answered through the client's sender with the bytes Dereth's own client
/// sends for the same plugins, and the client's own answer never runs.
/// Behaviour: plugins.retail.the-servers-plugin-audit-is-answered-with-the-hosts-own-answer
#[test]
fn the_servers_audit_is_answered_with_dereths_own_answer_never_the_clients() {
    let table = Table::built_in().expect("the table");
    let mut packages = crate::common::fixtures();
    packages.push(actor());
    let hooks = hooks_with(&table, packages.clone());
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let event = |stamp: u32, blob: Vec<u8>| {
        let mut e = Vec::new();
        for w in [GAME_EVENT, 0x5000_0001, stamp] {
            e.extend_from_slice(&w.to_le_bytes());
        }
        e.extend_from_slice(&blob);
        e
    };

    let list = AdminQueryPluginList { context: 9 };
    on_message(&hooks, &event(1, write_blob(&list).expect("encodes")));
    assert!(!on_audit(&hooks, &mut client, AuditAsked::List(9)));
    let sent = client.actions.last().expect("answered").clone();
    assert_eq!(sent, dereths_audit(packages.clone(), &list, client.number));
    assert_eq!(word(&sent, 8), Opcode::ADMIN_QUERY_PLUGIN_LIST_RESPONSE.0);

    for (k, name) in ["test.actor", "Actor", "Decal"].into_iter().enumerate() {
        let context = 20 + u32::try_from(k).expect("small");
        let one = AdminQueryPlugin {
            context,
            plugin_name: name.to_owned(),
        };
        on_message(
            &hooks,
            &event(2 + context, write_blob(&one).expect("encodes")),
        );
        assert!(!on_audit(&hooks, &mut client, AuditAsked::One(context)));
        let sent = client.actions.last().expect("answered").clone();
        assert_eq!(
            sent,
            dereths_audit(packages.clone(), &one, client.number),
            "{name}"
        );
    }
    assert_eq!(client.actions.len(), 4);
}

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

/// A plugin that, on `/contracts`, prints each contract `quests.list` gives: its number, its stage
/// and its state; and on `/flags` asks for the server's quest list.
fn contract_lister() -> Package {
    let manifest = r#"
id = "test.contracts"
name = "Contracts"
version = "0.1.0"
api = "0.10"
contexts = ["world"]

[capabilities]
required = ["quests", "quests.flags"]
"#;
    let main = r#"
commands.add("flags", "", function()
    local ok, p = pcall(quests.refresh_flags)
    print("asked " .. tostring(ok) .. " " .. tostring(p))
end)
commands.add("contracts", "", function()
    local held = quests.list()
    print("held " .. #held)
    for _, c in ipairs(held) do
        print(string.format("contract %d stage %d %s", c.id, c.stage, tostring(c.state)))
    end
end)
"#;
    Package {
        origin: "contracts".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// The character's contracts as the client's own tracker keeps them reach the plugins
/// (`quests.list`): the table the server sends as the character enters
/// (`Social_SendClientContractTrackerTable`, 0x0314), then each change it sends
/// (`Social_SendClientContractTracker`, 0x0315), one taking a contract away; the host's log tells
/// each as the host decoded it off the wire, and, with a test's depth probe, what the Quest
/// Tracker sample's window lists as it changes.
/// Behaviour: plugins.retail.the-plugins-read-the-characters-contracts-in-the-retail-client
#[test]
fn the_characters_contracts_reach_the_plugins_as_the_server_sends_them() {
    use dereth_client_sdk::protocol::archive::PackedHash;
    use dereth_client_sdk::protocol::social::{
        ContractTracker, SocialSendClientContractTracker, SocialSendClientContractTrackerTable,
    };
    let table = Table::built_in().expect("the table");
    let quest_tracker = dereth_plugin_host_retail::host::package_in(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/quest-tracker"),
    )
    .expect("the Quest Tracker sample");
    let hooks = hooks_with(&table, vec![contract_lister(), quest_tracker]);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    // With a test's depth probe, the host tells what the Quest Tracker's window lists.
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    assert!(on_line_typed(&hooks, "/quests"));
    let tracker = |id: u32, stage: u32| ContractTracker {
        version: 0,
        contract_id: id,
        contract_stage: stage,
        time_when_done: 0.0,
        time_when_repeats: 0.0,
    };
    let _ = take_log(&hooks);
    r.stamp += 1;
    let m = SocialSendClientContractTrackerTable(PackedHash {
        table_size: 16,
        entries: vec![(7, tracker(7, 1)), (9, tracker(9, 2))],
    });
    on_message(
        &hooks,
        &pack_event(ObjectId(r.player), r.stamp, &m).expect("the table encodes"),
    );
    let mut now = r.time;
    frames(&hooks, &mut client, now, 2);
    now += 1.0;
    assert!(on_line_typed(&hooks, "/contracts"));
    frames(&hooks, &mut client, now, 3);
    let heard = |client: &Fake<'_>| -> Vec<String> {
        client
            .chat
            .iter()
            .filter(|l| l.contains("held ") || l.contains("contract "))
            .cloned()
            .collect()
    };
    assert_eq!(
        heard(&client),
        [
            "[Contracts] held 2",
            "[Contracts] contract 7 stage 1 available",
            "[Contracts] contract 9 stage 2 in_progress",
        ],
        "{:?}",
        client.chat
    );
    let log = take_log(&hooks);
    assert!(
        log.iter().any(|l| l
            == "quests: the server sent Social_SendClientContractTrackerTable (0x0314), 2 contracts: 7 \"(unnamed)\" stage 1; 9 \"(unnamed)\" stage 2"),
        "{log:?}"
    );
    let listed: Vec<&String> = log
        .iter()
        .filter(|l| l.starts_with("ui: look: network.dereth.questtracker list contracts: "))
        .collect();
    assert_eq!(
        listed.last().map(|l| l.as_str()),
        Some(
            "ui: look: network.dereth.questtracker list contracts: 2 rows: Contract 7; Contract 9"
        ),
        "{log:?}"
    );
    // Contract 9 taken away.
    client.chat.clear();
    r.stamp += 1;
    let m = SocialSendClientContractTracker {
        tracker: tracker(9, 2),
        delete_contract: 1,
        set_as_display_contract: 0,
    };
    on_message(
        &hooks,
        &pack_event(ObjectId(r.player), r.stamp, &m).expect("the change encodes"),
    );
    now += 1.0;
    frames(&hooks, &mut client, now, 2);
    assert!(on_line_typed(&hooks, "/contracts"));
    frames(&hooks, &mut client, now + 1.0, 3);
    assert_eq!(
        heard(&client),
        [
            "[Contracts] held 1",
            "[Contracts] contract 7 stage 1 available"
        ],
        "{:?}",
        client.chat
    );
    let log = take_log(&hooks);
    assert!(
        log.iter().any(|l| l
            == "quests: the server sent Social_SendClientContractTracker (0x0315): 9 \"(unnamed)\" stage 2, taken away"),
        "{log:?}"
    );
    assert!(
        log.iter().any(
            |l| l == "ui: look: network.dereth.questtracker list contracts: 1 rows: Contract 7"
        ),
        "{log:?}"
    );
}

/// A plugin's ask for the server's quest list (`quests.refresh_flags`) goes out as the client's own
/// typed lines, the ask and the line that bounds its answer, from the plugin's chat allowance.
/// Behaviour: plugins.retail.the-plugins-read-the-characters-contracts-in-the-retail-client
#[test]
fn a_plugins_ask_for_the_servers_quest_list_is_said_as_the_clients_own_lines() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_with(&table, vec![contract_lister()]);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    assert!(on_line_typed(&hooks, "/flags"));
    frames(&hooks, &mut client, r.time, 3);
    assert_eq!(
        client.to_client,
        ["@myquests", "@quests-end"],
        "{:?}",
        client.chat
    );
}

/// A plugin that, on `/sayall`, sends four lines at once, printing whether each was taken, the
/// first a command it claims only after sending it.
fn sayer() -> Package {
    let manifest = r#"
id = "test.sayer"
name = "Sayer"
version = "0.1.0"
api = "0.10"
contexts = ["world"]
"#;
    let main = r#"
commands.add("sayall", "", function()
    for i, line in ipairs({ "/later now", "hello", "again", "one too many" }) do
        print("send " .. i .. " " .. tostring((pcall(chat.say, line))))
    end
    commands.add("later", "", function(args)
        print("later ran " .. args)
    end)
end)
"#;
    Package {
        origin: "sayer".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// The lines a plugin sends in the chat go out through the client's own path for a typed line,
/// held to the plugin's chat allowance (three in any three seconds) and refused when they name a
/// plugin's command (a refused line is never said), and none is taken for a command, even one the
/// plugin claimed after sending it.
/// Behaviour: plugins.retail.a-plugins-chat-lines-are-said-and-never-taken-for-a-command
#[test]
fn a_plugins_chat_lines_are_said_within_its_allowance_and_never_taken_for_a_command() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_with(&table, vec![sayer()]);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    client.to_client.clear();
    assert!(on_line_typed(&hooks, "/sayall"));
    frames(&hooks, &mut client, r.time, 3);
    assert_eq!(
        client.to_client,
        ["/later now", "hello", "again"],
        "{:?}",
        client.chat
    );
    let printed: Vec<&String> = client
        .chat
        .iter()
        .filter(|l| l.starts_with("[Sayer]"))
        .collect();
    assert_eq!(
        printed,
        [
            "[Sayer] send 1 true",
            "[Sayer] send 2 true",
            "[Sayer] send 3 true",
            "[Sayer] send 4 false"
        ],
        "{:?}",
        client.chat
    );
    // Once the command is claimed, a line naming it is refused, and never said; the allowance has
    // come back meanwhile.
    client.to_client.clear();
    client.chat.clear();
    assert!(on_line_typed(&hooks, "/sayall"));
    frames(&hooks, &mut client, r.time + 10.0, 3);
    assert_eq!(
        client.to_client,
        ["hello", "again", "one too many"],
        "{:?}",
        client.chat
    );
    assert!(
        client.chat.iter().any(|l| l == "[Sayer] send 1 false"),
        "{:?}",
        client.chat
    );
}

/// With a test's depth probe, the host tells the lines the main chat's bar keeps to bring back
/// (read only, as the client keeps them) as they change, looked for at each frame: before the
/// interface has the chat it says which step of finding it failed, and once the chat is there,
/// which chat it read. A plugin's line said leaves them as they were, as the client's own path for
/// a line puts a line there only when the player enters it.
/// Behaviour: plugins.retail.a-plugins-chat-lines-are-said-and-never-taken-for-a-command
#[test]
fn the_main_chats_kept_lines_are_told_with_a_tests_probe_and_a_plugins_line_is_not_among_them() {
    use dereth_plugin_host_retail::hooks::ChatBar;
    let bar = |element: u32, count: u32, newest: &str| ChatBar {
        element,
        count,
        newest: Some(newest.to_owned()),
    };
    let table = Table::built_in().expect("the table");
    let hooks = hooks_with(&table, vec![sayer()]);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    let _ = take_log(&hooks);
    // Not there at first: the step that failed is told, once.
    frames(&hooks, &mut client, r.time, 2);
    // Then the chat is made, and found at the next frame.
    client.history = Ok(bar(0x1000_0601, 2, "/hello"));
    frames(&hooks, &mut client, r.time + 2.0, 1);
    assert!(on_line_typed(&hooks, "/sayall"));
    frames(&hooks, &mut client, r.time + 3.0, 3);
    assert_eq!(client.to_client, ["/later now", "hello", "again"]);
    let told: Vec<String> = take_log(&hooks)
        .into_iter()
        .filter(|l| l.starts_with("chat: "))
        .collect();
    assert_eq!(
        told,
        [
            "chat: the main chat's bar was not found: the interface has no elements yet",
            "chat: the main chat's bar (element 10000601) keeps 2 lines to bring back, the newest \"/hello\""
        ]
    );
    // Told again only as it changes.
    client.history = Ok(bar(0x1000_0601, 3, "/hi"));
    frames(&hooks, &mut client, r.time + 7.0, 1);
    client.history = Err("no element 1000000E; no element 10000601".to_owned());
    frames(&hooks, &mut client, r.time + 9.0, 1);
    let told: Vec<String> = take_log(&hooks)
        .into_iter()
        .filter(|l| l.starts_with("chat: "))
        .collect();
    assert_eq!(
        told,
        [
            "chat: the main chat's bar (element 10000601) keeps 3 lines to bring back, the newest \"/hi\"",
            "chat: the main chat's bar was not found: no element 1000000E; no element 10000601"
        ]
    );
}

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

/// A plugin's friends actions go out through the client's own sender of game actions, under the
/// client's next action number, as the bytes the client sends for them: an add by the name alone
/// (`Social_AddFriend`, 0x0018) and a remove by the friend's object id (`Social_RemoveFriend`,
/// 0x0017).
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_plugins_friends_actions_go_out_as_the_clients_own_bytes() {
    use dereth_client_sdk::protocol::social::{
        FriendData, SocialAddFriend, SocialFriendsUpdate, SocialRemoveFriend,
    };
    let table = Table::built_in().expect("the table");
    let hooks = hooks_with(&table, vec![actor()]);
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
    let before = client.actions.len();
    let t = act(&hooks, &mut client, "/friendadd Aldric", r.time + 1.0, 1);
    assert_eq!(client.actions.len(), before + 1, "{:?}", client.chat);
    let added = SocialAddFriend {
        name: "Aldric".to_owned(),
    };
    assert_eq!(
        client.actions[before],
        pack_action(client.number, &added).expect("the add encodes"),
        "{:?}",
        client.chat
    );
    // The server adds the friend: the add is done.
    r.stamp += 1;
    let update = SocialFriendsUpdate {
        friends: vec![FriendData {
            id: ObjectId(0x5000_0A11),
            online: 1,
            appear_offline: 0,
            name: "Aldric".to_owned(),
            friends_list: Vec::new(),
            friend_of_list: Vec::new(),
        }],
        update_type: 1,
    };
    on_message(
        &hooks,
        &pack_event(ObjectId(r.player), r.stamp, &update).expect("the update encodes"),
    );
    let t = frames(&hooks, &mut client, t, 2);
    assert!(
        client.chat.iter().any(|l| l == "done social.friend_add"),
        "{:?}",
        client.chat
    );
    let t = act(&hooks, &mut client, "/friendremove 1342179857", t + 1.0, 1);
    assert_eq!(client.actions.len(), before + 2, "{:?}", client.chat);
    let removed = SocialRemoveFriend {
        friend_id: ObjectId(0x5000_0A11),
    };
    assert_eq!(
        client.actions[before + 1],
        pack_action(client.number, &removed).expect("the remove encodes")
    );
    // The server takes the friend away: the remove is done.
    r.stamp += 1;
    let update = SocialFriendsUpdate {
        update_type: 2,
        ..update
    };
    on_message(
        &hooks,
        &pack_event(ObjectId(r.player), r.stamp, &update).expect("the update encodes"),
    );
    frames(&hooks, &mut client, t, 2);
    assert!(
        client.chat.iter().any(|l| l == "done social.friend_remove"),
        "{:?}",
        client.chat
    );
}

/// A plugin that says, on `/recipes`, whether the host offers recipe queries.
fn recipe_asker() -> Package {
    let manifest = r#"
id = "test.recipes"
name = "Recipes"
version = "0.1.0"
api = "0.10"
contexts = ["world"]

[capabilities]
optional = ["craft.recipes"]
"#;
    let main = r#"commands.add("recipes", "", function() print("recipes " .. tostring(host.has("craft.recipes"))) end)"#;
    Package {
        origin: "recipes".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// Recipe queries (`craft.recipes`) are offered only once the server said it answers them (its
/// extension offer with the recipes flag): without the offer, as with every retail-era server and
/// the retail client, which asks for none, they are not offered and the host's log says why.
/// Behaviour: plugins.retail.recipe-queries-are-offered-only-where-the-server-answers-them
#[test]
fn recipe_queries_are_offered_only_after_the_servers_offer() {
    use dereth_client_sdk::protocol::admin::ExtensionOffer;
    let table = Table::built_in().expect("the table");
    for offered in [false, true] {
        let hooks = hooks_with(&table, vec![recipe_asker()]);
        let mut client = Fake::new(&hooks);
        client.screen = Some(screen(&table, "in_world"));
        on_frame(&hooks, &mut client, 0.0);
        let r = replay_to(&hooks, &mut client, "early-inventory-and-casting", USE);
        let log = take_log(&hooks);
        assert!(
            log.iter().any(|l| l
                == "craft.recipes: the server offered no recipe answers (the retail client does not ask for them)"),
            "{log:?}"
        );
        if offered {
            on_message(
                &hooks,
                &write_blob(&ExtensionOffer {
                    flags: ExtensionOffer::RECIPES,
                })
                .expect("the offer encodes"),
            );
        }
        let t = frames(&hooks, &mut client, r.time, 2);
        assert!(on_line_typed(&hooks, "/recipes"));
        frames(&hooks, &mut client, t, 2);
        assert!(
            client
                .chat
                .iter()
                .any(|l| l == &format!("[Recipes] recipes {offered}")),
            "{offered}: {:?}",
            client.chat
        );
        let told = take_log(&hooks)
            .iter()
            .any(|l| l == "craft.recipes: offered, as the server answers recipe queries");
        assert_eq!(told, offered);
    }
}

/// A plugin that tells each change of the selection with who made it, and selects an object on its
/// command.
fn hears_the_selection() -> dereth_client_sdk::plugins::Package {
    let manifest = "id = \"test.sel\"\nname = \"Selection\"\nversion = \"0.1.0\"\napi = \"0.16\"\n\
                    contexts = [\"pregame\", \"world\"]\n";
    let main = "on(\"world.selection_changed\", function(e)\n\
                \tchat.print(\"sel \" .. tostring(e.id) .. \" \" .. e.source .. \" \" .. tostring(e.plugin))\n\
                end)\n\
                commands.add(\"pick\", \"\", function(args) act.select(tonumber(args)) end)\n";
    dereth_client_sdk::plugins::Package {
        origin: "sel".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// The host tells who changed the selection: the player, by the mouse or a key, where the client selected while it handled the player's press; a
/// plugin, where its action asked for it, naming the plugin; and the client itself for any other
/// change, one after a press that selected something else included.
/// Behaviour: plugins.retail.the-host-tells-who-changed-the-selection
#[test]
fn the_host_tells_whether_the_player_a_plugin_or_the_client_changed_the_selection() {
    use dereth_plugin_host_retail::hooks::on_player_selected;
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![hears_the_selection()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    // The recorded session, until the character is in the world.
    let mut time = 0.0;
    let mut log = Vec::new();
    for b in &Corpus::shared("fellowship-two-monarch").blobs {
        time = seconds(b);
        if b.dir == Direction::ServerToClient {
            on_message(&hooks, &b.payload);
        } else {
            on_sent(&hooks, &b.payload, time);
        }
        on_frame(&hooks, &mut client, time);
        log.extend(take_log(&hooks));
        if log.iter().any(|l| l == "session: in_world") {
            break;
        }
    }
    assert!(log.iter().any(|l| l == "session: in_world"), "{log:?}");
    // Objects the player and the client select, and the player's own character, which the
    // plugin selects (an object the world holds).
    let me = {
        let held = hooks.lock().expect("the hooks");
        held.as_ref()
            .expect("hooks")
            .game()
            .world()
            .player
            .expect("in the world")
            .0
    };
    let ids = [me, 0x5000_0101, 0x5000_0102, 0x5000_0103, me];
    let mut frame = |client: &mut Fake| {
        time += 0.05;
        on_frame(&hooks, client, time);
    };
    client.selection = 0;
    for _ in 0..3 {
        frame(&mut client);
    }
    client.chat.clear();
    // The player's click selects the first, a key of the player's the second.
    client.selection = ids[1];
    on_player_selected(&hooks, ids[1], true);
    frame(&mut client);
    client.selection = ids[2];
    on_player_selected(&hooks, ids[2], false);
    frame(&mut client);
    // The client lets the selection go, then selects the third after a press that selected
    // another.
    client.selection = 0;
    frame(&mut client);
    on_player_selected(&hooks, 0x5000_0109, true);
    client.selection = ids[3];
    frame(&mut client);
    // A plugin selects the fourth.
    assert!(on_line_typed(&hooks, &format!("/pick {}", ids[4])));
    for _ in 0..6 {
        frame(&mut client);
    }
    let told: Vec<&str> = client
        .chat
        .iter()
        .map(String::as_str)
        .filter(|l| l.starts_with("sel "))
        .collect();
    assert_eq!(
        told,
        [
            format!("sel {} mouse nil", ids[1]),
            format!("sel {} keyboard nil", ids[2]),
            "sel nil client nil".to_owned(),
            format!("sel {} client nil", ids[3]),
            format!("sel {} plugin test.sel", ids[4]),
        ],
        "{:?}",
        client.chat
    );
}

/// A plugin that tells the shortcut bar at each change, and on its command.
fn reads_the_bar() -> Package {
    let manifest = "id = \"test.bar\"\nname = \"Bar\"\nversion = \"0.1.0\"\napi = \"0.16\"\n\
                    contexts = [\"pregame\", \"world\"]\n[capabilities]\nrequired = [\"toolbar\"]\n";
    let main = "local function told(slots)\n\
                \tlocal out = {}\n\
                \tfor _, s in ipairs(slots) do out[#out + 1] = s.slot .. \"=\" .. tostring(s.item) end\n\
                \treturn table.concat(out, \",\")\n\
                end\n\
                on(\"toolbar.changed\", function(e) chat.print(\"changed \" .. told(e.slots)) end)\n\
                commands.add(\"bar\", \"\", function() local b = toolbar.get(); chat.print(\"bar \" .. (b and told(b.slots) or \"nil\")) end)\n";
    Package {
        origin: "bar".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// A shortcut game action as the client sends it: the action's envelope, the action, and its
/// words.
fn shortcut_sent(action: u32, words: &[u32]) -> Vec<u8> {
    let mut b = GAME_ACTION_ENVELOPE.to_le_bytes().to_vec();
    b.extend(9_u32.to_le_bytes());
    b.extend(action.to_le_bytes());
    for w in words {
        b.extend(w.to_le_bytes());
    }
    b
}

/// The game actions' envelope.
const GAME_ACTION_ENVELOPE: u32 = 0xF7B1;

/// In the retail client the plugins read the shortcut bar (`toolbar`): each object the player
/// drops on it and each one taken off, as the client tells the server, is the plugins' bar
/// changed at the next frame, and what `toolbar.get` reads.
/// Behaviour: plugins.retail.the-plugins-read-the-shortcut-bar-as-the-player-changes-it
#[test]
fn the_plugins_read_the_shortcut_bar_as_the_player_changes_it() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![reads_the_bar()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    // The recorded session, until the character is in the world.
    let mut time = 0.0;
    let mut log = Vec::new();
    for b in &Corpus::shared("fellowship-two-monarch").blobs {
        time = seconds(b);
        if b.dir == Direction::ServerToClient {
            on_message(&hooks, &b.payload);
        } else {
            on_sent(&hooks, &b.payload, time);
        }
        on_frame(&hooks, &mut client, time);
        log.extend(take_log(&hooks));
        if log.iter().any(|l| l == "session: in_world") {
            break;
        }
    }
    assert!(log.iter().any(|l| l == "session: in_world"), "{log:?}");
    for _ in 0..3 {
        time += 0.05;
        on_frame(&hooks, &mut client, time);
    }
    client.chat.clear();
    let read = |client: &mut Fake, time: &mut f64| {
        assert!(on_line_typed(&hooks, "/bar"));
        for _ in 0..3 {
            *time += 0.05;
            on_frame(&hooks, client, *time);
        }
    };
    read(&mut client, &mut time);
    let before = client.chat.last().cloned().expect("the bar read");
    assert!(before.starts_with("bar "), "{before}");
    client.chat.clear();
    // The player drops an item on the third slot, then another on the eighth, and takes the
    // first off.
    on_sent(&hooks, &shortcut_sent(0x019C, &[2, 0x5000_0201, 0]), time);
    time += 0.05;
    on_frame(&hooks, &mut client, time);
    on_sent(&hooks, &shortcut_sent(0x019C, &[7, 0x5000_0202, 0]), time);
    time += 0.05;
    on_frame(&hooks, &mut client, time);
    on_sent(&hooks, &shortcut_sent(0x019D, &[2]), time);
    time += 0.05;
    on_frame(&hooks, &mut client, time);
    read(&mut client, &mut time);
    let base = before.strip_prefix("bar ").unwrap_or_default();
    let with = |extra: &str| -> String {
        if base.is_empty() {
            extra.to_owned()
        } else {
            format!("{base},{extra}")
        }
    };
    assert_eq!(
        client.chat,
        [
            format!("changed {}", with("3=1342177793")),
            format!("changed {}", with("3=1342177793,8=1342177794")),
            format!("changed {}", with("8=1342177794")),
            format!("bar {}", with("8=1342177794")),
        ],
    );
}
