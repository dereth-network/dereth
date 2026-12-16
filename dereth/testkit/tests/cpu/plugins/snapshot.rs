//! The mirror feed `snapshot` on recorded sessions: a client fed only the snapshot, at any point
//! in a session, holds what the client that played it holds.
//!
//! Each recording is played, and at each join point the host's snapshot is fed, one message a
//! frame, to a fresh client, which is set against the client that played.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::plugins::PluginRun;

/// What was received in a session that the comparison takes from it: the objects created (a
/// vendor's stock is made from its list instead), and whether the server has a trade open.
struct Received {
    created: BTreeSet<u32>,
    vendors: BTreeSet<u32>,
    trade: bool,
}

fn first_dword(b: &[u8], op: u32) -> Option<u32> {
    let (_, o, body) = dereth_plugin_host::snapshot::split(b)?;
    let id: [u8; 4] = body.get(..4)?.try_into().ok()?;
    (o == op).then_some(u32::from_le_bytes(id))
}

impl Received {
    fn of(history: &[Vec<u8>]) -> Self {
        Self {
            created: history
                .iter()
                .filter_map(|b| first_dword(b, 0xF745))
                .collect(),
            vendors: history
                .iter()
                .filter_map(|b| first_dword(b, 0x0062))
                .collect(),
            // The last trade message received opens a trade or changes it.
            trade: history
                .iter()
                .filter_map(|b| dereth_plugin_host::snapshot::split(b).map(|(_, op, _)| op))
                .rfind(|op| (0x01FD..=0x0208).contains(op))
                .is_some_and(|op| op != 0x01FF),
        }
    }
}

/// What a client holds that the snapshot promises, as text by part: each object's description,
/// physics and contents, the character's own state, its magic, and the social and trade state.
///
/// Left out, as no message received carries them: a vendor's stock (made from the vendor's list,
/// which answers the player's use of the vendor, and described as the vendor's); a trade the player
/// has asked for and the server has not yet opened; the account's name, which the client sets as it
/// enters the world; the client's own selection, its wait for an object's description it asked
/// for again, and its shortcut bar, which it changes itself after the description (it tells the
/// server of a change, and is never told one); and counters of the client's own: its
/// component updates, the spells it has been told were learned or researched (carried across
/// entering the world again), and the stale property updates it turned away.
fn held(run: &mut PluginRun, r: &Received, stock: &BTreeSet<u32>) -> BTreeMap<String, String> {
    let w = run.world_mut();
    let mut m = BTreeMap::new();
    let counters = |mut text: String| {
        for name in ["rejected: ", "learned_serial: ", "research_serial: "] {
            let mut out = String::with_capacity(text.len());
            let mut rest = text.as_str();
            while let Some(at) = rest.find(name) {
                out.push_str(&rest[..at + name.len()]);
                rest = rest[at + name.len()..].trim_start_matches(|c: char| c.is_ascii_digit());
                out.push('_');
            }
            out.push_str(rest);
            text = out;
        }
        text
    };
    for (id, x) in w.tables.weenies.iter() {
        if (r.created.contains(&id.0) && !stock.contains(&id.0)) || Some(id) == w.player {
            let mut x = x.clone();
            x.selected = false;
            x.awaiting_authentication = false;
            m.insert(format!("object 0x{:08X}", id.0), counters(format!("{x:?}")));
        }
    }
    for (id, x) in w.tables.physics.iter() {
        m.insert(format!("physics 0x{:08X}", id.0), format!("{x:?}"));
    }
    for (id, x) in w.tables.inventories.iter() {
        m.insert(format!("contents 0x{:08X}", id.0), format!("{x:?}"));
    }
    m.insert("player".into(), format!("{:?}", w.player));
    let mut character = w.player_system.clone();
    character.account = String::new();
    character.shortcuts = Default::default();
    if let Some(module) = character.module.as_mut() {
        module.shortcuts = None;
    }
    m.insert("character".into(), format!("{character:?}"));
    let mut magic = w.magic.clone();
    magic.component_serial = 0;
    m.insert("magic".into(), counters(format!("{magic:?}")));
    m.insert("fellowship".into(), format!("{:?}", w.fellowship));
    m.insert("allegiance".into(), format!("{:?}", w.allegiance));
    m.insert("contracts".into(), format!("{:?}", w.contracts));
    m.insert("house".into(), format!("{:?}", w.house));
    if r.trade {
        m.insert("trade".into(), format!("{:?}", w.trade));
    }
    m
}

/// The parts that differ between two clients' holdings, each with the first place they differ.
fn differing(
    a: &BTreeMap<String, String>,
    b: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for k in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
        let what = match (a.get(k), b.get(k)) {
            (Some(x), Some(y)) if x == y => continue,
            (Some(x), Some(y)) => {
                let at = x
                    .bytes()
                    .zip(y.bytes())
                    .position(|(p, q)| p != q)
                    .unwrap_or(0);
                let from = at.saturating_sub(60);
                format!(
                    "played …{}… snapshot …{}…",
                    x.get(from..(at + 80).min(x.len())).unwrap_or(""),
                    y.get(from..(at + 80).min(y.len())).unwrap_or("")
                )
            }
            (Some(_), None) => "only the played client's".to_owned(),
            (None, Some(_)) => "only the snapshot's".to_owned(),
            (None, None) => continue,
        };
        out.insert(k.clone(), what);
    }
    out
}

/// One join: when, the snapshot's size and make-up, and what its client differs in.
struct Join {
    at: f64,
    messages: usize,
    bytes: usize,
    kinds: BTreeMap<&'static str, (usize, usize)>,
    differs: BTreeMap<String, String>,
}

/// `session` played, joined at each of `points` (seconds after entering the world); and the message
/// types the snapshot's table had no rule for.
fn joins(session: &str, points: &[f64]) -> (Vec<Join>, BTreeMap<u32, u64>) {
    let mut run = PluginRun::new();
    run.keep_history();
    run.login(session, None);
    let mut out = Vec::new();
    let mut at = 0.0;
    for &p in points {
        run.advance(p - at);
        at = p;
        let r = Received::of(run.history());
        let stock: BTreeSet<u32> = run
            .world_mut()
            .tables
            .weenies
            .iter()
            .filter(|(_, x)| x.pwd.container_id.is_some_and(|c| r.vendors.contains(&c.0)))
            .map(|(id, _)| id.0)
            .collect();
        let snapshot = run.joining_snapshot();
        let (messages, bytes, kinds) = (snapshot.messages(), snapshot.bytes(), snapshot.kinds());
        let played = held(&mut run, &r, &stock);
        let mut fed = PluginRun::new();
        fed.receive_each(&messages);
        let differs = differing(&played, &held(&mut fed, &r, &stock));
        out.push(Join {
            at: p,
            messages: messages.len(),
            bytes,
            kinds,
            differs,
        });
    }
    (out, run.host().snapshot().unknown().clone())
}

/// The recordings joined, each at points from just after entering the world to shortly before it
/// logs out: the training dungeon end to end (fights, equipping, a vendor, portals, chests,
/// corpses), a fellowship and an allegiance, a death with vitae and salvage, and a house bought
/// with a trade.
const RECORDINGS: &[(&str, &[f64])] = &[
    ("long-solo-play", &[5.0, 120.0, 300.0, 600.0, 900.0, 1060.0]),
    ("fellowship-one-vassal", &[5.0, 150.0, 350.0, 520.0]),
    (
        "requested-death-vitae-salvage",
        &[5.0, 400.0, 900.0, 1300.0, 1690.0],
    ),
    ("house-purchase-and-trade", &[5.0, 400.0, 900.0, 1320.0]),
];

/// Behaviour: plugins.remote.a-mirror-plugin-that-joins-late-is-sent-the-state-so-far
#[test]
fn a_client_fed_only_the_snapshot_holds_what_the_client_that_played_holds() {
    let mut wrong = String::new();
    for (session, points) in RECORDINGS {
        let (joined, unknown) = joins(session, points);
        assert!(
            unknown.is_empty(),
            "{session}: types with no rule: {unknown:?}"
        );
        for j in joined {
            for (part, what) in &j.differs {
                let _ = writeln!(wrong, "{session} at {} s: {part}: {what}", j.at);
            }
        }
    }
    assert!(wrong.is_empty(), "the snapshot's client differs:\n{wrong}");
    note_asserted("plugins.remote.a-mirror-plugin-that-joins-late-is-sent-the-state-so-far");
}

/// Not a claim: each join's size and the kinds it holds most of.
#[test]
#[ignore = "instrument: prints the snapshot's size at each join on the recorded sessions"]
fn how_large_the_snapshot_is_on_recorded_sessions() {
    let mut out = String::new();
    for (session, points) in RECORDINGS {
        let (joined, unknown) = joins(session, points);
        for j in joined {
            let mut most: Vec<_> = j.kinds.iter().collect();
            most.sort_by_key(|(_, (_, b))| std::cmp::Reverse(*b));
            let most: Vec<String> = most
                .iter()
                .take(4)
                .map(|(k, (n, b))| format!("{k} {n} ({b} B)"))
                .collect();
            let _ = writeln!(
                out,
                "{session} at {:>5.0} s: {:>5} messages, {:>7} bytes; differs in {}; most: {}",
                j.at,
                j.messages,
                j.bytes,
                j.differs.len(),
                most.join(", ")
            );
        }
        let _ = writeln!(out, "{session}: types with no rule: {unknown:?}");
    }
    eprintln!("{out}");
}
