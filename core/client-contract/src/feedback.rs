//! Meaning supplied by the operation that produces a displayed line.

/// The visual and audible emphasis of a viewport notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedbackSeverity {
    Information,
    Warning,
}

/// Where a displayed line originated, independent of its channel or wording.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum FeedbackKind {
    #[default]
    Ordinary,
    Local,
    NumericFailure(u32),
    ServerTransient,
}

/// A mark an extension puts on a request it asks the client for, opaque to the client: each line
/// the client prints as it carries that request out carries the mark back, in
/// [`Feedback::cause`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RequestTag(pub u64);

/// Operation metadata carried beside text throughout delivery.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Feedback {
    pub kind: FeedbackKind,
    pub severity: Option<FeedbackSeverity>,
    /// The marked request the client was carrying out when it printed the line, or whose answer
    /// the client tied to it; `None` for every other line.
    pub cause: Option<RequestTag>,
}
impl Feedback {
    pub const ORDINARY: Self = Self {
        kind: FeedbackKind::Ordinary,
        severity: None,
        cause: None,
    };
    pub const LOCAL: Self = Self {
        kind: FeedbackKind::Local,
        severity: None,
        cause: None,
    };
    pub const INFORMATION: Self = Self::local(FeedbackSeverity::Information);
    pub const WARNING: Self = Self::local(FeedbackSeverity::Warning);
    pub const SERVER_TRANSIENT: Self = Self {
        kind: FeedbackKind::ServerTransient,
        severity: Some(FeedbackSeverity::Warning),
        cause: None,
    };

    #[must_use]
    pub const fn local(severity: FeedbackSeverity) -> Self {
        Self {
            kind: FeedbackKind::Local,
            severity: Some(severity),
            cause: None,
        }
    }
    #[must_use]
    pub const fn numeric(code: u32) -> Self {
        Self {
            kind: FeedbackKind::NumericFailure(code),
            severity: match code {
                0x403 | 0x404 | 0x407 | 0x52a => Some(FeedbackSeverity::Warning),
                _ => None,
            },
            cause: None,
        }
    }

    /// The same, caused by `cause` unless it already names a cause.
    #[must_use]
    pub const fn caused_by(self, cause: Option<RequestTag>) -> Self {
        match self.cause {
            Some(_) => self,
            None => Self { cause, ..self },
        }
    }
}

#[cfg(test)]
mod tests;
