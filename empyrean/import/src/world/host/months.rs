//! The months a world can be hosted at, and which one a person means.

use std::collections::BTreeSet;
use std::path::Path;

pub(super) use dereth_dat::PairIterations as Pair;
use dereth_datfetch::Catalogue;
use dereth_pack::borrowed::Source;
use dereth_pack::land::{self, WorldLand};
use dereth_pack::lineage::{pair_of, LayerDef, Lineage, RestoreStep};
use dereth_pack::store::DiskStore;
use empyrean_world_db::checkpoint::{pin_of, Pin};
use empyrean_world_db::world::{base_table, title_and_date, Ac1World};

/// One month: a layer of the world, and what hosting it needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Month {
    /// Its layer's id.
    pub(super) id: String,
    pub(super) title: String,
    /// What its world is called: a world begun from another's month has a name of its own.
    pub(super) of: String,
    /// The day it took effect, `YYYY-MM-DD`; empty for a base that says none.
    pub(super) date: String,
    /// `written` once the world says its rows are whole, else `draft`.
    pub(super) state: &'static str,
    /// The base pair its data files are, or are built over.
    pub(super) pair: Option<Pair>,
    /// The captures its data files are built from.
    pub(super) captures: Vec<String>,
    /// The whole sets of data files, by their ids, that hold what its world borrows.
    pub(super) sets: Vec<String>,
    /// What its data files are built by, when they aren't the base pair as it is: a digest.
    pub(super) recipe: Option<String>,
    /// The image files its pictures are made from: each one's address and SHA-256.
    pub(super) images: Vec<(String, String)>,
    /// The world databases its rows and those of the layers below it are read from.
    pub(super) pins: Vec<Pin>,
    /// The land of its world's own that it is on, over that pair; `None` on the game's.
    pub(super) land: Option<WorldLand>,
}

/// What players call a patch for short, and its name.
const SHORT: [(&str, &str); 2] = [("dm", "dark-majesty"), ("tod", "throne-of-destiny")];

/// Every month of the world `world`, oldest first.
pub(super) fn read(world: &Path) -> Result<Vec<Month>, String> {
    if !world.is_file() {
        return Err(format!(
            "There is no world at {}. Run this in a copy of the empyrean-world repository, or name its world.toml with --world.",
            world.display()
        ));
    }
    let lineage =
        Lineage::read_world_file::<Ac1World>(&DiskStore, world).map_err(|e| e.to_string())?;
    let head = base_table(&lineage)?;
    let own = if land::is_own(&lineage.base_file) {
        land::read(&lineage.base_file)?
    } else {
        None
    };
    let of = if lineage.begun.is_some() || own.is_some() {
        title_of(world)?
    } else {
        super::folder::DERETH.to_owned()
    };
    let mut pins = Vec::new();
    let mut months = Vec::new();
    for l in &lineage.layers {
        if let Some(p) = &l.checkpoint {
            pins.push(pin_of(p).map_err(|e| format!("{}: {e}", l.id))?);
        }
        let mut month = month(l, &head, pins.clone())?;
        month.of.clone_from(&of);
        let pair = pair_of(&DiskStore, &l.files, &lineage.base_file);
        month.pair = pair.map_err(|e| e.to_string())?;
        if let Some(own) = &own {
            // Every month of such a world is on that land, over the same files.
            month.pair = last_pair(&Catalogue::built_in());
            month.land = Some(own.clone());
            if l.patch.is_none() {
                "Base".clone_into(&mut month.title);
            }
        }
        months.push(month);
    }
    Ok(months)
}

/// The last retail data files, which a world's own land is built over.
fn last_pair(catalogue: &Catalogue) -> Option<Pair> {
    let last = &catalogue.set(super::END_OF_RETAIL)?.iterations;
    Some(Pair {
        portal: last.portal?,
        cell: last.cell?,
        // Any language file will do: the land is laid over the other two.
        local: None,
    })
}

/// That the world `world` was begun from is at another release by now, when it is.
pub(super) fn moved(world: &Path) -> Result<Option<String>, String> {
    let lineage =
        Lineage::read_world_file::<Ac1World>(&DiskStore, world).map_err(|e| e.to_string())?;
    Ok(lineage.begun.and_then(|b| b.moved()))
}

/// What the world whose file is `world` calls itself: its title, else its key.
fn title_of(world: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(world).map_err(|e| format!("{}: {e}", world.display()))?;
    let head: toml::Table =
        toml::from_str(&text).map_err(|e| format!("{}: {e}", world.display()))?;
    let says = |key: &str| Some(head.get(key)?.as_str()?.trim().to_owned());
    let title = says("title").filter(|t| !t.is_empty());
    Ok(title.or_else(|| says("key")).unwrap_or_default())
}

fn month(l: &LayerDef, world: &toml::Table, pins: Vec<Pin>) -> Result<Month, String> {
    let captures = l.restore.as_ref().map_or_else(Vec::new, |r| {
        r.captures().into_iter().map(str::to_owned).collect()
    });
    let steps = l.restore.iter().flat_map(|r| r.files.values());
    let images = steps
        .flat_map(|f| &f.steps)
        .filter_map(|s| match s {
            RestoreStep::Image { url, sha256, .. } => Some((url.clone(), sha256.clone())),
            _ => None,
        })
        .collect();
    let (title, date) = title_and_date(l, world)?;
    let written = l.patch.as_ref().is_none_or(|p| p.written);
    Ok(Month {
        id: l.id.clone(),
        title,
        of: String::new(),
        date,
        state: if written { "written" } else { "draft" },
        pair: None,
        captures,
        sets: Vec::new(),
        // Another version of this tool may make other files of the same recipe.
        recipe: l.restore.as_ref().map(|r| {
            let made = crate::world::digest::restore_of(r).digest;
            format!("{made} {}", env!("CARGO_PKG_VERSION"))
        }),
        images,
        pins,
        land: None,
    })
}

impl Month {
    /// Whether the files it is played on are the last retail ones as they are, which the retail
    /// client has: what its world adds to them is then all that client lacks.
    pub(super) fn has_last_files(&self, catalogue: &Catalogue) -> bool {
        let same =
            |(mine, last): (Pair, Pair)| (mine.portal, mine.cell) == (last.portal, last.cell);
        self.land.is_none()
            && self.recipe.is_none()
            && self.pair.zip(last_pair(catalogue)).is_some_and(same)
    }

    /// The same month, needing the files of what the world borrows too.
    pub(super) fn borrowing(mut self, files: BTreeSet<Source>) -> Self {
        for file in files {
            let (list, id) = match file {
                Source::Capture(id) => (&mut self.captures, id),
                Source::Set(id) => (&mut self.sets, id),
            };
            if !list.contains(&id) {
                list.push(id);
            }
        }
        self
    }

    /// What its data files are built by with those image files that are `here`, by their SHA-256:
    /// its recipe, which others they go without, and the digest of what the world brings of its
    /// `own`.
    pub(super) fn built_by(
        &self,
        here: &dyn Fn(&str) -> bool,
        own: Option<&str>,
    ) -> Option<String> {
        let without = self.images.iter().filter(|(_, sha256)| !here(sha256));
        let without = without.map(|(_, sha256)| format!(" without {sha256}"));
        let recipe = self.recipe.as_ref();
        let recipe = recipe.map(|r| r.clone() + &without.collect::<String>());
        let Some(own) = own else {
            return recipe;
        };
        let own = format!("own {own} {}", env!("CARGO_PKG_VERSION"));
        Some(recipe.map_or_else(|| own.clone(), |r| format!("{r} {own}")))
    }

    /// The month it is the game of, `YYYY-MM`.
    fn month(&self) -> &str {
        self.date.get(..7).unwrap_or_default()
    }

    /// Its line in a list.
    pub(super) fn line(&self) -> String {
        let short = SHORT
            .iter()
            .find(|(_, name)| *name == name_of(&self.id))
            .map_or_else(String::new, |(short, _)| format!(", or {short}"));
        format!(
            "{:<10}  {:<8} {}  ({}{short})",
            self.date, self.state, self.id, self.title
        )
    }
}

/// `text` in lower case, its words joined by hyphens and its apostrophes gone: how an id spells a
/// title.
fn spelled(text: &str) -> String {
    let text: String = text
        .chars()
        .filter(|c| !matches!(c, '\'' | '\u{2019}'))
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect();
    text.split_whitespace().collect::<Vec<_>>().join("-")
}

/// An id without its month: `heart-of-woe` of `2003-06-heart-of-woe`.
fn name_of(id: &str) -> &str {
    match id.get(..8) {
        Some(m) if is_month(&m[..7]) && m.ends_with('-') => &id[8..],
        _ => id,
    }
}

/// Whether `text` is a year and a month, `YYYY-MM`.
fn is_month(text: &str) -> bool {
    text.len() == 7
        && text.bytes().enumerate().all(|(i, b)| {
            if i == 4 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

/// The month `asked` names: by its layer's id, its year and month (`2003-06`), or its patch's
/// name, in full or for short ([`SHORT`]). A month of more than one patch is its first: October
/// 2001 is The Widening Gyre, and Dark Majesty, two weeks later, goes by its name.
///
/// # Errors
/// Nothing by that name, with the nearest there are; or more than one, with each.
pub(super) fn find<'a>(months: &'a [Month], asked: &str) -> Result<&'a Month, String> {
    let name = spelled(asked);
    let name = SHORT
        .iter()
        .find(|(short, _)| *short == name)
        .map_or(name, |(_, full)| (*full).to_owned());
    if let Some(m) = months.iter().find(|m| m.id == name) {
        return Ok(m);
    }
    let by_month = is_month(&name);
    let named: Vec<&Month> = months
        .iter()
        .filter(|m| {
            if by_month {
                m.month() == name
            } else {
                !name.is_empty() && (spelled(&m.title) == name || name_of(&m.id) == name)
            }
        })
        .collect();
    let list =
        |of: &[&Month]| -> String { of.iter().map(|m| format!("\n  {}", m.line())).collect() };
    match named[..] {
        [one] => Ok(one),
        [first, ..] if by_month => Ok(first),
        [] => {
            let near = near(months, &name);
            let near = if near.is_empty() {
                String::new()
            } else {
                format!(" The nearest are:{}", list(&near))
            };
            Err(format!(
                "There is no month or patch {asked:?}.{near}\n--list names every one."
            ))
        }
        _ => Err(format!(
            "{asked} is {} patches. Name one by its id:{}",
            named.len(),
            list(&named)
        )),
    }
}

/// How many near matches are named at most.
const NEAR: usize = 5;

/// The months nearest to `name`, which names none: by date for one, else by spelling.
fn near<'a>(months: &'a [Month], name: &str) -> Vec<&'a Month> {
    let year = name
        .get(..4)
        .filter(|y| y.bytes().all(|b| b.is_ascii_digit()));
    let mut scored: Vec<(usize, &Month)> = if let Some(year) = year {
        // The year and the month as one count of months; a year alone is its first.
        let count = |year: &str, month: Option<&str>| {
            let n = |s: &str| s.parse::<usize>().unwrap_or(0);
            n(year) * 12 + month.map_or(1, n)
        };
        let asked = count(year, name.get(5..7));
        months
            .iter()
            .filter(|m| !m.date.is_empty())
            .map(|m| (count(&m.date[..4], m.date.get(5..7)).abs_diff(asked), m))
            .collect()
    } else {
        let far = name.chars().count() / 2;
        months
            .iter()
            .filter_map(|m| {
                let own = name_of(&m.id);
                let spelling = distance(own, name).min(distance(&spelled(&m.title), name));
                if name.len() > 2 && own.contains(name) {
                    Some((0, m))
                } else {
                    (spelling <= far).then_some((spelling, m))
                }
            })
            .collect()
    };
    scored.sort_by_key(|(far, _)| *far);
    let mut near: Vec<&Month> = scored.into_iter().take(NEAR).map(|(_, m)| m).collect();
    near.sort_by(|a, b| a.date.cmp(&b.date));
    near
}

/// How many letters are added, taken away or changed between `a` and `b`.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let changed = corner + usize::from(x != *y);
            corner = row[j + 1];
            row[j + 1] = changed.min(row[j] + 1).min(corner + 1);
        }
    }
    row[b.len()]
}

/// The place of `id` in the world's order.
pub(super) fn place(months: &[Month], id: &str) -> Option<usize> {
    months.iter().position(|m| m.id == id)
}
