//! Behaviour: none (the host's own reading of the installed client's data for its window art)
//!
//! The retail skin read as the host reads it inside the client: every part of the game's window
//! art, the game's label font and its icons, from the installed data files.

use dereth_plugin_host_retail::skin;
use dereth_plugin_ui::skin::RETAIL;
use dereth_ui_kit::art::Family;

#[test]
fn the_retail_skin_reads_every_part_of_the_window_art_and_the_label_font_from_the_installed_data() {
    let art = skin::retail(&dereth_dat::testing::dat_dir()).expect("the data files open");
    let missing: Vec<&str> = RETAIL
        .iter()
        .flat_map(|p| p.cuts.iter())
        .filter(|c| !art.has_piece(c.name))
        .map(|c| c.name)
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
    assert!(art.font(Family::Body, 13.0).is_some(), "no label font");
}

/// A window's game icon is read from the installed data files the first time it is shown: an
/// item's icon there, none for an id the data has no picture for.
/// Behaviour: plugins.retail.a-plugins-window-shows-the-games-icons-from-the-installed-files
#[test]
fn the_retail_skin_shows_a_game_icon_from_the_installed_data() {
    let art = skin::retail(&dereth_dat::testing::dat_dir()).expect("the data files open");
    let icon = art.icon(0x0600_1036).expect("an item's icon");
    assert!(icon.w > 0.0 && icon.h > 0.0, "{icon:?}");
    assert!(art.icon(0x06FF_FFF0).is_none(), "no such picture");
    assert!(art.icon(0).is_none());
}
