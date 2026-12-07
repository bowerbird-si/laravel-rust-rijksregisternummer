//! No real person's register number appears in this repository.
//!
//! Every register-number-shaped literal in the repository must be listed in
//! `conformance/fixtures/synthetic.json`: either a number PHP's `create()` made from a made-up birthday and
//! sequence, or a value derived from such a number. The PHP generator writes that list with the fixtures;
//! nothing in it is typed by hand. A literal that is not listed fails these tests with its file and line,
//! never with its digits.
//!
//! Two rules keep every listed number from being anyone's. A valid number is for a birth date that has not
//! happened yet, in a year from 2090 on. Every other number is one the register never assigns: a date that
//! does not exist with a day of 31 or less, a sequence of 000 or 999, a month outside the four bands, or a
//! wrong check digit. The rule looks at the date of a valid number first; no sequence number excuses a
//! date that has passed. [`unassignable`] applies it to every number the registry lists, to every value
//! derived from one and to every 11 digits found inside such a value, whatever the value's origin.
//!
//! The registry cannot hold a value its inputs do not explain: [`php_create`] recomputes every number from
//! its inputs as PHP's `create()` does, and [`derived_value`] every derived value from the number it names.
//!
//! A number made from a date that has passed, or from an unknown year, is kept as raw digits: the
//! generator gives it no create case, a test never builds a `Birthday` from it, and getters are read on
//! the raw digits past the constructors. A test or a doc that built such a `Birthday` would make a number
//! at run time that no scan for literals can see, so [`past_birthdays`] fails on each of them it can read.
//!
//! The scan is a heuristic backstop, not a proof. It reads every file Git tracks, hidden files and lock
//! files included, their names, and every new file that is neither ignored nor hidden. What it finds, and
//! what it cannot find, is listed on [`literals`] and on [`past_birthdays`].

#![allow(clippy::expect_used)]

use std::collections::BTreeSet;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;

use laravel_rust_rijksregisternummer::{Birthday, Kind, Rijksregisternummer, RrnError, is_valid};
use serde_json::Value;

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

/// Whether 11 digits are a number the register does not assign.
///
/// A valid number is unassignable when it is for a year from 2090 on. An invalid one is unassignable for
/// the reasons this repository relies on: a wrong check digit, a month outside the four bands, a sequence
/// outside 001 to 998, or a date that does not exist with a day of 31 or less. A day above 31 is not one
/// of those: the register itself uses such day codes when it creates a number for a person whose birth
/// date is unknown, so PHP's "invalid" does not mean "never issued" there.
fn unassignable(digits: &str) -> bool {
    match Rijksregisternummer::from_machine(digits) {
        Ok(number) => number.birth_year().is_some_and(|year| year >= NOT_YET_BORN),
        Err(
            RrnError::InvalidChecksum | RrnError::InvalidMonth { .. } | RrnError::SequenceOutOfRange { .. },
        ) => true,
        Err(RrnError::InvalidDate { day: 1..=31, .. }) => true,
        Err(_) => false,
    }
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

#[test]
fn every_register_number_in_the_repository_is_registered() {
    let registered = registered(&load(SYNTHETIC));
    let root = repo_root();
    let files = source_files(&root);
    let mut read = Vec::new();
    for (path, tracked) in files
        .tracked
        .iter()
        .map(|path| (path, true))
        .chain(files.fresh.iter().map(|path| (path, false)))
    {
        let shown = path.strip_prefix(&root).unwrap_or(path);
        // A file's name can hold a number too. The path is shown with its digits replaced.
        if let Some((line, shape)) = unregistered(&path.to_string_lossy(), &registered).first() {
            panic!(
                "{}:{line}: {shape} in a file name that the registry does not list",
                masked(&shown.display().to_string())
            );
        }
        let Ok(text) = fs::read_to_string(path) else {
            // Not on disk any more, or a symlink: nothing of ours to read. A tracked file that is not
            // UTF-8 text has to be listed as binary, because the scan cannot look inside it.
            let gone = fs::symlink_metadata(path).is_err();
            let listed = BINARY_FILES.iter().any(|name| shown.to_string_lossy() == *name);
            assert!(
                !tracked || gone || path.is_symlink() || listed,
                "{}: not UTF-8 text, so the scan cannot read it; add it to BINARY_FILES only if it is a \
                 binary that cannot hold a number",
                masked(&shown.display().to_string())
            );
            continue;
        };
        read.push(path.clone());
        let shapes: Vec<_> = unregistered(&text, &registered)
            .into_iter()
            .chain(unregistered(&decoded(&text), &registered))
            .collect();
        if let Some((line, shape)) = shapes.first() {
            panic!(
                "{}:{line}: {shape} that conformance/fixtures/synthetic.json does not list; \
                 every register number must come from a made-up input",
                shown.display()
            );
        }
        if let Some((line, shape)) = past_birthdays(&text).first() {
            panic!(
                "{}:{line}: {shape}; a test or a doc may only build a Birthday from a year from 2090 on, \
                 or from an input the port refuses",
                shown.display()
            );
        }
    }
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
    // A path is shown with every digit replaced, of any script.
    let fullwidth: String = MADE_UP.chars().map(|digit| script(0xFF10, digit)).collect();
    assert_eq!(
        masked(&format!("docs/{MADE_UP}/{stranger}-{fullwidth}.md")),
        "docs/###########/###########-###########.md"
    );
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

/// A path with every digit replaced, of any script, for a failure message.
fn masked(path: &str) -> String {
    ascii_digits(path)
        .chars()
        .map(|character| {
            if character.is_ascii_digit() {
                '#'
            } else {
                character
            }
        })
        .collect()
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
        "{shaped}"
    );
    // A valid one is found by its shape and as 11 digits in a row.
    assert_eq!(
        shapes(&format!("x 12{} y", human(MADE_UP))),
        vec![(1, MADE_UP.to_owned())]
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
    // included, and also when the number is not valid.
    for separator in [
        ":", "|", "_", "/", " ", ".", ",", "\u{2212}", "\u{a0}", "\u{2011}",
    ] {
        let text = format!(
            "{}{separator}{}{separator}{}{separator}{}{separator}{}",
            groups[0], groups[1], groups[2], groups[3], groups[4]
        );
        assert_eq!(shapes(&text), vec![(1, MADE_UP.to_owned())], "{text:?}");
    }
    assert_eq!(
        shapes(&format!(
            "{} {}:{}|{}.{}",
            wrong[0], wrong[1], wrong[2], wrong[3], wrong[4]
        )),
        vec![(1, WRONG_CHECK.to_owned())]
    );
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
    assert_eq!(shapes(&format!("0032{MADE_UP}")), vec![(1, MADE_UP.to_owned())]);
    assert_eq!(shapes(&format!("{MADE_UP}7")), vec![(1, MADE_UP.to_owned())]);
    // A longer run without a valid number in it is not one.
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
    // Decoding keeps the lines.
    assert_eq!(
        shapes(&decoded(&format!("first\n{escaped}"))),
        vec![(2, MADE_UP.to_owned())]
    );
}

#[test]
fn the_scanner_leaves_dates_and_hashes_alone() {
    for text in ["2026-12-05-123", "2024-01-15T12:30:00Z", "v1.2.3"] {
        assert_eq!(shapes(text), vec![], "{text:?}");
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
        assert_eq!(past_birthdays(&text), vec![], "{text}");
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
    ] {
        assert_eq!(past_birthdays(&text), passed_on, "{text}");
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
/// `Birthday::Date(SimpleDate::from_iso("..."))`, `Birthday::MonthUnknown { year: ..., day: ... }`,
/// `Birthday::YearUnknown { day: ... }`, `Birthday::from_str("...")` and `"...".parse::<Birthday>()`.
/// Not read: a `Birthday` from variables, a `SimpleDate` that is built apart from the `Birthday`, a
/// number in a `Birthday`-like name this list does not know, or a date split over two literals.
fn past_birthdays(text: &str) -> Vec<(usize, &'static str)> {
    const CONSTRUCTIONS: [(&[u8], u8); 6] = [
        (b"Birthday::new", 0),
        (b"Birthday::Date(", 1),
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
                1 => date_of(&bytes[from..]),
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

/// The index after any whitespace at `from`, when the byte there is `open`.
fn after_whitespace(bytes: &[u8], from: usize, open: u8) -> Option<usize> {
    let rest = &bytes[from..];
    let skipped = rest
        .iter()
        .take_while(|&&byte| byte == b' ' || byte == b'\t')
        .count();

    (rest.get(skipped) == Some(&open)).then_some(from + skipped)
}

/// The three integer literals at the start of `bytes`, as in `(2091, 9, 17)`. An underscore inside a
/// number is allowed, as in Rust.
fn three_ints(mut bytes: &[u8]) -> Option<[i64; 3]> {
    let mut ints = [0i64; 3];
    for (index, slot) in ints.iter_mut().enumerate() {
        let rest = bytes.trim_ascii_start();
        let digits = rest.strip_prefix(b"-").unwrap_or(rest);
        let end = digits
            .iter()
            .position(|byte| !byte.is_ascii_digit() && *byte != b'_')?;
        if end == 0 {
            return None;
        }
        *slot = std::str::from_utf8(&digits[..end])
            .ok()?
            .replace('_', "")
            .parse()
            .ok()?;
        bytes = &digits[end..];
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
        let after = after[1..].trim_ascii_start();
        let end = after
            .iter()
            .position(|byte| !byte.is_ascii_digit() && *byte != b'_')
            .unwrap_or(after.len());
        if end == 0 {
            return None;
        }

        return std::str::from_utf8(&after[..end])
            .ok()?
            .replace('_', "")
            .parse()
            .ok();
    }

    None
}

/// The date of a `SimpleDate` at the start of `bytes`: `SimpleDate::new(2000, 2, 29)` or
/// `SimpleDate::from_iso("2000-02-29")`.
fn date_of(after: &[u8]) -> Option<&'static str> {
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
    let skipped = rest
        .iter()
        .take_while(|&&byte| byte == b' ' || byte == b'\t')
        .count();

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
/// Found:
///
/// - a run of exactly 11 digits, valid or not;
/// - 11 digits that follow each other with only a separator between them (see [`is_separator`]), when
///   they are a valid number: inside a longer run of digits, or in any grouping;
/// - `yy.mm.dd-nnn.cc` with any such separator at the four places, also when it is not a valid
///   number or starts inside a longer run of digits;
/// - decimal digits of any script, alone or mixed with ASCII digits, read as ASCII digits.
///
/// Also found, in a second pass: the same shapes written with `\xNN`, `\uNNNN`, `\u{NNNN}`, an octal or a
/// percent-encoded escape for each digit.
///
/// Not found: a number split over two literals or two lines; a number inside a token of exactly 40 or 64
/// hexadecimal characters with a letter in it (a commit id or a checksum), which is left out on purpose;
/// and anything in a file that is not UTF-8 text. The scan is a heuristic backstop: it does not prove
/// that a file holds no number, it fails on the shapes it recognises.
fn literals(text: &str) -> Vec<(usize, &'static str, String)> {
    let read = ascii_digits(text);
    // Commit ids and checksums hold runs of digits by chance: blank them. Every other byte stays.
    let bytes = blank_hashes(read.as_bytes());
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

/// The code points where a Unicode block of ten decimal digits starts (zero to nine).
const DECIMAL_ZEROES: &[u32] = &[
    0x0030, 0x0660, 0x06F0, 0x07C0, 0x0966, 0x09E6, 0x0A66, 0x0AE6, 0x0B66, 0x0BE6, 0x0C66, 0x0CE6, 0x0D66,
    0x0DE6, 0x0E50, 0x0ED0, 0x0F20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80, 0x1A90, 0x1B50,
    0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0, 0xFF10, 0x104A0, 0x10D30,
    0x11066, 0x110F0, 0x11136, 0x111D0, 0x112F0, 0x11450, 0x114D0, 0x11650, 0x116C0, 0x11730, 0x118E0,
    0x11950, 0x11C50, 0x11D50, 0x11DA0, 0x11F50, 0x16A60, 0x16AC0, 0x16B50, 0x1D7CE, 0x1D7D8, 0x1D7E2,
    0x1D7EC, 0x1D7F6, 0x1E140, 0x1E2F0, 0x1E4F0, 0x1E950, 0x1FBF0,
];

/// The ASCII digit with the same value as a decimal digit of any script.
fn ascii_digit(character: char) -> Option<char> {
    let index = DECIMAL_ZEROES
        .partition_point(|&zero| zero <= character as u32)
        .checked_sub(1)?;
    let digit = (character as u32)
        .checked_sub(DECIMAL_ZEROES[index])
        .filter(|digit| *digit <= 9)?;

    char::from_digit(digit, 10)
}

/// `text` with every decimal digit, of any script, replaced by the ASCII digit with the same value.
fn ascii_digits(text: &str) -> String {
    text.chars()
        .map(|character| ascii_digit(character).unwrap_or(character))
        .collect()
}

/// Whether a character is a decimal digit of any script.
fn is_decimal_digit(character: char) -> bool {
    character.is_ascii_digit() || ascii_digit(character).is_some()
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

/// The shapes in a run of digits and the separators between them.
fn group_shapes(bytes: &[u8], range: Range<usize>) -> Vec<(usize, &'static str, String)> {
    let group = &bytes[range.clone()];
    let line = |index: usize| line_of(bytes, range.start + index);
    let mut found = Vec::new();
    // The form at every place: inside a longer run of digits too, and when the number is not valid.
    for index in 0..group.len() {
        if let Some(digits) = human_shape_at(group, index) {
            found.push((line(index), "a yy.mm.dd-nnn.cc form", digits));
        }
    }
    // Where each digit is, and how long the run of digits it is in is.
    let mut positions = Vec::new();
    let mut lengths = Vec::new();
    let mut index = 0;
    while index < group.len() {
        if group[index].is_ascii_digit() {
            let start = index;
            while index < group.len() && group[index].is_ascii_digit() {
                positions.push(index);
                index += 1;
            }
            let length = index - start;
            if length == 11 {
                found.push((line(start), "11 digits", ascii(&group[start..index])));
            }
            lengths.extend(std::iter::repeat_n(length, length));
        } else {
            index += 1;
        }
    }
    // 11 digits that follow each other with only separators between them are a number when they are
    // valid. A run of exactly 11 digits is reported above, valid or not.
    for (window, run) in positions.windows(11).zip(lengths.windows(11)) {
        let whole_run = window[10] - window[0] == 10 && run[0] == 11;
        let digits: Vec<u8> = window.iter().map(|&position| group[position]).collect();
        if !whole_run && is_valid_digits(&digits) {
            found.push((
                line(window[0]),
                "a valid number in a longer run or another grouping",
                ascii(&digits),
            ));
        }
    }
    found
}

/// Whether 11 digit characters are a valid number.
fn is_valid_digits(digits: &[u8]) -> bool {
    std::str::from_utf8(digits).is_ok_and(is_valid)
}

/// What may stand between the groups of a register number: a space, a tab, a dot, a comma, a dash, a
/// slash, an underscore, a colon, a pipe, or any byte of a character in another script. A line break, a
/// quote or a bracket ends the group, so two literals next to each other are not read as one number.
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

/// `text` with the escapes that can write a digit decoded: `\xNN`, `\uNNNN`, `\u{NNNN}`, an octal `\NNN`
/// and a percent-encoded `%NN`. A decoded character that is not a decimal digit becomes a space, so the
/// digits of an escaped number stand together and the lines stay where they are.
fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let value = |start: usize, length: usize, radix: u32| -> Option<char> {
        let digits = bytes.get(start..start + length)?;
        if digits.iter().any(|&byte| !(byte as char).is_digit(radix)) {
            return None;
        }

        char::from_u32(u32::from_str_radix(std::str::from_utf8(digits).ok()?, radix).ok()?)
    };
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let (character, length) = match bytes[index] {
            b'%' => (value(index + 1, 2, 16), 3),
            b'\\' => match bytes.get(index + 1) {
                Some(b'x') => (value(index + 2, 2, 16), 4),
                Some(b'u') if bytes.get(index + 2) == Some(&b'{') => {
                    // At most six hexadecimal digits, then the closing brace.
                    let close = (index + 3..(index + 9).min(bytes.len()))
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
        };
        match character {
            // A digit stays, in any script.
            Some(character) if is_decimal_digit(character) => {
                let mut buffer = [0; 4];
                out.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
                index += length;
            }
            Some(_) => {
                out.push(b' ');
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

/// The paths `git ls-files -z` lists for `args` in `root`, relative to `root`.
fn git_paths(root: &Path, args: &[&str]) -> Vec<PathBuf> {
    let output = Command::new("git")
        .current_dir(root)
        .args(["ls-files", "-z"])
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("run git in {}: {error}", root.display()));
    assert!(
        output.status.success(),
        "git ls-files {} in {} failed: {}",
        args.join(" "),
        root.display(),
        String::from_utf8_lossy(&output.stderr)
    );

    String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .collect()
}

fn is_hidden(path: &Path) -> bool {
    path.components()
        .any(|component| component.as_os_str().to_string_lossy().starts_with('.'))
}
