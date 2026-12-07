# 2. Made-up register numbers only for birth dates that have not happened

Date: 2026-12-06

Status: supersedes decision 1.

## Context

A national register number identifies a person, and none of the numbers in this repository's fixtures,
tests and documentation may be anyone's real number.

Decision 1 allowed a valid made-up number on a complete past date with sequence 997 or 998, on the
inference that the 499th child of one gender born on one day had never been reached on an ordinary day.
Two independent audits held that this is an inference, not a rule of the register: the National Register
documents that a day's or a year's series can be exhausted, so 997 and 998 are assignable. Audits of the
port then found two doctests that built valid numbers at run time from inputs decision 1 excluded, a
provenance test that accepted a number its declared inputs did not explain, and tests that built a
`Birthday` from a passed date found in fixture data.

What the register says of itself shapes the decision:

- [IT000, het identificatienummer](https://www.ibz.rrn.fgov.be/sites/default/files/documents/nl/rijksregister/onderrichtingen/IT-lijst/IT000_Rijksregisternummer.pdf):
  for a complete birth date the sequence runs from 001 to 997 for men and from 002 to 998 for women, in
  the order of registration, and a series that is exhausted rolls over to another form of date.
- [The KSZ, format of the INSZ](https://www.ksz-bcss.fgov.be/nl/project/rijksregisterksz-registers): the
  first six digits are the birth date as far as it is known; for a BIS number the month is increased by
  40 when the gender is known and by 20 when it is not; the counter is even for women and odd for men,
  and for a BIS number odd also when the gender is unknown; and when the register creates a number for a
  person whose birth date is unknown, the day is above 31.
- [The KSZ integration I605](https://www.ksz-bcss.fgov.be/sites/default/files/assets/diensten_en_support/documentatie/dd80202.pdf):
  a number whose month is above 60 is a TER number, and there the six date digits are the date of
  creation, not of birth.

So PHP's validator is wider than what the register issues (it accepts a BIS number with an unknown gender
and an even counter, and it treats the fifth band as a birth date), and narrower in one place (it rejects
the day codes above 31 that the register issues).

## Decision

1. Every valid number in this repository is for a birth date that has not happened yet: a year from 2090
   to 2099, for a complete date as for an incomplete one. The sequence number plays no part. The check
   digits of these numbers select the 2000 base, so in the fifth band they read as created in the 2090s
   too.
2. Every other number is one the register does not assign, for a reason that is relied on explicitly: a
   wrong check digit, a sequence of 000 or 999, a month outside the four bands, or a date that does not
   exist with a day of 31 or less. A day above 31 is never relied on, because the register issues those.
   The 1900 base is reached only this way.
3. A number made from a date that has passed, or from an unknown year, is raw. PHP makes it and the
   fixtures hold it as digits, but it has no create case, and no test or doc builds a `Birthday` from its
   date. It is unassignable only because of its sequence number, so nothing may depend on anything else.
4. The getters for the 1900 base and for an unknown year are read on raw numbers with sequence 999. They
   are built past the constructors, which refuse them.
5. One rule decides whether 11 digits may be listed, whatever their origin: a listed number, a value
   derived from one, a number a case's input makes, and every 11 digits found inside such a value. A
   valid number must be for a year from 2090 on; the date is looked at before anything else.

Nothing is copied from the upstream package's tests or documentation: they contain numbers of the kinds
the register assigns.

## Consequences

- `tests/synthetic_only.rs` recomputes every number of the registry from its inputs as PHP's `create()`
  does, and every derived value from its named rule, so the registry cannot hold a value its inputs do not
  explain. It applies the rule of point 5 to each of them, and it fails on any valid number dated before
  2090.
- The same test fails on any `Birthday` in a tracked file that is built from a passed date or an unknown
  year, in the spellings it can read, and scans every tracked file, its name included, for a number the
  registry does not list. The scan is a heuristic backstop. The conformance test guards the birthdays it
  takes from fixture data, which the scan cannot see.
- The guarantee holds until people are born in the 2090s. The bound is fixed in the test and has to move
  before that year.
- The Go port follows the same rule and the same fixtures, including the raw numbers and the create cases
  the generator leaves out for them.
- A made-up number that breaks this decision must not be committed to get a test to pass. Change the test.
