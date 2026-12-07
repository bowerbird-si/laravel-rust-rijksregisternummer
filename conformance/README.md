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
{ "id": "format-machine-format", "input": "93091700377", "out": { "value": "93.09.17-003.77" } }
```

A value PHP returns is `{ "value": … }`, a throw is `{ "error": "<class>", "message": "…" }`, and PHP
warnings are recorded as `{ "warnings": [ … ] }`. Cases with `"each"` in `cases/` run once per made-up
number of a category (`valid`, `invalid`, `throws`, `all`); their ids contain the number's key.

## Fixture count rule

`[fixtures] count` in `parity.toml` is the total number of entries in the `cases` arrays of
`conformance/fixtures/{clean,format,validate,inspect,create,construct}.json` (18 + 12 + 43 + 33 + 36 + 43
= 185). `synthetic.json` is the provenance list below and holds no cases.

## Synthetic numbers only

No real person's number is used in this repository. Every register number is made by PHP's `create()`
from a made-up birthday, sequence and type listed in `generate.php` (`spec()`), or derived from such a
number by a named rule. Nothing is copied from the upstream tests or documentation, which contain numbers
the register assigns. The decision record is `design/decisions/0002-not-yet-born-dates.md`.

- **Every valid number is for a birth date that has not happened yet:** a year from 2090 to 2099, for a
  complete date as for an incomplete one. The register cannot have assigned it, whatever the sequence
  number. A high sequence is not a safe choice on a past date: the National Register documents that a
  series can be exhausted, so 997 and 998 are assigned.
- **Every other number is one the register never assigns:** a wrong check digit, a sequence of 000 or 999,
  a month outside the four bands, or a date that does not exist with a day of 31 or less. A day above 31
  is not relied on: the register itself uses such day codes for a person whose birth date is unknown, so
  PHP's "invalid" does not mean "never issued" there. Numbers on the 1900 base are made this way only, so
  the arithmetic of both bases is tested without a past date that could be someone's.
- **A number made from a date that has passed, or from an unknown year, is raw.** PHP makes it and the
  fixtures hold it as digits, but the generator gives it no create case and no port builds a `Birthday`
  from its date: it is unassignable only because of its sequence. Getters are read on the raw digits,
  past the constructors, which refuse them.

`fixtures/synthetic.json` is written by the generator and maps every number to its inputs:

- `numbers`: the made-up key, the number, its birthday, sequence and type, and what PHP's `isValid()`
  says about it (`valid`, `invalid` or `throws`);
- `derived`: every other register-number-shaped value, with the number it derives from (`of`) and how.

`tests/synthetic_only.rs` keeps it so. It recomputes every number of `synthetic.json` from its inputs as
PHP's `create()` does and every derived value from its named rule, so the registry cannot hold a value its
inputs do not explain. One rule, `unassignable`, is applied to every listed number, to every derived value
and to every 11 digits found inside one, whatever the value's origin: a valid number must be for a year
from 2090 on, and the date is looked at before anything else.

The scan is a heuristic backstop, not a proof. It reads every file Git tracks (hidden files and lock
files included), their names, and every new file that is neither ignored nor hidden. It fails on 11
digits in the grouping of a register number, on 11 digits in another grouping or inside a longer run when
they are a valid number, on decimal digits of any script, and on the same shapes written with an escape
for each digit. It reports the file, the line and the shape, never the digits, because its output is
public. It does not find a number split over two literals or two lines, or inside a token of exactly 40
or 64 hexadecimal characters with a letter in it. It also fails on any `Birthday` in a tracked file that
is built from a date that has passed or from an unknown year, which would make a number at run time, in
the spellings it can read; one built from variables is not seen, so the conformance test guards the
birthdays it takes from fixtures. So an example in the README or the docs may only use a listed number,
and may only build a number for a year from 2090 on. To add one, change an input in `spec()` or a rule in
`derivations()` and regenerate.

## Lock file

`php/composer.lock` carries no author metadata. If a later `composer update` adds an `authors` block,
remove it again: this repository holds no personal names or email addresses.
