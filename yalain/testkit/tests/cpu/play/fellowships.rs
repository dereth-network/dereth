//! Fellowships: made, recruited into (walked to, asked, accepted, run out), left, disbanded; the
//! fellows' updates; shared experience.

use auberean_primitives::Vec3;
use auberean_protocol::{queue, ServerMessage};
use auberean_script::args::Arg;
use auberean_script::native_object::{native_type, NativeObject};
use yalain_testkit::play::{report, server_call};
use yalain_testkit::Harness;
use yalain_world::calls::{self, Node, Value};
use yalain_world::fellowship::{function, text};
use yalain_world::profile;

fn string_arg(s: &str) -> Arg {
    let mut b = yalain_world::graph::Builder::new();
    #[allow(clippy::cast_possible_truncation)]
    b.native(
        native_type::WP_STRING as u16,
        NativeObject::Text(s.encode_utf16().collect()),
    );
    Arg::Object(b.graph())
}

/// Put one player where another stands (`dx` meters east of it).
fn beside(h: &mut Harness, who: u64, of: u64, dx: f32) {
    let at = h
        .server
        .players
        .values()
        .find(|p| p.character == of)
        .expect("in the world")
        .position;
    let p = h
        .server
        .players
        .values_mut()
        .find(|p| p.character == who)
        .expect("in the world");
    p.position = at;
    p.position.origin[0] += dx;
}

fn create(h: &mut Harness, b: usize, name: &str) {
    h.ask(
        b,
        function::CREATE,
        &[Arg::Int(1), Arg::Int(0), string_arg(name)],
        10,
    );
}

fn three() -> (Harness, [(usize, u64); 3]) {
    let mut h = Harness::new();
    let a = h.player_in_world("one", "Leader");
    let b = h.player_in_world("two", "Second");
    let c = h.player_in_world("three", "Third");
    beside(&mut h, b.1, a.1, 0.5);
    beside(&mut h, c.1, a.1, -0.5);
    (h, [a, b, c])
}

/// Recruit a player beside the leader and have it accept.
fn join(h: &mut Harness, (la, lid): (usize, u64), (ra, rid): (usize, u64)) {
    h.ask(la, function::RECRUIT, &[Arg::LongInt(rid)], 10);
    h.ask(ra, function::ACCEPT, &[Arg::LongInt(lid)], 10);
}

/// Making a fellowship enters its channel, sends the fellowship (the maker its leader and only
/// fellow) and says it was made; a name with a digit is refused.
/// Behaviour: server.fellowship.made
#[test]
fn a_fellowship_made_is_sent_to_its_maker_and_a_bad_name_is_refused() {
    let (mut h, [(a, aid), _, _]) = three();
    let from = h.bots[a].inbox.len();
    create(&mut h, a, "fellow1");
    assert_eq!(h.texts(a, from), vec![(1, text::BAD_NAME.0)]);
    assert!(!h.functions(a, from).contains(&function::UPDATE_FELLOWSHIP));
    let from = h.bots[a].inbox.len();
    create(&mut h, a, "The Band");
    let t = h.texts(a, from);
    assert!(t.contains(&(8, text::CHANNEL_ENTERED.0)) && t.contains(&(8, text::CREATED.0)));
    let i = h.server.fellowships.of(aid).expect("made");
    let f = &h.server.fellowships.list[i];
    assert_eq!((f.leader, f.fellows.len(), f.flags), (aid, 1, 0x1 | 0x2));
    assert!(h.functions(a, from).contains(&function::UPDATE_FELLOWSHIP));
}

/// A fellowship's name with a word among the server's banned words, matched whole, is refused as
/// holding inappropriate text, and nothing is made; a longer word holding it is not, and a name
/// with characters a name may not hold is refused as before, first.
/// Behaviour: server.fellowship.banned-word-names
#[test]
fn a_fellowship_name_with_a_banned_word_is_refused_and_a_longer_word_is_not() {
    let (mut h, [(a, aid), _, _]) = three();
    h.server.names = yalain_world::names::NameRules::from_text("kara\n");
    for (name, refusal) in [
        ("kara", Some(text::INAPPROPRIATE_NAME.0)),
        ("The Kara Band", Some(text::INAPPROPRIATE_NAME.0)),
        ("kara1", Some(text::BAD_NAME.0)),
    ] {
        let from = h.bots[a].inbox.len();
        create(&mut h, a, name);
        assert_eq!(
            h.texts(a, from),
            vec![(1, refusal.expect("refused"))],
            "{name}"
        );
        assert!(
            !h.functions(a, from).contains(&function::UPDATE_FELLOWSHIP),
            "{name}: nothing made"
        );
    }
    let from = h.bots[a].inbox.len();
    create(&mut h, a, "karabunga");
    assert!(h.functions(a, from).contains(&function::UPDATE_FELLOWSHIP));
    assert!(h.server.fellowships.of(aid).is_some(), "made");
}

/// Recruiting a player beside the leader tells the leader it waits and asks the recruit; taking
/// the place tells the recruit it joined (the whole fellowship sent, the channel entered) and
/// every fellow already in it of the new fellow; a second fellowship's member is refused as in one
/// already.
/// Behaviour: server.fellowship.recruited
#[test]
fn a_recruit_asked_and_accepting_joins_and_every_fellow_is_told() {
    let (mut h, [(a, aid), (b, bid), (c, cid)]) = three();
    create(&mut h, a, "Band");
    let (fa, fb) = (h.bots[a].inbox.len(), h.bots[b].inbox.len());
    h.ask(a, function::RECRUIT, &[Arg::LongInt(bid)], 10);
    assert!(h.texts(a, fa).contains(&(8, text::WAITING.0)));
    let asked = h.calls(b, fb);
    let (_, v) = asked
        .iter()
        .find(|(f, _)| *f == function::REQUEST_RECRUITMENT)
        .expect("the recruit is asked");
    assert!(v.contains(&Value::Long(aid)));
    let (fa, fb) = (h.bots[a].inbox.len(), h.bots[b].inbox.len());
    h.ask(b, function::ACCEPT, &[Arg::LongInt(aid)], 10);
    let t = h.texts(b, fb);
    assert!(t.contains(&(8, text::YOU_JOIN.0)) && t.contains(&(8, text::JOINED.0)));
    assert!(h.functions(b, fb).contains(&function::UPDATE_FELLOWSHIP));
    assert!(h.functions(a, fa).contains(&function::UPDATE_FELLOW));
    assert!(h.texts(a, fa).contains(&(8, text::HAS_JOINED.0)));
    // The third joins too; then a second fellowship's leader cannot recruit any of them.
    join(&mut h, (a, aid), (c, cid));
    assert_eq!(
        h.server.fellowships.list[h.server.fellowships.of(aid).expect("in one")]
            .fellows
            .len(),
        3
    );
    let d = h.player_in_world("four", "Fourth");
    beside(&mut h, d.1, aid, 1.0);
    create(&mut h, d.0, "Other");
    let from = h.bots[d.0].inbox.len();
    h.ask(d.0, function::RECRUIT, &[Arg::LongInt(bid)], 10);
    assert_eq!(h.texts(d.0, from), vec![(1, text::ALREADY_IN.0)]);
}

/// A recruit out of reach is walked to: the leader gets a movement order and the recruit is asked
/// only once the leader reports itself there.
/// Behaviour: server.fellowship.recruited
#[test]
fn a_leader_is_walked_to_a_recruit_out_of_reach_before_it_is_asked() {
    let (mut h, [(a, aid), (b, bid), _]) = three();
    create(&mut h, a, "Band");
    beside(&mut h, bid, aid, 12.0);
    let (fa, fb) = (h.bots[a].inbox.len(), h.bots[b].inbox.len());
    h.ask(a, function::RECRUIT, &[Arg::LongInt(bid)], 10);
    assert!(h
        .world_messages(a, fa)
        .iter()
        .any(|m| matches!(m, ServerMessage::MoveTo(_))));
    assert!(!h.functions(b, fb).contains(&function::REQUEST_RECRUITMENT));
    let at = h
        .server
        .players
        .values()
        .find(|p| p.character == bid)
        .expect("in the world")
        .position;
    let stamp = h
        .server
        .players
        .values()
        .find(|p| p.character == aid)
        .expect("in the world")
        .teleport_stamp;
    h.bots[a].send(
        true,
        queue::WEENIE,
        &report(
            at.cell,
            Vec3::new(at.origin[0] - 1.8, at.origin[1], at.origin[2]),
            0,
            yalain_world::world::IDLE_MOTION,
            stamp,
        ),
    );
    h.run(10);
    assert!(h.functions(b, fb).contains(&function::REQUEST_RECRUITMENT));
}

/// A leader walking to its recruit who moves by its own hand once the walk is taken up (its report
/// carries the walk's stamp) cancels the recruitment: told "Your movement has cancelled the
/// recruitment.", the walk stopped, the recruit never asked, even once the leader stands beside it.
/// A report under the walk changes nothing.
/// Behaviour: server.fellowship.recruit-walk-moved-off
#[test]
fn a_leader_moving_by_hand_on_the_walk_cancels_the_recruitment() {
    let (mut h, [(a, aid), (b, bid), _]) = three();
    create(&mut h, a, "Band");
    beside(&mut h, bid, aid, 12.0);
    let leader = |h: &Harness| {
        *h.server
            .players
            .iter()
            .find(|(_, p)| p.character == aid)
            .expect("in the world")
            .0
    };
    let fb = h.bots[b].inbox.len();
    h.ask(a, function::RECRUIT, &[Arg::LongInt(bid)], 10);
    let p = &h.server.players[&leader(&h)];
    let (here, stamp, walk) = (p.position, p.teleport_stamp, p.move_to_stamp);
    let report_by = |by_hand: bool, dx: f32| {
        auberean_protocol::ClientMessage::Position(auberean_protocol::physics::ClientPosition {
            time: 0.0,
            cell: here.cell,
            origin: Vec3::new(here.origin[0] + dx, here.origin[1], here.origin[2]),
            heading_motion: yalain_world::world::IDLE_MOTION,
            flags: if by_hand {
                yalain_world::places::MOVED_BY_HAND
            } else {
                0
            },
            instance_stamp: 1,
            teleport_stamp: stamp,
            force_position_stamp: 0,
            move_to_stamp: walk,
            jump_velocity: Vec3::ZERO,
        })
    };
    let fa = h.bots[a].inbox.len();
    h.bots[a].send(true, queue::WEENIE, &report_by(false, 1.0));
    h.run(10);
    assert!(h.texts(a, fa).is_empty(), "under the walk: nothing");
    h.bots[a].send(true, queue::WEENIE, &report_by(true, 2.0));
    h.run(10);
    assert_eq!(h.texts(a, fa), vec![(1, text::MOVEMENT_CANCELLED.0)]);
    assert!(h
        .world_messages(a, fa)
        .iter()
        .any(|m| matches!(m, ServerMessage::MoveTo(o) if o.action.params.flags == 0x40)));
    let at = h
        .server
        .players
        .values()
        .find(|p| p.character == bid)
        .expect("in the world")
        .position;
    h.bots[a].send(
        true,
        queue::WEENIE,
        &report(
            at.cell,
            Vec3::new(at.origin[0] - 1.8, at.origin[1], at.origin[2]),
            0,
            yalain_world::world::IDLE_MOTION,
            stamp,
        ),
    );
    h.run(10);
    assert!(
        !h.functions(b, fb).contains(&function::REQUEST_RECRUITMENT),
        "the recruit is never asked"
    );
}

/// An asking unanswered for twenty seconds runs out: the recruit is told; a place taken after it
/// is not given.
/// Behaviour: server.fellowship.asking-runs-out
#[test]
fn an_unanswered_asking_runs_out_after_twenty_seconds() {
    let (mut h, [(a, aid), (b, bid), _]) = three();
    create(&mut h, a, "Band");
    h.ask(a, function::RECRUIT, &[Arg::LongInt(bid)], 10);
    let fb = h.bots[b].inbox.len();
    let t = h.now.0;
    h.run_to(yalain_net::LocalTime(t + 19.0));
    h.run(5);
    assert!(!h.functions(b, fb).contains(&function::EXPIRE_RECRUITMENT));
    h.run_to(yalain_net::LocalTime(t + 21.0));
    h.run(5);
    assert!(h.functions(b, fb).contains(&function::EXPIRE_RECRUITMENT));
    h.ask(b, function::ACCEPT, &[Arg::LongInt(aid)], 10);
    assert_eq!(
        h.server.fellowships.list[0].fellows.len(),
        1,
        "the place ran out"
    );
}

/// The calls a client was sent since `from`, in the order sent: each a text's string id or the
/// call's function.
fn sent_calls(h: &Harness, b: usize, from: usize) -> Vec<u32> {
    h.sent_messages(b, from)
        .iter()
        .filter_map(|m| match m {
            ServerMessage::PlayerCall(c) => {
                let v = c
                    .args
                    .as_ref()
                    .and_then(|a| calls::values(&a.0).ok())
                    .unwrap_or_default();
                let text = v.iter().find_map(|x| match x.root() {
                    Some(Node::TextInfo(t)) => Some(t.string_id),
                    _ => None,
                });
                Some(text.unwrap_or(c.function.0))
            }
            _ => None,
        })
        .collect()
}

/// An asking that runs out tells the recruit that it declines to join, naming itself, then that the
/// asking ran out, in that order.
/// Behaviour: server.fellowship.asking-runs-out-declined
#[test]
fn an_asking_that_runs_out_tells_the_recruit_it_declines_then_that_it_ran_out() {
    let (mut h, [(a, _), (b, bid), _]) = three();
    create(&mut h, a, "Band");
    h.ask(a, function::RECRUIT, &[Arg::LongInt(bid)], 10);
    let fb = h.bots[b].inbox.len();
    let t = h.now.0;
    h.run_to(yalain_net::LocalTime(t + 21.0));
    h.run(5);
    assert_eq!(h.texts(b, fb), vec![(8, text::DECLINES.0)]);
    let told: Vec<u32> = sent_calls(&h, b, fb)
        .into_iter()
        .filter(|f| *f == text::DECLINES.0 || *f == function::EXPIRE_RECRUITMENT)
        .collect();
    assert_eq!(told, vec![text::DECLINES.0, function::EXPIRE_RECRUITMENT]);
    use auberean_script::native_object::VariableValue;
    let name = h
        .calls(b, fb)
        .iter()
        .filter(|(f, _)| *f == yalain_world::session::function::SHOW_TEXT)
        .find_map(|(_, v)| {
            v.iter().find_map(|x| match x.root() {
                Some(Node::TextInfo(t)) if t.string_id == text::DECLINES.0 => {
                    t.variables.iter().find_map(|var| match &var.value {
                        VariableValue::Nested(n) => n.literal.clone(),
                        _ => None,
                    })
                }
                _ => None,
            })
        })
        .map(|units| String::from_utf16_lossy(&units))
        .expect("the text names someone");
    let me = h
        .server
        .players
        .values()
        .find(|p| p.character == bid)
        .map(|p| p.name.clone())
        .expect("in the world");
    assert!(name.starts_with(&me), "names the recruit: {name}");
}

/// A fellow leaving is cleared of the fellowship and told; the others are told it left; a leader
/// leaving leaves the oldest fellow leading; disbanding clears every fellow and tells each.
/// Behaviour: server.fellowship.left-and-disbanded
#[test]
fn leaving_and_disbanding_clear_the_fellows_and_tell_them() {
    let (mut h, [(a, aid), (b, bid), (c, cid)]) = three();
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    join(&mut h, (a, aid), (c, cid));
    let (fa, fb, fc) = (
        h.bots[a].inbox.len(),
        h.bots[b].inbox.len(),
        h.bots[c].inbox.len(),
    );
    h.ask(a, function::LEAVE, &[], 10);
    assert!(h.functions(a, fa).contains(&function::CLEAR_FELLOWSHIP));
    assert!(h.texts(a, fa).contains(&(8, text::YOU_LEAVE.0)));
    for (x, from) in [(b, fb), (c, fc)] {
        assert!(h.functions(x, from).contains(&function::CLEAR_FELLOW));
        assert!(h.texts(x, from).contains(&(8, text::HAS_LEFT.0)));
    }
    let i = h.server.fellowships.of(bid).expect("still one");
    assert_eq!(h.server.fellowships.list[i].leader, bid, "the oldest leads");
    let (fb, fc) = (h.bots[b].inbox.len(), h.bots[c].inbox.len());
    h.ask(b, function::DISBAND, &[], 10);
    for (x, from) in [(b, fb), (c, fc)] {
        assert!(h.functions(x, from).contains(&function::CLEAR_FELLOWSHIP));
        assert!(h.texts(x, from).contains(&(8, text::DISBANDED.0)));
    }
    assert!(h.server.fellowships.list.is_empty());
}

/// A fellow the leader dismisses is cleared of the fellowship and told it was dismissed; the leader
/// is told it dismissed it, every other fellow that it was dismissed, and no one that it left. The
/// leader dismissing itself, or one not of its fellowship, is refused with the reason.
/// Behaviour: server.fellowship.dismissed
#[test]
fn a_fellow_dismissed_is_told_so_and_so_are_the_leader_and_the_others() {
    use yalain_world::social::REFUSED;
    let (mut h, [(a, aid), (b, bid), (c, cid)]) = three();
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    join(&mut h, (a, aid), (c, cid));
    let (fa, fb, fc) = (
        h.bots[a].inbox.len(),
        h.bots[b].inbox.len(),
        h.bots[c].inbox.len(),
    );
    h.ask(a, function::DISMISS, &[Arg::LongInt(bid)], 10);
    assert!(h.functions(b, fb).contains(&function::CLEAR_FELLOWSHIP));
    assert!(h.texts(b, fb).contains(&(8, text::YOU_DISMISSED.0)));
    assert!(h.texts(a, fa).contains(&(8, text::YOU_DISMISS.0)));
    assert!(h.texts(c, fc).contains(&(8, text::HAS_BEEN_DISMISSED.0)));
    for (x, from) in [(a, fa), (b, fb), (c, fc)] {
        let t = h.texts(x, from);
        assert!(
            !t.contains(&(8, text::HAS_LEFT.0)) && !t.contains(&(8, text::YOU_LEAVE.0)),
            "{t:x?}"
        );
    }
    assert!(h.server.fellowships.of(bid).is_none());
    let fa = h.bots[a].inbox.len();
    h.ask(a, function::DISMISS, &[Arg::LongInt(aid)], 10);
    h.ask(a, function::DISMISS, &[Arg::LongInt(bid)], 10);
    assert_eq!(
        h.texts(a, fa),
        vec![
            (REFUSED, text::NOT_YOURSELF.0),
            (REFUSED, text::ONLY_MEMBERS.0)
        ]
    );
    assert!(h.server.fellowships.of(cid).is_some(), "the rest stay");
}

/// A leader whose fellowship holds nine is refused another ("Your Fellowship is full."); one asking
/// a player another leader is asking is refused ("Someone else is already trying to recruit %s.").
/// Behaviour: server.fellowship.recruit-refused
#[test]
fn a_full_fellowship_or_a_player_already_asked_refuses_a_recruit() {
    use yalain_world::social::REFUSED;
    let (mut h, [(a, aid), (b, bid), (_, cid)]) = three();
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    let i = h.server.fellowships.of(aid).expect("made");
    // Another leader's asking of the third.
    h.server
        .fellowships
        .asking
        .push(yalain_world::fellowship::Asking {
            leader: bid,
            recruit: cid,
            until: f64::INFINITY,
        });
    let fa = h.bots[a].inbox.len();
    h.ask(a, function::RECRUIT, &[Arg::LongInt(cid)], 10);
    assert_eq!(
        h.texts(a, fa),
        vec![(REFUSED, text::SOMEONE_ELSE_RECRUITING.0)]
    );
    h.server.fellowships.asking.clear();
    // Nine in it.
    let first = h.server.fellowships.list[i].fellows[0].clone();
    for k in 0..7 {
        let mut f = first.clone();
        f.id = 0x2130_0000_0300_0000 + k;
        h.server.fellowships.list[i].fellows.push(f);
    }
    let fa = h.bots[a].inbox.len();
    h.ask(a, function::RECRUIT, &[Arg::LongInt(cid)], 10);
    assert_eq!(h.texts(a, fa), vec![(REFUSED, text::FULL.0)]);
    assert!(h.server.fellowships.asking.is_empty(), "no one asked");
}

/// The packed examination of a player another player asks for.
fn examination(h: &mut Harness, by: usize, of: u64) -> Vec<u8> {
    let mut req = Vec::new();
    for w in [0x4000_0002u32, 0] {
        req.extend(w.to_le_bytes());
    }
    req.extend(of.to_le_bytes());
    req.extend(0x203u32.to_le_bytes());
    let mut b = yalain_world::graph::Builder::new();
    b.native(
        profile::REQUEST_TYPE,
        NativeObject::Packed {
            ty: profile::REQUEST_TYPE.into(),
            bytes: req,
        },
    );
    let from = h.bots[by].inbox.len();
    h.bots[by].send(
        true,
        queue::WEENIE,
        &server_call(
            yalain_world::requests::function::EXAMINE,
            &[Arg::Object(b.graph())],
        ),
    );
    h.run(30);
    h.world_messages(by, from)
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::PlayerCall(c) if c.function.0 == profile::EXAMINATION_PROFILE => {
                let v = calls::values(&c.args?.0).ok()?;
                match v[0].root() {
                    Some(Node::Native { bytes, .. }) => Some(bytes.clone()),
                    _ => None,
                }
            }
            _ => None,
        })
        .expect("an examination")
}

/// Where a run of words starts in packed bytes.
fn find_words(bytes: &[u8], words: &[u32]) -> Option<usize> {
    let want: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    bytes.windows(want.len()).position(|w| w == want)
}

/// Examining a fellow, whoever examines it, ends its profile with "Fellowship: " and the
/// fellowship's name (in the label and as its value), after its allegiance's lines; one in no
/// fellowship, or no longer in one, shows no such line.
/// Behaviour: server.examination.fellowship-line
#[test]
fn examining_a_fellow_ends_with_its_fellowships_name() {
    let (mut h, [(a, aid), (b, bid), (c, cid)]) = three();
    create(&mut h, a, "The Band");
    join(&mut h, (a, aid), (b, bid));
    h.ask(
        b,
        yalain_world::allegiance::function::SWEAR,
        &[Arg::LongInt(aid)],
        10,
    );
    h.ask(
        a,
        yalain_world::allegiance::function::ACCEPT_VASSAL,
        &[Arg::LongInt(bid)],
        10,
    );
    assert!(h.server.allegiances.member(bid), "sworn");
    let label = [0x4000_0004, profile::GENERAL, profile::look::LABEL];
    // "Fellowship: " with the name as its variable, then the name, then a break.
    let head = [label.as_slice(), &[0x70BB_8430, 0x2500_04E2]].concat();
    let mut line = profile::Profile::new(profile::GENERAL);
    line.text(
        profile::GENERAL,
        profile::look::LABEL,
        profile::with_vars(
            0x2500_04E2,
            0x70BB_8430,
            vec![profile::nested(0x38FF_AC5A, profile::literal("The Band"))],
        ),
    );
    line.text(
        profile::GENERAL,
        profile::look::VALUE,
        profile::literal("The Band"),
    );
    line.brk(profile::GENERAL);
    let line = line.packed(&[]);
    let line = &line[4..line.len() - 4];
    let by_stranger = examination(&mut h, c, bid);
    let lines = &by_stranger[..by_stranger.len() - 4];
    assert!(lines.ends_with(line), "the last line, as recorded");
    let at = lines.len() - line.len();
    let rank = [
        label.as_slice(),
        &[
            profile::allegiance_line::RANK,
            profile::allegiance_line::TABLE,
        ],
    ]
    .concat();
    assert!(
        find_words(&by_stranger, &rank).is_some_and(|r| r < at),
        "after the allegiance's lines"
    );
    assert_eq!(
        examination(&mut h, a, bid),
        by_stranger,
        "a fellow sees the same"
    );
    let own = examination(&mut h, a, aid);
    assert!(find_words(&own, &head).is_some(), "the leader's own");
    let unfellowed = examination(&mut h, a, cid);
    assert!(find_words(&unfellowed, &head).is_none(), "in none");
    h.ask(b, function::LEAVE, &[], 10);
    let left = examination(&mut h, c, bid);
    assert!(find_words(&left, &head).is_none(), "no longer in one");
}

/// A fellow's changed health goes to every fellow, itself included, within seven and a half
/// seconds; nothing is sent while nothing changes.
/// Behaviour: server.fellowship.updates
#[test]
fn a_fellows_changed_health_goes_to_every_fellow_and_nothing_unchanged_does() {
    let (mut h, [(a, aid), (b, bid), _]) = three();
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    // The first looks send what the fellows are; then quiet.
    let t = h.now.0;
    h.run_to(yalain_net::LocalTime(t + 16.0));
    let (fa, fb) = (h.bots[a].inbox.len(), h.bots[b].inbox.len());
    let t = h.now.0;
    h.run_to(yalain_net::LocalTime(t + 16.0));
    assert!(!h.functions(a, fa).contains(&function::HEALTH));
    let p = h
        .server
        .players
        .values_mut()
        .find(|p| p.character == bid)
        .expect("in the world");
    // It regains nothing by itself, so what goes out is the 41 set here.
    {
        use yalain_world::regen::rate::{COMBAT_HEALTH, PEACE_HEALTH};
        yalain_world::quals::set_float(&mut p.qualities, PEACE_HEALTH, 0.0);
        yalain_world::quals::set_float(&mut p.qualities, COMBAT_HEALTH, 0.0);
    }
    yalain_world::quals::set_int(&mut p.qualities, 258, 41);
    let (fa, fb2) = (h.bots[a].inbox.len(), h.bots[b].inbox.len());
    let t = h.now.0;
    h.run_to(yalain_net::LocalTime(t + 7.6));
    h.run(5);
    for (x, from) in [(a, fa), (b, fb2)] {
        let c = h.calls(x, from);
        let (_, v) = c
            .iter()
            .find(|(f, _)| *f == function::HEALTH)
            .expect("health sent");
        assert!(
            v.contains(&Value::Long(bid)) && v.contains(&Value::Int(41)),
            "{v:?}"
        );
    }
    let _ = fb;
}

/// A fellow's health update carries what other players took of its health, less than nothing; a
/// change of that alone is sent too.
/// Behaviour: server.fellowship.updates
#[test]
fn a_fellows_health_update_carries_what_other_players_took() {
    let (mut h, [(a, aid), (b, bid), _]) = three();
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    let t = h.now.0;
    h.run_to(yalain_net::LocalTime(t + 16.0));
    let health_told = |h: &mut Harness, pk: i32, health: i32| {
        let p = h
            .server
            .players
            .values_mut()
            .find(|p| p.character == bid)
            .expect("in the world");
        {
            use yalain_world::regen::rate::{COMBAT_HEALTH, PEACE_HEALTH};
            yalain_world::quals::set_float(&mut p.qualities, PEACE_HEALTH, 0.0);
            yalain_world::quals::set_float(&mut p.qualities, COMBAT_HEALTH, 0.0);
        }
        yalain_world::quals::set_int(&mut p.qualities, 258, health);
        p.pk_lost = [pk, 0];
        let from = h.bots[a].inbox.len();
        let t = h.now.0;
        h.run_to(yalain_net::LocalTime(t + 7.6));
        h.run(5);
        h.calls(a, from)
            .into_iter()
            .find(|(f, _)| *f == function::HEALTH)
            .map(|(_, v)| v)
    };
    let v = health_told(&mut h, 30, 60).expect("health sent");
    assert_eq!(
        v[..2],
        [Value::Int((-30i32).cast_unsigned()), Value::Int(60)],
        "{v:?}"
    );
    let v = health_told(&mut h, 0, 60).expect("its part alone changed");
    assert_eq!(v[..2], [Value::Int(0), Value::Int(60)], "{v:?}");
}

/// A fellow's changes seen at one look go out in 2017's order: greatest health, health, greatest
/// vigor, vigor, then its place.
/// Behaviour: server.fellowship.updates-in-order
#[test]
fn a_fellows_changes_go_out_in_order_health_before_vigor_before_place() {
    let (mut h, [(a, aid), (b, bid), _]) = three();
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    let t = h.now.0;
    h.run_to(yalain_net::LocalTime(t + 16.0));
    let p = h
        .server
        .players
        .values_mut()
        .find(|p| p.character == bid)
        .expect("in the world");
    for (q, v) in [(263, 210), (258, 41), (264, 220), (259, 37)] {
        yalain_world::quals::set_int(&mut p.qualities, q, v);
    }
    p.position.cell = p.position.cell.wrapping_add(1);
    let fa = h.bots[a].inbox.len();
    let t = h.now.0;
    h.run_to(yalain_net::LocalTime(t + 7.6));
    h.run(5);
    let order: Vec<u32> = h
        .calls(a, fa)
        .into_iter()
        .filter(|(f, v)| {
            [
                function::MAX_HEALTH,
                function::HEALTH,
                function::MAX_VIGOR,
                function::VIGOR,
                function::CELL,
            ]
            .contains(f)
                && v.contains(&Value::Long(bid))
        })
        .map(|(f, _)| f)
        .collect();
    // The first look's five (regeneration may send health and vigor again after).
    assert_eq!(
        order.get(..5).unwrap_or_default(),
        [
            function::MAX_HEALTH,
            function::HEALTH,
            function::MAX_VIGOR,
            function::VIGOR,
            function::CELL
        ]
    );
}

/// The levels the fellows' records carry in the fellowship calls a client was sent since `from`.
fn record_levels(h: &Harness, b: usize, from: usize, call: u32) -> Vec<u32> {
    h.calls(b, from)
        .into_iter()
        .filter(|(f, _)| *f == call)
        .flat_map(|(_, v)| v)
        .filter_map(|v| match v {
            Value::Graph(g) => Some(g),
            _ => None,
        })
        .flatten()
        .filter_map(|(_, n)| match n {
            Node::Script { package, slots } if package == yalain_world::fellowship::FELLOW.0 => {
                slots.get(2).map(|s| s.1)
            }
            _ => None,
        })
        .collect()
}

/// A new fellow's record carries its level: the maker's own in the fellowship it made, the
/// joiner's in the fellowship it is sent and in the fellow its fellows are sent.
/// Behaviour: server.fellowship.a-new-fellows-record-carries-its-level
#[test]
fn a_new_fellows_record_carries_its_level_as_it_makes_or_joins_a_fellowship() {
    let (mut h, [(a, aid), (b, bid), _]) = three();
    set_level(&mut h, aid, 7);
    set_level(&mut h, bid, 9);
    let fa = h.bots[a].inbox.len();
    create(&mut h, a, "Band");
    assert_eq!(
        record_levels(&h, a, fa, function::UPDATE_FELLOWSHIP),
        vec![7],
        "the maker's own"
    );
    let (fa, fb) = (h.bots[a].inbox.len(), h.bots[b].inbox.len());
    join(&mut h, (a, aid), (b, bid));
    assert_eq!(
        record_levels(&h, a, fa, function::UPDATE_FELLOW),
        vec![9],
        "the joiner, to the leader"
    );
    let mut sent = record_levels(&h, b, fb, function::UPDATE_FELLOWSHIP);
    sent.sort_unstable();
    assert_eq!(sent, vec![7, 9], "the fellowship the joiner is sent");
}

/// No level update follows a join or a making: the records carried the levels. A level gained
/// later is sent.
/// Behaviour: server.fellowship.a-new-fellows-record-carries-its-level
#[test]
fn no_level_update_follows_a_join_and_a_level_gained_later_is_sent() {
    let (mut h, [(a, aid), (b, bid), _]) = three();
    set_level(&mut h, aid, 7);
    set_level(&mut h, bid, 9);
    let (fa, fb) = (h.bots[a].inbox.len(), h.bots[b].inbox.len());
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    let t = h.now.0;
    h.run_to(yalain_net::LocalTime(t + 16.0));
    for (x, from) in [(a, fa), (b, fb)] {
        assert!(
            h.functions(x, from).contains(&function::MAX_HEALTH),
            "the first looks were made"
        );
        assert!(
            !h.functions(x, from).contains(&function::LEVEL),
            "no level update"
        );
    }
    set_level(&mut h, bid, 10);
    let fa = h.bots[a].inbox.len();
    let t = h.now.0;
    h.run_to(yalain_net::LocalTime(t + 7.6));
    h.run(5);
    let (_, v) = h
        .calls(a, fa)
        .into_iter()
        .find(|(f, _)| *f == function::LEVEL)
        .expect("a level gained is sent");
    assert_eq!(v, vec![Value::Int(10), Value::Long(bid)]);
}

/// A fellow's level-up tells every fellow its new level in that moment, after its level's text,
/// and the next look at it tells it no more.
/// Behaviour: server.fellowship.a-level-reached-is-told-at-once
#[test]
fn a_fellows_level_up_tells_every_fellow_its_level_in_the_same_moment() {
    let (mut h, [(a, aid), (b, bid), _]) = three();
    set_level(&mut h, aid, 7);
    set_level(&mut h, bid, 9);
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    let t = h.now.0;
    h.run_to(yalain_net::LocalTime(t + 16.0));
    let (fa, fb) = (h.bots[a].inbox.len(), h.bots[b].inbox.len());
    // No look at a fellow is due for a while: what the fellows are told now, the level-up told.
    let later = h.now.0 + 100.0;
    for f in &mut h.server.fellowships.list[0].fellows {
        f.next_check = later;
    }
    let wb = world(&h, bid);
    yalain_world::progress::level_up(&mut h.server, &mut h.net, wb, 9, 10);
    h.run(3);
    for (x, from) in [(a, fa), (b, fb)] {
        let levels: Vec<Vec<Value>> = h
            .calls(x, from)
            .into_iter()
            .filter(|(f, _)| *f == function::LEVEL)
            .map(|(_, v)| v)
            .collect();
        assert_eq!(
            levels,
            vec![vec![Value::Int(10), Value::Long(bid)]],
            "client {x}"
        );
    }
    let sent = h.sent_messages(b, fb);
    let said = sent.iter().position(|m| {
        matches!(m, ServerMessage::PlayerCall(c) if c.function.0 == yalain_world::session::function::SHOW_TEXT)
    });
    let told = sent
        .iter()
        .position(|m| matches!(m, ServerMessage::PlayerCall(c) if c.function.0 == function::LEVEL));
    assert!(said.is_some() && said < told, "{said:?} {told:?}");
    // The next looks find it told.
    let now = h.now.0;
    for f in &mut h.server.fellowships.list[0].fellows {
        f.next_check = now;
    }
    let fa = h.bots[a].inbox.len();
    h.run_to(yalain_net::LocalTime(now + 8.0));
    assert!(
        !h.functions(a, fa).contains(&function::LEVEL),
        "not again at the next look"
    );
}

/// How long from now until a client is first sent a fellow's greatest health, looked for since
/// `from`: the new fellow's first look.
fn first_look(h: &mut Harness, to: usize, from: usize, who: u64) -> f64 {
    let start = h.now.0;
    loop {
        let updated = h
            .calls(to, from)
            .iter()
            .any(|(f, v)| *f == function::MAX_HEALTH && v.contains(&Value::Long(who)));
        if updated {
            return h.now.0 - start;
        }
        assert!(h.now.0 - start < 10.0, "updated within a gap");
        h.run(1);
    }
}

/// First looks by several draws fall inside a look's gap, some sooner than the least gap, and
/// differ.
fn drawn_over_a_gap(firsts: &[f64]) {
    use yalain_world::fellowship::{CHECK_EVERY, CHECK_SPREAD};
    let gap = CHECK_EVERY + CHECK_SPREAD;
    assert!(
        firsts.iter().all(|t| *t <= gap + yalain_testkit::STEP),
        "{firsts:?}"
    );
    assert!(
        firsts.iter().any(|t| *t < CHECK_EVERY - 0.5),
        "some sooner than the least gap: {firsts:?}"
    );
    let spread = firsts.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - firsts.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(spread > 1.0, "they differ by the draw: {firsts:?}");
}

/// A fellowship's maker is first looked at anywhere in a look's gap, at another time for another
/// draw, as a joiner is.
/// Behaviour: server.fellowship.a-new-fellows-first-look-anywhere-in-the-gap
#[test]
fn a_makers_first_update_comes_anywhere_in_a_looks_gap_by_the_draw() {
    let mut firsts = Vec::new();
    for seed in 1..=8 {
        let (mut h, [(a, aid), _, _]) = three();
        h.server.rng = yalain_world::rng::Rng::new(seed);
        let fa = h.bots[a].inbox.len();
        create(&mut h, a, "Band");
        firsts.push(first_look(&mut h, a, fa, aid));
    }
    drawn_over_a_gap(&firsts);
}

/// A joiner is first looked at anywhere in a look's gap: its first update comes from at once to
/// seven and a half seconds after it joins, at another time for another draw.
/// Behaviour: server.fellowship.a-new-fellows-first-look-anywhere-in-the-gap
#[test]
fn a_joiners_first_update_comes_anywhere_in_a_looks_gap_by_the_draw() {
    let mut firsts = Vec::new();
    for seed in 1..=8 {
        let (mut h, [(a, aid), (b, bid), _]) = three();
        create(&mut h, a, "Band");
        h.server.rng = yalain_world::rng::Rng::new(seed);
        let fa = h.bots[a].inbox.len();
        join(&mut h, (a, aid), (b, bid));
        firsts.push(first_look(&mut h, a, fa, bid));
    }
    drawn_over_a_gap(&firsts);
}

/// A fellow who dies is told of its death as its fellows are ("Your fellow, %s, has died."), as a
/// notice of its own; the others as a notice.
/// Behaviour: server.fellowship.a-dead-fellow-is-told-too
#[test]
fn a_fellow_who_dies_is_told_of_its_death_as_a_notice_of_its_own_and_the_others_as_a_notice() {
    let (mut h, [(a, aid), (b, bid), (c, cid)]) = three();
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    join(&mut h, (a, aid), (c, cid));
    let from = [a, b, c].map(|x| h.bots[x].inbox.len());
    let clock = h.clock();
    let w = world(&h, bid);
    yalain_world::death::player_dies(&mut h.server, &mut h.net, w, None, clock);
    h.run(2);
    let told = |h: &Harness, x: usize, from: usize| -> Vec<u32> {
        h.texts(x, from)
            .into_iter()
            .filter(|(_, t)| *t == text::FELLOW_DIED.0)
            .map(|(k, _)| k)
            .collect()
    };
    assert_eq!(told(&h, b, from[1]), vec![0x1_0008], "the dead fellow");
    assert_eq!(told(&h, a, from[0]), vec![8], "the leader");
    assert_eq!(told(&h, c, from[2]), vec![8], "the other fellow");
}

/// A kill's experience in a fellowship that shares it: each fellow of a level to share gets the
/// creature's experience by its own level times the share for how many share (0.6 for two); a
/// fellow more than five levels from the leader shares nothing; a group creature's takes the
/// factor for the fellowship's size.
/// Behaviour: server.fellowship.shared-experience
#[test]
fn a_kill_is_shared_by_the_fellows_of_a_level_to_share() {
    let (mut h, [(a, aid), (b, bid), (c, cid)]) = three();
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    join(&mut h, (a, aid), (c, cid));
    let p = h
        .server
        .players
        .values_mut()
        .find(|p| p.character == cid)
        .expect("in the world");
    yalain_world::quals::set_int(&mut p.qualities, 302, 9);
    let shares =
        yalain_world::fellowship::shares(&h.server, aid, 100, 1, None, (1, 1)).expect("shares");
    let mut got: Vec<u64> = shares.iter().map(|(_, n)| *n).collect();
    got.sort_unstable();
    assert_eq!(got, vec![60, 60], "two of a level to share, 0.6 each");
    let group =
        yalain_world::fellowship::shares(&h.server, aid, 100, 1, Some(&[aid, bid, cid]), (1, 1))
            .expect("shares");
    assert!(
        group.iter().all(|(_, n)| *n == 90),
        "{group:?}: three fellows, 1.5"
    );
    let _ = (b, c);
}

/// A fellow's share of a kill is paid times the Fast Learner that fellow holds; another's stays.
/// Behaviour: server.fellowship.share-with-fast-learner
#[test]
fn a_fellows_share_of_a_kill_is_paid_times_its_own_fast_learner() {
    use yalain_world::skills::{Perk, SkillDef};
    const FAST_LEARNER: u32 = 1983;
    let (mut h, [(a, aid), (b, bid), _]) = three();
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    h.add_creatures(1);
    h.run(20);
    let beetle = h
        .server
        .things
        .by_id
        .values()
        .find(|t| t.creature.is_some())
        .map(|t| t.id)
        .expect("a beetle");
    let level = h
        .server
        .players
        .values()
        .find(|p| p.character == aid)
        .map(|p| yalain_world::examine::level_of(&p.qualities))
        .expect("in the world");
    if let Some(t) = h.server.things.get_mut(beetle) {
        t.health = 301;
        t.max_health = 301;
        if let Some(cr) = t.creature.as_mut() {
            cr.stats.death_xp = 1000;
            cr.stats.level = level;
            cr.stats.attacks_first = false;
        }
    }
    h.server.skill_table.skills.insert(
        FAST_LEARNER,
        SkillDef {
            perk: Some(Perk {
                kind: 20,
                value: 1.5,
                priority: 1,
            }),
            ..SkillDef::default()
        },
    );
    let p = h
        .server
        .players
        .values_mut()
        .find(|p| p.character == bid)
        .expect("in the world");
    p.play.skills.push(yalain_world::state::SkillState {
        skill: FAST_LEARNER,
        granted: 0,
        mask: yalain_world::skills::mask::TRAINED,
        cost: 0,
        children: 0,
        dependents: 0,
        spent: 0,
    });
    let total = |h: &Harness, id: u64| {
        let p = h
            .server
            .players
            .values()
            .find(|p| p.character == id)
            .expect("in the world");
        yalain_world::quals::long(&p.qualities, yalain_world::progress::q::TOTAL_XP).unwrap_or(0)
    };
    let (was_a, was_b) = (total(&h, aid), total(&h, bid));
    let clock = h.clock();
    yalain_world::combat::hurt_creature(&mut h.server, &mut h.net, beetle, aid, 301, clock);
    h.run(10);
    assert_eq!(total(&h, aid) - was_a, 600);
    assert_eq!(total(&h, bid) - was_b, 900);
}

/// In a fellowship that shares experience, each part of a kill a fellow earns is shared out: every
/// fellow of a level to share is paid the share of the experience (0.6 for two) times the part's
/// share of the health taken, rounded to the nearest, each part in turn, without a text; the
/// killer then hears that it killed the creature. A player outside the fellowship is paid nothing.
/// Behaviour: server.fellowship.shares-each-part
#[test]
fn each_part_of_a_kill_is_shared_out_among_the_fellows_without_a_text() {
    use super::Told;
    use yalain_world::progress::text as texts;
    let (mut h, [(a, aid), (b, bid), (c, cid)]) = three();
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    h.add_creatures(1);
    h.run(20);
    let beetle = h
        .server
        .things
        .by_id
        .values()
        .find(|t| t.creature.is_some())
        .map(|t| t.id)
        .expect("a beetle");
    let level = h
        .server
        .players
        .values()
        .find(|p| p.character == aid)
        .map(|p| yalain_world::examine::level_of(&p.qualities))
        .expect("in the world");
    if let Some(t) = h.server.things.get_mut(beetle) {
        t.health = 301;
        t.max_health = 301;
        if let Some(cr) = t.creature.as_mut() {
            cr.stats.death_xp = 1000;
            cr.stats.level = level;
            cr.stats.attacks_first = false;
        }
    }
    let from: Vec<usize> = [a, b, c].iter().map(|x| h.bots[*x].inbox.len()).collect();
    let clock = h.clock();
    // The first takes 101, the second 200 and the kill: 600 x 101 / 301 = 201.3 and
    // 600 x 200 / 301 = 398.7.
    yalain_world::combat::hurt_creature(&mut h.server, &mut h.net, beetle, aid, 101, clock);
    yalain_world::combat::hurt_creature(&mut h.server, &mut h.net, beetle, bid, 200, clock);
    h.run(10);
    let told = |bot: usize, i: usize| -> Vec<Told> {
        super::experience(&h, bot, from[i])
            .into_iter()
            .filter(|t| match t {
                Told::Text(id, _) => {
                    [texts::GAINED.0, texts::KILLED.0, texts::UNFAIR.0].contains(id)
                }
                Told::Total(_) => true,
            })
            .collect()
    };
    let paid = vec![Told::Total(201), Told::Total(600)];
    assert_eq!(told(a, 0), paid, "the first fellow");
    let mut killer = paid;
    killer.push(Told::Text(texts::KILLED.0, None));
    assert_eq!(told(b, 1), killer, "the second fellow, the killer");
    assert_eq!(told(c, 2), vec![], "outside the fellowship");
    let _ = cid;
}

/// Two fellows of a level at a group creature both of them hurt take its factor, 0.9 of it each by
/// their own levels; one that hurt nothing of it gets its 0.6 and no factor for the other. A fellow
/// not of a level who hurt it brings its factor to the other's part, paid alone; idle it brings none.
/// Behaviour: server.fellowship.two-fellows-group-factor
#[test]
fn two_fellows_take_a_group_creatures_factor_only_when_both_hurt_it() {
    use yalain_world::fellowship::shares;
    let (mut h, [(a, aid), (b, bid), _]) = three();
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    let each = |h: &Harness, killer: u64, hurt: &[u64]| {
        let got = shares(&h.server, killer, 100, 1, Some(hurt), (1, 1)).expect("shares");
        let mut got: Vec<u64> = got.into_iter().map(|(_, n)| n).collect();
        got.sort_unstable();
        got
    };
    assert_eq!(each(&h, aid, &[aid, bid]), [90, 90], "both hurt it");
    assert_eq!(each(&h, aid, &[aid]), [60, 60], "the other idle");
    set_level(&mut h, bid, 30);
    assert_eq!(each(&h, aid, &[aid, bid]), [150], "whole, with the factor");
    assert_eq!(each(&h, aid, &[aid]), [100], "whole, with no factor");
}

/// A kill of a group creature goes by who hurt it, a pet's damage counting as its owner's: the
/// fellow whose pet hurt it took part, so each is paid the factor's 0.9 of the creature's whole.
/// Behaviour: server.fellowship.a-pets-damage-takes-part-for-its-owner
#[test]
fn a_group_creature_two_fellows_killed_pays_them_by_who_hurt_it() {
    use yalain_world::pets::{Order, Pet};
    let (mut h, [(a, aid), (b, bid), _]) = three();
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    h.add_creatures(2);
    h.run(20);
    let mut beetles: Vec<u64> = h
        .server
        .things
        .by_id
        .values()
        .filter(|t| t.creature.is_some())
        .map(|t| t.id)
        .collect();
    beetles.sort_unstable();
    let (prey, pet) = (beetles[0], beetles[1]);
    let level = h
        .server
        .players
        .values()
        .find(|p| p.character == aid)
        .map(|p| yalain_world::examine::level_of(&p.qualities))
        .expect("in the world");
    if let Some(t) = h.server.things.get_mut(prey) {
        t.health = 200;
        t.max_health = 200;
        if let Some(cr) = t.creature.as_mut() {
            cr.stats.death_xp = 1000;
            cr.stats.level = level;
            cr.stats.attacks_first = false;
        }
        t.facts.group = true;
    }
    h.server.pets.by_id.insert(
        pet,
        Pet {
            id: pet,
            owner: bid,
            template: 0,
            class: 0,
            flags: 0,
            mode: 0,
            name: None,
            order: Order::Follow,
            next_plan: 0.0,
            goal: None,
            effect: 0,
            assist: None,
            next_tend: 0.0,
            asked_tend: false,
            asked_buff: false,
            missed: false,
            closing: None,
            vigor: None,
            turn_to: None,
        },
    );
    let from = h.bots[a].inbox.len();
    let clock = h.clock();
    yalain_world::combat::hurt_creature(&mut h.server, &mut h.net, prey, pet, 100, clock);
    yalain_world::combat::hurt_creature(&mut h.server, &mut h.net, prey, aid, 100, clock);
    h.run(10);
    let totals: Vec<u64> = super::experience(&h, a, from)
        .into_iter()
        .filter_map(|t| match t {
            super::Told::Total(n) => Some(n),
            super::Told::Text(..) => None,
        })
        .collect();
    assert_eq!(totals.last().copied(), Some(900), "{totals:?}");
}

fn set_level(h: &mut Harness, who: u64, level: i32) {
    let p = h
        .server
        .players
        .values_mut()
        .find(|p| p.character == who)
        .expect("in the world");
    yalain_world::quals::set_int(&mut p.qualities, 302, level);
}

fn world(h: &Harness, who: u64) -> yalain_net::ConnId {
    h.server
        .players
        .iter()
        .find(|(_, p)| p.character == who)
        .map(|(w, _)| *w)
        .expect("in the world")
}

/// The share goes by how many fellows are of a level to share, near or not: a fellow 500 m away
/// still counts (0.45 for three), but only those within 160 m of the fellow whose part it is are
/// paid.
/// Behaviour: server.fellowship.share-counts-far-fellows
#[test]
fn the_share_counts_every_fellow_of_a_level_to_share_near_or_not_and_pays_those_within_160_m() {
    let (mut h, [(a, aid), (b, bid), (c, cid)]) = three();
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    join(&mut h, (a, aid), (c, cid));
    beside(&mut h, cid, aid, 500.0);
    let shares =
        yalain_world::fellowship::shares(&h.server, aid, 100, 1, None, (1, 1)).expect("shares");
    let mut got: Vec<(yalain_net::ConnId, u64)> = shares;
    got.sort_unstable();
    let mut want = vec![(world(&h, aid), 45), (world(&h, bid), 45)];
    want.sort_unstable();
    assert_eq!(got, want, "0.45 each for three; the far one unpaid");
    let _ = (b, c);
}

/// Shares go evenly: every fellow of a level to share gets the same share of the creature's
/// experience by its own level, whatever its level against the others'.
/// Behaviour: server.fellowship.shares-evenly
#[test]
fn shares_go_evenly_whatever_the_fellows_levels() {
    let (mut h, [(a, aid), (b, bid), _]) = three();
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    set_level(&mut h, aid, 4);
    set_level(&mut h, bid, 8);
    let shares =
        yalain_world::fellowship::shares(&h.server, aid, 1000, 4, None, (1, 1)).expect("shares");
    let mut got: Vec<(yalain_net::ConnId, u64)> = shares;
    got.sort_unstable();
    let mut want = vec![(world(&h, aid), 600), (world(&h, bid), 600)];
    want.sort_unstable();
    assert_eq!(got, want, "0.6 each, levels 4 and 8");
    let _ = b;
}

/// A fellow more than five levels from the leader's is not of a level to share: its own part of a
/// kill is paid to it alone, whole by its own level (with no share factor) and without a text, and
/// no other part reaches it; the fellows of a level to share split only their own parts.
/// Behaviour: server.fellowship.unlevelled-fellow-paid-alone
#[test]
fn a_fellow_not_of_a_level_to_share_is_paid_its_own_part_whole_and_none_of_the_others() {
    use super::Told;
    use yalain_world::progress::text as texts;
    let (mut h, [(a, aid), (b, bid), (c, cid)]) = three();
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    join(&mut h, (a, aid), (c, cid));
    h.add_creatures(1);
    h.run(20);
    let beetle = h
        .server
        .things
        .by_id
        .values()
        .find(|t| t.creature.is_some())
        .map(|t| t.id)
        .expect("a beetle");
    let level = h
        .server
        .players
        .values()
        .find(|p| p.character == aid)
        .map(|p| yalain_world::examine::level_of(&p.qualities))
        .expect("in the world");
    set_level(&mut h, cid, level + 11);
    if let Some(t) = h.server.things.get_mut(beetle) {
        t.health = 300;
        t.max_health = 300;
        if let Some(cr) = t.creature.as_mut() {
            cr.stats.death_xp = 1000;
            cr.stats.level = level;
            cr.stats.attacks_first = false;
        }
    }
    let from: Vec<usize> = [a, b, c].iter().map(|x| h.bots[*x].inbox.len()).collect();
    let clock = h.clock();
    // The third, eleven levels above the creature and the leader, takes 100: by its own level the
    // kill is worth 85% of 1,000, and its 850 x 100 / 300 = 283 is its alone. The first takes 200
    // and the kill: 0.6 x 1,000 x 200 / 300 = 400 to each of the two of a level.
    yalain_world::combat::hurt_creature(&mut h.server, &mut h.net, beetle, cid, 100, clock);
    yalain_world::combat::hurt_creature(&mut h.server, &mut h.net, beetle, aid, 200, clock);
    h.run(10);
    let told = |bot: usize, i: usize| -> Vec<Told> {
        super::experience(&h, bot, from[i])
            .into_iter()
            .filter(|t| match t {
                Told::Text(id, _) => [texts::GAINED.0, texts::KILLED.0].contains(id),
                Told::Total(_) => true,
            })
            .collect()
    };
    assert_eq!(
        told(a, 0),
        vec![Told::Total(400), Told::Text(texts::KILLED.0, None)],
        "the killer"
    );
    assert_eq!(told(b, 1), vec![Told::Total(400)], "its fellow of a level");
    assert_eq!(told(c, 2), vec![Told::Total(283)], "the one not of a level");
}

/// The focus of a part earned by a fellow not of a level to share is its own, whole: the
/// creature's death focus times the part's share of the health taken, and no one else's.
/// Behaviour: server.focus.unlevelled-fellow-keeps-focus
#[test]
fn a_fellow_not_of_a_level_to_share_keeps_its_parts_focus_whole() {
    let (mut h, [(a, aid), (b, bid), (c, cid)]) = three();
    create(&mut h, a, "Band");
    join(&mut h, (a, aid), (b, bid));
    join(&mut h, (a, aid), (c, cid));
    set_level(&mut h, cid, 9);
    let got = yalain_world::fellowship::focus_shares(&h.server, cid, 20, (1, 2));
    assert_eq!(got, vec![(world(&h, cid), 10)], "its own half of 20");
    let fellows = yalain_world::fellowship::focus_shares(&h.server, aid, 20, (1, 2));
    assert!(
        fellows.iter().all(|(w, f)| *w != world(&h, cid) && *f == 6),
        "{fellows:?}: 20 x 0.6 x 1/2 to the two of a level"
    );
    assert_eq!(fellows.len(), 2);
    let _ = b;
}

/// A kill goes to the player that did the creature the most damage: it hears it killed the
/// creature. A fellow of its whose blow killed it hears only that its blow did, naming the
/// creature; a player outside the killer's fellowship whose blow killed it hears nothing of it.
/// Behaviour: server.fellowship.killing-blow-told
#[test]
fn a_fellows_killing_blow_on_a_kill_credited_to_another_fellow_is_told_to_it_alone() {
    use yalain_world::death::KILLING_BLOW;
    use yalain_world::progress::text as texts;
    for fellows in [true, false] {
        let (mut h, [(a, aid), (b, bid), (c, cid)]) = three();
        if fellows {
            create(&mut h, a, "Band");
            join(&mut h, (a, aid), (b, bid));
            join(&mut h, (a, aid), (c, cid));
        }
        h.add_creatures(1);
        h.run(20);
        let beetle = h
            .server
            .things
            .by_id
            .values()
            .find(|t| t.creature.is_some())
            .map(|t| t.id)
            .expect("a beetle");
        const NAME: (u32, u32) = (0xA860_7CEC, 0x2500_2A26);
        if let Some(t) = h.server.things.get_mut(beetle) {
            t.facts.name = Some(NAME);
            if let Some(cr) = t.creature.as_mut() {
                cr.damage_by = vec![(bid, 10), (aid, 30)];
            }
        }
        let from: Vec<usize> = [a, b, c].iter().map(|x| h.bots[*x].inbox.len()).collect();
        let clock = h.clock();
        yalain_world::death::creature_dies(&mut h.server, &mut h.net, beetle, bid, clock);
        h.run(10);
        let calls = |i: usize, bot: usize| -> Vec<(u32, Vec<Value>)> {
            h.world_messages(bot, from[i])
                .iter()
                .filter_map(|m| match m {
                    ServerMessage::PlayerCall(c) => Some((
                        c.function.0,
                        c.args
                            .as_ref()
                            .and_then(|x| yalain_world::calls::values(&x.0).ok())
                            .unwrap_or_default(),
                    )),
                    _ => None,
                })
                .collect()
        };
        let killed_text = |v: &[Value]| {
            v.iter().any(|x| {
                matches!(x.root(), Some(yalain_world::calls::Node::TextInfo(t))
                    if t.string_id == texts::KILLED.0)
            })
        };
        let (got_a, got_b) = (calls(0, a), calls(1, b));
        assert!(
            got_a.iter().any(|(_, v)| killed_text(v)),
            "the most damage gets the kill: {got_a:x?}"
        );
        assert!(!got_b.iter().any(|(_, v)| killed_text(v)), "not the blow");
        let told: Vec<&Vec<Value>> = got_b
            .iter()
            .filter(|(f, _)| *f == KILLING_BLOW)
            .map(|(_, v)| v)
            .collect();
        assert_eq!(told.len(), usize::from(fellows), "fellows: {fellows}");
        for v in told {
            assert!(
                matches!(v.first().and_then(Value::root), Some(yalain_world::calls::Node::TextInfo(t))
                    if (t.string_id, t.table) == NAME),
                "the creature's name"
            );
        }
        assert!(!got_a.iter().any(|(f, _)| *f == KILLING_BLOW));
        assert!(!calls(2, c).iter().any(|(f, _)| *f == KILLING_BLOW));
    }
}

/// A kill by a player the creature could not reach is no fair fight: the killer hears "You receive
/// no experience, since that wasn't a fair fight." and then that it killed the creature, and
/// nothing else; neither it nor its fellow is paid or sent totals, and the kill moves no quest on.
/// The same kill by a player it could reach pays them both and moves the quest on.
/// Behaviour: server.death.no-fair-fight
#[test]
fn a_kill_by_a_player_the_creature_could_not_reach_pays_no_one_and_moves_no_quest_on() {
    use yalain_content::quests::{QuestDef, Step, Trigger, Update};
    use yalain_world::progress::{q, text as texts};
    const QUEST: u32 = 0x4000_004C;
    for unreached in [true, false] {
        let (mut h, [(a, aid), (b, bid), _]) = three();
        create(&mut h, a, "Band");
        join(&mut h, (a, aid), (b, bid));
        h.add_creatures(1);
        h.run(20);
        let beetle = h
            .server
            .things
            .by_id
            .values()
            .find(|t| t.creature.is_some())
            .map(|t| t.id)
            .expect("a beetle");
        let template = h.server.things.get(beetle).expect("the beetle").template;
        if let Some(t) = h.server.things.get_mut(beetle) {
            t.facts.name = Some((0xA860_7CEC, 0x2500_2A26));
        }
        if let Some(cr) = h
            .server
            .things
            .get_mut(beetle)
            .and_then(|t| t.creature.as_mut())
        {
            cr.stats.death_xp = 1000;
            cr.damage_by = vec![(aid, 30)];
            cr.taken_by = vec![(aid, 30)];
            if unreached {
                cr.unreached = vec![aid];
            }
        }
        h.server.quests.quests.push(QuestDef {
            duration_by_calendar: false,
            ends_as_given: false,
            id: QUEST,
            name: yalain_content::Words::Ref(1, 2),
            description: (3, 4),
            icon: 0,
            play_fx: false,
            journals: vec![(5, 6)],
            challenge: 1,
            duration: 0.0,
            timed_phase: 0,
            retry: 0.0,
            xp: 0,
            cancellable: false,
            placed: "made up for the test".into(),
            hidden: true,
            effects: Vec::new(),
            subquests: Vec::new(),
            min_level: 0,
            fails_on_death: false,
            fails_on_logout: false,
            fails_on_teleport: false,
            once: false,
            fellows: yalain_content::quests::Fellows::default(),
            ranges: Vec::new(),
            hero_only: false,
            pay: yalain_content::quests::CompletionPay::default(),
            required: None,
            cancel_wait: None,
        });
        h.server.quests.steps.push(Step {
            out_of_turn: false,
            skills: Vec::new(),
            key: String::new(),
            quest: QUEST,
            needs: 0,
            trigger: Trigger::Kill(template),
            tell: None,
            update: Update::Complete,
            xp: 0,
            gives: Vec::new(),
            counts: Vec::new(),
            effects: Vec::new(),
            text: None,
            recipes: Vec::new(),
            placed: "made up for the test".into(),
            requires: Vec::new(),
            takes: Vec::new(),
            races: Vec::new(),
            effects_last: false,
            told_refused: false,
            effects_quiet: false,
            effects_cast: yalain_content::quests::EffectsCast::default(),
            wants: None,
            fellows: false,
            levels: None,
            xp_share: 0.0,
            to: None,
            transforms: None,
            chance: None,
            to_fellows: false,
        });
        let from = [h.bots[a].inbox.len(), h.bots[b].inbox.len()];
        let clock = h.clock();
        yalain_world::death::creature_dies(&mut h.server, &mut h.net, beetle, aid, clock);
        h.run(10);
        let ids: Vec<u32> = h.texts(a, from[0]).iter().map(|(_, id)| *id).collect();
        let totals = |bot: usize, i: usize| {
            h.world_messages(bot, from[i])
                .iter()
                .filter(
                    |m| matches!(m, ServerMessage::UpdateLongInt(x) if x.quality == q::TOTAL_XP),
                )
                .count()
        };
        let held = h
            .server
            .players
            .values()
            .find(|p| p.character == aid)
            .is_some_and(|p| p.play.quests.iter().any(|x| x.quest == QUEST));
        if unreached {
            assert_eq!(
                ids,
                vec![texts::UNFAIR.0, texts::KILLED.0],
                "told, then the kill"
            );
            assert_eq!((totals(a, 0), totals(b, 1)), (0, 0), "no one paid");
            assert!(!held, "no quest moved on");
        } else {
            assert!(!ids.contains(&texts::UNFAIR.0), "{ids:x?}");
            assert!(ids.contains(&texts::KILLED.0));
            assert!(totals(a, 0) > 0 && totals(b, 1) > 0, "both paid");
            assert!(held, "the quest moved on");
        }
    }
}

/// A kill by a player the creature could not reach leaves its corpse empty: the same creature,
/// sure to leave its trophy, leaves it on its corpse for a player it reached.
/// Behaviour: server.death.unfair-kill-leaves-nothing
#[test]
fn a_kill_by_a_player_the_creature_could_not_reach_leaves_its_corpse_empty() {
    for unreached in [true, false] {
        let (mut h, [_, (_, bid), _]) = three();
        h.add_creatures(1);
        h.run(20);
        let beetle = h
            .server
            .things
            .by_id
            .values()
            .find(|t| t.creature.is_some())
            .map(|t| t.id)
            .expect("a beetle");
        if let Some(cr) = h
            .server
            .things
            .get_mut(beetle)
            .and_then(|t| t.creature.as_mut())
        {
            cr.stats.attacks_first = false;
            cr.stats.loot_profile = None;
            cr.stats.trophies = vec![(yalain_testkit::TEST_ITEM, 1.0)];
            cr.damage_by = vec![(bid, 30)];
            cr.taken_by = vec![(bid, 30)];
            if unreached {
                cr.unreached = vec![bid];
            }
        }
        let clock = h.clock();
        yalain_world::death::creature_dies(&mut h.server, &mut h.net, beetle, bid, clock);
        let corpse = |h: &Harness| {
            h.server
                .things
                .by_id
                .values()
                .filter_map(|t| t.corpse.as_ref())
                .find(|c| c.originator == beetle)
                .map(|c| c.contents.clone())
        };
        assert!(h.run_until(400, |h| corpse(h).is_some()), "a corpse");
        let held: Vec<u32> = corpse(&h)
            .unwrap_or_default()
            .iter()
            .filter_map(|i| h.server.things.get(*i).map(|t| t.template))
            .collect();
        if unreached {
            assert!(held.is_empty(), "nothing on it: {held:x?}");
        } else {
            assert_eq!(held, vec![yalain_testkit::TEST_ITEM], "its trophy");
        }
    }
}

/// A place offered by one who has since joined another's fellowship is no place: the one it was
/// offered to stays out, and the other's fellowship takes no one its leader didn't ask.
/// Behaviour: server.fellowship.a-place-is-its-leaders-to-offer
#[test]
fn a_place_offered_by_one_no_longer_a_leader_takes_no_one() {
    let (mut h, [a, b, c]) = three();
    create(&mut h, a.0, "Theirs");
    create(&mut h, b.0, "Others");
    h.ask(a.0, function::RECRUIT, &[Arg::LongInt(c.1)], 10);
    h.ask(a.0, function::LEAVE, &[], 10);
    join(&mut h, b, a);
    h.ask(c.0, function::ACCEPT, &[Arg::LongInt(a.1)], 10);
    assert!(h.server.fellowships.of(c.1).is_none(), "stays out");
    let i = h.server.fellowships.of(b.1).expect("the other's");
    assert_eq!(h.server.fellowships.list[i].fellows.len(), 2);
}

/// A question put to another player has a pace: asked again and again it reaches the other a few at
/// once, and again once the pace has filled.
/// Behaviour: server.social.questions-at-a-pace
#[test]
fn a_question_asked_again_and_again_reaches_the_other_at_a_pace() {
    let (mut h, [(a, _), (b, bid), _]) = three();
    create(&mut h, a, "Band");
    let fb = h.bots[b].inbox.len();
    let asked = |h: &Harness, from: usize| {
        h.calls(b, from)
            .iter()
            .filter(|(f, _)| *f == function::REQUEST_RECRUITMENT)
            .count()
    };
    for _ in 0..30 {
        h.ask(a, function::RECRUIT, &[Arg::LongInt(bid)], 1);
    }
    h.run(5);
    let first = asked(&h, fb);
    assert!((5..30).contains(&first), "{first} of 30");
    h.advance(10.0);
    let fb = h.bots[b].inbox.len();
    h.ask(a, function::RECRUIT, &[Arg::LongInt(bid)], 10);
    assert_eq!(asked(&h, fb), 1, "the pace has filled");
}

/// The walk to a player out of reach comes at the same pace: asked again and again, those who see the
/// asker are told a few orders.
/// Behaviour: server.social.questions-at-a-pace
#[test]
fn a_question_asked_of_one_out_of_reach_walks_at_the_same_pace() {
    let (mut h, [(a, aid), (_, bid), (c, _)]) = three();
    beside(&mut h, bid, aid, 15.0);
    create(&mut h, a, "Band");
    let from = h.bots[c].inbox.len();
    for _ in 0..30 {
        h.ask(a, function::RECRUIT, &[Arg::LongInt(bid)], 1);
    }
    h.run(5);
    let orders = h
        .world_messages(c, from)
        .iter()
        .filter(|m| matches!(m, auberean_protocol::ServerMessage::MoveTo(_)))
        .count();
    assert!((5..30).contains(&orders), "{orders} orders of 30 asks");
}
