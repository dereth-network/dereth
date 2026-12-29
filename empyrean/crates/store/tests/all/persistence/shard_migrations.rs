//! Divergence: V550, V-layer-migrations, V-one-time-drops
//! The shard's own data migrations: a shard an older release started stored that release's
//! default for `player_own_position_heartbeat` (off), and opening it turns the stored value on
//! (with the old default's description replaced). A stored true, an operator's own description, a
//! shard that never stored the key and the other options are left as they were; a new shard has
//! nothing to migrate. A character from before version 3 has no layer of its world's migrations
//! recorded, and one recorded is kept. A shard remembers which one-time drops it has made.
//! Fixture: temporary SQLite shard files brought to schema 1 with the store's first migration.

use std::path::{Path, PathBuf};

use empyrean_common::backups;
use empyrean_store::sqlite_shard::{SHARD_MIGRATIONS, SHARD_SCHEMA};
use empyrean_store::upgrade::{self, Schema, UpgradePolicy};
use empyrean_store::{ShardConfigDatabase, SqliteShard};

const HEARTBEAT: &str = "player_own_position_heartbeat";

/// The option's description as a release before version 2 stored it.
const OLD_DESCRIPTION: &str = "With player_server_movement on, a moving player is also sent the server's position of itself every half second, as retail's server sent it. The client only uses it to limit how far it moves before the next one.";

/// The shard schema as Empyrean 0.1.0 to 0.4.4 knew it: its first migration only.
const SHARD_V1: Schema = Schema {
    migrations: SHARD_MIGRATIONS.split_at(1).0,
    ..SHARD_SCHEMA
};

/// A fresh folder for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("store-shard-migrations")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A shard file at schema 1 holding `rows` of `config_properties_boolean`, as an older release
/// left it.
fn at_v1(file: &Path, rows: &[(&str, bool, Option<&str>)]) {
    let (conn, up) = upgrade::open(file, &SHARD_V1, &UpgradePolicy::default()).unwrap();
    assert_eq!((up.from, up.to), (0, 1));
    for (key, value, description) in rows {
        conn.execute(
            "INSERT INTO config_properties_boolean (\"key\", value, description) VALUES (?1, ?2, ?3)",
            rusqlite::params![key, value, description],
        )
        .unwrap();
    }
}

/// The stored row of `key`, as (value, description).
fn stored(shard: &mut SqliteShard, key: &str) -> Option<(bool, Option<String>)> {
    shard.get_bool(key).map(|r| (r.value, r.description))
}

#[test]
fn a_shard_that_stored_the_old_default_opens_with_the_own_position_heartbeat_on() {
    let dir = scratch("old-default");
    let file = dir.join("shard.db");
    at_v1(&file, &[(HEARTBEAT, false, Some(OLD_DESCRIPTION))]);

    let mut shard = SqliteShard::open(&file).unwrap();
    assert_eq!(
        upgrade::version(shard.connection(), &SHARD_SCHEMA).unwrap(),
        SHARD_SCHEMA.current()
    );
    let (value, description) = stored(&mut shard, HEARTBEAT).expect("the row is kept");
    assert!(value, "the stored old default is turned on");
    let description = description.expect("a description");
    assert_ne!(description, OLD_DESCRIPTION);
    assert!(
        description.contains("stops its player after 50 m"),
        "{description}"
    );
    drop(shard);

    // The file was backed up as it was before the migration.
    let backup = backups::newest(&file, None).expect("a backup before the migration");
    assert!(backup
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with(&format!(
            "shard.db.backup-shard-v1-v{}-",
            SHARD_SCHEMA.current()
        )));
    let old = rusqlite::Connection::open(&backup).unwrap();
    empyrean_store::collation::register(&old).unwrap();
    let kept: bool = old
        .query_row(
            "SELECT value FROM config_properties_boolean WHERE \"key\" = ?1",
            [HEARTBEAT],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!kept);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_stored_true_an_absent_key_and_the_other_options_are_left_as_they_were() {
    let dir = scratch("left-alone");

    // On, with the operator's own description.
    let on = dir.join("on.db");
    at_v1(&on, &[(HEARTBEAT, true, Some("ours"))]);
    let mut shard = SqliteShard::open(&on).unwrap();
    assert_eq!(
        stored(&mut shard, HEARTBEAT),
        Some((true, Some("ours".to_owned())))
    );
    drop(shard);

    // Never stored, beside other options stored off: no row is made and theirs are untouched.
    let absent = dir.join("absent.db");
    at_v1(
        &absent,
        &[
            ("server_motion_correction", false, Some(OLD_DESCRIPTION)),
            ("player_server_movement", false, None),
        ],
    );
    let mut shard = SqliteShard::open(&absent).unwrap();
    assert_eq!(
        upgrade::version(shard.connection(), &SHARD_SCHEMA).unwrap(),
        SHARD_SCHEMA.current()
    );
    assert_eq!(stored(&mut shard, HEARTBEAT), None);
    assert_eq!(
        stored(&mut shard, "server_motion_correction"),
        Some((false, Some(OLD_DESCRIPTION.to_owned())))
    );
    assert_eq!(
        stored(&mut shard, "player_server_movement"),
        Some((false, None))
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_new_shard_has_nothing_to_migrate_and_stores_no_option() {
    let dir = scratch("new");
    let file = dir.join("shard.db");
    let mut shard = SqliteShard::open(&file).unwrap();
    assert_eq!(
        upgrade::version(shard.connection(), &SHARD_SCHEMA).unwrap(),
        SHARD_SCHEMA.current()
    );
    assert_eq!(stored(&mut shard, HEARTBEAT), None);
    assert!(shard.get_all_bools().is_empty());
    drop(shard);
    assert!(backups::list(&file, None).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The shard schema as Empyrean 0.5 knew it: its first two migrations.
const SHARD_V2: Schema = Schema {
    migrations: SHARD_MIGRATIONS.split_at(2).0,
    ..SHARD_SCHEMA
};

#[test]
fn a_character_from_before_version_3_has_no_migrated_layer_and_one_recorded_is_kept() {
    use empyrean_store::ShardDatabase as _;
    let dir = scratch("migrated-layer");
    let file = dir.join("shard.db");
    let (conn, up) = upgrade::open(&file, &SHARD_V2, &UpgradePolicy::default()).unwrap();
    assert_eq!((up.from, up.to), (0, 2));
    conn.execute(
        "INSERT INTO \"character\" (id, account_Id, name, is_Plussed, is_Deleted) VALUES (0x50000001, 1, 'Old', 0, 0)",
        [],
    )
    .unwrap();
    drop(conn);

    let mut shard = SqliteShard::open(&file).unwrap();
    assert_eq!(
        upgrade::version(shard.connection(), &SHARD_SCHEMA).unwrap(),
        SHARD_SCHEMA.current()
    );
    let mut old = shard.get_character(0x5000_0001).expect("kept");
    assert_eq!(old.world_migrated, None);
    old.world_migrated = Some("2000-01-dark-thaw".to_owned());
    assert!(shard.save_character(&old));
    drop(shard);

    let mut shard = SqliteShard::open(&file).unwrap();
    assert_eq!(
        shard
            .get_character(0x5000_0001)
            .expect("kept")
            .world_migrated
            .as_deref(),
        Some("2000-01-dark-thaw")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_drop_is_claimed_once_across_connections_and_restarts_of_an_upgraded_shard() {
    use empyrean_store::ShardDatabase as _;
    let dir = scratch("one-time-drops");
    let file = dir.join("shard.db");
    let v3 = Schema {
        migrations: SHARD_MIGRATIONS.split_at(3).0,
        ..SHARD_SCHEMA
    };
    drop(upgrade::open(&file, &v3, &UpgradePolicy::default()).unwrap());
    {
        let mut a = SqliteShard::open(&file).unwrap();
        let mut b = SqliteShard::open(&file).unwrap();
        assert!(a.claim_one_time_drop(42).unwrap());
        assert!(!b.claim_one_time_drop(42).unwrap());
        assert!(b.claim_one_time_drop(43).unwrap());
    }
    {
        let mut reopened = SqliteShard::open(&file).unwrap();
        assert!(!reopened.claim_one_time_drop(42).unwrap());
        assert!(!reopened.claim_one_time_drop(43).unwrap());
        let mut other = SqliteShard::open_in_memory().unwrap();
        assert!(other.claim_one_time_drop(42).unwrap());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rolling_back_a_batch_leaves_a_one_time_drop_available() {
    use empyrean_store::{MemShard, ShardDatabase};
    fn check(db: &mut dyn ShardDatabase) {
        db.begin_batch().unwrap();
        assert!(db.claim_one_time_drop(42).unwrap());
        db.rollback_batch();
        assert!(db.claim_one_time_drop(42).unwrap());
        assert!(!db.claim_one_time_drop(42).unwrap());
    }
    check(&mut MemShard::new());
    check(&mut SqliteShard::open_in_memory().unwrap());
}

/// Divergence: V-server-quests, V-remembered-events
/// What a shard keeps for the whole server reads back as it was written, from a new shard and from
/// one of each earlier version, and a change in a batch rolled back was never made.
#[test]
fn a_shard_of_any_version_keeps_the_servers_quests_claims_and_events() {
    use empyrean_store::server_state::{
        ServerEvent, ServerQuest, ServerQuestClaim, ServerState, ServerStateChange,
    };
    use empyrean_store::{MemShard, ShardDatabase};
    use ServerStateChange::{Event, ForgetEvent, ForgetQuest, Quest, Unclaim};
    let quest = |solves: i32| ServerQuest {
        name: "firstblade".to_owned(),
        num_times_completed: solves,
        last_time_completed: 70,
        layer: "2001-01-month".to_owned(),
    };
    let claim = |character: u32| ServerQuestClaim {
        name: "firstblade".to_owned(),
        character,
        time: 70,
    };
    let event = ServerEvent {
        name: "thegate".to_owned(),
        state: 3,
        row_state: 2,
        layer: String::new(),
        time: 71,
    };
    let check = |db: &mut dyn ShardDatabase| {
        assert_eq!(db.server_state().unwrap(), ServerState::default());
        for change in [
            Quest(quest(1), Some(claim(5))),
            Quest(quest(2), Some(claim(6))),
            Event(event.clone()),
        ] {
            db.change_server_state(&change).unwrap();
        }
        let all = ServerState {
            quests: vec![quest(2)],
            claims: vec![claim(5), claim(6)],
            events: vec![event.clone()],
        };
        assert_eq!(db.server_state().unwrap(), all);

        db.begin_batch().unwrap();
        for change in [
            ForgetQuest("firstblade".to_owned()),
            ForgetEvent("thegate".to_owned()),
        ] {
            db.change_server_state(&change).unwrap();
        }
        assert_eq!(db.server_state().unwrap(), ServerState::default());
        db.rollback_batch();
        assert_eq!(db.server_state().unwrap(), all);

        db.change_server_state(&Unclaim(quest(1), 5)).unwrap();
        let left = db.server_state().unwrap();
        assert_eq!((left.quests, left.claims), (vec![quest(1)], vec![claim(6)]));
    };
    check(&mut MemShard::new());

    let dir = scratch("server-state");
    for version in 0..=SHARD_MIGRATIONS.len() {
        let file = dir.join(format!("v{version}.db"));
        if version > 0 {
            let schema = Schema {
                migrations: SHARD_MIGRATIONS.split_at(version).0,
                ..SHARD_SCHEMA
            };
            drop(upgrade::open(&file, &schema, &UpgradePolicy::default()).unwrap());
        }
        check(&mut SqliteShard::open(&file).unwrap());
        let kept = SqliteShard::open(&file).unwrap().server_state().unwrap();
        assert_eq!(kept.claims, [claim(6)], "from version {version}");
        assert_eq!(
            kept.events,
            std::slice::from_ref(&event),
            "from version {version}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
