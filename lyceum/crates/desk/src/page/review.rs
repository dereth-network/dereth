//! What someone sent, for whoever keeps the world to look through from the top down
//! ([`super::reading`]) and to decide: to take it, to leave it or to ask, for all of a line, for a
//! thing of it or for one value. The line that is looked at is below ([`super::line`]).

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use egui::{vec2, Align, CornerRadius, Key, Layout, Modifiers, Rect, Ui};
use lyceum_annals::tell::{self, count, number};
use lyceum_annals::{Say, Verdict};
use lyceum_widgets::list::{Entry, List, ListState};
use lyceum_widgets::split::{Panes, Split};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::{menu, Chip, Icon, Mark};

use super::line::Pane;
use super::reading::{Line, Part, Reading};
use super::Page;
use crate::doer::{Order, Picture};
use crate::draw;
use crate::job::Slot;
use crate::judged::{Among, Judged, Standing};
use crate::panel::{Now, Wish};
use crate::theirs::Theirs;

/// The page of what someone sent.
#[derive(Debug, Default)]
pub(crate) struct Review {
    reading: Slot<(), Arc<Reading>>,
    /// What each change does otherwise than it was sent, in the picture with this number.
    moved: Slot<u64, Arc<BTreeMap<usize, String>>>,
    list: ListState,
    panes: Panes,
    stands: Stands,
    pane: Pane,
    /// The page was looked at: it stays where it is.
    begun: bool,
    /// The next line of which something is still to be said is gone to, once the last is.
    goes: bool,
    /// The list has the keyboard from the next frame on.
    takes: bool,
}

/// What is said of each line, worked out when it is first looked at.
#[derive(Debug, Default)]
pub(crate) struct Stands {
    revision: u64,
    of: RefCell<HashMap<usize, Standing>>,
    so_far: Option<SoFar>,
}

/// What is asked for all that nothing is said of yet.
#[derive(Clone, Copy, Debug)]
enum Rest {
    Take,
    /// That what was left in the last round is left again.
    Leave,
}

/// How far a person is with all of it.
#[derive(Clone, Debug, Default)]
struct SoFar {
    /// What is said of every thing, once for each change of it.
    whole: Standing,
    /// It in words.
    words: String,
    /// Nothing is left to decide.
    over: bool,
    /// What is to be said for what was left in the last round to be left again.
    again: Vec<(usize, Verdict)>,
}

impl Stands {
    fn follow(&mut self, judged: &Judged) {
        if self.revision != judged.revision() {
            self.revision = judged.revision();
            self.of.get_mut().clear();
            self.so_far = None;
        }
    }

    fn so_far(&mut self, reading: &Reading, judged: &Judged) -> SoFar {
        if self.so_far.is_none() {
            self.so_far = Some(self.all(reading, judged));
        }
        self.so_far.clone().unwrap_or_default()
    }

    fn all(&self, reading: &Reading, judged: &Judged) -> SoFar {
        let whole = self.of(reading, judged, 0);
        // A question of its own waits also when all of the change is taken.
        let own = |l: &usize| reading.lines[*l].parts.first().is_some_and(|p| p.own);
        let waits = (0..reading.lines.len()).filter(own);
        let waits = waits.filter(|l| self.of(reading, judged, *l).unsaid > 0);
        let waits = waits.count();
        let mut acts = Standing::default();
        let over = |n: &usize| reading.sum.is_over(*n);
        for n in (0..reading.sum.acts.len()).filter(|n| !over(n)) {
            let s = reading.standing(judged, &[Part::all(n)]);
            match s.whole() {
                Some(say) => acts.add(Some(say)),
                None if s.unsaid > 0 => acts.add(None),
                None => acts.parts += 1,
            }
        }
        let all = acts.all() + acts.parts;
        let mut words = if reading.lines[0].parts.is_empty() {
            "Nothing to decide: everything is already in the world".to_owned()
        } else if whole.unsaid == whole.all() {
            "Nothing decided yet".to_owned()
        } else if all == 1 && whole.unsaid > 0 {
            let done = number(whole.all() - whole.unsaid);
            format!(
                "{done} of {} decided: {}",
                count(whole.all(), "entry"),
                said(&whole)
            )
        } else if acts.unsaid > 0 {
            let done = number(all - acts.unsaid);
            format!("{done} of {} decided", count(all, "change"))
        } else {
            let of = if all == 1 { &whole } else { &acts };
            format!("All decided: {}", said(of))
        };
        if waits > 0 && whole.unsaid == 0 {
            let waits = match waits {
                1 => "1 conflict".to_owned(),
                n => format!("{} conflicts", number(n)),
            };
            words = format!("{words}. {waits} to resolve");
        }
        SoFar {
            over: whole.unsaid + waits == 0,
            again: reading.left_again(judged),
            whole,
            words,
        }
    }

    pub fn of(&self, reading: &Reading, judged: &Judged, line: usize) -> Standing {
        let mut of = self.of.borrow_mut();
        let make = || reading.standing(judged, &reading.lines[line].parts);
        of.entry(line).or_insert_with(make).clone()
    }
}

/// What a person can say, how it is asked for, and what has the keyboard for it.
const SAYS: [(Say, &str, Key, &str); 3] = [
    (Say::Take, "Accept", Key::A, "Include it when merging (A)"),
    (Say::Leave, "Reject", Key::R, "Keep the world as it is (R)"),
    (
        Say::Ask,
        "Ask",
        Key::Q,
        "Ask the author about it before you decide (Q)",
    ),
];

/// What a person can say of what they look through: of what is their own there is nobody to ask.
pub(crate) fn sayable(now: &Now<'_>) -> &'static [(Say, &'static str, Key, &'static str)] {
    let all = if now.picture.is_own() { 2 } else { 3 };
    &SAYS[..all]
}

/// What was said, in a word, and its look.
pub(crate) fn word(say: Say) -> (&'static str, Mark, Icon) {
    match say {
        Say::Take => ("Accepted", Mark::New, Icon::Check),
        Say::Leave => ("Rejected", Mark::Gone, Icon::Cross),
        Say::Ask => ("Asked", Mark::Ask, Icon::Ask),
    }
}

/// What is said of something, as a chip; none, when nothing is.
pub(crate) fn chip(s: &Standing) -> Option<Chip<'static>> {
    if let Some(say) = s.whole() {
        let (words, mark, icon) = word(say);
        return Some(Chip::new(words).mark(mark).shape(icon));
    }
    let all = s.all();
    if s.unsaid == all {
        return None;
    }
    if s.unsaid > 0 {
        let words = format!("{} of {} decided", number(all - s.unsaid), number(all));
        return Some(Chip::new(words).quiet());
    }
    Some(Chip::new(said(s)).quiet())
}

/// How many of several things are what: `1,510 taken, 3 left`.
pub(crate) fn said(s: &Standing) -> String {
    let each = Say::ALL.iter().zip(s.said).filter(|(_, n)| *n > 0);
    let one = |(say, n): (&Say, usize)| format!("{} {}", number(n), say.shown());
    let mut all: Vec<String> = each.map(one).collect();
    if s.parts > 0 {
        all.push(format!("{} mixed", number(s.parts)));
    }
    all.join(", ")
}

impl Review {
    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let Some(theirs) = &now.picture.theirs else {
            let mut ui = draw::area(ui, ui.max_rect().shrink2(vec2(PAD + 4.0, 10.0)));
            draw::weak(&mut ui, "Nothing to review: these are your own changes.");
            return;
        };
        let read = Arc::clone(theirs);
        (self.reading).want(now.jobs, &(), move || Arc::clone(read.reading()));
        let (top, rest) = draw::cut(ui.max_rect(), 62.0);
        let Some(reading) = self.reading.get().cloned() else {
            if !self.reading.is_broken(&()) {
                now.hands.first_comes();
            }
            head(ui, top, now, theirs, None);
            let mut ui = draw::area(ui, rest.shrink2(vec2(PAD + 4.0, 6.0)));
            draw::weak(
                &mut ui,
                if self.reading.is_broken(&()) {
                    "Can't show the review for these changes. Use All Changes to look at them one \
                     by one."
                } else {
                    "Loading the changes…"
                },
            );
            return;
        };
        self.stands.follow(now.judged);
        let moved = self.moves(now, theirs, &reading);
        self.begin(ui, &reading, now);
        let so_far = self.stands.so_far(&reading, now.judged);
        match head(ui, top, now, theirs, Some(&so_far)) {
            Some(Rest::Take) => {
                // What can't be done can't be taken.
                let work = &reading.base.work;
                let rest = reading.lines[0].parts.iter();
                let rest = rest.filter(|p| work.refused(p.act).is_none()).cloned();
                let rest: Vec<Part> = rest.collect();
                self.take(now, &reading, &rest);
            }
            Some(Rest::Leave) => {
                now.order(Order::Judge(so_far.again), false);
                self.goes = true;
            }
            None => {}
        }
        let mut below = draw::area(ui, rest);
        let Self {
            list,
            panes,
            stands,
            pane,
            takes,
            ..
        } = self;
        let mut asked = None;
        let mut keys = None;
        Split::down()
            .rest("what was sent")
            .pane("one line of it", 330.0)
            .show(&mut below, panes, |ui, name| {
                if name == "what was sent" {
                    let r = lines(ui, now, &reading, stands, &moved, (list, pane), &mut asked);
                    if std::mem::take(takes) {
                        r.request_focus();
                        ui.ctx().request_repaint();
                    }
                    now.hands.first(r.id);
                    keys = Some(r.id);
                } else {
                    let at = list.cursor().min(reading.lines.len() - 1);
                    let moved = moved.get(&at).map(String::as_str);
                    pane.show(ui, now, &reading, (at, moved), stands, &mut asked);
                }
            });
        self.keys(ui, now, &reading, keys, &mut asked);
        if let Some(asked) = asked {
            self.does(now, &reading, asked);
        }
    }

    /// What there is to tell of lines whose changes do something else by now than as they were
    /// sent, for what is decided of others. When a decision has just made it so, it is said.
    fn moves(
        &mut self,
        now: &Now<'_>,
        theirs: &Arc<Theirs>,
        reading: &Reading,
    ) -> BTreeMap<usize, String> {
        let before = self.moved.get().cloned();
        let (read, picture) = (Arc::clone(theirs), Arc::clone(now.picture));
        let job = move || Arc::new(read.moved(&picture));
        let new = (self.moved).want(now.jobs, &now.picture.revision, job);
        let Some(moved) = self.moved.get() else {
            return BTreeMap::new();
        };
        if let Some(before) = before.filter(|_| new) {
            let called = |n: &usize| {
                // A line that is of several says none of them.
                let of = |l: &&Line| l.parts[..] == [Part::all(*n)];
                let line = reading.lines.iter().skip(1).find(of);
                line.map_or_else(|| titled(now.picture, *n), |l| l.words.clone())
            };
            let new = |(n, words): &(&usize, &String)| before.get(n) != Some(*words);
            let over = before.keys().find(|n| !moved.contains_key(n));
            if let Some((n, words)) = moved.iter().find(new) {
                let words = format!("This affects another change, {}: {words}.", called(n));
                now.wish(Wish::Say(words));
            } else if let Some(n) = over {
                let words = format!("{} has its original effect again", called(n));
                now.wish(Wish::Say(words));
            }
        }
        let of = |l: &Line| {
            let own = l.parts.iter().filter(|p| **p == Part::all(p.act));
            let own = own.filter_map(|p| moved.get(&p.act).map(String::as_str));
            own.collect::<Vec<_>>().join("; ")
        };
        // Of all of it, one by one is enough.
        let all = reading.lines.iter().enumerate().skip(1);
        let all = all.map(|(at, l)| (at, of(l)));
        all.filter(|(_, words)| !words.is_empty()).collect()
    }

    /// Comes to where there is something to do: at first to all of it, and to a review that was
    /// begun to what is next; and from a line that is decided to the next that isn't.
    fn begin(&mut self, ui: &Ui, reading: &Reading, now: &Now<'_>) {
        let unsaid = |i: &usize| {
            !reading.lines[*i].parts.is_empty()
                && self.stands.of(reading, now.judged, *i).unsaid > 0
        };
        let n = reading.lines.len();
        let from = self.list.cursor().min(n - 1);
        let to = if !std::mem::replace(&mut self.begun, true) {
            // Whoever comes here goes through it with the keys.
            self.takes = !ui.ctx().text_edit_focused();
            let whole = self.stands.of(reading, now.judged, 0);
            let begun = whole.unsaid < whole.all();
            begun.then(|| (1..n).find(unsaid)).flatten()
        } else if std::mem::take(&mut self.goes) {
            // The line above that holds this one is decided when its last part is.
            (from.max(1)..n).chain(1..from).find(unsaid)
        } else {
            None
        };
        if let Some(to) = to.filter(|to| *to != from) {
            self.list.go_to(to);
            self.pane.leave();
            self.pane.looks(now, reading, to);
        }
    }

    /// What the keys ask for that are pressed in the list or in the table below it.
    fn keys(
        &mut self,
        ui: &Ui,
        now: &Now<'_>,
        reading: &Reading,
        list: Option<egui::Id>,
        asked: &mut Option<Asked>,
    ) {
        let focus = ui.memory(egui::Memory::focused);
        let here = focus.is_none() || focus == list || focus == self.pane.table();
        if !here || self.pane.is_typing() {
            return;
        }
        let press = |m: Modifiers, k: Key| ui.input_mut(|i| i.consume_key(m, k));
        for &(say, _, key, _) in sayable(now) {
            // With Shift first: without, it is the same key.
            if press(Modifiers::SHIFT, key) {
                *asked = Some(Asked::Say(say, true));
            } else if press(Modifiers::NONE, key) {
                *asked = Some(Asked::Say(say, false));
            }
        }
        if press(Modifiers::NONE, Key::Delete) {
            *asked = Some(Asked::Later);
        }
        if press(Modifiers::NONE, Key::S) {
            let at = self.list.cursor().min(reading.lines.len() - 1);
            self.pane.ten(reading, at);
            ui.ctx().request_repaint();
        }
    }

    /// Takes of `parts`, each all of a change, whatever nothing is said of; but not what was left or
    /// asked the last time it came: nobody takes that without seeing it.
    fn take(&mut self, now: &Now<'_>, reading: &Reading, parts: &[Part]) {
        let (rest, waits) = reading.rest(now.judged, parts);
        let say = reading.say(now.judged, &rest, Among::Unsaid, Say::Take, "");
        let words = if say.is_empty() {
            "Nothing accepted. You rejected or asked about all of this last time, so decide it \
             one by one."
        } else {
            "Accepted, except what you rejected or asked about last time. Decide those one by one."
        };
        if !say.is_empty() {
            now.order(Order::Judge(say), false);
        }
        if waits {
            now.wish(Wish::Say(words.to_owned()));
            self.goes = true;
        }
    }

    /// Does what was asked for the line that is looked at, or for what is chosen of it.
    fn does(&mut self, now: &Now<'_>, reading: &Reading, asked: Asked) {
        let at = self.list.cursor().min(reading.lines.len() - 1);
        let line = &reading.lines[at];
        let chosen = self.pane.chosen(reading);
        let parts: &[Part] = chosen.as_deref().unwrap_or(&line.parts);
        if parts.is_empty() {
            let why = if line.there {
                "Already in the world"
            } else {
                "Not changed"
            };
            now.wish(Wish::Say(format!("{why}. Nothing to decide.")));
            return;
        }
        let stands = reading.standing(now.judged, parts);
        match asked {
            Asked::Say(say, all) => {
                if say == Say::Take && line.refused {
                    now.wish(Wish::Say(
                        "This can't be applied to the current world. Reject it, or ask the author \
                         about it."
                            .to_owned(),
                    ));
                    return;
                }
                let among = match stands.whole() {
                    _ if all || chosen.is_some() => Among::All,
                    _ if stands.unsaid > 0 => Among::Unsaid,
                    Some(_) => Among::All,
                    None => {
                        now.wish(Wish::Say(format!(
                            "Already decided: {}. Hold Shift to change all of it.",
                            said(&stands)
                        )));
                        return;
                    }
                };
                if (at, say, among) == (0, Say::Take, Among::Unsaid) && chosen.is_none() {
                    self.take(now, reading, parts);
                    self.goes = true;
                    return;
                }
                if (say, among) == (Say::Take, Among::Unsaid) && chosen.is_none() {
                    // Some of it was left the last time: that is taken when it is said once more.
                    let (rest, waits) = reading.rest(now.judged, parts);
                    let rest = reading.say(now.judged, &rest, among, say, "");
                    if waits && !rest.is_empty() {
                        now.order(Order::Judge(rest), false);
                        now.wish(Wish::Say(
                            "Accepted, except what you rejected or asked about last time. Press A \
                             again to accept that too."
                                .to_owned(),
                        ));
                        return;
                    }
                }
                if stands.whole() != Some(say) {
                    // What was left for a reason is mostly left for the same.
                    let left = reading.standing(&reading.before.said, parts);
                    let why = (say, left.whole()) == (Say::Leave, Some(Say::Leave));
                    let why = why.then(|| reading.why(&reading.before.said, parts, say));
                    let why = why.flatten().unwrap_or_default();
                    let all = reading.say(now.judged, parts, among, say, &why);
                    now.order(Order::Judge(all), false);
                }
                match (say, chosen.is_some()) {
                    (Say::Take, true) => self.pane.next(),
                    (Say::Take, false) => self.goes = true,
                    // It is told why, or what is asked, before the next.
                    (_, _) => self.pane.word(say),
                }
            }
            Asked::Later => {
                let all = reading.unsay(now.judged, parts);
                if !all.is_empty() {
                    now.order(Order::Unjudge(all), false);
                }
            }
            Asked::Word { set, next } => {
                if let Some((say, why)) = set {
                    let all = reading.say(now.judged, parts, Among::Said(say), say, &why);
                    now.order(Order::Judge(all), false);
                }
                match (next, chosen.is_some()) {
                    (false, _) => {}
                    (true, true) => self.pane.next(),
                    (true, false) => (self.goes, self.takes) = (true, true),
                }
            }
        }
    }
}

/// Something a person asks for what they look at.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Asked {
    /// This is said of what nothing is said of yet; or (`true`) of all of it, whatever is said by
    /// now.
    Say(Say, bool),
    /// Nothing is said of it any more.
    Later,
    /// This is the word to what was decided so, when it is another; and whether they are done with
    /// it and go to the next.
    Word {
        set: Option<(Say, String)>,
        next: bool,
    },
}

/// The two lines at the top: what it is and whose, and how far the person is with it. Whether the
/// rest of it is to be taken.
fn head(
    ui: &mut Ui,
    rect: Rect,
    now: &Now<'_>,
    theirs: &Theirs,
    read: Option<&SoFar>,
) -> Option<Rest> {
    let look = Look::of(ui);
    let about = theirs.about();
    let mut rest = None;
    let (first, second) = draw::cut(rect.shrink2(vec2(PAD + 4.0, 4.0)), 28.0);
    let mut ui_first = draw::line(ui, first);
    ui_first.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let finish = || now.wish(Wish::Open(Page::Send));
        if read.is_some_and(|r| r.over) {
            if draw::main_button(ui, "Finish Review", true).clicked() {
                finish();
            }
        } else {
            if ui.button("Finish Review").clicked() {
                finish();
            }
            if read.is_some_and(|r| r.whole.unsaid > 0) {
                let words = "Accepts everything you haven't decided yet, except what you rejected \
                             or asked about last time.";
                let r = ui.button("Accept the Rest").on_hover_text(words);
                rest = r.clicked().then_some(Rest::Take);
            }
            let words = "Rejects everything you rejected last time that hasn't changed since, \
                         with the same reasons.";
            let leave = |ui: &mut Ui| ui.button("Repeat Rejections").on_hover_text(words);
            if read.is_some_and(|r| !r.again.is_empty()) && leave(ui).clicked() {
                rest = Some(Rest::Leave);
            }
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let title = match about.title.trim() {
                "" => "Untitled change set",
                title => title,
            };
            let title = egui::RichText::new(title).font(theme::title());
            let title = title.color(look.text);
            ui.add(egui::Label::new(title).selectable(false).truncate());
        });
    });
    let mut line = draw::line(ui, second);
    line.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if let Some(r) = read {
            draw::say(ui, r.words.as_str(), theme::text(), look.text);
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let words = egui::RichText::new(whose(theirs)).font(theme::text());
            let words = words.color(look.weak);
            let r = ui.add(egui::Label::new(words).selectable(false).truncate());
            if !theirs.own {
                r.on_hover_text("The name comes from the file and can't be verified.");
            }
        });
    });
    if let Some(r) = read {
        bar(ui, rect, &r.whole);
    }
    rest
}

/// Whose it is as the file says, which one, and what it was made on.
fn whose(theirs: &Theirs) -> String {
    let about = theirs.about();
    let mut all = Vec::new();
    all.push(match about.credit.trim() {
        _ if theirs.own => "Your changes from an older copy".to_owned(),
        "" => "No author given".to_owned(),
        name => format!("By {name} (not verified)"),
    });
    if about.revision > 1 {
        all.push(format!("version {}", number(about.revision as usize)));
    }
    let commit = about.commit.trim();
    if !commit.is_empty() {
        let short: String = commit.chars().take(9).collect();
        all.push(format!("based on world version {short}"));
    }
    let (have, of) = theirs.came.landed();
    if have > 0 {
        let of = count(of, "entry");
        all.push(format!("{} of {of} already in the world", number(have)));
    }
    all.join(" · ")
}

/// How far the person is, along the lower edge of `rect`.
fn bar(ui: &Ui, rect: Rect, s: &Standing) {
    let look = Look::of(ui);
    let (y, tall) = (rect.max.y - 3.0, 3.0);
    let all = Rect::from_min_size(egui::pos2(rect.min.x, y), vec2(rect.width(), tall));
    ui.painter().rect_filled(all, CornerRadius::ZERO, look.line);
    let mut x = rect.min.x;
    for (say, n) in Say::ALL.into_iter().zip(s.said) {
        #[allow(clippy::cast_precision_loss)] // a line has some thousand steps
        let wide = rect.width() * n as f32 / s.all().max(1) as f32;
        let part = Rect::from_min_size(egui::pos2(x, y), vec2(wide, tall));
        let ink = look.tone(word(say).1).ink;
        ui.painter().rect_filled(part, CornerRadius::ZERO, ink);
        x += wide;
    }
}

/// All lines as a list; where the person goes in it is what the pane below shows.
fn lines(
    ui: &mut Ui,
    now: &Now<'_>,
    reading: &Reading,
    stands: &Stands,
    moved: &BTreeMap<usize, String>,
    (list, pane): (&mut ListState, &mut Pane),
    asked: &mut Option<Asked>,
) -> egui::Response {
    // What moved is told before what it does.
    let more = |(at, words): (&usize, &String)| {
        let more = &reading.lines[*at].more;
        (*at, format!("{words}. {more}"))
    };
    let moved: BTreeMap<usize, String> = moved.iter().map(more).collect();
    let answer = List::new("what was sent", reading.lines.len())
        .two_lines()
        .icons()
        .show(ui, list, |i| {
            let l = &reading.lines[i];
            let e = Entry::new(l.words.as_str()).deep(l.deep);
            if l.head {
                return e.head();
            }
            let e = e.second(moved.get(&i).unwrap_or(&l.more).as_str());
            let e = e.icon(l.mark.map_or(Icon::Ring, Icon::of));
            let s = (!l.parts.is_empty()).then(|| stands.of(reading, now.judged, i));
            let chip = s.as_ref().and_then(chip);
            let before = l.before.as_ref().and_then(|b| b.short);
            match chip.or_else(|| before.map(|b| Chip::new(b).quiet())) {
                Some(chip) => e.chip(chip),
                None => e,
            }
        });
    let at = list.cursor().min(reading.lines.len() - 1);
    if answer.response.clicked() || answer.moved || answer.opened.is_some() {
        pane.leave();
        pane.looks(now, reading, at);
    }
    if answer.opened.is_some() {
        super::line::list(now, reading, &reading.lines[at]);
    }
    menu::on(&answer.response, |ui| {
        let s = stands.of(reading, now.judged, at);
        super::line::menu(ui, now, reading, at, &s, asked);
    });
    answer.response
}

/// What the change with the number `n` is called: its title, or what it does.
fn titled(picture: &Picture, n: usize) -> String {
    let act = picture.work.act(n);
    let title = act.map(|a| tell::said(&picture.view(), &picture.words, a));
    title.unwrap_or_default().replace('`', "")
}
