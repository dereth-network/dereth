//! Another month's look for a thing: the month is chosen, then a creature, or armor, clothing or
//! another thing of the same sort, from pictures of all that month had. What is taken is seen as the
//! month that is worked in will have it, and what of it can't come along is said before anything is
//! changed.

use std::collections::{BTreeMap, BTreeSet};
use std::mem::take;
use std::path::PathBuf;
use std::sync::Arc;

use dereth_artwork::borrow::{symbols, Borrow, What as Left, NAMED};
use dereth_artwork::own::Without;
use dereth_artwork::symbol::Kind;
use dereth_primitives::DataId;
use egui::{pos2, vec2, Align2, CornerRadius, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui};
use egui::{text::LayoutJob, Align, WidgetInfo, WidgetType};
use lyceum_annals::brought::{Borrows, Numbers, Says};
use lyceum_annals::tell::count;
use lyceum_annals::words::dated;
use lyceum_annals::{Act, ItemId, Read as _, State, Stopped, Turn, Val, View, What};
use lyceum_looks::{start, Body};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::theme::{self, Look, PAD};

use super::look::{self, hash};
use super::model::halves;
use super::send::{note, warn};
use super::tried::Trial;
use crate::art::{symbol, New, Sort};
use crate::doer::Order;
use crate::draw;
use crate::files::lack;
use crate::icons::choose::{All, Found, One};
use crate::icons::ICON;
use crate::job::Slot;
use crate::lend::Lent;
use crate::missing;
use crate::panel::{Now, Wish};
use crate::shape::{Given, Rows, CLOTHING, COLOR, MODEL, SHADE};
use crate::thing::{value, Thing};

const MOTIONS: &str = "did.MotionTable";

/// The fields that are borrowed, and the kind of record each names.
const TAKEN: [(&str, Kind); NAMED.len()] = [
    (MODEL, Kind::Setup),
    ("did.PaletteBase", Kind::Palette),
    (MOTIONS, Kind::MotionTable),
    ("did.CombatTable", Kind::CombatTable),
    (CLOTHING, Kind::Clothing),
    ("did.SoundTable", Kind::SoundTable),
    ("did.PhysicsEffectTable", Kind::ScriptTable),
    (ICON, Kind::RenderSurface),
];
/// Those that a thing keeps its own of, when the other has none.
const KEPT: [Kind; 3] = [Kind::SoundTable, Kind::ScriptTable, Kind::RenderSurface];

/// Those that only what lives is given.
const LIVING: [Kind; 4] = [
    Kind::MotionTable,
    Kind::CombatTable,
    Kind::SoundTable,
    Kind::ScriptTable,
];

const CREATURE: &str = "int.CreatureType";
const WORN: &str = "int.ValidLocations";

/// How wide the names of its fields are.
const NAMES: f32 = 70.0;
/// The side of a picture in the page, and how many pixels it is made of.
const SIDE: f32 = 84.0;
const PIXELS: u32 = 128;
/// The room one has with its name below, and how high the title of a group is.
const EACH: f32 = 104.0;
const TALL: f32 = 128.0;
const HEAD: f32 = 28.0;

/// What is borrowed is from this month, as a person calls it.
pub(super) fn from_month(id: &str) -> String {
    dated(id).unwrap_or_else(|| match id {
        "base" => "Launch".to_owned(),
        _ => id.to_owned(),
    })
}

/// All a month has to choose from: the pictures, and the things that look like each.
struct Offers {
    all: All,
    items: Vec<Vec<ItemId>>,
}

/// What those have in common that are one picture: their group, model, clothing and color.
type Alike = (usize, u32, Option<u32>, Option<i64>);

/// One that was chosen: the month it is from, and the thing there.
type Chosen = (usize, ItemId);

/// What borrowing it comes to.
struct Tried {
    given: Arc<Given>,
    body: Option<Body>,
    without: Vec<Without>,
    act: Act,
}

/// What a trial hangs on: what was chosen, the changes there were, the month and its files.
type Key = (Chosen, u64, usize, u32);

/// The page for one thing.
pub(crate) struct Borrowing {
    pub of: ItemId,
    /// Which reading of the other months all this is of.
    turn: u32,
    chosen: Option<Chosen>,
    all: Slot<(usize, u32, ItemId, u64), Arc<Offers>>,
    found: Slot<(usize, u32, ItemId, u64, String), Found>,
    typed: String,
    tried: Slot<Key, Result<Arc<Tried>, String>>,
    form: FormState,
}

impl std::fmt::Debug for Borrowing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Borrowing")
            .field("of", &self.of)
            .field("chosen", &self.chosen)
            .finish_non_exhaustive()
    }
}

/// Whether `thing` can get a look from another month here.
pub(crate) fn can(now: &Now<'_>, thing: &Thing) -> bool {
    let asked = look::why_not(now).is_none() && now.files.are_given() && thing.can_edit();
    asked && look::id_in(now, thing, MODEL).is_some()
}

/// The number `state` has in the field `field`, when it isn't nought.
fn number(view: &View<'_>, state: &State, field: &str) -> Option<u32> {
    let id = value(view, state, field).and_then(Val::int)?;
    u32::try_from(id).ok().filter(|id| *id != 0)
}

/// The color scheme and the shade that `state` has.
fn color_of(view: &View<'_>, state: &State) -> (Option<u32>, Option<f64>) {
    let of = |field| value(view, state, field);
    let scheme = of(COLOR).and_then(Val::int);
    let scheme = scheme.and_then(|n| u32::try_from(n).ok());
    (scheme, of(SHADE).and_then(Val::number))
}

/// What is asked for: things of the sort that `thing` is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sorted {
    /// Whatever lives, of this kind.
    Creature(i64),
    /// What is worn there.
    Worn(i64),
    Other,
}

impl Sorted {
    fn of(view: &View<'_>, state: &State) -> Self {
        let whole = |field| value(view, state, field).and_then(Val::int);
        if let Some(kind) = whole(CREATURE) {
            return Self::Creature(kind);
        }
        match number(view, state, CLOTHING).and(whole(WORN)) {
            Some(at) if at != 0 => Self::Worn(at),
            _ => Self::Other,
        }
    }

    /// The titles of those that are most like it, and of the rest.
    const fn groups(self) -> [&'static str; 2] {
        match self {
            Self::Creature(_) => ["Same creature type", "Other creatures"],
            Self::Worn(_) => ["Same slot", "Other slots"],
            Self::Other => ["Same type", ""],
        }
    }

    /// Which group one of the sort `other` is in; none, when it is nothing of the kind.
    fn group(self, other: Self, same_type: bool) -> Option<usize> {
        match (self, other) {
            (Self::Creature(a), Self::Creature(b)) => Some(usize::from(a != b)),
            // An arrow has a place too, and is no clothing.
            (Self::Worn(a), Self::Worn(b)) => same_type.then_some(usize::from(a != b)),
            (Self::Other, Self::Other) => same_type.then_some(0),
            _ => None,
        }
    }
}

impl Offers {
    /// What the month of `lent` at `at` has for a thing of the sort `sort` and the type `own`, as
    /// its files `given` show it.
    fn of(lent: &Lent, at: usize, given: &Given, (sort, own): (Sorted, &str)) -> Self {
        let view = lent.picture.view();
        let kinds = view.annals.schema.classes();
        let items = kinds.map_or(&[][..], |k| view.annals.of_kind(k));
        let looks = view.at(items, at, |item, state: &State| {
            let setup = number(&view, state, MODEL)?;
            let type_of = value(&view, state, "type").and_then(|v| v.str().map(str::to_owned));
            let same = type_of.as_deref() == Some(own);
            let group = sort.group(Sorted::of(&view, state), same)?;
            let clothing = number(&view, state, CLOTHING);
            let color = value(&view, state, COLOR).and_then(Val::int);
            Some(((group, setup, clothing, color), item))
        });
        // A person's look is what they wear.
        let mut person: BTreeMap<u32, bool> = BTreeMap::new();
        let mut is_one = |setup: u32| {
            *person.entry(setup).or_insert_with(|| {
                let people = |files: &_| !start::people(files, setup).is_empty();
                !given.wardrobe.has(setup) || given.wardrobe.read(people)
            })
        };
        let living = matches!(sort, Sorted::Creature(_));
        let mut by: BTreeMap<Alike, Vec<ItemId>> = BTreeMap::new();
        for (look, item) in looks {
            if living && is_one(look.1) {
                continue;
            }
            by.entry(look).or_default().push(item);
        }
        let title = |i: &ItemId| lent.picture.words.title(&view, *i, at);
        let mut all: Vec<(usize, Vec<(String, ItemId)>)> = by
            .into_iter()
            .map(|(look, items)| {
                let mut named: Vec<_> = items.iter().map(|i| (title(i), *i)).collect();
                named.sort();
                (look.0, named)
            })
            .collect();
        all.sort();
        let (mut ones, mut items) = (Vec::new(), Vec::new());
        for (i, (group, named)) in (0..).zip(all) {
            let (users, its): (Vec<_>, Vec<_>) = named.into_iter().unzip();
            ones.push(One {
                id: i,
                group,
                users,
            });
            items.push(its);
        }
        let [same, others] = sort.groups();
        let groups = [same, others, "", ""].map(str::to_owned);
        Self {
            all: All { ones, groups },
            items,
        }
    }
}

/// What the thing `item` of the month of `lent` at `at` looks like there, without what it holds or
/// wears: that stays behind. What is worn is seen on a person; `small`, only where that is covered.
fn there(lent: &Lent, at: usize, item: ItemId, given: &Given, small: bool) -> Option<Body> {
    let view = lent.picture.view();
    let state = view.state(item, at);
    if !matches!(Sorted::of(&view, &state), Sorted::Creature(_)) {
        let worn = number(&view, &state, CLOTHING);
        let on = if small { start::piece } else { start::worn_in };
        let (scheme, shade) = color_of(&view, &state);
        let worn = worn.and_then(|t| given.wardrobe.read(|f| on(f, t, scheme, shade)));
        if worn.is_some() {
            return worn;
        }
    }
    let mut rows = Rows::read(&view, (view.kind_of(item), &state), at);
    rows.of.wields.clear();
    given.body(&rows)
}

/// What is asked of a trial.
struct Asks {
    lent: Arc<Lent>,
    from: Chosen,
    given: Arc<Given>,
    of: ItemId,
    trial: Trial,
    title: String,
}

impl Asks {
    /// The look laid over the month: what it is there, and the change that brings it.
    fn answer(self) -> Result<Tried, String> {
        let (at, item) = self.from;
        let view = self.lent.picture.view();
        let state = view.state(item, at);
        let mut named: BTreeMap<Kind, u32> = TAKEN
            .iter()
            .filter_map(|(field, kind)| Some((*kind, number(&view, &state, field)?)))
            .filter(|(_, id)| self.given.wardrobe.has(*id))
            .collect();
        // What is worn stays in the palette of whoever wears it, by its number: under another no dye
        // would reach it.
        let mut palette = None;
        if !matches!(Sorted::of(&view, &state), Sorted::Creature(_)) {
            named.retain(|kind, _| !LIVING.contains(kind));
            let people = self.trial.given.wardrobe.read(start::person);
            let people = people.map(|(_, looks)| looks.palette_id.raw());
            if people.is_some() && named.get(&Kind::Palette).copied() == people {
                palette = named.remove(&Kind::Palette);
            }
        }
        let from = view.annals.layers[at].id.clone();
        let mine = self.trial.picture.view();
        let new = New::called(&mine, (self.trial.at, None), &self.title)?;
        let pack = &self.trial.pack.0;
        let called = symbol(pack, &new.name);
        // What was borrowed already is taken again.
        let art = self.trial.picture.art();
        let had = art.listed(Sort::Look).into_iter().find_map(|o| {
            let lent = o.lent.as_ref()?;
            let is: BTreeSet<u32> = lent.named.iter().copied().collect();
            let same = lent.from == from && is == named.values().copied().collect();
            let all = named.keys().all(|k| lent.ids.contains_key(k));
            let here = usize::from(o.place.layer) <= self.trial.at;
            (same && all && here).then(|| lent.ids.clone())
        });
        let mut files = BTreeMap::new();
        let mut borrowed = Borrows::new();
        if had.is_none() {
            let asked = Borrow {
                symbol: called.clone(),
                from: from.clone(),
                named: named.values().copied().map(DataId).collect(),
            };
            let found = self.lent.months.find(at, &asked)?;
            // The files of the other month may have been read since.
            self.trial.months.look_again();
            let text = row(&new.name, &self.title, &from, named.values());
            files.insert(new.path.clone(), text);
            borrowed.insert(called.clone(), found);
        }
        let over = files.iter().map(|(p, t)| (p.clone(), t.as_bytes().into()));
        let (month, own) = self.trial.with_lent(over.collect(), &borrowed)?;
        let mut numbers = Numbers::new();
        for (kind, name) in borrowed
            .get(&called)
            .iter()
            .flat_map(|b| symbols(&called, b))
        {
            if let Some(id) = own.lock.get(kind, &name) {
                let of = numbers.entry(kind.name().to_owned()).or_default();
                of.insert(name, id);
            }
        }
        let id = |kind: Kind| match &had {
            Some(ids) => ids.get(&kind).copied(),
            None => own.lock.get(kind, &called),
        };
        let mut ids: BTreeMap<Kind, u32> =
            named.keys().filter_map(|k| Some((*k, id(*k)?))).collect();
        ids.extend(palette.map(|p| (Kind::Palette, p)));
        let thing = Thing::of(&self.trial.picture, self.of, self.trial.at);
        let thing = thing.ok_or("it isn't in this month")?;
        let living = matches!(Sorted::of(&view, &state), Sorted::Creature(_));
        let fields = self.fields((&thing, living), &ids, (&view, &state));
        let mut all: Vec<What> = files
            .into_iter()
            .map(|(path, text)| What::File {
                path,
                was: None,
                now: Some(Says::Text(text)),
                numbers: numbers.clone(),
                borrowed: borrowed.clone(),
            })
            .collect();
        all.push(What::Set {
            item: thing.own.clone(),
            fields,
        });
        let given = self.trial.given(&month)?;
        let without = month.without().iter().filter(|w| w.symbol == called);
        Ok(Tried {
            body: self.here(&ids, &given, (&view, &state)),
            without: without.cloned().collect(),
            act: Act {
                month: mine.annals.layers[self.trial.at].id.clone(),
                title: format!("Look from {}: {}", self.lent.month(at), self.title),
                what: What::Several(all),
                ..Act::default()
            },
            given,
        })
    }

    /// What its fields become, whose records are those of `ids` and whose colors are those of the
    /// thing that stands as `like`.
    fn fields(
        &self,
        (thing, living): (&Thing, bool),
        ids: &BTreeMap<Kind, u32>,
        like: (&View<'_>, &State),
    ) -> Vec<Turn> {
        let picture = &self.trial.picture;
        let mut out = Vec::new();
        let mut turn = |field: &str, v: Option<toml::Value>| {
            out.extend(picture.turn(thing, field, v));
        };
        for (field, kind) in TAKEN {
            match ids.get(&kind) {
                Some(id) => turn(field, Some(i64::from(*id).into())),
                None if KEPT.contains(&kind) || !living && LIVING.contains(&kind) => {}
                None => turn(field, None),
            }
        }
        let color = value(like.0, like.1, COLOR).and_then(Val::int);
        turn(COLOR, color.map(Into::into));
        let shade = value(like.0, like.1, SHADE).and_then(Val::number);
        turn(SHADE, shade.map(Into::into));
        out
    }

    /// What it looks like from the files `given`, as what stands as `like` with the records `ids`.
    fn here(
        &self,
        ids: &BTreeMap<Kind, u32>,
        given: &Given,
        like: (&View<'_>, &State),
    ) -> Option<Body> {
        let of = |kind| ids.get(&kind).copied();
        if !matches!(Sorted::of(like.0, like.1), Sorted::Creature(_)) {
            let (scheme, shade) = color_of(like.0, like.1);
            let worn = |t| given.wardrobe.read(|f| start::worn_in(f, t, scheme, shade));
            let worn = of(Kind::Clothing).and_then(worn);
            if worn.is_some() {
                return worn;
            }
        }
        let kind = like.0.kind_of(self.from.1);
        let mut rows = Rows::read(like.0, (kind, like.1), self.from.0);
        rows.of.wields.clear();
        rows.motions = of(Kind::MotionTable);
        let look = &mut rows.of.look;
        look.setup = of(Kind::Setup);
        look.clothing_base = of(Kind::Clothing);
        look.palette_base = of(Kind::Palette);
        given.body(&rows)
    }
}

/// The row that borrows `records` from the month `from`.
fn row<'a>(name: &str, title: &str, from: &str, records: impl Iterator<Item = &'a u32>) -> String {
    let text = |s: &str| toml::Value::String(s.to_owned()).to_string();
    let records: Vec<String> = records.map(|id| format!("0x{id:08X}")).collect();
    format!(
        "[[borrowed]]\nname = {}\ntitle = {}\nfrom = {}\nrecords = [{}]\n",
        text(name),
        text(title),
        text(from),
        records.join(", ")
    )
}

/// What of it can't come along from the month `from` to the month `to`, a sentence for each way it is
/// less there.
fn left(all: &[Without], from: &str, to: &str) -> Vec<String> {
    let (mut moves, mut sounds, mut effects, mut missing) = (0, 0, 0, 0);
    let (mut bodies, mut sharper, mut colors) = (false, false, false);
    for w in all {
        match w.left_out.what {
            Left::Motion(_) => moves += 1,
            Left::Sound(_) => sounds += 1,
            Left::Script(_) => effects += 1,
            Left::Missing(_) => missing += 1,
            Left::Part { .. } | Left::Bodies(_) => bodies = true,
            Left::LargerPicture(_) => sharper = true,
            Left::Colors => colors = true,
        }
    }
    let many = [(moves, "animation"), (sounds, "sound"), (effects, "effect")];
    let many: Vec<String> = (many.into_iter().filter(|m| m.0 > 0))
        .map(|(n, one)| count(n, one))
        .collect();
    let mut out = Vec::new();
    if !many.is_empty() {
        let many = many.join(", ");
        out.push(format!("Left out, because {to} doesn't have them: {many}."));
    }
    if missing > 0 {
        let many = count(missing, "file");
        out.push(format!("{many} of it were missing in {from} already."));
    }
    if bodies {
        out.push(format!("Bodies that {to} doesn't have can't wear it."));
    }
    if sharper {
        out.push(format!("Textures will look less sharp than in {from}."));
    }
    if colors {
        out.push(format!(
            "Some colors will look slightly different from {from}."
        ));
    }
    out
}

impl Borrowing {
    pub fn new(of: ItemId) -> Self {
        Self {
            of,
            turn: 0,
            chosen: None,
            all: Slot::default(),
            found: Slot::default(),
            typed: String::new(),
            tried: Slot::default(),
            form: FormState::default(),
        }
    }

    pub fn title(&self, now: &Now<'_>) -> String {
        let title = now.look(self.of).map(|t| t.title.clone());
        title.map_or_else(|| "Borrow Look".to_owned(), |t| format!("{t}: Borrow Look"))
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let inner = ui.max_rect().shrink2(vec2(PAD * 2.0, PAD));
        let mut page = draw::area(ui, inner);
        let ui = &mut page;
        ui.spacing_mut().item_spacing.y = 6.0;
        draw::title(ui, "Borrow Look");
        if let Some(why) = look::why_not(now) {
            return note(ui, why);
        }
        let Some(thing) = now.look(self.of).filter(|t| t.can_edit()) else {
            return note(ui, "It isn't in this month.");
        };
        let living = {
            let view = now.view();
            matches!(Sorted::of(&view, &thing.state), Sorted::Creature(_))
        };
        let what = match living {
            true => {
                "model, colors, animations, sounds, effects and icon. Everything else, like size \
                     and stats, stays as it is"
            }
            false => "model, colors and icon. Everything else stays as it is",
        };
        let title = &thing.title;
        note(
            ui,
            &format!("Gives {title} a look from another month: {what}."),
        );
        let lent = now.files.lends.borrow_mut().world(now);
        let lent = match lent {
            Ok(Some(lent)) => lent,
            Ok(None) => {
                let (read, all) = now.files.lends.borrow().far();
                let words = match all {
                    0 => "Loading the months…".to_owned(),
                    all => format!("Loading the months: {read} of {all} files"),
                };
                return drop(draw::weak(ui, words));
            }
            Err(why) => return warn(ui, &format!("The other months can't be read: {why}.")),
        };
        if self.turn != lent.turn {
            let (typed, form) = (take(&mut self.typed), take(&mut self.form));
            *self = Self {
                turn: lent.turn,
                typed,
                form,
                ..Self::new(self.of)
            };
        }
        let (fields, picture) = halves(ui);
        let mut column = draw::area(ui, fields);
        let given = self.chooses(&mut column, now, &thing, &lent);
        let Some(given) = given else {
            return;
        };
        let mut beside = draw::area(ui, picture);
        match self.chosen {
            Some(chosen) => self.takes(&mut beside, now, &thing, (&lent, given, chosen)),
            None => note(&mut beside, "Select a picture to see it here."),
        }
    }

    /// The month, and what it has to choose from. The month's files, once they are here.
    fn chooses(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        thing: &Thing,
        lent: &Arc<Lent>,
    ) -> Option<Arc<Given>> {
        self.form.about("another month's look");
        (self.form.names, self.form.from) = (NAMES, 0.0);
        let here = &now.world.annals.layers[now.at].id;
        let layers = lent.picture.world.annals.layers.iter().enumerate();
        let others: Vec<usize> = layers.filter(|l| l.1.id != *here).map(|l| l.0).collect();
        let names: Vec<&str> = others.iter().map(|i| lent.month(*i)).collect();
        let last = now.files.lends.borrow().at;
        let is = others.iter().position(|i| Some(*i) == last);
        let mut field = Field::new("month", "Month")
            .hint("Type a month or a year")
            .ordered();
        if last.is_none() {
            field = field.nothing("Choose a month");
        }
        let answer = field.one_of(ui, &mut self.form, is, &names);
        if let Some(at) = answer.set.and_then(|i| others.get(i)) {
            now.files.lends.borrow_mut().at = Some(*at);
            self.chosen = None;
        }
        if let Some(stopped) = &lent.picture.world.annals.stopped {
            Self::misses(ui, now, stopped);
        }
        let at = is.and_then(|i| others.get(i).copied())?;
        if let Some(said) = lack(&lent.months, at, lent.month(at)) {
            if !lent.months.is_wanted(at) {
                lent.months.want(&[at]);
            }
            ui.add_space(4.0);
            note(ui, &format!("{}.", said.words.trim_end_matches('.')));
            if let Some(act) = said.act {
                if draw::main_button(ui, act.words(), true).clicked() {
                    act.on(&lent.months, at, &[at]);
                }
            }
            return None;
        }
        // Who wears what is asked of the same tools as for the month that is worked in.
        let own = now.shapes.borrow_mut().given(now);
        let own = match own {
            Ok(own) => own,
            Err(said) => {
                look::says(ui, now, &said);
                return None;
            }
        };
        let given = match own {
            Some(own) => now.files.lends.borrow_mut().given(now, (lent, at), &own),
            None => Ok(None),
        };
        let given = match given {
            Ok(Some(given)) => given,
            Ok(None) => {
                draw::weak(ui, "Loading…");
                return None;
            }
            Err(said) => {
                warn(ui, &said.words);
                return None;
            }
        };
        self.pictures(ui, now, thing, (lent, at, &given));
        Some(given)
    }

    /// Says that there are later months, which aren't here, and how to have them.
    fn misses(ui: &mut Ui, now: &Now<'_>, stopped: &Stopped) {
        let mut lends = now.files.lends.borrow_mut();
        ui.add_space(4.0);
        note(ui, &missing::words(stopped));
        if !stopped.lacks.missing {
            return;
        }
        if let Some(why) = &lends.couldnt {
            warn(ui, &format!("Couldn't download it: {why}."));
        }
        if let Some(getting) = lends.getting() {
            ui.horizontal(|ui| missing::far(ui, getting));
        } else if lends.can_get() && ui.button("Download").clicked() {
            lends.get();
            ui.ctx().request_repaint();
        }
        ui.add_space(4.0);
    }

    /// The pictures of what the month has.
    fn pictures(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        thing: &Thing,
        (lent, at, given): (&Arc<Lent>, usize, &Arc<Given>),
    ) {
        let (sort, own) = {
            let view = now.view();
            let own = value(&view, &thing.state, "type").and_then(|v| v.str().map(str::to_owned));
            (Sorted::of(&view, &thing.state), own.unwrap_or_default())
        };
        let key = (at, given.n, thing.item, now.picture.revision);
        {
            let (lent, given) = (Arc::clone(lent), Arc::clone(given));
            self.all.want(now.jobs, &key, move || {
                Arc::new(Offers::of(&lent, at, &given, (sort, &own)))
            });
        }
        let field = Field::new("search", "Search").nothing("Name");
        let answer = field.text(ui, &mut self.form, &self.typed);
        let typed = self.form.typed("search").map(str::to_owned);
        if let Some(text) = answer.set {
            self.typed = text;
        }
        let typed = typed.unwrap_or_else(|| self.typed.clone());
        if matches!(sort, Sorted::Creature(_)) {
            note(
                ui,
                "People aren't listed. Their look is their clothing: borrow that instead.",
            );
        }
        let Some(offers) = self.all.get().cloned().filter(|_| self.all.has(&key)) else {
            return drop(draw::weak(ui, "Loading…"));
        };
        let asked = (key.0, key.1, key.2, key.3, typed.clone());
        {
            let offers = Arc::clone(&offers);
            self.found
                .want(now.jobs, &asked, move || Found::of(&offers.all, &typed));
        }
        let Some(found) = self.found.get() else {
            return;
        };
        if found.ones.is_empty() {
            return drop(draw::weak(ui, "Nothing found."));
        }
        let mut chosen = None;
        let across = {
            let wide = ui.available_width() - 12.0;
            (1_u8..=12).rev().find(|n| f32::from(*n) * EACH <= wide)
        };
        let across = usize::from(across.unwrap_or(1));
        // Each line: how far down it is, and its title or the pictures in it.
        let (mut lines, mut y, mut first) = (Vec::new(), 0.0, 0);
        for (title, n) in offers.all.groups.iter().zip(found.groups) {
            if n == 0 {
                continue;
            }
            lines.push((y, Line::Title(title)));
            y += HEAD;
            for from in (first..first + n).step_by(across) {
                lines.push((y, Line::Ones(from..(from + across).min(first + n))));
                y += TALL;
            }
            first += n;
        }
        ScrollArea::vertical()
            .id_salt(("another month's looks", at))
            .auto_shrink(false)
            .show_viewport(ui, |ui, view| {
                ui.set_height(y);
                let top = ui.max_rect().min;
                for (y, line) in &lines {
                    if *y > view.max.y || *y + TALL < view.min.y {
                        continue;
                    }
                    let at_y = top.y + y;
                    match line {
                        Line::Title(title) => {
                            let ink = Look::of(ui).weak;
                            let place = pos2(top.x, at_y + HEAD * 0.5);
                            let all = Rect::from_min_size(pos2(top.x, at_y), vec2(EACH, HEAD));
                            let r = ui.interact(all, ui.id().with(title), Sense::hover());
                            r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, *title));
                            let painter = ui.painter();
                            painter.text(place, Align2::LEFT_CENTER, title, theme::text(), ink);
                        }
                        Line::Ones(ones) => {
                            let mut x = top.x;
                            for i in ones.clone() {
                                let (one, by) = found.ones[i];
                                let rect = Rect::from_min_size(pos2(x, at_y), vec2(EACH, TALL));
                                x += EACH;
                                let Some(item) = offers.items[one].get(by.unwrap_or(0)) else {
                                    continue;
                                };
                                let name = offers.all.ones[one].says(by);
                                let is = self.chosen == Some((at, *item));
                                let image = {
                                    let (lent, its) = (Arc::clone(lent), Arc::clone(given));
                                    let key = hash(&("borrowed", lent.turn, given.n, *item));
                                    let item = *item;
                                    let of = move || there(&lent, at, item, &its, true);
                                    let mut shapes = now.shapes.borrow_mut();
                                    shapes.small_of((key, PIXELS), Some(given), of)
                                };
                                if one_of(ui, rect, (&name, is), image) {
                                    chosen = Some((at, *item));
                                }
                            }
                        }
                    }
                }
            });
        self.chosen = chosen.or(self.chosen);
    }

    /// The one that was chosen: what it will look like, what stays behind, and the button.
    fn takes(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        thing: &Thing,
        (lent, given, chosen): (&Arc<Lent>, Arc<Given>, Chosen),
    ) {
        let (at, item) = chosen;
        let title = {
            let view = lent.picture.view();
            lent.picture.words.title(&view, item, at)
        };
        let own = now.shapes.borrow_mut().given(now).ok().flatten();
        let (Some(own), Some(months)) = (own, now.files.months(now)) else {
            return;
        };
        let key = (chosen, now.picture.revision, now.at, own.n);
        let asks = Asks {
            lent: Arc::clone(lent),
            from: chosen,
            given: Arc::clone(&given),
            of: thing.item,
            title: title.clone(),
            trial: Trial {
                months,
                picture: Arc::clone(now.picture),
                at: now.at,
                pack: pack(now),
                given: own,
            },
        };
        self.tried
            .want(now.jobs, &key, move || asks.answer().map(Arc::new));
        let broken = self.tried.is_broken(&key);
        let tried = self.tried.get().filter(|_| self.tried.has(&key)).cloned();
        let rest = ui.available_rect_before_wrap();
        let (view, foot) = draw::cut(rest, rest.height() - 170.0);
        let about = hash(&("borrowed", chosen));
        let (files, body) = match &tried {
            Some(Ok(tried)) => (Arc::clone(&tried.given), tried.body.clone()),
            _ => {
                let body = there(lent, at, item, &given, false);
                (given, body)
            }
        };
        now.shapes
            .borrow_mut()
            .on_page(ui, view, (about, body), Some(files), &title);
        let mut foot = draw::area(ui, foot);
        let ui = &mut foot;
        ui.add_space(6.0);
        let from = lent.month(at);
        draw::say(
            ui,
            format!("{title} from {from}"),
            theme::text(),
            Look::of(ui).text,
        );
        let tried = match tried {
            _ if broken => {
                return warn(ui, "This look can't be borrowed: unexpected error.");
            }
            None => return drop(draw::weak(ui, "Checking what can come along…")),
            Some(Err(why)) => return warn(ui, &format!("This look can't be borrowed: {why}.")),
            Some(Ok(tried)) => tried,
        };
        let lines = left(&tried.without, from, now.month(now.at));
        if lines.is_empty() {
            note(ui, "All of it can be used in this month.");
        }
        for line in lines {
            note(ui, &line);
        }
        ui.add_space(4.0);
        if draw::main_button(ui, "Use This Look", !now.is_busy()).clicked() {
            now.order(Order::Do(tried.act.clone()), true);
            now.wish(Wish::Back);
        }
    }
}

/// A line of the pictures.
enum Line<'a> {
    Title(&'a str),
    Ones(std::ops::Range<usize>),
}

/// The pack that new files of the month go to, and its folder.
fn pack(now: &Now<'_>) -> (String, PathBuf) {
    let view = now.view();
    match view.last_home(now.at) {
        Some(p) => (view.pack(p).name.clone(), view.pack(p).dir.clone()),
        None => {
            let name = view.next_pack(now.at);
            (name.clone(), PathBuf::from(name))
        }
    }
}

/// Draws one of the pictures in `rect`, with its name below. Whether it was pressed.
fn one_of(
    ui: &Ui,
    rect: Rect,
    (name, is): (&str, bool),
    image: Option<lyceum_widgets::Image>,
) -> bool {
    let look = Look::of(ui);
    let r = ui.interact(
        rect,
        ui.id().with(("one", rect_key(rect), name)),
        Sense::click(),
    );
    r.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, is, name));
    let at = Rect::from_min_size(
        pos2(rect.center().x - SIDE * 0.5, rect.min.y + 3.0),
        vec2(SIDE, SIDE),
    );
    let round = CornerRadius::same(theme::ROUND);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(at, round, look.panel);
    if let Some(image) = image {
        image.paint(&painter, at);
    }
    if is || r.hovered() || r.has_focus() {
        let ink = if is { look.accent } else { look.weak };
        painter.rect_stroke(at, round, Stroke::new(1.5, ink), StrokeKind::Outside);
    }
    let place = Rect::from_min_max(pos2(rect.min.x + 4.0, at.max.y + 2.0), rect.max);
    let mut words = LayoutJob::simple(name.to_owned(), theme::text(), look.text, place.width());
    words.halign = Align::Center;
    words.wrap.max_rows = 2;
    let words = ui.painter().layout_job(words);
    painter.galley(place.center_top(), words, look.text);
    r.on_hover_text(name).clicked()
}

fn rect_key(rect: Rect) -> (u32, u32) {
    (rect.min.x.to_bits(), rect.min.y.to_bits())
}
