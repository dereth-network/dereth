//! One of the person's changes, looked at closely: what it is called and why it was done, what it
//! did and how long that holds; or something that needs an answer, and what there is to choose.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use egui::{vec2, Align, Layout, Rect, RichText, ScrollArea, Ui};
use lyceum_annals::made::made;
use lyceum_annals::tell::count;
use lyceum_annals::{Act, End, Holds, How, ItemId, NameId, Open, Read, Reason, What};
use lyceum_widgets::chip::Chip;
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::list::ListState;
use lyceum_widgets::theme::{self, Look, PAD, ROW};

use super::art;
use super::changes::{when, Of, Worked};
use super::game::news;
use super::groups::{type_of, Groups, Than};
use super::{rule, Among, Many, Page};
use crate::doer::Order;
use crate::draw;
use crate::job::Slot;
use crate::panel::{Now, Wish};

/// How a person knows what a reason says, in their words.
const HOWS: [(How, &str); 4] = [
    (How::Documented, "Documentation"),
    (How::Measured, "Measurement"),
    (How::Remembered, "Memory"),
    (How::Estimate, "Best guess"),
];

/// The room for what the fields of a change are called.
const NAMES: f32 = 184.0;
/// So many lines say how long a change holds, before the rest is one.
const LINES: usize = 4;
/// So many fields are shown first where the things of a change are listed.
const FIELDS: usize = 6;

/// What is looked at closely.
#[derive(Debug, Default)]
pub(crate) struct One {
    form: FormState,
    did: Slot<(u64, usize), Did>,
    list: ListState,
}

/// What a change did.
#[derive(Debug)]
struct Did {
    groups: Groups,
    /// How long it holds, with the things that is so of.
    holds: Vec<(String, Vec<ItemId>)>,
}

impl One {
    /// Shows `on`; `also` is all that is chosen, and `there` whether `worked` is of the picture
    /// as it is.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        worked: &Arc<Worked>,
        on: Option<Of>,
        also: &[Of],
        there: bool,
    ) {
        let Some(of) = on else { return };
        let acts: BTreeSet<usize> = also.iter().filter_map(|o| worked.act_of(*o)).collect();
        if acts.len() > 1 {
            self.several(ui, now, worked, &acts, there);
            return;
        }
        if let Some(n) = worked.act_of(of) {
            self.act(ui, now, worked, n, there);
            return;
        }
        match of {
            Of::Open(i) => asks(ui, now, worked, i, also, there),
            Of::Fault(i) => fault(ui, now, worked, i),
            Of::Act(_) | Of::Head => {}
        }
    }

    fn act(&mut self, ui: &mut Ui, now: &Now<'_>, worked: &Arc<Worked>, n: usize, there: bool) {
        // What is typed goes to the change as it is now, whatever is told of it yet.
        let Some(act) = now.picture.work.act(n) else {
            return;
        };
        let look = Look::of(ui);
        let (head, rest) = draw::cut(ui.max_rect(), 36.0);
        let mut top = draw::line(ui, head.shrink2(vec2(PAD + 4.0, 5.0)));
        let of = Of::Act(n);
        titled(&mut top, worked.title(n), |ui| {
            if !there {
                return;
            }
            if ui.button("Undo").clicked() {
                take_back(now, worked, &[of]);
            }
            for does in [Does::Again, Does::Others, Does::List] {
                if does.can(now, worked, n) && ui.button(does.words()).clicked() {
                    does.does(now, worked, n);
                }
            }
        });
        let mut rest = rest;
        if let Some(why) = now.picture.work.refused(n) {
            let (line, below) = draw::cut(rest, ROW);
            let mut line = draw::line(ui, line.shrink2(vec2(PAD + 4.0, 0.0)));
            let words = format!("Can't be applied: {why}");
            draw::say(&mut line, words, theme::text(), look.ask.ink);
            rest = below;
        }
        let wide = (rest.width() * 0.44).clamp(350.0, 520.0);
        let (left, right) = rest.split_left_right_at_x(rest.min.x + wide);
        // A line has room of its own before its name.
        let mut left = draw::area(ui, left.shrink2(vec2(4.0, 2.0)));
        ScrollArea::vertical()
            .id_salt("why")
            .auto_shrink(false)
            .show(&mut left, |ui| self.reason(ui, now, n, act));
        self.did(ui, right, now, worked, n);
    }

    /// Several changes: one reason for all of them, and what else can be done with them at once.
    fn several(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        worked: &Worked,
        acts: &BTreeSet<usize>,
        there: bool,
    ) {
        let look = Look::of(ui);
        let work = &now.picture.work;
        let all: Vec<(usize, &Act)> = (acts.iter())
            .filter_map(|n| Some((*n, work.act(*n)?)))
            .collect();
        let Some((_, first)) = all.first() else {
            return;
        };
        let (head, rest) = draw::cut(ui.max_rect(), 36.0);
        let mut top = draw::line(ui, head.shrink2(vec2(PAD + 4.0, 5.0)));
        titled(&mut top, &count(all.len(), "change"), |ui| {
            if !there {
                return;
            }
            if ui.button("Undo").clicked() {
                now.order(Order::Drop(acts.iter().copied().collect()), false);
            }
            if ui.button("Combine into One Change").clicked() {
                now.order(Order::Join(acts.iter().copied().collect()), false);
            }
        });
        let wide = (rest.width() * 0.44).clamp(350.0, 520.0);
        let (left, right) = rest.split_left_right_at_x(rest.min.x + wide);
        let mut left = draw::area(ui, left.shrink2(vec2(4.0, 2.0)));
        let form = &mut self.form;
        form.about((acts, work.acts().len()));
        (form.names, form.from) = (NAMES, 0.0);
        // What all of them say; where they differ, nothing.
        let same = |is: &dyn Fn(&Reason) -> bool| all.iter().all(|(_, a)| is(&a.why));
        let was = Reason {
            text: match same(&|w| w.text == first.why.text) {
                true => first.why.text.clone(),
                false => String::new(),
            },
            how: match same(&|w| w.how == first.why.how) {
                true => first.why.how,
                false => How::Unsaid,
            },
            links: match same(&|w| w.links == first.why.links) {
                true => first.why.links.clone(),
                false => Vec::new(),
            },
        };
        let mut why = was.clone();
        let nothing = match same(&|w| w.text.is_empty()) {
            true => "Why were these changes made?",
            false => "Multiple reasons",
        };
        let a = Field::new("why", "Reason")
            .hint("Replaces the reason of every selected change")
            .nothing(nothing)
            .optional()
            .long_text(&mut left, form, &was.text);
        let text = a.set.is_some() || a.emptied;
        put(&mut why.text, a.set, a.emptied);
        how(&mut left, form, &mut why);
        if why != was || text {
            let each = all.iter().map(|(n, act)| {
                let mut own = act.why.clone();
                if text {
                    own.text.clone_from(&why.text);
                }
                if why.how != was.how {
                    own.how = why.how;
                }
                if why.links != was.links {
                    own.links.clone_from(&why.links);
                }
                (*n, act.title.clone(), own)
            });
            now.order(Order::Explain(each.collect()), false);
        }
        // Which they are, with what each says by now.
        let mut right = draw::area(ui, right.shrink2(vec2(PAD, 4.0)));
        ScrollArea::vertical()
            .id_salt("several")
            .auto_shrink(false)
            .show(&mut right, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for (n, act) in &all {
                    let title = RichText::new(worked.title(*n)).font(theme::text());
                    ui.add(egui::Label::new(title.color(look.text)).truncate());
                    let own = act.why.text.trim();
                    if !own.is_empty() {
                        let own = RichText::new(own.replace('\n', " ")).font(theme::small());
                        ui.add(egui::Label::new(own.color(look.weak)).truncate());
                    }
                }
            });
    }

    /// What the change is called, when it is and why, all to be typed into.
    fn reason(&mut self, ui: &mut Ui, now: &Now<'_>, n: usize, act: &Act) {
        let annals = &now.world.annals;
        let all = now.picture.work.acts().len();
        let form = &mut self.form;
        form.about((n, all));
        (form.names, form.from) = (NAMES, 0.0);
        let mut title = act.title.clone();
        let mut why = act.why.clone();
        let a = Field::new("title", "Name")
            .hint("Optional. If empty, a summary of the change is shown instead.")
            .nothing("Automatic summary")
            .optional()
            .text(ui, form, &act.title);
        put(&mut title, a.set, a.emptied);
        let whole = now.picture.work.reason();
        let nothing = if whole.text.is_empty() {
            "Why was this change made?"
        } else {
            "Same as the change set"
        };
        let a = Field::new("why", "Reason")
            .hint(
                "Why this change was made. Reviewers read this first, and it's saved with the \
                   change.",
            )
            .nothing(nothing)
            .optional()
            .long_text(ui, form, &act.why.text);
        put(&mut why.text, a.set, a.emptied);
        how(ui, form, &mut why);
        if title != act.title || why != act.why {
            now.order(Order::Explain(vec![(n, title, why)]), false);
        }
        let mut other = act.clone();
        let at = annals.layer(&act.month);
        let name = |at: Option<usize>| at.map_or("", |at| now.month(at));
        let read = |text: &str| annals.layer_called(text);
        let a = Field::new("month", "Month")
            .hint("The month this change is made in. Enter another month to move it.")
            .text_as(ui, form, name(at), read);
        if let Some(to) = a.set.filter(|to| Some(*to) != at) {
            other.month.clone_from(&annals.layers[to].id);
        }
        let until = act.until.as_ref().and_then(|u| annals.layer(u));
        let mut field = Field::new("until", "Applies until")
            .hint("From this month onward, the change no longer applies.");
        // A rule of the game ends there by itself.
        if let Some((_, is)) = news(now, act).filter(|n| Some(n.0) == until) {
            field = field.from(Chip::new(format!("the game changes it to {is}")));
        }
        let a = field.nothing("Until changed again").optional().text_as(
            ui,
            form,
            name(until),
            |text| match read(text)? {
                to if Some(to) > at => Ok(to),
                _ => Err(format!("must be a month after {}", name(at))),
            },
        );
        if let Some(to) = a.set.filter(|to| Some(*to) != until) {
            other.until = Some(annals.layers[to].id.clone());
        }
        if a.emptied {
            other.until = None;
        }
        let files = annals.layers.iter().enumerate();
        let files = files.filter(|(l, layer)| layer.checkpoint && Some(*l) > at);
        if files.count() > 0 {
            let a = Field::new("stays", "Keep in reference worlds too")
                .hint(
                    "Keeps this change even where a later reference world has a different \
                       value. Reference worlds are months with complete data, flagged on the \
                       timeline.",
                )
                .yes_no(ui, form, act.stays);
            other.stays = a.set.unwrap_or(act.stays);
        }
        if other != *act {
            now.order(Order::Change(n, other), false);
        }
    }

    /// What the change did, and how long that holds.
    fn did(&mut self, ui: &mut Ui, rect: Rect, now: &Now<'_>, worked: &Arc<Worked>, n: usize) {
        let of = (worked.picture.revision, n);
        let all = Arc::clone(worked);
        if self.did.want(now.jobs, &of, move || Did::of(&all, n)) {
            self.list = ListState::default();
        }
        let Some(did) = self.did.get().filter(|_| self.did.has(&of)) else {
            return;
        };
        #[allow(clippy::cast_precision_loss)] // a handful of lines
        let tall = 18.0 * did.holds.len() as f32 + 4.0;
        let (lines, rest) = draw::cut(rect, tall);
        let mut lines = draw::area(ui, lines.shrink2(vec2(PAD, 0.0)));
        lines.spacing_mut().item_spacing.y = 2.0;
        for (words, items) in &did.holds {
            if draw::link(&mut lines, words).clicked() {
                now.wish(Wish::Open(Page::of(Among {
                    title: words.clone(),
                    items: items.clone(),
                    fields: worked.fields(n),
                    ..Among::default()
                })));
            }
        }
        let mut below = draw::area(ui, rest);
        let artwork = worked.picture.work.act(n).map(|a| art::of(now, &[a]));
        let artwork = artwork.filter(|all| !all.is_empty() && did.groups.told().next().is_none());
        if let Some(all) = artwork {
            return art::show(&mut below, now, &all);
        }
        let empty = "No effect on the world";
        (did.groups).show(&mut below, "what it did", &mut self.list, now, empty);
    }
}

/// The lines of a form that say how a reason is known, and where it can be read.
pub(crate) fn how(ui: &mut Ui, form: &mut FormState, why: &mut Reason) {
    let names = HOWS.map(|h| h.1);
    let is = HOWS.iter().position(|h| h.0 == why.how);
    let a = Field::new("how", "Source")
        .hint("How you know this. A guess is fine if it's marked as one.")
        .nothing("Not specified")
        .optional()
        .one_of(ui, form, is, &names);
    if let Some(i) = a.set {
        why.how = HOWS[i].0;
    }
    if a.emptied {
        why.how = How::Unsaid;
    }
    let a = Field::new("links", "Links")
        .hint("Web pages that support this change, separated by spaces")
        .nothing("Web addresses")
        .optional()
        .text_as(ui, form, &why.links.join(" "), |text| {
            let all: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
            let page = |l: &String| l.starts_with("https://") || l.starts_with("http://");
            match all.iter().find(|l| !page(l)) {
                Some(l) => Err(format!(
                    "{l} isn't a web address. It must start with https://"
                )),
                None => Ok(all),
            }
        });
    if let Some(all) = a.set {
        why.links = all;
    }
    if a.emptied {
        why.links.clear();
    }
}

/// What a line that can be emptied was given.
pub(crate) fn put(to: &mut String, set: Option<String>, emptied: bool) {
    if let Some(text) = set {
        *to = text;
    }
    if emptied {
        to.clear();
    }
}

/// `title`, with what can be done at the right of it.
fn titled(ui: &mut Ui, title: &str, buttons: impl FnOnce(&mut Ui)) {
    let look = Look::of(ui);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        buttons(ui);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let words = RichText::new(title).font(theme::title()).color(look.text);
            ui.add(egui::Label::new(words).selectable(false).truncate());
        });
    });
}

/// Something that needs an answer, and the answers there are.
fn asks(ui: &mut Ui, now: &Now<'_>, worked: &Worked, i: usize, also: &[Of], there: bool) {
    let Some(open) = worked.open.get(i) else {
        return;
    };
    let look = Look::of(ui);
    let picture = &worked.picture;
    let (view, words) = (picture.view(), &picture.words);
    let (title, more) = open.said(&view, words);
    let mut ui = draw::area(ui, ui.max_rect().shrink2(vec2(PAD + 4.0, 7.0)));
    ui.spacing_mut().item_spacing.y = 7.0;
    draw::say(&mut ui, title, theme::title(), look.text);
    let Open::Since { at, item, turn, .. } = open else {
        ui.add(egui::Label::new(RichText::new(more).font(theme::text()).color(look.text)).wrap());
        return;
    };
    let Some(item) = view.item(item) else { return };
    let reads = |v: &Option<toml::Value>| words.reads(&view, item, *at, &turn.field, v.as_ref());
    let first = turn.since.as_ref().map(|s| reads(&s.was));
    for (who, value) in [
        ("Original", first.unwrap_or_default()),
        ("Yours", reads(&turn.now)),
        ("Theirs", reads(&turn.was)),
    ] {
        let (_, r) = ui.allocate_space(vec2(ui.available_width(), ROW));
        let (left, right) = r.split_left_right_at_x(r.min.x + 190.0);
        draw::weak(&mut draw::line(&mut ui, left), who);
        let value = RichText::new(value).font(theme::bold()).color(look.text);
        let label = egui::Label::new(value).truncate();
        draw::line(&mut ui, right).add(label);
    }
    let all = questions(worked, also);
    let all = if all.len() > 1 {
        all
    } else {
        questions(worked, &[Of::Open(i)])
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let of = |words: &str| match all.len() {
            1 => words.to_owned(),
            n => format!("{words} (All {n})"),
        };
        if draw::main_button(ui, &of("Keep Mine"), there).clicked() {
            now.order(Order::Settle(all.clone(), true), false);
        }
        if ui.button(of("Use Theirs")).clicked() && there {
            now.order(Order::Settle(all.clone(), false), false);
        }
    });
    draw::weak(
        &mut ui,
        "“Keep Mine” replaces their value with yours. “Use Theirs” drops your change to this \
         value.",
    );
}

/// The questions among `of` that two values stand against each other in, as an answer names them.
fn questions(worked: &Worked, of: &[Of]) -> Vec<(usize, String, String)> {
    let open = of.iter().filter_map(|of| match of {
        Of::Open(i) => worked.open.get(*i),
        _ => None,
    });
    open.filter_map(|o| match o {
        Open::Since {
            act, item, turn, ..
        } => Some((*act, item.clone(), turn.field.clone())),
        _ => None,
    })
    .collect()
}

/// Things that are wrong alike since the changes.
fn fault(ui: &mut Ui, now: &Now<'_>, worked: &Worked, i: usize) {
    const SHOWN: usize = 8;
    let Some(all) = worked.faults.get(i) else {
        return;
    };
    let look = Look::of(ui);
    let picture = &worked.picture;
    let view = picture.view();
    let of = Of::Fault(i);
    let items = worked.items(of);
    let mut ui = draw::area(ui, ui.max_rect().shrink2(vec2(PAD + 4.0, 7.0)));
    ui.spacing_mut().item_spacing.y = 6.0;
    let title = match all.len() {
        1 => "These changes cause this problem".to_owned(),
        n => format!("These changes cause this problem in {}", count(n, "entry")),
    };
    draw::say(&mut ui, title, theme::title(), look.text);
    for f in all.iter().take(SHOWN) {
        let at = usize::from(f.months.first().unwrap_or(0));
        let who = lyceum_annals::tell::called(&view, &picture.words, f.item, at);
        let what = f.say(&view, picture.refs(), &picture.words);
        ui.horizontal(|ui| {
            if draw::link(ui, &who).clicked() {
                now.wish(Wish::Month(at));
                now.wish(Wish::Choose(f.item));
            }
            let text = format!("{what} ({})", when(&picture.world, &f.months));
            let text = RichText::new(text).font(theme::text()).color(look.text);
            ui.add(egui::Label::new(text).truncate());
        });
    }
    if all.len() > 1 && draw::link(&mut ui, "Show in List").clicked() {
        list(now, worked, of, &items);
    }
    draw::weak(
        &mut ui,
        "You can still send or merge the changes. Reviewers see these problems too.",
    );
}

/// Something done with one change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does {
    /// The rule is changed.
    Again,
    /// What was done to one thing is done to others.
    Others,
    /// The things it changed are listed.
    List,
}

impl Does {
    const fn words(self) -> &'static str {
        match self {
            Self::Again => "Edit",
            Self::Others => "Apply change to more…",
            Self::List => "Show in List",
        }
    }

    fn can(self, now: &Now<'_>, worked: &Worked, n: usize) -> bool {
        let what = now.picture.work.act(n).map(|a| &a.what);
        match self {
            Self::Again => matches!(what, Some(What::Rule(_))),
            Self::Others => {
                let done = now.picture.work.refused(n).is_none();
                done && matches!(what, Some(What::Set { .. }))
            }
            Self::List => worked.items(Of::Act(n)).len() > 1,
        }
    }

    fn does(self, now: &Now<'_>, worked: &Worked, n: usize) {
        match self {
            Self::Again => {
                if let Some(many) = Many::of_act(now.picture, n) {
                    go(now, n);
                    now.wish(Wish::Open(Page::Rule(many)));
                }
            }
            Self::Others => others(now, n),
            Self::List => {
                let of = Of::Act(n);
                go(now, n);
                list(now, worked, of, &worked.items(of));
            }
        }
    }
}

/// Goes to the month the change with the number `n` is in.
fn go(now: &Now<'_>, n: usize) {
    let act = now.picture.work.act(n);
    let at = act.and_then(|a| now.world.annals.layer(&a.month));
    if let Some(at) = at.filter(|at| *at != now.at) {
        now.wish(Wish::Month(at));
    }
}

/// Has what the change with the number `n` did to one thing done to others that were as that was.
pub(crate) fn others(now: &Now<'_>, n: usize) {
    if let Some(many) = rule::like(now.picture, n) {
        go(now, n);
        now.wish(Wish::Open(Page::Rule(many)));
    }
}

fn list(now: &Now<'_>, worked: &Worked, of: Of, items: &[ItemId]) {
    let (title, fields) = match of {
        Of::Act(n) => (worked.title(n).to_owned(), worked.fields(n)),
        Of::Fault(i) => {
            let all = worked.faults.get(i).into_iter().flatten();
            let view = worked.picture.view();
            let names: BTreeSet<NameId> = all.filter_map(|f| f.field).collect();
            let names = names.into_iter().map(|n| view.name(n).to_owned());
            let title = format!("{} with problems", count(items.len(), "entry"));
            (title, names.take(FIELDS).collect())
        }
        Of::Open(_) | Of::Head => return,
    };
    now.wish(Wish::Open(Page::of(Among {
        title,
        items: items.to_vec(),
        fields,
        ..Among::default()
    })));
}

/// Goes where a line leads: to the rule it is, to the things it is about.
pub(crate) fn open(now: &Now<'_>, worked: &Worked, of: Of) {
    match worked.act_of(of) {
        Some(n) => {
            let ways = [Does::Again, Does::List];
            if let Some(does) = ways.into_iter().find(|d| d.can(now, worked, n)) {
                does.does(now, worked, n);
            } else {
                go(now, n);
            }
        }
        None => match &worked.items(of)[..] {
            [] | [_] => {}
            many => list(now, worked, of, many),
        },
    }
}

/// Takes back the changes among `of`.
pub(crate) fn take_back(now: &Now<'_>, worked: &Worked, of: &[Of]) {
    let all: BTreeSet<usize> = of.iter().filter_map(|of| worked.act_of(*of)).collect();
    if !all.is_empty() {
        now.order(Order::Drop(all.into_iter().collect()), false);
    }
}

/// The lines of a menu for what is chosen.
pub(crate) fn menu(ui: &mut Ui, now: &Now<'_>, worked: &Worked, of: &[Of]) {
    let acts: BTreeSet<usize> = of.iter().filter_map(|of| worked.act_of(*of)).collect();
    let asked = questions(worked, of);
    if of.len() > 1 {
        ui.weak(match (acts.len(), asked.len()) {
            (n, 0) => count(n, "change"),
            (0, n) => count(n, "conflict"),
            _ => format!("{} selected", of.len()),
        });
    }
    if !asked.is_empty() {
        if ui.button("Keep Mine").clicked() {
            now.order(Order::Settle(asked.clone(), true), false);
        }
        if ui.button("Use Theirs").clicked() {
            now.order(Order::Settle(asked, false), false);
        }
    }
    if let [of @ Of::Fault(_)] = of {
        if worked.items(*of).len() > 1 && ui.button("Show in List").clicked() {
            open(now, worked, *of);
        }
    }
    let one = acts.first().copied().filter(|_| acts.len() == 1);
    if let Some(n) = one {
        for does in [Does::Again, Does::Others, Does::List] {
            if does.can(now, worked, n) && ui.button(does.words()).clicked() {
                does.does(now, worked, n);
            }
        }
        let act = now.picture.work.act(n);
        let at = act.and_then(|a| now.world.annals.layer(&a.month));
        if let Some(at) = at.filter(|at| *at != now.at) {
            if ui.button(format!("Go to {}", now.month(at))).clicked() {
                now.wish(Wish::Month(at));
            }
        }
        ui.separator();
    }
    if acts.len() > 1 && ui.button("Combine into One Change").clicked() {
        now.order(Order::Join(acts.iter().copied().collect()), false);
    }
    if !acts.is_empty() && ui.button("Undo").clicked() {
        take_back(now, worked, of);
    }
}

impl Worked {
    /// The fields the change with the number `n` turned, those of the most things first.
    fn fields(&self, n: usize) -> Vec<String> {
        let mut by: BTreeMap<NameId, usize> = BTreeMap::new();
        for p in self.sum.acts.get(n).into_iter().flatten() {
            // Of a thing that came or went, every one of them.
            if p.changed.there == (true, true) {
                for f in &p.changed.fields {
                    *by.entry(f.0).or_default() += 1;
                }
            }
        }
        let mut all: Vec<(NameId, usize)> = by.into_iter().collect();
        all.sort_by_key(|f| std::cmp::Reverse(f.1));
        let view = self.picture.view();
        let first = all.into_iter().take(FIELDS);
        first.map(|f| view.name(f.0).to_owned()).collect()
    }
}

impl Did {
    fn of(worked: &Worked, n: usize) -> Self {
        let picture = &worked.picture;
        let view = picture.view();
        let of = view.name_id("type");
        let parts = worked.sum.acts.get(n).into_iter().flatten();
        let all = parts.map(|p| (p.changed.clone(), type_of(&view, &p.changed, of)));
        let act = picture.work.act(n);
        let at = act.and_then(|a| view.annals.layer(&a.month));
        let made = act
            .zip(at)
            .map(|(act, at)| made(&view, picture.refs(), &act.what, at));
        let (at, made) = (at.unwrap_or(0), made.unwrap_or_default());
        Self {
            groups: Groups::new(picture, at, Than::Without, all.collect(), made),
            holds: lines(worked, &worked.sum.holds(Some(n)), at),
        }
    }
}

/// How long something holds, a line for each end of it, with the things that is so of.
/// Of one made at the last of the months (`at`) it's only told which they are.
fn lines(worked: &Worked, holds: &Holds, at: usize) -> Vec<(String, Vec<ItemId>)> {
    let months = &worked.picture.world.months;
    if let Some(items) = holds
        .until
        .get(&End::Never)
        .filter(|_| at + 1 == months.len())
    {
        let words = count(items.len(), "entry");
        return vec![(words, items.iter().copied().collect())];
    }
    let said = holds.said(|l| months.get(l).map_or_else(String::new, |m| m.name.clone()));
    // Every end is told, and of the months it was carried into the first few.
    let first = match said.len() {
        n if n <= LINES + 1 => n,
        _ => holds.until.len().max(LINES),
    };
    let (told, rest) = said.split_at(first.min(said.len()));
    let mut out: Vec<(String, Vec<ItemId>)> = (told.iter())
        .map(|(words, items)| (words.clone(), items.iter().copied().collect()))
        .collect();
    if !rest.is_empty() {
        let months = count(rest.len(), "more later month");
        let items: BTreeSet<ItemId> = rest.iter().flat_map(|r| &r.1).copied().collect();
        let words = format!("{} also changed in {months}", count(items.len(), "entry"));
        out.push((words, items.into_iter().collect()));
    }
    out
}
