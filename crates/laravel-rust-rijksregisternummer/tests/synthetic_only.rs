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

use laravel_rust_rijksregisternummer::{Rijksregisternummer, RrnError, is_valid};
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
fn the_registry_holds_what_it_claims() {
    let synthetic = synthetic();
    let numbers = synthetic["numbers"].as_object().expect("numbers");
    assert!(numbers.len() >= 30, "numbers: {}", numbers.len());
    for (key, entry) in numbers {
        let value = entry["value"].as_str().expect("value");
        assert_eq!(value.len(), 11, "{key}: {value}");
        assert!(
            entry["birthday"].is_string() && entry["sequence"].is_i64() && entry["type"].is_i64(),
            "{key} needs its inputs"
        );
        match entry["isValid"].as_str().expect("isValid") {
            "valid" => assert!(is_valid(value), "{key}: {value}"),
            "invalid" => assert!(!is_valid(value), "{key}: {value}"),
            // PHP throws for it; the port rejects the month.
            "throws" => assert_eq!(
                Rijksregisternummer::from_machine(value).unwrap_err(),
                RrnError::InvalidMonth {
                    month: value[2..4].parse().expect("month")
                },
                "{key}: {value}"
            ),
            other => panic!("{key}: unknown isValid {other}"),
        }
    }

    let derived = synthetic["derived"].as_object().expect("derived");
    assert!(derived.len() >= 15, "derived: {}", derived.len());
    for (name, entry) in derived {
        assert!(
            entry["of"].as_str().is_some_and(|of| !of.is_empty()) && entry["how"].is_string(),
            "{name} needs its origin"
        );
    }
}

#[test]
fn the_scanner_finds_both_shapes_of_a_register_number() {
    let text = "a REDACTED-RRN b\nREDACTED-RRN c\nREDACTED-RRN d REDACTED-RRN";
    assert_eq!(
        literals(text),
        vec![
            (1, "REDACTED-RRN".to_owned()),
            (2, "REDACTED-RRN".to_owned()),
            (3, "REDACTED-RRN".to_owned()),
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
