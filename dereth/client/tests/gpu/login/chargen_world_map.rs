//! The town page of a world that brings its own map picture: the picture the map pages draw is on
//! the page in place of the map of the four towns, cropped to the world's land when it has a sea
//! about it, and each of the world's two starts has its pin where the map pages would mark it.
//! Fixture: an offline headless `App` on the retail dats, on the char-gen wizard, given tables of
//! two starting areas and marked as bringing its own map picture, so the retail map pages' picture
//! stands in for the world's own. With `DERETH_TEST_MAP_OVERLAY` naming a world's overlay folder,
//! the world is that overlay over the retail dats and its own picture, cropped to its land, is the
//! one drawn; the two starts are places on the land of Asheron's Call 2's world. The frame is
//! written to `DERETH_TEST_CHARGEN_SHOTS` (default: `chargen-world-map/` in cargo's scratch folder
//! for integration tests) as `town-page.png`.

#![cfg(gpu)]

use crate::common::{client_dir, gpu_lock};

use std::rc::Rc;

use dereth_assets::tables::StarterArea;
use dereth_client::app::App;
use dereth_client_runtime::config::Config;
use dereth_primitives::{CellId, Frame, Position, Quat, Vec3};
use dereth_ui::framework::mode;
use dereth_ui::{Box2D, ElemHandle, ElementId};
use dereth_ui_screens::screens::chargen::{
    self, town_page, CharGenScreen, CharGenTables, EcgProgress,
};

/// The first world start's pin; the rest follow it.
const FIRST_PIN: u32 = 0x7F01_0000;

fn out_dir() -> std::path::PathBuf {
    std::env::var_os("DERETH_TEST_CHARGEN_SHOTS").map_or_else(
        || std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("chargen-world-map"),
        std::path::PathBuf::from,
    )
}

fn root_of(app: &App) -> ElemHandle {
    app.ui()
        .expect("shell")
        .flow
        .current()
        .expect("a screen")
        .roots()[0]
}

fn find(app: &App, id: ElementId) -> ElemHandle {
    app.ui()
        .expect("shell")
        .ui
        .get_child_recursive(root_of(app), id)
        .unwrap_or_else(|| panic!("{id:?} is on the creation screen"))
}

fn click(app: &mut App, id: ElementId) {
    let h = find(app, id);
    app.ui_mut().expect("shell").ui.broadcast_element_message(
        h,
        dereth_ui::msg::element::id::BUTTON_CLICKED,
        7,
        0,
    );
    app.frame();
}

fn wizard(app: &mut App) -> &mut CharGenScreen {
    let shell = app.ui_mut().expect("shell");
    let s = shell.flow.current_mut().expect("a screen is up");
    let any: &mut dyn std::any::Any = &mut **s;
    any.downcast_mut::<CharGenScreen>().expect("the wizard")
}

fn screen_box(app: &App, id: ElementId) -> Box2D {
    let h = find(app, id);
    app.ui().expect("shell").ui.screen_box(h)
}

/// The frame's pixels inside `b`, BGRA.
fn pixels_in(frame: &(u32, u32, Vec<u8>), b: Box2D) -> Vec<[u8; 4]> {
    let (w, h, px) = frame;
    let mut out = Vec::new();
    for y in b.y0.max(0)..=b.y1.min(*h as i32 - 1) {
        for x in b.x0.max(0)..=b.x1.min(*w as i32 - 1) {
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            out.push([px[i], px[i + 1], px[i + 2], px[i + 3]]);
        }
    }
    out
}

fn write_png(frame: &(u32, u32, Vec<u8>), name: &str) {
    let (w, h, bgra) = frame;
    let rgba: Vec<u8> = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[2], p[1], p[0], 255])
        .collect();
    let dir = out_dir();
    std::fs::create_dir_all(&dir).expect("the output folder");
    let path = dir.join(name);
    let file = std::fs::File::create(&path).expect("png file");
    let mut png = png::Encoder::new(std::io::BufWriter::new(file), *w, *h);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()
        .expect("png header")
        .write_image_data(&rgba)
        .expect("png pixels");
    eprintln!("wrote {}", path.display());
}

/// Behaviour: chargen.town.a-worlds-own-starts-are-pinned-by-name-where-they-lie
#[test]
fn a_world_with_its_own_map_picture_draws_it_on_the_town_page_with_a_pin_for_each_start() {
    let _gpu = gpu_lock();
    assert!(
        dereth_dat::testing::have_dats(),
        "the retail dats are required at {} -- set DERETH_TEST_DAT_DIR",
        client_dir().display()
    );
    let overlay = std::env::var_os("DERETH_TEST_MAP_OVERLAY").map(std::path::PathBuf::from);
    let mut app = App::new(Config {
        headless: true,
        sound: false,
        ui: true,
        width: 800,
        height: 600,
        dat_dir: client_dir(),
        overlay_dat_dir: overlay.clone(),
        preferences_file: std::env::temp_dir()
            .join("dereth-chargen-world-map-not-created/prefs.ini"),
        ..Config::default()
    })
    .expect("the application comes up");
    app.start_shell().expect("the UI comes up");
    app.queue_ui_mode(mode::CHAR_GEN);
    for _ in 0..8 {
        app.frame();
    }
    // The retail page first, for the map it draws; a world's overlay already has its own.
    let retail = overlay.is_none().then(|| {
        click(
            &mut app,
            EcgProgress::Town.select_button().expect("the town tab"),
        );
        app.frame();
        app.renderer_mut()
            .capture_bgra()
            .expect("the frame captures")
    });

    // The world's tables: two starts of its own, and its own map picture.
    let shipped = wizard(&mut app)
        .tables
        .clone()
        .expect("the creation tables");
    assert_eq!(
        shipped.own_map_picture,
        overlay.is_some(),
        "the retail files bring no map picture of their own"
    );
    assert_eq!(
        shipped.own_map_crop.is_some(),
        overlay.is_some(),
        "a world's land with a sea about it is cropped to"
    );
    let at = |cell: u32, x: f32, y: f32| {
        Position::new(
            CellId(cell),
            Frame::new(Vec3::new(x, y, 15.0), Quat::IDENTITY),
        )
    };
    let starts = [
        ("Eastwatch", at(0xB76E_0021, 84.0, 132.0)),
        ("Yaraq", at(0x7D64_000D, 36.0, 108.0)),
    ];
    let mut chargen = shipped.chargen.clone();
    chargen.starter_areas = starts
        .iter()
        .map(|(name, p)| StarterArea {
            name: format!("{name} Fields"),
            locations: vec![*p],
        })
        .collect();
    for h in chargen.heritage_groups.values_mut() {
        h.primary_start_areas = vec![0];
        h.secondary_start_areas = vec![1];
    }
    let tables = Rc::new(CharGenTables {
        world: Rc::new(dereth_chargen::CreationTables {
            chargen,
            skills: shipped.skills.clone(),
            clothing: shipped.clothing.clone(),
        }),
        color_wheel_art: shipped.color_wheel_art,
        colors: shipped.colors.clone(),
        texts: shipped.texts.clone(),
        own_map_picture: true,
        own_map_crop: shipped.own_map_crop,
    });
    wizard(&mut app).set_tables(tables);
    for _ in 0..2 {
        app.frame();
    }
    click(
        &mut app,
        EcgProgress::Hertage
            .select_button()
            .expect("the heritage tab"),
    );
    click(
        &mut app,
        EcgProgress::Town.select_button().expect("the town tab"),
    );
    click(&mut app, ElementId(FIRST_PIN));
    for _ in 0..2 {
        app.frame();
    }
    let own = app
        .renderer_mut()
        .capture_bgra()
        .expect("the frame captures");
    write_png(&own, "town-page.png");
    let map = screen_box(&app, town_page::MAP_PICTURE);

    // The map is another picture: a good part of its pixels changed.
    if let Some(retail) = &retail {
        let (before, after) = (pixels_in(retail, map), pixels_in(&own, map));
        let changed = before
            .iter()
            .zip(&after)
            .filter(|(a, b)| a[..3].iter().zip(&b[..3]).any(|(x, y)| x.abs_diff(*y) > 24))
            .count();
        eprintln!("{changed} of {} map pixels changed", after.len());
        assert!(
            changed * 4 > after.len(),
            "{changed} of {} map pixels changed",
            after.len()
        );
    }
    // Each start has its pin, drawn where the map pages mark it, and the first is chosen.
    for (index, (name, p)) in starts.iter().enumerate() {
        let id = ElementId(FIRST_PIN + u32::try_from(index).expect("a start's index"));
        let dot = screen_box(&app, id);
        let (x, y) = town_page::on_own_map(
            map,
            shipped.own_map_crop,
            town_page::map_coordinates(p.cell.0, p.frame.origin.x, p.frame.origin.y),
        );
        assert!(
            dot.x0 <= x && x <= dot.x1 && dot.y0 <= y && y <= dot.y1,
            "{name}: its dot {dot:?} is not on its mark ({x}, {y})"
        );
        assert!(
            map.x0 <= x && x <= map.x1 && map.y0 <= y && y <= map.y1,
            "{name}: its mark ({x}, {y}) is off the map {map:?}"
        );
    }
    assert_eq!(wizard(&mut app).state.start_area, 0);
    // The four towns' pins are not on the world's picture.
    for (id, _) in chargen::TOWN_BUTTONS {
        let h = find(&app, id);
        assert!(
            !app.ui()
                .expect("shell")
                .ui
                .node(h)
                .expect("a live node")
                .region
                .flags
                .visible,
            "{id:?}"
        );
    }
}
