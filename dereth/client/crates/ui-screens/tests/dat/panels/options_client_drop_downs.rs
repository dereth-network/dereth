//! The Client Options page's eight drop-downs carry 32 entries with registered values and shipped
//! captions, open on the stored setting, a real press opens and applies a row, and no registry
//! means no entries.
//! Fixture: shipped layouts, strings and keymaps loaded from the retail DATs.

use crate::common::layout::RegistrationOrder;
use crate::common::layout::Strings;
use crate::common::remaster;
use std::rc::Rc;

use dereth_ui::framework::Screen;
use dereth_ui::{ElemHandle, ElementId, UiSystem};

use dereth_ui_screens::options::page::{OptionControl, PlayerOptionPage};
use dereth_ui_screens::options::{preferences, store};
use dereth_ui_screens::screens::gameplay::GamePlayScreen;
use dereth_ui_screens::view::{PrefValue, UiRequest};

// -------------------------------------------------------------------------------------------
// The harness — the shipped `0x21000005` tree with a real string resolver.
// -------------------------------------------------------------------------------------------

fn ui_system(with_registry: bool) -> UiSystem {
    let (mut ui, _flow, store) =
        crate::common::layout::load((800, 600), RegistrationOrder::AfterResolver);
    ui.strings = Some(Rc::new(Strings(Rc::clone(&store))));
    if !with_registry {
        // The preference registry was never initialised. The controls still build; nothing
        // has a label, a range or a choice list.
        preferences::clear();
    }
    ui
}

fn screen() -> (UiSystem, GamePlayScreen) {
    let mut ui = ui_system(true);
    let mut s = GamePlayScreen::default();
    s.create(&mut dereth_ui::framework::ScreenCx::new(&mut ui))
        .expect("the gameplay screen builds");
    (ui, s)
}

/// The `UiOption` index of one preference on the page.
fn index_of(p: &PlayerOptionPage, pref: &str) -> usize {
    p.options
        .iter()
        .position(|o| o.preference == pref)
        .unwrap_or_else(|| panic!("{pref}"))
}

/// The element a preference's control is.
fn control(p: &PlayerOptionPage, pref: &str) -> ElemHandle {
    p.options[index_of(p, pref)].element
}

/// The text on one element, or `""`.
fn text_of(ui: &mut UiSystem, h: ElemHandle) -> String {
    ui.text_element_mut(h)
        .map(|t| t.glyphs.inq_text(false))
        .unwrap_or_default()
}

/// The rows of one drop-down, as `(caption, 0x10000025)`.
fn rows(ui: &mut UiSystem, menu: ElemHandle) -> Vec<(String, Option<i32>)> {
    (0..dereth_ui::widgets::menu::num_items(ui, menu))
        .map(|k| {
            let item = dereth_ui::widgets::menu::get_item(ui, menu, k).expect("an item");
            let v = dereth_ui_screens::bind::attr_int(ui, item, 0x1000_0025);
            (text_of(ui, item), v)
        })
        .collect()
}

/// Show every ancestor of `h`. The options page is one of sixteen stacked pages and starts hidden;
/// a panel-visibility notice shows it in the client, and a hidden ancestor
/// makes the element unhittable. Same helper as `options_client_page.rs`.
fn reveal(ui: &mut UiSystem, h: ElemHandle) {
    let mut h = h;
    loop {
        ui.set_visible(h, true);
        match ui.parent(h) {
            Some(p) => h = p,
            None => break,
        }
    }
    ui.drain_outbox();
}

/// Drain the outbox into the screen through the element manager's message-dispatch path.
fn pump(ui: &mut UiSystem, s: &mut GamePlayScreen) {
    for _ in 0..8 {
        let out = ui.drain_outbox();
        if out.is_empty() {
            break;
        }
        for d in out {
            if let dereth_ui::Delivery::Element { msg, .. } = d {
                s.on_element_message(&mut dereth_ui::framework::ScreenCx::new(ui), &msg);
            }
        }
    }
}

// -------------------------------------------------------------------------------------------
// 1. The count
// -------------------------------------------------------------------------------------------

/// The eight drop downs carry thirty two entries between them.
#[test]
fn the_eight_drop_downs_carry_thirty_two_entries_between_them() {
    let (mut ui, s) = screen();
    let p = &s.config_page;
    assert_eq!(p.failures, 0, "every row built");

    // (preference, rows in its drop-down)
    let want: [(&str, usize); 8] = [
        ("Sound.SoundFeatures", 2),
        ("Display.Resolution", 0),
        ("Render.LandscapeTextureDetail", 5),
        ("Render.EnvironmentTextureDetail", 5),
        ("Render.TextureFiltering", 4),
        ("Render.LandscapeDrawDistance", 6),
        // Built last, into the Chat Options page under the windows' opacity.
        ("UI.ChatFontFace", 5),
        ("UI.ChatFontSize", 5),
    ];
    let menus: Vec<&str> = p
        .retail_options()
        .filter(|o| o.control == OptionControl::Menu)
        .map(|o| o.preference)
        .collect();
    assert_eq!(menus.len(), 8, "eight add_menu_option calls: {menus:?}");
    assert_eq!(
        menus,
        want.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
        "in option initialization order"
    );

    let mut total = 0;
    for (pref, n) in want {
        let menu = control(p, pref);
        // Counted off the list box, not off the page's own bookkeeping.
        let live = dereth_ui::widgets::menu::num_items(&ui, menu);
        assert_eq!(
            live,
            n,
            "{pref} holds {live} rows, expected {n}: {:?}",
            rows(&mut ui, menu)
        );
        assert_eq!(
            p.options[index_of(p, pref)].entries.len(),
            n,
            "{pref} — the page's record"
        );
        total += n;
        // **Every** menu has a popup, entries or not: the popup is made while the menu is
        // initialised, before any list exists.
        assert!(
            dereth_ui::widgets::menu::popup_handle(&ui, menu).is_some(),
            "{pref} has no popup — make_popup did not run"
        );
        assert!(
            dereth_ui::widgets::menu::list_box_handle(&ui, menu).is_some(),
            "{pref} list box"
        );
    }
    assert_eq!(total, 32);
    // This client's three rows from another era list the world's own and their styles, as
    // literal text: three styles for the ground and the sky, two for the objects.
    for o in p.landscape_options() {
        let texts = rows(&mut ui, o.element);
        let want: &[i32] = if o.preference == dereth_client_contract::options::landscape::OBJECTS {
            &[0, 2, 3]
        } else {
            &[0, 1, 2, 3]
        };
        assert_eq!(texts.len(), want.len(), "{}: {texts:?}", o.preference);
        assert_eq!(o.entries.iter().map(|e| e.1).collect::<Vec<_>>(), want);
    }
    assert_eq!(
        p.menu_entries,
        32 + 8 + 3 + 4 + 8 + 8 + 3 + remaster::menu_entries(),
        "the page's own counter agrees with the fifteen list boxes, and the remaster's where \
         the build has them"
    );
    assert_eq!(
        p.menu_popups,
        15 + remaster::menus(),
        "the eight, the three era rows, the interface row, the two frame rate rows and the \
         players of other worlds, and the remaster's where the build has them"
    );

    for (pref, n) in want {
        let menu = control(p, pref);
        assert_eq!(
            dereth_ui::widgets::menu::open(&mut ui, menu),
            n != 0,
            "{pref} with {n} rows"
        );
        dereth_ui::widgets::menu::close(&mut ui, menu);
    }
}

// -------------------------------------------------------------------------------------------
// 2. The rows themselves
// -------------------------------------------------------------------------------------------

/// The captions are the shipped `Preference` table's strings and the `0x10000025` values are the
/// **registered choice values**, which for two of the seven are neither the index nor anything a
/// reader would guess.
///
/// Spelled out as literals rather than read back through `store::ENUM_CHOICES`, because a test
/// that reads a table through the same symbol that wrote it cannot detect a wrong table. The two
/// that matter:
///
/// * `Render.LandscapeTextureDetail` / `EnvironmentTextureDetail` — the value array is
///   `[4, 3, 2, 1, 0]`, so the scale runs **backwards** and *Very High* is **0**;
/// * `Render.LandscapeDrawDistance` — the value array is `[3, 5, 8, 11, 15, 25]`, so *Extreme*
///   is **25** and *Very Low* is **3**.
///
/// Picking either wrong gives a drop-down that looks right and sets the wrong thing, which is the
/// kind of defect nobody reports.
#[test]
fn every_entry_carries_the_registered_choice_value_and_the_shipped_caption() {
    let (mut ui, s) = screen();
    let p = &s.config_page;
    let got = |ui: &mut UiSystem, pref: &str| rows(ui, control(p, pref));

    assert_eq!(
        got(&mut ui, "Sound.SoundFeatures"),
        vec![("Stereo".into(), Some(0)), ("Mono".into(), Some(1))]
    );
    let detail = vec![
        ("Very Low".to_string(), Some(4)),
        ("Low".to_string(), Some(3)),
        ("Medium".to_string(), Some(2)),
        ("High".to_string(), Some(1)),
        ("Very High".to_string(), Some(0)),
    ];
    assert_eq!(
        got(&mut ui, "Render.LandscapeTextureDetail"),
        detail,
        "the scale runs backwards"
    );
    assert_eq!(got(&mut ui, "Render.EnvironmentTextureDetail"), detail);
    assert_eq!(
        got(&mut ui, "Render.TextureFiltering"),
        vec![
            ("Bilinear".to_string(), Some(0)),
            ("Trilinear".to_string(), Some(1)),
            ("Sharp".to_string(), Some(2)),
            ("Anisotropic".to_string(), Some(3)),
        ]
    );
    assert_eq!(
        got(&mut ui, "Render.LandscapeDrawDistance"),
        vec![
            ("Very Low".to_string(), Some(3)),
            ("Low".to_string(), Some(5)),
            ("Medium".to_string(), Some(8)),
            ("High".to_string(), Some(11)),
            ("Very High".to_string(), Some(15)),
            ("Extreme".to_string(), Some(25)),
        ],
        "not the indices"
    );
    assert_eq!(
        got(&mut ui, "UI.ChatFontFace"),
        vec![
            ("Arial".to_string(), Some(0)),
            ("Courier New".to_string(), Some(1)),
            ("Palatino Linotype".to_string(), Some(2)),
            ("Tahoma".to_string(), Some(3)),
            ("Times New Roman".to_string(), Some(4)),
        ]
    );
    assert_eq!(
        got(&mut ui, "UI.ChatFontSize"),
        vec![
            ("Tiny".to_string(), Some(0)),
            ("Small".to_string(), Some(1)),
            ("Medium".to_string(), Some(2)),
            ("Large".to_string(), Some(3)),
            ("Extra Large".to_string(), Some(4)),
        ]
    );

    // Every row is mouse-visible: inserting a row marks it mouse-visible. Without it
    // the rows draw and cannot be clicked, which is a drop-down that looks fixed and is not.
    for o in p
        .options
        .iter()
        .filter(|o| o.control == OptionControl::Menu)
    {
        for k in 0..dereth_ui::widgets::menu::num_items(&ui, o.element) {
            let item = dereth_ui::widgets::menu::get_item(&ui, o.element, k).expect("item");
            assert!(
                ui.node(item).expect("live").is_mouse_visible,
                "{} row {k} is not clickable",
                o.preference
            );
        }
    }
}

// -------------------------------------------------------------------------------------------
// 3. Refresh — "it shows my current settings"
// -------------------------------------------------------------------------------------------

/// Behaviour: options.client-page.the-drop-downs-list-their-registered-choices-and-open-on-the-stored-one
/// The menu's refresh selects the row whose stored value equals the option's current value,
/// and selecting a row copies that row's text onto the **menu's own face** — which is the only
/// thing a player sees with the drop-down shut.
///
/// Driven by putting a value in the store and re-reading the page the way
/// the page's visibility change does on show, so this is the production path
/// and not a direct call to `Refresh`.
#[test]
fn the_page_opens_with_the_stored_setting_selected() {
    let (mut ui, mut s) = screen();
    // Attribute 8 names the text element inside the menu that a new selection copies the
    // chosen row's text into. The shipped menu row template `0x10000222` carries exactly two
    // children under the control `0x10000224`: this one and the drop-arrow `0x10000356`.
    let face_id = ElementId(0x1000_0355);

    // `Render.LandscapeDrawDistance` is the one where the value and the index disagree most: 25 is
    // the sixth row, and a page that matched on the index would show `Low`.
    store::set_value("Render.LandscapeDrawDistance", PrefValue::Int(25));
    store::set_value("UI.ChatFontFace", PrefValue::Int(3));
    store::set_value("Render.LandscapeTextureDetail", PrefValue::Int(0));

    // `on_visibility_changed(true)` -> -> each value read, then the
    // page's own `Refresh` fan-out.
    s.config_page.on_visibility_changed(&mut ui, true);
    // The chat font's rows are shown on the Chat Options page, whose show reads them.
    let fonts = s.chat_font_rows.clone();
    s.config_page.reread_options(&mut ui, &fonts);

    let want: [(&str, &str, i32); 3] = [
        ("Render.LandscapeDrawDistance", "Extreme", 25),
        ("UI.ChatFontFace", "Tahoma", 3),
        ("Render.LandscapeTextureDetail", "Very High", 0),
    ];
    for (pref, caption, value) in want {
        let i = index_of(&s.config_page, pref);
        assert_eq!(
            s.config_page.options[i].current,
            PrefValue::Int(value),
            "{pref} current"
        );
        let menu = s.config_page.options[i].element;
        let sel = dereth_ui::widgets::menu::selected_index(&ui, menu);
        let item = usize::try_from(sel)
            .ok()
            .and_then(|k| dereth_ui::widgets::menu::get_item(&ui, menu, k))
            .unwrap_or_else(|| panic!("{pref} has no selected row (index {sel})"));
        assert_eq!(
            dereth_ui_screens::bind::attr_int(&ui, item, 0x1000_0025),
            Some(value),
            "{pref} selected the wrong row"
        );
        assert_eq!(text_of(&mut ui, item), caption);
        let face = ui
            .get_child_recursive(menu, face_id)
            .unwrap_or_else(|| panic!("{pref} face"));
        assert_eq!(
            text_of(&mut ui, face),
            caption,
            "{pref}: the shut drop-down must read `{caption}`"
        );
    }

    // A value no row carries falls back to row 0 — the refresh's tail picks item 0.
    store::set_value("Render.TextureFiltering", PrefValue::Int(99));
    s.config_page.on_visibility_changed(&mut ui, true);
    let menu = control(&s.config_page, "Render.TextureFiltering");
    assert_eq!(
        dereth_ui::widgets::menu::selected_index(&ui, menu),
        0,
        "falls back to item 0"
    );
}

// -------------------------------------------------------------------------------------------
// 4. The gesture
// -------------------------------------------------------------------------------------------

/// **The headline behaviour, driven the way a player drives it.** A press on the drop-down opens
/// the popup; a press on a row selects it; the page applies the choice; and the value survives a
/// save-and-reload of `UserPreferences.ini`.
///
/// Nothing here calls `open`, `set_selected_item`, `on_element_message` or `apply` by hand: every
/// step is `UiSystem::mouse_down` at a screen position that [`UiSystem::hit_test_screen`] is first
/// asserted to resolve to the element being pressed. That distinction is why this project keeps
/// finding green suites over unreachable code — a test that broadcasts the message directly
/// measures the arm and not the button.
///
/// `Sound.SoundFeatures` is the menu used because it is the first row of the page and therefore
/// on screen at 800x600; the rows further down sit below the option box's own scroll window.
#[test]
fn a_real_press_opens_the_drop_down_and_a_real_press_on_a_row_applies_it() {
    let (mut ui, mut s) = screen();
    let menu = control(&s.config_page, "Sound.SoundFeatures");
    reveal(&mut ui, menu);

    // Starting state: the registered default is `Stereo` = 0.
    assert_eq!(
        store::inq_value("Sound.SoundFeatures"),
        Some(PrefValue::Int(0))
    );
    let popup = dereth_ui::widgets::menu::popup_handle(&ui, menu).expect("popup");
    assert!(
        !ui.node(popup).expect("live").region.flags.visible,
        "building the popup leaves it hidden"
    );

    // --- the press that opens it -----------------------------------------------------------
    {
        let b = ui.screen_box(menu);
        let (cx, cy) = ((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2);
        assert_eq!(
            ui.hit_test_screen(cx, cy),
            Some(menu),
            "the press lands on the drop-down"
        );
        ui.mouse_down(dereth_ui::focus::action::PRIMARY_CLICK, cx, cy);
        ui.mouse_up(dereth_ui::focus::action::PRIMARY_CLICK, cx, cy, false);
        pump(&mut ui, &mut s);
    }
    assert!(
        ui.node(popup).expect("live").region.flags.visible,
        " — a menu with rows opens on its own message 1"
    );

    // --- the press that chooses `Mono` -------------------------------------------------------
    let mono = dereth_ui::widgets::menu::get_item(&ui, menu, 1).expect("row 1");
    assert_eq!(text_of(&mut ui, mono), "Mono");
    ui.requests.clear();
    {
        let b = ui.screen_box(mono);
        let (cx, cy) = ((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2);
        assert_eq!(
            ui.hit_test_screen(cx, cy),
            Some(mono),
            "the press lands on the row"
        );
        ui.mouse_down(dereth_ui::focus::action::PRIMARY_CLICK, cx, cy);
        ui.mouse_up(dereth_ui::focus::action::PRIMARY_CLICK, cx, cy, false);
        pump(&mut ui, &mut s);
    }

    // The option row takes the menu's selection message and applies the new value at once.
    let i = index_of(&s.config_page, "Sound.SoundFeatures");
    assert_eq!(
        s.config_page.options[i].current,
        PrefValue::Int(1),
        "current is `Mono`"
    );
    assert_eq!(
        store::inq_value("Sound.SoundFeatures"),
        Some(PrefValue::Int(1)),
        "the modified preference reached the store"
    );
    let reqs = ui.requests.take();
    assert!(
        reqs.contains(&UiRequest::SetPreference(
            "Sound.SoundFeatures",
            PrefValue::Int(1)
        )),
        "the subsystem is told: {reqs:?}"
    );
    // `new_selection` shut it again — the client's message-4 arm runs `new_selection(true)` and then closes the menu
    assert!(
        !ui.node(popup).expect("live").region.flags.visible,
        "the pick closes the popup"
    );

    // --- and it survives the trip through the file ------------------------------------------
    // The preferences are saved and loaded again, over the registry this page just
    // wrote. No file is touched: `save` builds the text and `parse` reads it back.
    let text = dereth_ui_screens::options::store::save().to_text();
    assert!(
        text.contains("[Sound]"),
        "one section per category:\n{text}"
    );
    assert!(
        text.contains("SoundFeatures=Mono\r\n"),
        "the choice label, not a number:\n{text}"
    );
    store::init(); // every variable back to its registered default
    assert_eq!(
        store::inq_value("Sound.SoundFeatures"),
        Some(PrefValue::Int(0))
    );
    let ini = dereth_ui::persist::preferences::UserPreferences::parse(&text).expect("parses");
    let (applied, _) = store::load(&ini);
    assert!(applied >= 34, "the whole profile came back: {applied}");
    assert_eq!(
        store::inq_value("Sound.SoundFeatures"),
        Some(PrefValue::Int(1)),
        "the setting the player chose survived the save/reload cycle"
    );
}

// -------------------------------------------------------------------------------------------
// 5. The calibration
// -------------------------------------------------------------------------------------------

/// The instrument must be able to report absence, and it must report it for the *right* reason.
///
/// With the preference registry never initialised, the preference lookup answers `false` for
/// all 30 controls, so the control setup returns before it ever reaches the enum-choices
/// query — no labels and no entries. The **popups** still exist, because the popup is made
/// while the menu is initialised and has nothing to do with the registry: that is what
/// separates "no registry" from "no asset environment".
#[test]
fn with_no_preference_registry_no_drop_down_has_an_entry() {
    let mut ui = ui_system(false);
    assert_eq!(preferences::len(), 0, "the registry is empty");
    let mut s = GamePlayScreen::default();
    s.create(&mut dereth_ui::framework::ScreenCx::new(&mut ui))
        .expect("the gameplay screen still builds");
    let p = &s.config_page;
    assert_eq!(
        p.retail_options().count(),
        29,
        "all 29 controls are still bound"
    );
    // This client's three era rows, its interface row, its two frame rate rows and its players
    // of other worlds ask the option value store, not this registry, so they keep their literal
    // entries (four, four, three, the four interfaces, eight limits each and the three looks).
    // So do the remaster's drop-downs, where the build has them.
    assert_eq!(
        p.menu_entries,
        34 + remaster::menu_entries(),
        "and not one retail drop-down has a row"
    );
    assert_eq!(
        p.menu_popups,
        15 + remaster::menus(),
        "…while all fifteen popups exist: make_popup does not ask the registry"
    );
    for o in p
        .retail_options()
        .filter(|o| o.control == OptionControl::Menu)
    {
        assert_eq!(
            dereth_ui::widgets::menu::num_items(&ui, o.element),
            0,
            "{}",
            o.preference
        );
        assert_eq!(o.label, None, "{} — no caption either", o.preference);
    }
    // Put the registry back for whatever runs next in this thread.
    preferences::init_ui_preferences();
}

/// Behaviour: options.client-page.the-terrain-and-sky-modes-are-chosen-on-the-graphics-section
/// This client's Terrain Mode and Sky Mode close the Graphics section, after its retail rows: each
/// lists the world's own and the three named styles as literal text, opens on the stored choice,
/// and a real press on a row writes the landscape option, which survives a save and reload of the
/// preferences file in its one-word spelling; Restore Defaults puts both back to World Default.
#[test]
fn the_terrain_mode_drop_down_lists_the_three_named_modes_and_a_press_chooses_one() {
    use dereth_client_contract::options::landscape;
    let (mut ui, mut s) = screen();
    // The three are the Era Look heading, after Graphics Quality and before Camera and Mouse.
    let order: Vec<&str> = s.config_page.options.iter().map(|o| o.preference).collect();
    let at = |p: &str| order.iter().position(|o| *o == p).expect("on the page");
    assert_eq!(at(landscape::GROUND), at("Display.SmoothMovement") + 1);
    assert_eq!(at(landscape::SKY), at(landscape::GROUND) + 1);
    assert_eq!(at(landscape::OBJECTS), at(landscape::SKY) + 1);
    assert_eq!(at("Camera.Stiffness"), at(landscape::OBJECTS) + 1);
    // The interface row opens Display, after Sound; the performance panel's follows the
    // field of view, and the two frame rate limits follow it.
    assert_eq!(
        at(dereth_client_contract::options::interface::INTERFACE),
        at("Sound.PlaySoundOnlyWhenActive") + 1
    );
    let panel = dereth_client_contract::options::performance::PERFORMANCE_PANEL;
    assert_eq!(at(panel), at("Render.FieldOfView") + 1);
    assert_eq!(
        at(dereth_client_contract::options::frame_rate::MAX_FRAME_RATE),
        at(panel) + 1
    );
    assert_eq!(
        at(dereth_client_contract::options::frame_rate::MAX_BACKGROUND_FRAME_RATE),
        at(panel) + 2
    );

    let menu = control(&s.config_page, landscape::GROUND);
    let texts: Vec<String> = rows(&mut ui, menu).into_iter().map(|(t, _)| t).collect();
    assert_eq!(
        texts,
        [
            "World Default",
            "Palette Shift",
            "Classic Blend",
            "Modern Blend"
        ]
    );
    let sky = control(&s.config_page, landscape::SKY);
    let texts: Vec<String> = rows(&mut ui, sky).into_iter().map(|(t, _)| t).collect();
    assert_eq!(
        texts,
        [
            "World Default",
            "Classic Software",
            "Classic Hardware",
            "Modern"
        ]
    );
    let objects = control(&s.config_page, landscape::OBJECTS);
    let texts: Vec<String> = rows(&mut ui, objects).into_iter().map(|(t, _)| t).collect();
    assert_eq!(texts, ["World Default", "Classic", "Modern"]);
    assert_eq!(
        store::inq_value(landscape::GROUND),
        Some(PrefValue::Int(landscape::WORLD_DEFAULT))
    );

    // Scroll the row into the option box's window, then press as a player does.
    let row = s.config_page.options[index_of(&s.config_page, landscape::GROUND)].row;
    let list = s
        .config_page
        .option_box
        .as_ref()
        .expect("option box")
        .handle;
    reveal(&mut ui, menu);
    dereth_ui::widgets::listbox::scroll_item_to_view(&mut ui, list, row);
    pump(&mut ui, &mut s);
    let press = |ui: &mut UiSystem, s: &mut GamePlayScreen, h: ElemHandle| {
        let b = ui.screen_box(h);
        let (cx, cy) = ((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2);
        assert_eq!(ui.hit_test_screen(cx, cy), Some(h), "the press lands");
        ui.mouse_down(dereth_ui::focus::action::PRIMARY_CLICK, cx, cy);
        ui.mouse_up(dereth_ui::focus::action::PRIMARY_CLICK, cx, cy, false);
        pump(ui, s);
    };
    press(&mut ui, &mut s, menu);
    let palette = dereth_ui::widgets::menu::get_item(&ui, menu, 1).expect("row 1");
    assert_eq!(text_of(&mut ui, palette), "Palette Shift");
    ui.requests.clear();
    press(&mut ui, &mut s, palette);
    assert_eq!(
        store::inq_value(landscape::GROUND),
        Some(PrefValue::Int(1)),
        "the choice reached the option store"
    );
    let reqs = ui.requests.take();
    assert!(
        reqs.contains(&UiRequest::SetPreference(
            landscape::GROUND,
            PrefValue::Int(1)
        )),
        "the scene is told: {reqs:?}"
    );
    let text = store::save().to_text();
    assert!(text.contains("Ground=PaletteShift\r\n"), "{text}");
    assert!(text.contains("Sky=World\r\n"), "{text}");
    assert!(text.contains("Objects=World\r\n"), "{text}");
    store::init();
    let ini = dereth_ui::persist::preferences::UserPreferences::parse(&text).expect("parses");
    store::load(&ini);
    assert_eq!(store::inq_value(landscape::GROUND), Some(PrefValue::Int(1)));

    // Restore Defaults puts both back to World Default.
    ui.requests.clear();
    s.config_page.restore_default_values(&mut ui);
    let reqs = ui.requests.take();
    for name in [landscape::GROUND, landscape::SKY, landscape::OBJECTS] {
        assert!(
            reqs.contains(&UiRequest::SetPreference(
                name,
                PrefValue::Int(landscape::WORLD_DEFAULT)
            )),
            "{name} not restored: {reqs:?}"
        );
    }
    assert_eq!(
        store::inq_value(landscape::GROUND),
        Some(PrefValue::Int(landscape::WORLD_DEFAULT))
    );
}

/// Behaviour: window.full-screen.in-a-browser-the-render-scale-is-a-client-option
/// Where the host offers the render scale, Display has it after Full Screen: the five shares as
/// literal text, open on the one the host started at, and a real press on a row changes the share
/// at once. Where no host offers it, the page has no such row.
#[test]
fn the_render_scale_follows_full_screen_where_the_host_offers_it_and_a_press_chooses_a_share() {
    use dereth_client_contract::options::render_scale;
    let (_, s) = screen();
    assert!(
        s.config_page
            .options
            .iter()
            .all(|o| o.preference != render_scale::RENDER_SCALE),
        "no host offers it"
    );

    let mut ui = ui_system(true);
    render_scale::register(75);
    let mut s = GamePlayScreen::default();
    s.create(&mut dereth_ui::framework::ScreenCx::new(&mut ui))
        .expect("the gameplay screen builds");
    let order: Vec<&str> = s.config_page.options.iter().map(|o| o.preference).collect();
    let at = |p: &str| order.iter().position(|o| *o == p).expect("on the page");
    assert_eq!(at(render_scale::RENDER_SCALE), at("Display.FullScreen") + 1);
    let i = index_of(&s.config_page, render_scale::RENDER_SCALE);
    assert_eq!(s.config_page.options[i].control, OptionControl::Menu);
    assert_eq!(
        s.config_page.options[i].label.as_deref(),
        Some(render_scale::CAPTION)
    );
    assert_eq!(s.config_page.options[i].current, PrefValue::Int(75));
    let menu = control(&s.config_page, render_scale::RENDER_SCALE);
    assert_eq!(
        rows(&mut ui, menu),
        [
            ("100%".to_owned(), Some(100)),
            ("85%".to_owned(), Some(85)),
            ("75%".to_owned(), Some(75)),
            ("67%".to_owned(), Some(67)),
            ("50%".to_owned(), Some(50)),
        ]
    );

    // Scroll the row into the option box's window, then press as a player does.
    let row = s.config_page.options[i].row;
    let list = s
        .config_page
        .option_box
        .as_ref()
        .expect("option box")
        .handle;
    reveal(&mut ui, menu);
    dereth_ui::widgets::listbox::scroll_item_to_view(&mut ui, list, row);
    pump(&mut ui, &mut s);
    let press = |ui: &mut UiSystem, s: &mut GamePlayScreen, h: ElemHandle| {
        let b = ui.screen_box(h);
        let (cx, cy) = ((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2);
        assert_eq!(ui.hit_test_screen(cx, cy), Some(h), "the press lands");
        ui.mouse_down(dereth_ui::focus::action::PRIMARY_CLICK, cx, cy);
        ui.mouse_up(dereth_ui::focus::action::PRIMARY_CLICK, cx, cy, false);
        pump(ui, s);
    };
    press(&mut ui, &mut s, menu);
    let half = dereth_ui::widgets::menu::get_item(&ui, menu, 4).expect("row 4");
    assert_eq!(text_of(&mut ui, half), "50%");
    ui.requests.clear();
    press(&mut ui, &mut s, half);
    assert_eq!(render_scale::percent(), 50, "the choice reached the store");
    assert!(ui.requests.take().contains(&UiRequest::SetPreference(
        render_scale::RENDER_SCALE,
        PrefValue::Int(50)
    )));
}

/// Both frame rate limits follow the Performance Panel under Display, each a drop-down captioned
/// in its own words, listing the eight limits with their values and showing Unlimited and 10 at
/// first; a real press on a row sets that limit in the store at once.
///
/// Behaviour: frame.pace.the-active-window-and-the-background-each-have-a-frame-rate-limit
#[test]
fn the_frame_rate_limits_list_the_eight_and_a_press_chooses_one() {
    use dereth_client_contract::options::frame_rate;
    let (mut ui, mut s) = screen();
    let eight = [
        ("10".to_owned(), Some(10)),
        ("30".to_owned(), Some(30)),
        ("60".to_owned(), Some(60)),
        ("90".to_owned(), Some(90)),
        ("120".to_owned(), Some(120)),
        ("144".to_owned(), Some(144)),
        ("240".to_owned(), Some(240)),
        ("Unlimited".to_owned(), Some(0)),
    ];
    for (name, caption, start) in [
        (frame_rate::MAX_FRAME_RATE, frame_rate::CAPTION, 0),
        (
            frame_rate::MAX_BACKGROUND_FRAME_RATE,
            frame_rate::BACKGROUND_CAPTION,
            10,
        ),
    ] {
        let i = index_of(&s.config_page, name);
        assert_eq!(s.config_page.options[i].control, OptionControl::Menu);
        assert_eq!(s.config_page.options[i].label.as_deref(), Some(caption));
        assert_eq!(s.config_page.options[i].current, PrefValue::Int(start));
        let menu = control(&s.config_page, name);
        assert_eq!(rows(&mut ui, menu), eight, "{name}");
    }

    // Scroll the background row into the option box's window, then press as a player does.
    let i = index_of(&s.config_page, frame_rate::MAX_BACKGROUND_FRAME_RATE);
    let menu = control(&s.config_page, frame_rate::MAX_BACKGROUND_FRAME_RATE);
    let row = s.config_page.options[i].row;
    let list = s
        .config_page
        .option_box
        .as_ref()
        .expect("option box")
        .handle;
    reveal(&mut ui, menu);
    dereth_ui::widgets::listbox::scroll_item_to_view(&mut ui, list, row);
    pump(&mut ui, &mut s);
    let press = |ui: &mut UiSystem, s: &mut GamePlayScreen, h: ElemHandle| {
        let b = ui.screen_box(h);
        let (cx, cy) = ((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2);
        assert_eq!(ui.hit_test_screen(cx, cy), Some(h), "the press lands");
        ui.mouse_down(dereth_ui::focus::action::PRIMARY_CLICK, cx, cy);
        ui.mouse_up(dereth_ui::focus::action::PRIMARY_CLICK, cx, cy, false);
        pump(ui, s);
    };
    press(&mut ui, &mut s, menu);
    let sixty = dereth_ui::widgets::menu::get_item(&ui, menu, 2).expect("row 2");
    assert_eq!(text_of(&mut ui, sixty), "60");
    ui.requests.clear();
    press(&mut ui, &mut s, sixty);
    assert_eq!(frame_rate::background(), 60, "the choice reached the store");
    assert!(ui.requests.take().contains(&UiRequest::SetPreference(
        frame_rate::MAX_BACKGROUND_FRAME_RATE,
        PrefValue::Int(60)
    )));
    assert_eq!(frame_rate::foreground(), frame_rate::UNLIMITED);
}

/// Behaviour: window.interface-scale.the-option-is-on-every-interface-of-a-fixed-size
/// Behaviour: window.interface-scale.a-window-offers-the-steps-it-has-room-for
///
/// Where the host offers it, the modern Client Options page has Interface Scale under the
/// interface's own row, with the steps the window has room for; a press chooses one at once, and
/// a window made smaller or larger while the page is up changes what the menu lists.
#[test]
fn the_interface_scale_lists_the_steps_the_window_has_room_for_and_a_press_chooses_one() {
    use dereth_client_contract::options::{interface, interface_scale};
    let (_, s) = screen();
    assert!(
        s.config_page
            .options
            .iter()
            .all(|o| o.preference != interface_scale::INTERFACE_SCALE),
        "no host offers it"
    );

    let mut ui = ui_system(true);
    interface_scale::register();
    interface_scale::set_window((3840, 2160));
    let mut s = GamePlayScreen::default();
    s.create(&mut dereth_ui::framework::ScreenCx::new(&mut ui))
        .expect("the gameplay screen builds");
    let i = index_of(&s.config_page, interface_scale::INTERFACE_SCALE);
    assert_eq!(i, index_of(&s.config_page, interface::INTERFACE) + 1);
    assert_eq!(
        s.config_page.options[i].label.as_deref(),
        Some(interface_scale::CAPTION)
    );
    assert_eq!(s.config_page.options[i].current, PrefValue::Int(100));
    let menu = control(&s.config_page, interface_scale::INTERFACE_SCALE);
    let steps = |percents: &[i32]| -> Vec<(String, Option<i32>)> {
        let row = |p: &i32| (format!("{p}%"), Some(*p));
        percents.iter().map(row).collect()
    };
    assert_eq!(rows(&mut ui, menu), steps(&[100, 200, 300]));

    let row = s.config_page.options[i].row;
    let list = s
        .config_page
        .option_box
        .as_ref()
        .expect("option box")
        .handle;
    reveal(&mut ui, menu);
    dereth_ui::widgets::listbox::scroll_item_to_view(&mut ui, list, row);
    pump(&mut ui, &mut s);
    let press = |ui: &mut UiSystem, s: &mut GamePlayScreen, h: ElemHandle| {
        let b = ui.screen_box(h);
        let (cx, cy) = ((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2);
        assert_eq!(ui.hit_test_screen(cx, cy), Some(h), "the press lands");
        ui.mouse_down(dereth_ui::focus::action::PRIMARY_CLICK, cx, cy);
        ui.mouse_up(dereth_ui::focus::action::PRIMARY_CLICK, cx, cy, false);
        pump(ui, s);
    };
    press(&mut ui, &mut s, menu);
    let twice = dereth_ui::widgets::menu::get_item(&ui, menu, 1).expect("row 1");
    assert_eq!(text_of(&mut ui, twice), "200%");
    ui.requests.clear();
    press(&mut ui, &mut s, twice);
    assert_eq!(interface_scale::chosen(), 2, "the choice reached the store");
    assert!(ui.requests.take().contains(&UiRequest::SetPreference(
        interface_scale::INTERFACE_SCALE,
        PrefValue::Int(200)
    )));

    for (window, listed) in [
        ((2560, 1440), &[100, 200][..]),
        ((1920, 1080), &[100, 200][..]),
        ((3840, 2160), &[100, 200, 300][..]),
    ] {
        interface_scale::set_window(window);
        let _ = s.config_page.confirmation_tick(&mut ui);
        assert_eq!(rows(&mut ui, menu), steps(listed), "{window:?}");
        assert_eq!(s.config_page.options[i].current, PrefValue::Int(200));
    }
}

/// While a character is in, the page's first row is Use Character-specific Settings. A press on it
/// drops what was not applied, and the page shows the settings in force from then on, with nothing
/// for Cancel to put back; Defaults leaves it as it is.
///
/// Behaviour: options.client-page.a-character-has-settings-of-its-own
#[test]
fn the_page_starts_with_the_characters_switch_and_follows_it() {
    use dereth_client_contract::options::{character_settings, names::SOUND_VOLUME};
    let (_, s) = screen();
    assert!(
        s.config_page
            .options
            .iter()
            .all(|o| o.preference != character_settings::USE_CHARACTER_SETTINGS),
        "no character is in"
    );

    let mut ui = ui_system(true);
    assert!(store::set_value(SOUND_VOLUME, PrefValue::Float(0.9)));
    let kept = dereth_client_contract::persist::preferences::UserPreferences::parse(
        "[Character/Frostfell/Asha]\nSound.SoundVolume=0.30\n",
    )
    .expect("the ini parses");
    character_settings::enter("Frostfell", "Asha", Some(&kept));
    let mut s = GamePlayScreen::default();
    s.create(&mut dereth_ui::framework::ScreenCx::new(&mut ui))
        .expect("the gameplay screen builds");
    let volume = index_of(&s.config_page, SOUND_VOLUME);
    let switch = index_of(&s.config_page, character_settings::USE_CHARACTER_SETTINGS);
    assert_eq!(switch, 0);
    assert_eq!(
        s.config_page.options[switch].label.as_deref(),
        Some("Use Character-specific Settings")
    );
    assert_eq!(
        s.config_page.options[switch].current,
        PrefValue::Bool(false)
    );

    // A change under way when the switch is pressed.
    assert!(store::set_value(SOUND_VOLUME, PrefValue::Float(0.5)));
    s.config_page.options[volume].current = PrefValue::Float(0.5);
    let row = s.config_page.options[switch].row;
    let list = s
        .config_page
        .option_box
        .as_ref()
        .expect("option box")
        .handle;
    let h = control(&s.config_page, character_settings::USE_CHARACTER_SETTINGS);
    reveal(&mut ui, h);
    dereth_ui::widgets::listbox::scroll_item_to_view(&mut ui, list, row);
    pump(&mut ui, &mut s);
    for (on, shown) in [(true, 0.3), (false, 0.9), (true, 0.3)] {
        let b = ui.screen_box(h);
        let (cx, cy) = (b.x0 + 8, (b.y0 + b.y1) / 2);
        ui.mouse_down(dereth_ui::focus::action::PRIMARY_CLICK, cx, cy);
        ui.mouse_up(dereth_ui::focus::action::PRIMARY_CLICK, cx, cy, false);
        pump(&mut ui, &mut s);
        assert_eq!(
            store::inq_value(character_settings::USE_CHARACTER_SETTINGS),
            Some(PrefValue::Bool(on))
        );
        assert_eq!(
            store::inq_value(SOUND_VOLUME),
            Some(PrefValue::Float(shown))
        );
        assert_eq!(
            s.config_page.options[volume].current,
            PrefValue::Float(shown),
            "the page shows the settings in force"
        );
        assert!(s.config_page.options.iter().all(|o| o.current == o.saved));
    }
    s.config_page.restore_default_values(&mut ui);
    assert_eq!(
        store::inq_value(character_settings::USE_CHARACTER_SETTINGS),
        Some(PrefValue::Bool(true))
    );
    assert!(character_settings::shared(SOUND_VOLUME).is_some());
}
