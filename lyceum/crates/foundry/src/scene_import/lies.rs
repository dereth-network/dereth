//! How a piece of armor or clothing lies on the ground: another mesh in its file, of all of it, made
//! of what is worn. A dropped item is put down by the frame its own setup rests its part in, which
//! fits the mesh the game has there and no other, so this one is turned back by it.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use dereth_gltf::{vector, Part, Scene};
use dereth_primitives::frame::{globaltolocal, globaltolocalvec, l2g, localtoglobalvec, V3 as _};
use dereth_primitives::{Frame, Quat, Vec3};
use serde_json::{json, Value};

use super::{faces, file_of, is_drawn, list, long, opened, Mesh, Model, Only, Packed, FLAT, ONLY};

/// What its node is called.
const NODE: &str = "ground";
/// How far its lowest point is above the ground, and the two of a pair from each other, in meters.
const ABOVE: f32 = 0.005;
const APART: f32 = 0.03;
/// So many corners and triangles a mesh can have.
const MOST: usize = i16::MAX as usize;

/// How the setup of an item puts down its only part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rests {
    pub frame: Frame,
    /// How it turns the part where the item is only shown, as in a list: there it stands.
    pub shown: Quat,
    /// How large it is drawn: what the setup says of the part, times what the item says.
    pub scale: f32,
}

/// How a piece lies there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// As it is worn by who stands.
    Upright,
    /// Its front up.
    Back,
    /// Its outer side up.
    Side,
}

/// Which side of a person the part `part` of its body is on: left, right, or neither.
fn side(part: u32) -> Option<usize> {
    match part {
        1..=4 | 10..=12 => Some(0),
        5..=8 | 13..=15 => Some(1),
        _ => None,
    }
}

/// How what is worn on `parts` of a person's body lies.
fn way(parts: &[u32]) -> Way {
    let any = |of: &[u32]| parts.iter().any(|p| of.contains(p));
    let arms = |p: &u32| (10..=15).contains(p);
    match parts {
        // The hips and the chest.
        _ if any(&[0, 9]) => Way::Back,
        // The head, the feet and the toes; and what no person has.
        _ if any(&[3, 4, 7, 8, 16]) || parts.iter().any(|p| *p > 16) => Way::Upright,
        _ if parts.iter().all(arms) => Way::Side,
        _ => Way::Back,
    }
}

/// `v`, of what stands and looks along y, as it is when that lies `way`; of something on a side of
/// the body, which one.
fn laid(v: Vec3, way: Way, side: Option<usize>) -> Vec3 {
    let back = |v: Vec3| Vec3::new(v.x, -v.z, v.y);
    match (way, side) {
        (Way::Upright, _) => v,
        (Way::Side, Some(0)) => back(Vec3::new(v.y, -v.x, v.z)),
        (Way::Side, Some(_)) => back(Vec3::new(-v.y, v.x, v.z)),
        (Way::Back, _) | (Way::Side, None) => back(v),
    }
}

/// `v` turned `n` quarters about the upright.
fn quarters(v: Vec3, n: usize) -> Vec3 {
    (0..n).fold(v, |v, _| Vec3::new(-v.y, v.x, v.z))
}

/// How many quarters what lies `way` is turned on the ground. It lies there as well in any of them,
/// but where the item is shown it is to stand with its upper end up, and what is seen of it on the
/// ground to who looks at it.
fn turns(way: Way, of: Option<usize>, rests: &Rests) -> usize {
    let (rest, shown) = (l2g(rests.frame.rotation), l2g(rests.shown));
    let stands = |v: Vec3, n: usize| {
        let lies = quarters(laid(v, way, of), n);
        localtoglobalvec(shown, globaltolocalvec(rest, lies))
    };
    let face = match (way, of) {
        (Way::Side, Some(0)) => Vec3::new(-1.0, 0.0, 0.0),
        (Way::Side, Some(_)) => Vec3::new(1.0, 0.0, 0.0),
        _ => Vec3::new(0.0, 1.0, 0.0),
    };
    let score = |n: usize| {
        let up = stands(Vec3::new(0.0, 0.0, 1.0), n).z;
        // One looks along y at it.
        2.0 * up - stands(face, n).y
    };
    (1..4).fold(0, |best, n| match score(n) > score(best) + 0.01 {
        true => n,
        false => best,
    })
}

/// The meshes of `parts` as they stand, one for each material.
fn standing(parts: &[&Part]) -> BTreeMap<usize, Mesh> {
    let mut out: BTreeMap<usize, Mesh> = BTreeMap::new();
    for part in parts {
        let (at, mirrored) = (part.transform, part.transform.determinant() < 0.0);
        let turned = at.inverse().transpose();
        for p in &part.primitives {
            let mesh = out.entry(p.material).or_default();
            let first = u32::try_from(mesh.places.len()).unwrap_or(0);
            let places = p.positions.iter().map(|v| vector(at.transform_point3(*v)));
            mesh.places.extend(places.map(|v| [v.x, v.y, v.z]));
            let normals = p.normals.iter();
            let normals = normals.map(|n| turned.transform_vector3(*n).normalize_or_zero());
            mesh.normals.extend(normals.map(|n| n.to_array()));
            mesh.uvs.get_or_insert_default().extend(&p.uvs);
            for t in p.indices.as_chunks::<3>().0 {
                let [a, b, c] = t.map(|c| c + first);
                mesh.corners
                    .extend(if mirrored { [a, c, b] } else { [a, b, c] });
            }
        }
    }
    out
}

/// The least and the most of `all` along each side.
fn around<'a>(all: impl Iterator<Item = &'a Mesh>) -> ([f32; 3], [f32; 3]) {
    let all = all.flat_map(|m| &m.places);
    all.fold(([f32::MAX; 3], [f32::MIN; 3]), |(a, b), v| {
        let of = |with: [f32; 3], than: fn(f32, f32) -> f32| [0, 1, 2].map(|i| than(with[i], v[i]));
        (of(a, f32::min), of(b, f32::max))
    })
}

fn moved(mesh: &mut Mesh, by: [f32; 3]) {
    for v in &mut mesh.places {
        *v = [0, 1, 2].map(|i| v[i] + by[i]);
    }
}

/// What `scene` has on `parts` of a body, each by its node, as it lies on the ground, its middle
/// where the item is that `rests` so.
fn lying(scene: &Scene, parts: &BTreeMap<String, u32>, rests: &Rests) -> Vec<(usize, Mesh)> {
    let drawn = || scene.parts.iter().filter(|p| is_drawn(&p.name));
    let worn = || drawn().filter_map(|p| Some((p, *parts.get(&p.name)?)));
    let numbers: Vec<u32> = worn().map(|w| w.1).collect();
    let way = way(&numbers);
    // With something between them the two sides are one piece.
    let paired = numbers.iter().all(|p| side(*p).is_some());
    let sides = match paired {
        true => vec![Some(0), Some(1)],
        false => vec![None],
    };
    let (mut out, mut next): (Vec<(usize, Mesh)>, f32) = (Vec::new(), 0.0);
    for of in sides {
        let own = worn().filter(|w| of.is_none() || side(w.1) == of);
        let own: Vec<&Part> = own.map(|w| w.0).collect();
        if own.is_empty() {
            continue;
        }
        let mut all = standing(&own);
        for mesh in all.values_mut() {
            for v in mesh.places.iter_mut().chain(&mut mesh.normals) {
                let to = laid(Vec3::new(v[0], v[1], v[2]), way, of);
                *v = [to.x, to.y, to.z];
            }
        }
        let (least, most) = around(all.values());
        let by = [
            next - least[0],
            -(least[1] + most[1]) / 2.0,
            ABOVE - least[2],
        ];
        next += most[0] - least[0] + APART;
        all.values_mut().for_each(|m| moved(m, by));
        out.extend(all);
    }
    let middle = (next - APART) / 2.0;
    out.iter_mut()
        .for_each(|m| moved(&mut m.1, [-middle, 0.0, 0.0]));
    let first = numbers.first().and_then(|p| side(*p)).filter(|_| paired);
    let n = turns(way, first, rests);
    for v in (out.iter_mut()).flat_map(|m| m.1.places.iter_mut().chain(&mut m.1.normals)) {
        let to = quarters(Vec3::new(v[0], v[1], v[2]), n);
        *v = [to.x, to.y, to.z];
    }
    out
}

impl Model {
    /// The same with one more mesh, of what is worn on `parts` of a person's body, each by its node,
    /// as it lies on the ground when the item's setup `rests` it there.
    ///
    /// # Errors
    /// More in it than one mesh can have, as a part of a sentence.
    pub fn on_ground(&self, parts: &BTreeMap<String, u32>, rests: Rests) -> Result<Self, String> {
        let torn = || "a part of it is missing".to_owned();
        let at = Path::new(ONLY);
        let scene = dereth_gltf::scene_in(&Only(&self.glb), at.parent().unwrap_or(at), at)?;
        let (mut json, bin) = opened(&self.glb)?;
        let of = |name: &str| list(&json, name).to_vec();
        let mut out = Packed {
            bytes: bin.ok_or_else(torn)?.to_vec(),
            views: of("bufferViews"),
            accessors: of("accessors"),
        };
        let turned = l2g(rests.frame.rotation);
        let (mut corners, mut triangles) = (0, 0);
        let mut all = Vec::new();
        for (material, mut mesh) in lying(&scene, parts, &rests) {
            for v in &mut mesh.places {
                let there = Vec3::new(v[0], v[1], v[2]).mul(1.0 / rests.scale);
                let own = globaltolocal(&rests.frame, there);
                *v = [own.x, own.y, own.z];
            }
            for v in &mut mesh.normals {
                let own = globaltolocalvec(turned, Vec3::new(v[0], v[1], v[2]));
                *v = [own.x, own.y, own.z];
            }
            // Turned and made smaller, a sliver may have no area left.
            let is = |t: &&[u32; 3]| {
                let places = t.map(|c| mesh.places[c as usize]);
                long(faces(places)) >= FLAT * 4.0
            };
            let kept = mesh.corners.as_chunks::<3>().0.iter().filter(is);
            mesh.corners = kept.flatten().copied().collect();
            if mesh.corners.is_empty() {
                continue;
            }
            corners += mesh.places.len();
            triangles += mesh.corners.len() / 3;
            // The last is that of what names none.
            let named = material + 1 < scene.materials.len();
            let material = named.then(|| Value::from(material));
            all.push(mesh.packed(&mut out, material.as_ref()));
        }
        if corners > MOST || triangles > MOST {
            return Err("the model has too many triangles (32,767 at most)".to_owned());
        }
        if all.is_empty() {
            return Err("nothing of it is worn".to_owned());
        }
        let names: Vec<&str> = scene.parts.iter().map(|p| p.name.as_str()).collect();
        let mut node = NODE.to_owned();
        let mut n = 2;
        while names.contains(&node.as_str()) {
            node = format!("{NODE}-{n}");
            n += 1;
        }
        out.bytes.resize(out.bytes.len().next_multiple_of(4), 0);
        let mut put = |name: &str, one: Value| {
            let mut all = list(&json, name).to_vec();
            all.push(one);
            let last = all.len() - 1;
            json[name] = all.into();
            last
        };
        let mesh = put("meshes", json!({ "primitives": all }));
        let new = put("nodes", json!({ "name": node, "mesh": mesh }));
        json["bufferViews"] = out.views.into();
        json["accessors"] = out.accessors.into();
        json["buffers"] = json!([{ "byteLength": out.bytes.len() }]);
        let seen = super::number(&json, "scene").unwrap_or(0);
        let nodes = json.pointer_mut(&format!("/scenes/{seen}/nodes"));
        let nodes = nodes.and_then(Value::as_array_mut).ok_or_else(torn)?;
        nodes.push(new.into());
        Ok(Self {
            glb: Arc::from(file_of(&json, &out.bytes)?),
            ground: Some(node),
            ..self.clone()
        })
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: a model of one's own is brought in)
    use dereth_primitives::frame::localtoglobal;
    use dereth_primitives::Quat;

    use super::*;

    /// A box of `size` with its middle at `at`, both as a body that looks along y stands, in a node
    /// for each of `all`.
    fn boxes(all: &[(&str, [f32; 3], [f32; 3])]) -> Model {
        let mut out = Packed::default();
        let mut meshes = Vec::new();
        let mut nodes = Vec::new();
        for (name, at, size) in all {
            let mut mesh = Mesh::default();
            for (i, way) in [
                (0, 1.0_f32),
                (0, -1.0),
                (1, 1.0),
                (1, -1.0),
                (2, 1.0),
                (2, -1.0),
            ] {
                let first = u32::try_from(mesh.places.len()).unwrap();
                for (a, b) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                    let mut v = [0.0; 3];
                    (v[i], v[(i + 1) % 3], v[(i + 2) % 3]) = (way / 2.0, a * way, b);
                    let v = [0, 1, 2].map(|i| at[i] + v[i] * size[i]);
                    let mut n = [0.0; 3];
                    n[i] = way;
                    // As a scene has it: y up, and the front along -z.
                    mesh.places.push([v[0], v[2], -v[1]]);
                    mesh.normals.push([n[0], n[2], -n[1]]);
                }
                let corners = [0, 1, 2, 0, 2, 3].map(|c| first + c);
                mesh.corners.extend(corners);
            }
            meshes.push(json!({ "primitives": [mesh.packed(&mut out, None)] }));
            nodes.push(json!({ "name": name, "mesh": meshes.len() - 1 }));
        }
        let json = json!({
            "asset": { "version": "2.0" },
            "scenes": [{ "nodes": (0..nodes.len()).collect::<Vec<_>>() }],
            "nodes": nodes, "meshes": meshes,
            "buffers": [{ "byteLength": out.bytes.len() }],
            "bufferViews": out.views, "accessors": out.accessors,
        });
        Model {
            glb: file_of(&json, &out.bytes).unwrap().into(),
            size: [0.0; 3],
            triangles: 0,
            pictures: (0, 0),
            nodes: Vec::new(),
            dyed: Err(""),
            ground: None,
        }
    }

    /// How a setup of the game's rests a part: turned a third of the way around, and moved.
    const RESTS: Rests = Rests {
        frame: Frame {
            origin: Vec3 {
                x: 0.1,
                y: -0.2,
                z: 0.3,
            },
            rotation: Quat {
                w: 0.5,
                x: 0.5,
                y: 0.5,
                z: 0.5,
            },
        },
        shown: Quat {
            w: 0.5,
            x: 0.5,
            y: 0.5,
            z: 0.5,
        },
        scale: 1.25,
    };

    /// Where the corners of the mesh on the ground are once it is put down, and which way each faces.
    fn put(model: &Model) -> Vec<(Vec3, Vec3)> {
        let at = Path::new(ONLY);
        let scene = dereth_gltf::scene_in(&Only(&model.glb), at.parent().unwrap(), at).unwrap();
        let name = model.ground.as_deref().unwrap();
        let part = scene.parts.iter().find(|p| p.name == name).unwrap();
        let turned = l2g(RESTS.frame.rotation);
        let all = part
            .primitives
            .iter()
            .flat_map(|p| p.positions.iter().zip(&p.normals));
        all.map(|(v, n)| {
            let at = vector(*v).mul(RESTS.scale);
            // What is drawn larger has its place as it is said, as the setup has no scale of its own.
            let origin = RESTS.frame.origin.mul(RESTS.scale);
            let frame = Frame {
                origin,
                ..RESTS.frame
            };
            let n = dereth_primitives::frame::localtoglobalvec(turned, vector(*n));
            (localtoglobal(&frame, at), n)
        })
        .collect()
    }

    fn size(all: &[(Vec3, Vec3)]) -> [(f32, f32); 3] {
        [|v: &Vec3| v.x, |v: &Vec3| v.y, |v: &Vec3| v.z].map(|of| {
            let all = all.iter().map(|v| of(&v.0));
            all.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)))
        })
    }

    fn near(a: [(f32, f32); 3], b: [(f32, f32); 3]) -> bool {
        let of = |v: [(f32, f32); 3]| v.into_iter().flat_map(|(a, b)| [a, b]);
        of(a).zip(of(b)).all(|(a, b)| (a - b).abs() < 1e-4)
    }

    fn parts(all: &[(&str, u32)]) -> BTreeMap<String, u32> {
        all.iter().map(|(n, p)| ((*n).to_owned(), *p)).collect()
    }

    #[test]
    fn a_breastplate_lies_on_its_back_just_above_the_ground() {
        let model = boxes(&[("plate", [0.0, 0.1, 1.3], [0.5, 0.2, 0.6])]);
        let model = model.on_ground(&parts(&[("plate", 9)]), RESTS).unwrap();
        let all = put(&model);
        let is = size(&all);
        assert!(
            near(is, [(-0.25, 0.25), (-0.3, 0.3), (0.005, 0.205)]),
            "{is:?}"
        );
        // Each side of the box still faces out.
        let middle = Vec3::new(0.0, 0.0, 0.105);
        assert!(all.iter().all(|(v, n)| v.sub(middle).dot(*n) > 0.0));
    }

    #[test]
    fn the_two_of_a_pair_lie_beside_each_other_and_arms_with_their_outer_side_up() {
        let arm = [0.1, 0.12, 0.7];
        let model = boxes(&[
            ("left", [-0.4, 0.0, 1.2], arm),
            ("right", [0.4, 0.0, 1.2], arm),
        ]);
        let model = model.on_ground(&parts(&[("left", 11), ("right", 14)]), RESTS);
        let is = size(&put(&model.unwrap()));
        // Side by side as wide as they are deep, 3 cm apart, and as high as an arm is wide.
        assert!(
            near(is, [(-0.135, 0.135), (-0.35, 0.35), (0.005, 0.105)]),
            "{is:?}"
        );
    }

    #[test]
    fn what_stands_by_itself_stands_and_what_joins_both_sides_is_one_piece() {
        for (all, lies) in [
            (&[4, 8][..], Way::Upright),
            (&[2, 3, 6, 7], Way::Upright),
            (&[16], Way::Upright),
            (&[10, 13], Way::Side),
            (&[12, 15], Way::Side),
            (&[1, 2, 5, 6], Way::Back),
            (&[9, 10, 13], Way::Back),
            (&[0, 1, 5], Way::Back),
            (&[9, 16], Way::Back),
            (&[20], Way::Upright),
        ] {
            assert_eq!(way(all), lies, "{all:?}");
        }
        let arm = [0.1, 0.1, 0.7];
        let model = boxes(&[
            ("left", [-0.4, 0.0, 1.2], arm),
            ("chest", [0.0, 0.0, 1.3], [0.5, 0.2, 0.6]),
            ("right", [0.4, 0.0, 1.2], arm),
        ]);
        let on = parts(&[("left", 10), ("chest", 9), ("right", 13)]);
        let is = size(&put(&model.on_ground(&on, RESTS).unwrap()));
        assert!((is[0].1 - 0.45).abs() < 1e-4, "{is:?}");
    }

    #[test]
    fn what_lies_on_the_ground_stands_upright_with_its_front_to_one_where_it_is_shown() {
        // A plate with a crest on its top, before it.
        let model = boxes(&[
            ("plate", [0.0, 0.0, 1.3], [0.5, 0.2, 0.6]),
            ("crest", [0.0, 0.2, 1.7], [0.1, 0.1, 0.1]),
        ]);
        let on = parts(&[("plate", 9), ("crest", 16)]);
        let half = std::f32::consts::FRAC_1_SQRT_2;
        // The part is shown as it is made, and rests on its back: with its top one way or the other.
        for back in [
            Quat::new(half, -half, 0.0, 0.0),
            Quat::new(0.0, 0.0, -half, half),
        ] {
            let frame = Frame::new(Vec3::ZERO, back);
            let rests = Rests {
                frame,
                shown: Quat::IDENTITY,
                scale: 1.0,
            };
            let model = model.on_ground(&on, rests).unwrap();
            let at = Path::new(ONLY);
            let scene = dereth_gltf::scene_in(&Only(&model.glb), at.parent().unwrap(), at).unwrap();
            let part = scene.parts.iter().find(|p| p.name == "ground").unwrap();
            let all = part.primitives.iter().flat_map(|p| &p.positions);
            let all: Vec<Vec3> = all.map(|v| vector(*v)).collect();
            let most = |of: fn(&Vec3) -> f32| all.iter().map(of).fold(f32::MIN, f32::max);
            let top = most(|v| v.z);
            let crest = all.iter().filter(|v| v.z > top - 0.05);
            let crest: Vec<&Vec3> = crest.collect();
            assert!(crest.iter().all(|v| v.x.abs() < 0.06), "{crest:?}");
            let front = -most(|v| -v.y);
            assert!(crest.iter().any(|v| v.y < front + 1e-4), "{crest:?}");
        }
    }

    #[test]
    fn its_mesh_is_named_in_the_row_and_by_no_name_that_is_there() {
        let model = boxes(&[("ground", [0.0, 0.0, 1.7], [0.2, 0.2, 0.2])]);
        let on = parts(&[("ground", 16)]);
        let model = model.on_ground(&on, RESTS).unwrap();
        assert_eq!(model.ground.as_deref(), Some("ground-2"));
        let names = ("helm", "Helm", "art/helm.glb", None);
        let row = model.row(
            names,
            super::super::Collision::None,
            Some((&super::super::Named::Id(0x0200_0001), &on)),
        );
        assert!(
            row.ends_with("parts = { \"ground\" = 16 }\nground = \"ground-2\"\n"),
            "{row}"
        );
        assert!(model.on_ground(&BTreeMap::new(), RESTS).is_err());
    }
}
