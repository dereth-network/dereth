//! The API version and the rule that decides whether a host runs a plugin.

use std::fmt;

/// An API version, `MAJOR.MINOR`: the contract's version, which a plugin's manifest declares as
/// the newest whose items it uses.
///
/// A host runs a plugin when the majors are equal and the host's minor is at least the plugin's.
/// A minor only adds; only a major removes, renames or changes what something means. 1.0 holds
/// everything 0.x did, so a host of 1.0 or later reads a plugin's `0.N` as `1.0`. While the
/// host's major is 0 the spec is a draft, and a 0.x host runs only 0.x plugins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ApiVersion {
    pub major: u16,
    pub minor: u16,
}

impl ApiVersion {
    /// The version this build of the interface implements: spec draft 0.17.
    pub const CURRENT: Self = Self {
        major: 0,
        minor: 17,
    };

    /// 1.0, which a host of 1.0 or later reads a plugin's `0.N` as.
    pub const ONE: Self = Self { major: 1, minor: 0 };

    /// The contract the first released host ran. An item of the contract that came before it
    /// is marked as added in it, the minor that added it not being recorded.
    pub const FIRST_RELEASED: Self = Self { major: 0, minor: 7 };

    #[must_use]
    pub const fn new(major: u16, minor: u16) -> Self {
        Self { major, minor }
    }

    /// An item added in this version, as the spec says it: `API 0.9`, and for
    /// [`Self::FIRST_RELEASED`] `API 0.7 or earlier`, the minor that added it not being recorded.
    #[must_use]
    pub fn added_in(self) -> String {
        if self == Self::FIRST_RELEASED {
            format!("API {self} or earlier")
        } else {
            format!("API {self}")
        }
    }

    /// Parse `"MAJOR.MINOR"`. Anything else, a patch number included, is refused.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        let (a, b) = s.trim().split_once('.')?;
        if a.is_empty() || b.is_empty() || !a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit()) {
            return None;
        }
        Some(Self {
            major: a.parse().ok()?,
            minor: b.parse().ok()?,
        })
    }

    /// `v` as a host implementing `self` reads it: a `0.N` is `1.0` to a host of 1.0 or later,
    /// and every other version is itself.
    #[must_use]
    pub fn reads(self, v: Self) -> Self {
        if self.major >= 1 && v.major == 0 {
            Self::ONE
        } else {
            v
        }
    }

    /// Whether a host implementing `self` runs a plugin that asks for `wanted`.
    #[must_use]
    pub fn runs(self, wanted: Self) -> bool {
        let wanted = self.reads(wanted);
        self.major == wanted.major && self.minor >= wanted.minor
    }

    /// Why a host implementing `self` does not run a plugin that asks for `wanted`, the versions
    /// named; `None` when it runs it.
    #[must_use]
    pub fn refusal(self, wanted: Self) -> Option<String> {
        if self.runs(wanted) {
            None
        } else if self.reads(wanted).major < self.major {
            Some(format!(
                "it is written for plugin API {}, and this host has {self}",
                wanted.major
            ))
        } else {
            Some(format!(
                "it needs plugin API {wanted}, and this host has {self}"
            ))
        }
    }

    /// Whether, on a host implementing `self`, a plugin that declares `declared` may use an item
    /// of the contract added in `since`: from 1.0, a plugin meets only the contract it declares,
    /// as an older host would show it; before 1.0 nothing is held back.
    #[must_use]
    pub fn admits(self, declared: Self, since: Self) -> bool {
        self.major == 0 || self.reads(since) <= self.reads(declared)
    }
}

impl fmt::Display for ApiVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

#[cfg(test)]
mod tests {
    use super::ApiVersion;

    fn v(s: &str) -> ApiVersion {
        ApiVersion::parse(s).expect(s)
    }

    #[test]
    fn a_host_runs_a_plugin_of_its_major_and_no_newer_minor() {
        let host = v("1.3");
        for runs in ["1.0", "1.3"] {
            assert!(host.runs(v(runs)), "{runs}");
        }
        for refused in ["1.4", "2.0", "1.10"] {
            assert!(!host.runs(v(refused)), "{refused}");
        }
    }

    #[test]
    fn a_one_x_host_reads_a_zero_x_plugin_as_one_zero() {
        let host = v("1.3");
        for runs in ["0.1", "0.7", "0.10", "0.99", "1.0", "1.1", "1.3"] {
            assert!(host.runs(v(runs)), "{runs}");
            assert_eq!(host.refusal(v(runs)), None, "{runs}");
        }
        assert_eq!(host.reads(v("0.10")), v("1.0"));
        assert_eq!(host.reads(v("1.2")), v("1.2"));
        assert_eq!(
            host.refusal(v("2.0")).as_deref(),
            Some("it needs plugin API 2.0, and this host has 1.3")
        );
        assert_eq!(
            v("2.1").refusal(v("1.0")).as_deref(),
            Some("it is written for plugin API 1, and this host has 2.1")
        );
        assert!(
            !v("2.0").runs(v("0.3")),
            "0.N is 1.0, which a 2.x host does not run"
        );
    }

    #[test]
    fn a_zero_x_host_runs_only_zero_x_plugins_of_no_newer_minor() {
        let host = v("0.10");
        for runs in ["0.1", "0.9", "0.10"] {
            assert!(host.runs(v(runs)), "{runs}");
        }
        assert_eq!(
            host.refusal(v("0.11")).as_deref(),
            Some("it needs plugin API 0.11, and this host has 0.10")
        );
        assert_eq!(
            host.refusal(v("1.0")).as_deref(),
            Some("it needs plugin API 1.0, and this host has 0.10")
        );
    }

    #[test]
    fn from_one_zero_a_plugin_meets_only_the_contract_it_declares() {
        // Before 1.0 nothing is held back.
        assert!(v("0.10").admits(v("0.2"), v("0.10")));
        assert!(v("0.10").admits(v("0.2"), v("1.4")));
        // From 1.0, an item newer than the declared version is not there, and every 0.x item is
        // 1.0's.
        let host = v("1.5");
        assert!(host.admits(v("1.2"), v("1.2")));
        assert!(host.admits(v("1.2"), v("0.10")));
        assert!(
            host.admits(v("0.3"), v("0.10")),
            "0.3 and 0.10 are both 1.0"
        );
        assert!(host.admits(v("0.3"), v("1.0")));
        assert!(!host.admits(v("1.2"), v("1.3")));
        assert!(!host.admits(v("0.9"), v("1.1")));
    }

    #[test]
    fn only_major_dot_minor_parses() {
        assert_eq!(
            ApiVersion::parse("0.1"),
            Some(ApiVersion { major: 0, minor: 1 })
        );
        assert_eq!(
            ApiVersion::parse(" 12.40 "),
            Some(ApiVersion {
                major: 12,
                minor: 40
            })
        );
        for bad in ["1", "1.2.3", "a.b", "1.", ".1", "-1.0", ""] {
            assert_eq!(ApiVersion::parse(bad), None, "{bad:?}");
        }
    }
}
