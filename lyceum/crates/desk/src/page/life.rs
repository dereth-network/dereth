//! All that ever happened to a thing, month by month: what each made of it, and the world's reason
//! for that with the pages it names. A press on a month goes there; one on what happened to a
//! field leaves only that field's.

use std::collections::BTreeSet;
use std::sync::Arc;

use egui::{vec2, Frame, Label, Margin, Rect, RichText, ScrollArea, Sense, Ui};
use lyceum_annals::patterns::{shape, Alike, Changed, Shape};
use lyceum_annals::shapes::Sayer;
use lyceum_annals::tell::{count, number, said};
use lyceum_annals::timeline::Moment;
use lyceum_annals::{Evidence, NameId, Phrase, Read, State, Timeline, View};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::{Chip, Mark};

use super::{Life, Page};
use crate::doer::Picture;
use crate::draw;
use crate::job::Slot;
use crate::panel::{Now, Wish};
use crate::span::Span;

/// How many lines a month has at first, and how many reasons.
const LINES: usize = 8;
const REASONS: usize = 3;
/// How wide lines of text get.
const WIDE: f32 = 900.0;
/// How far what a month did stands in from its name.
const IN: i8 = 14;

/// The page of a thing's life.
#[derive(Debug)]
pub(crate) struct Lived {
    pub of: Life,
    told: Slot<(Life, u64), Told>,
    /// The months of which every line is shown.
    whole: BTreeSet<usize>,
    /// How high each month was when it was last drawn, at this width: those out of sight aren't.
    highs: (f32, Vec<f32>),
}

/// A life in words.
#[derive(Debug)]
struct Told {
    span: Span,
    months: Vec<Month>,
}

/// What a month did to the thing.
#[derive(Debug)]
struct Month {
    at: usize,
    mark: Mark,
    /// Each with the field it is about.
    lines: Vec<(Option<String>, String)>,
    /// The reasons, those of the most fields first, each with what it is the reason of where there
    /// are several.
    why: Vec<(String, Evidence)>,
    /// The person's changes that did it, in words.
    yours: Vec<String>,
}

impl Lived {
    pub fn new(of: Life) -> Self {
        Self {
            of,
            told: Slot::default(),
            whole: BTreeSet::new(),
            highs: Default::default(),
        }
    }

    /// What its tab says.
    pub fn title(&self, now: &Now<'_>) -> String {
        match now.look(self.of.item) {
            Some(t) => format!("History of {}", t.title),
            None => "Not Found".to_owned(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let rect = ui.max_rect();
        let Some(thing) = now.look(self.of.item) else {
            let mut ui = draw::area(ui, rect.shrink(PAD * 2.0));
            draw::weak(&mut ui, "This entry no longer exists.");
            return;
        };
        let key = (self.of.clone(), now.picture.revision);
        let (picture, of) = (Arc::clone(now.picture), self.of.clone());
        if self.told.want(now.jobs, &key, move || tell(&picture, &of)) {
            self.highs.1.clear();
        }
        let look = Look::of(ui);
        let (head, rest) = draw::cut(rect, 72.0);
        let mut top = draw::area(ui, head.shrink2(vec2(PAD + 4.0, 5.0)));
        top.spacing_mut().item_spacing.y = 3.0;
        let told = self.told.get();
        top.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let field = self.of.field.as_ref().map(|f| {
                let words = &now.picture.words;
                words.field(&now.view(), thing.kind, f, thing.month)
            });
            if let Some(field) = &field {
                draw::say(ui, field, theme::title(), look.text);
                draw::weak(ui, "of");
            }
            if draw::link(ui, &thing.title).clicked() {
                now.wish(Wish::Choose(thing.item));
            }
            if let Some(t) = told {
                let changed = t.span.changed();
                draw::weak(ui, changes(changed));
            }
            if field.is_some() && draw::link(ui, "View Full History").clicked() {
                let of = Life {
                    item: thing.item,
                    field: None,
                };
                now.wish(Wish::Open(Page::Life(of)));
            }
        });
        let Some(told) = told else {
            draw::weak(&mut top, "Loading history…");
            return;
        };
        told.span.show(&mut top, now, true);
        let mut below = draw::area(ui, rest);
        let (highs, whole) = (&mut self.highs, &mut self.whole);
        ScrollArea::vertical()
            .id_salt(("life", self.of.item, &self.of.field))
            .auto_shrink(false)
            .show_viewport(&mut below, |ui, sight| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let wide = (ui.available_width() - 2.0 * PAD).min(WIDE);
                if (highs.0 - wide).abs() > 0.5 {
                    *highs = (wide, Vec::new());
                }
                let from = ui.min_rect().min;
                let mut y = 4.0;
                for (n, m) in told.months.iter().enumerate() {
                    let known = highs.1.get(n).copied();
                    let out = known.is_some_and(|h| y + h < sight.min.y || y > sight.max.y);
                    if out {
                        y += known.unwrap_or_default();
                        continue;
                    }
                    let at = from + vec2(PAD + 4.0, y);
                    let room = Rect::from_min_size(at, vec2(wide, f32::INFINITY));
                    let mut own = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(room)
                            .id_salt(("month", m.at)),
                    );
                    m.show(&mut own, now, &self.of, whole);
                    let high = own.min_rect().height() + 14.0;
                    match highs.1.get_mut(n) {
                        Some(h) => *h = high,
                        None => highs.1.push(high),
                    }
                    y += high;
                }
                ui.allocate_rect(
                    Rect::from_min_size(from, vec2(ui.available_width(), y + 30.0)),
                    Sense::hover(),
                );
            });
    }
}

/// How often something changed, in words.
pub(crate) fn changes(n: usize) -> String {
    match n {
        0 => "never changed".to_owned(),
        1 => "changed in 1 month".to_owned(),
        n => format!("changed in {}", count(n, "month")),
    }
}

impl Month {
    fn show(&self, ui: &mut Ui, now: &Now<'_>, of: &Life, whole: &mut BTreeSet<usize>) {
        let month = &now.world.months[self.at];
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let r = draw::link(ui, &draw::capital(&month.name));
            if r.on_hover_text("Switch to this month").clicked() {
                now.wish(Wish::Month(self.at));
            }
            if !month.title.is_empty() && month.title != month.name {
                draw::weak(ui, &month.title);
            }
            let did = match self.mark {
                Mark::New => "Added",
                Mark::Gone => "Removed",
                _ => "Changed",
            };
            ui.add(Chip::new(did).mark(self.mark));
            if self.at == now.at {
                draw::weak(ui, "current month");
            }
        });
        // All the month did stands in from its name, also where a line is wrapped.
        let inner = Frame::NONE.inner_margin(Margin {
            left: IN,
            ..Margin::ZERO
        });
        inner.show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 0.0;
            ui.spacing_mut().item_spacing.y = 5.0;
            self.did(ui, now, of, whole);
        });
    }

    /// What it did, and why.
    fn did(&self, ui: &mut Ui, now: &Now<'_>, of: &Life, whole: &mut BTreeSet<usize>) {
        let look = Look::of(ui);
        let all = whole.contains(&self.at);
        let most = if all { usize::MAX } else { LINES };
        for (field, text) in self.lines.iter().take(most) {
            let words = RichText::new(text).font(theme::text()).color(look.text);
            // Of one field there is nothing less to show.
            let Some(field) = field.as_ref().filter(|_| of.field.is_none()) else {
                ui.add(Label::new(words).wrap());
                continue;
            };
            let r = ui.add(Label::new(words).wrap().sense(Sense::click()));
            draw::keys_at(ui, &r);
            let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
            if r.on_hover_text("View this field's history").clicked() {
                let of = Life {
                    item: of.item,
                    field: Some(field.clone()),
                };
                now.wish(Wish::Open(Page::Life(of)));
            }
        }
        for words in &self.yours {
            ui.horizontal_wrapped(|ui| {
                let whose = match now.picture.theirs {
                    Some(_) if now.picture.is_own() => "from your older copy",
                    Some(_) => "incoming change",
                    None => "your change",
                };
                ui.add(Chip::new(whose).mark(Mark::Changed));
                draw::weak(ui, words);
            });
        }
        let most = if all { usize::MAX } else { REASONS };
        for (who, e) in self.why.iter().take(most) {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                evidence(ui, now, who, e);
            });
        }
        let more = |all: usize, most: usize| all.saturating_sub(most);
        let more = more(self.lines.len(), LINES) + more(self.why.len(), REASONS);
        if more > 0 {
            let words = match all {
                true => "Show Less".to_owned(),
                false => format!("Show {} More", number(more)),
            };
            if draw::link(ui, &words).clicked() && !whole.remove(&self.at) {
                whole.insert(self.at);
            }
        }
    }
}

/// The reason `e` of what `who` says in a line: how sure it is, what it says, and whose word it is.
fn evidence(ui: &mut Ui, now: &Now<'_>, who: &str, e: &Evidence) {
    let look = Look::of(ui);
    if !who.is_empty() {
        draw::weak(ui, format!("{who}: "));
    }
    if let Some(sure) = e.sure {
        // What isn't known for sure is what someone who knows can set right, so it stands out.
        let r = if sure.is_guess() {
            ui.add(Chip::new(sure.word()))
        } else {
            draw::say(ui, sure.word(), theme::text(), look.faint)
        };
        r.on_hover_text(sure.means());
        ui.add_space(7.0);
    }
    draw::phrases(ui, now, &e.says, &theme::text(), look.weak);
    let from = match (e.says.is_empty(), e.from.is_empty()) {
        (_, true) => return,
        (true, _) => e.from.clone(),
        _ => format!("  ·  {}", e.from),
    };
    draw::say(ui, from, theme::small(), look.faint);
}

/// The life of `of` in words.
fn tell(picture: &Picture, of: &Life) -> Told {
    let view = picture.view();
    let last = picture.world.last();
    let only = of.field.as_ref();
    let name = only.and_then(|f| view.name_id(f));
    let life = Timeline::of(&view, of.item, last);
    let moments = match (only, name) {
        // No row has a field called so.
        (Some(_), None) => Vec::new(),
        _ => life.moments(name),
    };
    let act = |m: &Moment| -> BTreeSet<usize> {
        let at = usize::from(m.layer);
        let names = m.turns.iter().map(|t| Some(t.0));
        let all = names.chain(std::iter::once(None).filter(|_| only.is_none()));
        let acts = all.filter_map(|n| picture.work.act_of(of.item, at, n));
        acts.collect()
    };
    let mut months: Vec<Month> = Vec::new();
    for m in &moments {
        months.push(Month {
            at: usize::from(m.layer),
            mark: match m.there {
                (false, _) => Mark::New,
                (true, false) => Mark::Gone,
                (true, true) => Mark::Changed,
            },
            lines: lines(picture, &view, of, m),
            why: why(picture, &view, of, m),
            yours: (act(m).into_iter())
                .filter_map(|n| picture.work.act(n))
                .map(|a| {
                    let what = said(&view, &picture.words, a);
                    match a.why.text.trim() {
                        "" => what,
                        why => format!("{what}: {why}"),
                    }
                })
                .collect(),
        });
    }
    // Whose word it is goes without saying as long as it is the same one's.
    let mut from = String::new();
    for (_, e) in months.iter_mut().flat_map(|m| &mut m.why) {
        if e.from == from {
            e.from.clear();
        } else {
            from.clone_from(&e.from);
        }
    }
    Told {
        span: Span::of(&moments, |m| !act(m).is_empty()),
        months,
    }
}

/// What `m` did to the thing, a line for each field.
fn lines(
    picture: &Picture,
    view: &View<'_>,
    of: &Life,
    m: &Moment,
) -> Vec<(Option<String>, String)> {
    let at = usize::from(m.layer);
    let kind = view.kind_of(of.item);
    let state = |at: Option<usize>| at.map_or_else(State::default, |at| view.state(of.item, at));
    let states = [state(at.checked_sub(1)), state(Some(at))];
    match (m.there, &of.field, &m.turns[..]) {
        ((false, _), None, turns) => {
            return vec![(None, format!("Added with {}", count(turns.len(), "field")))]
        }
        ((true, false), ..) => return vec![(None, "Removed".to_owned())],
        ((false, _), Some(f), [(_, _, step), ..]) => {
            let Some(v) = step.value else {
                return Vec::new();
            };
            let word = picture.read(view, (kind, &states[1], at), f, view.value(v));
            let field = picture.words.field(view, kind, f, at);
            return vec![(None, format!("Added with {field}: {}", word.text))];
        }
        ((false, _), Some(_), []) => return vec![(None, "Added without this field".to_owned())],
        _ => {}
    }
    let fields = m.turns.iter().map(|(n, was, s)| (*n, *was, s.value));
    let changed = Changed {
        item: of.item,
        at,
        there: m.there,
        fields: fields.collect(),
    };
    let alike = Alike {
        kind,
        at,
        shape: shape(view, &changed),
        which: vec![0],
    };
    let sayer = Sayer {
        view,
        words: &picture.words,
        marked: false,
    };
    let said = sayer.say(&alike, &[changed], &states);
    let fields = alike.shape.iter().map(Shape::field);
    let fields = fields.map(|f| f.map(|f| view.name(f).to_owned()));
    fields.zip(said).collect()
}

/// The reasons the world gives for what `m` did, without those of a person's change, which says
/// its own.
fn why(picture: &Picture, view: &View<'_>, of: &Life, m: &Moment) -> Vec<(String, Evidence)> {
    let at = usize::from(m.layer);
    let mut all: Vec<(Evidence, Vec<NameId>)> = Vec::new();
    for (name, _, step) in &m.turns {
        if picture.work.act_of(of.item, at, Some(*name)).is_some() {
            continue;
        }
        let e = match step.row {
            Some(row) => view.evidence(row, Some(*name)),
            None => Evidence {
                says: vec![Phrase::plain("Not in the reference world")],
                from: view.annals.layers[at].known.clone().unwrap_or_default(),
                ..Evidence::default()
            },
        };
        match all.iter_mut().find(|a| a.0 == e) {
            Some(a) => a.1.push(*name),
            None => all.push((e, vec![*name])),
        }
    }
    all.retain(|a| a.0 != Evidence::default());
    all.sort_by_key(|a| std::cmp::Reverse(a.1.len()));
    let (one, kind) = (all.len() < 2, view.kind_of(of.item));
    let who = |names: &[NameId]| {
        let called = |n: &NameId| picture.words.field(view, kind, view.name(*n), at);
        match names {
            _ if one => String::new(),
            [a] => called(a),
            [a, b] => format!("{} and {}", called(a), called(b)),
            [a, rest @ ..] => format!("{} and {} more", called(a), number(rest.len())),
            [] => String::new(),
        }
    };
    let all = all.into_iter().map(|(e, names)| (who(&names), e));
    all.collect()
}
