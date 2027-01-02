//! Something new in the month being worked in: what it is, and what it goes by. The rest of it is
//! said where every thing is, once it is there.

use std::collections::BTreeMap;

use egui::{vec2, Key, KeyboardShortcut, Modifiers, ScrollArea, Ui};
use lyceum_annals::meaning::Enum;
use lyceum_annals::words::Spot;
use lyceum_annals::{ItemId, Read, Timeline, Turn, Type, Val, What};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::palette::key_words;
use lyceum_widgets::theme::{self, Look, PAD};

use crate::draw;
use crate::hands::Part;
use crate::icons::{have_icons, Looks};
use crate::offers::{copied, of_text, of_things, sort_of};
use crate::panel::{Now, Wish};
use crate::thing::number_of;
use crate::typed::about;
use crate::verbs::Verb;

/// What is to be made, as far as it is known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Making {
    /// Its kind, by its place among the world's.
    pub kind: Option<u8>,
    /// The thing it is to be like in all it doesn't say.
    pub like: Option<ItemId>,
}

/// The page something is made on.
#[derive(Debug, Default)]
pub(crate) struct Maker {
    pub making: Making,
    /// Whether the person said themselves what it is to be like, or like nothing: until then it is
    /// what they are looking at.
    chose: bool,
    /// Its type, if the person chose one: the one it is to be like is looked for among those.
    sort: Option<i64>,
    /// It is like nothing, where a copy is asked for first.
    scratch: bool,
    /// What was typed for its fields, for the kind it was typed for and what it is like, and what
    /// they began with.
    typed: BTreeMap<String, String>,
    began: BTreeMap<String, String>,
    of: Option<(u8, Option<ItemId>)>,
    form: FormState,
}

/// The field that says of what type a thing is.
const TYPE: &str = "type";

/// The words for what a copy is made with.
const ANOTHER: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::D);

/// What is typed, read.
#[derive(Debug)]
enum Meant {
    /// It lacks something, or something is wrong with it.
    Not(String),
    /// The world has a thing that goes by this, in this month.
    There(ItemId, usize),
    /// This can be made.
    New(What),
}

impl Maker {
    pub fn new(making: Making) -> Self {
        Self {
            making,
            chose: making.like.is_some(),
            ..Self::default()
        }
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let inner = ui.max_rect().shrink2(vec2(PAD + 4.0, 0.0));
        let mut ui = draw::area(ui, inner);
        ScrollArea::vertical()
            .id_salt("make")
            .auto_shrink(false)
            .show(&mut ui, |ui| {
                ui.set_max_width(ui.available_width().min(560.0));
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.add_space(8.0);
                self.form(ui, now);
            });
    }

    fn form(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let (look, schema) = (Look::of(ui), now.schema());
        // Of most kinds what it is like was said before the page is opened.
        let asks = |making: Making| making.kind.is_some_and(|k| copies(now, k));
        if asks(self.making) {
            self.follow(now);
        }
        let like = self.making.like.and_then(|i| now.look(i));
        let title = match &like {
            Some(t) if !asks(self.making) => format!("Duplicate {}", t.title),
            _ => "Create Content".to_owned(),
        };
        draw::say(ui, title, theme::title(), look.text);
        if now.is_others() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                now.says_whose(ui);
            });
            return;
        }
        let month = now.month(now.at);
        draw::weak(
            ui,
            format!("Exists from {month} onward, unless removed by a later month."),
        );
        if like.is_none() && !asks(self.making) {
            copy(ui, now);
        }
        // The keys come to the first line that lacks something.
        let mut comes = now.hands.go_to(Part::Page);
        if comes {
            now.hands.are_there();
        }
        ui.add_space(4.0);
        about(&mut self.form, now, ("make", self.making.kind));
        (self.form.names, self.form.from) = (130.0, 0.0);
        let kinds: Vec<(String, u8)> = {
            // One that goes by nothing is the world's only one.
            let all = (0_u8..)
                .zip(&schema.kinds)
                .filter(|(_, k)| !k.keys.is_empty());
            let mut all: Vec<_> = all.map(|(n, _)| (draw::kind_word(schema, n), n)).collect();
            all.sort();
            all
        };
        let words: Vec<&str> = kinds.iter().map(|k| k.0.as_str()).collect();
        let at = kinds.iter().position(|k| Some(k.1) == self.making.kind);
        let what = Field::new("kind", "Kind").nothing("Select a kind");
        let fixed = like.is_some() && !asks(self.making);
        let what = if fixed { what.locked() } else { what };
        let first = self.making.kind.is_none() && std::mem::take(&mut comes);
        let what = if first { what.focus() } else { what };
        if let Some(n) = what.one_of(ui, &mut self.form, at, &words).set {
            self.making = Making {
                kind: Some(kinds[n].1),
                like: None,
            };
            (self.chose, self.scratch, self.sort) = (false, false, None);
            self.follow(now);
        }
        let Some(kind) = self.making.kind else { return };
        let asks = copies(now, kind);
        if asks && !self.scratch {
            self.which(ui, now, kind, &mut comes);
            if self.making.like.is_none() {
                self.other(ui);
                return;
            }
        }
        let like = self.making.like.and_then(|i| now.look(i));
        let fields = fields(now, kind, like.is_some());
        let of = (kind, self.making.like);
        if self.of != Some(of) {
            let new = begin(now, kind, like.as_deref(), &fields);
            let was = self.of.replace(of).filter(|was| was.0 == kind);
            let began = std::mem::replace(&mut self.began, new.clone());
            let typed = std::mem::replace(&mut self.typed, new);
            // What was typed holds for one that is like another, too; and a number is as good.
            let keys = &schema.kinds[usize::from(kind)].keys;
            let own = |(f, t): &(String, String)| keys.contains(f) || began.get(f) != Some(t);
            let own = typed.into_iter().filter(|_| was.is_some()).filter(own);
            self.typed.extend(own.filter(|(f, _)| fields.contains(f)));
            // The type is the one the other was looked for among.
            let sort = self.sort.zip(sorts_of(now, kind));
            let sort = sort.filter(|_| fields.iter().any(|f| f == TYPE));
            let sort = sort.map(|(n, of)| (TYPE.to_owned(), of.word(n)));
            self.typed.extend(sort);
        }
        // A copy needs a name of its own before anything else.
        let named = like.is_some() && asks && std::mem::take(&mut comes);
        let named = schema.names_by(kind).filter(|_| named);
        // With what is still being typed: the button is there as soon as it can be made.
        let mut typed = self.typed.clone();
        for name in &fields {
            if let Some(of) = sorts_of(now, kind).filter(|_| name == TYPE) {
                // One of all there are: the world may have none of it yet.
                let all = by_word(of, of.iter().map(|s| s.0).collect());
                let first = self.sort.is_none() && std::mem::take(&mut comes);
                if self.which_sort(ui, now, kind, &all, first) {
                    let word = self.sort.map(|n| of.word(n)).unwrap_or_default();
                    typed.insert(name.clone(), word.clone());
                    self.typed.insert(name.clone(), word);
                }
                continue;
            }
            let row = |f: &str| self.typed.get(f).cloned();
            let check = |text: &str| value(now, kind, name, text, &row).map(|_| ());
            let spot = Spot::whole(kind, name);
            let offers = |text: &str| of_text(now, spot, text, &|_| None, now.at);
            let called = now.picture.words.field(&now.view(), kind, name, now.at);
            let shown = self.typed.get(name).cloned().unwrap_or_default();
            let f = Field::new(name.as_str(), called.clone())
                .hint(name.as_str())
                .check(&check)
                .offers(&offers);
            let first = shown.is_empty() && std::mem::take(&mut comes);
            let first = first || named == Some(name.as_str());
            let f = if first { f.focus() } else { f };
            let a = f.text(ui, &mut self.form, &shown);
            if let Some(text) = a.set {
                typed.insert(name.clone(), text.clone());
                self.typed.insert(name.clone(), text);
            } else if let Some(text) = self.form.typed(&called) {
                typed.insert(name.clone(), text.to_owned());
            }
        }
        ui.add_space(6.0);
        let read = self.read(now, kind, &fields, &typed);
        let can = matches!(read, Meant::New(_));
        match &read {
            Meant::New(_) => {}
            Meant::Not(why) => drop(draw::weak(ui, draw::capital(why))),
            Meant::There(item, at) => {
                let title = now.picture.words.title(&now.view(), *item, *at);
                let words = if *at <= now.at {
                    format!("{title} already has this ID")
                } else {
                    format!("{title} already has this ID, added in {}", now.month(*at))
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    draw::say(ui, words, theme::text(), look.ask.ink);
                    if draw::link(ui, "View").clicked() {
                        now.wish(Wish::Choose(*item));
                    }
                });
            }
        }
        if draw::main_button(ui, "Create", can).clicked() {
            if let Meant::New(what) = read {
                now.act(what, true);
                // The next one goes by something else, and is like the same.
                (self.of, self.chose) = (None, true);
            }
        }
        if asks {
            self.other(ui);
        }
    }

    /// Has it be like the thing the person is looking at, unless they said what it is to be like.
    fn follow(&mut self, now: &Now<'_>) {
        if self.chose || self.scratch {
            return;
        }
        let thing = now.thing.and_then(|i| now.look(i));
        let thing = thing.filter(|t| Some(t.kind) == self.making.kind && copied(t));
        let thing = thing.filter(|t| self.sort.is_none() || sort_of(now, t) == self.sort);
        self.making.like = thing.map(|t| t.item);
    }

    /// Asks among which type of the kind the one it is to be like is looked for, where there are
    /// types.
    fn sorts(&mut self, ui: &mut Ui, now: &Now<'_>, kind: u8) {
        let Some(of) = sorts_of(now, kind) else {
            return;
        };
        let counted = now.census.map(|c| &c.types);
        let counted = counted.into_iter().flatten();
        let there = counted.filter(|((k, _), n)| *k == kind && n.here() > 0);
        let mut all: Vec<i64> = there.map(|((_, t), _)| *t).collect();
        // The one that was chosen is there in a month that has none of it, too.
        all.extend(self.sort.filter(|s| !all.contains(s)));
        let mut all = by_word(of, all);
        all.insert(0, ("All".to_owned(), None));
        if self.which_sort(ui, now, kind, &all, false) {
            let like = self.making.like.and_then(|i| now.look(i));
            if self.sort.is_some() && like.is_some_and(|t| sort_of(now, &t) != self.sort) {
                (self.making.like, self.chose) = (None, false);
                self.follow(now);
            }
        }
    }

    /// Asks for the type, one of `all`. Answers whether another was chosen.
    fn which_sort(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        kind: u8,
        all: &[(String, Option<i64>)],
        first: bool,
    ) -> bool {
        let words: Vec<&str> = all.iter().map(|t| t.0.as_str()).collect();
        let at = all.iter().position(|t| t.1 == self.sort);
        let called = now.picture.words.field(&now.view(), kind, TYPE, now.at);
        let f = Field::new("sort", called);
        let f = if first { f.focus() } else { f };
        let chosen = f.one_of(ui, &mut self.form, at, &words).set;
        if let Some(n) = chosen {
            self.sort = all[n].1;
        }
        chosen.is_some()
    }

    /// Asks which one of the kind it is to be like.
    fn which(&mut self, ui: &mut Ui, now: &Now<'_>, kind: u8, comes: &mut bool) {
        self.sorts(ui, now, kind);
        let schema = now.schema();
        let item = |text: &str| {
            let name = schema.numbered(kind, text.trim().parse().ok()?)?;
            now.view().item(&name)
        };
        let looks = |item: ItemId| Looks::of(now, &*now.look(item)?).and_then(|key| now.icon(key));
        let sort = self.sort;
        let offers = |text: &str| of_things(now, (kind, sort), text);
        let offered = |text: &str| looks(item(text)?);
        let read = |text: &str| -> Result<ItemId, String> {
            let is = |i: &ItemId| now.look(*i).is_some_and(|t| copied(&t));
            // What isn't chosen from the list is a number, or all of a name only one has.
            let called = || {
                let found = (now.picture.words).find(&now.view(), &[kind], text, now.at, 2);
                let same = |i: &ItemId| {
                    now.look(*i)
                        .is_some_and(|t| t.title.to_lowercase() == text.trim().to_lowercase())
                };
                let mut found = found.into_iter().filter(same);
                found.next().filter(|_| found.next().is_none())
            };
            let found = item(text).filter(is).or_else(|| called().filter(is));
            found.ok_or_else(|| "Select an entry from the list".to_owned())
        };
        let like = self.making.like.and_then(|i| now.look(i));
        let shown = like.as_ref().map_or_else(String::new, |t| {
            format!("{} ({})", t.title, number_of(&t.own))
        });
        let f = Field::new("like", "Copy from")
            .nothing("Search by name")
            .offers(&offers)
            .offered(&offered);
        let f = match like.as_ref().and_then(|t| looks(t.item)) {
            Some(icon) => f.picture(icon),
            None => f,
        };
        let first = like.is_none() && std::mem::take(comes);
        let f = if first { f.focus() } else { f };
        let a = f.thing_as(ui, &mut self.form, &shown, read);
        if let Some(item) = a.set {
            (self.making.like, self.chose) = (Some(item), true);
            // What it is called comes next.
            *comes = true;
        }
        if let Some(thing) = like.filter(|_| a.go) {
            now.wish(Wish::Choose(thing.item));
        }
    }

    /// The other way to begin: like nothing, or like another after all.
    fn other(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        let words = match self.scratch {
            true => "Start from a copy",
            false => "Start from scratch",
        };
        if draw::link(ui, words).clicked() {
            self.scratch = !self.scratch;
            (self.making.like, self.chose) = (None, false);
        }
    }

    /// What is made of what is `typed`.
    fn read(
        &self,
        now: &Now<'_>,
        kind: u8,
        fields: &[String],
        typed: &BTreeMap<String, String>,
    ) -> Meant {
        let (schema, view) = (now.schema(), now.view());
        let row = |f: &str| typed.get(f).cloned();
        let keys = &schema.kinds[usize::from(kind)].keys;
        let (mut own, mut turns) = (toml::Table::new(), Vec::new());
        for name in fields {
            let text = typed.get(name).map_or("", String::as_str);
            let called = now.picture.words.field(&view, kind, name, now.at);
            let v = match value(now, kind, name, text, &row) {
                Ok(Some(v)) => v,
                Ok(None) if keys.contains(name) => {
                    return Meant::Not(format!("{called} needs a value"));
                }
                Ok(None) => continue,
                Err(why) => return Meant::Not(format!("{called}: {why}")),
            };
            if keys.contains(name) {
                own.insert(name.clone(), v.clone());
            }
            turns.push(Turn {
                field: name.clone(),
                now: Some(v),
                ..Turn::default()
            });
        }
        let item = match schema.name(kind, &own) {
            Ok(item) => item,
            Err(why) => return Meant::Not(why),
        };
        if let Some(there) = view.item(&item) {
            let life = Timeline::of(&view, there, now.world.last());
            let first = life.present.iter().find(|p| p.1).map(|p| usize::from(p.0));
            if let Some(first) = first {
                return Meant::There(there, first);
            }
        }
        let like = self.making.like.map(|i| view.item_name(i).to_owned());
        Meant::New(What::Make {
            fields: view.named_apart(&item, like.as_deref(), now.at, turns),
            item,
            like,
        })
    }
}

/// The types that things of the kind at `kind` are of, where one is of one of a few.
fn sorts_of<'a>(now: &Now<'a>, kind: u8) -> Option<&'a Enum> {
    match now.world.annals.schema.type_of(kind, TYPE, &[]) {
        Some(Type::Name(of)) => now.world.annals.schema.meaning.named(of),
        _ => None,
    }
    .filter(|of| !of.flags)
}

/// The types `all` by what a person calls them, in the order of their words.
fn by_word(of: &Enum, all: Vec<i64>) -> Vec<(String, Option<i64>)> {
    let mut all: Vec<_> = all.into_iter().map(|t| (of.word(t), Some(t))).collect();
    all.sort();
    all
}

/// Whether something of the kind at `kind` is asked for by what it is like: one that is seen in the
/// game has so much to it that hardly anybody begins with nothing.
fn copies(now: &Now<'_>, kind: u8) -> bool {
    have_icons(now, kind) && now.schema().own_number(kind).is_some()
}

/// Something new is mostly made of what there is: how that is done.
fn copy(ui: &mut Ui, now: &Now<'_>) {
    let keys = key_words(&ANOTHER);
    let Some(thing) = now.thing.and_then(|i| now.look(i)) else {
        let words = format!(
            "You can copy an existing piece of content by selecting it and \
                             pressing {keys}."
        );
        draw::weak(ui, words);
        return;
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        draw::weak(ui, "Or start with a copy:");
        if draw::link(ui, &format!("Duplicate {}", thing.title)).clicked() {
            Verb::Another.does(now, &[thing.item]);
        }
        draw::weak(ui, format!("({keys})"));
    });
}

/// The fields a new thing of the kind at `kind` is asked for: what it goes by, of what type it is
/// and its name, those it isn't `like` another in.
fn fields(now: &Now<'_>, kind: u8, like: bool) -> Vec<String> {
    let schema = now.schema();
    let mut out = schema.kinds[usize::from(kind)].keys.clone();
    let typed = schema.type_of(kind, TYPE, &[]).is_some();
    out.extend((typed && !like).then(|| TYPE.to_owned()));
    let of = (schema.one_of(kind)).filter(|_| !like).map(|o| o.0);
    out.extend(
        of.into_iter()
            .chain(schema.names_by(kind))
            .map(str::to_owned),
    );
    let mut seen = Vec::new();
    out.retain(|f| {
        let new = !seen.contains(f);
        seen.push(f.clone());
        new
    });
    out
}

/// What the fields begin with: a number nothing has, and what the thing it is like has in them.
fn begin(
    now: &Now<'_>,
    kind: u8,
    like: Option<&crate::thing::Thing>,
    fields: &[String],
) -> BTreeMap<String, String> {
    let view = now.view();
    let keys = &now.schema().kinds[usize::from(kind)].keys;
    let mut out = BTreeMap::new();
    for name in fields {
        let text = if keys.contains(name) {
            view.new_number(kind).map(|n| {
                let spot = Spot::whole(kind, name);
                (now.picture.words).plain(&view, spot, Val::Int(n), &|_| None)
            })
        } else {
            like.map(|t| now.picture.plain(t, name))
        };
        out.extend(text.map(|t| (name.clone(), t)));
    }
    out
}

/// The value `text` means in the field `name`, of a row in which `row` was typed for the others.
fn value(
    now: &Now<'_>,
    kind: u8,
    name: &str,
    text: &str,
    row: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<toml::Value>, String> {
    // What was typed for another field only matters where that is a number.
    let others = |f: &str| row(f)?.trim().parse().ok().map(Val::Int);
    let spot = Spot::whole(kind, name);
    (now.picture.words).typed(&now.view(), spot, text, &others, now.at)
}
