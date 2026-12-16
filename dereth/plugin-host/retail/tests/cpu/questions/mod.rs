//! Questions put to the character: the client's own dialog, a plugin's answer going out once,
//! and the server's audit of the plugins.

use crate::common::{
    act, actor, frames, hooks_with, replay_to, screen, seconds, word, Fake, Replay, ANSWER,
    GAME_EVENT, USE, USE_ON,
};
use dereth_client_sdk::model::questions::Ender;
use dereth_client_sdk::model::Request;
use dereth_client_sdk::net::client_session::testing::{Corpus, Direction};
use dereth_client_sdk::net::client_session::SessionEvent;
use dereth_client_sdk::plugins::{Package, PluginHook};
use dereth_client_sdk::primitives::ObjectId;
use dereth_client_sdk::protocol::actions::pack_action;
use dereth_client_sdk::protocol::admin::{AdminQueryPlugin, AdminQueryPluginList};
use dereth_client_sdk::protocol::comms::{
    CharacterConfirmationDone, CharacterConfirmationRequest, CharacterConfirmationResponse,
};
use dereth_client_sdk::protocol::events::pack_event;
use dereth_client_sdk::protocol::{write_blob, Message, Opcode};
use dereth_client_sdk::runtime::frame_hook::{audit_reply, AuditReply};
use dereth_client_sdk::runtime::requests;
use dereth_plugin_host_retail::game::Game;
use dereth_plugin_host_retail::hooks::{
    on_audit, on_frame, on_line_typed, on_message, on_question, on_sent, take_log, AuditAsked,
    Hooks,
};
use dereth_plugin_host_retail::host::{Host, Seen};
use dereth_plugin_host_retail::table::Table;
use std::sync::Mutex;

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

/// The server takes back a fellowship invitation the game shows in its own box, which the client
/// leaves up: with the client fix `fellowship-withdrawal` on, the host closes that box the client's
/// own way, once, and nothing is sent; off, the box is left as the client leaves it. A take-back
/// naming another invitation (the server's word to an inviter that theirs ended) closes nothing,
/// and doesn't end this one for the plugins.
/// Behaviour: plugins.retail.the-fellowship-withdrawal-fix-closes-a-taken-back-invitations-box-and-sends-nothing
#[test]
fn switched_on_a_fellowship_invitation_the_server_takes_back_has_its_box_closed_and_nothing_sent() {
    for on in [true, false] {
        let table = Table::built_in().expect("the table");
        let hooks = with_answerer(&table);
        hooks
            .lock()
            .expect("the hooks")
            .as_mut()
            .expect("hooks")
            .fellowship_withdrawal(on);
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
        assert!(!on_question(&hooks, 4, 0x95, r.time + 0.1));
        client.fellowship_box_for = Some(0x95);
        let mut now = frames(&hooks, &mut client, r.time, 1);
        take_log(&hooks);

        // Another invitation's end: no box closes, and this one is still open.
        take_back(&hooks, &mut r, 4, 0x77);
        now = frames(&hooks, &mut client, now, 1);
        assert!(client.taken_back.is_empty(), "on {on}");
        assert_eq!(client.fellowship_box_for, Some(0x95), "on {on}");
        assert!(
            !client.chat.iter().any(|l| l == "ended 149 server"),
            "on {on}: {:?}",
            client.chat
        );

        // This one's: its box closes with the fix on, and nothing is sent either way.
        take_back(&hooks, &mut r, 4, 0x95);
        frames(&hooks, &mut client, now, 2);
        assert!(answers(&client).is_empty(), "on {on}");
        assert!(
            client.chat.iter().any(|l| l == "ended 149 server"),
            "on {on}: {:?}",
            client.chat
        );
        let log = take_log(&hooks).join("\n");
        let closed = "question 149 (kind 4): taken back by the server, the game's box closed";
        if on {
            assert_eq!(client.taken_back, [(4, 0x95)]);
            assert_eq!(client.fellowship_box_for, None);
            assert!(log.contains(closed), "{log}");
        } else {
            assert!(client.taken_back.is_empty());
            assert_eq!(client.fellowship_box_for, Some(0x95));
            assert!(!log.contains(closed), "{log}");
        }
    }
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
