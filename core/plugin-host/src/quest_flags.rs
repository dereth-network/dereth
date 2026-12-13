//! The character's quest flags, as the server lists them (`quests.flags`): the answer to
//! `@myquests`, read from the chat lines it comes in.
//!
//! A server that keeps a quest log answers `@myquests` with one line per flag,
//!
//! ```text
//! <name> - <solves> solves (<last solved, Unix seconds>)"<message>" <max solves> <delay seconds>
//! ```
//!
//! (a server with no record of a flag's limits ends the line at the closing parenthesis), or with
//! one line saying the list is empty, or one saying it does not share it. Nothing in the answer
//! marks its end, so the host asks a second thing right behind it: a command no server has
//! ([`BOUND`]), whose answer naming it ([`BOUND_ANSWER`]) a server sends after the whole list, as it
//! answers a character's commands one after another in the order they came. That answer ends the
//! list. Until it comes every line of the answer is kept out of the chat window; it is read once,
//! for every plugin that asked.
//!
//! Only an answer naming the bound ends the list. A server whose answer to an unknown command names
//! none (`Unknown command!`) can't be told answering the bound from answering a command the player
//! sent: that line is left in the chat, and the list ends [`NO_ANSWER_SECS`] after the request,
//! as it does on a server that answers no unknown command. A server that answers nothing within
//! that time does not share the list.
//!
//! The player's own `@myquests` is left in the chat; the flags its lines name are taken in as they
//! come (its end is not known, so it replaces nothing).

use dereth_plugin_api::Value;

/// What the host sends to ask for the list.
pub const ASK: &str = "@myquests";
/// The command the host sends right behind it, which no server has: its answer ends the list.
pub const BOUND: &str = "@quests-end";
/// A server's answer to [`BOUND`], naming it: the end of the list. An answer naming no command is
/// no end, as it may be the answer to a command the player sent.
pub const BOUND_ANSWER: &str = "Unknown command: quests-end";
/// The line a server sends for an empty list.
pub const EMPTY: &str = "Quest list is empty.";
/// How a line saying the server does not share the list begins.
pub const NOT_ENABLED: &str = "The command \"myquests\" is not";
/// How long a request waits for its end, in seconds on the frame clock.
pub const NO_ANSWER_SECS: f64 = 10.0;
/// The chat lines one request takes of the asking plugin's allowance.
pub const LINES: usize = 2;

/// One flag of the character's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flag {
    /// Its name as the server gives it.
    pub name: String,
    /// How many times the character has solved it.
    pub solves: u32,
    /// When it last solved it, in Unix seconds.
    pub last_solved: i64,
    /// The server's text for it, when it gives one.
    pub message: Option<String>,
    /// The most times it can be solved, negative for no limit; `None` when the server gave none.
    pub max_solves: Option<i64>,
    /// The seconds between solves; `None` when the server gave none.
    pub delay: Option<i64>,
}

impl Flag {
    /// When it can be solved again, in Unix seconds: `None` when it never can (solved as many
    /// times as it may be).
    #[must_use]
    pub fn ready_at(&self) -> Option<i64> {
        if let Some(max) = self.max_solves {
            if max >= 0 && i64::from(self.solves) >= max {
                return None;
            }
        }
        Some(self.last_solved + self.delay.unwrap_or(0))
    }

    /// The flag as a plugin reads it.
    #[must_use]
    pub fn value(&self) -> Value {
        Value::map()
            .with("name", self.name.as_str())
            .with("solves", i64::from(self.solves))
            .with("last_solved", self.last_solved)
            .with("message", self.message.as_deref())
            .with("max_solves", self.max_solves)
            .with("delay", self.delay)
            .with("ready_at", self.ready_at())
    }
}

/// What a line of an answer says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Flag(Flag),
    /// The list is empty.
    Empty,
    /// The server does not share the list.
    NotEnabled,
    /// The answer to [`BOUND`]: the list has ended.
    End,
}

/// A chat line read as a line of the answer, or `None` for any other line.
#[must_use]
pub fn read_line(text: &str) -> Option<Line> {
    let text = text.trim();
    if text == EMPTY {
        return Some(Line::Empty);
    }
    if text.starts_with(NOT_ENABLED) {
        return Some(Line::NotEnabled);
    }
    if text == BOUND_ANSWER {
        return Some(Line::End);
    }
    read_flag(text).map(Line::Flag)
}

fn read_flag(text: &str) -> Option<Flag> {
    // `<name> - <solves> solves (<last>)`: the first " - " followed by a count and " solves (".
    let mut from = 0;
    let (name, rest) = loop {
        let at = from + text[from..].find(" - ")?;
        let after = &text[at + 3..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && after[digits..].starts_with(" solves (") {
            break (&text[..at], after);
        }
        from = at + 1;
    };
    if name.is_empty() {
        return None;
    }
    let (solves, rest) = rest.split_once(" solves (")?;
    let (last, tail) = rest.split_once(')')?;
    let mut flag = Flag {
        name: name.to_owned(),
        solves: solves.parse().ok()?,
        last_solved: last.trim().parse().ok()?,
        message: None,
        max_solves: None,
        delay: None,
    };
    if tail.is_empty() {
        return Some(flag);
    }
    // `"<message>" <max> <delay>`: the message may hold quotes, so the numbers are read from the end.
    let (head, delay) = tail.rsplit_once(' ')?;
    let (quoted, max) = head.rsplit_once(' ')?;
    let message = quoted.strip_prefix('"')?.strip_suffix('"')?;
    flag.message = Some(message.to_owned());
    flag.max_solves = Some(max.parse().ok()?);
    flag.delay = Some(delay.parse().ok()?);
    Some(flag)
}

/// Why a server's flags are not to be had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The server says it does not share them.
    NotEnabled,
    /// Nothing came back.
    NoAnswer,
}

/// The last answer: the flags, by name, and when they were read (Unix seconds); or why there are
/// none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Shared { flags: Vec<Flag>, read_at: i64 },
    Unavailable(Why),
}

impl Answer {
    /// The answer as a plugin reads it.
    #[must_use]
    pub fn value(&self) -> Value {
        match self {
            Self::Shared { flags, read_at } => Value::map()
                .with("state", "shared")
                .with(
                    "flags",
                    Value::List(flags.iter().map(Flag::value).collect()),
                )
                .with("read_at", *read_at),
            Self::Unavailable(why) => Value::map().with("state", "unavailable").with(
                "why",
                match why {
                    Why::NotEnabled => "not_enabled",
                    Why::NoAnswer => "no_answer",
                },
            ),
        }
    }

    /// What it says, whenever it was read.
    fn said(&self) -> Self {
        match self {
            Self::Shared { flags, .. } => Self::Shared {
                flags: flags.clone(),
                read_at: 0,
            },
            other => other.clone(),
        }
    }

    fn sorted(mut flags: Vec<Flag>, read_at: i64) -> Self {
        flags.sort_by(|a, b| a.name.cmp(&b.name));
        // A flag named twice keeps its last line.
        flags.reverse();
        flags.dedup_by(|a, b| a.name == b.name);
        flags.reverse();
        Self::Shared { flags, read_at }
    }
}

/// A plugin's promise waiting for the answer: the plugin and the action's id.
pub type Waiter = (String, i64);

/// A request out.
#[derive(Debug, Clone)]
struct Out {
    since: f64,
    flags: Vec<Flag>,
    /// The answer, once a line has given it whole (empty, or not shared) before the end came.
    early: Option<Answer>,
    waiters: Vec<Waiter>,
}

/// What a frame's lines did.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Heard {
    /// The lines (by their place among the frame's) to keep out of the chat window.
    pub hide: Vec<usize>,
    /// Whether the answer a read gives changed (its flags or its state, not only when it was read).
    pub changed: bool,
    /// The promises the answer settles, with it.
    pub settled: Vec<(Waiter, Value)>,
}

/// The character's flags and the request out.
#[derive(Debug, Default, Clone)]
pub struct Reader {
    answer: Option<Answer>,
    out: Option<Out>,
}

impl Reader {
    /// The last answer, or `None` before the first.
    #[must_use]
    pub fn answer(&self) -> Option<&Answer> {
        self.answer.as_ref()
    }

    /// The last answer as a plugin reads it: nil before the first.
    #[must_use]
    pub fn value(&self) -> Value {
        self.answer.as_ref().map_or(Value::Nil, Answer::value)
    }

    /// Whether a request is out.
    #[must_use]
    pub fn asking(&self) -> bool {
        self.out.is_some()
    }

    /// A plugin asks at `now` (the frame clock): whether [`ASK`] and [`BOUND`] are to be sent. One
    /// request is out at a time: a second ask joins it.
    pub fn ask(&mut self, now: f64, waiter: Waiter) -> bool {
        if let Some(out) = &mut self.out {
            out.waiters.push(waiter);
            return false;
        }
        self.out = Some(Out {
            since: now,
            flags: Vec::new(),
            early: None,
            waiters: vec![waiter],
        });
        true
    }

    /// Forget everything (a logout): the promises waiting are answered as the server not
    /// answering.
    pub fn clear(&mut self) -> Vec<Waiter> {
        let waiters = self.out.take().map(|o| o.waiters).unwrap_or_default();
        *self = Self::default();
        waiters
    }

    /// The frame's chat lines at `now` (the frame clock), each its type and its text, with the
    /// game's clock in Unix seconds.
    pub fn hear<'a>(
        &mut self,
        now: f64,
        unix: i64,
        lines: impl IntoIterator<Item = (u8, &'a str)>,
    ) -> Heard {
        let before = self.answer.as_ref().map(Answer::said);
        let mut heard = Heard::default();
        for (i, (ty, text)) in lines.into_iter().enumerate() {
            let Some(line) = read_line(text) else {
                continue;
            };
            if line == Line::End {
                // Only the answer to the host's own bound is the host's.
                if let Some(out) = self.out.take() {
                    heard.hide.push(i);
                    let answer = out.early.unwrap_or_else(|| Answer::sorted(out.flags, unix));
                    self.settle(answer, out.waiters, &mut heard);
                }
                continue;
            }
            // The list's lines are of the default kind.
            if ty != 0 {
                continue;
            }
            if let Some(out) = &mut self.out {
                heard.hide.push(i);
                match line {
                    Line::Flag(f) => out.flags.push(f),
                    Line::Empty => {
                        out.early = Some(Answer::Shared {
                            flags: Vec::new(),
                            read_at: unix,
                        });
                    }
                    Line::NotEnabled => out.early = Some(Answer::Unavailable(Why::NotEnabled)),
                    Line::End => {}
                }
                continue;
            }
            // The player's own answer: left in the chat, the flags it names taken in.
            match line {
                Line::Flag(f) => {
                    let mut flags = match self.answer.take() {
                        Some(Answer::Shared { flags, .. }) => flags,
                        _ => Vec::new(),
                    };
                    flags.retain(|x| x.name != f.name);
                    flags.push(f);
                    self.answer = Some(Answer::sorted(flags, unix));
                }
                Line::Empty => {
                    self.answer = Some(Answer::Shared {
                        flags: Vec::new(),
                        read_at: unix,
                    });
                }
                Line::NotEnabled => self.answer = Some(Answer::Unavailable(Why::NotEnabled)),
                Line::End => {}
            }
        }
        if let Some(out) = &self.out {
            if now - out.since >= NO_ANSWER_SECS {
                let out = self.out.take().expect("a request");
                let answer = match out.early {
                    Some(a) => a,
                    None if out.flags.is_empty() => Answer::Unavailable(Why::NoAnswer),
                    // A list with no end: a server that answers no unknown command.
                    None => Answer::sorted(out.flags, unix),
                };
                self.settle(answer, out.waiters, &mut heard);
            }
        }
        heard.changed = self.answer.as_ref().map(Answer::said) != before;
        heard
    }

    fn settle(&mut self, answer: Answer, waiters: Vec<Waiter>, heard: &mut Heard) {
        let v = answer.value();
        heard
            .settled
            .extend(waiters.into_iter().map(|w| (w, v.clone())));
        self.answer = Some(answer);
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the reading of a server's quest list as data; the conformance cases
    //! `quests-flags/*` pin what a plugin reads through the host).

    use super::{read_flag, read_line, Answer, Line, Reader, Why, BOUND_ANSWER, EMPTY};

    const ACE_LINE: &str = "a - 1 solves (10)\"A\" 5 60";
    const ACE_END: &str = "Unknown command: quests-end";

    fn w(id: i64) -> (String, i64) {
        ("p".to_owned(), id)
    }

    #[test]
    fn a_flag_line_reads_its_name_solves_times_and_limits_from_each_server() {
        let ace = read_flag("pathwardentoken - 1 solves (1764200000)\"Pathwarden Token\" 1 0")
            .expect("ACE's line");
        assert_eq!(ace.name, "pathwardentoken");
        assert_eq!((ace.solves, ace.last_solved), (1, 1_764_200_000));
        assert_eq!(ace.message.as_deref(), Some("Pathwarden Token"));
        assert_eq!((ace.max_solves, ace.delay), (Some(1), Some(0)));
        assert_eq!(ace.ready_at(), None, "solved as many times as it may be");
        // A message with quotes and dashes of its own, and no limit on solves.
        let odd = read_flag("a - b - 12 solves (100)\"say \"hi\" - twice\" -1 72000").expect("odd");
        assert_eq!(odd.name, "a - b");
        assert_eq!(odd.message.as_deref(), Some("say \"hi\" - twice"));
        assert_eq!((odd.max_solves, odd.delay), (Some(-1), Some(72_000)));
        assert_eq!(odd.ready_at(), Some(72_100));
        // A server with no record of the flag's limits ends at the parenthesis.
        let bare = read_flag("killtaskmites - 3 solves (500)").expect("the bare line");
        assert_eq!(
            (bare.max_solves, bare.delay, bare.message.as_deref()),
            (None, None, None)
        );
        assert_eq!(read_line(EMPTY), Some(Line::Empty));
        assert_eq!(
            read_line("The command \"myquests\" is not currently enabled on this server."),
            Some(Line::NotEnabled)
        );
        assert_eq!(read_line(BOUND_ANSWER), Some(Line::End));
        for other in [
            "You say, \"hi - 3 solves (4)\"",
            "x - 3 solves",
            "x - y solves (4)",
            " - 1 solves (2)",
            "Unknown command: pop",
            "Unknown command!",
        ] {
            assert_eq!(read_line(other), None, "{other}");
        }
    }

    #[test]
    fn the_list_ends_at_the_answer_to_the_bound_however_long_its_lines_take() {
        let mut r = Reader::default();
        assert!(r.ask(0.0, w(1)));
        assert!(!r.ask(0.1, w(2)), "a second ask joins the first");
        let h = r.hear(
            0.5,
            100,
            [(0, ACE_LINE), (2, "a - 1 solves (10)\"A\" 5 60")],
        );
        assert_eq!(h.hide, [0], "the answer's line, not the speech");
        assert!(h.settled.is_empty() && !h.changed);
        // A pause of several seconds inside the list ends nothing.
        let h = r.hear(5.0, 105, [(0, "b - 2 solves (20)"), (15, ACE_END)]);
        assert_eq!(h.hide, [0, 1]);
        assert!(h.changed);
        assert_eq!(h.settled.len(), 2, "both askers, once");
        assert_eq!(
            r.answer().map(|a| match a {
                Answer::Shared { flags, read_at } => (
                    flags.iter().map(|f| f.name.clone()).collect::<Vec<_>>(),
                    *read_at
                ),
                Answer::Unavailable(_) => (Vec::new(), 0),
            }),
            Some((vec!["a".to_owned(), "b".to_owned()], 105))
        );
        assert!(!r.asking());
    }

    #[test]
    fn an_empty_a_disabled_and_a_silent_server_each_answer_a_request() {
        let mut r = Reader::default();
        r.ask(0.0, w(1));
        let h = r.hear(0.2, 1, [(0, EMPTY), (15, ACE_END)]);
        assert_eq!(h.hide, [0, 1]);
        assert_eq!(
            r.answer(),
            Some(&Answer::Shared {
                flags: Vec::new(),
                read_at: 1
            })
        );
        r.ask(10.0, w(2));
        let h = r.hear(
            10.2,
            2,
            [(
                0,
                "The command \"myquests\" is not currently enabled on this server.",
            )],
        );
        assert_eq!(h.hide, [0]);
        assert!(r.asking(), "its end is still to come");
        let h = r.hear(10.3, 2, [(15, ACE_END)]);
        assert_eq!(h.hide, [0]);
        assert_eq!(r.answer(), Some(&Answer::Unavailable(Why::NotEnabled)));
        r.ask(20.0, w(3));
        assert!(r.hear(29.9, 3, []).settled.is_empty());
        let h = r.hear(30.0, 3, []);
        assert_eq!(h.settled.len(), 1);
        assert_eq!(r.answer(), Some(&Answer::Unavailable(Why::NoAnswer)));
    }

    #[test]
    fn the_players_own_answer_is_left_in_the_chat_and_taken_in_line_by_line() {
        let mut r = Reader::default();
        let h = r.hear(0.0, 1, [(0, ACE_LINE)]);
        assert!(h.hide.is_empty() && h.changed);
        let h = r.hear(1.0, 2, [(0, "a - 2 solves (30)\"A\" 5 60"), (15, ACE_END)]);
        assert!(
            h.hide.is_empty(),
            "an end the host did not ask for is the player's"
        );
        match r.answer() {
            Some(Answer::Shared { flags, .. }) => {
                assert_eq!((flags.len(), flags[0].solves), (1, 2));
            }
            other => panic!("{other:?}"),
        }
    }
}
