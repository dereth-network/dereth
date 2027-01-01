//! The thing at the right: everything it says in the month being worked in, where each of it is
//! from and how long it holds, and all of it to be typed into.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use egui::{
    vec2, Align, CollapsingHeader, Frame, Layout, Margin, Response, RichText, ScrollArea, Stroke,
    StrokeKind, Ui,
};
use lyceum_annals::tell::{count, number};
use lyceum_annals::timeline::{Moment, Seen};
use lyceum_annals::words::Spot;
use lyceum_annals::{Act, ItemId, NameId, Read, Val, ValueId, What};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::palette::Command;
use lyceum_widgets::theme::{self, Look, PAD, ROW};
use lyceum_widgets::{menu, Chip, Mark};

use super::along;
use super::also::also;
use super::groups::{grouped, within, Grouped};
use super::story;
use super::sums::{Sums, ROOM};
use crate::doer::Order;
use crate::draw;
use crate::files::Missing;
use crate::hands::Part;
use crate::icons::{is_picture, Looks, ICON};
use crate::job::Slot;
use crate::lists::{is_list, is_nested, is_told, page, Lines};
use crate::offers::of_value;
use crate::page::life::changes;
use crate::page::{borrow, look, model, roll, For, Life, Looked, Page};
use crate::panel::{Now, Wish};
use crate::pick::Pick;
use crate::shape::pane;
use crate::span::Span;
use crate::thing::{number_of, value, Story, Thing};
use crate::typed::{about, Held, How};
use crate::verbs;

/// The group of the lists that say something by themselves.
const WITHIN: &str = "Lists";
/// The group only shops have fields in.
const SHOP: &str = "Vendor";

/// The form of the chosen thing.
#[derive(Debug, Default)]
pub(crate) struct Form {
    state: FormState,
    laid: Option<Laid>,
    used: Slot<(ItemId, u64, usize), usize>,
    along: along::Offer,
    story: story::Story,
    /// Its life as a line, of the thing that is laid out.
    span: Span,
    /// Only what the month changed of a thing is shown.
    only: bool,
    /// A field the thing hasn't, and the person wants to give it.
    adding: Option<(ItemId, String)>,
    /// The line the keys go to, when they come to the form.
    goes: Option<Goes>,
    /// The line of which thing had them last.
    last: Option<(ItemId, String)>,
    /// The lists the thing has, by their fields; and which thing that is.
    lists: (Option<ItemId>, HashMap<String, Lines>),
    /// What it names that the client's files haven't got.
    missing: Missing,
    /// What its numbers come to in the game.
    sums: Sums,
}

/// Where in the form the keys go.
#[derive(Debug, PartialEq, Eq)]
enum Goes {
    /// To the thing's name.
    Name,
    /// To this field.
    Field(String),
}

/// What a form shows of a thing, worked out when the thing or the picture is another.
#[derive(Debug)]
struct Laid {
    of: (ItemId, u64, usize),
    groups: Vec<(String, Vec<Line>)>,
    /// How many of its lines the month changed.
    changed: usize,
    /// The person's changes to it in the month.
    acts: Vec<usize>,
}

/// A field as the form shows it.
#[derive(Debug)]
pub(crate) struct Line {
    field: String,
    title: String,
    held: Held,
    /// Whether it is a list, with lines of its own.
    is_list: bool,
    from: String,
    /// What it was before the month, as a person reads it, and as a value.
    was: Option<(String, Option<toml::Value>)>,
    /// Until when it is so, and what it is then: all in one for a field, whose words are few.
    until: Option<(String, String)>,
    yours: bool,
    /// Whether the thing hasn't got the field any more.
    lost: bool,
    /// Whether it tells the thing from others: then it is what it is.
    key: bool,
}

impl Line {
    /// The field it is of, by its whole name.
    pub fn field(&self) -> &str {
        &self.field
    }

    /// Whether the month made it what it is, or took it away.
    fn is_changed(&self) -> bool {
        self.was.is_some() || self.yours || self.lost
    }
}

impl Laid {
    fn lines(&self) -> impl Iterator<Item = &Line> + Clone {
        self.groups.iter().flat_map(|g| &g.1)
    }
}

impl Form {
    /// Shows a line for the field `field` of `item`, which hasn't it.
    pub fn add(&mut self, item: ItemId, field: String) {
        self.goes = Some(Goes::Field(field.clone()));
        self.adding = Some((item, field));
    }

    /// The fields `thing` can be given, and those it has: to choose the one that is typed next.
    pub fn fields(now: &Now<'_>, thing: &Thing) -> Pick {
        fields_to_add(now, thing)
    }

    /// The keys go to the name of `item`, which was just made.
    pub fn begin(&mut self, item: ItemId) {
        (self.goes, self.last) = (Some(Goes::Name), None);
        self.adding.take_if(|a| a.0 != item);
    }

    /// The field of `thing` whose line the keys come to, when they are on their way.
    fn comes(&mut self, now: &Now<'_>, thing: &Thing) -> Option<String> {
        if !now.hands.go_to(Part::Thing) {
            return None;
        }
        now.hands.are_there();
        let last = self.last.take().filter(|l| l.0 == thing.item);
        let goes = self.goes.take();
        let goes = goes.or(last.map(|l| Goes::Field(l.1)));
        let adding = self.adding.as_ref().filter(|a| a.0 == thing.item);
        let laid = self.laid.as_ref()?;
        let mut lines = laid.lines().filter(|l| !l.is_list);
        if let Some(Goes::Field(field)) = goes {
            let there = lines.clone().any(|l| l.field == field);
            if there || adding.is_some_and(|a| a.1 == field) {
                return Some(field);
            }
            if now.waits {
                // It was just given.
                self.goes = Some(Goes::Field(field));
                now.hands.go(Part::Thing);
                return None;
            }
        }
        let name = now.schema().names_by(thing.kind);
        let named = lines.clone().find(|l| Some(l.field.as_str()) == name);
        let to = match (named, name) {
            (Some(line), _) => line,
            // It has none yet.
            (None, Some(name)) if thing.can_edit() => {
                self.adding = Some((thing.item, name.to_owned()));
                return Some(name.to_owned());
            }
            _ => lines.find(|l| !l.key)?,
        };
        Some(to.field.clone())
    }

    /// Something is typed here that isn't one of the changes yet, or can't be.
    pub fn is_typing(&self) -> bool {
        self.state.is_typing()
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let rect = ui.max_rect();
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::ZERO, Look::of(ui).panel);
        let Some(thing) = now.thing.and_then(|i| now.look(i)) else {
            self.story.show(ui, now);
            return;
        };
        let of = (thing.item, now.picture.revision, now.at);
        if self.laid.as_ref().is_none_or(|l| l.of != of) {
            let work = &now.picture.work;
            let by = |m: &Moment| {
                let at = usize::from(m.layer);
                let names = m.turns.iter().map(|t| Some(t.0)).chain([None]);
                let acts = names.filter_map(|n| work.act_of(thing.item, at, n));
                acts.collect::<BTreeSet<usize>>()
            };
            let moments = thing.life.moments(None);
            let here = moments.iter().filter(|m| usize::from(m.layer) == now.at);
            let groups = lay(now, &thing);
            let lines = groups.iter().flat_map(|g: &(String, Vec<Line>)| &g.1);
            self.laid = Some(Laid {
                of,
                changed: lines.filter(|l| l.is_changed()).count(),
                acts: here.flat_map(by).collect(),
                groups,
            });
            self.span = Span::of(&moments, |m| !by(m).is_empty());
        }
        self.sums.read(now, &thing);
        about(&mut self.state, now, (thing.item, now.at));
        let comes = self.comes(now, &thing);
        let comes = comes.as_deref();
        let mut inner = draw::area(ui, rect.shrink2(vec2(6.0, 8.0)));
        let title = self.head(&mut inner, now, &thing);
        pane::show(&mut inner, now, &thing);
        let Some(laid) = &self.laid else { return };
        why(&mut inner, &mut self.state, now, &laid.acts);
        // Of one that is new all of it is.
        let some = thing.seen == Seen::Changed && laid.changed > 0;
        if some {
            let words = match self.only {
                true => "Show All Fields".to_owned(),
                false => format!("Show Changed Fields ({})", number(laid.changed)),
            };
            inner.horizontal(|ui| {
                ui.add_space(PAD);
                if draw::link(ui, &words).clicked() {
                    self.only = !self.only;
                }
            });
            inner.add_space(4.0);
        }
        let to = |l: &Line| comes == Some(l.field.as_str());
        if comes.is_some_and(|_| !laid.lines().any(|l| to(l) && l.is_changed())) {
            self.only = false;
        }
        let only = self.only && some;
        if self.lists.0.replace(thing.item) != Some(thing.item) {
            self.lists.1.clear();
        }
        let (state, lists, sums) = (&mut self.state, &mut self.lists.1, &self.sums);
        let mut put: Vec<(String, Option<toml::Value>)> = Vec::new();
        let mut here = None;
        let is_there = |f: &str| value(&now.view(), &thing.state, f).is_some();
        self.adding.take_if(|a| a.0 == thing.item && is_there(&a.1));
        if let Some((_, field)) = self.adding.as_ref().filter(|a| a.0 == thing.item) {
            let l = lay_new(now, &thing, field);
            let given = match l.held.how {
                // A field that says yes or no is given to say yes.
                How::YesNo(_) => Some(Some(toml::Value::Boolean(true))),
                _ if l.is_list => {
                    let new = !lists.contains_key(field);
                    list(&mut inner, lists, now, &thing, &l);
                    if let Some(l) = lists.get_mut(field).filter(|_| new) {
                        // It has nothing in it yet: that is what is typed next.
                        l.add();
                    }
                    None
                }
                // What it reads is typed next.
                _ => {
                    let at = (&mut here, to(&l));
                    line(&mut inner, state, now, (&thing, &l), at)
                }
            };
            if let Some(v) = given {
                put.push((field.clone(), v));
                self.goes = Some(Goes::Field(field.clone()));
                now.hands.go(Part::Thing);
                self.adding = None;
            }
            inner.add_space(6.0);
        }
        ScrollArea::vertical()
            .id_salt(("form", thing.item))
            .auto_shrink(false)
            .show(&mut inner, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                for (title, lines) in &laid.groups {
                    let lines = lines.iter().filter(|l| !only || l.is_changed());
                    let mut lines = lines.peekable();
                    if lines.peek().is_none() {
                        continue;
                    }
                    // The one the keys go to is opened.
                    let open = comes.is_some_and(|_| lines.clone().any(to));
                    let r = CollapsingHeader::new(RichText::new(title).font(theme::bold()))
                        .id_salt(title)
                        .default_open(true)
                        .open(open.then_some(true))
                        .show_unindented(ui, |ui| {
                            for l in lines {
                                if l.is_list {
                                    if let Some(v) = list(ui, lists, now, &thing, l) {
                                        put.push((l.field.clone(), v));
                                    }
                                    continue;
                                }
                                let at = (&mut here, to(l));
                                let line = summed(ui, state, now, (&thing, l), at, sums);
                                if let Some(v) = line {
                                    put.push((l.field.clone(), v));
                                }
                            }
                        });
                    if r.header_response.has_focus() {
                        // Enter folds it: it is seen that the keys are there.
                        let edge = Stroke::new(1.0, Look::of(ui).accent);
                        let (at, round) = (r.header_response.rect, theme::ROUND);
                        ui.painter()
                            .rect_stroke(at, round, edge, StrokeKind::Inside);
                    }
                    ui.add_space(4.0);
                }
            });
        if let Some(field) = here {
            self.last = Some((thing.item, field));
        }
        // Its lists had their chance: the keys ask for their menus first.
        let keys = now.hands.at() == Part::Thing;
        menu::on_with(&title, keys, |ui| verbs::menu(ui, now, &[thing.item]));
        let picture = now.picture;
        let fields: Vec<_> = put
            .into_iter()
            .filter_map(|(f, v)| picture.turn(&thing, &f, v))
            .collect();
        if !fields.is_empty() {
            let item = thing.own.clone();
            now.act(What::Set { item, fields }, false);
        }
    }

    /// The top of the form: what the thing is. Answers its title.
    fn head(&mut self, ui: &mut Ui, now: &Now<'_>, thing: &Thing) -> Response {
        let look = Look::of(ui);
        ui.spacing_mut().item_spacing.y = 2.0;
        let title = ui
            .horizontal(|ui| {
                ui.add_space(PAD);
                icon(ui, now, thing);
                // The title has the room the chip after it leaves.
                let chip = draw::mark(thing.seen).map(Chip::of);
                let beside = ui.spacing().item_spacing.x + PAD;
                let wide = (chip.as_ref()).map_or(0.0, |c| c.width(ui.painter()) + beside);
                let room = (ui.available_width() - wide).max(0.0);
                let title = ui.scope(|ui| {
                    ui.set_max_width(room);
                    draw::title(ui, &thing.title)
                });
                if let Some(chip) = chip {
                    ui.add(chip);
                }
                title.inner
            })
            .inner;
        ui.horizontal(|ui| {
            ui.add_space(PAD);
            ui.spacing_mut().item_spacing.x = 5.0;
            let kind = draw::kind_word(now.schema(), thing.kind);
            let words = format!("{kind} {}", number_of(&thing.own));
            draw::weak(ui, format!("{words} ·"));
            let (from, changes, gone) = life(now, thing, &self.span);
            draw::weak(ui, from);
            let to = Page::Life(Life {
                item: thing.item,
                field: None,
            });
            if !changes.is_empty() {
                let r = draw::link(ui, &changes);
                let r = r.on_hover_text("Every change to this entry, with reasons");
                if r.clicked() {
                    now.wish(Wish::Open(to));
                }
            }
            if !gone.is_empty() {
                draw::weak(ui, gone);
            }
        });
        ui.horizontal(|ui| {
            ui.add_space(PAD - 4.0);
            self.span.show(ui, now, false);
        });
        if !matches!(thing.seen, Seen::Gone(_)) {
            ends(ui, now, thing);
        }
        let picture = Arc::clone(now.picture);
        let (item, at) = (thing.item, now.at);
        let key = (item, picture.revision, at);
        self.used.want(now.jobs, &key, move || {
            let view = picture.view();
            let uses = picture.refs().uses(&view, item, at);
            let users: BTreeSet<ItemId> = uses.iter().map(|u| u.item).collect();
            users.len()
        });
        let row = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
            match self.used.get().filter(|_| self.used.has(&key)) {
                None => drop(draw::weak(ui, "Used by…")),
                Some(0) => drop(draw::weak(ui, "Not used by anything")),
                Some(n) => {
                    if draw::link(ui, &format!("Used by {}", count(*n, "entry"))).clicked() {
                        let to = Page::list(format!("uses:\"{}\"", thing.own));
                        now.wish(Wish::Open(to));
                    }
                }
            }
            let verb = |ui: &mut Ui, words: &str, verb: verbs::Verb| {
                if verb.can(thing) && draw::link(ui, words).clicked() {
                    verb.does(now, &[thing.item]);
                }
            };
            // Its line comes right below, wherever the form is scrolled to.
            if thing.can_edit() && draw::link(ui, "Add Field").clicked() {
                now.wish(Wish::Pick(fields_to_add(now, thing)));
            }
            verb(ui, "Revert to Previous Month", verbs::Verb::PutBack);
            verb(ui, "Move to This Month", verbs::Verb::Bring);
            verb(ui, "Remove", verbs::Verb::TakeOut);
            verb(ui, "Duplicate", verbs::Verb::Another);
            if look::can(now, thing) && draw::link(ui, "Edit Look").clicked() {
                now.wish(Wish::Open(Page::Look(Looked::Of(thing.item))));
            }
            if borrow::can(now, thing) && draw::link(ui, "Borrow Look").clicked() {
                now.wish(Wish::Open(Page::Borrow(thing.item)));
            }
            if model::can(now, thing) && draw::link(ui, "Import Model").clicked() {
                now.wish(Wish::Open(Page::Model(None, Some(For::Thing(thing.item)))));
            }
            verb(ui, "Recipes", verbs::Verb::Recipes);
            if now.play.is_some() {
                verb(ui, "View in Game", verbs::Verb::See);
            }
            if roll::rolls(now, thing).is_some() && draw::link(ui, "Roll It").clicked() {
                now.wish(Wish::Open(Page::Roll(thing.item)));
            }
        };
        // In a narrow panel they go on in the next line.
        let side = Margin {
            top: 0,
            bottom: 0,
            ..PAD.into()
        };
        Frame::new()
            .inner_margin(side)
            .show(ui, |ui| ui.horizontal_wrapped(row));
        roll::told(ui, now, thing);
        self.along.show(ui, now, thing);
        if !thing.is_here() {
            let when = match thing.seen {
                Seen::Later(l) => format!("Added in {}", now.month(usize::from(l))),
                Seen::Gone(l) => format!("Removed in {}", now.month(usize::from(l))),
                Seen::Removed => format!("Removed in {}", now.month(now.at)),
                _ => String::new(),
            };
            ui.horizontal(|ui| {
                ui.add_space(PAD);
                let words = match when.as_str() {
                    "" => "Not in any month: the change that added it was undone or rejected."
                        .to_owned(),
                    when if thing.others => format!("{when}."),
                    when => format!("{when}, so it can't be edited in this month."),
                };
                draw::say(ui, words, theme::text(), look.later.ink);
            });
        }
        if thing.others {
            Frame::new().inner_margin(side).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    now.says_whose(ui);
                });
            });
        }
        self.missing.show(ui, now, item);
        ui.add_space(6.0);
        title
    }
}

/// Whether another icon can be chosen for `thing` by how it looks.
pub(crate) fn can_choose_icon(now: &Now<'_>, thing: &Thing) -> bool {
    thing.can_edit() && now.has_icons() && now.schema().can_have(thing.kind, ICON)
}

/// The thing's icon as the game shows it; pressed, another is chosen.
fn icon(ui: &mut Ui, now: &Now<'_>, thing: &Thing) {
    const SIDE: f32 = 32.0;
    let icon = Looks::of(now, thing).and_then(|key| now.icon(key));
    if can_choose_icon(now, thing) {
        let words = "Change icon";
        if icon.unwrap_or_default().button(ui, SIDE, words).clicked() {
            now.wish(Wish::Pictures(ICON.to_owned()));
        }
    } else if let Some(icon) = icon {
        icon.show(ui, SIDE);
    }
}

/// Why the person changed the thing in this month: the reason of each of their changes to it that
/// is done there, to be typed where they are made.
fn why(ui: &mut Ui, form: &mut FormState, now: &Now<'_>, acts: &[usize]) {
    let work = &now.picture.work;
    let all: Vec<(usize, &Act)> = (acts.iter())
        .filter_map(|n| Some((*n, work.act(*n)?)))
        .collect();
    let Some((_, first)) = all.first().filter(|_| now.picture.theirs.is_none()) else {
        return;
    };
    let same = all.iter().all(|(_, a)| a.why.text == first.why.text);
    let nothing = match (same, work.reason().text.is_empty()) {
        (false, _) => "Multiple reasons",
        (true, true) => "Why did you change this?",
        (true, false) => "Same as the change set",
    };
    let text = if same { first.why.text.as_str() } else { "" };
    let a = Field::new("why of it", "Reason")
        .hint("Why you made this change. Reviewers read this first.")
        .nothing(nothing)
        .optional()
        .text(ui, form, text);
    if let Some(text) = a.set.or_else(|| a.emptied.then(String::new)) {
        let each = all.iter().map(|(n, act)| {
            let mut why = act.why.clone();
            why.text.clone_from(&text);
            (*n, act.title.clone(), why)
        });
        now.order(Order::Explain(each.collect()), false);
    }
    ui.add_space(4.0);
}

/// Until when a thing is there, when that isn't the last month; and by a press, longer, where only a
/// world on file hasn't got it.
fn ends(ui: &mut Ui, now: &Now<'_>, thing: &Thing) {
    let Some(end) = thing.ends() else { return };
    let (view, month) = (now.view(), now.month(end));
    let l = u16::try_from(end).unwrap_or(u16::MAX);
    let on_file = view.annals.layers[end].checkpoint && !view.says_presence(thing.item, l);
    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.spacing_mut().item_spacing.x = 10.0;
        let words = match on_file {
            true => format!("Removed in the {month} reference world"),
            false => format!("Removed in {month}"),
        };
        draw::say(ui, words, theme::text(), Look::of(ui).later.ink);
        if on_file && !thing.others && draw::link(ui, &format!("Keep in {month} Too")).clicked() {
            keep(now, thing);
        }
    });
}

/// Has `thing` stay where a world on file hasn't got it: with the person's own change that made it,
/// when it made nothing else, else as a change of its own.
fn keep(now: &Now<'_>, thing: &Thing) {
    let work = &now.picture.work;
    let made = thing.life.first();
    let made = made.and_then(|l| work.act_of(thing.item, usize::from(l), None));
    let made = made.filter(|n| work.items_of(*n).len() == 1);
    match made.and_then(|n| Some((n, work.act(n)?))) {
        Some((n, act)) => {
            let act = Act {
                stays: true,
                ..act.clone()
            };
            now.order(Order::Change(n, act), false);
        }
        None => {
            let (item, field) = (thing.own.clone(), None);
            now.act(What::Hold { item, field }, true);
        }
    }
}

/// Where a thing comes from, how often it changes and when it went, in a few words each.
fn life(now: &Now<'_>, thing: &Thing, span: &Span) -> (String, String, String) {
    let Some(from) = thing.life.first().map(usize::from) else {
        // Someone's changes made it, and whoever looks through them left that out.
        return ("not in any month".to_owned(), String::new(), String::new());
    };
    let from = format!("since {},", now.month(from));
    let gone = thing.life.present.last();
    let gone = gone.filter(|p| !p.1 && Some(usize::from(p.0)) != thing.ends());
    let gone = gone.map_or_else(String::new, |(l, _)| {
        format!("· removed in {}", now.month(usize::from(*l)))
    });
    (from, changes(span.changed()), gone)
}

/// The lines of the form of `thing`, in their groups.
fn lay(now: &Now<'_>, thing: &Thing) -> Vec<(String, Vec<Line>)> {
    let view = now.view();
    let schema = now.schema();
    let stamp = |n: NameId| schema.is_stamp(thing.kind, view.name(n));
    let has = thing.state.fields.iter().map(|f| (f.name, None));
    let lost = thing.lost(now.at).into_iter().map(|(n, v)| (n, Some(v)));
    let mut all: Vec<(NameId, Option<ValueId>)> = has.chain(lost).collect();
    all.retain(|(n, _)| !stamp(*n));
    // As the schema has them, and a table's entries by their names.
    all.sort_by(|a, b| view.name(a.0).cmp(view.name(b.0)));
    let names = all.iter().map(|(n, _)| view.name(*n));
    let mut within_it: Vec<Line> = Vec::new();
    let mut out: Vec<(String, Vec<Line>)> = Vec::new();
    let (mut firsts, mut shop) = (0, false);
    for g in grouped(schema, thing.kind, names) {
        let Grouped { title, fields, .. } = g;
        let lines = fields.into_iter().filter_map(|f| {
            let (name, was) = all.iter().find(|(n, _)| view.name(*n) == f)?;
            let mut line = lay_one(now, thing, f, *name, *was);
            line.title = within(f, &title, &line.title).to_owned();
            Some(line)
        });
        let (lists, lines): (Vec<Line>, Vec<Line>) =
            lines.partition(|l| l.is_list && is_told(now, thing.kind, &l.field));
        within_it.extend(lists);
        if !lines.is_empty() {
            firsts += usize::from(g.first);
            shop |= title == SHOP;
            out.push((title, lines));
        }
    }
    if !within_it.is_empty() {
        // Right after what it is: that is what most who come to such a thing come for. What it has
        // is shorter to read than what it does, and added to more often.
        within_it.sort_by_key(|l| is_nested(schema, thing.kind, &l.field));
        // Who comes to a shop comes for its wares, not for how strong the shopkeeper is.
        let at = if shop { firsts.min(1) } else { firsts };
        out.insert(at, (WITHIN.to_owned(), within_it));
    }
    out
}

/// The value `v` of the field `field` of `thing`, to be drawn.
fn held(now: &Now<'_>, thing: &Thing, field: &str, v: Option<Val<'_>>) -> Held {
    let view = now.view();
    let row = |f: &str| value(&view, &thing.state, f);
    let spot = Spot::whole(thing.kind, field);
    let held = Held::of(now.picture, &view, spot, v, &row, thing.month);
    held.looks(Looks::of_field(now, thing, field))
}

/// The line of the field `field`, which the month took away when `lost` is what it was.
fn lay_one(now: &Now<'_>, thing: &Thing, field: &str, name: NameId, lost: Option<ValueId>) -> Line {
    let (picture, view, schema) = (now.picture, now.view(), now.schema());
    let words = |v: ValueId, then: usize| picture.shown_as(thing, field, v, then);
    let story: Story = thing.story(picture, name).unwrap_or(Story {
        from: now.at,
        was: Some(lost),
        ..Story::default()
    });
    let v = value(&view, &thing.state, field);
    let is_list = is_list(schema, thing.kind, field);
    let kind = &schema.kinds[usize::from(thing.kind)];
    let key = kind.keys.iter().any(|k| k == field);
    let story = if key {
        story.of_key(thing, name)
    } else {
        story
    };
    let was = story.was.map(|was| match was {
        Some(v) => {
            let before = story.from.saturating_sub(1);
            (words(v, before).text, Some(view.value(v).to_toml()))
        }
        None => ("none".to_owned(), None),
    });
    // That the thing itself goes is said of the thing.
    let until = story.until.filter(|u| Some(u.0) != thing.ends());
    let held = held(now, thing, field, v.filter(|_| !is_list));
    let score = schema.score(thing.kind, field).is_some();
    let until = until.and_then(|(l, v)| {
        let then = v.map_or_else(|| "none".to_owned(), |v| words(v, l).text);
        // Of a creature's skill what nobody reads may turn as well.
        if score && then == held.shown {
            return None;
        }
        let until = format!("Until {}", now.month(l));
        Some(match is_list {
            true => (until, format!("Then {then}")),
            false => (format!("{until}, then {then}"), String::new()),
        })
    });
    Line {
        field: field.to_owned(),
        title: picture.words.field(&view, thing.kind, field, thing.month),
        held,
        is_list,
        from: now.month(story.from).to_owned(),
        was,
        until,
        yours: story.yours.is_some(),
        lost: lost.is_some(),
        key,
    }
}

/// The line of the field `field` of `thing`, whether it has it or not, on a page that calls it
/// `title`.
pub(crate) fn one(now: &Now<'_>, thing: &Thing, field: &str, title: &str) -> Line {
    let view = now.view();
    let name = view.name_id(field);
    let lost = name.and_then(|n| Some((n, thing.gone(n)?)));
    let line = match (name.filter(|n| thing.state.get(*n).is_some()), lost) {
        (Some(n), _) => lay_one(now, thing, field, n, None),
        (None, Some((n, was))) => lay_one(now, thing, field, n, Some(was)),
        (None, None) => Line {
            from: String::new(),
            ..lay_new(now, thing, field)
        },
    };
    Line {
        title: title.to_owned(),
        ..line
    }
}

/// The line of the field `field`, which `thing` hasn't yet.
fn lay_new(now: &Now<'_>, thing: &Thing, field: &str) -> Line {
    Line {
        field: field.to_owned(),
        title: (now.picture.words).field(&now.view(), thing.kind, field, thing.month),
        held: held(now, thing, field, None),
        is_list: is_list(now.schema(), thing.kind, field),
        from: "Added".to_owned(),
        was: None,
        until: None,
        yours: false,
        lost: false,
        key: false,
    }
}

/// The fields `thing` hasn't: first what others of its type have, those most have first. After them
/// those it has, to go to.
fn fields_to_add(now: &Now<'_>, thing: &Thing) -> Pick {
    let (view, schema) = (now.view(), now.schema());
    let of = |state: &lyceum_annals::State| {
        let name = view.name_id("type")?;
        Some(state.get(name)?.value)
    };
    let own = of(&thing.state);
    let peers = view.at(view.annals.of_kind(thing.kind), now.at, |_, state| {
        let same = match (own, of(state)) {
            (Some(a), Some(b)) => view.same(a, b),
            (a, b) => a == b,
        };
        same.then(|| state.fields.iter().map(|f| f.name).collect::<Vec<_>>())
    });
    let mut have: HashMap<NameId, usize> = HashMap::new();
    for n in peers.iter().flatten() {
        *have.entry(*n).or_default() += 1;
    }
    let mut all: Vec<(String, usize)> = (schema.fields_of(thing.kind).into_iter())
        .filter(|f| !schema.is_stamp(thing.kind, f) && !f.ends_with(".Undef"))
        .map(|f| {
            let n = view.name_id(&f).and_then(|n| have.get(&n));
            (f, n.copied().unwrap_or(0))
        })
        .collect();
    let has = |f: &str| Some(thing.state.get(view.name_id(f)?)?.value);
    all.sort_by(|a, b| {
        let key = |f: &(String, usize)| (has(&f.0).is_some(), Reverse(f.1));
        key(a).cmp(&key(b)).then_with(|| a.0.cmp(&b.0))
    });
    let said = all.iter().map(|(f, n)| {
        let words = (now.picture.words).field(&view, thing.kind, f, now.at);
        let (own, peers) = (has(f), number(peers.len()));
        let who = match (own, n) {
            (Some(v), _) => {
                let what = now.picture.shown_as(thing, f, v, now.at).text;
                format!("Current value: {}", one_line(&what))
            }
            (None, 0) => "Not set on others of this type".to_owned(),
            (None, n) => format!("Set on {} of {peers} of this type", number(*n)),
        };
        let field = Command::new("", words).group(who);
        let field = field.also(also(schema, thing.kind, f));
        if own.is_some() || *n == 0 {
            field.late()
        } else {
            field
        }
    });
    let said = said.collect();
    let (item, lists): (ItemId, Vec<bool>) = (
        thing.item,
        all.iter()
            .map(|(f, _)| has(f).is_some() && is_list(schema, thing.kind, f))
            .collect(),
    );
    let fields: Vec<String> = all.into_iter().map(|f| f.0).collect();
    Pick {
        asks: "Add a field, or go to one",
        all: said,
        // A list it has is gone through on a page of its own.
        then: Box::new(move |i| match lists[i] {
            true => Wish::Open(page(item, &fields[i], None)),
            false => Wish::Add(fields[i].clone()),
        }),
    }
}

/// As much of `text` as stands beside a name.
fn one_line(text: &str) -> String {
    const MOST: usize = 40;
    let line = text.replace(['\n', '\r'], " ");
    if line.chars().count() <= MOST {
        return line;
    }
    let kept: String = line.chars().take(MOST - 1).collect();
    format!("{kept}…")
}

/// Draws a field that is a list: its name, how much is in it and where it is from, and its lines
/// under that. What the whole list shall be when the person puts it back.
#[allow(clippy::option_option)] // a value, that there shall be none, or nothing said
fn list(
    ui: &mut Ui,
    lists: &mut HashMap<String, Lines>,
    now: &Now<'_>,
    thing: &Thing,
    l: &Line,
) -> Option<Option<toml::Value>> {
    let lines = lists
        .entry(l.field.clone())
        .or_insert_with(|| Lines::new(false));
    lines.read(now, thing, &l.field);
    let look = Look::of(ui);
    let mut set = None;
    ui.add_space(3.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), egui::Sense::hover());
    let mut head = draw::line(ui, rect);
    head.add_space(PAD);
    head.spacing_mut().item_spacing.x = 6.0;
    draw::say(&mut head, l.title.as_str(), theme::text(), look.text)
        .on_hover_text(l.field.as_str());
    draw::weak(&mut head, number(lines.len().0));
    if draw::link(&mut head, "View All").clicked() {
        now.wish(Wish::Open(page(thing.item, &l.field, None)));
    }
    head.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.add_space(PAD);
        let from = match (&l.until, &l.was, l.yours) {
            (Some((until, _)), ..) => Chip::new(until.as_str()).mark(Mark::Later),
            (None, Some(_), _) => Chip::brief(Mark::Changed),
            (None, None, true) if thing.seen != Seen::New => Chip::brief(Mark::Changed),
            (None, None, _) => Chip::new(l.from.as_str()),
        };
        let from = ui.add(from.quiet());
        if let Some((_, then)) = &l.until {
            from.on_hover_text(then);
        }
        if let Some((_, was)) = l.was.as_ref().filter(|_| thing.can_edit()) {
            if draw::link(ui, "Revert").clicked() {
                set = Some(was.clone());
            }
        }
    });
    lines.show(ui, now, thing, &l.field);
    ui.add_space(5.0);
    set
}

/// Draws a field; what it shall be when the person says so (`Some(None)`: nothing). The keys come
/// to it, or it is `here` that has them.
#[allow(clippy::option_option)] // a value, that there shall be none, or nothing said
pub(crate) fn line(
    ui: &mut Ui,
    form: &mut FormState,
    now: &Now<'_>,
    of: (&Thing, &Line),
    at: (&mut Option<String>, bool),
) -> Option<Option<toml::Value>> {
    summed(ui, form, now, of, at, &Sums::default())
}

/// The same, with what `sums` has of it at its side.
#[allow(clippy::option_option)] // a value, that there shall be none, or nothing said
fn summed(
    ui: &mut Ui,
    form: &mut FormState,
    now: &Now<'_>,
    (thing, l): (&Thing, &Line),
    (here, comes): (&mut Option<String>, bool),
    sums: &Sums,
) -> Option<Option<toml::Value>> {
    let from = match &l.until {
        Some((until, _)) => Chip::new(until.as_str()).mark(Mark::Later),
        None => Chip::new(l.from.as_str()),
    };
    let mut f = Field::new(l.field.as_str(), l.title.as_str())
        .hint(l.field.as_str())
        .from(from);
    if let Some((was, _)) = &l.was {
        f = f.was(was.as_str());
        if l.until.is_none() {
            f = f.from(Chip::brief(Mark::Changed));
        }
    } else if l.yours {
        f = f.mark(Mark::Changed);
    }
    if thing.can_edit() && !l.key {
        f = f.optional();
    } else {
        f = f.locked();
    }
    if l.lost {
        f = f.mark(Mark::Gone);
    }
    if comes {
        f = f.focus();
    }
    if is_picture(&l.field) && now.has_icons() {
        f = f.pictures();
    } else if let Some(image) = now.shape_in_line(ui.ctx(), thing, &l.field) {
        f = f.picture(image).pictures();
    }
    let beside = sums.beside(&l.field).filter(|_| !l.lost);
    if beside.is_some() {
        f = f.short().room(ROOM);
    }
    let reads = |text: &str| now.picture.typed(thing, &l.field, text);
    let offers = |text: &str| of_value(now, thing, &l.field, text);
    let typed = l.held.show(ui, form, now, f, (&reads, &offers));
    if comes {
        typed.line.scroll_to_me(None);
    }
    if typed.here {
        *here = Some(l.field.clone());
    }
    if typed.asked {
        let of = Life {
            item: thing.item,
            field: Some(l.field.clone()),
        };
        now.wish(Wish::Open(Page::Life(of)));
    }
    if typed.pictures {
        now.wish(Wish::Pictures(l.field.clone()));
    }
    if let Some(beside) = beside {
        let of = (l.field.as_str(), l.title.as_str());
        let (own, has_keys) = beside.show(ui, form, typed.room, of, thing.can_edit());
        if has_keys {
            *here = Some(l.field.clone());
        }
        if let Some(own) = own {
            return Some(Some(own.into()));
        }
    }
    if typed.put_back {
        return Some(l.was.as_ref().and_then(|w| w.1.clone()));
    }
    typed.set
}
