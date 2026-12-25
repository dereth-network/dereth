//! Character select logs a character in, deletes or restores one only after the player says yes,
//! and the scripted log-in takes the character `-u` names.
//!
//! Behaviour: none (this client's own interface, not a behaviour of the retail client)

use dereth_client_contract::pregame::CharacterAction;
use dereth_horizon::options::{HorizonOptions, StartScreen};
use dereth_horizon::ui::game::{CharacterEntry, GameState};
use dereth_horizon::ui::input::vk;
use dereth_horizon::ui::pregame::LobbyLayout;
use dereth_primitives::ObjectId;

use crate::Harness;

fn account() -> GameState {
    GameState {
        connected: true,
        connect_phase: dereth_horizon::ui::game::ConnectPhase::Ready,
        host: "127.0.0.1:9000".into(),
        world: Some("Test".into()),
        characters: vec![
            CharacterEntry {
                id: ObjectId(0x5000_0001),
                name: "First".into(),
                delete_seconds: 0,
            },
            CharacterEntry {
                id: ObjectId(0x5000_0002),
                name: "Second".into(),
                delete_seconds: 0,
            },
        ],
        ..GameState::default()
    }
}

fn log_ons(actions: &[CharacterAction]) -> Vec<ObjectId> {
    actions
        .iter()
        .filter_map(|a| match a {
            CharacterAction::LogOn(id) => Some(*id),
            _ => None,
        })
        .collect()
}

#[test]
fn enter_asks_to_log_in_and_only_a_second_enter_sends_the_log_on() {
    let state = account();
    let mut h = Harness::new(HorizonOptions {
        screen: StartScreen::Lobby,
        ..HorizonOptions::default()
    });
    h.frame(&state);
    h.input.keys.push(vk::DOWN);
    h.frame(&state);
    h.input.keys.push(vk::ENTER);
    let asked = h.frame(&state);
    assert!(asked.character_actions.is_empty());
    h.input.keys.push(vk::ENTER);
    let confirmed = h.frame(&state);
    assert_eq!(
        log_ons(&confirmed.character_actions),
        vec![ObjectId(0x5000_0002)]
    );
}

#[test]
fn nothing_logs_in_while_the_server_is_updating_the_data_files() {
    let mut state = account();
    state.connect_phase = dereth_horizon::ui::game::ConnectPhase::Updating;
    let mut h = Harness::new(HorizonOptions {
        screen: StartScreen::Lobby,
        ..HorizonOptions::default()
    });
    h.frame(&state);
    for _ in 0..2 {
        h.input.keys.push(vk::ENTER);
        assert!(h.frame(&state).character_actions.is_empty());
    }
    // Once it has finished, Enter asks and a second Enter logs in.
    state.connect_phase = dereth_horizon::ui::game::ConnectPhase::Ready;
    h.input.keys.push(vk::ENTER);
    h.frame(&state);
    h.input.keys.push(vk::ENTER);
    assert_eq!(log_ons(&h.frame(&state).character_actions).len(), 1);
}

#[test]
fn escape_on_the_confirmation_logs_nothing_in() {
    let state = account();
    let mut h = Harness::new(HorizonOptions {
        screen: StartScreen::Lobby,
        ..HorizonOptions::default()
    });
    h.frame(&state);
    h.input.keys.push(vk::ENTER);
    h.frame(&state);
    h.input.keys.push(vk::ESCAPE);
    let out = h.frame(&state);
    assert!(out.character_actions.is_empty());
    for _ in 0..30 {
        assert!(h.frame(&state).character_actions.is_empty());
    }
}

#[test]
fn the_scripted_log_in_goes_from_character_select_to_the_named_character() {
    let state = account();
    let mut h = Harness::new(HorizonOptions {
        auto_login: true,
        start_character: Some("second".into()),
        ..HorizonOptions::default()
    });
    let mut sent = Vec::new();
    for _ in 0..600 {
        sent.extend(log_ons(&h.frame(&state).character_actions));
    }
    assert_eq!(sent, vec![ObjectId(0x5000_0002)]);
}

#[test]
fn the_scripted_log_in_says_its_lines_once_in_the_world_in_order() {
    let mut state = account();
    let mut h = Harness::new(HorizonOptions {
        auto_login: true,
        script: vec![
            dereth_horizon::options::ScriptStep::Say("@teleloc 0xA9B40009".into()),
            dereth_horizon::options::ScriptStep::Say("hello".into()),
        ],
        ..HorizonOptions::default()
    });
    let mut said = Vec::new();
    for _ in 0..600 {
        said.extend(h.frame(&state).chat);
    }
    assert!(said.is_empty(), "nothing is said before the world");
    state.in_world = true;
    for _ in 0..1200 {
        said.extend(h.frame(&state).chat);
    }
    assert_eq!(said, ["@teleloc 0xA9B40009", "hello"]);
}

/// A click at `at`, pressed and let go: everything both frames asked for.
fn click(h: &mut Harness, state: &GameState, at: (f32, f32)) -> dereth_horizon::ui::Outcome {
    h.move_to(at.0, at.1);
    h.press();
    let mut out = h.frame(state);
    h.release();
    let up = h.frame(state);
    out.character_actions.extend(up.character_actions);
    out.quit |= up.quit;
    out
}

fn layout() -> LobbyLayout {
    LobbyLayout::new((1920.0, 1080.0), 1.0)
}

fn centre(r: dereth_horizon::draw::Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

#[test]
fn delete_asks_first_and_a_yes_deletes_the_selected_character() {
    let state = account();
    let mut h = Harness::new(HorizonOptions::default());
    h.frame(&state);
    h.input.keys.push(vk::DOWN);
    h.frame(&state);
    let asked = click(&mut h, &state, centre(layout().delete));
    assert!(asked.character_actions.is_empty(), "nothing before the yes");
    h.input.keys.push(vk::ENTER);
    let out = h.frame(&state);
    assert_eq!(
        out.character_actions,
        vec![CharacterAction::Delete(ObjectId(0x5000_0002))]
    );
}

#[test]
fn a_character_being_deleted_is_restored_with_the_same_button() {
    let mut state = account();
    state.characters[0].delete_seconds = 600;
    let mut h = Harness::new(HorizonOptions::default());
    h.frame(&state);
    click(&mut h, &state, centre(layout().delete));
    h.input.keys.push(vk::ENTER);
    let out = h.frame(&state);
    assert_eq!(
        out.character_actions,
        vec![CharacterAction::Restore(ObjectId(0x5000_0001))]
    );
    // And it cannot be logged in with while it is being deleted.
    let log_in = click(&mut h, &state, centre(layout().log_in));
    h.input.keys.push(vk::ENTER);
    let mut actions = log_in.character_actions;
    actions.extend(h.frame(&state).character_actions);
    assert!(log_ons(&actions).is_empty(), "{actions:?}");
}

#[test]
fn exit_on_character_select_quits() {
    let state = account();
    let mut h = Harness::new(HorizonOptions::default());
    h.frame(&state);
    assert!(click(&mut h, &state, centre(layout().exit)).quit);
}

#[test]
fn the_selected_character_stands_between_the_news_and_the_list_only_when_its_look_is_known() {
    let mut state = account();
    let mut h = Harness::new(HorizonOptions::default());
    h.frame(&state);
    assert_eq!(h.ui.pregame.doll, None, "no look is remembered");
    state.known_looks = vec![ObjectId(0x5000_0001)];
    h.frame(&state);
    let (at, _) =
        h.ui.pregame
            .doll
            .expect("the first character's look is known");
    let l = layout();
    assert!(at.x >= l.news.right() && at.right() <= l.list.x, "{at:?}");
    h.input.keys.push(vk::DOWN);
    h.frame(&state);
    assert_eq!(h.ui.pregame.doll, None, "the second's is not");
}

/// A press and release at `at`, and what each of the two frames asked of the game.
fn requests_of_a_click(
    h: &mut Harness,
    state: &GameState,
    at: (f32, f32),
) -> Vec<dereth_client_contract::UiRequest> {
    h.move_to(at.0, at.1);
    h.press();
    let mut requests = h.frame(state).requests;
    h.release();
    requests.extend(h.frame(state).requests);
    requests
}

#[test]
fn the_switch_at_the_top_right_of_character_select_sets_full_screen_or_a_window() {
    use dereth_client_contract::options::{names::DISPLAY_FULL_SCREEN, store};
    use dereth_client_contract::view::PrefValue;
    use dereth_client_contract::UiRequest;
    store::init();
    let switch = centre(dereth_horizon::draw::Rect::new(
        1920.0 - 190.0,
        22.0,
        150.0,
        30.0,
    ));
    for full in [false, true] {
        let mut state = account();
        state.full_screen = Some(full);
        let mut h = Harness::new(HorizonOptions::default());
        h.frame(&state);
        let asked = requests_of_a_click(&mut h, &state, switch);
        assert_eq!(
            asked,
            [UiRequest::SetPreference(
                DISPLAY_FULL_SCREEN,
                PrefValue::Bool(!full)
            )],
            "full screen {full}"
        );
        assert_eq!(
            store::inq_value(DISPLAY_FULL_SCREEN),
            Some(PrefValue::Bool(!full)),
            "the setting itself, as the options page's box writes it"
        );
    }
    // Not over the question it asks before a log-in.
    let mut state = account();
    state.full_screen = Some(false);
    let mut h = Harness::new(HorizonOptions::default());
    h.frame(&state);
    h.input.keys.push(vk::ENTER);
    h.frame(&state);
    assert!(requests_of_a_click(&mut h, &state, switch).is_empty());
    // Where the host cannot make the window full screen there is no switch.
    let state = account();
    let mut h = Harness::new(HorizonOptions::default());
    h.frame(&state);
    assert!(requests_of_a_click(&mut h, &state, switch).is_empty());
}

#[test]
fn alt_and_enter_switch_full_screen_and_neither_ask_to_log_in_nor_stay_in_a_text_box() {
    use dereth_input::host::HostEvent;
    use dereth_input::keys::Key;
    let enter = |pressed| HostEvent::KeyboardInput {
        key: Key::new(vk::ENTER, 0x1C),
        pressed,
        text: None,
    };
    let mut front = dereth_horizon::runtime::HorizonFrontEnd::new(
        std::sync::Arc::new(dereth_horizon::art::Art::empty()),
        HorizonOptions::default(),
        None,
    );
    front.host_event(&HostEvent::ModifiersChanged { alt: true }, 0);
    assert!(
        front.host_event(&enter(true), 0).forward,
        "on to the window's loop"
    );
    assert!(
        !front.frame_input.keys.contains(&vk::ENTER),
        "character select is not asked to log in"
    );
    front.ui.text_focus = true;
    assert!(
        front.host_event(&enter(true), 0).forward,
        "a text box that has the keyboard does not keep it"
    );
    front.host_event(&HostEvent::ModifiersChanged { alt: false }, 0);
    assert!(
        !front.host_event(&enter(true), 0).forward,
        "Enter alone is the text box's"
    );
    assert!(front.frame_input.keys.contains(&vk::ENTER));
}

/// Character select names nothing of NVIDIA's DLSS, whether or not the client carries its library:
/// the attribution is on the settings page, under the boxes it is about.
#[test]
fn character_select_draws_the_same_with_or_without_the_dlss_library() {
    let drawn = |dlss_carried: bool| {
        let state = GameState {
            dlss_carried,
            ..account()
        };
        let mut h = Harness::with_built_in_art();
        // Long enough for the screen to have faded in.
        for _ in 0..180 {
            h.frame(&state);
        }
        h.list.quads
    };
    let without = drawn(false);
    assert!(!without.is_empty(), "character select drew nothing");
    assert_eq!(drawn(true), without);
}

/// Every letter of each listed name stays clear of the level at the card's right, however long the
/// name is, and a name that fits keeps its size.
#[test]
fn a_long_name_on_character_select_stays_clear_of_the_level() {
    use dereth_horizon::draw::Rect;
    const NAME: u32 = 0xFFFF_FFFF;
    const LEVEL: u32 = 0xFFE8_D8A8;
    let card = |name: &str| {
        let mut state = account();
        state.characters.truncate(1);
        state.characters[0].name = name.into();
        state.levels.insert(state.characters[0].id, 275);
        let pieces = dereth_horizon::pieces::Pieces::built_in().expect("the pieces built in");
        let mut h = Harness::new(HorizonOptions::default());
        h.ui = dereth_horizon::ui::HorizonUi::new(
            std::sync::Arc::new(dereth_horizon::art::Art::new(std::sync::Arc::new(pieces))),
            HorizonOptions {
                screen: StartScreen::Lobby,
                ..HorizonOptions::default()
            },
        );
        // Two seconds, so the screen has faded in.
        for _ in 0..120 {
            h.frame(&state);
        }
        let list = layout().list;
        let row = Rect::new(list.x, list.y, list.w, 60.0);
        let letters = |h: &Harness, colour: u32| -> Vec<Rect> {
            let on_card = |q: &&dereth_horizon::draw::Quad| {
                q.tex.is_some() && q.colour == colour && q.dst.h < 40.0
            };
            h.list
                .quads
                .iter()
                .filter(on_card)
                .map(|q| q.dst)
                .filter(|d| row.contains(d.x, d.y) && row.contains(d.right(), d.bottom()))
                .collect()
        };
        (letters(&h, NAME), letters(&h, LEVEL))
    };
    let (short, _) = card("First");
    assert_eq!(short.len(), 5, "a letter a quad");
    for name in ["+Name Wanda Months", "Wwwwwwwwwwwwwwww Wwwwwwwwwwwwwww"] {
        let (name_at, level) = card(name);
        assert!(
            !name_at.is_empty() && level.len() >= 5,
            "{name}: both drawn"
        );
        let end = name_at.iter().map(Rect::right).fold(0.0, f32::max);
        let start = level.iter().map(|r| r.x).fold(f32::MAX, f32::min);
        assert!(
            end <= start,
            "{name} ends at {end}, its level starts at {start}"
        );
    }
}
