# laravel-rust-rijksregisternummer

<!-- kit:badges -->
[![CI](https://img.shields.io/github/actions/workflow/status/bowerbird-si/laravel-rust-rijksregisternummer/ci.yml?branch=main&style=flat&logo=githubactions&logoColor=white&label=CI)](https://github.com/bowerbird-si/laravel-rust-rijksregisternummer/actions/workflows/ci.yml) [![status: pre-release](https://img.shields.io/badge/status-pre--release-orange?style=flat)](#status-and-licence) [![docs](https://img.shields.io/badge/docs-guide-blue?style=flat&logo=readthedocs)](https://github.com/bowerbird-si/laravel-rust-rijksregisternummer/blob/main/docs/index.md) [![PHP parity: full](https://img.shields.io/badge/parity-full%20%C2%B7%20185%20fixtures-brightgreen?style=flat&logo=php)](#php-parity) [![MSRV 1.99](https://img.shields.io/badge/MSRV-1.99-blue?style=flat&logo=rust)](#compatibility) [![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue?style=flat)](LICENSE) [![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-brightgreen?style=flat&logo=rust)](https://github.com/bowerbird-si/laravel-rust-rijksregisternummer/blob/main/crates/laravel-rust-rijksregisternummer/src/lib.rs)
<!-- /kit:badges -->

Rust port of [`setbased/rijksregisternummer`](https://github.com/SetBased/php-rijksregisternummer): validate,
format, parse and create Belgian national register numbers (rijksregisternummer, bisnummer and
self-assigned numbers), with a validation rule for Laravel for Rust.

A national register number has 11 digits, written `yy.mm.dd-nnn.cc`: the year and an encoded month and
day of birth, a three-digit sequence number and two check digits. The core types work in any Rust program;
the validation rule needs Laravel for Rust. Behaviour is tested against fixtures that PHP itself generates.

**A register number is personal data.** `Display` and `Debug` print `xx.xx.xx-xxx.xx`, so a logger or a
`{:?}` never writes the number; `human_format()`, `machine_format()` and serde return it when you ask. Every
number in this README and the guide is synthetic, made from an invented birthday and sequence number.

**Status:** pre-release, not released yet.

## Quick start

```toml
[dependencies]
laravel-rust-rijksregisternummer = { git = "https://github.com/bowerbird-si/laravel-rust-rijksregisternummer" }
```

```rust
//! Quick start: parse, inspect and create a Belgian national register number.
//! Every number in this example is synthetic: it was generated from a made-up date and sequence.

use laravel_rust_rijksregisternummer::{Birthday, Kind, Rijksregisternummer};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Dirty input is cleaned: dots, dashes and spaces are removed.
    let number = Rijksregisternummer::parse("93.09.17-003.77")?;
    println!("Machine format: {}", number.machine_format());
    println!("Human format:   {}", number.human_format());
    println!(
        "Born: {}",
        number
            .birthday()
            .map_or_else(|| "unknown".to_owned(), |date| date.to_string())
    );
    println!(
        "Gender: {} ({}), kind: {}",
        number.gender(),
        number.sequence_number(),
        number.kind().as_i64()
    );

    // A bisnummer with unknown gender has no gender.
    let bis = Rijksregisternummer::create(Birthday::new(2093, 9, 17)?, 2, Kind::BisUnknownGender)?;
    println!("Bisnummer: {}, gender: {:?}", bis.human_format(), bis.gender());

    // Creating rejects what PHP's create() accepts: a date that does not exist.
    assert!(Birthday::new(2001, 2, 29).is_err());

    Ok(())
}
```

The same program is [`crates/laravel-rust-rijksregisternummer/examples/quickstart.rs`](crates/laravel-rust-rijksregisternummer/examples/quickstart.rs);
CI builds and runs it.

It prints the machine and human formats, the birthday 2093-09-17, gender `M` with sequence number 3 and
kind 1, then the bisnummer `93.29.17-002.24`, whose gender is unknown.

### Validation rule

With the default `laravel` feature, `RijksregisternummerRule` validates request input. It removes dots,
dashes and spaces, then checks the 11 digits:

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

As with Laravel's own rules, a missing field or an empty or whitespace-only string passes unless the
field is also `required`, and a null value passes only when the field is nullable (an `Option<String>`).
Any other invalid string and any value that is not a string fail with the default message "This field
must be a valid national register number." It names no field and no value: the name of a field inside a
map contains a key that was submitted. A message you attach with `Rule::message` replaces the default;
use fixed text there too, because its `:attribute` is the field's path when no label is set. When you
flash old input back to a form, leave this field out.

## PHP parity

<!-- kit:parity -->
Follows [setbased/rijksregisternummer](https://github.com/SetBased/php-rijksregisternummer) 1.6.1 (commit `b1a3f85c7bfa`).

| Parity level | Abilities | Covered | Diverged | Planned | PHP fixtures | Last verified |
| --- | --- | --- | --- | --- | --- | --- |
| full | 44 | 37 | 7 | 0 | 185 | 2026-12-05 |

Fixtures are generated by PHP itself: PHP 8.4, setbased/exception 2.6.0, setbased/rijksregisternummer 1.6.1.

Every ability is listed in [`parity.toml`](https://github.com/bowerbird-si/laravel-rust-rijksregisternummer/blob/main/parity.toml), with the tests that cover it or the reason it differs.
<!-- /kit:parity -->

## Differences from PHP

Each difference is a `diverged` row in [`parity.toml`](parity.toml), with tests that pin PHP's behaviour
and the port's.

- **Two cleaning modes instead of any regular expression** (`rrn.helper.clean.custom_pattern`,
  `rrn.object.construct.custom_pattern`). PHP's `clean()` and the `Rijksregisternummer` constructor take
  any PCRE pattern; a malformed one makes PHP warn and clean to an empty string. The port takes a
  `CleanMode`: `Separators` is PHP's default pattern (dots, dashes and spaces) and `NonDigits` is `/\D/`.
- **`is_valid()` never throws** (`rrn.helper.is_valid.impossible_month`). When the check digits are
  valid but the encoded month is 13–19, 33–39, 53–59 or 73–99, PHP's `isValid()` throws an exception. The
  port's `is_valid()` returns `false`, and `Rijksregisternummer::from_machine()` returns
  `RrnError::InvalidMonth`.
- **No trailing newline** (`rrn.helper.is_valid.trailing_newline`). The `$` at the end of PHP's patterns
  also matches before one final newline, so `isValid()` accepts `"…\n"`, `format()` drops the newline and
  `machineFormat()` keeps it. In the port `is_valid`, `from_machine` and `parse` want exactly 11 ASCII
  digits and refuse it; `CleanMode::NonDigits` removes it as any other character; `format` returns it
  unchanged. Trim the input first if it can carry a newline.
- **`create()` and `compute_check_digits()` reject bad input** (`rrn.helper.create.invalid_input`,
  `rrn.object.create.invalid_input`). PHP's helper reads the year, month and day at fixed byte offsets of
  the birthday string and checks no format, so it returns a string for any input, an empty birthday
  included, and throws only for a type that is not one of its four constants. The string can be a number
  that PHP's own `isValid()` rejects, or one that makes `isValid()` throw. PHP's object `create()` gives it
  to its constructor, which throws `UnexpectedValueException` in the first case and `FallenException` in
  the second. A year outside 1900–2099 is not an error in PHP: the number gets the third and fourth byte of
  the birthday as year digits, so 2199 reads as 2099. The port takes a `Birthday`: a string that is not a
  date fails in `SimpleDate::from_iso` with `InvalidDateFormat`, a date in that shape that does not exist
  with `InvalidDate`, and `create` returns `InvalidDate`, `SequenceOutOfRange` or `YearOutOfRange`. The
  type is the `Kind` enum, so there is no unknown type to throw for.
- **`Display` does not print the number** (`rrn.object.to_string`). PHP's `__toString()` returns the
  number. Rust's `Display`, which `to_string()`, `{}` and loggers use, prints `xx.xx.xx-xxx.xx`, because a
  register number is personal data. `human_format()` returns the number, and serde writes it.

## Installation and configuration

The crate is not on crates.io yet; add it from GitHub as in the quick start.

| Feature | Default | What it adds |
| --- | --- | --- |
| `laravel` | on | `RijksregisternummerRule`, a validation rule for Laravel for Rust |
| `serde` | on | `Serialize` (the human form) and `Deserialize` (any form `parse` accepts) |

Without Laravel for Rust, turn the default features off; the core (`Rijksregisternummer`, `Birthday`,
`is_valid`, `clean`, `format`, `compute_check_digits`) has no framework dependency:

```toml
[dependencies]
laravel-rust-rijksregisternummer = { git = "https://github.com/bowerbird-si/laravel-rust-rijksregisternummer", default-features = false }
```

There is nothing to configure.

The [guide](docs/index.md) covers reading, creating and validating numbers, the validation rule and how
to keep the number out of logs. [Migrating from PHP](docs/migrating-from-php.md) maps each PHP call to its
Rust equivalent.

## Compatibility

<!-- kit:compatibility -->
| Crate | Framework | Lowest supported | Latest tested | MSRV |
| --- | --- | --- | --- | --- |
| `laravel-rust-rijksregisternummer` | `laravel-rust` 0.2 | 0.2.0 | 0.2.0 | 1.99 |
<!-- /kit:compatibility -->

<!-- kit:counts -->
39 tests · 185 PHP fixtures (counted by `kit readme`)
<!-- /kit:counts -->

<!-- kit:related -->
## Related packages

- [`laravel-go-rijksregisternummer`](https://github.com/bowerbird-si/laravel-go-rijksregisternummer): the Go version of this package.
- [`laravel-rust-iban`](https://github.com/bowerbird-si/laravel-rust-iban) ([docs](https://oss.bowerbird.si/iban/)): validate IBAN bank accounts in Belgian onboarding and payroll flows.
- [`laravel-rust-ogm`](https://github.com/bowerbird-si/laravel-rust-ogm) ([docs](https://oss.bowerbird.si/ogm/)): structured payment references (OGM/VCS) for Belgian billing flows.
- [`laravel-rust-disposable-domains`](https://github.com/bowerbird-si/laravel-rust-disposable-domains): reject throwaway email domains on registration and identity forms.
<!-- /kit:related -->

## Contributing

Contributions of every size are welcome: bug reports, failing test cases, docs fixes, new features.
AI-assisted contributions are welcome too; please say what you checked. Run `scripts/kit ci` before
opening a pull request, and see [CONTRIBUTING.md](CONTRIBUTING.md). If you aren't sure, open an issue
first. Please use synthetic register numbers only: a test fails on any number it doesn't know.

## Credits

A port of [setbased/rijksregisternummer](https://github.com/SetBased/php-rijksregisternummer), MIT
licensed. Its licence notice is in [NOTICE](NOTICE).

## Status and licence

Pre-release: not released yet. Maintenance status: active. MIT licensed, see [LICENSE](LICENSE).

Community package, not affiliated with Laravel.
