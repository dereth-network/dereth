//! A world's scheduled events, on a clock the test drives: a camp, an object and a quest step that
//! wait on one stand or run only while it is on, and its effects are on every player in the world
//! while it is, running out as it ends. Fixture: the test world's camp of beetles, one static
//! object beside the player, a quest under way at its first phase, and an event the test gives its
//! windows.

use auberean_protocol::ServerMessage;
use yalain_content::events::{Event, EventTable, ObjectGate, Window};
use yalain_content::quests::{Step, Trigger, Update};
use yalain_content::{ContentObject, Description, Facts, Kind};
use yalain_testkit::Harness;
use yalain_world::effect_defs::{EffectDef, Kind as EffectKind, Scale};
use yalain_world::state::QuestState;

const OBJECT: u64 = 0x4002_9900_0000_0E01;
const TEMPLATE: u32 = 0x4700_1154;
const CELL: u32 = 0x0299_0109;
const ORIGIN: [f32; 3] = [61.0, 241.0, -44.6];
const QUEST: u32 = 0x4000_0E01;
const BOOST: u32 = 0x6F00_0E01;

fn object() -> ContentObject {
    ContentObject {
        object: Some(OBJECT),
        template: TEMPLATE,
        description: Description {
            name_text: None,
            package: 0x13C1,
            look: 0x1F00_0ED5,
            enter_fx: 0,
            scale: None,
            name: None,
            numbers: [0; 6],
            source: "authored for a test".into(),
        },
        cell: CELL,
        origin: ORIGIN,
        rotation: [1.0, 0.0, 0.0, 0.0],
        kind: Kind::Static,
        label: String::new(),
        placed: "authored for a test".into(),
        destination: None,
        facts: Facts::default(),
        walks: None,
        gate: None,
    }
}

fn step() -> Step {
    Step {
        out_of_turn: false,
        skills: Vec::new(),
        key: String::new(),
        quest: QUEST,
        needs: 1,
        trigger: Trigger::Use(TEMPLATE),
        tell: None,
        update: Update::Nothing,
        xp: 0,
        gives: Vec::new(),
        counts: Vec::new(),
        effects: Vec::new(),
        text: None,
        recipes: Vec::new(),
        placed: "authored for a test".into(),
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
    }
}

/// An effect that lasts an hour of its own, changing nothing.
fn boost() -> EffectDef {
    EffectDef {
        state: BOOST,
        kind: EffectKind::Numeric {
            flags: 0x9,
            stats: vec![yalain_world::effects::KILL_EXPERIENCE],
            magnitude: Scale(vec![(0.0, 1.0)]),
        },
        duration: Scale(vec![(0.0, 3600.0)]),
        priority: Scale(vec![(0.0, 1.0)]),
        fx: 0,
        external_flags: 0x9,
        internal_flags: 0x0100_0713,
        ends_at_logout: false,
        ends_at_teleport: false,
        enum_value: 0,
        eq_class: 4101,
        name: None,
    }
}

/// The world with an event `fair`, on in these windows, gating the test camp, the object and the
/// step and putting the effect on players; a player in it, under way at the step's phase.
fn world(windows: Vec<Window>) -> (Harness, usize, u64) {
    let mut h = Harness::new();
    h.add_creatures(2);
    h.server.content.objects = vec![object()];
    h.server.content.events = EventTable {
        events: vec![Event {
            ended_by: Vec::new(),
            key: "fair".into(),
            game_event: None,
            windows,
            on_players: vec![BOOST],
            failure: None,
            hides: Vec::new(),
        }],
        camps: vec![("test".into(), "fair".into())],
        objects: vec![ObjectGate {
            object: 0,
            event: "fair".into(),
        }],
        steps: vec![(step(), "fair".into())],
        lines: Vec::new(),
    };
    h.server.effect_table.effects.insert(BOOST, boost());
    let (b, me) = h.player_in_world("one", "Elara");
    let world = world_of(&h, me);
    if let Some(p) = h.server.players.get_mut(&world) {
        p.play.quests.push(QuestState {
            quest: QUEST,
            status: yalain_world::quests::status::UNDERWAY,
            phase: 1,
            started: 0,
            updated: 0,
        });
    }
    h.run(10);
    (h, b, me)
}

fn world_of(h: &Harness, me: u64) -> yalain_net::ConnId {
    *h.server
        .players
        .iter()
        .find(|(_, p)| p.character == me)
        .expect("in the world")
        .0
}

fn beetles(h: &Harness) -> usize {
    h.server
        .things
        .by_id
        .values()
        .filter(|t| t.creature.is_some())
        .count()
}

fn made(h: &Harness, b: usize, from: usize) -> bool {
    h.world_messages(b, from)
        .iter()
        .any(|m| matches!(m, ServerMessage::CreateObject(o) if o.id == OBJECT))
}

fn forgotten(h: &Harness, b: usize, from: usize) -> bool {
    h.world_messages(b, from)
        .iter()
        .any(|m| matches!(m, ServerMessage::ForgetObject(o) if o.0.id == OBJECT))
}

fn holds_boost(h: &Harness, me: u64) -> bool {
    h.server.players[&world_of(h, me)]
        .play
        .effects
        .iter()
        .any(|e| e.state == BOOST)
}

fn step_runs(h: &Harness, me: u64) -> bool {
    let st = step();
    yalain_world::quests::may_run_now(&h.server, world_of(h, me), &st, h.unix)
}

/// Run the clock on to `unix`, a second at a time.
fn run_to_unix(h: &mut Harness, unix: i64) {
    while h.unix < unix {
        h.step_by(1.0);
    }
    h.run(4);
}

/// Before its dated window an event's camp keeps no creatures, its object is made for nobody, its
/// step does not run and its effect is on no player; as the window starts the camp fills, the
/// object is made for the player that sees it, the step runs and the player holds the effect; as it
/// ends the creatures leave the world, the object is forgotten, the step stops and the effect runs
/// out with it (within the second the host's clock counts in).
/// Behaviour: server.events.gate-camps-objects-steps-and-players
#[test]
fn an_events_camp_object_step_and_effect_are_there_only_while_it_runs() {
    let start = 1_700_000_000 + 120;
    let (mut h, b, me) = world(vec![Window::Dated {
        from: start,
        until: start + 300,
    }]);
    assert_eq!(beetles(&h), 0, "no creatures before it");
    assert!(!made(&h, b, 0), "the object made for nobody");
    assert!(!step_runs(&h, me), "the step waits");
    assert!(!holds_boost(&h, me));
    let from = h.bots[b].inbox.len();
    run_to_unix(&mut h, start);
    assert_eq!(beetles(&h), 2, "the camp fills as it starts");
    assert!(
        made(&h, b, from),
        "the object is made for the player that sees it"
    );
    assert!(step_runs(&h, me), "the step runs");
    assert!(holds_boost(&h, me), "the player holds its effect");
    let from = h.bots[b].inbox.len();
    run_to_unix(&mut h, start + 300);
    assert_eq!(beetles(&h), 0, "its creatures leave the world as it ends");
    assert!(forgotten(&h, b, from), "the object is forgotten");
    assert!(!step_runs(&h, me), "the step stops");
    // The host's clock counts whole seconds: the effect runs out within one of the end.
    h.step_by(1.0);
    h.run(4);
    assert!(!holds_boost(&h, me), "the effect ran out with it");
}

/// A player who comes into the world while an event is on is given its effect, lasting to the
/// event's end and no longer, though the effect alone would last an hour.
/// Behaviour: server.events.gate-camps-objects-steps-and-players
#[test]
fn a_player_entering_during_an_event_is_given_its_effect_to_the_events_end() {
    let (mut h, _, _) = world(vec![Window::Dated {
        from: 1_700_000_000 - 60,
        until: 1_700_000_000 + 600,
    }]);
    let (_, late) = h.player_in_world("two", "Babyfare");
    h.run(4);
    let e = h.server.players[&world_of(&h, late)]
        .play
        .effects
        .iter()
        .find(|e| e.state == BOOST)
        .copied()
        .expect("given as it came in");
    assert!(
        e.timeout <= 600.0 && e.timeout > 590.0,
        "to the window's end: {}",
        e.timeout
    );
}

/// A weekly window runs on its days from its time to its end, into the next day when the end is
/// not after the start; a dated one from its start to its end, the end not included. Times are
/// UTC.
/// Behaviour: server.events.windows-in-utc
#[test]
fn an_events_windows_hold_their_days_and_times_in_utc() {
    use yalain_content::events::{time_of_day, utc};
    let fri = utc("2026-11-06T00:00Z").expect("a date");
    let sat_night = Window::Weekly {
        days: 1 << 5,
        from: time_of_day("22:00").expect("a time"),
        until: time_of_day("02:00").expect("a time"),
    };
    let sat = fri + 86_400;
    assert_eq!(sat_night.holding(sat + 21 * 3600), None, "not before 22:00");
    assert_eq!(
        sat_night.holding(sat + 23 * 3600),
        Some((sat + 22 * 3600, sat + 26 * 3600))
    );
    assert!(
        sat_night.holding(sat + 25 * 3600).is_some(),
        "on past midnight"
    );
    assert_eq!(sat_night.holding(sat + 26 * 3600), None, "over at 02:00");
    assert_eq!(sat_night.holding(fri + 23 * 3600), None, "not on a Friday");
    let whole_day = Window::Weekly {
        days: 1 << 6,
        from: 0,
        until: 0,
    };
    assert!(
        whole_day.holding(sat + 86_400 + 86_399).is_some(),
        "all of Sunday"
    );
    assert!(whole_day.holding(sat + 2 * 86_400).is_none(), "not Monday");
    let dated = Window::Dated {
        from: utc("2026-12-24T09:00Z").expect("a date"),
        until: utc("2026-12-25T09:00Z").expect("a date"),
    };
    assert_eq!(utc("2026-12-24T09:00Z"), Some(1_798_102_800));
    assert!(dated.holding(1_798_102_800).is_some());
    assert!(dated.holding(1_798_102_800 + 86_400).is_none());
    for bad in [
        "2026-12-24T09:00",
        "2026-02-30T09:00Z",
        "2026-12-24 09:00Z",
        "26-12-24T09:00Z",
    ] {
        assert_eq!(utc(bad), None, "{bad}");
    }
    assert_eq!(time_of_day("24:00"), None);
}

/// A world with no events gates nothing: the camp fills, the object is made and the step runs.
/// Behaviour: server.events.gate-camps-objects-steps-and-players
#[test]
fn a_world_with_no_events_gates_nothing() {
    let mut h = Harness::new();
    h.add_creatures(2);
    h.server.content.objects = vec![object()];
    let (b, _) = h.player_in_world("one", "Elara");
    h.run(10);
    assert_eq!(beetles(&h), 2);
    assert!(made(&h, b, 0));
}

/// Two objects of one template at one place, each naming its own event, each wait on their own:
/// while one event is on and the other off, only the first object is made.
/// Behaviour: server.events.gate-camps-objects-steps-and-players
#[test]
fn objects_alike_at_one_place_each_wait_on_their_own_event() {
    const OTHER: u64 = OBJECT + 1;
    let start = 1_700_000_000 + 120;
    let mut h = Harness::new();
    h.server.content.objects = vec![
        object(),
        ContentObject {
            object: Some(OTHER),
            ..object()
        },
    ];
    h.server.content.events = EventTable {
        events: vec![
            Event {
                ended_by: Vec::new(),
                key: "fair".into(),
                game_event: None,
                windows: vec![Window::Dated {
                    from: start,
                    until: start + 300,
                }],
                on_players: Vec::new(),
                failure: None,
                hides: Vec::new(),
            },
            Event {
                ended_by: Vec::new(),
                key: "market".into(),
                game_event: None,
                windows: Vec::new(),
                on_players: Vec::new(),
                failure: None,
                hides: Vec::new(),
            },
        ],
        objects: vec![
            ObjectGate {
                object: 0,
                event: "fair".into(),
            },
            ObjectGate {
                object: 1,
                event: "market".into(),
            },
        ],
        ..EventTable::default()
    };
    let (b, _) = h.player_in_world("one", "Elara");
    h.run(10);
    let from = h.bots[b].inbox.len();
    run_to_unix(&mut h, start);
    let made_ids: Vec<u64> = h
        .world_messages(b, from)
        .iter()
        .filter_map(|m| match m {
            ServerMessage::CreateObject(o) if o.id == OBJECT || o.id == OTHER => Some(o.id),
            _ => None,
        })
        .collect();
    assert_eq!(made_ids, vec![OBJECT], "only the fair's object is made");
}

/// A calendar of a 100-second day: night to a quarter of the day, two parts of day to three
/// quarters, then night again.
fn short_days(h: &mut Harness) {
    use auberean_assets::region::{DayPart, GameTime};
    let part = |begin, night| DayPart {
        begin,
        night,
        name: 0,
    };
    let parts = vec![part(0.0, 1), part(0.25, 0), part(0.5, 0), part(0.75, 1)];
    h.server.day_parts = parts.iter().map(|p| (p.begin, p.night != 0)).collect();
    h.server.calendar = Some(auberean_world::calendar::GameClock::new(GameTime {
        day_length: 100.0,
        days_per_year: 360,
        day_parts: parts,
        ..GameTime::default()
    }));
}

/// Is it day in the world now, by its calendar?
fn day_now(h: &Harness) -> bool {
    !h.server.is_night(h.server.game_now)
}

/// An event whose window is the game's day is on while the part of the game's day is not night, by
/// the world's calendar and the game's clock, and off through the night: its object is made as day
/// comes and forgotten as night falls, and its effect, put on as day comes, lasts to the day's end
/// across both of its parts.
/// Behaviour: server.events.windows-by-the-game
#[test]
fn an_events_window_of_the_games_day_holds_while_the_part_of_the_day_is_not_night() {
    let (mut h, b, me) = world(vec![Window::GameDay { night: false }]);
    short_days(&mut h);
    // Into the night first.
    while day_now(&h) {
        h.step_by(1.0);
    }
    h.run(4);
    assert!(
        !yalain_world::events::is_on(&h.server, "fair"),
        "off at night"
    );
    let from = h.bots[b].inbox.len();
    while !day_now(&h) {
        h.step_by(1.0);
    }
    h.run(4);
    assert!(yalain_world::events::is_on(&h.server, "fair"), "on by day");
    assert!(made(&h, b, from), "its object made as day comes");
    let e = h.server.players[&world_of(&h, me)]
        .play
        .effects
        .iter()
        .find(|e| e.state == BOOST)
        .copied()
        .expect("its effect");
    assert!(
        (45.0..=51.0).contains(&e.timeout),
        "to the end of both day parts, half a day: {}",
        e.timeout
    );
    let from = h.bots[b].inbox.len();
    while day_now(&h) {
        h.step_by(1.0);
    }
    h.run(4);
    assert!(
        !yalain_world::events::is_on(&h.server, "fair"),
        "off at nightfall"
    );
    assert!(forgotten(&h, b, from), "its object forgotten");
}

/// A window of the game's hours holds each game day from its start to its end (a 24-hour clock of
/// the game's day), into the next day when the end is not after the start; a window of the game's
/// night holds through the night's parts, across the day's turn. A world with no calendar keeps
/// game windows shut.
/// Behaviour: server.events.windows-by-the-game
#[test]
fn an_events_windows_of_the_games_hours_and_night_hold_by_the_games_day() {
    use yalain_content::events::GameNow;
    let parts = [(0.0, true), (0.25, false), (0.75, true)];
    let at = |through: f64| GameNow {
        through,
        day_length: 1000.0,
        parts: &parts,
    };
    let unix = 1_700_000_000;
    let late = Window::GameHours {
        from: 22 * 3600,
        until: 2 * 3600,
    };
    // 23:00 of the game's day: begun a game hour ago (of 1000 s / 24), three hours left.
    let (began, ends) = late.holding_game(unix, &at(23.0 / 24.0)).expect("on");
    assert!((began - (unix - 42)).abs() <= 1 && (ends - (unix + 125)).abs() <= 1);
    assert!(
        late.holding_game(unix, &at(1.0 / 24.0)).is_some(),
        "past midnight"
    );
    assert!(late.holding_game(unix, &at(0.5)).is_none(), "not at noon");
    let night = Window::GameDay { night: true };
    // Late in the evening: the night from three quarters to a quarter of the next day.
    assert_eq!(
        night.holding_game(unix, &at(0.9)),
        Some((unix - 150, unix + 350))
    );
    assert_eq!(
        night.holding_game(unix, &at(0.1)),
        Some((unix - 350, unix + 150))
    );
    assert_eq!(night.holding_game(unix, &at(0.5)), None, "day");
    assert_eq!(late.holding(unix), None, "no window of the host's clock");
    // No calendar: shut.
    let (h, _, _) = world(vec![Window::GameDay { night: false }]);
    assert!(!yalain_world::events::is_on(&h.server, "fair"));
}
