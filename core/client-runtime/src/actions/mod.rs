//! The action seam: how the runtime is told what the player is doing.
//!
//! The runtime takes **actions**, never device events. An `Action` is an id from the retail
//! action list with a phase (it began, repeated or ended) and an extent; a front end that owns a
//! keyboard turns key presses into them, a script or a bot builds them directly, and the handlers
//! below cannot tell the two apart. The vocabulary itself -- `ActionId`, `ActionPhase`,
//! `Action`, the name table -- is the shared contract's ([`dereth_client_contract::actions`]), so
//! a device pipeline that may not depend on the runtime can still produce them.
//!
//! Requests that are not an action on/off -- a chat line, "use this object" -- go in through the
//! interaction layer's request queue (`App::submit_requests`). The camera's mouse-look hold and
//! pointer motion go in through `App::mouse_look_button` and `App::cursor_moved`.
//!
//! # One frame's life of an action
//!
//! The client offers each action to one handler list, once. The list is split across the frame:
//! the front end's UI takes first refusal, then the movement interpreter and the camera controller
//! ([`crate::app::App`]'s input-action step), then the interaction layer's combat, selection and
//! UI-command arms. Each stage takes the queue and puts back what it declined, and whatever is
//! still in the queue when the next frame's UI step begins has been offered to every stage and
//! wanted by none: it is dropped and counted (`ActionStats::expired`), because an action the
//! client did not want is simply gone -- it is never offered again.

pub use dereth_client_contract::actions::{names, ui, Action, ActionId, ActionPhase};

/// The camera controller's action handler, mouse look and its preferences.
pub mod camera;
/// The emote actions' motion commands.
pub mod emote;
/// The movement interpreter's action handler and its three command lists.
pub mod movement;

/// What the queue has seen, with denominators.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ActionStats {
    /// Actions handed to the queue, from a front end or injected.
    pub submitted: u64,
    /// Actions still in the queue when a new frame began: offered to every stage and claimed by
    /// none, and therefore dropped.
    pub expired: u64,
}

/// The actions of the current frame, in dispatch order.
#[derive(Debug, Default)]
pub struct ActionQueue {
    /// This frame's actions, less what the stages so far have consumed.
    events: Vec<Action>,
    /// Actions injected since the last frame began, spliced in after that frame's expiry sweep.
    injected: Vec<Action>,
    /// The client's own steering of the character since the movement stage last took it.
    steered: Vec<Steer>,
    /// The movement controls the client's own steering holds down now, in the order pressed.
    steered_held: Vec<ActionId>,
    /// The client's own steering of the character, in order, kept while asked
    /// ([`Self::keep_journal`]).
    journal: Option<Vec<Steering>>,
    stats: ActionStats,
}

/// One piece of the client's own steering of the character, as a record of its movement keeps it
/// ([`ActionQueue::keep_journal`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Steering {
    /// An action offered as the game's own movement: a control pressed or let go.
    Action(Action),
    /// The run lock wanted on or off.
    RunLock(bool),
    /// A turn in place to a heading, in degrees clockwise from north.
    Face(f32),
    /// A jump being charged, put down without a leap.
    PutDownJump,
    /// One of the camera's controls, by its action, pressed or let go.
    Camera(ActionId, bool),
}

/// One piece of the client's own steering of the character, as the movement stage takes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Steer {
    /// An action, offered as the game's own movement.
    Action(Action),
    /// The run lock wanted on or off. The movement stage turns the lock over only when it is not
    /// already so as it reaches this, so asking twice for the same state leaves it in that state.
    RunLock(bool),
}

/// Whether `id` is a movement control held down for as long as it acts (a step, a turn, the walk
/// key), not one that acts once or toggles (a jump, the run lock).
fn held_control(id: ActionId) -> bool {
    use dereth_client_contract::actions::movement as m;
    matches!(
        id,
        m::MOVE_FORWARD
            | m::MOVE_BACKWARD
            | m::STRAFE_RIGHT
            | m::STRAFE_LEFT
            | m::TURN_RIGHT
            | m::TURN_LEFT
            | m::TOGGLE_RUN_WALK
    )
}

/// Whether `a` moves the character: a movement key or button pressed or released, the run lock, a
/// jump. A held key's repeat is not a new movement.
#[must_use]
pub fn is_movement(a: &Action) -> bool {
    use dereth_client_contract::actions::movement as m;
    matches!(
        a.id,
        m::MOVE_FORWARD
            | m::MOVE_BACKWARD
            | m::STOP_MOVING
            | m::STRAFE_RIGHT
            | m::STRAFE_LEFT
            | m::TURN_RIGHT
            | m::TURN_LEFT
            | m::AUTORUN
            | m::JUMP
            | m::READY
            | m::SIT
            | m::CROUCH
            | m::LAY_DOWN
            | m::TOGGLE_RUN_WALK
    ) && a.phase != ActionPhase::Repeat
}

impl ActionQueue {
    /// The start of a frame's action step: drop what the last frame left unclaimed, then take in
    /// what was injected since.
    pub fn begin_frame(&mut self) {
        let expired = self.events.len() as u64;
        if expired != 0 {
            self.stats.expired += expired;
            self.events.clear();
        }
        self.events.append(&mut self.injected);
    }

    /// This frame's actions, as a front end hands them on after its own first refusal.
    pub fn submit(&mut self, actions: impl IntoIterator<Item = Action>) {
        let before = self.events.len();
        self.events.extend(actions);
        self.stats.submitted += (self.events.len() - before) as u64;
    }

    /// An action for the **next** frame: it is spliced in after that frame's expiry sweep, so it is
    /// offered exactly once and then expires like any other. This is how a script or a test that
    /// has no device behind it acts.
    pub fn inject(&mut self, action: Action) {
        self.stats.submitted += 1;
        self.injected.push(action);
    }

    /// An action of the client's own steering of the character (a journey's keys, a frame hook's
    /// run lock), offered to the movement stage the next time it runs, ahead of the player's own
    /// actions and as the game's own movement whatever an interface makes of the player's keys.
    /// It is kept apart from the player's: [`Self::player_movement`] never sees it.
    pub fn steer(&mut self, action: Action) {
        self.stats.submitted += 1;
        self.note_steering(Steering::Action(action));
        if held_control(action.id) {
            self.steered_held.retain(|id| *id != action.id);
            if action.phase == ActionPhase::Begin {
                self.steered_held.push(action.id);
            }
        }
        self.steered.push(Steer::Action(action));
    }

    /// The run lock on or off, for the client's own steering (a frame hook's): a wanted state,
    /// not a turn of the lock. Only the latest ask since the movement stage last took the
    /// steering stands, in its place among the other steering.
    pub fn steer_run_lock(&mut self, on: bool) {
        self.stats.submitted += 1;
        self.note_steering(Steering::RunLock(on));
        self.steered.retain(|s| !matches!(s, Steer::RunLock(_)));
        self.steered.push(Steer::RunLock(on));
    }

    /// Keep a record of the client's own steering of the character from now on (`true`), or no
    /// longer (`false`).
    pub fn keep_journal(&mut self, on: bool) {
        self.journal = on.then(Vec::new);
    }

    /// The client's own steering since the record was last taken, in order; none while no record
    /// is kept.
    pub fn take_journal(&mut self) -> Vec<Steering> {
        self.journal
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }

    /// A piece of the client's own steering that does not pass through the queue (a turn in
    /// place, a jump put down, the camera's controls), into the record.
    pub fn note_steering(&mut self, steering: Steering) {
        if let Some(j) = self.journal.as_mut() {
            j.push(steering);
        }
    }

    /// The movement controls the client's own steering holds down now, in the order pressed.
    #[must_use]
    pub fn steered_held(&self) -> &[ActionId] {
        &self.steered_held
    }

    /// Press again each movement control the client's own steering holds: the window's focus
    /// loss drops every keyboard command, the client's own with the player's, and a journey or
    /// a plugin that holds a control has not let go of it.
    pub fn steer_held_again(&mut self) {
        for id in self.steered_held.clone() {
            self.stats.submitted += 1;
            self.steered.push(Steer::Action(Action::begin(id)));
        }
    }

    /// Take the client's own steering since the movement stage last took it.
    pub fn take_steered(&mut self) -> Vec<Steer> {
        std::mem::take(&mut self.steered)
    }

    /// Take the queue, for a stage to offer each action to its handlers.
    pub fn take(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.events)
    }

    /// Hand back what a stage declined, for the stages after it.
    pub fn put_back(&mut self, mut declined: Vec<Action>) {
        // Anything that arrived meanwhile is newer and stays newer.
        declined.append(&mut self.events);
        self.events = declined;
    }

    /// The actions the current frame still holds.
    #[must_use]
    pub fn pending(&self) -> &[Action] {
        &self.events
    }

    /// Whether the actions waiting to be offered (this frame's from a front end, and those
    /// injected since the last frame began) move the character ([`is_movement`]). The client's
    /// own steering ([`Self::steer`]) is kept apart: what this sees is the player's.
    #[must_use]
    pub fn player_movement(&self) -> bool {
        self.events.iter().chain(&self.injected).any(is_movement)
    }

    /// The counters.
    #[must_use]
    pub const fn stats(&self) -> ActionStats {
        self.stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORWARD: ActionId = ActionId(0x29);
    const JUMP: ActionId = ActionId(0x31);

    #[test]
    fn a_movement_key_pressed_or_released_is_player_movement_and_a_camera_key_or_a_repeat_is_not() {
        let mut q = ActionQueue::default();
        assert!(!q.player_movement());
        q.submit([Action::begin(ActionId(0x35)), Action::repeat(FORWARD, 1)]);
        assert!(!q.player_movement(), "a camera key and a held key's repeat");
        q.submit([Action::end(FORWARD)]);
        assert!(q.player_movement(), "a movement key released");
        let mut q = ActionQueue::default();
        q.inject(Action::begin(JUMP));
        assert!(q.player_movement(), "an injected jump, not yet offered");
        q.begin_frame();
        let _ = q.take();
        assert!(!q.player_movement(), "offered and taken: gone");
    }

    #[test]
    fn the_controls_the_clients_steering_holds_are_pressed_again_and_no_others() {
        use dereth_client_contract::actions::movement as m;
        let mut q = ActionQueue::default();
        q.steer(Action::begin(FORWARD));
        q.steer(Action::begin(m::TURN_LEFT));
        q.steer(Action::end(m::TURN_LEFT));
        q.steer(Action::begin(m::AUTORUN));
        q.steer(Action::begin(JUMP));
        let _ = q.take_steered();
        q.steer_held_again();
        assert_eq!(q.take_steered(), [Steer::Action(Action::begin(FORWARD))]);
        q.steer(Action::end(FORWARD));
        let _ = q.take_steered();
        q.steer_held_again();
        assert!(q.take_steered().is_empty());
    }

    /// Behaviour: plugins.nav.a-move-chained-on-arrival-keeps-the-run-lock
    #[test]
    fn only_the_latest_run_lock_asked_by_the_clients_steering_stands_in_its_place() {
        let mut q = ActionQueue::default();
        q.steer_run_lock(true);
        q.steer(Action::begin(FORWARD));
        q.steer_run_lock(true);
        assert_eq!(
            q.take_steered(),
            [Steer::Action(Action::begin(FORWARD)), Steer::RunLock(true)],
            "two asks for the same state are one"
        );
        q.steer_run_lock(true);
        q.steer_run_lock(false);
        assert_eq!(
            q.take_steered(),
            [Steer::RunLock(false)],
            "the later ask wins"
        );
    }

    #[test]
    fn the_clients_own_steering_is_kept_apart_from_the_players_and_is_not_player_movement() {
        let mut q = ActionQueue::default();
        q.steer(Action::begin(FORWARD));
        assert!(!q.player_movement(), "the client's own steering");
        q.begin_frame();
        assert!(q.take().is_empty(), "not among the player's actions");
        assert_eq!(q.take_steered(), [Steer::Action(Action::begin(FORWARD))]);
        assert!(q.take_steered().is_empty());
    }

    #[test]
    fn an_unclaimed_action_is_offered_for_one_frame_and_then_counted_as_expired() {
        let mut q = ActionQueue::default();
        q.begin_frame();
        q.submit([Action::begin(FORWARD)]);
        let offered = q.take();
        assert_eq!(offered.len(), 1);
        q.put_back(offered);
        q.begin_frame();
        assert!(q.pending().is_empty(), "nothing is re-offered");
        assert_eq!(q.stats().expired, 1);
        assert_eq!(q.stats().submitted, 1);
    }

    #[test]
    fn an_injected_action_arrives_after_the_next_sweep_and_before_that_frames_submissions() {
        let mut q = ActionQueue::default();
        q.begin_frame();
        q.inject(Action::begin(JUMP));
        assert!(q.pending().is_empty(), "not this frame");
        q.begin_frame();
        q.submit([Action::begin(FORWARD)]);
        let ids: Vec<ActionId> = q.take().iter().map(|a| a.id).collect();
        assert_eq!(ids, [JUMP, FORWARD]);
        assert_eq!(q.stats().expired, 0);
    }

    #[test]
    fn a_put_back_keeps_the_declined_ahead_of_anything_newer() {
        let mut q = ActionQueue::default();
        q.submit([Action::begin(FORWARD)]);
        let taken = q.take();
        q.submit([Action::end(FORWARD)]);
        q.put_back(taken);
        let phases: Vec<ActionPhase> = q.take().iter().map(|a| a.phase).collect();
        assert_eq!(phases, [ActionPhase::Begin, ActionPhase::End]);
    }
}
