//! Behaviour: none (tooling: ACE's players and accounts read from its database dumps)
//! ACE: Source/ACE.Database/Models/Shard/ShardDbContext.cs::ShardDbContext, and the Auth one beside it
//! Dumps of `ace_auth` and `ace_shard` become the two files the server keeps: every table and column,
//! each value the same when the server reads it. What can't be kept is counted and named, and the
//! read goes on.
//! Fixture: small dumps written by hand as `mysqldump` and `mariadb-dump` write them, over ACE's own
//! `CREATE TABLE`s.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

use empyrean_common::account_defaults::AccountDefaults;
use empyrean_common::clock::VirtualClock;
use empyrean_common::dotnet::datetime::DotNetDateTime;
use empyrean_content::import::players::moved::{Moved, RenamedCharacter, Setting, Totals};
use empyrean_content::import::players::{
    self, tables, Count, Database, Kind, LeftOut, Mended, Players, PlayersError, Reader, Table, Why,
};
use empyrean_store::{AuthDatabase, ShardDatabase, SqliteAuth, SqliteShard};
use rusqlite::types::Value as Stored;

const AUTH: &str = include_str!("../../../src/import/players/ace_auth.sql");
const SHARD: &str = include_str!("../../../src/import/players/ace_shard.sql");
const END: &str = "-- Dump completed on 2026-12-31 23:59:59\n";

/// A temporary folder, removed with the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "empyrean-ace-players-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn reader(&self) -> Reader {
        Reader::create(&self.0.join("auth.db"), &self.0.join("shard.db")).unwrap()
    }

    fn read(&self, dumps: &[&[u8]]) -> Result<Players, PlayersError> {
        let mut r = self.reader();
        for (i, d) in dumps.iter().enumerate() {
            r.read(&format!("dump {i}"), *d)?;
        }
        r.finish()
    }

    fn auth(&self) -> SqliteAuth {
        let clock = VirtualClock::new(DotNetDateTime::new(2027, 1, 1));
        let config = AccountDefaults {
            password_hash_work_factor: 4,
            ..AccountDefaults::default()
        };
        SqliteAuth::open(self.0.join("auth.db"), config, Arc::new(clock)).unwrap()
    }

    fn shard(&self) -> SqliteShard {
        SqliteShard::open(self.0.join("shard.db")).unwrap()
    }

    fn sql(&self, file: &str, sql: &str) -> Vec<Vec<Stored>> {
        let conn = rusqlite::Connection::open(self.0.join(file)).unwrap();
        empyrean_store::collation::register(&conn).unwrap();
        let mut stmt = conn.prepare(sql).unwrap();
        let n = stmt.column_count();
        let rows = stmt.query_map([], |r| (0..n).map(|i| r.get(i)).collect());
        rows.unwrap().map(Result::unwrap).collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn dump(schema: &str, rows: &str) -> Vec<u8> {
    format!("{schema}\n{rows}\n{END}").into_bytes()
}

fn auth_dump(rows: &str) -> Vec<u8> {
    let levels = "INSERT INTO `accesslevel` VALUES (0,'Player',''),(1,'Advocate',''),\
                  (2,'Sentinel','Sentinel'),(3,'Envoy','Envoy'),(4,'Developer',''),(5,'Admin','Admin');\n";
    dump(AUTH, &format!("{levels}{rows}"))
}

fn read(name: &str, auth: &str, shard: &str) -> (Folder, Players) {
    let f = Folder::new(name);
    let found = f
        .read(&[&auth_dump(auth), &dump(SHARD, shard)])
        .expect("the dumps read");
    (f, found)
}

fn character(id: u32, name: &str, deleted: bool) -> String {
    format!(
        "INSERT INTO `character` VALUES ({id},1,'{name}','\\0','{}',0,0,0,0,0,NULL,16383,0,0);\n",
        if deleted { '\u{1}' } else { '0' }
    )
}

fn text(s: &str) -> Stored {
    Stored::Text(s.to_owned())
}

/// A column's least and greatest value: how a dump writes it, and how it is stored.
fn ends(kind: Kind, greatest: bool) -> (Vec<u8>, Stored) {
    let plain = |s: &str, v: Stored| (s.as_bytes().to_vec(), v);
    match (kind, greatest) {
        (Kind::Bit, false) => plain("'\\0'", Stored::Integer(0)),
        (Kind::Bit, true) => plain("'\u{1}'", Stored::Integer(1)),
        (
            Kind::Int {
                bits: 64,
                unsigned: true,
            },
            true,
        ) => plain("18446744073709551615", Stored::Integer(-1)),
        (Kind::Int { unsigned: true, .. }, false) => plain("0", Stored::Integer(0)),
        (Kind::Int { bits, unsigned }, _) => {
            let half = 1i128 << (bits - 1);
            let n = match (unsigned, greatest) {
                (true, _) => half * 2 - 1,
                (false, true) => half - 1,
                (false, false) => -half,
            };
            plain(&n.to_string(), Stored::Integer(i64::try_from(n).unwrap()))
        }
        (Kind::Float, false) => plain("-3.40282e38", Stored::Real(f64::from(-3.40282e38_f32))),
        (Kind::Float, true) => plain("0.1", Stored::Real(f64::from(0.1_f32))),
        (Kind::Double, false) => plain("-1.7976931348623157e308", Stored::Real(f64::MIN)),
        (Kind::Double, true) => plain("0.1", Stored::Real(0.1)),
        (Kind::Text, false) => plain("''", text("")),
        (Kind::Text, true) => plain(
            "'It\\'s \\\"Zoë\\\"\\r\\n\\\\ 龍;'",
            text("It's \"Zoë\"\r\n\\ 龍;"),
        ),
        (Kind::Bytes, false) => plain("_binary ''", Stored::Blob(Vec::new())),
        (Kind::Bytes, true) => (
            b"_binary '\\0\xFF\\Z\\n\\'\x80'".to_vec(),
            Stored::Blob(vec![0, 0xFF, 0x1A, b'\n', b'\'', 0x80]),
        ),
        (Kind::Date, false) => plain("'0001-01-01 00:00:00'", Stored::Integer(0)),
        (Kind::Date, true) => plain(
            "'9999-12-31 23:59:59'",
            Stored::Integer(3_155_378_975_990_000_000),
        ),
    }
}

/// Three rows of `t`: the least values, the greatest, and as many NULLs as it may have.
fn three_rows(t: &Table) -> (Vec<u8>, Vec<Vec<Stored>>) {
    let mut sql = format!("INSERT INTO `{}` VALUES ", t.name).into_bytes();
    let mut stored = Vec::new();
    for row in 0..3u8 {
        sql.extend_from_slice(if row == 0 { b"(" } else { b"),(" });
        let mut values = Vec::new();
        for (i, c) in t.columns.iter().enumerate() {
            if i > 0 {
                sql.push(b',');
            }
            let (mut written, mut value) = match row {
                2 if !c.not_null => (b"NULL".to_vec(), Stored::Null),
                // Which of its tables the server looks in for a thing.
                _ if c.name == "populated_Collection_Flags" => ends(c.kind, true),
                _ => ends(c.kind, row == 1),
            };
            // Keys tell the rows apart, and one thing owns all: biota 1, character 1, emote 1.
            let owner = [
                "object_Id",
                "character_Id",
                "emote_Id",
                "allegiance_Id",
                "house_Id",
            ];
            if owner.contains(&c.name.as_str()) || c.name == "account_Id" || c.name == "accessLevel"
            {
                (written, value) = (b"1".to_vec(), Stored::Integer(1));
            }
            if t.key.contains(&c.name)
                || ["page_Id", "order", "key", "accountName"].contains(&&*c.name)
            {
                let n = row + 1;
                let owns = owner.contains(&c.name.as_str())
                    && t.key.iter().any(|k| !owner.contains(&k.as_str()));
                if c.kind == Kind::Text {
                    (written, value) = (format!("'k{n}'").into_bytes(), text(&format!("k{n}")));
                } else if !owns {
                    (written, value) = (n.to_string().into_bytes(), Stored::Integer(n.into()));
                }
            }
            sql.extend_from_slice(&written);
            values.push(value);
        }
        stored.push(values);
    }
    sql.extend_from_slice(b");\n");
    (sql, stored)
}

#[test]
fn every_column_of_ace_keeps_its_least_and_greatest_value_and_null() {
    let f = Folder::new("ends");
    let mut dumps = BTreeMap::from([("auth", AUTH.as_bytes().to_vec()), ("shard", SHARD.into())]);
    let mut wanted = Vec::new();
    for t in tables() {
        let (sql, rows) = three_rows(t);
        let to = match t.database {
            Database::Auth => "auth",
            Database::Shard => "shard",
        };
        dumps.get_mut(to).unwrap().extend_from_slice(&sql);
        wanted.push((to, t, rows));
    }
    let dumps: Vec<&[u8]> = dumps.values().map(Vec::as_slice).collect();
    let found = f.read(&dumps).unwrap();
    assert_eq!(found.left_out, BTreeMap::new());
    assert_eq!(found.mended, BTreeMap::new());
    for (to, t, rows) in wanted {
        let columns: Vec<String> = t
            .columns
            .iter()
            .map(|c| format!("\"{}\"", c.name))
            .collect();
        let sql = format!(
            "SELECT {} FROM \"{}\" ORDER BY rowid",
            columns.join(","),
            t.name
        );
        assert_eq!(f.sql(&format!("{to}.db"), &sql), rows, "{}", t.name);
        assert_eq!(
            found.tables[&t.name],
            Count {
                read: 3,
                written: 3
            },
            "{}",
            t.name
        );
    }

    // The server reads each of them.
    let mut shard = f.shard();
    let biota = shard
        .get_biota(1, true)
        .expect("the server reads the biota");
    assert_eq!(biota.biota_properties_int.len(), 3);
    let motions: Vec<Option<u32>> = biota.biota_properties_emote[0]
        .biota_properties_emote_action
        .iter()
        .map(|a| a.motion)
        .collect();
    assert_eq!(motions, [Some(0), Some(u32::MAX), None]);
    let c = shard
        .get_character(2)
        .expect("the server reads the character");
    assert_eq!(c.delete_time, u64::MAX);
    assert_eq!(c.name, "It's \"Zoë\"\r\n\\ 龍;");
    assert_eq!(
        c.gameplay_options.unwrap(),
        [0, 0xFF, 0x1A, b'\n', b'\'', 0x80]
    );
}

/// The first lines of a dump of each program, old and new.
const HEADS: [(&str, &str); 4] = [
    (
        "MySQL 5.7",
        "-- MySQL dump 10.13  Distrib 5.7.40, for Win64 (x86_64)\n--\n\
         /*!40101 SET @OLD_CHARACTER_SET_CLIENT=@@CHARACTER_SET_CLIENT */;\n\
         /*!40101 SET NAMES utf8 */;\n",
    ),
    (
        "MySQL 8.4",
        "-- MySQL dump 10.13  Distrib 8.4.3, for Linux (x86_64)\n--\n\
         /*!50503 SET NAMES utf8mb4 */;\n\
         SET @MYSQLDUMP_TEMP_LOG_BIN = @@SESSION.SQL_LOG_BIN;\n\
         SET @@GLOBAL.GTID_PURGED=/*!80000 '+'*/ '';\n\
         CREATE DATABASE /*!32312 IF NOT EXISTS*/ `ace` /*!40100 DEFAULT CHARACTER SET utf8mb4 */ \
         /*!80016 DEFAULT ENCRYPTION='N' */;\nUSE `ace`;\n",
    ),
    (
        "MariaDB 10.5",
        "-- MariaDB dump 10.19  Distrib 10.5.18-MariaDB, for debian-linux-gnu (x86_64)\n--\n\
         /*!40101 SET NAMES utf8mb4 */;\n",
    ),
    (
        "MariaDB 11.8",
        "/*M!999999\\- enable the sandbox mode */ \n\
         -- MariaDB dump 10.19-11.8.2-MariaDB, for Win64 (AMD64)\n--\n\
         /*!40101 SET NAMES utf8mb4 */;\n\
         /*M!100616 SET @OLD_NOTE_VERBOSITY=@@NOTE_VERBOSITY, NOTE_VERBOSITY=0 */;\n",
    ),
];

/// ACE's tables as another release of the program writes them.
fn schema_as(name: &str, schema: &str) -> String {
    let mut s = schema.to_owned();
    if name != "MySQL 8.4" {
        // Only MySQL 8 leaves out the widths of whole numbers.
        for (new, old) in [
            ("` smallint", "` smallint(5)"),
            ("` tinyint", "` tinyint(3)"),
            ("` bigint", "` bigint(20)"),
            ("` int", "` int(10)"),
        ] {
            s = s.replace(new, old);
        }
    }
    if name.starts_with("MariaDB") {
        s = s
            .replace("DEFAULT '0'", "DEFAULT 0")
            .replace(
                "CHARSET=utf8mb4",
                "CHARSET=utf8mb4 COLLATE=utf8mb4_uca1400_ai_ci",
            )
            .replace("DEFAULT CURRENT_TIMESTAMP", "DEFAULT current_timestamp()");
    }
    s
}

#[test]
fn a_dump_of_either_program_old_or_new_reads_the_same() {
    for (i, (name, head)) in HEADS.iter().enumerate() {
        let f = Folder::new(&format!("programs{i}"));
        let (bit, bytes) = if name.ends_with("8.4") {
            // As `--hex-blob` writes them.
            ("0x01", "0x7F000001")
        } else {
            ("'\u{1}'", "'\u{7f}\\0\\0\u{1}'")
        };
        // MariaDB's writes what the two generated columns hold too, and names no columns.
        let (columns, text, none) = if name.starts_with("MariaDB") {
            ("", "'127.0.0.1',", "NULL,")
        } else {
            (
                "(`accountId`, `accountName`, `passwordHash`, `passwordSalt`, `accessLevel`, \
                 `email_Address`, `create_Time`, `create_I_P`, `last_Login_Time`, \
                 `last_Login_I_P`, `total_Times_Logged_In`, `banned_Time`, \
                 `banned_By_Account_Id`, `ban_Expire_Time`, `ban_Reason`) ",
                "",
                "",
            )
        };
        let end = if name.ends_with("11.8") {
            "/*M!100616 SET NOTE_VERBOSITY=@OLD_NOTE_VERBOSITY */;\n"
        } else {
            ""
        };
        let auth = format!(
            "{head}{}LOCK TABLES `account` WRITE;\n/*!40000 ALTER TABLE `account` DISABLE KEYS */;\n\
             INSERT INTO `accesslevel` VALUES (0,'Player',''),(5,'Admin','Admin');\n\
             INSERT INTO `account` {columns}VALUES (7,'tester','h','use bcrypt',5,NULL,\
             '2020-02-29 12:34:56',{bytes},{text}NULL,NULL,{none}3,NULL,NULL,NULL,NULL);\n\
             UNLOCK TABLES;\n{end}{END}",
            schema_as(name, AUTH)
        );
        let shard = format!(
            "{head}{}INSERT INTO `character` VALUES (1342177281,7,'Someone',{bit},'\\0',0,1.5e9,2,\
             -2147483648,0,NULL,16383,0,0);\n{end}{END}",
            schema_as(name, SHARD)
        );
        let found = f.read(&[auth.as_bytes(), shard.as_bytes()]).expect(name);
        assert_eq!(found.skipped_statements, BTreeMap::new(), "{name}");
        assert_eq!(found.without_end, Vec::<String>::new(), "{name}");
        assert_eq!(found.unknown_columns, BTreeMap::new(), "{name}");

        let account = f.auth().get_account_by_name("tester").expect(name);
        assert_eq!(account.account_id, 7, "{name}");
        assert_eq!(account.access_level, 5, "{name}");
        assert_eq!(account.create_ip, Some(vec![127, 0, 0, 1]), "{name}");
        let made = DotNetDateTime::new_hms(2020, 2, 29, 12, 34, 56);
        assert_eq!(account.create_time, made, "{name}");
        let c = f.shard().get_character(0x5000_0001).expect(name);
        assert_eq!((c.name.as_str(), c.is_plussed), ("Someone", true), "{name}");
        assert_eq!(c.character_options_1, i32::MIN, "{name}");
    }
}

#[test]
fn a_password_of_either_kind_lets_its_player_in_the_first_time() {
    // SHA-512 of the password and the salt, as ACE kept them until 2019, and bcrypt since.
    let old = empyrean_store::models::auth::Account {
        password_salt: "c2FsdHNhbHQ=".to_owned(),
        ..Default::default()
    };
    let sha = empyrean_store::models::auth::account_extensions::get_password_hash_legacy(
        &old,
        "swordfish",
    );
    let bcrypt = empyrean_store::bcrypt_provider::BCryptProvider::hash_password("sesame", 4);
    let rest = "0,NULL,'2019-01-01 00:00:00',NULL,NULL,NULL,0,NULL,NULL,NULL,NULL";
    let rows = format!(
        "INSERT INTO `account` (`accountId`,`accountName`,`passwordHash`,`passwordSalt`,\
         `accessLevel`,`email_Address`,`create_Time`,`create_I_P`,`last_Login_Time`,\
         `last_Login_I_P`,`total_Times_Logged_In`,`banned_Time`,`banned_By_Account_Id`,\
         `ban_Expire_Time`,`ban_Reason`) VALUES (1,'old','{sha}','c2FsdHNhbHQ=',{rest}),\
         (2,'new','{bcrypt}','use bcrypt',{rest});\n"
    );
    let (f, _) = read("passwords", &rows, "");
    let mut auth = f.auth();
    for (name, password) in [("old", "swordfish"), ("new", "sesame")] {
        let mut account = auth.get_account_by_name(name).unwrap();
        assert!(!account.password_matches("wrong", &mut auth), "{name}");
        assert!(account.password_matches(password, &mut auth), "{name}");
    }
}

fn account(id: u32, name: &str, level: u32) -> String {
    format!(
        "INSERT INTO `account` (`accountId`,`accountName`,`passwordHash`,`passwordSalt`,\
         `accessLevel`,`create_Time`,`email_Address`,`create_I_P`,`last_Login_Time`,`last_Login_I_P`,\
         `total_Times_Logged_In`,`banned_Time`,`banned_By_Account_Id`,`ban_Expire_Time`,\
         `ban_Reason`) VALUES ({id},'{name}','h','use bcrypt',{level},'2020-01-01 00:00:00',\
         NULL,NULL,NULL,NULL,0,NULL,NULL,NULL,NULL);\n"
    )
}

/// MariaDB's older collation, which ACE's tables can have, compares `ß` with `s`; ours with `ss`.
#[test]
fn names_that_are_one_name_here_are_listed_and_the_read_goes_on() {
    let accounts = [
        account(1, "strasse", 0),
        account(2, "Straße", 0),
        account(3, "strasse-2", 0),
    ];
    let quests = "INSERT INTO `character_properties_quest_registry` VALUES (10,'Gross',5,1),\
                  (10,'Groß',6,2),(11,'Groß',7,1);\n";
    let going =
        character(14, "Strasse", false).replace(",0,0,0,0,0,NULL", ",1700000000,0,0,0,0,NULL");
    let shard = [
        character(10, "Strasse", false),
        character(11, "Straße", false),
        character(12, "Strasse", true),
        character(13, "Strase", false),
        going,
        quests.to_owned(),
    ];
    let (f, found) = read("names", &accounts.concat(), &shard.concat());
    // Not `Straße-2`, which the third account has and keeps.
    let renamed = players::RenamedAccount {
        id: 2,
        was: "Straße".to_owned(),
        is: "Straße-3".to_owned(),
    };
    assert_eq!(found.renamed_accounts, [renamed]);
    let id = |name: &str| f.auth().get_account_by_name(name).unwrap().account_id;
    assert_eq!([id("strasse"), id("Straße-3"), id("strasse-2")], [1, 2, 3]);
    assert_eq!(
        found.tables["account"],
        Count {
            read: 3,
            written: 3
        }
    );
    // Nor those deleted, or waiting to be.
    assert_eq!(
        found.same_names,
        [vec![(10, "Strasse".to_owned()), (11, "Straße".to_owned())]]
    );
    assert_eq!(
        found.tables["character"],
        Count {
            read: 5,
            written: 5
        }
    );
    let out = LeftOut {
        rows: 1,
        named: vec!["character_Id 10, quest_Name \"Groß\"".to_owned()],
    };
    let table = "character_properties_quest_registry".to_owned();
    assert_eq!(
        found.left_out,
        BTreeMap::from([((table.clone(), Why::SameKey), out)])
    );
    assert_eq!(
        found.tables[&table],
        Count {
            read: 3,
            written: 2
        }
    );
}

#[test]
fn what_we_have_no_place_for_is_named_with_its_rows() {
    let shard = SHARD.replace(
        "  `total_Logins` int",
        "  `favorite_Color` varchar(20) DEFAULT NULL,\n  `total_Logins` int",
    );
    let rows = "INSERT INTO `character` VALUES (1,1,'A','\\0','\\0',0,0,'red',0,0,0,NULL,0,0,0),\
                (2,1,'B','\\0','\\0',0,0,NULL,0,0,0,NULL,0,0,0);\n\
                CREATE TABLE `bank` (`id` int NOT NULL);\nINSERT INTO `bank` VALUES (1),(2),(3);\n\
                CREATE TABLE `quest` (`id` int NOT NULL);\nINSERT INTO `quest` VALUES (1);\n\
                CREATE TRIGGER `t` AFTER INSERT ON `bank` FOR EACH ROW SET @a = 1;\n";
    let f = Folder::new("unknown");
    let found = f.read(&[&auth_dump(""), &dump(&shard, rows)]).unwrap();
    let column = ("character".to_owned(), "favorite_Color".to_owned());
    assert_eq!(found.unknown_columns, BTreeMap::from([(column, 1)]));
    assert_eq!(
        found.unknown_tables,
        BTreeMap::from([("bank".to_owned(), 3)])
    );
    assert_eq!(
        found.world_tables,
        BTreeMap::from([("quest".to_owned(), 1)])
    );
    assert_eq!(found.skipped_statements["CREATE TRIGGER"], 1);
    assert_eq!(f.shard().get_character(1).unwrap().name, "A");
}

#[test]
fn a_row_that_belongs_to_nothing_is_left_out_with_what_belongs_to_it() {
    let shard = "INSERT INTO `biota` VALUES (5,1,1,0);\n\
                 INSERT INTO `biota_properties_int` VALUES (5,1,1),(6,1,1),(6,2,1);\n\
                 INSERT INTO `biota_properties_emote` VALUES (1,6,1,1,NULL,NULL,NULL,NULL,NULL,NULL,NULL);\n\
                 INSERT INTO `biota_properties_emote_action` (`id`,`emote_Id`) VALUES (1,1);\n";
    // The action's row names two columns only, so its dump is not ACE's.
    let f = Folder::new("alone-short");
    let e = f.read(&[&auth_dump(""), &dump(SHARD, shard)]).unwrap_err();
    assert!(
        e.to_string()
            .contains("`biota_properties_emote_action`.`order`"),
        "{e}"
    );

    let nulls = vec!["NULL"; 35].join(",");
    let action =
        format!("INSERT INTO `biota_properties_emote_action` VALUES (1,1,0,1,0,0,{nulls});\n");
    let shard = shard.replace(
        "INSERT INTO `biota_properties_emote_action` (`id`,`emote_Id`) VALUES (1,1);\n",
        &action,
    );
    let (f, found) = read("alone", &account(1, "a", 9), &shard);
    let out = |t: &str, of: &str, named: &[&str]| {
        let left = LeftOut {
            rows: named.len() as u64,
            named: named.iter().map(|&n| n.to_owned()).collect(),
        };
        ((t.to_owned(), Why::Alone { of: of.to_owned() }), left)
    };
    assert_eq!(
        found.left_out,
        BTreeMap::from([
            out(
                "biota_properties_int",
                "biota",
                &["object_Id 6, type 1", "object_Id 6, type 2"]
            ),
            out("biota_properties_emote", "biota", &["id 1"]),
            out(
                "biota_properties_emote_action",
                "biota_properties_emote",
                &["id 1"]
            ),
        ])
    );
    assert_eq!(
        found.tables["biota_properties_int"],
        Count {
            read: 3,
            written: 1
        }
    );
    // Nobody is left without an account over a level that isn't there.
    assert_eq!(found.accounts_without_level, [1]);
    assert_eq!(f.auth().get_account_by_name("a").unwrap().access_level, 0);
}

#[test]
fn a_value_that_cannot_be_kept_leaves_its_row_out_and_one_that_can_is_mended() {
    let mut shard = b"INSERT INTO `biota` VALUES (1,1,1,-1),(2,99999999999,1,0),(3,1,1,0);\n\
                      INSERT INTO `biota_properties_string` VALUES (1,1,'caf\xE9');\n"
        .to_vec();
    shard.splice(0..0, SHARD.bytes());
    shard.extend_from_slice(END.as_bytes());
    let auth = account(1, "a", 0).replace("2020-01-01 00:00:00", "0000-00-00 00:00:00");
    let f = Folder::new("values");
    let found = f.read(&[&auth_dump(&auth), &shard]).unwrap();
    let why = Why::Value {
        column: "weenie_Class_Id".to_owned(),
        expected: "a whole number the column holds",
    };
    let out = &found.left_out[&("biota".to_owned(), why)];
    assert_eq!((out.rows, out.named[0].as_str()), (1, "id 2"));
    let mended = |t: &str, c: &str, how| ((t.to_owned(), c.to_owned(), how), 1);
    assert_eq!(
        found.mended,
        BTreeMap::from([
            mended("account", "create_Time", Mended::Date),
            mended("biota", "populated_Collection_Flags", Mended::Sign),
            mended("biota_properties_string", "value", Mended::Text),
        ])
    );
    let flags = f.sql(
        "shard.db",
        "SELECT populated_Collection_Flags FROM biota WHERE id = 1",
    );
    assert_eq!(flags, [[Stored::Integer(0xFFFF_FFFF)]]);
}

#[test]
fn an_old_shards_signed_motion_is_the_same_motion() {
    let schema = SHARD.replace("`motion` int unsigned", "`motion` int");
    assert_ne!(schema, SHARD);
    let nulls = vec!["NULL"; 34].join(",");
    let rows = format!(
        "INSERT INTO `biota` VALUES (5,1,1,4294967295);\n\
         INSERT INTO `biota_properties_emote` VALUES (1,5,1,1,NULL,NULL,NULL,NULL,NULL,NULL,NULL);\n\
         INSERT INTO `biota_properties_emote_action` VALUES (1,1,0,1,0,0,-2147483588,{nulls});\n"
    );
    let f = Folder::new("motion");
    f.read(&[&auth_dump(""), &dump(&schema, &rows)]).unwrap();
    let biota = f.shard().get_biota(5, true).unwrap();
    let action = &biota.biota_properties_emote[0].biota_properties_emote_action[0];
    assert_eq!(action.motion, Some(0x8000_003C));
}

#[test]
fn one_dump_may_hold_both_databases_but_not_a_table_twice() {
    let f = Folder::new("one");
    let both = [
        auth_dump(&account(1, "a", 0)),
        dump(SHARD, &character(1, "A", false)),
    ]
    .concat();
    f.read(&[&both]).unwrap();
    assert_eq!(f.shard().get_character(1).unwrap().name, "A");

    let f = Folder::new("twice");
    let shard = dump(SHARD, "");
    let e = f.read(&[&auth_dump(""), &shard, &shard]).unwrap_err();
    assert!(
        matches!(e, PlayersError::Twice { ref table, .. } if table == "biota"),
        "{e}"
    );
}

#[test]
fn a_file_that_is_not_a_whole_dump_is_told_apart() {
    let utf16: Vec<u8> = "-- MySQL"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let bom = [&[0xFF, 0xFE], utf16.as_slice()].concat();
    for (file, says) in [
        (&b""[..], "empty"),
        (&utf16, "UTF-16"),
        (&bom, "UTF-16"),
        (&[0x1F, 0x8B, 8, 0], "compressed"),
    ] {
        let f = Folder::new("not-a-dump");
        let e = f.read(&[file]).unwrap_err().to_string();
        assert!(e.contains(says), "{e}");
    }

    let f = Folder::new("half");
    let e = f.read(&[&auth_dump("")]).unwrap_err();
    assert!(matches!(&e, PlayersError::Lacks(l) if l.len() == 40), "{e}");

    // Cut short between two statements it reads, so the missing last line is told.
    let f = Folder::new("cut");
    let mut with_mark = vec![0xEF, 0xBB, 0xBF];
    with_mark.extend(auth_dump(""));
    let found = f.read(&[&with_mark, SHARD.as_bytes()]).unwrap();
    assert_eq!(found.without_end, ["dump 1"]);

    let f = Folder::new("there");
    drop(f.reader());
    let again = Reader::create(&f.0.join("auth.db"), &f.0.join("shard.db"));
    assert!(matches!(again, Err(PlayersError::Exists(_))));
}

#[test]
fn rows_left_out_are_counted_past_the_hundred_that_are_named() {
    let mut rows = String::from("INSERT INTO `biota_properties_int` VALUES (1,1,1)");
    for i in 2..=250 {
        write!(rows, ",({i},1,1)").unwrap();
    }
    let (_f, found) = read("many", "", &format!("{rows};\n"));
    let out = found.left_out.values().next().unwrap();
    assert_eq!((out.rows, out.named.len()), (250, 100));
}

/// A house in the world, its hook with a sword on it, and a sword in a chest that is gone.
fn housed(owner: u32) -> String {
    format!(
        "INSERT INTO `biota` VALUES ({owner},1,10,0),(2057000000,1909,53,0),(2057000001,10000,56,0),\
         (2147483649,200,6,0),(2147483650,200,6,0),(2147483651,21,14,0);\n\
         INSERT INTO `biota_properties_i_i_d` VALUES (2057000000,32,{owner}),({owner},26,10),\
         (2147483649,2,2057000001),(2147483650,2,2147480000);\n\
         INSERT INTO `biota_properties_d_i_d` VALUES (2057000000,42,7001),(2057000001,42,7001);\n\
         INSERT INTO `biota_properties_string` VALUES ({owner},1,'Straße'),(2057000000,36,'Straße'),\
         (2147483649,1,'Straße');\n"
    )
}

#[test]
fn what_moved_is_counted_and_the_younger_of_one_name_gets_another() {
    let mut pending = character(14, "Strasse II", false);
    pending = pending.replace(",0,0,0,0,0,NULL", ",1700000000,0,0,0,0,NULL");
    let shard = [
        character(10, "Strasse", false),
        character(11, "Straße", false),
        character(12, "Strasse", true),
        pending,
        housed(11),
    ];
    let (f, found) = read("moved", &account(1, "a", 0), &shard.concat());
    let open = || Moved::open(&f.0.join("auth.db"), &f.0.join("shard.db")).unwrap();
    let mut moved = open();
    let totals = Totals {
        accounts: 1,
        characters: 3,
        deleted_characters: 1,
        items: 2,
        houses: 1,
        allegiances: 1,
    };
    assert_eq!(moved.totals().unwrap(), totals);
    assert_eq!(moved.adrift().unwrap(), 1);
    assert_eq!(moved.made_from().unwrap(), [(21, 1), (200, 2)].into());
    assert!(moved.without_account().unwrap().is_empty());

    // II is the name of one that can still come back.
    let renamed = RenamedCharacter {
        id: 11,
        was: "Straße".to_owned(),
        is: "Straße III".to_owned(),
    };
    assert_eq!(moved.rename(&found.same_names).unwrap(), [renamed]);
    assert_eq!(f.shard().get_character(11).unwrap().name, "Straße III");
    assert_eq!(f.shard().get_character(10).unwrap().name, "Strasse");
    let names = f.sql(
        "shard.db",
        "SELECT object_Id, value FROM biota_properties_string",
    );
    let named = |id: i64, name: &str| vec![Stored::Integer(id), text(name)];
    assert_eq!(
        names,
        [
            named(11, "Straße III"),
            named(2_057_000_000, "Straße III"),
            named(2_147_483_649, "Straße"),
        ]
    );
}

#[test]
fn characters_of_an_account_that_is_not_there_are_named() {
    let (f, _) = read(
        "no-account",
        &account(2, "b", 0),
        &character(10, "A", false),
    );
    let moved = Moved::open(&f.0.join("auth.db"), &f.0.join("shard.db")).unwrap();
    assert_eq!(moved.without_account().unwrap(), [(10, "A".to_owned())]);
}

#[test]
fn a_setting_taken_out_leaves_the_others() {
    let rows = "INSERT INTO `config_properties_boolean` VALUES ('pk_server','\u{1}',NULL);\n\
                INSERT INTO `config_properties_long` VALUES ('max_chars',5,NULL);\n\
                INSERT INTO `config_properties_double` VALUES ('xp',2.5,NULL);\n\
                INSERT INTO `config_properties_string` VALUES ('motd','Hi',NULL);\n";
    let (f, _) = read("settings", "", rows);
    let mut moved = Moved::open(&f.0.join("auth.db"), &f.0.join("shard.db")).unwrap();
    let mut all = moved.settings().unwrap();
    let expected = [
        ("max_chars", Setting::Long(5)),
        ("motd", Setting::Text("Hi".to_owned())),
        ("pk_server", Setting::Bool(true)),
        ("xp", Setting::Double(2.5)),
    ];
    assert_eq!(all, expected.map(|(k, v)| (k.to_owned(), v)).into());
    let gone = all.split_off("pk_server");
    moved.forget(&gone).unwrap();
    assert_eq!(moved.settings().unwrap(), all);
}
