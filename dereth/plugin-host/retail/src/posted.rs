//! A test's mouse messages posted to the client's own game window (the test socket's `post`), so
//! that the client itself carries a drag as a player's: the messages arrive through the window's
//! queue into the host's own handling of the window, as the player's do, and on to the client.
//!
//! - **Mouse messages only:** a move, the left button down and the left button up. Nothing of the
//!   keyboard, ever.
//! - **Short:** at most [`MOST`] messages, at most one down, and a down always followed by an up:
//!   one the request leaves out is added at its last place, and one is posted after a failure too.
//! - **One a frame** ([`Posting`]): the client reads the pointer once a frame, so each message is
//!   posted at a frame of its own, as a player's hand moves.
//! - **A drag's up rests first:** an up after a move with the button held waits [`REST_BEFORE_UP`]
//!   for the pointer to rest where it was moved, as a player's hand does before letting go.
//! - **A press held open** (`"hold"`) waits up to [`HOLD_OPEN`] from its down for the request that
//!   goes on with it (`"continue"`: moves and its up), so a test can look at what the press took
//!   before it lets go; with none, it is let go by itself where it was.
//! - **The client's own window only**, in its own process, checked before each message (the
//!   window's side, in the 32-bit host).
//! - **Told:** each message in the host's log, with its window and place; and the window's capture
//!   a few frames after, which the client takes for a press and must have let go.

use serde_json::Value;

/// The most messages one request posts.
pub const MOST: usize = 64;

/// What a posted message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The pointer moved.
    Move,
    /// The left button went down.
    Down,
    /// The left button went up.
    Up,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Move => "move",
            Self::Down => "down",
            Self::Up => "up",
        }
    }
}

/// One message to post: what it is, and where, in the pixels the client draws in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Posted {
    pub kind: Kind,
    pub x: f32,
    pub y: f32,
}

/// How long, in seconds from its down, a held press waits for the request that goes on with it
/// before it is let go by itself: time for a test to read what the press took and answer, well
/// inside [`LONGEST_PRESS`]. A count of frames was too short: at a few hundred frames a second it
/// let go before the test's answer came.
pub const HOLD_OPEN: f64 = 0.7;

/// How long, in seconds, a drag's pointer rests where its last move put it before the up lets go
/// there: as a player's hand does, long enough for the client to take the place under it for the
/// drop's target.
pub const REST_BEFORE_UP: f64 = 0.15;

/// A request's messages, and whether it holds its press open for the next request (`"hold"`) or
/// goes on with one held open (`"continue"`).
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub messages: Vec<Posted>,
    pub hold: bool,
    pub continues: bool,
}

/// The messages a request asks for (`{"events": [{"kind": "move" | "down" | "up", "x", "y"}]}`),
/// with `"hold": true` keeping its down's press open for the request that goes on with it, and
/// `"continue": true` going on with such a press: moves and its up, no down.
///
/// # Errors
/// No messages, too many, a kind that is not a mouse move or the left button, a place missing, more
/// than one down, an up with no down before it, a held request with no down, or a continuing one
/// with one or without its up.
pub fn plan(req: &Value) -> Result<Plan, String> {
    let hold = req.get("hold").and_then(Value::as_bool).unwrap_or(false);
    let continues = req
        .get("continue")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if hold && continues {
        return Err("a request holds its press or goes on with one, not both".to_owned());
    }
    let events = req
        .get("events")
        .and_then(Value::as_array)
        .filter(|e| !e.is_empty())
        .ok_or("post needs events: a list of moves, a left down and a left up")?;
    if events.len() > MOST {
        return Err(format!("post takes at most {MOST} events"));
    }
    let mut out: Vec<Posted> = Vec::with_capacity(events.len() + 1);
    let mut downs = 0;
    let mut held = continues;
    for e in events {
        let kind = match e.get("kind").and_then(Value::as_str) {
            Some("move") => Kind::Move,
            Some("down") => Kind::Down,
            Some("up") => Kind::Up,
            other => {
                return Err(format!(
                    "post posts only a move, a left down and a left up, not {}",
                    other.unwrap_or("an event of no kind")
                ))
            }
        };
        #[allow(clippy::cast_possible_truncation)] // a place on the screen
        let at = |k: &str| e.get(k).and_then(Value::as_f64).map(|v| v as f32);
        let (Some(x), Some(y)) = (at("x"), at("y")) else {
            return Err("each event needs its x and y".to_owned());
        };
        match kind {
            Kind::Down if continues => {
                return Err("a request going on with a held press has no down".to_owned())
            }
            Kind::Down => {
                downs += 1;
                if downs > 1 {
                    return Err("post takes one left down at most".to_owned());
                }
                held = true;
            }
            Kind::Up if !held => return Err("an up needs a down before it".to_owned()),
            Kind::Up => held = false,
            Kind::Move => {}
        }
        out.push(Posted { kind, x, y });
    }
    if hold && !held {
        return Err("a request that holds its press needs its down".to_owned());
    }
    if continues && held {
        return Err("a request going on with a held press ends with its up".to_owned());
    }
    // A down is always let go: at the last place, where the request left out its up (but for one
    // that holds it open, which its continuation or the watch lets go).
    if held && !hold {
        let last = out[out.len() - 1];
        out.push(Posted {
            kind: Kind::Up,
            ..last
        });
    }
    Ok(Plan {
        messages: out,
        hold,
        continues,
    })
}

/// A plan being posted, one message a frame: the client reads the pointer once a frame (where the
/// last move put it, and whether a button is held then), so a drag is only a drag to it when its
/// down, each move and its up come in frames of their own.
#[derive(Debug, Clone, Default)]
pub struct Posting {
    left: std::collections::VecDeque<Posted>,
    held: bool,
    last: Option<Posted>,
    /// When the down was posted, in seconds on the frame's clock.
    down_at: Option<f64>,
    /// When the last move was posted while the button was held.
    moved_at: Option<f64>,
    /// The press is held open for the request that goes on with it.
    open: bool,
}

/// The longest a posted press may hold the button, in seconds from its down's post to its up's:
/// the client holds the pointer meanwhile.
pub const LONGEST_PRESS: f64 = 1.0;

impl Posting {
    /// `plan`, to be posted from the next step on.
    #[must_use]
    pub fn new(plan: Vec<Posted>) -> Self {
        Self {
            left: plan.into(),
            ..Self::default()
        }
    }

    /// `plan`, its press held open for the request that goes on with it.
    #[must_use]
    pub fn held_open(plan: Vec<Posted>) -> Self {
        Self {
            open: true,
            ..Self::new(plan)
        }
    }

    /// Whether this posting's press is held open, waiting for the request that goes on with it.
    #[must_use]
    pub fn waiting_to_go_on(&self) -> bool {
        self.open && self.held && self.left.is_empty()
    }

    /// Go on with the press held open: `plan`'s moves and its up.
    pub fn go_on(&mut self, plan: Vec<Posted>) {
        self.open = false;
        self.left.extend(plan);
    }

    /// Whether every message is posted and no press is held open.
    #[must_use]
    pub fn done(&self) -> bool {
        self.left.is_empty() && !(self.open && self.held)
    }

    /// How long the press held the button, from its down's post to its up's at `now`, for the
    /// log; past [`LONGEST_PRESS`] it says so.
    fn press_held(&mut self, now: f64) -> Option<String> {
        let held = (now - self.down_at.take()?).max(0.0);
        Some(format!(
            "post: the press held the button {:.0} ms{}",
            held * 1000.0,
            if held > LONGEST_PRESS {
                ", PAST THE LONGEST A PRESS MAY HOLD IT"
            } else {
                ""
            }
        ))
    }

    /// Post the next message through `post` (given it and whether the left button is down after
    /// it), at `now`, seconds on the frame's clock. One that fails ends the rest, but for an up
    /// after a down, posted at once at the last place reached. Answers the host's log lines.
    pub fn step(
        &mut self,
        post: &mut dyn FnMut(&Posted, bool) -> Result<String, String>,
        now: f64,
    ) -> Vec<String> {
        let mut told = Vec::new();
        // An up after a drag's move waits for the pointer to rest there.
        if self.held
            && self.left.front().is_some_and(|p| p.kind == Kind::Up)
            && self.moved_at.is_some_and(|at| now - at < REST_BEFORE_UP)
        {
            return told;
        }
        let Some(p) = self.left.pop_front() else {
            // A press held open that nothing went on with is let go by itself, where it was.
            if self.open && self.held && self.down_at.is_none_or(|at| now - at >= HOLD_OPEN) {
                self.open = false;
                let at = self.last.unwrap_or(Posted {
                    kind: Kind::Up,
                    x: 0.0,
                    y: 0.0,
                });
                let up = Posted {
                    kind: Kind::Up,
                    ..at
                };
                told.push(match post(&up, false) {
                    Ok(said) => {
                        format!("post: up by itself, nothing went on with the press {said}")
                    }
                    Err(why) => format!("post: up by itself NOT POSTED: {why}"),
                });
                told.extend(self.press_held(now));
                self.held = false;
            }
            return told;
        };
        let down_after = match p.kind {
            Kind::Down => true,
            Kind::Up => false,
            Kind::Move => self.held,
        };
        match post(&p, down_after) {
            Ok(said) => {
                told.push(format!("post: {} {said}", p.kind.name()));
                match p.kind {
                    Kind::Down => {
                        self.down_at = Some(now);
                        self.moved_at = None;
                    }
                    Kind::Up => {
                        told.extend(self.press_held(now));
                        self.moved_at = None;
                    }
                    Kind::Move => {
                        if self.held {
                            self.moved_at = Some(now);
                        }
                    }
                }
                self.held = down_after;
                self.last = Some(p);
            }
            Err(why) => {
                told.push(format!("post: {} not posted: {why}", p.kind.name()));
                self.left.clear();
                self.open = false;
                if self.held {
                    let at = self.last.unwrap_or(p);
                    let up = Posted {
                        kind: Kind::Up,
                        ..at
                    };
                    told.push(match post(&up, false) {
                        Ok(said) => format!("post: up after the failure {said}"),
                        Err(why) => format!("post: up after the failure NOT POSTED: {why}"),
                    });
                    told.extend(self.press_held(now));
                    self.held = false;
                }
            }
        }
        told
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (a test's own input, for the live checks; its rules pinned here).
    use super::{plan, Kind, Posted, Posting};
    use serde_json::json;

    #[test]
    fn only_moves_and_the_left_buttons_down_and_up_are_posted() {
        for kind in ["key", "char", "right", "wheel", "keydown"] {
            let e = plan(&json!({ "events": [{ "kind": kind, "x": 1, "y": 2 }] })).expect_err(kind);
            assert!(e.contains("only a move, a left down and a left up"), "{e}");
        }
        assert!(plan(&json!({ "events": [] })).is_err());
        assert!(plan(&json!({ "events": [{ "kind": "move", "x": 1 }] })).is_err());
        let many: Vec<_> = (0..65)
            .map(|_| json!({ "kind": "move", "x": 1, "y": 1 }))
            .collect();
        assert!(plan(&json!({ "events": many })).is_err());
        let two = json!({ "events": [
            { "kind": "down", "x": 1, "y": 1 }, { "kind": "up", "x": 1, "y": 1 },
            { "kind": "down", "x": 1, "y": 1 }, { "kind": "up", "x": 1, "y": 1 }] });
        assert!(plan(&two).is_err(), "one down at most");
        assert!(plan(&json!({ "events": [{ "kind": "up", "x": 1, "y": 1 }] })).is_err());
    }

    #[test]
    fn a_down_is_always_followed_by_an_up() {
        let p = plan(&json!({ "events": [
            { "kind": "move", "x": 10, "y": 10 },
            { "kind": "down", "x": 10, "y": 10 },
            { "kind": "move", "x": 50, "y": 60 }] }))
        .expect("a plan")
        .messages;
        assert_eq!(
            p.last(),
            Some(&Posted {
                kind: Kind::Up,
                x: 50.0,
                y: 60.0
            })
        );
    }

    #[test]
    fn a_failure_after_the_down_still_posts_the_up() {
        let p = plan(&json!({ "events": [
            { "kind": "down", "x": 10, "y": 10 },
            { "kind": "move", "x": 20, "y": 20 },
            { "kind": "move", "x": 30, "y": 30 },
            { "kind": "up", "x": 30, "y": 30 }] }))
        .expect("a plan")
        .messages;
        let mut sent = Vec::new();
        let mut posting = Posting::new(p);
        let mut told = Vec::new();
        let mut steps = 0;
        while !posting.done() {
            steps += 1;
            told.extend(posting.step(
                &mut |m, down| {
                    if m.kind == Kind::Move && m.x > 25.0 {
                        return Err("the window is gone".to_owned());
                    }
                    sent.push((m.kind, m.x, down));
                    Ok(format!("at {},{}", m.x, m.y))
                },
                f64::from(steps) * 0.01,
            ));
        }
        assert_eq!(
            steps, 3,
            "one message a step, the up after the failure with it"
        );
        assert_eq!(
            sent,
            [
                (Kind::Down, 10.0, true),
                (Kind::Move, 20.0, true),
                (Kind::Up, 20.0, false)
            ]
        );
        assert!(
            told.iter()
                .any(|l| l.starts_with("post: up after the failure ")),
            "{told:?}"
        );
    }

    #[test]
    fn a_drags_up_waits_for_the_pointer_to_rest_where_it_was_moved() {
        let p = plan(&json!({ "events": [
            { "kind": "move", "x": 10, "y": 10 },
            { "kind": "down", "x": 10, "y": 10 },
            { "kind": "move", "x": 20, "y": 20 },
            { "kind": "move", "x": 90, "y": 90 },
            { "kind": "up", "x": 90, "y": 90 }] }))
        .expect("a plan")
        .messages;
        let mut posting = Posting::new(p);
        let mut at = Vec::new();
        let mut t = 0.0;
        while !posting.done() {
            t += 0.004;
            let now = t;
            posting.step(
                &mut |m, _| {
                    at.push((m.kind, m.x, now));
                    Ok(String::new())
                },
                now,
            );
        }
        let kinds: Vec<Kind> = at.iter().map(|a| a.0).collect();
        assert_eq!(
            kinds,
            [Kind::Move, Kind::Down, Kind::Move, Kind::Move, Kind::Up]
        );
        let (moved, up) = (at[3].2, at[4].2);
        assert!(
            up - moved >= super::REST_BEFORE_UP,
            "the up came {:.3} s after the last move",
            up - moved
        );
        assert!(
            up - at[1].2 < super::LONGEST_PRESS,
            "the press held too long"
        );
    }

    #[test]
    fn a_held_press_goes_on_with_the_next_request_or_is_let_go_by_itself() {
        let held = plan(&json!({ "hold": true, "events": [
            { "kind": "down", "x": 10, "y": 10 },
            { "kind": "move", "x": 20, "y": 20 }] }))
        .expect("a held plan");
        assert!(held.hold && !held.messages.iter().any(|m| m.kind == Kind::Up));
        assert!(
            plan(&json!({ "hold": true, "events": [{ "kind": "move", "x": 1, "y": 1 }] })).is_err()
        );
        let going_on = plan(&json!({ "continue": true, "events": [
            { "kind": "move", "x": 90, "y": 90 },
            { "kind": "up", "x": 90, "y": 90 }] }))
        .expect("a continuing plan");
        assert!(
            plan(&json!({ "continue": true, "events": [{ "kind": "down", "x": 1, "y": 1 }] }))
                .is_err()
        );
        assert!(
            plan(&json!({ "continue": true, "events": [{ "kind": "move", "x": 1, "y": 1 }] }))
                .is_err()
        );
        let mut sent = Vec::new();
        let mut post = |m: &Posted, down: bool| -> Result<String, String> {
            sent.push((m.kind, m.x, down));
            Ok(String::new())
        };
        // Frames at 4 ms each, as a client at 250 frames a second runs them.
        let mut t = 0.0;
        let mut frame =
            |p: &mut Posting, post: &mut dyn FnMut(&Posted, bool) -> Result<String, String>| {
                t += 0.004;
                p.step(post, t)
            };
        // Gone on with, after a test's answer that took longer than many frames: its moves and
        // up after the held ones.
        let mut p = Posting::held_open(held.messages.clone());
        frame(&mut p, &mut post);
        frame(&mut p, &mut post);
        for _ in 0..100 {
            frame(&mut p, &mut post);
            assert!(p.waiting_to_go_on() && !p.done(), "still held 0.4 s on");
        }
        p.go_on(going_on.messages);
        let mut told = Vec::new();
        while !p.done() {
            told.extend(frame(&mut p, &mut post));
        }
        assert!(!told.iter().any(|l| l.contains("by itself")), "{told:?}");
        // Not gone on with: let go by itself where it was, once held open for HOLD_OPEN, inside
        // the longest a press may hold the button.
        let mut q = Posting::held_open(held.messages);
        let mut told = Vec::new();
        while !q.done() {
            told.extend(frame(&mut q, &mut post));
        }
        assert!(
            told.iter().any(|l| l.starts_with("post: up by itself")),
            "{told:?}"
        );
        let held_ms: f64 = told
            .iter()
            .find_map(|l| l.strip_prefix("post: the press held the button "))
            .and_then(|l| l.strip_suffix(" ms"))
            .and_then(|n| n.parse().ok())
            .expect("how long it held the button, within the longest");
        assert!(
            (super::HOLD_OPEN * 1000.0..super::LONGEST_PRESS * 1000.0).contains(&held_ms),
            "{held_ms}"
        );
        assert_eq!(
            sent,
            [
                (Kind::Down, 10.0, true),
                (Kind::Move, 20.0, true),
                (Kind::Move, 90.0, true),
                (Kind::Up, 90.0, false),
                (Kind::Down, 10.0, true),
                (Kind::Move, 20.0, true),
                (Kind::Up, 20.0, false)
            ]
        );
    }
}
