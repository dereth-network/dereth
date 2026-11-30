//! Behaviour: none (tooling: the contracts of Lyceum's Tables tab: each pack's rows listed, one changed field by field, a new one numbered, and what the page warns of)

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use dereth_assets::tables::{Contract, ContractTable};
use dereth_assets::Decode;
use dereth_dat::ModernDat;
use dereth_primitives::{CellId, DataId, Frame, Position};
use lyceum_foundry::contract_views::{self, typed};
use lyceum_foundry::edit::{Op, Session};
use lyceum_foundry::tables::CONTRACTS;

use crate::common::Fixture;

/// The files' contract table: contracts 1 and 2.
fn files_table() -> Vec<u8> {
    let nowhere = Position::new(CellId(0), Frame::default());
    let one = |id: u32, name: &str| Contract {
        version: 0,
        contract_id: id,
        strings: std::array::from_fn(|i| {
            if i == 0 {
                name.to_owned()
            } else {
                String::new()
            }
        }),
        location_npc_start: nowhere,
        location_npc_end: nowhere,
        location_quest_area: nowhere,
    };
    ContractTable {
        id: DataId(CONTRACTS),
        buckets: 23,
        contracts: [(1, one(1, "Bitter Winter")), (2, one(2, "Dark Isle"))].into(),
    }
    .encode()
}

/// The pack being edited's contracts: a comment, a row with its flags and provenance, and a
/// second row.
const SAMPLE: &str = "# The quests the Journal shows.

[[contract]]
id = 2810
name = \"Rats of Holtburg\" # shown in the Journal
description = \"Kill ten rats.\"
started = \"holtburg_rats\"
counter = \"holtburg_rats\"
prov = { from = \"authored\", by = \"Dereth Network\" }

# Bats next.
[[contract]]
id = 2811
name = \"Bats of Holtburg\"
";

/// A world of `other` and `sample` (the pack being edited), each with its contracts; `other`
/// writes 2811 too, named alike.
fn world(tag: &str) -> (Fixture, PathBuf) {
    let f = Fixture::with_portal(tag, &[(CONTRACTS, files_table())]);
    for n in ["other", "sample"] {
        f.write(
            &format!("{n}/pack.toml"),
            &format!("name = \"{n}\"\nversion = \"0.1.0\"\nlicense = \"MIT\"\n"),
        );
    }
    f.write(
        "other/records/contracts.toml",
        "[[contract]]\nid = 2811\nname = \"Bats of Holtburg\"\nprogress = \"%d of 10 bats killed\"\n",
    );
    let file = f.write("sample/records/contracts.toml", SAMPLE);
    f.write(
        "world.toml",
        "key = \"test-world\"\npacks = [\"other\", \"sample\"]\nout = \"build\"\n",
    );
    (f, file)
}

fn open(f: &Fixture) -> Session {
    Session::open(&f.path().join("world.toml"), &f.dats(), Some("sample")).unwrap()
}

/// The contract table as the session has it compiled.
fn compiled(s: &Session) -> ContractTable {
    let bytes = s.compiled().records[&ModernDat::Portal][&CONTRACTS]
        .bytes
        .to_vec();
    ContractTable::decode_payload(DataId(CONTRACTS), &bytes).unwrap()
}

/// Each pack's rows are listed by number with their pack; a field and a flag changed are saved
/// into the row, the file's other lines and comments as they were; the world opened again has
/// them; a new contract takes the number past the pack's highest that nothing has.
#[test]
fn a_contract_is_listed_changed_saved_and_a_new_one_numbered_past_the_packs_highest() {
    let (f, file) = world("contracts-edit");
    let mut s = open(&f);
    let all = contract_views::contracts(s.packs());
    let listed: Vec<(u32, &str)> = all.iter().map(|c| (c.id(), c.pack_name.as_str())).collect();
    assert_eq!(
        listed,
        [(2810, "sample"), (2811, "other"), (2811, "sample")]
    );
    assert_eq!(all[0].text("started"), Some("holtburg_rats"));
    assert_eq!(all[0].at.file, file);

    let text = s.rows_text(&file);
    let changed = contract_views::set(
        text.as_deref(),
        2810,
        &[
            ("description", typed("Kill twenty rats.")),
            ("counter", typed("holtburg_rat_count")),
        ],
    )
    .unwrap();
    s.apply(&Op::WriteTables {
        file: file.clone(),
        text: changed,
    })
    .unwrap();
    s.save().unwrap();
    let want = SAMPLE
        .replace("Kill ten rats.", "Kill twenty rats.")
        .replace(
            "counter = \"holtburg_rats\"",
            "counter = \"holtburg_rat_count\"",
        );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), want);

    let mut s = open(&f);
    let t = compiled(&s);
    assert_eq!(t.contracts[&2810].strings[1], "Kill twenty rats.");
    assert_eq!(t.contracts[&2810].strings[8], "holtburg_rat_count");
    assert_eq!(t.contracts[&2811].strings[0], "Bats of Holtburg");
    assert_eq!(t.contracts[&2811].strings[2], "%d of 10 bats killed");

    let all = contract_views::contracts(s.packs());
    let files: BTreeSet<u32> = [1, 2].into();
    let id = contract_views::free_id(&all, s.target(), &files);
    assert_eq!(id, 2812);
    let text = s.rows_text(&file);
    let new = contract_views::set(text.as_deref(), id, &[("name", typed("Wasps"))]).unwrap();
    s.apply(&Op::WriteTables { file, text: new }).unwrap();
    assert_eq!(compiled(&s).contracts[&2812].strings[0], "Wasps");
}

/// A contract two packs write is said at each pack's row, and a flag no quest registers is said
/// once the world's quests are known.
#[test]
fn a_contract_two_packs_write_and_an_unregistered_flag_are_found() {
    let (f, _) = world("contracts-findings");
    let s = open(&f);
    let all = contract_views::contracts(s.packs());
    let files: BTreeMap<u32, String> = [(1, "Bitter Winter".to_owned())].into();
    let quests: BTreeSet<String> = ["holtburg_rats".to_owned()].into();
    let found: Vec<(usize, String)> = contract_views::findings(&all, &files, Some(&quests))
        .into_iter()
        .filter(|x| x.id == 2811)
        .map(|x| (x.pack, x.text))
        .collect();
    assert_eq!(
        found,
        [
            (0, "contract 2811 is also written by sample".to_owned()),
            (1, "contract 2811 is also written by other".to_owned()),
        ]
    );
    let none_known: BTreeSet<String> = BTreeSet::new();
    let flags: Vec<String> = contract_views::findings(&all, &files, Some(&none_known))
        .into_iter()
        .filter(|x| x.id == 2810)
        .map(|x| x.text)
        .collect();
    assert_eq!(
        flags,
        [
            "contract 2810: started names quest \"holtburg_rats\", which no quest registers",
            "contract 2810: counter names quest \"holtburg_rats\", which no quest registers",
        ]
    );
}
