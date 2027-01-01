//! Numbers as people type them and as they are shown: with their unit, with spaces or commas
//! between the thousands, in hex.
//!
//! A field reads what was typed with these; so does the [check](crate::table::Table::check) of a
//! table, that both take the same.

use std::ops::RangeInclusive;

/// How a whole number is shown, and which numbers there can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Whole<'a> {
    unit: &'a str,
    hex: bool,
    least: i64,
    most: i64,
}

impl Default for Whole<'_> {
    fn default() -> Self {
        Self {
            unit: "",
            hex: false,
            least: i64::MIN,
            most: i64::MAX,
        }
    }
}

impl<'a> Whole<'a> {
    /// Any whole number, without a unit.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Of this: `lb`, `%`.
    #[must_use]
    pub fn unit(mut self, unit: &'a str) -> Self {
        self.unit = unit;
        self
    }

    /// Shown and typed in hex, as the numbers of things are: `0x0600104E`.
    #[must_use]
    pub fn hex(mut self) -> Self {
        self.hex = true;
        self
    }

    /// No less and no more than these.
    #[must_use]
    pub fn within(mut self, limits: RangeInclusive<i64>) -> Self {
        (self.least, self.most) = limits.into_inner();
        self
    }

    /// The number as it is typed.
    #[must_use]
    pub fn show(&self, value: i64) -> String {
        if self.hex {
            format!("0x{value:08X}")
        } else {
            value.to_string()
        }
    }

    /// The number that was typed.
    ///
    /// # Errors
    /// When it is none, or not one there can be: why not, for the person who typed it.
    pub fn read(&self, typed: &str) -> Result<i64, String> {
        let value = whole(without(typed, self.unit), self.hex).ok_or(if self.hex {
            "enter a hex number"
        } else {
            "enter a whole number"
        })?;
        within(value, self.least, self.most, (i64::MIN, i64::MAX), |v| {
            self.show(v)
        })
    }

    pub(crate) fn unit_words(&self) -> &'a str {
        self.unit
    }
}

/// How a number that needn't be whole is shown, and which numbers there can be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Real<'a> {
    unit: &'a str,
    least: f64,
    most: f64,
}

impl Default for Real<'_> {
    fn default() -> Self {
        Self {
            unit: "",
            least: f64::NEG_INFINITY,
            most: f64::INFINITY,
        }
    }
}

impl<'a> Real<'a> {
    /// Any number, without a unit.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Of this: `m`, `s`.
    #[must_use]
    pub fn unit(mut self, unit: &'a str) -> Self {
        self.unit = unit;
        self
    }

    /// No less and no more than these.
    #[must_use]
    pub fn within(mut self, limits: RangeInclusive<f64>) -> Self {
        (self.least, self.most) = limits.into_inner();
        self
    }

    /// The number as it is typed: as few digits as say it exactly.
    #[must_use]
    pub fn show(&self, value: f64) -> String {
        value.to_string()
    }

    /// The number that was typed. A lone comma is a decimal point where it can't stand between
    /// thousands; `1,250` could be either and is none.
    ///
    /// # Errors
    /// When it is none, or not one there can be: why not, for the person who typed it.
    pub fn read(&self, typed: &str) -> Result<f64, String> {
        let typed = without(typed, self.unit);
        if let Some((whole, rest)) = either(typed) {
            return Err(format!(
                "is that {whole}{rest} or {whole}.{rest}? Enter it without the comma."
            ));
        }
        let value = real(typed).ok_or("enter a number")?;
        within(
            value,
            self.least,
            self.most,
            (f64::NEG_INFINITY, f64::INFINITY),
            |v| self.show(v),
        )
    }

    pub(crate) fn unit_words(&self) -> &'a str {
        self.unit
    }
}

/// `value` when it is within its limits, or which they are. Ones at the `ends` of all numbers are
/// none.
fn within<T: PartialOrd + Copy>(
    value: T,
    least: T,
    most: T,
    ends: (T, T),
    show: impl Fn(T) -> String,
) -> Result<T, String> {
    if value >= least && value <= most {
        return Ok(value);
    }
    let (low, high) = (least > ends.0, most < ends.1);
    Err(if low && high {
        format!("must be from {} to {}", show(least), show(most))
    } else if low {
        format!("must be at least {}", show(least))
    } else {
        format!("can't be more than {}", show(most))
    })
}

/// What was typed without the unit behind it.
fn without<'t>(typed: &'t str, unit: &str) -> &'t str {
    let typed = typed.trim();
    let split = typed
        .len()
        .checked_sub(unit.len())
        .filter(|_| !unit.is_empty());
    match split.and_then(|at| typed.split_at_checked(at)) {
        Some((number, tail)) if tail.eq_ignore_ascii_case(unit) => number.trim_end(),
        _ => typed,
    }
}

/// The sign and the digits, with the spaces between them taken out.
fn sign(typed: &str) -> (bool, String) {
    let digits: String = typed
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '\u{a0}' | '_' | '\''))
        .collect();
    match digits.strip_prefix(['-', '\u{2212}']) {
        Some(rest) => (true, rest.to_owned()),
        None => (
            false,
            digits.strip_prefix('+').unwrap_or(&digits).to_owned(),
        ),
    }
}

/// `1,250,000` without its commas; nothing when they stand elsewhere.
fn thousands(digits: &str) -> Option<String> {
    let mut parts = digits.split(',');
    let first = parts.next()?;
    let mut out = first.to_owned();
    for part in parts {
        if part.len() != 3 || first.is_empty() || first.len() > 3 {
            return None;
        }
        out.push_str(part);
    }
    Some(out)
}

fn whole(typed: &str, hex: bool) -> Option<i64> {
    let (minus, digits) = sign(typed);
    let bare = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"));
    let value = if hex || bare.is_some() {
        // One less than nought is shown as the sixteen digits it has in memory.
        let bits = u64::from_str_radix(bare.unwrap_or(&digits), 16).ok()?;
        bits.cast_signed()
    } else {
        let digits = thousands(&digits)?;
        // A sheet may write a whole number with a decimal point.
        let digits = match digits.split_once('.') {
            Some((whole, rest)) if rest.bytes().all(|b| b == b'0') => whole,
            Some(_) => return None,
            None => &digits,
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok()?
    };
    if minus {
        value.checked_neg()
    } else {
        Some(value)
    }
}

/// The two parts of `1,250`, where the comma may be a decimal point or stand between thousands.
fn either(typed: &str) -> Option<(&str, &str)> {
    let (whole, rest) = typed.split_once(',')?;
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    let first = whole.trim_start_matches(['-', '+', '\u{2212}']);
    let thousands = (1..=3).contains(&first.len()) && !first.starts_with('0') && rest.len() == 3;
    (thousands && digits(first) && digits(rest)).then_some((whole, rest))
}

fn real(typed: &str) -> Option<f64> {
    let (minus, digits) = sign(typed);
    let digits = if digits.contains('.') || digits.matches(',').count() > 1 {
        thousands(digits.split('.').next()?)? + &digits[digits.find('.').unwrap_or(digits.len())..]
    } else {
        digits.replace(',', ".")
    };
    if !digits.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let value: f64 = digits.parse().ok()?;
    value
        .is_finite()
        .then_some(if minus { -value } else { value })
}
