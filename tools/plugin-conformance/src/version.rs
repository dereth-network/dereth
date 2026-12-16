//! An API version as a case's header names it.

use std::fmt;

/// An API version, `major.minor`, or every minor of a major (`1.x`, for `until`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    /// The major version.
    pub major: u32,
    /// The minor version; `None` is every minor of the major.
    pub minor: Option<u32>,
}

impl Version {
    /// A version from its text: `0.13`, or `1.x` for every minor of a major.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (major, minor) = text.split_once('.')?;
        let major = major.parse().ok()?;
        let minor = if minor == "x" {
            None
        } else {
            Some(minor.parse().ok()?)
        };
        Some(Self { major, minor })
    }

    /// Whether `other`, an exact version, is no newer than this one: the same major and no
    /// later minor, or any minor where this one names every minor of its major, or an older major.
    #[must_use]
    pub fn covers(self, other: Self) -> bool {
        match self.minor {
            None => other.major <= self.major,
            Some(m) => (other.major, other.minor.unwrap_or(u32::MAX)) <= (self.major, m),
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.minor {
            Some(m) => write!(f, "{}.{m}", self.major),
            None => write!(f, "{}.x", self.major),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Version;

    #[test]
    fn a_version_reads_and_writes_as_major_dot_minor() {
        for text in ["0.1", "0.13", "1.0", "1.x"] {
            assert_eq!(
                Version::parse(text).map(|v| v.to_string()).as_deref(),
                Some(text)
            );
        }
        for bad in ["", "1", "a.1", "1.a", "1.2.3"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_version_covers_the_versions_no_newer_than_it() {
        let v = |t| Version::parse(t).unwrap();
        assert!(v("0.13").covers(v("0.13")));
        assert!(v("0.13").covers(v("0.2")));
        assert!(!v("0.13").covers(v("0.14")));
        assert!(!v("0.13").covers(v("1.0")));
        assert!(v("1.x").covers(v("1.9")));
        assert!(!v("1.x").covers(v("2.0")));
    }
}
