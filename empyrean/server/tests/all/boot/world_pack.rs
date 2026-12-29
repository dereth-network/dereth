//! Vectors: local synthetic packs and configured boot-path cases in this module
//! Divergence: V388
//! World.pack path from config else default; a pack on disk is the world DB; start-up corrections
//! line; missing/corrupt pack boots empty; another release's pack is refused with its rebuild
//! command; default found beside the exe; overlay opened in front and resolves beside config; a
//! pack keyed by its world's checkpoint refuses a shard saved under the numbering it re-keys; a
//! New Dereth world starts at the calendar start its pack carries unless its operator says otherwise.
//! Fixture: isolated configuration paths and synthetic server state.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use empyrean_common::config_paths::PathBase;
use empyrean_common::master_configuration::MasterConfiguration;
use empyrean_content::models::world::{LandblockInstance, Quest};
use empyrean_content::MemContent;
use empyrean_server::world_pack::{self, WorldPackStatus};

/// A file's place in a folder of its own, removed with everything in it when dropped.
struct TempPath {
    dir: PathBuf,
    path: PathBuf,
}

impl std::ops::Deref for TempPath {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for TempPath {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempPath {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn temp_path(name: &str) -> TempPath {
    let dir = std::env::temp_dir().join(format!(
        "empyrean-server-world-pack-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join(name);
    TempPath { dir, path }
}

/// Waits until the test holds the last reference to `content`: a start reports the corrections it
/// makes from a thread of its own, which holds the pack and the overlay open until it ends.
fn closed<T: ?Sized>(content: Arc<T>) {
    let hang = Instant::now() + Duration::from_secs(60);
    while Arc::strong_count(&content) > 1 && Instant::now() < hang {
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn quest(id: u32, name: &str) -> Quest {
    Quest {
        id,
        name: name.to_owned(),
        max_solves: 1,
        ..Quest::default()
    }
}

fn write_pack(path: &Path) -> Vec<u8> {
    let mem = MemContent::new()
        .quest(quest(1, "F16QuestA"))
        .quest(quest(2, "F16QuestB"));
    let (bytes, _) = mem.content().to_pack([7; 16]).expect("pack");
    std::fs::write(path, &bytes).expect("write pack");
    bytes
}

#[test]
fn the_pack_path_comes_from_the_config_then_the_default() {
    let key = "C:/config/world.pack";
    assert_eq!(
        world_pack::world_pack_path(key),
        PathBuf::from("C:/config/world.pack")
    );
    assert_eq!(
        world_pack::world_pack_path("  "),
        PathBuf::from("./world.pack")
    );
    assert_eq!(
        world_pack::world_pack_path(""),
        PathBuf::from("./world.pack")
    );
    assert_eq!(world_pack::DEFAULT_WORLD_PACK_PATH, "./world.pack");
}

#[test]
fn world_pack_path_is_a_field_of_the_server_section() {
    let config = empyrean_common::toml_config::from_toml_str(
        "[server]\nworld_pack_path = 'D:\\data\\world.pack'\n",
    )
    .expect("valid")
    .config;
    assert_eq!(config.server.world_pack_path, r"D:\data\world.pack");
    let parsed = empyrean_common::toml_config::from_toml_str(
        "world_pack_path = \"top-level is not read\"\n",
    )
    .expect("valid");
    assert_eq!(parsed.config.server.world_pack_path, "./world.pack");
    assert_eq!(parsed.unknown_keys, ["world_pack_path"]);
    assert_eq!(
        MasterConfiguration::default().server.world_pack_path,
        "./world.pack"
    );
}

#[test]
fn a_pack_on_disk_is_installed_as_the_world_database() {
    let path = temp_path("good.pack");
    let bytes = write_pack(&path);
    let (content, status) = world_pack::open_world_database(&path);
    let WorldPackStatus::Loaded {
        records,
        content_hash,
    } = status
    else {
        panic!("loaded: {status:?}")
    };
    assert_eq!(records, 2, "two quest records");
    let hash = empyrean_content::pack::PackHeader::read(&bytes)
        .expect("header")
        .content_hash;
    assert_eq!(content_hash, empyrean_content::pack::hex(&hash));
    assert_eq!(content.get_cached_quest("F16QuestB").map(|q| q.id), Some(2));
    // With the corrections digest, the content hash names the world served.
    assert_eq!(
        content.content_hash().as_deref(),
        Some(content_hash.as_str())
    );
    closed(content);
}

#[test]
fn the_start_up_corrections_line_counts_what_applies() {
    use empyrean_content::corrections::report::CorrectionsReport;
    use empyrean_content::corrections::{digest, weenie_corrections, SPELL_CORRECTIONS};
    use empyrean_content::models::world::Weenie;
    use empyrean_entity::enums::{PropertyDataId, PropertyInt, WeenieType};

    let mem = MemContent::new()
        .weenie(
            Weenie::new(33862, "flamewave", WeenieType::ProjectileSpell)
                .with_int(PropertyInt::PhysicsState, 0x0012_0034),
        )
        .weenie(
            Weenie::new(33845, "acidbomb", WeenieType::ProjectileSpell)
                .with_int(PropertyInt::PhysicsState, 0x408),
        )
        .weenie(
            Weenie::new(3768, "flamingclub", WeenieType::MeleeWeapon)
                .with_did(PropertyDataId::PhysicsScript, 83),
        );
    let line = world_pack::corrections_summary(&CorrectionsReport::of(mem.db().base()));
    let entries = weenie_corrections().len() + SPELL_CORRECTIONS.len();
    assert_eq!(
        line,
        format!(
            "corrections {}: 1 of {entries} entries apply (1 stale, {} absent); the rules change 1 default scripts and 0 emote motions",
            digest(),
            entries - 2
        )
    );

    // Content built for another era: no entry applies, none is stale or absent; the rule still
    // applies.
    let line = world_pack::corrections_summary(&CorrectionsReport::of(
        mem.era(empyrean_common::era::EraId::Infiltration)
            .db()
            .base(),
    ));
    assert_eq!(
        line,
        format!(
            "corrections {}: 0 of {entries} entries apply (0 stale, 0 absent); the rules change 1 default scripts and 0 emote motions; the pack is for era infiltration, and {entries} entries are for other eras",
            digest(),
        )
    );
}

#[test]
fn a_month_of_a_layered_world_lists_the_corrections_it_lacks_at_debug_only() {
    use empyrean_content::corrections::report::CorrectionsReport;
    use empyrean_content::world_migrations::LayerMigrations;

    // One end-of-retail item the corrections name, with a value they don't expect.
    let world = || {
        MemContent::new().weenie(
            empyrean_content::models::world::Weenie::new(
                33845,
                "acidbomb",
                empyrean_entity::enums::WeenieType::ProjectileSpell,
            )
            .with_int(empyrean_entity::enums::PropertyInt::PhysicsState, 0x408),
        )
    };
    let plain = world();
    let month = world().migrations(LayerMigrations {
        layer: "2012-01-depths-of-the-dead".into(),
        month: None,
        migrations: Vec::new(),
        forget: Vec::new(),
    });

    assert_eq!(
        world_pack::corrections_detail_level(plain.db().base()),
        log::Level::Warn
    );
    assert_eq!(
        world_pack::corrections_detail_level(month.db().base()),
        log::Level::Debug
    );
    let details = world_pack::corrections_details(&CorrectionsReport::of(month.db().base()));
    let stale: Vec<_> = details.iter().filter(|l| l.contains("is stale")).collect();
    assert_eq!(stale.len(), 1, "{stale:?}");
    assert!(stale[0].contains("for weenie 33845 "), "{}", stale[0]);
    assert!(details.iter().any(|l| l.contains("is absent")));
}

#[test]
fn a_missing_pack_boots_with_empty_content() {
    let path = temp_path("does-not-exist.pack");
    let (content, status) = world_pack::open_world_database(&path);
    assert_eq!(status, WorldPackStatus::Missing);
    assert_eq!(content.get_cached_quest("F16QuestA"), None);
}

#[test]
fn a_corrupt_pack_boots_with_empty_content() {
    let path = temp_path("corrupt.pack");
    let mut bytes = write_pack(&path);
    let last = bytes.len() - 1;
    bytes[last] ^= 0xFF;
    std::fs::write(&path, &bytes).expect("rewrite");
    let (content, status) = world_pack::open_world_database(&path);
    assert!(matches!(status, WorldPackStatus::Invalid(_)), "{status:?}");
    assert_eq!(content.get_cached_quest("F16QuestA"), None);

    std::fs::write(&path, b"not a pack").expect("rewrite");
    let (_, status) = world_pack::open_world_database(&path);
    assert!(matches!(status, WorldPackStatus::Invalid(_)), "{status:?}");
}

/// A pack another release wrote (a format or schema version this build does not read) gives empty
/// content, and the start-up message names the exact command that rebuilds it: from the cached dump
/// when `empyrean-import fetch` left one, else fetching first. Nothing replaces the file.
#[test]
fn a_pack_from_another_release_is_refused_with_the_command_that_rebuilds_it() {
    for (offset, what) in [(8, "format"), (12, "schema")] {
        let path = temp_path(&format!("other-release-{what}.pack"));
        let mut bytes = write_pack(&path);
        bytes[offset] = bytes[offset].wrapping_add(1);
        std::fs::write(&path, &bytes).expect("rewrite");

        let (content, status) = world_pack::open_world_database(&path);
        assert_eq!(content.get_cached_quest("F16QuestA"), None);
        let WorldPackStatus::WrongVersion { reason, rebuild } = &status else {
            panic!("{what}: {status:?}");
        };
        assert!(reason.contains(&format!("pack {what} version")), "{reason}");
        assert!(
            rebuild.starts_with("empyrean-import ")
                && rebuild.ends_with(&format!("--out \"{}\"", path.display())),
            "{rebuild}"
        );
        let message = world_pack::unusable_pack_message(&path, &status).unwrap();
        assert!(
            message.contains("another Empyrean release")
                && message.contains(rebuild.as_str())
                && message.contains(".backup-<UTC timestamp>")
                && message.contains("abort startup"),
            "{message}"
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            bytes,
            "the old pack is left as it was"
        );
    }

    let pack = Path::new("/srv/empyrean/world.pack");
    assert_eq!(
        world_pack::rebuild_command(
            pack,
            Some(Path::new("/cache/ACE-World-Database-v0.9.295.sql"))
        ),
        format!(
            "empyrean-import --sql \"{}\" --out \"{}\"",
            Path::new("/cache/ACE-World-Database-v0.9.295.sql").display(),
            pack.display()
        )
    );
    assert_eq!(
        world_pack::rebuild_command(pack, None),
        format!(
            "empyrean-import fetch --world patches --pack --out \"{}\"",
            pack.display()
        )
    );
    // A missing or damaged pack keeps the build-one message.
    let missing = world_pack::unusable_pack_message(pack, &WorldPackStatus::Missing).unwrap();
    assert!(
        missing.contains("empyrean-import fetch --pack"),
        "{missing}"
    );
    assert_eq!(
        world_pack::unusable_pack_message(
            pack,
            &WorldPackStatus::Loaded {
                records: 1,
                content_hash: String::new()
            }
        ),
        None
    );
}

/// The default pack is also found beside the executable a written one is not.
#[test]
fn the_default_pack_is_also_found_beside_the_executable_a_written_one_is_not() {
    let root = std::path::absolute("/").unwrap();
    let (cwd, conf, exe) = (
        root.join("work"),
        root.join("etc").join("empyrean"),
        root.join("opt").join("empyrean"),
    );
    let file = conf.join("empyrean.toml");
    let base = PathBase::new(Some(&file), &cwd, None, Some(exe.clone()));
    let find = |key: &str, present: &[PathBuf]| {
        world_pack::resolve_world_pack_path(key, &base, &|p: &Path| present.iter().any(|q| q == p))
    };
    let (beside_conf, beside_exe) = (conf.join("world.pack"), exe.join("world.pack"));
    for key in ["", " ", "./world.pack"] {
        assert_eq!(
            find(key, &[beside_conf.clone(), beside_exe.clone()]),
            beside_conf,
            "{key:?}"
        );
        assert_eq!(
            find(key, &[beside_exe.clone(), cwd.join("world.pack")]),
            beside_exe,
            "{key:?}"
        );
        assert_eq!(
            find(key, &[]),
            beside_conf,
            "{key:?}: the error names the config folder"
        );
    }
    // A written relative path: the config folder only.
    assert_eq!(
        find("packs/w.pack", &[exe.join("packs").join("w.pack")]),
        conf.join("packs").join("w.pack")
    );
    assert_eq!(
        find("world.pack", std::slice::from_ref(&beside_exe)),
        beside_conf,
        "not the default spelling: no search"
    );
    // Absolute: as written.
    let abs = std::env::temp_dir().join("elsewhere.pack");
    assert_eq!(find(&abs.to_string_lossy(), &[]), abs);
    // Without a configuration file: the working directory, then beside the executable.
    let base = PathBase::new(None, &cwd, None, Some(exe.clone()));
    let found = world_pack::resolve_world_pack_path("", &base, &|p: &Path| p == beside_exe);
    assert_eq!(found, beside_exe);
    let found =
        world_pack::resolve_world_pack_path("", &base, &|p: &Path| p == cwd.join("world.pack"));
    assert_eq!(found, cwd.join("world.pack"));
}

/// The configured overlay is opened in front of the pack.
#[test]
fn the_configured_overlay_is_opened_in_front_of_the_pack() {
    use empyrean_content::import::patch::InputKind;
    let mut config = MasterConfiguration::default();
    let cwd = std::env::temp_dir();
    let paths = PathBase::new(None, &cwd, None, None);
    assert!(
        world_pack::configured_overlay(&config, &paths).is_none(),
        "no overlay by default"
    );
    // Absolute on this host.
    let o = std::env::temp_dir().join("o");
    let at = |name: &str| o.join(name).to_string_lossy().into_owned();
    config.server.world_overlay_path = at("overlay.sqlite");
    config.server.world_base_sql = at("base.sql");
    config.server.world_base_patches = vec![at("patches"), format!("json:{}", at("json"))];
    let (file, base) = world_pack::configured_overlay(&config, &paths).unwrap();
    assert_eq!(file, o.join("overlay.sqlite"));
    assert_eq!(base.sql, o.join("base.sql"));
    assert_eq!(
        base.patches
            .iter()
            .map(|i| (i.kind, i.path.clone()))
            .collect::<Vec<_>>(),
        [
            (InputKind::Sql, o.join("patches")),
            (InputKind::Json, o.join("json")),
        ]
    );

    let pack = temp_path("overlay-world.pack");
    write_pack(&pack);
    let overlay = temp_path("overlay-8b2.sqlite");
    let (content, status, opened) = world_pack::open_world_database_with_overlay(
        &pack,
        Some((overlay.to_path_buf(), base.clone())),
    );
    assert!(matches!(status, WorldPackStatus::Loaded { .. }));
    assert_eq!(opened, Some(Ok(0)));
    assert_eq!(content.overlay().unwrap().path(), &*overlay);
    assert_eq!(
        content.get_cached_quest("F16QuestA").unwrap().id,
        1,
        "reads fall through to the pack"
    );
    closed(content);

    // An overlay made over another pack is refused, and the server would not start.
    let other = temp_path("overlay-other.pack");
    let mem = MemContent::new().quest(quest(3, "Other"));
    std::fs::write(&other, mem.content().to_pack([8; 16]).unwrap().0).unwrap();
    let (content, _, opened) =
        world_pack::open_world_database_with_overlay(&other, Some((overlay.to_path_buf(), base)));
    assert!(
        matches!(opened, Some(Err(ref e)) if e.contains("was made over")),
        "{opened:?}"
    );
    closed(content);
}

/// The overlay and its base inputs resolve against the configuration file's folder, `json:`
/// entries included, not against the working directory.
#[test]
fn a_relative_overlay_resolves_beside_the_config() {
    let root = std::path::absolute("/").unwrap();
    let conf = root.join("etc").join("empyrean");
    let file = conf.join("empyrean.toml");
    let base = PathBase::new(
        Some(&file),
        &root.join("work"),
        Some(root.join("home")),
        None,
    );
    let mut config = MasterConfiguration::default();
    config.server.world_overlay_path = "overlay.sqlite".to_owned();
    config.server.world_base_sql = "./sql/base.sql".to_owned();
    config.server.world_base_patches = vec![
        "patches".to_owned(),
        "json:content/json".to_owned(),
        "json:~/json".to_owned(),
    ];
    let (overlay, inputs) = world_pack::configured_overlay(&config, &base).unwrap();
    assert_eq!(overlay, conf.join("overlay.sqlite"));
    assert_eq!(inputs.sql, conf.join("sql").join("base.sql"));
    let paths: Vec<PathBuf> = inputs.patches.iter().map(|i| i.path.clone()).collect();
    assert_eq!(
        paths,
        [
            conf.join("patches"),
            conf.join("content").join("json"),
            root.join("home").join("json")
        ]
    );
    // An unset base dump stays unset.
    config.server.world_base_sql = String::new();
    assert_eq!(
        world_pack::configured_overlay(&config, &base)
            .unwrap()
            .1
            .sql,
        PathBuf::new()
    );
}

/// Divergence: V585
/// A pack whose world's checkpoint re-keys placements carries its keys, and a server starting on it
/// refuses a shard with a saved house or house permission under a guid the keys move, one plain line
/// each, leaving the shard as it was. A shard with none passes and is marked numbered by the world's
/// keys, so a house saved since under the guid the keys gave it doesn't refuse the next start. Put
/// back on a pack without keys, that shard is refused while a saved house is under a guid the pack
/// doesn't place or places as another weenie, and passes, numbered as that world's again, once
/// every saved house is its own placement; a shard never numbered by a world's keys passes there
/// whatever it holds.
#[test]
fn a_server_refuses_a_shard_whose_saved_house_its_worlds_checkpoint_re_keys() {
    use empyrean_common::world_keys::WorldKeys;
    let keys = WorldKeys::of("2005-02-infiltration", [(0x7000_9001, 0x7000_9005)]).expect("keys");
    let path = temp_path("keyed.pack");
    let mem = MemContent::new().quest(quest(1, "F16QuestA"));
    let (bytes, _) = mem
        .content()
        .to_pack_keyed([7; 16], Some(&keys), None, &[], &[])
        .expect("pack");
    std::fs::write(&*path, &bytes).expect("write pack");
    let (content, status) = world_pack::open_world_database(&path);
    assert!(
        matches!(status, WorldPackStatus::Loaded { .. }),
        "{status:?}"
    );
    assert_eq!(content.get_world_keys().as_deref(), Some(&keys));
    let shard = temp_path("shard.sqlite");
    let rows = |sql: &str| {
        empyrean_store::SqliteShard::open(&shard)
            .expect("opens")
            .connection()
            .execute_batch(sql)
            .expect("rows");
    };
    rows(
        "INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES (0x70009001, 9621, 53);
         INSERT INTO house_permission (house_Id, player_Guid, storage) VALUES (0x70009001, 0x50000001, 1);",
    );
    let refused = world_pack::shard_against_world_keys(&*content, &shard).expect_err("refused");
    assert!(refused.contains("2 of its rows"), "{refused}");
    assert!(
        refused.contains("\n  saved static 0x70009001 (weenie 9621, House): 2005-02-infiltration's keys.toml moves its placement to 0x70009005"),
        "{refused}"
    );
    assert!(
        refused.contains("\n  house permission of house 0x70009001 for player 0x50000001: "),
        "{refused}"
    );
    assert!(
        refused.ends_with("Empyrean will now abort startup."),
        "{refused}"
    );
    // Refused twice: the first refusal marked nothing.
    assert!(world_pack::shard_against_world_keys(&*content, &shard).is_err());
    rows("DELETE FROM house_permission; DELETE FROM biota;");
    let passed = world_pack::shard_against_world_keys(&*content, &shard).expect("passes");
    assert!(
        passed.is_some_and(|l| l.contains("numbered by the world's keys (2005-02-infiltration")),
    );
    rows("INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES (0x70009005, 9621, 53);");
    assert!(world_pack::shard_against_world_keys(&*content, &shard).is_ok());
    closed(content);
    // The world it played before, put back: its dump numbers the house 0x70009001, and places a
    // hook under 0x70009005.
    let placed = |guid: u32, class: u32| LandblockInstance {
        guid,
        weenie_class_id: class,
        obj_cell_id: 0xA9B4_0031,
        ..LandblockInstance::default()
    };
    let before = temp_path("before.pack");
    let (bytes, _) = MemContent::new()
        .quest(quest(1, "F16QuestA"))
        .landblock_instance(placed(0x7000_9001, 9621))
        .landblock_instance(placed(0x7000_9005, 9686))
        .content()
        .to_pack([8; 16])
        .expect("pack");
    std::fs::write(&*before, &bytes).expect("write pack");
    let (content, _) = world_pack::open_world_database(&before);
    assert_eq!(content.get_world_keys(), None);
    let refused = world_pack::shard_against_world_keys(&*content, &shard).expect_err("refused");
    assert!(
        refused.contains("\n  saved static 0x70009005 (weenie 9621, House), saved under 2005-02-infiltration's keys: this world's placement 0x70009005 is weenie 9686"),
        "{refused}"
    );
    assert!(
        refused.ends_with("Empyrean will now abort startup."),
        "{refused}"
    );
    closed(content);
    // A world that places it as the keyed world did: it passes, and is numbered as that world's.
    let same = temp_path("same.pack");
    let (bytes, _) = MemContent::new()
        .quest(quest(1, "F16QuestA"))
        .landblock_instance(placed(0x7000_9005, 9621))
        .content()
        .to_pack([9; 16])
        .expect("pack");
    std::fs::write(&*same, &bytes).expect("write pack");
    let (content, _) = world_pack::open_world_database(&same);
    let passed = world_pack::shard_against_world_keys(&*content, &shard).expect("passes");
    assert!(
        passed.is_some_and(|l| l.contains("numbered as this world's now")),
        "the mark comes off"
    );
    assert_eq!(
        world_pack::shard_against_world_keys(&*content, &shard),
        Ok(None)
    );
    closed(content);
    // A shard never numbered by a world's keys passes a pack without keys, whatever it holds.
    let plain = temp_path("plain.pack");
    write_pack(&plain);
    let (content, _) = world_pack::open_world_database(&plain);
    rows(
        "INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES (0x70009001, 9621, 53);
         INSERT INTO house_permission (house_Id, player_Guid, storage) VALUES (0x70009001, 0x50000001, 1);",
    );
    assert_eq!(
        world_pack::shard_against_world_keys(&*content, &shard),
        Ok(None)
    );
    // Nor is a shard that isn't there yet made.
    let missing = temp_path("missing.sqlite");
    assert_eq!(
        world_pack::shard_against_world_keys(&*content, &missing),
        Ok(None)
    );
    assert!(!missing.exists());
    closed(content);
}

/// Divergence: V585
/// `empyrean-world`'s released worlds for Launch, Infiltration and the end of retail load in their
/// eras; the two checkpoints' packs carry their keys and the Launch world's none. A shard saved on
/// the dump a checkpoint re-keys, with a house under a guid the keys move, is refused by that
/// world; one whose houses the keys keep starts, numbered by the world's keys from then on. Read
/// from the release the tests pin (fetched with `empyrean-import fetch --world dereth-launch
/// --version <it>`), or
/// a folder of releases (`DERETH_WORLD_RELEASES`); with neither it fails, saying how to fetch it.
#[test]
fn empyrean_worlds_released_layers_load_in_their_eras_and_check_a_shard_by_their_keys() {
    use empyrean_common::era::EraId;
    use empyrean_common::world_release::{self, WorldRepo};
    if !cfg!(feature = "real-content") {
        return;
    }
    assert!(
        empyrean_common::test_paths::tested_release(&world_release::DERETH_LAUNCH).is_some(),
        "the tests pin an empyrean-world release"
    );
    let open = |line: &WorldRepo| {
        let path =
            empyrean_common::test_paths::world_repo_pack(line).unwrap_or_else(|e| panic!("{e}"));
        let (content, status) = world_pack::open_world_database(&path);
        assert!(
            matches!(status, WorldPackStatus::Loaded { .. }),
            "{}: {status:?}",
            line.id
        );
        content
    };
    let launch = open(&world_release::DERETH_LAUNCH);
    assert_eq!(launch.era(), EraId::Launch);
    assert_eq!(launch.get_world_keys(), None);
    closed(launch);
    for (line, era) in [
        (&world_release::DERETH_INFILTRATION, EraId::Infiltration),
        (&world_release::DERETH_EOR, EraId::Eor),
    ] {
        let content = open(line);
        assert_eq!(content.era(), era, "{}", line.id);
        let keys = content
            .get_world_keys()
            .unwrap_or_else(|| panic!("{} has keys", line.id));
        assert_eq!(keys.checkpoint, line.layer);
        let (dump, _) = keys.moved[0];
        // A shard saved on the dump, its house under a guid the keys move: refused.
        let shard = temp_path("rekeyed.sqlite");
        let rows = |sql: &str| {
            empyrean_store::SqliteShard::open(&shard)
                .expect("opens")
                .connection()
                .execute_batch(sql)
                .expect("rows");
        };
        rows(&format!(
            "INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES ({dump}, 9621, 53);"
        ));
        let refused = world_pack::shard_against_world_keys(&*content, &shard).expect_err("refused");
        assert!(
            refused.contains(&format!("saved static 0x{dump:08X}")),
            "{refused}"
        );
        // A shard whose house is one the keys keep: it starts, numbered by the world's keys.
        let kept = content
            .get_cached_instances_by_landblock(0xA9B4)
            .iter()
            .map(|i| (i.guid, i.weenie_class_id))
            .find(|&(g, _)| keys.why(g).is_none())
            .expect("a placement the keys keep");
        let shard = temp_path("kept.sqlite");
        empyrean_store::SqliteShard::open(&shard)
            .expect("opens")
            .connection()
            .execute_batch(&format!(
                "INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES ({}, {}, 53);",
                kept.0, kept.1
            ))
            .expect("rows");
        let passed = world_pack::shard_against_world_keys(&*content, &shard).expect("passes");
        assert!(passed
            .is_some_and(|l| l.contains(&format!("numbered by the world's keys ({}", line.layer))));
        closed(content);
    }
}

/// A pack built from `mem` for a New Dereth world, carrying when its calendar starts when given.
fn new_dereth_pack(name: &str, starts_at: Option<&str>) -> TempPath {
    use empyrean_common::calendar::WorldCalendar;
    let path = temp_path(name);
    let mut content = MemContent::new()
        .quest(quest(1, "F16QuestA"))
        .content()
        .clone();
    content.era = empyrean_common::era::EraId::NewDereth;
    let calendar = starts_at.map(|s| WorldCalendar {
        starts_at: s.to_owned(),
    });
    let (bytes, _) = content
        .to_pack_keyed([7; 16], None, calendar.as_ref(), &[], &[])
        .expect("pack");
    std::fs::write(&*path, &bytes).expect("write pack");
    path
}

/// The `[era]` a configuration's text gives.
fn era_of(text: &str) -> empyrean_common::era::EraConfiguration {
    let parsed = empyrean_server::config_file::parse(text).expect("parses");
    assert!(parsed.unknown_keys.is_empty(), "{:?}", parsed.unknown_keys);
    parsed.config.era
}

/// The date game time is at the world's start, read on `clock`, for a world of `era` launched at
/// `launched_at`: the month, day and year.
fn date_at_start(
    clock: &dyn empyrean_common::clock::Clock,
    era: &empyrean_common::era::EraConfiguration,
    launched_at: Option<empyrean_common::dotnet::datetime::DotNetDateTime>,
) -> (empyrean_common::dereth_date_time::Months, i32, i32) {
    let timers = empyrean_world::entity::timers::TimersState::for_era(
        clock,
        era.rules().calendar,
        launched_at,
    )
    .expect("the world starts");
    let d = empyrean_common::dereth_date_time::DerethDateTime::from_game_ticks(
        timers.portal_year_ticks,
    );
    (d.month_name(), d.day(), d.year())
}

/// Divergence: V568
/// A New Dereth world hosted from the era choice names no `[era] launched_at`: it starts at the
/// calendar start its world pack carries, Leafcull 1, 498 P.Y. at that moment and a day on a day
/// later. Without a start in the pack either, it refuses to start and says what to add and where.
#[test]
fn a_new_dereth_world_without_launched_at_starts_at_the_calendar_its_pack_carries() {
    use empyrean_common::clock::VirtualClock;
    use empyrean_common::dereth_date_time::Months;
    use empyrean_common::dotnet::datetime::DotNetDateTime;
    // What the launcher writes for a New Dereth world hosted from its era choice.
    let era = era_of(
        "[server]\nworld_pack_path = \"world.pack.newdereth\"\n\n[era]\nprofile = \"newdereth\"\n\n[dat_overlay]\npath = \"library/newdereth/overlay\"\npatching = true\n",
    );
    assert_eq!(era.launched_at, None);
    let pack = new_dereth_pack("calendar.pack", Some("2026-12-01T00:00:00Z"));
    let (content, status) = world_pack::open_world_database(&pack);
    assert!(
        matches!(status, WorldPackStatus::Loaded { .. }),
        "{status:?}"
    );
    let start = DotNetDateTime::new_hms(2026, 12, 1, 0, 0, 0);
    let launched_at = world_pack::world_launch(&era, &*content).expect("starts");
    assert_eq!(launched_at, Some(start));
    let clock = VirtualClock::new(start);
    assert_eq!(
        date_at_start(&clock, &era, launched_at),
        (Months::Leafcull, 1, 498)
    );
    clock.advance(Duration::from_secs_f64(
        empyrean_common::calendar::DAY_SECONDS,
    ));
    assert_eq!(
        date_at_start(&clock, &era, launched_at),
        (Months::Leafcull, 2, 498)
    );
    closed(content);

    let bare = new_dereth_pack("bare.pack", None);
    let (content, _) = world_pack::open_world_database(&bare);
    let refused = world_pack::world_launch(&era, &*content).expect_err("refused");
    assert!(
        refused.contains("world.toml gives [calendar] starts_at")
            && refused.contains("give [era] launched_at in empyrean.toml"),
        "{refused}"
    );
    closed(content);
}

/// Divergence: V568
/// An `empyrean-server` whose configuration gives `[era] launched_at` starts its New Dereth world
/// then, over the calendar start its pack carries; a world of an era on ACE's calendar takes
/// neither.
#[test]
fn the_operators_launched_at_wins_over_the_calendar_start_the_pack_carries() {
    use empyrean_common::clock::VirtualClock;
    use empyrean_common::dereth_date_time::Months;
    use empyrean_common::dotnet::datetime::DotNetDateTime;
    let pack = new_dereth_pack("operator.pack", Some("2026-12-01T00:00:00Z"));
    let (content, _) = world_pack::open_world_database(&pack);
    let era = era_of("[era]\nprofile = \"newdereth\"\nlaunched_at = \"2026-12-05T18:00:00Z\"\n");
    let operators = DotNetDateTime::new_hms(2026, 12, 5, 18, 0, 0);
    let launched_at = world_pack::world_launch(&era, &*content).expect("starts");
    assert_eq!(launched_at, Some(operators));
    // At the operator's moment the world is on its first day, not four days on.
    let clock = VirtualClock::new(operators);
    assert_eq!(
        date_at_start(&clock, &era, launched_at),
        (Months::Leafcull, 1, 498)
    );
    let refused = world_pack::world_launch(
        &era_of("[era]\nprofile = \"newdereth\"\nlaunched_at = \"soon\"\n"),
        &*content,
    )
    .expect_err("refused");
    assert!(refused.starts_with("[era] launched_at: "), "{refused}");
    assert_eq!(
        world_pack::world_launch(&era_of("[era]\nprofile = \"eor\"\n"), &*content),
        Ok(None)
    );
    closed(content);
}
