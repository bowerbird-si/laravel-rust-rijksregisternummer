# Migrating from PHP

This page maps each setbased/rijksregisternummer call to its Rust equivalent and lists where the Rust behaviour differs on purpose.

The port follows [setbased/rijksregisternummer](https://github.com/SetBased/php-rijksregisternummer)
1.6.1. Every number on this page is synthetic.

## One type for the object and the helper

PHP has a `Rijksregisternummer` object and a static `RijksregisternummerHelper` whose functions take the
number as a string. In Rust, parse once into a `Rijksregisternummer` and call its methods; the value is
always valid, so the getters cannot fail. In the tables, `$rrn` is the PHP string or object and `number`
is the parsed Rust value.

## Reading

| PHP | Rust |
| --- | --- |
| `new Rijksregisternummer($value)` | `Rijksregisternummer::parse(value)?` or `value.parse::<Rijksregisternummer>()?` |
| `new Rijksregisternummer($value, '/\D/')` | `Rijksregisternummer::parse_with(value, CleanMode::NonDigits)?` |
| `RijksregisternummerHelper::isValid($rrn)` | `is_valid(rrn)` |
| `RijksregisternummerHelper::clean($value)` | `clean(value, CleanMode::Separators)` |
| `RijksregisternummerHelper::clean($value, '/\D/')` | `clean(value, CleanMode::NonDigits)` |
| `RijksregisternummerHelper::format($rrn)` | `format(rrn)` |
| `$rrn->humanFormat()` | `number.human_format()` |
| `(string)$rrn`, `$rrn->__toString()` | `number.human_format()` (see [Privacy](#privacy)) |
| `$rrn->machineFormat()` | `number.machine_format()` |
| PHP throws for an invalid number | `Err(RrnError::…)`, see [Getting started](getting-started.md#errors) |

The getters exist on both PHP classes; the helper versions take the number as their argument.

| PHP | Rust | Returns |
| --- | --- | --- |
| `getBirthday()` | `number.birthday()` | `Option<SimpleDate>`; `.to_string()` gives PHP's `YYYY-MM-DD`, `None` is PHP's `null` |
| `getBirthYear()` | `number.birth_year()` | `Option<u16>` |
| `getBirthMonth()` | `number.birth_month()` | `Option<u8>` |
| `getBirthDayOfMonth()` | `number.birth_day_of_month()` | `Option<u8>` |
| `getCheckDigits()` | `number.check_digits()` | `u8` |
| `getSequenceNumber()` | `number.sequence_number()` | `u16` |
| `getGender()` | `number.gender()` | `Gender`; `.as_str()` gives `"M"`, `"F"` or `""` |
| `getType()` | `number.kind()` | `Kind`; `.as_i64()` gives 1, 2, 4 or 5 |
| `isBis()` | `number.is_bis()` | `bool` |
| `isRijksregisternummer()` | `number.is_rijksregisternummer()` | `bool` |
| `isSelfAssigned()` | `number.is_self_assigned()` | `bool` |
| `isKnownBirthday()` | `number.is_known_birthday()` | `bool` |

## Creating

| PHP | Rust |
| --- | --- |
| `RijksregisternummerHelper::create('1983-09-17', 997, $type)` | `Rijksregisternummer::create(Birthday::new(1983, 9, 17)?, 997, kind)?.machine_format()` |
| `Rijksregisternummer::create('1983-09-17', 997, $type)` | `Rijksregisternummer::create(Birthday::new(1983, 9, 17)?, 997, kind)?` |
| `create('1983-00-17', …)` (month unknown) | `Birthday::new(1983, 0, 17)?` or `Birthday::MonthUnknown { year: 1983, day: 17 }` |
| `create('0000-00-01', …)` (year unknown) | `Birthday::new(0, 0, 1)?` or `Birthday::YearUnknown { day: 1 }` |
| A `YYYY-MM-DD` string | `Birthday::Date(SimpleDate::from_iso(text)?)` |
| `RijksregisternummerHelper::computeCheckDigits($birthday, $sequence, $type)` | `compute_check_digits(birthday, sequence, kind)?`; format with `{:02}` for PHP's two characters |
| `RijksregisternummerHelper::TYPE_RIJKSREGISTERNUMMER` (1) | `Kind::Rijksregisternummer` |
| `RijksregisternummerHelper::TYPE_BISNUMMER_UNKNOWN_GENDER` (2) | `Kind::BisUnknownGender` |
| `RijksregisternummerHelper::TYPE_BISNUMMER_KNOWN_GENDER` (4) | `Kind::BisKnownGender` |
| `RijksregisternummerHelper::TYPE_SELF_ASSIGNED` (5) | `Kind::SelfAssigned` |
| An integer from the database | `Kind::from_i64(value)`, `None` for anything else |

```rust
use laravel_rust_rijksregisternummer::{Birthday, Kind, Rijksregisternummer, RrnError};

fn main() -> Result<(), RrnError> {
    // PHP: RijksregisternummerHelper::create('2004-06-30', 998, RijksregisternummerHelper::TYPE_RIJKSREGISTERNUMMER)
    let number = Rijksregisternummer::create(Birthday::new(2004, 6, 30)?, 998, Kind::Rijksregisternummer)?;
    assert_eq!(number.machine_format(), "REDACTED-RRN");

    Ok(())
}
```

## Laravel validation

The PHP package has no Laravel rule. `RijksregisternummerRule` (feature `laravel`, on by default) is new
in the port; [Getting started](getting-started.md#validate-request-input) shows how to use it and what
passes. Its message is "The *field* field must be a valid national register number."

## Privacy

A register number is personal data. PHP's `__toString()` returns the number; the port's `Display` and
`Debug` print `xx.xx.xx-xxx.xx` and `Rijksregisternummer("xx.xx.xx-xxx.xx")`, so a log line or `{:?}`
never holds it. No error holds the whole number either: `InvalidDate` carries the date it was given,
`InvalidMonth` the encoded month and `SequenceOutOfRange` the sequence number. Where PHP code relied on
string conversion, call `human_format()`. Serde serializes the human form on purpose and deserializes
any form `parse` accepts; a value that is not a string fails with a fixed message, because the
deserializer's own error would quote it. Hashing does not hide a number: the hasher receives every digit,
and an unkeyed 64-bit hash is reversed by trying every number. The validation rule's message names the
field, never the number; when old input is flashed back to a form, leave the field out.

## Differences

Each one is a `diverged` row in the package's `parity.toml`, with tests that pin PHP's behaviour and the
port's.

- **Two cleaning modes instead of any regular expression.** PHP's `clean()` and the constructor take any
  PCRE pattern, and a malformed one makes PHP warn and clean to an empty string. The port takes a
  `CleanMode`: `Separators` is PHP's default pattern and `NonDigits` is `/\D/`. For another pattern,
  clean the string yourself and pass it to `from_machine`.
- **`is_valid()` never throws.** When the check digits are valid but the encoded month is 13–19, 33–39,
  53–59 or 73–99, PHP's `isValid()` throws an exception. `is_valid()` returns `false`, and
  `from_machine()` returns `RrnError::InvalidMonth`.
- **No trailing newline.** PHP's `$` matches before one final newline, so `isValid()` accepts
  `"…\n"`, `format()` drops the newline and `machineFormat()` keeps it. The port wants exactly 11 ASCII
  digits everywhere; trim the input first if it can carry a newline.
- **`create()` and `computeCheckDigits()` reject bad input.** PHP's helper returns a string instead of an
  error: for a date that does not exist, a sequence number of 0, 999, 1000 or below 0, a year outside
  1900–2099 (read as 1999 or 2000), or a birthday that is not a date. Its own `isValid()` then rejects
  the strings for an invalid date or sequence. PHP's `Rijksregisternummer::create()` throws for those,
  and returns a valid object for a year outside the range. The port returns `RrnError::InvalidDate`,
  `SequenceOutOfRange` or `YearOutOfRange` for all of them, and the type is the `Kind` enum, so there
  is no unknown type to throw for.
- **`Display` does not print the number.** PHP's `__toString()` returns the number. Rust's `Display`,
  which `to_string()`, `{}` and loggers use, prints `xx.xx.xx-xxx.xx` (see [Privacy](#privacy)).
  `human_format()` returns the number, and serde writes it.
