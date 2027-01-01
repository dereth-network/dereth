//! What is seen in the gallery's window, as pictures.

use std::path::Path;

use egui::accesskit::Role;
use egui::{vec2, Key, Modifiers, Theme};
use lyceum_window::{At, Gpu, Needs, Offscreen};

use crate::Gallery;

/// Something a person does before the picture is taken.
type Scene = (&'static str, fn(&mut Offscreen<Gallery>));

/// The scenes that are looked at on a display of scale 2 as well.
const LARGE: [&str; 8] = [
    "whole", "field", "changed", "offers", "question", "talk", "stock", "rule",
];

const TALK: &str = "What the Gate Warden says";
const STOCK: &str = "What is sold at the gate";

/// A text that is longer than its box.
const STORY: &str = "The first of them was forged in the year the salt road was cut through the \
    dunes, and nobody remembers by whom. It hung over the door of the toll house at Low Tide \
    until the winter the sea came in.\n\nA warden took it down to break the ice, and found that \
    the edge held. He had thirty more made after it, one for every post between the coast and \
    the Ninth Gate, and each warden scratched his name into the grip.\n\nMost of the names can \
    still be read. Some are written over others, for the posts were cold, and a warden seldom \
    stayed for more than one winter. The last of them is not a name at all, but a small drawing \
    of a boat.\n\nPilgrims pay well for one with a boat on it. There are far more of those now \
    than there ever were wardens, and the smiths of the Orchard will tell you, if you ask them \
    kindly, how the salt is rubbed in to make the drawing look old.";

const SCENES: [Scene; 32] = [
    ("whole", |_| {}),
    ("typing", |w| {
        w.click("Damage, row 4").type_text("999\n");
    }),
    ("block", |w| {
        w.drag("Damage, row 6", "Reach, row 14");
    }),
    ("names", |w| {
        w.click("Material").type_text("er");
    }),
    ("traits", |w| {
        w.click("Traits");
    }),
    ("field", |w| {
        w.click("Damage, row 9")
            .click(At::role(Role::TextInput, "Speed"))
            .type_text("35\t")
            .click(At::role(Role::TextInput, "Weight"))
            .type_text("a lot\n");
    }),
    ("changed", |w| {
        let text = |name| At::role(Role::TextInput, name);
        let ctrl = Modifiers::COMMAND;
        w.click("Damage, row 9")
            .click(text("Name"))
            .type_text("Rimewood Cleaver of the Drowned King\n")
            .click(At::role(Role::ComboBox, "Kind"))
            .type_text("axe\n")
            .click(text("Damage"))
            .type_text("31\n")
            .click(text("Weight"))
            .type_text("a lot\n")
            .click(text("Value"))
            .type_text("3000\n")
            .click("Sold in shops")
            .click(At::role(Role::MultilineTextInput, "Text"))
            .key_with(ctrl, Key::End)
            .type_text(" Somebody scratched a tide table into the blade.")
            .key_with(ctrl, Key::Enter);
    }),
    ("narrow", |w| {
        w.click("Damage, row 9")
            .drag((1168.0, 500.0), (1330.0, 500.0))
            .move_to((1500.0, 500.0))
            .wheel(vec2(0.0, -30.0))
            .click(At::role(Role::MultilineTextInput, "Text"))
            .key_with(Modifiers::COMMAND, Key::A)
            .paste(STORY)
            .key_with(Modifiers::COMMAND, Key::Enter);
    }),
    ("offers", |w| {
        w.click("Kind, row 5").type_text("bo").key(Key::ArrowDown);
    }),
    ("choosing", |w| {
        w.move_to("Speed, row 5").wheel(vec2(-20.0, 0.0));
        w.click("Material, row 27").key(Key::F2);
        w.key(Key::ArrowDown);
    }),
    ("wrong", |w| {
        w.click("Kind, row 12").type_text("s\n");
    }),
    ("carrier", |w| {
        w.click(At::role(Role::TextInput, "Carried by"))
            .type_text("mo")
            .key(Key::ArrowDown);
    }),
    ("question", |w| {
        w.key_with(Modifiers::COMMAND, Key::F)
            .type_text("kind:Bow changed\n material:wood")
            .key(Key::ArrowDown);
    }),
    ("asking", |w| {
        w.key_with(Modifiers::COMMAND, Key::F)
            .key(Key::ArrowDown)
            .key(Key::ArrowDown);
    }),
    ("commands", |w| {
        w.key_with(Modifiers::COMMAND, Key::K).type_text("mon");
    }),
    ("list", |w| {
        w.click("Find a creature").type_text("st");
    }),
    ("marks", |w| {
        w.move_to("Speed, row 5").wheel(vec2(-20.0, 0.0)).leave();
    }),
    ("columns", |w| {
        w.right_click("Variance").move_to("Columns").click("Speed");
    }),
    ("menu", |w| {
        w.right_click("Variance, row 9").move_to("Go to");
    }),
    ("hint", |w| {
        w.move_to(At::role(Role::Label, "Material")).wait(1.0);
    }),
    ("refused", |w| {
        w.click("Damage, row 3").paste("12\na lot\n9000\n31");
    }),
    ("talk", |w| {
        w.click(TALK);
    }),
    ("talk-open", |w| {
        w.click(TALK)
            .double_click("Whispers Where did you find this?")
            .wait(1.0);
    }),
    ("talk-adding", |w| {
        w.click(TALK)
            .click("Gives Toll Token")
            .key(Key::Escape)
            .type_text("sa\nCome back when the tide is out.\ngi\nst");
    }),
    ("talk-heading", |w| {
        w.click(TALK)
            .click("Says I would know. I counted.")
            .key(Key::Insert)
            .key(Key::Enter)
            .type_text("whe");
    }),
    ("talk-refused", |w| {
        w.click(TALK)
            .click("Waves")
            .key(Key::Escape)
            .type_text("sings\n");
    }),
    ("made-from", |w| {
        w.move_to((1500.0, 600.0))
            .wheel(vec2(0.0, -30.0))
            .click("Add what it is made from")
            .type_text("st");
    }),
    ("stock", |w| {
        w.click(STOCK).click("Many, row 5").type_text("40\n");
        w.key_with(Modifiers::SHIFT, Key::Space);
    }),
    ("stock-adding", |w| {
        w.click(STOCK).click("What, row 8").type_text("ash\t2\n");
        w.type_text("st");
    }),
    ("rule", |w| {
        w.click("A rule");
    }),
    ("rule-typing", |w| {
        w.click("A rule")
            .click((700.0, 215.0))
            .key_with(Modifiers::COMMAND, Key::End)
            .type_text("va");
    }),
    ("undo", |w| {
        w.drag("Speed, row 3", "Speed, row 9")
            .key_with(Modifiers::COMMAND, Key::D)
            .move_to("Feb 2005");
    }),
];

/// Writes all of them into `folder`.
pub fn all(folder: &Path) -> Result<(), String> {
    let gpu = Gpu::alone(&Needs::default())?;
    for (look, theme) in [("light", Theme::Light), ("dark", Theme::Dark)] {
        for scale in [1u32, 2] {
            for (name, act) in SCENES {
                if scale == 2 && !LARGE.contains(&name) {
                    continue;
                }
                #[allow(clippy::cast_precision_loss)]
                let mut window = Offscreen::new(
                    &gpu,
                    [1600 * scale, 900 * scale],
                    scale as f32,
                    Gallery::new,
                )?;
                window.ctx().set_theme(theme);
                window.wake();
                act(&mut window);
                let file = format!("{name}-{look}-{scale}.png");
                window.picture()?.save(folder.join(&file))?;
                println!("{file}: {:?}", window.counts());
            }
        }
    }
    Ok(())
}
