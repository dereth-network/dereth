//! A person's own model, made one file the game's models are made from: a glTF scene and the
//! pictures it is drawn with, with nothing else in it, and the row that brings it
//! ([`crate::source`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_artwork::model_import::{worn, Collision};
use dereth_gltf::{DiskResources, Resources, MOST_BYTES, MOST_CORNERS};
use serde_json::{json, Value};

use crate::clothing_edit::Named;
use crate::picture_import::Picture;

mod lies;

pub use lies::Rests;

/// How a `.glb` begins, and what its two parts are marked with.
const MAGIC: [u8; 4] = *b"glTF";
const JSON: [u8; 4] = *b"JSON";
const BIN: [u8; 4] = *b"BIN\0";
/// The pictures of a material that the game has no use for.
const UNUSED: [&str; 3] = ["normalTexture", "occlusionTexture", "emissiveTexture"];

/// A model to be brought in.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    /// All of it in one file.
    pub glb: Arc<[u8]>,
    /// How wide, deep and high it is, in meters.
    pub size: [f32; 3],
    /// Of what is drawn up close.
    pub triangles: usize,
    /// How many pictures it has, and how many of them got another size.
    pub pictures: (usize, usize),
    /// Its meshes by their names, in order, without lower details and collision.
    pub nodes: Vec<String>,
    /// The size of its texture, when it has one that dyes can color; or why it hasn't, as a
    /// sentence.
    pub dyed: Result<(u32, u32), &'static str>,
    /// The mesh that is all of it as it lies on the ground ([`Model::on_ground`]).
    pub ground: Option<String>,
}

/// The one file there is.
struct Only<'a>(&'a [u8]);

/// What that is called.
const ONLY: &str = "model/model.glb";

impl Resources for Only<'_> {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        match path == Path::new(ONLY) {
            true => Ok(self.0.to_vec()),
            false => Err(io::ErrorKind::NotFound.into()),
        }
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        Ok(path.to_path_buf())
    }
}

/// Whether the mesh called `name` is drawn up close.
fn is_drawn(name: &str) -> bool {
    !name.ends_with("_collision") && name.rsplit_once("_lod").is_none()
}

impl Model {
    /// Reads the scene in the file at `path`, a `.glb`, or a `.gltf` with its files in the same
    /// folder. Pictures of it become PNGs of the nearest size a texture can have.
    ///
    /// # Errors
    /// It isn't a scene, or has something in it that the game can't have, as a part of a sentence.
    pub fn read(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let (json, bin) = opened(&bytes)?;
        let folder = path.parent().unwrap_or(Path::new("."));
        let file = |uri: &str| match uri.starts_with("data:") || !uri.contains("..") {
            true => dereth_gltf::resource(&DiskResources, folder, path, uri),
            false => Err(format!("{uri} isn't in the folder of the model")),
        };
        let (glb, pictures) = packed(json, bin, &file)?;
        let at = Path::new(ONLY);
        let root = at.parent().unwrap_or(at);
        let scene = dereth_gltf::scene_in(&Only(&glb), root, at)?;
        let drawn = || scene.parts.iter().filter(|p| is_drawn(&p.name));
        let corners = || drawn().flat_map(dereth_gltf::Part::world_vertices);
        let Some(first) = corners().next() else {
            return Err("there is no mesh in it".to_owned());
        };
        let first = [first.x, first.y, first.z];
        let (least, most) = corners().fold((first, first), |(mut a, mut b), v| {
            for (i, v) in [v.x, v.y, v.z].into_iter().enumerate() {
                (a[i], b[i]) = (a[i].min(v), b[i].max(v));
            }
            (a, b)
        });
        let size = [0, 1, 2].map(|i| most[i] - least[i]);
        let meshes = drawn().flat_map(|p| &p.primitives);
        let triangles = meshes.map(|p| p.indices.len() / 3).sum();
        let mut nodes: Vec<String> = drawn().map(|p| p.name.clone()).collect();
        nodes.sort_unstable();
        Ok(Self {
            glb: glb.into(),
            size,
            triangles,
            pictures,
            nodes,
            dyed: dyed(&scene),
            ground: None,
        })
    }

    /// The row that brings it as the model `name`, which a person calls `title`; its file in the
    /// pack is `path`, and `dye` the one that says where dyes color its texture. With
    /// `body` it is made for that body, its meshes for the parts that says.
    #[must_use]
    pub fn row(
        &self,
        (name, title, path, dye): (&str, &str, &str, Option<&str>),
        collision: Collision,
        body: Option<(&Named, &BTreeMap<String, u32>)>,
    ) -> String {
        let said = |text: &str| toml_edit::Value::from(text).to_string();
        let collision = match collision {
            Collision::Mesh => "mesh",
            Collision::Cylinder => "cylinder",
            Collision::Sphere => "sphere",
            Collision::None => "none",
        };
        let mut out = format!(
            "[[model]]\nname = {}\ntitle = {}\nfile = {}\ncollision = \"{collision}\"\n",
            said(name),
            said(title),
            said(path),
        );
        if let Some(dye) = dye {
            let _ = writeln!(out, "dye = {}", said(dye));
        }
        if let Some((setup, parts)) = body {
            let _ = writeln!(out, "body = {setup}");
            // What a mesh says by its name needs no more words.
            let parts = parts.iter().filter(|(n, p)| worn::part_of(n) != Some(**p));
            let parts: Vec<String> = parts.map(|(n, p)| format!("{} = {p}", said(n))).collect();
            if !parts.is_empty() {
                let _ = writeln!(out, "parts = {{ {} }}", parts.join(", "));
            }
            if let Some(ground) = &self.ground {
                let _ = writeln!(out, "ground = {}", said(ground));
            }
        }
        out
    }
}

/// The size of the texture of `scene` that dyes can color.
fn dyed(scene: &dereth_gltf::Scene) -> Result<(u32, u32), &'static str> {
    let drawn = scene.parts.iter().filter(|p| is_drawn(&p.name));
    let used: BTreeSet<usize> = drawn
        .flat_map(|p| &p.primitives)
        .map(|p| p.material)
        .collect();
    let material = match used.first() {
        Some(n) if used.len() == 1 => scene.materials.get(*n),
        _ => return Err("Only for a model with one material."),
    };
    let image = material.and_then(|m| m.image.as_deref());
    let picture = image.and_then(|bytes| Picture::read(bytes).ok());
    match picture {
        None => Err("Only for a model with a texture."),
        Some(p) if p.is_clear() => Err("Only for a texture without see-through areas."),
        Some(p) => Ok(p.size),
    }
}

/// The description in a file, and the numbers that come with it in a `.glb`.
fn opened(bytes: &[u8]) -> Result<(Value, Option<&[u8]>), String> {
    let none = || "it isn't a glTF model, or is damaged".to_owned();
    let text = |bytes: &[u8]| serde_json::from_slice::<Value>(bytes).map_err(|_| none());
    if !bytes.starts_with(&MAGIC) {
        return text(bytes).map(|json| (json, None));
    }
    let (mut json, mut bin) = (None, None);
    let mut rest = bytes.get(12..).ok_or_else(none)?;
    while let Some((head, more)) = rest.split_first_chunk::<8>() {
        let [a, b, c, d, kind @ ..] = *head;
        let long = u32::from_le_bytes([a, b, c, d]) as usize;
        let (part, more) = more.split_at_checked(long).ok_or_else(none)?;
        match kind {
            JSON => json = Some(text(part)?),
            BIN => bin = Some(part),
            _ => {}
        }
        rest = more;
    }
    Ok((json.ok_or_else(none)?, bin))
}

fn number(of: &Value, name: &str) -> Option<usize> {
    usize::try_from(of.get(name)?.as_u64()?).ok()
}

fn list<'a>(of: &'a Value, name: &str) -> &'a [Value] {
    of.get(name).and_then(Value::as_array).map_or(&[], |a| a)
}

/// What is put into the one buffer of the new file.
#[derive(Default)]
struct Packed {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Packed {
    /// The number of the view that `bytes` are.
    fn add(&mut self, bytes: &[u8]) -> usize {
        // Numbers of four bytes begin at a multiple of them.
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        self.views.push(json!({
            "buffer": 0, "byteOffset": self.bytes.len(), "byteLength": bytes.len(),
        }));
        self.bytes.extend_from_slice(bytes);
        self.views.len() - 1
    }

    /// The number of the list of `count` things of `of` that `bytes` are, each of it of the kind
    /// `part`.
    fn column(&mut self, bytes: &[u8], count: usize, (part, of): (u32, &str)) -> usize {
        let view = self.add(bytes);
        self.accessors.push(json!({
            "bufferView": view, "componentType": part, "count": count, "type": of,
        }));
        self.accessors.len() - 1
    }
}

/// How a mesh of triangles is drawn, and the kinds of its numbers.
const TRIANGLES: usize = 4;
const FLOAT: u32 = 5126;
const WHOLE: u32 = 5125;
/// A triangle with less than this for the square of twice its area has none.
const FLAT: f32 = 1e-16;

/// A list of numbers in a scene: so many for each thing in it.
struct Column {
    wide: usize,
    all: Vec<f32>,
    /// The same as whole numbers, for the places of corners.
    whole: Vec<u32>,
}

impl Column {
    /// The list `a` says, which begins where `bytes` do, each thing of it `stride` after the last.
    fn read(a: &Value, bytes: &[u8], stride: Option<usize>) -> Option<Self> {
        let wide = match a.get("type")?.as_str()? {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            _ => return None,
        };
        let kind = number(a, "componentType")?;
        let long = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return None,
        };
        let stride = stride.unwrap_or(long * wide).max(1);
        let (mut all, mut whole) = (Vec::new(), Vec::new());
        for n in 0..number(a, "count")? {
            let at = n.checked_mul(stride)?;
            let one = bytes.get(at..at.checked_add(long * wide)?)?;
            for part in one.chunks_exact(long) {
                // Parts of one, where they aren't floats.
                let (v, n) = match *part {
                    [a] if kind == 5120 => ((f32::from(a.cast_signed()) / 127.0).max(-1.0), 0),
                    [a] => (f32::from(a) / 255.0, a.into()),
                    [a, b] if kind == 5122 => (
                        (f32::from(i16::from_le_bytes([a, b])) / 32767.0).max(-1.0),
                        0,
                    ),
                    [a, b] => {
                        let v = u16::from_le_bytes([a, b]);
                        (f32::from(v) / 65535.0, v.into())
                    }
                    [a, b, c, d] if kind == 5125 => (0.0, u32::from_le_bytes([a, b, c, d])),
                    [a, b, c, d] => (f32::from_le_bytes([a, b, c, d]), 0),
                    _ => return None,
                };
                all.push(v);
                whole.push(n);
            }
        }
        Some(Self { wide, all, whole })
    }

    fn of<const N: usize>(&self) -> Option<&[[f32; N]]> {
        (self.wide == N).then(|| self.all.as_chunks::<N>().0)
    }
}

/// A mesh of triangles, each with some area, and with no corners but theirs.
#[derive(Default)]
struct Mesh {
    places: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Option<Vec<[f32; 2]>>,
    corners: Vec<u32>,
}

/// Which way a triangle faces, as long as twice its area.
fn faces([a, b, c]: [[f32; 3]; 3]) -> [f32; 3] {
    let [u, v] = [b, c].map(|p| [0, 1, 2].map(|i| p[i] - a[i]));
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}

/// The square of how long `v` is.
fn long([x, y, z]: [f32; 3]) -> f32 {
    x * x + y * y + z * z
}

impl Mesh {
    /// The mesh `p` says, whose lists `read` reads. `None` when a part of it is missing.
    fn of(p: &Value, read: &dyn Fn(usize) -> Option<Column>) -> Option<Self> {
        let of = |name: &str| number(p.get("attributes")?, name).map(read);
        let places = of("POSITION")??;
        let places = places.of::<3>()?;
        let normals = of("NORMAL").flatten();
        let normals = normals.as_ref().and_then(Column::of::<3>);
        let uvs = match of("TEXCOORD_0") {
            Some(uvs) => Some(uvs?),
            None => None,
        };
        let uvs = match &uvs {
            Some(uvs) => Some(uvs.of::<2>()?),
            None => None,
        };
        let count = u32::try_from(places.len()).ok()?;
        let corners = match number(p, "indices") {
            Some(n) => read(n)?.whole,
            None => (0..count).collect(),
        };
        let mut new: Vec<Option<u32>> = vec![None; places.len()];
        let mut out = Self {
            uvs: uvs.map(|_| Vec::new()),
            ..Self::default()
        };
        // Where a corner says nothing, or nonsense, it faces as its triangles do.
        let mut summed: Vec<[f32; 3]> = Vec::new();
        for t in corners.as_chunks::<3>().0 {
            let t = t.map(|c| c as usize);
            let [a, b, c] = t.map(|c| places.get(c).copied());
            let way = faces([a?, b?, c?]);
            if !long(way).is_finite() || long(way) < FLAT {
                continue;
            }
            for c in t {
                let n = *new[c].get_or_insert_with(|| {
                    out.places.push(places[c]);
                    let normal = normals.and_then(|n| n.get(c));
                    out.normals.push(normal.copied().unwrap_or_default());
                    if let (Some(all), Some(uvs)) = (&mut out.uvs, uvs) {
                        all.push(uvs.get(c).copied().unwrap_or_default());
                    }
                    summed.push([0.0; 3]);
                    u32::try_from(out.places.len() - 1).unwrap_or(0)
                });
                let sum = &mut summed[n as usize];
                let with = [0, 1, 2].map(|i| sum[i] + way[i]);
                // Of two that face away from each other the first says it.
                if long(with) > long(way) * 1e-6 {
                    *sum = with;
                }
                out.corners.push(n);
            }
        }
        for (normal, sum) in out.normals.iter_mut().zip(summed) {
            if !long(*normal).is_finite() || long(*normal) < 1e-6 {
                *normal = sum;
            }
            let long = long(*normal).sqrt();
            *normal = normal.map(|v| v / long);
        }
        Some(out)
    }

    /// It in `out`, and what the scene says of it, in the material `material`.
    fn packed(&self, out: &mut Packed, material: Option<&Value>) -> Value {
        fn bytes<const N: usize>(all: &[[f32; N]]) -> Vec<u8> {
            all.iter().flatten().flat_map(|v| v.to_le_bytes()).collect()
        }
        let n = self.places.len();
        let place = out.column(&bytes(&self.places), n, (FLOAT, "VEC3"));
        for (name, than) in [("min", f32::min as fn(f32, f32) -> f32), ("max", f32::max)] {
            let of = |i: usize| self.places.iter().map(|p| p[i]).reduce(than);
            out.accessors[place][name] = json!([0, 1, 2].map(|i| of(i).unwrap_or(0.0)));
        }
        let mut attributes = json!({
            "POSITION": place,
            "NORMAL": out.column(&bytes(&self.normals), n, (FLOAT, "VEC3")),
        });
        if let Some(uvs) = &self.uvs {
            attributes["TEXCOORD_0"] = out.column(&bytes(uvs), n, (FLOAT, "VEC2")).into();
        }
        let corners: Vec<u8> = self.corners.iter().flat_map(|c| c.to_le_bytes()).collect();
        let corners = out.column(&corners, self.corners.len(), (WHOLE, "SCALAR"));
        let mut new = json!({ "attributes": attributes, "indices": corners });
        if let Some(material) = material {
            new["material"] = material.clone();
        }
        new
    }
}

/// `json` and its numbers as one `.glb`, with the pictures the game draws it with and no others;
/// how many those are, and how many got another size. `file` reads what it names.
fn packed(
    mut json: Value,
    bin: Option<&[u8]>,
    file: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<(Vec<u8>, (usize, usize)), String> {
    let torn = || "a part of it is missing".to_owned();
    if ["animations", "skins"]
        .iter()
        .any(|n| !list(&json, n).is_empty())
    {
        let why = "it has a skeleton or animations, and only models without them can be imported";
        return Err(why.to_owned());
    }
    let mut buffers: Vec<Vec<u8>> = Vec::new();
    for b in list(&json, "buffers") {
        buffers.push(match b.get("uri").and_then(Value::as_str) {
            Some(uri) => file(uri)?,
            None => bin.ok_or_else(torn)?.to_vec(),
        });
        // Many may be the same file.
        if buffers.iter().map(Vec::len).sum::<usize>() > MOST_BYTES {
            return Err("it is too large".to_owned());
        }
    }
    let views = list(&json, "bufferViews").to_vec();
    let viewed = |n: usize| {
        let view = views.get(n)?;
        let from = number(view, "byteOffset").unwrap_or(0);
        let to = from.checked_add(number(view, "byteLength")?)?;
        buffers.get(number(view, "buffer")?)?.get(from..to)
    };
    let accessors = list(&json, "accessors").to_vec();
    if accessors.iter().any(|a| a.get("sparse").is_some()) {
        return Err("it has sparse accessors. Export it without them".to_owned());
    }
    let read = |n: usize| {
        let a = accessors.get(n)?;
        let view = number(a, "bufferView")?;
        let bytes = viewed(view)?.get(number(a, "byteOffset").unwrap_or(0)..)?;
        Column::read(a, bytes, number(&views[view], "byteStride"))
    };
    let (mut out, mut corners) = (Packed::default(), 0_usize);
    for mesh in json["meshes"].as_array_mut().into_iter().flatten() {
        let mut all = Vec::new();
        for p in list(mesh, "primitives") {
            // Of others it is said below what is wrong with them.
            let plain = number(p, "mode").is_none_or(|m| m == TRIANGLES);
            if !plain || p.get("targets").is_some() {
                all.push(p.clone());
                continue;
            }
            // Many may share one list, and each gets its own.
            let places = p.get("attributes").and_then(|a| number(a, "POSITION"));
            for list in [places, number(p, "indices")].into_iter().flatten() {
                let count = accessors.get(list).and_then(|a| number(a, "count"));
                corners = corners.saturating_add(count.unwrap_or(0));
            }
            if corners > MOST_CORNERS {
                return Err(format!("it has more than {MOST_CORNERS} corners"));
            }
            let clean = Mesh::of(p, &read).ok_or_else(torn)?;
            if !clean.corners.is_empty() {
                all.push(clean.packed(&mut out, p.get("material")));
            }
        }
        mesh["primitives"] = all.into();
    }
    let (textures, images) = (
        list(&json, "textures").to_vec(),
        list(&json, "images").to_vec(),
    );
    // Of the pictures only those that give a material its color.
    let (mut new_textures, mut new_images) = (Vec::new(), Vec::new());
    let mut had: BTreeMap<usize, usize> = BTreeMap::new();
    let mut resized = 0;
    for m in json["materials"].as_array_mut().into_iter().flatten() {
        let Some(material) = m.as_object_mut() else {
            continue;
        };
        UNUSED.iter().for_each(|n| drop(material.remove(*n)));
        material.remove("extensions");
        let Some(pbr) = material.get_mut("pbrMetallicRoughness") else {
            continue;
        };
        if let Some(pbr) = pbr.as_object_mut() {
            pbr.remove("metallicRoughnessTexture");
        }
        let Some(color) = pbr.get_mut("baseColorTexture") else {
            continue;
        };
        let texture = number(color, "index").and_then(|t| textures.get(t));
        let texture = texture.ok_or_else(torn)?;
        let Some(source) = number(texture, "source") else {
            return Err("its pictures aren't PNG or JPEG".to_owned());
        };
        let is = match had.get(&source) {
            Some(is) => *is,
            None => {
                let image = images.get(source).ok_or_else(torn)?;
                let bytes = match image.get("uri").and_then(Value::as_str) {
                    Some(uri) => file(uri)?,
                    None => {
                        let view = number(image, "bufferView").and_then(viewed);
                        view.ok_or_else(torn)?.to_vec()
                    }
                };
                let picture = Picture::of_any(&bytes)
                    .map_err(|why| format!("of one of its pictures, {why}"))?;
                resized += usize::from(picture.size != picture.was);
                let view = out.add(&picture.png()?);
                new_images.push(json!({ "bufferView": view, "mimeType": "image/png" }));
                new_textures.push(json!({ "source": new_images.len() - 1 }));
                new_images.len() - 1
            }
        };
        had.insert(source, is);
        color["index"] = is.into();
    }
    let all = new_images.len();
    let root = json.as_object_mut().ok_or_else(torn)?;
    root.remove("samplers");
    for (name, new) in [
        ("textures", new_textures),
        ("images", new_images),
        ("bufferViews", out.views),
        ("accessors", out.accessors),
    ] {
        root.remove(name);
        if !new.is_empty() {
            root.insert(name.to_owned(), Value::Array(new));
        }
    }
    out.bytes.resize(out.bytes.len().next_multiple_of(4), 0);
    let buffer = json!([{ "byteLength": out.bytes.len() }]);
    root.insert("buffers".to_owned(), buffer);
    Ok((file_of(&json, &out.bytes)?, (all, resized)))
}

/// The `.glb` of a description and its numbers.
fn file_of(json: &Value, bin: &[u8]) -> Result<Vec<u8>, String> {
    let mut text = serde_json::to_vec(json).map_err(|e| e.to_string())?;
    text.resize(text.len().next_multiple_of(4), b' ');
    let long = |n: usize| u32::try_from(n).map_err(|_| "it is too large".to_owned());
    let mut out = MAGIC.to_vec();
    out.extend(2_u32.to_le_bytes());
    out.extend(long(12 + 8 + text.len() + 8 + bin.len())?.to_le_bytes());
    for (kind, part) in [(JSON, &text[..]), (BIN, bin)] {
        out.extend(long(part.len())?.to_le_bytes());
        out.extend(kind);
        out.extend(part);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: a model of one's own is brought in)
    use super::*;

    /// A JPEG of 12 × 8 points, all of them red.
    const RED: &str = "data:image/jpeg;base64,/9j/4AAQSkZJRgABAQAASABIAAD/4QBMRXhpZgAATU0AKgAAAAgAAYdpAAQAAAABAAAAGgAAAAAAA6ABAAMAAA\
        ABAAEAAKACAAQAAAABAAAADKADAAQAAAABAAAACAAAAAD/7QA4UGhvdG9zaG9wIDMuMAA4QklNBAQAAAAAAAA4\
        QklNBCUAAAAAABDUHYzZjwCyBOmACZjs+EJ+/8AAEQgACAAMAwEiAAIRAQMRAf/EAB8AAAEFAQEBAQEBAAAAAA\
        AAAAABAgMEBQYHCAkKC//EALUQAAIBAwMCBAMFBQQEAAABfQECAwAEEQUSITFBBhNRYQcicRQygZGhCCNCscEV\
        UtHwJDNicoIJChYXGBkaJSYnKCkqNDU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6g4SFho\
        eIiYqSk5SVlpeYmZqio6Slpqeoqaqys7S1tre4ubrCw8TFxsfIycrS09TV1tfY2drh4uPk5ebn6Onq8fLz9PX2\
        9/j5+v/EAB8BAAMBAQEBAQEBAQEAAAAAAAABAgMEBQYHCAkKC//EALURAAIBAgQEAwQHBQQEAAECdwABAgMRBA\
        UhMQYSQVEHYXETIjKBCBRCkaGxwQkjM1LwFWJy0QoWJDThJfEXGBkaJicoKSo1Njc4OTpDREVGR0hJSlNUVVZX\
        WFlaY2RlZmdoaWpzdHV2d3h5eoKDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJyt\
        LT1NXW19jZ2uLj5OXm5+jp6vLz9PX29/j5+v/bAEMAAgICAgICAwICAwUDAwMFBgUFBQUGCAYGBgYGCAoICAgI\
        CAgKCgoKCgoKCgwMDAwMDA4ODg4ODw8PDw8PDw8PD//bAEMBAgICBAQEBwQEBxALCQsQEBAQEBAQEBAQEBAQEB\
        AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEP/dAAQAAf/aAAwDAQACEQMRAD8A+X6KKK/Ez/UA\
        /9k=";

    /// A folder of its own, gone with it.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU32, Ordering};
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!("lyceum-scene-import-{}-{n}", std::process::id());
            let path = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn png(size: (u32, u32)) -> Vec<u8> {
        let rgba = [20, 90, 30, 255].repeat((size.0 * size.1) as usize);
        let was = size;
        Picture { rgba, size, was }.png().unwrap()
    }

    /// A triangle two meters wide and three high, with its numbers in `tri.bin`, in a node of each
    /// of these names, drawn with the picture `color`.
    fn scene(folder: &Folder, names: &[&str], color: &str) -> Value {
        let corners = [[0.0_f32, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 3.0, 0.0]];
        let places = [[0.0_f32, 0.0], [1.0, 0.0], [0.0, 1.0]];
        let all = corners.iter().flatten().chain(places.iter().flatten());
        let bytes: Vec<u8> = all.flat_map(|v| v.to_le_bytes()).collect();
        folder.put("tri.bin", &bytes);
        let nodes: Vec<Value> = names
            .iter()
            .map(|n| json!({ "name": n, "mesh": 0 }))
            .collect();
        json!({
            "asset": { "version": "2.0" },
            "scenes": [{ "nodes": (0..names.len()).collect::<Vec<_>>() }],
            "nodes": nodes,
            "meshes": [{ "primitives": [{
                "attributes": { "POSITION": 0, "TEXCOORD_0": 1 }, "material": 0,
            }] }],
            "materials": [{
                "normalTexture": { "index": 0 },
                "pbrMetallicRoughness": { "baseColorTexture": { "index": 1 } },
            }],
            "textures": [{ "source": 0 }, { "source": 1 }],
            "images": [{ "uri": "bumps.webp" }, { "uri": color }],
            "buffers": [{ "uri": "tri.bin", "byteLength": 60 }],
            "bufferViews": [
                { "buffer": 0, "byteLength": 36 },
                { "buffer": 0, "byteOffset": 36, "byteLength": 24 },
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
                  "min": [0, 0, 0], "max": [2, 3, 0] },
                { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC2" },
            ],
        })
    }

    #[test]
    fn a_scene_becomes_one_file_with_what_the_game_draws_and_no_more() {
        let f = Folder::new();
        f.put("bark.png", &png((12, 8)));
        let names = ["trunk", "crown", "crown_lod1", "trunk_collision"];
        let json = scene(&f, &names, "bark.png").to_string();
        let made = Model::read(&f.put("tree.gltf", json.as_bytes())).unwrap();
        // Up is the third side here. Lower details and collision aren't counted.
        assert_eq!(made.size, [2.0, 0.0, 3.0]);
        assert_eq!((made.triangles, made.pictures), (2, (1, 1)));
        assert_eq!(made.nodes, ["crown", "trunk"]);
        drop(f);
        // It needs none of the files it was made from, and is the same made of itself.
        let f = Folder::new();
        let again = Model::read(&f.put("tree.glb", &made.glb)).unwrap();
        assert_eq!(again.glb, made.glb);
        assert_eq!(again.pictures, (1, 0));
        let (json, _) = opened(&made.glb).unwrap();
        assert_eq!(list(&json, "images").len(), 1);
    }

    #[test]
    fn many_meshes_of_one_list_arent_each_given_their_own_without_an_end() {
        let f = Folder::new();
        let mut json = scene(&f, &["post"], RED);
        f.put("tri.bin", &[0; 12_000]);
        json["buffers"][0]["byteLength"] = 12_000.into();
        json["bufferViews"] = json!([{ "buffer": 0, "byteLength": 12_000 }]);
        json["accessors"] = json!([{
            "bufferView": 0, "componentType": 5126, "count": 1000, "type": "VEC3",
            "min": [0, 0, 0], "max": [0, 0, 0],
        }]);
        let one = json!({ "attributes": { "POSITION": 0 } });
        json["meshes"][0]["primitives"] = vec![one; MOST_CORNERS / 1000 + 1].into();
        let why = Model::read(&f.put("many.gltf", json.to_string().as_bytes()));
        assert!(why.unwrap_err().contains("more than 4000000 corners"));
    }

    #[test]
    fn a_scene_is_cleaned_of_what_has_no_area_and_of_corners_without_a_triangle() {
        let f = Folder::new();
        let mut json = scene(&f, &["post"], RED);
        // A square of two triangles whose corners say they face nowhere, one triangle without area
        // and a corner nobody uses.
        let corners = [
            [0.0_f32, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [9.0; 3],
        ];
        let mut bytes: Vec<u8> = corners
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        bytes.extend([0; 60]);
        bytes.extend(
            [0_u16, 1, 2, 0, 2, 3, 1, 1, 2]
                .iter()
                .flat_map(|v| v.to_le_bytes()),
        );
        f.put("tri.bin", &bytes);
        json["buffers"][0]["byteLength"] = bytes.len().into();
        json["bufferViews"] = json!([
            { "buffer": 0, "byteLength": 60 },
            { "buffer": 0, "byteOffset": 60, "byteLength": 60 },
            { "buffer": 0, "byteOffset": 120, "byteLength": 18 },
        ]);
        json["accessors"] = json!([
            { "bufferView": 0, "componentType": 5126, "count": 5, "type": "VEC3",
              "min": [0, 0, 0], "max": [9, 9, 9] },
            { "bufferView": 1, "componentType": 5126, "count": 5, "type": "VEC3" },
            { "bufferView": 1, "componentType": 5126, "count": 5, "type": "VEC2" },
            { "bufferView": 2, "componentType": 5123, "count": 9, "type": "SCALAR" },
        ]);
        json["meshes"][0]["primitives"][0] = json!({
            "attributes": { "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 },
            "indices": 3, "material": 0,
        });
        let made = Model::read(&f.put("square.gltf", json.to_string().as_bytes())).unwrap();
        assert_eq!((made.triangles, made.size), (2, [1.0, 0.0, 1.0]));
        let at = Path::new(ONLY);
        let scene = dereth_gltf::scene_in(&Only(&made.glb), at.parent().unwrap(), at).unwrap();
        let mesh = &scene.parts[0].primitives[0];
        assert_eq!(mesh.positions.len(), 4);
        assert!(mesh.normals.iter().all(|n| n.to_array() == [0.0, 0.0, 1.0]));
    }

    #[test]
    fn the_pictures_of_a_scene_may_be_jpegs() {
        let f = Folder::new();
        let json = scene(&f, &["post"], RED).to_string();
        let made = Model::read(&f.put("post.gltf", json.as_bytes())).unwrap();
        let (json, bin) = opened(&made.glb).unwrap();
        let view = &list(&json, "bufferViews")[number(&json["images"][0], "bufferView").unwrap()];
        let from = number(view, "byteOffset").unwrap();
        let bytes = &bin.unwrap()[from..from + number(view, "byteLength").unwrap()];
        let picture = Picture::read(bytes).unwrap();
        assert_eq!(picture.size, (16, 8));
        let red = |p: &[u8; 4]| p[0] > 180 && p[1] < 60 && p[2] < 60 && p[3] == 255;
        assert!(picture.rgba.as_chunks::<4>().0.iter().all(red));
    }

    #[test]
    fn a_file_the_game_cant_have_is_told_of() {
        let f = Folder::new();
        let said = |name: &str, bytes: &[u8]| Model::read(&f.put(name, bytes)).unwrap_err();
        assert!(said("a.glb", b"glTF").contains("isn't a glTF model"));
        assert!(said("a.gltf", b"no").contains("isn't a glTF model"));
        let far = scene(&f, &["post"], "../secret.png").to_string();
        assert!(said("a.gltf", far.as_bytes()).contains("isn't in the folder"));
        f.put("torn.png", b"no picture");
        let torn = scene(&f, &["post"], "torn.png").to_string();
        let why = said("a.gltf", torn.as_bytes());
        assert!(why.contains("one of its pictures"), "{why}");
        let mut moves = scene(&f, &["post"], RED);
        moves["skins"] = json!([{ "joints": [0] }]);
        let why = said("a.gltf", moves.to_string().as_bytes());
        assert!(why.contains("a skeleton or animations"), "{why}");
        let none = scene(&f, &["post_collision"], RED).to_string();
        assert!(said("a.gltf", none.as_bytes()).contains("no mesh"));
    }

    #[test]
    fn a_row_says_the_parts_that_the_names_dont() {
        let model = Model {
            glb: Arc::from([]),
            size: [1.0; 3],
            triangles: 1,
            pictures: (0, 0),
            nodes: Vec::new(),
            dyed: Err(""),
            ground: None,
        };
        let names = ("plate", "My \"Plate\"", "art/plate.glb", None);
        let parts = BTreeMap::from([("part_09".to_owned(), 9), ("Left Boot".to_owned(), 3)]);
        let row = model.row(
            names,
            Collision::None,
            Some((&Named::Id(0x0200_0001), &parts)),
        );
        assert_eq!(
            row.parse::<toml::Table>().unwrap(),
            "[[model]]\nname = 'plate'\ntitle = 'My \"Plate\"'\nfile = 'art/plate.glb'\n\
             collision = 'none'\nbody = 0x02000001\nparts = { 'Left Boot' = 3 }"
                .parse()
                .unwrap()
        );
        let row = model.row(names, Collision::Cylinder, None);
        assert!(row.ends_with("collision = \"cylinder\"\n"), "{row}");
    }
}
