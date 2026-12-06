# Conformance

PHP is the oracle. The pinned PHP project in `php/` runs every case in `cases/` through
setbased/rijksregisternummer 1.6.1 and writes the results to `fixtures/`. The Rust tests compare the
package's output with those fixtures.

```text
conformance/
├── cases/       inputs, one case per call or scenario, each with a stable id
├── php/         the Composer project that pins setbased/rijksregisternummer 1.6.1, and generate.php
├── fixtures/    PHP's output, generated and committed, with provenance
└── generate.sh  the regeneration command named in parity.toml
```

Regenerate in the pinned image (`[environment] image` in `parity.toml`), then compare:

```sh
scripts/kit parity regenerate
scripts/kit parity check     # fails if the committed fixtures differ from what PHP generates
```

Never edit a fixture by hand. The php-parity skill describes cases, diffs and differences from PHP.

## Self-contained fixtures

Every fixture entry holds its input next to PHP's output, so a follower port syncs `conformance/fixtures`
alone and needs neither `cases/` nor the PHP project:

```json
{ "id": "format-machine-format", "input": "83091799708", "out": { "value": "83.09.17-997.08" } }
```

A value PHP returns is `{ "value": … }`, a throw is `{ "error": "<class>", "message": "…" }`, and PHP
warnings are recorded as `{ "warnings": [ … ] }`. Cases with `"each"` in `cases/` run once per made-up
number of a category (`valid`, `invalid`, `throws`, `all`); their ids contain the number's key.

## Fixture count rule

`[fixtures] count` in `parity.toml` is the total number of entries in the `cases` arrays of
`conformance/fixtures/{clean,format,validate,inspect,create,construct}.json` (18 + 12 + 41 + 31 + 37 + 44
= 183). `synthetic.json` is the provenance list below and holds no cases.

## Synthetic numbers only

No real person's number is used in this repository. Every register number is made by PHP's `create()`
from a made-up birthday, sequence and type listed in `generate.php` (`spec()`), or derived from such a
number by a named rule. Nothing is copied from the upstream tests or documentation, which contain numbers
of the kinds below that the register assigns.

The rule follows the register's own: instruction IT000 of the Rijksregister ("Wijze van toekenning",
"Onvolledige geboortedatum" and "Onbekende geboortedatum") and the FAQ of the Flemish government's MAGDA
platform.

- **A complete birth date: sequence 997 (a man) or 998 (a woman).** For a complete date the sequence runs
  from 001 to 997 for men and from 002 to 998 for women, in the order of registration, and the 500th child
  of one gender born on one day is moved to the scheme for incomplete dates. So 997 and 998 are the 499th
  child of that gender born that day. That has happened on the dates that stand for an unknown birthday
  (1 January, 1 July and 31 December), which are never used here. On any other day it would take about a
  thousand births, against about 300 a day in Belgium in recent years.
- **An incomplete birth date (the month is unknown): only a year from 2090 to 2099.** For an incomplete
  date the sequence is the rank within the birth year, and it rolls over to the next day digits, so every
  past year is in use. Nobody has been born in the 2090s yet.
- **An unknown birth year: no valid number.** Those series are in use (the `00.00.00` to `00.00.31`
  series were exhausted by 2024). The getters for an unknown birth year are covered with the number
  `unknown-year-sequence-999`: the register assigns sequences 001 to 998 only, so a number with 999 is
  never anyone's, and the port's own constructors refuse it.
- **Invalid numbers are never assigned:** a sequence of 0 or 999, a date that does not exist, or a month
  outside the four bands.

`fixtures/synthetic.json` is written by the generator and maps every number to its inputs:

- `numbers`: the made-up key, the number, its birthday, sequence and type, and what PHP's `isValid()`
  says about it (`valid`, `invalid` or `throws`);
- `derived`: every other register-number-shaped value, with the number it derives from (`of`) and how.

Two tests keep it so. `tests/synthetic_only.rs` checks every number of `synthetic.json` against the rule
above and reproduces it from its declared inputs, and it scans every file Git tracks (hidden files and
lock files included) and every new file that is neither ignored nor hidden. It fails on 11 ASCII digits in
any grouping of a register number, valid or not, on 11 digits in another grouping or inside a longer run
of digits that are a valid number, and on 11 or more digits in another script, when `synthetic.json` does
not list them. It reports the file, the line and the shape, never the digits, because its output is
public. It does not find a number written with `\x32` escapes or split over two literals or two lines.
So an example in the README or the docs may only use a listed number. To add one, add an input to
`spec()` or a rule to `derivations()` and regenerate; a number that breaks the rule fails the test.

## Lock file

`php/composer.lock` carries no author metadata. If a later `composer update` adds an `authors` block,
remove it again: this repository holds no personal names or email addresses.
