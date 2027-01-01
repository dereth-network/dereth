//! The answer of whoever keeps the world to what a person sent: what they ask, what they left and
//! why, what they took as something else, and what went in as it was. What they ask is answered
//! here, and goes with the changes when those are sent again.

use std::collections::BTreeSet;
use std::sync::Arc;

use egui::{vec2, Label, RichText, ScrollArea, Ui};
use lyceum_annals::answer::Called;
use lyceum_annals::tell::number;
use lyceum_annals::words::month;
use lyceum_annals::{Answer, ItemId, Reply, Say};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::list::{Entry, List, ListState};
use lyceum_widgets::split::{Panes, Split};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::{Chip, Icon, Mark};

use super::change::put;
use super::review::word;
use super::{Among, Page};
use crate::doer::Order;
use crate::draw;
use crate::panel::{Now, Wish};

/// So many things of a line are named one by one.
const NAMED: usize = 60;

/// The page of an answer.
#[derive(Debug, Default)]
pub(crate) struct Answered {
    /// The answer the lines are of.
    of: Option<Arc<Answer>>,
    lines: Vec<Line>,
    list: ListState,
    panes: Panes,
    form: FormState,
}

/// A line of it.
#[derive(Debug, Default)]
struct Line {
    head: bool,
    words: String,
    more: String,
    icon: Option<Icon>,
    /// The things it is about, by their names.
    things: Vec<(String, String)>,
    /// The act it is about, when it is all of it.
    act: Option<usize>,
    /// The month the things are of.
    month: String,
    field: Option<String>,
    /// The question it is, when they ask something.
    question: Option<Reply>,
}

/// The questions in `answer` when it is about the piece of work that is open, and how many of them
/// nothing is said to yet.
pub(crate) fn questions(now: &Now<'_>, answer: &Answer) -> (usize, usize) {
    if !is_own(now, answer) {
        return (0, 0);
    }
    let all = answer.questions();
    let about = &now.picture.about;
    let open = all.iter().filter(|q| about.replied(q).is_empty());
    (all.len(), open.count())
}

/// Whether `answer` is about the piece of work that is open.
fn is_own(now: &Now<'_>, answer: &Answer) -> bool {
    let own = &now.picture.about.id;
    !own.is_empty() && answer.about.id == *own
}

impl Answered {
    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let Some(answer) = now.sent.answer.clone() else {
            let mut ui = draw::area(ui, ui.max_rect().shrink2(vec2(PAD + 4.0, 10.0)));
            let words = "No review yet. When you get one, drop its file on this window.";
            let ink = Look::of(&ui).weak;
            wrapped(&mut ui, words, ink);
            return;
        };
        if !self.of.as_ref().is_some_and(|of| Arc::ptr_eq(of, &answer)) {
            self.lines = lines(now, &answer);
            self.list = ListState::default();
            // The first line below the first heading.
            self.list.go_to(1.min(self.lines.len().saturating_sub(1)));
            self.of = Some(Arc::clone(&answer));
        }
        let rect = ui.max_rect();
        let mut top = draw::area(ui, rect.shrink2(vec2(PAD + 4.0, 8.0)));
        head(&mut top, now, &answer);
        let (_, rest) = draw::cut(rect, top.min_rect().height() + 16.0);
        let mut below = draw::area(ui, rest);
        let Self {
            lines,
            list,
            panes,
            form,
            ..
        } = self;
        Split::down()
            .rest("all of the answer")
            .pane("one line of it", 240.0)
            .show(&mut below, panes, |ui, name| {
                if name == "all of the answer" {
                    let shown = List::new("the answer", lines.len())
                        .two_lines()
                        .icons()
                        .show(ui, list, |i| entry(now, &answer, &lines[i]));
                    let line = lines.get(list.cursor());
                    if let Some(l) = line.filter(|_| shown.opened.is_some()) {
                        goes(now, l, &items(now, l));
                    }
                } else if let Some(l) = lines.get(list.cursor()) {
                    one(ui, now, &answer, l, form);
                }
            });
    }
}

/// What it is an answer to, what became of all of it, and what they say to it.
fn head(ui: &mut Ui, now: &Now<'_>, answer: &Answer) {
    let look = Look::of(ui);
    ui.spacing_mut().item_spacing.y = 5.0;
    let title = match answer.about.title.trim() {
        "" => "Review of your changes".to_owned(),
        title => format!("Review of {title}"),
    };
    let title = RichText::new(title).font(theme::title()).color(look.text);
    ui.add(Label::new(title).selectable(false).truncate());
    draw::weak(ui, answer.counts().said());
    let (of, own) = (&answer.about, &now.picture.about);
    if of.id != own.id {
        let words =
            "This review is for a different change set: one that's archived, or from another \
             computer.";
        draw::say(ui, words, theme::text(), look.ask.ink);
    } else if of.revision < own.revision {
        let words = "This review is for an earlier version. You've saved a newer change file \
                     since.";
        draw::say(ui, words, theme::text(), look.ask.ink);
    }
    let text = answer.text.trim();
    if !text.is_empty() {
        ui.add_space(2.0);
        ScrollArea::vertical()
            .id_salt("what they say")
            .max_height(110.0)
            .auto_shrink([false, true])
            .show(ui, |ui| wrapped(ui, &format!("“{text}”"), look.text));
    }
    let (all, open) = questions(now, answer);
    if all == 0 {
        return;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if open > 0 {
            let words = format!("{}. Select one to answer it below.", unanswered(all, open));
            draw::say(ui, words, theme::text(), look.ask.ink);
            return;
        }
        let words = "Every question is answered. Your answers are included when you send your \
                     changes again.";
        draw::say(ui, words, theme::text(), look.text);
        if draw::link(ui, "Send for Review").clicked() {
            now.wish(Wish::Open(Page::Send));
        }
    });
}

/// That nothing is said yet to `open` of `all` questions.
pub(crate) fn unanswered(all: usize, open: usize) -> String {
    match (all, open) {
        (1, _) => "1 question needs your answer".to_owned(),
        (_, 1) => format!("1 of {} questions needs your answer", number(all)),
        _ => format!(
            "{} of {} questions need your answer",
            number(open),
            number(all)
        ),
    }
}

/// What of `answer` there is to tell, what waits for the person first.
fn lines(now: &Now<'_>, answer: &Answer) -> Vec<Line> {
    let annals = &now.world.annals;
    let when = |id: &str| {
        let at = annals.layer(id);
        at.map_or_else(|| id.to_owned(), |at| month(&annals.layers[at]))
    };
    let mut by: [Vec<Line>; 7] = Default::default();
    let place = |say: Option<Say>| match say {
        Some(Say::Ask) => 0,
        Some(Say::Leave) => 1,
        Some(Say::Take) => 2,
        None => 4,
    };
    let icon = |say: Option<Say>| say.map_or(Icon::Ring, |s| word(s).2);
    let questions = answer.questions();
    let question = |n: usize, things: Option<&Called>, field: Option<&String>| {
        let is = |q: &&Reply| {
            let same = things.map_or(q.things.is_empty(), |t| q.things.iter().eq(t.keys()));
            q.act == n && same && q.field.as_ref() == field
        };
        questions.iter().find(is).cloned()
    };
    for (n, a) in answer.acts.iter().enumerate() {
        let (what, now) = a.said();
        let what = format!("{what}, in {}", when(&a.month));
        let why = match a.why.trim() {
            "" => String::new(),
            why => format!("“{why}” "),
        };
        let now = now.map(|now| format!(". {now}")).unwrap_or_default();
        // Taken, but for some of it.
        let c = a.counts();
        let part = c.taken > 0 && c.left + c.asked + c.part + c.unsaid > 0;
        let say = a.one_say().flatten();
        let of = match a.is_there() {
            true => 3,
            false if a.is_idle() => 6,
            false if part => 5,
            false => place(say),
        };
        by[of].push(Line {
            words: a.title.replace('`', ""),
            more: format!("{why}{what}{now}"),
            icon: Some(match a.is_there() {
                true => Icon::Check,
                false if part => Icon::Ring,
                false => icon(say),
            }),
            act: Some(n),
            month: a.month.clone(),
            question: question(n, None, None),
            ..Line::default()
        });
        for o in &a.but {
            let field = match (o.called.as_str(), &o.field) {
                (_, None) => String::new(),
                ("", Some(f)) => format!(", {f}"),
                (called, _) => format!(", {called}"),
            };
            by[place(Some(o.say))].push(Line {
                words: format!("{}{field}", names(&o.things)),
                more: match o.why.trim() {
                    "" => format!("Part of: {}", a.title.replace('`', "")),
                    why => format!("“{why}”"),
                },
                icon: Some(icon(Some(o.say))),
                things: listed(&o.things),
                month: a.month.clone(),
                field: o.field.clone(),
                question: question(n, Some(&o.things), o.field.as_ref()),
                ..Line::default()
            });
        }
    }
    let otherwise = answer.otherwise.iter().map(|o| Line {
        words: names(&o.things),
        more: o.said.clone(),
        icon: Some(Icon::of(Mark::Changed)),
        things: listed(&o.things),
        month: o.month.clone(),
        field: o.field.clone(),
        ..Line::default()
    });
    let also = (!answer.also.is_empty()).then(|| Line {
        words: names(&answer.also),
        more: "The reviewer also changed these".to_owned(),
        icon: Some(Icon::of(Mark::Changed)),
        things: listed(&answer.also),
        ..Line::default()
    });
    let [asks, left, taken, there, rest, part, idle] = by;
    let mut out = Vec::new();
    for (title, all) in [
        ("Questions for you", asks),
        ("Rejected", left),
        ("Accepted with edits", otherwise.collect()),
        ("Also changed by the reviewer", also.into_iter().collect()),
        ("Partly accepted", part),
        ("Accepted", taken),
        ("Already in the world", there),
        ("No effect", idle),
        ("Not reviewed yet", rest),
    ] {
        if !all.is_empty() {
            out.push(Line {
                head: true,
                words: format!("{title} ({})", number(all.len())),
                ..Line::default()
            });
            out.extend(all);
        }
    }
    out
}

fn listed(things: &Called) -> Vec<(String, String)> {
    let all = things.iter();
    all.map(|(name, title)| (name.clone(), title.clone()))
        .collect()
}

/// The first of `things` by what a person calls them, and how many more there are.
fn names(things: &Called) -> String {
    const FEW: usize = 4;
    let all = things.iter();
    let first = all.take(FEW).map(|(name, title)| {
        if title.is_empty() {
            name.as_str()
        } else {
            title.as_str()
        }
    });
    let first = first.collect::<Vec<_>>().join(", ");
    match things.len().saturating_sub(FEW) {
        0 => first,
        more => format!("{first} and {} more", number(more)),
    }
}

fn entry<'l>(now: &Now<'_>, answer: &Answer, l: &'l Line) -> Entry<'l> {
    let e = Entry::new(l.words.as_str());
    if l.head {
        return e.head();
    }
    let mut e = e.second(l.more.as_str());
    if let Some(q) = l.question.as_ref().filter(|_| is_own(now, answer)) {
        e = e.chip(if now.picture.about.replied(q).is_empty() {
            Chip::new("Needs answer").mark(Mark::Ask)
        } else {
            Chip::new("Answered").mark(Mark::New).shape(Icon::Check)
        });
    }
    match l.icon {
        Some(icon) => e.icon(icon),
        None => e,
    }
}

/// The things `l` is about that this world has.
fn items(now: &Now<'_>, l: &Line) -> Vec<ItemId> {
    let own = now.sent.answer.as_ref().is_some_and(|a| {
        let (of, own) = (&a.about, &now.picture.about);
        (&of.id, of.revision) == (&own.id, own.revision)
    });
    if let Some(n) = l.act {
        // Of an older file nobody knows which of the changes it is now.
        let act = own.then(|| now.picture.work.items_of(n));
        return act.unwrap_or_default();
    }
    let view = now.view();
    let all = l.things.iter().filter_map(|t| view.item(&t.0));
    let all: BTreeSet<ItemId> = all.collect();
    all.into_iter().collect()
}

/// Goes to the things `l` is about: to the one, or to all of them in a list.
fn goes(now: &Now<'_>, l: &Line, items: &[ItemId]) {
    if let Some(at) = now.world.annals.layer(&l.month).filter(|at| *at != now.at) {
        now.wish(Wish::See(at));
    }
    match items {
        [] => {}
        [one] => now.wish(Wish::Choose(*one)),
        all => now.wish(Wish::Open(Page::of(Among {
            title: l.words.clone(),
            items: all.to_vec(),
            fields: l.field.iter().cloned().collect(),
            ..Among::default()
        }))),
    }
}

/// `l` in full, with every thing of it to go to; and what is said to it, when it is a question.
fn one(ui: &mut Ui, now: &Now<'_>, answer: &Answer, l: &Line, form: &mut FormState) {
    if l.head {
        return;
    }
    let look = Look::of(ui);
    let mut ui = draw::area(ui, ui.max_rect().shrink2(vec2(PAD + 4.0, 7.0)));
    ScrollArea::vertical()
        .id_salt("a line in full")
        .auto_shrink(false)
        .show(&mut ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let title = RichText::new(&l.words).font(theme::title());
            ui.add(Label::new(title.color(look.text)).wrap());
            wrapped(ui, &l.more, look.text);
            if let Some(q) = l.question.as_ref().filter(|_| is_own(now, answer)) {
                reply(ui, now, q, form);
            }
            let items = items(now, l);
            if items.len() > 1 && draw::link(ui, "Show in List").clicked() {
                goes(now, l, &items);
            }
            if l.things.is_empty() {
                if let [one] = items[..] {
                    if draw::link(ui, "Show").clicked() {
                        goes(now, l, &[one]);
                    }
                }
                return;
            }
            let view = now.view();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 4.0);
                for (name, title) in l.things.iter().take(NAMED) {
                    let words = if title.is_empty() { name } else { title };
                    match view.item(name) {
                        Some(item) => {
                            if draw::link(ui, words).on_hover_text(name).clicked() {
                                goes(now, l, &[item]);
                            }
                        }
                        None => {
                            draw::weak(ui, words);
                        }
                    }
                }
                let more = l.things.len().saturating_sub(NAMED);
                if more > 0 {
                    draw::weak(ui, format!("and {} more", number(more)));
                }
            });
        });
}

/// What the person says to the question `q`, to be typed.
fn reply(ui: &mut Ui, now: &Now<'_>, q: &Reply, form: &mut FormState) {
    let about = &now.picture.about;
    form.about(("a question", q.revision, q.act, &q.things, &q.field));
    (form.names, form.from) = (96.0, 0.0);
    let own = about.replies.iter().find(|r| r.is_to(q));
    let before = own.map(|r| r.text.clone()).unwrap_or_default();
    let a = Field::new("reply", "Your answer")
        .hint("The reviewer sees this next to the question when you send your changes again.")
        .nothing("Type your answer")
        .optional()
        .long_text(ui, form, &before);
    let mut next = before.clone();
    put(&mut next, a.set, a.emptied);
    if next != before {
        let mut about = (**about).clone();
        about.reply(q, &next);
        now.order(Order::About(Box::new(about)), false);
    }
}

fn wrapped(ui: &mut Ui, words: &str, ink: egui::Color32) {
    let words = RichText::new(words).font(theme::text()).color(ink);
    ui.add(Label::new(words).wrap().selectable(true));
}
