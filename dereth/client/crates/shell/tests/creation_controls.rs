//! World-backed creation controls through the shell's real tables and interface tree.

use super::*;
use dereth_assets::{
    material::{Palette, PaletteSet},
    Decode,
};
use dereth_primitives::{DataId, LocalTime};
use dereth_ui::framework::{Screen, ScreenCx};
use dereth_ui_screens::screens::chargen::{self, CharGenScreen, EParts, EcgProgress};

fn fixture(old: bool) -> (UiShell, CharGenScreen, Arc<dereth_dat::RetailDatStore>) {
    let store = Arc::new(if old {
        dereth_dat::RetailDatStore::open_classic_with_modern(
            &dereth_dat::testing::classic_dat_dir().expect("earlier world directory"),
            &dereth_dat::testing::dat_dir(),
        )
        .expect("earlier world with later interface")
    } else {
        dereth_dat::testing::open_store_or_fail()
    });
    let mut shell = UiShell::new(&store, (800, 600)).expect("shell");
    let mut screen = CharGenScreen::default();
    screen.create(&mut ScreenCx::new(&mut shell.ui)).unwrap();
    screen.set_tables(shell.chargen_tables.clone().expect("creation tables"));
    screen.update(&mut ScreenCx::new(&mut shell.ui), LocalTime(0.0));
    screen.choose_heritage(1);
    screen.choose_gender(&mut shell.ui, 2);
    (shell, screen, store)
}

fn palette(store: &dereth_dat::RetailDatStore, id: DataId, index: usize) -> u32 {
    Palette::decode_payload(id, &store.read_portal(id).unwrap())
        .unwrap()
        .colors_argb[index]
}

fn averaged(store: &dereth_dat::RetailDatStore, id: DataId, index: usize) -> u32 {
    let set = PaletteSet::decode_payload(id, &store.read_portal(id).unwrap()).unwrap();
    let count = u32::try_from(set.palette_ids.len()).unwrap();
    let rgb = set.palette_ids.iter().fold([0; 3], |mut rgb, &id| {
        let color = palette(store, id, index);
        for (channel, shift) in rgb.iter_mut().zip([16, 8, 0]) {
            *channel += (color >> shift) & 255;
        }
        rgb
    });
    0xff00_0000 | ((rgb[0] / count) << 16) | ((rgb[1] / count) << 8) | (rgb[2] / count)
}

/// Behaviour: chargen.palette.samples-follow-entry-layout
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn modern_creation_wheels_sample_the_active_world_for_every_colored_part() {
    for old in [true, false] {
        let (mut shell, mut screen, store) = fixture(old);
        screen.set_progress_state(&mut shell.ui, EcgProgress::Appearance);
        let tables = screen.tables.clone().unwrap();
        let sex = &tables.chargen.heritage_groups[&1].sexes[&2];
        for (part, ids, index, direct) in [
            (
                EParts::Hair,
                sex.hair_colors
                    .iter()
                    .map(|&id| DataId(id))
                    .collect::<Vec<_>>(),
                if old { 30 } else { 208 },
                false,
            ),
            (
                EParts::Eyes,
                sex.eye_colors.iter().map(|&id| DataId(id)).collect(),
                if old { 35 } else { 259 },
                true,
            ),
            (
                EParts::Skin,
                vec![sex.skin_palset],
                if old { 12 } else { 176 },
                false,
            ),
        ] {
            screen.set_selection(&mut shell.ui, part);
            assert!(!ids.is_empty());
            for (actual, id) in screen.color_wheel.iter().zip(ids) {
                let expected = if direct {
                    palette(&store, id, index)
                } else {
                    averaged(&store, id, index)
                };
                assert_eq!(*actual, Some(expected), "{old} {part:?} {id:?}");
            }
        }
        screen.set_choice(&mut shell.ui, false);
        screen.state.set_headgear_style(&tables.chargen, 0);
        screen.state.set_shirt_style(&tables.chargen, 0);
        screen.state.set_trousers_style(&tables.chargen, 0);
        screen.state.set_footwear_style(&tables.chargen, 0);
        for (part, ids, compact_index) in [
            (
                EParts::Headgear,
                screen.state.headgear_pal_set_ids.clone(),
                253,
            ),
            (EParts::Shirt, screen.state.shirt_pal_set_ids.clone(), 49),
            (
                EParts::Trousers,
                screen.state.trousers_pal_set_ids.clone(),
                68,
            ),
            (
                EParts::Footwear,
                screen.state.footwear_pal_set_ids.clone(),
                164,
            ),
        ] {
            screen.set_selection(&mut shell.ui, part);
            assert!(!ids.is_empty(), "{old} {part:?}");
            for (actual, id) in screen.color_wheel.iter().zip(ids) {
                assert_eq!(
                    *actual,
                    Some(averaged(&store, id, if old { compact_index } else { 1312 })),
                    "{old} {part:?}"
                );
            }
        }
    }
}

fn drain(ui: &mut UiSystem, screen: &mut CharGenScreen) {
    for _ in 0..10 {
        let deliveries = ui.drain_outbox();
        if deliveries.is_empty() {
            return;
        }
        for delivery in deliveries {
            if let dereth_ui::msg::Delivery::Element { msg, .. } = delivery {
                screen.on_element_message(&mut ScreenCx::new(ui), &msg);
            }
        }
    }
    panic!("creation delivery did not settle");
}

fn click(ui: &mut UiSystem, screen: &mut CharGenScreen, handle: dereth_ui::ElemHandle) {
    let rect = ui.screen_box(handle);
    let (x, y) = ((rect.x0 + rect.x1) / 2, (rect.y0 + rect.y1) / 2);
    ui.mouse_move(LocalTime(1.0), x, y);
    ui.mouse_down(7, x, y);
    ui.mouse_up(7, x, y, false);
    drain(ui, screen);
}

/// Behaviour: chargen.town.an-earlier-world-draws-a-dot-on-the-map-for-each-start
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn earlier_world_town_page_draws_a_dot_by_its_town_for_each_of_the_six_starts() {
    let (mut shell, mut screen, _) = fixture(true);
    screen.set_progress_state(&mut shell.ui, EcgProgress::Town);
    let root = screen.roots()[0];
    let map = shell.ui.screen_box(
        shell
            .ui
            .get_child_recursive(root, chargen::town_page::MAP)
            .expect("the map"),
    );
    // Holtburg, Shoushi, Yaraq: the pin each start's town has on the map.
    let starts = [
        ("Holtburg South", 0),
        ("Holtburg West", 0),
        ("Shoushi Southeast", 1),
        ("Shoushi West", 1),
        ("Yaraq North", 2),
        ("Yaraq East", 2),
    ];
    let mut boxes = Vec::new();
    for (index, (name, town)) in starts.iter().enumerate() {
        let id = dereth_ui::ElementId(0x7f01_0000 + u32::try_from(index).unwrap());
        let dot = shell
            .ui
            .get_child_recursive(root, id)
            .unwrap_or_else(|| panic!("{name}'s dot"));
        assert!(shell.ui.node(dot).unwrap().region.flags.visible, "{name}");
        let captions: Vec<String> = std::iter::once(dot)
            .chain(shell.ui.children(dot))
            .filter_map(|h| {
                shell
                    .ui
                    .text_element_mut(h)
                    .map(|t| t.glyphs.inq_text(false))
            })
            .filter(|t| !t.is_empty())
            .collect();
        assert!(
            captions.is_empty(),
            "{name}: a dot, not a captioned button: {captions:?}"
        );
        assert_eq!(
            shell.ui.node(dot).unwrap().tooltip_text.as_deref(),
            Some(format!("Start in {name}.").as_str())
        );
        let rect = shell.ui.screen_box(dot);
        assert!(
            rect.x0 >= map.x0 && rect.x1 <= map.x1 && rect.y0 >= map.y0 && rect.y1 <= map.y1,
            "{name} {rect:?} on the map {map:?}"
        );
        // Beside its own town's dot, within twice its width.
        let pin = shell
            .ui
            .get_child_recursive(root, chargen::TOWN_BUTTONS[*town].0)
            .unwrap();
        let town_dot = shell.ui.screen_box(
            shell
                .ui
                .get_child_recursive(pin, chargen::town_page::PIN_DOT)
                .unwrap(),
        );
        let centre = |b: dereth_ui::Box2D| ((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2);
        let (a, b) = (centre(rect), centre(town_dot));
        assert!(
            (a.0 - b.0).abs() <= 2 * town_dot.width() && (a.1 - b.1).abs() <= 2 * town_dot.width(),
            "{name} {a:?} by its town {b:?}"
        );
        click(&mut shell.ui, &mut screen, dot);
        assert_eq!(
            screen.state.start_area,
            u32::try_from(index).unwrap(),
            "{name}"
        );
        assert!(screen.open_dialog.is_none());
        let title = shell
            .ui
            .get_child_recursive(root, chargen::town_page::TITLE)
            .unwrap();
        assert_eq!(
            shell
                .ui
                .text_element_mut(title)
                .unwrap()
                .glyphs
                .inq_text(false),
            name.split_whitespace().next().unwrap(),
            "the title holds the town's name"
        );
        let pane = shell
            .ui
            .get_child_recursive(root, chargen::town_page::TEXT)
            .unwrap();
        let text = shell
            .ui
            .text_element_mut(pane)
            .unwrap()
            .glyphs
            .inq_text(false);
        let town_name = name.split_whitespace().next().unwrap();
        assert!(
            text.starts_with(&format!("{name}\n\n")) && text[name.len()..].contains(town_name),
            "{name}: the start's name, then the town's own text: {text:?}"
        );
        // Clear of every town's name on the map.
        for (pin_id, _) in chargen::TOWN_BUTTONS {
            let pin = shell.ui.get_child_recursive(root, pin_id).unwrap();
            if !shell.ui.node(pin).unwrap().region.flags.visible {
                continue;
            }
            let label = shell.ui.screen_box(
                shell
                    .ui
                    .get_child_recursive(pin, chargen::town_page::PIN_NAME)
                    .unwrap(),
            );
            assert!(
                rect.x1 <= label.x0
                    || label.x1 <= rect.x0
                    || rect.y1 <= label.y0
                    || label.y1 <= rect.y0,
                "{name} {rect:?} covers a town's name {label:?}"
            );
        }
        boxes.push(rect);
    }
    // No two dots overlap.
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[i + 1..] {
            assert!(
                a.x1 <= b.x0 || b.x1 <= a.x0 || a.y1 <= b.y0 || b.y1 <= a.y0,
                "{a:?} and {b:?} overlap"
            );
        }
    }
    let sanamar = shell
        .ui
        .get_child_recursive(root, chargen::TOWN_BUTTONS[3].0)
        .unwrap();
    assert!(!shell.ui.node(sanamar).unwrap().region.flags.visible);
}

/// Behaviour: chargen.text.an-earlier-world-shows-its-own-creation-texts
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn earlier_world_heritage_profession_and_naming_texts_are_the_worlds_own() {
    let pane = |shell: &mut UiShell, root, id| {
        let h = shell.ui.get_child_recursive(root, id).expect("a text pane");
        shell.ui.text_element_mut(h).unwrap().glyphs.inq_text(false)
    };
    let (mut shell, mut screen, _) = fixture(true);
    let root = screen.roots()[0];
    screen.set_progress_state(&mut shell.ui, EcgProgress::Hertage);
    screen.heritage_page_update(&mut shell.ui);
    let heritage = pane(&mut shell, root, chargen::heritage_page::TEXT);
    assert!(
        heritage.starts_with("ALUVIANS are a fiercely individualistic"),
        "{heritage:?}"
    );
    screen.set_progress_state(&mut shell.ui, EcgProgress::Profession);
    screen.update_profession(&mut shell.ui);
    let profession = pane(&mut shell, root, chargen::PROFESSION_DESC);
    assert!(
        profession.contains("Suggested skills"),
        "the February 2005 profession text: {profession:?}"
    );
    screen.set_progress_state(&mut shell.ui, EcgProgress::Summary);
    screen.set_how_to_text(&mut shell.ui);
    let naming = pane(&mut shell, root, chargen::summary_page::HOW_TO);
    assert!(
        naming.contains("Many Aluvian women have only a first name"),
        "{naming:?}"
    );
    screen.set_progress_state(&mut shell.ui, EcgProgress::Skills);
    let skills = pane(&mut shell, root, chargen::skills_page::DESCRIPTION);
    assert!(
        skills.starts_with("Use this screen to select and modify your character's skills.")
            && skills.contains("(from Untrained to Trained"),
        "the February 2005 skills help: {skills:?}"
    );
    screen.set_progress_state(&mut shell.ui, EcgProgress::Appearance);
    let looks = pane(&mut shell, root, chargen::appearance::HELP);
    assert!(
        looks.starts_with("Use the tools below to select your character's appearance")
            && looks.contains("customize the clothing"),
        "the February 2005 appearance and clothing help: {looks:?}"
    );

    // The end of retail names no texts of its own: the interface's strings stay.
    let (mut shell, mut screen, _) = fixture(false);
    let root = screen.roots()[0];
    screen.set_progress_state(&mut shell.ui, EcgProgress::Hertage);
    screen.heritage_page_update(&mut shell.ui);
    let heritage = pane(&mut shell, root, chargen::heritage_page::TEXT);
    assert!(!heritage.starts_with("ALUVIANS"), "{heritage:?}");
}

/// Behaviour: chargen.controls.wheel-over-scrollbars
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn creation_attribute_and_shade_bars_take_one_step_per_wheel_detent() {
    use dereth_ui::widgets::scrollbar::Scrollbar;
    for old in [true, false] {
        let (mut shell, mut screen, _) = fixture(old);
        for (page, id) in [
            (EcgProgress::Profession, chargen::slider::SCROLL),
            (EcgProgress::Appearance, chargen::appearance::SHADE_SCROLL),
        ] {
            screen.set_progress_state(&mut shell.ui, page);
            if page == EcgProgress::Appearance {
                screen.set_selection(&mut shell.ui, EParts::Hair);
                screen.set_shade(&mut shell.ui, 0.5);
            }
            let bar = shell.ui.get_child_recursive(screen.roots()[0], id).unwrap();
            let targets = std::iter::once(bar)
                .chain(shell.ui.children(bar))
                .collect::<Vec<_>>();
            for target in targets {
                let before = Scrollbar::position(&shell.ui, bar);
                let focus = shell.ui.focus_element();
                let rect = shell.ui.screen_box(target);
                let (x, y) = ((rect.x0 + rect.x1) / 2, (rect.y0 + rect.y1) / 2);
                shell.ui.mouse_move(LocalTime(2.0), x, y);
                shell.ui.mouse_down(5, x, y);
                drain(&mut shell.ui, &mut screen);
                let after = Scrollbar::position(&shell.ui, bar);
                assert!(
                    ((before - after).abs() - 0.01).abs() < 0.0002,
                    "{old} {page:?} {target:?}: one detent must move one percent: {before} -> {after}"
                );
                assert_eq!(
                    shell.ui.focus_element(),
                    focus,
                    "wheel preserves keyboard focus"
                );
                shell.ui.mouse_down(6, x, y);
                drain(&mut shell.ui, &mut screen);
                assert!((Scrollbar::position(&shell.ui, bar) - before).abs() < 0.0002);
            }
        }
    }
}

/// The retail files' creation screen over a world's own character-creation table, `change`d from
/// the shipped one, and bringing its own map picture when `own_map`, its land in `crop`.
fn own_table_fixture(
    own_map: bool,
    crop: Option<chargen::town_page::LandCrop>,
    change: impl FnOnce(&mut dereth_assets::tables::CharGen),
) -> (UiShell, CharGenScreen) {
    let store = Arc::new(dereth_dat::testing::open_store_or_fail());
    let mut shell = UiShell::new(&store, (800, 600)).expect("shell");
    let mut tables = Rc::try_unwrap(load_chargen_tables(&*store, &store).expect("creation tables"))
        .unwrap_or_else(|_| panic!("the one copy"));
    assert!(!tables.own_map_picture, "the retail files bring none");
    assert_eq!(tables.own_map_crop, None);
    tables.own_map_picture = own_map;
    tables.own_map_crop = crop;
    change(
        &mut Rc::get_mut(&mut tables.world)
            .expect("the one copy")
            .chargen,
    );
    let mut screen = CharGenScreen::default();
    screen.create(&mut ScreenCx::new(&mut shell.ui)).unwrap();
    screen.set_tables(Rc::new(tables));
    screen.update(&mut ScreenCx::new(&mut shell.ui), LocalTime(0.0));
    screen.choose_heritage(1);
    screen.choose_gender(&mut shell.ui, 2);
    (shell, screen)
}

/// Behaviour: chargen.town.a-worlds-own-starts-are-pinned-by-name-where-they-lie
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_worlds_own_two_starts_are_pinned_by_name_where_they_lie_and_chosen_by_their_pins() {
    use dereth_assets::tables::StarterArea;
    use dereth_primitives::{CellId, Frame, Position, Quat, Vec3};
    let at = |cell: u32, x: f32, y: f32| {
        Position::new(
            CellId(cell),
            Frame::new(Vec3::new(x, y, 15.0), Quat::IDENTITY),
        )
    };
    let areas = [
        ("Cragstone", at(0x5C8D_003B, 180.0, 60.0)),
        ("Kehan", at(0x7697_0012, 54.0, 38.0)),
    ];
    let (mut shell, mut screen) = own_table_fixture(false, None, |cg| {
        cg.starter_areas = areas
            .iter()
            .map(|(name, p)| StarterArea {
                name: (*name).to_owned(),
                locations: vec![*p],
            })
            .collect();
        for h in cg.heritage_groups.values_mut() {
            h.primary_start_areas = vec![0];
            h.secondary_start_areas = vec![1];
        }
    });
    screen.set_progress_state(&mut shell.ui, EcgProgress::Town);
    let root = screen.roots()[0];
    let map = shell.ui.screen_box(
        shell
            .ui
            .get_child_recursive(root, chargen::town_page::MAP)
            .expect("the map"),
    );
    // The shipped map's four towns are none of the world's.
    for (pin_id, _) in chargen::TOWN_BUTTONS {
        let pin = shell.ui.get_child_recursive(root, pin_id).unwrap();
        assert!(
            !shell.ui.node(pin).unwrap().region.flags.visible,
            "{pin_id:?}"
        );
    }
    let scale = f64::from(map.width()) / chargen::town_page::MAP_SPAN;
    for (index, (name, p)) in areas.iter().enumerate() {
        let id = dereth_ui::ElementId(0x7f01_0000 + u32::try_from(index).unwrap());
        let pin = shell
            .ui
            .get_child_recursive(root, id)
            .unwrap_or_else(|| panic!("{name}'s pin"));
        assert!(shell.ui.node(pin).unwrap().region.flags.visible, "{name}");
        let named = shell
            .ui
            .get_child_recursive(root, dereth_ui::ElementId(id.0 + 0x0001_0000))
            .unwrap_or_else(|| panic!("{name}'s named pin"));
        let label = shell
            .ui
            .get_child_recursive(named, chargen::town_page::PIN_NAME)
            .unwrap_or_else(|| panic!("{name}'s name"));
        assert_eq!(
            shell
                .ui
                .text_element_mut(label)
                .unwrap()
                .glyphs
                .inq_text(false),
            *name
        );
        assert_eq!(
            shell.ui.node(pin).unwrap().tooltip_text.as_deref(),
            Some(format!("Start in {name}.").as_str())
        );
        // It is a dot, where its start lies on the map, its name over it.
        let named = shell.ui.screen_box(label);
        let dot = shell.ui.screen_box(pin);
        assert!(
            named.y0 < dot.y0 && named.x0 < dot.x1 && dot.x0 < named.x1,
            "{name}: its name {named:?} over its dot {dot:?}"
        );
        let (east, north) =
            chargen::town_page::map_coordinates(p.cell.0, p.frame.origin.x, p.frame.origin.y);
        let want = (
            f64::from(map.x0) + (east + 101.95) * scale,
            f64::from(map.y1) - (north + 101.95) * scale,
        );
        let centre = (
            f64::from(dot.x0 + dot.x1) / 2.0,
            f64::from(dot.y0 + dot.y1) / 2.0,
        );
        assert!(
            (centre.0 - want.0).abs() <= 1.0 && (centre.1 - want.1).abs() <= 1.0,
            "{name}: its dot at {centre:?}, its start at {want:?}"
        );
        click(&mut shell.ui, &mut screen, pin);
        assert_eq!(
            screen.state.start_area,
            u32::try_from(index).unwrap(),
            "{name}"
        );
        let title = shell
            .ui
            .get_child_recursive(root, chargen::town_page::TITLE)
            .unwrap();
        assert_eq!(
            shell
                .ui
                .text_element_mut(title)
                .unwrap()
                .glyphs
                .inq_text(false),
            *name,
            "the title names the start"
        );
        let pane = shell
            .ui
            .get_child_recursive(root, chargen::town_page::TEXT)
            .unwrap();
        let text = shell
            .ui
            .text_element_mut(pane)
            .unwrap()
            .glyphs
            .inq_text(false);
        assert!(text.starts_with(&format!("{name}\n\n")), "{name}: {text:?}");
    }
    // The page's Random draws among the world's own starts.
    for _ in 0..40 {
        screen.do_random(&mut shell.ui);
        assert!(screen.state.start_area < 2, "{}", screen.state.start_area);
    }
}

/// The screen point the map pages mark map coordinates `(east, north)` at, on their picture drawn
/// over `map`: their own placement on the picture's marker box, then the picture's scale. With
/// `crop`, the map pages' placement with the crop framed, on a marker box fine enough that its
/// truncation is far under a pixel, stretched over `map`.
fn marked_on_picture(
    map: dereth_ui::Box2D,
    crop: Option<chargen::town_page::LandCrop>,
    (east, north): (f64, f64),
) -> (f64, f64) {
    use dereth_client_contract::panels::map::MapFrame;
    use dereth_ui_screens::mapradar::map::{
        framed_marker, place_marker_on_map, MarkerArea, PAGE_WORLD, SHIPPED_NOTE_BINDING,
    };
    let Some(crop) = crop else {
        let (w, h) = chargen::town_page::MAP_PICTURE_SIZE;
        #[allow(clippy::cast_possible_truncation)]
        let (x, y) = place_marker_on_map(SHIPPED_NOTE_BINDING.2, east as f32, north as f32, (0, 0));
        return (
            f64::from(map.x0) + f64::from(x) * f64::from(map.width()) / f64::from(w),
            f64::from(map.y0) + f64::from(y) * f64::from(map.height()) / f64::from(h),
        );
    };
    let frame = MapFrame {
        west: PAGE_WORLD.west + crop.west * PAGE_WORLD.side,
        south: PAGE_WORLD.south + (1.0 - crop.north - crop.side) * PAGE_WORLD.side,
        side: crop.side * PAGE_WORLD.side,
    };
    let fine = MarkerArea {
        x0: 0,
        x1: 99_999,
        y0: 0,
        y1: 99_999,
    };
    let (x, y) = framed_marker(fine, Some(frame), east, north, (0, 0)).expect("in the crop");
    (
        f64::from(map.x0) + f64::from(x) / 100_000.0 * f64::from(map.width()),
        f64::from(map.y0) + f64::from(y) / 100_000.0 * f64::from(map.height()),
    )
}

/// Behaviour: chargen.town.a-worlds-own-starts-are-pinned-by-name-where-they-lie
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_world_with_its_own_map_picture_has_it_on_the_town_page_and_its_starts_where_the_map_pages_mark_them(
) {
    use dereth_assets::tables::StarterArea;
    use dereth_primitives::{CellId, Frame, Position, Quat, Vec3};
    use dereth_ui::region::{ImageSource, SurfaceOp, Zoom};
    let at = |cell: u32, x: f32, y: f32| {
        Position::new(
            CellId(cell),
            Frame::new(Vec3::new(x, y, 15.0), Quat::IDENTITY),
        )
    };
    // One start named for a shipped town: on a world's own picture it is the world's place too.
    let areas = [
        ("Holtburg Outpost", at(0xA9B4_0021, 84.0, 132.0)),
        ("Kehan", at(0x7697_0012, 54.0, 38.0)),
    ];
    // Whole, and cropped to a square about the two.
    let crops = [
        None,
        Some(chargen::town_page::LandCrop {
            west: 0.4,
            north: 0.2,
            side: 0.35,
        }),
    ];
    for crop in crops {
        let (mut shell, mut screen) = own_table_fixture(true, crop, |cg| {
            cg.starter_areas = areas
                .iter()
                .map(|(name, p)| StarterArea {
                    name: (*name).to_owned(),
                    locations: vec![*p],
                })
                .collect();
            for h in cg.heritage_groups.values_mut() {
                h.primary_start_areas = vec![0];
                h.secondary_start_areas = vec![1];
            }
        });
        screen.set_progress_state(&mut shell.ui, EcgProgress::Town);
        let root = screen.roots()[0];
        let map_element = shell
            .ui
            .get_child_recursive(root, chargen::town_page::MAP_PICTURE)
            .expect("the map's picture");
        let map = shell.ui.screen_box(map_element);
        // The world's own picture, from its own files, made the map's size.
        let image = shell
            .ui
            .node(map_element)
            .unwrap()
            .region
            .image
            .clone()
            .expect("a picture");
        assert_eq!(image.did, chargen::town_page::OWN_MAP_PICTURE);
        assert_eq!(image.source, ImageSource::World);
        assert_eq!(
            image.op,
            Some(SurfaceOp::Zoom(chargen::town_page::own_map_zoom(map, crop)))
        );
        if crop.is_none() {
            assert_eq!(
                image.op,
                Some(SurfaceOp::Zoom(Zoom::whole([map.width(), map.height()])))
            );
        }
        for (pin_id, _) in chargen::TOWN_BUTTONS {
            let pin = shell.ui.get_child_recursive(root, pin_id).unwrap();
            assert!(
                !shell.ui.node(pin).unwrap().region.flags.visible,
                "{pin_id:?}"
            );
        }
        for (index, (name, p)) in areas.iter().enumerate() {
            let id = dereth_ui::ElementId(0x7f01_0000 + u32::try_from(index).unwrap());
            let pin = shell
                .ui
                .get_child_recursive(root, id)
                .unwrap_or_else(|| panic!("{name}'s pin"));
            assert!(shell.ui.node(pin).unwrap().region.flags.visible, "{name}");
            let want = marked_on_picture(
                map,
                crop,
                chargen::town_page::map_coordinates(p.cell.0, p.frame.origin.x, p.frame.origin.y),
            );
            let dot = shell.ui.screen_box(pin);
            let centre = (
                f64::from(dot.x0 + dot.x1) / 2.0,
                f64::from(dot.y0 + dot.y1) / 2.0,
            );
            assert!(
                (centre.0 - want.0).abs() <= 1.5 && (centre.1 - want.1).abs() <= 1.5,
                "{name}: its dot at {centre:?}, the map pages mark it at {want:?}"
            );
            click(&mut shell.ui, &mut screen, pin);
            assert_eq!(
                screen.state.start_area,
                u32::try_from(index).unwrap(),
                "{name}"
            );
            let title = shell
                .ui
                .get_child_recursive(root, chargen::town_page::TITLE)
                .unwrap();
            assert_eq!(
                shell
                    .ui
                    .text_element_mut(title)
                    .unwrap()
                    .glyphs
                    .inq_text(false),
                *name,
                "the title names the start"
            );
        }
    }

    // Retail keeps its own map of the four towns and their four pins.
    let (mut shell, mut screen, _) = fixture(false);
    let root = screen.roots()[0];
    let map_element = shell
        .ui
        .get_child_recursive(root, chargen::town_page::MAP_PICTURE)
        .expect("the map's picture");
    let before = shell.ui.node(map_element).unwrap().region.image.clone();
    screen.set_progress_state(&mut shell.ui, EcgProgress::Town);
    let image = shell.ui.node(map_element).unwrap().region.image.clone();
    assert_eq!(image, before, "the retail map is untouched");
    assert!(image.is_some_and(|g| g.did != chargen::town_page::OWN_MAP_PICTURE && g.op.is_none()));
    for (pin_id, _) in chargen::TOWN_BUTTONS {
        let pin = shell.ui.get_child_recursive(root, pin_id).unwrap();
        assert!(
            shell.ui.node(pin).unwrap().region.flags.visible,
            "{pin_id:?}"
        );
    }
    assert!(shell
        .ui
        .get_child_recursive(root, dereth_ui::ElementId(0x7f01_0000))
        .is_none());
}

/// Behaviour: chargen.town.a-worlds-own-starts-are-pinned-by-name-where-they-lie
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn on_a_worlds_own_map_picture_a_town_whose_newcomers_start_underground_is_pinned_at_the_town() {
    // The shipped table's own four towns, whose newcomers start in training halls.
    let (mut shell, mut screen) = own_table_fixture(true, None, |_| {});
    screen.set_progress_state(&mut shell.ui, EcgProgress::Town);
    let root = screen.roots()[0];
    let map = shell
        .ui
        .get_child_recursive(root, chargen::town_page::MAP_PICTURE)
        .expect("the map's picture");
    let map = shell.ui.screen_box(map);
    // Each town as the game's maps name its place: 42.1N 33.6E, 33.6S 73.1E, 21.5S 1.8W and
    // 72.0N 60.7W.
    for (index, at) in [(33.6, 42.1), (73.1, -33.6), (-1.8, -21.5), (-60.7, 72.0)]
        .into_iter()
        .enumerate()
    {
        let name = chargen::TOWN_NAMES[index];
        let id = dereth_ui::ElementId(0x7f01_0000 + u32::try_from(index).unwrap());
        let pin = shell
            .ui
            .get_child_recursive(root, id)
            .unwrap_or_else(|| panic!("{name}'s pin"));
        let want = marked_on_picture(map, None, at);
        let dot = shell.ui.screen_box(pin);
        let centre = (
            f64::from(dot.x0 + dot.x1) / 2.0,
            f64::from(dot.y0 + dot.y1) / 2.0,
        );
        assert!(
            (centre.0 - want.0).abs() <= 1.5 && (centre.1 - want.1).abs() <= 1.5,
            "{name}: its dot at {centre:?}, the town at {want:?}"
        );
    }
}

/// A world's own map picture is cropped to the square Horizon's map frames about its land: every
/// pixel of the marker box not the open sea's color is land, a grid line over the sea is not (also
/// in a picture made several times larger, where a line and a crossing of two darken the sea
/// further), land the sea's blue-gray is, and land filling the box, or none, is the whole picture.
///
/// Behaviour: chargen.town.a-worlds-own-starts-are-pinned-by-name-where-they-lie
#[test]
fn a_worlds_own_map_picture_is_cropped_to_the_square_about_its_land() {
    use dereth_scene::world_map::{grid_colour, land_frame, sea_colour, Square};
    // The picture made twice its shipped size, three bytes a pixel, blue first.
    let (w, h) = (257 * 2, 267 * 2);
    let paint = |bgr: &mut Vec<u8>, x: usize, y: usize, [r, g, b]: [u8; 3]| {
        bgr[(y * w + x) * 3..][..3].copy_from_slice(&[b, g, r]);
    };
    let sea = sea_colour();
    let mut bgr = [sea[2], sea[1], sea[0]].repeat(w * h);
    assert_eq!(land_crop(&bgr, (w, h)), None, "all sea");
    // Grid lines across the sea, as a picture four times its shipped size has them: a sixth of
    // each of its pixels on a line is the line's, and a third where two cross.
    let (grid, sea_of) = (grid_colour(), |c: usize| f64::from(sea[c]));
    let blend = |t: f64| -> [u8; 3] {
        std::array::from_fn(|c| {
            let v = (sea_of(c) + t * (f64::from(grid[c]) - sea_of(c))).round();
            u8::try_from(dereth_primitives::num::to_i32_f64(v)).unwrap_or(0)
        })
    };
    for k in 0..w.max(h) {
        if k < w {
            paint(&mut bgr, k, 300, blend(1.0 / 6.0));
        }
        if k < h {
            paint(&mut bgr, 400, k, blend(1.0 / 6.0));
        }
    }
    paint(&mut bgr, 400, 300, blend(1.0 / 3.0));
    // A mark outside the marker box; and land, its eastern edge as blue-gray as a barren land is.
    paint(&mut bgr, 2, 2, [0, 0, 0]);
    for y in 100..200 {
        for x in 200..300 {
            let barren = x == 299;
            paint(
                &mut bgr,
                x,
                y,
                if barren {
                    [112, 133, 137]
                } else {
                    [68, 79, 39]
                },
            );
        }
    }
    // The marker box at twice its size: 12..496 across and 16..518 down.
    let whole = Square::WHOLE.side;
    let square = land_frame(Some([
        (200.0 - 12.0) / 484.0 * whole,
        (100.0 - 16.0) / 502.0 * whole,
        (300.0 - 12.0) / 484.0 * whole,
        (200.0 - 16.0) / 502.0 * whole,
    ]));
    let crop = land_crop(&bgr, (w, h)).expect("cropped to the land");
    for (got, want) in [
        (crop.west, square.x / whole),
        (crop.north, square.y / whole),
        (crop.side, square.side / whole),
    ] {
        assert!((got - want).abs() < 1e-9, "{crop:?} against {square:?}");
    }
    // Land over the whole box: the whole picture.
    for y in 0..h {
        for x in 0..w {
            paint(&mut bgr, x, y, [68, 79, 39]);
        }
    }
    assert_eq!(land_crop(&bgr, (w, h)), None, "all land");
}

/// A world's own map picture drawn again with new land on it, an island far to the north of the
/// rest, is cropped to take the island in: the crop is read off the picture, so it follows the land
/// the picture shows.
///
/// Behaviour: chargen.town.a-worlds-own-starts-are-pinned-by-name-where-they-lie
#[test]
fn a_worlds_map_picture_drawn_with_new_land_is_cropped_to_take_it_in() {
    use dereth_assets::world::CellLandblock;
    use dereth_scene::world_map::{picture, MapGrid, SIDE};
    let (w, h) = (257u32, 267u32);
    let game = dereth_assets::RenderSurface {
        id: dereth_client_runtime::assets::MAP_PICTURE,
        data_category: 6,
        width: w,
        height: h,
        format: 20,
        image_size: 0,
        data_offset: 0,
        default_palette_id: None,
    }
    .encode(&[120, 170, 200].repeat((w * h) as usize));
    // Sea, with grassland gently rising and falling over the landblocks `blocks`, east and north.
    let world = |blocks: &[(std::ops::Range<usize>, std::ops::Range<usize>)]| {
        let mut heights = [0.0; 256];
        for (i, h) in heights.iter_mut().enumerate() {
            *h = f32::from(u8::try_from(i).unwrap_or(0)) * 2.0;
        }
        let mut grid = MapGrid::new(vec!["WaterDeepSea".into(), "Grassland".into()], heights);
        let wave = |v: usize| (v % 32).abs_diff(16);
        for (east, north) in blocks {
            for bx in east.clone() {
                for by in north.clone() {
                    let mut land = CellLandblock {
                        id: DataId(0xFFFF),
                        lbi_exists: 0,
                        terrain: [1 << 2; 81],
                        height: [0; 81],
                        dense: None,
                    };
                    for (i, h) in land.height.iter_mut().enumerate() {
                        let (x, y) = (bx * 8 + i / 9, by * 8 + i % 9);
                        *h = u8::try_from(20 + (wave(x) + wave(y)) / 4).unwrap_or(0);
                    }
                    grid.add_landblock((bx, by), &land);
                }
            }
        }
        grid
    };
    let crop = |grid: MapGrid| {
        let drawn = picture::draw(&game, grid).expect("drawn");
        let bgr: Vec<u8> = drawn
            .rgb
            .chunks(3)
            .flat_map(|p| [p[2], p[1], p[0]])
            .collect();
        land_crop(&bgr, drawn.size).expect("cropped to the land")
    };
    let home = (60..140, 40..120);
    let before = crop(world(std::slice::from_ref(&home)));
    let after = crop(world(&[home, (100..130, 200..230)]));
    // The island's northern edge, as a share of the whole picture from its top: its last vertex
    // north, 230 landblocks up, three pixels a vertex, the picture's rows from the north.
    #[allow(clippy::cast_precision_loss)] // LINT-OK: pixels of the picture.
    let island_north = 3.0 * (2040.0 - 230.0 * 8.0) / SIDE as f64;
    assert!(before.north > island_north, "{before:?}");
    assert!(after.north <= island_north, "{after:?}");
    assert!(after.side > before.side, "{before:?} {after:?}");
    assert!(
        after.north + after.side <= 1.0 && after.side < 1.0,
        "{after:?}"
    );
}
