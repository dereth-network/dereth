//! The word a player gets on choosing to hide players of other worlds: one line in the chat, from
//! the frame's own handling of an option the player changed, so it is the same in every interface.
//! Fixture: a client brought up with no device over a profile written for the test.

use dereth_client_contract::options::other_worlds::{Look, HIDDEN_LINE, PLAYERS_OF_OTHER_WORLDS};
use dereth_client_contract::options::store;
use dereth_client_contract::{PrefValue, UiRequest};

use super::*;

/// Changing the option to Hidden tells the player, once and in the chat, that it hides players of
/// other worlds on this screen only, and what to type instead. Starting with it Hidden in the
/// profile says nothing, nor does the same choice sent again, as an interface sends it for a click
/// on the choice already made, nor a change to Solid or Faded.
///
/// Behaviour: presentation.other-worlds.choosing-hidden-says-in-the-chat-that-they-still-see-and-hear-the-player
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_change_to_hidden_is_told_in_the_chat_once_and_never_at_start() {
    let data = std::sync::Arc::new(dereth_dat::testing::open_store_or_fail());
    let folder = std::env::temp_dir().join(format!("other-worlds-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let start = |look: Look| {
        let profile = folder.join(format!("{}.ini", look.label()));
        std::fs::write(
            &profile,
            format!("[Display]\r\nPlayersOfOtherWorlds={}\r\n", look.label()),
        )
        .unwrap();
        let mut app = App::<NullShell>::bring_up_with_store(
            Config {
                headless: true,
                connect: false,
                sound: false,
                preferences_file: profile,
                ..Config::default()
            },
            Some(std::sync::Arc::clone(&data)),
            |_| Ok(Platform::headless(64, 64)),
            |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
        )
        .expect("bring-up");
        store::init();
        app.start_preferences();
        assert_eq!(Look::chosen(), look);
        app
    };
    // The lines the chat shows after the option page's request, or after a frame without one.
    let lines = |app: &mut App<NullShell>, choice: Option<Look>| -> Vec<String> {
        if let Some(look) = choice {
            let value = PrefValue::Int(look.value());
            assert!(store::set_value(PLAYERS_OF_OTHER_WORLDS, value.clone()));
            let request = UiRequest::SetPreference(PLAYERS_OF_OTHER_WORLDS, value);
            app.interaction.queue(Vec::new(), vec![request]);
        }
        for _ in 0..2 {
            assert!(app.frame(&mut NullShell));
        }
        let said = app.hud.take_chat_lines(0);
        said.into_iter().map(|l| l.body).collect()
    };

    let mut app = start(Look::Hidden);
    assert!(lines(&mut app, None).is_empty(), "at start");
    assert!(lines(&mut app, Some(Look::Hidden)).is_empty(), "sent again");
    for look in [Look::Solid, Look::Faded] {
        assert!(lines(&mut app, Some(look)).is_empty(), "{look:?}");
    }
    assert_eq!(lines(&mut app, Some(Look::Hidden)), [HIDDEN_LINE]);
    assert!(lines(&mut app, Some(Look::Hidden)).is_empty(), "sent again");

    // From the choice a new player starts with.
    let mut app = start(Look::Solid);
    assert!(lines(&mut app, None).is_empty(), "at start");
    assert_eq!(lines(&mut app, Some(Look::Hidden)), [HIDDEN_LINE]);
    store::clear();
    let _ = std::fs::remove_dir_all(&folder);
}
