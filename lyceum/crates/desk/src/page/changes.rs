//! The person's changes: what needs an answer, what is worth a look, and then each of them, month
//! by month. Below is the one that is looked at ([`super::change`]).

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::{Align, Key, Layout, Modifiers, Ui};
use lyceum_annals::records::missing_since;
use lyceum_annals::repository::Whose;
use lyceum_annals::tell::{and_files, called, count, files_of, number, said};
use lyceum_annals::words::month;
use lyceum_annals::{End, Fault, Holds, ItemId, Months, Open, Sum, What};
use lyceum_dats::Index;
use lyceum_widgets::list::{Entry, List, ListState};
use lyceum_widgets::split::{Panes, Split};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::{menu, Icon, Mark};

use super::change::{self, One};
use super::{Are, Page};
use crate::doer::Picture;
use crate::draw;
use crate::files::had;
use crate::job::Slot;
use crate::panel::{Now, Wish};
use crate::world::World;

/// So many lines tell of what is worth a look, before the rest of it is one.
const MOST: usize = 40;

/// What the changes of a picture come to, and the lines that tell it.
#[derive(Debug)]
pub(crate) struct Worked {
    pub picture: Arc<Picture>,
    pub sum: Sum,
    pub open: Vec<Open>,
    /// What the changes make wrong; things that are wrong alike are together.
    pub faults: Vec<Vec<Fault>>,
    lines: Vec<Line>,
}

/// What a line is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    /// The lines below it.
    Head,
    /// Something that needs an answer, by its place.
    Open(usize),
    /// Things that are wrong alike, by their place.
    Fault(usize),
    /// The change with this number.
    Act(usize),
}

#[derive(Debug)]
struct Line {
    of: Of,
    words: String,
    more: String,
    mark: Option<Mark>,
    note: &'static str,
}

/// The page of a person's changes.
#[derive(Debug, Default)]
pub(crate) struct Changes {
    /// By the changes, and by how much is known of the client's files.
    worked: Slot<Known, Arc<Worked>>,
    list: ListState,
    panes: Panes,
    /// What is looked at.
    on: Option<Of>,
    one: One,
    /// The first that is so is to be looked at, once they are worked out.
    begins: Option<Are>,
}

/// The picture that was worked in, and the version of what is known of the files.
type Known = (u64, Option<(usize, usize)>);

impl Changes {
    /// Them at the first that is so.
    pub fn at(are: Are) -> Self {
        Self {
            begins: Some(are),
            ..Self::default()
        }
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let (picture, files) = (Arc::clone(now.picture), now.files.index(now));
        let key = (picture.revision, files.as_ref().map(|f| f.version()));
        let new = (self.worked).want(now.jobs, &key, move || {
            Arc::new(Worked::of(&picture, files.as_deref()))
        });
        let worked = self.worked.get().cloned();
        if let (true, Some(w)) = (new, &worked) {
            self.stay(w);
        }
        let (head, rest) = draw::cut(ui.max_rect(), 46.0);
        let mut top = draw::line(ui, head.shrink2(egui::vec2(PAD + 4.0, 5.0)));
        self::head(&mut top, now, worked.as_deref());
        let mut below = draw::area(ui, rest);
        let Some(worked) = worked else { return };
        if worked.lines.is_empty() {
            let none = List::new("no changes", 0).empty(
                "No changes yet. Select something in a \
                                                         list or on the map, then edit its \
                                                         fields on the right.",
            );
            none.show(&mut below, &mut self.list, |_| Entry::new(""));
            return;
        }
        // What is told of a picture that is no more is only looked at.
        let there = worked.picture.revision == now.picture.revision;
        let Self {
            list,
            panes,
            on,
            one,
            ..
        } = self;
        Split::down()
            .rest("all changes")
            .pane("one change", 330.0)
            .show(&mut below, panes, |ui, name| match name {
                "all changes" => worked.show(ui, now, list, on, there),
                _ => {
                    let also = chosen(&worked, list);
                    one.show(ui, now, &worked, *on, &also, there);
                }
            });
    }

    /// Keeps to what was looked at, as far as it is still there; else to what is where it was.
    fn stay(&mut self, worked: &Worked) {
        let lines = &worked.lines;
        if let Some(are) = self.begins.take() {
            let first = lines.iter().find(|l| l.is(are));
            self.on = first.map(|l| l.of).or(self.on);
        }
        let is = |l: &Line| Some(l.of) == self.on;
        let from = self.list.cursor().min(lines.len());
        let any = |l: &Line| l.of != Of::Head;
        let next = || Some(from + lines[from..].iter().position(any)?);
        let last = || lines.iter().rposition(any);
        let at = lines.iter().position(is).or_else(next).or_else(last);
        self.on = at.map(|at| lines[at].of);
        if let Some(at) = at.filter(|at| *at != self.list.cursor()) {
            self.list.go_to(at);
        }
    }
}

/// The line at the top: how much there is.
fn head(ui: &mut Ui, now: &Now<'_>, worked: Option<&Worked>) {
    let look = Look::of(ui);
    ui.spacing_mut().item_spacing.x = 10.0;
    let title = now.picture.about.title.trim();
    let title = match (title, &now.picture.theirs) {
        ("", None) => "Your Changes",
        ("", Some(theirs)) if theirs.own => "All Changes",
        ("", Some(_)) => "Untitled change set",
        (title, _) => title,
    };
    draw::say(ui, title, theme::title(), look.text);
    let n = now.picture.work.acts().len();
    let words = match (n, worked) {
        (0, _) => "Lists all of your content changes".to_owned(),
        (n, None) => count(n, "change"),
        (n, Some(w)) => {
            let things = and_files(w.sum.things().len(), files_of(&now.picture.work));
            format!("{} to {things}", count(n, "change"))
        }
    };
    draw::weak(ui, words);
    let asks = worked.map_or(0, |w| w.open.len());
    if asks > 0 {
        let words = if asks == 1 {
            "1 needs attention".to_owned()
        } else {
            format!("{} need attention", number(asks))
        };
        draw::say(ui, words, theme::text(), look.ask.ink);
    }
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        // On a world of one's own it is Save that the window's top has.
        let send = "Send for Review";
        let send = match now.world.home.whose {
            Whose::Own => draw::quiet_button(ui, send, n > 0),
            _ => draw::main_button(ui, send, n > 0),
        };
        if send.clicked() && n > 0 {
            now.wish(Wish::Open(Page::Send));
        }
    });
}

/// What is chosen in the list, but for the headings.
fn chosen(worked: &Worked, list: &ListState) -> Vec<Of> {
    let rows = list.chosen().into_iter().flat_map(|(a, b)| a..=b);
    let of = rows.filter_map(|r| worked.lines.get(r)).map(|l| l.of);
    of.filter(|of| *of != Of::Head).collect()
}

impl Worked {
    fn of(picture: &Arc<Picture>, files: Option<&Index>) -> Self {
        let (view, work) = (picture.view(), &picture.work);
        let (world, words) = (&picture.world, &picture.words);
        let sum = picture.sum().clone();
        let open = sum.open(&view, work);
        let items = view.draft.items();
        let mut wrong = picture.faults().to_vec();
        if let Some(files) = files {
            let own = picture.art();
            wrong.extend(missing_since(&view, &items, &|f, v| had(files, own, f, v)));
        }
        // What no server can be made with comes before the rest.
        let (refused, wrong) = wrong.into_iter().partition(|f| f.is_refused(&world.annals));
        let mut faults = few(Fault::alike(refused));
        let refused = faults.len();
        faults.extend(few(Fault::alike(wrong)));
        let mut lines = Vec::new();
        let mut put = |title: &str, all: Vec<Line>| {
            if !all.is_empty() {
                lines.push(Line::head(title, all.len()));
                lines.extend(all);
            }
        };
        let asks = open.iter().enumerate().map(|(i, o)| {
            let (mut title, mut more) = o.said(&view, words);
            if let (Open::Refused { why, .. }, Some(act)) = (o, o.act().and_then(|n| work.act(n))) {
                title = said(&view, words, act).replace('`', "");
                more = format!("Can't be applied: {why}");
            }
            Line::new(Of::Open(i), title, more, Some(Mark::Ask))
        });
        put("Needs attention", asks.collect());
        let looks = (faults.iter().enumerate()).map(|(i, all)| {
            let first = &all[0];
            let at = usize::from(first.months.first().unwrap_or(0));
            let who = match all.len() {
                1 => called(&view, words, first.item, at),
                n => count(n, "entry"),
            };
            let what = draw::capital(&first.say(&view, picture.refs(), words));
            let when = when(world, &first.months);
            Line::new(
                Of::Fault(i),
                who,
                format!("{what} ({when})"),
                Some(Mark::Ask),
            )
        });
        let mut looks: Vec<Line> = looks.collect();
        let rest = looks.split_off(refused);
        put("Errors that stop the server from loading", looks);
        put("Warnings", rest);
        let mut months: BTreeMap<(usize, &str), Vec<Line>> = BTreeMap::new();
        for (n, act) in work.acts().enumerate() {
            let at = world.annals.layer(&act.month);
            let of = (at.unwrap_or(usize::MAX), act.month.as_str());
            let title = said(&view, words, act).replace('`', "");
            let line = if let Some(why) = work.refused(n) {
                Line::new(
                    Of::Act(n),
                    title,
                    format!("Can't be applied: {why}"),
                    Some(Mark::Ask),
                )
            } else {
                let (items, files) = (work.items_of(n).len(), act.what.paths().len());
                let things = and_files(items, files);
                // Artwork is there from its month on, whoever uses it.
                let holds = (items > 0 || files == 0)
                    .then(|| holding(world, &sum.holds(Some(n)), of.0))
                    .flatten();
                let more = match holds {
                    Some(holds) => format!("{things} · {holds}"),
                    None => things,
                };
                Line::new(Of::Act(n), title, more, mark(&act.what))
            };
            let why = [&act.why, &work.reason()]
                .iter()
                .any(|r| !r.text.trim().is_empty() || !r.links.is_empty());
            let note = if why { "" } else { "needs a reason" };
            months.entry(of).or_default().push(Line { note, ..line });
        }
        for ((at, id), all) in months {
            let month = world.months.get(at).map_or(id, |m| &m.name);
            put(month, all);
        }
        Self {
            picture: Arc::clone(picture),
            sum,
            open,
            faults,
            lines,
        }
    }

    /// What a line says of the change with the number `n`.
    pub fn title(&self, n: usize) -> &str {
        let line = self.lines.iter().find(|l| l.of == Of::Act(n));
        line.map_or("", |l| &l.words)
    }

    /// The things something is about.
    pub fn items(&self, of: Of) -> Vec<ItemId> {
        let mut out: Vec<ItemId> = match of {
            Of::Head => Vec::new(),
            Of::Act(n) => {
                let parts = self.sum.acts.get(n).into_iter().flatten();
                parts.map(|p| p.changed.item).collect()
            }
            Of::Open(i) => match self.open.get(i) {
                Some(Open::Refused { act, .. }) => return self.items(Of::Act(*act)),
                Some(Open::Since { item, .. }) => {
                    self.picture.view().item(item).into_iter().collect()
                }
                Some(Open::Wrong { .. }) | None => Vec::new(),
            },
            Of::Fault(i) => {
                let all = self.faults.get(i).into_iter().flatten();
                all.map(|f| f.item).collect()
            }
        };
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The change `of` is, or is about.
    pub fn act_of(&self, of: Of) -> Option<usize> {
        match of {
            Of::Act(n) => Some(n),
            Of::Open(i) => match self.open.get(i)? {
                Open::Refused { act, .. } => Some(*act),
                Open::Since { .. } | Open::Wrong { .. } => None,
            },
            Of::Head | Of::Fault(_) => None,
        }
    }

    /// All of it as a list. What is looked at goes to `on`.
    fn show(
        &self,
        ui: &mut Ui,
        now: &Now<'_>,
        list: &mut ListState,
        on: &mut Option<Of>,
        there: bool,
    ) {
        let answer = List::new("changes", self.lines.len())
            .two_lines()
            .icons()
            .many()
            .show(ui, list, |i| self.lines[i].entry());
        now.hands.first(answer.response.id);
        let of = self.lines.get(list.cursor()).map_or(Of::Head, |l| l.of);
        // Where the keys come to, what is chosen is shown.
        let went = answer.moved || now.hands.came(&answer.response);
        if went || answer.response.clicked() || answer.opened.is_some() {
            if of != Of::Head {
                *on = Some(of);
            }
            // What is about one thing shows it; the rest is told below.
            if let ([one], true) = (&self.items(of)[..], there) {
                now.wish(Wish::Choose(*one));
            }
        }
        if !there {
            return;
        }
        if answer.opened.is_some() {
            change::open(now, self, of);
        }
        let picked = chosen(self, list);
        menu::on(&answer.response, |ui| change::menu(ui, now, self, &picked));
        let delete = |i: &mut egui::InputState| i.consume_key(Modifiers::NONE, Key::Delete);
        if answer.response.has_focus() && ui.input_mut(delete) {
            change::take_back(now, self, &picked);
        }
    }
}

impl Line {
    fn new(of: Of, words: String, more: String, mark: Option<Mark>) -> Self {
        Self {
            of,
            words,
            more,
            mark,
            note: "",
        }
    }

    fn head(words: &str, n: usize) -> Self {
        let words = format!("{words} ({})", number(n));
        Self::new(Of::Head, words, String::new(), None)
    }

    fn is(&self, are: Are) -> bool {
        match (are, self.of) {
            (Are::Open, Of::Open(_)) | (Are::Wrong, Of::Fault(_)) => true,
            (Are::Unsaid, Of::Act(_)) => !self.note.is_empty(),
            _ => false,
        }
    }

    fn entry(&self) -> Entry<'_> {
        let e = Entry::new(self.words.as_str()).second(self.more.as_str());
        let e = match self.mark {
            Some(m) => e.icon(Icon::of(m)),
            None if self.of == Of::Head => return e.head(),
            None => e.icon(Icon::Ring),
        };
        if self.note.is_empty() {
            e
        } else {
            e.note(self.note)
        }
    }
}

/// The first of `all`, and those after them as one.
pub(crate) fn few(mut all: Vec<Vec<Fault>>) -> Vec<Vec<Fault>> {
    if all.len() > MOST {
        let rest = all.split_off(MOST - 1);
        all.push(rest.into_iter().flatten().collect());
    }
    all
}

/// The months something is so: `from May 2003 on`.
pub(crate) fn when(world: &World, months: &Months) -> String {
    let layers = &world.annals.layers;
    months.said(layers.len(), |at| month(&layers[at]))
}

/// How long something done at the month `at` holds, in a few words. Of what nothing ends there is
/// nothing to say in the last month.
fn holding(world: &World, holds: &Holds, at: usize) -> Option<String> {
    let name = |at: usize| world.months.get(at).map_or("", |m| m.name.as_str());
    let end = |end: End| match end {
        End::Never => "in all later months".to_owned(),
        End::Later(l) => format!("until {}", name(l)),
        End::File(l) => format!("until the {} reference world", name(l)),
        End::Gone(l) => format!("until {}, when it's removed", name(l)),
        End::Same(l) => format!("until {}, which already has the same value", name(l)),
        End::Own(l) => format!("until {}, when this change ends", name(l)),
    };
    let mut ends: Vec<(End, usize)> = holds.until.iter().map(|(e, i)| (*e, i.len())).collect();
    ends.sort_by_key(|e| std::cmp::Reverse(e.1));
    let mut out = match ends[..] {
        [] => return Some("no effect".to_owned()),
        [(End::Never, _)] if at + 1 == world.months.len() => return None,
        [(only, _)] => format!("applies {}", end(only)),
        [(first, n), .., _] => {
            let rest: usize = ends[1..].iter().map(|e| e.1).sum();
            let rest = match ends[1..] {
                [(second, m)] => format!("{} {}", number(m), end(second)),
                _ => format!("{} for other periods", number(rest)),
            };
            format!("{} affected {}, {rest}", number(n), end(first))
        }
    };
    let later = holds.carried.len();
    if later > 0 {
        out = format!("{out} · also applied to {}", count(later, "later month"));
    }
    Some(out)
}

/// The mark of what an act does, when it is one sort of thing.
pub(crate) fn mark(what: &What) -> Option<Mark> {
    match what {
        What::Set { .. } | What::Rule(_) => Some(Mark::Changed),
        What::Make { .. } | What::Bring { .. } => Some(Mark::New),
        What::TakeOut { .. } | What::File { now: None, .. } => Some(Mark::Gone),
        What::File { was: None, .. } => Some(Mark::New),
        What::File { .. } => Some(Mark::Changed),
        What::Several(all) => {
            let mut all = all.iter().map(mark);
            let first = all.next()?;
            all.all(|m| m == first).then_some(first)?
        }
        What::PutBack { .. } | What::Hold { .. } | What::Yield { .. } => None,
    }
}
