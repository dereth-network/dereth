//! Behaviour: none (checks the world database's tooling: what a world shows its players that an install lacks)

use std::collections::BTreeSet;

use yalain_world_db::compile::compile;
use yalain_world_db::lacks::{cell_record, lacks, Holds, Lack, Need};
use yalain_world_db::merge::merge;
use yalain_world_db::rows::read;
use yalain_world_db::Files;

use crate::database::{edit, fixture, Fake};

/// An install that holds everything but what it is said to lack.
struct Without(BTreeSet<Need>);

impl Holds for Without {
    fn writes(&self, table: u32, string: u32) -> bool {
        !self.0.contains(&Need::Text { table, string })
    }

    fn record(&self, id: u32) -> bool {
        !self.0.contains(&Need::Record(id))
    }

    fn cell(&self, id: u32) -> bool {
        !self.0.contains(&Need::Cell(id))
    }
}

/// What the world's rows and its quests (compiled against the made-up install) need that an
/// install without `without` lacks, as (need, file, line, what).
fn lacking(files: &Files, without: &[Need]) -> Vec<(Need, String, usize, String)> {
    let merged = merge(&read(files).unwrap()).unwrap();
    let quests = compile(&merged, &Fake::new()).unwrap().quests.quests;
    let install = Without(without.iter().copied().collect());
    lacks(&merged, files, &quests, &install)
        .into_iter()
        .map(
            |Lack {
                 need,
                 file,
                 line,
                 what,
             }| (need, file, line, what),
        )
        .collect()
}

fn at(need: Need, file: &str, line: usize, what: &str) -> (Need, String, usize, String) {
    (need, file.to_string(), line, what.to_string())
}

const LANDBLOCK: &str = "town/server/landblocks/77B7.toml";
const FIXES: &str = "town-fixes/server/landblocks/77B7.toml";

#[test]
fn an_install_holding_everything_the_world_names_lacks_nothing() {
    assert_eq!(lacking(&fixture(), &[]), Vec::new());
}

#[test]
fn a_string_the_install_cannot_write_is_listed_at_each_row_naming_it() {
    let gate = Need::Text {
        table: 0x2500_1B41,
        string: 0xF3E4_3482,
    };
    let hello = Need::Text {
        table: 0x2500_2AFC,
        string: 0x2824_938C,
    };
    let tell = Need::Text {
        table: 0x2500_2881,
        string: 0x2824_FD4C,
    };
    assert_eq!(
        lacking(&fixture(), &[gate, hello, tell]),
        vec![
            at(gate, LANDBLOCK, 10, "[[object]] name"),
            at(tell, "town/server/quests/40000088.toml", 8, "[[step]] tell"),
            at(hello, "town/server/stores.toml", 1, "[[keeper]] greeting"),
            at(hello, "town/server/talk/470033D0.toml", 1, "[[talk]] line"),
        ]
    );
}

#[test]
fn a_cell_needs_its_rooms_own_record_or_outdoors_its_landblocks() {
    assert_eq!(cell_record(0x07CC_03A6), 0x07CC_03A6);
    assert_eq!(cell_record(0x77B7_0100), 0x77B7_0100);
    assert_eq!(cell_record(0x77B7_0036), 0x77B7_FFFF);
    // The keeper stands outdoors, in 0x77B70036; the inn is in landblock 77B8.
    assert_eq!(
        lacking(
            &fixture(),
            &[Need::Cell(0x77B7_FFFF), Need::Cell(0x77B8_FFFF)]
        ),
        vec![
            at(Need::Cell(0x77B7_FFFF), LANDBLOCK, 1, "[[object]] cell"),
            at(
                Need::Cell(0x77B8_FFFF),
                "town/server/places.toml",
                1,
                "[[place]] cell"
            ),
        ]
    );
}

#[test]
fn only_the_rows_the_world_serves_are_read_not_those_a_later_pack_replaces_or_removes() {
    let mut files = fixture();
    // The town's camp is replaced by the fixes' own, and its sign removed.
    edit(
        &mut files,
        LANDBLOCK,
        "radius = 5.0",
        "radius = 5.0\ncell = 0x77B70105",
    );
    edit(
        &mut files,
        LANDBLOCK,
        "at = [118.0, 112.0, 250.0]",
        "at = [118.0, 112.0, 250.0]\nname = { table = 0x25000001, string = 0x00000001 }",
    );
    let replaced = [
        Need::Cell(0x77B7_0105),
        Need::Text {
            table: 0x2500_0001,
            string: 1,
        },
    ];
    assert_eq!(lacking(&files, &replaced), Vec::new());
    edit(
        &mut files,
        FIXES,
        "radius = 8.0",
        "radius = 8.0\ncell = 0x77B70105",
    );
    assert_eq!(
        lacking(&files, &replaced),
        vec![at(Need::Cell(0x77B7_0105), FIXES, 1, "[[camp]] cell")]
    );
}

#[test]
fn a_picture_and_the_room_a_places_creature_stands_in_are_records_a_row_needs() {
    let mut files = fixture();
    files.insert(
        "town/server/books.toml".into(),
        "[[book]]\ntemplate = 0x4700115B\npicture = 0x41004B93\nprov = { from = \"authored\" }\n"
            .into(),
    );
    edit(
        &mut files,
        "town/server/places.toml",
        "heading = 320.5",
        "heading = 320.5\nholds = 0x77B80105",
    );
    assert_eq!(
        lacking(
            &files,
            &[Need::Record(0x4100_4B93), Need::Cell(0x77B8_0105)]
        ),
        vec![
            at(
                Need::Record(0x4100_4B93),
                "town/server/books.toml",
                1,
                "[[book]] picture"
            ),
            at(
                Need::Cell(0x77B8_0105),
                "town/server/places.toml",
                1,
                "[[place]] holds"
            ),
        ]
    );
}

#[test]
fn a_quests_name_description_and_journal_entries_are_text_it_needs() {
    let text = |string: u32| Need::Text {
        table: 0x2500_17EE,
        string,
    };
    let needs = [
        text(0xA860_7CEC),
        text(0x6C45_9364),
        text(0x2E5C_1E52),
        text(0x2E5F_1E52),
    ];
    let quest = "town/server/quests/40000088.toml";
    assert_eq!(
        lacking(&fixture(), &needs),
        vec![
            at(
                text(0x2E5C_1E52),
                quest,
                1,
                "quest 0x40000088 journal entry 1"
            ),
            at(
                text(0x2E5F_1E52),
                quest,
                1,
                "quest 0x40000088 journal entry 2"
            ),
            at(text(0x6C45_9364), quest, 1, "quest 0x40000088 description"),
            at(text(0xA860_7CEC), quest, 1, "quest 0x40000088 name"),
        ]
    );
}
