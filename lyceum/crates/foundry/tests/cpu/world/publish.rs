//! Behaviour: none (tooling: a world repository published for its operator's server, its overlay numbered from the repository's ledger)

use std::cell::RefCell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use dereth_dat::overlay::OverlayDir;
use dereth_dat::ModernDat;
use lyceum_foundry::export::Importer;
use lyceum_foundry::publish::{publish, Publish};
use lyceum_foundry::Error;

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

/// Packs that set one thing differently are told of, as a build does, and nothing is published:
/// what players were sent would be one pack's or the other's by chance.
#[test]
fn a_world_whose_packs_disagree_is_not_published_until_it_says_which_holds() {
    let f = Fixture::new("publish-conflict");
    let world = repo(&f, PICTURE);
    let texture = |category: u32| {
        format!("[[surface-texture]]\nreplace = 0x05000010\nlevels = [0x06000010]\ncategory = {category}\n")
    };
    f.write("repo/base/library/records/sky.toml", &texture(1));
    f.write("repo/base/emergence/records/sky.toml", &texture(2));
    let tool = Tool::default();
    let author = Publish {
        layer: None,
        land: None,
        number: true,
        importer: &tool,
    };
    let out = f.path().join("served");
    let e = publish(&world, &f.dats(), &out, &author).unwrap_err();
    assert!(matches!(&e, Error::Conflicts(c) if c.len() == 1), "{e}");
    assert!(tool.asked.borrow().is_empty(), "nothing built");
    let ledger = world.parent().unwrap().join("land/generations.tsv");
    assert!(!ledger.exists(), "nothing numbered");

    // They agree: it is published.
    f.write("repo/base/emergence/records/sky.toml", &texture(1));
    publish(&world, &f.dats(), &out, &author).unwrap();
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

/// A world repository over a land whose creation table is [`land_table`]'s: its world file, and
/// the land's overlay.
fn world_over_a_land_with_a_table(f: &Fixture) -> (PathBuf, PathBuf) {
    let world = repo(f, PICTURE);
    let text = std::fs::read_to_string(&world)
        .unwrap()
        .replace("format_version = 1", "format_version = 2")
        .replace(
            "[land]\nledger = \"land/generations.tsv\"\n",
            "[land]\nland_format = 1\nrecipes = \"land/recipes.tsv\"\n",
        );
    std::fs::write(&world, text).unwrap();
    let on = f.path().join("land/overlay");
    land(f, &on, 1, true);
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
    (world, on)
}

/// The world's `Start: <area>` points, each a point of interest naming a weenie class whose
/// destination is the spot.
fn write_starts(f: &Fixture, rows: &[(&str, u32)]) {
    let mut text = String::new();
    for (name, class) in rows {
        text.push_str(&format!(
            "[[poi]]\nname = \"{name}\"\nweenie_class_id = {class}\n\n[[weenie]]\nclass = {class}\nclass_name = \"start\"\ntype = \"Portal\"\n\n[weenie.position]\nDestination = {{ cell = 0x6498002C, at = [122.5, 76.5, 127.5], rotation = [1.0, 0.0, 0.0, 0.0] }}\n\n"
        ));
    }
    f.write("repo/base/emergence/poi/starts.toml", &text);
}

/// **A world with its own starting areas serves a creation table listing them**: published over its
/// land, a world with `Start: <area>` points serves the land's creation table with one starter area
/// each, in order of their names; a world with one names it (where the land's table named the town
/// its start point lay by); an area's several points (`Start: Arwic #2`) are one area with several
/// spots; and a world with none serves the land's table as the land has it.
#[test]
fn a_world_with_its_own_starting_areas_serves_a_creation_table_listing_them() {
    let f = Fixture::new("publish-starts");
    let (world, on) = world_over_a_land_with_a_table(&f);
    let tool = Tool::default();
    let operator = Publish {
        layer: None,
        land: Some(&on),
        number: false,
        importer: &tool,
    };
    let starts = |rows: &[(&str, u32)]| write_starts(&f, rows);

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

/// **A world builder's playtest reads the creation table the world serves**: the overlay folder a
/// playtest's server and client read, written for a world with its own starting areas over a land
/// whose table lists another, holds the creation table a publish of the world serves, to the byte,
/// so its server lays no table of its own over the folder and its client, which the server patches
/// with nothing, holds every iteration the server has. A world with none carries the land's table
/// as the land has it.
#[test]
fn a_playtests_overlay_carries_the_creation_table_a_publish_serves() {
    use dereth_assets::Decode as _;
    let f = Fixture::new("playtest-starts");
    let (world, on) = world_over_a_land_with_a_table(&f);
    let tool = Tool::default();
    let operator = Publish {
        layer: None,
        land: Some(&on),
        number: false,
        importer: &tool,
    };
    let table_in = |overlay: &Path| {
        let file = dereth_dat::DatFile::open(
            &overlay.join(dereth_dat::overlay::container_name(ModernDat::Portal)),
        )
        .ok()?;
        file.read(dereth_primitives::DataId(CREATION_TABLE))
            .ok()
            .map(|b| b.to_vec())
    };
    let playtest = |tag: &str| {
        let repo = lyceum_foundry::repo::Repo::open(&world).unwrap();
        let w = lyceum_foundry::repo_world::world_of(
            &repo,
            repo.shown_layers() - 1,
            Some(&on),
            &f.path().join(format!("{tag}-build")),
        )
        .unwrap();
        let session = lyceum_foundry::edit::Session::open_world(w, &f.dats(), None, None).unwrap();
        let dir = f.path().join(format!("{tag}-play/overlay-0"));
        lyceum_foundry::publish::write_playtest_overlay(
            &session,
            &lyceum_foundry::repo_world::world_starts(&repo),
            &dir,
        )
        .unwrap();
        dir
    };

    write_starts(
        &f,
        &[("Start: Kehan", 2_300_002), ("Start: Arwic", 2_300_001)],
    );
    let out = f.path().join("two");
    publish(&world, &f.dats(), &out, &operator).unwrap();
    let served = table_in(&out.join("overlay")).expect("the world's table");
    let played = playtest("two");
    let held = table_in(&played).expect("the playtest's table");
    assert_eq!(held, served, "the table the world serves");
    let id = dereth_primitives::DataId(CREATION_TABLE);
    let areas: Vec<String> = dereth_assets::tables::CharGen::decode_payload(id, &held)
        .unwrap()
        .starter_areas
        .into_iter()
        .map(|a| a.name)
        .collect();
    assert_eq!(areas, ["Arwic", "Kehan"]);

    write_starts(&f, &[("Arwic Vault", 2_300_003)]);
    let held = table_in(&playtest("none")).expect("the land's table");
    let areas: Vec<String> = dereth_assets::tables::CharGen::decode_payload(id, &held)
        .unwrap()
        .starter_areas
        .into_iter()
        .map(|a| a.name)
        .collect();
    assert_eq!(areas, ["Cragstone"], "the land's table");
}

/// The map pages' picture.
const MAP_PICTURE: u32 = lyceum_foundry::publish::MAP_PICTURE;

/// The game's own map picture as the player's files hold it: 24-bit color at its shipped size, a
/// parchment brown.
fn game_map() -> Vec<u8> {
    dereth_assets::RenderSurface {
        id: dereth_primitives::DataId(MAP_PICTURE),
        data_category: 6,
        width: 257,
        height: 267,
        format: 20,
        image_size: 0,
        data_offset: 0,
        default_palette_id: None,
    }
    .encode(&[120, 170, 200].repeat(257 * 267))
}

/// A region of two terrains, the deep sea's (0) and the grassland's (1), each height-table step two
/// meters.
pub fn sea_and_grass() -> Vec<u8> {
    use dereth_assets::region::{GameTime, LandDefs, LandSurf, TerrainType, TexMerge};
    #[allow(clippy::cast_precision_loss)] // a table index
    let table: Vec<f32> = (0..256).map(|i| i as f32 * 2.0).collect();
    let terrain = |name: &str| TerrainType {
        terrain_name: name.into(),
        terrain_color: 0,
        scene_types: Vec::new(),
    };
    dereth_assets::Region {
        id: dereth_primitives::DataId(0x1300_0000),
        region_number: 1,
        version: 0,
        region_name: String::new(),
        land_defs: LandDefs {
            num_block_length: 255,
            num_block_width: 255,
            square_length: 24.0,
            lblock_length: 8,
            vertex_per_cell: 1,
            max_obj_height: 200.0,
            sky_height: 1000.0,
            road_width: 5.0,
            land_height_table: table,
        },
        game_time: GameTime {
            zero_time_of_year: 0.0,
            zero_year: 0,
            day_length: 1.0,
            days_per_year: 1,
            year_spec: String::new(),
            times_of_day: Vec::new(),
            days_of_the_week: Vec::new(),
            seasons: Vec::new(),
        },
        parts_mask: 0,
        sky_info: None,
        sound_info: None,
        scene_info: None,
        terrain_types: vec![terrain("WaterDeepSea"), terrain("Grassland")],
        land_surf: LandSurf {
            surf_type: 0,
            tex_merge: Some(TexMerge {
                base_tex_size: 512,
                corner_terrain_maps: Vec::new(),
                side_terrain_maps: Vec::new(),
                road_maps: Vec::new(),
                roads_across_cells: false,
                terrain_desc: Vec::new(),
            }),
            pal_shift: None,
        },
        region_misc: None,
    }
    .encode()
    .unwrap()
}

/// [`land`] of format 1 with its land record, its region [`sea_and_grass`], and the sea north of the
/// player's four grassland landblocks (landblocks 1 and 2 east, 3 to 8 north); with the map picture
/// drawn from it as the land converter draws it, over the player's files with the land laid on.
/// The picture's record.
fn land_with_map(f: &Fixture, dir: &Path) -> Vec<u8> {
    use dereth_dat::overlay::{container_name, land_world, OverlayWriter};
    use dereth_primitives::DataId;
    use dereth_scene::world_map::{picture, MapGrid};
    land(f, dir, 1, true);
    let base =
        lyceum_foundry::dats::DatSet::for_world(&f.dats(), dereth_primitives::EraId::Eor).unwrap();
    let world = land_world("test-repo", 1001);
    let put = |t: ModernDat, records: &[(u32, Vec<u8>)], first: bool| {
        let file = base.file(t).unwrap();
        let over = dereth_dat::decompose::revision_over(file);
        let mut w = OverlayWriter::open_or_create(
            &dir.join(container_name(t)),
            file,
            t.file_name(),
            &world,
            0,
        )
        .unwrap();
        for (id, bytes) in records {
            w.put(DataId(*id), bytes, 1, over, 0).unwrap();
        }
        if first {
            w.add_iteration(over, 0).unwrap();
        }
        w.flush(0).unwrap();
    };
    put(ModernDat::Portal, &[(0x1300_0000, sea_and_grass())], false);
    let sea: Vec<(u32, Vec<u8>)> = [1u32, 2]
        .into_iter()
        .flat_map(|bx| (3..=8u32).map(move |by| (((bx << 8) | by) << 16) | 0xFFFF))
        .map(|id| {
            let land = dereth_assets::world::CellLandblock {
                id: DataId(id),
                lbi_exists: 0,
                terrain: [0; 81],
                height: [0; 81],
                dense: None,
            };
            (id, land.encode())
        })
        .collect();
    put(ModernDat::Cell, &sea, true);
    let store = dereth_dat::RetailDatStore::open_with(
        base.portal.clone(),
        base.cell.clone(),
        base.portal.clone(),
        None,
    )
    .with_overlay(&OverlayDir::new(dir).unwrap(), Some(&world))
    .unwrap();
    let drawn = picture::draw(&game_map(), MapGrid::read(&store).unwrap()).unwrap();
    put(
        ModernDat::Portal,
        &[(MAP_PICTURE, drawn.record.clone())],
        false,
    );
    drawn.record
}

/// A map picture's pixels, three bytes each, blue first, and its width and height.
fn map_pixels(record: &[u8]) -> (Vec<u8>, (usize, usize)) {
    use dereth_assets::Decode as _;
    let rs = dereth_assets::RenderSurface::decode_payload(
        dereth_primitives::DataId(MAP_PICTURE),
        record,
    )
    .unwrap();
    (
        rs.payload(record).unwrap().to_vec(),
        (rs.width as usize, rs.height as usize),
    )
}

/// **The map picture follows the world's land**: a world over a land that brings its own map
/// picture serves it drawn again from the world's land. One that leaves the land as it is serves
/// the land's picture to the byte, in the land's iteration, so a client holding the land is sent
/// nothing for it; one that raises an island out of the sea serves a picture showing it where a
/// marker on it lands, and the rest of the picture as it was. A pack's own map picture is served
/// as the pack made it.
#[test]
fn a_published_worlds_map_picture_follows_its_edits_to_the_land() {
    use dereth_scene::world_map::picture::SHIPPED;
    let f = Fixture::with_portal("publish-map", &[(MAP_PICTURE, game_map())]);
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
    let land_picture = land_with_map(&f, &on);
    let tool = Tool::default();
    let operator = Publish {
        layer: None,
        land: Some(&on),
        number: false,
        importer: &tool,
    };
    let out = f.path().join("served");
    let served =
        || crate::common::read_through(&f.dats(), &out, ModernDat::Portal, MAP_PICTURE).unwrap();

    publish(&world, &f.dats(), &out, &operator).unwrap();
    assert_eq!(served(), land_picture, "the land's own picture");
    assert_eq!(
        portal_record_iterations(&out)[&MAP_PICTURE],
        iterations(&f, &out)[0],
        "in the land's iteration"
    );

    // An island of grassland raised out of the sea in landblock 0x0107, a hill in its middle.
    f.write(
        "repo/base/emergence/edits/landblocks/0107.toml",
        "[[vertex]]\nat = [1, 1]\nto = [7, 7]\nterrain = 1\nheight = 30\n\n[[vertex]]\nat = [3, 3]\nto = [5, 5]\nheight = 40\n",
    );
    publish(&world, &f.dats(), &out, &operator).unwrap();
    let (before, size) = map_pixels(&land_picture);
    let (after, edited) = map_pixels(&served());
    assert_eq!(edited, size, "the land's own enlargement");
    let bx = SHIPPED.scaled(size.0 / 257);
    // The box pixel a marker on the hill's middle lands on: global land cell (12, 60).
    let shows = |px: usize, py: usize| {
        let ((e0, e1), (n0, n1)) = bx.cells_of(px, py);
        (e0..e1).contains(&12.0) && (n0..n1).contains(&60.0)
    };
    let hill = (bx.y0..=bx.y1)
        .flat_map(|py| (bx.x0..=bx.x1).map(move |px| (px, py)))
        .find(|&(px, py)| shows(px, py))
        .expect("the hill is in the box");
    // Grassland is far greener than it is blue; the sea bluer than green.
    let grass = |p: &[u8]| u16::from(p[0]) + 20 < u16::from(p[1]);
    let at = |(x, y): (usize, usize)| (y * size.0 + x) * 3;
    assert!(
        !grass(&before[at(hill)..][..3]),
        "sea in the land's picture"
    );
    assert!(grass(&after[at(hill)..][..3]), "land in the world's");
    for y in 0..size.1 {
        for x in 0..size.0 {
            if !bx.holds(x, y) {
                assert_eq!(
                    before[at((x, y))..][..3],
                    after[at((x, y))..][..3],
                    "the frame at ({x}, {y})"
                );
            }
        }
    }

    let art = f.path().join("repo/base/emergence/art/map.png");
    std::fs::create_dir_all(art.parent().unwrap()).unwrap();
    std::fs::write(&art, crate::common::png(4, 4, &[9; 64])).unwrap();
    f.write(
        "repo/base/emergence/records/map.toml",
        "[[render-surface]]\nreplace = 0x0600127D\npicture = \"art/map.png\"\nformat = \"r8g8b8\"\n",
    );
    publish(&world, &f.dats(), &out, &operator).unwrap();
    assert_eq!(
        map_pixels(&served()),
        (vec![9; 48], (4, 4)),
        "the pack's own"
    );
}
