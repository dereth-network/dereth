//! How a person likes to look at things: which columns a list of melee weapons has, say. Said once,
//! it holds for every list of them, and is kept between starts.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use lyceum_annals::{Schema, Type};
use lyceum_play::Who;
use serde::{Deserialize, Serialize};

/// What a person chose.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Taste {
    /// The columns of a list of one sort of thing ([`sort`]), by the fields' whole names.
    columns: BTreeMap<String, Vec<String>>,
    /// How they want to be named with what they send.
    pub credit: String,
    /// Who they play a month as, when it isn't a character of their own.
    pub who: Who,
    /// Which of their own characters they play a month as, by its name.
    pub plays: Option<String>,
}

impl Taste {
    /// The columns the person chose for things of `sort`.
    pub fn columns(&self, sort: &str) -> Option<&[String]> {
        self.columns.get(sort).map(Vec::as_slice)
    }

    /// Has lists of `sort` show `fields` from here on, or what they show by themselves again.
    pub fn choose(&mut self, sort: String, fields: Option<Vec<String>>) {
        match fields {
            Some(f) => self.columns.insert(sort, f),
            None => self.columns.remove(&sort),
        };
    }
}

/// What things of one kind, and of one type of it, are kept under.
pub(crate) fn sort(schema: &Schema, kind: u8, of: Option<&str>) -> String {
    let kind = &schema.kinds[usize::from(kind)].name;
    of.map_or_else(|| kind.clone(), |of| format!("{kind}/{of}"))
}

/// The fields a list of things of `kind`, all of the type `of` or of several, shows when nobody
/// chose, by the words a person calls them.
pub(crate) fn first(kind: &str, of: Option<&str>) -> &'static [String] {
    let own = of.and_then(|of| said(kind, of));
    own.or_else(|| said(kind, "all")).unwrap_or_default()
}

/// The fields a person tells things of `kind` apart by when they are called the same, the one
/// asked first before others.
pub(crate) fn apart(kind: &str) -> &'static [String] {
    said(kind, "apart").unwrap_or_default()
}

/// What `page/columns.toml` says of `kind` under `of`.
fn said(kind: &str, of: &str) -> Option<&'static [String]> {
    type Kinds = BTreeMap<String, BTreeMap<String, Vec<String>>>;
    static ALL: OnceLock<Kinds> = OnceLock::new();
    let all =
        ALL.get_or_init(|| toml::from_str(include_str!("page/columns.toml")).unwrap_or_default());
    all.get(kind)?.get(of).map(Vec::as_slice)
}

/// Whether the field `name` says something of a thing of `kind` in a few words, besides what it is
/// called and what it goes by.
pub(crate) fn tells(schema: &Schema, kind: u8, name: &str) -> bool {
    let keys = &schema.kinds[usize::from(kind)].keys;
    !schema.is_stamp(kind, name)
        && schema.names_by(kind) != Some(name)
        && !keys.iter().any(|k| k == name)
        && matches!(
            schema.type_of(kind, name, &[]),
            Some(Type::Whole | Type::Real | Type::Text | Type::Name(_))
        )
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_a_list_shows_first_is_read() {
        // One that can't be read would leave every list without.
        assert!(super::first("weenie", None).len() > 1);
        assert!(super::first("weenie", Some("Melee Weapon")).len() > 4);
        assert_eq!(
            super::first("weenie", Some("Hooker")),
            super::first("weenie", None)
        );
        assert!(super::first("nothing", None).is_empty());
        assert!(!super::apart("weenie").is_empty());
    }
}
