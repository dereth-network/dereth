//! A world's months open in the workspace, in a window without a display.

use lyceum_desk::Desk;
use lyceum_editor::args::Months;
use lyceum_editor::months::opening;
use lyceum_editor::text::Text;
use lyceum_window::{Gpu, Offscreen};

#[test]
fn a_world_whose_tools_are_missing_says_so_in_its_window() {
    let dir = std::env::temp_dir().join(format!("lyceum-editor-months-{}", std::process::id()));
    let world = dir.join("somewhere").join("world.toml");
    std::fs::create_dir_all(world.parent().expect("its folder")).expect("a folder");
    let says = "key = \"toy\"\ntitle = \"The Toy\"\npacks = []\nlineage = []\n";
    std::fs::write(&world, says).expect("a world");
    let asked = Months {
        world,
        // Where the tests run, no server's programs stand beside them.
        ..Months::default()
    };
    let words = Text::built_in().table();
    let opening = opening(&asked, Some(&dir), &words);
    // It is called what it calls itself, and what is done in it is kept with the person's settings.
    assert_eq!(opening.name, "The Toy");
    assert_eq!(opening.folder, Some(dir.join("changes").join("toy")));
    let gpu = Gpu::imaginary().expect("a device that draws nothing is always there");
    let mut w =
        Offscreen::new(&gpu, [900, 600], 1.0, |setup| Desk::new(setup, opening)).expect("a window");
    w.wait_for("the world to fail", |d| d.failed().is_some());
    let _ = std::fs::remove_dir_all(&dir);
    assert!(w.has("Couldn't open the world"));
    assert!(w.has(words.get("missing.empyrean")), "{:?}", w.names());
}
