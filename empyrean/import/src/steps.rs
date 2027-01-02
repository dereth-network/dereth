//! How a fetch or the making of a month goes, for the program that asked for it (`--progress`): a
//! line of JSON for each step, among the lines for a person.
//!
//! ```json
//! {"step":"downloading","what":"the capture cell-2001-03-26","done":1048576,"total":94371840}
//! {"step":"unpacking","what":"the capture cell-2001-03-26"}
//! {"step":"backing-up"}
//! {"step":"building"}
//! {"step":"checking"}
//! {"step":"reading-characters","done":1048576,"total":94371840}
//! ```
//!
//! `downloading` comes again as its bytes come in; `total` is `null` while it isn't known.
//! `backing-up` and `checking` are only a world's with characters. The `reading-` steps are those of
//! a move from ACE, and come again as their files are read.

use std::sync::{Mutex, PoisonError};

use serde_json::json;

/// The characters are copied aside.
pub(crate) const BACKING_UP: &str = "backing-up";

/// The month's data files and world are built.
pub(crate) const BUILDING: &str = "building";

/// The characters are checked against the new world.
pub(crate) const CHECKING: &str = "checking";

/// How many times a download says how far it has got, at most.
const TIMES: u64 = 200;

/// What takes each line.
type Line = dyn Fn(&str) + Send + Sync;

/// Where the lines go; nowhere, when no program asked.
#[derive(Default)]
pub(crate) struct Steps(Option<Box<Line>>);

impl Steps {
    /// Each line given to `line`.
    pub(crate) fn to(line: impl Fn(&str) + Send + Sync + 'static) -> Self {
        Self(Some(Box::new(line)))
    }

    /// Each line printed, when `args` ask for it with `--progress`; and the other arguments.
    pub(crate) fn asked(args: &[String]) -> (Self, Vec<String>) {
        let others: Vec<String> = args
            .iter()
            .filter(|a| *a != "--progress")
            .cloned()
            .collect();
        let steps = if others.len() < args.len() {
            Self::to(|line| println!("{line}"))
        } else {
            Self::default()
        };
        (steps, others)
    }

    fn say(&self, line: &serde_json::Value) {
        if let Some(to) = &self.0 {
            to(&line.to_string());
        }
    }

    /// The step `name` begins.
    pub(crate) fn begin(&self, name: &str) {
        self.say(&json!({ "step": name }));
    }

    /// The download of `what` begins.
    pub(crate) fn download<'a>(&'a self, what: &'a str) -> Download<'a> {
        Download {
            steps: self,
            step: "downloading",
            what: Some(what),
            told: Mutex::default(),
        }
    }

    /// The step `name` begins, and says how far it has got as a download does.
    pub(crate) fn reading<'a>(&'a self, name: &'a str) -> Download<'a> {
        Download {
            steps: self,
            step: name,
            what: None,
            told: Mutex::default(),
        }
    }
}

/// One download, or the reading of one file, telling how far it has got.
pub(crate) struct Download<'a> {
    steps: &'a Steps,
    step: &'a str,
    what: Option<&'a str>,
    told: Mutex<Option<Told>>,
}

/// The bytes a download last told of, of how many, and those from which it says so again; none
/// once it is unpacked.
struct Told {
    done: u64,
    total: Option<u64>,
    next: u64,
}

impl Download<'_> {
    /// `done` bytes of `total` are in. A download of several files counts each from nothing.
    pub(crate) fn at(&self, done: u64, total: Option<u64>) {
        let mut told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(was) = told.as_ref().filter(|was| was.total == total) {
            let more = done >= was.next || total == Some(done);
            if !more || was.done == done {
                return;
            }
        }
        let piece = total.map_or(1 << 20, |t| (t / TIMES).max(1 << 16));
        *told = Some(Told {
            done,
            total,
            next: done + piece,
        });
        let mut line = json!({ "step": self.step, "done": done, "total": total });
        if let Some(what) = self.what {
            line["what"] = json!(what);
        }
        self.steps.say(&line);
    }

    /// Every byte is in, and what they hold is checked and unpacked.
    pub(crate) fn unpacking(&self) {
        let total = {
            let told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
            told.as_ref().and_then(|t| t.total)
        };
        let Some(total) = total else { return };
        self.at(total, Some(total));
        *self.told.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.steps
            .say(&json!({ "step": "unpacking", "what": self.what }));
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: how a fetch or a making tells its steps)
    use super::*;

    #[test]
    fn steps_are_told_only_when_asked_for() {
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (steps, others) = Steps::asked(&args(&["--pack", "--progress", "--out", "w"]));
        assert!(steps.0.is_some());
        assert_eq!(others, args(&["--pack", "--out", "w"]));
        let (steps, others) = Steps::asked(&args(&["--pack"]));
        assert!(steps.0.is_none());
        assert_eq!(others, args(&["--pack"]));
    }
}
