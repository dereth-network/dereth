//! Behaviour: none (the codec's own contract: frames to bytes and back, the bounds, the hello's
//! negotiation and an entry's turns; the conformance suite run over a socket pins the binding).

use dereth_plugin_api::schema::OPS;
use dereth_plugin_api::{Game, Value};

use crate::args::{named, positional};
use crate::entry::{InFrame, Step};
use crate::frame::{Dir, FailKind, Failure, Frame, Message, MirrorFrame};
use crate::negotiate::{choose_protocol, grant_feeds, Budget, Hello, Mode, Pace, Welcome};
use crate::token::{hex, same};
use crate::wire::{self, Decoder, WireError, MAX_ATTACHMENT, MAX_FRAME};
use crate::{encode, Raw};

fn round_trip(f: &Frame) -> Frame {
    let bytes = encode(f).expect("encodes");
    let mut d = Decoder::new();
    d.push(&bytes);
    let raw = d.next_frame().expect("a frame").expect("whole");
    assert_eq!(d.pending(), 0);
    Frame::from_raw(raw).expect("a message")
}

fn welcome() -> Welcome {
    Welcome {
        protocol: 1,
        api: "0.8".into(),
        game: "dereth".into(),
        host_name: "dereth-headless".into(),
        host_version: "1.0.0".into(),
        plugin: "example.xp".into(),
        capabilities: Value::map().with("core", "full").with("ui.window", "kept"),
        ops: None,
        unavailable: vec!["combat.attack".into()],
        extensions: [("x-example.radar".to_owned(), 2)].into_iter().collect(),
        feeds: vec![],
        facts: vec!["time".into()],
        budget: Budget {
            entry_ms: 4.0,
            load_entries: 25.0,
            frame_entries: 2.0,
            backlog_bytes: Some(64 << 20),
        },
        mode: Mode::InFrame,
        pace: Pace::Free,
        session: "pregame".into(),
    }
}

#[test]
fn every_message_survives_its_bytes() {
    let frames = vec![
        Frame::Hello(Hello {
            protocol: vec![1],
            token: Some("ab".into()),
            mode: Mode::Mirror,
            plugin: Some(Value::map().with("id", "example.xp")),
            feeds: vec!["messages.raw".into()],
            pace: Pace::Lockstep,
            sdk: None,
        }),
        Frame::Welcome(Box::new(welcome())),
        Frame::Refused {
            reason: "no".into(),
        },
        Frame::Init { entry: 1 },
        Frame::Deliver {
            entry: 2,
            event: "chat.line".into(),
            data: Value::map().with("text", "hi\nthere"),
        },
        Frame::Call {
            id: 7,
            entry: Some(2),
            op: "chat.print".into(),
            args: Value::map().with("text", "x"),
        },
        Frame::Call {
            id: 8,
            entry: None,
            op: "act.request".into(),
            args: Value::map(),
        },
        Frame::Result {
            id: 7,
            answer: Ok(Value::Nil),
        },
        Frame::Result {
            id: 7,
            answer: Err(Failure {
                kind: FailKind::BadArgs,
                text: "the text".into(),
            }),
        },
        Frame::Done {
            entry: 2,
            answer: Ok(Value::Int(3)),
        },
        Frame::Done {
            entry: 2,
            answer: Err("boom".into()),
        },
        Frame::Over { entry: 2 },
        Frame::Frame(MirrorFrame {
            n: 9,
            messages: vec![
                Message {
                    dir: Dir::Received,
                    bytes: vec![0xB0, 0xF7, 0, 0, 1],
                },
                Message {
                    dir: Dir::Sent,
                    bytes: vec![],
                },
            ],
            events: vec![("action.completed".into(), Value::map().with("id", 3))],
            facts: Value::map().with("selection", Value::Nil),
            more: true,
            snapshot: false,
        }),
        Frame::FrameDone { n: 9 },
        Frame::Bye {
            reason: "unloaded".into(),
        },
        Frame::Extension {
            t: "x-example.radar.ping".into(),
            body: Value::map().with("n", 1),
        },
    ];
    for f in frames {
        assert_eq!(round_trip(&f), f, "{}", f.kind());
    }
}

#[test]
fn a_mirror_frames_messages_travel_as_attachments_named_by_index() {
    let f = Frame::Frame(MirrorFrame {
        n: 1,
        messages: vec![Message {
            dir: Dir::Received,
            bytes: vec![1, 2, 3],
        }],
        events: vec![],
        facts: Value::map(),
        more: false,
        snapshot: false,
    });
    let raw = f.to_raw();
    assert_eq!(raw.blobs, vec![vec![1, 2, 3]]);
    assert_eq!(
        raw.json.get("messages").to_json(),
        r#"[{"data":{"$blob":0},"dir":"received"}]"#
    );
}

#[test]
fn bytes_in_a_call_or_an_event_travel_as_attachments_and_come_back_as_bytes() {
    let call = Frame::Call {
        id: 1,
        entry: Some(1),
        op: "ui.immediate.texture".into(),
        args: Value::map()
            .with("id", 3)
            .with("pixels", Value::Bytes(vec![1, 2, 3, 4])),
    };
    let raw = call.to_raw();
    assert_eq!(raw.blobs, vec![vec![1, 2, 3, 4]]);
    assert_eq!(
        raw.json.get("args").get("pixels").to_json(),
        r#"{"$blob":0}"#
    );
    assert_eq!(round_trip(&call), call);
    let deliver = Frame::Deliver {
        entry: 2,
        event: "messages.raw.received".into(),
        data: Value::Bytes(vec![0xB0, 0xF7]),
    };
    assert_eq!(round_trip(&deliver), deliver);
}

#[test]
fn frames_split_anywhere_are_read_whole_and_in_order() {
    let a = encode(&Frame::Init { entry: 1 }).expect("encodes");
    let b = encode(&Frame::Frame(MirrorFrame {
        n: 2,
        messages: vec![Message {
            dir: Dir::Sent,
            bytes: vec![9; 300],
        }],
        events: vec![],
        facts: Value::map(),
        more: false,
        snapshot: false,
    }))
    .expect("encodes");
    let all = [a, b].concat();
    for cut in 0..all.len() {
        let mut d = Decoder::new();
        let mut got = Vec::new();
        for piece in [&all[..cut], &all[cut..]] {
            d.push(piece);
            while let Some(raw) = d.next_frame().expect("frames") {
                got.push(Frame::from_raw(raw).expect("a message").kind().to_owned());
            }
        }
        assert_eq!(got, ["init", "frame"], "cut at {cut}");
    }
}

#[test]
fn a_frame_past_a_bound_or_naming_a_missing_attachment_is_refused() {
    let json = Value::map().with("t", "x-a.b");
    assert_eq!(
        wire::encode(&json, &[vec![0; MAX_ATTACHMENT + 1]]),
        Err(WireError::AttachmentTooLong(MAX_ATTACHMENT + 1))
    );
    let two = vec![vec![0; MAX_ATTACHMENT]; 2];
    assert!(matches!(
        wire::encode(&json, &two),
        Err(WireError::FrameTooLong(n)) if n > MAX_FRAME
    ));
    let dangling = Value::map().with("t", "x-a.b").with("d", wire::blob_ref(1));
    assert_eq!(
        wire::encode(&dangling, &[vec![]]),
        Err(WireError::NoSuchBlob(1))
    );
    // A `$` key is only ever a lone `$blob` with a whole number: anything else is malformed.
    for bad in [
        Value::map().with("$blob", 0.5),
        Value::map().with("$blob", "0"),
        Value::map().with("$blob", 0).with("x", 1),
        Value::map().with("$shm", 0),
    ] {
        let frame = Value::map().with("t", "x-a.b").with("d", bad);
        assert!(
            matches!(
                wire::encode(&frame, &[vec![]]),
                Err(WireError::BadMarker(_))
            ),
            "{}",
            frame.to_json()
        );
        let text = frame.to_json();
        let mut d = Decoder::new();
        d.push(&u32::try_from(text.len()).expect("small").to_le_bytes());
        d.push(&1u32.to_le_bytes());
        d.push(text.as_bytes());
        d.push(&0u32.to_le_bytes());
        assert!(matches!(d.next_frame(), Err(WireError::BadMarker(_))));
    }
    // Nesting past 128 is refused.
    let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
    let text = format!("{{\"t\":\"x-a.b\",\"d\":{deep}}}");
    let mut d = Decoder::new();
    d.push(&u32::try_from(text.len()).expect("small").to_le_bytes());
    d.push(&0u32.to_le_bytes());
    d.push(text.as_bytes());
    assert!(matches!(d.next_frame(), Err(WireError::NotJson(_))));
    // Read: a header announcing more than the bound is refused before its bytes arrive.
    let mut d = Decoder::new();
    d.push(&u32::MAX.to_le_bytes());
    d.push(&0u32.to_le_bytes());
    assert!(matches!(d.next_frame(), Err(WireError::JsonTooLong(_))));
    let mut d = Decoder::new();
    d.push(&2u32.to_le_bytes());
    d.push(&0u32.to_le_bytes());
    d.push(b"[]");
    assert!(matches!(d.next_frame(), Err(WireError::NotJson(_))));
}

#[test]
fn a_ui_frames_buffers_fit_the_bounds() {
    // 262,144 vertices of 20 bytes and 1,000,000 indices of 4, beside a small JSON.
    let json = Value::map()
        .with("t", "call")
        .with("v", wire::blob_ref(0))
        .with("i", wire::blob_ref(1));
    let blobs = vec![vec![0; 262_144 * 20], vec![0; 4_000_000]];
    assert!(wire::encode(&json, &blobs).is_ok());
}

#[test]
fn the_protocol_chosen_is_one_both_speak() {
    let hello = |p: Vec<u32>| Hello {
        protocol: p,
        ..Hello::default()
    };
    assert_eq!(choose_protocol(&hello(vec![1, 2])), Ok(1));
    assert!(choose_protocol(&hello(vec![2])).is_err());
    assert!(choose_protocol(&hello(vec![])).is_err());
}

#[test]
fn a_feed_the_host_lacks_is_left_out_and_an_unknown_one_refused() {
    let asked = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        grant_feeds(
            &asked(&["messages.raw", "snapshot", "x-dereth.y"]),
            &["messages.raw"]
        ),
        Ok(vec!["messages.raw".to_owned()])
    );
    assert!(grant_feeds(&asked(&["everything"]), &[]).is_err());
}

#[test]
fn arguments_by_name_are_the_hosts_in_order_and_back() {
    let print = OPS
        .iter()
        .find(|o| o.name == "chat.print")
        .expect("chat.print");
    let args = Value::map().with("style", "system").with("text", "hi");
    assert_eq!(
        positional(print, &args),
        Ok(vec![Value::from("hi"), Value::from("system")])
    );
    assert_eq!(
        positional(print, &Value::map().with("text", "hi")),
        Ok(vec![Value::from("hi")])
    );
    assert!(positional(print, &Value::map().with("colour", "red")).is_err());
    assert_eq!(
        named(print, &[Value::from("hi")]).to_json(),
        r#"{"text":"hi"}"#
    );
    // A whole number written with a point is a whole number where one is asked for.
    let int = OPS
        .iter()
        .find(|o| o.name == "object.int")
        .expect("object.int");
    assert_eq!(
        positional(int, &Value::map().with("object", 5.0).with("key", 2)),
        Ok(vec![Value::Int(5), Value::Int(2)])
    );
}

#[test]
fn an_entrys_calls_are_answered_until_its_done_and_an_abandoned_ones_are_late() {
    let mut e = InFrame::new();
    assert_eq!(e.init(), Frame::Init { entry: 1 });
    let call = |id, entry| Frame::Call {
        id,
        entry: Some(entry),
        op: "chat.print".into(),
        args: Value::map(),
    };
    assert!(matches!(e.on(call(1, 1)), Step::Call { id: 1, .. }));
    assert_eq!(
        e.on(Frame::Done {
            entry: 1,
            answer: Ok(Value::Nil)
        }),
        Step::Finished(Ok(Value::Nil))
    );
    // A call after its entry finished, or before one began, breaks the protocol.
    assert!(matches!(e.on(call(2, 1)), Step::Fault(_)));
    assert!(matches!(e.on(call(2, 5)), Step::Fault(_)));
    let _ = e.deliver("chat.line", Value::map());
    assert_eq!(e.over(), Some(Frame::Over { entry: 2 }));
    let _ = e.deliver("chat.line", Value::map());
    // Entry 2's stragglers: its calls are late, its done passed over; entry 3 runs on.
    assert_eq!(e.on(call(3, 2)), Step::Late { id: 3 });
    assert_eq!(
        e.on(Frame::Done {
            entry: 2,
            answer: Ok(Value::Nil)
        }),
        Step::Ignore
    );
    assert!(matches!(e.on(call(4, 3)), Step::Call { id: 4, .. }));
    assert!(matches!(
        e.on(Frame::Call {
            id: 5,
            entry: None,
            op: "x".into(),
            args: Value::map()
        }),
        Step::Fault(_)
    ));
    assert!(matches!(e.on(Frame::FrameDone { n: 1 }), Step::Fault(_)));
}

#[test]
fn a_token_compares_whole_and_writes_as_hex() {
    assert_eq!(hex(&[0x00, 0xAB, 0x7F]), "00ab7f");
    assert!(same("00ab", "00ab"));
    assert!(!same("00ab", "00ac"));
    assert!(!same("00ab", "00ab00"));
}

#[test]
fn an_unknown_message_is_refused_and_an_extensions_kept() {
    let raw = |t: &str| Raw {
        json: Value::map().with("t", t),
        blobs: vec![],
    };
    assert!(Frame::from_raw(raw("teleport")).is_err());
    assert!(matches!(
        Frame::from_raw(raw("x-other.thing")),
        Ok(Frame::Extension { .. })
    ));
}

#[test]
fn the_frames_schema_names_every_operation_and_its_arguments() {
    let text = crate::schema::frames(Game::Dereth);
    let doc = Value::from_json(&text).expect("JSON");
    let shapes = doc
        .get("$defs")
        .get("call")
        .get("oneOf")
        .as_list()
        .expect("the calls")
        .len();
    assert_eq!(shapes, Game::Dereth.ops().count() + 1);
    assert!(text.contains("\"const\": \"chat.print\""));
    let auberean = crate::schema::frames(Game::Auberean);
    assert!(auberean.len() < text.len());
}

#[test]
fn the_frames_schema_gives_a_declared_result_its_shape_and_the_rest_any_value() {
    let doc = Value::from_json(&crate::schema::frames(Game::Dereth)).expect("JSON");
    let defs = doc.get("$defs");
    let call = |op: &str| {
        defs.get("call")
            .get("oneOf")
            .as_list()
            .expect("the calls")
            .iter()
            .find(|c| c.get("properties").get("op").get("const").as_str() == Some(op))
            .cloned()
            .expect("the call")
    };
    assert_eq!(
        call("vendor.info").get("x-result"),
        &Value::map().with("$ref", "#/$defs/result.vendor.info")
    );
    assert_eq!(
        call("player.get").get("x-result"),
        &Value::map().with("description", "any JSON value")
    );
    let shop = defs
        .get("result.vendor.info")
        .get("anyOf")
        .as_list()
        .expect("a map or null");
    assert_eq!(
        shop[0].get("properties").get("stock").get("items"),
        &Value::map().with("$ref", "#/$defs/shape.vendor_row")
    );
    assert_eq!(shop[1], Value::map().with("type", "null"));
    assert!(
        shop[0].get("additionalProperties").is_nil(),
        "a result's map is open"
    );
    let row = defs.get("shape.vendor_row");
    assert_eq!(
        row.get("properties").get("price").get("type").as_str(),
        Some("integer")
    );
    let auberean = Value::from_json(&crate::schema::frames(Game::Auberean)).expect("JSON");
    assert!(auberean.get("$defs").get("result.host.info").is_nil());
}

#[test]
fn the_frames_schema_gives_each_event_its_data_and_refers_to_them_from_frame_and_deliver() {
    let doc = Value::from_json(&crate::schema::frames(Game::Dereth)).expect("JSON");
    let defs = doc.get("$defs");
    let entries = defs
        .get("event")
        .get("oneOf")
        .as_list()
        .expect("the events");
    let declared = Game::Dereth.events().count()
        + dereth_plugin_api::schema::events::INTERNAL.len()
        + dereth_plugin_api::schema::events::STREAM.len();
    // And one for an extension namespace's events.
    assert_eq!(entries.len(), declared + 1);
    let line = defs.get("event.chat.line");
    assert_eq!(
        line.get("properties")
            .get("kind")
            .get("anyOf")
            .as_list()
            .map(<[Value]>::len),
        Some(2)
    );
    assert!(
        line.get("additionalProperties").is_nil(),
        "an event's data is open"
    );
    let required: Vec<&str> = line
        .get("required")
        .as_list()
        .expect("required")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(required.contains(&"line") && !required.contains(&"action"));
    let event = Value::map().with("$ref", "#/$defs/event");
    assert_eq!(
        defs.get("frame")
            .get("properties")
            .get("events")
            .get("items"),
        &event
    );
    assert_eq!(
        defs.get("deliver").get("allOf").as_list(),
        Some(&[event][..])
    );
    // Auberean's events are its own, with no message stream.
    let auberean = Value::from_json(&crate::schema::frames(Game::Auberean)).expect("JSON");
    let aub = auberean.get("$defs");
    let declared =
        Game::Auberean.events().count() + dereth_plugin_api::schema::events::INTERNAL.len();
    assert_eq!(
        aub.get("event").get("oneOf").as_list().map(<[Value]>::len),
        Some(declared + 1)
    );
    let line = aub.get("event.chat.line").get("properties");
    assert_eq!(
        line.get("about").get("anyOf").as_list().map(<[Value]>::len),
        Some(2)
    );
    assert!(line.get("line").is_nil());
    assert!(aub
        .get("event.notice.store")
        .get("oneOf")
        .as_list()
        .is_some());
    assert!(aub.get("event.messages.<name>").is_nil());
}
