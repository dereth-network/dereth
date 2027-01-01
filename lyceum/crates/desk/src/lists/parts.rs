//! The parts of one entry of a list, as a small form.

use egui::Ui;
use lyceum_annals::amend::At;
use lyceum_annals::odds::{Chance, Drawn, Odds};
use lyceum_annals::value::{encode, Table};
use lyceum_annals::{Entries, ListOf, Type, Val};
use lyceum_widgets::field::{Field, FormState};

use super::edit::Set;
use super::odds;
use crate::offers::of_spot;
use crate::panel::Now;
use crate::thing::{value, Thing};
use crate::typed::{about, Held};

/// How an entry is drawn, and how likely it was before when that was another.
type Likely<'a> = (&'a Odds, &'a Drawn, Option<Chance>);

/// How wide the names of the parts are.
const NAMES: f32 = 118.0;

/// What a person makes of an entry.
#[derive(Clone, Debug)]
pub(super) enum Made {
    Part(Set),
    Chance(Chance),
}

/// How likely the entry is that is drawn as `d` says, and what the person makes of that.
fn chance(
    ui: &mut Ui,
    form: &mut FormState,
    thing: &Thing,
    (odds, d, was): Likely<'_>,
) -> Option<Chance> {
    let hint = match odds.has_always() {
        true => "A percentage, or Always",
        false => "A percentage",
    };
    let mut f = Field::new(odds::CHANCE, "Chance").hint(hint);
    if !thing.can_edit() || d.nothing || d.chance.is_none() {
        f = f.locked();
    }
    let before = was.map(|w| w.to_string());
    if let Some(was) = &before {
        f = f.was(was.as_str());
    }
    let shown = d.chance.map_or_else(String::new, |c| c.to_string());
    let made = f.text_as(ui, form, &shown, Chance::read);
    made.set.or(was.filter(|_| made.put_back))
}

/// The parts of the entry that is open: worked out when that is another, or reads otherwise.
#[derive(Debug, Default)]
pub(super) struct Parts {
    laid: Option<Laid>,
    /// Those the person asked for, though the entry hasn't got them or they are as they always
    /// are; the last of them has the keyboard next.
    asked: Vec<String>,
    comes: bool,
}

/// Which entry the parts are of: its thing and its place, as it is in one picture.
type Key = (ListOf, At, u64, usize);

#[derive(Debug)]
struct Laid {
    key: Key,
    /// The entry, its parts by their names also where it is written as one alone.
    entry: toml::Table,
    lines: Vec<Part>,
    /// The parts it can have besides, by their names and as a person calls them.
    more: Vec<(String, String)>,
}

#[derive(Debug)]
struct Part {
    name: String,
    title: String,
    held: Held,
    /// What it was, as a person reads it, and as a value.
    was: Option<(String, Option<toml::Value>)>,
    there: bool,
    /// Nothing can be said of the entry without it.
    sort: bool,
    /// It says what the entry is about.
    main: bool,
}

/// `entry` as a table: one written as its one part alone has that by its name.
pub(super) fn whole(entry: &toml::Value, one: Option<&str>) -> toml::Table {
    match entry {
        toml::Value::Table(t) => t.clone(),
        v => one.map(|n| (n.to_owned(), v.clone())).into_iter().collect(),
    }
}

pub(super) fn kept(t: &toml::Table) -> Vec<u8> {
    let mut out = Vec::new();
    encode(&toml::Value::Table(t.clone()), &mut out);
    out
}

pub(super) fn table(kept: &[u8]) -> Option<Table<'_>> {
    Val::read(kept).table()
}

impl Parts {
    /// Draws the parts of the entry `at` of the list `of`, which is `entry` and was `was`;
    /// `drawn`: how likely it is; `comes`: the keyboard comes to them. Answers what the person makes of
    /// one.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        form: &mut FormState,
        (now, thing): (&Now<'_>, &Thing),
        (of, at): (&ListOf, &At),
        (entry, was): (&toml::Value, Option<&toml::Value>),
        (drawn, comes): (Option<Likely<'_>>, bool),
    ) -> Option<Made> {
        (form.names, form.from) = (NAMES, 0.0);
        about(form, now, (thing.item, of, at, now.at));
        let key = (of.clone(), at.clone(), now.picture.revision, now.at);
        let same = |k: &Key| k.0 == key.0 && k.1 == key.1 && k.3 == key.3;
        if !self.laid.as_ref().is_some_and(|l| same(&l.key)) {
            self.asked.clear();
        }
        if self.laid.as_ref().is_none_or(|l| l.key != key) {
            let odds = drawn.map(|d| d.0).filter(|o| o.says(entry));
            self.laid = Some(self.lay(now, thing, key, (entry, was), odds));
        }
        let laid = self.laid.as_ref()?;
        let mut out: Option<Made> = None;
        ui.spacing_mut().item_spacing.y = 1.0;
        let view = now.view();
        let row = |f: &str| value(&view, &thing.state, f);
        let entries = || Entries::new(&view, &now.picture.words, thing.month, of);
        // The keyboard comes to what the entry is about, else to the first there is.
        let first = laid.lines.iter().position(|p| p.main).unwrap_or(0);
        let newest = std::mem::take(&mut self.comes);
        let newest = self.asked.last().filter(|_| newest);
        for (i, p) in laid.lines.iter().enumerate() {
            let mut f = Field::new(p.name.as_str(), p.title.as_str()).hint(p.name.as_str());
            if (comes && i == first) || newest == Some(&p.name) {
                f = f.focus();
            }
            if let Some((was, _)) = &p.was {
                f = f.was(was.as_str());
            }
            if p.there && !p.sort {
                f = f.optional();
            }
            if !p.held.is_broken() {
                f = f.brief();
            }
            if !thing.can_edit() {
                f = f.locked();
            }
            let reads = |text: &str| entries().value(&laid.entry, &p.name, text, &row);
            let offers = |text: &str| {
                let kept = kept(&laid.entry);
                let entries = entries();
                table(&kept).map_or_else(Vec::new, |t| {
                    of_spot(now, thing, entries.spot(t, &p.name), text)
                })
            };
            let typed = p.held.show(ui, form, now, f, (&reads, &offers));
            if typed.put_back {
                let was = p.was.as_ref().and_then(|w| w.1.clone());
                out = Some(Made::Part((p.name.clone(), was)));
            } else if let Some(v) = typed.set {
                out = Some(Made::Part((p.name.clone(), v)));
            }
            if let Some(drawn) = drawn.filter(|_| i == first) {
                out = chance(ui, form, thing, drawn).map(Made::Chance).or(out);
            }
        }
        if thing.can_edit() && !laid.more.is_empty() {
            let names: Vec<&str> = laid.more.iter().map(|m| m.1.as_str()).collect();
            let f = Field::new("another part", "Add").nothing("Select a field");
            if let Some(i) = f.one_of(ui, form, None, &names).set {
                let name = laid.more[i].0.clone();
                let of = of.parts(now.schema()).unwrap_or_default().into_iter();
                let yes = of.into_iter().any(|p| p.0 == name && p.1 == Type::YesNo);
                if yes && !laid.entry.contains_key(&name) {
                    // A part that says yes or no is given to say yes.
                    out = Some(Made::Part((name.clone(), Some(true.into()))));
                }
                self.asked.push(name);
                (self.comes, self.laid) = (true, None);
                ui.ctx().request_repaint();
            }
        }
        out
    }

    fn lay(
        &self,
        now: &Now<'_>,
        thing: &Thing,
        key: Key,
        (entry, was): (&toml::Value, Option<&toml::Value>),
        odds: Option<&Odds>,
    ) -> Laid {
        let view = now.view();
        let row = |f: &str| value(&view, &thing.state, f);
        let entries = Entries::new(&view, &now.picture.words, thing.month, &key.0);
        let one = entries.one();
        let entry = whole(entry, one);
        let own = kept(&entry);
        let was = was.map(|w| kept(&whole(w, one)));
        let was = was.as_deref().and_then(table);
        let (mut lines, mut more) = (Vec::new(), Vec::new());
        if let Some(t) = table(&own) {
            let usual = entries.habit().like(t);
            for p in entries.parts(t) {
                let v = t.get(&p.name);
                let then = was.map(|w| w.get(&p.name));
                let same = |then: Option<Val<'_>>| match (then, v) {
                    (Some(a), Some(b)) => a.same(b),
                    (a, b) => a.is_none() && b.is_none(),
                };
                let before = then.filter(|w| !same(*w)).map(|w| match (w, was) {
                    (Some(v), Some(t)) => {
                        (entries.shown(t, &p.name, v, &row).text, Some(v.to_toml()))
                    }
                    _ => ("none".to_owned(), None),
                });
                // How likely it is stands there in percent.
                let said = odds.is_some_and(|o| o.part == p.name);
                if (said || (!p.shown && before.is_none())) && !self.asked.contains(&p.name) {
                    more.push((p.name, p.word));
                    continue;
                }
                let spot = entries.spot(t, &p.name);
                let held = Held::of(now.picture, &view, spot, v, &row, thing.month);
                lines.push(Part {
                    held: held.roomy(),
                    title: p.word,
                    was: before,
                    there: p.there,
                    sort: entries.habit().sort.as_deref() == Some(&p.name),
                    main: usual.main.first() == Some(&p.name),
                    name: p.name,
                });
            }
        }
        Laid {
            key,
            entry,
            lines,
            more,
        }
    }
}
