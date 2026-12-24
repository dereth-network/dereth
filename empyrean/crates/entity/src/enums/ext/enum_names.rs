//! An enum's names without its type, for a caller that learns which enum a value is of as it runs:
//! what a property's values are of ([`PropertyInt::value_enum`]), and the names an editor shows.
//!
//! [`PropertyInt::value_enum`]: crate::enums::PropertyInt::value_enum

use crate::enums::{get_name, AceEnum};

/// One of ACE's enums: what it is called, its members, and the name of each.
#[derive(Clone, Copy, Debug)]
pub struct EnumNames {
    type_name: &'static str,
    is_flags: bool,
    name: fn(i64) -> Option<&'static str>,
    members: fn() -> Vec<(u64, &'static str)>,
}

impl EnumNames {
    /// `E`'s.
    #[must_use]
    pub const fn of<E: AceEnum>() -> Self {
        Self {
            type_name: E::TYPE_NAME,
            is_flags: E::IS_FLAGS,
            name: get_name::<E>,
            members: members::<E>,
        }
    }

    /// ACE's type name.
    #[must_use]
    pub const fn type_name(&self) -> &'static str {
        self.type_name
    }

    /// Whether a value is any set of the members, each a bit or several (`[Flags]`).
    #[must_use]
    pub const fn is_flags(&self) -> bool {
        self.is_flags
    }

    /// The name of the member that is `value` ([`get_name`]).
    #[must_use]
    pub fn name(&self, value: i64) -> Option<&'static str> {
        (self.name)(value)
    }

    /// The name of the member that is `value`, or the number itself when none is.
    #[must_use]
    pub fn text(&self, value: i64) -> String {
        self.name(value)
            .map_or_else(|| value.to_string(), str::to_owned)
    }

    /// Every member and its name, aliases included, in the order of [`AceEnum::MEMBERS`].
    #[must_use]
    pub fn members(&self) -> Vec<(u64, &'static str)> {
        (self.members)()
    }
}

fn members<E: AceEnum>() -> Vec<(u64, &'static str)> {
    E::MEMBERS
        .iter()
        .map(|m| m.key())
        .zip(E::MEMBER_NAMES.iter().copied())
        .collect()
}
