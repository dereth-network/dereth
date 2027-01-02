//! Behaviour: none (tooling: an ACE server moved to Empyrean by the importer)
//! ACE: Source/ACE.Common/DatabaseConfiguration.cs::DatabaseConfiguration
//! What an ACE server has is said before anything is made, what somebody would lose needs a yes, and
//! the folder made is a whole server's. ACE's dumps and a folder with something in it stay as they are.
//! Fixture: small dumps written by hand over ACE's own `CREATE TABLE`s, and the built importer.

use std::path::{Path, PathBuf};
use std::process::Command;

use empyrean_common::toml_config;
use empyrean_store::{AuthDatabase, ShardDatabase, SqliteAuth, SqliteShard};
use serde_json::{json, Value};

const AUTH: &str = include_str!("../../../../crates/content/src/import/players/ace_auth.sql");
const SHARD: &str = include_str!("../../../../crates/content/src/import/players/ace_shard.sql");
const END: &str = "\n-- Dump completed on 2026-12-31 23:59:59\n";

/// An ACE server's folder, with its dumps and the release its world is from.
struct Ace(PathBuf);

impl Drop for Ace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn account(id: u32, name: &str) -> String {
    format!(
        "INSERT INTO `account` (`accountId`,`accountName`,`passwordHash`,`passwordSalt`,\
         `accessLevel`,`create_Time`,`email_Address`,`create_I_P`,`last_Login_Time`,`last_Login_I_P`,\
         `total_Times_Logged_In`,`banned_Time`,`banned_By_Account_Id`,`ban_Expire_Time`,\
         `ban_Reason`) VALUES ({id},'{name}','h','use bcrypt',0,'2020-01-01 00:00:00',\
         NULL,NULL,NULL,NULL,0,NULL,NULL,NULL,NULL);\n"
    )
}

fn character(id: u32, account: u32, name: &str) -> String {
    format!(
        "INSERT INTO `character` VALUES ({id},{account},'{name}','\\0','\\0',0,0,0,0,0,NULL,16383,0,0);\n\
         INSERT INTO `biota` VALUES ({id},1,10,0);\n\
         INSERT INTO `biota_properties_string` VALUES ({id},1,'{name}');\n"
    )
}

/// What every ACE server stores of its settings, and one its operator changed.
const SETTINGS: &str =
    "INSERT INTO `config_properties_boolean` VALUES ('fellow_kt_killer','\u{1}',NULL);\n\
                        INSERT INTO `config_properties_double` VALUES ('xp_modifier',3,NULL);\n";

impl Ace {
    fn new(name: &str, accounts: &str, shard: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("ace-move-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("releases")).unwrap();
        std::fs::create_dir_all(dir.join("Mods/bank-folder")).unwrap();
        std::fs::create_dir_all(dir.join("Mods/Other")).unwrap();
        let ace = Self(dir);
        ace.write("Mods/bank-folder/Meta.json", "{ \"Name\": \"Bank\", }");
        ace.write(
            "Config.js",
            "{ // ACE's own\n \"Server\": { \"WorldName\": \"Old Friends\", \"DatFilesDirectory\": \"dats\", \
             \"Network\": { \"Host\": \"0.0.0.0\", \"Port\": 9050 }, }, }",
        );
        let levels = "INSERT INTO `accesslevel` VALUES (0,'Player','');\n";
        ace.write("auth.sql", &format!("{AUTH}\n{levels}{accounts}{END}"));
        ace.write("shard.sql", &format!("{SHARD}\n{SETTINGS}{shard}{END}"));
        let release = std::fs::read(crate::patch_fixtures().join("base.sql")).unwrap();
        ace.write_bytes("releases/ACE-World-Database-v0.0.1.sql", &release);
        // A weenie of the release renamed, one added, and a table of a mod's.
        let mut world = release;
        world.extend_from_slice(
            b"INSERT INTO `weenie` VALUES (300,'operators','6','2021-11-01 00:00:00');\n\
              INSERT INTO `weenie_properties_string` VALUES (3,100,5,'Changed');\n\
              CREATE TABLE `mod_bank` (`id` int NOT NULL, PRIMARY KEY (`id`));\n\
              INSERT INTO `mod_bank` VALUES (1),(2);\n",
        );
        world.extend_from_slice(END.as_bytes());
        ace.write_bytes("world.sql", &world);
        ace
    }

    fn write(&self, name: &str, text: &str) {
        self.write_bytes(name, text.as_bytes());
    }

    fn write_bytes(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.0.join(name), bytes).unwrap();
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Runs the command on this server: its exit status, its report, and what it said of an error.
    fn run(&self, args: &[&str]) -> (i32, Value, String) {
        let at = |name: &str| self.path(name).into_os_string();
        let out = Command::new(env!("CARGO_BIN_EXE_empyrean-import"))
            .arg("ace")
            .args([
                "--auth".into(),
                at("auth.sql"),
                "--shard".into(),
                at("shard.sql"),
                "--world".into(),
                at("world.sql"),
                "--releases".into(),
                at("releases"),
            ])
            .args(["--offline", "--json", "--progress"])
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        let said = String::from_utf8(out.stdout).unwrap();
        let last = said.lines().last().unwrap_or_default();
        (
            out.status.code().unwrap(),
            serde_json::from_str(last).unwrap_or_default(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }

    fn names(&self) -> Vec<String> {
        names(&self.0)
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    all.sort();
    all
}

/// Two accounts and two characters whose names are one here, and a house the world doesn't have
/// with a sword on its hook.
fn clashing(name: &str) -> Ace {
    let accounts = [account(1, "strasse"), account(2, "Straße")].concat();
    let shard = [
        character(10, 1, "Strasse"),
        character(11, 2, "Straße"),
        "INSERT INTO `biota` VALUES (2057000000,1909,53,0),(2057000001,10000,56,0),(2147483649,200,6,0);\n\
         INSERT INTO `biota_properties_i_i_d` VALUES (2057000000,32,11),(2147483649,2,2057000001);\n\
         INSERT INTO `biota_properties_d_i_d` VALUES (2057000000,42,7001),(2057000001,42,7001);\n"
            .to_owned(),
    ];
    Ace::new(name, &accounts, &shard.concat())
}

#[test]
fn a_check_says_what_would_move_and_makes_nothing() {
    let ace = clashing("check");
    let before = ace.names();
    let (code, r, e) = ace.run(&["--check", "--config", "Config.js"]);
    assert_eq!(code, 0, "{e}");
    assert_eq!(ace.names(), before);

    let counts = json!({ "accounts": 2, "characters": 2, "items": 1, "houses": 1, "allegiances": 0,
                         "deleted_characters": 0 });
    assert_eq!(r["counts"], counts);
    assert_eq!(r["world"]["release"], "ACE-World v0.0.1");
    assert_eq!(r["world"]["changes"], 2);
    assert_eq!(
        r["settings"],
        json!([{ "name": "xp_modifier", "value": 3.0, "default": 1.0 }])
    );
    assert_eq!(r["new_defaults"][0]["name"], "fellow_kt_killer");
    assert_eq!(r["stays_behind"]["mods"], json!(["Bank", "Other"]));
    assert_eq!(
        r["stays_behind"]["tables"],
        json!([{ "name": "mod_bank", "rows": 2 }])
    );
    assert_eq!(r["port"], 9050);
    assert_eq!(r["world_name"], "Old Friends");
    assert_eq!(r["folder"], Value::Null);
    let needs: Vec<[&Value; 4]> = (r["needs"].as_array().unwrap().iter())
        .map(|n| [&n["kind"], &n["was"], &n["is"], &n["who"]])
        .collect();
    let none = Value::Null;
    let said = [
        json!(["account-name", "Straße", "Straße-2", none]),
        json!(["character-name", "Straße", "Straße II", none]),
        json!(["house", none, none, "Straße II"]),
    ];
    assert_eq!(json!(needs), json!(said));
    let text = r["text"].as_str().unwrap();
    for name in ["Straße-2", "Straße II", "operators"] {
        assert!(text.contains(name), "{name}: {text}");
    }
}

#[test]
fn nothing_is_made_of_what_somebody_would_lose_until_the_yes() {
    let ace = clashing("yes");
    let dumps = ["auth.sql", "shard.sql", "world.sql"];
    let read = || dumps.map(|d| std::fs::read(ace.path(d)).unwrap());
    let (before, there) = (read(), ace.names());
    let config = ["--config", "Config.js", "--out", "server"];
    let (code, r, e) = ace.run(&config);
    assert_eq!(code, 1, "{e}");
    assert_eq!(r["needs"].as_array().unwrap().len(), 3);
    assert_eq!(ace.names(), there);

    let (code, r, e) = ace.run(&[&config[..], &["--yes"]].concat());
    assert_eq!(code, 0, "{e}");
    let server = ace.path("server");
    assert!(r["folder"].as_str().unwrap().ends_with("server"));
    assert_eq!(
        names(&server),
        [
            "auth.db",
            "empyrean.toml",
            "moved-from-ace.txt",
            "shard.db",
            "world.pack",
            "world.pack.report.json",
            "world.sql",
        ]
    );
    assert_eq!(read(), before);
    assert_eq!(ace.names().len(), there.len() + 1);

    let text = std::fs::read_to_string(server.join("empyrean.toml")).unwrap();
    let parsed = toml_config::from_toml_str(&text).unwrap();
    assert!(parsed.unknown_keys.is_empty(), "{:?}", parsed.unknown_keys);
    let s = parsed.config.server;
    assert_eq!(
        (s.world_name.as_str(), s.network.port),
        ("Old Friends", 9050)
    );
    assert_eq!(s.world_base_sql, "./world.sql");
    assert_eq!(Path::new(&s.dat_files_directory), ace.path("dats"));

    let mut shard = SqliteShard::open(server.join("shard.db")).unwrap();
    assert_eq!(shard.get_character(11).unwrap().name, "Straße II");
    let clock = empyrean_common::clock::SystemClock::new();
    let mut accounts = SqliteAuth::open(
        server.join("auth.db"),
        empyrean_common::account_defaults::AccountDefaults::default(),
        std::sync::Arc::new(clock),
    )
    .unwrap();
    let renamed = accounts.get_account_by_name("Straße-2").unwrap();
    assert_eq!(renamed.account_id, 2);

    // A server that is there is never changed.
    let (code, _, e) = ace.run(&[&config[..], &["--yes"]].concat());
    assert_eq!(code, 2);
    assert!(e.contains("isn't empty"), "{e}");
}

#[test]
fn a_server_that_loses_nothing_moves_without_a_question() {
    let ace = Ace::new("clean", &account(1, "a"), &character(10, 1, "Someone"));
    std::fs::remove_dir_all(ace.path("releases")).unwrap();
    std::fs::create_dir(ace.path("server")).unwrap();
    let asked = [
        "--out",
        "server",
        "--name",
        "New",
        "--listen",
        "127.0.0.1:9100",
    ];
    let (code, r, e) = ace.run(&asked);
    assert_eq!(code, 0, "{e}");
    assert_eq!(r["needs"], json!([]));
    // The release isn't here to compare with, and no `Config.js` says where the mods are.
    assert_eq!(r["world"]["release"], "ACE-World v0.0.1");
    assert_eq!(r["world"]["changes"], Value::Null);
    assert_eq!(r["stays_behind"]["mods"], Value::Null);
    assert_eq!(r["port"], Value::Null);
    let text = std::fs::read_to_string(ace.path("server/empyrean.toml")).unwrap();
    let s = toml_config::from_toml_str(&text).unwrap().config.server;
    assert_eq!((s.world_name.as_str(), s.network.port), ("New", 9100));
}

#[test]
fn a_dump_that_may_be_cut_short_needs_a_yes() {
    let ace = Ace::new("cut", &account(1, "a"), &character(10, 3, "Someone"));
    let shard = std::fs::read_to_string(ace.path("shard.sql")).unwrap();
    ace.write("shard.sql", shard.strip_suffix(END).unwrap());
    let (code, r, e) = ace.run(&["--out", "server"]);
    assert_eq!(code, 1, "{e}");
    let kinds: Vec<&Value> = (r["needs"].as_array().unwrap().iter())
        .map(|n| &n["kind"])
        .collect();
    assert_eq!(kinds, ["cut-short", "no-account"]);
}

/// ACE repairs what its older versions saved wrong as it starts, and Empyrean doesn't.
#[test]
fn an_older_aces_databases_need_a_yes() {
    let asked = |ace: &Ace| {
        let (code, r, e) = ace.run(&["--check", "--config", "Config.js"]);
        assert_eq!(code, 0, "{e}");
        let kinds: Vec<Value> = (r["needs"].as_array().unwrap().iter())
            .map(|n| n["kind"].clone())
            .collect();
        json!(kinds)
    };
    let ace = Ace::new("old", &account(1, "a"), &character(10, 1, "Someone"));
    assert_eq!(asked(&ace), json!([]), "nothing says how old it is");

    let list = "DatabaseSetupScripts/Updates/Shard/applied_updates.txt";
    std::fs::create_dir_all(ace.path(list).parent().unwrap()).unwrap();
    ace.write(
        list,
        "2021-06-17-00-Fix-Rynthid-Tentacle-Bow-WeenieType.sql\r\n",
    );
    assert_eq!(asked(&ace), json!(["old-ace"]), "an update is missing");
    ace.write(list, "2025-12-23-00-Fix-Night-Club-Shirt.sql\r\n");
    assert_eq!(asked(&ace), json!([]), "every update ran");

    let shard = std::fs::read_to_string(ace.path("shard.sql")).unwrap();
    let before = shard.replace("`motion` int unsigned", "`motion` int");
    assert_ne!(before, shard);
    ace.write("shard.sql", &before);
    assert_eq!(asked(&ace), json!(["old-ace"]), "the shard itself is older");
}

#[test]
fn dumps_alone_that_dont_say_how_old_the_ace_was_are_warned_of() {
    let ace = Ace::new("how-old", &account(1, "a"), &character(10, 1, "Someone"));
    let warned = |args: &[&str]| {
        let (code, r, e) = ace.run(args);
        assert_eq!(code, 0, "{e}");
        (r["warnings"].as_array().unwrap().iter())
            .filter(|w| w.as_str().unwrap().contains("how old the ACE was"))
            .count()
    };
    assert_eq!(warned(&["--check"]), 1);
    assert_eq!(warned(&["--check", "--config", "Config.js"]), 0);

    let shard = std::fs::read_to_string(ace.path("shard.sql")).unwrap();
    let before = shard.replace("`motion` int unsigned", "`motion` int");
    ace.write("shard.sql", &before);
    assert_eq!(warned(&["--check"]), 0, "it is older, and that needs a yes");
}

/// ACE goes down when such a house is emptied; nobody can be turned out of it here.
#[test]
fn a_house_of_the_operators_without_a_boot_spot_is_warned_of() {
    let ace = Ace::new("boot-spot", &account(1, "a"), "");
    let house = |class: u32, guid: u32, spot: bool| {
        let link = format!("INSERT INTO `landblock_instance_link` VALUES ({class},{guid},{},'2021-11-01 00:00:00');\n", guid + 1);
        format!(
            "INSERT INTO `weenie` VALUES ({class},'house{class}',53,'2021-11-01 00:00:00');\n\
             INSERT INTO `landblock_instance` (`guid`, `weenie_Class_Id`, `obj_Cell_Id`, `origin_X`, `origin_Y`, \
             `origin_Z`, `angles_W`, `angles_X`, `angles_Y`, `angles_Z`, `is_Link_Child`, `last_Modified`) VALUES \
             ({guid},{class},2847146009,84,7,94,1,0,0,0,'\\0','2021-11-01 00:00:00'),\
             ({},600,2847146009,84,7,94,1,0,0,0,'\\0','2021-11-01 00:00:00');\n{}",
            guid + 1,
            if spot { &link } else { "" },
        )
    };
    let add = |file: &str, rows: &str| {
        let mut all = std::fs::read(ace.path(file)).unwrap();
        all.extend_from_slice(rows.as_bytes());
        all.extend_from_slice(END.as_bytes());
        ace.write_bytes(file, &all);
    };
    // One the release has too, one with its spot, and one without.
    let spot = "INSERT INTO `weenie` VALUES (600,'bootspot',58,'2021-11-01 00:00:00');\n";
    let published = format!("{spot}{}", house(700, 2_056_994_900, false));
    add("releases/ACE-World-Database-v0.0.1.sql", &published);
    let own = [
        house(701, 2_056_994_910, true),
        house(702, 2_056_994_920, false),
    ];
    add("world.sql", &format!("{published}{}", own.concat()));
    let (code, r, e) = ace.run(&["--check", "--config", "Config.js"]);
    assert_eq!(code, 0, "{e}");
    let warned: Vec<&str> = (r["warnings"].as_array().unwrap().iter())
        .filter_map(Value::as_str)
        .filter(|w| w.contains("boot spot"))
        .collect();
    assert_eq!(warned.len(), 1, "{warned:?}");
    let said = warned[0];
    assert!(said.contains("42.0N, 33.5E has no boot spot"), "{said}");
}

/// An operator who moves to another computer is told before the server fails to start.
#[test]
fn a_folder_without_the_games_files_is_warned_of() {
    let ace = Ace::new("dats", &account(1, "a"), "");
    let warned = |more: &[&str]| -> Vec<String> {
        let (code, r, e) = ace.run(&[&["--check"], more].concat());
        assert_eq!(code, 0, "{e}");
        (r["warnings"].as_array().unwrap().iter())
            .filter_map(Value::as_str)
            .filter(|w| w.contains("--dats"))
            .map(str::to_owned)
            .collect()
    };
    assert!(warned(&[])[0].starts_with("Name the folder"));
    let said = warned(&["--config", "Config.js"]);
    let sought = ace.path("dats").display().to_string();
    assert!(said[0].contains(&sought), "{said:?}");
    std::fs::create_dir(ace.path("here")).unwrap();
    ace.write("here/client_portal.dat", "");
    assert!(warned(&["--config", "Config.js", "--dats", "here"]).is_empty());
}
