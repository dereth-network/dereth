//! The contracts as the Tables tab's Contracts page shows and changes them ([`crate::tables`]):
//! every `[[contract]]` row of the world's packs, each with the pack that writes it. A row is
//! changed field by field in the records file that holds it ([`crate::table_edit`]), keeping the
//! file's other rows and comments; a new one goes into the pack's [`FILE`], numbered past the
//! highest the pack has ([`free_id`]).
//!
//! What the page warns of ([`findings`]):
//!
//! - a contract more than one row writes, in two packs or twice in one, whose fields the build
//!   merges into one contract;
//! - a contract the files already have, which the row changes rather than adds;
//! - a quest flag no quest registers, when the world's quests are known: the server reads a
//!   contract's stage only from the player's quests.

use std::collections::{BTreeMap, BTreeSet};

use toml::Value as T;

use crate::content_check::quest_key;
use crate::error::Loc;
use crate::source::Pack;
use crate::tables::{AreaPlaceRow, ContractRow, TableRow};

/// The records file a pack's new contracts go into.
pub const FILE: &str = "contracts.toml";
/// The rows' kind.
pub const KIND: &str = "contract";
/// The words of a contract, by the row's names.
pub const WORDS: [&str; 5] = ["name", "description", "progress", "npc_start", "npc_end"];
/// The quest flags a contract follows, by the row's names.
pub const FLAGS: [&str; 6] = [
    "stamped", "started", "finished", "counter", "timer", "repeat",
];
/// A contract's places: who gives it, who takes it back, and where the quest is.
pub const PLACES: [&str; 3] = ["npc_start_at", "npc_end_at", "area_at"];

/// One `[[contract]]` row of a pack.
#[derive(Clone, Debug)]
pub struct PackContract {
    /// The pack's place in the world's list, and its name.
    pub pack: usize,
    pub pack_name: String,
    /// The file and line the row starts on.
    pub at: Loc,
    pub row: ContractRow,
}

impl PackContract {
    #[must_use]
    pub fn id(&self) -> u32 {
        self.row.id
    }

    /// The row's value of one of [`WORDS`] or [`FLAGS`], when it sets it.
    #[must_use]
    pub fn text(&self, field: &str) -> Option<&str> {
        let r = &self.row;
        match field {
            "name" => r.name.as_deref(),
            "description" => r.description.as_deref(),
            "progress" => r.progress.as_deref(),
            "npc_start" => r.npc_start.as_deref(),
            "npc_end" => r.npc_end.as_deref(),
            "stamped" => r.stamped.as_deref(),
            "started" => r.started.as_deref(),
            "finished" => r.finished.as_deref(),
            "counter" => r.counter.as_deref(),
            "timer" => r.timer.as_deref(),
            "repeat" => r.repeat.as_deref(),
            _ => None,
        }
    }

    /// The row's place of one of [`PLACES`], when it sets it.
    #[must_use]
    pub fn place(&self, field: &str) -> Option<&AreaPlaceRow> {
        match field {
            "npc_start_at" => self.row.npc_start_at.as_ref(),
            "npc_end_at" => self.row.npc_end_at.as_ref(),
            "area_at" => self.row.area_at.as_ref(),
            _ => None,
        }
    }
}

/// Every contract row of `packs`, by number, the packs' rows of one number in the world's order.
#[must_use]
pub fn contracts(packs: &[Pack]) -> Vec<PackContract> {
    let mut v: Vec<PackContract> = packs
        .iter()
        .enumerate()
        .flat_map(|(i, p)| {
            p.tables.iter().filter_map(move |l| match &l.item {
                TableRow::Contract(r) => Some(PackContract {
                    pack: i,
                    pack_name: p.name.clone(),
                    at: l.at.clone(),
                    row: r.clone(),
                }),
                _ => None,
            })
        })
        .collect();
    v.sort_by_key(|c| (c.id(), c.pack));
    v
}

/// The key of contract `id`'s row.
#[must_use]
pub fn key(id: u32) -> Vec<(&'static str, T)> {
    vec![("id", T::Integer(i64::from(id)))]
}

/// Records file `text` with contract `id`'s row given `fields` (`None` takes one away), made
/// when there is none.
///
/// # Errors
/// Text that isn't TOML, or a value it can't hold.
pub fn set(
    text: Option<&str>,
    id: u32,
    fields: &[(&str, Option<T>)],
) -> Result<Option<String>, String> {
    crate::table_edit::set_fields(text, KIND, &key(id), fields)
}

/// A word field as typed: its words, or none (the field taken away) when it is left empty.
#[must_use]
pub fn typed(words: &str) -> Option<T> {
    let w = words.trim();
    (!w.is_empty()).then(|| T::String(w.to_owned()))
}

/// The number of a new contract of pack `pack`: the first past the highest the pack has (past
/// every contract, when it has none) that no contract has, the files' (`files`) or a pack's.
#[must_use]
pub fn free_id(all: &[PackContract], pack: usize, files: &BTreeSet<u32>) -> u32 {
    let taken: BTreeSet<u32> = all
        .iter()
        .map(PackContract::id)
        .chain(files.iter().copied())
        .collect();
    let from = all
        .iter()
        .filter(|c| c.pack == pack)
        .map(PackContract::id)
        .max()
        .or_else(|| taken.last().copied())
        .unwrap_or(0);
    (from.saturating_add(1)..)
        .find(|n| !taken.contains(n))
        .unwrap_or(u32::MAX)
}

/// The fields of contract `id`'s row in `text` but its number and where it came from: what a
/// copy of it sets.
#[must_use]
pub fn copied(text: Option<&str>, id: u32) -> Vec<(String, T)> {
    crate::table_edit::row(text, KIND, &key(id))
        .ok()
        .flatten()
        .into_iter()
        .flatten()
        .filter(|(k, _)| k != "id" && k != "prov")
        .collect()
}

/// Records file `text` without contract `id`'s row; `None` when nothing is left in it.
///
/// # Errors
/// As [`set`].
pub fn removed(text: Option<&str>, id: u32) -> Result<Option<String>, String> {
    let fields: Vec<String> = crate::table_edit::row(text, KIND, &key(id))?
        .into_iter()
        .flatten()
        .map(|(k, _)| k)
        .filter(|k| k != "id")
        .collect();
    let gone: Vec<(&str, Option<T>)> = fields.iter().map(|k| (k.as_str(), None)).collect();
    set(text, id, &gone)
}

/// A place as the page shows it: its cell, and where in it (`ground` for a height the build
/// finds).
#[must_use]
pub fn place_words(p: &AreaPlaceRow) -> String {
    let at: Vec<String> =
        p.at.iter()
            .map(|v| match v {
                T::Float(f) => format!("{f:.1}"),
                T::Integer(i) => i.to_string(),
                T::String(s) => s.clone(),
                v => v.to_string(),
            })
            .collect();
    format!("0x{:08X} {}", p.cell, at.join(", "))
}

/// Something the page warns of, at one row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub id: u32,
    /// The row's pack, and the file and line it starts on.
    pub pack: usize,
    pub at: Loc,
    pub text: String,
}

/// What the page warns of in `all`, row by row: a contract more than one row writes; one of the
/// files' own (`files`, each with its name); and a quest flag none of `quests` (each as
/// [`quest_key`] has it) registers, when the world's quests are known.
#[must_use]
pub fn findings(
    all: &[PackContract],
    files: &BTreeMap<u32, String>,
    quests: Option<&BTreeSet<String>>,
) -> Vec<Finding> {
    let mut out = Vec::new();
    for c in all {
        let mut say = |text: String| {
            out.push(Finding {
                id: c.id(),
                pack: c.pack,
                at: c.at.clone(),
                text,
            });
        };
        let others: Vec<&PackContract> = all
            .iter()
            .filter(|o| o.id() == c.id() && (o.pack, &o.at) != (c.pack, &c.at))
            .collect();
        if others.iter().any(|o| o.pack == c.pack) {
            say(format!(
                "contract {} is written twice in {}",
                c.id(),
                c.pack_name
            ));
        }
        let mut packs: Vec<&str> = others
            .iter()
            .filter(|o| o.pack != c.pack)
            .map(|o| o.pack_name.as_str())
            .collect();
        packs.dedup();
        if !packs.is_empty() {
            say(format!(
                "contract {} is also written by {}",
                c.id(),
                packs.join(", ")
            ));
        }
        if let Some(name) = files.get(&c.id()) {
            say(format!(
                "contract {} is the game's own ({name:?}): this row changes it",
                c.id()
            ));
        }
        let Some(quests) = quests else { continue };
        for f in FLAGS {
            if let Some(flag) = c.text(f).filter(|v| !v.trim().is_empty()) {
                if !quests.contains(&quest_key(flag)) {
                    say(format!(
                        "contract {}: {f} names quest {flag:?}, which no quest registers",
                        c.id()
                    ));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's contracts)
    use super::*;
    use std::path::Path;

    fn contract(pack: usize, name: &str, line: usize, row: &str) -> PackContract {
        let r: ContractRow = toml::from_str(row).unwrap();
        PackContract {
            pack,
            pack_name: name.to_owned(),
            at: Loc::new(Path::new(&format!("{name}/records/contracts.toml")), line),
            row: r,
        }
    }

    /// A new contract takes the first number past the pack's highest that nothing has; a pack
    /// with none starts past every contract of the world, the files' own among them.
    #[test]
    fn a_new_contract_takes_the_next_free_number_past_the_packs_highest() {
        let all = vec![
            contract(0, "a", 1, "id = 2810"),
            contract(0, "a", 5, "id = 2811"),
            contract(1, "b", 1, "id = 2812"),
            contract(1, "b", 5, "id = 2900"),
        ];
        let files: BTreeSet<u32> = [1, 2, 322].into();
        assert_eq!(free_id(&all, 0, &files), 2813, "2812 is b's");
        assert_eq!(free_id(&all, 1, &files), 2901);
        assert_eq!(free_id(&all, 2, &files), 2901, "a pack with none");
        assert_eq!(free_id(&[], 0, &files), 323);
        assert_eq!(free_id(&[], 0, &BTreeSet::new()), 1);
    }

    /// A contract two packs write, or one pack twice, is said at each of its rows; one of the
    /// files' own is said as changed; a flag no quest registers is said only when the quests
    /// are known, `@` and case aside.
    #[test]
    fn a_shared_number_a_files_own_and_an_unregistered_flag_are_each_said() {
        let all = vec![
            contract(0, "a", 1, "id = 5\nname = \"Five\""),
            contract(
                0,
                "a",
                4,
                "id = 2810\nname = \"A\"\nstarted = \"Kill_Rat@2\"\ncounter = \"nobody_sets\"",
            ),
            contract(1, "b", 1, "id = 2810\ndescription = \"B\""),
            contract(1, "b", 9, "id = 2810\nprogress = \"%d\""),
        ];
        let files: BTreeMap<u32, String> = [(5, "Bitter Winter".to_owned())].into();
        let quests: BTreeSet<String> = ["kill_rat".to_owned()].into();
        let said = |f: &[Finding]| -> Vec<(usize, usize, String)> {
            f.iter()
                .map(|f| (f.pack, f.at.line, f.text.clone()))
                .collect()
        };
        let found = said(&findings(&all, &files, Some(&quests)));
        assert_eq!(
            found,
            [
                (
                    0,
                    1,
                    "contract 5 is the game's own (\"Bitter Winter\"): this row changes it".into()
                ),
                (0, 4, "contract 2810 is also written by b".into()),
                (
                    0,
                    4,
                    "contract 2810: counter names quest \"nobody_sets\", which no quest registers"
                        .into()
                ),
                (1, 1, "contract 2810 is written twice in b".into()),
                (1, 1, "contract 2810 is also written by a".into()),
                (1, 9, "contract 2810 is written twice in b".into()),
                (1, 9, "contract 2810 is also written by a".into()),
            ]
        );
        let unknown = said(&findings(&all, &files, None));
        assert!(
            unknown.iter().all(|(_, _, t)| !t.contains("registers")),
            "{unknown:?}"
        );
        assert!(findings(&all[..1], &BTreeMap::new(), Some(&quests)).is_empty());
    }

    /// A row's fields are set and taken away in place, the file's comments and other rows kept; a
    /// copy takes every field but the number and the provenance; a row taken out leaves the
    /// rest.
    #[test]
    fn a_contract_row_is_set_copied_and_taken_out_in_place() {
        let text = "# Quests.\n\n[[contract]]\nid = 7\nname = \"Rats\" # the first\nstarted = \"rats\"\nprov = { from = \"authored\" }\n\n[[contract]]\nid = 8\nname = \"Bats\"\n";
        let one = set(
            Some(text),
            7,
            &[("finished", typed("rats_done")), ("started", typed("  "))],
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            one,
            "# Quests.\n\n[[contract]]\nid = 7\nname = \"Rats\" # the first\nprov = { from = \"authored\" }\nfinished = \"rats_done\"\n\n[[contract]]\nid = 8\nname = \"Bats\"\n"
        );
        let copy = copied(Some(&one), 7);
        let keys: Vec<&str> = copy.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["name", "finished"], "in the row's order");
        let gone = removed(Some(&one), 7).unwrap().unwrap();
        assert_eq!(gone, "# Quests.\n\n[[contract]]\nid = 8\nname = \"Bats\"\n");
        assert_eq!(removed(Some("[[contract]]\nid = 8\n"), 8).unwrap(), None);
    }
}
