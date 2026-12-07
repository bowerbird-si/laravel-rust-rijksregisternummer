//! No real person's register number appears in this repository.
//!
//! Every register-number-shaped literal in the repository must be listed in
//! `conformance/fixtures/synthetic.json`: either a number PHP's `create()` made from a made-up birthday and
//! sequence, or a value derived from such a number. The PHP generator writes that list with the fixtures;
//! nothing in it is typed by hand. A literal that is not listed fails these tests with its file and line,
//! never with its digits.
//!
//! Two rules keep every listed number from being anyone's. A number whose check digits are right is for a
//! date that has not happened yet, in a year from 2090 on, whichever base its check digits select. Every
//! other number is one the register does not assign: a wrong check digit, a sequence of 000 or 999, or a
//! calendar date that does not exist with a day of 31 or less. [`unassignable`] decides with arithmetic of
//! its own, not with the port's parser, and it looks at every reading's date before anything else. It runs
//! on every number the registry lists, on every value derived from one and on every 11 digits found inside
//! such a value, whatever the value's origin.
//!
//! The registry cannot hold a value its inputs do not explain: [`php_create`] recomputes every number from
//! its inputs as PHP's `create()` does, and [`derived_value`] every derived value from the number it names.
//!
//! A number made from a date that has passed, or from an unknown year, is kept as raw digits: the
//! generator gives it no create case, a test never builds a `Birthday` from it, and getters are read on
//! the raw digits past the constructors. A test or a doc that built such a `Birthday` would make a number
//! at run time that no scan for literals can see, so [`past_birthdays`] fails on each of them it can read.
//!
//! The scan is a heuristic backstop, not a proof. What Git tracks is read from the index, hidden files
//! and lock files included, through the raw bytes of each path; a file that is not added yet is read
//! from the checkout. Names, link targets and contents are decoded alike. What the scan finds, and what
//! it cannot find, is listed on [`literals`] and on [`past_birthdays`]. A failure message shows a path
//! with every digit replaced.

#![allow(clippy::expect_used)]

use std::collections::BTreeSet;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;

use laravel_rust_rijksregisternummer::{Birthday, Kind, Rijksregisternummer, RrnError, is_valid};
use serde_json::Value;
use unicode_general_category::{GeneralCategory, get_general_category};

const SYNTHETIC: &str = "conformance/fixtures/synthetic.json";

/// The first year nobody has been born in yet. A valid number is for a year from here on.
const NOT_YET_BORN: u16 = 2090;

/// Tracked files that are not UTF-8 text. The scan cannot look inside them, so each must be a binary
/// that cannot hold a number.
const BINARY_FILES: &[&str] = &[];

/// The digits of `rrn-main`, a number PHP made from a made-up birthday and sequence.
const MADE_UP: &str = "93091700377";

/// The same number with its last check digit changed, so it is not valid: `a_wrong_check` in
/// `conformance/fixtures/synthetic.json`.
const WRONG_CHECK: &str = "93091700378";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn load(relative: &str) -> Value {
    let path = repo_root().join(relative);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path:?}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse {path:?}: {e}"))
}

/// The input of a case in `conformance/cases/`: its birthday, sequence and type.
fn case_input(id: &str) -> (String, i64, Kind) {
    let find = |path: &Path| -> Option<Value> {
        let cases: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
        cases["cases"]
            .as_array()?
            .iter()
            .any(|case| case["id"] == id)
            .then_some(cases)
    };
    let cases = fs::read_dir(repo_root().join("conformance/cases"))
        .expect("the cases directory")
        .map(|entry| find(&entry.expect("directory entry").path()))
        .find(Option::is_some)
        .flatten()
        .unwrap_or_else(|| panic!("no case {id}"));
    let case = cases["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["id"] == id)
        .expect("the case");
    let input = &case["input"];

    (
        input["birthday"].as_str().expect("birthday").to_owned(),
        input["sequence"].as_i64().expect("sequence"),
        Kind::from_i64(input["type"].as_i64().unwrap_or(1)).expect("a PHP type constant"),
    )
}

/// `(int)` on a piece of a string, as PHP reads it: a run of digits at the start, with an optional sign,
/// else 0.
fn php_int(text: &str) -> i64 {
    let text = text.trim_start();
    let (sign, text) = match text.as_bytes().first() {
        Some(b'-') => (-1, &text[1..]),
        Some(b'+') => (1, &text[1..]),
        _ => (1, text),
    };
    let end = text
        .bytes()
        .position(|byte| !byte.is_ascii_digit())
        .unwrap_or(text.len());

    sign * text[..end].parse().unwrap_or(0)
}

/// What PHP's `RijksregisternummerHelper::create()` returns for these inputs.
///
/// PHP reads the birthday by character position: the year is the first four characters, the month the sixth
/// and seventh and the day the ninth and tenth. The year digits of the number are the third and fourth
/// character. The check digits use the 1900 base, with 2,000,000 added for a year of 2000 or later.
fn php_create(birthday: &str, sequence: i64, kind: Kind) -> String {
    let piece = |from: usize, to: usize| php_int(birthday.get(from..to).unwrap_or(""));
    let year = piece(0, 4);
    let month = piece(5, 7)
        + match kind {
            Kind::Rijksregisternummer => 0,
            Kind::BisUnknownGender => 20,
            Kind::BisKnownGender => 40,
            Kind::SelfAssigned => 60,
            _ => unreachable!("a PHP type constant"),
        };
    let day = piece(8, 10);
    let mut number = (year % 100) * 10_000 + month * 100 + day;
    if year >= 2000 {
        number += 2_000_000;
    }
    number = number * 1_000 + sequence;

    format!(
        "{:02}{:02}{:02}{:03}{:02}",
        piece(2, 4),
        month,
        day,
        sequence,
        97 - number % 97
    )
}

/// `YYYY-MM-DD` as its three numbers; `None` for anything else.
fn birthday_parts(birthday: &str) -> Option<(u16, u8, u8)> {
    let bytes = birthday.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let pair = |start: usize| -> Option<u16> {
        let tens = (bytes[start] as char).to_digit(10)? as u16;
        let units = (bytes[start + 1] as char).to_digit(10)? as u16;

        Some(tens * 10 + units)
    };

    Some((pair(0)? * 100 + pair(2)?, pair(5)? as u8, pair(8)? as u8))
}

/// Whether 11 ASCII digits are a number the register does not assign.
///
/// The decision uses this file's own arithmetic, not the port's parser: a parser bug must not be able to
/// hide a number. A number whose check digits are wrong on both bases is not issued. A sequence of 000 or
/// 999 is not issued. Otherwise every reading whose check digits are right must be for a date that cannot
/// be anyone's: a calendar date that does not exist, with a month of 1 to 12 and a day of 31 or less, or a
/// year from 2090 on. Nothing else is relied on: not a month outside the four bands, and not a day above
/// 31, which the register issues for a person whose birth date is unknown.
fn unassignable(digits: &str) -> bool {
    let Some(parts) = Parts::read(digits) else {
        return true;
    };
    if matches!(parts.sequence, 0 | 999) {
        return true;
    }

    [true, false]
        .into_iter()
        .filter(|&born_19xx| parts.check_is_right(born_19xx))
        .all(|born_19xx| parts.date_is_nobodys(born_19xx))
}

/// The parts of 11 ASCII digits, read by position, with the check arithmetic of the register.
struct Parts {
    year_digits: u8,
    month: u8,
    day: u8,
    sequence: u16,
    check: u8,
    first_nine: u64,
}

impl Parts {
    /// `None` when `digits` is not 11 ASCII digits.
    fn read(digits: &str) -> Option<Self> {
        let bytes = digits.as_bytes();
        if bytes.len() != 11 || !bytes.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let number = |from: usize, to: usize| {
            bytes[from..to]
                .iter()
                .fold(0u64, |number, &byte| number * 10 + u64::from(byte - b'0'))
        };

        Some(Self {
            year_digits: u8::try_from(number(0, 2)).expect("two digits"),
            month: u8::try_from(number(2, 4)).expect("two digits"),
            day: u8::try_from(number(4, 6)).expect("two digits"),
            sequence: u16::try_from(number(6, 9)).expect("three digits"),
            check: u8::try_from(number(9, 11)).expect("two digits"),
            first_nine: number(0, 9),
        })
    }

    /// Whether the check digits are those of the first nine digits on a base: 97 minus the remainder of
    /// the nine digits, with a 2 in front for the 2000 base, divided by 97.
    fn check_is_right(&self, born_19xx: bool) -> bool {
        let number = if born_19xx {
            self.first_nine
        } else {
            2_000_000_000 + self.first_nine
        };

        self.check == u8::try_from(97 - number % 97).expect("at most 97")
    }

    /// Whether the date of a reading cannot be anyone's: a calendar date that does not exist, or a year
    /// from 2090 on. Only an encoded month of 1 to 12 is read as a calendar month; for any other month
    /// nothing is relied on but the year.
    fn date_is_nobodys(&self, born_19xx: bool) -> bool {
        let year = u16::from(self.year_digits) + if born_19xx { 1900 } else { 2000 };
        if year >= NOT_YET_BORN {
            return true;
        }

        (1..=12).contains(&self.month)
            && (1..=31).contains(&self.day)
            && !date_exists(year, self.month, self.day)
    }
}

/// Whether a calendar date exists, for a month of 1 to 12 and a day of 1 to 31.
fn date_exists(year: u16, month: u8, day: u8) -> bool {
    let leap = year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];

    day <= days[usize::from(month - 1)]
}

/// Whether a port must never build this birthday. A number made from a date that has passed, or from an unknown
/// year (month `00` with year digits `00`), is unassignable only because of its sequence number.
fn passed_or_unknown(year: u16, month: u8, day: u8) -> bool {
    if month == 0 {
        return year.is_multiple_of(100)
            || ((1900..=2099).contains(&year) && year < NOT_YET_BORN && day <= 99);
    }
    let leap = year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];

    (1..=12).contains(&month)
        && (1..=days[usize::from(month - 1)]).contains(&day)
        && (1900..=2099).contains(&year)
        && year < NOT_YET_BORN
}

#[test]
fn every_number_in_the_registry_is_what_php_makes_from_its_inputs() {
    let synthetic = load(SYNTHETIC);
    let numbers = synthetic["numbers"].as_object().expect("numbers");
    let (mut kinds, mut categories) = (BTreeSet::new(), BTreeSet::new());
    for (key, entry) in numbers {
        let value = entry["value"].as_str().expect("a value");
        let birthday = entry["birthday"].as_str().expect("birthday");
        let sequence = entry["sequence"].as_i64().expect("sequence");
        let kind = Kind::from_i64(entry["type"].as_i64().expect("type")).expect("a PHP type constant");
        let category = entry["isValid"].as_str().expect("isValid");
        categories.insert(category.to_owned());
        assert!(
            php_create(birthday, sequence, kind) == value,
            "{key}: not what PHP's create() makes from its inputs"
        );

        // The rule, on the number itself. It comes first: no sequence number excuses a date that has
        // passed or is unknown.
        assert!(unassignable(value), "{key}: a number the register could assign");
        // The declared category is what the number is.
        assert!(
            is_valid(value) == (category == "valid"),
            "{key}: the isValid category and the number disagree"
        );

        let Some((year, month, day)) = birthday_parts(birthday) else {
            // A birthday that is not a date: PHP reads zeros and makes a number anyway.
            continue;
        };
        if passed_or_unknown(year, month, day) {
            // Raw: never built. It is unassignable only because of its inputs, which must say so.
            assert!(
                category == "invalid",
                "{key}: a raw number is one the port refuses"
            );
            assert!(
                !(1..=998).contains(&sequence),
                "{key}: a passed date or an unknown year may only be used with a sequence the register never assigns"
            );
            continue;
        }
        // PHP reads a year outside 1900–2099 with another century. The number says which, and a number
        // that is not a valid date says it in its error.
        let year = if (1900..=2099).contains(&year) {
            year
        } else {
            let read = match Rijksregisternummer::from_machine(value) {
                Ok(number) => number.birth_year(),
                Err(RrnError::InvalidDate { year, .. }) => Some(year),
                Err(error) => {
                    panic!("{key}: a number for a year outside 1900-2099 has no date to read: {error}")
                }
            };

            read.expect("a complete date")
        };
        let made = Birthday::new(year, month, day).and_then(|birthday| {
            Rijksregisternummer::create(
                birthday,
                u16::try_from(sequence).expect("a sequence from 0 to 999"),
                kind,
            )
        });
        match category {
            "valid" => {
                kinds.insert(kind.as_i64());
                let number = made.expect("the port makes a number of valid inputs");
                assert!(
                    number.machine_format() == value,
                    "{key}: the port makes other digits"
                );
            }
            "invalid" => assert!(made.is_err(), "{key}: the port must refuse these inputs"),
            "throws" => assert_eq!(
                made.unwrap_err(),
                RrnError::InvalidDate { year, month, day },
                "{key}"
            ),
            other => panic!("{key}: unknown isValid {other}"),
        }
    }
    assert_eq!(kinds, BTreeSet::from([1, 2, 4, 5]), "every kind is made");
    assert_eq!(
        categories,
        BTreeSet::from(["valid".to_owned(), "invalid".to_owned(), "throws".to_owned()])
    );
}

/// The value a named derivation makes of its origin. The names and the rules are those of
/// `derivations()` in `conformance/php/generate.php`; a new one is added in both places.
fn derived_value(name: &str, how: &str, origin: &str) -> String {
    let group = |from: usize, to: usize| origin[from..to].to_owned();
    let (yy, mm, dd, nnn, cc) = (group(0, 2), group(2, 4), group(4, 6), group(6, 9), group(9, 11));
    let last = origin.as_bytes()[10] - b'0';
    let rule = match name {
        "a_human" => (
            "human format yy.mm.dd-nnn.cc",
            format!("{yy}.{mm}.{dd}-{nnn}.{cc}"),
        ),
        "a_spaces" => ("groups joined by spaces", format!("{yy} {mm} {dd} {nnn} {cc}")),
        "a_dots_space_dash" => (
            "groups joined by dots, a space and a dash",
            format!("{yy}.{mm}.{dd} - {nnn}.{cc}"),
        ),
        "a_leading_space" => ("leading space", format!(" {origin}")),
        "a_trailing_space" => ("trailing space", format!("{origin} ")),
        "a_slash" => (
            "slash after the fourth digit",
            format!("{}/{}", group(0, 4), group(4, 11)),
        ),
        "a_tab" => ("trailing tab", format!("{origin}\t")),
        "a_letters" => ("prefix abc", format!("abc{origin}")),
        "a_arabic_indic" => (
            "each digit replaced by an Arabic-Indic digit",
            origin.chars().map(arabic_indic).collect::<String>(),
        ),
        "a_mixed_nondigits" => (
            "a newline, a backspace and a non-ASCII letter inserted",
            format!(
                "{}\n{}\u{8}{}é{}",
                group(0, 3),
                group(3, 7),
                group(7, 9),
                group(9, 11)
            ),
        ),
        "a_ten_digits" => ("last digit dropped", group(0, 10)),
        "a_twelve_digits" => ("a 7 appended", format!("{origin}7")),
        "a_trailing_newline" => ("trailing LF", format!("{origin}\n")),
        "a_trailing_crlf" => ("trailing CRLF", format!("{origin}\r\n")),
        "a_leading_newline" => ("leading LF", format!("\n{origin}")),
        "a_wrong_check" => (
            "last check digit plus one, modulo ten",
            format!("{}{}", group(0, 10), (last + 1) % 10),
        ),
        other => panic!("{other}: no rule for this derivation; add it next to the one in generate.php"),
    };
    assert!(
        rule.0 == how,
        "{name}: the registry describes the rule as {how:?}"
    );

    rule.1
}

#[test]
fn every_derived_value_is_what_its_rule_makes_of_the_number_it_names() {
    let synthetic = load(SYNTHETIC);
    let numbers = synthetic["numbers"].as_object().expect("numbers");
    for (name, entry) in synthetic["derived"].as_object().expect("derived") {
        let of = entry["of"].as_str().expect("an origin");
        let how = entry["how"].as_str().expect("a rule");
        let value = entry["value"].as_str().expect("a value");
        // The rule is applied to the derived value whatever its origin, as it is to every listed number.
        for (_, _, digits) in literals(value) {
            assert!(
                unassignable(&digits),
                "{name}: a number the register could assign"
            );
        }
        if let Some(case) = of.strip_prefix("the input of case ") {
            // What PHP's create() makes of a case's input, which is not a listed number.
            let made = case_input(case);
            assert!(
                how == "PHP create() output for a made-up case input",
                "{name}: {how:?}"
            );
            assert!(
                php_create(&made.0, made.1, made.2) == value,
                "{name}: not what PHP makes of case {case}"
            );
            continue;
        }
        let origin = numbers
            .get(of)
            .unwrap_or_else(|| panic!("{name}: {of} is not a listed number"));
        let origin = origin["value"].as_str().expect("a value");
        assert!(
            derived_value(name, how, origin) == value,
            "{name}: not what its rule makes of {of}"
        );
    }
}

/// Every register-number-shaped value the registry knows about, each one a number the register does not
/// assign.
struct Registered {
    /// The 11 ASCII digits of its numbers, of the values derived from them and of every 11 digits found
    /// inside such a value.
    digits: BTreeSet<String>,
}

fn registered(synthetic: &Value) -> Registered {
    let mut registered = Registered {
        digits: BTreeSet::new(),
    };
    let entries = synthetic["numbers"]
        .as_object()
        .expect("numbers")
        .iter()
        .chain(synthetic["derived"].as_object().expect("derived").iter());
    for (key, entry) in entries {
        let value = entry["value"].as_str().expect("a value");
        for (_, _, digits) in literals(value) {
            assert!(
                unassignable(&digits),
                "{key}: the registry lists a number the register could assign"
            );
            registered.digits.insert(digits);
        }
    }
    registered
}

/// What `text` holds that the registry does not list: where it is and what it looks like, never its digits.
fn unregistered(text: &str, registered: &Registered) -> Vec<(usize, &'static str)> {
    literals(text)
        .into_iter()
        .filter(|(_, _, digits)| !registered.digits.contains(digits))
        .map(|(line, shape, _)| (line, shape))
        .collect()
}

/// The files Git tracks, and the other files that are neither ignored nor hidden.
struct Files {
    tracked: Vec<PathBuf>,
    fresh: Vec<PathBuf>,
}

/// A file Git tracks, with the bytes of its blob as the index holds them. For a link the blob is its
/// target, which is what Git stores.
struct Tracked {
    path: PathBuf,
    link: bool,
    bytes: Vec<u8>,
}

/// Reads what the scan covers in `root` and fails on the first number or `Birthday` that is not allowed
/// there. A message names a file and a line, with every digit of the path replaced, and never the digits
/// of what it found.
///
/// The scan is a plain guard on the repository. What Git tracks is read from the index: each file's blob
/// as it is staged or committed, and each link's target. So the checkout cannot differ from what is
/// scanned, a link that points outside the checkout or nowhere is covered, and a name that is not UTF-8
/// is read through the raw bytes of its path. A file Git does not track yet is read from the checkout when
/// it is neither ignored nor hidden. A tracked blob that is not UTF-8 text must be listed in
/// [`BINARY_FILES`]. Returns the tracked files that were read.
fn scan(root: &Path, registered: &Registered) -> Vec<PathBuf> {
    let shown = |path: &Path| masked(&path.strip_prefix(root).unwrap_or(path).display().to_string());
    // Fails on the first number in `text` that the registry does not list. `place` says where the text is.
    let check = |path: &Path, place: &str, text: &str| {
        let shapes: Vec<_> = unregistered(text, registered)
            .into_iter()
            .chain(unregistered(&decoded(text), registered))
            .collect();
        if let Some((line, shape)) = shapes.first() {
            panic!(
                "{}:{line}: {shape} in {place}; conformance/fixtures/synthetic.json does not list it, \
                 and every register number must come from a made-up input",
                shown(path)
            );
        }
    };
    // Fails on a `Birthday` that `text` builds from a date that has passed or without a year.
    let birthdays = |path: &Path, text: &str| {
        if let Some((line, shape)) = past_birthdays(text).first() {
            panic!(
                "{}:{line}: {shape}; a test or a doc may only build a Birthday from a year from 2090 on, \
                 or from an input the port refuses",
                shown(path)
            );
        }
    };
    let mut entries: Vec<(PathBuf, Option<Tracked>)> = Vec::new();
    for tracked in tracked(root) {
        entries.push((tracked.path.clone(), Some(tracked)));
    }
    for path in source_files(root).fresh {
        entries.push((path, None));
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    entries.dedup_by(|left, right| left.0 == right.0);

    let mut read = Vec::new();
    for (path, tracked) in entries {
        check(&path, "a file name", &path.to_string_lossy());
        let text = match tracked {
            // From the index. A link is its target; its referent is not followed. A file inside the
            // repository that it points to is a blob of its own.
            Some(Tracked {
                link: true, bytes, ..
            }) => {
                check(&path, "the target of a link", &String::from_utf8_lossy(&bytes));
                continue;
            }
            Some(Tracked { bytes, .. }) => match String::from_utf8(bytes) {
                Ok(text) => text,
                Err(_) => {
                    // A blob that is not UTF-8 text has to be listed as binary: the scan cannot look inside.
                    let relative = path.strip_prefix(root).unwrap_or(&path);
                    let listed = BINARY_FILES
                        .iter()
                        .any(|name| relative.to_string_lossy() == *name);
                    assert!(
                        listed,
                        "{}: not UTF-8 text, so the scan cannot read it; add it to BINARY_FILES only if \
                         it is a binary that cannot hold a number",
                        shown(&path)
                    );
                    continue;
                }
            },
            // From the checkout: a file that is not added yet.
            None => {
                if let Ok(target) = fs::read_link(&path) {
                    check(&path, "the target of a link", &target.to_string_lossy());
                    continue;
                }
                let Ok(text) = fs::read_to_string(&path) else {
                    continue;
                };

                text
            }
        };
        read.push(path.clone());
        check(&path, "a file", &text);
        birthdays(&path, &text);
    }

    read
}

#[test]
fn every_register_number_in_the_repository_is_registered() {
    let registered = registered(&load(SYNTHETIC));
    let root = repo_root();
    let read = scan(&root, &registered);
    // A scan that read nothing would pass above, so these files must have been read.
    for name in [
        "README.md",
        "docs/getting-started.md",
        "Cargo.lock",
        SYNTHETIC,
        ".github/workflows/ci.yml",
    ] {
        assert!(read.contains(&root.join(name)), "{name} was not read");
    }
    // The kit puts links to the three licence files inside the crate. They are read as their targets.
    let targets: Vec<Vec<u8>> = tracked(&root)
        .into_iter()
        .filter(|tracked| tracked.link)
        .map(|tracked| tracked.bytes)
        .collect();
    assert!(
        targets.iter().any(|target| target == b"../../README.md"),
        "the crate's link to the README is not read as its target"
    );
}

#[test]
fn the_scan_reads_every_tracked_file() {
    let root = repo_root();
    let files = source_files(&root);
    for path in git_paths(&root, &["--cached"]) {
        assert!(
            files.tracked.contains(&root.join(&path)),
            "{} is not scanned",
            path.display()
        );
    }
    // Hidden files and lock files are tracked files.
    for name in [
        ".github/workflows/ci.yml",
        ".gitignore",
        ".agents/skills/README.md",
        "Cargo.lock",
        "conformance/php/composer.lock",
    ] {
        assert!(files.tracked.contains(&root.join(name)), "{name} is not scanned");
    }
}

#[test]
fn the_scan_reports_where_a_number_is_and_not_what_it_is() {
    let registered = registered(&load(SYNTHETIC));
    assert!(unregistered(&human(MADE_UP), &registered).is_empty());
    // A number no case made: other year digits in a listed one.
    let stranger = format!("99{}", &MADE_UP[2..]);
    assert!(!registered.digits.contains(&stranger), "the list holds it");
    let found = unregistered(&format!("fine\nx {stranger} y"), &registered);
    assert_eq!(found, vec![(2, "11 digits")]);
}

#[test]
fn a_file_name_is_scanned_too() {
    let registered = registered(&load(SYNTHETIC));
    assert!(unregistered(&format!("docs/{MADE_UP}.md"), &registered).is_empty());
    let stranger = format!("99{}", &MADE_UP[2..]);
    assert_eq!(
        unregistered(&format!("docs/{stranger}/x.yml"), &registered),
        vec![(1, "11 digits")]
    );
    // A path is shown with every digit replaced, of any script. The comparison prints neither side:
    // a path that is not masked holds a number.
    let fullwidth: String = MADE_UP.chars().map(|digit| script(0xFF10, digit)).collect();
    assert!(
        is_masked(
            &format!("docs/{MADE_UP}/{stranger}-{fullwidth}.md"),
            "docs/###########/###########-###########.md"
        ),
        "a path is not masked as expected"
    );
    // A set of digits that sits next to other sets: the mathematical double-struck digits.
    let double_struck: String = MADE_UP.chars().map(|digit| script(0x1D7D8, digit)).collect();
    assert!(
        is_masked(&format!("docs/{double_struck}.md"), "docs/###########.md"),
        "a path in double-struck digits is not masked as expected"
    );
}

/// A Git repository in a directory of its own, removed when it goes out of scope.
struct Scratch(PathBuf);

impl Scratch {
    /// An empty repository named after the test. What an earlier run left behind is removed first.
    fn git_repo(test: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("rrn-scan-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("a scratch directory");
        let scratch = Self(dir);
        scratch.git(&["init", "-q"]);

        scratch
    }

    fn git(&self, args: &[&str]) {
        let output = Command::new("git")
            .current_dir(&self.0)
            .args(args)
            .output()
            .expect("run git");
        assert!(
            output.status.success(),
            "git {} failed in the scratch repository",
            args.join(" ")
        );
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A number with right check digits, for a year from 2090 on, that no case made: `MADE_UP` with another
/// sequence number. It is built here and never written down in the repository.
fn stranger() -> String {
    let first_nine = format!("{}004", &MADE_UP[..6]);
    let number: u64 = first_nine.parse().expect("digits");

    format!("{first_nine}{:02}", 97 - (2_000_000_000 + number) % 97)
}

/// The message of the panic that `run` raises. The panic itself is not printed.
fn panic_message<T: std::fmt::Debug>(run: impl FnOnce() -> T) -> String {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let payload = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    std::panic::set_hook(hook);
    let payload = payload.expect_err("the scan must fail");

    match payload.downcast::<String>() {
        Ok(message) => *message,
        Err(payload) => (*payload.downcast::<&str>().expect("a message")).to_owned(),
    }
}

#[test]
#[cfg(unix)]
fn a_tracked_file_whose_name_is_not_utf8_is_read() {
    use std::os::unix::ffi::OsStrExt as _;

    let registered = registered(&load(SYNTHETIC));
    let scratch = Scratch::git_repo("not-utf8");
    let name = PathBuf::from(std::ffi::OsStr::from_bytes(b"notes-\xff.md"));
    let path = scratch.0.join(&name);
    fs::write(&path, "nothing to see").expect("write the file");
    scratch.git(&["add", "-A"]);

    // Git lists the file with the bytes of its name, and the scan reads it like any other file.
    assert!(
        source_files(&scratch.0).tracked.contains(&path),
        "the file is not listed for the scan"
    );
    assert!(
        scan(&scratch.0, &registered) == [path.clone()],
        "the file was not read"
    );

    fs::write(&path, format!("x {} y", stranger())).expect("write the file");
    // The index is what is scanned: the change has to be added to be seen.
    scratch.git(&["add", "-A"]);
    let message = panic_message(|| scan(&scratch.0, &registered));
    assert!(message.contains("notes-"), "the message does not name the file");
    assert!(!message.contains(&stranger()), "the message shows the number");
}

#[test]
#[cfg(unix)]
fn the_target_of_a_link_is_read() {
    let registered = registered(&load(SYNTHETIC));
    let scratch = Scratch::git_repo("dangling-link");
    // A link that points nowhere. Git stores its target, and the target holds a number.
    std::os::unix::fs::symlink(stranger(), scratch.0.join("dangling.md")).expect("create the link");

    // A link Git does not track: its target is read from the checkout.
    let message = panic_message(|| scan(&scratch.0, &registered));
    assert!(
        message.contains("the target of a link;"),
        "the message does not name the target of the link"
    );
    assert!(!message.contains(&stranger()), "the message shows the number");

    // A link Git tracks: its target is read from the index.
    scratch.git(&["add", "-A"]);
    let message = panic_message(|| scan(&scratch.0, &registered));
    assert!(
        message.contains("the target of a link;"),
        "the message does not name the target of the tracked link"
    );
    assert!(!message.contains(&stranger()), "the message shows the number");
}

#[test]
fn every_failure_message_shows_the_path_with_its_digits_replaced() {
    let registered = registered(&load(SYNTHETIC));
    let scratch = Scratch::git_repo("masked-path");
    // The directory's name holds a listed number; the file holds one that is not listed.
    let dir = scratch.0.join(format!("docs/{MADE_UP}"));
    fs::create_dir_all(&dir).expect("a directory");
    fs::write(dir.join("x.md"), format!("x {} y", stranger())).expect("write the file");
    scratch.git(&["add", "-A"]);

    let message = panic_message(|| scan(&scratch.0, &registered));
    assert!(
        message.starts_with(&masked(&format!("docs/{MADE_UP}/x.md"))),
        "the message does not start with the masked path"
    );
    assert!(!message.contains(MADE_UP), "the message shows a listed number");
    assert!(!message.contains(&stranger()), "the message shows the number");
}

#[test]
fn a_file_name_written_with_escapes_is_read_decoded() {
    let registered = registered(&load(SYNTHETIC));
    let scratch = Scratch::git_repo("encoded-name");
    let encoded: String = stranger().bytes().map(|byte| format!("%{byte:02X}")).collect();
    fs::write(scratch.0.join(format!("{encoded}.md")), "nothing to see").expect("write the file");
    scratch.git(&["add", "-A"]);

    let message = panic_message(|| scan(&scratch.0, &registered));
    assert!(
        message.contains("in a file name;"),
        "the message does not name the file's name"
    );
    assert!(!message.contains(&stranger()), "the message shows the number");
}

/// The parts of a date, without check digits, to read a date as the rule does.
fn date_parts(year_digits: u8, month: u8, day: u8) -> Parts {
    Parts {
        year_digits,
        month,
        day,
        sequence: 1,
        check: 0,
        first_nine: 0,
    }
}

#[test]
fn the_rule_decides_with_its_own_arithmetic() {
    // `MADE_UP` has the check digits of the 2000 base and not of the 1900 base.
    let main = Parts::read(MADE_UP).expect("11 digits");
    assert!(main.check_is_right(false) && !main.check_is_right(true));
    assert!(unassignable(MADE_UP));
    // Wrong on both bases.
    let wrong = Parts::read(WRONG_CHECK).expect("11 digits");
    assert!(!wrong.check_is_right(true) && !wrong.check_is_right(false));
    assert!(unassignable(WRONG_CHECK));
    // A date that has passed is nobody's only when it is a calendar date that does not exist.
    assert!(!date_parts(83, 9, 17).date_is_nobodys(true));
    assert!(date_parts(99, 2, 30).date_is_nobodys(true));
    assert!(date_parts(99, 2, 29).date_is_nobodys(true));
    assert!(!date_parts(4, 2, 29).date_is_nobodys(true));
    // A day above 31 and a month outside 1 to 12 are relied on for nothing but the year.
    assert!(!date_parts(83, 9, 99).date_is_nobodys(true));
    assert!(!date_parts(83, 13, 17).date_is_nobodys(true));
    assert!(date_parts(93, 13, 17).date_is_nobodys(false));
    // The raw numbers of the registry are unassignable because of their sequence.
    let synthetic = load(SYNTHETIC);
    for key in [
        "sequence-999-1900",
        "sequence-zero",
        "unknown-year-1900-sequence-999",
    ] {
        let value = synthetic["numbers"][key]["value"].as_str().expect("a value");
        assert!(unassignable(value), "{key}");
    }
}

/// The digits of `MADE_UP` in the human format.
fn human(digits: &str) -> String {
    format!(
        "{}.{}.{}-{}.{}",
        &digits[0..2],
        &digits[2..4],
        &digits[4..6],
        &digits[6..9],
        &digits[9..11]
    )
}

/// The Arabic-Indic digit with the same value.
fn arabic_indic(character: char) -> char {
    script(0x0660, character)
}

/// The digit with the same value in the script whose zero is `zero`.
fn script(zero: u32, character: char) -> char {
    char::from_u32(zero + character.to_digit(10).expect("a digit")).expect("a decimal digit")
}

/// A path with every decimal digit replaced, of any script, for a failure message. What counts as a
/// digit is the category, so a digit is replaced whether or not its value can be read.
fn masked(path: &str) -> String {
    path.chars()
        .map(|character| {
            if is_decimal_digit(character) {
                '#'
            } else {
                character
            }
        })
        .collect()
}

/// Whether `path` is masked to `expected`. The comparison prints neither side: a path that is not
/// masked holds a number.
fn is_masked(path: &str, expected: &str) -> bool {
    masked(path) == expected
}

/// The line and the digits of every shape in `text`, each once.
fn shapes(text: &str) -> Vec<(usize, String)> {
    let mut shapes: Vec<_> = literals(text)
        .into_iter()
        .map(|(line, _, digits)| (line, digits))
        .collect();
    shapes.sort();
    shapes.dedup();

    shapes
}

#[test]
fn the_scanner_finds_the_shapes_of_a_register_number() {
    assert_eq!(shapes(MADE_UP), vec![(1, MADE_UP.to_owned())]);
    assert_eq!(shapes(&human(MADE_UP)), vec![(1, MADE_UP.to_owned())]);
    // A wrong check digit is a number in a test too; ten digits are not a number.
    assert_eq!(
        shapes(&format!("{}\n{}", human(WRONG_CHECK), &MADE_UP[..10])),
        vec![(1, WRONG_CHECK.to_owned())]
    );
    // A Rust byte string and a URL hold the same digits.
    assert_eq!(
        shapes(&format!("b\"{MADE_UP}\" \"https://example.test/{MADE_UP}\"")),
        vec![(1, MADE_UP.to_owned())]
    );
}

#[test]
fn the_scanner_finds_a_form_that_starts_inside_a_run_of_digits() {
    // Only the shape finds this one: its check digits are wrong, and it starts inside a run of digits.
    let shaped = format!("120{}", human(WRONG_CHECK));
    assert!(
        literals(&shaped).contains(&(1, "a yy.mm.dd-nnn.cc form", WRONG_CHECK.to_owned())),
        "a form that starts inside a run of digits"
    );
    // A valid one is found by its shape and as 11 digits in a row. The 11 digits that start one place
    // earlier have right check digits too, so they are found as well: the scan does not trust the port's
    // verdict on a date.
    let found = shapes(&format!("x 12{} y", human(MADE_UP)));
    assert!(found.contains(&(1, MADE_UP.to_owned())));
    assert!(found.contains(&(1, format!("2{}", &MADE_UP[..10]))));
    // After a list ordinal. The ordinal is another token: each form is found where it starts.
    let listed = format!("1. {}\n2. {}", human(MADE_UP), human(WRONG_CHECK));
    let found = shapes(&listed);
    assert!(found.contains(&(1, MADE_UP.to_owned())), "after a list ordinal");
    assert!(
        found.contains(&(2, WRONG_CHECK.to_owned())),
        "after a second list ordinal"
    );
}

#[test]
fn the_scanner_finds_every_separator_and_grouping() {
    let groups = [
        &MADE_UP[0..2],
        &MADE_UP[2..4],
        &MADE_UP[4..6],
        &MADE_UP[6..9],
        &MADE_UP[9..11],
    ];
    let wrong = [
        &WRONG_CHECK[0..2],
        &WRONG_CHECK[2..4],
        &WRONG_CHECK[4..6],
        &WRONG_CHECK[6..9],
        &WRONG_CHECK[9..11],
    ];
    // The standard grouping with any separator between the groups, a character of another script
    // included, also when the number is not valid and when the separator is more than one byte.
    for separator in [
        ":", "|", "_", "/", " ", ".", ",", "\u{2212}", "\u{a0}", "\u{2011}", "\u{66c}",
    ] {
        for (groups, digits) in [(&groups, MADE_UP), (&wrong, WRONG_CHECK)] {
            let text = format!(
                "{}{separator}{}{separator}{}{separator}{}{separator}{}",
                groups[0], groups[1], groups[2], groups[3], groups[4]
            );
            assert_eq!(shapes(&text), vec![(1, digits.to_owned())], "a standard grouping");
        }
    }
    // Any other grouping is found when the number is valid, and not when it is not.
    assert_eq!(
        shapes(&format!(
            "{}{}{}-{}{}",
            groups[0], groups[1], groups[2], groups[3], groups[4]
        )),
        vec![(1, MADE_UP.to_owned())]
    );
    assert_eq!(
        shapes(&format!(
            "{}{}{}-{}{}",
            wrong[0], wrong[1], wrong[2], wrong[3], wrong[4]
        )),
        vec![]
    );
}

#[test]
fn the_scanner_finds_a_valid_number_inside_a_longer_run() {
    // Every window of a longer run that has right check digits is found, whatever the port says of its
    // date.
    let found = shapes(&format!("0032{MADE_UP}"));
    assert!(found.contains(&(1, MADE_UP.to_owned())));
    assert!(found.contains(&(1, format!("2{}", &MADE_UP[..10]))));
    assert_eq!(shapes(&format!("{MADE_UP}7")), vec![(1, MADE_UP.to_owned())]);
    // A longer run without right check digits in it is not one.
    assert_eq!(shapes(&format!("{WRONG_CHECK}1")), vec![]);
}

#[test]
fn the_scanner_reads_digits_of_every_script() {
    // Alone in one script.
    let arabic: String = MADE_UP.chars().map(arabic_indic).collect();
    assert_eq!(shapes(&arabic), vec![(1, MADE_UP.to_owned())]);
    // Fullwidth digits around dots, as a grouped number.
    let fullwidth = |digits: &str| -> String { digits.chars().map(|digit| script(0xFF10, digit)).collect() };
    let grouped = format!("{}.{}", fullwidth(&MADE_UP[..6]), fullwidth(&MADE_UP[6..]));
    assert_eq!(shapes(&grouped), vec![(1, MADE_UP.to_owned())]);
    // Mixed with ASCII digits, in a third script.
    let mixed: String = MADE_UP
        .chars()
        .enumerate()
        .map(|(index, character)| match index % 3 {
            0 => character,
            1 => arabic_indic(character),
            _ => script(0x0966, character),
        })
        .collect();
    assert_eq!(shapes(&mixed), vec![(1, MADE_UP.to_owned())]);
    assert_eq!(shapes(MADE_UP), vec![(1, MADE_UP.to_owned())]);
    // A script that a later Unicode version added. The table comes from `unicode-general-category`, so
    // it follows that version and not a list typed here.
    let sunuwar = |digits: &str| -> String { digits.chars().map(|digit| script(0x11BF0, digit)).collect() };
    assert_eq!(shapes(&sunuwar(MADE_UP)), vec![(1, MADE_UP.to_owned())]);
    // Five sets of mathematical digits sit in a row; the double-struck set is the second.
    let double_struck =
        |digits: &str| -> String { digits.chars().map(|digit| script(0x1D7D8, digit)).collect() };
    assert_eq!(shapes(&double_struck(MADE_UP)), vec![(1, MADE_UP.to_owned())]);
}

#[test]
fn the_scanner_decodes_escaped_digits() {
    let escaped = MADE_UP
        .bytes()
        .map(|byte| format!("\\x{byte:02x}"))
        .collect::<String>();
    assert_eq!(shapes(&escaped), vec![]);
    assert_eq!(shapes(&decoded(&escaped)), vec![(1, MADE_UP.to_owned())]);
    let unicode = MADE_UP
        .bytes()
        .map(|byte| format!("\\u{{{:x}}}", byte))
        .collect::<String>();
    assert_eq!(shapes(&decoded(&unicode)), vec![(1, MADE_UP.to_owned())]);
    let short = MADE_UP
        .bytes()
        .map(|byte| format!("\\u{byte:04x}"))
        .collect::<String>();
    assert_eq!(shapes(&decoded(&short)), vec![(1, MADE_UP.to_owned())]);
    let octal = MADE_UP
        .bytes()
        .map(|byte| format!("\\{byte:03o}"))
        .collect::<String>();
    assert_eq!(shapes(&decoded(&octal)), vec![(1, MADE_UP.to_owned())]);
    let percent = MADE_UP
        .bytes()
        .map(|byte| format!("%{byte:02X}"))
        .collect::<String>();
    assert_eq!(shapes(&decoded(&percent)), vec![(1, MADE_UP.to_owned())]);
    // Digits of another script, written as escapes.
    let arabic: String = MADE_UP
        .chars()
        .map(|digit| format!("\\u{{{:x}}}", 0x0660 + digit.to_digit(10).expect("a digit")))
        .collect();
    assert_eq!(shapes(&decoded(&arabic)), vec![(1, MADE_UP.to_owned())]);
    // Digits of another script, each byte percent-encoded.
    let arabic_utf8: String = MADE_UP.chars().map(arabic_indic).collect();
    let percent_arabic: String = arabic_utf8.bytes().map(|byte| format!("%{byte:02x}")).collect();
    assert_eq!(shapes(&decoded(&percent_arabic)), vec![(1, MADE_UP.to_owned())]);
    // An underscore inside a Unicode escape, as Rust allows.
    let underscored: String = MADE_UP
        .bytes()
        .map(|byte| format!("\\u{{0_{byte:02x}}}"))
        .collect();
    assert_eq!(shapes(&decoded(&underscored)), vec![(1, MADE_UP.to_owned())]);
    // An escaped number with a wrong checksum is still a run of 11 digits: an escape leaves nothing
    // between the digits.
    let escaped_wrong: String = WRONG_CHECK.bytes().map(|byte| format!("\\x{byte:02x}")).collect();
    assert_eq!(
        shapes(&decoded(&escaped_wrong)),
        vec![(1, WRONG_CHECK.to_owned())]
    );
    // Decoding keeps the lines.
    assert_eq!(
        shapes(&decoded(&format!("first\n{escaped}"))),
        vec![(2, MADE_UP.to_owned())]
    );
}

#[test]
fn the_scanner_leaves_dates_and_hashes_alone() {
    for text in ["2026-12-05-123", "2024-01-15T12:30:00Z", "v1.2.3"] {
        assert_eq!(shapes(text), vec![], "not a register number");
    }
    // A commit id or a crate checksum: 40 or 64 hexadecimal characters with a letter in it.
    let checksum = format!("abc{MADE_UP}{}", "d".repeat(50));
    assert_eq!(checksum.len(), 64);
    assert_eq!(shapes(&checksum), vec![]);
    // Any other hexadecimal token is read as digits.
    assert_eq!(shapes(&format!("abc{MADE_UP}zz")), vec![(1, MADE_UP.to_owned())]);
    // A long decimal is not a checksum.
    assert_eq!(
        shapes(&format!("{MADE_UP}{}", "0".repeat(19))),
        vec![(1, MADE_UP.to_owned())]
    );
}

#[test]
fn no_birthday_is_built_from_a_passed_date() {
    let before = NOT_YET_BORN - 1;
    // Inputs the port refuses, and years nobody has been born in yet.
    for text in [
        format!("Birthday::new({NOT_YET_BORN}, 9, 17)"),
        "Birthday::new(2001, 2, 29)".to_owned(),
        "Birthday::new(1899, 12, 31)".to_owned(),
        "Birthday::MonthUnknown { year: 2091, day: 0 }".to_owned(),
        "Birthday::MonthUnknown { year: 2091, day: 100 }".to_owned(),
        "Birthday::YearUnknown { day: 100 }".to_owned(),
        "Birthday::Date(SimpleDate::from_iso(\"2093-09-17\")?)".to_owned(),
        "Birthday::from_str(\"2093-09-17\")".to_owned(),
        "\"2093-09-17\".parse::<Birthday>()".to_owned(),
    ] {
        assert_eq!(
            past_birthdays(&text),
            vec![],
            "an input the port refuses, or a year from 2090 on"
        );
    }
    // A month outside the calendar is refused by the port, and must not panic in the scan.
    assert_eq!(
        past_birthdays(&format!("Birthday::new({}, 13, 17)", 2000)),
        vec![]
    );
    // A date that has passed, in every spelling the scan reads.
    let passed = "a Birthday built from a date that has passed";
    let passed_on = vec![(1, passed)];
    assert_eq!(
        past_birthdays(&format!("x\nBirthday::new({before}, 9, 17)")),
        vec![(2, passed)]
    );
    for text in [
        // Whitespace before the parenthesis, and an underscore in the number.
        format!("Birthday::new (2_0{}, 9, 17)", "00"),
        format!("Birthday::MonthUnknown {{\n    year: {before},\n    day: 0,\n}}"),
        format!("Birthday::Date(SimpleDate::new({}, 2, 29))", 2000),
        format!("Birthday::Date(SimpleDate::from_iso(\"{}-02-29\")?)", 2000),
        format!("Birthday::from_str(\"{}-02-29\")", 2000),
        format!("let b: Birthday = \"{}-02-29\".parse::<Birthday>()?;", 2000),
        // A line break before the parenthesis, and a year in hexadecimal.
        format!("Birthday::new (\n    {before},\n    9,\n    17\n)"),
        format!("Birthday::new(0x{:x}, 9, 17)", before),
        // A line break before the parenthesis of `Birthday::Date`, and a type suffix on the year.
        format!("Birthday::Date (\n    SimpleDate::new({}, 2, 29)\n)", 2000),
        format!("Birthday::new({before}u16, 9, 17)"),
        format!("Birthday::new(0x{:x}_u16, 9, 17)", before),
    ] {
        assert_eq!(
            past_birthdays(&text),
            passed_on,
            "a date that has passed, in a spelling the scan reads"
        );
    }
    assert_eq!(
        past_birthdays(&format!("Birthday::YearUnknown {{ day: {} }}", 1)),
        vec![(
            1,
            "a Birthday with an unknown birth year, a series the register is assigning"
        )]
    );
    // A birthday from variables is not read.
    assert_eq!(past_birthdays("Birthday::new(year, month, day)"), vec![]);
}

/// Why a test may not build a `Birthday` from these inputs: the port makes a number of them, for a date
/// that has passed or without a year. `None` when the port refuses them or the year has not come yet.
fn usable(year: i64, month: i64, day: i64) -> Option<&'static str> {
    if year == 0 {
        return (month == 0 && (0..=99).contains(&day))
            .then_some("a Birthday with an unknown birth year, a series the register is assigning");
    }
    if !(1900..=2099).contains(&year) {
        return None;
    }
    // An unknown month leaves the day free, up to 99. Otherwise the month is checked before it is used as
    // an index, and the date must exist.
    let exists = if month == 0 {
        (0..=99).contains(&day)
    } else {
        (1..=12).contains(&month) && {
            let (year, month, day) = (
                u16::try_from(year).ok()?,
                u8::try_from(month).ok()?,
                u8::try_from(day).ok()?,
            );
            let leap = year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
            let days = [
                31,
                if leap { 29 } else { 28 },
                31,
                30,
                31,
                30,
                31,
                31,
                30,
                31,
                30,
                31,
            ];
            (1..=days[usize::from(month - 1)]).contains(&day)
        }
    };
    if !exists {
        return None;
    }

    (year < i64::from(NOT_YET_BORN)).then_some("a Birthday built from a date that has passed")
}

/// Every `Birthday` in `text` that is built from inputs the port accepts, with line numbers.
///
/// Read: `Birthday::new(...)`, `Birthday::Date(SimpleDate::new(...))`,
/// `Birthday::Date(SimpleDate::from_iso("..."))`, `Birthday::MonthUnknown { year: ..., day: ... }` and
/// `Birthday::YearUnknown { day: ... }`. The numbers are Rust integer literals: a radix prefix and
/// underscores are allowed. Whitespace, a line break included, may stand before a parenthesis.
/// `Birthday::from_str("...")` and `"...".parse::<Birthday>()` are read too, although `Birthday` has no
/// `FromStr`: they are refused in case such a spelling is ever added.
/// Not read: a `Birthday` from variables or constants, a `SimpleDate` that is built apart from the
/// `Birthday`, a number in a `Birthday`-like name this list does not know, or a date split over two
/// literals.
fn past_birthdays(text: &str) -> Vec<(usize, &'static str)> {
    const CONSTRUCTIONS: [(&[u8], u8); 6] = [
        (b"Birthday::new", 0),
        (b"Birthday::Date", 1),
        (b"Birthday::MonthUnknown", 2),
        (b"Birthday::YearUnknown", 3),
        (b"Birthday::from_str", 4),
        (b".parse::<Birthday>()", 5),
    ];
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    for (needle, kind) in CONSTRUCTIONS {
        let mut from = 0;
        while let Some(at) = find(bytes, needle, from) {
            from = at + needle.len();
            let passed = match kind {
                0 => after_whitespace(bytes, from, b'(')
                    .and_then(|at| three_ints(&bytes[at + 1..]))
                    .and_then(|[year, month, day]| usable(year, month, day)),
                1 => after_whitespace(bytes, from, b'(').and_then(|at| date_of(&bytes[at + 1..])),
                2 => int_field(&bytes[from..], b"year")
                    .and_then(|year| int_field(&bytes[from..], b"day").and_then(|day| usable(year, 0, day))),
                3 => int_field(&bytes[from..], b"day").and_then(|day| usable(0, 0, day)),
                4 => after_whitespace(bytes, from, b'(')
                    .and_then(|at| quoted_date(bytes, at + 1))
                    .and_then(|[year, month, day]| usable(year, month, day)),
                _ => string_before(bytes, at).and_then(|[year, month, day]| usable(year, month, day)),
            };
            if let Some(reason) = passed {
                found.push((line_of(bytes, at), reason));
            }
        }
    }
    found.sort();
    found.dedup();

    found
}

fn find(bytes: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    bytes[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|at| from + at)
}

/// The index of the first byte at `from` that is not ASCII whitespace, when that byte is `open`. A line
/// break may stand before a parenthesis, as in code split over lines.
fn after_whitespace(bytes: &[u8], from: usize, open: u8) -> Option<usize> {
    let rest = &bytes[from..];
    let skipped = rest.iter().take_while(|byte| byte.is_ascii_whitespace()).count();

    (rest.get(skipped) == Some(&open)).then_some(from + skipped)
}

/// The type suffixes a Rust integer literal may end with.
const INT_SUFFIXES: &[&[u8]] = &[
    b"u8", b"u16", b"u32", b"u64", b"u128", b"usize", b"i8", b"i16", b"i32", b"i64", b"i128", b"isize",
];

/// The Rust integer literal at the start of `bytes` and its length in bytes: an optional minus sign, a
/// radix prefix (`0x`, `0o`, `0b`), digits and a type suffix, with underscores allowed as in Rust.
fn int_literal(bytes: &[u8]) -> Option<(i64, usize)> {
    let (negative, rest) = match bytes.strip_prefix(b"-") {
        Some(rest) => (true, rest),
        None => (false, bytes),
    };
    let (radix, digits) = match rest {
        [b'0', b'x', rest @ ..] => (16, rest),
        [b'0', b'o', rest @ ..] => (8, rest),
        [b'0', b'b', rest @ ..] => (2, rest),
        _ => (10, rest),
    };
    let end = digits
        .iter()
        .position(|byte| !(*byte as char).is_digit(radix) && *byte != b'_')
        .unwrap_or(digits.len());
    // A type suffix may follow the digits, as in `2091u16` or `0x7d1_u32`. A trailing underscore may
    // stand before it, or alone.
    let after_digits = &digits[end..];
    let tail = if after_digits.is_empty() || after_digits == b"_" {
        &after_digits[after_digits.len()..]
    } else {
        let after = after_digits.strip_prefix(b"_").unwrap_or(after_digits);
        INT_SUFFIXES
            .iter()
            .find_map(|name| after.strip_prefix(*name))
            .unwrap_or(after_digits)
    };
    // The literal ends where another character of a name begins.
    if tail
        .first()
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
    {
        return None;
    }
    let text = String::from_utf8_lossy(&digits[..end]).replace('_', "");
    let number = i64::from_str_radix(&text, radix).ok()?;

    Some((if negative { -number } else { number }, bytes.len() - tail.len()))
}

/// The three integer literals at the start of `bytes`, as in `(2091, 9, 17)`, each a Rust integer literal.
fn three_ints(mut bytes: &[u8]) -> Option<[i64; 3]> {
    let mut ints = [0i64; 3];
    for (index, slot) in ints.iter_mut().enumerate() {
        let rest = bytes.trim_ascii_start();
        let (value, length) = int_literal(rest)?;
        *slot = value;
        bytes = &rest[length..];
        if index < 2 {
            bytes = bytes.trim_ascii_start().strip_prefix(b",")?;
        }
    }

    Some(ints)
}

/// The integer literal after `name:` in `bytes`, as in `{ year: 2091, … }`.
fn int_field(bytes: &[u8], name: &[u8]) -> Option<i64> {
    let mut from = 0;
    while let Some(at) = find(bytes, name, from) {
        from = at + name.len();
        let own_word = at == 0 || !bytes[at - 1].is_ascii_alphanumeric() && bytes[at - 1] != b'_';
        let after = bytes[from..].trim_ascii_start();
        if !own_word || after.first() != Some(&b':') {
            continue;
        }

        return int_literal(after[1..].trim_ascii_start()).map(|(value, _)| value);
    }

    None
}

/// The date of a `SimpleDate` at the start of `bytes`: `SimpleDate::new(2000, 2, 29)` or
/// `SimpleDate::from_iso("2000-02-29")`.
fn date_of(after: &[u8]) -> Option<&'static str> {
    let after = after.trim_ascii_start();
    if let Some(rest) = after.strip_prefix(b"SimpleDate::new") {
        return after_whitespace(rest, 0, b'(')
            .and_then(|at| three_ints(&rest[at + 1..]))
            .and_then(|[year, month, day]| usable(year, month, day));
    }
    let rest = after.strip_prefix(b"SimpleDate::from_iso")?;
    after_whitespace(rest, 0, b'(')
        .and_then(|at| quoted_date(rest, at + 1))
        .and_then(|[year, month, day]| usable(year, month, day))
}

/// The date in the string literal after an opening parenthesis: whitespace, then `"YYYY-MM-DD"`.
fn quoted_date(bytes: &[u8], from: usize) -> Option<[i64; 3]> {
    let rest = &bytes[from..];
    let skipped = rest.iter().take_while(|byte| byte.is_ascii_whitespace()).count();

    iso_date(&rest[skipped..])
}

/// The date in the string literal that starts at `bytes`, as in `"2000-02-29"`.
fn iso_date(bytes: &[u8]) -> Option<[i64; 3]> {
    let text = std::str::from_utf8(bytes.strip_prefix(b"\"")?).ok()?;
    let text = &text[..text.find('"')?];
    let mut parts = text.split('-');
    let mut date = [0i64; 3];
    for slot in &mut date {
        *slot = parts.next()?.parse().ok()?;
    }
    if parts.next().is_some() {
        return None;
    }

    Some(date)
}

/// The date in the last string literal before `at`: a quoted date followed by `.parse::<Birthday>()`.
fn string_before(bytes: &[u8], at: usize) -> Option<[i64; 3]> {
    let close = bytes[..at].iter().rposition(|&byte| byte == b'"')?;
    let open = bytes[..close].iter().rposition(|&byte| byte == b'"')?;

    iso_date(&bytes[open..])
}

/// The register-number shapes in `text`: the line, what it looks like and its 11 ASCII digits.
///
/// Every character is read as one byte first ([`fold`]), so a separator of several bytes counts as one
/// and a line break keeps its place.
///
/// Found:
///
/// - a run of exactly 11 digits, valid or not;
/// - 11 digits that follow each other with only a separator between them (see [`is_separator`]), when
///   their check digits are right on either base: inside a longer run of digits, or in any grouping
///   without commas. This is decided by [`Parts`], not by the port, so a number the port rejects for its
///   date or its sequence is found too;
/// - `yy.mm.dd-nnn.cc` with any such separator at the four places, a comma included, also when its check
///   digits are wrong or it starts inside a longer run of digits;
/// - decimal digits of any script, alone or mixed with ASCII digits, read as ASCII digits.
///
/// Also found, in a second pass over the decoded text ([`decoded`]): the same shapes written with an
/// escape for each digit or each byte.
///
/// Not found: a number split over two literals or two lines; a number inside a token of exactly 40 or 64
/// hexadecimal characters with a letter in it (a commit id or a checksum), which is left out on purpose;
/// and anything in a file that is not UTF-8 text. The scan is a heuristic backstop: it does not prove
/// that a file holds no number, it fails on the shapes it recognises.
fn literals(text: &str) -> Vec<(usize, &'static str, String)> {
    // Commit ids and checksums hold runs of digits by chance: blank them. Every other byte stays.
    let bytes = blank_hashes(&fold(&ascii_digits(text)));
    let mut found = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index].is_ascii_digit() {
            let start = index;
            while index < bytes.len() && (bytes[index].is_ascii_digit() || is_separator(bytes[index])) {
                index += 1;
            }
            found.extend(group_shapes(&bytes, start..index));
        } else {
            index += 1;
        }
    }
    found.sort();
    found.dedup();

    found
}

/// The ASCII digit with the same value as a decimal digit of any script. `unicode-general-category`
/// decides what a decimal digit is, from the Unicode version it is built on. In Unicode, decimal digits
/// come in sets of ten that each start at a zero, and sets sit next to each other: the mathematical
/// digits are five sets in a row. The value is the place in the run of digits, modulo ten.
fn ascii_digit(character: char) -> Option<char> {
    if !is_decimal_digit(character) {
        return None;
    }
    let mut start = character as u32;
    while char::from_u32(start - 1).is_some_and(is_decimal_digit) {
        start -= 1;
    }

    char::from_digit((character as u32 - start) % 10, 10)
}

/// `text` with every decimal digit, of any script, replaced by the ASCII digit with the same value.
fn ascii_digits(text: &str) -> String {
    text.chars()
        .map(|character| ascii_digit(character).unwrap_or(character))
        .collect()
}

/// Whether a character is a decimal digit of any script: an ASCII digit, or in the category `Nd`.
fn is_decimal_digit(character: char) -> bool {
    character.is_ascii_digit() || get_general_category(character) == GeneralCategory::DecimalNumber
}

/// `bytes` with every token of exactly 40 or 64 hexadecimal characters that has a letter in it replaced by
/// spaces. Newlines are never part of such a token, so line numbers stay.
fn blank_hashes(bytes: &[u8]) -> Vec<u8> {
    let mut blanked = bytes.to_vec();
    let mut index = 0;
    while index < blanked.len() {
        if blanked[index].is_ascii_hexdigit() {
            let start = index;
            while index < blanked.len() && blanked[index].is_ascii_hexdigit() {
                index += 1;
            }
            if matches!(index - start, 40 | 64) && blanked[start..index].iter().any(u8::is_ascii_alphabetic) {
                blanked[start..index].fill(b' ');
            }
        } else {
            index += 1;
        }
    }
    blanked
}

/// The shapes in a run of digits and the separators between them. A comma stands between numbers, not
/// between the groups of one number: the form `yy.mm.dd-nnn.cc` is read with commas, and what follows a
/// comma is looked at on its own, so a list of small numbers is not read as one number.
fn group_shapes(bytes: &[u8], range: Range<usize>) -> Vec<(usize, &'static str, String)> {
    let group = &bytes[range.clone()];
    let line = |index: usize| line_of(bytes, range.start + index);
    let mut found = Vec::new();
    // The form at every place: inside a longer run of digits too, and when the check digits are wrong.
    for index in 0..group.len() {
        if let Some(digits) = human_shape_at(group, index) {
            found.push((line(index), "a yy.mm.dd-nnn.cc form", digits));
        }
    }
    let mut start = 0;
    for end in (0..=group.len()).filter(|&end| end == group.len() || group[end] == b',') {
        adjacencies(&group[start..end], start, &line, &mut found);
        start = end + 1;
    }

    found
}

/// The shapes among the digits of `part`, which starts `offset` bytes into its run: a run of exactly 11
/// digits, and 11 digits that follow each other with only separators between them when their check
/// digits are right on either base.
fn adjacencies(
    part: &[u8],
    offset: usize,
    line: &impl Fn(usize) -> usize,
    found: &mut Vec<(usize, &'static str, String)>,
) {
    // Where each digit is, and how long the run of digits it is in is.
    let mut positions = Vec::new();
    let mut lengths = Vec::new();
    let mut index = 0;
    while index < part.len() {
        if part[index].is_ascii_digit() {
            let start = index;
            while index < part.len() && part[index].is_ascii_digit() {
                positions.push(index);
                index += 1;
            }
            let length = index - start;
            if length == 11 {
                found.push((line(offset + start), "11 digits", ascii(&part[start..index])));
            }
            lengths.extend(std::iter::repeat_n(length, length));
        } else {
            index += 1;
        }
    }
    // 11 digits that follow each other with only separators between them are a number when their check
    // digits are right on either base. A run of exactly 11 digits is reported above, right or not.
    for (window, run) in positions.windows(11).zip(lengths.windows(11)) {
        let whole_run = window[10] - window[0] == 10 && run[0] == 11;
        let digits: Vec<u8> = window.iter().map(|&position| part[position]).collect();
        if !whole_run && has_right_check_digits(&digits) {
            found.push((
                line(offset + window[0]),
                "a number with right check digits in a longer run or another grouping",
                ascii(&digits),
            ));
        }
    }
}

/// Whether 11 digit characters have the check digits of a number on either base. [`Parts`] decides, not
/// the port: a number the port rejects for its date or its sequence is still found.
fn has_right_check_digits(digits: &[u8]) -> bool {
    std::str::from_utf8(digits)
        .ok()
        .and_then(Parts::read)
        .is_some_and(|parts| parts.check_is_right(true) || parts.check_is_right(false))
}

/// What may stand between the groups of a register number: a space, a tab, a dot, a comma, a dash, a
/// slash, an underscore, a colon, a pipe, or any character that is not ASCII, each as one byte (see
/// [`fold`]). An ASCII line break, quote or bracket ends the group, so two literals next to each other
/// are not read as one number. A comma separates the groups of the form `yy.mm.dd-nnn.cc` only: what
/// follows it is looked at on its own ([`group_shapes`]).
fn is_separator(byte: u8) -> bool {
    byte >= 0x80
        || matches!(
            byte,
            b' ' | b'\t' | b'.' | b',' | b'-' | b'/' | b'_' | b':' | b'|'
        )
}

const HUMAN: &[u8] = b"dd.dd.dd-ddd.dd";

/// The 11 digits when a `yy.mm.dd-nnn.cc` starts at `index`.
fn human_shape_at(bytes: &[u8], index: usize) -> Option<String> {
    let window = bytes.get(index..index + HUMAN.len())?;
    let mut digits = Vec::with_capacity(11);
    for (offset, &shape) in HUMAN.iter().enumerate() {
        let byte = *window.get(offset)?;
        if shape == b'd' {
            if !byte.is_ascii_digit() {
                return None;
            }
            digits.push(byte);
        } else if !is_separator(byte) {
            return None;
        }
    }

    Some(String::from_utf8(digits).expect("ASCII digits"))
}

fn ascii(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `text` with one byte per character: an ASCII character is its byte, a line separator of another
/// script is a line break, and any other character that is not ASCII is one separator byte. So a
/// separator of several bytes counts as one, and lines keep their place.
fn fold(text: &str) -> Vec<u8> {
    text.chars()
        .map(|character| {
            if character.is_ascii() {
                u8::try_from(u32::from(character)).expect("an ASCII character")
            } else if matches!(character, '\u{2028}' | '\u{2029}' | '\u{85}') {
                b'\n'
            } else {
                b'|'
            }
        })
        .collect()
}

/// `text` with the escapes that can write a digit decoded: `\xNN`, `\uNNNN`, `\u{NNNN}` with underscores
/// allowed as in Rust, an octal `\NNN`, and a percent-encoded `%NN`. Percent escapes that follow each
/// other are read together, so they can write a character of several bytes. A decoded character that is
/// not a decimal digit becomes a space. An escape leaves nothing else behind, so the digits of an
/// escaped number stand together as they do in the source, and the lines stay where they are.
fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let hex = |at: usize| bytes.get(at).and_then(|byte| (*byte as char).to_digit(16));
    let value = |start: usize, length: usize, radix: u32| -> Option<char> {
        let digits = bytes.get(start..start + length)?;
        if digits
            .iter()
            .any(|&byte| !(byte as char).is_digit(radix) && byte != b'_')
        {
            return None;
        }

        let number = digits
            .iter()
            .filter(|&&byte| byte != b'_')
            .try_fold(0u32, |number, &byte| {
                number
                    .checked_mul(radix)
                    .and_then(|number| number.checked_add((byte as char).to_digit(radix)?))
            })?;

        char::from_u32(number)
    };
    // What stands at `index`: the character it writes, when it is a decimal digit, and its length.
    let escape = |index: usize| -> (Option<char>, usize) {
        match bytes[index] {
            b'\\' => match bytes.get(index + 1) {
                Some(b'x') => (value(index + 2, 2, 16), 4),
                Some(b'u') if bytes.get(index + 2) == Some(&b'{') => {
                    // Hexadecimal digits and underscores, then the closing brace: at most 21 bytes.
                    let close = (index + 3..(index + 24).min(bytes.len()))
                        .take_while(|&at| bytes[at] != b'}')
                        .last();
                    match close {
                        Some(close) if bytes.get(close + 1) == Some(&b'}') => {
                            (value(index + 3, close - index - 2, 16), close - index + 2)
                        }
                        _ => (None, 0),
                    }
                }
                Some(b'u') => (value(index + 2, 4, 16), 6),
                Some(octal) if (b'0'..=b'7').contains(octal) => (value(index + 1, 3, 8), 4),
                _ => (None, 0),
            },
            _ => (None, 0),
        }
    };
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            // Percent escapes that follow each other can write one character of several bytes.
            let mut end = index;
            let mut raw = Vec::new();
            while bytes.get(end) == Some(&b'%') {
                match (hex(end + 1), hex(end + 2)) {
                    (Some(high), Some(low)) => {
                        raw.push(u8::try_from(high * 16 + low).expect("two hexadecimal digits"));
                        end += 3;
                    }
                    _ => break,
                }
            }
            if end > index {
                match std::str::from_utf8(&raw) {
                    Ok(characters) => {
                        for character in characters.chars() {
                            if is_decimal_digit(character) {
                                let mut buffer = [0; 4];
                                out.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
                            } else {
                                out.extend(std::iter::repeat_n(b' ', character.len_utf8()));
                            }
                        }
                    }
                    Err(_) => out.extend(std::iter::repeat_n(b' ', raw.len())),
                }
                index = end;
                continue;
            }
        }
        let (character, length) = escape(index);
        match character {
            // A digit stays, in any script; an escape leaves nothing else behind.
            Some(character) if is_decimal_digit(character) => {
                let mut buffer = [0; 4];
                out.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
                index += length;
            }
            Some(_) => {
                out.extend(std::iter::repeat_n(b' ', length));
                index += length;
            }
            None => {
                out.push(bytes[index]);
                index += 1;
            }
        }
    }

    String::from_utf8_lossy(&out).into_owned()
}

fn line_of(bytes: &[u8], index: usize) -> usize {
    1 + bytes[..index].iter().filter(|&&byte| byte == b'\n').count()
}

/// Every file Git tracks, hidden files and lock files included, and every other file that is neither
/// ignored nor hidden. So the kit's clone, which CI puts in a hidden folder, is left out, and a new file
/// is scanned before it is added.
fn source_files(root: &Path) -> Files {
    let join = |mut paths: Vec<PathBuf>| {
        paths.sort();
        paths.dedup();
        paths.into_iter().map(|path| root.join(path)).collect()
    };

    Files {
        tracked: join(git_paths(root, &["--cached"])),
        fresh: join(
            git_paths(root, &["--others", "--exclude-standard"])
                .into_iter()
                .filter(|path| !is_hidden(path))
                .collect(),
        ),
    }
}

/// The paths `git ls-files -z` lists for `args` in `root`, relative to `root`, with the bytes of each
/// name as Git prints them. A name that is not UTF-8 is never converted with replacement characters: it
/// has to be opened, and a converted path would not be.
fn git_paths(root: &Path, args: &[&str]) -> Vec<PathBuf> {
    let mut command = vec!["ls-files", "-z"];
    command.extend(args.iter().copied());

    git(root, &command)
        .split(|&byte| byte == 0)
        .filter(|path| !path.is_empty())
        .map(path_from_bytes)
        .collect()
}

/// What Git tracks in `root`, each path with the bytes of its blob from the index. A submodule holds a
/// commit of another repository and not a blob: there is nothing of ours to read in it.
fn tracked(root: &Path) -> Vec<Tracked> {
    let entries = git(root, &["ls-files", "--cached", "-s", "-z"]);
    let mut blobs = Vec::new();
    for entry in entries.split(|&byte| byte == 0).filter(|entry| !entry.is_empty()) {
        let tab = entry
            .iter()
            .position(|&byte| byte == b'\t')
            .unwrap_or_else(|| panic!("git ls-files -s printed an entry without a path"));
        let (meta, path) = (&entry[..tab], &entry[tab + 1..]);
        let mut fields = meta.split(|&byte| byte == b' ');
        let (mode, object) = (fields.next(), fields.next());
        if mode != Some(b"160000") {
            let object = std::str::from_utf8(object.expect("an object id")).expect("an object id");

            blobs.push(Tracked {
                path: root.join(path_from_bytes(path)),
                link: mode == Some(b"120000"),
                bytes: git(root, &["cat-file", "-p", object]),
            });
        }
    }

    blobs
}

/// What Git prints for `args` in `root`. A failure names the arguments and the repository with every
/// digit of its path replaced, and never the output.
fn git(root: &Path, args: &[&str]) -> Vec<u8> {
    let output = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("run git in {}: {error}", masked(&root.display().to_string())));
    assert!(
        output.status.success(),
        "git {} in {} failed",
        args.join(" "),
        masked(&root.display().to_string())
    );

    output.stdout
}

/// A path from the bytes of a name. On Unix every sequence of bytes is a name. Elsewhere only UTF-8 is,
/// and a name that is not UTF-8 fails the scan: it cannot be read, so it must not be skipped.
#[cfg(unix)]
fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt as _;

    PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
}

#[cfg(not(unix))]
fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    String::from_utf8(bytes.to_vec())
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            panic!(
                "git ls-files listed a file name that is not UTF-8; the scan cannot read it on this platform"
            )
        })
}

fn is_hidden(path: &Path) -> bool {
    path.components()
        .any(|component| component.as_os_str().to_string_lossy().starts_with('.'))
}
