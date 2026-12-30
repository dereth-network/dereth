//! The plugins' actions in the retail client: Dereth's interaction step makes the requests, and
//! those the client keeps no state of its own for go out through the client's own sender of game
//! actions, under its own action numbers, as the bytes Dereth's client sends. An action the host
//! can't carry out yet fails at once as `unavailable`.
//!
//! The server's questions to the player and its audit of the plugins: a question that is a
//! plugin's to answer by Dereth's own rule opens no dialog and is answered through the client's
//! own sender, every other question goes on to the client's own dialog, and the audit is answered
//! with Dereth's own answer, never the client's.

use crate::common::{
    act, action_of, actor, frames, hooks_with, into_world, replay_to, same_but_number, screen,
    seconds, word, Fake, USE,
};
use dereth_client_sdk::net::client_session::testing::{Corpus, CorpusBlob, Direction};
use dereth_client_sdk::plugins::Package;
use dereth_client_sdk::primitives::ObjectId;
use dereth_client_sdk::protocol::actions::{pack_action, unpack_action};
use dereth_client_sdk::protocol::events::pack_event;
use dereth_client_sdk::protocol::social::FellowshipCreate;
use dereth_client_sdk::protocol::{write_blob, Message};
use dereth_plugin_host_retail::hooks::{
    on_frame, on_line_typed, on_message, on_sent, stamped, take_log, Hooks, LOG_MESSAGES_FOR,
};
use dereth_plugin_host_retail::table::Table;
use std::sync::Mutex;

/// The fellowship's game actions.
const CREATE: u32 = 0x00A2;
const QUIT: u32 = 0x00A3;
const RECRUIT: u32 = 0x00A5;
const NEW_LEADER: u32 = 0x0290;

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
/// client` with the check that stopped it in brackets, with nothing sent, never waiting out its
/// time: a recruit while the character is in no fellowship, a recruit of a player the client
/// doesn't know (someone out of sight), and the leadership handed to someone not in the
/// fellowship. A recruit of a player it knows, in a fellowship, goes.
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
                // In no fellowship yet: a recruit fails saying the character is in none.
                let chat = refused(&hooks, &mut client, &format!("/frecruit {target}"), t);
                let failed =
                    "failed social.fellowship_recruit refused by the client (not in a fellowship)";
                assert!(chat.iter().any(|l| l == failed), "{chat:?}");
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
    for (line, failed) in [
        (
            format!("/frecruit {unknown}"),
            "failed social.fellowship_recruit refused by the client (not a player)",
        ),
        (
            format!("/fleader {unknown}"),
            "failed social.fellowship_leader refused by the client (not a member)",
        ),
        (
            format!("/fleader {target}"),
            "failed social.fellowship_leader refused by the client (not a member)",
        ),
    ] {
        let chat = refused(&hooks, &mut client, &line, t);
        assert!(chat.iter().any(|l| *l == failed), "{line}: {chat:?}");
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

/// The client's own fellowship page asks for the fellows' vitals as it opens and stops them as it
/// closes. A page closed while a plugin wants them has them asked for again, a plugin's want asks
/// under the open page too, each time it says so, and its end stops nothing the page wants.
/// Behaviour: plugins.actions.a-plugin-keeps-its-fellows-vitals-live-until-none-wants-them
#[test]
fn the_fellows_vitals_a_plugin_wants_outlast_the_clients_own_fellowship_page() {
    use dereth_client_sdk::protocol::social::FellowshipUpdateRequest;
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut now = replay_to(&hooks, &mut client, "fellowship-two-monarch", RECRUIT).time;
    client.actions.clear();
    // What the host sent, over a second and a half of frames, of a line typed or of the page opened or closed.
    let mut asked = |line: Option<&str>, page: Option<i32>| -> Vec<(u32, u32)> {
        if let Some(on) = page {
            let blob = pack_action(900, &FellowshipUpdateRequest { on }).expect("it encodes");
            on_sent(&hooks, &blob, now);
        }
        if let Some(line) = line {
            assert!(on_line_typed(&hooks, line), "{line}");
        }
        for _ in 0..15 {
            now += 0.1;
            client.time = now;
            on_frame(&hooks, &mut client, now);
        }
        client
            .actions
            .drain(..)
            .map(|a| (word(&a, 8), word(&a, 12)))
            .collect()
    };
    const FEED: u32 = 0x00A6;
    assert_eq!(asked(None, Some(0)), [], "the player's page is closed");
    assert_eq!(asked(Some("/fwatch on"), None), [(FEED, 1)]);
    assert_eq!(asked(None, Some(1)), [], "the page opens");
    assert_eq!(asked(None, Some(0)), [(FEED, 1)], "it closes: asked again");
    assert_eq!(asked(Some("/fwatch off"), None), [(FEED, 0)]);
    assert_eq!(asked(None, Some(1)), []);
    assert_eq!(asked(Some("/fwatch on"), None), [(FEED, 1)]);
    assert_eq!(asked(Some("/fwatch on"), None), [(FEED, 1)], "said again");
    assert_eq!(asked(Some("/fwatch off"), None), [], "the page keeps them");
    assert_eq!(asked(None, Some(0)), [], "the client's own stop was enough");
}

/// A plugin's tell to an object goes out through the client's sender, once; a reply a plugin
/// types is the client's own to say, and the host sends no second one.
/// Behaviour: plugins.chat.a-plugin-tells-an-object-something-by-its-id
#[test]
fn a_tell_by_id_goes_through_the_clients_sender_and_a_typed_reply_does_not() {
    use dereth_client_sdk::contract::UiRequest;
    use dereth_client_sdk::model::Request;
    use dereth_client_sdk::protocol::comms::CommunicationTalkDirect;
    use dereth_plugin_host_retail::actions::{route, Asked, Paths};
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let r = replay_to(&hooks, &mut client, "fellowship-two-monarch", RECRUIT);
    let target = word(&r.action, 12);
    client.actions.clear();
    act(
        &hooks,
        &mut client,
        &format!("/tellid {target} hello"),
        r.time + 1.0,
        1,
    );
    let told = |client: &Fake<'_>| -> Vec<(u32, String)> {
        client
            .actions
            .iter()
            .filter(|a| word(a, 8) == 0x0032)
            .map(|a| {
                let mut body = unpack_action(a).expect("an action").body;
                let m = CommunicationTalkDirect::read(&mut body).expect("a tell");
                (m.target.0, m.message)
            })
            .collect()
    };
    assert_eq!(told(&client), [(target, "hello".to_owned())]);
    // A tell the step makes of a chat line, a reply, is said by the client itself.
    let reply = Request::TalkDirect(CommunicationTalkDirect {
        message: "yes".into(),
        target: ObjectId(target),
    });
    let line = UiRequest::ChatLineOnBehalf {
        text: "/r yes".into(),
        window: 0,
    };
    let asked = Asked::of(&[line]);
    assert_eq!(route(&reply, &asked, &Paths::default(), |_| None), None);
}
