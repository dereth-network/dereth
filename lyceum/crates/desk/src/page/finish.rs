//! The end of a review: what is still to decide, what is said to whoever sent it, the answer they
//! get, and what is taken written into the world's files.

use std::sync::Arc;

use egui::{vec2, Label, RichText, ScrollArea, Ui};
use lyceum_annals::repository::{Whose, RELEASE};
use lyceum_annals::tell::{count, number};
use lyceum_annals::{Open, Say, Work};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::split::{Panes, Split};
use lyceum_widgets::theme::{self, Look, PAD, ROW};
use lyceum_widgets::Icon;

use super::change::put;
use super::send::{attention, note, shows, waiting, warn, wrong, Check, Laid, Writes};
use super::Page;
use crate::doer::{Order, Picture};
use crate::draw;
use crate::job::Slot;
use crate::panel::{Now, Wish};

/// The page a review ends with.
#[derive(Debug, Default)]
pub(crate) struct Finish {
    ready: Slot<u64, Arc<Ready>>,
    form: FormState,
    panes: Panes,
    laid: Option<Laid>,
    /// What the world's history will say is shown, not the answer.
    message: bool,
    /// Writing into the world's files was asked for, and waits to be meant.
    asked: bool,
    writes: Writes,
}

/// What a review has come to.
#[derive(Debug)]
struct Ready {
    /// The picture it is of.
    revision: u64,
    /// How many things were taken, left and asked, in words.
    counts: String,
    /// How many changes, or of one change how many things, nobody has said anything of.
    unsaid: usize,
    /// It is one change.
    single: bool,
    /// The world has all of it already.
    there: bool,
    /// How many changes conflict with the world, or can't be done: nothing is written before.
    open: usize,
    /// How many times something was left without a word why, and asked without a question.
    wordless: [usize; 2],
    /// How many changes do something else than as they were sent, for what is decided of others.
    moved: usize,
    /// How many things what is taken makes wrong, and how many of them so that no server can be
    /// made of the world.
    faults: usize,
    refused: usize,
    /// How many things the world has otherwise with what is taken.
    things: usize,
    answer: String,
    message: String,
}

impl Ready {
    fn of(picture: &Picture) -> Self {
        let work = &picture.work;
        let answer = picture.answer().unwrap_or_default();
        let told = picture.told();
        let counts = answer.counts();
        let open = told.open().iter();
        // One that is left or asked needn't be done.
        let open = open.filter(|o| match o {
            Open::Refused { act, .. } => !leaves(work, *act),
            Open::Since { .. } | Open::Wrong { .. } => true,
        });
        Self {
            revision: picture.revision,
            counts: counts.said(),
            unsaid: match answer.acts.len() {
                1 => counts.things.unsaid,
                _ => counts.open,
            },
            single: answer.acts.len() == 1,
            there: answer
                .acts
                .iter()
                .all(lyceum_annals::answer::Answered::is_there),
            open: waiting(open),
            moved: answer.acts.iter().filter(|a| a.now.is_some()).count(),
            wordless: [Say::Leave, Say::Ask].map(|say| wordless(work, say)),
            faults: told.wronged(),
            refused: told.refused(),
            things: told.sum().things().len(),
            answer: answer.markdown(),
            message: told.message(&picture.about, Some(&answer)),
        }
    }

    /// Whether what is taken can be written into the world.
    fn can(&self) -> bool {
        self.open == 0 && self.unsaid == 0 && self.things > 0
    }
}

/// Whether nothing of the change with the number `n` is taken.
fn leaves(work: &Work, n: usize) -> bool {
    work.act(n).is_some_and(|a| a.verdicts.leaves_all())
}

/// How often `say` was said without a word to it.
fn wordless(work: &Work, say: Say) -> usize {
    let acts = work.acts().take(work.received());
    let all = acts.flat_map(|a| a.verdicts.iter());
    all.filter(|v| v.say == say && v.why.trim().is_empty())
        .count()
}

impl Finish {
    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let picture = Arc::clone(now.picture);
        let job = move || Arc::new(Ready::of(&picture));
        self.ready.want(now.jobs, &now.picture.revision, job);
        self.message |= now.picture.is_own();
        let ready = self.ready.get().cloned();
        let ready = ready.as_deref();
        let there = ready.is_some_and(|r| r.revision == now.picture.revision);
        let Self {
            form,
            panes,
            laid,
            message,
            asked,
            writes,
            ..
        } = self;
        Split::across()
            .pane("how it ends", 480.0)
            .rest("what comes of it")
            .show(ui, panes, |ui, name| match name {
                "how it ends" => {
                    let inner = ui.max_rect().shrink2(vec2(PAD + 4.0, 0.0));
                    let mut ui = draw::area(ui, inner);
                    ScrollArea::vertical()
                        .id_salt("finish")
                        .auto_shrink(false)
                        .show(&mut ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 5.0;
                            ui.add_space(8.0);
                            checks(ui, now, ready);
                            if !now.picture.is_own() {
                                answer(ui, now, form, ready);
                            }
                            write(ui, now, ready.filter(|_| there), (asked, writes), message);
                            ui.add_space(12.0);
                        });
                }
                _ => {
                    if let Some(ready) = ready {
                        texts(ui, now, ready, message, laid);
                    }
                }
            });
    }
}

/// What has come of it, and what is still to do.
fn checks(ui: &mut Ui, now: &Now<'_>, ready: Option<&Ready>) {
    let look = Look::of(ui);
    draw::say(ui, "Finish Review", theme::title(), look.text);
    let Some(r) = ready else {
        draw::weak(ui, "Checking your decisions…");
        return;
    };
    draw::weak(ui, r.counts.as_str());
    ui.add_space(6.0);
    let one = |n: usize, one: &str, many: &str| match n {
        1 => one.to_owned(),
        n => format!("{} {many}", number(n)),
    };
    let [left, asked] = r.wordless;
    let all = [
        Check {
            well: r.unsaid == 0,
            yes: "Everything is decided",
            no: match (r.single, r.unsaid) {
                (true, n) => format!("{} not decided yet", count(n, "entry")),
                (false, 1) => "1 change isn't fully decided yet".to_owned(),
                (false, n) => format!("{} changes aren't fully decided yet", number(n)),
            },
            waits: false,
            to: Some(Page::Review),
        },
        Check {
            well: r.open == 0,
            yes: "No conflicts with the current world",
            no: attention(r.open),
            waits: false,
            to: Some(Page::Review),
        },
        Check {
            well: asked == 0,
            yes: "Every question is filled in",
            no: one(asked, "1 question is empty", "questions are empty"),
            waits: false,
            to: Some(Page::Review),
        },
        Check {
            well: left == 0,
            yes: "Every rejection has a reason",
            no: one(
                left,
                "1 rejection has no reason",
                "rejections have no reason",
            ),
            waits: true,
            to: Some(Page::Review),
        },
        Check {
            well: r.moved == 0,
            yes: "Every change affects the same entries as when it was sent",
            no: one(
                r.moved,
                "1 change affects different entries than it did when sent, because of your other \
                 decisions",
                "changes affect different entries than they did when sent, because of your other \
                 decisions",
            ),
            waits: true,
            to: Some(Page::Review),
        },
        wrong(
            r.faults,
            r.refused,
            "Causes problems in",
            "can still be merged",
        ),
    ];
    all.iter().for_each(|c| c.show(ui, now));
}

/// What whoever sent it gets back.
fn answer(ui: &mut Ui, now: &Now<'_>, form: &mut FormState, ready: Option<&Ready>) {
    let look = Look::of(ui);
    ui.add_space(8.0);
    draw::say(ui, "Reply to the author", theme::bold(), look.text);
    form.about("finish");
    (form.names, form.from) = (84.0, 0.0);
    let was = now.picture.work.reply();
    let mut text = was.to_owned();
    let a = Field::new("reply", "Message")
        .hint("A comment on all of it. The author reads this first, above your decisions.")
        .nothing("Optional message")
        .optional()
        .long_text(ui, form, was);
    put(&mut text, a.set, a.emptied);
    if text != was {
        now.order(Order::Reply(text), false);
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let can = ready.is_some();
        if draw::main_button(ui, "Save Review", can).clicked() && can {
            now.order(Order::Answer, false);
        }
    });
    let Some(path) = &now.sent.answered else {
        note(
            ui,
            "Saves a file with your decisions and comments. Lyceum doesn't send it: give it to \
             the author the same way you got theirs.",
        );
        return;
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (_, at) = ui.allocate_space(vec2(14.0, ROW));
        Icon::Check.paint(ui.painter(), at.center(), 12.0, look.new.ink);
        ui.add(Label::new(RichText::new(&*name).font(theme::bold()).color(look.text)).truncate())
            .on_hover_text(path.to_string_lossy());
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add_space(22.0);
        draw::weak(
            ui,
            "Decisions made after saving aren't included. Save again to add them.",
        );
        if now.sent.reveals && draw::link(ui, "Show in Folder").clicked() {
            now.wish(Wish::Reveal(path.clone()));
        }
    });
}

/// What is taken, into the world's own files.
fn write(
    ui: &mut Ui,
    now: &Now<'_>,
    ready: Option<&Ready>,
    (asked, writes): (&mut bool, &mut Writes),
    message: &mut bool,
) {
    let look = Look::of(ui);
    ui.add_space(10.0);
    let (_, line) = ui.allocate_space(vec2(ui.available_width(), 1.0));
    ui.painter().hline(
        line.x_range(),
        line.center().y,
        egui::Stroke::new(1.0, look.edge),
    );
    ui.add_space(4.0);
    draw::say(ui, "Merge into the world", theme::bold(), look.text);
    let nothing = ready.is_some_and(|r| r.things == 0 && r.unsaid == 0);
    if nothing {
        note(
            ui,
            if now.picture.is_own() {
                "Nothing to merge. You can archive this."
            } else if ready.is_some_and(|r| r.there) {
                "Nothing to merge: everything is already in the world. Archive this once the \
                 author has your review."
            } else {
                "Nothing to merge: you didn't accept anything. Archive this once the author has \
                 your review."
            },
        );
        if ui.button("Archive").clicked() {
            now.order(Order::Away, false);
        }
        return;
    }
    if now.world.home.whose == Whose::Release {
        note(ui, RELEASE);
        if ui.button("Archive").clicked() {
            now.wish(Wish::Away);
        }
        return;
    }
    note(
        ui,
        if now.picture.is_own() {
            "Merges what you accepted into the world files. You can undo it until those files \
             change again."
        } else {
            "Merges what you accepted, with your edits, into the world files, and saves the \
             review. You can undo it until those files change again. Commit them as usual, with \
             the commit message Lyceum writes for you. Your questions stay open until the author \
             sends the changes again."
        },
    );
    let can = ready.is_some_and(Ready::can);
    let refused = ready.map_or(0, |r| r.refused);
    if refused > 0 {
        warn(
            ui,
            &format!(
                "After this merge the server can't load the world: {} something that doesn't \
                 exist. Reject that change, or fix it before you build the world.",
                match refused {
                    1 => "1 entry refers to".to_owned(),
                    n => format!("{} entries refer to", number(n)),
                }
            ),
        );
    }
    if !now.picture.is_own() && now.picture.about.terms.is_none() {
        warn(
            ui,
            "This is a draft. The author hasn't agreed to the contribution terms.",
        );
    }
    if *asked {
        writes.show(ui, now);
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if !*asked {
            let words = "Merge into World…";
            if ui.add_enabled(can, egui::Button::new(words)).clicked() {
                (*asked, *message) = (true, true);
            }
            let first = match ready {
                Some(r) if r.open > 0 => "First resolve the changes that need attention.",
                Some(r) if r.unsaid > 0 => "Decide the rest first.",
                _ => return,
            };
            draw::weak(ui, first);
            return;
        }
        let words = match refused {
            0 => "Merge",
            _ => "Merge Anyway",
        };
        if draw::main_button(ui, words, can).clicked() && can {
            *asked = false;
            now.order(Order::Write { seen: true }, false);
        }
        if ui.button("Cancel").clicked() {
            *asked = false;
        }
    });
}

/// The two texts that come of it, to read and to copy.
fn texts(ui: &mut Ui, now: &Now<'_>, ready: &Ready, message: &mut bool, laid: &mut Option<Laid>) {
    let inner = ui.max_rect().shrink2(vec2(PAD * 2.0, 0.0));
    let (top, rest) = draw::cut(inner, 38.0);
    let mut top = draw::line(ui, top);
    top.spacing_mut().item_spacing.x = 4.0;
    let ways = [("Commit Message", true), ("Review", false)];
    let ways = &ways[..if now.picture.is_own() { 1 } else { 2 }];
    for &(words, which) in ways.iter().rev() {
        if draw::way(&mut top, words, *message == which).clicked() {
            *message = which;
        }
    }
    top.add_space(10.0);
    let text = if *message {
        &ready.message
    } else {
        &ready.answer
    };
    if draw::link(&mut top, "Copy").clicked() {
        now.wish(Wish::Copy(text.clone()));
        now.wish(Wish::Say("Copied".to_owned()));
    }
    let mut below = draw::area(ui, rest);
    let of = (ready.revision, *message);
    shows(&mut below, "what comes of it", of, text, laid);
}
