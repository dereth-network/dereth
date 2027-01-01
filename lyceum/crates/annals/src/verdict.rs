//! What whoever keeps a world says of a change someone sent them: what of it they take, what they
//! leave, and what they ask first, each with a word why.
//!
//! The change stays as it was sent. A verdict is said of an act of it: of all of it, of some of
//! its things, or of a field of theirs, and the narrower one stands. What is left or asked isn't
//! done ([`crate::Work::judge`]); what nobody has said anything of is, and waits for a verdict all
//! the same.

use std::collections::BTreeSet;

/// What becomes of something someone sent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Say {
    #[default]
    Take,
    Leave,
    /// It isn't done until whoever sent it has answered.
    Ask,
}

impl Say {
    pub const ALL: [Self; 3] = [Self::Take, Self::Leave, Self::Ask];

    /// How a file writes it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Take => "taken",
            Self::Leave => "left",
            Self::Ask => "asked",
        }
    }

    /// How a person reads it.
    #[must_use]
    pub const fn shown(self) -> &'static str {
        match self {
            Self::Take => "accepted",
            Self::Leave => "rejected",
            Self::Ask => "asked about",
        }
    }

    /// As a file writes it.
    #[must_use]
    pub fn of(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.word() == word)
    }
}

/// What is said of an act, or of some of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    pub say: Say,
    /// Why, or what is asked, for whoever sent it.
    pub why: String,
    /// The things it is said of; none, the whole act.
    pub things: BTreeSet<String>,
    /// The field of them it is said of; `None`, all of each.
    pub field: Option<String>,
}

/// All that is said of one act: at most one verdict of anything.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Verdicts(Vec<Verdict>);

impl Verdict {
    /// Whether it is of the whole act.
    #[must_use]
    pub fn is_whole(&self) -> bool {
        self.things.is_empty()
    }

    /// Whether it is said of things as wholes, or of the same field of them as `field`.
    fn is_of(&self, field: Option<&str>) -> bool {
        !self.is_whole() && self.field.as_deref() == field
    }
}

impl Verdicts {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Verdict> {
        self.0.iter()
    }

    /// What is said of the whole act.
    #[must_use]
    pub fn whole(&self) -> Option<&Verdict> {
        self.0.iter().find(|v| v.is_whole())
    }

    /// What is said of `item`, or of a field of it: the narrowest that covers it.
    #[must_use]
    pub fn of(&self, item: &str, field: Option<&str>) -> Option<&Verdict> {
        field
            .and_then(|f| self.own(item, Some(f)))
            .or_else(|| self.own(item, None))
            .or_else(|| self.whole())
    }

    /// What is said of just `item`, or just the field of it.
    #[must_use]
    pub fn own(&self, item: &str, field: Option<&str>) -> Option<&Verdict> {
        let mut all = self.0.iter();
        all.find(|v| v.is_of(field) && v.things.contains(item))
    }

    /// Whether `item`, or a field of it, isn't done.
    #[must_use]
    pub fn leaves(&self, item: &str, field: Option<&str>) -> bool {
        self.of(item, field).is_some_and(|v| v.say != Say::Take)
    }

    /// Whether nothing of the act is done.
    #[must_use]
    pub fn leaves_all(&self) -> bool {
        let takes = |v: &Verdict| v.say == Say::Take;
        self.whole().is_some_and(|w| !takes(w)) && !self.0.iter().any(takes)
    }

    /// Say `v`, in the place of what was said of the same before. What was said of a part of it
    /// stands when that leaves or asks it, and gives way when it takes it.
    pub fn say(&mut self, v: Verdict) {
        self.unsay(&v.things, v.field.as_deref());
        if v.is_whole() {
            // A field taken of a thing that is left is taken still, when all else is.
            let kept = |o: &Verdict| v.say == Say::Take && o.field.is_some();
            self.0.retain(|o| o.say != Say::Take || kept(o));
        } else if v.field.is_none() {
            let narrower = |o: &Verdict| o.field.is_some() && o.say == Say::Take;
            self.take_from(&v.things, narrower);
        }
        let same = |o: &&mut Verdict| {
            o.say == v.say && o.why == v.why && o.field == v.field && o.is_whole() == v.is_whole()
        };
        match self.0.iter_mut().find(same) {
            Some(o) => o.things.extend(v.things),
            None => self.0.push(v),
        }
    }

    /// Say nothing of `things` any more (none: of the whole act), or of the field of them.
    pub fn unsay(&mut self, things: &BTreeSet<String>, field: Option<&str>) {
        if things.is_empty() {
            self.0.retain(|o| !o.is_whole());
        } else {
            self.take_from(things, |o| o.is_of(field));
        }
    }

    /// `things` are no more what those that are `which` are said of.
    fn take_from(&mut self, things: &BTreeSet<String>, which: impl Fn(&Verdict) -> bool) {
        self.0.retain_mut(|o| {
            if o.is_whole() || !which(o) {
                return true;
            }
            o.things.retain(|t| !things.contains(t));
            !o.things.is_empty()
        });
    }

    /// Whether as much is left with these as with `other`, whatever is said why.
    pub(crate) fn leaves_as(&self, other: &Self) -> bool {
        let left = |all: &Self| -> BTreeSet<(Option<String>, String, bool)> {
            let whole = all.whole().is_some_and(|v| v.say != Say::Take);
            let mut out = BTreeSet::from([(None, String::new(), whole)]);
            for v in all.0.iter().filter(|v| !v.is_whole()) {
                let is = v.say != Say::Take;
                // One that says what the act as a whole does is nothing more.
                let says = |t: &&String| {
                    let over = v.field.as_ref().and_then(|_| all.own(t, None));
                    over.map_or(whole, |o| o.say != Say::Take) != is
                };
                let things = v.things.iter().filter(says);
                out.extend(things.map(|t| (v.field.clone(), t.clone(), is)));
            }
            out
        };
        left(self) == left(other)
    }

    // ---- kept ------------------------------------------------------------------------------------

    pub(crate) fn table(&self) -> toml::Value {
        let one = |v: &Verdict| {
            let mut t = toml::Table::new();
            t.insert("say".into(), v.say.word().into());
            if !v.why.is_empty() {
                t.insert("why".into(), v.why.as_str().into());
            }
            if let Some(f) = &v.field {
                t.insert("field".into(), f.as_str().into());
            }
            if !v.things.is_empty() {
                let things = v.things.iter().map(|s| s.as_str().into()).collect();
                t.insert("things".into(), toml::Value::Array(things));
            }
            toml::Value::Table(t)
        };
        toml::Value::Array(self.0.iter().map(one).collect())
    }

    /// The verdicts `v` is.
    ///
    /// # Errors
    /// What isn't one.
    pub(crate) fn read(v: &toml::Value) -> Result<Self, String> {
        let mut out = Self::default();
        for v in v.as_array().ok_or("its decisions aren't a list")? {
            let text = |k: &str| v.get(k).and_then(toml::Value::as_str);
            let say = text("say").and_then(Say::of);
            let things = v.get("things").and_then(toml::Value::as_array);
            let things = things.into_iter().flatten().filter_map(toml::Value::as_str);
            out.say(Verdict {
                say: say.ok_or("a decision must be “taken”, “left” or “asked”")?,
                why: text("why").unwrap_or_default().to_owned(),
                things: things.map(str::to_owned).collect(),
                field: text("field").map(str::to_owned),
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(say: Say, things: &[&str], field: Option<&str>) -> Verdict {
        Verdict {
            say,
            why: String::new(),
            things: things.iter().map(|t| (*t).to_owned()).collect(),
            field: field.map(str::to_owned),
        }
    }

    #[test]
    fn the_narrower_verdict_stands() {
        let mut all = Verdicts::default();
        assert!(!all.leaves("a", None) && all.of("a", None).is_none());
        all.say(of(Say::Leave, &["a", "b"], None));
        all.say(of(Say::Take, &["a"], Some("power")));
        all.say(of(Say::Ask, &["c"], Some("power")));
        let left =
            |all: &Verdicts, i: &str| [None, Some("power"), Some("name")].map(|f| all.leaves(i, f));
        assert_eq!(left(&all, "a"), [true, false, true]);
        assert_eq!(left(&all, "b"), [true; 3]);
        assert_eq!(left(&all, "c"), [false, true, false]);
        assert_eq!(left(&all, "d"), [false; 3]);
        assert!(!all.leaves_all());

        // All of it taken: what was left of it stays left, and what was asked is still asked.
        all.say(of(Say::Take, &[], None));
        assert_eq!(left(&all, "b"), [true; 3]);
        assert_eq!(left(&all, "c"), [false, true, false]);
        assert_eq!(all.of("d", None).unwrap().say, Say::Take);
        // All of it left: nothing is taken any more, but what is taken after.
        all.say(of(Say::Leave, &[], None));
        assert!(all.leaves_all());
        assert_eq!(left(&all, "a"), [true; 3]);
        all.say(of(Say::Take, &["d"], None));
        assert_eq!((left(&all, "d"), all.leaves_all()), ([false; 3], false));
    }

    #[test]
    fn a_thing_has_one_verdict_and_alike_ones_are_one() {
        let mut all = Verdicts::default();
        all.say(of(Say::Leave, &["a"], None));
        all.say(of(Say::Leave, &["b"], None));
        assert_eq!(all.iter().count(), 1);
        all.say(of(Say::Take, &["a", "b"], None));
        assert_eq!(all.iter().count(), 1);
        assert_eq!(all.own("a", None).unwrap().say, Say::Take);
        all.unsay(&BTreeSet::from(["a".to_owned()]), None);
        assert!(all.own("a", None).is_none() && all.own("b", None).is_some());
        // Of a thing taken whole, a field that was taken is nothing of its own.
        all.say(of(Say::Take, &["a"], Some("power")));
        all.say(of(Say::Take, &["a"], None));
        assert!(all.own("a", Some("power")).is_none());
        all.unsay(&BTreeSet::new(), None);
        assert!(!all.is_empty());
        all.unsay(&["a", "b"].map(str::to_owned).into(), None);
        assert!(all.is_empty());
    }

    #[test]
    fn what_is_left_is_the_same_however_it_was_said() {
        let said = |all: &[Verdict]| {
            let mut out = Verdicts::default();
            all.iter().for_each(|v| out.say(v.clone()));
            out
        };
        let none = Verdicts::default();
        assert!(none.leaves_as(&said(&[of(Say::Take, &["a"], None)])));
        assert!(none.leaves_as(&said(&[of(Say::Take, &[], None)])));
        assert!(!none.leaves_as(&said(&[of(Say::Ask, &["a"], None)])));
        let left = said(&[of(Say::Leave, &["a"], None)]);
        assert!(left.leaves_as(&said(&[of(Say::Ask, &["a"], None)])));
        let two = said(&[
            of(Say::Ask, &["a"], None),
            of(Say::Leave, &["a"], Some("power")),
        ]);
        assert!(left.leaves_as(&two));
        let two = said(&[
            of(Say::Ask, &["a"], None),
            of(Say::Take, &["a"], Some("power")),
        ]);
        assert!(!left.leaves_as(&two));
    }

    #[test]
    fn verdicts_are_kept_as_text() {
        let mut all = Verdicts::default();
        all.say(Verdict {
            why: "Whose is it?\nNobody says.".to_owned(),
            ..of(Say::Ask, &["thing 1", "thing 2"], Some("int.power"))
        });
        all.say(of(Say::Take, &[], None));
        let text = toml::Table::from_iter([("verdict".to_owned(), all.table())]).to_string();
        let t: toml::Table = text.parse().unwrap();
        assert_eq!(Verdicts::read(&t["verdict"]), Ok(all));
        let bad: toml::Table = "verdict = [{ say = 'eaten' }]".parse().unwrap();
        assert!(Verdicts::read(&bad["verdict"])
            .unwrap_err()
            .contains("asked"));
    }
}
