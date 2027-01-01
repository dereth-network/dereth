//! What the rows of a month name that the month doesn't have, for the commands that take the rows as
//! they are (`--rows`).
//!
//! A server starts on such a world and says nothing of it: a shop is a ware short, a generator makes
//! nothing. Months have some of their own, that came with their world databases or wait for a layer
//! to be written, so they are listed and the world is made. `--unchanged` names the folder of the
//! same month's rows as they were before a change: a name missing now that wasn't then is the
//! change's own, and refuses it.

use std::collections::BTreeMap;
use std::path::Path;

use empyrean_content::WorldContent;
use empyrean_entity::enums::PropertyString;

/// How many names are shown when nothing tells which of them are new.
const SHOWN: usize = 5;

/// The file that lists them all, in a hosted month's folder.
pub(super) const LIST: &str = "missing-names.txt";

/// The rows in the folder `rows`, as the month `layer` of `world`, numbered.
pub(super) fn month(world: &Path, layer: &str, rows: &Path) -> Result<WorldContent, String> {
    let mut month = empyrean_world_db::world::open_bare(world, layer)?.given(rows)?;
    empyrean_world_db::number(&mut month.content);
    Ok(month.content)
}

/// Why a command ends without its world.
#[derive(Debug)]
pub(super) enum Stop {
    /// The rows name things the month doesn't have, and did before the change.
    NewNames(String),
    /// Files it is made from aren't here: which, and the bytes a download brings when it can bring
    /// them all.
    Lacks(String, Option<u64>),
    Why(String),
}

impl From<String> for Stop {
    fn from(why: String) -> Self {
        Self::Why(why)
    }
}

impl From<&str> for Stop {
    fn from(why: &str) -> Self {
        Self::Why(why.to_owned())
    }
}

/// The names a month's rows have of things that aren't in it.
pub(super) struct Missing {
    all: Vec<String>,
    /// Whether the rows as they were before were looked at, and lack none of these.
    compared: bool,
}

impl Missing {
    /// Those in `c`, when `unchanged`, the same month's rows before a change, lack them all too.
    ///
    /// # Errors
    /// [`Stop::NewNames`], each named, when some are missing only now; `unchanged` that doesn't
    /// read.
    pub(super) fn of(
        c: &WorldContent,
        unchanged: Option<impl FnOnce() -> Result<WorldContent, String>>,
    ) -> Result<Self, Stop> {
        let all = empyrean_world_db::refs::dangling(c);
        let compared = unchanged.is_some();
        if let Some(unchanged) = unchanged.filter(|_| !all.is_empty()) {
            let new = beyond(&all, &empyrean_world_db::refs::dangling(&unchanged()?));
            if !new.is_empty() {
                let before = match all.len() - new.len() {
                    0 => String::new(),
                    1 => "\n1 more was missing before.".to_owned(),
                    n => format!("\n{n} more were missing before."),
                };
                return Err(Stop::NewNames(format!(
                    "The change names {} the month doesn't have, so nothing was made:\n{}{before}",
                    things(new.len()),
                    lines(c, &new)
                )));
            }
        }
        Ok(Self { all, compared })
    }

    /// Every one, a line each, for a file; `None` when there are none.
    pub(super) fn list(&self, c: &WorldContent) -> Option<String> {
        let all: Vec<&String> = self.all.iter().collect();
        (!all.is_empty()).then(|| lines(c, &all) + "\n")
    }

    /// What a person is told, when `at` lists them all.
    pub(super) fn said(&self, c: &WorldContent, at: &Path) -> String {
        let what = format!(
            "The rows name {} the month doesn't have",
            things(self.all.len())
        );
        let at = at.display();
        if self.compared {
            return format!("{what}, as they did before the change: {at}");
        }
        let some: Vec<&String> = self.all.iter().take(SHOWN).collect();
        let rest = match self.all.len() - some.len() {
            0 => String::new(),
            n => format!("\n  and {n} more"),
        };
        format!("{what}:\n{}{rest}\nAll of them: {at}", lines(c, &some))
    }
}

fn things(n: usize) -> String {
    if n == 1 {
        "1 thing".to_owned()
    } else {
        format!("{n} things")
    }
}

/// The lines of `now` that `before` doesn't have. A row put in above another moves its place in the
/// list, so what is left of both is matched without the places.
fn beyond<'a>(now: &'a [String], before: &[String]) -> Vec<&'a String> {
    let mut same: BTreeMap<&str, usize> = BTreeMap::new();
    for line in before {
        *same.entry(line).or_default() += 1;
    }
    let mut take = |line: &str| match same.get_mut(line) {
        Some(n) if *n > 0 => {
            *n -= 1;
            true
        }
        _ => false,
    };
    let mut new: Vec<&String> = now.iter().filter(|line| !take(line)).collect();
    let mut moved: BTreeMap<String, usize> = BTreeMap::new();
    for (line, n) in same {
        *moved.entry(placeless(line)).or_default() += n;
    }
    new.retain(|line| match moved.get_mut(&placeless(line)) {
        Some(n) if *n > 0 => {
            *n -= 1;
            false
        }
        _ => true,
    });
    new
}

/// `line` without the numbers in its brackets.
fn placeless(line: &str) -> String {
    let mut within = false;
    line.chars()
        .filter(|c| {
            within = (within || *c == '[') && *c != ']';
            !(within && c.is_ascii_digit())
        })
        .collect()
}

/// `those`, a line each, a weenie's with its name.
fn lines(c: &WorldContent, those: &[&String]) -> String {
    let name = |line: &str| -> Option<(usize, String)> {
        let class = line.strip_prefix("weenie ")?.split(' ').next()?;
        let id: u32 = class.parse().ok()?;
        let w = c.weenies.iter().find(|w| w.class_id == id)?;
        let mut of = w.weenie_properties_string.iter();
        let name = of.find(|s| s.r#type == PropertyString::Name.0)?;
        Some(("weenie ".len() + class.len(), name.value.clone()))
    };
    let lines = those.iter().map(|line| match name(line) {
        Some((at, name)) => format!("  {} ({name}){}", &line[..at], &line[at..]),
        None => format!("  {line}"),
    });
    lines.collect::<Vec<_>>().join("\n")
}
