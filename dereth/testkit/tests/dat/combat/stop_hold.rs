use super::*;

// ---------------------------------------------------------------------------------------------
// combat.mode.a-change-asked-as-a-run-stops-waits-for-the-stop-to-play-out
//
// One real `Character` on the retail terrain, moved by the movement states the client itself sent
// in a recorded session, and asked for a stance change at three moments: in the frame a run stops,
// while running, and in the frame a turn stops.
//
// Each frame is the body's step and then the combat pass: the readiness read off the body, the
// player's ask (when there is one) and the per-frame retry of a parked change. The frames are
// thirty a second on a clock the scenario steps; nothing reads the wall clock.
// ---------------------------------------------------------------------------------------------

use dereth_client_model::combat::CombatMode;
use dereth_client_model::RecordingRequests;
use dereth_client_model::Request;
use dereth_client_net::client_session::testing::{Corpus, Direction};
use dereth_client_runtime::character::CharacterInput;
use dereth_primitives::LocalTime;
use dereth_protocol::movement::RawMotionState;

/// A recorded run stop: the client's movement state at this blob is standing, with run held,
/// and the one it sent before it was running forward.
const RUN_STOP_SESSION: &str = "long-movement-run";
const RUN_STOP_BLOB: usize = 1813;
/// A stance change the client sent while running forward.
const WHILE_RUNNING_SESSION: &str = "combat-mode-while-moving";
const WHILE_RUNNING_CHANGE_BLOB: usize = 181;
/// A stance change the client sent shortly after a turn in place stopped.
const TURN_STOP_SESSION: &str = "post-relog-attribute-training";
const TURN_STOP_CHANGE_BLOB: usize = 2743;

const GAME_ACTION: u32 = 0xF7B1;
const MOVE_TO_STATE: u32 = 0xF61C;
const CHANGE_COMBAT_MODE: u32 = 0x0053;
const HOLD_RUN: u32 = 2;
const WALK_FORWARD: u32 = 0x4500_0005;
const TURN_RIGHT: u32 = 0x6500_000D;
const TURN_LEFT: u32 = 0x6500_000E;
const NON_COMBAT_STYLE: u32 = 0x8000_003D;
const RUN_FORWARD: u32 = 0x4400_0007;
const READY: u32 = 0x4100_0003;
const FRAME: f64 = 1.0 / 30.0;

/// The game action a client-to-server blob carries, if it is one.
fn action(payload: &[u8]) -> Option<u32> {
    let word = |at: usize| {
        payload
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes(b.try_into().expect("four bytes")))
    };
    (word(0)? == GAME_ACTION).then(|| word(8)).flatten()
}

/// The client's movement states in `session` up to and including blob `upto`, newest last, and
/// the action of blob `upto` itself.
fn recorded_states(session: &str, upto: usize) -> (Vec<RawMotionState>, Option<u32>) {
    use dereth_protocol::Message as _;

    let corpus = Corpus::load(session)
        .expect("the locked corpus decodes")
        .expect("the corpus holds the recording");
    let mut states = Vec::new();
    let mut last = None;
    for b in corpus
        .blobs
        .iter()
        .filter(|b| b.idx <= upto && b.dir == Direction::ClientToServer)
    {
        let a = action(&b.payload);
        if b.idx == upto {
            last = a;
        }
        if a == Some(MOVE_TO_STATE) {
            let m = dereth_protocol::movement::MovementMoveToState::read(
                &mut dereth_protocol::archive::Reader::new(&b.payload[12..]),
            )
            .expect("the recorded movement state decodes");
            states.push(m.0.raw_motion_state);
        }
    }
    (states, last)
}

/// The keys a recorded movement state stands for. Run is the hold key; the command itself is the
/// walk, which the run key turns into a run.
fn input_of(s: &RawMotionState) -> CharacterInput {
    CharacterInput {
        forward: s.forward_command == Some(WALK_FORWARD),
        turn_right: s.turn_command == Some(TURN_RIGHT),
        turn_left: s.turn_command == Some(TURN_LEFT),
        run: s.current_holdkey == Some(HOLD_RUN),
        ..CharacterInput::default()
    }
}

/// The body, the combat model and the client's readiness reading, stepped one frame at a time.
struct Stance {
    body: dereth_client_runtime::character::Character,
    frame: u32,
    inter: dereth_client_runtime::interaction::Interaction,
    world: dereth_client_model::World,
    /// How many `Combat_ChangeCombatMode` each pass sent, by frame.
    sent: Vec<(u32, usize)>,
}

impl Stance {
    fn new() -> Self {
        let store = store();
        let (body, frame) = settled(&store);
        Self {
            body,
            frame,
            inter: dereth_client_runtime::interaction::Interaction::new(),
            world: world_in(CombatMode::NonCombat, true),
            sent: Vec::new(),
        }
    }

    fn now(&self) -> f64 {
        f64::from(self.frame) * FRAME
    }

    /// One frame: the body steps under `input`, then the combat pass reads it and retries a
    /// parked change. With `ask`, the player asks for melee in this pass, before the retry.
    fn frame(&mut self, input: CharacterInput, ask: bool) {
        self.frame += 1;
        self.body.input = input;
        self.body.update(LocalTime(self.now()));
        self.inter.note_player_physics(Some(&self.body));
        let mut out = RecordingRequests::default();
        if ask {
            let ready = self.inter.ready_for_mode_change(&self.world);
            self.world
                .set_combat_mode(
                    &mut out,
                    &mut dereth_client_model::NullSink,
                    CombatMode::Melee,
                    true,
                    ready,
                    false,
                )
                .expect("melee is open to a player holding nothing");
        }
        let ready = self.inter.ready_for_mode_change(&self.world);
        let _ = self.world.combat_use_time_with_mode_change(
            &mut out,
            &mut dereth_client_model::NullSink,
            ready,
            |_, _| {},
        );
        let changes = out
            .0
            .iter()
            .filter(|r| matches!(r, Request::ChangeCombatMode(c) if c.combat_mode == CombatMode::Melee.raw()))
            .count();
        self.sent.push((self.frame, changes));
    }

    fn frames(&mut self, input: CharacterInput, n: u32) {
        for _ in 0..n {
            self.frame(input, false);
        }
    }

    /// The frame of every pass that sent the change.
    fn sent_at(&self) -> Vec<u32> {
        self.sent
            .iter()
            .filter(|(_, n)| *n > 0)
            .map(|(f, _)| *f)
            .collect()
    }

    fn pending(&self) -> bool {
        self.body.driver().movement.motions_pending()
    }

    /// How long the body's stop from a run plays: the run-to-standing transition its own motion
    /// table holds, at its own frame rate.
    fn run_stop_seconds(&self) -> f64 {
        let d = self.body.driver();
        let table = d.motion_table.table().expect("the body has a motion table");
        let key = (NON_COMBAT_STYLE << 16) | (RUN_FORWARD & 0xFF_FFFF);
        let link = table
            .data()
            .links
            .get(&key)
            .and_then(|to| to.get(&READY))
            .expect("the table has a transition from a run to standing");
        link.anims
            .iter()
            .map(|a| {
                let frames = d
                    .assets
                    .animation(a.anim_id)
                    .expect("the transition's animation is in the dats")
                    .num_frames;
                f64::from(frames) / f64::from(a.framerate)
            })
            .sum()
    }
}

/// Asked in the frame a run stops, the change waits for the stop to play out, then goes on the
/// next pass.
pub(super) fn a_change_asked_as_a_run_stops_waits_for_the_stop() {
    let (states, _) = recorded_states(RUN_STOP_SESSION, RUN_STOP_BLOB);
    let [.., running, stopped] = states.as_slice() else {
        panic!("the recording has a run and its stop");
    };
    let (running, stopped) = (input_of(running), input_of(stopped));
    assert!(
        running.forward && running.run && !stopped.forward && stopped.run,
        "the recorded pair is a run forward and then standing with run held: {running:?} {stopped:?}"
    );

    let mut s = Stance::new();
    s.frames(running, 90);
    let running_settled = !s.pending();
    let before_stop = s.now();
    let link = s.run_stop_seconds();

    s.frame(stopped, true);
    let parked_in_the_stop_frame = s.sent_at().is_empty()
        && s.world.combat.pending_combat_mode == CombatMode::Melee
        && s.world.combat.combat_mode == CombatMode::NonCombat;
    // Step until the change goes; the bound only guards against a change that never does.
    let mut last_parked = None;
    for _ in 0..90 {
        if !s.sent_at().is_empty() {
            break;
        }
        last_parked = Some((s.frame, s.now(), s.pending()));
        s.frame(stopped, false);
    }
    let sent = s.sent_at();
    let sent_at = s.now();

    // The pass before the change still had the stop playing, and the change went on the very next
    // pass, the first at which the stop's transition had played out from where it began.
    let held_while_the_stop_plays = last_parked
        .is_some_and(|(_, parked_at, pending)| pending && parked_at - before_stop < link);
    let sent_on_the_next_pass = last_parked.is_some_and(|(parked_frame, _, _)| {
        sent == [parked_frame + 1]
            && sent == [s.frame]
            && (sent_at - before_stop - link).abs() < 1e-9
            && !s.pending()
    });
    let changed = s.world.combat.combat_mode == CombatMode::Melee
        && s.world.combat.pending_combat_mode == CombatMode::Undef;

    let mut c = HeadlessClient::model();
    c.assert_behaviour(
        "combat.mode.a-change-asked-as-a-run-stops-waits-for-the-stop-to-play-out",
        move |_| {
            running_settled
                && parked_in_the_stop_frame
                && held_while_the_stop_plays
                && sent_on_the_next_pass
                && changed
        },
    );
}

/// Asked while running, the change goes out in the pass it is asked.
pub(super) fn a_change_asked_while_running_goes_at_once() {
    let (states, last) = recorded_states(WHILE_RUNNING_SESSION, WHILE_RUNNING_CHANGE_BLOB);
    assert_eq!(
        last,
        Some(CHANGE_COMBAT_MODE),
        "the blob is the recorded change"
    );
    let running = input_of(states.last().expect("a movement state before the change"));
    assert!(
        running.forward && running.run,
        "the recorded change was sent while running: {running:?}"
    );

    let mut s = Stance::new();
    s.frames(running, 90);
    let moving = s
        .body
        .driver()
        .movement
        .interp
        .interpreted_state
        .forward_command
        .0
        == RUN_FORWARD;
    s.frame(running, true);
    let sent_in_the_asking_pass = s.sent_at() == [s.frame];

    let mut c = HeadlessClient::model();
    c.assert_behaviour(
        "combat.mode.a-change-asked-as-a-run-stops-waits-for-the-stop-to-play-out",
        move |_| moving && sent_in_the_asking_pass,
    );
}

/// Asked in the frame a turn in place stops, the change goes out at once: a turn has no
/// transition to play out.
pub(super) fn a_change_asked_as_a_turn_stops_goes_at_once() {
    let (states, last) = recorded_states(TURN_STOP_SESSION, TURN_STOP_CHANGE_BLOB);
    assert_eq!(
        last,
        Some(CHANGE_COMBAT_MODE),
        "the blob is the recorded change"
    );
    let [.., turning, stopped] = states.as_slice() else {
        panic!("the recording has a turn and its stop before the change");
    };
    let (turning, stopped) = (input_of(turning), input_of(stopped));
    assert!(
        (turning.turn_right || turning.turn_left)
            && !turning.forward
            && !(stopped.turn_right || stopped.turn_left || stopped.forward),
        "the recorded pair is a turn in place and then standing: {turning:?} {stopped:?}"
    );

    let mut s = Stance::new();
    s.frames(turning, 30);
    s.frame(stopped, true);
    let sent_in_the_asking_pass = s.sent_at() == [s.frame];

    let mut c = HeadlessClient::model();
    c.assert_behaviour(
        "combat.mode.a-change-asked-as-a-run-stops-waits-for-the-stop-to-play-out",
        move |_| sent_in_the_asking_pass,
    );
}
