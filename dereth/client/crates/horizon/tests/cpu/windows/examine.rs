//! The examine window follows the game: an examine opens it, a new selection while it is open is
//! examined in turn, and clearing the selection closes it. A player of another world, or something
//! one holds, is examined on a page of this client's own; anything else on the window's own pages.

use dereth_client_contract::UiRequest;
use dereth_horizon::ui::game::{GameState, Relation, Target};
use dereth_horizon::ui::panels::WindowId;
use dereth_primitives::ObjectId;

use crate::Harness;

fn selecting(id: u32) -> GameState {
    GameState {
        in_world: true,
        name: "Tester".into(),
        target: Some(Target {
            id: ObjectId(id),
            name: "Drudge".into(),
            from_another_world: false,
            relation: Relation::Hostile,
            health: None,
            level: None,
            icon: None,
            look: None,
        }),
        ..GameState::default()
    }
}

#[test]
fn an_examine_opens_the_window_and_a_new_selection_is_examined_in_turn() {
    let mut h = Harness::new(Default::default());
    let mut state = selecting(1);
    state.examine_opened = true;
    h.frame(&state);
    assert!(h.ui.windows.is_open(WindowId::Examine));
    state.examine_opened = false;
    h.frame(&state);
    let next = selecting(2);
    let out = h.frame(&next);
    assert!(
        out.requests.contains(&UiRequest::Examine(ObjectId(2))),
        "{:?}",
        out.requests
    );
}

#[test]
fn clearing_the_selection_closes_the_window() {
    let mut h = Harness::new(Default::default());
    let mut state = selecting(1);
    state.examine_opened = true;
    h.frame(&state);
    let none = GameState {
        in_world: true,
        name: "Tester".into(),
        ..GameState::default()
    };
    h.frame(&none);
    assert!(!h.ui.windows.is_open(WindowId::Examine));
}

#[test]
fn the_examine_key_again_closes_the_window() {
    let mut h = Harness::new(Default::default());
    let mut state = selecting(1);
    state.examine_opened = true;
    h.frame(&state);
    state.examine_opened = false;
    state.examine_closed = true;
    h.frame(&state);
    assert!(!h.ui.windows.is_open(WindowId::Examine));
}

#[test]
fn an_inscription_takes_several_lines_as_typed_and_is_sent_when_the_box_lets_go() {
    use dereth_horizon::ui::game::{ExaminePane, Examined};
    use dereth_horizon::ui::input::vk;
    let mut h = Harness::new(Default::default());
    let mut state = selecting(0x8000_0001);
    state.examine_opened = true;
    state.examined = Some(Examined {
        id: ObjectId(0x8000_0001),
        pane: ExaminePane::Item,
        title: "Sword".into(),
        inscription_editable: true,
        ..Examined::default()
    });
    h.frame(&state);
    state.examine_opened = false;
    let w =
        h.ui.windows
            .rects(1.0)
            .into_iter()
            .find(|(id, _)| *id == WindowId::Examine)
            .map(|(_, r)| r)
            .expect("the examine window is open");
    // A press in the box gives it the keyboard.
    h.move_to(w.x + 60.0, w.bottom() - 80.0);
    h.press();
    h.frame(&state);
    h.release();
    h.frame(&state);
    // Two lines of a drawing, the second starting with spaces.
    h.input.chars = vec!['/', '\\'];
    h.frame(&state);
    h.input.keys.push(vk::ENTER);
    h.frame(&state);
    h.input.chars = vec![' ', '|'];
    let typing = h.frame(&state).requests;
    assert!(
        !typing
            .iter()
            .any(|r| matches!(r, UiRequest::SetInscription { .. })),
        "Enter starts a line and sends nothing"
    );
    // A press elsewhere lets the box go, and the lines are sent as typed.
    h.move_to(w.x + 60.0, w.y + 60.0);
    h.press();
    let sent = h.frame(&state).requests;
    assert!(
        sent.contains(&UiRequest::SetInscription {
            object: ObjectId(0x8000_0001),
            text: "/\\\n |".into()
        }),
        "{sent:?}"
    );
    // The box keeps what was committed, before the server answers: in and out again unchanged
    // sends nothing.
    h.release();
    h.frame(&state);
    h.move_to(w.x + 60.0, w.bottom() - 80.0);
    h.press();
    h.frame(&state);
    h.release();
    h.frame(&state);
    h.move_to(w.x + 60.0, w.y + 60.0);
    h.press();
    let again = h.frame(&state).requests;
    assert!(
        !again
            .iter()
            .any(|r| matches!(r, UiRequest::SetInscription { .. })),
        "{again:?}"
    );
}

#[test]
fn a_creature_is_examined_under_its_own_name_with_its_kind_beside_its_level() {
    use dereth_client_contract::snapshot::{GameSnapshot, ObjectSnapshot};
    use dereth_client_contract::view::AppraisalView;
    use dereth_horizon::ui::game::ExaminePane;
    let golem = ObjectId(0x8000_09D9);
    let mut view = GameSnapshot::default();
    view.objects.insert(
        golem,
        ObjectSnapshot {
            name: Some("Sparring Golem".into()),
            appraisal: Some(AppraisalView {
                creature: true,
                level: Some(1),
                creature_display_name: Some("Golem".into()),
                ..AppraisalView::default()
            }),
            ..ObjectSnapshot::default()
        },
    );
    let e = dereth_horizon::state::examined(&view, golem).expect("an appraisal");
    assert_eq!(e.pane, ExaminePane::Creature);
    assert_eq!(e.title, "Sparring Golem");
    assert_eq!(e.kind.as_deref(), Some("Golem"));
    assert_eq!(e.level, "1");
}

/// A player of another world, under an id of the block kept for them, and something one holds,
/// under an id of the block kept for what they hold.
const PERSON: ObjectId = ObjectId(0x6000_0001);
const STAFF: ObjectId = ObjectId(0x6F00_0001);

/// The appraisal a world answers for a player of another world: an item's page for the retail
/// client, titled with the character's name, its text two lines, with what its world shares where
/// that page never reads it.
fn answered(
    other_world: Option<dereth_client_contract::view::OtherWorldView>,
) -> dereth_client_contract::view::AppraisalView {
    dereth_client_contract::view::AppraisalView {
        success: true,
        gear_plating_name: Some("Ann".into()),
        short_desc: Some("This player is on another world.\nWorld: Frostfell".into()),
        other_world,
        ..Default::default()
    }
}

fn shared(player: ObjectId) -> dereth_client_contract::view::OtherWorldView {
    dereth_client_contract::view::OtherWorldView {
        player,
        level: Some(42),
        heritage: Some("Aluvian".into()),
        gender: Some("Female".into()),
        title: Some("the Bloodletter".into()),
    }
}

/// What the window shows for `id`, named `name`, appraised as `appraisal`.
fn examined(
    id: ObjectId,
    name: &str,
    appraisal: dereth_client_contract::view::AppraisalView,
) -> dereth_horizon::ui::game::Examined {
    use dereth_client_contract::snapshot::{GameSnapshot, ObjectSnapshot};
    let mut view = GameSnapshot::default();
    view.objects.insert(
        id,
        ObjectSnapshot {
            name: Some(name.into()),
            appraisal: Some(appraisal),
            ..ObjectSnapshot::default()
        },
    );
    dereth_horizon::state::examined(&view, id).expect("an appraisal")
}

fn rows(e: &dereth_horizon::ui::game::Examined) -> Vec<(&str, &str)> {
    e.misc
        .iter()
        .map(|(l, v, _)| (l.as_str(), v.as_str()))
        .collect()
}

/// A player of another world, or something one holds, is examined on this client's own page in
/// the Horizon window, whatever its appraisal would have opened: titled with the character's name,
/// the line that the player is on another world under it, and a row each for the world and, when
/// shared, the level, race, gender and title. No attributes, text or inscription.
///
/// Behaviour: presentation.other-worlds.examining-one-shows-a-page-of-its-own
#[test]
fn a_player_of_another_world_is_examined_on_the_horizon_page_of_its_own() {
    use dereth_client_contract::view::{AppraisalView, OtherWorldView};
    use dereth_horizon::ui::game::ExaminePane;
    let e = examined(PERSON, "Ann@frost", answered(Some(shared(PERSON))));
    assert_eq!(e.pane, ExaminePane::OtherWorld);
    assert_eq!(e.title, "Ann", "the name alone");
    assert_eq!(e.line.as_deref(), Some("This player is on another world."));
    assert_eq!(
        rows(&e),
        [
            ("World:", "Frostfell"),
            ("Level:", "42"),
            ("Race:", "Aluvian"),
            ("Gender:", "Female"),
            ("Title:", "the Bloodletter"),
        ]
    );
    assert!(e.rows.is_empty(), "no attributes");
    assert!(e.runs.is_empty(), "no text");
    assert_eq!(e.inscription, None);
    assert!(!e.inscription_editable);

    // Its creature profile, were a world to send one, changes nothing.
    let e = examined(
        PERSON,
        "Ann@frost",
        AppraisalView {
            creature: true,
            template: true,
            ..answered(Some(shared(PERSON)))
        },
    );
    assert_eq!(e.pane, ExaminePane::OtherWorld);
    assert_eq!(e.title, "Ann");
    assert!(e.rows.is_empty() && e.heritage.is_none(), "{e:?}");

    // A row its world does not share is left out.
    let e = examined(
        PERSON,
        "Ann@frost",
        answered(Some(OtherWorldView {
            level: None,
            ..shared(PERSON)
        })),
    );
    assert_eq!(
        rows(&e).iter().map(|r| r.0).collect::<Vec<_>>(),
        ["World:", "Race:", "Gender:", "Title:"]
    );

    // What one holds: the same page, its rows only what its world shares.
    let e = examined(
        STAFF,
        "Ebon Staff",
        answered(Some(OtherWorldView {
            player: PERSON,
            ..OtherWorldView::default()
        })),
    );
    assert_eq!(e.pane, ExaminePane::OtherWorld);
    assert_eq!(e.title, "Ann");
    assert_eq!(rows(&e), [("World:", "Frostfell")]);
}

/// The window draws the page's line under the name and each of its rows.
///
/// Behaviour: presentation.other-worlds.examining-one-shows-a-page-of-its-own
#[test]
fn the_horizon_page_of_another_world_draws_its_line_and_each_row() {
    use dereth_client_contract::view::OtherWorldView;
    let drawn = |e: dereth_horizon::ui::game::Examined| {
        let mut h = Harness::with_built_in_art();
        let mut state = selecting(e.id.0);
        state.examine_opened = true;
        state.examined = Some(e);
        h.frame(&state);
        state.examine_opened = false;
        h.frame(&state);
        assert!(h.ui.windows.is_open(WindowId::Examine));
        h.list.quads.len()
    };
    let page = examined(PERSON, "Ann@frost", answered(Some(shared(PERSON))));
    let one_row = examined(
        PERSON,
        "Ann@frost",
        answered(Some(OtherWorldView {
            player: PERSON,
            ..OtherWorldView::default()
        })),
    );
    let no_line = dereth_horizon::ui::game::Examined {
        line: None,
        ..one_row.clone()
    };
    let (page, one_row, no_line) = (drawn(page), drawn(one_row), drawn(no_line));
    assert!(
        page > one_row,
        "the four rows more: {page} quads, {one_row}"
    );
    assert!(one_row > no_line, "the line: {one_row} quads, {no_line}");
}

/// The same appraisal of anything else keeps the window's own pages: the item page with its value
/// and burden lines and its text, and a person's appraisal the character page.
///
/// Behaviour: presentation.other-worlds.examining-one-shows-a-page-of-its-own
#[test]
fn the_same_appraisal_of_anything_else_keeps_the_horizon_pages() {
    use dereth_client_contract::view::AppraisalView;
    use dereth_horizon::ui::game::ExaminePane;
    let sword = ObjectId(0x8000_1234);
    let e = examined(sword, "Sword", answered(None));
    assert_eq!(e.pane, ExaminePane::Item);
    assert_eq!(e.line, None);
    assert!(e.misc.is_empty(), "{e:?}");
    let text: String = e.runs.iter().map(|r| r.0.as_str()).collect();
    assert!(text.starts_with("Value: ???"), "{text:?}");
    assert!(text.contains("Burden: Unknown"), "{text:?}");
    assert!(
        text.contains("This player is on another world."),
        "{text:?}"
    );

    let e = examined(
        sword,
        "Sword",
        AppraisalView {
            creature: true,
            template: true,
            ..answered(None)
        },
    );
    assert_eq!(e.pane, ExaminePane::Character);
    assert_eq!(e.line, None);
}
