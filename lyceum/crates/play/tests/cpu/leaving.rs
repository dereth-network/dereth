//! The game's program, a real one: this test program itself, as a game that says when it left.

use std::io::Read;
use std::path::PathBuf;

use lyceum_play::{Programs as _, Ways};

use crate::course::Folder;

/// The game: it leaves once its input ends, and then keeps its settings.
#[test]
#[ignore = "the program that the other test starts"]
fn a_game() {
    let Some(settings) = std::env::var_os("DERETH_SETTINGS_DIR") else {
        return;
    };
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
    std::fs::write(PathBuf::from(settings).join("left"), "").unwrap();
}

#[test]
fn a_game_that_is_to_leave_has_the_time_to_keep_what_is_its_players() {
    let folder = Folder::new();
    let ways = Ways {
        import: PathBuf::new(),
        server: PathBuf::new(),
        game: (
            std::env::current_exe().unwrap(),
            ["--ignored", "--exact", "leaving::a_game"]
                .map(str::to_owned)
                .to_vec(),
        ),
        files: Vec::new(),
        keep: None,
    };
    let mut game = ways.game(&[], &folder.0).unwrap();
    assert!(game.running());
    assert!(!folder.0.join("left").exists());
    game.leave();
    assert!(!game.running());
    assert!(folder.0.join("left").exists());
}
