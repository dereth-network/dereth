//! A value as a line of a form has it: how it is typed, what is read there, and what a person
//! made of it. A field of a thing is one, and so is a part of an entry in one of its lists.

use std::fmt::Debug;

use egui::{Response, Ui};
use lyceum_annals::typing::{Row, Sort};
use lyceum_annals::words::Spot;
use lyceum_annals::{ItemId, Read, Type, Val, View};
use lyceum_widgets::field::{Answer, Field, FormState};
use lyceum_widgets::value::{Real, Whole};
use lyceum_widgets::Offer;

use crate::doer::Picture;
use crate::icons::Looks;
use crate::panel::{Now, Wish};
use crate::thing::number_of;
use crate::whereabouts::Whereabouts;

/// Text longer than this has room for several lines.
const LONG: usize = 48;

/// How a value is typed.
#[derive(Debug)]
pub(crate) enum How {
    YesNo(bool),
    /// One of these words, each with its value; and which it is.
    OneOf(Vec<String>, Vec<i64>, Option<usize>),
    Flags(u64, Vec<(String, u64)>),
    /// These only where there is one: a line without a value is typed as text.
    Whole(i64),
    Hex(i64),
    Real(f64),
    Text,
    Long,
}

/// A value, worked out once to be drawn in many frames.
#[derive(Debug)]
pub(crate) struct Held {
    pub how: How,
    /// What a person reads.
    pub shown: String,
    /// What is typed for it.
    plain: String,
    /// The thing it names.
    names: Option<ItemId>,
    /// It is text that means nothing but itself.
    is_text: bool,
    /// It is typed as a file writes it, or as a number that stands for more: a person reads other
    /// words.
    is_told: bool,
    /// It is an amount, which is never long.
    short: bool,
    /// What it looks like, when it is the number of a picture.
    looks: Option<Looks>,
    /// Where in the world it is, when it is somewhere.
    place: Option<Whereabouts>,
}

/// What a person made of a value.
pub(crate) struct Typed {
    /// What it shall be, when they said so: `Some(None)`, nothing.
    #[allow(clippy::option_option)] // a value, that there shall be none, or nothing said
    pub set: Option<Option<toml::Value>>,
    /// It shall be what it was before.
    pub put_back: bool,
    /// They want to know where it is from.
    pub asked: bool,
    /// They want to choose from the pictures it could be.
    pub pictures: bool,
    /// The line.
    pub line: Response,
    /// The keyboard is in it.
    pub here: bool,
    /// The room at its side for what else there is to say of it.
    pub room: egui::Rect,
}

/// Says what `form` shows from here on, and tells the person what they typed in it that can't be
/// taken any more: nothing they type goes away without a word.
pub(crate) fn about(form: &mut FormState, now: &Now<'_>, what: impl std::hash::Hash + Debug) {
    form.about(what);
    for lost in form.lost() {
        let why = lost.why.unwrap_or_else(|| "it's incomplete".into());
        let words = format!("Couldn't set {1} to “{0}”: {why}", lost.text, lost.name);
        now.wish(Wish::Warn(words));
    }
}

/// Says what a text means as a value of a line, no text being none; or why it is none.
pub(crate) type Reads<'a> = &'a dyn Fn(&str) -> Result<Option<toml::Value>, String>;
/// Says what may be meant by a text that isn't whole yet.
pub(crate) type Offering<'a> = &'a dyn Fn(&str) -> Vec<Offer<'a>>;

impl Held {
    /// The value `v` at `spot` in a row whose other fields `row` gives, as it is read in the month
    /// at `at`; for none, what a line has where one can be typed.
    pub fn of<'v>(
        picture: &Picture,
        view: &View<'_>,
        spot: Spot<'_>,
        v: Option<Val<'v>>,
        row: Row<'_, 'v>,
        at: usize,
    ) -> Self {
        let words = &picture.words;
        let word = v.map(|v| words.shown(view, spot, v, row, at));
        let of = view.annals.schema.type_of(spot.kind, spot.name, spot.path);
        let itself = matches!(words.sort(view, spot, row), Sort::Value);
        let how = how(picture, view, spot, v, row);
        let score =
            spot.path.is_empty() && view.annals.schema.score(spot.kind, spot.name).is_some();
        let names = word.as_ref().and_then(|w| w.item);
        let plain = v.map_or_else(String::new, |v| words.plain(view, spot, v, row));
        let shown = word.map(|w| w.text).unwrap_or_default();
        let is_told = match v {
            Some(Val::Table(_) | Val::List(_)) => plain.starts_with(['{', '[']),
            Some(v) => v.int().is_some() && names.is_none() && shown != plain,
            None => false,
        };
        Self {
            is_told: is_told && !shown.is_empty(),
            place: v.and_then(|v| Whereabouts::of(view, (spot, v), row, names, at)),
            is_text: itself && of == Some(Type::Text),
            short: score || matches!(how, How::Whole(_) | How::Real(_)),
            looks: None,
            how,
            names,
            shown,
            plain,
        }
    }

    /// The same, a text with room for several lines however short it is.
    pub fn roomy(mut self) -> Self {
        if self.is_text {
            self.how = How::Long;
        }
        self
    }

    /// The same, which looks like `looks`.
    pub fn looks(mut self, looks: Option<Looks>) -> Self {
        self.looks = looks;
        self
    }

    /// Whether its text has more than one line.
    pub fn is_broken(&self) -> bool {
        self.plain.contains('\n')
    }

    /// Draws `f` with it.
    pub fn show<'f>(
        &self,
        ui: &mut Ui,
        form: &mut FormState,
        now: &Now<'_>,
        f: Field<'f>,
        (reads, offers): (Reads<'f>, Offering<'f>),
    ) -> Typed {
        let whole = |v: i64| Some(Some(toml::Value::Integer(v)));
        let f = if self.short { f.short() } else { f };
        // What a line names is seen as the game shows it.
        let named = || Looks::of(now, &*now.look(self.names?)?);
        let icon = self.looks.or_else(named).and_then(|key| now.icon(key));
        let f = match icon {
            Some(icon) => f.picture(icon),
            None => f,
        };
        let out = match &self.how {
            How::YesNo(b) => {
                let yes = |b| Some(Some(toml::Value::Boolean(b)));
                typed(f.yes_no(ui, form, *b), yes)
            }
            How::OneOf(words, values, at) => {
                let one = |i: usize| match reads(&words[i]) {
                    Ok(v) => Some(v),
                    Err(_) => whole(values[i]),
                };
                typed(f.one_of(ui, form, *at, words), one)
            }
            How::Flags(bits, names) => {
                let set = |b| i64::try_from(b).ok().and_then(whole);
                let f = f.reads(self.shown.clone());
                typed(f.flags(ui, form, *bits, names), set)
            }
            How::Whole(v) => typed(f.whole(ui, form, *v, &Whole::new()), whole),
            How::Hex(v) => typed(f.whole(ui, form, *v, &Whole::new().hex()), whole),
            How::Real(v) => {
                let real = |v| Some(Some(toml::Value::Float(v)));
                typed(f.number(ui, form, *v, &Real::new()), real)
            }
            How::Long => {
                let text = |t: String| reads(&t).ok();
                typed(f.long_text(ui, form, &self.plain), text)
            }
            How::Text => {
                let f = f.offers(offers);
                let f = match self.is_told {
                    true => f.reads(self.shown.clone()),
                    false => f,
                };
                let a = match self.names {
                    Some(item) => {
                        let view = now.view();
                        let number = number_of(view.item_name(item));
                        let text = format!("{} ({number})", self.shown);
                        f.thing_as(ui, form, &text, reads)
                    }
                    None => f.text_as(ui, form, &self.plain, reads),
                };
                if let Some(item) = self.names.filter(|_| a.go) {
                    now.wish(Wish::Choose(item));
                }
                typed(a, Some)
            }
        };
        if let Some(place) = self.place {
            place.show(ui, form, now);
        }
        out
    }
}

/// What a person did with a line, whose value is what `set` makes of what the line gave.
#[allow(clippy::option_option)] // a value, that there shall be none, or nothing said
fn typed<T>(a: Answer<T>, set: impl FnOnce(T) -> Option<Option<toml::Value>>) -> Typed {
    Typed {
        set: match a.emptied {
            true => Some(None),
            false => a.set.and_then(set),
        },
        put_back: a.put_back,
        asked: a.asked,
        pictures: a.pictures,
        line: a.response,
        here: a.here,
        room: a.room,
    }
}

/// How the value `v` at `spot` is typed.
fn how(
    picture: &Picture,
    view: &View<'_>,
    spot: Spot<'_>,
    v: Option<Val<'_>>,
    row: Row<'_, '_>,
) -> How {
    let schema = &view.annals.schema;
    let score = schema.score(spot.kind, spot.name);
    if let Some(score) = score.filter(|_| spot.path.is_empty()) {
        // One it can't be is refused where it is typed.
        let n = v.and_then(|v| score.of(v, row));
        return match n {
            Some(n) if score.from().is_none() => How::Whole(n),
            _ => How::Text,
        };
    }
    let int = v.and_then(Val::int);
    let sort = picture.words.sort(view, spot, row);
    if let Sort::Word(e) = sort {
        let n = v.and_then(|v| v.int().or_else(|| e.value(v.str()?)));
        if e.flags {
            let bits = |v: i64| u64::try_from(v).ok().filter(|v| v.is_power_of_two());
            let all = e.iter().filter_map(|(v, _, _)| Some((e.word(v), bits(v)?)));
            if let Some(n) = n.and_then(|n| u64::try_from(n).ok()) {
                return How::Flags(n, all.collect());
            }
        } else {
            let mut all: Vec<(String, i64)> = e.iter().map(|(v, _, _)| (e.word(v), v)).collect();
            // One that has no word is one of them all the same.
            if let Some(n) = n.filter(|n| !all.iter().any(|a| a.1 == *n)) {
                all.push((n.to_string(), n));
            }
            all.sort_by(|a, b| lyceum_annals::value::caseless(&a.0, &b.0));
            let at = n.and_then(|n| all.iter().position(|a| a.1 == n));
            let (words, values) = all.into_iter().unzip();
            return How::OneOf(words, values, at);
        }
    }
    let amount = if spot.path.is_empty() {
        schema.is_amount(spot.kind, spot.name)
    } else {
        matches!(sort, Sort::Value)
    };
    match (schema.type_of(spot.kind, spot.name, spot.path), v) {
        (Some(Type::YesNo), Some(Val::Bool(b))) => How::YesNo(b),
        (Some(Type::YesNo), None) => How::YesNo(false),
        (Some(Type::Hex), _) if int.is_some() => How::Hex(int.unwrap_or(0)),
        (Some(Type::Whole), _) if amount && int.is_some() => How::Whole(int.unwrap_or(0)),
        (Some(Type::Real), Some(Val::Float(f))) if amount => How::Real(f),
        (_, Some(Val::Text(t))) if t.len() > LONG || t.contains('\n') => How::Long,
        _ => How::Text,
    }
}
