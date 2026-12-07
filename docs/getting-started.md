# Getting started

This page installs laravel-rust-rijksregisternummer, then reads, creates and validates Belgian national register numbers.

Every number on this page is synthetic, made from an invented birthday and sequence number.

## Install

The crate is not on crates.io yet. Add it from GitHub:

```toml
[dependencies]
laravel-rust-rijksregisternummer = { git = "https://github.com/bowerbird-si/laravel-rust-rijksregisternummer" }
```

| Feature | Default | What it adds |
| --- | --- | --- |
| `laravel` | on | `RijksregisternummerRule`, a validation rule for Laravel for Rust |
| `serde` | on | `Serialize` and `Deserialize` for `Rijksregisternummer` |

Outside a Laravel for Rust app, add `default-features = false`. Everything on this page except the
validation rule and serde still works.

## Read a number

`Rijksregisternummer::parse` removes dots, dashes and spaces, then validates what is left. It is also
the `FromStr` implementation, so `"…".parse()` works too.

```rust
use laravel_rust_rijksregisternummer::{Gender, Kind, Rijksregisternummer, RrnError};

fn main() -> Result<(), RrnError> {
    let number = Rijksregisternummer::parse("93.09.17-003.77")?;

    assert_eq!(number.machine_format(), "93091700377");
    assert_eq!(number.human_format(), "93.09.17-003.77");
    assert_eq!(number.birthday().map(|date| date.to_string()), Some("2093-09-17".to_owned()));
    assert_eq!(number.birth_year(), Some(2093));
    assert_eq!(number.birth_month(), Some(9));
    assert_eq!(number.birth_day_of_month(), Some(17));
    assert_eq!(number.sequence_number(), 3);
    assert_eq!(number.check_digits(), 77);
    assert_eq!(number.gender(), Gender::Male);
    assert_eq!(number.gender().as_str(), "M");
    assert_eq!(number.kind(), Kind::Rijksregisternummer);
    assert_eq!(number.kind().as_i64(), 1);
    assert!(number.is_rijksregisternummer());
    assert!(number.is_known_birthday());

    Ok(())
}
```

`birthday()` returns a `SimpleDate` (with `year()`, `month()`, `day()` and `Display` as `YYYY-MM-DD`), or
`None` when the month is unknown. `birth_year()`, `birth_month()` and `birth_day_of_month()` return `None`
for the parts that are unknown. `gender()` is `Gender::Male`, `Gender::Female` or `Gender::Unknown`;
`as_str()` gives PHP's `"M"`, `"F"` or `""`. A bisnummer with unknown gender has no gender:

```rust
use laravel_rust_rijksregisternummer::{Gender, Kind, Rijksregisternummer, RrnError};

fn main() -> Result<(), RrnError> {
    let bis = Rijksregisternummer::parse("93.29.17-002.24")?;
    assert_eq!(bis.kind(), Kind::BisUnknownGender);
    assert!(bis.is_bis());
    assert_eq!(bis.gender(), Gender::Unknown);
    assert_eq!(bis.birth_month(), Some(9));

    let born_2094 = Rijksregisternummer::from_machine("94063000276")?;
    assert_eq!(born_2094.birth_year(), Some(2094));
    assert_eq!(born_2094.gender().as_str(), "F");

    Ok(())
}
```

### Other input

| Call | Accepts |
| --- | --- |
| `Rijksregisternummer::parse(input)` | 11 digits with any dots, dashes and spaces (PHP's default pattern) |
| `Rijksregisternummer::parse_with(input, CleanMode::NonDigits)` | 11 digits with any other bytes around them: `NonDigits` removes every byte that is not an ASCII digit (PHP's `/\D/`) |
| `Rijksregisternummer::from_machine(digits)` | Exactly 11 ASCII digits, nothing removed |
| `is_valid(digits)` | Exactly 11 ASCII digits; returns a `bool` |

`clean(input, mode)` removes what a `CleanMode` removes and returns the rest, and `format(input)` writes
11 digits as `yy.mm.dd-nnn.cc` without validating them (any other input comes back unchanged).

### Errors

Reading returns an `RrnError`, checked in this order:

1. `InvalidLength { actual }`: not 11 digits after cleaning (for `from_machine`, not 11 bytes).
2. `InvalidCharacters`: a character the cleaning mode keeps that is not a digit.
3. `InvalidChecksum`: the check digits match neither the 1900 nor the 2000 base.
4. `InvalidMonth { month }`: the encoded month is outside the four kinds (13–19, 33–39, 53–59, 73–99).
5. `InvalidDate { .. }`: the month is known and the day is not a day of that month.
6. `SequenceOutOfRange { actual }`: the sequence number is 0 or 999.

```rust
use laravel_rust_rijksregisternummer::{Rijksregisternummer, RrnError, is_valid};

fn main() {
    assert!(is_valid("93091700377"));
    assert!(!is_valid("93091700378"));
    assert_eq!(
        Rijksregisternummer::parse("93.09.17-003.78").unwrap_err(),
        RrnError::InvalidChecksum,
    );
}
```

No error message contains the whole number. `InvalidDate` carries the date it was given, `InvalidMonth` the encoded month and `SequenceOutOfRange` the sequence number.

## Create a number

`Rijksregisternummer::create` takes a `Birthday`, a sequence number from 1 to 998 and a `Kind`, and
computes the check digits. `compute_check_digits` takes the same arguments and returns only the check
digits.

```rust
use laravel_rust_rijksregisternummer::{Birthday, Kind, Rijksregisternummer, RrnError, compute_check_digits};

fn main() -> Result<(), RrnError> {
    let birthday = Birthday::new(2094, 6, 30)?;
    let number = Rijksregisternummer::create(birthday, 2, Kind::Rijksregisternummer)?;
    assert_eq!(number.human_format(), "94.06.30-002.76");
    assert_eq!(compute_check_digits(birthday, 2, Kind::Rijksregisternummer)?, 76);

    let bis = Rijksregisternummer::create(Birthday::new(2093, 9, 17)?, 2, Kind::BisUnknownGender)?;
    assert_eq!(bis.human_format(), "93.29.17-002.24");

    Ok(())
}
```

`Birthday::new(year, month, day)` takes the year, month and day that PHP's `create()` takes as a
`YYYY-MM-DD` string. A month of 0 means the month is unknown, and the two day digits are then free (0 to
99); a year of 0 with a month of 0 means the year is unknown too. You can also build the variants
directly: `Birthday::Date(SimpleDate::from_iso("2093-09-17")?)`, `Birthday::MonthUnknown { year, day }`
and `Birthday::YearUnknown { day }`.

PHP has two `create()` methods. The helper reads the year, month and day at fixed byte offsets of the
birthday string and checks no format, so it returns a string for any input, an empty birthday or one that
is not a date included. It throws only for a type that is not one of its four constants. The string can be
a number that PHP's own `isValid()` rejects, or one that makes `isValid()` throw. The object's `create()`
gives that string to its constructor, which throws `UnexpectedValueException` in the first case and
`FallenException` in the second.

The port takes a `Birthday`. A string that is not a `YYYY-MM-DD` date fails in `SimpleDate::from_iso` with
`InvalidDateFormat`; a date in that shape that does not exist fails there with `InvalidDate`. `create`
returns an error where PHP's string is not a valid number, and where the year is outside 1900–2099:

| Input | Error |
| --- | --- |
| A date that does not exist, such as 2001-02-29 or a month of 13 | `RrnError::InvalidDate` |
| A sequence number of 0, or above 998 | `RrnError::SequenceOutOfRange` |
| A year outside 1900–2099 | `RrnError::YearOutOfRange` |

For a year outside the range PHP makes a number anyway: it takes the third and fourth byte of the birthday
as year digits, so 2199 reads as 2099.

```rust
use laravel_rust_rijksregisternummer::{Birthday, Kind, Rijksregisternummer, RrnError};

fn main() -> Result<(), RrnError> {
    assert!(matches!(Birthday::new(2001, 2, 29), Err(RrnError::InvalidDate { .. })));
    assert!(matches!(Birthday::new(1899, 12, 31), Err(RrnError::YearOutOfRange { .. })));
    assert_eq!(
        Rijksregisternummer::create(Birthday::new(2093, 9, 17)?, 999, Kind::Rijksregisternummer).unwrap_err(),
        RrnError::SequenceOutOfRange { actual: 999 },
    );

    Ok(())
}
```

## Validate request input

With the `laravel` feature, `RijksregisternummerRule` validates a field. It cleans the value like
`Rijksregisternummer::parse`, so `93.09.17-003.77`, `93091700377` and the number with spaces around it all
pass.

```rust
use laravel::validation::Validate;
use laravel_rust_rijksregisternummer::RijksregisternummerRule;
use serde::Serialize;

#[derive(Serialize, Validate)]
struct Person {
    #[validate(required, RijksregisternummerRule::new())]
    national_register_number: String,
}
```

With a rule set built by hand:

```rust
use laravel::validation::{Rule, Rules};
use laravel_rust_rijksregisternummer::RijksregisternummerRule;

fn person_rules() -> Rules {
    Rules::new().field(
        "national_register_number",
        [Rule::required(), Rule::custom(RijksregisternummerRule::new())],
    )
}
```

What passes and what fails:

| Value | Without `required` | With `required` |
| --- | --- | --- |
| Field missing | passes | fails |
| `""` or only whitespace | passes | fails |
| `null` | fails, unless the field is nullable | fails |
| A valid number, cleaned or not | passes | passes |
| Any other string, a JSON number, an array or an object | fails | fails |

A JSON number fails because the rule checks strings. Send register numbers as strings: a JSON number also
loses a leading zero. A field is nullable when the derive field is an `Option<String>`, or with
`Rules::nullable("national_register_number")`.

The default error message is "This field must be a valid national register number." It names no field
and no value: a field inside a map has the submitted key in its name. A message attached with
`Rule::message` replaces it; use fixed text there too, because its `:attribute` is the field's path when
no label is set. `RijksregisternummerRule::new().check(value)` checks a string directly, without a
validator.

## Keep the number out of logs

A register number is personal data. The type is built so that you have to ask for the number:

| Call | Prints |
| --- | --- |
| `number.to_string()`, `{number}` (`Display`) | `xx.xx.xx-xxx.xx` |
| `{number:?}` (`Debug`) | `Rijksregisternummer("xx.xx.xx-xxx.xx")` |
| `number.human_format()` | the number, `yy.mm.dd-nnn.cc` |
| `number.machine_format()` | the number, 11 digits |
| serde `Serialize` | the number, `yy.mm.dd-nnn.cc` |

```rust
use laravel_rust_rijksregisternummer::{Rijksregisternummer, RrnError};

fn main() -> Result<(), RrnError> {
    let number = Rijksregisternummer::from_machine("93091700377")?;
    assert_eq!(number.to_string(), "xx.xx.xx-xxx.xx");
    assert_eq!(format!("{number:?}"), "Rijksregisternummer(\"xx.xx.xx-xxx.xx\")");
    assert_eq!(number.human_format(), "93.09.17-003.77");

    Ok(())
}
```

So `tracing::info!(?person)` or a panic message with a struct that holds a `Rijksregisternummer` doesn't
write the number. A `String` holding it is not protected: parse input into the type as early as you can.

`Hash` and `Ord` work on the digits, so a number can be a key in a `HashMap` or a member of a `BTreeSet`.
Hashing does not hide it: the hasher receives every digit, and an unkeyed 64-bit hash is reversed by
trying every number.

Serde serializes the human form on purpose, because serializing is how you store or send the number.
Deserializing accepts any form `parse` accepts, and a value that is not a string fails with a fixed
message, because the deserializer's own error would quote it. Be deliberate about where serialized
values go: a JSON response, a queued job's payload or a cache entry holds the number.

When a form fails validation and old input is flashed back to the session, leave the register number
field out, as Laravel's `dontFlash` does for passwords.

## Next

[Migrating from PHP](migrating-from-php.md) maps each PHP call to its Rust equivalent and lists the
differences.
