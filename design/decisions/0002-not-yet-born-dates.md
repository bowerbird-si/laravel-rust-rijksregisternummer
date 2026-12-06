# 2. Made-up register numbers only for birth dates that have not happened

Date: 2026-12-06

Status: supersedes decision 1.

## Context

A national register number identifies a person, and none of the numbers in this repository's fixtures,
tests and documentation may be anyone's real number.

Decision 1 allowed a valid made-up number on a complete past date with sequence 997 or 998, on the
inference that the 499th child of one gender born on one day had never been reached on an ordinary day.
Two independent audits held that this is an inference, not a rule of the register: the National Register
documents that a day's or a year's series can be exhausted, so 997 and 998 are assignable. The same audits
found two doctests that built valid numbers at run time from inputs decision 1 excluded, where no scan for
literals could see them, and a provenance test that accepted a number its declared inputs did not explain.

## Decision

1. Every valid number in this repository is for a birth date that has not happened yet: a year from 2090
   to 2099, for a complete date as for an incomplete one. The sequence number plays no part.
2. Every other number is one the register never assigns: a date that does not exist, a sequence of 000 or
   999, or a month outside the four bands. The 1900 base is reached only this way.
3. No test or doc builds a `Birthday` from a date between 1900 and 2089 that exists, or from an unknown
   year, so no number with a past date is ever made at run time.
4. The getters for the 1900 base and for an unknown year are read on numbers with sequence 999, which the
   register never assigns. They are built past the constructors, which refuse them.

Nothing is copied from the upstream package's tests or documentation: they contain numbers of the kinds
the register assigns.

## Consequences

- `tests/synthetic_only.rs` recomputes every number of the registry from its inputs as PHP's `create()`
  does, and every derived value from its named rule, so the registry cannot hold a value its inputs do not
  explain. It fails on any valid number dated before 2090, and it looks at the date before anything else.
- The same test fails on any `Birthday` in a tracked file that is built from a passed date or an unknown
  year, and scans every tracked file, its name included, for a number the registry does not list.
- The guarantee holds until people are born in the 2090s. The bound is fixed in the test and has to move
  before that year.
- The Go port follows the same rule and the same fixtures.
- The numbers that decision 1 allowed were removed from the fixtures, and a maintainer removed them from
  the repository's history.
- A made-up number that breaks this decision must not be committed to get a test to pass. Change the test.
