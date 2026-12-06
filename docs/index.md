# laravel-rust-rijksregisternummer

Rust port of [setbased/rijksregisternummer](https://github.com/SetBased/php-rijksregisternummer): validate, format, parse and create Belgian national register numbers (rijksregisternummer, bisnummer and self-assigned numbers), with a validation rule for Laravel for Rust.

A national register number has 11 digits, written `yy.mm.dd-nnn.cc`:

| Digits | Meaning |
| --- | --- |
| `yy` | The last two digits of the year of birth |
| `mm` | The month of birth plus an offset that encodes the kind of number |
| `dd` | The day of birth |
| `nnn` | A sequence number from 1 to 998: odd for men and even for women, except in a bisnummer with unknown gender |
| `cc` | Two check digits: 97 minus the remainder of the first nine digits divided by 97 |

For people born in 2000 or later, the check digits are computed with a 2 in front of the nine digits;
that is how a number tells 1983 from 2083. The encoded month gives the kind:

| Encoded month | Kind | `Kind` | PHP constant |
| --- | --- | --- | --- |
| 0–12 | Rijksregisternummer | `Kind::Rijksregisternummer` | `TYPE_RIJKSREGISTERNUMMER` (1) |
| 20–32 | Bisnummer, gender unknown | `Kind::BisUnknownGender` | `TYPE_BISNUMMER_UNKNOWN_GENDER` (2) |
| 40–52 | Bisnummer, gender known | `Kind::BisKnownGender` | `TYPE_BISNUMMER_KNOWN_GENDER` (4) |
| 60–72 | Self-assigned number | `Kind::SelfAssigned` | `TYPE_SELF_ASSIGNED` (5) |

A month of 0 (or 20, 40, 60) means the month of birth is unknown; a year of `00` with an unknown month
means the year is unknown too.

The crate gives you a `Rijksregisternummer` type that is always valid, functions to clean, format and
check strings, `create()` to make a new number, and a `RijksregisternummerRule` for Laravel for Rust
validation. The core works without Laravel for Rust.

**A register number is personal data.** `Display` and `Debug` print `xx.xx.xx-xxx.xx`, never the
number, so loggers and `{:?}` don't write it, and no error holds the whole number. You get the number
only when you ask for it with `human_format()`, `machine_format()` or serde. Every number in this guide
is synthetic, made from an invented birthday and sequence number.

| If you want to… | Read |
| --- | --- |
| Install the package, read, create and validate numbers, and keep them out of logs | [Getting started](getting-started.md) |
| Find the Rust equivalent of a PHP call, and what behaves differently | [Migrating from PHP](migrating-from-php.md) |

The package is pre-release: it is not on crates.io yet.

Community package, not affiliated with Laravel.
