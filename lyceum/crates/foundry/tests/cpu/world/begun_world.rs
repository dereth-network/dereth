//! Behaviour: none (tooling: a world that starts from a month of another, opened to change its land)

use std::path::{Path, PathBuf};

use dereth_assets::world::LandblockInfo;
use dereth_dat::ModernDat;
use dereth_primitives::{DataId, EraId, Vec3};
use lyceum_annals::{Annals, Lacks, Schema as Words};
use lyceum_foundry::compile::{write_overlay, Compiled, Field, Staged};
use lyceum_foundry::content::Schema;
use lyceum_foundry::dats::DatSet;
use lyceum_foundry::edit::{Op, Session, Spawn, VertexSet, Weenie};
use lyceum_foundry::repo_world::{begun_world, Begun};
use lyceum_foundry::scratch::Scratch;
use lyceum_foundry::source::{Height, Link, Place, Rotation};
use lyceum_foundry::standing::Standing;
use lyceum_foundry::validate::is_of_world;

use super::repo_spawns::{pair, schema_text};
use crate::common::{self, Fixture, GFXOBJ, HOME, SETUP, SURFACE};

/// A world of two months, and `mine`, which starts from the first of them: with a first update that
/// has the pack `old`, and a second with the packs `packs`.
fn worlds(f: &Fixture, packs: &str) -> PathBuf {
    f.write(
        "other/world.toml",
        "key = \"other\"\ntitle = \"The Other\"\npacks = [\"base\"]\nlineage = [\"2003-06-heart\", \"2003-12-snow\"]\n[base]\ndate = \"1999-11-02\"\n",
    );
    f.write(
        "other/base/pack.toml",
        "name = \"base\"\nversion = \"1\"\ngame = \"ac1\"\nlicense = \"CC0-1.0\"\n",
    );
    for (id, after) in [("2003-06-heart", ""), ("2003-12-snow", "2003-06-heart")] {
        f.write(
            &format!("other/patches/{id}/patch.toml"),
            &format!("id = \"{id}\"\ntitle = \"{id}\"\ndate = \"{}-19\"\nafter = \"{after}\"\npacks = [\"theirs\"]\n", &id[..7]),
        );
        f.write(
            &format!("other/patches/{id}/packs/theirs/pack.toml"),
            "name = \"theirs\"\nversion = \"1\"\n",
        );
    }
    f.write(
        "mine/patches/2003-07-one/patch.toml",
        "id = \"2003-07-one\"\ntitle = \"One\"\ndate = \"2003-07-01\"\nafter = \"2003-06-heart\"\npacks = [\"old\"]\n",
    );
    f.write(
        "mine/patches/2003-07-one/packs/old/pack.toml",
        "name = \"old\"\nversion = \"1\"\n",
    );
    f.write(
        "mine/patches/2003-08-second-update/patch.toml",
        &format!("id = \"2003-08-second-update\"\ntitle = \"Second Update\"\ndate = \"2003-08-01\"\nafter = \"2003-07-one\"\npacks = [{packs}] # mine\n"),
    );
    f.write(
        "mine/world.toml",
        "format_version = 1\nkey = \"mine\"\ngame = \"ac1\"\nauthors = [\"Kim\", \"Lee\"]\nlineage = [\"2003-07-one\", \"2003-08-second-update\"]\n[from]\nkey = \"other\"\ntitle = \"The Other\"\nmonth = \"2003-06-heart\"\nworld = \"../other/world.toml\"\n",
    )
}

fn begun(f: &Fixture, world: &Path) -> Begun {
    let begun = begun_world(world, (EraId::Eor, None), &f.path().join("out")).unwrap();
    begun.expect("a world that starts from a month")
}

/// A point in the middle of [`HOME`] set to another height.
fn raise(s: &mut Session) {
    s.apply(&Op::SetVertices(vec![VertexSet {
        gx: 8 + 3,
        gy: 8 + 4,
        field: Field::Height,
        value: 41,
    }]))
    .unwrap();
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn a_world_that_starts_from_a_month_has_only_its_own_updates_packs_the_later_over_the_earlier() {
    let f = Fixture::new("begun-packs");
    let world = worlds(&f, "\"land\"");
    let land = "mine/patches/2003-08-second-update/packs/land/pack.toml";
    f.write(land, "name = \"land\"\nversion = \"1\"\n");
    let b = begun(&f, &world);
    let names: Vec<_> = b.world.packs.iter().filter_map(|p| p.file_name()).collect();
    assert_eq!(names, ["old", "land"]);
    assert_eq!(
        (b.update.as_str(), &b.new_pack),
        ("2003-08-second-update", &None)
    );
    let over: Vec<_> = b
        .world
        .overrides
        .iter()
        .map(|o| (&*o.pack, &*o.over))
        .collect();
    assert_eq!(over, [("land", "old")]);
    // Any other world is opened as it always was.
    let other = f.path().join("other/world.toml");
    assert!(begun_world(&other, (EraId::Eor, None), f.path())
        .unwrap()
        .is_none());
}

#[test]
fn an_update_gets_its_pack_when_its_land_is_first_saved_and_not_before() {
    let f = Fixture::new("begun-new-pack");
    let world = worlds(&f, "");
    let update = f.path().join("mine/patches/2003-08-second-update");
    let b = begun(&f, &world);
    let mut s = Session::open_begun(b, &f.dats(), None).unwrap();
    assert!(s.save().unwrap().is_empty());
    assert!(
        !update.join("packs").exists(),
        "nothing is written by looking"
    );

    raise(&mut s);
    s.save().unwrap();
    let pack = update.join("packs/second-update");
    let header: toml::Table = text(&pack.join("pack.toml")).parse().unwrap();
    let said = |k: &str| header[k].as_str().unwrap();
    assert_eq!(
        [said("name"), said("license"), said("description")],
        ["second-update", "CC0-1.0", "Second Update"]
    );
    assert_eq!(
        header["authors"].as_array().unwrap()[0].as_str(),
        Some("Lee")
    );
    let patch = text(&update.join("patch.toml"));
    assert!(
        patch.contains("packs = [\"second-update\"] # mine"),
        "{patch}"
    );
    assert!(pack.join("edits/landblocks/0101.toml").is_file());

    // Opened again, it is the pack that is edited, and what was changed is there.
    let b = begun(&f, &world);
    assert_eq!(b.new_pack, None);
    let s = Session::open_begun(b, &f.dats(), None).unwrap();
    assert_eq!(s.terrain(HOME).unwrap().height[3 * 9 + 4], 41);
}

#[test]
fn a_pack_edit_content_made_meanwhile_is_taken_and_keeps_what_it_says() {
    let f = Fixture::new("begun-both");
    let world = worlds(&f, "");
    let update = f.path().join("mine/patches/2003-08-second-update");
    let mut s = Session::open_begun(begun(&f, &world), &f.dats(), None).unwrap();
    raise(&mut s);
    let theirs = "name = \"second-update\"\nversion = \"2\"\n";
    f.write(
        "mine/patches/2003-08-second-update/packs/second-update/pack.toml",
        theirs,
    );
    let patch = update.join("patch.toml");
    let listed = text(&patch).replace("packs = []", "packs = [\"second-update\"]");
    std::fs::write(&patch, &listed).unwrap();
    s.save().unwrap();
    assert_eq!(text(&patch), listed, "it is listed once");
    assert_eq!(text(&update.join("packs/second-update/pack.toml")), theirs);
    assert!(update
        .join("packs/second-update/edits/landblocks/0101.toml")
        .is_file());
}

#[test]
fn what_is_wrong_in_the_month_is_told_of_only_where_the_world_changes_it() {
    let f = Fixture::new("begun-faults");
    let world = worlds(&f, "");
    // The month has two landblocks whose statics record counts cells that aren't there.
    let mut month = Compiled::default();
    let cells = month.records.entry(ModernDat::Cell).or_default();
    let mut put = |id: u32, bytes: Vec<u8>| {
        let (bytes, version) = (bytes.into(), 1);
        cells.insert(id, Staged { bytes, version });
    };
    for lb in [HOME, 0x0202] {
        let id = u32::from(lb) << 16;
        let statics = LandblockInfo {
            id: DataId(id | 0xFFFE),
            num_cells: 2,
            ..common::home_statics()
        };
        put(id | 0xFFFE, statics.encode());
        put(id | 0xFFFF, common::terrain(lb, true).encode());
    }
    let dir = f.path().join("month");
    let files = DatSet::open(&f.dats()).unwrap();
    write_overlay(&month, &files, "month", &dir).unwrap();
    let out = f.path().join("out");
    let begun = begun_world(&world, (EraId::Eor, Some(&dir)), &out).unwrap();
    let mut s = Session::open_begun(begun.unwrap(), &f.dats(), None).unwrap();
    let wrong = |s: &Session, at: &str| -> [Vec<String>; 2] {
        let scratch = f.path().join(at);
        let (_held, written) = Scratch::create(&scratch, s).unwrap();
        let all = s.check(&written.dir).unwrap();
        let all: Vec<String> = all.into_iter().map(|f| f.text).collect();
        let own = all.iter().filter(|t| is_of_world(s.compiled(), t));
        [own.cloned().collect(), all.clone()]
    };
    let [own, all] = wrong(&s, "as-it-is");
    assert_eq!((own.len(), all.len()), (0, 2), "{all:?}");
    // The ground of one of them raised: what was wrong there before stays wrong.
    raise(&mut s);
    let [own, all] = wrong(&s, "raised");
    assert_eq!((own.len(), all.len()), (1, 2), "{all:?}");
    assert!(own[0].starts_with("0x0101FFFE: says 2 cells"), "{own:?}");
    assert!(is_of_world(s.compiled(), "pack/rows.sql:3: no record"));
}

/// The files of a month that lacks the model [`SETUP`] and the surface [`SURFACE`], which the
/// player's own have.
fn month_without(f: &Fixture) -> PathBuf {
    let mut month = Compiled::default();
    let gone = month.tombstones.entry(ModernDat::Portal).or_default();
    gone.extend([(SETUP, 0), (SURFACE, 0)]);
    let dir = f.path().join("month");
    let files = DatSet::open(&f.dats()).unwrap();
    write_overlay(&month, &files, "month", &dir).unwrap();
    dir
}

/// The world of [`worlds`] whose last pack has a room of its own, and the statics `rows` in
/// [`HOME`], over [`month_without`].
fn over_that_month(f: &Fixture, rows: &str) -> Session {
    let world = worlds(f, "\"land\"");
    let pack = "mine/patches/2003-08-second-update/packs/land";
    f.write(
        &format!("{pack}/pack.toml"),
        "name = \"land\"\nversion = \"1\"\n",
    );
    super::piece::source(f, false, "portal_0");
    for part in ["records/room.toml", "art/hall.gltf", "art/hall.bin"] {
        let to = f.path().join(pack).join(part);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(f.path().join("sample").join(part), to).unwrap();
    }
    if !rows.is_empty() {
        f.write(&format!("{pack}/edits/landblocks/0101.toml"), rows);
    }
    let out = f.path().join("out");
    let begun = begun_world(&world, (EraId::Eor, Some(&month_without(f))), &out).unwrap();
    Session::open_begun(begun.unwrap(), &f.dats(), None).unwrap()
}

fn stand(model: u32, x: f32) -> Op {
    let z = Height::Ground;
    Op::PlaceStatic {
        landblock: HOME,
        model: DataId(model),
        at: Place { x, y: 30.0, z },
        rotation: Rotation::Heading(0.0),
        name: None,
    }
}

/// The room the world brings, set in landblock 0x0202 and drawn with `surfaces`.
fn room(environment: DataId, surfaces: &[DataId]) -> Op {
    Op::PlaceCell {
        landblock: 0x0202,
        environment,
        piece: 0,
        surfaces: surfaces.to_vec(),
        at: [40.0, 40.0, -40.0],
        rotation: Rotation::Heading(0.0),
        links: vec![Link::Shut, Link::Shut],
    }
}

/// What a month lacks is refused in every edit that names it, and nothing changes; what the month
/// has, and what the world brings itself, is taken.
#[test]
fn a_world_that_starts_from_a_month_takes_only_what_the_month_has_and_what_it_brings_itself() {
    let f = Fixture::new("begun-lacks");
    let mut s = over_that_month(&f, "");
    assert!(s.is_begun());
    let refused = |s: &mut Session, op: &Op| {
        let before = s.compiled().records.clone();
        let why = s.apply(op).unwrap_err().to_string();
        assert!(s.compiled().records == before, "{why}: nothing changes");
        why
    };
    let no_model = "this month has no model 0x02000001";
    let no_surface = "this month has no surface 0x08000010";
    assert_eq!(refused(&mut s, &stand(SETUP, 30.0)), no_model);
    let both = Op::Batch(vec![stand(GFXOBJ, 40.0), stand(SETUP, 30.0)]);
    assert_eq!(refused(&mut s, &both), no_model);
    s.apply(&stand(GFXOBJ, 30.0)).unwrap();

    let own = s.new_pieces()[0].clone();
    assert!(s.has_record(own.environment) && !s.has_record(DataId(SETUP)));
    let gone = vec![DataId(SURFACE); own.surfaces.len()];
    assert_eq!(refused(&mut s, &room(own.environment, &gone)), no_surface);
    s.apply(&room(own.environment, &own.surfaces)).unwrap();
    let cell = *s.cells(0x0202).keys().next().unwrap();
    let landblock = 0x0202;
    let dress = Op::DressCell {
        landblock,
        cell,
        surfaces: gone,
    };
    assert_eq!(refused(&mut s, &dress), no_surface);
    let chair = Op::AddCellStatic {
        landblock,
        cell,
        model: DataId(SETUP),
        at: [40.0, 40.0, -40.0],
        rotation: Rotation::Heading(0.0),
    };
    assert_eq!(refused(&mut s, &chair), no_model);
}

/// A world that has such a thing already still opens, and everything else in it can be changed.
#[test]
fn what_a_world_has_that_its_month_lacks_stays_until_it_is_taken_away() {
    let f = Fixture::new("begun-had");
    let rows = "[[static]]\nmodel = 0x02000001\nat = [50.0, 50.0, \"ground\"]\n";
    let mut s = over_that_month(&f, rows);
    s.apply(&stand(GFXOBJ, 30.0)).unwrap();
    let again = s.apply(&stand(SETUP, 30.0)).unwrap_err().to_string();
    assert_eq!(again, "this month has no model 0x02000001");
    let which = s.origins(HOME)[2].clone();
    let landblock = HOME;
    s.apply(&Op::RemoveStatic { landblock, which }).unwrap();
    assert_eq!(s.statics(HOME).unwrap().objects.len(), 3);
}

/// Any other world over such files takes what it took: its own files may have been meant to go.
#[test]
fn a_world_that_starts_from_no_month_takes_what_its_import_takes_away() {
    let f = Fixture::new("begun-not");
    let world = f.world();
    let text = text(&world);
    let month = month_without(&f);
    let import = format!("{text}imports = [{:?}]\n", month.file_name().unwrap());
    std::fs::write(&world, import).unwrap();
    let mut s = Session::open(&world, &f.dats(), None).unwrap();
    assert!(!s.is_begun() && s.has_record(DataId(SETUP)));
    s.apply(&stand(SETUP, 30.0)).unwrap();
}

/// A placement of class 100 in [`HOME`] with the number `guid`, so many meters east.
fn placement(guid: u32, east: f32) -> String {
    format!("[[placement]]\nguid = {guid:#010X}\nclass = 100\ncell = 0x01010001\nat = [{east:?}, 6.0, 7.0]\nrotation = [1.0, 0.0, 0.0, 0.0]\n")
}

/// [`worlds`], where creatures stand: two of the other world's, one of each of its months, and one
/// of the first update's.
fn inhabited(f: &Fixture) -> PathBuf {
    let world = worlds(f, "");
    let weenie = text(&pair().join("weenie-100.toml"));
    f.write("other/base/weenie/00100.toml", &weenie);
    let rows = [
        (
            "other/base",
            placement(0x7010_1005, 5.0) + &placement(0x7010_1006, 15.0),
        ),
        (
            "other/patches/2003-06-heart/packs/theirs",
            "[[placement]]\nguid = 0x70101006\nat = [16.0, 6.0, 7.0]\n".to_owned(),
        ),
        (
            "other/patches/2003-12-snow/packs/theirs",
            placement(0x7010_1007, 25.0),
        ),
        (
            "mine/patches/2003-07-one/packs/old",
            placement(0x7010_1800, 35.0),
        ),
    ];
    for (pack, rows) in rows {
        f.write(&format!("{pack}/landblock/0101.toml"), &rows);
    }
    world
}

/// What stands in the world's newest update, as its files are now.
fn standing(f: &Fixture, world: &Path) -> Standing {
    let pack = begun(f, world).world.packs.last().unwrap().clone();
    let name = pack.file_name().unwrap().to_str().unwrap().to_owned();
    standing_of(world, &name, &pack)
}

/// What stands in the update that has the pack `name` in the folder `pack`.
fn standing_of(world: &Path, name: &str, pack: &Path) -> Standing {
    let lineage = lyceum_annals::repository::lineage(world).unwrap();
    let words = Words::of_text(&schema_text()).unwrap();
    let annals = Annals::open(&lineage, words, None, &|_| Err("not kept".into())).unwrap();
    assert!(annals.problems.is_empty(), "{:?}", annals.problems);
    let names = Schema::read(&schema_text()).unwrap();
    Standing::read(&annals, &names, (name, pack)).unwrap()
}

/// The months stop at one that is made from a database, without it: why is said, whichever update is
/// asked about.
#[test]
fn what_keeps_the_months_away_is_why_nobody_stands_there() {
    let f = Fixture::new("begun-no-database");
    let world = worlds(&f, "");
    f.write(
        "other/patches/2003-06-heart/checkpoint.toml",
        "world = \"known\"\nsource = \"a known world\"\nrevision = \"v1\"\n",
    );
    let pack = world.with_file_name("patches/2003-08-second-update/packs/own");
    let lineage = lyceum_annals::repository::lineage(&world).unwrap();
    let words = Words::of_text(&schema_text()).unwrap();
    let why = "the database isn't here";
    let annals = Annals::open(&lineage, words, None, &|_| Err(Lacks::missing(why))).unwrap();
    let names = Schema::read(&schema_text()).unwrap();
    let stands = Standing::read(&annals, &names, ("own", &pack));
    assert_eq!(stands.unwrap_err(), why);
}

/// The world opened with what stands in its newest update.
fn stands(f: &Fixture, world: &Path) -> Session {
    let mut s = Session::open_begun(begun(f, world), &f.dats(), None).unwrap();
    s.set_schema(Some(Schema::read(&schema_text()).unwrap()));
    s.open_standing(standing(f, world)).unwrap();
    s.show_server_spawns([HOME]);
    s
}

/// The number of each who stands there, and how far east.
fn who(s: &Session) -> Vec<(String, f32)> {
    let mut all: Vec<_> = (s.spawns().into_iter())
        .map(|s| (s.guid, s.frame.origin.x))
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

fn spawn(s: &Session, guid: &str) -> Spawn {
    let all = s.spawns();
    all.into_iter().find(|s| s.guid == guid).expect("it stands")
}

#[test]
fn what_stands_in_the_month_and_in_the_updates_before_is_seen_and_nothing_later() {
    let f = Fixture::new("begun-standing");
    let world = inhabited(&f);
    let s = stands(&f, &world);
    let all = [
        ("0x70101005", 5.0),
        ("0x70101006", 16.0),
        ("0x70101800", 35.0),
    ];
    assert_eq!(who(&s), all.map(|(g, x)| (g.to_owned(), x)));
    assert!(s.spawns().iter().all(|s| s.server), "none is the pack's");
}

#[test]
fn somebody_moved_or_placed_is_a_row_of_the_newest_updates_pack() {
    let f = Fixture::new("begun-moved");
    let world = inhabited(&f);
    let before = |path: &str| text(&f.path().join(path));
    let old = "mine/patches/2003-07-one/packs/old/landblock/0101.toml";
    let was = before(old);
    let mut s = stands(&f, &world);
    for (guid, x) in [("0x70101006", 20.0), ("0x70101800", 40.0)] {
        let of = spawn(&s, guid);
        s.apply(&Op::MoveSpawn {
            file: of.file,
            guid: of.guid,
            origin: Vec3::new(x, 6.0, 7.0),
            heading: 0.0,
        })
        .unwrap();
    }
    s.apply(&Op::PlaceSpawn {
        landblock: HOME,
        weenie: Weenie::Class(100),
        origin: Vec3::new(50.0, 60.0, 8.0),
        heading: 0.0,
    })
    .unwrap();
    s.save().unwrap();
    assert_eq!(before(old), was, "the update before keeps its own");

    let pack = "mine/patches/2003-08-second-update/packs/second-update";
    let rows: toml::Table = before(&format!("{pack}/landblock/0101.toml"))
        .parse()
        .unwrap();
    let rows = rows["placement"].as_array().unwrap();
    let row = |guid: i64| {
        let is = |r: &&toml::Value| r["guid"].as_integer() == Some(guid);
        rows.iter().find(is).expect("a row of it")
    };
    for (guid, x) in [(0x7010_1006, 20.0), (0x7010_1800, 40.0)] {
        assert_eq!(row(guid).get("class"), None, "only what changed");
        assert_eq!(row(guid)["at"][0].as_float(), Some(x));
    }
    assert_eq!(row(0x7010_1801)["class"].as_integer(), Some(100));
    assert_eq!(rows.len(), 3);
    // The class is the month's, which its pack doesn't say.
    let scratch = f.path().join("scratch");
    s.write_scratch(&scratch).unwrap();
    let faults = s.check(&scratch).unwrap();
    let of_rows = faults.iter().filter(|f| f.text.contains("names class"));
    assert_eq!(of_rows.count(), 0, "{faults:?}");

    // Opened again, they stand where they were put, and are the update's now.
    let s = stands(&f, &world);
    let all = [
        ("0x70101005", 5.0),
        ("0x70101006", 20.0),
        ("0x70101800", 40.0),
        ("0x70101801", 50.0),
    ];
    assert_eq!(who(&s), all.map(|(g, x)| (g.to_owned(), x)));
    let server: Vec<bool> = all.iter().map(|(g, _)| spawn(&s, g).server).collect();
    assert_eq!(server, [true, false, false, false]);
}

#[test]
fn everybody_who_stands_outdoors_follows_the_ground_in_one_step() {
    let region = (0x1300_0000, super::publish::sea_and_grass());
    let f = Fixture::with_portal("begun-follow", &[region]);
    let world = inhabited(&f);
    // One more of the month's own, on the ground that rises.
    f.write(
        "other/base/landblock/more.toml",
        &placement(0x7010_1004, 40.0),
    );
    let mut s = stands(&f, &world);
    let heights = |s: &Session| -> Vec<(String, f32, f32)> {
        let mut all: Vec<_> = (s.spawns().into_iter())
            .map(|p| {
                let at = p.frame.origin;
                let ground = s.ground(HOME, at.x, at.y).expect("there is ground");
                (p.guid, at.z, ground)
            })
            .collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all
    };
    let before = heights(&s);
    let steps = s.history().0;
    let sets = [(1, 1), (2, 1)].map(|(x, y)| VertexSet {
        gx: 8 + x,
        gy: 8 + y,
        field: Field::Height,
        value: 60,
    });
    let op = Op::SetVertices(sets.to_vec());
    let (_, moved) = s.apply_following(&op, false).unwrap();
    let after = heights(&s);
    let rises = before.iter().zip(&after);
    let rises: Vec<[f32; 2]> = rises.map(|(b, a)| [a.1 - b.1, a.2 - b.2]).collect();
    assert!(
        rises.iter().all(|[they, it]| (they - it).abs() < 0.01),
        "{rises:?}"
    );
    let risen = rises.iter().filter(|r| r[1] > 1.0).count();
    assert!(risen > 1, "{rises:?}");
    assert_eq!(moved, risen);
    assert_eq!(s.history().0, steps + 1, "one step");
    s.undo().unwrap();
    assert_eq!(heights(&s), before);
}

/// The newest update's pack.
const NEWEST: &str = "mine/patches/2003-08-second-update/packs/second-update";

/// Somebody moved so far east, heading north.
fn push(s: &mut Session, guid: &str, east: f32) {
    let of = spawn(s, guid);
    s.apply(&Op::MoveSpawn {
        file: of.file,
        guid: of.guid,
        origin: Vec3::new(east, 6.0, 7.0),
        heading: 0.0,
    })
    .unwrap();
}

/// Somebody of the months before removed.
fn remove(s: &mut Session, guid: &str) {
    let of = spawn(s, guid);
    let op = match of.server {
        true => Op::RemoveServerSpawn {
            file: of.file,
            guid: of.guid,
        },
        false => Op::RemoveSpawn { file: of.file },
    };
    s.apply(&op).unwrap();
}

/// What another program saves: one of the month's moved, and one placed, beside what the files
/// hold.
fn saved_elsewhere(f: &Fixture) {
    let file = format!("{NEWEST}/landblock/0101.toml");
    let held = std::fs::read_to_string(f.path().join(&file)).unwrap_or_default();
    let moved = "[[placement]]\nguid = 0x70101005\nat = [8.0, 6.0, 7.0]\n";
    f.write(&file, &(held + moved + &placement(0x7010_1900, 60.0)));
}

fn are(s: &Session, all: &[(&str, f32)]) {
    let all: Vec<_> = all.iter().map(|(g, x)| ((*g).to_owned(), *x)).collect();
    assert_eq!(who(s), all);
}

#[test]
fn what_another_program_saves_is_taken_in_and_what_is_not_saved_here_stays() {
    let f = Fixture::new("begun-again");
    let world = inhabited(&f);
    let mut s = stands(&f, &world);
    // The pack is there from the first save on.
    push(&mut s, "0x70101006", 20.0);
    s.save().unwrap();
    push(&mut s, "0x70101800", 40.0);
    remove(&mut s, "0x70101006");
    saved_elsewhere(&f);

    let touched = s.stand_again(standing(&f, &world)).unwrap();
    assert_eq!(touched.touched.landblocks, [HOME].into());
    let both = [
        ("0x70101005", 8.0),
        ("0x70101800", 40.0),
        ("0x70101900", 60.0),
    ];
    are(&s, &both);
    assert!(s.unsaved(), "what was changed here is still to be saved");
    assert!(s.changed_elsewhere().is_empty());

    s.save().unwrap();
    are(&s, &both);
    are(&stands(&f, &world), &both);

    // Nothing was saved since: nothing stands otherwise.
    let touched = s.stand_again(standing(&f, &world)).unwrap();
    assert_eq!(touched.touched.landblocks, [].into());
    assert!(!s.unsaved());
}

#[test]
fn a_step_from_before_another_program_saved_takes_back_only_what_it_did() {
    let f = Fixture::new("begun-again-undo");
    let world = inhabited(&f);
    let mut s = stands(&f, &world);
    push(&mut s, "0x70101006", 20.0);
    s.save().unwrap();
    push(&mut s, "0x70101800", 40.0);
    remove(&mut s, "0x70101006");
    saved_elsewhere(&f);
    s.stand_again(standing(&f, &world)).unwrap();

    let theirs = [("0x70101005", 8.0), ("0x70101900", 60.0)];
    let with = |mine: &[(&'static str, f32)]| {
        let mut all = [&theirs[..], mine].concat();
        all.sort_by(|a, b| a.0.cmp(b.0));
        all
    };
    let steps = [
        with(&[("0x70101800", 40.0)]),
        with(&[("0x70101006", 20.0), ("0x70101800", 40.0)]),
        with(&[("0x70101006", 20.0), ("0x70101800", 35.0)]),
        with(&[("0x70101006", 16.0), ("0x70101800", 35.0)]),
    ];
    for after in &steps[1..] {
        s.undo().unwrap();
        are(&s, after);
    }
    s.save().unwrap();
    are(&stands(&f, &world), &steps[3]);
    for after in steps[..3].iter().rev() {
        s.redo().unwrap();
        are(&s, after);
    }
    s.save().unwrap();
    are(&stands(&f, &world), &steps[0]);
}

#[test]
fn the_rows_of_a_worlds_packs_are_looked_at_and_not_their_land_artwork_or_headers() {
    let f = Fixture::new("begun-stamps");
    let world = inhabited(&f);
    let mut s = stands(&f, &world);
    raise(&mut s);
    push(&mut s, "0x70101006", 20.0);
    s.save().unwrap();
    let home = world.parent().unwrap();
    let seen = lyceum_foundry::standing::stamps(home);
    let names: Vec<_> = (seen.keys())
        .map(|p| p.strip_prefix(f.path()).unwrap().to_str().unwrap())
        .map(|p| p.replace('\\', "/"))
        .collect();
    let old = "mine/patches/2003-07-one/packs/old/landblock/0101.toml";
    let new = format!("{NEWEST}/landblock/0101.toml");
    assert_eq!(names, [old, &new]);
}

/// The newest update's rows of [`HOME`], as they are saved.
fn rows(f: &Fixture) -> String {
    text(&f.path().join(format!("{NEWEST}/landblock/0101.toml")))
}

/// What another program adds to them.
fn add(f: &Fixture, row: &str) {
    let held = rows(f);
    f.write(&format!("{NEWEST}/landblock/0101.toml"), &(held + row));
}

/// A creature placed so far east, and its number.
fn place(s: &mut Session, east: f32) -> String {
    let had: Vec<String> = who(s).into_iter().map(|w| w.0).collect();
    s.apply(&Op::PlaceSpawn {
        landblock: HOME,
        weenie: Weenie::Class(100),
        origin: Vec3::new(east, 60.0, 8.0),
        heading: 0.0,
    })
    .unwrap();
    let mut new = who(s).into_iter().map(|w| w.0);
    new.find(|g| !had.contains(g)).expect("one more stands")
}

/// The world opened with a pack in its newest update, where one creature was moved and saved.
fn with_a_pack(f: &Fixture) -> (PathBuf, Session) {
    let world = inhabited(f);
    let mut s = stands(f, &world);
    push(&mut s, "0x70101006", 20.0);
    s.save().unwrap();
    (world, s)
}

#[test]
fn who_is_placed_here_gets_another_number_when_another_program_saves_somebody_with_its_own() {
    let f = Fixture::new("begun-number");
    let (world, mut s) = with_a_pack(&f);
    assert_eq!(place(&mut s, 50.0), "0x70101801");
    assert_eq!(place(&mut s, 51.0), "0x70101802");
    push(&mut s, "0x70101801", 55.0);
    s.undo().unwrap();
    add(
        &f,
        &(placement(0x7010_1801, 90.0) + &placement(0x7010_1803, 93.0)),
    );
    let again = s.stand_again(standing(&f, &world)).unwrap();
    let other = [("0x70101801".to_owned(), "0x70101804".to_owned())];
    assert_eq!(again.numbers, other.into());
    assert!(again.lost.is_empty(), "{:?}", again.lost);
    let month = [
        ("0x70101005", 5.0),
        ("0x70101006", 20.0),
        ("0x70101800", 35.0),
    ];
    let with = |more: &[(&'static str, f32)]| [&month[..], more].concat();
    let theirs = [("0x70101801", 90.0), ("0x70101803", 93.0)];
    let all = with(&[
        theirs[0],
        ("0x70101802", 51.0),
        theirs[1],
        ("0x70101804", 50.0),
    ]);
    are(&s, &all);
    s.save().unwrap();
    are(&stands(&f, &world), &all);

    // The steps are about who was placed here, and not about who has that number now.
    s.redo().unwrap();
    assert_eq!(spawn(&s, "0x70101804").frame.origin.x, 55.0);
    for _ in 0..3 {
        s.undo().unwrap();
    }
    are(&s, &with(&theirs));
    s.save().unwrap();
    are(&stands(&f, &world), &with(&theirs));
}

#[test]
fn what_another_program_changed_of_a_thing_stays_beside_what_was_changed_of_it_here() {
    let f = Fixture::new("begun-fields");
    let (world, mut s) = with_a_pack(&f);
    push(&mut s, "0x70101005", 30.0);
    add(
        &f,
        "[[placement]]\nguid = 0x70101005\nrotation = [0.0, 0.0, 0.0, 1.0]\n",
    );
    s.stand_again(standing(&f, &world)).unwrap();
    s.save().unwrap();
    let reads = |s: &Session| {
        let of = spawn(s, "0x70101005").frame;
        (of.origin.x, of.rotation.z.abs())
    };
    assert_eq!(reads(&s), (30.0, 1.0));
    assert_eq!(reads(&stands(&f, &world)), (30.0, 1.0));
    s.undo().unwrap();
    assert_eq!(reads(&s), (5.0, 1.0), "only the move is taken back");
    s.save().unwrap();
    assert_eq!(reads(&stands(&f, &world)), (5.0, 1.0));
    s.redo().unwrap();
    assert_eq!(reads(&s), (30.0, 1.0));
}

#[test]
fn where_both_changed_the_same_the_save_asks_which_is_kept() {
    let theirs = "[[placement]]\nguid = 0x70101005\nat = [60.0, 6.0, 7.0]\n";
    for keeps in [true, false] {
        let f = Fixture::new(if keeps {
            "begun-ask-mine"
        } else {
            "begun-ask-theirs"
        });
        let (world, mut s) = with_a_pack(&f);
        push(&mut s, "0x70101005", 30.0);
        add(&f, theirs);
        s.stand_again(standing(&f, &world)).unwrap();
        let x = |s: &Session| spawn(s, "0x70101005").frame.origin.x;
        assert_eq!(x(&s), 30.0, "what isn't saved stays");
        let saved = rows(&f);
        // It is asked once more when the files were read again before the answer.
        s.stand_again(standing(&f, &world)).unwrap();
        s.save().unwrap_err();
        assert_eq!(s.changed_elsewhere().len(), 1);
        assert_eq!(rows(&f), saved, "nothing is written before the answer");
        if keeps {
            s.keep_mine();
            s.save().unwrap();
        } else {
            s.take_disk().unwrap();
            assert!(!s.unsaved());
        }
        let stays = if keeps { 30.0 } else { 60.0 };
        assert_eq!((x(&s), x(&stands(&f, &world))), (stays, stays));
        s.save().unwrap();
    }
}

#[test]
fn who_another_program_took_away_is_gone_here_too() {
    let f = Fixture::new("begun-gone");
    let (world, mut s) = with_a_pack(&f);
    place(&mut s, 50.0);
    s.save().unwrap();
    push(&mut s, "0x70101005", 30.0);
    push(&mut s, "0x70101801", 55.0);
    push(&mut s, "0x70101800", 40.0);
    let cut = rows(&f).find("[[placement]]\nguid = 0x70101801").unwrap();
    let kept = rows(&f)[..cut].to_owned();
    f.write(&format!("{NEWEST}/landblock/0101.toml"), &kept);
    let gone = "[[remove]]\nitem = \"spawn 0x70101005\"\n";
    f.write(&format!("{NEWEST}/remove.toml"), gone);
    s.stand_again(standing(&f, &world)).unwrap();
    let left = [("0x70101006", 20.0), ("0x70101800", 40.0)];
    are(&s, &left);
    s.save().unwrap();
    are(&stands(&f, &world), &left);
    assert!(!rows(&f).contains("0x70101005"), "no row of who is gone");
}

#[test]
fn an_update_added_since_leaves_what_is_changed_in_the_one_that_was_opened() {
    let f = Fixture::new("begun-newer");
    let (world, mut s) = with_a_pack(&f);
    let newest = standing(&f, &world);
    assert_eq!(newest.newer(), None);
    f.write(
        "mine/patches/2003-09-third/patch.toml",
        "id = \"2003-09-third\"\ntitle = \"Third\"\ndate = \"2003-09-01\"\nafter = \"2003-08-second-update\"\npacks = [\"third\"]\n",
    );
    let third = "mine/patches/2003-09-third/packs/third";
    f.write(
        &format!("{third}/pack.toml"),
        "name = \"third\"\nversion = \"1\"\n",
    );
    f.write(
        &format!("{third}/landblock/0101.toml"),
        "[[placement]]\nguid = 0x70101006\nat = [70.0, 6.0, 7.0]\n",
    );
    let lineage = text(&world).replace("-update\"]", "-update\", \"2003-09-third\"]");
    std::fs::write(&world, lineage).unwrap();

    let now = standing_of(&world, "second-update", &f.path().join(NEWEST));
    assert_eq!(now.newer(), Some("2003-09-third"));
    s.stand_again(now).unwrap();
    assert_eq!(s.mirror().unwrap().layer, "2003-08-second-update");
    let x = |s: &Session| spawn(s, "0x70101006").frame.origin.x;
    assert_eq!(x(&s), 20.0, "as it is in the update that is edited");
    push(&mut s, "0x70101006", 22.0);
    s.save().unwrap();
    let again = standing_of(&world, "second-update", &f.path().join(NEWEST));
    s.stand_again(again).unwrap();
    assert_eq!(x(&s), 22.0);
    assert_eq!(x(&stands(&f, &world)), 70.0, "the newer one's is its own");
}

#[test]
fn what_a_pack_borrows_goes_by_the_id_the_lockfile_has_and_a_save_keeps_where_it_is() {
    let f = Fixture::new("begun-borrows");
    let world = worlds(&f, "");
    f.write(
        "mine/patches/2003-07-one/packs/old/records/looks.toml",
        "[[borrowed]]\nname = \"sign\"\nfrom = \"2010-06-shifting-gears\"\nrecords = [0x06001234]\n\n[[surface-texture]]\nname = \"sign-laid\"\nlevels = [\"sign\"]\n",
    );
    let open = || Session::open_begun(begun(&f, &world), &f.dats(), None);
    // Nobody looked up yet where it is.
    let why = open().err().unwrap().to_string();
    assert!(
        why.contains("looks.toml:1") && why.contains("world.lock doesn't say yet"),
        "{why}"
    );

    let lock = "# This world's ids, numbered by another program.\n\n[render-surface]\n\"old:sign\" = 0x06FF0001\n\n[surface-texture]\n\"old:sign-laid\" = 0x05FF0001\n\n[borrowed.\"old:sign\"]\nfrom = \"2010-06-shifting-gears\"\nnamed = [0x06001234]\n\n[[borrowed.\"old:sign\".file]]\ncapture = \"portal-2010-06-09\"\nsha256 = \"00\"\nrecords = [0x06001234]\n";
    let lock = &lock.replace("\"00\"", &format!("\"{}\"", "0".repeat(64)));
    let at = f.write("mine/world.lock", lock);
    let mut s = open().unwrap();
    let made = &s.compiled().records[&ModernDat::Portal];
    let laid = &made[&0x05FF_0001].bytes;
    assert!(laid.ends_with(&0x06FF_0001_u32.to_le_bytes()), "{laid:?}");
    assert!(!made.contains_key(&0x06FF_0001), "it is in the files below");
    raise(&mut s);
    s.save().unwrap();
    assert_eq!(&text(&at), lock);
}
