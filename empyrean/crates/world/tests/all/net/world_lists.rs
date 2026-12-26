//! Divergence: V-world-lists
//! Not ACE (V-world-lists): the lists a world publishes, its portals and its places, sent over
//! the game connection to a Dereth client that asks. A client that does not is sent exactly what
//! it is sent by a world that publishes none, and a client that does reads both lists whole
//! ([`ListReading`], the client's own).
//! Fixture: a virtual-time TestServer over synthetic dats, its lists given to it.

use std::sync::{Arc, OnceLock};

use dereth_client_runtime::travel::ListReading;
use dereth_primitives::NetQueue;
use dereth_protocol::admin::{
    DddInterrogation, DddInterrogationResponse, ExtensionOffer, WorldList, WorldListAnswer,
    WorldListQuery, WorldListStatus,
};
use empyrean_testkit::{ClientId, TestServer};
use empyrean_world::managers::world_lists::{Lists, PublishedLists, PARTS_PER_SECOND, PART_BYTES};

/// A list of some hundred kilobytes that packs to several parts.
fn list(head: &str, seed: u32) -> String {
    let mut n = seed;
    let mut out = format!("{head}\n");
    for i in 0..4_000 {
        n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        out.push_str(&format!("line {i} {n:08X}\n"));
    }
    out
}

fn portals() -> String {
    list("dereth-navigation-store\t3", 1)
}

fn places() -> String {
    list("dereth-places-store\t1", 2)
}

/// The two lists, made.
fn made() -> Lists {
    Arc::new(OnceLock::from(PublishedLists::of(&portals(), &places())))
}

/// A server publishing `lists`, and a client at its character screen that answered its
/// interrogation with `flags`.
fn joined(lists: Option<Lists>, flags: u32) -> (TestServer, ClientId) {
    let mut ts = TestServer::new();
    ts.world.world_lists = lists;
    let id = ts.connect("acct", "pw");
    assert!(
        ts.run_until(1.0, |ts| !ts.received::<DddInterrogation>(id).is_empty()),
        "interrogation"
    );
    ts.send_message(
        id,
        NetQueue::ClientCache,
        &DddInterrogationResponse {
            flags,
            ..DddInterrogationResponse::default()
        },
    );
    ts.run_until(2.0, |_| false);
    (ts, id)
}

fn offers(ts: &TestServer, id: ClientId) -> Vec<u32> {
    let offers = ts.received::<ExtensionOffer>(id);
    offers.iter().map(|o| o.flags).collect()
}

/// The answer to `query`, the only one the server sends.
fn ask(ts: &mut TestServer, id: ClientId, query: WorldListQuery) -> WorldListAnswer {
    let before = ts.received::<WorldListAnswer>(id).len();
    ts.send_message(id, NetQueue::ClientCache, &query);
    ts.run_until(1.0, |ts| ts.received::<WorldListAnswer>(id).len() > before);
    let mut answers = ts.received::<WorldListAnswer>(id).split_off(before);
    assert_eq!(answers.len(), 1, "one answer to {query:?}");
    answers.remove(0)
}

/// What the client's own reading makes of the server's lists, given the copies it `kept`; and how
/// many questions it took. A list is `None` when it is the copy kept.
fn read_all(
    ts: &mut TestServer,
    id: ClientId,
    kept: impl Fn(WorldList) -> Option<String>,
) -> (Vec<(WorldList, Option<String>)>, usize) {
    let mut reading =
        ListReading::new(|list| Some(dereth_dat::overlay::record_hash(kept(list)?.as_bytes())));
    let (mut got, mut now, mut asked) = (Vec::new(), 0.0, 0);
    while !reading.done() {
        now += 0.05;
        ts.advance(0.05);
        let Some(query) = reading.ask(now) else {
            continue;
        };
        asked += 1;
        assert!(asked < 1_000, "the reading does not end");
        let answer = ask(ts, id, query);
        let whole = reading.answer(now, &answer).expect("one list's parts");
        got.extend(whole.map(|g| {
            let text = g.sent.map(|p| p.text().expect("a list that reads"));
            (g.list, text)
        }));
    }
    (got, asked)
}

#[test]
fn only_a_client_that_takes_the_lists_is_told_the_world_publishes_them() {
    const TAKES: u32 = DddInterrogationResponse::FLAG_LISTS;
    const RECIPES: u32 = DddInterrogationResponse::FLAG_RECIPES;
    for (publishes, flags, told) in [
        // The game's own client sets no flag; a Dereth client from before the lists asks only for
        // recipes.
        (true, 0, vec![]),
        (true, RECIPES, vec![ExtensionOffer::RECIPES]),
        (true, TAKES, vec![ExtensionOffer::LISTS]),
        (
            true,
            TAKES | RECIPES,
            vec![ExtensionOffer::RECIPES | ExtensionOffer::LISTS],
        ),
        (false, TAKES, vec![]),
        (false, TAKES | RECIPES, vec![ExtensionOffer::RECIPES]),
    ] {
        let (ts, id) = joined(publishes.then(made), flags);
        assert_eq!(offers(&ts, id), told, "publishes {publishes}, {flags:#x}");
    }
}

#[test]
fn a_client_that_does_not_take_the_lists_is_sent_the_same_by_a_world_that_publishes_them() {
    for flags in [0, DddInterrogationResponse::FLAG_RECIPES] {
        let sent = |lists| -> Vec<(u32, Vec<u8>)> {
            let (ts, id) = joined(lists, flags);
            let raw = ts.received_raw(id);
            raw.iter().map(|m| (m.opcode, m.body.clone())).collect()
        };
        let without = sent(None);
        assert!(!without.is_empty());
        assert_eq!(sent(Some(made())), without, "{flags:#x}");
    }
}

#[test]
fn a_client_reads_both_lists_whole_and_a_kept_copy_is_one_short_answer() {
    let (mut ts, id) = joined(Some(made()), DddInterrogationResponse::FLAG_LISTS);
    let (got, asked) = read_all(&mut ts, id, |_| None);
    let sent = [
        (WorldList::Portals, Some(portals())),
        (WorldList::Places, Some(places())),
    ];
    assert_eq!(got, sent);
    assert!(asked > 4, "several parts each: {asked}");
    for a in ts.received::<WorldListAnswer>(id) {
        assert!(a.bytes.len() <= PART_BYTES);
    }

    // The next time, with the copies it kept: a question for each, and nothing sent again.
    let before = ts.received::<WorldListAnswer>(id).len();
    let kept = |list| {
        Some(match list {
            WorldList::Portals => portals(),
            WorldList::Places => places(),
        })
    };
    let (got, asked) = read_all(&mut ts, id, kept);
    let same = [(WorldList::Portals, None), (WorldList::Places, None)];
    assert_eq!((got, asked), (same.to_vec(), 2));
    for a in ts.received::<WorldListAnswer>(id).split_off(before) {
        assert_eq!((a.status, a.bytes.len()), (WorldListStatus::Unchanged, 0));
    }

    // A copy of another month's, or a damaged one, is replaced.
    let (got, _) = read_all(&mut ts, id, |list| kept(list).map(|t| t + "more\n"));
    assert_eq!(got, sent);
}

#[test]
fn a_part_of_a_list_that_changed_or_one_past_its_end_is_answered_start_again() {
    let (mut ts, id) = joined(Some(made()), DddInterrogationResponse::FLAG_LISTS);
    let first = ask(&mut ts, id, WorldListQuery::default());
    assert_eq!((first.status, first.index), (WorldListStatus::Part, 0));
    let next = |index, sha256| WorldListQuery {
        list: WorldList::Portals,
        index,
        sha256,
    };
    let second = ask(&mut ts, id, next(1, first.sha256));
    assert_eq!((second.status, second.index), (WorldListStatus::Part, 1));
    for query in [
        next(1, [9; 32]),
        next(first.count, first.sha256),
        next(u32::MAX, first.sha256),
    ] {
        assert_eq!(
            ask(&mut ts, id, query),
            WorldListAnswer::without_part(&query, WorldListStatus::Changed)
        );
    }
}

#[test]
fn lists_not_made_yet_are_asked_for_again_and_come_once_they_are() {
    let lists = Lists::default();
    let (mut ts, id) = joined(
        Some(Arc::clone(&lists)),
        DddInterrogationResponse::FLAG_LISTS,
    );
    let query = WorldListQuery::default();
    assert_eq!(
        ask(&mut ts, id, query).status,
        WorldListStatus::NotYet,
        "still being made"
    );
    assert!(lists.set(PublishedLists::of(&portals(), &places())).is_ok());
    assert_eq!(ask(&mut ts, id, query).status, WorldListStatus::Part);
}

#[test]
fn a_session_is_sent_so_many_parts_a_second_and_no_more() {
    let (mut ts, id) = joined(Some(made()), DddInterrogationResponse::FLAG_LISTS);
    let most = PARTS_PER_SECOND as usize;
    for _ in 0..most + 5 {
        ts.send_message(id, NetQueue::ClientCache, &WorldListQuery::default());
    }
    ts.run_until(0.9, |ts| {
        ts.received::<WorldListAnswer>(id).len() >= most + 5
    });
    let status: Vec<_> = ts.received::<WorldListAnswer>(id);
    let count = |s| status.iter().filter(|a| a.status == s).count();
    assert_eq!(
        (
            count(WorldListStatus::Part),
            count(WorldListStatus::TooSoon)
        ),
        (most, 5)
    );
    ts.advance(1.1);
    assert_eq!(
        ask(&mut ts, id, WorldListQuery::default()).status,
        WorldListStatus::Part,
        "the next second's"
    );
}

#[test]
fn a_world_that_publishes_no_lists_does_not_answer_for_them() {
    let (mut ts, id) = joined(None, DddInterrogationResponse::FLAG_LISTS);
    ts.send_message(id, NetQueue::ClientCache, &WorldListQuery::default());
    ts.advance(1.0);
    assert!(ts.received::<WorldListAnswer>(id).is_empty());
}
