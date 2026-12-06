# 1. Made-up register numbers that the register does not assign

Date: 2026-12-05

Superseded on 2026-12-06 by [decision 2](0002-not-yet-born-dates.md): sequences 997 and 998 are assigned,
so a valid number may only use a birth date that has not happened yet.

## Context

A national register number identifies a person. The fixtures, tests and documentation of this port need
valid numbers, and none of them may be anyone's real number. The first rule for making them up was wrong:
it assumed that the sequence number counts the children of one gender born on one day, so that a sequence
of 997 or 998 could never have been reached. That holds for a complete birth date only. Five numbers made
under that rule were in series the register assigns and were published in this repository's fixtures for a
few hours; they were replaced in PR #3, and a maintainer decided to rewrite the history.

The register's rules, from its own documents:

- [IT000, het identificatienummer](https://www.ibz.rrn.fgov.be/sites/default/files/documents/nl/rijksregister/onderrichtingen/IT-lijst/IT000_Rijksregisternummer.pdf):
  for a complete birth date the sequence runs from 001 to 997 for men and from 002 to 998 for women, in
  the order of registration. When the month or the day of birth is unknown, the date becomes `yy.00.00`,
  and when the series is exhausted the day digits become 01, then 02, and so on. When nothing of the date
  is known, the fictitious date is 1 January 1900 or 1 January 2000.
- [The FAQ of the MAGDA platform](https://vlaamseoverheid.atlassian.net/wiki/spaces/MG/pages/523600290/Veelgestelde+Vragen+bij+de+Persoonsdiensten)
  (the Flemish government's access to the register): for an incomplete birth date the sequence is the rank
  within the birth year; the 500th child of one gender born on one day gets an incomplete date instead;
  the series of 1 January, 1 July and 31 December have been exhausted, because those dates stand for an
  unknown birthday; the `00.00.00` to `00.00.31` series were exhausted by 2024.

So no range of valid numbers is reserved, and every valid number with an unknown birth year or month
belongs to a series the register is assigning.

## Decision

Every valid number in this repository is made from inputs that follow these rules, and a test fails on
any number in `conformance/fixtures/synthetic.json` that does not:

- A complete birth date, not 1 January, 1 July or 31 December, with sequence 997 for a man or 998 for a
  woman. That is the 499th child of that gender born that day. On an ordinary day it would take about a
  thousand births, against about 300 a day in Belgium in recent years ([Statbel](https://statbel.fgov.be/nl/themas/bevolking/geboortecijfer-en-vruchtbaarheid)).
- A birth date with an unknown month only for a year from 2090 to 2099, with sequence 997 or 998.
- No valid number with an unknown birth year. The getters for that case are covered with a number whose
  sequence is 999, which the register never assigns; the port's constructors refuse it, so the test builds
  it past them to read the getters.
- Invalid numbers (a sequence of 0 or 999, a date that does not exist, a month outside the four bands) are
  never assigned and are used freely.

Nothing is copied from the upstream package's tests or documentation: they contain numbers of the kinds
the register assigns.

## Consequences

- `tests/synthetic_only.rs` reproduces every number of the registry from its declared inputs, checks the
  rules above on it, and scans the repository for any register number the registry does not list.
- For complete dates on ordinary days the guarantee is an inference from the birth counts, not a rule of
  the register; for the 2090s it holds until people are born in those years. This is written in
  `conformance/README.md`. A number reserved for tests would remove both doubts; the register publishes
  none.
- The Go port follows the same rule and the same fixtures.
- A made-up number that breaks the rule must not be committed to get a test to pass. Change the test.
