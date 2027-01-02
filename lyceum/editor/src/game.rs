//! The game in a window of its own, for a month a person plays: the editor's program started again
//! as the Dereth client (`lyceum-editor --game <the client's switches>`), so a person who makes a
//! world needs no client beside the editor. Its settings are in the folder the environment names
//! (`DERETH_SETTINGS_DIR`), never the player's.

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use dereth_client_runtime::{app::StartupError, device_lost};
use dereth_desktop::{Desktop, Product};
use dereth_input::host::HostEvent;

use crate::Lyceum;

/// The switch that makes the editor's program the game.
pub const SWITCH: &str = crate::args::GAME;

/// The switch, right after [`SWITCH`], that has the game end with its standard input, which is the
/// editor's end of it: with the editor, however that came about.
pub const UNTIL_INPUT_ENDS: &str = "--until-input-ends";

/// The editor's game, as a product on the desktop.
#[derive(Debug, Clone, Copy, Default)]
pub struct Playtest;

impl Product for Playtest {
    const BINARY_NAME: &'static str = "lyceum-game";
    const BUILD_ID: &'static str = Lyceum::BUILD_ID;
    const SETTINGS_DIR_NAME: &'static str = "lyceum-game";
    const TITLE: &'static str = "Dereth (Lyceum)";
    const ICON_PNG: &'static [u8] = Lyceum::ICON_PNG;
    const APP_ID: &'static str = "network.dereth.lyceum-game";
    const RESIZABLE: bool = true;
    /// As the player's own client is on a Mac.
    const SIZE_IN_POINTS: bool = cfg!(target_os = "macos");
}

type Game = dereth_client_shell::app::App<Desktop<Playtest>>;

/// Runs the game with the client's switches `argv` until its window is closed. Off screen
/// (`--headless`), with `--capture`, it ends with a picture of the world, once the character was in
/// it for as long as `--linger` says. With [`UNTIL_INPUT_ENDS`] it is left, as by its own Exit
/// Game, once its input ends.
///
/// # Errors
/// What the client can't start without, and a graphics device lost for good.
pub fn run(argv: &[String]) -> Result<(), String> {
    let said = |e: StartupError| {
        if let Some(cause) = e.cause() {
            tracing::error!("{cause}");
        }
        e.to_string()
    };
    let (argv, over) = match argv.split_first() {
        Some((first, rest)) if first == UNTIL_INPUT_ENDS => (rest, ends(std::io::stdin())),
        _ => (argv, Arc::default()),
    };
    let (cfg, _log) = dereth_desktop::start::<Playtest>(argv)?;
    let (scene, linger) = (cfg.scene_config(), cfg.linger);
    let picture = cfg.capture.clone().filter(|_| cfg.headless);
    let mut game = Game::new(cfg).map_err(said)?;
    game.start_shell().map_err(said)?;
    // The land is loaded where the server puts the player.
    game.defer_static_scene(scene);
    let mut shown = Ok(());
    match picture {
        Some(path) => game.run_with_moment(linger, |game| {
            shown = game.renderer_mut().capture_png(&path);
            game.queue_window_event(HostEvent::CloseRequested);
        }),
        None => game.run_until(|| over.load(Ordering::Relaxed)),
    };
    let lost = game.device_lost().map(device_lost::exit_message);
    game.shutdown();
    match lost {
        Some(why) => Err(why),
        None => shown.map_err(|e| e.to_string()),
    }
}

/// Becomes true once there is nothing more to read `from`.
#[must_use]
pub fn ends(mut from: impl Read + Send + 'static) -> Arc<AtomicBool> {
    let over = Arc::new(AtomicBool::new(false));
    let told = Arc::clone(&over);
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut from, &mut std::io::sink());
        told.store(true, Ordering::Relaxed);
    });
    over
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the editor's own game ends with the editor)
    use super::*;

    #[test]
    fn the_game_is_over_once_the_editors_end_of_its_input_is_gone() {
        let (here, there) = std::io::pipe().unwrap();
        let over = ends(here);
        assert!(!over.load(Ordering::Relaxed));
        drop(there);
        // It is told on another thread; one that never is would hang here.
        while !over.load(Ordering::Relaxed) {
            std::thread::yield_now();
        }
    }
}
