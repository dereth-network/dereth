//! The scene the fixed panels' pictures are drawn from comes up and goes through its screens,
//! with no graphics device: what each screen should show is there to draw.
//! Fixture: the retail dats and recorded messages.
//!
//! Behaviour: none (checks the shared fixture the drawing instrument uses)

use crate::common::{client_dir, fixed_scene, sim_app};

#[test]
fn every_screen_of_the_scene_comes_up_at_both_sizes() {
    for size in [(800, 600), (1920, 1080)] {
        let mut app = sim_app::new(fixed_scene::config(size, client_dir())).expect("a client");
        let mut shown = Vec::new();
        fixed_scene::show(&mut app, &mut |_, name| shown.push(name.to_owned()));
        assert_eq!(shown.len(), 17, "{shown:?}");
    }
}
