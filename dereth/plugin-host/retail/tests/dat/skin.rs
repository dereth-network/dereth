//! Behaviour: none (the host's own reading of the installed client's data for its window art)
//!
//! The retail skin read as the host reads it inside the client: every part of the game's window
//! art and the game's label font, from the installed data files.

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
