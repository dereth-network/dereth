//! The screens leave out what the world's era lacks: on an Infiltration world the quest page has
//! no Contracts tab and the character page no Titles tab (a page left open on one moves to the
//! next tab), the paper doll no cloak or trinket slot, the character sheet no luminance section,
//! and the toolbar no journal button (the quest page never opens); on an end-of-retail world all
//! are there. A world the server announces without trade, tinkering, housing or chess never opens
//! the secure-trade, salvage, house purchase or chess window, and has no House tab on the map page.
//! Fixture: shipped layouts and strings loaded from the retail DATs.

use crate::common::layout::RegistrationOrder;

use dereth_primitives::EraId;
use dereth_ui::{Delivery, ElemHandle, Screen, UiSystem};
use dereth_ui_screens::panels::characterinfo::CharacterInfoPanel;
use dereth_ui_screens::panels::era::EraPanels;
use dereth_ui_screens::screens::gameplay::GamePlayScreen;
use dereth_ui_screens::view::{CharacterInfo, EraView, GameView};

#[derive(Debug)]
struct World(EraView);

impl GameView for World {
    fn era(&self) -> Option<&EraView> {
        Some(&self.0)
    }
}

fn world(era: EraId) -> World {
    World(EraView {
        era,
        era_announced: true,
        ..EraView::default()
    })
}

fn screen() -> (UiSystem, GamePlayScreen) {
    screen_as(false)
}

/// The game screen with its windows floating, or as fixed panels.
fn screen_as(fixed: bool) -> (UiSystem, GamePlayScreen) {
    let (mut ui, _flow, _store) =
        crate::common::layout::load((800, 600), RegistrationOrder::BeforeResolver);
    ui.lib.arrange = fixed.then_some(dereth_ui_screens::hud::fixed_panels::arrange);
    let mut s = GamePlayScreen::default();
    s.create(&mut dereth_ui::framework::ScreenCx::new(&mut ui))
        .expect("the gameplay screen builds from the shipped layout");
    pump(&mut ui, &mut s);
    (ui, s)
}

fn pump(ui: &mut UiSystem, s: &mut GamePlayScreen) {
    for _ in 0..16 {
        let batch = ui.drain_outbox();
        if batch.is_empty() {
            break;
        }
        for d in batch {
            if let Delivery::Element { msg, .. } = d {
                s.on_element_message(&mut dereth_ui::framework::ScreenCx::new(ui), &msg);
            }
        }
    }
}

fn open_tab(ui: &UiSystem, tab: ElemHandle) -> Option<dereth_ui::ElementId> {
    let page = ui.node(tab)?.region.parent?;
    ui.node(page)?
        .behaviour
        .as_ref()?
        .as_any()?
        .downcast_ref::<dereth_ui::widgets::panel::Panel>()?
        .open_tab
}

/// Behaviour: presentation.era.the-screens-leave-out-what-the-worlds-era-lacks
#[test]
fn an_infiltration_world_has_no_contracts_tab_and_the_quest_page_leaves_it() {
    let (mut ui, mut s) = screen();
    let root = s.roots()[0];
    let tab = ui
        .get_child_recursive(root, dereth_ui_screens::panels::contracts::TAB)
        .expect("the Contracts tab");
    // The quest page open on its Contracts tab, as a click on the tab leaves it.
    ui.broadcast_element_message(tab, dereth_ui::msg::element::id::MOUSE_CLICK, 0, 0);
    pump(&mut ui, &mut s);
    assert_eq!(
        open_tab(&ui, tab),
        Some(dereth_ui_screens::panels::contracts::TAB)
    );

    let mut era = EraPanels::default();
    era.post_init(&ui, root);
    assert!(era.update(&mut ui, &world(EraId::Infiltration)));
    pump(&mut ui, &mut s);
    let n = ui.node(tab).expect("alive");
    assert!(!n.region.flags.visible, "the tab is hidden");
    assert_eq!(
        open_tab(&ui, tab),
        None,
        "neither quest system is available"
    );
    // Applied once: the same era again changes nothing.
    assert!(!era.update(&mut ui, &world(EraId::Infiltration)));

    assert!(era.update(&mut ui, &world(EraId::Eor)));
    assert!(ui.node(tab).expect("alive").region.flags.visible);
}

/// Behaviour: presentation.era.the-screens-leave-out-what-the-worlds-era-lacks
#[test]
fn an_infiltration_character_sheet_has_no_luminance_section() {
    let (mut ui, s) = screen();
    let root = s.roots()[0];
    let header = dereth_ui_screens::panels::characterinfo::compose(
        &ui,
        "ID_CharacterInfo_Luminance_Header",
        &[],
    );
    assert!(!header.is_empty(), "the header's string is shipped");
    let info = CharacterInfo::default();

    let mut sheet = CharacterInfoPanel::default();
    sheet.post_init(&mut ui, root);
    sheet.write(&mut ui, Some(&info));
    assert!(sheet.text.contains(&header), "{}", sheet.text);

    sheet.era_features = EraId::Infiltration.features();
    sheet.write(&mut ui, Some(&info));
    assert!(!sheet.text.contains(&header), "{}", sheet.text);
}

/// Behaviour: presentation.era.the-screens-leave-out-what-the-worlds-era-lacks
#[test]
fn an_infiltration_world_has_no_titles_tab_and_no_cloak_or_trinket_slot() {
    for fixed in [false, true] {
        titles_cloak_and_trinket_follow_the_world(fixed);
    }
}

fn titles_cloak_and_trinket_follow_the_world(fixed: bool) {
    let (mut ui, mut s) = screen_as(fixed);
    let root = s.roots()[0];
    let titles = ui
        .get_child_recursive(root, dereth_ui_screens::panels::titles::PANEL)
        .expect("the Titles panel");
    let page = ui
        .node(titles)
        .and_then(|n| n.region.parent)
        .expect("its page");
    let tab_id = *ui
        .node(page)
        .and_then(|n| n.behaviour.as_ref())
        .and_then(|b| b.as_any())
        .and_then(<dyn std::any::Any>::downcast_ref::<dereth_ui::widgets::panel::Panel>)
        .expect("the character page is tabbed")
        .page_to_tab
        .get(&dereth_ui_screens::panels::titles::PANEL)
        .expect("a tab opens the Titles panel");
    let tab = ui
        .get_child_recursive(page, tab_id)
        .expect("the Titles tab");
    // The character page open on its Titles tab.
    ui.broadcast_element_message(tab, dereth_ui::msg::element::id::MOUSE_CLICK, 0, 0);
    pump(&mut ui, &mut s);
    assert_eq!(open_tab(&ui, tab), Some(tab_id));
    let slot = |ui: &UiSystem, id| {
        let h = ui
            .get_child_recursive(root, id)
            .expect("the paper doll slot");
        ui.node(h).expect("alive").region.flags.visible
    };
    let (cloak, trinket) = (
        dereth_ui_screens::panels::era::CLOAK_SLOT,
        dereth_ui_screens::panels::era::TRINKET_SLOT,
    );
    assert!(
        slot(&ui, cloak) && slot(&ui, trinket),
        "shown before any era"
    );

    // The strip's tabs, left to right, as the layout has them.
    let strip = |ui: &UiSystem| -> Vec<(ElemHandle, i32, i32, bool)> {
        let p = ui
            .node(page)
            .and_then(|n| n.behaviour.as_ref())
            .and_then(|b| b.as_any())
            .and_then(<dyn std::any::Any>::downcast_ref::<dereth_ui::widgets::panel::Panel>)
            .expect("tabbed");
        let mut tabs: Vec<_> = p
            .tab_to_page
            .keys()
            .filter_map(|&id| ui.get_child_recursive(page, id))
            .map(|h| {
                let n = ui.node(h).expect("alive");
                let b = n.region.box_;
                (h, b.x0, b.x1 + 1, n.region.flags.visible)
            })
            .collect();
        tabs.sort_by_key(|t| t.1);
        tabs
    };
    let own = strip(&ui);
    assert_eq!(own.len(), 3, "attributes, skills and titles");
    let (start, end) = (own[0].1, own[2].2);

    let mut era = EraPanels::default();
    era.post_init(&ui, root);
    assert!(era.update(&mut ui, &world(EraId::Infiltration)));
    pump(&mut ui, &mut s);
    assert!(
        !ui.node(tab).expect("alive").region.flags.visible,
        "the tab is hidden"
    );
    // Attributes and Skills grow over the strip, half each, their end caps at their ends.
    let left: Vec<(i32, i32)> = strip(&ui)
        .iter()
        .filter(|t| t.3)
        .map(|t| (t.1, t.2))
        .collect();
    let half = start + (end - start) / 2;
    assert_eq!(
        left,
        [(start, half), (half, end)],
        "the two tabs fill the strip"
    );
    let first = strip(&ui)[0].0;
    let caps: Vec<(i32, i32)> = ui
        .children(first)
        .iter()
        .map(|&c| {
            let b = ui.node(c).expect("alive").region.box_;
            (b.x0, b.x1 + 1)
        })
        .collect();
    assert!(
        caps.iter().any(|&(_, e)| e == half - start),
        "a part of the tab reaches its right end: {caps:?}"
    );
    assert_ne!(
        open_tab(&ui, tab),
        Some(tab_id),
        "the page left the Titles tab"
    );
    assert!(!slot(&ui, cloak) && !slot(&ui, trinket));

    assert!(era.update(&mut ui, &world(EraId::Eor)));
    assert!(ui.node(tab).expect("alive").region.flags.visible);
    assert!(slot(&ui, cloak) && slot(&ui, trinket));
    let back: Vec<(i32, i32)> = strip(&ui).iter().map(|t| (t.1, t.2)).collect();
    let own: Vec<(i32, i32)> = own.iter().map(|t| (t.1, t.2)).collect();
    assert_eq!(
        back, own,
        "with the Titles tab back each tab is in its own place"
    );
}

/// Behaviour: presentation.era.the-screens-leave-out-what-the-worlds-era-lacks
#[test]
fn an_infiltration_world_has_no_journal_button_and_never_opens_the_quest_page() {
    let (mut ui, mut s) = screen();
    let quest = s
        .panels
        .pages
        .iter()
        .find(|p| p.element == dereth_ui_screens::panels::journal::PAGE)
        .copied()
        .expect("the quest page is a page of the stack");
    let button = s
        .toolbar
        .buttons
        .iter()
        .find(|b| b.panel_id == quest.panel_id)
        .map(|b| b.handle)
        .expect("a toolbar button opens the quest page");
    let shown = |ui: &UiSystem, h| ui.node(h).expect("alive").region.flags.visible;
    s.recv_set_panel_visibility(&mut ui, quest.panel_id, true);
    assert!(shown(&ui, quest.handle), "the journal opens before any era");

    let infiltration = EraId::Infiltration.features();
    assert!(s.apply_era(&mut ui, infiltration));
    assert!(!s.apply_era(&mut ui, infiltration), "applied once");
    assert!(!shown(&ui, quest.handle), "the open quest page closes");
    assert!(!shown(&ui, button), "the button is hidden");
    s.recv_set_panel_visibility(&mut ui, quest.panel_id, true);
    assert!(!shown(&ui, quest.handle), "a key cannot open it");

    assert!(s.apply_era(&mut ui, EraId::Eor.features()));
    assert!(shown(&ui, button));
    s.recv_set_panel_visibility(&mut ui, quest.panel_id, true);
    assert!(shown(&ui, quest.handle));
}

/// Behaviour: presentation.era.the-panel-buttons-close-up-over-a-system-the-world-lacks
#[test]
fn on_an_infiltration_world_the_panel_buttons_close_up_over_the_missing_journal_button() {
    for fixed in [false, true] {
        the_buttons_close_up(fixed);
    }
}

fn the_buttons_close_up(fixed: bool) {
    let (mut ui, mut s) = screen_as(fixed);
    // The row of small panel buttons, as (handle, x) in the layout's own places, left to right.
    let row = |ui: &UiSystem, s: &GamePlayScreen| -> Vec<(ElemHandle, i32, bool)> {
        let first = s.toolbar.buttons[0].slot;
        let mut r: Vec<_> = s
            .toolbar
            .buttons
            .iter()
            .filter(|b| b.slot.y0 == first.y0 && b.slot.height() == first.height())
            .map(|b| {
                let n = ui.node(b.handle).expect("alive");
                (b.handle, n.region.box_.x0, n.region.flags.visible)
            })
            .collect();
        r.sort_by_key(|(_, x, _)| *x);
        r
    };
    let places: Vec<i32> = row(&ui, &s).iter().map(|(_, x, _)| *x).collect();
    assert_eq!(places.len(), 6, "six small panel buttons in one row");
    assert!(row(&ui, &s).iter().all(|(_, _, shown)| *shown));

    let width = |ui: &UiSystem, h: ElemHandle| ui.node(h).expect("alive").region.box_.width();
    let all = row(&ui, &s);
    let end = all[5].1 + width(&ui, all[5].0);
    let back = ui
        .get_child_recursive(s.roots()[0], dereth_ui_screens::toolbar::BAR_BACK)
        .expect("the bar's strip");
    let own_back = ui.node(back).expect("alive").region.box_;

    assert!(s.apply_era(&mut ui, EraId::Infiltration.features()));
    let shown: Vec<(ElemHandle, i32)> = row(&ui, &s)
        .iter()
        .filter(|(_, _, shown)| *shown)
        .map(|(h, x, _)| (*h, *x))
        .collect();
    assert_eq!(shown.len(), 5, "the journal button is hidden");
    assert_eq!(shown[0].1, places[0], "the first starts where the row does");
    assert_eq!(
        shown[4].1 + width(&ui, shown[4].0),
        end,
        "the last ends where the row does"
    );
    let gaps: Vec<i32> = shown.windows(2).map(|w| w[1].1 - w[0].1).collect();
    let (least, most) = (
        gaps.iter().min().copied().unwrap_or(0),
        gaps.iter().max().copied().unwrap_or(0),
    );
    assert!(most - least <= 1, "evenly spread: {gaps:?}");
    // The bar's black and gold strip runs behind the whole row, so there is no hole.
    let b = ui.node(back).expect("alive").region.box_;
    assert_eq!(
        (b.x0, b.x1 + 1),
        (places[0].min(own_back.x0), end),
        "the strip spans the row"
    );

    assert!(s.apply_era(&mut ui, EraId::Eor.features()));
    let back: Vec<i32> = s
        .toolbar
        .buttons
        .iter()
        .map(|b| ui.node(b.handle).expect("alive").region.box_.x0)
        .collect();
    let own: Vec<i32> = s.toolbar.buttons.iter().map(|b| b.slot.x0).collect();
    assert_eq!(back, own, "every button is back in its own place");
    assert_eq!(
        ui.node(
            ui.get_child_recursive(s.roots()[0], dereth_ui_screens::toolbar::BAR_BACK)
                .expect("the strip")
        )
        .expect("alive")
        .region
        .box_,
        own_back,
        "and the strip its own size"
    );
}

/// Behaviour: presentation.era.the-screens-leave-out-what-the-worlds-era-lacks
#[test]
fn a_world_without_trade_tinkering_housing_or_chess_never_opens_their_windows() {
    use dereth_ui_screens::panels::{minigame, salvage, slumlord, trade};
    let (mut ui, mut s) = screen();
    let page = |s: &GamePlayScreen, element| {
        s.panels
            .pages
            .iter()
            .chain(s.env_panel.pages.iter())
            .find(|p| p.element == element)
            .copied()
            .expect("a page of one of the stacks")
    };
    let shown = |ui: &UiSystem, h| ui.node(h).expect("alive").region.flags.visible;
    let windows = [
        ("trade", trade::WINDOW),
        ("tinkering", salvage::PANEL),
        ("housing", slumlord::PANEL),
        ("chess", minigame::PANEL),
    ];
    // Announced by the server over an end-of-retail world.
    let mut view = EraView {
        era: EraId::Eor,
        era_announced: true,
        ..EraView::default()
    };
    view.announced_features = dereth_primitives::EraFeatureOverrides::parse(
        "trade=false,tinkering=false,housing=false,chess=false",
    )
    .expect("parses")
    .0;
    let lacking = view.features();
    assert!(!lacking.apartments, "housing off takes apartments with it");
    for (system, element) in windows {
        let p = page(&s, element);
        assert_ne!(p.panel_id, 0, "{system}");
        s.recv_set_panel_visibility(&mut ui, p.panel_id, true);
        assert!(shown(&ui, p.handle), "{system}: opens before any era");
        s.apply_era(&mut ui, lacking);
        assert!(!shown(&ui, p.handle), "{system}: the open window closes");
        s.recv_set_panel_visibility(&mut ui, p.panel_id, true);
        assert!(!shown(&ui, p.handle), "{system}: nothing opens it");
        assert!(s.apply_era(&mut ui, EraId::Eor.features()));
        s.recv_set_panel_visibility(&mut ui, p.panel_id, true);
        assert!(shown(&ui, p.handle), "{system}: opens at the end of retail");
        s.recv_set_panel_visibility(&mut ui, p.panel_id, false);
    }
    // The chess window's toolbar lamp goes with it.
    let chess = page(&s, minigame::PANEL);
    let lamps: Vec<ElemHandle> = s
        .toolbar
        .buttons
        .iter()
        .filter(|b| b.panel_id == chess.panel_id)
        .map(|b| b.handle)
        .collect();
    s.apply_era(&mut ui, lacking);
    assert!(lamps.iter().all(|&h| !shown(&ui, h)));
    // Infiltration had every one of them.
    let infiltration = EraId::Infiltration.features();
    assert!(
        infiltration.trade && infiltration.tinkering && infiltration.housing && infiltration.chess
    );
}

/// Behaviour: presentation.era.the-screens-leave-out-what-the-worlds-era-lacks
#[test]
fn a_world_without_housing_has_no_house_tab_on_the_map_page() {
    let (mut ui, mut s) = screen();
    let root = s.roots()[0];
    let house = ui
        .get_child_recursive(root, dereth_ui_screens::panels::house::TAB)
        .expect("the House tab");
    ui.broadcast_element_message(house, dereth_ui::msg::element::id::MOUSE_CLICK, 0, 0);
    pump(&mut ui, &mut s);
    assert_eq!(
        open_tab(&ui, house),
        Some(dereth_ui_screens::panels::house::TAB)
    );
    let mut view = world(EraId::Infiltration);
    view.0.announced_features = dereth_primitives::EraFeatureOverrides::parse("housing=false")
        .expect("parses")
        .0;
    let mut era = EraPanels::default();
    era.post_init(&ui, root);
    assert!(era.update(&mut ui, &view));
    pump(&mut ui, &mut s);
    assert!(!ui.node(house).expect("alive").region.flags.visible);
    assert_ne!(
        open_tab(&ui, house),
        Some(dereth_ui_screens::panels::house::TAB),
        "the map page left the House tab"
    );
    // February 2005 had houses.
    assert!(era.update(&mut ui, &world(EraId::Infiltration)));
    assert!(ui.node(house).expect("alive").region.flags.visible);
}

#[derive(Debug)]
struct Facts {
    profile: EraView,
    bits: i32,
    magic: Option<dereth_client_contract::era::EraUiFacts>,
}
impl GameView for Facts {
    fn era(&self) -> Option<&EraView> {
        Some(&self.profile)
    }
    fn player(&self) -> Option<dereth_primitives::ObjectId> {
        Some(dereth_primitives::ObjectId(1))
    }
    fn int_stat(&self, _: dereth_primitives::ObjectId, prop: u32) -> Option<i32> {
        (prop == 0x142).then_some(self.bits)
    }
    fn era_ui(&self) -> dereth_client_contract::era::EraUiFacts {
        self.magic.unwrap_or_else(|| {
            dereth_client_contract::era::EraUiFacts::for_profile(self.profile.era)
        })
    }
    fn spell_tab(&self, tab: usize) -> &[u32] {
        if tab == 7 {
            &[777]
        } else {
            &[]
        }
    }
    fn character_info(&self) -> Option<CharacterInfo> {
        let mut info = CharacterInfo::default();
        info.aug_ints.insert(0xda, 2);
        Some(info)
    }
}
fn facts() -> Facts {
    Facts {
        profile: EraView::default(),
        bits: 0,
        magic: None,
    }
}
fn available(ui: &UiSystem, root: ElemHandle, id: dereth_ui::ElementId) -> (bool, bool) {
    let n = ui
        .node(ui.get_child_recursive(root, id).expect("authored element"))
        .unwrap();
    (n.region.flags.visible, n.should_be_mouse_visible)
}

/// Behaviour: presentation.era.aetheria-slots-follow-character-unlocks
#[test]
fn aetheria_quality_changes_refresh_visible_and_mouse_slots_without_an_era_change() {
    for fixed in [false, true] {
        aetheria_slots_follow_the_unlocks(fixed);
    }
}

fn aetheria_slots_follow_the_unlocks(fixed: bool) {
    use dereth_ui_screens::panels::inventory::SIGIL_SLOTS;
    let (mut ui, s) = screen_as(fixed);
    let root = s.roots()[0];
    let mut era = EraPanels::default();
    era.post_init(&ui, root);
    let mut w = facts();
    for bits in [0, 1, 2, 4, 7, 0x100] {
        w.bits = bits;
        era.update(&mut ui, &w);
        for (i, id) in SIGIL_SLOTS.into_iter().enumerate() {
            let has = bits & (1 << i) != 0;
            assert_eq!(
                available(&ui, root, id),
                (has, has),
                "bits={bits:#x}, slot={i}"
            );
        }
        assert!(!era.update(&mut ui, &w), "unchanged facts need no writes");
    }
    w.bits = 7;
    w.profile.era = EraId::Infiltration;
    era.update(&mut ui, &w);
    for id in SIGIL_SLOTS {
        assert_eq!(available(&ui, root, id), (false, false));
    }
}

/// Behaviour: presentation.era.shared-facts-follow-the-world-profile
#[test]
fn quest_system_combinations_keep_valid_tabs_and_remove_unavailable_click_targets() {
    use dereth_ui_screens::panels::{contracts, journal, pagelist};
    let (mut ui, mut s) = screen();
    let root = s.roots()[0];
    let mut era = EraPanels::default();
    era.post_init(&ui, root);
    let quest = s
        .panels
        .pages
        .iter()
        .find(|p| p.element == journal::PAGE)
        .copied()
        .unwrap();
    let button = s
        .toolbar
        .buttons
        .iter()
        .find(|b| b.panel_id == quest.panel_id)
        .unwrap()
        .handle;
    let initial = ui.get_child_recursive(root, journal::TAB).unwrap();
    ui.broadcast_element_message(initial, dereth_ui::msg::element::id::MOUSE_CLICK, 0, 0);
    pump(&mut ui, &mut s);
    let mut w = facts();
    for (journal_on, contracts_on) in [
        (true, true),
        (false, true),
        (true, false),
        (false, false),
        (true, true),
    ] {
        w.profile.announced_features.set("journal", journal_on);
        w.profile.announced_features.set("contracts", contracts_on);
        let features = w.era_features();
        s.apply_era(&mut ui, features);
        era.update(&mut ui, &w);
        pump(&mut ui, &mut s);
        for (id, has) in [
            (journal::TAB, journal_on),
            (pagelist::TAB, journal_on),
            (contracts::TAB, contracts_on),
        ] {
            assert_eq!(available(&ui, root, id), (has, has));
        }
        assert_eq!(
            ui.node(button).unwrap().region.flags.visible,
            journal_on || contracts_on
        );
        s.recv_set_panel_visibility(&mut ui, quest.panel_id, true);
        assert_eq!(
            ui.node(quest.handle).unwrap().region.flags.visible,
            journal_on || contracts_on
        );
        let tab = ui.get_child_recursive(root, journal::TAB).unwrap();
        let expected = if journal_on {
            Some(journal::TAB)
        } else if contracts_on {
            Some(contracts::TAB)
        } else {
            None
        };
        assert_eq!(open_tab(&ui, tab), expected);
    }
    let contract_tab = ui.get_child_recursive(root, contracts::TAB).unwrap();
    ui.broadcast_element_message(contract_tab, dereth_ui::msg::element::id::MOUSE_CLICK, 0, 0);
    pump(&mut ui, &mut s);
    w.bits = 1;
    era.update(&mut ui, &w);
    pump(&mut ui, &mut s);
    assert_eq!(open_tab(&ui, contract_tab), Some(contracts::TAB));
    let pages = ui.get_child_recursive(root, pagelist::TAB).unwrap();
    ui.broadcast_element_message(pages, dereth_ui::msg::element::id::MOUSE_CLICK, 0, 0);
    pump(&mut ui, &mut s);
    w.bits = 2;
    era.update(&mut ui, &w);
    pump(&mut ui, &mut s);
    assert_eq!(
        open_tab(&ui, pages),
        Some(pagelist::TAB),
        "valid journal subpage stays selected"
    );
}

/// Behaviour: presentation.era.shared-facts-follow-the-world-profile
#[test]
fn magic_controls_and_favorite_navigation_follow_independent_profile_facts() {
    use dereth_ui_screens::panels::{spellbook, spellcasting};
    let (mut ui, mut s) = screen();
    let root = s.roots()[0];
    let mut book = spellbook::SpellbookPanel::default();
    book.post_init(&mut ui, root);
    let mut bar = spellcasting::SpellcastingPanel::default();
    bar.post_init(&mut ui, root);
    let mut w = facts();
    w.magic = Some(dereth_client_contract::era::EraUiFacts {
        void_magic: false,
        spell_level_eight: true,
        spell_favorite_tabs: 7,
        idle_scroll_thumb: true,
        one_effects_panel: false,
        launch_wording: false,
        map_outdoors_only: false,
        spell_filter_panel: true,
        combat_keep_in_view: false,
    });
    book.update(&mut ui, &w);
    bar.update(&mut ui, &w);
    pump(&mut ui, &mut s);
    for (id, bit) in spellbook::FILTER_BUTTONS {
        assert_eq!(
            available(&ui, root, dereth_ui::ElementId(id)),
            (bit != 0x2000, bit != 0x2000)
        );
    }
    ui.requests.clear();
    let void_button = ui.get_element(spellbook::School::Void.button()).unwrap();
    ui.set_state(void_button, dereth_ui::StateId(1));
    book.update_filter(&mut ui, &w, spellbook::School::Void.button(), 0x2000);
    assert!(
        ui.requests.take().is_empty(),
        "hidden filter cannot write the mask"
    );
    let eighth = dereth_ui::ElementId(spellcasting::SUB_MENU_TAB_BUTTONS[7]);
    assert_eq!(available(&ui, root, eighth), (false, false));
    assert!(!bar.add_favorite(&mut ui, &w, 7, 777, -1, true));
    assert_eq!(w.spell_tab(7), &[777]);
    assert!(
        ui.requests.take().is_empty(),
        "projection never removes hidden favorites"
    );
    for which in [spellcasting::TabJump::Next, spellcasting::TabJump::Prev] {
        let panel = ui
            .node_mut(bar.panel.unwrap())
            .unwrap()
            .behaviour
            .as_mut()
            .unwrap()
            .as_any_mut()
            .unwrap()
            .downcast_mut::<dereth_ui::widgets::panel::Panel>()
            .unwrap();
        panel.open_tab = Some(dereth_ui::ElementId(0xdead));
        assert_eq!(
            bar.open_spell_tab(&mut ui, which).unwrap().0,
            spellcasting::SUB_MENU_TAB_BUTTONS[0]
        );
        pump(&mut ui, &mut s);
    }
    let last = bar
        .open_spell_tab(&mut ui, spellcasting::TabJump::Last)
        .unwrap();
    pump(&mut ui, &mut s);
    assert_eq!(last.0, spellcasting::SUB_MENU_TAB_BUTTONS[6]);
    assert_eq!(
        bar.open_spell_tab(&mut ui, spellcasting::TabJump::Next)
            .unwrap()
            .0,
        spellcasting::SUB_MENU_TAB_BUTTONS[0]
    );
    pump(&mut ui, &mut s);
    w.magic = None;
    book.update(&mut ui, &w);
    bar.update(&mut ui, &w);
    pump(&mut ui, &mut s);
    assert_eq!(available(&ui, root, eighth), (true, true));
    bar.open_spell_tab(&mut ui, spellcasting::TabJump::Last);
    pump(&mut ui, &mut s);
    w.profile.era = EraId::Infiltration;
    bar.update(&mut ui, &w);
    pump(&mut ui, &mut s);
    assert_eq!(
        bar.open_sub_menu_index(&ui),
        0,
        "an unavailable current tab falls back immediately"
    );
}

/// Behaviour: presentation.era.shared-facts-follow-the-world-profile
#[test]
fn fellowship_caption_uses_the_complete_dat_variant_only_for_its_option() {
    use dereth_client_contract::PlayerOption;
    use dereth_ui_screens::panels::era::option_caption;
    let (ui, _) = screen();
    assert_eq!(
        option_caption(&ui, PlayerOption::FellowshipShareXP, EraId::Eor.features()).as_deref(),
        Some("Share Fellowship Experience and Luminance")
    );
    assert_eq!(
        option_caption(
            &ui,
            PlayerOption::FellowshipShareXP,
            EraId::Infiltration.features()
        )
        .as_deref(),
        Some("Share Fellowship Experience")
    );
    assert_eq!(
        option_caption(
            &ui,
            PlayerOption::FellowshipShareLoot,
            EraId::Infiltration.features()
        ),
        None
    );
}

/// Behaviour: presentation.era.shared-facts-follow-the-world-profile
#[test]
fn character_section_refreshes_when_only_augmentation_availability_changes() {
    let (mut ui, s) = screen();
    let root = s.roots()[0];
    let mut sheet = CharacterInfoPanel::default();
    sheet.post_init(&mut ui, root);
    ui.set_visible(sheet.panel.unwrap(), true);
    let mut w = facts();
    w.profile.announced_features.set("luminance", false);
    assert!(sheet.update(&mut ui, &w));
    let with = sheet.text.clone();
    w.profile
        .announced_features
        .set("innate_augmentations", false);
    w.profile.announced_features.set("augmentations", false);
    assert!(sheet.update(&mut ui, &w));
    assert_ne!(sheet.text, with);
    assert!(sheet.sections[4].is_empty());
    w.profile
        .announced_features
        .set("innate_augmentations", true);
    w.profile.announced_features.set("augmentations", true);
    assert!(sheet.update(&mut ui, &w));
    assert_eq!(sheet.text, with);
}

/// Behaviour: presentation.era.shared-facts-follow-the-world-profile
#[test]
fn character_options_restore_controls_and_refresh_complete_captions_on_feature_changes() {
    use dereth_client_contract::PlayerOption;
    let (mut ui, mut s) = screen();
    let mut w = facts();
    let original: Vec<_> = s.character_options.rows.iter().map(|r| r.option).collect();
    let boxed = s.character_options.row_count();
    let mut remaining = dereth_ui_screens::panels::remaining::RemainingPanels::default();
    remaining.post_init(&mut ui, s.roots()[0]);
    for era in [
        EraId::Infiltration,
        EraId::Eor,
        EraId::Infiltration,
        EraId::Eor,
    ] {
        w.profile.era = era;
        s.apply_era(&mut ui, w.era_features());
        s.character_options.on_player_option_changed(&mut ui, &w);
        remaining.update(&mut ui, &w);
        let expected = Some(if era == EraId::Eor {
            "Share Fellowship Experience and Luminance"
        } else {
            "Share Fellowship Experience"
        });
        let share = remaining
            .fellowship_options
            .boxes
            .iter()
            .find(|b| b.option == PlayerOption::FellowshipShareXP)
            .unwrap();
        assert_eq!(share.label.as_deref(), expected);
        let p = &s.character_options;
        assert_eq!(
            p.row_of(PlayerOption::ShowCloak).is_some(),
            era == EraId::Eor
        );
        let i = p.row_of(PlayerOption::FellowshipShareXP).unwrap();
        assert_eq!(
            p.rows[i].label.as_deref(),
            Some(if era == EraId::Eor {
                "Share Fellowship Experience and Luminance"
            } else {
                "Share Fellowship Experience"
            })
        );
        if era == EraId::Eor {
            assert_eq!(
                p.rows.iter().map(|r| r.option).collect::<Vec<_>>(),
                original
            );
            assert_eq!(p.row_count(), boxed);
        }
    }
}

#[derive(Debug)]
struct MapWorld {
    era: EraView,
    coords: (f32, f32),
}
impl GameView for MapWorld {
    fn era(&self) -> Option<&EraView> {
        Some(&self.era)
    }
    fn era_features(&self) -> dereth_primitives::EraFeatures {
        EraId::Eor.features()
    }
    fn player_coords(&self) -> Option<(f32, f32)> {
        Some(self.coords)
    }
    fn player_outside(&self) -> bool {
        true
    }
}

/// Behaviour: map.regions.follow-world-profile
#[test]
fn map_notes_rebuild_for_profile_changes_with_identical_features_and_snapshot_views() {
    use dereth_client_contract::panels::map::GameMap;
    use dereth_ui::region::ImageSource;
    use dereth_ui_screens::mapradar::map;
    let (mut ui, _flow, store) =
        crate::common::layout::load((800, 600), RegistrationOrder::BeforeResolver);
    ui.assets = Some(store);
    let mut s = GamePlayScreen::default();
    s.create(&mut dereth_ui::framework::ScreenCx::new(&mut ui))
        .expect("gameplay layout");
    pump(&mut ui, &mut s);
    let mut w = MapWorld {
        era: EraView::default(),
        coords: (0.0, 0.0),
    };
    let mut old = Vec::new();
    for (profile, count, yanshi) in [
        (EraId::Infiltration, 50, 179),
        (EraId::Eor, 53, 175),
        (EraId::Infiltration, 50, 179),
    ] {
        let old_tooltip = s
            .map_notes
            .iter()
            .find(|h| ui.node(**h).unwrap().tooltip_text.as_deref() == Some("Fiun Outpost"))
            .copied()
            .map(|note| {
                ui.start_tooltip_at_mouse(note, 10.0)
                    .expect("live note tooltip")
            });
        w.era.era = profile;
        let snap = dereth_client_contract::GameSnapshot::from_view(&w);
        s.apply_era(&mut ui, w.era_features());
        assert!(s.refresh_map_profile(&mut ui, &snap));
        assert_eq!(s.map_notes.len(), count);
        // The end of retail's picture is the interface's own; an earlier world's is in its files.
        let image = s.map.map_image.and_then(|h| ui.node(h));
        assert_eq!(
            image.and_then(|n| Some(n.region.image.as_ref()?.source)),
            Some(if profile == EraId::Eor {
                ImageSource::Interface
            } else {
                ImageSource::World
            })
        );
        if let Some(tooltip) = old_tooltip {
            assert!(
                ui.node(tooltip).is_none(),
                "removed region tooltip cannot survive"
            );
        }
        assert!(
            old.iter().all(|h| ui.node(*h).is_none()),
            "old rollover elements must be destroyed"
        );
        let rows: Vec<_> = s
            .map_notes
            .iter()
            .map(|h| {
                let node = ui.node(*h).unwrap();
                (node.tooltip_text.as_deref().unwrap(), node.region.box_)
            })
            .collect();
        for name in ["Fiun Outpost", "Sanamar", "Silyun"] {
            assert_eq!(rows.iter().any(|(n, _)| *n == name), profile == EraId::Eor);
        }
        let (_, rect) = rows.iter().find(|(n, _)| *n == "Yanshi").unwrap();
        assert_eq!(
            (rect.x0, rect.y0, rect.width(), rect.height()),
            (yanshi, 145, 7, 6)
        );
        old = s.map_notes.clone();
        assert!(!s.refresh_map_profile(&mut ui, &w));
        assert_eq!(s.map_notes, old);
    }
    // A world whose files hold an earlier map names the places on that one.
    w.era.game_map = Some(GameMap::SEP_2001);
    assert!(s.refresh_map_profile(&mut ui, &w));
    assert_eq!(s.map_notes.len(), 32);
    // The page's layout puts its own picture back when it is shown; the world's is drawn again.
    let image = s.map.map_image.expect("the map image");
    ui.set_media_image(image, map::graphic::MAP_IMAGE, 1);
    let source = |ui: &UiSystem| Some(ui.node(image)?.region.image.as_ref()?.source);
    assert_eq!(source(&ui), Some(ImageSource::Interface));
    assert!(!s.refresh_map_profile(&mut ui, &w));
    assert_eq!(source(&ui), Some(ImageSource::World));
}

/// A note on the map page: its name, its box from the map's corner, how many fills mark it, and
/// whether every one is in a mark's colors.
type NoteRow = (String, (i32, i32, i32, i32), usize, bool);

fn note_rows(ui: &UiSystem, s: &GamePlayScreen) -> Vec<NoteRow> {
    use dereth_client_contract::panels::map::{MARK_INSIDE, MARK_RIM};
    let map = ui.screen_box(s.map.map_image.expect("the map element"));
    s.map_notes
        .iter()
        .map(|h| {
            let node = ui.node(*h).unwrap();
            let b = ui.screen_box(*h);
            let fills = &node.region.surface_fills;
            (
                node.tooltip_text.clone().unwrap_or_default(),
                (b.x0 - map.x0, b.y0 - map.y0, b.width(), b.height()),
                fills.len(),
                fills
                    .iter()
                    .all(|f| f.color == MARK_RIM || f.color == MARK_INSIDE),
            )
        })
        .collect()
}

/// Behaviour: none (this client's own map page, for a world that names its own places)
#[test]
fn a_world_s_own_places_are_the_map_s_notes_marked_by_kind_and_a_world_naming_none_keeps_its_53() {
    use dereth_client_contract::panels::map::{mark_runs, MapPlace, MapPlaceKind, WorldPlaces};
    use dereth_ui_screens::mapradar::map::place_marker_on_map;
    let (mut ui, _flow, store) =
        crate::common::layout::load((800, 600), RegistrationOrder::BeforeResolver);
    ui.assets = Some(store);
    let mut s = GamePlayScreen::default();
    s.create(&mut dereth_ui::framework::ScreenCx::new(&mut ui))
        .expect("gameplay layout");
    pump(&mut ui, &mut s);
    let place = |kind, name: &str, ns, ew| MapPlace {
        kind,
        name: name.to_owned(),
        ns,
        ew,
    };
    let own = WorldPlaces(
        vec![
            place(MapPlaceKind::Town, "Kehan", -20.0, -30.0),
            place(MapPlaceKind::Landmark, "Drudge Windmill", 10.0, 60.0),
        ]
        .into(),
    );
    let mut w = MapWorld {
        era: EraView {
            own_places: Some(own),
            ..EraView::default()
        },
        coords: (0.0, 0.0),
    };
    assert!(s.refresh_map_profile(&mut ui, &w));
    let area = s.map.marker_area;
    let (tx, ty) = place_marker_on_map(area, -30.0, -20.0, (9, 8));
    let (lx, ly) = place_marker_on_map(area, 60.0, 10.0, (5, 5));
    assert_eq!(
        note_rows(&ui, &s),
        [
            (
                "Drudge Windmill".to_owned(),
                (lx, ly, 5, 5),
                mark_runs(MapPlaceKind::Landmark).len(),
                true
            ),
            (
                "Kehan".to_owned(),
                (tx, ty, 9, 8),
                mark_runs(MapPlaceKind::Town).len(),
                true
            ),
        ]
    );
    assert!(!s.refresh_map_profile(&mut ui, &w), "unchanged, untouched");

    // On the open page, the town under the pointer is framed as a note is, and its mark lies
    // inside the frame.
    let maps = s
        .panels
        .pages
        .iter()
        .find(|p| p.element == dereth_ui::ElementId(0x1000_018C))
        .expect("the maps page")
        .panel_id;
    s.recv_set_panel_visibility(&mut ui, maps, true);
    pump(&mut ui, &mut s);
    let town = s.map_notes[1];
    let b = ui.screen_box(town);
    ui.mouse_move(
        dereth_primitives::LocalTime(0.0),
        (b.x0 + b.x1) / 2,
        (b.y0 + b.y1) / 2,
    );
    let mut back = dereth_ui::RecordingDrawBackend::default();
    ui.draw(&mut back);
    let edges = back
        .calls
        .iter()
        .filter(|c| c.image == Some(dereth_ui_screens::mapradar::map::graphic::NOTE_EDGE))
        .count();
    assert_eq!(edges, 4, "framed");
    let fills: Vec<_> = back
        .calls
        .iter()
        .filter(|c| c.who == town)
        .flat_map(|c| c.fills.iter())
        .collect();
    assert!(!fills.is_empty());
    assert!(fills
        .iter()
        .all(|f| f.x > b.x0 && f.y > b.y0 && f.x + f.w - 1 < b.x1 && f.y < b.y1));

    // A world naming none of its own: the 53 notes, unmarked, as the picture marks them.
    w.era = EraView::default();
    assert!(s.refresh_map_profile(&mut ui, &w));
    let notes = note_rows(&ui, &s);
    assert_eq!(notes.len(), 53);
    assert!(notes.iter().all(|(_, _, fills, _)| *fills == 0));
    assert!(notes.iter().any(|(name, _, _, _)| name == "Holtburg"));
}

/// A world framed to its land has its map picture drawn with the frame's part over the marker
/// area, and its places and the player where the frame puts them; before its frame is known its
/// picture is drawn whole at the image's size; a world shown whole keeps the picture as it is
/// and retail's placement.
///
/// Behaviour: none (this client's own map page, for a world whose land is its own)
#[test]
fn a_world_framed_to_its_land_fills_the_map_page_with_the_frame() {
    use dereth_client_contract::panels::map::{MapFrame, MapPlace, MapPlaceKind, WorldPlaces};
    use dereth_ui::region::{SurfaceOp, Zoom};
    use dereth_ui_screens::mapradar::map::{framed_marker, framed_picture, place_marker_on_map};
    let (mut ui, _flow, store) =
        crate::common::layout::load((800, 600), RegistrationOrder::BeforeResolver);
    ui.assets = Some(store);
    let mut s = GamePlayScreen::default();
    s.create(&mut dereth_ui::framework::ScreenCx::new(&mut ui))
        .expect("gameplay layout");
    pump(&mut ui, &mut s);
    let frame = MapFrame {
        west: -60.0,
        south: 10.0,
        side: 40.0,
    };
    let own = WorldPlaces(
        vec![MapPlace {
            kind: MapPlaceKind::Town,
            name: "Kehan".to_owned(),
            ns: 30.0,
            ew: -40.0,
        }]
        .into(),
    );
    let mut w = MapWorld {
        era: EraView {
            own_places: Some(own.clone()),
            map_frame: None,
            ..EraView::default()
        },
        coords: (30.0, -40.0),
    };
    let image = s.map.map_image.expect("the map image");
    let op = |ui: &UiSystem| ui.node(image).and_then(|n| n.region.image.as_ref()?.op);
    let b = ui.node(image).expect("the map image").region.box_;
    let size = [b.x1 - b.x0 + 1, b.y1 - b.y0 + 1];
    assert_eq!(size, [257, 267], "the picture's own size");
    // Before the frame is worked out: the world's whole picture, at the image's size.
    s.update_map(&mut ui, &w);
    assert_eq!(op(&ui), Some(SurfaceOp::Zoom(Zoom::whole(size))));
    assert!(!s.map_update_due(ui.now.0));
    w.era.map_frame = Some(frame);
    assert!(s.refresh_map_profile(&mut ui, &w));
    let area = s.map.marker_area;
    assert_eq!(
        op(&ui),
        Some(SurfaceOp::Zoom(framed_picture(area, frame, size)))
    );
    // The player's mark is placed again at once, not at the page's next turn.
    assert!(s.map_update_due(ui.now.0));
    // The town in the frame's middle, in the middle of the marker area.
    let at = framed_marker(area, Some(frame), -40.0, 30.0, (9, 8)).expect("in the frame");
    assert_eq!(note_rows(&ui, &s)[0].1, (at.0, at.1, 9, 8));
    let middle = ((area.x0 + area.x1) / 2, (area.y0 + area.y1) / 2);
    assert!((at.0 + 4 - middle.0).abs() <= 1 && (at.1 + 4 - middle.1).abs() <= 1);
    // The player too, and off the frame not at all.
    s.update_map(&mut ui, &w);
    let icon = s.map.player_icon.expect("the player icon");
    let shown = |ui: &UiSystem| ui.node(icon).is_some_and(|n| n.region.flags.visible);
    assert!(shown(&ui));
    w.coords = (0.0, 0.0);
    s.update_map(&mut ui, &w);
    assert!(!shown(&ui));
    assert!(!s.refresh_map_profile(&mut ui, &w), "unchanged, untouched");

    // Shown whole: the picture whole at the image's size, and the notes where retail places
    // them.
    w.era.map_frame = None;
    assert!(s.refresh_map_profile(&mut ui, &w));
    assert_eq!(op(&ui), Some(SurfaceOp::Zoom(Zoom::whole(size))));
    let (x, y) = place_marker_on_map(area, -40.0, 30.0, (9, 8));
    assert_eq!(note_rows(&ui, &s)[0].1, (x, y, 9, 8));
}

/// A world that brings its own map picture and names none of its places has the picture drawn at
/// the image's size, whatever size it was made at, framed to its land once the frame is known, and
/// none of the game's notes over it. A retail world's picture is drawn as it is, under its 53
/// notes.
///
/// Behaviour: none (this client's own map page, for a world that brings its own map picture)
#[test]
fn a_world_bringing_its_own_map_picture_has_it_fitted_to_the_map_page_and_retail_keeps_its_own() {
    use dereth_client_contract::panels::map::MapFrame;
    use dereth_ui::region::{SurfaceOp, Zoom};
    use dereth_ui_screens::mapradar::map::framed_picture;
    let (mut ui, _flow, store) =
        crate::common::layout::load((800, 600), RegistrationOrder::BeforeResolver);
    ui.assets = Some(store);
    let mut s = GamePlayScreen::default();
    s.create(&mut dereth_ui::framework::ScreenCx::new(&mut ui))
        .expect("gameplay layout");
    pump(&mut ui, &mut s);
    let image = s.map.map_image.expect("the map image");
    let op = |ui: &UiSystem| ui.node(image).and_then(|n| n.region.image.as_ref()?.op);
    let b = ui.node(image).expect("the map image").region.box_;
    let size = [b.x1 - b.x0 + 1, b.y1 - b.y0 + 1];
    assert_eq!(size, [257, 267], "the picture's own size");

    // Retail: the picture as it is, and the notes.
    let mut w = MapWorld {
        era: EraView::default(),
        coords: (0.0, 0.0),
    };
    s.refresh_map_profile(&mut ui, &w);
    assert_eq!(op(&ui), None);
    assert_eq!(note_rows(&ui, &s).len(), 53);

    // The world's own picture: whole at the image's size, with no notes.
    w.era.own_map_picture = true;
    assert!(s.refresh_map_profile(&mut ui, &w));
    assert_eq!(op(&ui), Some(SurfaceOp::Zoom(Zoom::whole(size))));
    assert!(note_rows(&ui, &s).is_empty());
    assert!(!s.refresh_map_profile(&mut ui, &w), "unchanged, untouched");

    // Framed to its land: the frame's part over the marker area.
    let frame = MapFrame {
        west: -60.0,
        south: 10.0,
        side: 40.0,
    };
    w.era.map_frame = Some(frame);
    assert!(s.refresh_map_profile(&mut ui, &w));
    assert_eq!(
        op(&ui),
        Some(SurfaceOp::Zoom(framed_picture(
            s.map.marker_area,
            frame,
            size
        )))
    );

    // Back to retail: as it was.
    w.era = EraView::default();
    assert!(s.refresh_map_profile(&mut ui, &w));
    assert_eq!(op(&ui), None);
    assert_eq!(note_rows(&ui, &s).len(), 53);
}

/// Behaviour: map.coordinates.zero-has-no-hemisphere
#[test]
fn map_coordinate_widget_uses_empty_zero_suffix_and_preserves_tiny_signs() {
    let (mut ui, mut s) = screen();
    let mut w = MapWorld {
        era: EraView::default(),
        coords: (0.0, -0.0),
    };
    let text = s.map.coordinate_text.unwrap();
    s.update_map(&mut ui, &w);
    assert_eq!(
        ui.text_element_mut(text).unwrap().glyphs.inq_text(false),
        "0.0, 0.0"
    );
    w.coords = (-0.001, 0.001);
    let snap = dereth_client_contract::GameSnapshot::from_view(&w);
    s.update_map(&mut ui, &snap);
    assert_eq!(
        ui.text_element_mut(text).unwrap().glyphs.inq_text(false),
        "0.0S, 0.0E"
    );
}

/// Behaviour: presentation.era.endurance-information-follows-the-world-profile
#[test]
fn character_endurance_section_refreshes_without_character_changes() {
    let (mut ui, s) = screen();
    let mut sheet = CharacterInfoPanel::default();
    sheet.post_init(&mut ui, s.roots()[0]);
    ui.set_visible(sheet.panel.unwrap(), true);
    let mut w = facts();
    assert!(sheet.update(&mut ui, &w));
    let before = sheet.text.clone();
    let bonus = sheet.sections[1].clone();
    assert!(!bonus.is_empty());
    let info = w.character_info();
    // The announcement turns the benefits off on a world whose era has them.
    w.profile
        .announced_features
        .set("endurance_benefits", false);
    assert_eq!(w.character_info(), info);
    assert!(sheet.update(&mut ui, &w));
    assert_eq!(sheet.sections.len(), 5);
    assert!(!sheet.text.contains(&bonus));
    assert!(!sheet.update(&mut ui, &w));
    w.profile.announced_features.set("endurance_benefits", true);
    assert!(sheet.update(&mut ui, &w));
    assert_eq!(sheet.text, before);
}

/// Behaviour: presentation.era.a-fellowship-always-shares-without-the-founders-choice
/// A world without the founder's choice has no Share Experience box on the fellowship panel, and
/// the box is back on a world with it.
#[test]
fn a_world_without_fellowship_options_has_no_share_box() {
    use dereth_client_contract::PlayerOption;
    use dereth_ui_screens::options::toggle::FELLOWSHIP_OPTION_BOXES;
    let (mut ui, s) = screen();
    let root = s.roots()[0];
    let shown = |ui: &UiSystem, id| {
        let h = ui.get_child_recursive(root, id).expect("in the layout");
        ui.node(h).expect("alive").region.flags.visible
    };
    let boxes = |option| {
        FELLOWSHIP_OPTION_BOXES
            .iter()
            .find(|(_, o)| *o == option)
            .map(|(id, _)| *id)
            .expect("a box of the panel")
    };
    let mut w = world(EraId::Eor);
    w.0.announced_features.set("fellowship_options", false);
    let mut panels = EraPanels::default();
    panels.post_init(&ui, root);
    assert!(panels.update(&mut ui, &w));
    assert!(!shown(&ui, boxes(PlayerOption::FellowshipShareXP)));
    assert!(shown(&ui, boxes(PlayerOption::FellowshipShareLoot)));
    w.0.announced_features.set("fellowship_options", true);
    assert!(panels.update(&mut ui, &w));
    assert!(shown(&ui, boxes(PlayerOption::FellowshipShareXP)));
    for (flag, gone) in [
        (
            "fellowship_share_loot",
            boxes(PlayerOption::FellowshipShareLoot),
        ),
        (
            "fellowship_auto_accept",
            boxes(PlayerOption::FellowshipAutoAcceptRequests),
        ),
        (
            "fellowship_open",
            dereth_ui_screens::panels::fellowship::OPEN_BUTTON,
        ),
    ] {
        w.0.announced_features.set(flag, false);
        assert!(panels.update(&mut ui, &w));
        assert!(!shown(&ui, gone), "{flag}");
        assert!(
            shown(&ui, boxes(PlayerOption::IgnoreFellowshipRequests)),
            "{flag}"
        );
        w.0.announced_features.set(flag, true);
        assert!(panels.update(&mut ui, &w));
        assert!(shown(&ui, gone), "{flag}");
    }
}

/// Behaviour: presentation.era.key-rows-and-option-keys-follow-the-world
/// The key page's rows follow the world: built before the world says, they are built again when
/// it does, without the keys of what it lacks; the binding itself is kept in the map.
#[test]
fn the_key_page_lists_only_what_the_world_has() {
    let (mut ui, mut s) = screen();
    let input = crate::common::manager();
    let all = s.key_bindings_init_options(&mut ui, &input);
    assert!(all > 0);
    assert!(!s.key_bindings.take_era_change(), "built for what it knew");
    let lacking = dereth_primitives::EraFeatures {
        housing: false,
        apartments: false,
        ..dereth_primitives::EraFeatures::ALL
    };
    assert!(s.apply_era(&mut ui, lacking));
    assert!(s.key_bindings.take_era_change(), "to be built again");
    let fewer = s.key_bindings_init_options(&mut ui, &input);
    assert!(fewer < all, "{fewer} of {all}");
    assert!(!s.key_bindings.take_era_change());
    assert!(s.apply_era(&mut ui, dereth_primitives::EraFeatures::ALL));
    assert!(s.key_bindings.take_era_change());
    assert_eq!(s.key_bindings_init_options(&mut ui, &input), all);
}

/// Behaviour: presentation.era.every-interface-refuses-what-the-world-lacks
/// A rank is a fact about a world with chess: the line leaves the sheet without it.
#[test]
fn the_character_sheet_has_a_chess_rank_only_with_chess() {
    let (mut ui, s) = screen();
    let root = s.roots()[0];
    let mut sheet = CharacterInfoPanel::default();
    sheet.post_init(&mut ui, root);
    let info = CharacterInfo::default();
    sheet.era_features = dereth_primitives::EraFeatures::ALL;
    sheet.write(&mut ui, Some(&info));
    assert!(sheet.text.contains("Chess"), "{}", sheet.text);
    sheet.era_features.chess = false;
    sheet.write(&mut ui, Some(&info));
    assert!(!sheet.text.contains("Chess"), "{}", sheet.text);
    assert!(sheet.text.contains("Fishing"), "{}", sheet.text);
}

/// The drawn map is a picture over the part of the map image that shows the world, under every note
/// and mark, and each note carries its mark; without it the page is the game's picture and its
/// notes alone, as it was.
///
/// Behaviour: map.drawn.lies-inside-the-game-s-frame-with-its-places-marked
#[test]
fn the_drawn_land_lies_under_the_marks_and_goes_when_the_game_s_map_is_chosen() {
    use dereth_client_contract::panels::map::notes;
    use dereth_ui::region::ImageSource;
    use dereth_ui_screens::mapradar::map::GameMap;
    let (mut ui, _flow, store) =
        crate::common::layout::load((800, 600), RegistrationOrder::BeforeResolver);
    ui.assets = Some(store);
    let mut s = GamePlayScreen::default();
    s.create(&mut dereth_ui::framework::ScreenCx::new(&mut ui))
        .expect("gameplay layout");
    pump(&mut ui, &mut s);
    let mut w = MapWorld {
        era: EraView::default(),
        coords: (0.0, 0.0),
    };
    s.refresh_map_profile(&mut ui, &w);
    let image = s.map.map_image.expect("the map image");
    let picture = |ui: &UiSystem| {
        let g = ui.node(image).and_then(|n| n.region.image.clone());
        g.map(|g| (g.did, g.source, g.op))
    };
    let (was, before) = (picture(&ui), note_rows(&ui, &s));
    assert!(s.map.land.is_none());

    w.era.drawn_map = true;
    assert!(s.refresh_map_profile(&mut ui, &w));
    assert!(!s.refresh_map_profile(&mut ui, &w), "unchanged, untouched");
    let land = s.map.land.expect("the land");
    let node = ui.node(land).expect("the land");
    assert!(node.region.flags.visible);
    let g = node.region.image.as_ref().expect("its picture");
    assert_eq!(
        (g.source, g.width, g.height),
        (ImageSource::Drawn, 242, 251)
    );
    let (b, m) = (ui.screen_box(land), ui.screen_box(image));
    assert_eq!(
        (b.x0 - m.x0, b.y0 - m.y0, b.width(), b.height()),
        (6, 8, 242, 251)
    );
    // Under every other child of the map image: the player's mark, the house's and the notes.
    let children = &ui.node(image).expect("the map image").region.children;
    assert_eq!(children.first(), Some(&land));
    assert!(children.len() > 50);
    assert_eq!(picture(&ui), was, "the game's picture stays under it");
    let marks: Vec<usize> = notes(GameMap::LAST).map(|n| n.mark_runs().len()).collect();
    let rows = note_rows(&ui, &s);
    assert_eq!(rows.iter().map(|r| r.2).collect::<Vec<_>>(), marks);
    assert!(rows
        .iter()
        .zip(&before)
        .all(|(a, b)| (&a.0, a.1) == (&b.0, b.1)));

    w.era.drawn_map = false;
    assert!(s.refresh_map_profile(&mut ui, &w));
    assert!(!ui.node(land).expect("the land").region.flags.visible);
    assert_eq!(note_rows(&ui, &s), before);
}

/// Zoomed in, the drawn map's page has the notes of the places it shows, where it shows them, and
/// the player's mark with them; the whole again, it has every note where the game's picture does.
///
/// Behaviour: map.drawn.zooms-with-the-wheel-and-moves-with-a-drag
#[test]
fn a_drawn_map_zoomed_in_has_the_notes_and_the_player_where_it_shows_them() {
    use dereth_client_contract::panels::map::{
        MapFrame, MapPlace, MapPlaceKind, MapZoom, WorldPlaces,
    };
    use dereth_ui_screens::mapradar::map::{framed_marker, SHIPPED_NOTE_BINDING};
    let (mut ui, _flow, store) =
        crate::common::layout::load((800, 600), RegistrationOrder::BeforeResolver);
    ui.assets = Some(store);
    let mut s = GamePlayScreen::default();
    s.create(&mut dereth_ui::framework::ScreenCx::new(&mut ui))
        .expect("gameplay layout");
    pump(&mut ui, &mut s);
    let mut w = MapWorld {
        era: EraView {
            drawn_map: true,
            ..EraView::default()
        },
        coords: (42.2, 33.8),
    };
    s.update_map(&mut ui, &w);
    let whole = note_rows(&ui, &s);
    let shown = MapFrame {
        west: 23.6,
        south: 32.0,
        side: 20.48,
    };
    w.era.map_zoom = Some(MapZoom {
        shown,
        places: WorldPlaces(
            vec![MapPlace {
                kind: MapPlaceKind::Town,
                name: "Holtburg".into(),
                ns: 42.2,
                ew: 33.8,
            }]
            .into(),
        ),
    });
    assert!(s.refresh_map_profile(&mut ui, &w));
    assert!(
        s.map_update_due(ui.now.0),
        "the player's mark moves at once"
    );
    s.update_map(&mut ui, &w);
    let rows = note_rows(&ui, &s);
    assert!(rows.len() < 12, "{rows:?}");
    let image = s.map.map_image.expect("the map image");
    let from = ui.screen_box(image);
    let middle = |ui: &UiSystem, h, (w, h2): (i32, i32)| {
        let b = ui.screen_box(h);
        (b.x0 - from.x0 + w / 2, b.y0 - from.y0 + h2 / 2)
    };
    let at = framed_marker(SHIPPED_NOTE_BINDING.2, Some(shown), 33.8, 42.2, (0, 0))
        .expect("on the page");
    let holtburg = rows
        .iter()
        .position(|r| r.0 == "Holtburg")
        .map(|i| s.map_notes[i])
        .expect("Holtburg's note");
    assert_eq!(middle(&ui, holtburg, (9, 8)), at);
    let icon = s.map.player_icon.expect("the player's mark");
    assert_eq!(middle(&ui, icon, (17, 16)), at);

    w.era.map_zoom = None;
    assert!(s.refresh_map_profile(&mut ui, &w));
    assert_eq!(note_rows(&ui, &s), whole);
}
