//! Behaviour: none (tooling: the plugin interface's windows of a plugin's own drawing; the
//! conformance cases pin what a host must do with them)

use dereth_plugin_api::Value;
use dereth_primitives::Viewport;
use dereth_ui_overlay::{OverlayItem, OverlaySpace, OverlayTexture};

use crate::frame::{Cursor, Frame, MAX_WINDOWS};
use crate::lower::{self, Screen};
use crate::textures::{Textures, MAX_BYTES};

/// A list of the given vertices `(x, y, u, v, rgba)` and indices, written into `data`, as the
/// frame's value for it, with `commands`.
fn list(
    data: &mut Vec<u8>,
    vertices: &[(f32, f32, f32, f32, [u8; 4])],
    indices: &[u32],
    commands: Value,
) -> Value {
    let vat = data.len();
    for &(x, y, u, v, c) in vertices {
        for f in [x, y, u, v] {
            data.extend(f.to_le_bytes());
        }
        data.extend(c);
    }
    let iat = data.len();
    for i in indices {
        data.extend(i.to_le_bytes());
    }
    Value::map()
        .with(
            "vertices",
            Value::map()
                .with("at", i64::try_from(vat).unwrap())
                .with("len", i64::try_from(iat - vat).unwrap()),
        )
        .with(
            "indices",
            Value::map()
                .with("at", i64::try_from(iat).unwrap())
                .with("len", i64::try_from(data.len() - iat).unwrap()),
        )
        .with("commands", commands)
}

fn command(clip: [f64; 4], texture: i64, first: i64, count: i64) -> Value {
    Value::map()
        .with(
            "clip",
            clip.iter().map(|&c| Value::Num(c)).collect::<Vec<_>>(),
        )
        .with("texture", texture)
        .with("first", first)
        .with("count", count)
}

fn window(id: i64, rect: [f64; 4], lists: Vec<Value>) -> Value {
    Value::map()
        .with("id", id)
        .with(
            "rect",
            rect.iter().map(|&c| Value::Num(c)).collect::<Vec<_>>(),
        )
        .with("captures", Value::map().with("pointer", true))
        .with("cursor", "hand")
        .with("lists", lists)
}

/// A window 100 by 50 at (10, 20) holding one quad from (10, 20) to (110, 70), white, over
/// texture 7, clipped to the left half of the window.
fn one_quad() -> (Value, Vec<u8>) {
    let mut data = Vec::new();
    let w = [255, 255, 255, 255];
    let l = list(
        &mut data,
        &[
            (10.0, 20.0, 0.0, 0.0, w),
            (110.0, 20.0, 1.0, 0.0, w),
            (110.0, 70.0, 1.0, 1.0, w),
            (10.0, 70.0, 0.0, 1.0, w),
        ],
        &[0, 1, 2, 0, 2, 3],
        vec![command([10.0, 20.0, 60.0, 70.0], 7, 0, 6)].into(),
    );
    let frame = Value::map().with(
        "windows",
        vec![window(1, [10.0, 20.0, 100.0, 50.0], vec![l])],
    );
    (frame, data)
}

#[test]
fn a_frame_is_read_from_its_value_and_its_bytes() {
    let (v, data) = one_quad();
    let f = Frame::read(&v, &data).unwrap();
    assert_eq!(f.windows.len(), 1);
    let w = &f.windows[0];
    assert_eq!((w.id, w.cursor), (1, Cursor::Hand));
    assert!(w.captures.pointer && !w.captures.keyboard && !w.captures.text);
    assert_eq!(w.lists[0].vertices.len(), 4);
    assert_eq!(w.lists[0].vertices[2].x, 110.0);
    assert_eq!(w.lists[0].indices, [0, 1, 2, 0, 2, 3]);
    assert_eq!(w.lists[0].commands[0].texture, 7);
    assert_eq!(f.window_at(50.0, 30.0).map(|w| w.id), Some(1));
    assert_eq!(f.window_at(5.0, 30.0).map(|w| w.id), None);
}

/// Each way a frame can be wrong is refused, with what was wrong; nothing of it is kept.
#[test]
fn a_frame_that_does_not_fit_its_bytes_or_its_limits_is_refused() {
    let (v, data) = one_quad();
    let refused = |v: &Value, d: &[u8], says: &str| {
        let e = Frame::read(v, d).unwrap_err();
        assert!(e.contains(says), "{e} lacks {says:?}");
    };
    refused(&Value::map(), &data, "list of windows");
    refused(&v, &data[..data.len() - 4], "past the frame's bytes");
    // A command reaching past its indices, one naming a vertex the list lacks, and one of no
    // whole triangles.
    for (cmd, says) in [
        (
            command([0.0, 0.0, 9.0, 9.0], 7, 3, 6),
            "past its list's indices",
        ),
        (command([0.0, 0.0, 9.0, 9.0], 7, 0, 4), "no whole triangles"),
    ] {
        let mut d = Vec::new();
        let w = [0; 4];
        let l = list(
            &mut d,
            &[(0.0, 0.0, 0.0, 0.0, w); 4],
            &[0, 1, 2, 0, 2, 3],
            vec![cmd].into(),
        );
        refused(
            &Value::map().with("windows", vec![window(1, [0.0; 4], vec![l])]),
            &d,
            says,
        );
    }
    let mut d = Vec::new();
    let l = list(
        &mut d,
        &[(0.0, 0.0, 0.0, 0.0, [0; 4]); 2],
        &[0, 1, 2],
        vec![command([0.0; 4], 7, 0, 3)].into(),
    );
    refused(
        &Value::map().with("windows", vec![window(1, [0.0; 4], vec![l])]),
        &d,
        "a vertex its list lacks",
    );
    // Two windows of one id; more windows than a frame may have.
    let twice = Value::map().with(
        "windows",
        vec![window(1, [0.0; 4], vec![]), window(1, [0.0; 4], vec![])],
    );
    refused(&twice, &[], "two windows are numbered 1");
    let many: Vec<Value> = (0..=i64::try_from(MAX_WINDOWS).unwrap())
        .map(|i| window(i, [0.0; 4], vec![]))
        .collect();
    refused(
        &Value::map().with("windows", many),
        &[],
        "at most 64 windows",
    );
    // A cursor of no known name.
    let odd = Value::map().with(
        "windows",
        vec![window(1, [0.0; 4], vec![]).with("cursor", "spiral")],
    );
    refused(&odd, &[], "no cursor called");
}

#[test]
fn textures_are_made_filled_by_region_and_released() {
    let mut t = Textures::default();
    t.make(3, 4, 2, None).unwrap();
    assert_eq!(t.get(3).unwrap().rgba, vec![0; 32], "cleared");
    // The second row's middle two pixels.
    t.region(3, [1, 1, 2, 1], &[1, 2, 3, 4, 5, 6, 7, 8])
        .unwrap();
    let px = &t.get(3).unwrap().rgba;
    assert_eq!(&px[16..20], &[0; 4]);
    assert_eq!(&px[20..28], &[1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(&px[28..32], &[0; 4]);
    let (made, released) = t.take_changes();
    assert_eq!(made.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [3]);
    assert!(released.is_empty());
    assert!(t.take_changes().0.is_empty(), "taken once");
    assert!(t.release(3));
    assert_eq!(t.bytes(), 0);
    assert_eq!(t.take_changes().1, [3]);

    assert!(t.make(1, 0, 4, None).unwrap_err().contains("1 to 4096"));
    assert!(t.make(1, 4097, 1, None).is_err());
    assert!(t
        .make(1, 2, 2, Some(&[0; 15]))
        .unwrap_err()
        .contains("16 bytes"));
    t.make(1, 4, 4, None).unwrap();
    assert!(t
        .region(1, [3, 0, 2, 1], &[0; 8])
        .unwrap_err()
        .contains("not inside"));
    assert!(t
        .region(9, [0, 0, 1, 1], &[0; 4])
        .unwrap_err()
        .contains("no texture 9"));
    // Past the plugin's texture memory: four 4096 by 1024 strips is 64 MiB, a fifth is refused.
    let mut big = Textures::default();
    for id in 0..4 {
        big.make(id, 4096, 1024, None).unwrap();
    }
    assert_eq!(big.bytes(), MAX_BYTES);
    assert!(big.make(9, 1, 1, None).unwrap_err().contains("64 MiB"));
    // Replacing one counts it once.
    big.make(0, 4096, 1024, None).unwrap();
}

fn key(id: u32) -> Option<OverlayTexture> {
    (id == 7).then_some(OverlayTexture {
        space: OverlaySpace::Local,
        key: 0x7,
    })
}

/// A command becomes one batch: its indices' triangles, de-indexed, in clip space at the screen's
/// scale, white packed as the overlay packs it, inside its clip cut to its window, in screen
/// pixels.
#[test]
fn a_command_is_one_clipped_batch_in_clip_space_at_the_screens_scale() {
    let (v, data) = one_quad();
    let f = Frame::read(&v, &data).unwrap();
    let screen = Screen {
        width: 400,
        height: 200,
        scale: 2.0,
    };
    let items = lower::frame(&f, screen, &key);
    assert_eq!(items.len(), 1);
    let OverlayItem::Triangles {
        vertices,
        clip,
        texture,
        ..
    } = &items[0]
    else {
        panic!("triangles");
    };
    assert_eq!(texture.key, 7);
    assert_eq!(vertices.len(), 6);
    // (10, 20) logical is (20, 40) on a 400 by 200 screen: x -0.9, y 0.6.
    assert_eq!(vertices[0].position, [-0.9, 0.6, 0.0]);
    // (110, 70) is (220, 140): x 0.1, y -0.4; turned to face front, it is the triangle's second.
    let p = vertices[1].position;
    assert!(
        (p[0] - 0.1).abs() < 1e-6 && (p[1] + 0.4).abs() < 1e-6,
        "{p:?}"
    );
    assert_eq!(vertices[0].color, 0xFFFF_FFFF);
    assert_eq!(
        *clip,
        Some(Viewport {
            x: 20,
            y: 40,
            width: 100,
            height: 100
        })
    );
}

/// A clip is cut to its window and to the screen; one that leaves nothing, and a texture the
/// caller does not know, draw nothing.
#[test]
fn a_clip_is_cut_to_its_window_and_a_command_that_cannot_draw_draws_nothing() {
    let mut data = Vec::new();
    let w = [10, 20, 30, 128];
    let quad = [
        (0.0, 0.0, 0.0, 0.0, w),
        (300.0, 0.0, 1.0, 0.0, w),
        (300.0, 300.0, 1.0, 1.0, w),
    ];
    let l = list(
        &mut data,
        &quad,
        &[0, 1, 2],
        vec![
            // Past the window on every side: cut to the window, which the screen cuts again.
            command([-50.0, -50.0, 500.0, 500.0], 7, 0, 3),
            // Outside the window: nothing.
            command([0.0, 0.0, 5.0, 5.0], 7, 0, 3),
            // A texture the caller does not know: nothing.
            command([10.0, 10.0, 90.0, 90.0], 8, 0, 3),
        ]
        .into(),
    );
    let v = Value::map().with(
        "windows",
        vec![window(1, [10.0, 10.0, 200.0, 80.0], vec![l])],
    );
    let f = Frame::read(&v, &data).unwrap();
    let screen = Screen {
        width: 160,
        height: 120,
        scale: 1.0,
    };
    let items = lower::frame(&f, screen, &key);
    assert_eq!(items.len(), 1);
    let OverlayItem::Triangles { clip, vertices, .. } = &items[0] else {
        panic!("triangles");
    };
    assert_eq!(
        *clip,
        Some(Viewport {
            x: 10,
            y: 10,
            width: 150,
            height: 80
        }),
        "the window's left and top, the screen's right, the window's bottom"
    );
    // Straight alpha kept: 0x80 alpha, then red, green, blue.
    assert_eq!(vertices[0].color, 0x800A_141E);
}

/// A plugin's triangles are drawn whichever way they wind: each one lowered winds
/// counter-clockwise in clip space, as the overlay draws only those, from either winding.
#[test]
fn triangles_of_either_winding_are_lowered_facing_front() {
    let w = [255, 255, 255, 255];
    let corners = [
        (10.0, 20.0, 0.0, 0.0, w),
        (110.0, 20.0, 1.0, 0.0, w),
        (110.0, 70.0, 1.0, 1.0, w),
        (10.0, 70.0, 0.0, 1.0, w),
    ];
    let screen = Screen {
        width: 400,
        height: 200,
        scale: 1.0,
    };
    for indices in [[0, 1, 2, 0, 2, 3], [0, 2, 1, 0, 3, 2]] {
        let mut data = Vec::new();
        let l = list(
            &mut data,
            &corners,
            &indices,
            vec![command([0.0, 0.0, 400.0, 200.0], 7, 0, 6)].into(),
        );
        let v = Value::map().with(
            "windows",
            vec![window(1, [0.0, 0.0, 400.0, 200.0], vec![l])],
        );
        let f = Frame::read(&v, &data).unwrap();
        let items = lower::frame(&f, screen, &key);
        let OverlayItem::Triangles { vertices, .. } = &items[0] else {
            panic!("triangles");
        };
        for t in vertices.as_chunks::<3>().0 {
            let [a, b, c] = [t[0].position, t[1].position, t[2].position];
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            assert!(area > 0.0, "{indices:?}: {area}");
        }
    }
}

mod routing {
    use dereth_plugin_api::{Event, Value};

    use crate::frame::{Captures, Command, DrawList, Frame, Rect, Vertex, Window};
    use crate::route::{Button, Mods, Router};
    use crate::textures::Textures;

    /// The textures every window here is drawn with: 1, opaque white; 2, wholly transparent.
    fn textures() -> Textures {
        let mut t = Textures::default();
        t.make(1, 1, 1, Some(&[255; 4])).unwrap();
        t.make(2, 1, 1, None).unwrap();
        t
    }

    /// One quad over the whole of `rect`, of vertex alpha `alpha`, over `texture`.
    fn quad(rect: [f32; 4], alpha: u8, texture: u32) -> DrawList {
        let [x, y, w, h] = rect;
        let corner = |x, y, u, v| Vertex {
            x,
            y,
            u,
            v,
            rgba: [255, 255, 255, alpha],
        };
        DrawList {
            vertices: vec![
                corner(x, y, 0.0, 0.0),
                corner(x + w, y, 1.0, 0.0),
                corner(x + w, y + h, 1.0, 1.0),
                corner(x, y + h, 0.0, 1.0),
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            commands: vec![Command {
                clip: [x, y, x + w, y + h],
                texture,
                first: 0,
                count: 6,
                base: 0,
            }],
        }
    }

    /// A window drawn opaque all over its rectangle.
    fn win(id: u32, rect: [f32; 4], pointer: bool, keyboard: bool, text: bool) -> Window {
        Window {
            lists: vec![quad(rect, 255, 1)],
            ..bare(id, rect, pointer, keyboard, text)
        }
    }

    /// A window that draws nothing.
    fn bare(id: u32, rect: [f32; 4], pointer: bool, keyboard: bool, text: bool) -> Window {
        Window {
            id,
            rect: Rect {
                x: rect[0],
                y: rect[1],
                w: rect[2],
                h: rect[3],
            },
            captures: Captures {
                pointer,
                keyboard,
                text,
            },
            cursor: crate::Cursor::Hand,
            text_rect: None,
            lists: Vec::new(),
        }
    }

    /// Each event told, as `plugin window kind`.
    fn told(out: &[(String, Event)]) -> Vec<String> {
        out.iter()
            .map(|(p, e)| {
                let w = e.data.get("window").as_i64().unwrap_or(-1);
                let kind = e.data.get("kind").as_str().unwrap_or("?").to_owned();
                let extra = match e.data.get("key") {
                    Value::Str(k) => format!(" {k}"),
                    _ => match e.data.get("text") {
                        Value::Str(t) => format!(" {t}"),
                        _ => String::new(),
                    },
                };
                format!("{p} {w} {kind}{extra}")
            })
            .collect()
    }

    /// Plugin `a` has window 1 at (0, 0, 100, 100), taking everything; plugin `b` has window 2 at
    /// (50, 50, 100, 100) over it, taking the pointer only, and window 3 at (200, 0, 50, 50),
    /// taking nothing.
    fn frames() -> (Frame, Frame) {
        (
            Frame {
                windows: vec![win(1, [0.0, 0.0, 100.0, 100.0], true, true, true)],
            },
            Frame {
                windows: vec![
                    win(2, [50.0, 50.0, 100.0, 100.0], true, false, false),
                    win(3, [200.0, 0.0, 50.0, 50.0], false, false, false),
                ],
            },
        )
    }

    /// The pointer goes to the frontmost window under it that takes it, a window that does not is
    /// passed through, and leaving a window tells it.
    #[test]
    fn the_pointer_goes_to_the_frontmost_window_that_takes_it() {
        let (a, b) = frames();
        let t = textures();
        let stack = [("a".to_owned(), (&a, &t)), ("b".to_owned(), (&b, &t))];
        let mut r = Router::default();
        let (out, taken) = r.moved(&stack, 60.0, 60.0);
        assert!(taken);
        assert_eq!(told(&out), ["b 2 move"]);
        let (out, taken) = r.moved(&stack, 10.0, 10.0);
        assert!(taken);
        assert_eq!(told(&out), ["b 2 left", "a 1 move"]);
        let (out, taken) = r.moved(&stack, 210.0, 10.0);
        assert!(!taken, "a window that takes no pointer is passed through");
        assert_eq!(told(&out), ["a 1 left"]);
        let (out, taken) = r.wheel(&stack, 1.0);
        assert!(!taken && out.is_empty());
    }

    /// A press focuses its window, brings its plugin to the front and holds the pointer for it,
    /// wherever it goes, until the last button comes up; a press off every window takes the focus
    /// away and is the game's.
    #[test]
    fn a_press_focuses_its_window_and_holds_the_pointer_until_released() {
        let (a, b) = frames();
        let t = textures();
        let mut stack = vec![("a".to_owned(), (&a, &t)), ("b".to_owned(), (&b, &t))];
        let mut r = Router::default();
        r.moved(&stack, 10.0, 10.0);
        let (out, taken) = r.button(&stack, Button::Left, true);
        assert!(taken);
        assert_eq!(told(&out), ["a 1 focus", "a 1 down"]);
        assert_eq!(r.focus().map(|t| t.window), Some(1));
        // Brought to the front: a is drawn after b now.
        r.order(&mut stack);
        assert_eq!(stack[1].0, "a");
        let (out, taken) = r.moved(&stack, 400.0, 300.0);
        assert!(taken, "held, far outside");
        assert_eq!(told(&out), ["a 1 move"]);
        r.button(&stack, Button::Right, true);
        let (out, _) = r.button(&stack, Button::Left, false);
        assert_eq!(told(&out), ["a 1 up"]);
        let (out, taken) = r.button(&stack, Button::Right, false);
        assert!(taken);
        assert_eq!(told(&out), ["a 1 up"]);
        // Let go: the next press off every window is the game's, and takes the focus away.
        r.moved(&stack, 400.0, 300.0);
        let (out, taken) = r.button(&stack, Button::Left, true);
        assert!(!taken);
        assert_eq!(told(&out), ["a 1 blur"]);
        assert!(r.focus().is_none());
        let (_, taken) = r.button(&stack, Button::Left, false);
        assert!(!taken);
    }

    /// Keys go to the focused window only while it takes the keyboard, and text only while it
    /// takes text; Escape goes to it once and a second takes the focus back to the game.
    #[test]
    fn keys_and_text_go_to_the_focused_window_while_it_takes_them() {
        let (a, b) = frames();
        let t = textures();
        let stack = [("a".to_owned(), (&a, &t)), ("b".to_owned(), (&b, &t))];
        let mut r = Router::default();
        let m = Mods::default();
        assert!(!r.key(&stack, "w", true, m).1, "no focus: the game's");
        // Window 2 takes the pointer but not the keyboard.
        r.moved(&stack, 120.0, 120.0);
        r.button(&stack, Button::Left, true);
        r.button(&stack, Button::Left, false);
        assert_eq!(r.focus().map(|t| t.window), Some(2));
        assert!(!r.key(&stack, "w", true, m).1);
        assert!(!r.text(&stack, "w").1);
        assert!(r.text_wanted(&stack).is_none());
        // Window 1 takes both.
        r.moved(&stack, 10.0, 10.0);
        r.button(&stack, Button::Left, true);
        r.button(&stack, Button::Left, false);
        assert_eq!(r.text_wanted(&stack), Some(None));
        let (out, taken) = r.key(&stack, "w", true, m);
        assert!(taken);
        assert_eq!(told(&out), ["a 1 key w"]);
        let (out, taken) = r.text(&stack, "w\r");
        assert!(taken);
        assert_eq!(told(&out), ["a 1 text w"]);
        assert!(
            r.text(&stack, "\u{8}").1,
            "a control character alone is still taken"
        );
        let (out, _) = r.paste(&stack, "pasted");
        assert_eq!(told(&out), ["a 1 paste pasted"]);
        let (out, taken) = r.key(&stack, "escape", true, m);
        assert!(taken);
        assert_eq!(told(&out), ["a 1 key escape"]);
        assert!(r.key(&stack, "escape", false, m).1);
        let (out, taken) = r.key(&stack, "escape", true, m);
        assert!(taken);
        assert_eq!(told(&out), ["a 1 blur"]);
        assert!(!r.key(&stack, "w", true, m).1, "back to the game");
    }

    /// A focused window no longer drawn takes nothing, and a plugin forgotten is told nothing.
    #[test]
    fn a_window_gone_or_a_plugin_forgotten_takes_nothing() {
        let (a, b) = frames();
        let t = textures();
        let stack = [("a".to_owned(), (&a, &t)), ("b".to_owned(), (&b, &t))];
        let mut r = Router::default();
        r.moved(&stack, 10.0, 10.0);
        r.button(&stack, Button::Left, true);
        let empty = Frame::default();
        let gone = [("a".to_owned(), (&empty, &t)), ("b".to_owned(), (&b, &t))];
        assert!(!r.key(&gone, "w", true, Mods::default()).1);
        r.forget("a");
        assert!(r.focus().is_none());
        let (out, taken) = r.moved(&stack, 400.0, 300.0);
        assert!(!taken && out.is_empty(), "{:?}", told(&out));
    }

    /// A window takes the pointer only where it is drawn: where it draws nothing, or nothing but
    /// what is transparent or too faint to see (by its texture or its vertices' color), the
    /// pointer passes through it to the window behind, or to the game.
    #[test]
    fn the_pointer_passes_through_where_a_window_draws_nothing_to_be_seen() {
        let t = textures();
        let screen = [0.0, 0.0, 800.0, 600.0];
        let small = [100.0, 100.0, 50.0, 50.0];
        let veils = [
            ("nothing drawn", bare(9, screen, true, true, true)),
            (
                "a transparent texture",
                Window {
                    lists: vec![quad(screen, 255, 2)],
                    ..bare(9, screen, true, true, true)
                },
            ),
            (
                "transparent vertices",
                Window {
                    lists: vec![quad(screen, 0, 1)],
                    ..bare(9, screen, true, true, true)
                },
            ),
            (
                "vertices too faint to see",
                Window {
                    lists: vec![quad(screen, 1, 1)],
                    ..bare(9, screen, true, true, true)
                },
            ),
            (
                "a texture never made",
                Window {
                    lists: vec![quad(screen, 255, 3)],
                    ..bare(9, screen, true, true, true)
                },
            ),
        ];
        for (how, veil) in veils {
            let back = Frame {
                windows: vec![win(1, small, true, false, false)],
            };
            let front = Frame {
                windows: vec![veil],
            };
            let stack = [
                ("a".to_owned(), (&back, &t)),
                ("z".to_owned(), (&front, &t)),
            ];
            let mut r = Router::default();
            let (out, taken) = r.moved(&stack, 120.0, 120.0);
            assert!(taken, "{how}");
            assert_eq!(told(&out), ["a 1 move"], "{how}: the window behind");
            let (out, taken) = r.moved(&stack, 400.0, 300.0);
            assert!(!taken, "{how}: the game's");
            assert_eq!(told(&out), ["a 1 left"], "{how}");
            let (out, taken) = r.button(&stack, Button::Left, true);
            assert!(!taken && out.is_empty(), "{how}: {:?}", told(&out));
            assert!(r.focus().is_none(), "{how}");
            r.button(&stack, Button::Left, false);
            assert!(Router::window_at(&stack, 400.0, 300.0).is_none(), "{how}");
            assert_eq!(
                Router::window_at(&stack, 120.0, 120.0).map(|w| (w.plugin, w.window)),
                Some(("a".to_owned(), 1)),
                "{how}"
            );
        }
    }

    /// A window is drawn where a texture partly transparent shows something, as it is sampled
    /// (linearly, clamped at its edges), and not where it shows nothing; nor outside its
    /// command's clip, however its triangles reach.
    #[test]
    fn a_window_is_drawn_where_its_texture_shows_something() {
        let mut t = Textures::default();
        // Two texels across: the left opaque, the right transparent.
        t.make(4, 2, 1, Some(&[255, 255, 255, 255, 0, 0, 0, 0]))
            .unwrap();
        let rect = [0.0, 0.0, 100.0, 10.0];
        let w = Window {
            lists: vec![quad(rect, 255, 4)],
            ..bare(1, rect, true, false, false)
        };
        assert!(w.drawn_at(10.0, 5.0, &t), "the opaque texel");
        assert!(
            w.drawn_at(50.0, 5.0, &t),
            "between the two, a blend of them"
        );
        assert!(!w.drawn_at(80.0, 5.0, &t), "the transparent texel alone");
        assert!(!w.drawn_at(150.0, 5.0, &t), "outside the window");
        let mut clipped = w.clone();
        clipped.lists[0].commands[0].clip = [0.0, 0.0, 5.0, 10.0];
        assert!(clipped.drawn_at(2.0, 5.0, &t));
        assert!(!clipped.drawn_at(10.0, 5.0, &t), "outside its clip");
    }

    /// A window counts as drawn only where what it draws is at least the visible minimum, an
    /// alpha of one eighth: the texture's alpha times the vertices', either of them faint enough
    /// to bring it under.
    #[test]
    fn a_window_counts_as_drawn_only_at_the_visible_minimum() {
        let rect = [0.0, 0.0, 10.0, 10.0];
        let mut t = Textures::default();
        // One texel each: opaque, and alpha 31 and 32 of 255, either side of one eighth.
        t.make(1, 1, 1, Some(&[255; 4])).unwrap();
        t.make(5, 1, 1, Some(&[255, 255, 255, 31])).unwrap();
        t.make(6, 1, 1, Some(&[255, 255, 255, 32])).unwrap();
        let drawn = |alpha: u8, texture: u32| {
            Window {
                lists: vec![quad(rect, alpha, texture)],
                ..bare(1, rect, true, false, false)
            }
            .drawn_at(5.0, 5.0, &t)
        };
        assert!(drawn(255, 1));
        assert!(drawn(32, 1), "vertices at 32 of 255, just over one eighth");
        assert!(!drawn(31, 1), "vertices at 31 of 255, just under");
        assert!(!drawn(1, 1), "vertices at 1 of 255");
        assert!(drawn(255, 6), "a texture at 32 of 255");
        assert!(!drawn(255, 5), "a texture at 31 of 255");
        assert!(!drawn(128, 6), "each over one eighth, together under it");
    }
}
