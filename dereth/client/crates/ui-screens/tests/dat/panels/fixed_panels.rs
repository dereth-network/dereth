//! The fixed panels: the frames round the view, and the view fitted to what they leave.
//! Fixture: shipped layouts loaded from the retail DATs, arranged as they are loaded.

use crate::common::layout::RegistrationOrder;

use dereth_primitives::ObjectId;
use dereth_ui::framework::Screen;
use dereth_ui::{ElemHandle, ElementId, UiSystem};
use dereth_ui_screens::hud::fixed_panels::{self, FixedPanels, SIDE_RADAR};
use dereth_ui_screens::screens::gameplay::{window, GamePlayScreen};
use dereth_ui_screens::view::{GameView, UiRequest};

/// The inventory's panel id, and secure trade's, combat's.
const INVENTORY: u32 = 7;
const TRADE: u32 = 20;
const COMBAT: u32 = 17;

fn screen(display: (i32, i32)) -> (UiSystem, GamePlayScreen, FixedPanels) {
    let (mut ui, _flow, _store) =
        crate::common::layout::load(display, RegistrationOrder::BeforeResolver);
    ui.lib.arrange = Some(fixed_panels::arrange);
    let mut s = GamePlayScreen::default();
    s.create(&mut dereth_ui::framework::ScreenCx::new(&mut ui))
        .expect("the gameplay screen builds from the arranged layout");
    let f = s.fixed.expect("the fixed frames");
    (ui, s, f)
}

/// x, y, width and height on the screen, or nothing while it is hidden.
fn at(ui: &UiSystem, h: ElemHandle) -> Option<(i32, i32, i32, i32)> {
    let b = ui.screen_box(h);
    ui.is_visible(h)
        .then_some((b.x0, b.y0, b.width(), b.height()))
}

fn find(ui: &UiSystem, s: &GamePlayScreen, id: ElementId) -> ElemHandle {
    ui.get_child_recursive(s.root().unwrap(), id)
        .unwrap_or_else(|| panic!("{id:?} is on the screen"))
}

/// Behaviour: panels.fixed.the-view-fills-what-the-frames-leave
#[test]
fn the_view_fills_what_the_frames_leave_at_800_by_600() {
    let (mut ui, mut s, f) = screen((800, 600));
    let toolbar = find(&ui, &s, window::TOOLBAR);
    assert_eq!(at(&ui, f.top), Some((0, 0, 800, 28)));
    assert_eq!(at(&ui, f.chat), Some((0, 500, 800, 100)));
    assert_eq!(at(&ui, toolbar), Some((491, 509, 309, 90)));
    assert_eq!(at(&ui, f.side), None);
    assert_eq!(at(&ui, f.lower), None);
    assert_eq!(at(&ui, f.view), Some((0, 28, 800, 472)));
    assert_eq!(at(&ui, f.radar.unwrap()), Some((680, 28, 120, 140)));

    s.recv_set_panel_visibility(&mut ui, INVENTORY, true);
    let side_radar = find(&ui, &s, SIDE_RADAR);
    let page = find(&ui, &s, window::INVENTORY_PAGE);
    assert_eq!(at(&ui, f.side), Some((491, 28, 309, 482)));
    assert_eq!(at(&ui, page), Some((500, 148, 300, 362)));
    assert_eq!(at(&ui, side_radar), Some((500, 28, 300, 120)));
    assert_eq!(at(&ui, f.radar.unwrap()), None);
    assert_eq!(at(&ui, f.view), Some((0, 28, 491, 472)));

    s.recv_set_panel_visibility(&mut ui, INVENTORY, false);
    assert_eq!(at(&ui, f.view), Some((0, 28, 800, 472)));
    assert_eq!(at(&ui, f.radar.unwrap()), Some((680, 28, 120, 140)));
}

/// Behaviour: panels.fixed.the-view-fills-what-the-frames-leave
#[test]
fn a_wide_screen_gives_its_room_to_the_view_and_the_side_panel() {
    let (mut ui, mut s, f) = screen((1920, 1080));
    s.recv_set_panel_visibility(&mut ui, INVENTORY, true);
    assert_eq!(at(&ui, f.top), Some((0, 0, 1920, 28)));
    assert_eq!(at(&ui, f.chat), Some((0, 980, 1920, 100)));
    assert_eq!(at(&ui, f.side), Some((1611, 28, 309, 962)));
    let page = find(&ui, &s, window::INVENTORY_PAGE);
    assert_eq!(at(&ui, page), Some((1620, 148, 300, 842)));
    assert_eq!(at(&ui, f.view), Some((0, 28, 1611, 952)));
}

/// Behaviour: panels.fixed.the-lower-panel-stands-on-the-chat
#[test]
fn trade_covers_the_combat_bar_on_top_of_the_chat_and_gives_it_back() {
    let (mut ui, mut s, f) = screen((800, 600));
    s.recv_set_panel_visibility(&mut ui, COMBAT, true);
    let combat = find(&ui, &s, ElementId(0x1000_005C));
    let trade = find(&ui, &s, ElementId(0x1000_005F));
    assert_eq!(at(&ui, f.lower), Some((0, 436, 800, 64)));
    assert_eq!(at(&ui, combat), Some((0, 436, 800, 64)));
    assert_eq!(at(&ui, f.view), Some((0, 28, 800, 408)));

    s.recv_set_panel_visibility(&mut ui, TRADE, true);
    assert_eq!(at(&ui, trade), Some((0, 391, 800, 109)));
    assert_eq!(at(&ui, combat), None);
    s.recv_set_panel_visibility(&mut ui, INVENTORY, true);
    assert_eq!(at(&ui, f.lower), Some((0, 391, 491, 109)));

    s.recv_set_panel_visibility(&mut ui, INVENTORY, false);
    s.recv_set_panel_visibility(&mut ui, TRADE, false);
    assert_eq!(at(&ui, combat), Some((0, 436, 800, 64)));
    s.recv_set_panel_visibility(&mut ui, COMBAT, false);
    assert_eq!(at(&ui, f.lower), None);
    assert_eq!(at(&ui, f.view), Some((0, 28, 800, 472)));
}

/// Behaviour: panels.fixed.the-view-fills-what-the-frames-leave
#[test]
fn a_taller_chat_takes_its_height_from_the_view() {
    let (mut ui, mut s, f) = screen((800, 600));
    ui.move_to(f.chat, 0, 400);
    ui.resize_to(f.chat, 800, 200);
    s.fit_fixed_panels(&mut ui);
    let toolbar = find(&ui, &s, window::TOOLBAR);
    assert_eq!(at(&ui, f.view), Some((0, 28, 800, 372)));
    assert_eq!(at(&ui, toolbar), Some((491, 509, 309, 90)));
}

/// A player whose eighteen shortcuts are all taken.
#[derive(Debug)]
struct Shortcuts;

impl GameView for Shortcuts {
    fn player(&self) -> Option<ObjectId> {
        Some(ObjectId(0x5000_0001))
    }
    fn shortcut(&self, slot: u32) -> Option<ObjectId> {
        Some(ObjectId(0x8000_0000 + slot))
    }
}

/// Behaviour: panels.fixed.one-row-of-nine-slots-and-eighteen-keys
#[test]
fn the_hotbar_shows_nine_slots_and_the_other_nine_still_answer_their_keys() {
    let (mut ui, mut s, _) = screen((800, 600));
    s.update_shortcuts(&mut ui, &Shortcuts);
    let toolbar = ui.screen_box(find(&ui, &s, window::TOOLBAR));
    assert_eq!(s.shortcuts.slots.len(), 18);
    for (i, slot) in s.shortcuts.slots.iter().enumerate() {
        let b = ui.screen_box(slot.handle);
        assert_eq!(b.y1 <= toolbar.y1, i < 9, "slot {i} at {b:?}");
        assert_eq!(b.y0 > toolbar.y1, i >= 9, "slot {i} at {b:?}");
    }
    for slot in 0..18 {
        assert_eq!(
            s.shortcuts.use_shortcut(slot, true, false),
            Some(UiRequest::Use(ObjectId(0x8000_0000 + slot))),
            "slot {slot}"
        );
    }
}

/// Every page of the side panel and of the lower one, by panel id.
const SIDE: [u32; 17] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 25];
const LOWER: [u32; 7] = [17, 18, 19, 20, 21, 22, 23];

/// Behaviour: panels.fixed.every-panel-opens-in-its-own-frame
#[test]
fn every_panel_opens_in_the_side_panel_or_on_the_chat_whatever_year_it_is_from() {
    for display in [(800, 600), (1920, 1080)] {
        let (mut ui, mut s, f) = screen(display);
        let ids = |pages: &[dereth_ui_screens::panels::panel_stack::PageInfo]| {
            let mut ids: Vec<u32> = pages.iter().map(|p| p.panel_id).collect();
            ids.sort_unstable();
            ids
        };
        assert_eq!(ids(&s.panels.pages), SIDE);
        let mut lower = ids(&s.env_panel.pages);
        lower.extend(ids(&s.combat_panel.pages));
        lower.sort_unstable();
        assert_eq!(lower, LOWER);

        let (right, chat) = (ui.screen_box(f.side), ui.screen_box(f.chat));
        for p in s.panels.pages.clone() {
            s.recv_set_panel_visibility(&mut ui, p.panel_id, true);
            let want = (right.x0 + 9, 148, 300, right.y1 + 1 - 148);
            assert_eq!(at(&ui, p.handle), Some(want), "panel {}", p.panel_id);
            s.recv_set_panel_visibility(&mut ui, p.panel_id, false);
        }
        for p in [s.env_panel.pages.clone(), s.combat_panel.pages.clone()].concat() {
            s.recv_set_panel_visibility(&mut ui, p.panel_id, true);
            let (x, y, w, h) = at(&ui, p.handle).expect("the page shows");
            assert_eq!((x, w), (0, display.0), "panel {}", p.panel_id);
            assert_eq!(y + h, chat.y0, "panel {}", p.panel_id);
            assert_eq!(ui.screen_box(f.view).y1 + 1, y, "panel {}", p.panel_id);
            s.recv_set_panel_visibility(&mut ui, p.panel_id, false);
        }
    }
}

/// A player who examines a sword, and then closes it.
#[derive(Debug)]
struct Examining;

const SWORD: ObjectId = ObjectId(0x8000_1234);
const SWORD_ICON: u32 = 0x0600_1036;

impl GameView for Examining {
    fn examine_request(&self) -> Option<(ObjectId, u64)> {
        Some((SWORD, 1))
    }
    fn appraisal(&self, id: ObjectId) -> Option<dereth_ui_screens::view::AppraisalView> {
        (id == SWORD).then(|| dereth_ui_screens::view::AppraisalView {
            delivery: 1,
            value: Some(12_500),
            burden: Some(1_200),
            use_text: Some("Swing it.".to_owned()),
            ..Default::default()
        })
    }
    fn name(&self, id: ObjectId) -> Option<&str> {
        (id == SWORD).then_some("Shimmering Isparian Sword")
    }
    fn slot_decoration(&self, _: ObjectId) -> Option<dereth_ui_screens::view::SlotDecoration> {
        Some(dereth_ui_screens::view::SlotDecoration {
            icon_id: SWORD_ICON,
            ..Default::default()
        })
    }
}

/// Behaviour: panels.fixed.an-examined-thing-opens-in-the-side-panel
#[test]
fn an_examined_thing_covers_the_open_page_of_the_side_panel_and_gives_it_back() {
    let (mut ui, mut s, f) = screen((800, 600));
    let examination = find(&ui, &s, window::EXAMINATION);
    let inventory = find(&ui, &s, window::INVENTORY_PAGE);
    s.recv_set_panel_visibility(&mut ui, INVENTORY, true);
    assert!(s.update_examination(&mut ui, &Examining));
    assert_eq!(at(&ui, examination), Some((500, 148, 300, 362)));
    assert_eq!(at(&ui, inventory), None);

    // Closing it brings that page back.
    click_close(&mut ui, &mut s, examination);
    s.fit_fixed_panels(&mut ui);
    assert_eq!(at(&ui, examination), None);
    assert_eq!(at(&ui, inventory), Some((500, 148, 300, 362)));

    // With nothing under it, closing it puts the side panel away.
    s.recv_set_panel_visibility(&mut ui, INVENTORY, false);
    ui.set_visible(examination, true);
    s.fit_fixed_panels(&mut ui);
    assert_eq!(at(&ui, examination), Some((500, 148, 300, 362)));
    assert!(s.examination.close_from_action(&mut ui));
    s.fit_fixed_panels(&mut ui);
    assert_eq!(at(&ui, f.side), None);

    // A page opened over it closes it.
    ui.set_visible(examination, true);
    s.fit_fixed_panels(&mut ui);
    s.recv_set_panel_visibility(&mut ui, INVENTORY, true);
    s.fit_fixed_panels(&mut ui);
    assert_eq!(at(&ui, examination), None);
    assert_eq!(at(&ui, inventory), Some((500, 148, 300, 362)));
}

/// Behaviour: panels.fixed.the-camera-moves-back-from-a-lower-or-wider-view
#[test]
fn the_camera_stands_close_beside_the_side_panel_and_far_over_a_tall_chat() {
    let (mut ui, mut s, f) = screen((800, 600));
    let is = |ui: &UiSystem, want: f32| {
        let is = f.camera_distance(ui);
        assert!((is - want).abs() < 1e-6, "{is} for {want}");
    };
    is(&ui, 1.1);
    s.recv_set_panel_visibility(&mut ui, INVENTORY, true);
    is(&ui, 1.0);
    ui.move_to(f.chat, 0, 240);
    ui.resize_to(f.chat, 800, 360);
    is(&ui, 1.1);
    s.recv_set_panel_visibility(&mut ui, INVENTORY, false);
    is(&ui, 1.6);
    ui.move_to(f.chat, 0, 370);
    ui.resize_to(f.chat, 800, 230);
    is(&ui, 1.35);
}

/// Behaviour: panels.fixed.the-side-by-side-vitals-option-is-not-offered
#[test]
fn the_character_options_leave_out_the_vitals_choice() {
    use dereth_ui_screens::view::PlayerOption;
    let offered = |fixed: bool| {
        let (mut ui, _flow, _store) =
            crate::common::layout::load((800, 600), RegistrationOrder::BeforeResolver);
        ui.lib.arrange = fixed.then_some(fixed_panels::arrange);
        let mut s = GamePlayScreen::default();
        s.create(&mut dereth_ui::framework::ScreenCx::new(&mut ui))
            .expect("the gameplay screen builds");
        s.character_options
            .rows
            .iter()
            .map(|r| r.option)
            .collect::<Vec<PlayerOption>>()
    };
    let (floating, fixed) = (offered(false), offered(true));
    assert!(floating.contains(&PlayerOption::SideBySideVitals));
    assert!(!fixed.contains(&PlayerOption::SideBySideVitals));
    assert_eq!(fixed.len() + 1, floating.len());
}

/// Click the button in the corner of the side panel's page `page` that closes it.
fn click_close(ui: &mut UiSystem, s: &mut GamePlayScreen, page: ElemHandle) {
    let x = close_button(ui, page).expect("the page has a close button");
    click(ui, s, x);
}

/// Click the middle of `h`.
fn click(ui: &mut UiSystem, s: &mut GamePlayScreen, h: ElemHandle) {
    let b = ui.screen_box(h);
    let (x, y) = ((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2);
    ui.mouse_move(dereth_primitives::LocalTime(0.0), x, y);
    ui.mouse_down(dereth_ui::focus::action::PRIMARY_CLICK, x, y);
    ui.mouse_up(dereth_ui::focus::action::PRIMARY_CLICK, x, y, false);
    pump(ui, s);
    s.fit_fixed_panels(ui);
}

/// The button that raises the action `page` is shown and hidden by.
fn close_button(ui: &UiSystem, page: ElemHandle) -> Option<ElemHandle> {
    use dereth_ui::props::attr;
    let number = |h, id| ui.node(h)?.merged_properties().get_enum(id);
    let action = number(page, attr::INPUT_ACTION)?;
    let mut under = ui.children(page);
    while let Some(h) = under.pop() {
        if number(h, attr::BUTTON_INPUT_ACTION) == Some(action) {
            return Some(h);
        }
        under.extend(ui.children(h));
    }
    None
}

fn pump(ui: &mut UiSystem, s: &mut GamePlayScreen) {
    for _ in 0..16 {
        let batch = ui.drain_outbox();
        if batch.is_empty() {
            break;
        }
        for d in batch {
            if let dereth_ui::Delivery::Element { msg, .. } = d {
                s.on_element_message(&mut dereth_ui::framework::ScreenCx::new(ui), &msg);
            }
        }
    }
}

/// Behaviour: panels.fixed.an-examined-item-shows-its-picture-value-and-burden
#[test]
fn an_examined_item_shows_its_picture_and_its_value_and_burden_above_the_text() {
    use dereth_ui_screens::panels::examination::{
        ITEM_BURDEN_TEXT, ITEM_DISPLAY_TEXT, ITEM_ICON, ITEM_VALUE_TEXT,
    };
    let (mut ui, mut s, _) = screen((800, 600));
    assert!(s.update_examination(&mut ui, &Examining));
    let examination = find(&ui, &s, window::EXAMINATION);
    let inside = |ui: &UiSystem, id| {
        ui.get_child_recursive(examination, id)
            .expect("a part of the item's page")
    };
    let icon = inside(&ui, ITEM_ICON);
    assert!(ui.is_visible(icon));
    let picture = ui.node(icon).unwrap().region.image.as_ref();
    assert_eq!(picture.expect("a picture").did.0, SWORD_ICON);
    let mut text = |id| {
        let h = inside(&ui, id);
        ui.text_element_mut(h).unwrap().glyphs.inq_text(false)
    };
    assert_eq!(text(ITEM_VALUE_TEXT), "Value: 12,500");
    assert_eq!(text(ITEM_BURDEN_TEXT), "1,200 Burden Units");
    let rest = text(ITEM_DISPLAY_TEXT);
    assert!(rest.contains("Swing it."), "{rest}");
    assert!(
        !rest.contains("Value") && !rest.contains("Burden"),
        "{rest}"
    );
}

/// Behaviour: panels.fixed.the-close-button-puts-a-page-away
#[test]
fn the_close_button_of_every_page_of_the_side_panel_puts_it_away() {
    let (mut ui, mut s, f) = screen((800, 600));
    for p in s.panels.pages.clone() {
        s.recv_set_panel_visibility(&mut ui, p.panel_id, true);
        assert!(f.side_open(&ui));
        click_close(&mut ui, &mut s, p.handle);
        assert!(!f.side_open(&ui), "panel {}", p.panel_id);
    }
}

/// A player in a combat mode.
#[derive(Debug)]
struct Fighting(u32);

impl GameView for Fighting {
    fn combat_mode(&self) -> u32 {
        self.0
    }
}

/// Behaviour: panels.fixed.the-lower-panel-stands-on-the-chat
#[test]
fn a_drawn_weapon_opens_the_combat_bar_on_the_chat_and_peace_puts_it_away() {
    let (mut ui, mut s, f) = screen((800, 600));
    s.update_indicators(&mut ui, &Fighting(1));
    assert_eq!(at(&ui, f.lower), None);
    for weapon in [2, 4] {
        s.update_indicators(&mut ui, &Fighting(weapon));
        pump(&mut ui, &mut s);
        s.fit_fixed_panels(&mut ui);
        assert_eq!(at(&ui, f.lower), Some((0, 436, 800, 64)), "mode {weapon}");
        s.update_indicators(&mut ui, &Fighting(1));
        pump(&mut ui, &mut s);
        s.fit_fixed_panels(&mut ui);
        assert_eq!(at(&ui, f.lower), None, "after mode {weapon}");
    }
}

/// An end-of-retail character with all three aetheria slots unlocked.
#[derive(Debug)]
struct Unlocked;

impl GameView for Unlocked {
    fn player(&self) -> Option<ObjectId> {
        Some(ObjectId(0x5000_0001))
    }
    fn int_stat(&self, _: ObjectId, prop: u32) -> Option<i32> {
        (prop == 0x142).then_some(7)
    }
}

/// Behaviour: panels.fixed.the-doll-has-the-slots-of-later-years
#[test]
fn the_doll_has_its_cloak_trinket_and_aetheria_slots_in_the_colors_of_the_rest() {
    use dereth_ui_screens::panels::era::{EraPanels, CLOAK_SLOT, TRINKET_SLOT};
    use dereth_ui_screens::panels::inventory::SIGIL_SLOTS;
    let (mut ui, mut s, _) = screen((800, 600));
    let mut era = EraPanels::default();
    era.post_init(&ui, s.root().unwrap());
    era.update(&mut ui, &Unlocked);
    s.recv_set_panel_visibility(&mut ui, INVENTORY, true);
    let [blue, yellow, red] = SIGIL_SLOTS;
    for (id, x, y) in [
        (CLOAK_SLOT, 192, 44),
        (TRINKET_SLOT, 8, 44),
        (blue, 126, 8),
        (yellow, 158, 8),
        (red, 190, 8),
    ] {
        let slot = find(&ui, &s, id);
        let (left, top, w, h) = at(&ui, slot).expect("the slot shows");
        let doll = ui.screen_box(ui.parent(slot).unwrap());
        assert_eq!((left - doll.x0, top - doll.y0, w, h), (x, y, 32, 32));
        // The picture of the empty slot is one the fixed panels draw in their own colors.
        let mut under = vec![slot];
        let mut recolored = false;
        while let Some(h) = under.pop() {
            under.extend(ui.children(h));
            let image = ui.node(h).unwrap().region.image.as_ref();
            recolored |= image.is_some_and(|i| fixed_panels::recolor(i.did).is_some());
        }
        assert!(recolored, "{id:?}");
    }
}

/// Behaviour: panels.fixed.the-chat-stands-on-the-foot-of-the-screen
#[test]
fn the_chats_enlarge_button_grows_it_up_from_the_foot_of_the_screen_and_back() {
    for display in [(800, 600), (1920, 1080)] {
        let (mut ui, mut s, f) = screen(display);
        let button = find(&ui, &s, ElementId(0x1000_046F));
        assert!(ui.is_visible(button));
        for want in [360, 100] {
            click(&mut ui, &mut s, button);
            assert_eq!(
                at(&ui, f.chat),
                Some((0, display.1 - want, display.0, want))
            );
            assert_eq!(ui.screen_box(f.view).y1 + 1, display.1 - want);
        }
        let barber = find(&ui, &s, window::BARBER);
        ui.set_visible(barber, true);
        // The barber stands over the view, at the same place on either screen.
        assert_eq!(at(&ui, barber), Some((20, 48, 500, 440)));
    }
}

/// A player of another world examined (with `true`), or a character of this world, each with its
/// own serial.
#[derive(Debug)]
struct Visiting(bool, u64);

const VISITOR: ObjectId = ObjectId(0x6000_0001);
const CHARACTER: ObjectId = ObjectId(0x5000_0002);

impl GameView for Visiting {
    fn examine_request(&self) -> Option<(ObjectId, u64)> {
        Some((if self.0 { VISITOR } else { CHARACTER }, self.1))
    }
    fn appraisal(&self, id: ObjectId) -> Option<dereth_ui_screens::view::AppraisalView> {
        use dereth_ui_screens::view::{AppraisalView, OtherWorldView};
        match id {
            VISITOR if self.0 => Some(AppraisalView {
                delivery: self.1,
                success: true,
                gear_plating_name: Some("Ann".into()),
                short_desc: Some(
                    "This player is on another world.
World: Frostfell"
                        .into(),
                ),
                other_world: Some(OtherWorldView {
                    player: VISITOR,
                    level: Some(42),
                    heritage: Some("Aluvian".into()),
                    gender: Some("Female".into()),
                    title: Some("Adventurer".into()),
                }),
                ..Default::default()
            }),
            CHARACTER if !self.0 => Some(AppraisalView {
                delivery: self.1,
                creature: true,
                template: true,
                level: Some(5),
                ..Default::default()
            }),
            _ => None,
        }
    }
    fn name(&self, id: ObjectId) -> Option<&str> {
        match id {
            VISITOR => Some("Ann@Frostfell"),
            CHARACTER => Some("Bel"),
            _ => None,
        }
    }
}

/// The side panel's examine page shows a player of another world on a page of its own: the name
/// alone as its title, its first line, and every one of its five rows inside the list, which
/// rises over the figure as far as it must on the shortest page, the bar above it rising with it; a
/// character examined next has both where the layout puts them.
///
/// Behaviour: presentation.other-worlds.examining-one-shows-a-page-of-its-own
#[test]
fn a_player_of_another_world_is_examined_on_its_own_page_in_the_side_panel() {
    use dereth_ui_screens::panels::examination::ExamineSubUi;
    let (mut ui, mut s, _) = screen((800, 600));
    let examination = find(&ui, &s, window::EXAMINATION);
    let list = find(&ui, &s, ElementId(0x1000_0335));
    // The bar between the figure and the rows, in two pieces.
    let bar = [0x1000_0461, 0x1000_0463].map(|id| find(&ui, &s, ElementId(id)));
    s.update_examination(&mut ui, &Visiting(false, 1));
    assert_eq!(s.examination.active, Some(ExamineSubUi::Char));
    let home = ui.screen_box(list);
    let bar_home = bar.map(|h| ui.screen_box(h));

    s.update_examination(&mut ui, &Visiting(true, 2));
    assert_eq!(at(&ui, examination), Some((500, 148, 300, 362)));
    assert_eq!(s.examination.active, Some(ExamineSubUi::OtherWorld));
    let mut text = |id: u32| {
        let h = ui
            .get_child_recursive(examination, ElementId(id))
            .expect("a part of the page");
        assert!(ui.is_visible(h), "{id:#010X} shown");
        ui.text_element_mut(h).unwrap().glyphs.inq_text(false)
    };
    assert_eq!(text(0x1000_012D), "Ann", "the name alone");
    assert_eq!(text(0x1000_0150), "This player is on another world.");
    assert_eq!(s.examination.misc_rows_drawn, 5);
    let shown = ui.screen_clip_box(list);
    let line = find(&ui, &s, ElementId(0x1000_0150));
    assert!(ui.screen_box(line).y1 < shown.y0, "the line stays clear");
    for h in bar {
        let b = ui.screen_box(h);
        assert!(
            b.y1 < shown.y0 && b.y0 > ui.screen_box(line).y1,
            "the bar {b:?} above the rows {shown:?}"
        );
    }
    let rows = ui.children(list);
    assert_eq!(rows.len(), 5);
    for row in rows {
        let r = ui.screen_box(row);
        assert!(
            r.y0 >= shown.y0 && r.y1 <= shown.y1,
            "a row {r:?} outside the list {shown:?}"
        );
    }

    s.update_examination(&mut ui, &Visiting(false, 3));
    assert_eq!(s.examination.active, Some(ExamineSubUi::Char));
    assert_eq!(ui.screen_box(list), home, "where the layout puts it");
    assert_eq!(bar.map(|h| ui.screen_box(h)), bar_home, "and the bar");
}
