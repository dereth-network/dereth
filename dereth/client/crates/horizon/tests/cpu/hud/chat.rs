//! The log window's input line is the game's chat entry: it opens on the game's draft, tells the
//! game every edit, sends to the destination the game holds, steps through the destinations the
//! game lets the player use, and takes the game's replies and recalled lines.
//!
//! Behaviour: none (experimental Horizon interface)

use dereth_client_contract::chat::entry::{EntryAction, EntryUpdate};
use dereth_client_contract::chat::interface::window::MAIN;
use dereth_client_contract::chat::mainchat::ChatFocusView;
use dereth_client_contract::UiRequest;
use dereth_horizon::draw::Rect;
use dereth_horizon::ui::game::GameState;
use dereth_horizon::ui::input::vk;

use crate::Harness;

fn in_world() -> GameState {
    let mut focus = ChatFocusView {
        focus: 1,
        ..ChatFocusView::default()
    };
    for f in [1, 3, 8] {
        focus.enabled[f] = true;
        focus.selectable[f] = true;
    }
    GameState {
        in_world: true,
        name: "Tester".into(),
        chat_focus: focus,
        chat_draft: "half a line".into(),
        ..GameState::default()
    }
}

fn key(h: &mut Harness, key: usize) {
    h.input.keys.push(key);
}

/// Enter pressed as the key map binds it: the key, and the game's enter-chat action.
fn open_line(h: &mut Harness) {
    h.input.keys.push(vk::ENTER);
    h.input
        .actions
        .push(dereth_client_contract::actions::chat_entry::BEGIN_CHAT_MODE.0);
}

#[test]
fn enter_opens_the_line_on_the_game_s_draft_and_each_edit_is_told_to_the_game() {
    let state = in_world();
    let mut h = Harness::new(Default::default());
    h.frame(&state);
    open_line(&mut h);
    let opened = h.frame(&state);
    assert!(h.ui.hud.log.typing());
    assert!(
        opened.requests.is_empty(),
        "opening on the draft changes nothing: {:?}",
        opened.requests
    );
    h.input.chars = vec!['!'];
    let typed = h.frame(&state);
    assert_eq!(
        typed.requests,
        [UiRequest::ChatEntry {
            window: MAIN,
            text: "half a line!".into(),
            action: EntryAction::Draft,
        }]
    );
}

#[test]
fn enter_sends_the_line_to_the_main_window_for_the_game_to_route_by_its_destination() {
    let state = in_world();
    let mut h = Harness::new(Default::default());
    h.frame(&state);
    open_line(&mut h);
    h.frame(&state);
    key(&mut h, vk::ENTER);
    let sent = h.frame(&state);
    assert_eq!(
        sent.requests,
        [UiRequest::ChatLine {
            text: "half a line".into(),
            window: MAIN,
        }]
    );
    assert!(!h.ui.hud.log.typing());
}

#[test]
fn tab_asks_for_the_next_destination_and_up_asks_the_game_for_the_line_before() {
    let state = in_world();
    let mut h = Harness::new(Default::default());
    h.frame(&state);
    open_line(&mut h);
    h.frame(&state);
    key(&mut h, vk::TAB);
    key(&mut h, vk::UP);
    let out = h.frame(&state);
    // After All in the game's menu order come Vassals, Fellowship (3), ...
    assert!(out.requests.contains(&UiRequest::SetTalkFocus { focus: 3 }));
    assert!(out.requests.contains(&UiRequest::ChatEntry {
        window: MAIN,
        text: "half a line".into(),
        action: EntryAction::Previous,
    }));
}

#[test]
fn a_reply_the_game_begins_opens_the_line_with_its_text() {
    let mut state = in_world();
    let mut h = Harness::new(Default::default());
    h.frame(&state);
    state.chat_entry = vec![EntryUpdate {
        window: MAIN,
        text: "@tell Borin, ".into(),
        cursor: 13,
        focus: true,
    }];
    h.frame(&state);
    state.chat_entry.clear();
    assert!(h.ui.hud.log.typing());
    key(&mut h, vk::ENTER);
    let sent = h.frame(&state);
    assert_eq!(
        sent.requests,
        [UiRequest::ChatLine {
            text: "@tell Borin, ".into(),
            window: MAIN,
        }]
    );
}

#[test]
fn escape_closes_the_line_and_leaves_the_draft_with_the_game() {
    let state = in_world();
    let mut h = Harness::new(Default::default());
    h.frame(&state);
    open_line(&mut h);
    h.frame(&state);
    key(&mut h, vk::ESCAPE);
    let out = h.frame(&state);
    assert!(!h.ui.hud.log.typing());
    assert!(
        !out.requests
            .iter()
            .any(|r| matches!(r, UiRequest::ChatLine { .. })),
        "nothing is sent"
    );
}

#[test]
fn the_line_s_caret_moves_with_the_arrows_and_typing_goes_in_at_it() {
    let state = in_world();
    let mut h = Harness::new(Default::default());
    h.frame(&state);
    open_line(&mut h);
    h.frame(&state);
    key(&mut h, vk::HOME);
    h.frame(&state);
    h.input.chars = "a ".chars().collect();
    let typed = h.frame(&state);
    assert_eq!(
        typed.requests,
        [UiRequest::ChatEntry {
            window: MAIN,
            text: "a half a line".into(),
            action: EntryAction::Draft,
        }]
    );
}

#[test]
fn control_a_then_c_copies_the_whole_line_and_control_v_pastes_over_it() {
    let state = in_world();
    let mut h = Harness::new(Default::default());
    h.frame(&state);
    open_line(&mut h);
    h.frame(&state);
    h.input.ctrl = true;
    key(&mut h, 0x41);
    key(&mut h, 0x43);
    h.frame(&state);
    assert_eq!(h.input.copied.take().as_deref(), Some("half a line"));
    h.input.paste = Some("a whole line".into());
    key(&mut h, 0x56);
    let pasted = h.frame(&state);
    assert_eq!(
        pasted.requests,
        [UiRequest::ChatEntry {
            window: MAIN,
            text: "a whole line".into(),
            action: EntryAction::Draft,
        }]
    );
}

#[test]
fn a_drag_over_the_log_selects_its_lines_and_control_c_copies_them() {
    use dereth_horizon::ui::game::ChatLine;
    let mut state = in_world();
    state.new_chat = vec![
        ChatLine {
            chat_type: 0,
            text: "You say, \"hello\"".into(),
            window: MAIN,
        },
        ChatLine {
            chat_type: 0,
            text: "Cora Vell says, \"well met\"".into(),
            window: MAIN,
        },
    ];
    let mut h = Harness::new(Default::default());
    h.frame(&state);
    state.new_chat.clear();
    let dock = h.ui.hud.log.dock;
    // Pressed above the lines (they sit at the bottom of the log) and dragged below the window.
    h.input.mouse = (dock.x + 20.0, dock.y + 10.0);
    h.input.down[0] = true;
    h.input.pressed[0] = true;
    h.frame(&state);
    h.input.mouse = (dock.x + 20.0, dock.bottom() + 40.0);
    h.frame(&state);
    h.input.down[0] = false;
    h.input.released[0] = true;
    h.frame(&state);
    h.input.ctrl = true;
    key(&mut h, 0x43);
    h.frame(&state);
    assert_eq!(
        h.input.copied.take().as_deref(),
        Some("You say, \"hello\"\nCora Vell says, \"well met\"")
    );
    // While the lines hold a selection, Control-C is the interface's: the game's C key (the
    // character window) never sees it. Without Control, C goes on to the game.
    {
        use dereth_input::host::HostEvent;
        use dereth_input::keys::Key;
        let mut front = dereth_horizon::runtime::HorizonFrontEnd::new(
            std::sync::Arc::new(dereth_horizon::art::Art::empty()),
            Default::default(),
            None,
        );
        std::mem::swap(&mut front.ui, &mut h.ui);
        let key = |vk, scan, pressed| HostEvent::KeyboardInput {
            key: Key::new(vk, scan),
            pressed,
            text: None,
        };
        assert!(front.host_event(&key(0x43, 0x2E, true), 0).forward);
        front.host_event(&key(0x11, 0x1D, true), 0);
        assert!(!front.host_event(&key(0x43, 0x2E, true), 0).forward);
        std::mem::swap(&mut front.ui, &mut h.ui);
    }
    // A click that is not dragged lets the selection go.
    h.input.ctrl = false;
    h.input.mouse = (dock.x + 20.0, dock.y + 10.0);
    h.input.down[0] = true;
    h.input.pressed[0] = true;
    h.frame(&state);
    h.input.down[0] = false;
    h.frame(&state);
    h.input.ctrl = true;
    key(&mut h, 0x43);
    h.frame(&state);
    assert!(h.input.copied.is_none());
}

/// The interface with the pieces and fonts the client carries, so its text has its widths.
fn with_fonts() -> Harness {
    use std::sync::Arc;
    let art = Arc::new(dereth_horizon::art::Art::new(Arc::new(
        dereth_horizon::pieces::Pieces::built_in().expect("the pieces built in"),
    )));
    Harness {
        ui: dereth_horizon::ui::HorizonUi::new(art, Default::default()),
        list: Default::default(),
        input: Default::default(),
        screen: (1920.0, 1080.0),
    }
}

#[test]
fn a_web_address_in_a_line_is_a_link_and_a_click_on_it_asks_to_open_it() {
    use dereth_horizon::ui::game::ChatLine;
    const URL: &str = "https://example.com/a?b=c";
    let mut state = in_world();
    state.new_chat = vec![ChatLine {
        chat_type: 0,
        text: format!(
            r#"<Tell:IIDString:1342177281:Ana>Ana<\Tell> says, "see {URL}." and https://example.org"#
        ),
        window: MAIN,
    }];
    let mut h = with_fonts();
    h.frame(&state);
    state.new_chat.clear();
    let link = h.ui.hud.log.control(URL).expect("the link is drawn");
    assert!(
        h.ui.hud.log.control("https://example.org").is_some(),
        "and the second"
    );
    // A press on the link, let go: the game is asked to open it, and nothing else happens.
    h.input.mouse = (link.x + link.w - 1.0, link.y + link.h / 2.0);
    h.input.down[0] = true;
    h.input.pressed[0] = true;
    let clicked = h.frame(&state);
    h.input.down[0] = false;
    h.input.released[0] = true;
    let released = h.frame(&state);
    assert_eq!(
        clicked.requests,
        [UiRequest::ChatLinkClicked(URL.into())],
        "the whole address, without the full stop"
    );
    assert!(released.requests.is_empty(), "{:?}", released.requests);
    assert!(
        !h.ui.hud.log.has_selection(),
        "a click on a link selects nothing"
    );
    // Beside it, a press is the log's own: it starts a selection and asks nothing.
    h.input.released[0] = false;
    h.input.mouse = (link.x + link.w + 40.0, link.y + link.h / 2.0);
    h.input.down[0] = true;
    h.input.pressed[0] = true;
    let beside = h.frame(&state);
    assert!(
        !beside
            .requests
            .iter()
            .any(|r| matches!(r, UiRequest::ChatLinkClicked(_))),
        "{:?}",
        beside.requests
    );
}

#[test]
fn a_line_with_a_link_copies_as_its_plain_text() {
    use dereth_horizon::ui::game::ChatLine;
    let mut state = in_world();
    state.new_chat = vec![ChatLine {
        chat_type: 0,
        text: "Cora says, \"https://example.com/x\"".into(),
        window: MAIN,
    }];
    let mut h = Harness::new(Default::default());
    h.frame(&state);
    state.new_chat.clear();
    let dock = h.ui.hud.log.dock;
    h.input.mouse = (dock.x + 20.0, dock.y + 10.0);
    h.input.down[0] = true;
    h.input.pressed[0] = true;
    h.frame(&state);
    h.input.mouse = (dock.x + 20.0, dock.bottom() + 40.0);
    h.frame(&state);
    h.input.down[0] = false;
    h.input.released[0] = true;
    h.frame(&state);
    h.input.ctrl = true;
    key(&mut h, 0x43);
    h.frame(&state);
    assert_eq!(
        h.input.copied.take().as_deref(),
        Some("Cora says, \"https://example.com/x\"")
    );
}

/// The line open with the talk-focus menu opened from the destination's name on it.
fn mode_menu(h: &mut Harness, state: &GameState) {
    h.frame(state);
    open_line(h);
    h.frame(state);
    let (_, label) = h.ui.hud.log.entry_drawn().expect("the line open");
    h.move_to(label.x + label.w / 2.0, label.y + label.h / 2.0);
    h.press();
    h.frame(state);
    h.release();
    h.frame(state);
    assert!(h.ui.hud.log.focus_menu_open(), "the menu opens");
}

/// A player with a long-named character selected, who may talk on All, Tell, Fellowship,
/// Monarch, Allegiance and General.
fn with_a_long_named_selection() -> GameState {
    let mut state = in_world();
    for f in [2, 5, 7] {
        state.chat_focus.enabled[f] = true;
        state.chat_focus.selectable[f] = true;
    }
    state.chat_focus.target = Some(dereth_client_contract::chat::mainchat::SpeakableTarget {
        id: 7,
        name: "Bartholomew Ironwhistle of the Northern Reaches".into(),
        talkable: true,
        ..Default::default()
    });
    state
}

#[test]
fn the_mode_menu_names_each_mode_in_full_on_an_opaque_plate_its_rows_padded_apart() {
    let state = with_a_long_named_selection();
    let mut h = Harness::with_built_in_art();
    mode_menu(&mut h, &state);
    let log = &h.ui.hud.log;
    let menu = log.menu_rect().expect("drawn");
    assert!(
        h.list
            .quads
            .iter()
            .any(|q| q.tex.is_none() && q.dst == menu && q.colour >> 24 == 0xFF),
        "an opaque ground under the plate"
    );
    for (focus, name) in [
        (1, "Chat"),
        (3, "Fellowship"),
        (5, "Monarch"),
        (7, "Allegiance"),
    ] {
        assert_eq!(log.focus_row_name(focus), Some(name), "whole");
    }
    let tell = log.focus_row_name(2).expect("listed");
    assert!(
        tell.starts_with("Tell to Barth") && tell.ends_with("...") && tell.len() < 40,
        "{tell:?}: cut short"
    );
    // Every row inside the plate less its padding, none over another, and every letter in its
    // row.
    // Inside the thin frame by its padding.
    let (pad, rim) = (dereth_ui_kit::chat::MODE_PAD, dereth_ui_kit::chat::MENU_RIM);
    assert_eq!(rim, 2.0, "a thin frame");
    let inside = Rect::new(
        menu.x + rim + pad.0 / 2.0,
        menu.y + rim + pad.1,
        menu.w - 2.0 * rim - pad.0,
        menu.h - 2.0 * (rim + pad.1),
    );
    let rows: Vec<Rect> = (0..14).filter_map(|f| log.focus_row(f)).collect();
    assert!(rows.len() >= 6);
    let top = rows
        .iter()
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .expect("a row");
    assert!(
        (top.x - inside.x).abs() < 0.01 && (top.y - inside.y).abs() < 0.01,
        "{top:?} stands at the frame's inset and its padding, {inside:?}"
    );
    for (i, r) in rows.iter().enumerate() {
        assert!(
            r.x >= inside.x - 0.01
                && r.y >= inside.y - 0.01
                && r.right() <= inside.right() + 0.01
                && r.bottom() <= inside.bottom() + 0.01,
            "{r:?} inside {inside:?}"
        );
        for other in &rows[i + 1..] {
            assert!(r.intersect(other).is_none(), "{r:?} over {other:?}");
        }
        for q in h.list.quads.iter().filter(|q| {
            // The letters, not the plate's own white pieces.
            q.tex.is_some()
                && q.colour & 0x00FF_FFFF != 0x00FF_FFFF
                && q.dst.y >= r.y
                && q.dst.y < r.bottom()
                && menu.contains(q.dst.x, q.dst.y)
        }) {
            assert!(
                q.dst.right() <= menu.right() - pad.0 + 1.0,
                "a letter at {:?} reaches the border",
                q.dst
            );
        }
    }
}

#[test]
fn the_line_names_its_mode_as_the_menu_does_cut_short_the_same_way() {
    let mut state = with_a_long_named_selection();
    state.chat_focus.focus = 2;
    let mut h = Harness::with_built_in_art();
    mode_menu(&mut h, &state);
    let log = &h.ui.hud.log;
    assert_eq!(log.entry_label(), log.focus_row_name(2), "the same name");
    state.chat_focus.focus = 7;
    h.frame(&state);
    assert_eq!(h.ui.hud.log.entry_label(), Some("Allegiance"));
}

#[test]
fn choosing_a_destination_keeps_the_line_open_wherever_its_row_stands() {
    let state = with_a_long_named_selection();
    let mut h = Harness::with_built_in_art();
    mode_menu(&mut h, &state);
    let rows: Vec<(u32, Rect)> = (0..14u32)
        .filter(|f| state.chat_focus.selectable[*f as usize])
        .filter_map(|f| h.ui.hud.log.focus_row(f).map(|r| (f, r)))
        .collect();
    for (focus, row) in rows {
        if !h.ui.hud.log.focus_menu_open() {
            // The line is still open: its label opens the menu again.
            let (_, label) = h.ui.hud.log.entry_drawn().expect("the line open");
            h.move_to(label.x + label.w / 2.0, label.y + label.h / 2.0);
            h.press();
            h.frame(&state);
            h.release();
            h.frame(&state);
            assert!(h.ui.hud.log.focus_menu_open(), "the menu opens again");
        }
        h.move_to(row.x + row.w / 2.0, row.y + row.h / 2.0);
        h.press();
        let chosen = h.frame(&state);
        h.release();
        h.frame(&state);
        assert!(
            chosen.requests.contains(&UiRequest::SetTalkFocus { focus }),
            "{focus}: {:?}",
            chosen.requests
        );
        assert!(h.ui.hud.log.typing(), "{focus}: the line stays open");
        assert!(!h.ui.hud.log.focus_menu_open(), "{focus}: the menu closes");
    }
}

/// The line open, `typed` typed into it, then "Tell to" the selection chosen from the menu: what
/// the line holds after.
fn tell_chosen_after_typing(typed: &str) -> (Option<String>, Vec<UiRequest>) {
    let mut state = with_a_long_named_selection();
    state.chat_draft.clear();
    let mut h = Harness::with_built_in_art();
    h.frame(&state);
    open_line(&mut h);
    h.frame(&state);
    h.input.chars = typed.chars().collect();
    h.frame(&state);
    let (_, label) = h.ui.hud.log.entry_drawn().expect("the line open");
    h.move_to(label.x + label.w / 2.0, label.y + label.h / 2.0);
    h.press();
    h.frame(&state);
    h.release();
    h.frame(&state);
    let row = h.ui.hud.log.focus_row(2).expect("Tell to listed");
    h.move_to(row.x + row.w / 2.0, row.y + row.h / 2.0);
    h.press();
    let mut requests = h.frame(&state).requests;
    h.release();
    requests.extend(h.frame(&state).requests);
    (h.ui.hud.log.typed().map(str::to_owned), requests)
}

#[test]
fn choosing_tell_to_the_selection_empties_a_tell_s_command_typed_alone() {
    let (typed, requests) = tell_chosen_after_typing("/tell");
    assert_eq!(typed.as_deref(), Some(""), "the line is open and empty");
    assert!(requests.contains(&UiRequest::SetTalkFocus { focus: 2 }));
    assert!(
        requests.contains(&UiRequest::ChatEntry {
            window: MAIN,
            text: String::new(),
            action: EntryAction::Draft,
        }),
        "the game is told the emptied line: {requests:?}"
    );
}

#[test]
fn choosing_tell_to_the_selection_keeps_a_tell_that_names_someone() {
    let (typed, _) = tell_chosen_after_typing("/tell Bob, hi");
    assert_eq!(typed.as_deref(), Some("/tell Bob, hi"));
}

/// The game's status line (chat type `0x1A`: the errors and refusals the game shows a moment in
/// centered over the view, and a plugin's error line) is shown at the top of the screen, where
/// this interface shows the game's feedback, whoever printed it; a line of any other type is not.
#[test]
fn a_status_line_is_shown_at_the_top_of_the_screen_and_another_line_is_not() {
    use dereth_horizon::ui::game::ChatLine;
    let mut h = Harness::new(Default::default());
    let line = |chat_type, text: &str| ChatLine {
        chat_type,
        text: text.into(),
        window: 0,
    };
    let state = GameState {
        new_chat: vec![line(0x1A, "not here"), line(0, "hello")],
        ..in_world()
    };
    h.frame(&state);
    assert_eq!(h.ui.hud.notices(), ["not here"]);
}

#[test]
fn a_reply_typed_asks_the_game_to_fill_in_who_it_goes_to() {
    let mut state = in_world();
    state.chat_draft.clear();
    let mut h = Harness::new(Default::default());
    h.frame(&state);
    open_line(&mut h);
    h.frame(&state);
    h.input.chars = "/r ".chars().collect();
    let typed = h.frame(&state);
    assert_eq!(
        typed.requests,
        [UiRequest::ChatEntry {
            window: MAIN,
            text: "/r ".into(),
            action: EntryAction::ExpandAlias,
        }]
    );
}
