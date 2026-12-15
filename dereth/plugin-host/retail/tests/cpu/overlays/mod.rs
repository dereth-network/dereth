//! What plugins draw in and over the world, through the client's own device: the arrow, the
//! depth probes, marks, shapes, lines, radar blips and map marks.

use crate::common::{in_holtburg, FakeDevice, Raster, Run};
use dereth_client_sdk::plugins::Package;
use dereth_plugin_host_retail::draw::Vertex;
use dereth_plugin_host_retail::hooks::{Client, Hooks};
use dereth_plugin_host_retail::table::Table;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// A plugin that points the arrow at a camp in Holtburg on its command.
fn points_the_arrow() -> Package {
    let manifest = r#"
id = "test.arrow"
name = "Arrow"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.arrow"]
"#;
    let main = r#"
commands.add("arrow", "", function()
    markers.arrow:set{ position = { ns = 42.5, ew = 33.8 }, label = "Camp", color = 0x00FF00 }
end)
commands.add("arrowoff", "", function() markers.clear() end)
"#;
    Package {
        origin: "arrow".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// The client starts drawing its interface over its finished view of the world: its own scene
/// open, its own state set.
fn under_interface(run: &mut Run<'_>) {
    run.client.device.client_draws();
    run.client.device.in_scene = true;
    dereth_plugin_host_retail::ui::on_scene_drawn(run.hooks, &mut run.client, run.time);
    assert!(run.client.device.in_scene, "the client's scene was closed");
    run.client.device.in_scene = false;
}

/// The plugins' arrow is drawn under the client's interface, as the client starts drawing it:
/// with the client's device, in the client's own scene, with the device's state saved and put
/// back, and with no depth test (it is no part of the world). Nothing is drawn there while no
/// plugin has set an arrow, and the host's log tells once what depth buffer the world was drawn
/// with.
/// Behaviour: plugins.retail.the-plugins-arrow-is-drawn-under-the-retail-clients-interface
#[test]
fn a_plugins_arrow_is_drawn_under_the_clients_interface_and_leaves_its_state_as_it_was() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![points_the_arrow()]).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    run.client.body = Some(in_holtburg());
    run.client.device.depth = Some((800, 600, 75));
    let client_state = {
        let mut d = FakeDevice::new(0);
        d.client_draws();
        d.state
    };
    run.frames(3);
    let before = run.client.device.triangles;
    under_interface(&mut run);
    assert_eq!(
        run.client.device.triangles, before,
        "drawn with no arrow set"
    );
    run.client.say("/arrow");
    run.frames(2);
    let before = run.client.device.triangles;
    under_interface(&mut run);
    let d = &run.client.device;
    assert!(d.triangles > before, "the arrow was not drawn");
    assert_eq!(d.stray, 0, "triangles drawn outside a scene or unsaved");
    assert_eq!(
        d.depth_tested, 0,
        "the arrow was tested against the world's depth"
    );
    assert_eq!(d.state, client_state, "the device's state was not put back");
    under_interface(&mut run);
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    let told: Vec<&String> = log
        .iter()
        .filter(|l| l.starts_with("scene-drawn:"))
        .collect();
    assert_eq!(
        told,
        ["scene-drawn: the world's depth buffer is 800x600 (format 75) on a 800x600 frame: valid"],
        "told once: {log:?}"
    );
    // With a test's depth probe too, then with the arrow taken down and the probe alone: the
    // client's state put back each time, the probe's states read back as they were.
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    under_interface(&mut run);
    assert_eq!(run.client.device.state, client_state);
    run.client.say("/arrowoff");
    run.frames(2);
    let before = run.client.device.triangles;
    under_interface(&mut run);
    let d = &run.client.device;
    // The band and the control, and the ladder of its look at what it did.
    assert_eq!(d.triangles, before + 4 + 126, "the probe alone");
    assert_eq!(
        d.state, client_state,
        "the probe alone left the state changed"
    );
    assert_eq!(d.stray, 0);
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    let back = log
        .iter()
        .filter(|l| *l == "scene-drawn: the depth probe put every state it sets back (18 read)")
        .count();
    assert_eq!(back, 2, "with the arrow and without: {log:?}");
}

/// A test's depth probe is drawn under the interface: its band as far off as the world goes, tested
/// against the world's depth (on, passing at equal or nearer), across the whole width of the
/// screen, and its control square with no depth test; the device's state put back. Without the
/// probe, nothing is drawn there against the depth. A device without a depth buffer is told of.
/// Behaviour: plugins.retail.the-plugins-arrow-is-drawn-under-the-retail-clients-interface
#[test]
fn a_tests_depth_probe_is_drawn_against_the_worlds_depth_under_the_interface() {
    use dereth_plugin_host_retail::draw::{CONTROL_COLOR, PROBE_COLOR, PROBE_DEPTH};
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
    let mut run = Run::new(&hooks, &table);
    run.frames(2);
    under_interface(&mut run);
    assert_eq!(run.client.device.depth_tested, 0);
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    // A frame after its first, which looks at what it did: the band and the control alone.
    under_interface(&mut run);
    let before = run.client.device.depth_tested;
    under_interface(&mut run);
    let d = &run.client.device;
    assert_eq!(
        d.depth_tested - before,
        2,
        "the probe's band, against the depth"
    );
    assert_eq!(d.stray, 0);
    let band: Vec<&Vertex> = d.last.iter().filter(|v| v.color == PROBE_COLOR).collect();
    assert!(band.is_empty(), "the control is drawn last");
    assert!(d
        .last
        .iter()
        .all(|v| v.color == CONTROL_COLOR && v.z == 0.0));
    let client_state = {
        let mut c = FakeDevice::new(0);
        c.client_draws();
        c.state
    };
    assert_eq!(d.state, client_state);
    let _ = PROBE_DEPTH;
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    assert!(
        log.iter()
            .any(|l| l == "scene-drawn: no depth buffer under the interface, on a 800x600 frame"),
        "{log:?}"
    );
    // The probe alone, with no arrow drawn: every state it set read back as the client left it.
    assert!(
        log.iter()
            .any(|l| l == "scene-drawn: the depth probe put every state it sets back (18 read)"),
        "{log:?}"
    );
    // Read again only when the depth buffer changes or the arrow comes or goes.
    under_interface(&mut run);
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    assert!(!log.iter().any(|l| l.contains("depth probe")), "{log:?}");
}

/// The depth probe looks at what it drew through the device: the frame read back before and after
/// it tells that the control was drawn and where along its middle the band was drawn and where the
/// world hid it, and a ladder of single pixels at set depths tells what depth the world was drawn
/// at there. With the sky at the farthest depth the band shows over the sky and the ground hides
/// it; with the sky drawn nearer than the band, the band is hidden everywhere, and the ladder says
/// how near.
/// Behaviour: plugins.retail.the-plugins-arrow-is-drawn-under-the-retail-clients-interface
#[test]
fn the_depth_probe_says_where_it_drew_and_what_depth_the_world_was_drawn_at() {
    let seen = |sky: f32| {
        let table = Table::built_in().expect("the table");
        let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
        let mut run = Run::new(&hooks, &table);
        // The top half of the frame sky, the bottom half ground near by.
        run.client.device.raster = Some(Raster::new(800, 600, 0xFF20_4060, |_, y| {
            if y < 300 {
                sky
            } else {
                0.3
            }
        }));
        run.frames(2);
        hooks
            .lock()
            .expect("the hooks")
            .as_mut()
            .expect("hooks")
            .probe_depth(true);
        under_interface(&mut run);
        dereth_plugin_host_retail::hooks::take_log(&hooks)
            .into_iter()
            .find(|l| l.starts_with("scene-drawn: depth probe:"))
            .expect("the probe's line")
    };
    assert_eq!(seen(1.0), "scene-drawn: depth probe: the control drawn; the band drawn at 3 of 9 places (133,180 drawn, 400,180 drawn, 666,180 drawn, 133,300 hidden, 400,300 hidden, 666,300 hidden, 133,420 hidden, 400,420 hidden, 666,420 hidden); the world's depth there (0.9999): 133,180 at 1, 400,180 at 1, 666,180 at 1, 133,300 nearer than 0.5, 400,300 nearer than 0.5, 666,300 nearer than 0.5, 133,420 nearer than 0.5, 400,420 nearer than 0.5, 666,420 nearer than 0.5");
    assert_eq!(seen(0.9995), "scene-drawn: depth probe: the control drawn; the band drawn at 0 of 9 places (133,180 hidden, 400,180 hidden, 666,180 hidden, 133,300 hidden, 400,300 hidden, 666,300 hidden, 133,420 hidden, 400,420 hidden, 666,420 hidden); the world's depth there (0.9999): 133,180 0.999 to 0.9999, 400,180 0.999 to 0.9999, 666,180 0.999 to 0.9999, 133,300 nearer than 0.5, 400,300 nearer than 0.5, 666,300 nearer than 0.5, 133,420 nearer than 0.5, 400,420 nearer than 0.5, 666,420 nearer than 0.5");
}

/// The host's log names each state the depth probe left changed, with its value before and after:
/// a state not put back is never silent.
#[test]
fn a_state_the_depth_probe_left_changed_is_named_in_the_log() {
    use dereth_plugin_host_retail::draw::probe_states_line;
    let before: Vec<u32> = (0..18).collect();
    let mut after = before.clone();
    assert_eq!(
        probe_states_line(&before, &after),
        "scene-drawn: the depth probe put every state it sets back (18 read)"
    );
    after[2] = 99;
    after[12] = 7;
    assert_eq!(
        probe_states_line(&before, &after),
        "scene-drawn: the depth probe left states changed: render 23 2 then 99, stage 0 1 12 then 7"
    );
}

/// A camera at `at` (its block's frame) looking north, level, as the client hands its transforms to
/// the device (its axes' rows, a place going as `(x, z, y)`), and the client's perspective (60°, a
/// tenth of a metre to 4,000 metres) on an 800 by 600 viewport.
fn camera_at(at: (f32, f32, f32)) -> ([f32; 16], [f32; 16]) {
    let (px, py, pz) = (at.0, at.2, at.1);
    #[rustfmt::skip]
    let view = [
        1.0, 0.0, 0.0, 0.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, 1.0, 0.0,
        -px, -py, -pz, 1.0,
    ];
    let (zn, zf) = (0.1f32, 4000.0f32);
    // 1 / tan(30°): a field of view of 60°.
    let h = 1.732_050_8_f32;
    let w = h / (800.0 / 600.0);
    let q = zf / (zf - zn);
    #[rustfmt::skip]
    let clip = [
        w, 0.0, 0.0, 0.0,
        0.0, h, 0.0, 0.0,
        0.0, 0.0, q, 1.0,
        0.0, 0.0, -q * zn, 0.0,
    ];
    (view, clip)
}

/// A plugin that puts a marker at each place `places` names (`cell x y z`, on top or not) on its
/// command, each red.
fn marks(places: &[(u32, f32, f32, f32, bool)]) -> Package {
    let manifest = r#"
id = "test.marks"
name = "Marks"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.world"]
"#;
    let mut main = String::from("commands.add(\"mark\", \"\", function()\n");
    for &(cell, x, y, z, top) in places {
        main.push_str(&format!(
            "    markers.world:add{{ position = {{ cell = {cell}, x = {x}, y = {y}, z = {z} }}, color = 0xFF0000, on_top = {top} }}\n"
        ));
    }
    main.push_str("end)\n");
    Package {
        origin: "marks".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.into_bytes()),
        ]
        .into_iter()
        .collect(),
    }
}

/// The plugins' markers in the world are drawn where the client's camera sees their places, tested
/// against the depth the world was drawn with: a near one behind a nearer wall is hidden, unless
/// it is marked to be drawn over the world; and a far one, a town kilometres off, held to the depth
/// of the mark's bound, shows over a sky drawn at that very depth (the comparison passes at equal).
/// Behaviour: plugins.retail.the-plugins-marks-in-the-world-are-drawn-in-the-retail-clients-view
#[test]
fn a_far_mark_shows_over_the_sky_and_a_near_mark_behind_a_wall_is_hidden() {
    use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
    use dereth_plugin_host_retail::world_view::{WorldView, MARK_FAR};
    const HOME: u32 = 0xA9B4_0019;
    const FAR: u32 = 0xA9C0_0001;
    let eye = (70.0, 30.0, 96.0);
    let (view, clip) = camera_at(eye);
    let me = Position::new(
        CellId(HOME),
        Frame::new(Vec3::new(70.0, 30.0, 94.0), Quat::from_heading(0.0)),
    );
    let v = WorldView::new(view, clip, (0.0, 0.0, 800.0, 600.0), &me).expect("a camera");
    let bound = v.depth_at(MARK_FAR);
    let wall = v.depth_at(20.0);
    let place = |cell: u32, x: f32, y: f32, z: f32| {
        Position::new(CellId(cell), Frame::new(Vec3::new(x, y, z), Quat::IDENTITY))
    };
    // A town twelve blocks north, high over the horizon; a mark thirty metres ahead below the eye,
    // behind a wall twenty metres off; the same, drawn over the world.
    let town = (FAR, 70.0, 30.0, 400.0, false);
    let near = (HOME, 70.0, 60.0, 93.0, false);
    let over = (HOME, 75.0, 60.0, 93.0, true);
    let seen = |sky: f32| {
        let table = Table::built_in().expect("the table");
        let hooks = Mutex::new(Some(
            Hooks::with_packages(&table, None, vec![marks(&[town, near, over])]).expect("hooks"),
        ));
        let mut run = Run::new(&hooks, &table);
        run.client.body = Some(me);
        run.client.viewport = Some((0.0, 0.0, 800.0, 600.0));
        run.client.device.view = Some(view);
        run.client.device.projection = Some(clip);
        // The sky over the horizon, the wall under it.
        run.client.device.raster = Some(Raster::new(800, 600, 0xFF20_4060, |_, y| {
            if y < 300 {
                sky
            } else {
                wall
            }
        }));
        run.frames(3);
        run.client.say("/mark");
        run.frames(2);
        under_interface(&mut run);
        let r = run.client.device.raster.clone().expect("the frame");
        let at = |p: &Position| {
            let s = v.on_screen(p).expect("in front");
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let (x, y) = (s.x.round() as u32, s.y.round() as u32);
            r.color[(y * r.width + x) as usize]
        };
        (
            at(&place(town.0, town.1, town.2, town.3)),
            at(&place(near.0, near.1, near.2, near.3)),
            at(&place(over.0, over.1, over.2, over.3)),
        )
    };
    const RED: u32 = 0xFFFF_0000;
    const BACK: u32 = 0xFF20_4060;
    // A sky at the mark's bound exactly: the town shows; the near mark is hidden by the wall; the
    // one over the world shows.
    assert_eq!(seen(bound), (RED, BACK, RED));
    // A sky nearer than the bound hides the town.
    assert_eq!(seen(bound - 0.0001).0, BACK);
}

/// A plugin's line, ring and floating text are drawn where the camera sees them, each stretch of a
/// line or a ring a band of its width tested against the world's depth, and the text at its
/// place's depth: in front of the world, all of it shows.
/// Behaviour: plugins.retail.the-plugins-marks-in-the-world-are-drawn-in-the-retail-clients-view
#[test]
fn a_plugins_line_ring_and_text_are_drawn_against_the_worlds_depth() {
    use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
    let manifest = r#"
id = "test.shapes"
name = "Shapes"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.world"]
"#;
    let main = r#"
commands.add("shapes", "", function()
    local here = { cell = 0xA9B40019, x = 70, y = 50, z = 94 }
    draw.ring{ position = here, radius = 3, color = 0x00FF00 }
    draw.line{ position = here, to_position = { cell = 0xA9B40019, x = 80, y = 60, z = 94 }, color = 0x0000FF, width = 4 }
    draw.text{ position = here, label = "Camp", height = 2 }
end)
"#;
    let package = Package {
        origin: "shapes".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    };
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![package]).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    let (view, clip) = camera_at((70.0, 30.0, 96.0));
    run.client.body = Some(Position::new(
        CellId(0xA9B4_0019),
        Frame::new(Vec3::new(70.0, 30.0, 94.0), Quat::from_heading(0.0)),
    ));
    run.client.viewport = Some((0.0, 0.0, 800.0, 600.0));
    run.client.device.view = Some(view);
    run.client.device.projection = Some(clip);
    run.client.device.raster = Some(Raster::new(800, 600, 0xFF20_4060, |_, _| 1.0));
    run.frames(3);
    run.client.say("/shapes");
    run.frames(2);
    let before = run.client.device.depth_tested;
    under_interface(&mut run);
    let d = &run.client.device;
    // The ring's 32 stretches and the line's one, two triangles each, and the text's glyphs.
    assert!(d.depth_tested - before >= 66, "{}", d.depth_tested - before);
    let r = d.raster.as_ref().expect("the frame");
    let count = |c: u32| r.color.iter().filter(|&&p| p == c).count();
    assert!(count(0xFF00_FF00) > 0, "the ring");
    assert!(count(0xFF00_00FF) > 0, "the line");
    assert_eq!(d.stray, 0);
}

/// A test program stops the depth probe's drawing through the test socket, and starts it again:
/// stopped, neither its band nor its control square is drawn and it looks at nothing, so a
/// picture shows the world and the marks as a player sees them.
/// Behaviour: none (a test path of the host's own: the depth probe, switched through the test socket)
#[test]
fn a_test_program_stops_and_restarts_the_depth_probes_drawing() {
    use std::io::{BufRead, BufReader, Write};
    let table = Table::built_in().expect("the table");
    let dir = std::env::temp_dir().join(format!(
        "dereth-retail-host-probe-drawn-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let endpoint = dir.join("test-endpoint.json");
    let hooks = Mutex::new(Some(
        crate::common::hooks(&table, Some(&endpoint)).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    run.frames(2);
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    let ep: Value = serde_json::from_slice(&std::fs::read(&endpoint).unwrap()).unwrap();
    let token = ep["token"].as_str().unwrap().to_owned();
    let mut stream = BufReader::new(
        std::net::TcpStream::connect(ep["address"].as_str().unwrap()).expect("it listens"),
    );
    stream
        .get_ref()
        .set_nonblocking(true)
        .expect("non-blocking");
    let mut ask = |run: &mut Run<'_>, request: Value| -> Value {
        let mut line = request.to_string();
        line.push('\n');
        stream.get_mut().write_all(line.as_bytes()).expect("sent");
        let mut answer = String::new();
        for _ in 0..200 {
            run.frame();
            if matches!(stream.read_line(&mut answer), Ok(n) if n > 0) && answer.ends_with('\n') {
                return serde_json::from_str(&answer).expect("JSON");
            }
        }
        panic!("no answer");
    };
    // What a frame of the sky shows under the interface: the pixels drawn on it.
    const BACK: u32 = 0xFF20_4060;
    let drawn = |run: &mut Run<'_>| {
        run.client.device.raster = Some(Raster::new(800, 600, BACK, |_, _| 1.0));
        under_interface(run);
        let r = run.client.device.raster.as_ref().expect("the frame");
        r.color.iter().filter(|&&c| c != BACK).count()
    };
    assert!(drawn(&mut run) > 0, "the probe draws");
    let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
    let a = ask(
        &mut run,
        serde_json::json!({ "token": token, "op": "depth_probe", "drawn": false }),
    );
    assert_eq!(a, serde_json::json!({ "ok": true }));
    run.frame();
    assert_eq!(drawn(&mut run), 0, "nothing drawn");
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    assert!(
        log.iter()
            .any(|l| l == "the depth probe not drawn, as the test asked"),
        "{log:?}"
    );
    assert!(!log.iter().any(|l| l.contains("depth probe:")), "{log:?}");
    let a = ask(
        &mut run,
        serde_json::json!({ "token": token, "op": "depth_probe", "drawn": true }),
    );
    assert_eq!(a, serde_json::json!({ "ok": true }));
    run.frame();
    assert!(drawn(&mut run) > 0, "drawn again");
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    assert!(
        log.iter()
            .any(|l| l.starts_with("scene-drawn: depth probe:")),
        "it looks at once: {log:?}"
    );
    let a = ask(
        &mut run,
        serde_json::json!({ "token": token, "op": "depth_probe" }),
    );
    assert_eq!(a["ok"], serde_json::json!(false), "{a}");
    drop(hooks);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A test's look at the plugins' markers in the world (with the depth probe asked for, its band
/// not drawn): for each, where its dot fell, whether the world hid it, its depth and the world's
/// depth there, read back from the frame; a marker behind the camera or outside the view is told
/// as off the screen, so a hidden one is never mistaken for one out of view.
/// Behaviour: plugins.retail.the-plugins-marks-in-the-world-are-drawn-in-the-retail-clients-view
#[test]
fn a_tests_look_says_which_markers_were_drawn_hidden_or_off_the_screen() {
    use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
    let manifest = r#"
id = "test.looked"
name = "Looked"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.world"]
"#;
    let main = r#"
commands.add("look", "", function()
    local function at(x, y, z) return { cell = 0xA9B40019, x = x, y = y, z = z } end
    markers.world:add{ position = { cell = 0xA9C00001, x = 70, y = 30, z = 400 }, label = "Town", color = 0xFF0000 }
    markers.world:add{ position = at(70, 60, 93), label = "Near", color = 0xFF0000 }
    markers.world:add{ position = at(75, 60, 93), label = "Over", color = 0xFF0000, on_top = true }
    markers.world:add{ position = at(70, 10, 93), label = "Behind", color = 0xFF0000 }
    markers.world:add{ position = at(170, 31, 96), label = "Aside", color = 0xFF0000 }
end)
"#;
    let package = Package {
        origin: "looked".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    };
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![package]).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    let (view, clip) = camera_at((70.0, 30.0, 96.0));
    let me = Position::new(
        CellId(0xA9B4_0019),
        Frame::new(Vec3::new(70.0, 30.0, 94.0), Quat::from_heading(0.0)),
    );
    let v = dereth_plugin_host_retail::world_view::WorldView::new(
        view,
        clip,
        (0.0, 0.0, 800.0, 600.0),
        &me,
    )
    .expect("a camera");
    let (sky, wall) = (
        v.depth_at(dereth_plugin_host_retail::world_view::MARK_FAR),
        v.depth_at(20.0),
    );
    run.client.body = Some(me);
    run.client.viewport = Some((0.0, 0.0, 800.0, 600.0));
    run.client.device.view = Some(view);
    run.client.device.projection = Some(clip);
    run.client.device.raster = Some(Raster::new(800, 600, 0xFF20_4060, |_, y| {
        if y < 300 {
            sky
        } else {
            wall
        }
    }));
    run.frames(2);
    {
        let mut held = hooks.lock().expect("the hooks");
        let h = held.as_mut().expect("hooks");
        h.probe_depth(true);
        h.windows().0.probe_drawn(false);
    }
    run.client.say("/look");
    run.frames(2);
    let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
    under_interface(&mut run);
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    let line = |label: &str| {
        log.iter()
            .find(|l| l.starts_with(&format!("scene-drawn: mark {label}: ")))
            .unwrap_or_else(|| panic!("{label}: {log:?}"))
            .clone()
    };
    assert!(line("Town").contains(": drawn at "), "{}", line("Town"));
    assert!(
        line("Town").ends_with(&format!(
            "its depth {sky}, the world's depth there {sky} to 0.999"
        )),
        "{}",
        line("Town")
    );
    // The wall at 20 m, between the ladder's 0.99 and the mark's own depth at 30 m.
    let near = v
        .on_screen(&Position::new(
            CellId(0xA9B4_0019),
            Frame::new(Vec3::new(70.0, 60.0, 93.0), Quat::IDENTITY),
        ))
        .expect("in front")
        .z;
    assert!(
        line("Near").ends_with(&format!(
            "its depth {near}, the world's depth there 0.99 to {near}"
        )),
        "{}",
        line("Near")
    );
    assert!(line("Near").contains(": hidden at "), "{}", line("Near"));
    assert!(line("Over").contains(": drawn at "), "{}", line("Over"));
    assert_eq!(
        line("Behind"),
        "scene-drawn: mark Behind: off screen, behind the camera"
    );
    assert!(
        line("Aside").starts_with("scene-drawn: mark Aside: off screen, at "),
        "{}",
        line("Aside")
    );
    assert!(
        !log.iter().any(|l| l.contains("depth probe:")),
        "the band not drawn: {log:?}"
    );
    // Looked at again only when their number changes, or a few seconds on.
    under_interface(&mut run);
    let again = dereth_plugin_host_retail::hooks::take_log(&hooks);
    assert!(!again.iter().any(|l| l.contains(": mark ")), "{again:?}");
}

/// A plugin that puts a blip on the radar at each place `places` names (`cell x y z colour`) on
/// its command.
fn blips(places: &[(u32, f32, f32, f32, u32)]) -> Package {
    let manifest = r#"
id = "test.blips"
name = "Blips"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.radar"]
"#;
    let mut main = String::from("commands.add(\"blips\", \"\", function()\n");
    for &(cell, x, y, z, color) in places {
        main.push_str(&format!(
            "    markers.radar:add{{ position = {{ cell = {cell}, x = {x}, y = {y}, z = {z} }}, color = {color} }}\n"
        ));
    }
    main.push_str("end)\n");
    Package {
        origin: "blips".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.into_bytes()),
        ]
        .into_iter()
        .collect(),
    }
}

/// The plugins' blips are drawn on the client's radar where the radar would draw its own: from
/// the middle of its field of blips, read from the radar's element on the screen, by its radius
/// in pixels over its range (75 metres outdoors, 25 inside, by the player's cell), heading-up,
/// the sum cut toward zero; left out at or past a metre inside the range; dimmed to 65% when 5
/// metres or more above or below the player; and none while the radar is not shown.
/// Behaviour: plugins.retail.the-plugins-blips-are-drawn-on-the-retail-clients-radar
#[test]
fn a_plugins_blips_go_on_the_clients_radar_as_its_own_do() {
    use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
    use dereth_plugin_host_retail::radar_marks::RadarPanel;
    const HOME: u32 = 0xA9B4_0019;
    const RED: u32 = 0xFF_0000;
    const GREEN: u32 = 0x00_FF00;
    const BLUE: u32 = 0x00_00FF;
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(
            &table,
            None,
            vec![blips(&[
                // 15 m right and 30 m ahead.
                (HOME, 85.0, 60.0, 94.0, RED),
                // 15 m ahead and 10 m up: dimmed.
                (HOME, 70.0, 45.0, 104.0, GREEN),
                // 74.5 m ahead: past a metre inside the range.
                (HOME, 70.0, 104.5, 94.0, BLUE),
            ])],
        )
        .expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    let at = |cell: u32, heading: f32| {
        Position::new(
            CellId(cell),
            Frame::new(Vec3::new(70.0, 30.0, 94.0), Quat::from_heading(heading)),
        )
    };
    let radar = RadarPanel {
        left: 680,
        top: 10,
        centre: (60.0, 60.0),
        radius: 50,
        shown: true,
    };
    run.client.body = Some(at(HOME, 0.0));
    run.client.radar = Some(radar);
    run.frames(3);
    run.client.say("/blips");
    run.frames(2);
    const BACK: u32 = 0xFF00_0000;
    // The colours drawn this frame at each pixel that is not the background, by place.
    let seen = |run: &mut Run<'_>| {
        run.client.device.raster = Some(Raster::new(800, 600, BACK, |_, _| 1.0));
        run.frame();
        let r = run.client.device.raster.take().expect("the frame");
        let mut out = BTreeMap::new();
        for (i, &c) in r.color.iter().enumerate() {
            if c != BACK && [RED, GREEN, BLUE, 0xA5_00, 0xA5_0000].contains(&(c & 0xFF_FFFF)) {
                let i = u32::try_from(i).expect("a pixel");
                out.insert((i % r.width, i / r.width), c & 0xFF_FFFF);
            }
        }
        out
    };
    // A blip is 3 by 3 about its pixel.
    let blip = |out: &BTreeMap<(u32, u32), u32>, (x, y): (u32, u32), c: u32| {
        (x - 1..=x + 1).all(|x| (y - 1..=y + 1).all(|y| out.get(&(x, y)) == Some(&c)))
    };
    // Outdoors, facing north: 75 m to the radar's 50 pixels.
    let out = seen(&mut run);
    assert!(blip(&out, (680 + 70, 10 + 40), RED), "{out:?}");
    assert!(blip(&out, (680 + 60, 10 + 50), 0xA5_00), "dimmed: {out:?}");
    assert!(!out.values().any(|&c| c == BLUE), "past the range: {out:?}");
    assert_eq!(out.len(), 18, "two blips: {out:?}");
    // With a test's depth probe, an account of the radar and each blip, once.
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
    run.client.device.raster = Some(Raster::new(800, 600, BACK, |_, _| 1.0));
    run.frames(2);
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    let told: Vec<String> = log
        .iter()
        .filter(|l| l.starts_with("radar: ") && !l.starts_with("radar: look: "))
        .cloned()
        .collect();
    assert_eq!(
        told,
        [
            "radar: shown at 680,10, its field's middle 60,60 and radius 50 pixels, its range 75 m",
            "radar: blip (no label) at 750,50, 33.5 m off, colour FF0000",
            "radar: blip (no label) at 740,60, 15.0 m off, colour 00A500",
            "radar: blip (no label) left out, 74.5 m off",
        ]
    );
    // And a look at each as drawn, read back from the frame: two drawn, one off the radar.
    let looked: Vec<String> = log
        .iter()
        .filter(|l| l.starts_with("radar: look: "))
        .cloned()
        .collect();
    assert_eq!(
        looked,
        [
            "radar: look: blip (no label) drawn at 750,50",
            "radar: look: blip (no label) drawn at 740,60",
            "radar: look: blip (no label) off the radar, 74.5 m off",
        ]
    );
    // Facing east: what is ahead and to the right is now to the left and ahead.
    run.client.body = Some(at(HOME, 90.0));
    let out = seen(&mut run);
    assert!(blip(&out, (680 + 40, 10 + 50), RED), "{out:?}");
    // Inside a building: 25 m to the same 50 pixels; the 33.5 m one is out.
    run.client.body = Some(at(0xA9B4_0105, 0.0));
    let out = seen(&mut run);
    assert!(blip(&out, (680 + 60, 10 + 30), 0xA5_00), "{out:?}");
    assert_eq!(out.len(), 9, "one blip: {out:?}");
    // The radar not shown, or not found: none.
    run.client.body = Some(at(HOME, 0.0));
    run.client.radar = Some(RadarPanel {
        shown: false,
        ..radar
    });
    assert!(seen(&mut run).is_empty());
    run.client.radar = None;
    assert!(seen(&mut run).is_empty());
}

/// A plugin's path and its batch are drawn through the world where the client's camera sees them,
/// tested against the depth the world was drawn with: over open ground both are drawn, behind a
/// wall nearer than them neither is, and a batch marked to be drawn over the world is drawn over
/// the wall too. A test's look says, at a few places of each, whether it stands in front of the
/// world there, its depth and the world's depth there, and whether its pixel changed.
/// Behaviour: plugins.retail.the-plugins-paths-and-batches-are-drawn-through-the-retail-clients-view
#[test]
fn a_plugins_path_and_batch_are_drawn_through_the_world_and_hidden_behind_it() {
    use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
    let manifest = r#"
id = "test.ways"
name = "Ways"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.world"]
"#;
    let main = r#"
local function at(x, y, z) return { cell = 0xA9B40019, x = x, y = y, z = z } end
commands.add("ways", "", function(on_top)
    local points = {}
    for i = 0, 40 do points[#points + 1] = at(70, 40 + i * 0.5, 93) end
    draw.path{ points = points, look = "ribbon", width = 1, height = 0.5, from_player = false, color = 0xFF0000 }
    draw.batch{
        triangles = { { points = { at(60, 50, 93), at(64, 50, 93), at(62, 56, 93) }, color = 0xFF00FF00 } },
        on_top = on_top == "on_top",
    }
end)
"#;
    let package = Package {
        origin: "ways".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    };
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![package]).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    let (view, clip) = camera_at((70.0, 30.0, 96.0));
    let me = Position::new(
        CellId(0xA9B4_0019),
        Frame::new(Vec3::new(70.0, 30.0, 94.0), Quat::from_heading(0.0)),
    );
    let v = dereth_plugin_host_retail::world_view::WorldView::new(
        view,
        clip,
        (0.0, 0.0, 800.0, 600.0),
        &me,
    )
    .expect("a camera");
    run.client.body = Some(me);
    run.client.viewport = Some((0.0, 0.0, 800.0, 600.0));
    run.client.device.view = Some(view);
    run.client.device.projection = Some(clip);
    run.frames(2);
    {
        let mut held = hooks.lock().expect("the hooks");
        let h = held.as_mut().expect("hooks");
        h.probe_depth(true);
        h.windows().0.probe_drawn(false);
    }
    const BACK: u32 = 0xFF20_4060;
    // What the look says of each, over the world at `depth` everywhere.
    let looked = |run: &mut Run<'_>, depth: f32| {
        run.client.device.raster = Some(Raster::new(800, 600, BACK, move |_, _| depth));
        let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
        under_interface(run);
        let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
        let line = |what: &str| {
            log.iter()
                .find(|l| {
                    l.starts_with(&format!("scene-drawn: {what}: in front of the world at "))
                        || l.starts_with(&format!("scene-drawn: {what}: drawn over the world at "))
                })
                .unwrap_or_else(|| panic!("{what}: {log:?}"))
                .clone()
        };
        assert!(
            log.iter().any(|l| l.starts_with("scene-drawn: bands: ")
                && l.contains(" triangles, worked out and drawn in ")),
            "{log:?}"
        );
        (line("path 1 of test.ways"), line("batch of test.ways"))
    };
    run.client.say("/ways");
    run.frames(2);
    let all = |l: &str| {
        let (n, of) = l
            .split(" world at ")
            .nth(1)
            .and_then(|r| r.split_once(" of "))
            .expect("counts");
        let of = of.split(' ').next().expect("of");
        (n.parse::<u32>().unwrap(), of.parse::<u32>().unwrap())
    };
    // Over open ground: both drawn at every place looked at, the path its width across.
    let (path, batch) = looked(&mut run, 1.0);
    let (n, of) = all(&path);
    assert!(of >= 3 && n == of && !path.contains(" behind,"), "{path}");
    let r = run.client.device.raster.as_ref().expect("the frame");
    let across = (300..500)
        .filter(|&x| r.color[(381 * r.width + x) as usize] != BACK)
        .count();
    // A metre across about 15 m off: some 35 pixels.
    assert!((20..60).contains(&across), "{across}");
    let (n, of) = all(&batch);
    assert!(of >= 1 && n == of, "{batch}");
    // Behind a wall 5 m off: neither. (Looked at again once their number is the same: a few
    // seconds on.)
    let wall = v.depth_at(5.0);
    run.time += 6.0;
    let (path, batch) = looked(&mut run, wall);
    assert_eq!(all(&path).0, 0, "{path}");
    assert!(
        !path.contains(" drawn,") && !path.contains(" drawn)"),
        "{path}"
    );
    assert_eq!(all(&batch).0, 0, "{batch}");
    // The batch over the world: drawn over the wall.
    run.client.say("/ways on_top");
    run.frames(2);
    run.time += 6.0;
    let (path, batch) = looked(&mut run, wall);
    assert_eq!(all(&path).0, 0, "{path}");
    let (n, of) = all(&batch);
    assert!(n == of && of >= 1, "{batch}");
}

/// A test's look at what is drawn through the world comes when it comes (a journey's way as faint
/// as it starts), once more when it has faded in, and then every few seconds; not in between.
/// Behaviour: plugins.retail.the-plugins-paths-and-batches-are-drawn-through-the-retail-clients-view
#[test]
fn a_tests_look_at_the_bands_comes_again_once_they_have_faded_in() {
    let manifest = r#"
id = "test.faded"
name = "Faded"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.world"]
"#;
    let main = r#"
commands.add("path", "", function()
    local points = {}
    for i = 0, 40 do points[#points + 1] = { cell = 0xA9B40019, x = 70, y = 40 + i * 0.5, z = 93 } end
    draw.path{ points = points, look = "ribbon", from_player = false }
end)
"#;
    let package = Package {
        origin: "faded".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    };
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![package]).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    let (view, clip) = camera_at((70.0, 30.0, 96.0));
    run.client.body = Some(in_holtburg());
    run.client.viewport = Some((0.0, 0.0, 800.0, 600.0));
    run.client.device.view = Some(view);
    run.client.device.projection = Some(clip);
    run.client.device.raster = Some(Raster::new(800, 600, 0xFF20_4060, |_, _| 1.0));
    run.frames(2);
    {
        let mut held = hooks.lock().expect("the hooks");
        let h = held.as_mut().expect("hooks");
        h.probe_depth(true);
        h.windows().0.probe_drawn(false);
    }
    run.client.say("/path");
    run.frames(2);
    // Whether a look came at `t` seconds after the path did.
    let start = run.time;
    let looked_at = |run: &mut Run<'_>, t: f64| {
        let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
        run.time = start + t;
        under_interface(run);
        dereth_plugin_host_retail::hooks::take_log(&hooks)
            .iter()
            .any(|l| l.starts_with("scene-drawn: bands: "))
    };
    let looks: Vec<(f64, bool)> = [0.0, 0.3, 0.7, 1.0, 3.0, 5.8, 6.0]
        .into_iter()
        .map(|t| (t, looked_at(&mut run, t)))
        .collect();
    assert_eq!(
        looks,
        [
            (0.0, true),
            (0.3, false),
            (0.7, true),
            (1.0, false),
            (3.0, false),
            (5.8, true),
            (6.0, false),
        ]
    );
}

/// The plugins' points and lines go on the client's map where the map would put its own markers:
/// across the area its markers go on, read from the map, by the place's map coordinates, north up,
/// from where the map's markers are held on the screen; a point indoors is off the map; and none
/// is drawn while the map is not shown. A test's look reads each point and each line's middle back
/// from the frame.
/// Behaviour: plugins.retail.the-plugins-map-marks-are-drawn-on-the-retail-clients-map
#[test]
fn a_plugins_points_and_line_go_on_the_clients_map_as_its_own_markers_do() {
    use dereth_plugin_host_retail::map_marks::MapPanel;
    let manifest = r#"
id = "test.mapped"
name = "Mapped"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.map"]
"#;
    let main = r#"
commands.add("mapped", "", function()
    markers.map:add{ points = { { ns = 42.5, ew = 33.8 } }, label = "Holtburg", color = 0xFF0000 }
    markers.map:add{ points = { { ns = 0, ew = 0 }, { ns = -20, ew = 20 } }, line = true, label = "Route", color = 0x00FF00 }
    markers.map:add{ points = { { cell = 0x7F0401AD, x = 12, y = -28, z = 0 } }, label = "Below", color = 0x0000FF }
end)
"#;
    let package = Package {
        origin: "mapped".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    };
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![package]).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    let map = MapPanel {
        origin: (500, 100),
        area: (6, 8, 247, 258),
        shown: true,
    };
    run.client.body = Some(in_holtburg());
    run.client.map = Some(map);
    run.frames(2);
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    run.client.say("/mapped");
    run.frames(2);
    const BACK: u32 = 0xFF20_4060;
    let colour_at = |run: &Run<'_>, (x, y): (u32, u32)| {
        let r = run.client.device.raster.as_ref().expect("the frame");
        r.color[(y * r.width + x) as usize] & 0xFF_FFFF
    };
    run.client.device.raster = Some(Raster::new(800, 600, BACK, |_, _| 1.0));
    let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
    // Looked at again a few seconds on, with the frame to read.
    run.time += 6.0;
    run.frame();
    // Holtburg at 166, 73 in the area; the route's ends at the world's middle (127, 133) and 20
    // south 20 east (150, 157), its middle between them.
    assert_eq!(colour_at(&run, (500 + 166, 100 + 81)), 0xFF_0000);
    assert_eq!(colour_at(&run, (500 + 127, 100 + 133)), 0x00_FF00);
    assert_eq!(colour_at(&run, (500 + 150, 100 + 157)), 0x00_FF00);
    let looked: Vec<String> = dereth_plugin_host_retail::hooks::take_log(&hooks)
        .into_iter()
        .filter(|l| l.starts_with("map: look: "))
        .collect();
    assert_eq!(
        looked,
        [
            "map: look: Holtburg point 1 drawn at 666,181",
            "map: look: Route point 1 drawn at 627,233",
            "map: look: Route line 1 drawn at 638,245",
            "map: look: Route point 2 drawn at 650,257",
            "map: look: Below point 1 off the map",
        ]
    );
    // The map not shown, or not found: nothing on it.
    for map in [
        Some(MapPanel {
            shown: false,
            ..map
        }),
        None,
    ] {
        run.client.map = map;
        run.client.device.raster = Some(Raster::new(800, 600, BACK, |_, _| 1.0));
        run.frame();
        let r = run.client.device.raster.as_ref().expect("the frame");
        assert!(
            !r.color.iter().any(|&c| c & 0xFF_FFFF == 0xFF_0000),
            "{map:?}"
        );
    }
}

/// A plugin's path of the contract's most points (4,096, 2 km), handed over packed (a list of
/// numbers for each field of a point), is taken in the plugin's own call and drawn from the
/// character on: the drawing's work is the path's reach, not its length. With a test's depth
/// probe the host's log says what the frame with the command cost. The test's host runs its
/// plugins unhurried: how long the call takes against its budget is the live run's to show, never
/// a test's on a loaded machine.
/// Behaviour: plugins.retail.the-plugins-paths-and-batches-are-drawn-through-the-retail-clients-view
#[test]
fn a_packed_path_of_the_most_points_is_taken_and_drawn_for_its_reach_alone() {
    let manifest = r#"
id = "test.long"
name = "Long"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.world"]
"#;
    let main = r#"
commands.add("long", "", function()
    local cell, x, y, z = {}, {}, {}, {}
    for i = 1, 4096 do
        cell[i], x[i], y[i], z[i] = 0xA9B40019, 70, 31 + i * 0.5, 94
    end
    draw.path{ points = { cell = cell, x = x, y = y, z = z }, look = "ribbon" }
    print("long: taken")
end)
"#;
    let package = Package {
        origin: "long".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    };
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![package]).expect("hooks"),
    ));
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .unhurried();
    let mut run = Run::new(&hooks, &table);
    let (view, clip) = camera_at((70.0, 30.0, 96.0));
    run.client.body = Some(in_holtburg());
    run.client.viewport = Some((0.0, 0.0, 800.0, 600.0));
    run.client.device.view = Some(view);
    run.client.device.projection = Some(clip);
    run.client.device.raster = Some(Raster::new(800, 600, 0xFF20_4060, |_, _| 1.0));
    run.frames(2);
    // With a test's depth probe the host tells what the frame with the command cost.
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
    run.client.say("/long");
    run.frames(2);
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    assert!(
        log.iter()
            .any(|l| l.starts_with("plugins: the host's frame with /long took ")),
        "{log:?}"
    );
    assert!(
        run.client.chat.iter().any(|l| l == "[Long] long: taken"),
        "{:?}",
        run.client.chat
    );

    // The host keeps the whole path and resolves of it what lies within its reach ahead.
    let kept: Vec<usize> = {
        let mut held = hooks.lock().expect("the hooks");
        let (_, host, _) = held.as_mut().expect("hooks").windows();
        host.expect("a host")
            .plugins()
            .overlays()
            .markers
            .iter()
            .map(|m| m.path.len())
            .collect()
    };
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(
        (2..=200).contains(&kept[0]),
        "{kept:?} places of 4,096 drawn"
    );
    // Drawn: some hundreds of triangles for its 30 metres, not thousands for its 2 km (the test's
    // probe put away, so that only the path is counted).
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(false);
    let before = run.client.device.triangles;
    under_interface(&mut run);
    let drawn = run.client.device.triangles - before;
    assert!((10..1_000).contains(&drawn), "{drawn} triangles");
}
