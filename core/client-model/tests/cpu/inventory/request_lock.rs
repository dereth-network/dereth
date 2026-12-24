//! Contracts for request lock.
//! Fixture: shared recorded messages and synthetic state.
//! Behaviour: none (codec, fixture conformance or host-state contracts)

use crate::common::model_replay::*;

#[test]
fn the_request_lock_clears_on_a_matching_reply_and_wedges_without_one() {
    let mut w = World::new();
    let mut req = RecordingRequests::default();
    let mut out = RecordingSink::default();
    let mut item = dereth_client_model::Weenie::new(ObjectId(0x8000_0001));
    item.pwd.name = "Sword".into();
    w.tables.weenies.insert(ObjectId(0x8000_0001), item);

    w.attempt_wield(
        &mut req,
        &mut out,
        ObjectId(0x8000_0001),
        0x0010_0000,
        SplitState::default(),
        ServerTime(1.0),
        true,
    )
    .unwrap();
    assert_eq!(w.request_lock.pending, InventoryRequest::Wield);

    w.server_says_move_item(
        ObjectId(0x8000_0002),
        ObjectId(0),
        0,
        ObjectId(0),
        0,
        false,
        &mut out,
    );
    assert_eq!(w.request_lock.pending, InventoryRequest::Wield);
    for t in 1..1000 {
        w.use_time(ServerTime(f64::from(t) * 60.0), &mut out, &mut NullRequests);
    }
    assert_eq!(
        w.request_lock.pending,
        InventoryRequest::Wield,
        "sixteen hours later the lock is still held: the retail client wedges"
    );

    w.server_says_move_item(
        ObjectId(0x8000_0001),
        ObjectId(0),
        0,
        ObjectId(0),
        0,
        false,
        &mut out,
    );
    assert!(w.request_lock.is_idle());
}

/// An item the client no longer has is asked for nothing: every request for it is refused, none
/// goes out, and the lock stays open for the next one.
///
/// Behaviour: inventory.lock.an-inventory-request-wedges-until-answered
#[test]
fn an_item_that_is_gone_is_asked_for_nothing_and_takes_no_lock() {
    const GONE: ObjectId = ObjectId(0x8000_0003);
    const OTHER: ObjectId = ObjectId(0x8000_0004);
    let mut w = World::new();
    let mut req = RecordingRequests::default();
    let mut out = RecordingSink::default();
    let t = ServerTime(1.0);
    let part = SplitState {
        split_size: 1,
        max_split_size: 2,
    };
    for quiet in [true, false] {
        assert!(w
            .attempt_wield(&mut req, &mut out, GONE, 1, part, t, quiet)
            .is_err());
        assert!(w
            .attempt_give(&mut req, &mut out, GONE, OTHER, 1, t, quiet)
            .is_err());
        assert!(w
            .attempt_put_in_container(&mut req, &mut out, GONE, OTHER, 0, t, quiet)
            .is_err());
        assert!(w
            .attempt_put_in_3d(&mut req, &mut out, GONE, t, quiet)
            .is_err());
        assert!(w
            .attempt_merge(&mut req, &mut out, GONE, OTHER, 1, t, quiet)
            .is_err());
        assert!(w
            .attempt_split_to_container(&mut req, &mut out, GONE, OTHER, 0, 1, t, quiet)
            .is_err());
        assert!(w
            .attempt_split_to_3d(&mut req, &mut out, GONE, 1, t, quiet)
            .is_err());
        assert!(w.request_lock.is_idle());
    }
    assert!(req.0.is_empty(), "{:?}", req.0);
}
