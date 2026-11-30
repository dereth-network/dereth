//! Behaviour: none (tooling: a world repository published for its operator's server, its overlay numbered from the repository's ledger)

use std::cell::RefCell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use dereth_dat::overlay::OverlayDir;
use dereth_dat::ModernDat;
use lyceum_foundry::export::Importer;
use lyceum_foundry::publish::{publish, Publish};

use crate::common::{Fixture, PICTURE};

/// The server's import tool, as a test has it: it writes a world pack where it is told, and
/// remembers what it was asked.
#[derive(Default)]
struct Tool {
    asked: RefCell<Vec<Vec<OsString>>>,
}

impl Importer for Tool {
    fn run(&self, args: &[OsString]) -> Result<String, String> {
        self.asked.borrow_mut().push(args.to_vec());
        let out = args
            .iter()
            .position(|a| a == "--out")
            .and_then(|i| args.get(i + 1))
            .ok_or("no --out")?;
        std::fs::write(out, b"a world pack").map_err(|e| e.to_string())?;
        Ok("built".into())
    }
}

/// A repository whose base's own pack makes a surface texture of the picture `levels` names.
fn repo(f: &Fixture, picture: u32) -> PathBuf {
    f.write(
        "repo/base/library/pack.toml",
        "name = \"library\"\nversion = \"1\"\n",
    );
    f.write(
        "repo/base/library/quest/A.toml",
        "[[quest]]\nname = \"A\"\n",
    );
    f.write(
        "repo/base/emergence/pack.toml",
        "name = \"emergence\"\nversion = \"1\"\n",
    );
    f.write(
        "repo/base/emergence/records/stone.toml",
        &format!("[[surface-texture]]\nname = \"stone\"\nlevels = [0x{picture:08X}]\n"),
    );
    f.write(
        "repo/world.toml",
        "format_version = 1\ngame = \"ac1\"\nkey = \"test-repo\"\nera = \"newdereth\"\npacks = [\"base/library\", \"base/emergence\"]\nlineage = []\n[base]\nmonth = \"2026-12\"\n[land]\nledger = \"land/generations.tsv\"\n",
    )
}

/// The served overlay's own iterations over the client's portal file.
fn iterations(f: &Fixture, out: &Path) -> Vec<u32> {
    let base =
        lyceum_foundry::dats::DatSet::for_world(&f.dats(), dereth_primitives::EraId::Eor).unwrap();
    OverlayDir::new(&out.join("overlay"))
        .unwrap()
        .layer_over(
            ModernDat::Portal,
            base.file(ModernDat::Portal).unwrap(),
            None,
        )
        .unwrap()
        .expect("the overlay changes the portal file")
        .own_iterations()
        .to_vec()
}

/// An operator publishes only content its author has numbered: refused until then, naming its
/// digest. The author's publish numbers it (generation 1, one iteration past the files), and the
/// ledger's line is written; an operator's publish of the same content numbers it alike, byte for
/// byte. Changed content is refused again, and its author's publish is the next generation, with
/// one more iteration. Beside the overlay: the world pack the server's tool built at the layer, what
/// the server reads (patching on, the world's era and calendar), and every file's hash.
#[test]
fn a_published_worlds_overlay_is_numbered_from_its_repositorys_ledger() {
    let f = Fixture::new("publish");
    let world = repo(&f, PICTURE);
    let ledger = world.parent().unwrap().join("land/generations.tsv");
    let tool = Tool::default();
    let out = f.path().join("served");
    let operator = Publish {
        layer: None,
        land: None,
        number: false,
        importer: &tool,
    };
    let author = Publish {
        number: true,
        ..operator
    };
    let why = publish(&world, &f.dats(), &out, &operator)
        .unwrap_err()
        .to_string();
    assert!(
        why.contains("has no generation") && why.contains("--number"),
        "{why}"
    );
    assert!(!ledger.exists());

    let first = publish(&world, &f.dats(), &out, &author).unwrap();
    assert_eq!(
        (first.generation, first.numbered, first.layer.as_str()),
        (1, true, "base")
    );
    assert!(std::fs::read_to_string(&ledger)
        .unwrap()
        .contains(&format!("{}\t1", first.digest)));
    let once = iterations(&f, &out);
    assert_eq!(once.len(), 1);
    let asked = tool.asked.borrow().last().cloned().unwrap();
    assert_eq!(&asked[..2], ["world", "build"]);
    assert!(asked.iter().any(|a| a == "--layer") && asked.iter().any(|a| a == "base"));
    let config = std::fs::read_to_string(out.join("empyrean.toml")).unwrap();
    let t: toml::Table = toml::from_str(&config).unwrap();
    assert_eq!(t["dat_overlay"]["patching"].as_bool(), Some(true));
    assert!(
        t["server"]["world_pack_path"]
            .as_str()
            .is_some_and(|p| Path::new(p).is_absolute()),
        "{config}"
    );
    assert_eq!(t["era"]["profile"].as_str(), Some("newdereth"));
    assert_eq!(
        t["era"]["launched_at"].as_str(),
        Some("2026-12-01T00:00:00Z")
    );
    let readme = std::fs::read_to_string(out.join("README.txt")).unwrap();
    for (file, hash) in &first.files {
        assert!(
            readme.contains(&format!(
                "{hash}  {}",
                file.display().to_string().replace('\\', "/")
            )),
            "{readme}"
        );
    }

    // An operator's publish of the same content: the same generation, the same bytes.
    let again = publish(&world, &f.dats(), &out, &operator).unwrap();
    assert_eq!((again.generation, again.numbered), (1, false));
    assert_eq!(again.files, first.files);

    // Changed content: refused to the operator, the next generation to its author.
    repo(&f, PICTURE + 1);
    assert!(publish(&world, &f.dats(), &out, &operator).is_err());
    let second = publish(&world, &f.dats(), &out, &author).unwrap();
    assert_eq!(second.generation, 2);
    let twice = iterations(&f, &out);
    assert_eq!(
        twice,
        [once[0], once[0] + 1],
        "one more iteration, past the first"
    );

    // A folder holding something else is not written over.
    let other = f.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("mine.txt"), "mine").unwrap();
    assert!(publish(&world, &f.dats(), &other, &author).is_err());
}

/// A repository's land lies over the AC1 files it was built over, so publishing over others is
/// refused, naming the file: the overlay a server sent would not be the repository's land. Over
/// the files it pins, it publishes.
#[test]
fn a_repository_is_published_only_over_the_ac1_files_its_land_was_built_over() {
    use sha2::{Digest, Sha256};
    let f = Fixture::new("publish-inputs");
    let world = repo(&f, PICTURE);
    let pinned = |portal: &str| {
        let text = std::fs::read_to_string(&world).unwrap();
        let text = text
            .lines()
            .filter(|l| !l.starts_with("ac1_portal_sha256"))
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(
            &world,
            format!("{text}\nac1_portal_sha256 = \"{portal}\"\n"),
        )
        .unwrap();
    };
    let tool = Tool::default();
    let author = Publish {
        layer: None,
        land: None,
        number: true,
        importer: &tool,
    };
    let out = f.path().join("served");
    pinned(&"0".repeat(64));
    let why = publish(&world, &f.dats(), &out, &author)
        .unwrap_err()
        .to_string();
    assert!(why.contains("client_portal.dat: expected"), "{why}");
    assert!(tool.asked.borrow().is_empty(), "nothing built");
    assert!(!out.exists());

    let bytes = std::fs::read(ModernDat::Portal.in_dir(&f.dats())).unwrap();
    let hex: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    pinned(&hex);
    publish(&world, &f.dats(), &out, &author).unwrap();
}

/// A world with no repository is exported with its overlay numbered by its content, from a ledger
/// beside its world file that the export keeps: the first export is generation 1; an unchanged
/// export keeps it, so a client holding it doesn't patch again; a changed record is the next
/// generation, one iteration on, so a client holding the last one patches, and what reads as it
/// did keeps its own iteration, so that client is sent the change alone.
#[test]
fn a_plain_worlds_export_numbers_its_overlay_by_its_content() {
    use lyceum_foundry::export::{export, Era, Options, Target};
    let f = Fixture::new("export-numbered");
    let world = f.world();
    let textures = |names: &[&str]| {
        let rows: String = names
            .iter()
            .map(|n| format!("[[surface-texture]]\nname = \"{n}\"\nlevels = [0x{PICTURE:08X}]\n"))
            .collect();
        f.write("sample/records/stone.toml", &rows);
    };
    let dump = f.write("ACE-World-Database-v0.9.295.sql", "-- the world database");
    let tool = Tool::default();
    let out = f.path().join("for-empyrean");
    let opts = Options {
        target: Target::Empyrean,
        out: &out,
        era: Era::Eor,
        world_sql: Some(&dump),
        importer: Some(&tool),
        gdle_quests: None,
    };
    let ledger = f.path().join("world.generations.tsv");

    textures(&["stone"]);
    export(&world, &f.dats(), &opts).unwrap();
    let once = iterations(&f, &out);
    assert_eq!(once.len(), 1, "generation 1");
    let lines = std::fs::read_to_string(&ledger).expect("the ledger beside the world");
    assert!(lines.contains("\t1"), "{lines}");

    export(&world, &f.dats(), &opts).unwrap();
    assert_eq!(iterations(&f, &out), once, "unchanged: the same iteration");
    assert_eq!(std::fs::read_to_string(&ledger).unwrap(), lines);

    let kept = record_iterations(&f, &out);
    textures(&["stone", "slate"]);
    export(&world, &f.dats(), &opts).unwrap();
    let now = record_iterations(&f, &out);
    assert!(
        kept.iter().all(|r| now.contains(r)),
        "what reads as it did keeps its iteration: {kept:x?} {now:x?}"
    );
    assert_eq!(now.len(), kept.len() + 1, "the new texture alone");
    assert_eq!(
        iterations(&f, &out),
        [once[0], once[0] + 1],
        "changed: one iteration more"
    );
    assert_eq!(
        std::fs::read_to_string(&ledger).unwrap().lines().count(),
        lines.lines().count() + 1,
        "the ledger's new line"
    );
}

/// A world repository's world file says more than a plain world's (its title among it), and the
/// repository is exported for Empyrean as it is published: its world pack, what the server reads
/// (its own era) and its overlay, numbered in the repository's ledger. It replaces an earlier
/// export of another kind in its folder, and is marked as an export, so the next goes there too.
/// Its era is one only Empyrean plays, so an export for ACE is refused, naming Empyrean.
#[test]
fn a_world_repository_is_exported_for_empyrean_as_it_is_published() {
    use lyceum_foundry::export::{export, Era, Options, Target};
    let f = Fixture::new("export-repository");
    let world = repo(&f, PICTURE);
    let titled = std::fs::read_to_string(&world).unwrap().replace(
        "lineage = []",
        "title = \"A Test Repository\"\nlineage = []",
    );
    std::fs::write(&world, titled).unwrap();
    let tool = Tool::default();
    let out = f.path().join("for-empyrean");
    let opts = |target| Options {
        target,
        out: &out,
        era: Era::Eor,
        world_sql: None,
        importer: Some(&tool),
        gdle_quests: None,
    };

    // An earlier export of the world as a plain world's.
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join(lyceum_foundry::export::MARKER), "an export").unwrap();
    std::fs::write(out.join("world.pack.report.json"), "{}").unwrap();

    let done = export(&world, &f.dats(), &opts(Target::Empyrean)).unwrap();
    assert!(out.join("world.pack").is_file());
    assert!(!out.join("world.pack.report.json").exists(), "replaced");
    assert!(out.join(lyceum_foundry::export::MARKER).is_file());
    assert_eq!(iterations(&f, &out).len(), 1, "generation 1");
    assert!(
        done.wrote
            .iter()
            .any(|w| w.starts_with("overlay: generation 1") && w.contains("generations.tsv")),
        "{:?}",
        done.wrote
    );
    let config: toml::Table =
        toml::from_str(&std::fs::read_to_string(out.join("empyrean.toml")).unwrap()).unwrap();
    assert_eq!(config["era"]["profile"].as_str(), Some("newdereth"));
    let ledger = world.parent().unwrap().join("land/generations.tsv");
    assert!(std::fs::read_to_string(ledger).unwrap().contains("\t1"));
    let again = export(&world, &f.dats(), &opts(Target::Empyrean)).unwrap();
    assert_eq!(again.out, out, "the next export goes into the same folder");
    assert_eq!(iterations(&f, &out).len(), 1, "unchanged: generation 1");

    let why = export(&world, &f.dats(), &opts(Target::Ace))
        .unwrap_err()
        .to_string();
    assert!(why.contains("only Empyrean"), "{why}");
}

/// A New Dereth world of the player's own, forked from the official one (its layers, then one
/// of the player's own on top), is exported from its own rows at its newest layer, the player's:
/// the world pack is built from the repository, over no era's world database, so none of another
/// era's rows (the end of retail's spawns among them) are in it. A plain New Dereth world, which
/// would have gone over the end of retail's database, is refused.
#[test]
fn a_forked_new_dereth_world_is_exported_from_its_own_rows_and_a_plain_one_is_refused() {
    use lyceum_foundry::export::{export, Era, Options, Target};
    let f = Fixture::new("export-fork");
    let world = repo(&f, PICTURE);
    let forked = std::fs::read_to_string(&world)
        .unwrap()
        .replace("key = \"test-repo\"", "key = \"mine\"")
        .replace("lineage = []", "lineage = [\"2026-12-mine\"]");
    std::fs::write(&world, forked).unwrap();
    f.write(
        "repo/patches/2026-12-mine/patch.toml",
        "id = \"2026-12-mine\"\ntitle = \"mine\"\ndate = \"2026-12-01\"\nafter = \"\"\npacks = [\"mine\"]\n",
    );
    f.write(
        "repo/patches/2026-12-mine/packs/mine/pack.toml",
        "name = \"mine\"\nversion = \"1\"\n",
    );
    f.write(
        "repo/patches/2026-12-mine/packs/mine/quest/B.toml",
        "[[quest]]\nname = \"B\"\n",
    );
    let tool = Tool::default();
    let out = f.path().join("for-empyrean");
    let opts = Options {
        target: Target::Empyrean,
        out: &out,
        era: Era::Eor,
        world_sql: None,
        importer: Some(&tool),
        gdle_quests: None,
    };
    export(&world, &f.dats(), &opts).unwrap();
    let asked = tool.asked.borrow().clone();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(&asked[0][..2], ["world", "build"]);
    let layer = asked[0].iter().position(|a| a == "--layer").unwrap();
    assert_eq!(asked[0][layer + 1], "2026-12-mine", "the player's layer");
    assert!(
        !asked[0].iter().any(|a| a == "--sql" || a == "--era"),
        "no era's world database: {asked:?}"
    );
    let config: toml::Table =
        toml::from_str(&std::fs::read_to_string(out.join("empyrean.toml")).unwrap()).unwrap();
    assert_eq!(config["era"]["profile"].as_str(), Some("newdereth"));
    let readme = std::fs::read_to_string(out.join("README.txt")).unwrap();
    assert!(!readme.contains("the end-of-retail world"), "{readme}");

    // The same world as a plain world of New Dereth's files: refused, and nothing is built.
    let plain = f.write(
        "plain/world.toml",
        "format_version = 1\ngame = \"ac1\"\nkey = \"plain\"\nera = \"newdereth\"\npacks = [\"mine\"]\n",
    );
    f.write(
        "plain/mine/pack.toml",
        "name = \"mine\"\nformat_version = 1\nversion = \"0.1.0\"\n",
    );
    let elsewhere = f.path().join("plain-export");
    let why = export(
        &plain,
        &f.dats(),
        &Options {
            out: &elsewhere,
            ..opts
        },
    )
    .unwrap_err()
    .to_string();
    assert!(why.contains("New Dereth world repository"), "{why}");
    assert!(!elsewhere.exists());
    assert_eq!(tool.asked.borrow().len(), 1, "the import tool was not run");
}

/// Each record of the served overlay with the iteration it is in, file by file.
fn record_iterations(f: &Fixture, out: &Path) -> Vec<(ModernDat, u32, u32)> {
    let base =
        lyceum_foundry::dats::DatSet::for_world(&f.dats(), dereth_primitives::EraId::Eor).unwrap();
    let dir = OverlayDir::new(&out.join("overlay")).unwrap();
    let mut v = Vec::new();
    for t in [ModernDat::Portal, ModernDat::Cell] {
        if let Some(l) = dir.layer_over(t, base.file(t).unwrap(), None).unwrap() {
            v.extend(l.records().map(|(id, e)| (t, id.raw(), e.iteration)));
        }
    }
    v
}

/// A world published again after one land square changed takes the next generation, and only that
/// landblock's land takes its iteration: every other record keeps the one it had, so a client
/// patched to the first publish is sent that landblock alone.
#[test]
fn a_publish_after_one_land_square_changed_raises_only_that_landblock() {
    let f = Fixture::new("publish-changed-only");
    let world = repo(&f, PICTURE);
    let square = |lb: u16, height: u8| {
        f.write(
            &format!("repo/base/emergence/edits/landblocks/{lb:04X}.toml"),
            &format!("[[vertex]]\nat = [4, 3]\nheight = {height}\n"),
        );
    };
    square(0x0101, 80);
    square(0x0102, 80);
    let tool = Tool::default();
    let out = f.path().join("served");
    let author = Publish {
        layer: None,
        land: None,
        number: true,
        importer: &tool,
    };
    let first = publish(&world, &f.dats(), &out, &author).unwrap();
    let before = record_iterations(&f, &out);
    assert!(
        before.iter().any(|(_, id, _)| *id == 0x0102_FFFF)
            && before.iter().any(|(_, id, _)| *id == 0x0101_FFFF)
            && before.iter().any(|(t, _, _)| *t == ModernDat::Portal),
        "{before:x?}"
    );

    square(0x0102, 90);
    let second = publish(&world, &f.dats(), &out, &author).unwrap();
    assert_eq!(second.generation, first.generation + 1);
    assert!(!first.followed.followed && second.followed.followed);
    assert_eq!(second.followed.restarted, None);
    assert_eq!(second.followed.changed, 1, "{:?}", second.followed);
    let after = record_iterations(&f, &out);
    let raised: Vec<u32> = after
        .iter()
        .filter(|a| !before.contains(a))
        .map(|(_, id, _)| *id)
        .collect();
    assert_eq!(raised, [0x0102_FFFF], "{after:x?}");
    let top = after.iter().map(|(_, _, i)| *i).max().unwrap();
    assert_eq!(
        after
            .iter()
            .find(|(_, id, _)| *id == 0x0102_FFFF)
            .unwrap()
            .2,
        top,
        "the changed land in the new generation's iteration"
    );
    assert_eq!(after.len(), before.len());
}

/// A land the converter built for a repository of format 2 with no arguments, in `dir`: one record
/// of its own over the portal file (the one answered), in the one iteration past the files, its
/// world named by its land number, and what land it is: with `record`, in its land record in that
/// iteration, as a converter writes it now; else in the `land.toml` an older converter wrote.
fn land(f: &Fixture, dir: &Path, land_format: u32, record: bool) -> u32 {
    const OWN_RECORD: u32 = 0x0600_0099;
    let base =
        lyceum_foundry::dats::DatSet::for_world(&f.dats(), dereth_primitives::EraId::Eor).unwrap();
    let portal = base.file(ModernDat::Portal).unwrap();
    let over = dereth_dat::decompose::revision_over(portal);
    let world = dereth_dat::overlay::land_world("test-repo", 1001);
    let recipe = dereth_pack::land::recipe_digest(&[], &|_| Ok(Vec::new())).unwrap();
    let built = dereth_pack::land::BuiltLand {
        format: land_format,
        revision: 1,
        recipe: dereth_dat::generations::hex(&recipe),
        recipe_generation: 1,
        land: 1001,
        world: world.clone(),
        content: "00".into(),
    };
    std::fs::create_dir_all(dir).unwrap();
    let mut w = dereth_dat::overlay::OverlayWriter::open_or_create(
        &dir.join(dereth_dat::overlay::container_name(ModernDat::Portal)),
        portal,
        ModernDat::Portal.file_name(),
        &world,
        0,
    )
    .unwrap();
    w.put(dereth_primitives::DataId(OWN_RECORD), &[9; 16], 1, over, 0)
        .unwrap();
    if record {
        w.put(
            dereth_primitives::DataId(dereth_pack::land::LAND_RECORD),
            &built.record(),
            1,
            over,
            0,
        )
        .unwrap();
    }
    w.add_iteration(over, 0).unwrap();
    w.flush(0).unwrap();
    drop(w);
    if !record {
        std::fs::write(dir.join(dereth_pack::land::BUILT), built.text()).unwrap();
    }
    OWN_RECORD
}

/// Each record of the served portal overlay with the iteration it is in.
fn portal_record_iterations(out: &Path) -> std::collections::BTreeMap<u32, u32> {
    let file = dereth_dat::DatFile::open(
        &out.join("overlay")
            .join(dereth_dat::overlay::container_name(ModernDat::Portal)),
    )
    .unwrap();
    file.iter_entries()
        .map(|(id, e)| (id.raw(), e.iteration))
        .filter(|(id, _)| *id >> 16 != 0xFFFF)
        .collect()
}

/// A repository of format 2 is served on any land of the format it names made from its recipe:
/// nothing is numbered by the repository, and no publish is refused for it. The served overlay
/// takes the land's world name, and is numbered on this host, in the output folder's ledger: the
/// land is its first iteration past the files, which every record as the land has it keeps, and
/// each content published over it the next. A land of another format is refused, saying why.
#[test]
fn a_format_2_repository_is_served_on_its_land_numbered_on_this_host_past_the_lands_iteration() {
    let f = Fixture::new("publish-land");
    let world = repo(&f, PICTURE);
    let text = std::fs::read_to_string(&world)
        .unwrap()
        .replace("format_version = 1", "format_version = 2")
        .replace(
            "[land]\nledger = \"land/generations.tsv\"\n",
            "[land]\nland_format = 1\nrecipes = \"land/recipes.tsv\"\n",
        );
    std::fs::write(&world, text).unwrap();
    let on = f.path().join("land/overlay");
    let land_record = land(&f, &on, 1, true);
    let tool = Tool::default();
    let out = f.path().join("served");
    let operator = Publish {
        layer: None,
        land: Some(&on),
        number: false,
        importer: &tool,
    };
    let first = publish(&world, &f.dats(), &out, &operator).unwrap();
    assert_eq!(first.generation, 1);
    assert!(!world
        .parent()
        .unwrap()
        .join("land/generations.tsv")
        .exists());
    let ledger = lyceum_foundry::publish::served_ledger(&out, "test-repo land 1001");
    assert!(ledger.is_file(), "the host's own ledger");
    let once = iterations(&f, &out);
    assert_eq!(
        once.len(),
        2,
        "the land's iteration and the first publish's"
    );
    let at = portal_record_iterations(&out);
    assert_eq!(
        at[&land_record], once[0],
        "the land's record keeps the land's iteration"
    );
    assert!(
        at.values().any(|i| *i == once[1]),
        "the world's records are past it"
    );
    let served = dereth_pack::land::BuiltLand::read(&out.join("overlay"))
        .unwrap()
        .expect("the land says what it is");
    assert_eq!(served.world, "test-repo land 1001");
    assert_eq!(
        at[&dereth_pack::land::LAND_RECORD],
        once[0],
        "in the land's own record, in the land's iteration"
    );
    assert!(
        !out.join("overlay").join(dereth_pack::land::BUILT).exists(),
        "and nothing beside the served overlay's containers says it"
    );

    // Changed content: the next publish of this host, one iteration more; the land's record
    // still in the land's.
    repo(&f, PICTURE + 1);
    let text = std::fs::read_to_string(&world)
        .unwrap()
        .replace("format_version = 1", "format_version = 2")
        .replace(
            "[land]\nledger = \"land/generations.tsv\"\n",
            "[land]\nland_format = 1\nrecipes = \"land/recipes.tsv\"\n",
        );
    std::fs::write(&world, text).unwrap();
    let second = publish(&world, &f.dats(), &out, &operator).unwrap();
    assert_eq!(second.generation, 2);
    let twice = iterations(&f, &out);
    assert_eq!(twice, [once[0], once[0] + 1, once[0] + 2]);
    assert_eq!(portal_record_iterations(&out)[&land_record], once[0]);

    // A land of another format than the repository names isn't served, whether it says so in its
    // record or, built by an older converter, in a file.
    let other = f.path().join("land2/overlay");
    land(&f, &other, 2, true);
    let why = publish(
        &world,
        &f.dats(),
        &out,
        &Publish {
            land: Some(&other),
            ..operator
        },
    )
    .unwrap_err()
    .to_string();
    assert!(
        why.contains("land format 1") && why.contains("format 2"),
        "{why}"
    );
    let other = f.path().join("land3/overlay");
    land(&f, &other, 2, false);
    let why = publish(
        &world,
        &f.dats(),
        &out,
        &Publish {
            land: Some(&other),
            ..operator
        },
    )
    .unwrap_err()
    .to_string();
    assert!(
        why.contains("land format 1") && why.contains("format 2"),
        "{why}"
    );
}

/// The creation table's record.
const CREATION_TABLE: u32 = 0x0E00_0002;

/// A creation table of one heritage and the land's one starter area, as the land holds it.
fn land_table() -> dereth_assets::tables::CharGen {
    use dereth_assets::tables::{CharGen, HeritageGroup, StarterArea};
    use dereth_primitives::{CellId, DataId, Frame, Position};
    let heritage = HeritageGroup {
        description: None,
        name: "Aluvian".into(),
        icon: 0,
        setup: DataId(0),
        environment_setup: DataId(0),
        attribute_credits: 330,
        skill_credits: 50,
        primary_start_areas: vec![0],
        secondary_start_areas: vec![],
        skills: vec![],
        templates: vec![],
        sex_order: vec![],
        template_presentations: std::collections::BTreeMap::new(),
        sex_table_marker: 0,
        sexes: std::collections::BTreeMap::new(),
    };
    CharGen {
        help_strings: vec![],
        id: DataId(CREATION_TABLE),
        second_data_id: DataId(0),
        starter_areas: vec![StarterArea {
            name: "Cragstone".into(),
            locations: vec![Position {
                cell: CellId(0x5C8D_003B),
                frame: Frame::default(),
            }],
        }],
        hg_table_marker: 0,
        heritage_order: vec![1],
        heritage_groups: std::collections::BTreeMap::from([(1, heritage)]),
    }
}

/// The starter areas the served overlay's creation table names.
fn served_areas(out: &Path) -> Vec<String> {
    served_spots(out)
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

/// The starter areas the served overlay's creation table names, each with its number of spots.
fn served_spots(out: &Path) -> Vec<(String, usize)> {
    use dereth_assets::Decode as _;
    let file = dereth_dat::DatFile::open(
        &out.join("overlay")
            .join(dereth_dat::overlay::container_name(ModernDat::Portal)),
    )
    .unwrap();
    let id = dereth_primitives::DataId(CREATION_TABLE);
    let table =
        dereth_assets::tables::CharGen::decode_payload(id, &file.read(id).unwrap()).unwrap();
    table
        .starter_areas
        .into_iter()
        .map(|a| (a.name, a.locations.len()))
        .collect()
}

/// **A world with its own starting areas serves a creation table listing them**: published over its
/// land, a world with `Start: <area>` points serves the land's creation table with one starter area
/// each, in order of their names; a world with one names it (where the land's table named the town
/// its start point lay by); an area's several points (`Start: Arwic #2`) are one area with several
/// spots; and a world with none serves the land's table as the land has it.
#[test]
fn a_world_with_its_own_starting_areas_serves_a_creation_table_listing_them() {
    let f = Fixture::new("publish-starts");
    let world = repo(&f, PICTURE);
    let text = std::fs::read_to_string(&world)
        .unwrap()
        .replace("format_version = 1", "format_version = 2")
        .replace(
            "[land]\nledger = \"land/generations.tsv\"\n",
            "[land]\nland_format = 1\nrecipes = \"land/recipes.tsv\"\n",
        );
    std::fs::write(&world, text).unwrap();
    let on = f.path().join("land/overlay");
    land(&f, &on, 1, true);
    {
        let base =
            lyceum_foundry::dats::DatSet::for_world(&f.dats(), dereth_primitives::EraId::Eor)
                .unwrap();
        let portal = base.file(ModernDat::Portal).unwrap();
        let over = dereth_dat::decompose::revision_over(portal);
        let mut w = dereth_dat::overlay::OverlayWriter::open_or_create(
            &on.join(dereth_dat::overlay::container_name(ModernDat::Portal)),
            portal,
            ModernDat::Portal.file_name(),
            &dereth_dat::overlay::land_world("test-repo", 1001),
            0,
        )
        .unwrap();
        w.put(
            dereth_primitives::DataId(CREATION_TABLE),
            &land_table().encode(),
            1,
            over,
            0,
        )
        .unwrap();
        w.flush(0).unwrap();
    }
    let tool = Tool::default();
    let operator = Publish {
        layer: None,
        land: Some(&on),
        number: false,
        importer: &tool,
    };
    let starts = |rows: &[(&str, u32)]| {
        let mut text = String::new();
        for (name, class) in rows {
            text.push_str(&format!(
                "[[poi]]\nname = \"{name}\"\nweenie_class_id = {class}\n\n[[weenie]]\nclass = {class}\nclass_name = \"start\"\ntype = \"Portal\"\n\n[weenie.position]\nDestination = {{ cell = 0x6498002C, at = [122.5, 76.5, 127.5], rotation = [1.0, 0.0, 0.0, 0.0] }}\n\n"
            ));
        }
        f.write("repo/base/emergence/poi/starts.toml", &text);
    };

    starts(&[("Start: Kehan", 2_300_002), ("Start: Arwic", 2_300_001)]);
    let out = f.path().join("two");
    publish(&world, &f.dats(), &out, &operator).unwrap();
    assert_eq!(served_areas(&out), ["Arwic", "Kehan"]);

    starts(&[("Start: Arwic", 2_300_001)]);
    let out = f.path().join("one");
    publish(&world, &f.dats(), &out, &operator).unwrap();
    assert_eq!(served_areas(&out), ["Arwic"]);

    starts(&[("Start: Arwic", 2_300_001), ("Start: Arwic #2", 2_300_004)]);
    let out = f.path().join("spots");
    publish(&world, &f.dats(), &out, &operator).unwrap();
    assert_eq!(served_spots(&out), [("Arwic".to_owned(), 2)], "one area");

    starts(&[("Arwic Vault", 2_300_003)]);
    let out = f.path().join("none");
    publish(&world, &f.dats(), &out, &operator).unwrap();
    assert_eq!(served_areas(&out), ["Cragstone"], "the land's table");
}
