//! What a look of one's own is made from: the colors a scheme of another table has, the textures of
//! a model, the parts of a body by name, and that body in the look.

use std::collections::{BTreeMap, BTreeSet};

use dereth_animation::parts::{AnimPartChange, ObjDesc, TextureMapChange};
use dereth_assets::material::{PFID_INDEX16, PFID_P8, RETAIL_PALETTE_ENTRIES};
use dereth_assets::motion::ObjectEffect;
use dereth_assets::texture_lookup::TextureLookup;
use dereth_assets::{Decode, GfxObj, Setup, Surface};
use dereth_chargen::CharGenState;
use dereth_dat::{ContainerEra, DbType, RetailDatStore};
use dereth_primitives::DataId;
use dereth_rules::appearance::LookFiles as _;
use dereth_scene::preview::chargen_objdesc;
use lyceum_foundry::clothing_edit::Undyed;
use lyceum_foundry::looks::{dress, DatFiles};
use lyceum_foundry::scene_import::Rests;

use crate::dress::Body;

/// The parts of a body a player's character has, in order: past them come only the places its
/// things are held.
pub const PARTS: [&str; 17] = [
    "hips",
    "left_thigh",
    "left_shin",
    "left_foot",
    "left_toes",
    "right_thigh",
    "right_shin",
    "right_foot",
    "right_toes",
    "chest",
    "left_upper_arm",
    "left_forearm",
    "left_hand",
    "right_upper_arm",
    "right_forearm",
    "right_hand",
    "head",
];

/// A name for a record made of `words`: lowercase letters, digits and hyphens.
#[must_use]
pub fn name_of(words: &str) -> String {
    let mut out = String::new();
    for c in words.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') && c != '\'' {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}

/// The palette a character with the body `setup` has under its clothes; `None` when no character
/// has that body.
#[must_use]
pub fn skin(files: &DatFiles, setup: u32) -> Option<u32> {
    let cg = files.char_gen()?;
    let mut sexes = cg.heritage_groups.values().flat_map(|h| h.sexes.values());
    let own = sexes.find(|s| s.setup.0 == setup)?;
    Some(own.base_palette.0)
}

/// The body `setup` with nothing on, as the first character a person can make with it: its skin,
/// its hair and its face, as they are seen while one is made. `None` when no character has that
/// body.
fn bare(files: &DatFiles, setup: u32) -> Option<ObjDesc> {
    let cg = files.char_gen()?;
    let groups = cg.heritage_groups.iter();
    let mut all = groups.flat_map(|(h, g)| g.sexes.iter().map(move |(s, sex)| (*h, *s, sex)));
    let (heritage, gender, _) = all.find(|(_, _, sex)| sex.setup.0 == setup)?;
    let mut first = CharGenState::default();
    (first.heritage_group, first.gender) = (heritage, gender);
    (first.skin_shade, first.hair_shade) = (0.5, 0.5);
    // It has no clothes to put on.
    let none = BTreeMap::new();
    Some(chargen_objdesc(cg, &first, &none, DataId(setup), &mut sets(files)).0)
}

/// The palettes of each palette set of `files`.
fn sets(files: &DatFiles) -> impl FnMut(DataId) -> Vec<DataId> + '_ {
    |set| files.palette_set(set.0).into_iter().map(DataId).collect()
}

/// How far from a thing the person who shows its size stands, in meters.
const ROOM: f32 = 0.5;

/// The first character a person can make: its body, and how that looks with nothing on.
#[must_use]
pub fn person(files: &DatFiles) -> Option<(DataId, ObjDesc)> {
    let cg = files.char_gen()?;
    let mut sexes = cg.heritage_groups.values().flat_map(|h| h.sexes.values());
    let setup = sexes.next()?.setup;
    Some((setup, bare(files, setup.0)?))
}

/// `made`, `wide` meters wide, with the body `body` of someone who looks like `looks` beside it. `None`
/// when that stands nowhere.
#[must_use]
pub fn beside(
    mut made: Setup,
    wide: f32,
    body: &Setup,
    mut looks: ObjDesc,
) -> Option<(Setup, ObjDesc)> {
    let stands = body.placement_frames.get(&0)?;
    let first = u32::try_from(made.parts.len()).ok()?;
    let middle = made.sorting_sphere.center;
    let mut frames = stands.frames.clone();
    for f in &mut frames {
        f.origin.x += middle.x - wide / 2.0 - ROOM;
        f.origin.y += middle.y;
    }
    made.parts.extend(&body.parts);
    for at in made.placement_frames.values_mut() {
        at.frames.extend(&frames);
    }
    looks
        .part_changes
        .iter_mut()
        .for_each(|c| c.part_index += first);
    looks
        .texture_changes
        .iter_mut()
        .for_each(|c| c.part_index += first);
    Some((made, looks))
}

/// Whose body `setup` is: the heritage and the sex of each character that has it.
#[must_use]
pub fn people(files: &DatFiles, setup: u32) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for h in files
        .char_gen()
        .iter()
        .flat_map(|c| c.heritage_groups.values())
    {
        let own = h.sexes.values().filter(|s| s.setup.0 == setup);
        out.extend(own.map(|s| (h.name.clone(), s.name.clone())));
    }
    out
}

/// What part `n` of the body `setup` is called, of [`PARTS`]; `None` for a body no character has,
/// and for the places past the last.
#[must_use]
pub fn part(files: &DatFiles, setup: u32, n: u32) -> Option<&'static str> {
    let name = PARTS.get(usize::try_from(n).ok()?)?;
    skin(files, setup).map(|_| *name)
}

/// The body `setup` in the clothing table `table`, in its color scheme `scheme` at `shade`. Under
/// that is the palette `under`, or that of the characters who have the body.
#[must_use]
pub fn on(
    files: &DatFiles,
    setup: u32,
    table: u32,
    scheme: Option<u32>,
    shade: Option<f64>,
    under: Option<u32>,
) -> Body {
    // What is worn goes over what is under it.
    let mut objdesc = bare(files, setup).unwrap_or_else(|| ObjDesc {
        palette_id: DataId(under.unwrap_or(0)),
        ..ObjDesc::default()
    });
    if let Some(table) = files.clothing(table) {
        let (scheme, shade) = (scheme.unwrap_or(0), shade.unwrap_or(0.0));
        let sets = &mut sets(files);
        dress(&table, DataId(setup), scheme, shade, sets, &mut objdesc);
    }
    Body {
        setup: DataId(setup),
        objdesc,
        scale: 1.0,
        motions: None,
    }
}

/// What the clothing table `table` puts on a body, worn: on a person's when it dresses one, in its
/// first color. `None` for one that dresses nothing.
#[must_use]
pub fn worn(files: &DatFiles, table: u32) -> Option<Body> {
    let clothes = files.clothing(table)?;
    let scheme = clothes.palette_templates.keys().next().copied();
    worn_in(files, table, scheme, Some(0.5))
}

/// The same in its color scheme `scheme` at `shade`, as a thing says that has the table.
#[must_use]
pub fn worn_in(
    files: &DatFiles,
    table: u32,
    scheme: Option<u32>,
    shade: Option<f64>,
) -> Option<Body> {
    let clothes = files.clothing(table)?;
    let bodies = || clothes.clothing_bases.keys().map(|s| s.0);
    let person = bodies().find(|s| !people(files, *s).is_empty());
    let setup = person.or_else(|| bodies().next())?;
    Some(on(files, setup, table, scheme, shade, None))
}

/// The model of nothing, which clothing gives a part that isn't to be seen.
const NOTHING: u32 = 0x0100_01EC;

/// The same with nothing seen of the person but the parts it covers, for a picture of the piece.
#[must_use]
pub fn piece(
    files: &DatFiles,
    table: u32,
    scheme: Option<u32>,
    shade: Option<f64>,
) -> Option<Body> {
    let body = worn_in(files, table, scheme, shade)?;
    Some(only_covered(files, table, body))
}

/// `body`, which wears the clothing table `table`: of a person only the parts it covers, and what is
/// no person whole.
#[must_use]
pub fn only_covered(files: &DatFiles, table: u32, mut body: Body) -> Body {
    let clothes = files.clothing(table);
    let covers = clothes
        .as_ref()
        .and_then(|t| t.clothing_bases.get(&body.setup));
    let is_person = !people(files, body.setup.raw()).is_empty();
    let hides = is_person && files.store().portal_file().contains(DataId(NOTHING));
    let Some(covers) = covers.filter(|_| hides) else {
        return body;
    };
    for part_index in (0_u32..).take(PARTS.len()) {
        if covers.iter().any(|c| c.part_num == part_index) {
            continue;
        }
        let changes = &mut body.objdesc.part_changes;
        changes.retain(|c| c.part_index != part_index);
        changes.push(AnimPartChange {
            part_index,
            part_id: DataId(NOTHING),
        });
    }
    body
}

/// How an item with the setup `setup`, drawn `scale` times as large, lies where it is dropped. `None`
/// for one that isn't of just one part.
#[must_use]
pub fn rests(store: &RetailDatStore, setup: u32, scale: f32) -> Option<Rests> {
    let id = DataId(setup);
    let bytes = store.read_typed(DbType::Setup, id).ok()?;
    let setup = Setup::decode_payload_in(store.era_of(id), id, &bytes).ok()?;
    let [_] = setup.parts[..] else { return None };
    // One that doesn't say how it rests stands as it always does.
    let at = [0x65, 0].iter().find_map(|k| setup.placement_frames.get(k));
    let mut frame = at
        .and_then(|p| p.frames.first().copied())
        .unwrap_or_default();
    // What the part is scaled by leaves it where it is.
    let own = setup.default_scale.as_ref().and_then(|all| all.first());
    let own = own.map_or(1.0, |s| s.x);
    let all = own * scale;
    if !all.is_normal() || all < 0.0 {
        return None;
    }
    let o = &mut frame.origin;
    (o.x, o.y, o.z) = (o.x / own, o.y / own, o.z / own);
    let shown = setup.placement_frames.get(&0);
    let shown = shown.and_then(|p| p.frames.first()).map(|f| f.rotation);
    Some(Rests {
        frame,
        shown: shown.unwrap_or_default(),
        scale: all,
    })
}

/// The setup `setup` by itself.
#[must_use]
pub fn alone(setup: u32) -> Body {
    Body {
        setup: DataId(setup),
        objdesc: ObjDesc::default(),
        scale: 1.0,
        motions: None,
    }
}

/// What a part of a body looks like by itself: which one, and the clothing table whose colors it is
/// in, its color scheme, the shade, and the palette under them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Colors {
    pub setup: u32,
    pub table: Option<u32>,
    pub scheme: Option<u32>,
    pub shade: f64,
    pub under: Option<u32>,
}

/// What `put` puts on a part of a body, by itself, in the colors `of` a look.
#[must_use]
pub fn with_part(files: &DatFiles, of: Colors, put: &ObjectEffect) -> Body {
    let mut body = colored(files, of);
    body.setup = put.object_id;
    body.objdesc.part_changes = Vec::new();
    let laid = put.texture_effects.iter().map(|t| TextureMapChange {
        part_index: 0,
        old_texture: t.old_texture,
        new_texture: t.new_texture,
    });
    body.objdesc.texture_changes = laid.collect();
    body
}

/// The look `of` on its body.
#[must_use]
pub fn colored(files: &DatFiles, of: Colors) -> Body {
    let table = of.table.unwrap_or(0);
    on(files, of.setup, table, of.scheme, Some(of.shade), of.under)
}

/// The colors the scheme `scheme` of the clothing table `table` has, for another to start from.
#[must_use]
pub fn undyed(files: &DatFiles, table: u32, scheme: u32) -> Option<Undyed> {
    let table = files.clothing(table)?;
    let from = table.palette_templates.get(&scheme)?;
    let sets = from.subpalette_effects.iter().map(|e| {
        let ranges = e.ranges.iter().map(|r| (r.offset, r.length)).collect();
        (e.palette_set.0, ranges)
    });
    Some(Undyed {
        like: scheme,
        sets: sets.collect(),
    })
}

/// The palette what people wear is drawn with, which the color schemes change.
pub const WORN: u32 = 0x0400_007E;

/// The tables with the dyes of the armor of each part of a person: the parts, by number, and the
/// table. So a piece is dyed without what is worn beside it.
const DYES: [(&[u32], u32); 8] = [
    (&[0], 0x1000_0043),
    (&[1, 2, 5, 6], 0x1000_0057),
    (&[3, 4, 7, 8], 0x1000_001F),
    (&[9], 0x1000_0055),
    (&[10, 13], 0x1000_004F),
    (&[11, 14], 0x1000_000F),
    (&[12, 15], 0x1000_0008),
    (&[16, 22], 0x1000_000A),
];
/// Those of a whole suit, and of its chest, which the first files have as well.
const SUIT: [u32; 2] = [0x1000_02C3, 0x1000_0055];

/// The table whose color schemes go with what is on the parts `worn`, each of a body: that of the
/// part of a person they all belong to, or else that of a whole suit. `None` when the files have
/// none of those.
#[must_use]
pub fn colors_for(files: &DatFiles, worn: &[(u32, u32)]) -> Option<u32> {
    let of = |part: u32| DYES.iter().find(|d| d.0.contains(&part)).map(|d| d.1);
    let all: BTreeSet<Option<u32>> = worn
        .iter()
        .filter(|(setup, _)| !people(files, *setup).is_empty())
        .map(|(_, part)| of(*part))
        .collect();
    let one = all.first().copied().flatten().filter(|_| all.len() == 1);
    let has = |id: &u32| {
        let table = files.clothing(*id);
        table.is_some_and(|t| t.palette_templates.keys().any(|n| *n != 0))
    };
    one.into_iter().chain(SUIT).find(has)
}

/// Whether the model `id` is drawn with that palette, so that a color scheme changes it.
#[must_use]
pub fn is_dyed(store: &RetailDatStore, id: u32) -> bool {
    let bytes = store.read_typed(DbType::GfxObj, DataId(id));
    let era = store.era_of(DataId(id));
    let model = bytes.ok();
    let model = model.and_then(|b| GfxObj::decode_payload_in(era, DataId(id), &b).ok());
    let lookup = TextureLookup::new(store, 0);
    let mut all = model.iter().flat_map(|m| &m.surfaces);
    all.find_map(|s| lookup.surface_palette(*s)) == Some(DataId(WORN))
}

/// Every texture there is, by its number.
#[must_use]
pub fn every_texture(store: &RetailDatStore) -> Vec<u32> {
    let all = store.ids_of(DbType::SurfaceTexture);
    all.into_iter().map(DataId::raw).collect()
}

/// The colors of a palette that are a person's skin, hair and eyes: those before this one.
const OF_THE_BODY: usize = 320;
/// What share of a texture has to be in a color for it to be worth a word: one in so many points.
const WORTH: usize = 10;

/// Whether some of `textures` are in colors that a person who looks like `looks` has from nowhere
/// but what else they wear: neither their body nor the look sets them.
#[must_use]
pub fn borrows(store: &RetailDatStore, looks: &ObjDesc, textures: &[u32]) -> bool {
    let mut set = vec![false; RETAIL_PALETTE_ENTRIES as usize];
    set[..OF_THE_BODY].fill(true);
    for r in &looks.subpalettes {
        let all = if r.length == 0 { 256 } else { r.length };
        let [from, to] = [r.offset, r.offset + all].map(|n| (n as usize * 8).min(set.len()));
        set[from..to].fill(true);
    }
    let is_set = |color: usize| set.get(color).copied().unwrap_or(true);
    let lookup = TextureLookup::new(store, 0);
    textures.iter().any(|texture| {
        let Ok((id, picture, bytes)) = lookup.resolve(DataId(*texture)) else {
            return false;
        };
        let points = picture.payload(&bytes).unwrap_or(&[]);
        // A picture from before Throne of Destiny says every eighth color.
        let apart = match lookup.era_of(id) {
            ContainerEra::Classic => 8,
            ContainerEra::Modern => 1,
        };
        let (open, all) = match picture.format {
            PFID_INDEX16 => {
                let (points, _) = points.as_chunks::<2>();
                let open = points
                    .iter()
                    .filter(|p| !is_set(u16::from_le_bytes(**p).into()));
                (open.count(), points.len())
            }
            PFID_P8 => {
                let open = points.iter().filter(|p| !is_set(usize::from(**p) * apart));
                (open.count(), points.len())
            }
            _ => (0, 0),
        };
        open * WORTH > all
    })
}

/// The textures that are seen on the model `id`, each once. It may have others, for its palette.
#[must_use]
pub fn textures(store: &RetailDatStore, id: u32) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    let (model, surfaces) = model(store, id);
    let sides = model.iter().flat_map(|m| &m.polygons);
    let seen: BTreeSet<usize> = sides
        .flat_map(|p| [p.pos_surface, p.neg_surface])
        .map(usize::from)
        .collect();
    let all = surfaces.into_iter().enumerate();
    for tex in all.filter(|(i, _)| seen.contains(i)).filter_map(|s| s.1) {
        if !out.contains(&tex) {
            out.push(tex);
        }
    }
    out
}

/// The model `id`, and the texture each of its surfaces lays.
fn model(store: &RetailDatStore, id: u32) -> (Option<GfxObj>, Vec<Option<u32>>) {
    let read =
        |kind: DbType, id: DataId| Some((store.read_typed(kind, id).ok()?, store.era_of(id)));
    let model = read(DbType::GfxObj, DataId(id))
        .and_then(|(b, era)| GfxObj::decode_payload_in(era, DataId(id), &b).ok());
    let surfaces = model.iter().flat_map(|m| &m.surfaces).map(|s| {
        let (b, era) = read(DbType::Surface, *s)?;
        let surface = Surface::decode_payload_in(era, *s, &b).ok()?;
        surface.orig_texture_id.map(DataId::raw)
    });
    let surfaces = surfaces.collect();
    (model, surfaces)
}

/// Which way what a texture covers faces, and where on its model it is: from its middle, in parts
/// of its longest side.
type Lies = [f32; 6];

/// Where each texture of the model `id` is on it, but for those on nothing.
fn lie(store: &RetailDatStore, id: u32) -> Vec<(u32, Lies)> {
    let (Some(model), surfaces) = model(store, id) else {
        return Vec::new();
    };
    let all = model.vertex_array.vertices.iter();
    let all: BTreeMap<i16, [f32; 3]> = all
        .map(|v| (v.id, [v.position.x, v.position.y, v.position.z]))
        .collect();
    let ends = |i: usize| {
        let all = all.values().map(|p| p[i]);
        all.fold((f32::MAX, f32::MIN), |e, x| (e.0.min(x), e.1.max(x)))
    };
    let ends = [ends(0), ends(1), ends(2)];
    let long = ends.iter().map(|e| e.1 - e.0).fold(1e-6, f32::max);
    // Of each: how large it is, and by that which way it faces and where it is.
    let mut sums: BTreeMap<u32, (f32, Lies)> = BTreeMap::new();
    for side in &model.polygons {
        let Some(tex) = surfaces
            .get(usize::from(side.pos_surface))
            .copied()
            .flatten()
        else {
            continue;
        };
        let corners = side.vertex_ids.iter();
        let corners = corners.filter_map(|v| all.get(&v.cast_signed()).copied());
        let corners: Vec<[f32; 3]> = corners.collect();
        let Some((first, rest)) = corners.split_first() else {
            continue;
        };
        for two in rest.windows(2) {
            let to = |p: &[f32; 3]| [p[0] - first[0], p[1] - first[1], p[2] - first[2]];
            let (a, b) = (to(&two[0]), to(&two[1]));
            let faces = [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ];
            let size = faces.iter().map(|x| x * x).sum::<f32>().sqrt();
            let (whole, lies) = sums.entry(tex).or_default();
            *whole += size;
            for i in 0..3 {
                let middle = (first[i] + two[0][i] + two[1][i]) / 3.0;
                let from = (ends[i].0 + ends[i].1) / 2.0;
                lies[i] += faces[i];
                lies[i + 3] += size * (middle - from) / long;
            }
        }
    }
    let sums = sums.into_iter().filter(|s| s.1 .0 > 0.0);
    sums.map(|(tex, (whole, lies))| (tex, lies.map(|x| x / whole)))
        .collect()
}

/// The texture of the model `other` puts on a part that goes with `texture` of the one `of` puts
/// there, as one piece of armor is another model on a man than on a woman: that one itself when both
/// have it, else the one in whose place the same new one is laid, else the one that faces the same
/// way in the same place. Nothing when there is none.
#[must_use]
pub fn goes_with(
    store: &RetailDatStore,
    of: &ObjectEffect,
    texture: u32,
    other: &ObjectEffect,
) -> Option<u32> {
    let ours = textures(store, of.object_id.0);
    let theirs = textures(store, other.object_id.0);
    if theirs.contains(&texture) {
        return Some(texture);
    }
    // The only one in whose place `new` is laid: two alike don't tell which is meant.
    let only = |put: &ObjectEffect, all: &[u32], new: u32| {
        let mut all = all.iter().filter(|t| laid(put, **t) == new);
        all.next().copied().filter(|_| all.next().is_none())
    };
    let new = laid(of, texture);
    if only(of, &ours, new).is_some() {
        if let Some(theirs) = only(other, &theirs, new) {
            return Some(theirs);
        }
    }
    let (mut here, mut there) = (lie(store, of.object_id.0), lie(store, other.object_id.0));
    here.retain(|t| !theirs.contains(&t.0));
    there.retain(|t| !ours.contains(&t.0));
    let far = |a: &Lies, b: &Lies| {
        let all = a.iter().zip(b).map(|(a, b)| (a - b) * (a - b));
        all.sum::<f32>()
    };
    let nearest = |to: &Lies, all: &[(u32, Lies)]| {
        let all = all.iter().map(|t| (t.0, far(to, &t.1)));
        all.min_by(|a, b| a.1.total_cmp(&b.1))
    };
    let lies = here.iter().find(|t| t.0 == texture)?.1;
    let (found, far) = nearest(&lies, &there)?;
    let back = there.iter().find(|t| t.0 == found)?.1;
    (far < TOO_FAR && nearest(&back, &here)?.0 == texture).then_some(found)
}

/// The texture `put` lays in the place of `old`: that one itself when it lays none.
#[must_use]
pub fn laid(put: &ObjectEffect, old: u32) -> u32 {
    let mut all = put.texture_effects.iter();
    let new = all.find(|t| t.old_texture.0 == old);
    new.map_or(old, |t| t.new_texture.0)
}

/// How far two textures that go together are apart at most, a square: the front of a chest is
/// farther than this from its back.
const TOO_FAR: f32 = 0.5;

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: what a look of one's own starts from)
    use super::*;

    #[test]
    fn a_name_is_made_of_words() {
        assert_eq!(
            name_of("Asheron's Azure  Mail (2)"),
            "asherons-azure-mail-2"
        );
        assert_eq!(name_of(" !"), "");
    }
}
