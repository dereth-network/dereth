//! The display: an exclusive full screen the system refuses goes windowed, and the 3D view a
//! display shrink took is kept and put back when the display is that size again.

use dereth_plugin_host_retail::hooks::on_frame;
use dereth_plugin_host_retail::table::Table;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// A presentation request: `width`×`height`, windowed or exclusive full screen, with a refresh
/// rate and a way of waiting for the refresh.
fn request(
    width: u32,
    height: u32,
    windowed: bool,
    refresh: u32,
    interval: u32,
) -> dereth_plugin_host_retail::fullscreen::Request {
    let mut r = [0u32; dereth_plugin_host_retail::fullscreen::WORDS];
    r[0] = width;
    r[1] = height;
    r[2] = 22; // a back buffer of 32 bits a pixel
    r[3] = 1;
    r[6] = 1;
    r[8] = u32::from(windowed);
    r[9] = 1;
    r[10] = 75;
    r[12] = refresh;
    r[13] = interval;
    r
}

/// A device that refuses exclusive full screen as an invalid call and takes every windowed
/// request, keeping each request it is asked.
fn refusing_device(
    asked: &std::cell::RefCell<Vec<dereth_plugin_host_retail::fullscreen::Request>>,
) -> impl FnMut(&dereth_plugin_host_retail::fullscreen::Request) -> i32 + '_ {
    move |r| {
        asked.borrow_mut().push(*r);
        if r[8] == 0 {
            dereth_plugin_host_retail::fullscreen::INVALID_CALL
        } else {
            0
        }
    }
}

/// Where the system refuses exclusive full screen, the full-screen fallback asks again windowed
/// at the same size (no refresh rate of its own, a way of waiting a window may have, everything
/// else as asked) and gives the client the windowed answer; every later exclusive request goes
/// windowed at once. A windowed request is passed on as asked.
/// Behaviour: plugins.retail.the-full-screen-fallback-goes-windowed-where-exclusive-full-screen-is-refused
#[test]
fn the_full_screen_fallback_asks_again_windowed_where_exclusive_full_screen_is_refused() {
    use dereth_plugin_host_retail::fullscreen::{windowed, Fallback};
    let asked = std::cell::RefCell::new(Vec::new());
    let mut f = Fallback::new(true, false);
    // Windowed: as asked, nothing said.
    let w = request(800, 600, true, 0, 0);
    assert_eq!(f.present(&w, refusing_device(&asked)), (0, None));
    assert_eq!(asked.take(), [w]);
    // Exclusive, refused: asked again windowed, the windowed answer the client's.
    let x = request(1920, 1080, false, 60, 8);
    let (hr, line) = f.present(&x, refusing_device(&asked));
    assert_eq!(hr, 0);
    assert_eq!(
        line.as_deref(),
        Some("full-screen fallback: exclusive full screen at 1920x1080 was refused, so windowed at 1920x1080")
    );
    let mut expected = x;
    expected[8] = 1;
    expected[12] = 0;
    expected[13] = 1;
    assert_eq!(asked.take(), [x, expected]);
    assert_eq!(windowed(&x), expected);
    // The ways of waiting a window may have are kept.
    for interval in [0, 1, 0x8000_0000] {
        assert_eq!(
            windowed(&request(1920, 1080, false, 60, interval))[13],
            interval
        );
    }
    // Later: windowed at once, said no more at the same size, and said at another.
    let (hr, line) = f.present(&x, refusing_device(&asked));
    assert_eq!((hr, line), (0, None));
    assert_eq!(asked.take(), [expected]);
    let y = request(1024, 768, false, 0, 0);
    let (hr, line) = f.present(&y, refusing_device(&asked));
    assert_eq!(hr, 0);
    assert_eq!(
        line.as_deref(),
        Some("full-screen fallback: windowed at 1024x768 in place of exclusive full screen")
    );
    assert_eq!(asked.take(), [windowed(&y)]);
}

/// The fallback changes only a refusal of exclusive full screen as an invalid call: a device lost
/// for now or any other failure is the device's answer, untouched, for the client's own retries
/// and messages. With the fix off, a refusal is the client's, and said once.
/// Behaviour: plugins.retail.the-full-screen-fallback-goes-windowed-where-exclusive-full-screen-is-refused
#[test]
fn the_full_screen_fallback_leaves_every_other_answer_and_is_nothing_when_off() {
    use dereth_plugin_host_retail::fullscreen::{Fallback, INVALID_CALL};
    const DEVICE_LOST: i32 = 0x8876_0868_u32 as i32;
    const OUT_OF_MEMORY: i32 = 0x8876_017C_u32 as i32;
    let x = request(1920, 1080, false, 60, 1);
    for answer in [DEVICE_LOST, OUT_OF_MEMORY, 0] {
        let mut f = Fallback::new(true, false);
        let mut calls = 0;
        let got = f.present(&x, |_| {
            calls += 1;
            answer
        });
        assert_eq!((got, calls), ((answer, None), 1), "{answer:#x}");
    }
    // A windowed request refused is refused: never asked again.
    let mut f = Fallback::new(true, false);
    let mut calls = 0;
    let w = request(1920, 1080, true, 0, 1);
    let got = f.present(&w, |_| {
        calls += 1;
        INVALID_CALL
    });
    assert_eq!((got, calls), ((INVALID_CALL, None), 1));
    // Off: the refusal is the client's, said once, never asked again windowed.
    let asked = std::cell::RefCell::new(Vec::new());
    let mut f = Fallback::new(false, false);
    let (hr, line) = f.present(&x, refusing_device(&asked));
    assert_eq!(hr, INVALID_CALL);
    assert_eq!(
        line.as_deref(),
        Some("full-screen fallback: exclusive full screen at 1920x1080 was refused, and the fix is off")
    );
    assert_eq!(f.present(&x, refusing_device(&asked)), (INVALID_CALL, None));
    assert_eq!(asked.take(), [x, x]);
}

/// A test's refusal (`--refuse-exclusive`) never asks the device for exclusive full screen: every
/// such request is refused as an invalid call, as a system that refuses it would; the fallback
/// then goes windowed, or, with the fix off, the client has its refusal.
/// Behaviour: plugins.retail.the-full-screen-fallback-goes-windowed-where-exclusive-full-screen-is-refused
#[test]
fn a_tests_refusal_never_asks_the_device_for_exclusive_full_screen() {
    use dereth_plugin_host_retail::fullscreen::{Fallback, INVALID_CALL};
    let x = request(1024, 768, false, 0, 0);
    for on in [true, false] {
        let asked = std::cell::RefCell::new(Vec::new());
        let mut f = Fallback::new(on, true);
        let first = f.present(&x, refusing_device(&asked)).0;
        let second = f.present(&x, refusing_device(&asked)).0;
        assert!(asked.borrow().iter().all(|r| r[8] != 0), "on {on}");
        if on {
            assert_eq!((first, second, asked.borrow().len()), (0, 0, 2));
        } else {
            assert_eq!((first, second), (INVALID_CALL, INVALID_CALL));
            assert!(asked.borrow().is_empty());
        }
    }
}

/// A display `w`×`h` and a 3D view `vw`×`vh` at `x`,`y`.
fn seen(
    w: i32,
    h: i32,
    x: i32,
    y: i32,
    vw: i32,
    vh: i32,
) -> dereth_plugin_host_retail::viewfit::Seen {
    dereth_plugin_host_retail::viewfit::Seen {
        display: (w, h),
        view: dereth_plugin_host_retail::viewfit::ViewBox {
            x,
            y,
            width: vw,
            height: vh,
        },
    }
}

/// The view fit keeps the 3D view a display shrink took, with the display's size then, and puts
/// it back when the display is that size again; once the view is back, nothing is kept.
/// Behaviour: plugins.retail.the-view-fit-puts-the-view-back-after-a-display-shrink-it-saw
#[test]
fn the_view_fit_keeps_the_view_a_display_shrink_took_and_puts_it_back_when_the_display_grows() {
    use dereth_plugin_host_retail::viewfit::{Act, ViewFit};
    let mut f = ViewFit::new(None);
    let full = seen(1920, 1080, 0, 0, 1920, 900);
    assert_eq!(f.seen(full, 0.0).act, Act::Nothing);
    // The display shrinks, the view with it: the view as it was is kept.
    let out = f.seen(seen(800, 600, 0, 0, 800, 420), 0.5);
    assert!(out.kept_changed);
    assert_eq!(
        out.said,
        ["view fit: the display went from 1920x1080 to 800x600 and the 3D view with it; 1920x900 at 0,0 is kept to put back"]
    );
    assert_eq!(
        f.kept().map(|k| (k.display, k.view)),
        Some(((1920, 1080), full.view))
    );
    // Still small: nothing to do.
    assert_eq!(
        f.seen(seen(800, 600, 0, 0, 800, 420), 1.0).act,
        Act::Nothing
    );
    // The display grows back, the view stays small: the client's own laying out is waited for,
    // then the view put back.
    let stays = seen(1920, 1080, 0, 0, 800, 420);
    assert_eq!(f.seen(stays, 1.5).act, Act::Nothing);
    assert_eq!(f.seen(stays, 3.0).act, Act::Nothing);
    let out = f.seen(stays, 4.0);
    assert_eq!(out.act, Act::PutBack(full.view));
    // Back: said, and nothing kept.
    let out = f.seen(full, 4.5);
    assert_eq!(out.act, Act::Nothing);
    assert!(out.kept_changed);
    assert_eq!(
        out.said,
        ["view fit: the 3D view is back at 1920x900 at 0,0"]
    );
    assert_eq!(f.kept(), None);
    // A display shrink the view fits within keeps nothing; nor does a display growing with the
    // view.
    let mut f = ViewFit::new(None);
    f.seen(seen(1920, 1080, 0, 0, 640, 480), 0.0);
    let out = f.seen(seen(1024, 768, 0, 0, 640, 480), 0.5);
    assert!(!out.kept_changed && f.kept().is_none());
    let out = f.seen(seen(1920, 1080, 0, 0, 1920, 900), 1.0);
    assert!(!out.kept_changed && f.kept().is_none());
    // A view the client grows only part of the way with the display is still put back.
    let mut f = ViewFit::new(None);
    f.seen(full, 0.0);
    f.seen(seen(800, 600, 0, 0, 800, 420), 0.5);
    let partway = seen(1920, 1080, 0, 0, 1200, 700);
    assert_eq!(f.seen(partway, 1.0).act, Act::Nothing);
    let out = f.seen(partway, 3.5);
    assert_eq!(
        (out.act, out.kept_changed),
        (Act::PutBack(full.view), false)
    );
}

/// A view the player sized is the player's: a change of the view with no display change around
/// it keeps nothing, and lets a kept size go; a view nobody shrank is never put anywhere.
/// Behaviour: plugins.retail.the-view-fit-puts-the-view-back-after-a-display-shrink-it-saw
#[test]
fn the_view_fit_leaves_a_view_the_player_sized_alone() {
    use dereth_plugin_host_retail::viewfit::{Act, ViewFit, WITH_THE_DISPLAY};
    let mut f = ViewFit::new(None);
    f.seen(seen(1920, 1080, 0, 0, 1920, 900), 0.0);
    let out = f.seen(seen(1920, 1080, 100, 50, 900, 600), 0.5);
    assert_eq!((out.act, out.kept_changed), (Act::Nothing, false));
    assert_eq!(f.kept(), None);
    // Kept after a shrink, then sized by the player well after the display changed: let go.
    let mut f = ViewFit::new(None);
    f.seen(seen(1920, 1080, 0, 0, 1920, 900), 0.0);
    f.seen(seen(800, 600, 0, 0, 800, 420), 0.5);
    assert!(f.kept().is_some());
    let later = 0.5 + WITH_THE_DISPLAY + 1.0;
    let out = f.seen(seen(800, 600, 0, 0, 700, 300), later);
    assert!(out.kept_changed);
    assert_eq!(
        out.said,
        ["view fit: the player sized the 3D view to 700x300 at 0,0, so the kept size is let go"]
    );
    assert_eq!(f.kept(), None);
    assert_eq!(
        f.seen(seen(1920, 1080, 0, 0, 700, 300), later + 1.0).act,
        Act::Nothing
    );
}

/// A view kept from an earlier login is put back at the first look once the display is its size,
/// not while it is smaller; one that will not go back is tried a few times, then left until the
/// next login.
/// Behaviour: plugins.retail.the-view-fit-puts-the-view-back-after-a-display-shrink-it-saw
#[test]
fn the_view_fit_puts_a_kept_view_back_at_a_login_and_gives_up_after_its_tries() {
    use dereth_plugin_host_retail::viewfit::{Act, Kept, ViewFit, TRIES};
    let full = seen(1920, 1080, 0, 0, 1920, 900);
    let kept = Kept {
        display: full.display,
        view: full.view,
    };
    let small = seen(1920, 1080, 0, 0, 800, 420);
    let mut f = ViewFit::new(Some(kept));
    assert_eq!(
        f.seen(seen(1280, 720, 0, 0, 800, 420), 0.0).act,
        Act::Nothing
    );
    let mut f = ViewFit::new(Some(kept));
    let mut acts = Vec::new();
    let mut said = Vec::new();
    for k in 0..6 {
        let out = f.seen(small, f64::from(k));
        acts.push(out.act);
        said.extend(out.said);
    }
    let tries = usize::try_from(TRIES).unwrap();
    assert!(acts[..tries].iter().all(|a| *a == Act::PutBack(full.view)));
    assert!(acts[tries..].iter().all(|a| *a == Act::Nothing));
    assert_eq!(
        said,
        ["view fit: the 3D view would not go back to 1920x900 at 0,0 after 3 tries; given up until the next login"]
    );
}

/// The player's file keeps each character's kept view, read back as written; what doesn't read
/// is left out.
/// Behaviour: plugins.retail.the-view-fit-puts-the-view-back-after-a-display-shrink-it-saw
#[test]
fn the_view_fits_file_keeps_each_characters_view() {
    use dereth_plugin_host_retail::viewfit::{kept_text, read_kept, Kept};
    let mut all = BTreeMap::new();
    for (name, s) in [
        ("+Kestrel", seen(1920, 1080, 0, 0, 1920, 900)),
        ("Other One", seen(2560, 1440, 10, 20, 1500, 1000)),
    ] {
        all.insert(
            name.to_owned(),
            Kept {
                display: s.display,
                view: s.view,
            },
        );
    }
    assert_eq!(read_kept(&kept_text(&all)), all);
    let mut text = kept_text(&all);
    text.push_str("\n[\"Broken\"]\ndisplay = [1]\nview = [0, 0, 1, 1]\n");
    assert_eq!(read_kept(&text), all);
    assert!(read_kept("not a file of the view fit {").is_empty());
}

/// Switched on, the host puts the 3D view back after a display shrink it saw, through the view's
/// own resizing and moving, keeps the view for the character in the player's file meanwhile, and
/// puts a view kept so back at the next login; switched off, it never looks.
/// Behaviour: plugins.retail.the-view-fit-puts-the-view-back-after-a-display-shrink-it-saw
#[test]
fn switched_on_the_host_puts_the_3d_view_back_after_a_display_shrink_and_at_the_next_login() {
    use dereth_plugin_host_retail::viewfit::{read_kept, FILE};
    let table = Table::built_in().expect("the table");
    let folder =
        std::env::temp_dir().join(format!("dereth-retail-view-fit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let full = seen(1920, 1080, 0, 0, 1920, 900);
    let small = seen(1920, 1080, 0, 0, 800, 420);
    let run = |on: bool,
               first: dereth_plugin_host_retail::viewfit::Seen,
               steps: &[dereth_plugin_host_retail::viewfit::Seen]| {
        let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
        {
            let mut h = hooks.lock().unwrap();
            let h = h.as_mut().unwrap();
            h.keep_in(folder.clone());
            h.view_fit(on);
        }
        let mut client = crate::common::Fake::new(&hooks);
        let at = {
            use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
            Position::new(
                CellId(0xA9B4_0019),
                Frame::new(Vec3::new(70.0, 30.0, 94.0), Quat::from_heading(0.0)),
            )
        };
        let (mut t, _) = crate::common::enter_world(&hooks, &mut client, &table, at);
        let name = hooks
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .game()
            .summary()
            .player
            .map(|(_, n)| n)
            .expect("the player's name");
        let mut kept_after = Vec::new();
        for s in std::iter::once(first).chain(steps.iter().copied()) {
            client.view = Some(s);
            t += 0.6;
            on_frame(&hooks, &mut client, t);
            // Looked at twice a second: not again in the next four tenths.
            let before = client.view_looks.get();
            for _ in 0..4 {
                t += 0.1;
                on_frame(&hooks, &mut client, t);
            }
            assert_eq!(client.view_looks.get(), before);
            t += 0.6;
            on_frame(&hooks, &mut client, t);
            let text = std::fs::read_to_string(folder.join(FILE)).unwrap_or_default();
            kept_after.push(read_kept(&text).contains_key(&name));
        }
        if !on {
            assert_eq!(client.view_looks.get(), 0, "never looked at, off");
        }
        let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
        (client.fitted, kept_after, log, name)
    };
    // A shrink, then the display back with the view left small: the view kept meanwhile, then,
    // once the client has had its time to lay it out itself, put back and let go.
    let (fitted, kept, log, name) = run(
        true,
        full,
        &[seen(800, 600, 0, 0, 800, 420), small, small, full],
    );
    assert_eq!(fitted, [full.view]);
    assert_eq!(kept, [false, true, true, true, false]);
    let said: Vec<&str> = log
        .iter()
        .map(String::as_str)
        .filter(|l| l.starts_with("view fit:"))
        .collect();
    assert_eq!(
        said,
        [
            "view fit: the display went from 1920x1080 to 800x600 and the 3D view with it; 1920x900 at 0,0 is kept to put back",
            "view fit: the 3D view put back to 1920x900 at 0,0",
            "view fit: the 3D view is back at 1920x900 at 0,0",
        ]
    );
    // The next login, with the view kept and the client giving it back small: put back.
    let kept_view = dereth_plugin_host_retail::viewfit::Kept {
        display: full.display,
        view: full.view,
    };
    std::fs::write(
        folder.join(FILE),
        dereth_plugin_host_retail::viewfit::kept_text(&[(name, kept_view)].into_iter().collect()),
    )
    .unwrap();
    let (fitted, _, log, _) = run(true, small, &[]);
    assert_eq!(fitted, [full.view]);
    assert!(
        log.iter()
            .any(|l| l == "view fit: the 3D view is back at 1920x900 at 0,0"),
        "{log:?}"
    );
    assert!(
        !log.iter().any(|l| l.contains("the player sized")),
        "{log:?}"
    );
    // Off: never looked at, the kept view left as it is.
    std::fs::write(
        folder.join(FILE),
        dereth_plugin_host_retail::viewfit::kept_text(
            &[("x".to_owned(), kept_view)].into_iter().collect(),
        ),
    )
    .unwrap();
    let (fitted, _, log, _) = run(false, full, &[seen(800, 600, 0, 0, 800, 420), small]);
    assert!(fitted.is_empty());
    assert!(!log.iter().any(|l| l.starts_with("view fit:")));
    let _ = std::fs::remove_dir_all(&folder);
}

/// The live run's timeline: the display changed inside a frame, so the look that frame sees the
/// new display with the view not yet laid out again, and the view follows at the next look. The
/// shrink is still the display's: the view as it was before the display changed is kept. Then the
/// client lays the view out again itself when the display grows back, and once more puts it back
/// small at the next login, where the host puts it back.
/// Behaviour: plugins.retail.the-view-fit-puts-the-view-back-after-a-display-shrink-it-saw
#[test]
fn a_shrink_whose_view_follows_a_look_after_the_display_is_still_kept() {
    use dereth_plugin_host_retail::viewfit::{Act, ViewFit};
    let full = seen(1024, 768, 0, 0, 1024, 768);
    let mut f = ViewFit::new(None);
    let mut t = 0.0;
    let mut look = |f: &mut ViewFit, s| {
        t += 0.5;
        f.seen(s, t)
    };
    for _ in 0..20 {
        assert_eq!(look(&mut f, full).act, Act::Nothing);
    }
    // The frame the display changed in: the new display, the view as it was.
    let out = look(&mut f, seen(800, 600, 0, 0, 1024, 768));
    assert!(!out.kept_changed);
    // The next look: the view laid out for the smaller display.
    let out = look(&mut f, seen(800, 600, 0, 0, 800, 600));
    assert!(out.kept_changed, "{out:?}");
    assert_eq!(
        out.said,
        ["view fit: the display went from 1024x768 to 800x600 and the 3D view with it; 1024x768 at 0,0 is kept to put back"]
    );
    for _ in 0..16 {
        look(&mut f, seen(800, 600, 0, 0, 800, 600));
    }
    // The display back: the client lays the view out again itself, a look later.
    look(&mut f, seen(1024, 768, 0, 0, 800, 600));
    let out = look(&mut f, full);
    assert_eq!(
        out.said,
        ["view fit: the 3D view is at 1024x768 at 0,0 again by itself"]
    );
    assert!(out.kept_changed && f.kept().is_none());
    // The second shrink, the same way; then a login where the client gives the view back small.
    look(&mut f, seen(800, 600, 0, 0, 1024, 768));
    look(&mut f, seen(800, 600, 0, 0, 800, 600));
    let kept = f.kept().expect("kept again");
    // Two display changes before the view follows: kept as it was before the first.
    let mut g = ViewFit::new(None);
    g.seen(full, 0.0);
    g.seen(seen(900, 700, 0, 0, 1024, 768), 0.5);
    g.seen(seen(800, 600, 0, 0, 1024, 768), 1.0);
    g.seen(seen(800, 600, 0, 0, 800, 600), 1.5);
    assert_eq!(
        g.kept().map(|k| (k.display, k.view)),
        Some(((1024, 768), full.view))
    );
    let mut at_login = ViewFit::new(Some(kept));
    assert_eq!(
        at_login.seen(seen(1024, 768, 0, 0, 800, 600), 100.0).act,
        Act::PutBack(full.view)
    );
}
