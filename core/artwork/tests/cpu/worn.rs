//! Models made for a body.

use dereth_artwork::model_import::{node_model, nodes};
use dereth_assets::{ClothingTable, GfxObj, Setup};
use dereth_primitives::frame::{localtoglobal, V3 as _};
use dereth_primitives::Vec3;

use super::*;

pub const BODY: DataId = DataId(0x0200_0009);
/// Where the body rests its two parts, as a scene has it: Y up.
const RESTS: [(&str, &str); 2] = [
    ("[0,1,0]", "[0,0,0,1]"),
    ("[0.3,1.25,-0.1]", "[-0.5,0.5,0.5,0.5]"),
];

/// A scene of the triangle of [`corners`] in each of these nodes: name, translation and rotation.
fn nodes_at(all: &[(&str, &str, &str)]) -> String {
    let node = |(name, way, turn): &(&str, &str, &str)| {
        format!(r#"{{"name":"{name}","mesh":0,"translation":{way},"rotation":{turn}}}"#)
    };
    let list: Vec<String> = all.iter().map(node).collect();
    let numbers: Vec<String> = (0..all.len()).map(|n| n.to_string()).collect();
    let one = r#""nodes":[{"name":"post","mesh":0}]"#;
    let scene = scene("post.bin").replace(one, &format!(r#""nodes":[{}]"#, list.join(",")));
    scene.replace(
        r#""scenes":[{"nodes":[0]}]"#,
        &format!(r#""scenes":[{{"nodes":[{}]}}]"#, numbers.join(",")),
    )
}

fn model(rows: &str, all: &[(&str, &str, &str)]) -> PackFiles {
    let row = "[[model]]\nname = \"suit\"\nfile = \"art/suit.gltf\"\ncollision = \"none\"\n";
    let art = [
        ("art/suit.gltf", nodes_at(all).into_bytes()),
        ("art/post.bin", corners()),
    ];
    pack(&format!("{row}{rows}"), &art)
}

/// All that `files` makes over the month's files and the body, with its lock.
fn made_of(files: PackFiles, body: &[u8]) -> Result<(BTreeMap<u32, Made>, WorldLock), Error> {
    let below = |id: DataId| {
        (id == BODY)
            .then(|| (body.to_vec(), 1))
            .or_else(|| below(id))
    };
    let mut own = world();
    own.put("june", "looks", files)?;
    own.number("june", EraId::Infiltration, &below, &nowhere)?;
    let all = own.make("june", EraId::Infiltration, &below, &nowhere)?;
    let all = all.into_iter().map(|m| (m.id.raw(), m)).collect();
    Ok((all, own.lock.clone()))
}

/// A body: the setup of a model whose nodes stand where the body rests its parts.
pub fn body() -> Vec<u8> {
    let [a, b] = RESTS;
    let files = model("", &[("part_00", a.0, a.1), ("part_01", b.0, b.1)]);
    let (all, lock) = made_of(files, &[]).unwrap();
    let setup = &all[&lock.get(Kind::Setup, "looks:suit").unwrap()];
    let mut setup: Setup = read(setup);
    setup.id = BODY;
    setup.encode_for(EraId::Infiltration).unwrap()
}

fn mesh((all, lock): &(BTreeMap<u32, Made>, WorldLock), sym: &str) -> GfxObj {
    let id = lock
        .get(Kind::GfxObj, sym)
        .unwrap_or_else(|| panic!("no {sym}"));
    read(&all[&id])
}

fn near(a: Vec3, b: Vec3) -> bool {
    let d = a.sub(b);
    d.dot(d).sqrt() < 1e-5
}

const FOR_BODY: &str = "body = 0x02000009\n";

#[test]
fn a_mesh_modeled_upright_lies_in_the_space_of_the_part_it_is_for() {
    let body = body();
    let upright = ("part_01", "[0.3,1.25,-0.1]", "[0,0,0,1]");
    let out = made_of(model(FOR_BODY, &[upright]), &body).unwrap();
    let mesh = mesh(&out, "looks:suit-part-01-lod-0");
    let rest = read::<Setup>(&made_body(&body)).placement_frames[&0].frames[1];
    for (v, c) in mesh.vertex_array.vertices.iter().zip([
        [0.0f32, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
    ]) {
        // Where the scene had it, Z up.
        let there = Vec3::new(c[0] + 0.3, -(c[2] - 0.1), c[1] + 1.25);
        let put = localtoglobal(&rest, v.position);
        assert!(near(put, there), "{put:?} {there:?}");
    }
    // By itself the model stands as the body does.
    let setup = &out.0[&out.1.get(Kind::Setup, "looks:suit").unwrap()];
    assert_eq!(read::<Setup>(setup).placement_frames[&0].frames, [rest]);
}

fn made_body(bytes: &[u8]) -> Made {
    Made {
        id: BODY,
        bytes: bytes.to_vec(),
        version: 1,
        clothing: false,
    }
}

#[test]
fn a_model_is_made_for_another_one_of_the_same_or_an_earlier_row() {
    let body = body();
    let node = ("part_00", "[0.3,1.25,-0.1]", "[0,0,0,1]");
    // `post` stands for part 1 of the body, as its own part 0, and `cover` is for that.
    let rows = "body = \"post\"\n\
                [[model]]\nname = \"post\"\nfile = \"art/suit.gltf\"\n\
                body = 0x02000009\nparts = { part_00 = 1 }\n";
    let (made, lock) = made_of(model(rows, &[node]), &body).unwrap();
    let setup = |name: &str| {
        let id = lock.get(Kind::Setup, name).unwrap();
        read::<Setup>(&made[&id]).placement_frames[&0]
            .frames
            .clone()
    };
    let rest = read::<Setup>(&made_body(&body)).placement_frames[&0].frames[1];
    assert_eq!(setup("looks:suit"), [rest]);
    assert_eq!(setup("looks:post"), [rest]);
    let corners = |name: &str| {
        let id = lock.get(Kind::GfxObj, name).unwrap();
        read::<GfxObj>(&made[&id]).vertex_array.vertices
    };
    assert_eq!(
        corners("looks:suit-part-00-lod-0"),
        corners("looks:post-part-00-lod-0")
    );
    for (rows, why) in [
        ("body = \"suit\"\n", "looks:suit is made for itself"),
        ("body = \"other\"\n", "no pack defines"),
    ] {
        let said = made_of(model(rows, &[node]), &body).unwrap_err();
        assert!(said.to_string().contains(why), "{said}");
    }
}

#[test]
fn a_node_that_stands_where_the_body_rests_the_part_keeps_its_mesh_as_it_is() {
    let body = body();
    // In numbers that were rounded.
    let node = ("part_01", "[0.3001,1.25,-0.1]", "[-0.5001,0.5,0.4999,0.5]");
    let plain = made_of(model("", &[node]), &body).unwrap();
    let plain = mesh(&plain, "looks:suit-part-0-lod-0");
    let worn = made_of(model(FOR_BODY, &[node]), &body).unwrap();
    let worn = mesh(&worn, "looks:suit-part-01-lod-0");
    assert_eq!(plain.vertex_array, worn.vertex_array);
    assert_eq!(plain.drawing_bsp, worn.drawing_bsp);
}

#[test]
fn a_clothing_part_names_a_model_s_node_and_it_stays_that_one_when_others_come() {
    let body = body();
    let put = "[[clothing]]\nname = \"suit\"\n[[clothing.body]]\nsetup = 0x02000009\n\
               parts = [{ part = 1, model = \"suit\", node = \"part_01\" }]\n";
    let rows = format!("{FOR_BODY}{put}");
    let at = |n| (n, "[0,0,0]", "[0,0,0,1]");
    for all in [vec![at("part_01")], vec![at("part_00"), at("part_01")]] {
        let (made, lock) = made_of(model(&rows, &all), &body).unwrap();
        let table = &made[&lock.get(Kind::Clothing, "looks:suit").unwrap()];
        let table: ClothingTable = read(table);
        let effect = &table.clothing_bases.values().next().unwrap()[0];
        let sym = node_model("looks:suit", "part_01").unwrap();
        assert_eq!(effect.part_num, 1);
        assert_eq!(Some(effect.object_id.raw()), lock.get(Kind::GfxObj, &sym));
    }
}

#[test]
fn a_body_that_a_month_does_not_have_yet_is_passed_over_and_one_without_any_is_refused() {
    let body = body();
    let node = ("part_01", "[0,0,0]", "[0,0,0,1]");
    let put = |bodies: &[&str]| {
        let mut rows = format!("{FOR_BODY}[[clothing]]\nname = \"suit\"\n");
        for b in bodies {
            rows += &format!(
                "[[clothing.body]]\nsetup = {b}\n\
                 parts = [{{ part = 1, model = \"suit\", node = \"part_01\" }}]\n"
            );
        }
        made_of(model(&rows, &[node]), &body)
    };
    let (made, lock) = put(&["0x02000777", "0x02000009"]).unwrap();
    let table = &made[&lock.get(Kind::Clothing, "looks:suit").unwrap()];
    let table: ClothingTable = read(table);
    let dressed: Vec<u32> = table.clothing_bases.keys().map(|b| b.raw()).collect();
    assert_eq!(dressed, [BODY.raw()]);
    let why = put(&["0x02000777", "0x02000778"]).unwrap_err().to_string();
    assert!(why.contains("0x02000777 is not in the files"), "{why}");
}

#[test]
fn a_node_of_another_name_is_for_the_part_the_row_lists() {
    let body = body();
    let node = ("Chest Plate", "[0,0,0]", "[0,0,0,1]");
    let why = made_of(model(FOR_BODY, &[node]), &body).unwrap_err();
    assert!(why.to_string().contains("\"Chest Plate\""), "{why}");
    let rows = format!("{FOR_BODY}parts = {{ \"Chest Plate\" = 1 }}\n");
    let out = made_of(model(&rows, &[node]), &body).unwrap();
    mesh(&out, "looks:suit-chest-plate-lod-0");
}

#[test]
fn the_node_on_the_ground_is_no_part_of_the_model_and_stays_as_it_is_written() {
    let body = body();
    let worn = ("part_01", "[0.3,1.25,-0.1]", "[0,0,0,1]");
    let lies = ("lies", "[0,0,0]", "[0,0,0,1]");
    let put = "[[clothing]]\nname = \"suit\"\n[[clothing.body]]\nsetup = 0x02000009\n\
               parts = [{ part = 0, model = \"suit\", node = \"lies\" }]\n";
    let rows = format!("{FOR_BODY}ground = \"lies\"\n{put}");
    let out = made_of(model(&rows, &[lies, worn]), &body).unwrap();
    let corners = mesh(&out, "looks:suit-lies-lod-0").vertex_array.vertices;
    let wrote = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    for (v, [x, y, z]) in corners.iter().zip(wrote) {
        assert!(near(v.position, Vec3::new(x, y, z)), "{:?}", v.position);
    }
    let (made, lock) = &out;
    let table: ClothingTable = read(&made[&lock.get(Kind::Clothing, "looks:suit").unwrap()]);
    let puts = &table.clothing_bases.values().next().unwrap()[0];
    let its = lock.get(Kind::GfxObj, "looks:suit-lies-lod-0");
    assert_eq!(Some(puts.object_id.raw()), its);
    // By itself it is as it is without.
    let setup = |out: &(BTreeMap<u32, Made>, WorldLock)| {
        let id = out.1.get(Kind::Setup, "looks:suit").unwrap();
        let s: Setup = read(&out.0[&id]);
        (s.parts.len(), s.placement_frames, s.sorting_sphere)
    };
    let alone = made_of(model(FOR_BODY, &[worn]), &body).unwrap();
    assert_eq!(setup(&out), setup(&alone));
}

#[test]
fn what_a_body_can_not_wear_is_refused_with_the_reason() {
    let body = body();
    let at = |n| (n, "[0,0,0]", "[0,0,0,1]");
    let said = |rows: &str, all: &[(&str, &str, &str)]| {
        made_of(model(rows, all), &body).unwrap_err().to_string()
    };
    for (rows, node, why) in [
        (FOR_BODY, "part_07", "has parts 0 to 1, and no part 7"),
        (
            "body = 0x02000777\n",
            "part_01",
            "0x02000777 is not in the files",
        ),
        ("body = 0x01000009\n", "part_01", "is not a setup"),
        ("parts = { part_01 = 1 }\n", "part_01", "give it with body"),
        (
            "body = 0x02000009\nparts = { cape = 1 }\n",
            "part_01",
            "no mesh node \"cape\"",
        ),
        (
            "body = 0x02000009\nground = \"cape\"\n",
            "part_01",
            "no mesh node \"cape\"",
        ),
        (
            "body = 0x02000009\nground = \"part_01\"\n",
            "part_01",
            "no mesh that is worn",
        ),
        (
            "body = 0x02000009\nground = \"part_01\"\nparts = { part_01 = 1 }\n",
            "part_01",
            "it is for no part",
        ),
        ("ground = \"part_01\"\n", "part_01", "give it with body"),
    ] {
        let said = said(rows, &[at(node)]);
        assert!(said.contains(why), "{said}");
    }
    let rows = format!("{FOR_BODY}parts = {{ cape = 1, Cape = 1 }}\n");
    let said = said(&rows, &[at("cape"), at("Cape")]);
    assert!(said.contains("would both be cape"), "{said}");
}

#[test]
fn the_nodes_of_a_model_are_told_without_their_lower_details_and_collisions() {
    let at = |n| (n, "[0,0,0]", "[0,0,0,1]");
    let files = model("", &["b", "a", "a_lod1", "a_collision"].map(at));
    let names = nodes(&files, Path::new("looks"), Path::new("looks/art/suit.gltf"));
    assert_eq!(names.unwrap(), ["a", "b"]);
}
