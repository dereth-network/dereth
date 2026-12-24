//! Frames of the modern and the classic interfaces' Client Options pages, drawn through the
//! client's own presentation on a hardware device, in the world at Holtburg after a login by a
//! socket-free peer: the modern page scrolled to its last heading and to its end, and the classic
//! page whole, in a window tall enough for all of it with the interface stretched. In a build with the remaster the last heading is the remaster's, and NVIDIA's
//! DLSS is named under it as a client that carries the library names it.
//!
//! Each frame is written to `DERETH_TEST_OPTIONS_SHOTS` (default: `options/` in cargo's scratch
//! folder for integration tests) as `modern.png`, `modern-end.png` and `classic.png`. They assert nothing; the
//! claims are the pages' own tests.

#![cfg(gpu)]

use crate::common::logged_in::{bare_player, log_in};
use crate::common::{client_dir, gpu_lock};

use dereth_client::app::App;
use dereth_client_contract::options::interface::{Interface, INTERFACE};
use dereth_client_contract::options::{classic, remaster, store};
use dereth_client_contract::PrefValue;
use dereth_client_runtime::config::Config;
use dereth_client_runtime::scene::SceneConfig;
use dereth_protocol::login::LoginPlayerDescription;
use dereth_ui_screens::screens::gameplay::GamePlayScreen;

/// The input action that opens the Client Options page on either interface.
const TOGGLE_CONFIG_OPTIONS_PANEL: u32 = 0x1000_001D;

fn out_dir() -> std::path::PathBuf {
    std::env::var_os("DERETH_TEST_OPTIONS_SHOTS").map_or_else(
        || std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("options"),
        std::path::PathBuf::from,
    )
}

/// The frame as the device drew it, written as `<name>.png`.
fn shoot(app: &mut App, name: &str) {
    shoot_into(app, &out_dir(), name);
}

/// [`shoot`], into `dir`.
pub(super) fn shoot_into(app: &mut App, dir: &std::path::Path, name: &str) {
    let (w, h, bgra) = app
        .renderer_mut()
        .capture_bgra()
        .expect("the frame reads back");
    let rgba: Vec<u8> = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[2], p[1], p[0], 255])
        .collect();
    std::fs::create_dir_all(dir).expect("the output folder");
    let path = dir.join(format!("{name}.png"));
    let file = std::fs::File::create(&path).expect("png file");
    let mut png = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()
        .expect("png header")
        .write_image_data(&rgba)
        .expect("png pixels");
    eprintln!("wrote {}", path.display());
}

/// A headless `App` on the retail dats on a display `size` pixels across and down, in the world
/// at Holtburg, whose client carries NVIDIA's DLSS library and no art pack; the older portal
/// beside the dats when `classic`.
fn in_the_world_at(size: (u32, u32), classic: bool) -> App {
    in_the_world_with(size, classic, |_| ())
}

/// [`in_the_world_at`], with `before` done to the client just before the game screen is built.
pub(super) fn in_the_world_with(
    (width, height): (u32, u32),
    classic: bool,
    before: impl FnOnce(&mut App),
) -> App {
    let classic_dat_dir = classic.then(|| {
        if let Some(why) = dereth_dat::testing::classic_shortfall() {
            panic!("the classic interface's files are this instrument's fixture: {why}");
        }
        dereth_dat::testing::classic_dat_dir().unwrap_or_default()
    });
    let mut app = App::new(Config {
        headless: true,
        sound: false,
        ui: true,
        dat_dir: client_dir(),
        classic_dat_dir,
        width,
        height,
        preferences_file: std::env::temp_dir().join("dereth-options-shots-not-created/prefs.ini"),
        ..Config::default()
    })
    .unwrap_or_else(|e| panic!("a headless App on a GPU device: {e:?}"));
    remaster::set_carried(remaster::Carried {
        dlss: true,
        art_pack: false,
        art_pack_elsewhere: false,
    });
    app.start_shell()
        .unwrap_or_else(|e| panic!("the UI shell starts: {e:?}"));
    let scene = SceneConfig {
        character: true,
        land_radius: 1,
        scenery_radius: 0,
        cell_statics: false,
        mesh_collision: false,
        particles: false,
        time_of_day: Some(0.5),
        ..SceneConfig::default()
    };
    log_in(
        &mut app,
        bare_player(),
        &LoginPlayerDescription::default(),
        scene,
        before,
    );
    app
}

pub(super) fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.frame();
    }
}

#[test]
#[ignore = "instrument: writes PNGs; run with DERETH_TEST_OPTIONS_SHOTS set and --ignored"]
fn draw_the_client_options_pages_of_the_modern_and_classic_interfaces() {
    let _gpu = gpu_lock();

    // The modern page, opened as its key opens it, scrolled to the end and then back to its last
    // heading, so the heading stands at the top of the list.
    let mut app = in_the_world_at((1024, 768), false);
    app.ui_mut()
        .expect("a UI shell")
        .ui
        .dispatch_input_action(TOGGLE_CONFIG_OPTIONS_PANEL);
    frames(&mut app, 4);
    {
        let shell = app.ui_mut().expect("a UI shell");
        let screen = shell.flow.current_mut().expect("a current screen");
        let any: &mut dyn std::any::Any = &mut **screen;
        let s = any
            .downcast_mut::<GamePlayScreen>()
            .expect("the gameplay screen is current");
        let ui = &mut shell.ui;
        let headings = s.config_page.headers;
        let list = s.config_page.option_box.as_mut().expect("the option box");
        let last = list.items.len() - 1;
        // The last heading: the last row that is a bare text row and a heading, counted down
        // from the page's own number of them.
        let heading = list
            .items
            .iter()
            .enumerate()
            .filter(|(_, h)| {
                ui.node(**h).is_some_and(|n| {
                    n.element_id() == dereth_ui::ElementId(0x1000_0216)
                        && ui.children(**h).is_empty()
                })
            })
            .map(|(i, _)| i)
            .nth(headings - 1)
            .unwrap_or(last);
        list.scroll_to_view(ui, last);
        list.scroll_to_view(ui, heading);
    }
    frames(&mut app, 4);
    shoot(&mut app, "modern");
    {
        let shell = app.ui_mut().expect("a UI shell");
        let screen = shell.flow.current_mut().expect("a current screen");
        let any: &mut dyn std::any::Any = &mut **screen;
        let s = any
            .downcast_mut::<GamePlayScreen>()
            .expect("the gameplay screen is current");
        let list = s.config_page.option_box.as_mut().expect("the option box");
        let last = list.items.len() - 1;
        list.scroll_to_view(&mut shell.ui, last);
    }
    frames(&mut app, 4);
    shoot(&mut app, "modern-end");
    drop(app);

    // The classic page, whole: the interface stretched down a tall window, the page opened as its
    // key opens it.
    let mut app = in_the_world_at((1024, 2200), true);
    store::set_value(INTERFACE, PrefValue::Int(Interface::Classic.value()));
    for _ in 0..600 {
        app.frame();
        if app.shown_interface() == Interface::Classic {
            break;
        }
    }
    assert_eq!(app.shown_interface(), Interface::Classic);
    store::set_value(classic::STRETCH_UI, PrefValue::Bool(true));
    frames(&mut app, 4);
    app.classic_ui_mut()
        .expect("the classic interface")
        .dispatch_input_action(TOGGLE_CONFIG_OPTIONS_PANEL);
    frames(&mut app, 8);
    shoot(&mut app, "classic");
    remaster::set_carried(remaster::Carried::default());
}
