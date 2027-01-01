//! The look: every text can be read on its ground, and the marks are told apart by everyone.

use egui::{pos2, vec2, Color32, Context, Event, Pos2, RawInput, Rect, ScrollArea, Shape, Theme};
use lyceum_widgets::theme::{self, Look, Mark, DARK, LIGHT};
use lyceum_widgets::Icon;

fn linear(c: Color32) -> [f64; 3] {
    [c.r(), c.g(), c.b()].map(|v| {
        let v = f64::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            #[allow(clippy::disallowed_methods)] // measured, not drawn
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// How much two colors stand out from each other, from 1 to 21, as the web's rules for readable
/// text measure it.
fn contrast(a: Color32, b: Color32) -> f64 {
    let light = |c| {
        let [r, g, b] = linear(c);
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}

/// The names of the two looks, for a message.
const LOOKS: [(&str, &Look); 2] = [("light", &LIGHT), ("dark", &DARK)];

#[test]
fn text_can_be_read_on_every_ground_it_stands_on() {
    for (name, look) in LOOKS {
        let grounds = [look.panel, look.paper, look.header, look.hover, look.select];
        for ground in grounds {
            for (ink, least) in [(look.text, 7.0), (look.weak, 4.5)] {
                let c = contrast(ink, ground);
                assert!(c >= least, "{name}: {ink:?} on {ground:?}: {c:.1}");
            }
        }
        // A hint, and what can't be used now, may be fainter.
        assert!(contrast(look.faint, look.paper) >= 2.8, "{name}");
        assert!(contrast(look.accent, look.paper) >= 4.5, "{name}");
        assert!(contrast(look.on_accent, look.accent) >= 4.5, "{name}");
        for mark in Mark::ALL {
            let tone = look.tone(mark);
            assert!(contrast(tone.ink, tone.wash) >= 4.5, "{name}: {mark:?}");
            assert!(contrast(tone.ink, look.paper) >= 4.5, "{name}: {mark:?}");
            assert!(contrast(look.text, tone.wash) >= 7.0, "{name}: {mark:?}");
        }
    }
}

/// What people who lack one kind of the eye's three color cells see of a color (Viénot, Brettel
/// and Mollon's matrices for the first two, on linear light).
const EYES: [(&str, [[f64; 3]; 3]); 4] = [
    (
        "all three",
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    ),
    (
        "no red",
        [
            [0.11238, 0.88762, 0.0],
            [0.11238, 0.88762, 0.0],
            [0.00401, -0.00401, 1.0],
        ],
    ),
    (
        "no green",
        [
            [0.29275, 0.70725, 0.0],
            [0.29275, 0.70725, 0.0],
            [-0.02234, 0.02234, 1.0],
        ],
    ),
    (
        "no blue",
        [
            [1.0, 0.14461, -0.14461],
            [0.0, 0.85924, 0.14076],
            [0.0, 0.85924, 0.14076],
        ],
    ),
];

/// A color where equal steps look equal (Oklab), times a hundred.
fn seen(c: Color32, eye: &[[f64; 3]; 3]) -> [f64; 3] {
    let rgb = linear(c);
    let mul = |m: &[[f64; 3]; 3], v: [f64; 3]| -> [f64; 3] {
        std::array::from_fn(|i| (0..3).map(|j| m[i][j] * v[j]).sum())
    };
    let rgb = mul(eye, rgb).map(|v| v.clamp(0.0, 1.0));
    let lms = mul(
        &[
            [0.412_221_470_8, 0.536_332_536_3, 0.051_445_994_1],
            [0.211_903_498_2, 0.680_699_545_1, 0.107_396_956_6],
            [0.088_302_461_9, 0.281_718_837_6, 0.629_978_700_5],
        ],
        rgb,
    );
    #[allow(clippy::disallowed_methods)] // measured, not drawn
    let lms = lms.map(f64::cbrt);
    mul(
        &[
            [21.045_425_53, 79.361_778_50, -0.407_204_68],
            [197.799_849_51, -242.859_220_50, 45.059_370_99],
            [2.590_403_71, 78.277_176_62, -80.867_576_60],
        ],
        lms,
    )
}

/// How far two of these are apart: a step of two or three is the least one sees.
fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

#[test]
fn the_marks_are_told_apart_by_people_who_see_fewer_colors() {
    for (name, look) in LOOKS {
        for (eye, matrix) in &EYES {
            for (i, a) in Mark::ALL.iter().enumerate() {
                for b in &Mark::ALL[i + 1..] {
                    // What needs an answer is told from the others by its place and its sign.
                    if *b == Mark::Ask {
                        continue;
                    }
                    let (x, y) = (
                        seen(look.tone(*a).ink, matrix),
                        seen(look.tone(*b).ink, matrix),
                    );
                    let far = apart(x, y);
                    assert!(far >= 10.0, "{name}, {eye}: {a:?} and {b:?}: {far:.1}");
                }
            }
        }
    }
}

#[test]
fn every_mark_has_a_shape_and_words_of_its_own() {
    for (i, a) in Mark::ALL.iter().enumerate() {
        for b in &Mark::ALL[i + 1..] {
            assert_ne!(Icon::of(*a), Icon::of(*b));
            assert_ne!(a.words(), b.words());
        }
    }
}

/// The handle of the bar of a page that scrolls, and its color on the page, with the pointer here.
fn handle(ctx: &Context, page: Color32, pointer: Pos2) -> (Rect, Color32) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(200.0, 300.0))),
        events: vec![Event::PointerMoved(pointer)],
        ..RawInput::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| ui.allocate_space(vec2(50.0, 900.0)));
    });
    out.textures_delta.clear();
    let mut seen = out.shapes.into_iter().filter_map(|s| match s.shape {
        Shape::Rect(r) if r.fill.a() > 0 && r.rect.min.x > 150.0 => Some((r.rect, r.fill)),
        _ => None,
    });
    let (rect, color) = seen.next().expect("a bar");
    assert_eq!(seen.next(), None, "it has no ground");
    (rect, page.blend(color))
}

/// A page and a form scroll with egui's own bar, beside tables and lists that draw theirs.
#[test]
fn every_bar_has_the_colors_of_the_look() {
    for (name, look) in LOOKS {
        let ctx = Context::default();
        theme::put_on(&ctx);
        ctx.set_theme(match name {
            "dark" => Theme::Dark,
            _ => Theme::Light,
        });
        let near = |a: Color32, b: Color32| {
            let far = apart(seen(a, &EYES[0].1), seen(b, &EYES[0].1));
            assert!(far < 3.0, "{name}: {a:?}, not {b:?}: {far:.1}");
        };
        let (rect, at_rest) = handle(&ctx, look.panel, pos2(50.0, 50.0));
        near(at_rest, look.edge);
        handle(&ctx, look.panel, rect.center());
        let (_, under_the_pointer) = handle(&ctx, look.panel, rect.center());
        near(under_the_pointer, look.faint);
    }
}

/// The bars an icon is made of, on a display of this scale.
fn bars(icon: Icon, size: f32, scale: f32) -> Vec<Rect> {
    let ctx = Context::default();
    let mut input = RawInput::default();
    let root = input.viewports.entry(input.viewport_id).or_default();
    root.native_pixels_per_point = Some(scale);
    let mut out = ctx.run_ui(input, |ui| {
        // A place that is no whole pixel on most displays.
        icon.paint(ui.painter(), pos2(30.3, 20.7), size, Color32::RED);
    });
    out.textures_delta.clear();
    out.shapes
        .into_iter()
        .filter_map(|s| match s.shape {
            Shape::Rect(r) => Some(r.rect),
            _ => None,
        })
        .collect()
}

/// What is new and what is taken out are told apart by one bar of a few pixels.
#[test]
fn a_plus_is_a_cross_and_a_minus_is_none_at_every_size_and_scale() {
    for size in [8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0] {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
            let told = format!("{size} at scale {scale}");
            assert_eq!(bars(Icon::Minus, size, scale).len(), 1, "{told}");
            let plus = bars(Icon::Plus, size, scale);
            assert_eq!(plus.len(), 2, "{told}");
            let (across, down) = (plus[0], plus[1]);
            let pixel = 0.9 / scale;
            assert!(across.height() >= pixel && down.width() >= pixel, "{told}");
            assert!((across.center() - down.center()).length() < 0.01, "{told}");
            assert!((across.width() - down.height()).abs() < 0.01, "{told}");
            assert!(across.width() >= 2.5 * down.width(), "{told}");
        }
    }
}
