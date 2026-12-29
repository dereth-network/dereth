//! Divergence: V-server-quests, V-remembered-events
//! The quests a world counts for the whole server and the events it remembers ride in its pack and
//! its overlay, and a world that marks none is packed as before.
//! Fixture: synthetic content and the shared SQL overlay fixture.

use crate::support::overlay_fixture::*;
use empyrean_content::models::world::{Event, Quest};
use empyrean_content::overlay::file::FORMAT_SERVER_MARKS;
use empyrean_content::pack::format::{FLAG_INDEX_SORTED, FLAG_SERVER_MARKS};
use empyrean_content::server_marks::{RememberedEvent, ServerMarks, ServerQuest};
use empyrean_content::{PackError, WorldContent};

fn packed(marked: bool) -> Vec<u8> {
    let mut content = WorldContent {
        quests: vec![Quest {
            id: 1,
            name: "FirstBlade".to_owned(),
            max_solves: 1,
            ..Quest::default()
        }],
        events: vec![Event {
            id: 1,
            name: "TheGate".to_owned(),
            state: 2,
            ..Event::default()
        }],
        ..WorldContent::default()
    };
    if marked {
        let marks = &mut content.marks;
        (marks.quests).insert("firstblade".to_owned(), ServerQuest::First);
        (marks.events).insert("thegate".to_owned(), RememberedEvent::UntilChanged);
    }
    content.to_pack([0; 16]).unwrap().0
}

#[test]
fn marks_ride_beside_rows_that_are_packed_as_before() {
    let [plain, marked] = [false, true].map(|m| Pack::from_bytes(packed(m)).unwrap());
    marked.verify_hash().unwrap();
    assert_eq!(plain.header().flags, FLAG_INDEX_SORTED);
    assert_eq!(plain.count(TableId::SERVER_MARKS), 0);
    assert_eq!(marked.header().flags, FLAG_INDEX_SORTED | FLAG_SERVER_MARKS);
    for table in [TableId::QUEST, TableId::EVENT] {
        assert_eq!(plain.raw(table, 1).unwrap(), marked.raw(table, 1).unwrap());
    }

    let marks = PackContent::new(marked).get_server_marks();
    assert_eq!(marks.quest("FIRSTBLADE"), Some(ServerQuest::First));
    assert!(marks.remembers("TheGate"));
    assert!(!marks.remembers("FirstBlade") && marks.quest("TheGate").is_none());
    let none = PackContent::new(plain).get_server_marks();
    assert_eq!(*none, ServerMarks::default());
}

#[test]
fn a_pack_cannot_drop_its_marks_without_a_word() {
    for (marked, wrong) in [
        (true, FLAG_INDEX_SORTED),
        (false, FLAG_INDEX_SORTED | FLAG_SERVER_MARKS),
    ] {
        let mut bytes = packed(marked);
        bytes[0x10..0x14].copy_from_slice(&wrong.to_le_bytes());
        assert!(matches!(
            Pack::from_bytes(bytes),
            Err(PackError::HeaderField {
                field: "server marks table capability",
                ..
            })
        ));
    }
}

#[test]
fn an_overlay_changes_the_marks_and_keeps_them_over_a_restart() {
    let dir = tmp("server-marks");
    let table = "CREATE TABLE empyrean_server_marks (id int unsigned NOT NULL, profile mediumtext NOT NULL, PRIMARY KEY (id));";
    let json = r#"{"quests":{"firstblade":"total"}}"#;
    {
        let (db, overlay) = open(&dir);
        assert_eq!(db.get_server_marks().quest("FirstBlade"), None);
        let sql = format!("{table} INSERT INTO empyrean_server_marks VALUES (1,'{json}');");
        overlay.import_sql(sql.as_bytes(), "marks.sql").unwrap();
        assert_eq!(
            db.get_server_marks().quest("FirstBlade"),
            Some(ServerQuest::Total)
        );
        let again = "UPDATE empyrean_server_marks SET profile='{}' WHERE id=1;";
        overlay.import_sql(again.as_bytes(), "none.sql").unwrap();
        assert_eq!(db.get_server_marks().quest("FirstBlade"), None, "live");
        let back = format!("UPDATE empyrean_server_marks SET profile='{json}' WHERE id=1;");
        overlay.import_sql(back.as_bytes(), "back.sql").unwrap();
    }
    let (db, _overlay) = open(&dir);
    assert_eq!(
        db.get_server_marks().quest("FirstBlade"),
        Some(ServerQuest::Total)
    );
    let connection = rusqlite::Connection::open(dir.join("overlay.sqlite")).unwrap();
    let format: String = connection
        .query_row("SELECT value FROM meta WHERE key='format'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(format, FORMAT_SERVER_MARKS, "an older reader refuses it");
}
