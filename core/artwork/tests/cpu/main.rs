//! Behaviour: none (tooling: the records a world's updates bring of their own)
//! Packs held in memory over a month's files made up by the test: which months have a record, what
//! stands in place of what, the ids new ones get and keep, and what is refused.

mod borrowed;
mod dyes;
mod land;
mod worn;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use dereth_artwork::borrow::nowhere;
use dereth_artwork::make::Made;
use dereth_artwork::own::{number, Own, PackFiles, UpdateAt, WorldLock};
use dereth_artwork::symbol::Kind;
use dereth_assets::{Decode, Palette, PaletteSet};
use dereth_pack::error::Error;
use dereth_primitives::{DataId, EraId};

const GRAY: DataId = DataId(0x0400_0001);
const RED: DataId = DataId(0x0400_0002);
const GRAYS: DataId = DataId(0x0F00_0001);

/// The month's files: two palettes, and a set of both.
fn below(id: DataId) -> Option<(Vec<u8>, u16)> {
    let palette = |color| Palette {
        id,
        colors_argb: vec![color; 256],
    };
    let bytes = match id {
        GRAY => palette(0xFF80_8080).encode(),
        RED => palette(0xFFC0_2020).encode(),
        GRAYS => {
            let palette_ids = vec![GRAY, RED];
            PaletteSet { id, palette_ids }.encode()
        }
        _ => return None,
    };
    Some((bytes, 1))
}

/// A square picture of one color.
fn picture(side: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, side, side);
    e.set_color(png::ColorType::Rgb);
    let mut w = e.write_header().unwrap();
    w.write_image_data(&rgb.repeat((side * side) as usize))
        .unwrap();
    w.finish().unwrap();
    out
}

/// A scene of one triangle whose corners are in a file beside it.
fn scene(uri: &str) -> String {
    format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],
        "nodes":[{{"name":"post","mesh":0}}],
        "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],
        "buffers":[{{"uri":"{uri}","byteLength":36}}],
        "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}}],
        "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3",
        "min":[0,0,0],"max":[1,1,0]}}]}}"#
    )
}

fn corners() -> Vec<u8> {
    let all = [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    all.iter().flatten().flat_map(|v| v.to_le_bytes()).collect()
}

/// A pack that is nowhere on the disk, with the rows `rows` and the files `art`.
fn pack(rows: &str, art: &[(&str, Vec<u8>)]) -> PackFiles {
    let rows = ("records/looks.toml", rows.as_bytes().to_vec());
    let files = art.iter().cloned().chain([rows]);
    let files = files.map(|(name, bytes)| (name.to_owned(), Arc::from(bytes)));
    PackFiles::new(Path::new("looks"), files.collect::<BTreeMap<_, _>>())
}

/// A world of the updates `june` and `july`, with nothing of its own yet.
fn world() -> Own {
    let updates = ["june", "july"].map(|id| UpdateAt { id, packs: &[] });
    Own::read(updates, Path::new("nowhere/world.lock")).unwrap()
}

fn numbered(mut own: Own) -> Own {
    own.number("july", EraId::Infiltration, &below, &nowhere)
        .unwrap();
    own
}

fn made(own: &Own, update: &str) -> Result<BTreeMap<u32, Made>, Error> {
    let all = own.make(update, EraId::Infiltration, &below, &nowhere)?;
    Ok(all.into_iter().map(|m| (m.id.raw(), m)).collect())
}

fn read<T: Decode>(m: &Made) -> T {
    T::decode_payload_for(EraId::Infiltration, m.id, &m.bytes).unwrap()
}

fn why(e: impl std::fmt::Display) -> String {
    e.to_string()
}

const AZURE: &str = "[[palette]]\nname = \"azure\"\nlike = 0x04000001\ntint = 0x3060C0\n";

#[test]
fn a_record_is_in_the_month_of_its_update_and_in_every_later_one() {
    let mut own = world();
    own.put("july", "looks", pack(AZURE, &[])).unwrap();
    let own = numbered(own);
    assert!(own.is_empty("june") && !own.is_empty("july"));
    assert!(made(&own, "june").unwrap().is_empty());
    assert_eq!(made(&own, "july").unwrap().len(), 1);

    let mut own = world();
    own.put("june", "looks", pack(AZURE, &[])).unwrap();
    let own = numbered(own);
    assert_eq!(made(&own, "june").unwrap(), made(&own, "july").unwrap());
}

#[test]
fn a_later_update_s_record_stands_in_place_of_an_earlier_one_s() {
    let change = |tint: &str| format!("[[palette]]\nreplace = 0x04000001\ntint = {tint}\n");
    let mut own = world();
    own.put("june", "looks", pack(&change("0xFF0000"), &[]))
        .unwrap();
    own.put("july", "looks", pack(&change("0x0000FF"), &[]))
        .unwrap();
    let color = |update: &str| {
        let all = made(&own, update).unwrap();
        let palette = read::<Palette>(&all[&GRAY.raw()]);
        palette.colors_argb[0]
    };
    let (june, july) = (color("june"), color("july"));
    assert!((june >> 16) & 0xFF > june & 0xFF, "{june:08X} is red");
    assert!((july >> 16) & 0xFF < july & 0xFF, "{july:08X} is blue");
}

#[test]
fn two_packs_of_one_update_that_make_the_same_record_are_refused() {
    let change = "[[palette]]\nreplace = 0x04000001\ntint = 0xFF0000\n";
    let mut own = world();
    own.put("june", "one", pack(change, &[])).unwrap();
    own.put("june", "two", pack(change, &[])).unwrap();
    let why = why(made(&own, "june").unwrap_err());
    assert!(why.contains("0x04000001 is made at"), "{why}");
}

#[test]
fn a_new_record_without_an_id_is_refused_by_its_name_and_place() {
    let mut own = world();
    own.put("june", "looks", pack(AZURE, &[])).unwrap();
    let why = why(made(&own, "june").unwrap_err());
    let said = why.contains("looks:azure has no id in world.lock") && why.contains("looks.toml");
    assert!(said, "{why}");
}

#[test]
fn a_row_that_names_a_record_the_month_lacks_is_refused_with_its_id() {
    for row in [
        "[[palette]]\nname = \"a\"\nlike = 0x04000812\n",
        "[[palette]]\nreplace = 0x04000812\ntint = 0xFF0000\n",
        "[[palette-set]]\nname = \"a\"\npalettes = [0x04000812]\n",
        "[[surface]]\nname = \"a\"\ntype = 2\ntexture = 0x05000812\n",
    ] {
        let mut own = world();
        own.put("june", "looks", pack(row, &[])).unwrap();
        let why = why(own
            .number("june", EraId::Infiltration, &below, &nowhere)
            .unwrap_err());
        assert!(why.contains("000812 is not in"), "{row}{why}");
        assert!(why.contains("looks.toml"), "{why}");
    }
}

#[test]
fn a_pack_put_in_place_of_a_saved_one_takes_out_what_it_lacks() {
    let set = "[[palette-set]]\nname = \"azure\"\npalettes = [\"azure\"]\n";
    let mut own = world();
    own.put("june", "looks", pack(&format!("{AZURE}{set}"), &[]))
        .unwrap();
    let mut own = numbered(own);
    assert_eq!(made(&own, "june").unwrap().len(), 2);
    let lock = own.lock.clone();

    own.put("june", "looks", pack(AZURE, &[])).unwrap();
    assert_eq!(made(&own, "june").unwrap().len(), 1);
    assert_eq!(own.lock, lock, "the one taken out keeps its number");

    own.put("june", "looks", pack(set, &[])).unwrap();
    let why = why(made(&own, "june").unwrap_err());
    assert!(why.contains("looks:azure"), "{why}");

    own.put("june", "looks", pack("", &[])).unwrap();
    assert!(own.is_empty("june"));
}

#[test]
fn a_set_in_another_color_makes_its_palettes_each_with_an_id() {
    let rows = "[[palette-set]]\nname = \"shades\"\nlike = 0x0F000001\ntint = 0x30C060\n";
    let mut own = world();
    own.put("june", "looks", pack(rows, &[])).unwrap();
    assert!(own.needs_files("june"));
    let own = numbered(own);
    let all = made(&own, "june").unwrap();
    assert_eq!(all.len(), 3);
    let set = own.lock.get(Kind::PaletteSet, "looks:shades").unwrap();
    let set = read::<PaletteSet>(&all[&set]);
    assert_eq!(set.palette_ids.len(), 2);
    for id in set.palette_ids {
        assert!(all.contains_key(&id.raw()), "{:#010X} is made", id.raw());
    }
}

#[test]
fn a_palette_like_one_of_the_same_update_is_made_after_it() {
    let mut own = world();
    own.put("june", "looks", pack(AZURE, &[])).unwrap();
    let mut own = numbered(own);
    let azure = own.lock.get(Kind::Palette, "looks:azure").unwrap();
    // The one like it is written first.
    let rows = format!("[[palette]]\nname = \"dark\"\nlike = {azure:#010X}\nbrightness = 0.5\n");
    own.put("june", "looks", pack(&(rows + AZURE), &[]))
        .unwrap();
    let own = numbered(own);
    let all = made(&own, "june").unwrap();
    let color = |id: u32| read::<Palette>(&all[&id]).colors_argb[0] & 0xFF;
    let dark = own.lock.get(Kind::Palette, "looks:dark").unwrap();
    assert!(color(dark) < color(azure));
}

#[test]
fn a_model_and_its_pictures_are_made_from_bytes_that_are_in_no_folder() {
    let rows = "[[model]]\nname = \"post\"\nfile = \"art/post.gltf\"\n\
                [[render-surface]]\nname = \"skin\"\npicture = \"art/skin.png\"\n";
    let art = [
        ("art/post.gltf", scene("post.bin").into_bytes()),
        ("art/post.bin", corners()),
        ("art/skin.png", picture(8, [200, 30, 30])),
    ];
    let mut own = world();
    own.put("june", "looks", pack(rows, &art)).unwrap();
    let own = numbered(own);
    let all = made(&own, "june").unwrap();
    for (kind, sym, id) in Kind::ALL
        .into_iter()
        .flat_map(|k| own.lock.of(k).map(move |(sym, id)| (k, sym, id)))
    {
        let (first, last) = kind.own_span().unwrap();
        assert!((first..=last).contains(&id), "{kind} {sym} {id:#010X}");
        assert!(all.contains_key(&id), "{kind} {sym} is made");
    }
    assert!(own.lock.get(Kind::Setup, "looks:post").is_some());
}

#[test]
fn a_file_outside_the_pack_is_not_read() {
    let mut own = world();
    let rows = "[[model]]\nname = \"post\"\nfile = \"art/post.gltf\"\n";
    let art = [("art/post.gltf", scene("../../post.bin").into_bytes())];
    let why = why(own.put("june", "looks", pack(rows, &art)).unwrap_err());
    assert!(why.contains("outside the pack"), "{why}");
}

#[test]
fn ids_given_before_the_band_began_higher_are_kept() {
    let mut lock = WorldLock::default();
    lock.insert(Kind::Surface, "looks:a", 0x0800_194E);
    lock.insert(Kind::Degrade, "looks:post.detail", 0x1100_10C0);
    let text = lock.render();
    let mut lock = WorldLock::parse(Path::new("world.lock"), &text).unwrap();
    number(
        &mut lock,
        [(Kind::Surface, "looks:a"), (Kind::Surface, "looks:b")],
    )
    .unwrap();
    assert_eq!(lock.get(Kind::Surface, "looks:a"), Some(0x0800_194E));
    assert_eq!(lock.get(Kind::Surface, "looks:b"), Some(0x0800_22D3));
    assert_eq!(
        lock.get(Kind::Degrade, "looks:post.detail"),
        Some(0x1100_10C0)
    );
}

#[test]
fn the_digest_follows_rows_pictures_and_ids() {
    let rows = "[[render-surface]]\nname = \"skin\"\npicture = \"art/skin.png\"\n";
    let with = |rgb| {
        let mut own = world();
        let art = [("art/skin.png", picture(8, rgb))];
        own.put("june", "looks", pack(rows, &art)).unwrap();
        numbered(own)
    };
    let red = with([200, 0, 0]);
    assert_eq!(world().digest("june"), None);
    assert_eq!(red.digest("june"), with([200, 0, 0]).digest("june"));
    assert_ne!(red.digest("june"), with([0, 0, 200]).digest("june"));
    let mut other = red.clone();
    other
        .lock
        .insert(Kind::RenderSurface, "looks:more", 0x0600_7FF0);
    assert_ne!(red.digest("june"), other.digest("june"));
}

#[test]
fn a_title_changes_no_record() {
    let made_of = |rows: &str| {
        let mut own = world();
        own.put("june", "looks", pack(rows, &[])).unwrap();
        made(&numbered(own), "june").unwrap()
    };
    let titled = AZURE.replace("name =", "title = \"Sea Blue\"\nname =");
    assert_eq!(made_of(&titled), made_of(AZURE));
}

#[test]
fn a_row_nothing_can_be_made_of_leaves_the_others_and_is_said_once() {
    let rows = format!(
        "{AZURE}\
         [[render-surface]]\nname = \"skin\"\npicture = \"art/none.png\"\n\
         [[surface-texture]]\nname = \"skin\"\nlevels = [\"skin\"]\n\
         [[surface]]\nname = \"skin\"\ntype = 2\ntexture = \"skin\"\n\
         [[palette]]\nname = \"lost\"\nlike = 0x04000812\n"
    );
    let mut own = world();
    own.put("june", "looks", pack(&rows, &[])).unwrap();
    own.number_plain().unwrap();
    let (all, wrong, _) = own.what_makes("july", EraId::Infiltration, &below, &nowhere);
    let azure = own.lock.get(Kind::Palette, "looks:azure").unwrap();
    assert_eq!(all.iter().map(|m| m.id.raw()).collect::<Vec<_>>(), [azure]);
    let mut said: Vec<String> = wrong.iter().map(why).collect();
    said.sort();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said.iter().any(|w| w.contains("none.png")), "{said:?}");
    assert!(said.iter().any(|w| w.contains("0x04000812")), "{said:?}");
}

#[test]
fn a_file_that_does_not_read_leaves_the_pack_s_other_files() {
    let files = [
        ("records/azure.toml", AZURE),
        (
            "records/bad.toml",
            "[[palette]]\nname = \"bad\"\ncolour = 1\n",
        ),
    ];
    let files = files.map(|(name, text)| (name.to_owned(), Arc::from(text.as_bytes())));
    let files = PackFiles::new(Path::new("looks"), files.into_iter().collect());
    let mut own = world();
    assert!(own.put("june", "looks", files.clone()).is_err());
    assert!(own.is_empty("june"), "nothing is changed when it fails");
    let wrong = own.put_what_reads("june", "looks", files);
    assert_eq!(wrong.len(), 1);
    assert!(why(&wrong[0]).contains("bad.toml"));
    assert!(!own.is_empty("june"));
}

#[test]
fn files_put_over_a_pack_leave_the_rest_of_it() {
    let rows = |name: &str| format!("[[model]]\nname = \"{name}\"\nfile = \"art/post.gltf\"\n");
    let art = [
        ("art/post.gltf", scene("post.bin").into_bytes()),
        ("art/post.bin", corners()),
    ];
    let mut own = world();
    own.put("june", "looks", pack(&rows("post"), &art)).unwrap();
    // It is made of a file that the pack has.
    let more = BTreeMap::from([(
        "records/more.toml".into(),
        Arc::from(rows("gate").as_bytes()),
    )]);
    let wrong = own.put_over("june", ("looks", Path::new("nowhere")), more.clone());
    assert!(wrong.is_empty(), "{wrong:?}");
    let names = format!("{:?}", own.records().collect::<Vec<_>>());
    assert!(names.contains("post") && names.contains("gate"), "{names}");
    // A pack there isn't has only them, and here what they name isn't there.
    let wrong = own.put_over("june", ("others", Path::new("nowhere")), more);
    assert_eq!(wrong.len(), 1, "{wrong:?}");
}

#[test]
fn a_scene_that_changed_is_read_again_with_the_rows_as_they_were() {
    let rows = "[[model]]\nname = \"post\"\nfile = \"art/post.gltf\"\n";
    let with = |tall: f32| {
        let mut bin = corners();
        bin[28..32].copy_from_slice(&tall.to_le_bytes());
        let art = [
            ("art/post.gltf", scene("post.bin").into_bytes()),
            ("art/post.bin", bin),
        ];
        pack(rows, &art)
    };
    let mut own = world();
    own.put("june", "looks", with(1.0)).unwrap();
    let mut own = numbered(own);
    let short = made(&own, "june").unwrap();
    own.put("june", "looks", with(1.0)).unwrap();
    assert_eq!(made(&own, "june").unwrap(), short);
    own.put("june", "looks", with(0.5)).unwrap();
    assert_ne!(made(&own, "june").unwrap(), short);
}

/// A file of a few bytes that says it is a picture of any size is refused by what it says, before
/// there is room made for it.
#[test]
fn a_picture_that_says_it_is_huge_is_refused_by_its_size() {
    let mut huge = Vec::new();
    let mut e = png::Encoder::new(&mut huge, 100_000, 100_000);
    e.set_color(png::ColorType::Rgba);
    let mut w = e.write_header().unwrap();
    w.write_chunk(png::chunk::IDAT, &[]).unwrap();
    drop(w);
    let rows = "[[render-surface]]\nname = \"skin\"\npicture = \"art/skin.png\"\n";
    let mut own = world();
    own.put("june", "looks", pack(rows, &[("art/skin.png", huge)]))
        .unwrap();
    own.number_plain().unwrap();
    let said = why(made(&own, "june").unwrap_err());
    assert!(said.contains("100000 x 100000"), "{said}");
}

/// A link in a pack's folder may lead back to it, or to what isn't the pack's.
#[cfg(unix)]
#[test]
fn links_in_a_pack_are_not_followed() {
    let dir = std::env::temp_dir().join(format!("dereth-artwork-links-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for folder in ["pack/records", "pack/art"] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
    }
    std::fs::write(dir.join("pack/records/looks.toml"), AZURE).unwrap();
    std::fs::write(dir.join("pack/art/skin.png"), picture(8, [1; 3])).unwrap();
    std::fs::write(dir.join("mine.png"), "mine").unwrap();
    std::os::unix::fs::symlink(dir.join("mine.png"), dir.join("pack/art/mine.png")).unwrap();
    std::os::unix::fs::symlink(dir.join("pack/art"), dir.join("pack/art/again")).unwrap();
    let read = PackFiles::read(&dir.join("pack"));
    std::fs::remove_dir_all(&dir).unwrap();
    let all = [
        ("records/looks.toml", AZURE.as_bytes().to_vec()),
        ("art/skin.png", picture(8, [1; 3])),
    ];
    let all = all.map(|(name, bytes)| (name.to_owned(), Arc::from(bytes)));
    let only = PackFiles::new(&dir.join("pack"), all.into_iter().collect());
    assert_eq!(read.unwrap(), only);
}
