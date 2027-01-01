//! What is seen in the window, as pictures.

use std::path::Path;

use egui::accesskit::Role;
use egui::{pos2, vec2, Key, Modifiers, PointerButton, Pos2, Theme};
use lyceum_annals::change::About;
use lyceum_annals::{script, Change, Work};
use lyceum_desk::{Asked, Desk, Inside, Making, Many, Page, Recipe, Room, Rules};
use lyceum_window::{At, Gpu, Needs, Offscreen};

use crate::{plays, Given};

pub type Window = Offscreen<Desk>;

/// Something a person does before the picture is taken.
pub type Scene = (&'static str, fn(&mut Window));

const SCENES: [Scene; 159] = [
    ("month", |w| to(w, "2012-02", &Page::Month)),
    ("wrong", |w| to(w, "2003-06", &Page::Wrong)),
    ("wrong-one", |w| {
        to(w, "2003-06", &Page::Wrong);
        w.click(At::nth("Unused", 0));
        rest(w);
        w.key(Key::ArrowDown).key(Key::Enter);
    }),
    ("game", |w| to(w, "2012-02", &Page::Game(Rules::All))),
    ("game-changed", |w| {
        to(w, "2012-02", &Page::Game(Rules::Changed));
    }),
    ("game-typing", |w| {
        to(w, "2002-11", &Page::Game(Rules::All));
        w.click("Search rules").type_text("corpses");
        rest(w);
        w.click("Nov 2002, row 2").type_text("9");
    }),
    ("making", |w| {
        to(w, "2012-02", &Page::Make(Making::default()));
    }),
    ("making-like", |w| {
        to(w, "2012-02", &Page::list("kind:weenie Drudge Prowler"));
        w.click("Name, row 1");
        rest(w);
        w.key_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::D);
        w.type_text("Drudge Fencer");
    }),
    ("recipe-tinker", |w| recipe(w, "2012-02", "recipe 8938")),
    ("recipe-many", |w| recipe(w, "2012-02", "recipe 3844")),
    ("recipe-hard", |w| {
        recipe(w, "2012-02", "recipe 1124");
        w.click("At skill").type_text("120").key(Key::Enter);
    }),
    ("recipe-below", |w| {
        recipe(w, "2012-02", "recipe 1801");
        w.move_to(middle(w)).wheel(egui::vec2(0.0, -40.0));
    }),
    ("recipe-of-one", |w| {
        to(w, "2012-02", &Page::list("kind:weenie Water"));
        chosen(w, "weenie 546");
        w.click("Recipes");
        rest(w);
    }),
    ("recipe-new", |w| {
        to(w, "2012-02", &Page::Recipe(Recipe::New(None)));
        w.click("Use").type_text("flour");
    }),
    ("axes", |w| {
        to(
            w,
            "2012-02",
            &Page::list("kind:weenie Weapon skill = Heavy Weapons"),
        );
        w.click("Name, row 4");
    }),
    ("icons", |w| {
        to(w, "2012-02", &Page::list("kind:weenie Aetheria"));
        w.click("Name, row 3");
    }),
    ("icons-columns", |w| {
        to(
            w,
            "2012-02",
            &Page::list("kind:weenie Icon Overlay > 0 Icon Underlay > 0 Icon > 0"),
        );
        w.click("Name, row 2");
    }),
    ("icons-spells", |w| {
        to(w, "2012-02", &Page::list("kind:spell"));
        w.click("Name, row 5");
    }),
    // Before Throne of Destiny the files have other pictures, and no tables for them.
    ("icons-early", |w| {
        to(w, "2000-05", &Page::list("kind:weenie Sword"));
        w.click("Name, row 4");
    }),
    // In a world of one's own that begins in a month of another: the look of a later one.
    ("borrow-month", |w| {
        to(w, "2026-12", &Page::list("weenie 192"));
        w.click("Name, row 1");
        rest(w);
        w.click("Borrow Look");
    }),
    ("borrow-pictures", |w| {
        w.click(At::nth("Month", 1))
            .type_text("June 2010")
            .key(Key::Enter);
        rest(w);
    }),
    ("borrow-chosen", |w| {
        w.click("Search").type_text("guruk").key(Key::Enter);
        rest(w);
        let is = |n: &String| n.starts_with("Guruk Brute");
        let one = w.names().into_iter().rfind(is);
        if let Some(one) = one {
            w.click(one.as_str());
        }
    }),
    ("borrow-used", |w| {
        w.click("Use This Look");
    }),
    ("borrow-copy", |w| {
        rest(w);
        w.click("Edit Look");
    }),
    ("borrow-copied", |w| {
        w.click("Make a Copy");
    }),
    ("borrow-picker", |w| {
        to(w, "2026-12", &Page::list("weenie 51"));
        w.click("Name, row 1");
        rest(w);
        w.key_with(Modifiers::COMMAND, Key::K)
            .type_text("Change Model")
            .key(Key::Enter);
    }),
    ("borrow-listed", |w| {
        to(w, "2026-12", &Page::list("weenie 192"));
        w.click("Looks");
    }),
    ("borrow-armor", |w| {
        to(w, "2026-12", &Page::list("weenie 51"));
        w.click("Name, row 1");
        rest(w);
        w.click("Borrow Look");
        rest(w);
        w.click("Search").type_text("olthoi").key(Key::Enter);
        rest(w);
        let is = |n: &String| n.starts_with("Olthoi Cuirass");
        if let Some(one) = w.names().into_iter().find(is) {
            w.click(one.as_str());
        }
    }),
    ("borrow-worn", |w| {
        w.click("Use This Look");
        rest(w);
        to(w, "2026-12", &Page::list("weenie 51"));
        w.click("Name, row 1");
        rest(w);
        w.click("Edit Look");
    }),
    ("icon-choose", |w| {
        chosen(w, "weenie 350");
        w.click("Change icon");
    }),
    ("icon-find", |w| {
        w.type_text("axe").key(Key::ArrowRight).key(Key::ArrowDown);
    }),
    ("icon-chosen", |w| {
        w.key(Key::Enter);
    }),
    ("icon-underlay", |w| {
        to(w, "2012-02", &Page::list("weenie 30222"));
        w.click("Name, row 1");
        rest(w);
        w.move_to(pos2(1350.0, 700.0)).wheel(vec2(0.0, -20.0));
        w.click("Change Icon Underlay");
    }),
    // A creature as it looks, turned and brought nearer.
    ("look-creature", |w| chosen(w, "weenie 192")),
    ("look-turned", |w| {
        chosen(w, "weenie 192");
        turned(w);
    }),
    ("look-npc", |w| chosen(w, "weenie 5839")),
    ("look-item", |w| chosen(w, "weenie 350")),
    ("look-model", |w| shaped(w, "weenie 192", "Setup")),
    ("look-model-find", |w| {
        w.type_text("golem");
        rest(w);
    }),
    ("look-clothing", |w| shaped(w, "weenie 71", "Clothing Base")),
    ("look-color", |w| shaped(w, "weenie 71", "Palette Template")),
    ("look-color-chosen", |w| {
        w.key(Key::ArrowRight).key(Key::ArrowRight).key(Key::Enter);
        rest(w);
    }),
    ("look-shade", |w| shaped(w, "weenie 71", "Shade")),
    ("look-stance", |w| {
        chosen(w, "weenie 192");
        w.click("Change Stance…");
    }),
    ("look-motion", |w| {
        chosen(w, "weenie 5839");
        w.click("Play Motion…");
    }),
    ("look-no-model", |w| {
        chosen(w, "weenie 350");
        w.move_to(pos2(1350.0, 800.0)).wheel(vec2(0.0, -300.0));
        w.wait(0.5).click("Setup");
        w.key_with(Modifiers::COMMAND, Key::A).key(Key::Delete);
        w.key(Key::Enter);
        rest(w);
    }),
    // Where the month's data files aren't on this computer.
    ("look-no-files", |w| {
        to(w, "2001-03", &Page::list("weenie 192"));
        w.click("Name, row 1");
        rest(w);
    }),
    ("cell-portal", |w| leads(w, "holtburg portal")),
    ("cell-spell", |w| {
        to(
            w,
            "2012-02",
            &Page::list("kind:spell has:position_obj_cell_id"),
        );
        w.click("Name, row 1");
    }),
    ("cell-spot", |w| {
        to(
            w,
            "2012-02",
            &Page::list("kind:placement in:0101 has:links"),
        );
        w.click("Name, row 1");
    }),
    ("cell-link", |w| {
        w.click("Mosswart Chief in 0101");
    }),
    // A press away from where a value is.
    ("cell-shown", |w| {
        leads(w, "holtburg portal");
        w.click("Show on Map");
        rest(w);
    }),
    ("cell-below", |w| {
        leads(w, "strange swamp temple");
        w.click("Show on Map");
        rest(w);
    }),
    // What leads into a dungeon and out of it, and how one is found.
    ("way-network", |w| there(w, "2012-02", "in:0007")),
    ("way-one", |w| there(w, "2005-02", "in:01E1")),
    ("way-names", |w| typed(w, "ruin")),
    ("way-digits", |w| typed(w, "0187")),
    ("way-villas", |w| typed(w, "villa 83")),
    ("way-villa", |w| there(w, "2012-02", "in:023C")),
    ("way-unnamed", |w| there(w, "2012-02", "in:003B")),
    // Only spells lead into the first; into the second portals do, and very many spells.
    ("way-spell", |w| {
        there(w, "2012-02", "in:8A04");
        w.click("Disco Inferno Portal Sending (spell)");
    }),
    ("way-spells", |w| there(w, "2012-02", "in:0160")),
    ("way-spell-names", |w| typed(w, "liazk")),
    ("way-more", |w| {
        there(w, "2012-02", "in:0007");
        let is = |n: &String| n.ends_with(" more") && n.starts_with(|c: char| c.is_ascii_digit());
        let more = w.names().into_iter().find(is).unwrap_or_default();
        w.click(more.as_str());
    }),
    ("creature", |w| {
        to(w, "2012-02", &Page::list("kind:weenie Drudge Prowler"));
        w.click("Name, row 1");
    }),
    ("belongs", |w| {
        to(w, "2006-08", &Page::list("weenie 33973 is:later"));
        w.click("Name, row 1");
        rest(w);
        w.click("Move to This Month");
    }),
    ("belongs-all", |w| {
        w.click("View Related Content");
        rest(w);
    }),
    ("history", |w| {
        to(w, "2005-02", &Page::list("weenie 6826"));
        w.click("Name, row 1");
        rest(w);
        w.click("changed in 25 months");
    }),
    ("history-one", |w| {
        to(w, "2012-02", &Page::list("kind:weenie Drudge Prowler"));
        w.click("Name, row 1");
        rest(w);
        let changed = w.names().into_iter().find(|n| n.starts_with("changed in"));
        w.click(changed.unwrap_or_default().as_str());
    }),
    ("history-changed", |w| {
        to(w, "2005-02", &Page::list("weenie 6826"));
        w.click("Name, row 1");
        rest(w);
        let only = w
            .names()
            .into_iter()
            .find(|n| n.starts_with("Show Changed"));
        w.click(only.unwrap_or_default().as_str());
    }),
    ("typing", |w| {
        to(
            w,
            "2012-02",
            &Page::list("kind:weenie Weapon skill = Heavy Weapons"),
        );
        w.click("Name, row 4").key(Key::Tab).key(Key::Tab);
        w.key(Key::Tab).type_text("4");
    }),
    ("changed", |w| {
        to(w, "2012-02", &Page::list("is:changed kind:weenie"))
    }),
    ("commands", |w| {
        to(w, "2012-02", &Page::Month);
        w.key_with(Modifiers::COMMAND, Key::K).type_text("infil");
    }),
    ("alike", |w| {
        to(w, "2012-02", &Page::Month);
        let is = |n: &String| n.contains(" weenies: Skill: Unarmed Combat");
        let alike = w.names().into_iter().find(is);
        w.click(alike.unwrap_or_default().as_str());
    }),
    ("adding", |w| {
        to(
            w,
            "2012-02",
            &Page::list("kind:weenie Weapon skill = Heavy Weapons"),
        );
        w.click("Name, row 4");
        w.click("Columns");
    }),
    ("asking", |w| {
        to(w, "2012-02", &Page::Month);
        w.key_with(Modifiers::COMMAND, Key::F);
        w.type_text("kind:weenie weapon s").key(Key::ArrowDown);
    }),
    // Which part of a question finds nothing, and what near it does.
    ("nothing", |w| {
        to(w, "2012-02", &Page::Month);
        w.key_with(Modifiers::COMMAND, Key::F);
        w.type_text("in:A9B4 vendor drudge").key(Key::Enter);
    }),
    ("nothing-called", |w| {
        to(w, "2012-02", &Page::list("old friend recieve"));
    }),
    ("map-nothing", |w| {
        to(w, "2012-02", &map("in:A9B4"));
        to(w, "2012-02", &map("in:A9B4 vendor lantern"));
    }),
    ("asking-values", |w| {
        to(w, "2012-02", &Page::Month);
        w.key_with(Modifiers::COMMAND, Key::F);
        w.type_text("kind:weenie Weapon Skill = m")
            .key(Key::ArrowDown);
    }),
    ("offering", |w| {
        to(
            w,
            "2012-02",
            &Page::list("kind:weenie Weapon skill = Heavy Weapons"),
        );
        w.click("Weapon Skill, row 4").type_text("we");
        w.key(Key::ArrowDown);
    }),
    // Master of Arms, said again in the month before it.
    ("bows", |w| {
        to(
            w,
            "2012-01",
            &Page::list("kind:weenie Weapon skill = Bow, Crossbow, Thrown Weapons"),
        );
        // The list of columns may be open since the scene before.
        w.key(Key::Escape).click("Edit All");
        rest(w);
        w.type_text("Weapon Type based on Weapon Skill: Bow -> Bow; Crossbow -> Crossbow; ");
        w.type_text("Thrown Weapons -> Thrown\nWeapon Skill = Missile Weapons");
    }),
    ("skills", |w| {
        let many = Many {
            of: "kind:weenie has:skill".to_owned(),
            lines: "Skill: Axe, Mace, Spear, Staff, Unarmed Combat → Light Weapons; \
                    Dagger → Finesse Weapons; Sword → Heavy Weapons; Bow, Crossbow, \
                    Thrown Weapons → Missile Weapons; keep highest level"
                .to_owned(),
            ..Many::default()
        };
        to(w, "2012-01", &Page::Rule(many));
        w.key_with(Modifiers::COMMAND, Key::Enter);
    }),
    ("slip", |w| {
        let many = Many {
            of: "kind:weenie Weapon skill = Bow".to_owned(),
            lines: "Damage × 1.1, at most 90\nWeapon Skill = Missle".to_owned(),
            ..Many::default()
        };
        to(w, "2012-01", &Page::Rule(many));
    }),
    ("yours", |w| mine(w)),
    ("yours-rule", |w| {
        mine(w);
        w.click("Overlord's Sword (weenie 23522): Damage")
            .key(Key::End);
        w.key(Key::ArrowUp).key(Key::ArrowUp).key(Key::ArrowUp);
    }),
    ("yours-several", |w| {
        mine(w);
        w.click("Overlord's Sword (weenie 23522): Damage")
            .key(Key::End);
        w.key_with(Modifiers::SHIFT, Key::ArrowUp);
        w.key_with(Modifiers::SHIFT, Key::ArrowUp);
    }),
    ("yours-again", |w| {
        mine(w);
        w.click("Overlord's Sword (weenie 23522): Damage")
            .key(Key::End);
        w.key(Key::ArrowUp);
        rest(w);
        w.click("Apply change to more…");
    }),
    ("send", |w| {
        mine(w);
        to(w, "2012-01", &Page::Send);
    }),
    ("sent", |w| {
        mine(w);
        to(w, "2012-01", &Page::Send);
        for (line, text) in [
            (
                "Name",
                "Weapons learn the skills of February 2012 a month early",
            ),
            (
                "Reason",
                "To see what the page says of a change that is ready.",
            ),
            ("Credit", "Someone"),
        ] {
            w.click(field(line)).key_with(Modifiers::COMMAND, Key::A);
            w.type_text(text).key(Key::Tab);
            rest(w);
        }
        let agreed = w
            .names()
            .into_iter()
            .find(|n| n.starts_with("I have the right "));
        w.click(agreed.unwrap_or_default().as_str());
        rest(w);
        w.click("Save Change File");
        rest(w);
        w.click("Merge into World…");
    }),
    ("spells", |w| {
        to(w, "2005-02", &Page::list("kind:spell"));
        w.click("Name, row 3");
    }),
    ("map", |w| to(w, "2012-02", &map(""))),
    ("map-town", |w| there(w, "2005-02", "in:C6A9")),
    ("map-dungeon", |w| there(w, "2005-02", "in:01E1")),
    ("map-question", |w| to(w, "2012-02", &map("drudge"))),
    ("map-classes", |w| to(w, "2014-05", &map("Drudge Prowler"))),
    ("map-free", |w| {
        there(w, "2005-02", "in:C6A9");
        w.click("Free");
    }),
    ("map-chosen", |w| show(w, "2014-05", "in:A9B4 Life Stone")),
    ("map-drag", |w| {
        show(w, "2014-05", "in:A9B4 Life Stone");
        let at = middle(w);
        w.move_to(at).press(PointerButton::Primary);
        w.move_to(at + vec2(60.0, 30.0))
            .move_to(at + vec2(150.0, 70.0));
    }),
    ("map-dropped", |w| {
        w.release(PointerButton::Primary);
        rest(w);
    }),
    ("map-menu", |w| {
        let at = middle(w);
        w.right_click(at + vec2(150.0, 70.0));
    }),
    ("map-free-chosen", |w| {
        w.key(Key::Escape).click("Free");
        rest(w);
    }),
    ("map-box", |w| {
        there(w, "2005-02", "in:C6A9");
        w.click("Top");
        let at = middle(w);
        w.hold(Modifiers::SHIFT);
        w.drag(at + vec2(-275.0, -70.0), at + vec2(-75.0, 215.0));
        w.hold(Modifiers::NONE);
    }),
    ("map-put", |w| {
        w.key(Key::Escape);
        show(w, "2014-05", "in:A9B4 Life Stone");
        let at = middle(w);
        w.right_click(at).click("Place Another");
        w.move_to(at + vec2(-100.0, 30.0))
            .move_to(at + vec2(-120.0, 40.0));
    }),
    ("map-front", |w| {
        w.key(Key::Escape);
        there(w, "2005-02", "in:C6A9");
        w.click("Front");
    }),
    // A house of which only the walls are left, to see and put things into its rooms.
    ("map-roofs", |w| {
        show(w, "2014-05", "in:A9B4 Life Stone");
        w.click("Top").click("Lower height limit");
        w.click("Lower height limit");
        let at = middle(w);
        w.move_to(at).wheel(vec2(0.0, -2.0));
    }),
    ("map-floor", |w| {
        there(w, "2005-02", "in:01E1");
        for _ in 0..4 {
            w.click("Lower height limit");
        }
    }),
    ("map-spawns", |w| {
        show(w, "2014-05", "in:A9B4 Linkable Monster Generator");
        let at = middle(w);
        w.move_to(at);
    }),
    // The land of the month's own data files, and what the month did to it.
    ("land-winter", |w| to(w, "1999-12", &map(""))),
    ("land-first", |w| to(w, "2001-10-dark-majesty", &map(""))),
    ("land-changed", |w| {
        to(w, "2003-06", &map(""));
        w.click("Terrain");
        rest(w);
    }),
    ("land-next", |w| {
        w.click("Next");
        rest(w);
    }),
    ("land-large", |w| {
        to(w, "2005-02", &map(""));
        w.click("Next");
        rest(w);
    }),
    ("land-after", |w| to(w, "2005-08", &map(""))),
    ("land-near", |w| {
        changed(w, "2003-06", " landblocks with changed terrain");
    }),
    ("land-before", |w| {
        w.hold_key(Key::L, true);
        rest(w);
    }),
    ("land-house", |w| {
        there(w, "2005-02", "in:C6A9");
        let at = middle(w);
        w.click(at + vec2(-222.0, 165.0));
    }),
    ("land-house-menu", |w| {
        let at = middle(w);
        w.right_click(at + vec2(-222.0, 165.0));
    }),
    ("land-rooms", |w| {
        w.key(Key::Escape);
        there(w, "2009-02", "in:00B9");
        rest(w);
    }),
    // What its places are called.
    ("names", |w| {
        to(w, "2001-10-dark-majesty", &map(""));
        if w.has("Exit Dungeon") {
            w.click("Exit Dungeon");
        }
        w.key(Key::Home);
    }),
    ("names-after", |w| to(w, "2012-02", &map(""))),
    ("names-near", |w| {
        to(w, "2001-10-dark-majesty", &map(""));
        let at = middle(w);
        w.move_to(at + vec2(150.0, -80.0));
        w.wheel(vec2(0.0, 5.0));
    }),
    ("names-town", |w| {
        there(w, "2001-10-dark-majesty", "in:Holtburg");
    }),
    ("names-free", |w| {
        w.click("Free");
        w.wheel(vec2(0.0, -8.0));
    }),
    ("names-typed", |w| {
        to(w, "2001-10-dark-majesty", &map(""));
        w.key_with(Modifiers::COMMAND, Key::F);
        w.type_text("glen");
    }),
    ("names-led", |w| {
        w.key_with(Modifiers::COMMAND, Key::A);
        w.type_text("glenden wood").key(Key::Enter);
    }),
    ("names-dungeon", |w| {
        there(w, "2001-10-dark-majesty", "in:\"Lost City of Frore\"");
    }),
    ("starts-rule", |w| {
        to(w, "2001-10-dark-majesty", &Page::Game(Rules::All));
        w.click("Where characters start");
    }),
    ("starts", |w| starts(w, "2001-10-dark-majesty")),
    ("starts-after", |w| starts(w, "2012-02")),
    ("starts-in", |w| {
        w.click("Starting location: Holtburg");
        rest(w);
    }),
    ("land-page", |w| {
        to(w, "2004-08", &Page::Month);
        files(w);
    }),
    ("land-page-after", |w| {
        to(w, "2005-07", &Page::Month);
        files(w);
    }),
    ("land-lacks", |w| {
        to(w, "Launch", &Page::list("weenie 5765"));
        w.click("Name, row 1");
    }),
    // What is inside of things.
    ("wares", |w| chosen(w, "weenie 654")),
    ("wares-adding", |w| {
        chosen(w, "weenie 654");
        w.click("Add: type a name");
        w.type_text("dirty fi");
    }),
    ("wares-added", |w| {
        chosen(w, "weenie 654");
        w.click("Add: type a name");
        w.key_with(Modifiers::COMMAND, Key::A);
        w.type_text("scroll of dirty").key(Key::Enter);
    }),
    ("wares-open", |w| {
        chosen(w, "weenie 654");
        w.click("Add: type a name");
        w.key_with(Modifiers::COMMAND, Key::A);
        w.type_text("scroll of dirty").key(Key::Enter);
        rest(w);
        w.key(Key::Escape).key(Key::Enter);
    }),
    // Things of one name, and some that come in a later month.
    ("sheet-alike", |w| {
        inside(w, "2002-07", "weenie 654", "create_list", 0);
        w.click("Weenie, row 1").type_text("skeleton w");
    }),
    ("sheet", |w| {
        inside(w, "2012-02", "weenie 6826", "create_list", 0)
    }),
    ("sheet-edited", |w| {
        inside(w, "2012-02", "weenie 6826", "create_list", 0);
        w.key(Key::ArrowDown).key_with(Modifiers::SHIFT, Key::Space);
        w.key(Key::Delete);
        rest(w);
        w.key(Key::ArrowDown).key_with(Modifiers::SHIFT, Key::Space);
        w.key_with(Modifiers::COMMAND, Key::D);
        rest(w);
        w.key(Key::ArrowDown).key(Key::ArrowDown);
        w.type_text("dirty fighting mas").key(Key::ArrowDown);
        w.key(Key::Enter);
    }),
    ("talk", |w| inside(w, "2012-02", "weenie 5772", "emote", 0)),
    ("talk-adding", |w| {
        inside(w, "2012-02", "weenie 5772", "emote", 0);
        w.key(Key::ArrowDown).key(Key::Insert);
        w.type_text("tell Good evening to you.").key(Key::Enter);
        rest(w);
        w.type_text("giv");
    }),
    ("talk-open", |w| {
        inside(w, "2012-02", "weenie 5772", "emote", 0);
        w.key(Key::ArrowDown).key(Key::ArrowDown).key(Key::Enter);
    }),
    // A question, and the sets that answer it.
    ("talk-answers", |w| {
        inside(w, "2012-02", "weenie 34952", "emote", 0);
        w.key(Key::ArrowDown);
        w.key_with(Modifiers::CTRL, Key::Enter);
    }),
    ("chest", |w| chosen(w, "weenie 1317")),
    ("chest-open", |w| {
        chosen(w, "weenie 1317");
        w.click("Add: type a name").key(Key::Escape);
        w.key(Key::Enter);
    }),
    ("chest-sheet", |w| {
        inside(w, "2012-02", "weenie 1317", "generator", 0)
    }),
    ("recipe", |w| inside(w, "2012-02", "recipe 1801", "mod", 0)),
    // A loot table, whose numbers stand for what the server draws from.
    ("loot", |w| {
        to(w, "2012-02", &Page::list("kind:treasure_death tier = 4"));
        w.click("Name, row 1");
        rest(w);
    }),
    // What someone sent: the file that is named to be opened (`--open`), else one made for these.
    ("review", |w| {
        theirs(w);
        to(w, "2012-02", &Page::Review);
    }),
    ("review-lost", |w| {
        line(w, |n| n.contains(" lose ") || n.contains(" loses "));
    }),
    ("review-ways", |w| line(w, |n| n == AXES)),
    ("review-made", |w| {
        line(w, |n| n == "A sword for the wardens");
    }),
    ("review-decided", |w| {
        line(w, |n| n == AXES);
        w.key(Key::A);
        rest(w);
        w.key(Key::R)
            .type_text("The reference world has other numbers.");
        w.key(Key::Enter);
        rest(w);
        w.click("Name, row 3").key(Key::Q);
        w.type_text("Where is this one from?").key(Key::Enter);
        rest(w);
    }),
    ("review-finish", |w| {
        theirs(w);
        to(w, "2012-02", &Page::Send);
    }),
    ("arrive", |w| to(w, "2012-02", &Page::Arrive)),
    ("own", |w| to(w, "2012-02", &Page::Own)),
    ("take", |w| {
        let files = Page::Take(vec![shared()]);
        to(w, "2012-02", &files);
    }),
];

/// A folder of files as people share them: a script, a thing that is new, and one that can't be
/// read.
fn shared() -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("lyceum-shared-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let put = |name: &str, text: &str| {
        std::fs::write(folder.join(name), text).expect("a file");
    };
    let script = "Use:\n    - TurnToTarget\n    - InqQuest: ErrandForAda\n        QuestSuccess:\n            \
                  - Tell: You were here before.\n        QuestFailure:\n            \
                  - Tell: Welcome!\n            - CastSpell: Strength Other IV\n            \
                  - CastSpell: Strength of Ada\n            - StampQuest: ErrandForAda\n    - Turn: 90\n";
    put("694 a greeting.es", script);
    let apple = r#"{ "wcid": 940001, "weenieType": 18,
        "intStats": [{ "key": 1, "value": 32 }, { "key": 19, "value": 5 }],
        "stringStats": [{ "key": 1, "value": "Ada's Apple" }],
        "didStats": [{ "key": 1, "value": 33554817 }, { "key": 8, "value": 100667468 }],
        "emoteTable": [{ "key": 7, "value": [{ "category": 7, "probability": 1, "emotes": [
            { "type": 3, "delay": 0, "extent": 1 }] }] }] }"#;
    put("940001.json", apple);
    put("a recipe.sql", "INSERT INTO `recipe` (`id`) VALUES (1);\n");
    folder
}

/// Shows on the map where the characters of `month` start, from the rule that says so.
fn starts(w: &mut Window, month: &str) {
    to(w, month, &Page::Game(Rules::All));
    w.click("Where characters start");
    rest(w);
    w.click("Show on Map");
    rest(w);
}

/// Goes to what the month changed in the client's files, once they are read.
fn files(w: &mut Window) {
    const FILES: &str = "DAT files changed";
    let long = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !w.has(FILES) && std::time::Instant::now() < long {
        std::thread::sleep(std::time::Duration::from_millis(50));
        rest(w);
    }
    w.click(FILES);
}

/// Opens the line of what the month changed in the client's files that has these `words`.
pub fn changed(w: &mut Window, month: &str, words: &str) {
    to(w, month, &Page::Month);
    files(w);
    rest(w);
    let line = w.names().into_iter().find(|n| n.contains(words));
    w.click(line.unwrap_or_default().as_str()).key(Key::Enter);
    rest(w);
}

/// Changes a few things a month before the new weapon skills, one by one and by a rule, in a change
/// set of their own, unless that is done; and shows all changes.
fn mine(w: &mut Window) {
    const SWORD: &str = "Overlord's Sword (weenie 23522): Damage";
    w.key(Key::Escape);
    to(w, "2012-01", &Page::Changes);
    if w.has(SWORD) {
        return;
    }
    let acts = |d: &Desk| d.room().map_or(0, |r| r.picture().work.acts().len());
    if acts(w.app()) > 0 {
        w.click("New Change Set");
        rest(w);
    }
    let many = Many {
        of: "kind:weenie Weapon skill = Bow Damage > 0".to_owned(),
        lines: "Damage + 1".to_owned(),
        ..Many::default()
    };
    to(w, "2012-01", &Page::Rule(many));
    w.key_with(Modifiers::COMMAND, Key::Enter);
    rest(w);
    for (item, damage) in [("350", "21"), ("351", "22"), ("23522", "61")] {
        to(w, "2012-01", &Page::list(format!("weenie {item}")));
        w.click("Damage, row 1").type_text(damage).key(Key::Enter);
        rest(w);
    }
    to(w, "2012-01", &Page::Changes);
}

/// The field called `line` on the page the changes are sent from: the reason there is one of several
/// lines, unlike that of the thing which is shown beside it.
pub fn field(line: &str) -> At {
    match line {
        "Reason" => At::role(Role::MultilineTextInput, line),
        _ => line.into(),
    }
}

/// The change of the file that is reviewed with the most ways to change things.
const AXES: &str = "Axes hit harder";

/// What the file says that is reviewed when none is named.
const SENT: &str = "\
in February 2012
see https://example.org/the-notes

# Axes hit harder
for kind:weenie name:axe Damage > 0
because the notes say so
Damage × 1.1

# A sword for the wardens
new weenie 940002 copied from weenie 351
because a picture of the time shows one
Name = Warden's Sword

# Bows need no skill
for kind:weenie name:bow has:wield_difficulty
remove Wield Difficulty
";

/// Opens what someone sent, unless something of that sort is open.
fn theirs(w: &mut Window) {
    let is_open = |d: &Desk| d.room().is_some_and(|r| r.picture().theirs.is_some());
    if is_open(w.app()) {
        return;
    }
    w.key(Key::Escape);
    let room = w.app().room().expect("the world is open");
    let annals = &room.picture().world.annals;
    let mut work = Work::by("Ada");
    script::add(annals, &mut work, None, SENT).expect("the changes");
    let about = About {
        id: "wc-1".to_owned(),
        revision: 1,
        title: "Axes for the wardens".to_owned(),
        credit: "Ada".to_owned(),
        ..About::default()
    };
    let file = Change::of(annals, &work, about).file().expect("a file");
    let name = format!("axes-{}.world-change.zip", std::process::id());
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, file).expect("the file");
    w.drop_file(path);
    w.wait_for("the file to be read", |d| !d.is_waiting());
    rest(w);
    assert!(is_open(w.app()), "{:?}", w.names());
}

/// Goes down in the review to the first line called so.
fn line(w: &mut Window, is: impl Fn(&str) -> bool) {
    theirs(w);
    to(w, "2012-02", &Page::Review);
    w.key(Key::Home);
    // The line that is gone to is said twice: in the list, and over what is known of it.
    for _ in 0..500 {
        if w.names().iter().any(|n| is(n) && w.all(n).len() > 1) {
            return rest(w);
        }
        w.key(Key::ArrowDown);
    }
    panic!("the review has no such line: {:?}", w.names());
}

/// Shows the thing called `item` at the right, as it is in February 2012.
pub fn chosen(w: &mut Window, item: &str) {
    to(w, "2012-02", &Page::list(item));
    w.click("Name, row 1");
    rest(w);
}

/// Turns the thing that is shown with the pointer, and brings it nearer.
fn turned(w: &mut Window) {
    let is = |n: &String| n.starts_with("Picture of ");
    let picture = w.names().into_iter().find(is);
    let at = picture.and_then(|n| w.find(&n));
    let at = at.map_or(Pos2::ZERO, |r| r.center());
    w.move_to(at).wheel(vec2(0.0, 3.0));
    w.drag(at, at + vec2(110.0, 0.0));
    rest(w);
}

/// Opens the pictures for the field called `field` of the thing called `item`, wherever its line is.
fn shaped(w: &mut Window, item: &str, field: &str) {
    chosen(w, item);
    let button = format!("Change {field}");
    let line = |w: &Window| w.find(&button).filter(|r| r.max.y < 900.0);
    w.move_to(pos2(1350.0, 800.0));
    w.wheel(vec2(0.0, 300.0)).wait(0.5);
    for _ in 0..60 {
        if line(w).is_some() {
            break;
        }
        w.wheel(vec2(0.0, -3.0)).wait(0.5);
    }
    rest(w);
    w.click(button.as_str());
    rest(w);
}

/// Shows the recipe called `item`.
fn recipe(w: &mut Window, month: &str, item: &str) {
    let of = w.app().room().and_then(|r| r.picture().view().item(item));
    to(
        w,
        month,
        &of.map_or(Page::Month, |i| Page::Recipe(Recipe::Of(i))),
    );
}

/// Shows the list `field` of the thing called `item` as a page, from the entry `entry` on.
pub fn inside(w: &mut Window, month: &str, item: &str, field: &str, entry: usize) {
    chosen(w, item);
    let of = w.app().room().and_then(|r| r.picture().view().item(item));
    let of = of.map(|item| Inside {
        item,
        field: field.to_owned(),
        entry: Some(entry),
    });
    to(w, month, &of.map_or(Page::Month, Page::Inside));
}

/// Waits until everything that was asked for is done and shown.
pub fn rest(w: &mut Window) {
    w.wake();
    w.wait_for("the work to be done", |d| {
        d.room().is_some_and(Room::is_done)
    });
}

pub fn to(w: &mut Window, month: &str, page: &Page) {
    // No key is held any more for the picture before.
    w.hold_key(Key::L, false);
    if let Some(room) = w.app_mut().room_mut() {
        let at = room.picture().world.annals.layer_called(month);
        room.go_to(at.unwrap_or(0));
        room.open(page);
    }
    rest(w);
}

pub fn map(text: &str) -> Page {
    Page::Map(Asked {
        text: text.to_owned(),
        among: None,
    })
}

/// Looks at where what `text` asks for is, and then at everything there.
pub fn there(w: &mut Window, month: &str, text: &str) {
    to(w, month, &map(text));
    to(w, month, &map(""));
}

/// Chooses the first portal of a late month that has the words `name`.
fn leads(w: &mut Window, name: &str) {
    let all = format!("kind:weenie {name} has:position.destination");
    to(w, "2012-02", &Page::list(all));
    w.click("Name, row 1");
}

/// Types `text` in the box over the map of a late month.
fn typed(w: &mut Window, text: &str) {
    to(w, "2012-02", &map(""));
    w.key_with(Modifiers::COMMAND, Key::F);
    w.type_text(text);
}

/// The middle of the map's picture.
pub fn middle(w: &Window) -> Pos2 {
    w.find("World map").map_or(Pos2::ZERO, |r| r.center())
}

/// Shows the first thing `text` asks for on the map.
pub fn show(w: &mut Window, month: &str, text: &str) {
    to(w, month, &Page::list(format!("kind:placement {text}")));
    w.click("Name, row 1");
    w.key_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::M);
    rest(w);
}

/// Writes those `wanted` into `folder`, by the names of scenes and of looks; of either all when
/// none is named.
pub fn all(given: &Given, folder: &Path, wanted: &[String]) -> Result<(), String> {
    let gpu = Gpu::alone(&Needs::default())?;
    let looks = [("light", Theme::Light), ("dark", Theme::Dark)];
    let is_look = |n: &String| looks.iter().any(|l| l.0 == n);
    let (named, wanted): (Vec<&String>, Vec<&String>) = wanted.iter().partition(|n| is_look(n));
    for (look, theme) in looks {
        if !named.is_empty() && !named.iter().any(|n| *n == look) {
            continue;
        }
        let mut w = Offscreen::new(&gpu, [1600, 950], 1.0, |setup| {
            Desk::new(setup, given.opening())
        })?;
        w.wait_for("the world to be read", |d| {
            d.room().is_some() || d.failed().is_some()
        });
        // It opens in the look it was last left in.
        w.ctx().set_theme(theme);
        if let Some(why) = w.app().failed() {
            return Err(why.to_owned());
        }
        for (name, act) in SCENES.into_iter().chain(plays::SCENES) {
            if !wanted.is_empty() && !wanted.iter().any(|n| *n == name) {
                continue;
            }
            act(&mut w);
            rest(&mut w);
            let file = format!("{name}-{look}.png");
            w.picture()?.save(folder.join(&file))?;
            println!("{file}: {:?}", w.counts());
        }
    }
    Ok(())
}
