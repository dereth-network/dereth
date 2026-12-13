//! Items, vendors and trades in the retail client: moves, drops and merges take the client's own
//! paths while its split slider leaves the count the plugin's, and the client's sender otherwise;
//! splits, wields, salvage, vendor buys and sells and the trade's steps go through the client's
//! sender as the bytes Dereth's client sends, but a trade's close, which hides the client's own
//! trade window as its close does.

use std::sync::Mutex;

use dereth_client_sdk::net::client_session::testing::{Corpus, CorpusBlob, Direction};
use dereth_client_sdk::protocol::actions::unpack_action;
use dereth_client_sdk::protocol::items::InventoryCreateTinkeringTool;
use dereth_client_sdk::protocol::trade::{VendorBuy, VendorSell};
use dereth_client_sdk::protocol::Message;
use dereth_plugin_host_retail::hooks::{on_frame, on_line_typed, on_message, on_sent, Hooks};
use dereth_plugin_host_retail::table::Table;

use crate::common::{action_of, actor, same_but_number, screen, seconds, word, Fake};

const PUT: u32 = 0x0019;
const WIELD: u32 = 0x001A;
const DROP: u32 = 0x001B;
const MERGE: u32 = 0x0054;
const SPLIT: u32 = 0x0055;
const SALVAGE: u32 = 0x027D;
const BUY: u32 = 0x005F;
const SELL: u32 = 0x0060;
const TRADE_OPEN: u32 = 0x01F6;
const TRADE_CLOSE: u32 = 0x01F7;
const TRADE_ADD: u32 = 0x01F8;
const TRADE_ACCEPT: u32 = 0x01FA;
const TRADE_DECLINE: u32 = 0x01FB;
const TRADE_RESET: u32 = 0x0204;
/// The server's close of a trade (a game event).
const TRADE_CLOSED: u32 = 0x01FF;
/// The trade window's panel number, as the hook table gives it.
const TRADE_PANEL: u32 = 20;

/// How a recorded action was made again by the plugin.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Census {
    /// Through the client's own paths: puts, drops, merges, and trade closes (the trade window
    /// hidden).
    own: [usize; 4],
    /// Through the client's sender, as the retail client's bytes: by kind, in the order of
    /// [`KINDS`].
    sent: [usize; 13],
    /// Wields and trade adds where Dereth chose another place than the recorded player's (a
    /// plugin names neither).
    placed_otherwise: usize,
    /// Buys of the same items where the plugin's counts came out otherwise.
    counted_otherwise: usize,
}

/// The kinds whose bytes are compared, in the census's order.
const KINDS: [u32; 13] = [
    PUT,
    WIELD,
    DROP,
    MERGE,
    SPLIT,
    SALVAGE,
    BUY,
    SELL,
    TRADE_OPEN,
    TRADE_CLOSE,
    TRADE_ADD,
    TRADE_ACCEPT,
    TRADE_RESET,
];

/// The plugin's command for the recorded game action `b` of kind `kind`.
fn command(b: &CorpusBlob, kind: u32) -> String {
    let w = |at| word(&b.payload, at);
    let mut body = unpack_action(&b.payload).expect("an action").body;
    match kind {
        PUT => format!("/move {} {} {}", w(12), w(16), w(20) + 1),
        WIELD => format!("/wield {}", w(12)),
        DROP => format!("/drop {}", w(12)),
        MERGE => format!("/merge {} {} {}", w(12), w(16), w(20)),
        SPLIT => format!("/split {} {} {}", w(12), w(24), w(16)),
        SALVAGE => {
            let m = InventoryCreateTinkeringTool::read(&mut body).expect("a salvage");
            let mut items: Vec<String> = m.items.iter().map(|i| i.0.to_string()).collect();
            // The plugin lists them in the order the panel shows them; the message lists them
            // the other way round.
            items.reverse();
            format!("/salvage {} {}", m.tool.0, items.join(" "))
        }
        BUY => {
            let m = VendorBuy::read(&mut body).expect("a buy");
            let rows: Vec<String> = m
                .items
                .iter()
                .map(|p| format!("{} {}", p.iid.0, p.amount))
                .collect();
            format!("/buy {}", rows.join(" "))
        }
        SELL => {
            let m = VendorSell::read(&mut body).expect("a sale");
            let ids: Vec<String> = m.items.iter().map(|p| p.iid.0.to_string()).collect();
            format!("/sell {}", ids.join(" "))
        }
        TRADE_OPEN => format!("/topen {}", w(12)),
        TRADE_ADD => format!("/tadd {}", w(12)),
        TRADE_ACCEPT => "/taccept".to_owned(),
        TRADE_DECLINE => "/tdecline".to_owned(),
        TRADE_RESET => "/treset".to_owned(),
        _ => "/tclose".to_owned(),
    }
}

/// Replay recording `name`, every recorded item, vendor and trade action made by the plugin
/// instead, at the same moment, with the client's split slider at the whole stack.
fn replay(name: &str) -> Census {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let mut census = Census::default();
    let mut late = 0.0_f64;
    for b in &Corpus::shared(name).blobs {
        let t = seconds(b).max(late);
        client.time = t;
        let kind = action_of(b).filter(|k| KINDS.contains(k) || *k == TRADE_DECLINE);
        match (b.dir, kind) {
            (Direction::ServerToClient, _) => on_message(&hooks, &b.payload),
            (_, Some(kind)) => {
                let line = command(b, kind);
                let own = (client.puts.len(), client.drops.len(), client.merges.len());
                let panels = client.panels.len();
                let sent = client.actions.len();
                assert!(on_line_typed(&hooks, &line), "{line}");
                for k in 0..16_u32 {
                    late = t + f64::from(k);
                    client.time = late;
                    on_frame(&hooks, &mut client, late);
                    if (client.puts.len(), client.drops.len(), client.merges.len()) != own
                        || client.panels.len() > panels
                        || client.actions.len() > sent
                    {
                        break;
                    }
                }
                let at = format!("{name}: {line} at {}: {:?}", b.idx, client.chat);
                let w = |at| word(&b.payload, at);
                if client.puts.len() > own.0 {
                    assert_eq!(client.puts[own.0..], [(w(12), w(16), w(20))], "{at}");
                    census.own[0] += 1;
                } else if client.drops.len() > own.1 {
                    assert_eq!(client.drops[own.1..], [w(12)], "{at}");
                    census.own[1] += 1;
                } else if client.merges.len() > own.2 {
                    assert_eq!(client.merges[own.2..], [(w(12), w(16))], "{at}");
                    census.own[2] += 1;
                } else if client.panels.len() > panels {
                    // The trade window hidden: the client sends the close itself.
                    assert_eq!(client.panels[panels..], [(TRADE_PANEL, false)], "{at}");
                    assert_eq!(kind, TRADE_CLOSE, "{at}");
                    census.own[3] += 1;
                } else {
                    let got = &client.actions[sent..];
                    assert_eq!(got.len(), 1, "{at}");
                    let mut want = b.payload.clone();
                    if kind == SPLIT {
                        // A plugin's split goes to the container's first place.
                        want[20..24].copy_from_slice(&0_u32.to_le_bytes());
                    }
                    let place = match kind {
                        WIELD => Some(16..20),
                        TRADE_ADD => Some(16..20),
                        _ => None,
                    };
                    if let Some(place) = place.filter(|p| {
                        got[0].len() == want.len() && got[0][p.clone()] != want[p.clone()]
                    }) {
                        // Dereth chooses the place, as a double click does; the player may have
                        // dragged the item to a place of their own.
                        want[place.clone()].copy_from_slice(&got[0][place]);
                        census.placed_otherwise += 1;
                    }
                    if kind == BUY && got[0][8..] != want[8..] {
                        // The same vendor and the same items, in the same order; Dereth's buy
                        // list counts an item that doesn't stack as one, however many were asked
                        // for.
                        let read = |bytes: &[u8]| {
                            let m = VendorBuy::read(&mut unpack_action(bytes).expect("a buy").body)
                                .expect("a buy");
                            (
                                m.vendor_id,
                                m.items.iter().map(|p| p.iid).collect::<Vec<_>>(),
                            )
                        };
                        assert_eq!(read(&got[0]), read(&want), "{at}");
                        want = got[0].clone();
                        census.counted_otherwise += 1;
                    }
                    assert!(
                        same_but_number(&got[0], &want, client.number),
                        "{at}: sent {:02X?}, the client sent {:02X?}",
                        got[0],
                        b.payload
                    );
                    let k = KINDS.iter().position(|k| *k == kind).unwrap_or(12);
                    census.sent[k] += 1;
                    continue;
                }
                // The client sends what its own path asked for, and the host hears it go.
                on_sent(&hooks, &b.payload, late);
                continue;
            }
            _ => on_sent(&hooks, &b.payload, t),
        }
        on_frame(&hooks, &mut client, t);
    }
    census
}

/// Every recorded move, wield, drop, merge, split, salvage, vendor buy and sale, and trade step,
/// made by a plugin where the player made it: a move, a drop and a merge go through the client's
/// own paths with the recorded item and place (a merge of a count the client would not merge goes
/// through its sender), and the rest go out through the client's sender as the retail client's
/// own bytes, apart from the action number (and a split's place, which a plugin can't choose).
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn item_vendor_and_trade_actions_go_the_clients_own_ways_with_the_retail_clients_bytes() {
    let census: Vec<(&str, Census)> = [
        "early-inventory-and-casting",
        "long-solo-play",
        "house-purchase-and-trade",
        "requested-death-vitae-salvage",
        "combat-mode-while-moving",
        "post-relog-attribute-training",
    ]
    .into_iter()
    .map(|name| (name, replay(name)))
    .collect();
    let c = |own, sent, placed_otherwise, counted_otherwise| Census {
        own,
        sent,
        placed_otherwise,
        counted_otherwise,
    };
    // By recording: the puts, drops, merges and trade closes through the client's own paths; then, through its
    // sender, by kind (put, wield, drop, merge, split, salvage, buy, sell, trade open, close, add,
    // accept, reset); then the places and counts Dereth chose otherwise.
    assert_eq!(
        census,
        [
            (
                "early-inventory-and-casting",
                c([13, 0, 0, 0], [0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], 2, 0)
            ),
            (
                "long-solo-play",
                c(
                    [50, 3, 1, 0],
                    [0, 24, 0, 0, 2, 0, 5, 1, 0, 0, 0, 0, 0],
                    5,
                    1
                )
            ),
            (
                "house-purchase-and-trade",
                c([5, 0, 0, 1], [0, 3, 0, 0, 2, 0, 0, 0, 1, 0, 10, 2, 1], 8, 0)
            ),
            (
                "requested-death-vitae-salvage",
                c([13, 0, 3, 4], [0, 5, 0, 0, 3, 2, 1, 1, 5, 0, 4, 2, 0], 0, 0)
            ),
            (
                "combat-mode-while-moving",
                c([0, 2, 3, 0], [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0], 0, 0)
            ),
            (
                "post-relog-attribute-training",
                c([7, 0, 2, 0], [0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], 0, 0)
            ),
        ]
    );
}

/// With the client's split slider set to part of a stack, a plugin's move and drop go through the
/// client's sender as Dereth's own requests for the whole stack, never through the client's own
/// paths, which would move the slider's count; at the whole stack they take the client's paths.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_split_slider_keeps_a_plugins_whole_stack_move_and_drop_whole() {
    let table = Table::built_in().expect("the table");
    // Each case on its own: long-solo-play up to its first recorded drop, where the player holds
    // the item; then the slider set, and the move or the drop.
    let case = |slider: (u32, u32), drop: bool| {
        let hooks = Mutex::new(Some(
            Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
        ));
        let mut client = Fake::new(&hooks);
        client.screen = Some(screen(&table, "in_world"));
        on_frame(&hooks, &mut client, 0.0);
        let mut t = 0.0;
        let mut item = None;
        for b in &Corpus::shared("long-solo-play").blobs {
            t = seconds(b);
            client.time = t;
            if action_of(b) == Some(DROP) {
                item = Some(word(&b.payload, 12));
                break;
            }
            if b.dir == Direction::ServerToClient {
                on_message(&hooks, &b.payload);
            } else {
                on_sent(&hooks, &b.payload, t);
            }
            on_frame(&hooks, &mut client, t);
        }
        let item = item.expect("a recorded drop");
        let player = hooks
            .lock()
            .expect("the hooks")
            .as_ref()
            .and_then(|h| h.game().world().player)
            .expect("the player")
            .0;
        client.slider = slider;
        let line = if drop {
            format!("/drop {item}")
        } else {
            format!("/move {item} {player} 1")
        };
        crate::common::act(&hooks, &mut client, &line, t, 1);
        let sent: Vec<(u32, u32)> = client
            .actions
            .iter()
            .map(|a| (word(a, 8), word(a, 12)))
            .collect();
        (
            item,
            player,
            client.puts.clone(),
            client.drops.clone(),
            sent,
        )
    };
    // The slider at two of five: through the sender, Dereth's own request for the whole stack.
    let (item, _, puts, drops, sent) = case((2, 5), false);
    assert!(puts.is_empty() && drops.is_empty());
    assert_eq!(sent, [(PUT, item)]);
    let (item, _, puts, drops, sent) = case((2, 5), true);
    assert!(puts.is_empty() && drops.is_empty());
    assert_eq!(sent, [(DROP, item)]);
    // At the whole stack: the client's own paths, and nothing through the sender.
    let (item, player, puts, drops, sent) = case((5, 5), false);
    assert_eq!(
        (puts, drops, sent),
        (vec![(item, player, 0)], vec![], vec![])
    );
    let (item, _, puts, drops, sent) = case((5, 5), true);
    assert_eq!((puts, drops, sent), (vec![], vec![item], vec![]));
}

/// long-solo-play up to its first sale, with the vendor open; the client's open vendor as the
/// client has it when `client_has_it`, else none yet.
fn at_the_vendor<'a>(
    table: &Table,
    hooks: &'a Mutex<Option<Hooks>>,
    client_has_it: bool,
) -> (Fake<'a>, f64, u32) {
    let mut client = Fake::new(hooks);
    client.screen = Some(screen(table, "in_world"));
    on_frame(hooks, &mut client, 0.0);
    let mut t = 0.0;
    let mut sold = 0;
    for b in &Corpus::shared("long-solo-play").blobs {
        t = seconds(b);
        client.time = t;
        if action_of(b) == Some(SELL) {
            sold = word(&b.payload, 24);
            break;
        }
        if b.dir == Direction::ServerToClient {
            on_message(hooks, &b.payload);
        } else {
            on_sent(hooks, &b.payload, t);
        }
        on_frame(hooks, &mut client, t);
    }
    let vendor = hooks
        .lock()
        .expect("the hooks")
        .as_ref()
        .and_then(|h| h.game().world().shop.vendor_id)
        .expect("the vendor is open");
    if client_has_it {
        client.open_vendor = vendor.0;
    }
    on_frame(hooks, &mut client, t);
    (client, t, sold)
}

fn vendor_open(hooks: &Mutex<Option<Hooks>>) -> bool {
    hooks
        .lock()
        .expect("the hooks")
        .as_ref()
        .is_some_and(|h| h.game().world().shop.is_open())
}

/// A plugin's vendor close goes through the client's own close, which tells the server nothing;
/// the model's vendor closes with the client's, so the close settles, even with a sale still in
/// the basket (which Dereth's own close button would first ask about).
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_vendor_close_is_the_clients_own_and_the_model_closes_with_it() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let (mut client, t, sold) = at_the_vendor(&table, &hooks, true);
    // A sale the server never answers stays in the basket.
    let t = crate::common::act(&hooks, &mut client, &format!("/sell {sold}"), t, 1);
    assert_eq!(client.actions.len(), 1, "{:?}", client.chat);
    let t = crate::common::act(&hooks, &mut client, "/vclose", t + 11.0, 0);
    on_frame(&hooks, &mut client, t + 1.0);
    assert_eq!(client.vendor_closes, 1, "{:?}", client.chat);
    assert!(!vendor_open(&hooks), "the model's vendor is closed");
    assert!(
        client.chat.contains(&"done vendor.close".to_owned()),
        "{:?}",
        client.chat
    );
    assert_eq!(client.actions.len(), 1, "nothing is sent for the close");
}

/// The player walking away from the vendor (the client closing it on its own) closes the model's
/// vendor too, so the plugins read no vendor open.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_vendor_the_client_closes_on_its_own_is_closed_for_the_plugins() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let (mut client, t, _) = at_the_vendor(&table, &hooks, true);
    assert!(vendor_open(&hooks));
    client.open_vendor = 0;
    on_frame(&hooks, &mut client, t + 1.0);
    assert!(!vendor_open(&hooks), "the model's vendor is closed");
    assert_eq!(client.vendor_closes, 0, "the host closed nothing itself");
}

/// The model's vendor opening before the client's (the server's word reaches the host before the
/// client reads it) is not taken for a close: only a vendor the client had open and then had not
/// closes the model's.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_vendor_the_client_has_not_opened_yet_stays_open_for_the_plugins() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let (mut client, t, _) = at_the_vendor(&table, &hooks, false);
    on_frame(&hooks, &mut client, t + 1.0);
    on_frame(&hooks, &mut client, t + 2.0);
    assert!(vendor_open(&hooks));
}

/// A plugin's inscription goes out through the client's sender as the bytes Dereth's client sends
/// for it (no recording carries one).
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn an_inscription_goes_out_as_dereths_own_bytes() {
    use dereth_client_sdk::model::Request;
    use dereth_client_sdk::protocol::trade::WritingSetInscription;
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    // early-inventory-and-casting up to its first recorded move: the player holds an item.
    let mut t = 0.0;
    let mut item = 0;
    for b in &Corpus::shared("early-inventory-and-casting").blobs {
        t = seconds(b);
        if action_of(b) == Some(PUT) {
            item = word(&b.payload, 12);
            break;
        }
        if b.dir == Direction::ServerToClient {
            on_message(&hooks, &b.payload);
        } else {
            on_sent(&hooks, &b.payload, t);
        }
        on_frame(&hooks, &mut client, t);
    }
    crate::common::act(
        &hooks,
        &mut client,
        &format!("/inscribe {item} Kestrel"),
        t,
        1,
    );
    assert_eq!(client.actions.len(), 1, "{:?}", client.chat);
    let want = dereth_client_sdk::runtime::requests::encode(
        &Request::SetInscription(WritingSetInscription {
            object_id: dereth_client_sdk::primitives::ObjectId(item),
            text: "Kestrel".to_owned(),
        }),
        client.number,
    )
    .expect("a game action")
    .expect("it encodes");
    assert_eq!(client.actions[0], want);
}

/// A merge takes the client's own path only when the client would merge the count asked for: the
/// slider's count when the stack is the selected object, else the whole stack, as much as fits.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_merge_takes_the_clients_path_only_for_the_count_the_client_would_merge() {
    use dereth_client_sdk::contract::view::InventoryIntent;
    use dereth_client_sdk::contract::UiRequest;
    use dereth_client_sdk::model::Request;
    use dereth_client_sdk::primitives::ObjectId;
    use dereth_client_sdk::protocol::items::InventoryStackableMerge;
    use dereth_plugin_host_retail::actions::{route, Asked, Out, Paths};
    let (from, to) = (ObjectId(1), ObjectId(2));
    // Ten in the first; the second holds 25 of 100.
    let stack = |id: ObjectId| Some(if id == from { (10, 100) } else { (25, 100) });
    let asked = Asked::of(&[UiRequest::Inventory(InventoryIntent::Merge {
        item: from,
        target: to,
        amount: 10,
    })]);
    let merge = |amount| {
        Request::StackableMerge(InventoryStackableMerge {
            merge_from: from,
            merge_to: to,
            amount,
        })
    };
    let whole = Paths {
        slider: Some((1, 1)),
        ..Paths::default()
    };
    let own = Some(Out::Merge { from: 1, to: 2 });
    assert_eq!(route(&merge(10), &asked, &whole, stack), own);
    // Part of the stack: the client would merge all ten, so the sender.
    assert!(matches!(
        route(&merge(4), &asked, &whole, stack),
        Some(Out::Send(_))
    ));
    // The stack selected with the slider at four: the client merges four.
    let selected = Paths {
        slider: Some((4, 10)),
        selected: Some(from),
        ..Paths::default()
    };
    assert_eq!(route(&merge(4), &asked, &selected, stack), own);
    assert!(matches!(
        route(&merge(10), &asked, &selected, stack),
        Some(Out::Send(_))
    ));
    // Without the client's own merge, the sender.
    let missing = Paths {
        missing: vec!["merge-stacks"],
        ..whole
    };
    assert!(matches!(
        route(&merge(10), &asked, &missing, stack),
        Some(Out::Send(_))
    ));
}

/// After a buy, the item the player holds is the one the server made for the purchase, never the
/// vendor's stock row of the same name, so a plugin selling what it bought sells that.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_bought_item_is_held_under_its_own_id_not_the_stock_rows() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    // long-solo-play's first buy: one of the stock row 0x80000A6E, made by the server as
    // 0x80000A6F.
    let blobs = &Corpus::shared("long-solo-play").blobs;
    let at = blobs
        .iter()
        .position(|b| action_of(b) == Some(BUY))
        .expect("a recorded buy");
    let mut t = 0.0;
    for b in &blobs[..at + 15] {
        t = seconds(b);
        if b.dir == Direction::ServerToClient {
            on_message(&hooks, &b.payload);
        } else {
            on_sent(&hooks, &b.payload, t);
        }
        on_frame(&hooks, &mut client, t);
    }
    let name = hooks
        .lock()
        .expect("the hooks")
        .as_ref()
        .and_then(|h| {
            h.game()
                .world()
                .weenie(dereth_client_sdk::primitives::ObjectId(0x8000_0A6E))
                .map(|w| w.pwd.name.clone())
        })
        .expect("the stock row");
    crate::common::act(&hooks, &mut client, &format!("/held {name}"), t, 0);
    assert_eq!(
        client.chat.last().map(String::as_str),
        Some(&*format!("held {}", 0x8000_0A6F_u32)),
        "{:?}",
        client.chat
    );
}

/// Recording `name` replayed into `hooks` up to its first trade close the player sent, with the
/// trade open; answers that close, whole, and when it was sent, and the server's messages after it.
fn to_trade_close(
    hooks: &Mutex<Option<Hooks>>,
    client: &mut Fake<'_>,
    name: &str,
) -> (Vec<u8>, f64, Vec<CorpusBlob>) {
    let blobs = &Corpus::shared(name).blobs;
    for (k, b) in blobs.iter().enumerate() {
        let t = seconds(b);
        client.time = t;
        if b.dir == Direction::ServerToClient {
            on_message(hooks, &b.payload);
        } else if action_of(b) == Some(TRADE_CLOSE) {
            let after = blobs[k + 1..]
                .iter()
                .filter(|b| b.dir == Direction::ServerToClient)
                .cloned()
                .collect();
            return (b.payload.clone(), t, after);
        } else {
            on_sent(hooks, &b.payload, t);
        }
        on_frame(hooks, client, t);
    }
    panic!("{name} has no trade close");
}

/// The server's messages `after`, each with a frame, until the plugin's line `line` is shown or
/// they run out.
fn until_shown(
    hooks: &Mutex<Option<Hooks>>,
    client: &mut Fake<'_>,
    after: &[CorpusBlob],
    line: &str,
) {
    for b in after {
        if client.chat.iter().any(|l| l == line) {
            return;
        }
        let t = seconds(b);
        client.time = t;
        on_message(hooks, &b.payload);
        on_frame(hooks, client, t);
    }
}

/// A plugin's trade close hides the client's own trade window, as the window's close does (the
/// client then tells the server itself), and nothing goes through the client's sender for it; the
/// plugin's close settles with the window closed. Without the client's panel toggle, the close goes
/// through the sender as Dereth's own bytes.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_trade_close_hides_the_clients_own_trade_window_not_through_the_sender() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let (close, t, after) = to_trade_close(&hooks, &mut client, "requested-death-vitae-salvage");
    assert!(on_line_typed(&hooks, "/tclose"));
    let mut now = t;
    for _ in 0..3 {
        now += 0.25;
        client.time = now;
        on_frame(&hooks, &mut client, now);
    }
    assert_eq!(client.panels, [(TRADE_PANEL, false)], "{:?}", client.chat);
    assert!(client.actions.is_empty(), "nothing through the sender");
    // The client sends its own close, and the server closes the trade.
    on_sent(&hooks, &close, now);
    until_shown(&hooks, &mut client, &after, "done trade.close");
    assert!(
        client.chat.iter().any(|l| l == "done trade.close"),
        "{:?}",
        client.chat
    );

    // Without the client's panel toggle, Dereth's own bytes through the sender.
    let mut state = Hooks::with_packages(&table, None, vec![actor()]).expect("hooks");
    state.path_missing("show-panel");
    let hooks = Mutex::new(Some(state));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let (close, t, _) = to_trade_close(&hooks, &mut client, "requested-death-vitae-salvage");
    assert!(on_line_typed(&hooks, "/tclose"));
    let mut now = t;
    for _ in 0..3 {
        now += 0.25;
        client.time = now;
        on_frame(&hooks, &mut client, now);
    }
    assert!(client.panels.is_empty());
    assert_eq!(client.actions.len(), 1, "{:?}", client.chat);
    assert!(same_but_number(&client.actions[0], &close, client.number));
}

/// The player's own close of the trade window (the client tells the server, which closes the
/// trade) reaches the model: the plugins read the trade as closed.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn the_players_own_trade_close_reaches_the_plugins() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    on_frame(&hooks, &mut client, 0.0);
    let (close, t, after) = to_trade_close(&hooks, &mut client, "requested-death-vitae-salvage");
    assert!(on_line_typed(&hooks, "/tinfo"));
    on_frame(&hooks, &mut client, t + 0.1);
    assert_eq!(client.chat.last().map(String::as_str), Some("trade open"));
    on_sent(&hooks, &close, t + 0.2);
    // The server's messages up to its close of the trade.
    let closed = after
        .iter()
        .position(|b| b.payload.len() >= 16 && word(&b.payload, 12) == TRADE_CLOSED)
        .expect("the server closes the trade");
    for b in &after[..=closed] {
        client.time = seconds(b);
        on_message(&hooks, &b.payload);
        on_frame(&hooks, &mut client, seconds(b));
    }
    assert!(on_line_typed(&hooks, "/tinfo"));
    let now = client.time + 0.1;
    on_frame(&hooks, &mut client, now);
    assert_eq!(client.chat.last().map(String::as_str), Some("trade none"));
    assert!(client.panels.is_empty() && client.actions.is_empty());
}

/// A plugin's unwield (`items.unwield`, a move into the pack) goes through the client's own move
/// and settles as Dereth's move does, as `items.move`, on the server's answers: in each recording,
/// at the first time the player put a wielded item into the pack.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn an_unwield_through_the_clients_own_move_settles_on_the_servers_answers() {
    let table = Table::built_in().expect("the table");
    let mut seen = Vec::new();
    for name in [
        "early-inventory-and-casting",
        "long-solo-play",
        "requested-death-vitae-salvage",
    ] {
        let hooks = Mutex::new(Some(
            Hooks::with_packages(&table, None, vec![actor()]).expect("hooks"),
        ));
        let mut client = Fake::new(&hooks);
        client.screen = Some(screen(&table, "in_world"));
        on_frame(&hooks, &mut client, 0.0);
        let blobs = &Corpus::shared(name).blobs;
        let mut found = None;
        for (k, b) in blobs.iter().enumerate() {
            let t = seconds(b);
            client.time = t;
            if b.dir == Direction::ServerToClient {
                on_message(&hooks, &b.payload);
            } else if action_of(b) == Some(PUT) {
                let (item, container) = (word(&b.payload, 12), word(&b.payload, 16));
                let wielded = hooks.lock().expect("hooks").as_ref().is_some_and(|h| {
                    let w = h.game().world();
                    w.player.is_some_and(|p| {
                        p.0 == container
                            && w.weenie(dereth_client_sdk::primitives::ObjectId(item))
                                .and_then(|x| x.pwd.wielder_id)
                                == Some(p)
                    })
                });
                if wielded {
                    found = Some((k, item, t));
                    break;
                }
                on_sent(&hooks, &b.payload, t);
            } else {
                on_sent(&hooks, &b.payload, t);
            }
            on_frame(&hooks, &mut client, t);
        }
        let Some((k, item, t)) = found else {
            continue;
        };
        assert!(on_line_typed(&hooks, &format!("/unwield {item}")));
        let mut now = t;
        for _ in 0..3 {
            now += 0.25;
            client.time = now;
            on_frame(&hooks, &mut client, now);
        }
        let player = hooks
            .lock()
            .expect("hooks")
            .as_ref()
            .and_then(|h| h.game().world().player)
            .expect("the player");
        assert_eq!(
            client.puts,
            [(item, player.0, 0)],
            "{name}: {:?}",
            client.chat
        );
        // The client sends its move, and the server answers as recorded.
        on_sent(&hooks, &blobs[k].payload, now);
        until_shown(
            &hooks,
            &mut client,
            &blobs[k + 1..]
                .iter()
                .filter(|b| b.dir == Direction::ServerToClient)
                .take(60)
                .cloned()
                .collect::<Vec<_>>(),
            "done items.move",
        );
        // A frame after the last answer.
        on_frame(&hooks, &mut client, now + 5.0);
        assert!(
            client.chat.iter().any(|l| l == "done items.move"),
            "{name}: {:?}",
            client.chat
        );
        seen.push(name);
    }
    assert_eq!(
        seen,
        [
            "early-inventory-and-casting",
            "long-solo-play",
            "requested-death-vitae-salvage"
        ]
    );
}
