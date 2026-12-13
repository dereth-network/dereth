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

/// The messages a request asks for (`{"events": [{"kind": "move" | "down" | "up", "x", "y"}]}`).
///
/// # Errors
/// No messages, too many, a kind that is not a mouse move or the left button, a place missing, more
/// than one down, or an up with no down before it.
pub fn plan(req: &Value) -> Result<Vec<Posted>, String> {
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
    let mut held = false;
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
    // A down is always let go: at the last place, where the request left out its up.
    if held {
        let last = out[out.len() - 1];
        out.push(Posted {
            kind: Kind::Up,
            ..last
        });
    }
    Ok(out)
}

/// A plan being posted, one message a frame: the client reads the pointer once a frame (where the
/// last move put it, and whether a button is held then), so a drag is only a drag to it when its
/// down, each move and its up come in frames of their own.
#[derive(Debug, Clone, Default)]
pub struct Posting {
    left: std::collections::VecDeque<Posted>,
    held: bool,
    last: Option<Posted>,
    /// When the down was posted, on the system's clock.
    down_at: Option<std::time::Instant>,
}

/// The longest a posted press may hold the button, from its down's post to its up's: the client
/// holds the pointer meanwhile.
pub const LONGEST_PRESS: std::time::Duration = std::time::Duration::from_secs(1);

impl Posting {
    /// `plan`, to be posted from the next step on.
    #[must_use]
    pub fn new(plan: Vec<Posted>) -> Self {
        Self {
            left: plan.into(),
            held: false,
            last: None,
            down_at: None,
        }
    }

    /// Whether every message is posted.
    #[must_use]
    pub fn done(&self) -> bool {
        self.left.is_empty()
    }

    /// How long the press held the button, from its down's post to its up's, for the log; past
    /// [`LONGEST_PRESS`] it says so.
    fn press_held(&mut self) -> Option<String> {
        let held = self.down_at.take()?.elapsed();
        Some(format!(
            "post: the press held the button {} ms{}",
            held.as_millis(),
            if held > LONGEST_PRESS {
                ", PAST THE LONGEST A PRESS MAY HOLD IT"
            } else {
                ""
            }
        ))
    }

    /// Post the next message through `post` (given it and whether the left button is down after
    /// it). One that fails ends the rest, but for an up after a down, posted at once at the last
    /// place reached. Answers the host's log lines.
    pub fn step(
        &mut self,
        post: &mut dyn FnMut(&Posted, bool) -> Result<String, String>,
    ) -> Vec<String> {
        let mut told = Vec::new();
        let Some(p) = self.left.pop_front() else {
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
                    Kind::Down => self.down_at = Some(std::time::Instant::now()),
                    Kind::Up => told.extend(self.press_held()),
                    Kind::Move => {}
                }
                self.held = down_after;
                self.last = Some(p);
            }
            Err(why) => {
                told.push(format!("post: {} not posted: {why}", p.kind.name()));
                self.left.clear();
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
                    told.extend(self.press_held());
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
        .expect("a plan");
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
        .expect("a plan");
        let mut sent = Vec::new();
        let mut posting = Posting::new(p);
        let mut told = Vec::new();
        let mut steps = 0;
        while !posting.done() {
            steps += 1;
            told.extend(posting.step(&mut |m, down| {
                if m.kind == Kind::Move && m.x > 25.0 {
                    return Err("the window is gone".to_owned());
                }
                sent.push((m.kind, m.x, down));
                Ok(format!("at {},{}", m.x, m.y))
            }));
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
}
