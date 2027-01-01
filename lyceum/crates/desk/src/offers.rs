//! What a person may mean by what they are typing: offered under the cell, the form's line or the
//! question they type in.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use lyceum_annals::asking::{Meant, Part};
use lyceum_annals::tell::number;
use lyceum_annals::timeline::Seen;
use lyceum_annals::typing::{Around, Row};
use lyceum_annals::words::Spot;
use lyceum_annals::{Ask, Asking, Atlas, ItemId, Lines, Read, Site, Type};
use lyceum_widgets::question::Offers;
use lyceum_widgets::{Chip, Mark, Offer};

use crate::doer::Picture;
use crate::panel::Now;
use crate::stands::numbered;
use crate::taste;
use crate::thing::{number_of, value, Thing};

/// So many fields, words or things are offered in a question.
const FEW: usize = 12;
/// So many values are offered for a field: every word of the longest lists there are.
const MOST: usize = 400;
/// So many things are offered for one, which are found by a few letters of their names.
const THINGS: usize = 40;

/// So many fields are told of each thing one may choose to copy: its type, and its level.
const KNOWN: usize = 2;
/// So many of their fields tell things of one name apart at most.
const TELLING: usize = 3;

/// So many places are offered on a map before anything else.
const PLACES: usize = 5;
/// Places are offered from so many letters on.
const LETTERS: usize = 2;

/// What all that is offered is made of: another when the world is, once its month is counted, and
/// once its places are known by their names.
pub(crate) fn made(now: &Now<'_>) -> u64 {
    let places = now.sight.borrow().has_names(now.at);
    now.picture.revision << 2 | u64::from(now.counts().is_some()) << 1 | u64::from(places)
}

/// What may be meant by the part of the question `text` that ends at the byte `at`. On a map
/// (`maps`) the name of a place is enough to be led there. Where nothing need be typed after one,
/// Enter takes it and asks, and Tab takes it and has more typed.
pub(crate) fn of_question(now: &Now<'_>, text: &str, at: usize, maps: bool) -> Offers<'static> {
    let view = now.view();
    let mut sight = now.sight.borrow_mut();
    // Who asks for no place has no need to know them.
    let atlas = (maps || text.contains("in:")).then(|| sight.atlas(now));
    let atlas = atlas.flatten();
    let asking = Asking {
        read: &view,
        words: &now.picture.words,
        at: now.at,
        most: FEW,
        counts: now.counts(),
        places: atlas,
    };
    let part = asking.part(text, at);
    // A field goes on with what it is compared with, and a word with a colon with what is asked.
    let goes_on = |m: &Meant| m.plain.ends_with([' ', ':']);
    let whole: Vec<bool> = part.meant.iter().map(|m| !goes_on(m)).collect();
    let mut out = meant(now, part);
    let all = std::mem::take(&mut out.list).into_iter().zip(whole);
    out.list = all.map(|(o, w)| if w { o.whole() } else { o }).collect();
    let typed = text.get(..at).unwrap_or(text);
    let led = atlas.filter(|_| maps && plain(typed));
    let led = led.map(|a| places(a, typed)).filter(|l| !l.is_empty());
    if let Some(places) = led {
        let whole = 0..typed.len();
        let others = std::mem::take(&mut out.list);
        out.list = places;
        if out.range == whole {
            out.list.extend(others.into_iter().take(FEW - PLACES));
        }
        out.range = whole;
    }
    out
}

/// Whether `typed` may be the name of a place, and no question.
fn plain(typed: &str) -> bool {
    !typed.contains([':', '=', '<', '>', '~', '"']) && typed.trim().len() >= LETTERS
}

/// Whether places of `atlas` are offered for `typed` on the map.
pub(crate) fn leads(atlas: &Atlas, typed: &str) -> bool {
    plain(typed) && !places(atlas, typed).is_empty()
}

/// The places of `atlas` that may be meant by `typed`: by their names, and one by the four digits
/// of its landblock, whether it has a name or not.
fn places(atlas: &Atlas, typed: &str) -> Vec<Offer<'static>> {
    let mut all: Vec<&Site> = atlas.like(typed, PLACES);
    let digits = typed.trim();
    let block = u16::from_str_radix(digits, 16).ok();
    let block = block.filter(|_| digits.len() == 4);
    let beneath = block.and_then(|b| atlas.beneath(b));
    all.retain(|s| !beneath.is_some_and(|b| std::ptr::eq(*s, b)));
    let one = |s: &Site| {
        let note = match (s.is_inside(), s.shared) {
            (true, false) => format!("Dungeon {:04X}", s.block()),
            (true, true) => "Dungeon".to_owned(),
            (false, _) => "Place".to_owned(),
        };
        Offer::new(s.title()).value(s.asks()).note(note).whole()
    };
    let by_digits = block.map(|b| match beneath {
        Some(site) => one(site),
        None => Offer::new(numbered(Some(atlas), b))
            .value(format!("in:{b:04X}"))
            .whole(),
    });
    by_digits
        .into_iter()
        .chain(all.into_iter().map(one))
        .collect()
}

/// What may be meant by the part of `text` that ends at the byte `to`: of the lines that say what
/// becomes of the things the question `of` finds in `before`.
pub(crate) fn of_line(
    now: &Now<'_>,
    before: &Picture,
    of: &str,
    text: &str,
    to: usize,
) -> Offers<'static> {
    let view = before.view();
    let ask = Ask::read(of, now.schema()).unwrap_or_default();
    let lines = Lines::new(&view, &before.words, &ask, now.at).counted(now.counts());
    meant(now, lines.part(text, to, FEW))
}

fn meant(now: &Now<'_>, part: Part) -> Offers<'static> {
    let named: Vec<ItemId> = part.meant.iter().filter_map(|m| m.item).collect();
    let told = Told::of(now, &named);
    let one = |m: Meant| {
        let offer = Offer::new(m.text).value(m.plain);
        match m.item {
            Some(item) => told.beside(now, offer, item, &m.note),
            None => offer.note(m.note),
        }
    };
    Offers {
        range: part.range,
        list: part.meant.into_iter().map(one).collect(),
        begun: part.begun,
    }
}

/// What may be meant by `text` in the field `field` of `thing`.
pub(crate) fn of_value(
    now: &Now<'_>,
    thing: &Thing,
    field: &str,
    text: &str,
) -> Vec<Offer<'static>> {
    let spot = Spot::whole(thing.kind, field);
    of_spot(now, thing, spot, text)
}

/// The same for the value at `spot`, which is in a field of `thing`.
pub(crate) fn of_spot(
    now: &Now<'_>,
    thing: &Thing,
    spot: Spot<'_>,
    text: &str,
) -> Vec<Offer<'static>> {
    let view = now.view();
    let row = |f: &str| value(&view, &thing.state, f);
    of_text(now, spot, text, &row, thing.month)
}

/// The same for any value at `spot`, in a row whose other fields `row` gives, in the month at `at`.
pub(crate) fn of_text(
    now: &Now<'_>,
    spot: Spot<'_>,
    text: &str,
    row: Row<'_, '_>,
    at: usize,
) -> Vec<Offer<'static>> {
    let view = now.view();
    let around = Around {
        row,
        at,
        counts: now.counts(),
        most: MOST,
    };
    let all = (now.picture.words).offers(&view, spot, text, around);
    // Nothing typed names a thing: only a list of words is worth going through.
    let things = all.iter().any(|o| o.item.is_some());
    let most = match (things, text.trim().is_empty()) {
        (false, _) => MOST,
        (true, true) => 0,
        (true, false) => THINGS,
    };
    let named: Vec<ItemId> = all.iter().take(most).filter_map(|o| o.item).collect();
    let told = Told::of(now, &named);
    let all = all.into_iter().take(most).map(|o| {
        let offer = Offer::new(o.text).value(o.plain);
        match (o.item, o.many) {
            (Some(item), _) => told.beside(now, offer, item, number_of(view.item_name(item))),
            (None, Some(n @ 1..)) => offer.note(number(n as usize)),
            (None, _) => offer,
        }
    });
    all.collect()
}

/// The things of `kind`, and of its type `sort` if one is said, that may be meant by `text` and
/// that one can be made like, the likeliest first: those the world has by now, or had. Each with
/// what one knows it by besides its name, and its number, which is what is typed for it.
pub(crate) fn of_things(
    now: &Now<'_>,
    (kind, sort): (u8, Option<i64>),
    text: &str,
) -> Vec<Offer<'static>> {
    let (schema, view) = (now.schema(), now.view());
    let known = taste::apart(&schema.kinds[usize::from(kind)].name);
    let of_type = known.is_empty().then_some("type");
    let known = known.iter().map(String::as_str).chain(of_type);
    let known = known.filter_map(|f| schema.field_of(kind, f));
    let known: Vec<String> = known.take(KNOWN).collect();
    let most = if sort.is_some() { usize::MAX } else { THINGS };
    let found = (now.picture.words).find(&view, &[kind], text, now.at, most);
    let of_sort =
        |i: &ItemId| sort.is_none() || now.look(*i).is_some_and(|t| sort_of(now, &t) == sort);
    let found = found.into_iter().filter(of_sort).take(THINGS);
    let one = |item: ItemId| {
        let thing = now.look(item).filter(|t| copied(t))?;
        let number = number_of(&thing.own).to_owned();
        let says = known.iter().filter_map(|f| says(now, &thing, f));
        let says: Vec<String> = says.collect();
        let told = [says.join(", "), number.clone()];
        let told: Vec<&str> = told
            .iter()
            .map(String::as_str)
            .filter(|t| !t.is_empty())
            .collect();
        let offer = Offer::new(thing.title.clone()).value(number);
        Some(since(now, offer.note(told.join(" · ")), item))
    };
    found.filter_map(one).collect()
}

/// The type `thing` is of, where those of its kind are of types.
pub(crate) fn sort_of(now: &Now<'_>, thing: &Thing) -> Option<i64> {
    let view = now.view();
    let v = value(&view, &thing.state, "type")?;
    // A row may say it by its name.
    let named = || match now.schema().type_of(thing.kind, "type", &[]) {
        Some(Type::Name(of)) => now.schema().meaning.named(of)?.value(v.str()?),
        _ => None,
    };
    v.int().or_else(named)
}

/// Whether another can be made like `thing`: the world had it by now.
pub(crate) fn copied(thing: &Thing) -> bool {
    !matches!(thing.seen, Seen::Later(_))
}

/// What `thing` says in the field `field`, as it is told of it: `Creature`, `level 8`.
fn says(now: &Now<'_>, thing: &Thing, field: &str) -> Option<String> {
    let (schema, view) = (now.schema(), now.view());
    let v = value(&view, &thing.state, field)?;
    let row = (thing.kind, &thing.state, thing.month);
    let word = now.picture.read(&view, row, field, v).text;
    Some(match v.number() {
        Some(_) if schema.is_amount(thing.kind, field) => {
            format!(
                "{} {word}",
                schema.word_in(thing.kind, field).to_lowercase()
            )
        }
        _ => word,
    })
}

/// `offer`, which is `item`, with when the world has it if it hasn't in this month.
fn since(now: &Now<'_>, offer: Offer<'static>, item: ItemId) -> Offer<'static> {
    let short = |l| now.short(usize::from(l));
    let (words, mark) = match now.look(item).map(|t| t.seen) {
        Some(Seen::Later(l)) => (format!("added {}", short(l)), Mark::Later),
        Some(Seen::Gone(l)) => (format!("removed {}", short(l)), Mark::Gone),
        Some(Seen::Removed) => ("removed".to_owned(), Mark::Gone),
        _ => return offer,
    };
    offer.chip(Chip::new(words).mark(mark))
}

/// What tells things of one name apart, that are offered together: of each a few words, `level 8`.
struct Told(HashMap<ItemId, String>);

impl Told {
    fn of(now: &Now<'_>, items: &[ItemId]) -> Self {
        let mut called: HashMap<(u8, String), Vec<Rc<Thing>>> = HashMap::new();
        for thing in items.iter().filter_map(|i| now.look(*i)) {
            let name = (thing.kind, thing.title.to_lowercase());
            called.entry(name).or_default().push(thing);
        }
        let mut out = HashMap::new();
        for alike in called.into_values().filter(|a| a.len() > 1) {
            let told = apart(now, &alike);
            out.extend(alike.iter().map(|t| t.item).zip(told));
        }
        Self(out)
    }

    /// `offer`, which is `item`, with what it goes by beside it, what tells it from others of its
    /// name, and when the world has it if it hasn't in this month.
    fn beside(
        &self,
        now: &Now<'_>,
        offer: Offer<'static>,
        item: ItemId,
        by: &str,
    ) -> Offer<'static> {
        let offer = match self.0.get(&item).filter(|t| !t.is_empty()) {
            Some(told) => offer.note(format!("{told} · {by}")),
            None => offer.note(by.to_owned()),
        };
        since(now, offer, item)
    }
}

/// What each of `alike`, which are of one kind and called the same, is besides that: by as few
/// fields as tell them apart, those a person knows them by before others.
fn apart(now: &Now<'_>, alike: &[Rc<Thing>]) -> Vec<String> {
    let schema = now.schema();
    let kind = alike[0].kind;
    let known = taste::apart(&schema.kinds[usize::from(kind)].name).iter();
    let known = known.filter_map(|f| schema.field_of(kind, f));
    let others = schema.fields_of(kind).into_iter();
    let others = others.filter(|f| taste::tells(schema, kind, f));
    let mut out = vec![String::new(); alike.len()];
    let mut kinds = 1;
    let mut fields = 0;
    for field in known.chain(others) {
        if kinds == alike.len() || fields == TELLING {
            break;
        }
        let called = schema.word_in(kind, &field).to_lowercase();
        let one = |(t, before): (&Rc<Thing>, &String)| {
            let said = says(now, t, &field).unwrap_or_else(|| format!("no {called}"));
            match before.is_empty() {
                true => said,
                false => format!("{before}, {said}"),
            }
        };
        let with: Vec<String> = alike.iter().zip(&out).map(one).collect();
        let many = with.iter().collect::<HashSet<_>>().len();
        if many > kinds {
            (out, kinds, fields) = (with, many, fields + 1);
        }
    }
    out
}
