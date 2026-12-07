//! A calendar date, and the birthday encodings a national register number can hold.

use core::fmt;
use core::str::FromStr;

use crate::RrnError;

/// The first year a national register number can hold without ambiguity.
pub const MIN_YEAR: u16 = 1900;

/// The last year a national register number can hold without ambiguity.
pub const MAX_YEAR: u16 = 2099;

const DAYS_IN_MONTH: [u8; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/// A calendar date from 1900-01-01 to 2099-12-31.
///
/// A national register number holds a two-digit year. A date outside this range would be read back with
/// another century, so it is rejected with [`RrnError::YearOutOfRange`]. PHP's `create()` accepts any year and
/// silently changes the century.
///
/// # Example
///
/// ```
/// use laravel_rust_rijksregisternummer::SimpleDate;
///
/// let date = SimpleDate::new(2000, 2, 29)?;
/// assert_eq!(date.to_string(), "2000-02-29");
/// assert_eq!(SimpleDate::new(2001, 2, 29).unwrap_err(), laravel_rust_rijksregisternummer::RrnError::InvalidDate {
///     year: 2001,
///     month: 2,
///     day: 29,
/// });
/// # Ok::<(), laravel_rust_rijksregisternummer::RrnError>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SimpleDate {
    year: u16,
    month: u8,
    day: u8,
}

impl SimpleDate {
    /// Creates a date, checking that it exists (PHP's `checkdate`).
    ///
    /// # Errors
    ///
    /// Returns [`RrnError::YearOutOfRange`] when `year` is outside 1900–2099, then
    /// [`RrnError::InvalidDate`] when the month and day don't form a calendar date.
    pub fn new(year: u16, month: u8, day: u8) -> Result<Self, RrnError> {
        if !(MIN_YEAR..=MAX_YEAR).contains(&year) {
            return Err(RrnError::YearOutOfRange {
                actual: i32::from(year),
            });
        }
        if !is_calendar_date(year, month, day) {
            return Err(RrnError::InvalidDate { year, month, day });
        }

        Ok(Self { year, month, day })
    }

    /// Parses a date written as `YYYY-MM-DD`.
    ///
    /// # Errors
    ///
    /// Returns [`RrnError::InvalidDateFormat`] when `text` is not ten characters in that shape, then the
    /// errors of [`SimpleDate::new`].
    pub fn from_iso(text: &str) -> Result<Self, RrnError> {
        let bytes = text.as_bytes();
        let shaped = bytes.len() == 10
            && bytes[4] == b'-'
            && bytes[7] == b'-'
            && bytes
                .iter()
                .enumerate()
                .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit());
        if !shaped {
            return Err(RrnError::InvalidDateFormat);
        }

        let year = u16::from(pair(bytes, 0)) * 100 + u16::from(pair(bytes, 2));

        Self::new(year, pair(bytes, 5), pair(bytes, 8))
    }

    /// The year.
    #[must_use]
    pub const fn year(self) -> u16 {
        self.year
    }

    /// The month, 1–12.
    #[must_use]
    pub const fn month(self) -> u8 {
        self.month
    }

    /// The day of the month.
    #[must_use]
    pub const fn day(self) -> u8 {
        self.day
    }

    /// A date that a validated number already proved to be a calendar date.
    pub(crate) const fn unchecked(year: u16, month: u8, day: u8) -> Self {
        Self { year, month, day }
    }
}

impl fmt::Display for SimpleDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl FromStr for SimpleDate {
    type Err = RrnError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::from_iso(text)
    }
}

/// The birthday a new number is created from.
///
/// A number can hold a full date, or a date with unknown parts. When the month is unknown the day digits
/// are free (0–99), exactly as in PHP.
///
/// # Example
///
/// ```
/// use laravel_rust_rijksregisternummer::{Birthday, Kind, Rijksregisternummer};
///
/// let number = Rijksregisternummer::create(
///     Birthday::MonthUnknown { year: 2091, day: 0 },
///     4,
///     Kind::Rijksregisternummer,
/// )?;
/// assert_eq!(number.birth_year(), Some(2091));
/// assert_eq!(number.birthday(), None);
/// # Ok::<(), laravel_rust_rijksregisternummer::RrnError>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Birthday {
    /// A complete calendar date.
    Date(SimpleDate),
    /// The year is known and the month is not; `day` is any value from 0 to 99 (PHP's `1940-00-00`).
    ///
    /// A number made with year 1900 or 2000 has `00` as its year digits, so it does not say which of the
    /// two it was: [`crate::Rijksregisternummer::birth_year`] returns `None` for it.
    MonthUnknown {
        /// The year of birth, 1900–2099.
        year: u16,
        /// The two free day digits, 0–99.
        day: u8,
    },
    /// The year is not known; `day` is any value from 0 to 99 (PHP's `0000-00-01`).
    YearUnknown {
        /// The two free day digits, 0–99.
        day: u8,
    },
}

impl Birthday {
    /// Builds a birthday from the year, month and day that PHP's `create()` takes.
    ///
    /// A month of 1–12 needs a real calendar date. A month of 0 gives [`Birthday::MonthUnknown`], or
    /// [`Birthday::YearUnknown`] when the year is 0 too.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`SimpleDate::new`], [`RrnError::YearOutOfRange`] for a year outside 1900–2099
    /// and [`RrnError::InvalidDate`] for a day above 99 when the month is unknown.
    pub fn new(year: u16, month: u8, day: u8) -> Result<Self, RrnError> {
        if month != 0 {
            return Ok(Self::Date(SimpleDate::new(year, month, day)?));
        }
        if year == 0 {
            return Self::YearUnknown { day }.checked();
        }

        Self::MonthUnknown { year, day }.checked()
    }

    /// The year, month and day digits, after checking them.
    pub(crate) fn parts(self) -> Result<Parts, RrnError> {
        // A `Date` is in range already; a `YearUnknown` always uses the year digits 00 on the 1900 base.
        let (year, month, day, year_needs_check) = match self {
            Birthday::Date(date) => (date.year, date.month, date.day, false),
            Birthday::MonthUnknown { year, day } => (year, 0, day, true),
            Birthday::YearUnknown { day } => (1900, 0, day, false),
        };
        if year_needs_check && !(MIN_YEAR..=MAX_YEAR).contains(&year) {
            return Err(RrnError::YearOutOfRange {
                actual: i32::from(year),
            });
        }
        if day > 99 {
            return Err(RrnError::InvalidDate { year, month, day });
        }

        Ok(parts_of(year, month, day))
    }

    fn checked(self) -> Result<Self, RrnError> {
        self.parts()?;

        Ok(self)
    }
}

/// The checked digits of a [`Birthday`].
pub(crate) struct Parts {
    /// The last two digits of the year.
    pub(crate) year_digits: u8,
    /// Whether the check digits use the base for people born in 2000 or later.
    pub(crate) born_2000: bool,
    /// The month from 0 (unknown) to 12, before the kind's offset is added.
    pub(crate) month: u8,
    /// The day digits, 0–99.
    pub(crate) day: u8,
}

/// The digits of a date for a number, after the checks: the last two digits of the year, the base the
/// check digits use, and the month and day. This is the one place where a year chooses its base, so
/// making a number and reading one agree.
pub(crate) fn parts_of(year: u16, month: u8, day: u8) -> Parts {
    Parts {
        year_digits: (year % 100) as u8,
        born_2000: year >= 2000,
        month,
        day,
    }
}

/// Whether a date exists (PHP's `checkdate`): the month is 1–12 and the day fits it.
pub(crate) fn is_calendar_date(year: u16, month: u8, day: u8) -> bool {
    if !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    if month == 2 && is_leap_year(year) {
        return day <= 29;
    }

    day <= DAYS_IN_MONTH[usize::from(month - 1)]
}

fn is_leap_year(year: u16) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

/// The number held by two ASCII digits at `start`.
fn pair(bytes: &[u8], start: usize) -> u8 {
    (bytes[start] - b'0') * 10 + (bytes[start + 1] - b'0')
}
