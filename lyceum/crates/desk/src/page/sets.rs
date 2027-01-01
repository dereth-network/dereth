//! The person's pieces of work beside the one that is open: those to go on with, those that were put
//! away, and those that are in the world's files.

use egui::{vec2, Align, Label, Layout, RichText, ScrollArea, Ui};
use lyceum_annals::change::day;
use lyceum_annals::merges;
use lyceum_annals::tell::count;
use lyceum_widgets::theme::{self, Look, PAD};

use crate::draw;
use crate::job::Slot;
use crate::panel::{Now, Wish};
use crate::shelf::{Over, Piece, Which};

/// The page of them.
#[derive(Debug, Default)]
pub(crate) struct Sets {
    olds: Slot<(), Vec<Old>>,
}

/// One that is over, and whether its merge can be taken back.
#[derive(Debug)]
struct Old {
    over: Over,
    undo: Result<(), String>,
}

impl Sets {
    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        if let Some(folder) = now.folder {
            let (folder, root) = (folder.to_owned(), now.world.annals.root().to_owned());
            self.olds.want(now.jobs, &(), move || {
                let here = Over::all(&folder).into_iter().filter(|o| o.is_here(&root));
                here.map(|over| Old {
                    undo: match over.merged {
                        true => merges::can_undo(&folder, &over.piece.name, &root),
                        false => Ok(()),
                    },
                    over,
                })
                .collect()
            });
        }
        let look = Look::of(ui);
        let inner = ui.max_rect().shrink2(vec2(PAD * 2.0, 10.0));
        let mut ui = draw::area(ui, inner);
        draw::say(&mut ui, "All Change Sets", theme::title(), look.text);
        let olds = self.olds.get().map_or(&[][..], Vec::as_slice);
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if !now.others.is_empty() {
                    head(ui, "Unfinished");
                }
                for p in now.others {
                    let at = p
                        .other
                        .as_ref()
                        .map(|at| format!("started in {}", at.display()));
                    let about = about(p, at);
                    line(ui, &p.words(now.world), &about, |ui| {
                        if ui.button("Open").clicked() {
                            now.wish(Wish::Work(Which::This(p.name.clone())));
                        }
                    });
                }
                for (title, merged) in [("Archived", false), ("Merged", true)] {
                    let mut those = olds.iter().filter(|o| o.over.merged == merged).peekable();
                    if those.peek().is_some() {
                        head(ui, title);
                    }
                    for old in those {
                        let p = &old.over.piece;
                        let about = about(p, Some(day(old.over.when)));
                        line(ui, &p.words(now.world), &about, |ui| {
                            if merged {
                                undo_button(ui, now, &p.name, Some(&old.undo));
                            } else if ui.button("Restore").clicked() {
                                now.wish(Wish::Work(Which::Back(p.name.clone())));
                            }
                        });
                    }
                }
            });
    }
}

/// What there is to say of `p` below its name, which says how many changes it has when it has no
/// title.
fn about(p: &Piece, more: Option<String>) -> String {
    let changes = (!p.title.is_empty()).then(|| count(p.changes, "change"));
    let all: Vec<String> = more.into_iter().chain(changes).collect();
    draw::capital(&all.join(", "))
}

/// What the lines below are.
fn head(ui: &mut Ui, words: &str) {
    ui.add_space(10.0);
    draw::say(ui, words, theme::bold(), Look::of(ui).text);
}

/// A piece of work, what there is to say of it, and at the right what can be done with it.
fn line(ui: &mut Ui, title: &str, about: &str, does: impl FnOnce(&mut Ui)) {
    let look = Look::of(ui);
    let size = vec2(ui.available_width(), 34.0);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        ui.add_space(12.0);
        does(ui);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let title = RichText::new(title).font(theme::text()).color(look.text);
            ui.add(Label::new(title).truncate());
            let about = RichText::new(about).font(theme::text()).color(look.weak);
            ui.add(Label::new(about).truncate());
        });
    });
}

/// The button that takes the merge of the piece of work `name` back; `can` says whether that can
/// be, once it is known.
pub(crate) fn undo_button(
    ui: &mut Ui,
    now: &Now<'_>,
    name: &str,
    can: Option<&Result<(), String>>,
) {
    let on = can.is_some_and(Result::is_ok);
    let button = ui.add_enabled(on, egui::Button::new("Undo Merge"));
    if button.clicked() {
        now.wish(Wish::Unmerge(name.to_owned()));
    }
    if let Some(Err(why)) = can {
        button.on_disabled_hover_text(why);
    }
}
