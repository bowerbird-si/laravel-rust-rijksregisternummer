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

PHP's `format(null)` returns `null`, and `clean(null)` returns an empty string. Rust has no null: handle
it before the call. `format("")` and `clean("")` return an empty string.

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
| `RijksregisternummerHelper::create('2093-09-17', 3, $type)` | `Rijksregisternummer::create(Birthday::new(2093, 9, 17)?, 3, kind)?.machine_format()` |
| `Rijksregisternummer::create('2093-09-17', 3, $type)` | `Rijksregisternummer::create(Birthday::new(2093, 9, 17)?, 3, kind)?` |
| `create('2093-00-17', …)` (month unknown) | `Birthday::new(2093, 0, 17)?` or `Birthday::MonthUnknown { year: 2093, day: 17 }` |
| `create('0000-00-01', …)` (year unknown) | `Birthday::new(0, 0, day)?` or `Birthday::YearUnknown { day }` |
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
    // PHP: RijksregisternummerHelper::create('2094-06-30', 2, RijksregisternummerHelper::TYPE_RIJKSREGISTERNUMMER)
    let number = Rijksregisternummer::create(Birthday::new(2094, 6, 30)?, 2, Kind::Rijksregisternummer)?;
    assert_eq!(number.machine_format(), "94063000276");

    Ok(())
}
```

## Laravel validation

The PHP package has no Laravel rule. `RijksregisternummerRule` (feature `laravel`, on by default) is new
in the port; [Getting started](getting-started.md#validate-request-input) shows how to use it and what
passes. Its default message is "This field must be a valid national register number.", the same for every
field: it names no field, because the name of a field inside a map contains a key that was submitted. A
message attached with `Rule::message` replaces it; keep that one fixed text too.

## Privacy

A register number is personal data. PHP's `__toString()` returns the number; the port's `Display` and
`Debug` print `xx.xx.xx-xxx.xx` and `Rijksregisternummer("xx.xx.xx-xxx.xx")`, so a log line or `{:?}`
never holds it. No error holds the whole number either: `InvalidDate` carries the date it was given,
`InvalidMonth` the encoded month and `SequenceOutOfRange` the sequence number. Where PHP code relied on
string conversion, call `human_format()`. Serde serializes the human form on purpose and deserializes
any form `parse` accepts; a value that is not a string fails with a fixed message, because the
deserializer's own error would quote it. Hashing does not hide a number: the hasher receives every digit,
and an unkeyed 64-bit hash is reversed by trying every number. The validation rule's message is fixed
text that names no field and no value; when old input is flashed back to a form, leave the field out.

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
  `"…\n"`, `format()` drops the newline and `machineFormat()` keeps it. In the port `is_valid`,
  `from_machine` and `parse` want exactly 11 ASCII digits and refuse it; `CleanMode::NonDigits` removes
  it as any other character; `format` returns it unchanged. Trim the input first if it can carry a
  newline.
- **`create()` and `compute_check_digits()` reject bad input.** PHP's helper reads the year, month and day
  at fixed byte offsets of the birthday string and checks no format, so it returns a string for any input,
  an empty birthday included, and throws only for a type that is not one of its four constants. The string
  can be a number that PHP's own `isValid()` rejects, or one that makes `isValid()` throw. PHP's object
  `create()` gives it to its constructor, which throws `UnexpectedValueException` in the first case and
  `FallenException` in the second. A year outside 1900–2099 is not an error in PHP: the number gets the
  third and fourth byte of the birthday as year digits, so 2199 reads as 2099. The port takes a `Birthday`:
  a string that is not a date fails in `SimpleDate::from_iso` with `InvalidDateFormat`, a date in that shape
  that does not exist with `InvalidDate`, and `create` returns `InvalidDate`, `SequenceOutOfRange` or
  `YearOutOfRange`. The type is the `Kind` enum, so there is no unknown type to throw for.
- **`Display` does not print the number.** PHP's `__toString()` returns the number. Rust's `Display`,
  which `to_string()`, `{}` and loggers use, prints `xx.xx.xx-xxx.xx` (see [Privacy](#privacy)).
  `human_format()` returns the number, and serde writes it.
