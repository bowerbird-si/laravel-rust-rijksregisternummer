//! No real person's register number appears in this repository.
//!
//! Every register-number-shaped literal in the repository must be listed in
//! `conformance/fixtures/synthetic.json`: either a number PHP's `create()` made from a made-up birthday and
//! sequence, or a value derived from such a number. The PHP generator writes that list with the fixtures;
//! nothing in it is typed by hand. A literal that is not listed fails these tests with its file and line.

#![allow(clippy::expect_used)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use laravel_rust_rijksregisternummer::{Birthday, Kind, Rijksregisternummer, RrnError, is_valid};
use serde_json::Value;

/// Hidden entries are tool and kit files, not package content: when CI runs, the kit's reusable workflow
/// clones the kit into a hidden folder inside this checkout.
const SKIPPED_DIRS: &[&str] = &["target", "vendor", "node_modules"];
const SKIPPED_FILES: &[&str] = &["Cargo.lock", "conformance/php/composer.lock"];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn synthetic() -> Value {
    let path = repo_root().join("conformance/fixtures/synthetic.json");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path:?}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse {path:?}: {e}"))
}

/// Every digit run the registry knows about: its numbers and the digit runs of its derived values.
fn registered(synthetic: &Value) -> BTreeSet<String> {
    let mut registered = BTreeSet::new();
    let entries = synthetic["numbers"]
        .as_object()
        .expect("numbers")
        .values()
        .chain(synthetic["derived"].as_object().expect("derived").values());
    for entry in entries {
        let value = entry["value"].as_str().expect("a value");
        for (_, run) in literals(value) {
            registered.insert(run);
        }
    }
    registered
}

#[test]
fn every_register_number_in_the_repository_is_registered() {
    let registered = registered(&synthetic());
    let mut scanned = 0;
    for path in source_files(repo_root().as_path()) {
        let Ok(text) = fs::read_to_string(&path) else {
            continue; // binary or unreadable: not a place a register number is written
        };
        scanned += 1;
        for (line, literal) in literals(&text) {
            let shown = path.strip_prefix(repo_root()).unwrap_or(&path);
            assert!(
                registered.contains(&literal),
                "{}:{line}: {literal} is not in conformance/fixtures/synthetic.json; \
                 every register number must come from a made-up input",
                shown.display()
            );
        }
    }
    assert!(scanned > 10, "files scanned: {scanned}");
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
        // A value that claims to derive from a made-up number keeps its first ten digits.
        if let Some(origin) = entry["of"].as_str().and_then(|of| numbers.get(of)) {
            let digits: String = entry["value"]
                .as_str()
                .expect("a value")
                .chars()
                .filter(char::is_ascii_digit)
                .collect();
            assert!(
                digits.is_empty() || digits.starts_with(&origin["value"].as_str().expect("a value")[..10]),
                "{name} does not derive from {}",
                entry["of"]
            );
        }
    }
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

#[test]
fn the_scanner_finds_both_shapes_of_a_register_number() {
    let text = "a 830917997087 b\n83.09.17-997.08 c\n8309179970 d 83091799708\n";
    assert_eq!(
        literals(text),
        vec![
            (1, "830917997087".to_owned()),
            (2, "83091799708".to_owned()),
            (3, "83091799708".to_owned()),
        ]
    );
}

/// The maximal runs of at least 11 ASCII digits, and the digits of every `yy.mm.dd-nnn.cc`, with line numbers.
fn literals(text: &str) -> Vec<(usize, String)> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if let Some(digits) = human_format_at(bytes, index) {
            found.push((line_of(bytes, index), digits));
            index += HUMAN.len();
        } else if bytes[index].is_ascii_digit() {
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
            if index - start >= 11 {
                found.push((
                    line_of(bytes, start),
                    String::from_utf8_lossy(&bytes[start..index]).into_owned(),
                ));
            }
        } else {
            index += 1;
        }
    }
    found
}

const HUMAN: &[u8] = b"dd.dd.dd-ddd.dd";

/// The 11 digits when a `yy.mm.dd-nnn.cc` starts at `index`.
fn human_format_at(bytes: &[u8], index: usize) -> Option<String> {
    let window = bytes.get(index..index + HUMAN.len())?;
    let mut digits = Vec::with_capacity(11);
    for (offset, &shape) in HUMAN.iter().enumerate() {
        if shape == b'd' {
            if !window[offset].is_ascii_digit() {
                return None;
            }
            digits.push(window[offset]);
        } else if window[offset] != shape {
            return None;
        }
    }

    Some(String::from_utf8(digits).expect("ASCII digits"))
}

fn line_of(bytes: &[u8], index: usize) -> usize {
    1 + bytes[..index].iter().filter(|&&byte| byte == b'\n').count()
}

/// Every text file of the repository, except the ones that cannot hold a register number.
fn source_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("read {dir:?}: {e}"));
    for entry in entries {
        let entry = entry.expect("directory entry");
        let path = entry.path();
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if metadata.is_symlink() || name.starts_with('.') {
            continue;
        }
        if metadata.is_dir() {
            if !SKIPPED_DIRS.contains(&name.as_ref()) {
                files.extend(source_files(&path));
            }
        } else if !SKIPPED_FILES.iter().any(|skipped| path.ends_with(skipped))
            && metadata.len() <= 4 * 1024 * 1024
        {
            files.push(path);
        }
    }
    files.sort();

    files
}
