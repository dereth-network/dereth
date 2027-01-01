//! A list inside a thing as a page of its own: what somebody sells, as a sheet; what they say and
//! do, read as a script.

use egui::{vec2, Align, Layout, Rect, ScrollArea, Ui};
use lyceum_annals::tell::count;
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::Chip;

use super::{Inside, Page};
use crate::draw;
use crate::lists::{is_nested, Lines, Sheet};
use crate::panel::{Now, Wish};
use crate::thing::Thing;

/// How wide a script gets: lines of text that are longer are hard to read.
const WIDE: f32 = 980.0;

/// The page of one list.
#[derive(Debug)]
pub(crate) struct Whole {
    pub of: Inside,
    /// The entry the person comes to.
    comes: Option<usize>,
    how: Option<How>,
}

/// How a list is shown.
#[derive(Debug)]
enum How {
    /// An entry a row, a part a column.
    Sheet(Box<Sheet>),
    /// Entries with lists in them, all of them as lines.
    Script(Box<Lines>),
}

impl Whole {
    pub fn new(mut of: Inside) -> Self {
        Self {
            comes: of.entry.take(),
            of,
            how: None,
        }
    }

    /// Whether it is the page `of` leads to.
    pub fn is(&self, of: &Inside) -> bool {
        self.of.item == of.item && self.of.field == of.field
    }

    /// Goes to the entry at this place.
    pub fn go_to(&mut self, entry: Option<usize>) {
        self.comes = entry.or(self.comes);
    }

    /// What its tab says.
    pub fn title(&self, now: &Now<'_>) -> String {
        let Some(thing) = now.look(self.of.item) else {
            return "Not Found".to_owned();
        };
        format!("{}: {}", thing.title, self.called(now, &thing))
    }

    fn called(&self, now: &Now<'_>, thing: &Thing) -> String {
        let (words, view) = (&now.picture.words, now.view());
        words.field(&view, thing.kind, &self.of.field, thing.month)
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let rect = ui.max_rect();
        let Some(thing) = now.look(self.of.item) else {
            let mut ui = draw::area(ui, rect.shrink(PAD * 2.0));
            draw::weak(&mut ui, "This entry no longer exists.");
            return;
        };
        let field = &self.of.field;
        let nested = is_nested(now.schema(), thing.kind, field);
        let how = self.how.get_or_insert_with(|| match nested {
            true => How::Script(Box::new(Lines::new(true))),
            false => How::Sheet(Box::default()),
        });
        let comes = self.comes.take();
        match how {
            How::Sheet(s) => {
                comes.into_iter().for_each(|entry| s.go_to(entry));
                s.read(now, &thing, field);
            }
            How::Script(l) => {
                comes.into_iter().for_each(|entry| l.go_to(entry));
                l.read(now, &thing, field);
            }
        }
        let (bar, rest) = draw::cut(rect, 34.0);
        self.bar(ui, bar, now, &thing);
        let mut below = draw::area(ui, rest);
        let field = &self.of.field;
        let lines = match &mut self.how {
            Some(How::Script(lines)) => lines,
            Some(How::Sheet(sheet)) => return sheet.show(&mut below, now, &thing, field),
            None => return,
        };
        ScrollArea::vertical()
            .id_salt(("list", self.of.item, field))
            .auto_shrink(false)
            .show(&mut below, |ui| {
                let from = ui.cursor().min + vec2(PAD, 2.0);
                let wide = (ui.available_width() - 2.0 * PAD).min(WIDE);
                let room = Rect::from_min_size(from, vec2(wide, f32::INFINITY));
                ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
                    lines.show(ui, now, &thing, field);
                });
                ui.add_space(40.0);
            });
    }

    /// The line over the list: whose it is, and how much is in it.
    fn bar(&mut self, ui: &mut Ui, rect: Rect, now: &Now<'_>, thing: &Thing) {
        let look = Look::of(ui);
        let mut ui = draw::line(ui, rect.shrink2(vec2(PAD + 4.0, 2.0)));
        ui.spacing_mut().item_spacing.x = 8.0;
        let ink = look.text;
        draw::say(&mut ui, self.called(now, thing), theme::title(), ink);
        draw::weak(&mut ui, "of");
        if draw::link(&mut ui, &thing.title).clicked() {
            now.wish(Wish::Choose(thing.item));
        }
        if let Some(mark) = draw::mark(thing.seen) {
            ui.add(Chip::of(mark));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (entries, within) = match &self.how {
                Some(How::Sheet(s)) => (s.len(), 0),
                Some(How::Script(l)) => l.len(),
                None => (0, 0),
            };
            let entries = count(entries, "entry");
            if super::talk::script(now, thing) == Some(&self.of.field)
                && draw::link(ui, "Test Conversation")
                    .on_hover_text(
                        "See what these emotes do to a player, without starting the \
                                    game",
                    )
                    .clicked()
            {
                now.wish(Wish::Open(Page::Talk(thing.item)));
            }
            if super::roll::rolls(now, thing).is_some()
                && draw::link(ui, "Roll It")
                    .on_hover_text("See what this table gives, without starting the game")
                    .clicked()
            {
                now.wish(Wish::Open(Page::Roll(thing.item)));
            }
            draw::weak(
                ui,
                match within {
                    0 => entries,
                    n => format!("{entries}, {}", count(n, "line")),
                },
            );
            if let Some(How::Sheet(s)) = &mut self.how {
                s.gone(ui, thing);
            }
        });
    }
}
