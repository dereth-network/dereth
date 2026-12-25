//! The classic interface's view follows the player's Field of View: at the slider's default it is
//! 90 degrees across, elsewhere in proportion up and down, the same on every frame, and the saved
//! setting is only ever changed by the player.
//!
//! The angle read here is the one the scene is drawn with: the field of view the scene holds, over
//! the shape of the view the interface leaves for it.

use super::*;
use dereth_classic_ui::panels::ControlEvent;
use dereth_client_contract::camera::{fov_y_from_preference, DEG_TO_RAD};
use dereth_client_contract::options::names::FIELD_OF_VIEW;
use dereth_client_contract::UiRequest;

const TOGGLE_CONFIG_OPTIONS_PANEL: u32 = 0x1000_001D;

/// The classic interface shown, its character in a world the presentation holds.
fn in_the_classic_world(tag: &str) -> (Client, Server) {
    let (mut c, server) = in_world_with_drudges_and_a_lantern(Interface::Classic, tag);
    let files = std::sync::Arc::clone(c.app.probe().dat_store());
    let cfg = dereth_client_runtime::scene::SceneConfig {
        land_radius: 0,
        scenery_radius: 0,
        ..Default::default()
    };
    c.app
        .probe_mut()
        .load_world(&files, cfg)
        .expect("a world for the character");
    c.frames(3);
    (c, server)
}

/// The live field of view the scene holds, in degrees.
fn held(c: &Client) -> f32 {
    let scene = c.app.present.scene(c.app.world.as_ref()).expect("a world");
    scene.render_preferences().field_of_view
}

/// The shape of the view the interface shown leaves for the world, width over height.
fn shape(c: &Client) -> f32 {
    let view = c.shell.game_viewport();
    let (w, h) = view.map_or(c.app.present.size(), |v| (v.width, v.height));
    w as f32 / h as f32
}

/// The angle the world is drawn with from the bottom of the view to its top, in degrees.
fn up(c: &Client) -> f32 {
    fov_y_from_preference(held(c) * DEG_TO_RAD, shape(c)) / DEG_TO_RAD
}

/// The same angle at the slider's default: 90 degrees across the view.
fn own(c: &Client) -> f32 {
    2.0 * dereth_primitives::num::math::atanf(1.0 / shape(c)) / DEG_TO_RAD
}

fn stored() -> Option<PrefValue> {
    store::inq_value(FIELD_OF_VIEW)
}

#[track_caller]
fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 0.01, "{a} is not {b}");
}

/// The middle of a control, in the window.
fn middle(r: dereth_classic_ui::widgets::Rect) -> (f64, f64) {
    (f64::from(r.x + r.w / 2), f64::from(r.y + r.h / 2))
}

impl Client {
    /// Runs frames until the view settles, checking that no frame is drawn with anything but the
    /// old angle or the new one, then many more, on which nothing moves.
    #[track_caller]
    fn settles_from(&mut self, before: f32) {
        let mut seen = vec![before];
        for _ in 0..40 {
            self.frame();
            let now = held(self);
            if seen.last() != Some(&now) {
                seen.push(now);
            }
        }
        assert!(seen.len() <= 2, "drawn with {seen:?} on the way");
    }

    /// Scrolls the options page's Client tab, open beside the view, down to `id` and says where in
    /// the window that is.
    fn scrolled_to(&mut self, id: &str) -> dereth_classic_ui::widgets::Rect {
        const PAGE: &str = "sound-graphics";
        let ui = self
            .shell
            .classic
            .ui
            .as_mut()
            .expect("the classic interface");
        assert!(ui.desktop.is_open(PAGE), "the page is open");
        let view = self.app.hud.view(&self.app.objects);
        let context = dereth_classic_ui::panels::Context {
            resources: &ui.resources,
            layout: ui.desktop.layout(),
            now: dereth_primitives::LocalTime(0.0),
            game: &view,
            pregame: &self.app.host_state,
            keyboard: &ui.keyboard,
            settings: &ui.settings,
            map_teleport_allowed: false,
            classic: &ui.classic,
        };
        // A page of the same kind, scrolled alike, says where its controls are.
        let mut page = dereth_classic_ui::panels::factory(PAGE, context.now, &ui.resources)
            .expect("the options page");
        let side = ui.desktop.layout().regions().right;
        for value in (0..4000).step_by(20) {
            let down = ControlEvent::Scroll {
                id: "scroll".into(),
                value,
            };
            page.event(down.clone(), &context);
            let frame = page.frame(&context);
            if let Some(control) = frame.controls.iter().find(|k| k.id == id) {
                let mut r = control.rect;
                r.x += side.x;
                r.y += side.y;
                ui.desktop.dispatch_panel(PAGE, down, &context);
                return r;
            }
        }
        panic!("{id} is not on the page")
    }

    fn press_control(&mut self, id: &str) {
        let r = self.scrolled_to(id);
        self.pointer(middle(r));
        self.left(true);
        self.left(false);
        self.frames(2);
    }
}

/// Behaviour: options.client-page.the-classic-view-follows-the-field-of-view
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn the_classic_view_follows_the_stored_setting_and_stays_put_frame_after_frame() {
    let (mut c, _server) = in_the_classic_world("classic-view");
    assert_eq!(stored(), Some(PrefValue::Float(90.0)));
    c.frames(3);
    close(up(&c), own(&c));
    let usual = held(&c);
    for setting in [120.0, 45.0, 10.0, 160.0, 90.0] {
        let before = held(&c);
        // As the chat's command and the page's Apply change it: stored, then sent on.
        let value = PrefValue::Float(setting);
        assert!(store::set_value(FIELD_OF_VIEW, value.clone()));
        c.app
            .submit_requests(vec![UiRequest::SetPreference(FIELD_OF_VIEW, value.clone())]);
        c.settles_from(before);
        // Nearly square beside the open panel, the view stops at 150 degrees up and down.
        close(up(&c), (own(&c) * setting / 90.0).min(150.0));
        assert_eq!(stored(), Some(value), "the setting is the player's alone");
    }
    assert_eq!(held(&c).to_bits(), usual.to_bits(), "and back to the bit");
    c.finish();
}

/// Behaviour: options.client-page.the-classic-view-follows-the-field-of-view
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn each_interface_has_its_own_view_of_one_setting_and_switching_never_changes_it() {
    let (mut c, _server) = in_the_classic_world("view-switch");
    let setting = Some(PrefValue::Float(120.0));
    assert!(store::set_value(FIELD_OF_VIEW, PrefValue::Float(120.0)));
    c.frames(3);
    let classic = held(&c);
    close(up(&c), own(&c) * 120.0 / 90.0);
    for other in [Interface::Modern, Interface::Horizon, Interface::Fixed] {
        c.choose(other);
        assert_eq!(held(&c), 120.0, "{other:?} draws the setting as it is");
        assert_eq!(stored(), setting);
        c.choose(Interface::Classic);
        assert_eq!(held(&c).to_bits(), classic.to_bits(), "back from {other:?}");
        assert_eq!(stored(), setting);
    }
    c.finish();
}

/// Behaviour: options.client-page.the-classic-view-follows-the-field-of-view
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn the_slider_shows_in_the_world_as_it_moves_reset_puts_it_back_and_apply_keeps_it() {
    let (mut c, _server) = in_the_classic_world("view-slider");
    c.shell
        .classic
        .ui
        .as_mut()
        .expect("the classic interface")
        .dispatch_input_action(TOGGLE_CONFIG_OPTIONS_PANEL);
    c.frames(4);
    let usual = held(&c);
    close(up(&c), own(&c));
    let id = format!("slider:{FIELD_OF_VIEW}");
    for end in ["reset", "apply"] {
        let bar = c.scrolled_to(&id);
        c.pointer(middle(bar));
        c.left(true);
        let mut last = up(&c);
        for step in 1..=8 {
            let (x, y) = middle(bar);
            c.pointer((x + f64::from(step) * 5.0, y));
            c.frame();
            assert!(up(&c) > last, "step {step} widens the view at once");
            last = up(&c);
        }
        c.left(false);
        assert_eq!(stored(), Some(PrefValue::Float(90.0)), "not applied yet");
        let shown = held(&c);
        c.settles_from(shown);
        assert_eq!(held(&c).to_bits(), shown.to_bits());
        c.press_control(end);
        if end == "reset" {
            assert_eq!(held(&c).to_bits(), usual.to_bits());
            assert_eq!(stored(), Some(PrefValue::Float(90.0)));
        } else {
            assert_eq!(held(&c).to_bits(), shown.to_bits());
            let Some(PrefValue::Float(kept)) = stored() else {
                panic!("a field of view is stored")
            };
            close(last, own(&c) * kept / 90.0);
        }
    }
    // Defaults shows its 90 degrees across at once as well, and is as easily put back.
    let (kept, shown) = (stored(), held(&c));
    c.press_control("defaults");
    assert_eq!(held(&c).to_bits(), usual.to_bits());
    c.press_control("reset");
    assert_eq!(held(&c).to_bits(), shown.to_bits());
    assert_eq!(stored(), kept);
    c.finish();
}
