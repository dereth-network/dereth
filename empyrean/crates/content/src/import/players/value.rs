//! One value of a dump, as the SQLite files keep it.

use empyrean_common::dotnet::datetime::{
    DotNetDateTime, TICKS_PER_DAY, TICKS_PER_HOUR, TICKS_PER_MINUTE, TICKS_PER_SECOND,
};
use rusqlite::types::Value as Stored;

use crate::import::mysqldump::{FromSql, Value};
use crate::import::sql::parse::ColumnDef;

/// What a column of ACE's holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `bit(1)`: 0 or 1.
    Bit,
    /// A whole number of this many bits. An unsigned one of 64 is stored as the same bits, signed.
    Int {
        bits: u32,
        unsigned: bool,
    },
    /// Single precision, stored as the double of the same value.
    Float,
    Double,
    Text,
    Bytes,
    /// `datetime`, stored as 100 ns ticks since the year 1.
    Date,
}

/// What had to be done to a value to keep it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mended {
    /// A number outside the column's range was of the other sign's, and has the same bits.
    Sign,
    /// Text that isn't UTF-8 has U+FFFD for each part that doesn't read.
    Text,
    /// A date MySQL calls zero, or one no calendar has, became none (or the year 1, in a column
    /// that must have one).
    Date,
}

impl Kind {
    /// The kind of a column, or `None` for a type ACE's tables of players don't use.
    #[must_use]
    pub fn of(c: &ColumnDef) -> Option<Self> {
        let int = |bits| Kind::Int {
            bits,
            unsigned: c.unsigned,
        };
        Some(match c.ty.as_str() {
            "bit" => Kind::Bit,
            "tinyint" => int(8),
            "smallint" => int(16),
            "int" => int(32),
            "bigint" => int(64),
            "float" => Kind::Float,
            "double" => Kind::Double,
            "varchar" | "text" => Kind::Text,
            "varbinary" | "blob" => Kind::Bytes,
            "datetime" => Kind::Date,
            _ => return None,
        })
    }

    /// `v` as it is stored, and what was done to keep it; the error is what was expected.
    ///
    /// # Errors
    /// When the value can't be kept: it isn't of this kind, or it is NULL where there must be one.
    pub fn store(
        self,
        v: &Value<'_>,
        not_null: bool,
    ) -> Result<(Stored, Option<Mended>), &'static str> {
        let Some(bytes) = v.bytes() else {
            return if not_null {
                Err("a value")
            } else {
                Ok((Stored::Null, None))
            };
        };
        let plain = |s| Ok((s, None));
        match self {
            Kind::Bit => plain(Stored::Integer(bool::from_sql(Some(bytes))?.into())),
            Kind::Int { bits, unsigned } => int(bytes, bits, unsigned),
            Kind::Float => plain(Stored::Real(f32::from_sql(Some(bytes))?.into())),
            Kind::Double => plain(Stored::Real(f64::from_sql(Some(bytes))?)),
            Kind::Text => match String::from_utf8_lossy(bytes) {
                std::borrow::Cow::Borrowed(s) => plain(Stored::Text(s.to_owned())),
                std::borrow::Cow::Owned(s) => Ok((Stored::Text(s), Some(Mended::Text))),
            },
            Kind::Bytes => plain(Stored::Blob(bytes.to_vec())),
            Kind::Date => match ticks(bytes)? {
                Some(t) => plain(Stored::Integer(t)),
                None if not_null => Ok((Stored::Integer(0), Some(Mended::Date))),
                None => Ok((Stored::Null, Some(Mended::Date))),
            },
        }
    }
}

fn int(bytes: &[u8], bits: u32, unsigned: bool) -> Result<(Stored, Option<Mended>), &'static str> {
    const WHAT: &str = "a whole number the column holds";
    let n: i128 = core::str::from_utf8(bytes)
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or(WHAT)?;
    let (half, whole) = (1i128 << (bits - 1), 1i128 << bits);
    let fits = if unsigned {
        (0..whole).contains(&n)
    } else {
        (-half..half).contains(&n)
    };
    let (n, mended) = if fits {
        (n, None)
    } else if unsigned && (-half..0).contains(&n) {
        (n + whole, Some(Mended::Sign))
    } else if !unsigned && (half..whole).contains(&n) {
        (n - whole, Some(Mended::Sign))
    } else {
        return Err(WHAT);
    };
    // Only an unsigned 64-bit number can be past i64, and it is stored as the same bits.
    #[allow(clippy::cast_possible_truncation)]
    Ok((Stored::Integer(n as i64), mended))
}

/// `YYYY-MM-DD[ HH:MM:SS[.fraction]]` in ticks; `None` for a date there is no day for.
fn ticks(bytes: &[u8]) -> Result<Option<i64>, &'static str> {
    const WHAT: &str = "a date and time";
    let s = core::str::from_utf8(bytes).map_err(|_| WHAT)?;
    let (date, time) = s.split_once(' ').unwrap_or((s, "00:00:00"));
    let parts = |s: &str, sep: char| -> Option<[i32; 3]> {
        let mut it = s.split(sep).map(|p| {
            p.bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| p.parse().ok())
                .flatten()
        });
        let found = [it.next()??, it.next()??, it.next()??];
        it.next().is_none().then_some(found)
    };
    let (time, fraction) = time.split_once('.').unwrap_or((time, ""));
    let [year, month, day] = parts(date, '-').ok_or(WHAT)?;
    let [hour, minute, second] = parts(time, ':').ok_or(WHAT)?;
    if hour > 23 || minute > 59 || second > 59 || fraction.len() > 6 {
        return Err(WHAT);
    }
    let micros: i64 = format!("{fraction:0<6}").parse().map_err(|_| WHAT)?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    if !(1..=9999).contains(&year) || !(1..=days).contains(&day) {
        return Ok(None);
    }
    let midnight = DotNetDateTime::new(year, month, day).ticks();
    debug_assert_eq!(midnight % TICKS_PER_DAY, 0);
    Ok(Some(
        midnight
            + i64::from(hour) * TICKS_PER_HOUR
            + i64::from(minute) * TICKS_PER_MINUTE
            + i64::from(second) * TICKS_PER_SECOND
            + micros * 10,
    ))
}
