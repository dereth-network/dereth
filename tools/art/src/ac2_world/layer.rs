//! AC2's own scenery as the converted world's scenery layer (`dereth_scenery`,
//! `docs/formats/50-scenery-layer.md`): its lattice is AC2's own vertices, 10 m apart from the
//! world's origin, a tile each AC2 landblock; its kinds AC2's scenery kinds; its scenes AC2's scene
//! records, their objects the AC1 setups made of AC2's. The client and the server grow it as AC2
//! grows its land, on the converted ground.
//!
//! - **Kinds.** A point's kind is its vertex's scenery kind, by its terrain kind and scene field as
//!   AC2 reads them. AC2 names no scenery kind, so each is named for the terrain kind that reaches
//!   it at the most points, with its scene field ("Grassland 2"; the terrain kind alone for its
//!   default scenery).
//! - **Water.** A point whose ground lies under its block's water grows nothing: the converted
//!   land keeps no sea bed below its water line, so AC2's rules would read the sea as dry land. A
//!   tile's water is AC2's, lowered with the land.
//! - **Objects.** Every AC2 object the census saw grow is made an AC1 setup, as AC2 draws it (a
//!   frill as built), standing at its origin: its height is the rules'. One placed at an uneven
//!   scale is drawn by a variant made at that shape. A scene's objects keep their places in its
//!   member list, so every later member's seed is AC2's; an object left out (omitted, or one that
//!   draws nothing) is object 0, which grows and keeps clear as AC2's does and is drawn by nothing.
//! - **Frills.** What a decoration group places, nested scenes and all, is a frill. A scene reached
//!   both ways is written twice: as itself, and as its frill copy ([`frill_scene`]).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

use auberean_world::records::{RegionSet, WorldRecords};
use auberean_world::scenery::{layer_kind, layer_scene, scenery_kind};
use dereth_scenery::layer::{tile_record, Clearance, Head, Tile, Variant, HEAD};
use dereth_scenery::{Group, Member, Scene, SceneryKind};

use crate::ac2_world::ground::Ac2Ground;
use crate::ac2_world::grown::{Census, Frills, ObjectStats};

/// The scene id a scene's frill copy is written under: its own with the top bit set.
#[must_use]
pub const fn frill_scene(id: u32) -> u32 {
    id | 0x8000_0000
}

/// Which of AC2's objects the layer grows: the frills `frills` takes, less every object `omit`
/// names.
#[derive(Clone, Debug)]
pub struct Grows<'a> {
    pub frills: Frills,
    pub omit: &'a BTreeSet<u32>,
}

impl Grows<'_> {
    #[must_use]
    pub fn grows(&self, object: u32, frill: bool) -> bool {
        !self.omit.contains(&object) && (!frill || self.frills.grows(object))
    }
}

/// An omit list: one AC2 object a line, in hexadecimal, before an optional tab and a note; `#`
/// starts a comment and blank lines are passed over. A line naming a single placement instead
/// (`XXYY/N`, [`read_omit_placed`]) names no object.
///
/// # Errors
/// A line whose first field is neither a hexadecimal object id nor a placement.
pub fn read_omit(text: &str) -> Result<BTreeSet<u32>, String> {
    let mut out = BTreeSet::new();
    for (n, field) in omit_fields(text) {
        if field.contains('/') {
            placement(n, field)?;
            continue;
        }
        let id = u32::from_str_radix(field.trim_start_matches("0x"), 16)
            .map_err(|_| format!("line {}: {field:?} is not an AC2 object id", n + 1))?;
        out.insert(id);
    }
    Ok(out)
}

/// The single placements an omit list leaves out, each `(block, index)`: a line's `XXYY/N`
/// names the `N`th entity AC2 block `XXYY` places (a stray, standing apart from everything it
/// belongs with).
///
/// # Errors
/// A placement line that does not read.
pub fn read_omit_placed(text: &str) -> Result<BTreeSet<(u32, usize)>, String> {
    let mut out = BTreeSet::new();
    for (n, field) in omit_fields(text) {
        if field.contains('/') {
            out.insert(placement(n, field)?);
        }
    }
    Ok(out)
}

/// Each line's first field with the line's index, past comments and blank lines.
fn omit_fields(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines().enumerate().filter_map(|(n, line)| {
        let line = line.split('#').next().unwrap_or("").trim();
        (!line.is_empty()).then(|| (n, line.split('\t').next().unwrap_or("").trim()))
    })
}

/// The placement `field` names, `XXYY/N`, on the line of index `n`.
fn placement(n: usize, field: &str) -> Result<(u32, usize), String> {
    let bad = || format!("line {}: {field:?} is not a placement (XXYY/N)", n + 1);
    let (block, index) = field.split_once('/').ok_or_else(bad)?;
    let block = u32::from_str_radix(block, 16).map_err(|_| bad())?;
    let index = index.parse::<usize>().map_err(|_| bad())?;
    if block > 0xFFFF {
        return Err(bad());
    }
    Ok((block, index))
}

/// A scene's members with their objects drawn by `drawn` (0 for none), each nested scene its
/// frill copy when `frill`, and a decoration group's members frills.
fn mapped_members(
    members: &[Member],
    frill: bool,
    drawn: &dyn Fn(u32, bool) -> u32,
    reached: &mut BTreeSet<(u32, bool)>,
) -> Vec<Member> {
    members
        .iter()
        .map(|m| match m {
            Member::Object(id) => Member::Object(drawn(*id, frill)),
            Member::Scene(id) => {
                reached.insert((*id, frill));
                Member::Scene(if frill { frill_scene(*id) } else { *id })
            }
            Member::Group(g) => Member::Group(Box::new(mapped_group(g, frill, drawn, reached))),
        })
        .collect()
}

fn mapped_group(
    g: &Group,
    frill: bool,
    drawn: &dyn Fn(u32, bool) -> u32,
    reached: &mut BTreeSet<(u32, bool)>,
) -> Group {
    Group {
        members: mapped_members(&g.members, frill, drawn, reached),
        ..g.clone()
    }
}

/// Scene `s` as the layer writes it, reached as a frill or not: its objects drawn by `drawn`, its
/// decoration's frills; every scene it reaches, and how, added to `reached`.
#[must_use]
pub fn mapped_scene(
    s: &Scene,
    frill: bool,
    drawn: &dyn Fn(u32, bool) -> u32,
    reached: &mut BTreeSet<(u32, bool)>,
) -> Scene {
    Scene {
        levels: s
            .levels
            .iter()
            .map(|l| dereth_scenery::SceneLevel {
                members: mapped_members(&l.members, frill, drawn, reached),
                ..l.clone()
            })
            .collect(),
        decoration: s
            .decoration
            .as_ref()
            .map(|g| mapped_group(g, true, drawn, reached)),
    }
}

/// Each kind's name: the terrain kind (with its field, unless it is the terrain kind's default
/// scenery) that reaches it at the most points; ties to the first; a kind no point reaches is
/// named by its index. Names repeated are told apart by their kinds' indices.
#[must_use]
pub fn kind_names(
    kinds: &[u32],
    reaching: &BTreeMap<u32, BTreeMap<String, u64>>,
) -> BTreeMap<u32, String> {
    let mut names: BTreeMap<u32, String> = kinds
        .iter()
        .map(|k| {
            let name = reaching
                .get(k)
                .and_then(|r| r.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))))
                .map_or_else(|| format!("Kind {k:08X}"), |(n, _)| n.clone());
            (*k, name)
        })
        .collect();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for n in names.values() {
        *seen.entry(n.clone()).or_default() += 1;
    }
    for (k, n) in &mut names {
        if seen[n.as_str()] > 1 {
            *n = format!("{n} ({k:08X})");
        }
    }
    names
}

/// What [`write_layer`] made.
#[derive(Clone, Debug, Default)]
pub struct LayerMade {
    pub kinds: usize,
    pub scenes: usize,
    pub frill_scenes: usize,
    pub setups: usize,
    pub variants: usize,
    pub models: usize,
    pub clearances: usize,
    pub tiles: usize,
    pub tile_bytes: usize,
    pub head_bytes: usize,
    /// Points given no kind because their ground lies under their block's water.
    pub under_water: u64,
    /// Placements of objects the layer does not grow, by why.
    pub left_out: BTreeMap<&'static str, u64>,
    /// A line per kind: its number, name, AC2 kind and points.
    pub kinds_tsv: String,
    /// A line per setup: its AC2 object, whether a frill, its shape, the AC1 setup and how many
    /// placements AC2 grows of it.
    pub setups_tsv: String,
}

/// AC2's scenery written into the portal overlay as the converted world's scenery layer: the
/// head (`dereth_scenery::layer::HEAD`) and a tile for every AC2 block that grows anything, with
/// the setups its objects are drawn by. `clearances` are the shapes the world's placed statics
/// keep clear, by their AC1 object.
#[allow(clippy::too_many_arguments)]
pub fn write_layer(
    census: &Census,
    wr: &WorldRecords,
    region: &RegionSet,
    g: &Ac2Ground,
    skip: &(dyn Fn(usize, usize) -> bool + Sync),
    grows: &Grows<'_>,
    clearances: &BTreeMap<u32, Clearance>,
    ac2: &crate::ac2_look::source::Ac2,
    pictures: &mut crate::ac2_world::art::Pictures,
    ids: &mut crate::ac2_world::art::Ids,
    out: &mut crate::ac2_world::art::Records,
    levels: usize,
) -> Result<LayerMade, String> {
    use crate::ac2_world::statics;
    let mut made = LayerMade::default();
    let scene_desc = region
        .scenes
        .as_ref()
        .ok_or("AC2's region has no scene description")?;
    // The setups: each grown object's at an even scale, and a variant for each uneven shape.
    let mut models: BTreeMap<(u32, bool), Result<statics::Model, &'static str>> = BTreeMap::new();
    let mut base: BTreeMap<(u32, bool), u32> = BTreeMap::new();
    let mut variants: Vec<(Variant, u32)> = Vec::new();
    let _ = writeln!(
        made.setups_tsv,
        "ac2_object\tfrill\tshape_milli\tac1_setup\tac2_placed\tcollides"
    );
    for (&(object, frill, aspect), &n) in &census.shapes {
        if !grows.grows(object, frill) {
            *made.left_out.entry("omitted").or_default() += n;
            continue;
        }
        let mk = (object, frill);
        if let std::collections::btree_map::Entry::Vacant(slot) = models.entry(mk) {
            let mut m = statics::make_model(wr, ac2, object, frill, pictures, ids, out, levels)?;
            if matches!(m, Err(why) if why == statics::MOVES_BENDING) {
                m = statics::make_model(wr, ac2, object, true, pictures, ids, out, levels)?;
            }
            slot.insert(m);
        }
        let model = match &models[&mk] {
            Ok(m) => m,
            Err(why) => {
                *made.left_out.entry(why).or_default() += n;
                continue;
            }
        };
        let even = if let Some(&id) = base.get(&mk) {
            id
        } else {
            let id = statics::setup_for(model, [1000, 1000, 1000], 0.0, ids, out)?.raw();
            base.insert(mk, id);
            id
        };
        let drawn = if aspect == [1000, 1000] {
            even
        } else if model.moves() {
            *made.left_out.entry(statics::MOVES_UNEVEN).or_default() += n;
            even
        } else {
            let id = statics::setup_for(model, [aspect[0], aspect[1], 1000], 0.0, ids, out)?.raw();
            variants.push((
                Variant {
                    object: even,
                    aspect,
                },
                id,
            ));
            id
        };
        let _ = writeln!(
            made.setups_tsv,
            "{object:08X}\t{frill}\t{},{}\t{drawn:08X}\t{n}\t{}",
            aspect[0],
            aspect[1],
            model.collides()
        );
    }
    // A frill as AC2 draws it: cut out, brightened beside its ground, drawn only near.
    let mut brightened = crate::ac2_world::frills::Brightened::default();
    for ((object, frill), m) in &models {
        let (Ok(m), true) = (m, *frill) else { continue };
        crate::ac2_world::grown::cut_out_blends(m.parts(), out)?;
        let ground = census
            .objects
            .get(object)
            .and_then(ObjectStats::ground_color)
            .unwrap_or([1.0; 3]);
        let by = crate::ac2_world::frills::brightening(ground);
        let parts: Vec<(dereth_primitives::DataId, f32)> =
            m.parts().iter().map(|&p| (p, 0.0)).collect();
        brightened.finish(&parts, by, ids, out)?;
        let parts: Vec<dereth_primitives::DataId> = parts.iter().map(|p| p.0).collect();
        crate::ac2_world::frills::near_only(&parts, crate::ac2_world::frills::NEAR, ids, out)?;
    }
    made.models = models.values().filter(|m| m.is_ok()).count();
    made.setups = base.len() + variants.len();
    made.variants = variants.len();
    // The scenes, each as itself and, where a decoration reaches it, as its frill copy.
    let drawn = |object: u32, frill: bool| base.get(&(object, frill)).copied().unwrap_or(0);
    let mut reached: BTreeSet<(u32, bool)> = scene_desc
        .scene_types
        .iter()
        .flat_map(|k| k.scenes.iter().map(|s| (s.scene.0, false)))
        .filter(|(id, _)| *id != 0)
        .collect();
    let mut written: BTreeMap<u32, Scene> = BTreeMap::new();
    let mut done: BTreeSet<(u32, bool)> = BTreeSet::new();
    while let Some(&next) = reached.iter().find(|k| !done.contains(k)) {
        done.insert(next);
        let (id, frill) = next;
        let Some(s) =
            auberean_world::scenery::SceneSource::scene(wr, auberean_primitives::DataId(id))
        else {
            continue;
        };
        let scene = mapped_scene(&layer_scene(&s), frill, &drawn, &mut reached);
        written.insert(if frill { frill_scene(id) } else { id }, scene);
        made.frill_scenes += usize::from(frill);
    }
    made.scenes = written.len();
    // The kinds, numbered 1 and up in the region's order.
    let number: BTreeMap<u32, u8> = scene_desc
        .scene_types
        .iter()
        .enumerate()
        .filter_map(|(k, t)| Some((t.index, u8::try_from(k + 1).ok()?)))
        .collect();
    if number.len() != scene_desc.scene_types.len() {
        return Err(format!(
            "AC2's region has {} scenery kinds, more than a layer's 255",
            scene_desc.scene_types.len()
        ));
    }
    // The tiles: every AC2 block's own points, those under its water growing nothing.
    let land = &region.land;
    let sea = crate::ac2_world::table::SEA;
    type Row = (Vec<(u32, Vec<u8>)>, u64, BTreeMap<(u32, String), u64>);
    let rows: Vec<Row> = crate::ac2_world::dense::par_map(g.blocks, |bx| {
        let mut tiles = Vec::new();
        let mut under = 0u64;
        let mut reaching: BTreeMap<(u32, String), u64> = BTreeMap::new();
        for by in 0..g.blocks {
            if !g.have[bx * g.blocks + by] || skip(bx, by) {
                continue;
            }
            #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
            let Some(lb) = wr.landblock(bx as i32, by as i32) else {
                continue;
            };
            let side = land.grid().vertices_per_side();
            let z = |k: usize| land.heights[usize::from(lb.heights[k])];
            let low = (0..side * side).map(z).fold(f32::INFINITY, f32::min);
            #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
            let water = region
                .water
                .as_ref()
                .and_then(|w| w.block(land, bx as i32, by as i32, low))
                .map(|w| w.height);
            let n = side - 1;
            let mut kinds = vec![0u8; n * n];
            for i in 0..n {
                for j in 0..n {
                    let k = i * side + j;
                    let word = lb.vertices[k];
                    let (terrain, field) = (land.word.terrain.of(word), land.word.scene.of(word));
                    let Some(kind) = scenery_kind(&region.terrain, terrain, field) else {
                        continue;
                    };
                    if water.is_some_and(|w| z(k) < w) {
                        under += 1;
                        continue;
                    }
                    if let Some(t) = region.terrain.terrains.iter().find(|t| t.index == terrain) {
                        let default = !t.scenery.iter().any(|s| s.index == field);
                        let name = if default {
                            t.name.clone()
                        } else {
                            format!("{} {field}", t.name)
                        };
                        *reaching.entry((kind, name)).or_default() += 1;
                    }
                    kinds[i * n + j] = number.get(&kind).copied().unwrap_or(0);
                }
            }
            if kinds.iter().all(|&k| k == 0) {
                continue;
            }
            let tile = Tile {
                water: water.map(|w| w - sea),
                kinds,
            };
            #[allow(clippy::cast_possible_truncation)]
            if let Some(id) = tile_record(bx as u32, by as u32) {
                tiles.push((id, tile.encode()));
            }
        }
        (tiles, under, reaching)
    });
    let mut reaching: BTreeMap<u32, BTreeMap<String, u64>> = BTreeMap::new();
    let mut points: BTreeMap<u32, u64> = BTreeMap::new();
    for (tiles, under, r) in rows {
        made.under_water += under;
        for (id, bytes) in tiles {
            made.tiles += 1;
            made.tile_bytes += bytes.len();
            out.add(dereth_primitives::DataId(id), bytes);
        }
        for ((kind, name), n) in r {
            *reaching.entry(kind).or_default().entry(name).or_default() += n;
            *points.entry(kind).or_default() += n;
        }
    }
    let indices: Vec<u32> = scene_desc.scene_types.iter().map(|t| t.index).collect();
    let names = kind_names(&indices, &reaching);
    let _ = writeln!(made.kinds_tsv, "layer_kind\tname\tac2_scenery_kind\tpoints");
    let kinds: Vec<(String, SceneryKind)> = scene_desc
        .scene_types
        .iter()
        .map(|t| {
            let name = names[&t.index].clone();
            let _ = writeln!(
                made.kinds_tsv,
                "{}\t{name}\t{:08X}\t{}",
                number[&t.index],
                t.index,
                points.get(&t.index).copied().unwrap_or(0)
            );
            (name, layer_kind(t))
        })
        .collect();
    made.kinds = kinds.len();
    made.clearances = clearances.len();
    let grid = land.grid();
    #[allow(clippy::cast_precision_loss)]
    let head = Head {
        spacing: grid.cell_length / grid.vertices_per_cell as f32,
        origin: [0.0, 0.0],
        squares: u32::try_from(grid.squares_per_side()).map_err(|e| e.to_string())?,
        kinds,
        scenes: written.into_iter().collect(),
        variants,
        clearances: clearances.iter().map(|(k, c)| (*k, c.clone())).collect(),
    }
    .encode();
    made.head_bytes = head.len();
    out.add(dereth_primitives::DataId(HEAD), head);
    Ok(made)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the converter's scenery layer, read back by the layer's own tests)
    use super::*;

    fn group(members: Vec<Member>) -> Group {
        Group {
            members,
            ..Group::default()
        }
    }

    #[test]
    fn a_scenes_objects_keep_their_places_and_a_decorations_are_frills_and_frill_copies() {
        let scene = Scene {
            levels: vec![dereth_scenery::SceneLevel {
                members: vec![
                    Member::Object(0x4700_0001),
                    Member::Object(0x4700_0002),
                    Member::Scene(0x0200_0007),
                    Member::Group(Box::new(group(vec![Member::Object(0x4700_0001)]))),
                ],
                ..Default::default()
            }],
            decoration: Some(group(vec![
                Member::Object(0x4700_0001),
                Member::Scene(0x0200_0007),
            ])),
        };
        // 0x47000002 is not grown: it stays a member, drawn by nothing.
        let drawn = |o: u32, frill: bool| match (o, frill) {
            (0x4700_0001, false) => 0x0200_0101,
            (0x4700_0001, true) => 0x0200_0201,
            _ => 0,
        };
        let mut reached = BTreeSet::new();
        let m = mapped_scene(&scene, false, &drawn, &mut reached);
        assert_eq!(
            m.levels[0].members[..3],
            [
                Member::Object(0x0200_0101),
                Member::Object(0),
                Member::Scene(0x0200_0007)
            ]
        );
        let Member::Group(g) = &m.levels[0].members[3] else {
            panic!("a group")
        };
        assert_eq!(g.members, [Member::Object(0x0200_0101)]);
        let deco = m.decoration.expect("its decoration");
        assert_eq!(
            deco.members,
            [
                Member::Object(0x0200_0201),
                Member::Scene(frill_scene(0x0200_0007))
            ]
        );
        assert_eq!(
            reached,
            BTreeSet::from([(0x0200_0007, false), (0x0200_0007, true)])
        );
    }

    #[test]
    fn a_kind_is_named_for_the_terrain_kind_that_reaches_it_most() {
        let mut reaching: BTreeMap<u32, BTreeMap<String, u64>> = BTreeMap::new();
        reaching
            .entry(1)
            .or_default()
            .extend([("Grassland 2".to_owned(), 50), ("Highland 0".to_owned(), 7)]);
        reaching
            .entry(2)
            .or_default()
            .insert("Grassland 2".to_owned(), 60);
        reaching
            .entry(3)
            .or_default()
            .insert("Redwood".to_owned(), 9);
        let names = kind_names(&[1, 2, 3, 4], &reaching);
        assert_eq!(
            names[&1], "Grassland 2 (00000001)",
            "a name two kinds share"
        );
        assert_eq!(names[&2], "Grassland 2 (00000002)");
        assert_eq!(names[&3], "Redwood");
        assert_eq!(names[&4], "Kind 00000004", "a kind no point reaches");
    }

    #[test]
    fn an_omit_list_names_objects_and_passes_over_notes_and_comments() {
        let omit = read_omit("# the grass\n47000006\tthe low mat\n0x47000026\n\n").expect("a list");
        assert_eq!(omit, BTreeSet::from([0x4700_0006, 0x4700_0026]));
        assert!(read_omit("grass\n").is_err());
        assert!(read_omit_placed("# the grass\n47000006\tthe low mat\n")
            .expect("a list")
            .is_empty());
        let grows = Grows {
            frills: Frills::On,
            omit: &omit,
        };
        assert!(!grows.grows(0x4700_0006, true));
        assert!(grows.grows(0x4700_00D6, true));
        let off = Grows {
            frills: Frills::Off,
            omit: &omit,
        };
        assert!(!off.grows(0x4700_00D6, true));
        assert!(off.grows(0x4700_00D6, false));
    }

    /// A line naming one placement leaves out that placement alone: the objects' list passes it
    /// over, and the placements' list reads its block and index.
    #[test]
    fn an_omit_list_line_naming_a_placement_leaves_out_that_placement_alone() {
        let text = "470000EF\tan outpost's wall piece, everywhere\n65AE/5\tone stray piece # why\n";
        assert_eq!(
            read_omit(text).expect("a list"),
            BTreeSet::from([0x4700_00EF])
        );
        assert_eq!(
            read_omit_placed(text).expect("a list"),
            BTreeSet::from([(0x65AE, 5)])
        );
        for bad in ["65AE/x\n", "65AEG/5\n", "165AE/5\n", "/5\n"] {
            assert!(read_omit(bad).is_err(), "{bad:?}");
            assert!(read_omit_placed(bad).is_err(), "{bad:?}");
        }
    }
}
