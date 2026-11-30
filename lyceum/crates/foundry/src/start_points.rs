//! A world's own starting areas as the Starting Areas tab shows and changes them in a world that
//! starts its characters at its `Start:` points ([`crate::repo_world::world_starts`]): each area
//! the points of one name, each point a spot of it, where the server starts a character who
//! chose the area at one of its spots.
//!
//! A spot is a point of interest and the weenie it names, whose destination is the spot, written
//! as rows of the layer being edited. The first spot of an area is the point `Start: <area>`; each
//! more is `Start: <area> #2`, `#3`, ... (a world names each point once). A spot is taken away by
//! taking the layer's own rows of it away, or, for a spot of a layer below, by the patch's
//! `[[remove]]` of its point.

use toml::Value as T;

use crate::layer_rows;
use crate::repo::{item_of, RowSchema};
use crate::repo_world::{WorldStart, START_PREFIX};
use crate::starter_areas::{Camera, Refused};

/// How far under the ground the camera may be and still stand on it, in meters.
const UNDER: f32 = 0.05;

/// One starting area: its name and its spots, in order of their points' names.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub name: String,
    pub spots: Vec<WorldStart>,
}

/// The starting areas of `starts`, each its spots of one name (case aside), in order of the
/// areas' names.
#[must_use]
pub fn areas(starts: &[WorldStart]) -> Vec<Area> {
    let mut out: Vec<Area> = Vec::new();
    for s in starts {
        let key = s.area.to_lowercase();
        match out.iter_mut().find(|a| a.name.to_lowercase() == key) {
            Some(a) => a.spots.push(s.clone()),
            None => out.push(Area {
                name: s.area.clone(),
                spots: vec![s.clone()],
            }),
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

/// The name of a new point of area `area` among `starts`: `Start: <area>` when no point is named
/// so, else `Start: <area> #<n>`, the first `n` from 2 no point has (case aside).
#[must_use]
pub fn point_name(starts: &[WorldStart], area: &str) -> String {
    let taken = |name: &str| starts.iter().any(|s| s.point.eq_ignore_ascii_case(name));
    let first = format!("{START_PREFIX}{area}");
    if !taken(&first) {
        return first;
    }
    (2..)
        .map(|n| format!("{first} #{n}"))
        .find(|name| !taken(name))
        .unwrap_or(first)
}

/// The spot where the camera stands: its cell, and its place in the cell's landblock, standing on
/// the floor of the indoor cell it is in or on the ground outdoors.
///
/// # Errors
/// A cell with no floor under the camera, a spot off the land, or one under the ground.
pub fn spot(c: &Camera) -> Result<(u32, [f32; 3]), Refused> {
    if let Some((index, floor)) = c.cell {
        let floor = floor.ok_or(Refused::NoFloor)?;
        return Ok((
            (u32::from(c.lb) << 16) | u32::from(index),
            [c.x, c.y, floor],
        ));
    }
    let ground = c.ground.ok_or(Refused::OffLand)?;
    if c.z < ground - UNDER {
        return Err(Refused::UnderGround);
    }
    Ok((
        (u32::from(c.lb) << 16) | crate::edit::outdoor_cell(c.x, c.y),
        [c.x, c.y, ground],
    ))
}

/// The rows of a spot: the point of interest `name`, and the weenie of class `class` it names,
/// whose destination is cell `cell` at `at` (its landblock's meters) facing as `rotation`
/// (`w, x, y, z`) turns it.
#[must_use]
pub fn point_rows(
    name: &str,
    class: u32,
    cell: u32,
    at: [f32; 3],
    rotation: [f32; 4],
) -> (toml::Table, toml::Table) {
    let mut poi = toml::Table::new();
    poi.insert("name".into(), T::String(name.to_owned()));
    poi.insert("weenie_class_id".into(), T::Integer(i64::from(class)));
    // Short decimals, and adding zero writes no turn as 0 rather than -0.
    let number = |v: f32| T::Float(f64::from((v * 1000.0).round() / 1000.0 + 0.0));
    let turn = |v: f32| T::Float(f64::from(v + 0.0));
    let mut destination = toml::Table::new();
    destination.insert("cell".into(), T::Integer(i64::from(cell)));
    destination.insert(
        "at".into(),
        T::Array(at.iter().map(|&v| number(v)).collect()),
    );
    destination.insert(
        "rotation".into(),
        T::Array(rotation.iter().map(|&v| turn(v)).collect()),
    );
    let mut position = toml::Table::new();
    position.insert("Destination".into(), T::Table(destination));
    let mut string = toml::Table::new();
    string.insert("Name".into(), T::String(name.to_owned()));
    let mut weenie = toml::Table::new();
    weenie.insert("class".into(), T::Integer(i64::from(class)));
    weenie.insert("class_name".into(), T::String(class_name(name)));
    weenie.insert("type".into(), T::String("Portal".into()));
    weenie.insert("string".into(), T::Table(string));
    weenie.insert("position".into(), T::Table(position));
    (poi, weenie)
}

/// A point's weenie's class name: its name in lowercase words joined by hyphens
/// (`start-arwic-2`).
fn class_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}

/// The pack files a new spot writes, each its path in the pack and its text, the rows of `poi`
/// and `weenie` ([`point_rows`]) written into what `text_of` says each file holds now.
///
/// # Errors
/// A schema without points of interest or weenies, or a file that isn't TOML.
pub fn add(
    schema: &RowSchema,
    text_of: &mut dyn FnMut(&str) -> Option<String>,
    poi: &toml::Table,
    weenie: &toml::Table,
) -> Result<Vec<(String, Option<String>)>, String> {
    let mut out: Vec<(String, Option<String>)> = Vec::new();
    for (kind, row) in [("poi", poi), ("weenie", weenie)] {
        let item = item_of(schema, kind, row).ok_or_else(|| format!("no {kind} rows"))?;
        let file = layer_rows::file_of(schema, kind, row)?;
        let text = match out.iter().find(|(f, _)| *f == file) {
            Some((_, t)) => t.clone(),
            None => text_of(&file),
        };
        let new = layer_rows::write_row(schema, kind, text.as_deref(), &item, Some(row))?;
        out.retain(|(f, _)| *f != file);
        out.push((file, new));
    }
    Ok(out)
}

/// The pack files taking spot `spot`'s own rows away, of `files` (each its path in the pack and
/// its text now): its point's row, and its weenie's unless `keep_weenie`.
///
/// # Errors
/// A schema without points of interest or weenies, or a file that isn't TOML.
pub fn remove(
    schema: &RowSchema,
    files: &[(String, String)],
    spot: &WorldStart,
    keep_weenie: bool,
) -> Result<Vec<(String, Option<String>)>, String> {
    let mut items = vec![("poi", poi_item(schema, &spot.point)?)];
    if !keep_weenie {
        items.push(("weenie", weenie_item(schema, spot.class)?));
    }
    let mut out: Vec<(String, Option<String>)> = Vec::new();
    for (kind, item) in items {
        for (file, text) in files {
            let text = out
                .iter()
                .find(|(f, _)| f == file)
                .map_or_else(|| Some(text.clone()), |(_, t)| t.clone());
            let Some(text) = text else { continue };
            if layer_rows::row_in(schema, kind, &text, &item)?.is_some() {
                let new = layer_rows::write_row(schema, kind, Some(&text), &item, None)?;
                out.retain(|(f, _)| f != file);
                out.push((file.clone(), new));
            }
        }
    }
    Ok(out)
}

/// Whether a pack of `repo` below pack `pack` (its folder) has a point of interest named `point`
/// (case aside): one the pack can take away only by a `[[remove]]` of it.
#[must_use]
pub fn below(repo: &crate::repo::Repo, pack: &std::path::Path, point: &str) -> bool {
    let wanted = point.to_lowercase();
    for p in repo.layers.iter().flat_map(|l| &l.packs) {
        if p.dir == pack {
            return false;
        }
        for text in p.files.values().filter(|t| t.contains("[[poi]]")) {
            let Ok(t) = toml::from_str::<toml::Table>(text) else {
                continue;
            };
            let named = t
                .get("poi")
                .and_then(T::as_array)
                .into_iter()
                .flatten()
                .filter_map(|r| r.get("name")?.as_str())
                .any(|n| n.to_lowercase() == wanted);
            if named {
                return true;
            }
        }
    }
    false
}

/// The item of the point of interest named `name`, as the rows name it.
///
/// # Errors
/// A schema without points of interest.
pub fn poi_item(schema: &RowSchema, name: &str) -> Result<String, String> {
    let mut row = toml::Table::new();
    row.insert("name".into(), T::String(name.to_owned()));
    item_of(schema, "poi", &row).ok_or_else(|| "no poi rows".to_owned())
}

/// The item of weenie class `class`, as the rows name it.
///
/// # Errors
/// A schema without weenies.
pub fn weenie_item(schema: &RowSchema, class: i64) -> Result<String, String> {
    let mut row = toml::Table::new();
    row.insert("class".into(), T::Integer(class));
    item_of(schema, "weenie", &row).ok_or_else(|| "no weenie rows".to_owned())
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's starting areas)
    use super::*;

    fn start(point: &str) -> WorldStart {
        WorldStart {
            area: dereth_assets::tables::world_start_area(point)
                .unwrap()
                .to_owned(),
            point: point.to_owned(),
            class: 1,
            cell: None,
            at: None,
            turn: None,
        }
    }

    #[test]
    fn a_new_point_of_an_area_takes_the_first_free_spot_number() {
        let starts = [start("Start: Arwic"), start("Start: arwic #3")];
        assert_eq!(point_name(&starts, "Kehan"), "Start: Kehan");
        assert_eq!(point_name(&starts, "Arwic"), "Start: Arwic #2");
        let starts = [start("Start: Arwic #2")];
        assert_eq!(point_name(&starts, "Arwic"), "Start: Arwic");
    }

    #[test]
    fn an_areas_spots_are_its_points_of_one_name_case_aside() {
        let starts = [
            start("Start: Arwic"),
            start("Start: arwic #2"),
            start("Start: Kehan"),
        ];
        let shown: Vec<(String, usize)> = areas(&starts)
            .into_iter()
            .map(|a| (a.name, a.spots.len()))
            .collect();
        assert_eq!(shown, [("Arwic".into(), 2), ("Kehan".into(), 1)]);
    }

    #[test]
    fn a_spot_stands_on_the_ground_outdoors_and_on_the_floor_indoors() {
        let mut c = Camera {
            lb: 0x6498,
            x: 122.5,
            y: 76.5,
            z: 130.0,
            heading: 90.0,
            cell: None,
            ground: Some(127.5),
        };
        let (cell, at) = spot(&c).unwrap();
        assert_eq!(cell >> 16, 0x6498);
        assert_eq!(at, [122.5, 76.5, 127.5]);
        c.z = 120.0;
        assert_eq!(spot(&c), Err(Refused::UnderGround));
        c.cell = Some((0x0105, Some(-6.0)));
        assert_eq!(spot(&c), Ok((0x6498_0105, [122.5, 76.5, -6.0])));
        c.cell = Some((0x0105, None));
        assert_eq!(spot(&c), Err(Refused::NoFloor));
    }
}
