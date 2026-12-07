//! Validate, format, parse and create Belgian national register numbers (rijksregisternummer,
//! bisnummer and self-assigned numbers) for Laravel for Rust.
//!
//! A Rust port of [`setbased/rijksregisternummer`](https://github.com/SetBased/php-rijksregisternummer)
//! (`1.6.1`). Community package, not affiliated with Laravel.
//!
//! # Quick start
//!
//! ```
//! use laravel_rust_rijksregisternummer::{Birthday, Kind, Rijksregisternummer};
//!
//! // Dirty input is cleaned: dots, dashes and spaces are removed.
//! let number = Rijksregisternummer::parse("93.09.17-003.77")?;
//! assert_eq!(number.machine_format(), "93091700377");
//! assert_eq!(number.birthday().map(|date| date.to_string()), Some("2093-09-17".to_owned()));
//! assert_eq!(number.gender().as_str(), "M");
//! assert_eq!(number.kind(), Kind::Rijksregisternummer);
//!
//! let created = Rijksregisternummer::create(Birthday::new(2094, 6, 30)?, 2, Kind::Rijksregisternummer)?;
//! assert_eq!(created.human_format(), "94.06.30-002.76");
//! // A register number is personal data: `Display` and `Debug` never print it.
//! assert_eq!(created.to_string(), "xx.xx.xx-xxx.xx");
//! # Ok::<(), laravel_rust_rijksregisternummer::RrnError>(())
//! ```
//!
//! Every number in this documentation is synthetic: it was generated from a made-up date and sequence.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use core::fmt;
use core::str::FromStr;
use std::borrow::Cow;

#[cfg(feature = "laravel")]
pub mod validation;

#[cfg(feature = "laravel")]
pub use validation::RijksregisternummerRule;

mod date;

pub use date::{Birthday, MAX_YEAR, MIN_YEAR, SimpleDate};

use date::{Parts, is_calendar_date};

/// Errors returned when reading or creating a national register number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum RrnError {
    /// The input did not hold exactly 11 digits, or was not 11 bytes long.
    #[error("a national register number has 11 digits, got {actual}")]
    InvalidLength {
        /// The number of digits after cleaning, or the length in bytes for
        /// [`Rijksregisternummer::from_machine`].
        actual: usize,
    },

    /// The input holds a character that is neither a digit nor one the cleaning mode removes.
    #[error("a national register number holds only digits")]
    InvalidCharacters,

    /// The check digits match neither the 1900 nor the 2000 base.
    #[error("the check digits do not match")]
    InvalidChecksum,

    /// The encoded month is outside the four month bands (13–19, 33–39, 53–59, 73–99).
    ///
    /// PHP throws an exception for such a number when its check digits are valid.
    #[error("the encoded month {month:02} is not a month of a national register number")]
    InvalidMonth {
        /// The encoded month: the third and fourth digit.
        month: u8,
    },

    /// The month is known but the day is not a day of that month.
    #[error("{year:04}-{month:02}-{day:02} is not a calendar date")]
    InvalidDate {
        /// The year.
        year: u16,
        /// The month.
        month: u8,
        /// The day.
        day: u8,
    },

    /// A date was not written as `YYYY-MM-DD`.
    #[error("a date is written as YYYY-MM-DD")]
    InvalidDateFormat,

    /// The sequence number is not between 1 and 998.
    #[error("the sequence number is between 1 and 998, got {actual}")]
    SequenceOutOfRange {
        /// The sequence number.
        actual: u16,
    },

    /// The year is not between 1900 and 2099.
    #[error("the year is between 1900 and 2099, got {actual}")]
    YearOutOfRange {
        /// The year.
        actual: i32,
    },
}

/// The kind of national register number, named after PHP's `TYPE_*` constants.
///
/// The Belgian format fixes these four kinds, so no other will ever be added. Like every public enum
/// here, it is still non-exhaustive: a `match` on it needs a `_` arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Kind {
    /// A rijksregisternummer (PHP's `TYPE_RIJKSREGISTERNUMMER`, 1): the encoded month is 0–12.
    Rijksregisternummer,
    /// A bisnummer whose gender is unknown (PHP's `TYPE_BISNUMMER_UNKNOWN_GENDER`, 2): month 20–32.
    BisUnknownGender,
    /// A bisnummer whose gender is known (PHP's `TYPE_BISNUMMER_KNOWN_GENDER`, 4): month 40–52.
    BisKnownGender,
    /// A self-assigned number (PHP's `TYPE_SELF_ASSIGNED`, 5): month 60–72.
    SelfAssigned,
}

impl Kind {
    /// The value of the PHP constant: 1, 2, 4 or 5.
    #[must_use]
    pub const fn as_i64(self) -> i64 {
        match self {
            Kind::Rijksregisternummer => 1,
            Kind::BisUnknownGender => 2,
            Kind::BisKnownGender => 4,
            Kind::SelfAssigned => 5,
        }
    }

    /// The kind with the value of a PHP `TYPE_*` constant; `None` for any other value, for which PHP
    /// throws an exception.
    #[must_use]
    pub const fn from_i64(value: i64) -> Option<Self> {
        match value {
            1 => Some(Kind::Rijksregisternummer),
            2 => Some(Kind::BisUnknownGender),
            4 => Some(Kind::BisKnownGender),
            5 => Some(Kind::SelfAssigned),
            _ => None,
        }
    }

    /// What a kind adds to the month when a number is created.
    const fn month_offset(self) -> u8 {
        match self {
            Kind::Rijksregisternummer => 0,
            Kind::BisUnknownGender => 20,
            Kind::BisKnownGender => 40,
            Kind::SelfAssigned => 60,
        }
    }

    /// The kind of an encoded month, or `None` outside the four bands.
    const fn from_encoded_month(month: u8) -> Option<Self> {
        match month {
            0..=12 => Some(Kind::Rijksregisternummer),
            20..=32 => Some(Kind::BisUnknownGender),
            40..=52 => Some(Kind::BisKnownGender),
            60..=72 => Some(Kind::SelfAssigned),
            _ => None,
        }
    }
}

/// The gender a number encodes (PHP's `RijksregisternummerHelper::getGender()`).
///
/// Non-exhaustive, like every public enum here: a `match` on it needs a `_` arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Gender {
    /// An odd sequence number: `"M"` in PHP.
    Male,
    /// An even sequence number: `"F"` in PHP.
    Female,
    /// A bisnummer with unknown gender: `""` in PHP.
    Unknown,
}

impl Gender {
    /// The string PHP returns: `"M"`, `"F"` or `""`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Gender::Male => "M",
            Gender::Female => "F",
            Gender::Unknown => "",
        }
    }
}

impl fmt::Display for Gender {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The characters [`clean`] and [`Rijksregisternummer::parse_with`] remove.
///
/// PHP takes any regular expression here. These are its two documented uses.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CleanMode {
    /// Removes `.`, `-` and space: PHP's default pattern `/[\.\-\ ]/`.
    #[default]
    Separators,
    /// Removes every byte that is not an ASCII digit: PHP's `/\D/`. That includes every byte of a
    /// character in another script, a digit in another script included.
    NonDigits,
}

impl CleanMode {
    fn removes(self, byte: u8) -> bool {
        match self {
            CleanMode::Separators => byte == b'.' || byte == b'-' || byte == b' ',
            CleanMode::NonDigits => !byte.is_ascii_digit(),
        }
    }
}

/// A validated Belgian national register number.
///
/// The PHP package has a `Rijksregisternummer` object and a static helper. This type is both: its methods
/// carry the names of PHP's getters, and the helper's functions are [`is_valid`], [`clean`] and [`format()`].
///
/// # Hashing and ordering
///
/// The derived `Hash` and `Ord` work on the digits, as on any value. They let a number be a key in a
/// `HashMap` or a member of a `BTreeSet`; they do not hide it. A [`Hasher`](std::hash::Hasher) that
/// hashes a number receives all its digits, and an unkeyed 64-bit hash, such as the one
/// `std::collections::hash_map::DefaultHasher` produces, is reversed by trying every number.
///
/// # Example
///
/// ```
/// use laravel_rust_rijksregisternummer::Rijksregisternummer;
///
/// let number = Rijksregisternummer::from_machine("94063000276")?;
/// assert_eq!(number.human_format(), "94.06.30-002.76");
/// assert_eq!(number.check_digits(), 76);
/// # Ok::<(), laravel_rust_rijksregisternummer::RrnError>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Rijksregisternummer {
    digits: [u8; 11],
    /// Whether the check digits select the base for people born in 2000 or later.
    born_2000: bool,
}

impl Rijksregisternummer {
    /// Parses a number after removing dots, dashes and spaces: the PHP object's constructor with its
    /// default pattern.
    ///
    /// Separators are removed wherever they are, around the number included. Any other character that is
    /// not a digit makes it fail.
    ///
    /// # Errors
    ///
    /// Returns every [`RrnError`] except the ones that concern creation.
    pub fn parse(input: &str) -> Result<Self, RrnError> {
        Self::parse_with(input, CleanMode::Separators)
    }

    /// Parses a number after removing what `mode` removes: the PHP constructor's `$formattingCharacters`.
    ///
    /// PHP takes any regular expression there; a malformed one makes PHP warn and clean to an empty
    /// string. The two [`CleanMode`] values are its documented uses.
    ///
    /// # Errors
    ///
    /// Returns [`RrnError::InvalidLength`] when the input does not hold exactly 11 digits after cleaning,
    /// then [`RrnError::InvalidCharacters`] for a character `mode` keeps that is not a digit, then the
    /// errors of [`Rijksregisternummer::from_machine`].
    ///
    /// # Example
    ///
    /// ```
    /// use laravel_rust_rijksregisternummer::{CleanMode, Rijksregisternummer, RrnError};
    ///
    /// let number = Rijksregisternummer::parse_with("93 09 17 003 77", CleanMode::Separators)?;
    /// assert_eq!(number.machine_format(), "93091700377");
    /// // Only the non-digit mode removes a slash.
    /// assert_eq!(Rijksregisternummer::parse_with("9309/1700377", CleanMode::Separators).unwrap_err(), RrnError::InvalidCharacters);
    /// assert_eq!(Rijksregisternummer::parse_with("9309/1700377", CleanMode::NonDigits)?, number);
    /// // The digit count is checked before the characters.
    /// assert_eq!(Rijksregisternummer::parse_with("8309/172111", CleanMode::Separators).unwrap_err(), RrnError::InvalidLength { actual: 10 });
    /// # Ok::<(), laravel_rust_rijksregisternummer::RrnError>(())
    /// ```
    pub fn parse_with(input: &str, mode: CleanMode) -> Result<Self, RrnError> {
        let mut digits = [b'0'; 11];
        let mut count = 0usize;
        let mut keeps_non_digit = false;
        for &byte in input.as_bytes() {
            if byte.is_ascii_digit() {
                if count < 11 {
                    digits[count] = byte;
                }
                count += 1;
            } else if !mode.removes(byte) {
                keeps_non_digit = true;
            }
        }
        if count != 11 {
            return Err(RrnError::InvalidLength { actual: count });
        }
        if keeps_non_digit {
            return Err(RrnError::InvalidCharacters);
        }

        Self::checked(digits)
    }

    /// Validates 11 digits, as PHP's `RijksregisternummerHelper::isValid()`: nothing is removed first, so
    /// a trailing newline is rejected where PHP accepts one.
    ///
    /// # Errors
    ///
    /// Returns [`RrnError::InvalidLength`] for any length other than 11 bytes, then
    /// [`RrnError::InvalidCharacters`] for a byte that is not a digit, then the errors of
    /// [`Rijksregisternummer::parse`].
    pub fn from_machine(digits: &str) -> Result<Self, RrnError> {
        let bytes = digits.as_bytes();
        let digits: [u8; 11] = bytes
            .try_into()
            .map_err(|_| RrnError::InvalidLength { actual: bytes.len() })?;
        if !digits.iter().all(u8::is_ascii_digit) {
            return Err(RrnError::InvalidCharacters);
        }

        Self::checked(digits)
    }

    /// Creates a number from a birthday, a sequence number and a kind (PHP's `create()`).
    ///
    /// PHP has two `create()` methods. The helper reads the year, month and day at fixed byte offsets of
    /// the birthday string and checks no format, so it returns a string for any input, an empty birthday
    /// included, and throws only for a type that is not one of its four constants. That string can be a
    /// number that PHP's `isValid()` rejects, or one that makes it throw. PHP's object `create()` gives
    /// it to its constructor, which throws in both cases. A year outside 1900–2099 is no error in
    /// PHP: the number gets the third and fourth byte of the birthday as year digits. This takes a
    /// [`Birthday`] and returns an error in each of those cases.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`compute_check_digits`].
    pub fn create(birthday: Birthday, sequence: u16, kind: Kind) -> Result<Self, RrnError> {
        let check = compute_check_digits(birthday, sequence, kind)?;
        let parts = birthday.parts()?;
        let year = parts.year_digits;
        let month = parts.month + kind.month_offset();
        let [hundreds, tens, units] = [
            (sequence / 100) as u8,
            (sequence / 10 % 10) as u8,
            (sequence % 10) as u8,
        ];
        let digits = [
            b'0' + year / 10,
            b'0' + year % 10,
            b'0' + month / 10,
            b'0' + month % 10,
            b'0' + parts.day / 10,
            b'0' + parts.day % 10,
            b'0' + hundreds,
            b'0' + tens,
            b'0' + units,
            b'0' + check / 10,
            b'0' + check % 10,
        ];

        Self::checked(digits)
    }

    /// Checks 11 digit characters in PHP's order up to the date: check digits, month, date. Returns the
    /// number with the base of its check digits stored, and its sequence number for the caller to judge.
    fn dated(digits: [u8; 11]) -> Result<(Self, u16), RrnError> {
        let first_nine = u64::from(two(digits, 0)) * 10_000_000
            + u64::from(two(digits, 2)) * 100_000
            + u64::from(two(digits, 4)) * 1_000
            + u64::from(three(digits, 6));
        let born_2000 = century_of(first_nine, two(digits, 9)).ok_or(RrnError::InvalidChecksum)?;

        let encoded_month = two(digits, 2);
        if Kind::from_encoded_month(encoded_month).is_none() {
            return Err(RrnError::InvalidMonth { month: encoded_month });
        }
        let year = (if born_2000 { 2000 } else { 1900 }) + u16::from(two(digits, 0));
        let day = two(digits, 4);
        if self_month(digits) != 0 && !is_calendar_date(year, self_month(digits), day) {
            return Err(RrnError::InvalidDate {
                year,
                month: self_month(digits),
                day,
            });
        }

        Ok((Self { digits, born_2000 }, three(digits, 6)))
    }

    /// Checks 11 digit characters in PHP's order: check digits, month, date, sequence number.
    fn checked(digits: [u8; 11]) -> Result<Self, RrnError> {
        let (number, sequence) = Self::dated(digits)?;
        if !(1..=998).contains(&sequence) {
            return Err(RrnError::SequenceOutOfRange { actual: sequence });
        }

        Ok(number)
    }

    /// The 11 digits (PHP's `machineFormat()`).
    #[must_use]
    pub fn machine_format(&self) -> &str {
        // Invariant: every constructor stores ASCII digits only, so this cannot fail.
        match core::str::from_utf8(&self.digits) {
            Ok(digits) => digits,
            Err(_) => unreachable!("a Rijksregisternummer always holds ASCII digits"),
        }
    }

    /// The number as `yy.mm.dd-nnn.cc` (PHP's `humanFormat()` and `__toString()`).
    ///
    /// `Display` and `Debug` print `xx.xx.xx-xxx.xx` instead: a register number is personal data, and
    /// those are what loggers and error messages call. This method, [`Self::machine_format`] and serde
    /// return the number.
    ///
    /// # Example
    ///
    /// ```
    /// use laravel_rust_rijksregisternummer::Rijksregisternummer;
    ///
    /// let number = Rijksregisternummer::from_machine("93091700377")?;
    /// assert_eq!(number.human_format(), "93.09.17-003.77");
    /// assert_eq!(number.to_string(), "xx.xx.xx-xxx.xx");
    /// assert_eq!(format!("{number:?}"), "Rijksregisternummer(\"xx.xx.xx-xxx.xx\")");
    /// # Ok::<(), laravel_rust_rijksregisternummer::RrnError>(())
    /// ```
    #[must_use]
    pub fn human_format(&self) -> String {
        human_string(self.digits)
    }

    /// The birthday, or `None` when the month is not known (PHP's `getBirthday()`).
    #[must_use]
    pub fn birthday(&self) -> Option<SimpleDate> {
        let month = self.month()?;
        Some(SimpleDate::unchecked(self.year(), month, two(self.digits, 4)))
    }

    /// The year of birth, or `None` when it is not known (PHP's `getBirthYear()`).
    ///
    /// The year is unknown when the month is unknown and the year digits are `00`.
    #[must_use]
    pub fn birth_year(&self) -> Option<u16> {
        let year = self.year();
        if self.month().is_none() && (year == 1900 || year == 2000) {
            return None;
        }

        Some(year)
    }

    /// The month of birth, 1–12, or `None` when it is not known (PHP's `getBirthMonth()`).
    #[must_use]
    pub fn birth_month(&self) -> Option<u8> {
        self.month()
    }

    /// The day of the month of birth, or `None` when the month is not known (PHP's
    /// `getBirthDayOfMonth()`).
    #[must_use]
    pub fn birth_day_of_month(&self) -> Option<u8> {
        self.month()?;
        Some(two(self.digits, 4))
    }

    /// The two check digits, 1–97 (PHP's `getCheckDigits()`).
    #[must_use]
    pub fn check_digits(&self) -> u8 {
        two(self.digits, 9)
    }

    /// The sequence number, 1–998 (PHP's `getSequenceNumber()`).
    #[must_use]
    pub fn sequence_number(&self) -> u16 {
        three(self.digits, 6)
    }

    /// The gender (PHP's `getGender()`): an odd sequence number is male, an even one female, and a
    /// bisnummer with unknown gender has none.
    #[must_use]
    pub fn gender(&self) -> Gender {
        if self.kind() == Kind::BisUnknownGender {
            return Gender::Unknown;
        }
        if self.sequence_number().is_multiple_of(2) {
            Gender::Female
        } else {
            Gender::Male
        }
    }

    /// The kind of number (PHP's `getType()`).
    #[must_use]
    pub fn kind(&self) -> Kind {
        // Invariant: validation only accepts an encoded month in one of the four bands.
        match Kind::from_encoded_month(two(self.digits, 2)) {
            Some(kind) => kind,
            None => unreachable!("a Rijksregisternummer always holds a month in the four bands"),
        }
    }

    /// Whether this is a bisnummer, with known or unknown gender (PHP's `isBis()`).
    #[must_use]
    pub fn is_bis(&self) -> bool {
        matches!(self.kind(), Kind::BisUnknownGender | Kind::BisKnownGender)
    }

    /// Whether this is a rijksregisternummer (PHP's `isRijksregisternummer()`).
    #[must_use]
    pub fn is_rijksregisternummer(&self) -> bool {
        self.kind() == Kind::Rijksregisternummer
    }

    /// Whether this is a self-assigned number (PHP's `isSelfAssigned()`).
    #[must_use]
    pub fn is_self_assigned(&self) -> bool {
        self.kind() == Kind::SelfAssigned
    }

    /// Whether the month of birth is known (PHP's `isKnownBirthday()`).
    #[must_use]
    pub fn is_known_birthday(&self) -> bool {
        self.month().is_some()
    }

    /// The year, read with the century the check digits selected.
    fn year(&self) -> u16 {
        (if self.born_2000 { 2000 } else { 1900 }) + u16::from(two(self.digits, 0))
    }

    /// The month of birth from 1 to 12, or `None` when it is not known.
    fn month(&self) -> Option<u8> {
        let month = two(self.digits, 2) - self.kind().month_offset();
        (month != 0).then_some(month)
    }
}

/// What `Display` and `Debug` print instead of a register number.
const REDACTED: &str = "xx.xx.xx-xxx.xx";

impl fmt::Display for Rijksregisternummer {
    /// Prints `xx.xx.xx-xxx.xx`, never the number: a register number is personal data, and `Display` is
    /// what loggers and error messages call. [`Rijksregisternummer::human_format`] and
    /// [`Rijksregisternummer::machine_format`] return it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED)
    }
}

impl fmt::Debug for Rijksregisternummer {
    /// Prints `Rijksregisternummer("xx.xx.xx-xxx.xx")`, never the number.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Rijksregisternummer(\"{self}\")")
    }
}

impl FromStr for Rijksregisternummer {
    type Err = RrnError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Rijksregisternummer {
    /// Serializes the number as [`Rijksregisternummer::human_format`] writes it: serializing is
    /// deliberate, so it is not redacted.
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&human_string(self.digits))
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Rijksregisternummer {
    /// Deserializes through [`Rijksregisternummer::parse`]. A value that is not a string, such as a JSON
    /// number, gives a fixed message: the deserializer's own error quotes the value, and that value may
    /// be a register number.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        const NOT_A_STRING: &str = "a national register number must be a string";
        let text = String::deserialize(deserializer).map_err(|_| serde::de::Error::custom(NOT_A_STRING))?;
        Self::parse(&text).map_err(serde::de::Error::custom)
    }
}

/// Removes what `mode` removes (PHP's `RijksregisternummerHelper::clean()`).
///
/// PHP returns an empty string for `null`; Rust has no null to clean.
///
/// # Example
///
/// ```
/// use laravel_rust_rijksregisternummer::{CleanMode, clean};
///
/// assert_eq!(clean("93.09.17-003.77", CleanMode::Separators), "93091700377");
/// assert_eq!(clean("83 09\t17", CleanMode::Separators), "8309\t17");
/// assert_eq!(clean("83 09\t17", CleanMode::NonDigits), "830917");
/// // A newline is not a digit either, and not one of the separators.
/// assert_eq!(clean("93091700377\n", CleanMode::NonDigits), "93091700377");
/// assert_eq!(clean("93091700377\n", CleanMode::Separators), "93091700377\n");
/// // PHP's `/\D/` works on bytes: a digit in another script is not an ASCII digit.
/// assert_eq!(clean("83\u{660}\u{661}", CleanMode::NonDigits), "83");
/// assert_eq!(clean("83\u{660}\u{661}", CleanMode::Separators), "83\u{660}\u{661}");
/// ```
#[must_use]
pub fn clean(input: &str, mode: CleanMode) -> String {
    let cleaned: Vec<u8> = input.bytes().filter(|&byte| !mode.removes(byte)).collect();
    // `Separators` removes ASCII separator bytes and leaves every other byte, so what remains is still
    // UTF-8. `NonDigits` keeps the ASCII digit bytes only, so what remains is ASCII, which is UTF-8 too.
    match String::from_utf8(cleaned) {
        Ok(cleaned) => cleaned,
        Err(_) => unreachable!("removing ASCII bytes keeps the text valid"),
    }
}

/// Formats 11 digits as `yy.mm.dd-nnn.cc`, and returns anything else unchanged (PHP's
/// `RijksregisternummerHelper::format()`).
///
/// The digits are not validated, as in PHP. PHP accepts one trailing newline and drops it; here such
/// input is returned unchanged.
///
/// # Example
///
/// ```
/// use laravel_rust_rijksregisternummer::format;
///
/// assert_eq!(format("93091700377"), "93.09.17-003.77");
/// assert_eq!(format("9309170037"), "9309170037");
/// ```
#[must_use]
pub fn format(input: &str) -> Cow<'_, str> {
    let digits: [u8; 11] = match input.as_bytes().try_into() {
        Ok::<[u8; 11], _>(digits) if digits.iter().all(u8::is_ascii_digit) => digits,
        _ => return Cow::Borrowed(input),
    };

    Cow::Owned(human_string(digits))
}

/// Whether 11 digits are a valid number (PHP's `RijksregisternummerHelper::isValid()`).
///
/// Nothing is removed first. Where PHP throws for a number whose check digits are valid and whose month
/// is outside the four bands, this returns `false`.
#[must_use]
pub fn is_valid(digits: &str) -> bool {
    Rijksregisternummer::from_machine(digits).is_ok()
}

/// The check digits of the number that [`Rijksregisternummer::create`] makes from these parts (PHP's
/// `computeCheckDigits()`, which returns them as two characters).
///
/// # Errors
///
/// Returns the errors of [`Birthday::new`] for the birthday, then
/// [`RrnError::SequenceOutOfRange`] when `sequence` is not between 1 and 998.
pub fn compute_check_digits(birthday: Birthday, sequence: u16, kind: Kind) -> Result<u8, RrnError> {
    let parts = birthday.parts()?;
    if !(1..=998).contains(&sequence) {
        return Err(RrnError::SequenceOutOfRange { actual: sequence });
    }
    Ok(check_of(&parts, sequence, kind))
}

/// The check digits of the number made from these parts: the nine digits of the year, the month with the
/// kind's offset, the day and the sequence, on the base of the year.
fn check_of(parts: &Parts, sequence: u16, kind: Kind) -> u8 {
    let first_nine = u64::from(parts.year_digits) * 10_000_000
        + u64::from(parts.month + kind.month_offset()) * 100_000
        + u64::from(parts.day) * 1_000
        + u64::from(sequence);

    check_digits_of(first_nine, parts.born_2000)
}

/// The check digits of the first nine digits of a number: 97 minus the remainder of the nine digits
/// divided by 97, with a 2 in front of them for a year from 2000 on.
fn check_digits_of(first_nine: u64, born_2000: bool) -> u8 {
    (97 - (u64::from(born_2000) * 2_000_000_000 + first_nine) % 97) as u8
}

/// On which base `check` is the check digits of `first_nine`: `false` for a year before 2000, `true`
/// from 2000 on. As in PHP, the base for the years before 2000 is tried first. `None` when neither fits.
fn century_of(first_nine: u64, check: u8) -> Option<bool> {
    (check == check_digits_of(first_nine, false))
        .then_some(false)
        .or_else(|| (check == check_digits_of(first_nine, true)).then_some(true))
}

/// `yy.mm.dd-nnn.cc` for 11 digit characters.
fn human_string(digits: [u8; 11]) -> String {
    let mut human = String::with_capacity(15);
    for (index, &digit) in digits.iter().enumerate() {
        if matches!(index, 2 | 4 | 9) {
            human.push('.');
        } else if index == 6 {
            human.push('-');
        }
        human.push(char::from(digit));
    }
    human
}

/// The month of birth of a number's digits from 0 (unknown) to 12, without the kind's offset.
fn self_month(digits: [u8; 11]) -> u8 {
    let offset = match Kind::from_encoded_month(two(digits, 2)) {
        Some(kind) => kind.month_offset(),
        // Invariant: `checked` rejects an encoded month outside the four bands before calling this.
        None => unreachable!("the encoded month is in one of the four bands"),
    };

    two(digits, 2) - offset
}

/// The number held by two digit characters at `start`.
fn two(digits: [u8; 11], start: usize) -> u8 {
    (digits[start] - b'0') * 10 + (digits[start + 1] - b'0')
}

/// The number held by three digit characters at `start`.
fn three(digits: [u8; 11], start: usize) -> u16 {
    u16::from(two(digits, start)) * 10 + u16::from(digits[start + 2] - b'0')
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Compares two values without printing them: a failure must not echo a number.
    macro_rules! assert_same {
        ($left:expr, $right:expr) => {
            assert!($left == $right, "two values differ")
        };
    }

    #[test]
    fn display_and_debug_never_print_the_number() {
        let number = Rijksregisternummer::from_machine("93091700377").unwrap();
        assert_same!(number.to_string(), "xx.xx.xx-xxx.xx");
        assert_same!(format!("{number:?}"), "Rijksregisternummer(\"xx.xx.xx-xxx.xx\")");
        assert_same!(number.human_format(), "93.09.17-003.77");
        assert_same!(number.machine_format(), "93091700377");
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serde_writes_the_human_form_and_reads_any_clean_form() {
        let number = Rijksregisternummer::from_machine("93091700377").unwrap();
        assert_same!(serde_json::to_string(&number).unwrap(), "\"93.09.17-003.77\"");
        let back: Rijksregisternummer = serde_json::from_str("\"93 09 17 003 77\"").unwrap();
        assert_same!(back, number);
        assert!(serde_json::from_str::<Rijksregisternummer>("\"93091700378\"").is_err());
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serde_errors_never_echo_the_number() {
        // A deserializer's own error quotes the value it could not read, and that value is a number.
        let number = "93091700377";
        let cases = [
            serde_json::from_str::<Rijksregisternummer>(number),
            serde_json::from_value(serde_json::json!(93091700377_u64)),
            serde_json::from_value(serde_json::json!(true)),
            serde_json::from_value(serde_json::json!([number])),
        ];
        for case in cases {
            let error = case.unwrap_err();
            let shown = format!("{error} {error:?}");
            assert!(!shown.contains(number), "a serde error must not show the number");
            assert_eq!(error.to_string(), "a national register number must be a string");
        }

        #[derive(serde::Deserialize, Debug)]
        struct Person {
            national_register_number: Rijksregisternummer,
        }
        let person: Person =
            serde_json::from_str(r#"{"national_register_number": "93.09.17-003.77"}"#).unwrap();
        assert_eq!(person.national_register_number.human_format(), "93.09.17-003.77");
        let error = serde_json::from_str::<Person>(&format!(r#"{{"national_register_number": {number}}}"#))
            .unwrap_err();
        let shown = format!("{error} {error:?}");
        assert!(!shown.contains(number), "a serde error must not show the number");
    }

    #[test]
    fn errors_never_carry_the_whole_number() {
        // RrnError is Copy and holds a count, a month, or the year, month and day of a date that does
        // not exist. It never holds the sequence or the check digits, so no error carries a number.
        let wrong_check = "93091700378";
        let checksum = Rijksregisternummer::from_machine(wrong_check).unwrap_err();
        assert_eq!(checksum, RrnError::InvalidChecksum);

        let impossible_date = "04023000102";
        let date = Rijksregisternummer::from_machine(impossible_date).unwrap_err();
        assert_eq!(
            date,
            RrnError::InvalidDate {
                year: 2004,
                month: 2,
                day: 30
            }
        );
        for error in [checksum, date] {
            let shown = format!("{error} {error:?}");
            assert!(!shown.contains(wrong_check), "an error must not show the number");
            assert!(
                !shown.contains(impossible_date),
                "an error must not show the number"
            );
        }
    }

    #[test]
    fn the_century_rule_is_the_same_for_making_and_for_reading_a_number() {
        // The base follows the year, in the one place where a year chooses it: before 2000 without a 2
        // in front, from 2000 on with.
        assert!(!crate::date::parts_of(1999, 9, 17).born_2000);
        assert!(crate::date::parts_of(2000, 9, 17).born_2000);
        // The raw number of 1983-09-17 with sequence 999, which the register does not assign, on the
        // 1900 base; and one for 2093-09-17 with sequence 3 on the 2000 base.
        assert_eq!(check_digits_of(830_917_999, false), 6);
        assert_eq!(century_of(830_917_999, 6), Some(false));
        assert_eq!(check_digits_of(930_917_003, true), 77);
        assert_eq!(century_of(930_917_003, 77), Some(true));
        // Wrong check digits on both bases.
        assert_eq!(century_of(930_917_003, 78), None);
        // The base for the years before 2000 is tried first, and it is the only one that fits: no nine
        // digits have the same check digits on both.
        for first_nine in 0..10_000_u64 {
            assert_ne!(
                check_digits_of(first_nine, false),
                check_digits_of(first_nine, true)
            );
        }
        assert_eq!(century_of(0, 97), Some(false));
        // Making a number follows the same rule, from the year on: 1983-09-17 with sequence 999, which
        // the register does not assign, on the 1900 base; and 2093-09-17 with sequence 3 on the 2000
        // base. No birthday and no number is built here.
        assert_eq!(
            check_of(
                &crate::date::parts_of(1983, 9, 17),
                999,
                Kind::Rijksregisternummer
            ),
            6
        );
        assert_eq!(
            check_of(&crate::date::parts_of(2093, 9, 17), 3, Kind::Rijksregisternummer),
            77
        );
    }

    /// Builds a number past validation, to read getters on numbers the register never assigns. Every one
    /// of them has sequence 999, so the public constructors refuse it: no number with a past date that
    /// could be someone's is ever made in this crate. The base of its check digits is the one the
    /// constructors store, read from the digits and not supplied here.
    fn past_validation(text: &str) -> Rijksregisternummer {
        let digits: [u8; 11] = text.as_bytes().try_into().expect("11 digits");
        let (number, sequence) = Rijksregisternummer::dated(digits).expect("right check digits and date");
        assert_eq!(sequence, 999, "a number the register never assigns");
        assert_eq!(
            Rijksregisternummer::from_machine(text).unwrap_err(),
            RrnError::SequenceOutOfRange { actual: 999 },
            "a number the register never assigns"
        );

        number
    }

    /// Getters on an unknown birth year, on both bases: the year digits are `00` with month `00`, so the
    /// year reads as unknown.
    #[test]
    fn unknown_birth_year_getters_match_php() {
        for (text, check) in [("00009999937", 37), ("00009999908", 8)] {
            let number = past_validation(text);
            assert_eq!(number.birthday(), None);
            assert_eq!(number.birth_year(), None);
            assert_eq!(number.birth_month(), None);
            assert_eq!(number.birth_day_of_month(), None);
            assert_eq!(number.check_digits(), check);
            assert_eq!(number.gender(), Gender::Male);
            assert_eq!(number.sequence_number(), 999);
            assert_eq!(number.kind(), Kind::Rijksregisternummer);
            assert!(!number.is_known_birthday());
        }
    }

    /// Getters on a complete date on the 1900 base. The repository holds no usable number with a past
    /// date, so the base is read on a number the register never assigns.
    #[test]
    fn getters_on_the_1900_base_work() {
        let number = past_validation("83091799906");
        assert_eq!(
            number.birthday().map(|date| date.to_string()),
            Some("1983-09-17".to_owned())
        );
        assert_eq!(number.birth_year(), Some(1983));
        assert_eq!(number.birth_month(), Some(9));
        assert_eq!(number.birth_day_of_month(), Some(17));
        assert_eq!(number.check_digits(), 6);
        assert_eq!(number.gender(), Gender::Male);
        assert_eq!(number.sequence_number(), 999);
        assert_eq!(number.kind(), Kind::Rijksregisternummer);
        assert!(number.is_known_birthday());
        assert!(number.is_rijksregisternummer());
    }

    #[test]
    fn a_day_above_99_is_refused_when_the_month_is_unknown() {
        // Only the two free day digits exist then: 0 to 99.
        let known_year = RrnError::InvalidDate {
            year: 2091,
            month: 0,
            day: 100,
        };
        assert_eq!(Birthday::new(2091, 0, 100).unwrap_err(), known_year);
        let birthday = Birthday::MonthUnknown { year: 2091, day: 100 };
        assert_eq!(
            compute_check_digits(birthday, 4, Kind::Rijksregisternummer),
            Err(known_year)
        );
        assert_eq!(
            Rijksregisternummer::create(birthday, 4, Kind::Rijksregisternummer),
            Err(known_year)
        );

        let unknown_year = RrnError::InvalidDate {
            year: 1900,
            month: 0,
            day: 100,
        };
        assert_eq!(Birthday::new(0, 0, 100).unwrap_err(), unknown_year);
        let birthday = Birthday::YearUnknown { day: 100 };
        assert_eq!(
            compute_check_digits(birthday, 999, Kind::Rijksregisternummer),
            Err(unknown_year)
        );
        assert_eq!(
            Rijksregisternummer::create(birthday, 999, Kind::Rijksregisternummer),
            Err(unknown_year)
        );
    }
}
