//! No real person's register number appears in this repository.
//!
//! Every register-number-shaped literal in the repository must be listed in
//! `conformance/fixtures/synthetic.json`: either a number PHP's `create()` made from a made-up birthday and
//! sequence, or a value derived from such a number. The PHP generator writes that list with the fixtures;
//! nothing in it is typed by hand. A literal that is not listed fails these tests with its file and line,
//! never with its digits.
//!
//! The scan reads every file Git tracks, hidden files and lock files included, and every new file that is
//! neither ignored nor hidden. What it finds, and what it cannot find, is listed on [`literals`].

#![allow(clippy::expect_used)]

use std::collections::BTreeSet;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;

use laravel_rust_rijksregisternummer::{Birthday, Kind, Rijksregisternummer, RrnError, is_valid};
use serde_json::Value;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn synthetic() -> Value {
    let path = repo_root().join("conformance/fixtures/synthetic.json");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path:?}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse {path:?}: {e}"))
}

/// Every register-number-shaped value the registry knows about.
struct Registered {
    /// The 11 ASCII digits of its numbers and of the values derived from them.
    digits: BTreeSet<String>,
    /// Runs of digits in another script, as written.
    other_scripts: BTreeSet<String>,
}

fn registered(synthetic: &Value) -> Registered {
    let mut registered = Registered {
        digits: BTreeSet::new(),
        other_scripts: BTreeSet::new(),
    };
    let entries = synthetic["numbers"]
        .as_object()
        .expect("numbers")
        .values()
        .chain(synthetic["derived"].as_object().expect("derived").values());
    for entry in entries {
        let value = entry["value"].as_str().expect("a value");
        for (_, _, digits) in literals(value) {
            registered.digits.insert(digits);
        }
        for (_, run) in other_scripts(value) {
            registered.other_scripts.insert(run);
        }
    }
    registered
}

#[test]
fn every_register_number_in_the_repository_is_registered() {
    let registered = registered(&synthetic());
    let root = repo_root();
    let mut read = Vec::new();
    for path in source_files(&root) {
        let Ok(text) = fs::read_to_string(&path) else {
            continue; // not on disk, or binary: not a place a register number is typed
        };
        read.push(path.clone());
        let shown = path.strip_prefix(&root).unwrap_or(&path);
        if let Some((line, shape)) = unregistered(&text, &registered).first() {
            panic!(
                "{}:{line}: {shape} that conformance/fixtures/synthetic.json does not list; \
                 every register number must come from a made-up input",
                shown.display()
            );
        }
    }
    // A scan that read nothing would pass above, so these files must have been read.
    for name in [
        "README.md",
        "docs/getting-started.md",
        "Cargo.lock",
        "conformance/fixtures/synthetic.json",
        ".github/workflows/ci.yml",
    ] {
        assert!(read.contains(&root.join(name)), "{name} was not read");
    }
}

/// What `text` holds that the registry does not list: where it is and what it looks like, never its digits.
fn unregistered(text: &str, registered: &Registered) -> Vec<(usize, &'static str)> {
    let mut found = Vec::new();
    for (line, shape, digits) in literals(text) {
        if !registered.digits.contains(&digits) {
            found.push((line, shape));
        }
    }
    for (line, run) in other_scripts(text) {
        if !registered.other_scripts.contains(&run) {
            found.push((line, "digits in another script"));
        }
    }
    found
}

#[test]
fn the_scan_reads_every_tracked_file() {
    let root = repo_root();
    let files = source_files(&root);
    for path in git_paths(&root, &["--cached"]) {
        assert!(
            files.contains(&root.join(&path)),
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
        assert!(files.contains(&root.join(name)), "{name} is not scanned");
    }
}

#[test]
fn the_scan_reports_where_a_number_is_and_not_what_it_is() {
    let registered = registered(&synthetic());
    assert!(unregistered("83.09.17-997.08", &registered).is_empty());
    // A number no case made: other year digits in a listed one.
    let stranger = format!("99{}", &MADE_UP[2..]);
    assert!(
        !registered.digits.contains(&stranger),
        "the list holds {stranger}"
    );
    let found = unregistered(&format!("fine\nx {stranger} y"), &registered);
    assert_eq!(found, vec![(2, "11 digits")]);
}

#[test]
fn every_number_in_the_registry_comes_from_its_inputs_and_follows_the_rule() {
    let synthetic = synthetic();
    let numbers = synthetic["numbers"].as_object().expect("numbers");
    let mut kinds = BTreeSet::new();
    let mut categories = BTreeSet::new();
    for (key, entry) in numbers {
        let value = entry["value"].as_str().expect("a value");
        assert_eq!(value.len(), 11, "{key}: {value}");
        let inputs = entry["birthday"].as_str().expect("birthday");
        let sequence = u16::try_from(entry["sequence"].as_i64().expect("sequence")).expect("sequence fits");
        let kind = Kind::from_i64(entry["type"].as_i64().expect("type")).expect("a PHP type constant");
        let category = entry["isValid"].as_str().expect("isValid");
        categories.insert(category.to_owned());

        let Some((year, month, day)) = birthday_parts(inputs) else {
            // A birthday that is not a date: PHP returns a string anyway. It must not be assignable.
            assert_eq!(category, "invalid", "{key}");
            assert!(!is_valid(value), "{key}: {value}");
            assert_eq!(
                &value[6..9],
                "999",
                "{key}: {value} needs a sequence the register never assigns"
            );
            continue;
        };
        // PHP reads a year outside 1900-2099 as 1999 or as 2000. The emitted number says which.
        let year = if (1900..=2099).contains(&year) {
            year
        } else {
            Rijksregisternummer::from_machine(value)
                .expect("the alias is a valid number")
                .birth_year()
                .expect("a complete date")
        };
        let made = Birthday::new(year, month, day)
            .and_then(|birthday| Rijksregisternummer::create(birthday, sequence, kind));
        match category {
            "valid" => {
                kinds.insert(kind.as_i64());
                let number = made.expect("valid inputs make a number");
                assert_eq!(number.machine_format(), value, "{key}: emitted digits");
                assert_assignment_rule(key, &number);
            }
            "invalid" => assert!(made.is_err(), "{key}: {value} must be refused"),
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

    let derived = synthetic["derived"].as_object().expect("derived");
    for (name, entry) in derived {
        assert!(
            entry["how"].is_string() && entry["of"].is_string(),
            "{name} needs its origin"
        );
        // A value that claims to derive from a made-up number keeps its first ten digits, written in
        // ASCII or in the Arabic-Indic digits the PHP cases use. Any other script fails here.
        if let Some(origin) = entry["of"].as_str().and_then(|of| numbers.get(of)) {
            let digits: String = entry["value"]
                .as_str()
                .expect("a value")
                .chars()
                .filter_map(digit_value)
                .map(|digit| char::from_u32(u32::from(b'0') + digit).expect("a decimal digit"))
                .collect();
            assert!(
                digits.starts_with(&origin["value"].as_str().expect("a value")[..10]),
                "{name} does not derive from {}: its digits must be ASCII or Arabic-Indic",
                entry["of"]
            );
        }
    }
}

/// The value of an ASCII digit or of an Arabic-Indic digit, the other script the PHP cases use.
fn digit_value(character: char) -> Option<u32> {
    character.to_digit(10).or_else(|| {
        (character as u32)
            .checked_sub(u32::from('\u{0660}'))
            .filter(|digit| *digit <= 9)
    })
}

/// The rule in `conformance/php/generate.php`, checked on a valid number.
fn assert_assignment_rule(key: &str, number: &Rijksregisternummer) {
    assert!(
        matches!(number.sequence_number(), 997 | 998),
        "{key}: sequence {} is not 997 or 998",
        number.sequence_number()
    );
    match (number.birth_month(), number.birth_day_of_month()) {
        (Some(month), Some(day)) => assert!(
            !matches!((month, day), (1, 1) | (7, 1) | (12, 31)),
            "{key}: a stand-in date for an unknown birthday"
        ),
        _ => assert!(
            matches!(number.birth_year(), Some(2090..=2099)),
            "{key}: an incomplete birth date needs a year in the 2090s"
        ),
    }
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

/// The digits of `rrn-male-1983`, a number PHP made from a made-up birthday and sequence.
const MADE_UP: &str = "83091799708";

/// The same number with its last check digit changed, so it is not valid: `a_wrong_check` in
/// `conformance/fixtures/synthetic.json`.
const WRONG_CHECK: &str = "83091799709";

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
    assert_eq!(shapes("83091799708"), vec![(1, MADE_UP.to_owned())]);
    assert_eq!(shapes("83.09.17-997.08"), vec![(1, MADE_UP.to_owned())]);
    // A wrong check digit is a number in a test too; ten digits are not a number.
    assert_eq!(
        shapes("83.09.17-997.09\n8309179970"),
        vec![(1, WRONG_CHECK.to_owned())]
    );
    // A Rust byte string and a URL hold the same digits.
    assert_eq!(
        shapes(r#"b"83091799708" "https://example.test/83091799708""#),
        vec![(1, MADE_UP.to_owned())]
    );
}

#[test]
fn the_scanner_finds_a_form_that_starts_inside_a_run_of_digits() {
    // Only the shape finds this one: its check digits are wrong, and it starts inside a run of digits.
    let wrong = WRONG_CHECK;
    let shaped = format!(
        "120{}.{}.{}-{}.{}",
        &wrong[..2],
        &wrong[2..4],
        &wrong[4..6],
        &wrong[6..9],
        &wrong[9..]
    );
    assert!(
        literals(&shaped).contains(&(1, "a yy.mm.dd-nnn.cc form", wrong.to_owned())),
        "{shaped}"
    );
    // A valid one is found by its shape and as 11 digits in a row.
    assert_eq!(shapes("x 1283.09.17-997.08 y"), vec![(1, MADE_UP.to_owned())]);
}

#[test]
fn the_scanner_finds_other_separators_and_groupings() {
    // The standard grouping with any separator at the four places, also when the number is not valid.
    for text in [
        "83 09 17 997 08",
        "83/09/17/997/08",
        "83-09-17-997-08",
        "83.09.17 997.08",
        "83.09/17-997\t08",
    ] {
        assert_eq!(shapes(text), vec![(1, MADE_UP.to_owned())], "{text:?}");
    }
    assert_eq!(shapes("83 09 17 997 09"), vec![(1, WRONG_CHECK.to_owned())]);
    // Any other grouping is found when the number is valid, and not when it is not.
    assert_eq!(shapes("830917-99708 8309/1799708"), vec![(1, MADE_UP.to_owned())]);
    assert_eq!(shapes("830917-99709"), vec![]);
}

#[test]
fn the_scanner_finds_a_valid_number_inside_a_longer_run() {
    assert_eq!(shapes("003283091799708"), vec![(1, MADE_UP.to_owned())]);
    assert_eq!(shapes("830917997087"), vec![(1, MADE_UP.to_owned())]);
    // A longer run without a valid number in it is not one.
    assert_eq!(shapes("830917997091"), vec![]);
}

#[test]
fn the_scanner_leaves_dates_and_hashes_alone() {
    for text in [
        "2026-12-05 10:30",
        "2026-12-05-123",
        "2024-01-15T12:30:00Z",
        "v1.2.3",
    ] {
        assert_eq!(shapes(text), vec![], "{text:?}");
    }
    // A checksum with a letter in it holds digits by chance; a long decimal is not a checksum.
    assert_eq!(shapes(&format!("abc{MADE_UP}{}", "d".repeat(50))), vec![]);
    assert_eq!(
        shapes(&format!("{MADE_UP}{}", "0".repeat(19))),
        vec![(1, MADE_UP.to_owned())]
    );
}

#[test]
fn the_scanner_finds_digits_in_another_script_as_written() {
    let arabic_indic = |digits: &str| -> String {
        digits
            .chars()
            .map(|digit| {
                char::from_u32(u32::from('\u{0660}') + digit.to_digit(10).expect("a digit"))
                    .expect("an Arabic-Indic digit")
            })
            .collect()
    };
    let number = arabic_indic(MADE_UP);
    assert_eq!(
        other_scripts(&format!("x {number} y\n{number}")),
        vec![(1, number.clone()), (2, number.clone())]
    );
    assert_eq!(other_scripts(MADE_UP), vec![], "ASCII digits are read as digits");
}

/// The register-number shapes in `text`: the line, what it looks like and its 11 ASCII digits.
///
/// Found:
///
/// - a run of exactly 11 digits, valid or not;
/// - 11 digits that follow each other with only a dot, a dash, a slash or a space between them, when
///   they are a valid number: inside a longer run of digits, or in any grouping;
/// - `yy.mm.dd-nnn.cc` with any of those separators at the four places, also when it is not a valid
///   number or starts inside a longer run of digits.
///
/// Not found: a number written with `\x32` escapes, split over two literals or two lines, inside a token
/// of 20 or more hexadecimal characters with a letter in it (a checksum or a commit id), or in the digits
/// of another script, which [`other_scripts`] matches as written.
fn literals(text: &str) -> Vec<(usize, &'static str, String)> {
    // Checksums and commit ids hold runs of digits by chance: blank them. Every other byte stays.
    let bytes = blank_hashes(text.as_bytes());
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

/// `bytes` with every run of 20 or more hexadecimal characters that has a letter in it replaced by
/// spaces. Newlines are never part of such a run, so line numbers stay.
fn blank_hashes(bytes: &[u8]) -> Vec<u8> {
    let mut blanked = bytes.to_vec();
    let mut index = 0;
    while index < blanked.len() {
        if blanked[index].is_ascii_hexdigit() {
            let start = index;
            while index < blanked.len() && blanked[index].is_ascii_hexdigit() {
                index += 1;
            }
            if index - start >= 20 && blanked[start..index].iter().any(u8::is_ascii_alphabetic) {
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

/// What may stand between the groups of a register number.
fn is_separator(byte: u8) -> bool {
    matches!(byte, b'.' | b'-' | b'/' | b' ' | b'\t')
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

/// The runs of 11 or more decimal digits in other scripts, with line numbers, as written: their value
/// cannot be read, so only a listed value may use them.
fn other_scripts(text: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let (mut line, mut run, mut count) = (1, String::new(), 0);
    for character in text.chars() {
        if character.is_numeric() && !character.is_ascii_digit() {
            run.push(character);
            count += 1;
            continue;
        }
        if count >= 11 {
            found.push((line, std::mem::take(&mut run)));
        }
        run.clear();
        count = 0;
        line += usize::from(character == '\n');
    }
    if count >= 11 {
        found.push((line, run));
    }

    found
}

fn line_of(bytes: &[u8], index: usize) -> usize {
    1 + bytes[..index].iter().filter(|&&byte| byte == b'\n').count()
}

/// Every file Git tracks, hidden files and lock files included, and every other file that is neither
/// ignored nor hidden. So the kit's clone, which CI puts in a hidden folder, is left out, and a new file
/// is scanned before it is added.
fn source_files(root: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = git_paths(root, &["--cached"])
        .into_iter()
        .chain(
            git_paths(root, &["--others", "--exclude-standard"])
                .into_iter()
                .filter(|path| !is_hidden(path)),
        )
        .map(|path| root.join(path))
        .collect();
    files.sort();
    files.dedup();

    files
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
