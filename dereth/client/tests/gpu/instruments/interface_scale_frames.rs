//! Frames of the fixed, the modern and the classic interfaces at each interface scale on a 3840 by
//! 2160 display, through the client's own presentation on a hardware
//! device: the played-in character of [`crate::common::fixed_scene`] in the world, with the
//! inventory opened by a click at the button's place in the window.
//!
//! Each frame is written to `DERETH_TEST_INTERFACE_SCALE_SHOTS` (default: `interface-scale/` in
//! cargo's scratch folder for integration tests) as `<percent>-<interface>-<screen>.png`. They
//! are pictures to look at; what they assert is that the click reached the button and the size
//! the interface is laid out at.

#![cfg(gpu)]

use super::options_shots::{frames, shoot_into};
use crate::common::{client_dir, fixed_scene, gpu_lock};

use dereth_client::app::App;
use dereth_client_contract::options::interface::{Interface, INTERFACE};
use dereth_client_contract::options::interface_scale::{self, INTERFACE_SCALE};
use dereth_client_contract::options::store;
use dereth_client_contract::PrefValue;
use dereth_client_runtime::present::Presentation;
use dereth_input::host::HostEvent;
use dereth_input::keys::MouseButton;
use dereth_ui_screens::screens::gameplay::{window, GamePlayScreen};

const SIZE: (u32, u32) = (3840, 2160);
const PERCENTS: [i32; 3] = [100, 200, 300];

/// Choose the interface scale, as the options page does.
fn scale(percent: i32) {
    store::set_value(INTERFACE_SCALE, PrefValue::Int(percent));
    assert_eq!(interface_scale::chosen() * 100, percent.unsigned_abs());
}

fn out_dir() -> std::path::PathBuf {
    std::env::var_os("DERETH_TEST_INTERFACE_SCALE_SHOTS").map_or_else(
        || std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("interface-scale"),
        std::path::PathBuf::from,
    )
}

fn choose(app: &mut App, interface: Interface) {
    store::set_value(INTERFACE, PrefValue::Int(interface.value()));
    for _ in 0..600 {
        app.frame();
        if app.shown_interface() == interface {
            break;
        }
    }
    assert_eq!(app.shown_interface(), interface);
    frames(app, 30);
}

/// Whether `id` shows on the game screen, and the middle of its box as the interface lays it out.
fn place(app: &mut App, id: dereth_ui::ElementId) -> (bool, (f64, f64)) {
    let shell = app.ui_mut().expect("a UI shell");
    let screen = shell.flow.current_mut().expect("a current screen");
    let any: &mut dyn std::any::Any = &mut **screen;
    let root = any
        .downcast_mut::<GamePlayScreen>()
        .expect("the gameplay screen is current")
        .root()
        .expect("the screen's root");
    let h = shell
        .ui
        .get_child_recursive(root, id)
        .expect("the element is on the screen");
    let b = shell.ui.screen_box(h);
    let mid = |a: i32, b: i32| f64::from(a + b + 1) / 2.0;
    (shell.ui.is_visible(h), (mid(b.x0, b.x1), mid(b.y0, b.y1)))
}

/// A left click at `at` in the window's own pixels, through the window's events.
fn click(app: &mut App, at: (f64, f64)) {
    app.queue_window_event(HostEvent::CursorMoved { x: at.0, y: at.1 });
    app.frame();
    for pressed in [true, false] {
        app.queue_window_event(HostEvent::MouseInput {
            button: MouseButton::Left,
            pressed,
        });
        app.frame();
    }
    frames(app, 20);
}

fn click_the_inventory_button(app: &mut App) {
    let (_, at) = place(app, dereth_ui_screens::toolbar::INVENTORY_BUTTON);
    let by = app.renderer_mut().pointer_scale();
    click(app, (at.0 * by.0, at.1 * by.1));
}

#[test]
#[ignore = "instrument: writes PNGs; run with DERETH_TEST_INTERFACE_SCALE_SHOTS set and --ignored"]
fn draw_the_fixed_size_interfaces_larger() {
    let _gpu = gpu_lock();
    for percent in PERCENTS {
        let mut cfg = fixed_scene::config(SIZE, client_dir());
        cfg.classic_dat_dir = dereth_dat::testing::classic_dat_dir();
        let mut app =
            App::new(cfg).unwrap_or_else(|e| panic!("a headless App on a GPU device: {e:?}"));
        fixed_scene::show(&mut app, &mut |app, name| {
            let shoot = |app: &mut App, name: &str| {
                shoot_into(app, &out_dir(), &format!("{percent}-{name}"));
            };
            match name {
                "world" => {
                    scale(percent);
                    frames(app, 2);
                    eprintln!("{percent}%: laid out at {:?}", app.renderer_mut().size());
                    for (interface, name) in
                        [(Interface::Modern, "modern"), (Interface::Fixed, "fixed")]
                    {
                        choose(app, interface);
                        shoot(app, &format!("{name}-world"));
                        click_the_inventory_button(app);
                        assert!(place(app, window::INVENTORY_PAGE).0, "the click opened it");
                        shoot(app, &format!("{name}-inventory"));
                        click_the_inventory_button(app);
                    }
                    choose(app, Interface::Classic);
                    shoot(app, "classic-world");
                    choose(app, Interface::Fixed);
                }
                "examine-creature" | "options" => shoot(app, &format!("fixed-{name}")),
                _ => {}
            }
        });
    }
}

/// Character select as the player's own profile opens it (`[Display] Resolution=3840x2160`): the
/// window held at the screen's own 800 by 600, drawn at the scale, and then the world's window at
/// the resolution's size.
#[test]
#[ignore = "instrument: writes PNGs; run with DERETH_TEST_INTERFACE_SCALE_SHOTS set and --ignored"]
fn draw_character_select_larger() {
    use dereth_ui::framework::mode;
    let _gpu = gpu_lock();
    for percent in PERCENTS {
        let mut cfg = fixed_scene::config(SIZE, client_dir());
        cfg.classic_dat_dir = dereth_dat::testing::classic_dat_dir();
        cfg.display.resolution = (SIZE.0 << 16) | SIZE.1;
        let mut app =
            App::new(cfg).unwrap_or_else(|e| panic!("a headless App on a GPU device: {e:?}"));
        app.start_shell().expect("the UI shell starts");
        scale(percent);
        app.load_first_pixel_scene().expect("the first scene loads");
        let host = app.probe_mut().host_state_mut();
        host.character_set = Some(dereth_ui::persist::CharacterSet {
            set: ["+Aldis", "+Aldwyne", "+Alba"]
                .iter()
                .zip(0x5000_0001..)
                .map(|(name, id)| dereth_ui::persist::CharacterIdentity {
                    id: dereth_primitives::ObjectId(id),
                    name: (*name).to_string(),
                    seconds_grace_period: 0,
                })
                .collect(),
            num_allowed_characters: 11,
            account: "account".into(),
            ..dereth_ui::persist::CharacterSet::default()
        });
        host.received_set = true;
        host.world_name = Some("A World".into());
        app.queue_ui_mode(mode::CHARACTER_MANAGEMENT);
        frames(&mut app, 30);
        let sizes = |app: &mut App| {
            let r = app.renderer_mut();
            (r.window_extent(), r.size())
        };
        eprintln!("{percent}%: character select {:?}", sizes(&mut app));
        assert_eq!(sizes(&mut app).1, (800, 600), "laid out at its own size");
        shoot_into(&mut app, &out_dir(), &format!("{percent}-modern-select"));
        choose(&mut app, Interface::Classic);
        shoot_into(&mut app, &out_dir(), &format!("{percent}-classic-select"));
        choose(&mut app, Interface::Modern);
        app.queue_ui_mode(mode::GAME_PLAY);
        frames(&mut app, 4);
        eprintln!("{percent}%: the world {:?}", sizes(&mut app));
        assert_eq!(
            sizes(&mut app).0,
            SIZE,
            "the world's window is the resolution's"
        );
    }
}

/// The modern interface of a character who has saved no window's place, in the world, with the
/// remaster off and on.
#[test]
#[ignore = "instrument: writes PNGs; run with DERETH_TEST_INTERFACE_SCALE_SHOTS set and --ignored"]
fn draw_a_new_character_s_modern_interface_larger() {
    use crate::common::logged_in::{bare_player, log_in};
    use dereth_client_runtime::scene::SceneConfig;
    let _gpu = gpu_lock();
    for percent in PERCENTS {
        for remaster in [false, true] {
            let mut cfg = fixed_scene::config(SIZE, client_dir());
            if remaster {
                cfg.renderer = Some(dereth_client_contract::RendererChoice::Vulkan);
                cfg.render.fidelity =
                    dereth_client_runtime::render_prefs::FidelityPreferences::parse_switch(
                        super::remaster_look_frames::EVERY_BOX,
                    )
                    .expect("the boxes read");
            }
            let render = cfg.render;
            let mut app =
                App::new(cfg).unwrap_or_else(|e| panic!("a headless App on a GPU device: {e:?}"));
            app.start_shell().expect("the UI shell starts");
            scale(percent);
            store::set_value(INTERFACE, PrefValue::Int(Interface::Modern.value()));
            let scene = SceneConfig {
                character: true,
                land_radius: 3,
                scenery_radius: 1,
                time_of_day: Some(0.5),
                render,
                ..SceneConfig::default()
            };
            let _peer = log_in(
                &mut app,
                bare_player(),
                &dereth_protocol::login::LoginPlayerDescription::default(),
                scene,
                |_| (),
            );
            frames(&mut app, 600);
            assert_eq!(app.shown_interface(), Interface::Modern);
            let look = if remaster { "remaster" } else { "new" };
            shoot_into(&mut app, &out_dir(), &format!("{percent}-modern-{look}"));
        }
    }
}
