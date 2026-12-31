//! The interface drawn larger than its own size, pixel by pixel: at 100% every interface's frame
//! is the frame of a client that has never been at another scale, and at 200% the world between
//! the windows keeps the pixels it has at 100% while the interface's own are two by two.
//! Fixture: a new character standing at Holtburg at noon on a display of 2560 by 1440, twice
//! over: one client that keeps 100%, and one that goes to 200% and back.

use crate::common::{client_dir, fixed_scene, gpu_lock, logged_in};

use dereth_client::app::App;
use dereth_client_contract::options::interface::{Interface, INTERFACE};
use dereth_client_contract::options::interface_scale::INTERFACE_SCALE;
use dereth_client_contract::options::store;
use dereth_client_contract::PrefValue;
use dereth_client_runtime::present::Presentation;
use dereth_client_runtime::scene::SceneConfig;

const SIZE: (u32, u32) = (2560, 1440);
/// The frames an interface is given to come up in: a fixed number, so both clients' worlds are
/// at the same moment.
const SETTLE: usize = 240;

/// A frame as it is on the screen, four bytes to a pixel.
type Frame = Vec<u8>;

fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.frame();
    }
}

fn shot(app: &mut App) -> Frame {
    let (w, h, bgra) = app
        .renderer_mut()
        .capture_bgra()
        .expect("the frame reads back");
    assert_eq!((w, h), SIZE);
    bgra
}

/// Each interface's frame in the middle of its turn, at `percent`, and at the end, at 100%.
fn turns(percent: i32) -> Vec<(Interface, Frame, Frame)> {
    let mut cfg = fixed_scene::config(SIZE, client_dir());
    if let Some(why) = dereth_dat::testing::classic_shortfall() {
        panic!("the classic interface's files are part of this test's fixture: {why}");
    }
    cfg.classic_dat_dir = dereth_dat::testing::classic_dat_dir();
    let mut app = App::new(cfg).unwrap_or_else(|e| panic!("a headless App on a device: {e:?}"));
    app.start_shell().expect("the UI shell starts");
    store::set_value(INTERFACE, PrefValue::Int(Interface::Modern.value()));
    let scene = SceneConfig {
        character: true,
        land_radius: 1,
        scenery_radius: 1,
        time_of_day: Some(0.5),
        ..SceneConfig::default()
    };
    let _peer = logged_in::log_in(
        &mut app,
        logged_in::bare_player(),
        &dereth_protocol::login::LoginPlayerDescription::default(),
        scene,
        |_| (),
    );
    let scale = |app: &mut App, percent: i32| {
        store::set_value(INTERFACE_SCALE, PrefValue::Int(percent));
        frames(app, 20);
        let step = u32::try_from(percent / 100).expect("a step");
        let laid_out = (SIZE.0 / step, SIZE.1 / step);
        assert_eq!(app.renderer_mut().size(), laid_out, "{percent}%");
    };
    [Interface::Modern, Interface::Fixed, Interface::Classic]
        .into_iter()
        .map(|interface| {
            store::set_value(INTERFACE, PrefValue::Int(interface.value()));
            frames(&mut app, SETTLE);
            assert_eq!(app.shown_interface(), interface);
            scale(&mut app, percent);
            let middle = shot(&mut app);
            scale(&mut app, 100);
            (interface, middle, shot(&mut app))
        })
        .collect()
}

/// The pixels in which two frames differ, in columns `x` of rows `y`: how many, and the box
/// around them.
fn differing(
    a: &Frame,
    b: &Frame,
    x: std::ops::Range<u32>,
    y: std::ops::Range<u32>,
) -> Option<(usize, dereth_ui::Box2D)> {
    let mut found: Option<(usize, dereth_ui::Box2D)> = None;
    for y in y {
        for x in x.clone() {
            let i = ((y * SIZE.0 + x) * 4) as usize;
            if a[i..i + 4] == b[i..i + 4] {
                continue;
            }
            #[allow(clippy::cast_possible_wrap)]
            let (x, y) = (x as i32, y as i32);
            let (n, all) = found.get_or_insert((0, dereth_ui::Box2D::new(x, y, x, y)));
            *n += 1;
            *all =
                dereth_ui::Box2D::new(all.x0.min(x), all.y0.min(y), all.x1.max(x), all.y1.max(y));
        }
    }
    found
}

/// Behaviour: window.interface-scale.at-its-own-size-every-interface-is-drawn-as-it-was
/// Behaviour: window.interface-scale.a-choice-applies-at-once-and-the-world-keeps-its-pixels
#[test]
fn at_100_percent_every_frame_is_as_it_was_and_at_200_the_world_keeps_its_own_pixels() {
    let _gpu = gpu_lock();
    let own = turns(100);
    let there_and_back = turns(200);
    for ((interface, own_middle, own_end), (_, larger, back)) in own.iter().zip(&there_and_back) {
        assert_eq!(
            differing(own_end, back, 0..SIZE.0, 0..SIZE.1),
            None,
            "{interface:?} at 100% again"
        );
        assert!(
            differing(own_middle, larger, 0..SIZE.0, 0..SIZE.1).is_some_and(|(n, _)| n > 10_000),
            "{interface:?} is drawn larger at 200%"
        );
    }

    // The modern interface's windows are at the edges, and the world is the whole window's: what
    // is between them is the world alone, at either scale.
    let (_, own, _) = &own[0];
    let (_, larger, _) = &there_and_back[0];
    let (x, y) = (900..1660, 216..640);
    let colors: std::collections::HashSet<_> = y
        .clone()
        .flat_map(|y| {
            let at = |x: u32| ((y * SIZE.0 + x) * 4) as usize;
            own[at(x.start)..at(x.end)].as_chunks::<4>().0
        })
        .collect();
    assert!(colors.len() > 500, "the world shows there");
    assert_eq!(differing(own, larger, x, y), None, "the world at 200%");

    // The interface's own pixels are two by two: the fixed panels' toolbar, which has no world
    // behind it.
    let (_, larger, _) = &there_and_back[1];
    let (x, y) = (SIZE.0 - 600..SIZE.0, SIZE.1 - 180..SIZE.1);
    for y in y.step_by(2) {
        for x in x.clone().step_by(2) {
            let at = |x: u32, y: u32| {
                let i = ((y * SIZE.0 + x) * 4) as usize;
                [larger[i], larger[i + 1], larger[i + 2]]
            };
            let one = at(x, y);
            for (dx, dy) in [(1, 0), (0, 1), (1, 1)] {
                assert_eq!(at(x + dx, y + dy), one, "at ({x}, {y})");
            }
        }
    }
}
