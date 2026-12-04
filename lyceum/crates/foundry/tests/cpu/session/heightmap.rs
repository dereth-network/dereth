//! Behaviour: none (tooling: the world editor's heightmap images, over a small set of files)

use std::path::Path;

use lyceum_foundry::compile::Field;
use lyceum_foundry::edit::{Op, Session, Vertex, VertexSet};
use lyceum_foundry::heightmap::{Heightmap, Range};

use crate::common::{Fixture, HOME};

fn open(f: &Fixture, world: &Path) -> Session {
    let mut s = Session::open(world, &f.dats(), None).unwrap();
    s.set_today("2026-10-18 00:00:00");
    s
}

/// Every vertex of HOME, west to east and south to north.
fn vertices(s: &Session) -> Vec<Option<Vertex>> {
    (8..=16)
        .flat_map(|gx| (8..=16).map(move |gy| (gx, gy)))
        .map(|(gx, gy)| s.vertex(gx, gy))
        .collect()
}

/// A patch of HOME given heights and terrain types, so the images have something to carry.
fn shape(s: &mut Session) {
    let mut sets = Vec::new();
    for gx in 9..=15u32 {
        for gy in 9..=15u32 {
            let set = |field, value| VertexSet {
                gx,
                gy,
                field,
                value,
            };
            sets.push(set(Field::Height, u16::try_from(gx * 7 + gy * 3).unwrap()));
            sets.push(set(Field::Terrain, u16::try_from((gx + gy) % 32).unwrap()));
        }
    }
    s.apply(&Op::SetVertices(sets)).unwrap();
}

/// The images exported from a range read back as the same land: no vertex changes, no step is
/// made, and exporting again gives the same pixels.
#[test]
fn an_exported_heightmap_imported_again_leaves_every_vertex_as_it_was() {
    let f = Fixture::new("heightmap-round-trip");
    let world = f.world();
    let mut s = open(&f, &world);
    shape(&mut s);
    let range = Range::new(HOME, HOME);
    let map = Heightmap::export(&s, range);
    assert_eq!(
        (map.width, map.height),
        (9, 9),
        "a vertex a pixel, edges included"
    );
    let (heights, terrain) = (map.heights_png().unwrap(), map.terrain_png(&[]).unwrap());
    let before = vertices(&s);
    let steps = s.history().0;
    s.import_heightmap(range, &heights, Some(&terrain), true)
        .unwrap();
    assert_eq!(vertices(&s), before);
    assert_eq!(s.history().0, steps, "nothing changed, so no step");
    assert_eq!(Heightmap::export(&s, range), map);
}

/// The pixel at the top left is the range's north-west vertex, and a pixel to the right is a
/// vertex to the east.
#[test]
fn a_heightmaps_top_row_is_the_north_edge_and_its_left_column_the_west() {
    let f = Fixture::new("heightmap-orientation");
    let world = f.world();
    let mut s = open(&f, &world);
    shape(&mut s);
    let map = Heightmap::export(&s, Range::new(HOME, HOME));
    let at = |px: usize, py: usize| map.heights[py * 9 + px];
    // Pixel (1, 1) is vertex (9, 15); pixel (2, 7) is vertex (10, 9).
    assert_eq!(at(1, 1), s.vertex(9, 15).unwrap().height);
    assert_eq!(at(2, 7), s.vertex(10, 9).unwrap().height);
    assert_eq!(map.terrain[9 + 1], 24);
}

/// Painted images change the land in one step the history calls a heightmap import: each vertex
/// the images change takes its new height and type, and undo puts every one back.
#[test]
fn an_edited_heightmap_sets_the_vertices_it_changes_in_one_step() {
    let f = Fixture::new("heightmap-edit");
    let world = f.world();
    let mut s = open(&f, &world);
    shape(&mut s);
    let range = Range::new(HOME, HOME);
    let mut map = Heightmap::export(&s, range);
    let before = vertices(&s);
    // Raise vertex (12, 12), pixel (4, 4), and give vertex (13, 10), pixel (5, 6), type 30.
    map.heights[4 * 9 + 4] = 250;
    map.terrain[6 * 9 + 5] = 30;
    let steps = s.history().0;
    s.import_heightmap(
        range,
        &map.heights_png().unwrap(),
        Some(&map.terrain_png(&[]).unwrap()),
        true,
    )
    .unwrap();
    assert_eq!(s.history().0, steps + 1, "one step");
    let (done, _) = s.history_steps();
    let last = done.last().unwrap();
    assert_eq!(
        (last.label.as_str(), last.detail.as_str()),
        ("heightmap", "0101")
    );
    assert_eq!(s.vertex(12, 12).unwrap().height, 250);
    assert_eq!(s.vertex(13, 10).unwrap().terrain, 30);
    let changed = vertices(&s)
        .iter()
        .zip(&before)
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(changed, 2, "only the two painted vertices");
    s.undo().unwrap();
    assert_eq!(vertices(&s), before);
}

/// Without a terrain image the types stay as they are; an image of the wrong size, a color in
/// the heights or a type past 31 is refused and changes nothing.
#[test]
fn a_heightmap_import_refuses_images_it_cannot_read_as_the_range() {
    let f = Fixture::new("heightmap-refused");
    let world = f.world();
    let mut s = open(&f, &world);
    shape(&mut s);
    let range = Range::new(HOME, HOME);
    let map = Heightmap::export(&s, range);
    let before = vertices(&s);
    let steps = s.history().0;
    let encode = |w: u32, h: u32, color: png::ColorType, data: &[u8]| {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(color);
        e.set_depth(png::BitDepth::Eight);
        if color == png::ColorType::Indexed {
            e.set_palette(vec![0; 256 * 3]);
        }
        let mut w = e.write_header().unwrap();
        w.write_image_data(data).unwrap();
        w.finish().unwrap();
        out
    };
    let refused = |s: &mut Session, heights: &[u8], terrain: Option<&[u8]>| {
        s.import_heightmap(range, heights, terrain, true)
            .unwrap_err()
            .to_string()
    };
    let small = encode(8, 9, png::ColorType::Grayscale, &[0; 72]);
    assert!(refused(&mut s, &small, None).contains("8 by 9"));
    let mut rgb = vec![0; 81 * 3];
    rgb[1] = 9;
    let rgb = encode(9, 9, png::ColorType::Rgb, &rgb);
    assert!(refused(&mut s, &rgb, None).contains("color at (0, 0)"));
    let mut types = map.terrain.clone();
    types[0] = 40;
    let types = encode(9, 9, png::ColorType::Indexed, &types);
    let heights = map.heights_png().unwrap();
    assert!(refused(&mut s, &heights, Some(&types)).contains("40"));
    assert_eq!(vertices(&s), before);
    assert_eq!(s.history().0, steps);
    // Heights alone: every type stays, even where the heights change.
    let mut flat = map.clone();
    flat.heights.fill(5);
    s.import_heightmap(range, &flat.heights_png().unwrap(), None, true)
        .unwrap();
    assert_eq!(s.vertex(12, 12).unwrap().height, 5);
    for (a, b) in vertices(&s).iter().zip(&before) {
        assert_eq!(a.as_ref().map(|v| v.terrain), b.as_ref().map(|v| v.terrain));
    }
}
