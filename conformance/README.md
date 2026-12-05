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
`conformance/fixtures/{clean,format,validate,inspect,create,construct}.json` (18 + 12 + 46 + 36 + 42 + 51
= 205). `synthetic.json` is the provenance list below and holds no cases.

## Synthetic numbers only

No real person's number appears in this repository. Every register number is made by PHP's `create()`
from a made-up birthday, sequence and type listed in `generate.php` (`spec()`), or derived from such a
number by a named rule. Nothing is copied from the upstream tests or documentation.

`fixtures/synthetic.json` is written by the generator and maps every number to its inputs:

- `numbers`: the made-up key, the number, its birthday, sequence and type, and what PHP's `isValid()`
  says about it (`valid`, `invalid` or `throws`);
- `derived`: every other register-number-shaped value, with the number it derives from (`of`) and how.

`tests/synthetic_only.rs` scans every text file of the repository for a run of at least 11 ASCII digits
and for every `yy.mm.dd-nnn.cc`, and fails on any literal that `synthetic.json` does not list, with its
file and line. So an example in the README or the docs may only use a listed number. To add one, add an
input to `spec()` or a rule to `derivations()` and regenerate.

## Lock file

`php/composer.lock` carries no author metadata. If a later `composer update` adds an `authors` block,
remove it again: this repository holds no personal names or email addresses.
