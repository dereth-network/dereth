//! What whoever made a change says to the questions that were asked of it. It goes out with the
//! change when that is sent again, and is read beside the question by whoever asked.

use std::collections::BTreeSet;

use crate::change::About;
use crate::verdict::Verdict;

/// A question that was asked of a change, and what is said to it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    /// Which sending of the change was asked about.
    pub revision: u32,
    /// The act that was, by its place in that; the things of it, of all when there are none; and
    /// the field of them.
    pub act: usize,
    pub things: BTreeSet<String>,
    pub field: Option<String>,
    /// The question, as whoever replies has it. Whoever asked knows best what they did.
    pub asked: String,
    /// What is said to it; nothing yet.
    pub text: String,
}

impl Reply {
    /// One to the question `asked` of act `act` in the sending `revision`, which says nothing yet.
    #[must_use]
    pub fn to(revision: u32, act: usize, asked: &Verdict) -> Self {
        Self {
            revision,
            act,
            things: asked.things.clone(),
            field: asked.field.clone(),
            asked: asked.why.clone(),
            text: String::new(),
        }
    }

    /// Whether it is to the question that `other` is to.
    #[must_use]
    pub fn is_to(&self, other: &Self) -> bool {
        let of = |r: &Self| (r.revision, r.act);
        of(self) == of(other) && self.things == other.things && self.field == other.field
    }

    pub(crate) fn table(&self) -> toml::Table {
        let whole = |n: usize| toml::Value::Integer(i64::try_from(n).unwrap_or(i64::MAX));
        let mut t = toml::Table::new();
        t.insert(
            "revision".into(),
            toml::Value::Integer(self.revision.into()),
        );
        t.insert("change".into(), whole(self.act.saturating_add(1)));
        if !self.things.is_empty() {
            let things = self.things.iter().map(|i| i.as_str().into()).collect();
            t.insert("things".into(), toml::Value::Array(things));
        }
        let field = self.field.clone().unwrap_or_default();
        for (k, v) in [
            ("field", &field),
            ("asked", &self.asked),
            ("text", &self.text),
        ] {
            if !v.is_empty() {
                t.insert(k.into(), v.as_str().into());
            }
        }
        t
    }

    /// The one that `t` says; `None` when it says of nothing what it is to.
    pub(crate) fn read(t: &toml::Table) -> Option<Self> {
        let whole = |k: &str| t.get(k).and_then(toml::Value::as_integer);
        let text = |k: &str| {
            let v = t.get(k).and_then(toml::Value::as_str);
            v.unwrap_or_default().to_owned()
        };
        let things = t.get("things").and_then(toml::Value::as_array);
        let things = things.into_iter().flatten();
        Some(Self {
            revision: u32::try_from(whole("revision")?).ok()?,
            act: usize::try_from(whole("change")?).ok()?.checked_sub(1)?,
            things: things
                .filter_map(|i| Some(i.as_str()?.to_owned()))
                .collect(),
            field: Some(text("field")).filter(|f| !f.is_empty()),
            asked: text("asked"),
            text: text("text"),
        })
    }
}

impl About {
    /// What is said to `question`; nothing, when nothing is yet.
    #[must_use]
    pub fn replied(&self, question: &Reply) -> &str {
        let own = self.replies.iter().find(|r| r.is_to(question));
        own.map_or("", |r| r.text.trim())
    }

    /// Say `text` to `question`. What was said to questions of an earlier sending has gone out with
    /// the next, and is no more.
    pub fn reply(&mut self, question: &Reply, text: &str) {
        let mut all = std::mem::take(&mut self.replies);
        all.retain(|r| r.revision >= question.revision && !r.is_to(question));
        if !text.trim().is_empty() {
            all.push(Reply {
                text: text.to_owned(),
                ..question.clone()
            });
        }
        all.sort_by(|a, b| {
            let of = |r: &Reply| (r.revision, r.act, r.things.clone(), r.field.clone());
            of(a).cmp(&of(b))
        });
        self.replies = all;
    }
}
