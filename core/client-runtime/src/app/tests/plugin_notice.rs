//! Behaviour: none (a plugin's notice on the character screen, this client's own)
//!
//! A plugin's log-out leaves its notice for the character screen; the player closing the message
//! lets go of it, and so does a later log-out without one.
//! Fixture: a device-free client in the world, over the retail dats.

use dereth_client_contract::pregame::PluginNotice;
use dereth_client_contract::UiRequest;

use super::teleport_arrival::logged_in;
use crate::frame_hook::{SessionPhase, SessionRequest};

#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_plugins_log_out_leaves_its_notice_until_it_is_closed_or_replaced() {
    let (mut app, mut shell) = logged_in();
    let notice = || {
        Some(PluginNotice {
            plugin: "Tank".into(),
            text: "Stopped: died 5 times.".into(),
        })
    };
    // With no character in the world there is nothing to log off, so no notice either.
    app.apply_hook_session(
        &[SessionRequest::LogOff],
        notice(),
        SessionPhase::CharacterSelect,
    );
    assert_eq!(app.host_state.plugin_notice, None);
    let log_off = [SessionRequest::LogOff];
    app.apply_hook_session(&log_off, notice(), SessionPhase::InWorld);
    assert_eq!(app.host_state.plugin_notice, notice());
    // A frame that asks nothing of the session leaves it be.
    app.apply_hook_session(&[], None, SessionPhase::CharacterSelect);
    assert_eq!(app.host_state.plugin_notice, notice());
    let rest = app.apply_session_requests(&mut shell, vec![UiRequest::DismissPluginNotice]);
    assert!(rest.is_empty());
    assert_eq!(app.host_state.plugin_notice, None);

    app.apply_hook_session(&log_off, notice(), SessionPhase::InWorld);
    app.apply_hook_session(&log_off, None, SessionPhase::InWorld);
    assert_eq!(app.host_state.plugin_notice, None);
}
