//! The frame loop says once what kept the world from being drawn whole while the player is in
//! it: here the player's body put out of every cell, standing at Holtburg with no portal tunnel.
//! Fixture: the retail dats' Holtburg (landblock 0xA9B4), a body built with no device, frames
//! stepped by a fixed clock.

use super::teleport_arrival::{logged_in, PLAYER};

/// Behaviour: none (a diagnostic: what the log says when the world is not drawn whole).
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_body_out_of_every_cell_is_reported_once_for_the_stretch() {
    let (mut app, mut shell) = logged_in();
    for _ in 0..120 {
        assert!(app.frame(&mut shell));
    }
    assert!(
        app.world_watch.reports.is_empty(),
        "standing in the world drawn whole: nothing to report, {:?}",
        app.world_watch.reports
    );
    let pos = {
        let c = app
            .world
            .as_mut()
            .and_then(|w| w.character.as_mut())
            .expect("a body");
        let pos = c.position();
        c.wait_for_cells_at(pos);
        c.position()
    };
    // Gone from the client's record of him too: a body that has only just left its cell is put
    // back in it, for the cell is loaded.
    app.objects.world.publish_physics_cell(PLAYER, None);
    for _ in 0..30 {
        assert!(app.frame(&mut shell));
    }
    assert!(app.world_watch.reports.is_empty(), "under a second");
    for _ in 0..240 {
        assert!(app.frame(&mut shell));
    }
    assert_eq!(app.world_watch.reports.len(), 1, "once for the stretch");
    let report = &app.world_watch.reports[0];
    assert!(report.contains("out of every cell"), "{report}");
    assert!(
        report.contains(&format!("{:#010X}", pos.cell.0)),
        "names the body's cell: {report}"
    );
    app.world
        .as_mut()
        .and_then(|w| w.character.as_mut())
        .expect("a body")
        .teleport(pos);
    for _ in 0..120 {
        assert!(app.frame(&mut shell));
    }
    assert_eq!(
        app.world_watch.reports.len(),
        1,
        "back in its cell: nothing more"
    );
}
