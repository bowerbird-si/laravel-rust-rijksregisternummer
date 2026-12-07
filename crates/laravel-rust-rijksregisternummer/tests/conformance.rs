//! Conformance tests against the PHP fixtures of setbased/rijksregisternummer 1.6.1.
//!
//! Every fixture entry is self-contained: `{ id, input, out }`. Where the port differs from PHP on
//! purpose, the test asserts PHP's recorded outcome and the port's documented one.
//!
//! Two rules hold throughout. A test never builds a `Birthday` from a date that has passed or from an
//! unknown year (decision 2): such numbers are raw in the fixtures and have no create case, and
//! [`birthday_from_fixture`] fails if one arrives anyway. And a failure never prints a value: fixtures
//! hold register numbers and CI logs are public, so assertions name the case and the field only.

#![allow(clippy::expect_used)]

use std::path::PathBuf;

use laravel_rust_rijksregisternummer::{
    Birthday, CleanMode, Kind, Rijksregisternummer, RrnError, clean, compute_check_digits, format, is_valid,
};
use serde_json::Value;

const PHP_DEFAULT_PATTERN: &str = "/[\\.\\-\\ ]/";
const FALLEN: &str = "SetBased\\Exception\\FallenException";
const UNEXPECTED_VALUE: &str = "UnexpectedValueException";

/// Compares two values without printing them.
macro_rules! assert_same {
    ($left:expr, $right:expr, $($arg:tt)*) => {
        assert!($left == $right, $($arg)*)
    };
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// How many cases each group has. A case that disappears fails here, before a test can pass without it.
const CASE_COUNTS: [(&str, usize); 6] = [
    ("clean", 18),
    ("format", 12),
    ("validate", 43),
    ("inspect", 33),
    ("create", 36),
    ("construct", 43),
];

/// The getters the `inspect` group records, in order.
const INSPECT_GETTERS: [&str; 15] = [
    "birthDayOfMonth",
    "birthMonth",
    "birthYear",
    "birthday",
    "checkDigits",
    "gender",
    "humanFormat",
    "isBis",
    "isKnownBirthday",
    "isRijksregisternummer",
    "isSelfAssigned",
    "isValid",
    "machineFormat",
    "sequenceNumber",
    "type",
];

/// The cases of a fixture group, each `(id, input, out)`, after checking the shape the generator writes.
/// A case is exactly `{ id, input, out }`; its id starts with the group's name and appears once; and its
/// input and `out` have the shape of their group. An input is written out, as null when PHP takes none.
/// An outcome is `{ value }` or `{ error, message }`, with `warnings` allowed. A failure names the group,
/// the case and the key, never a value.
fn fixtures(group: &str) -> Vec<(String, Value, Value)> {
    let path = repo_root()
        .join("conformance/fixtures")
        .join(format!("{group}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path:?}: {e}"));
    let fixture: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse {path:?}: {e}"));
    fn shape(group: &str, what: &str) -> ! {
        panic!("{group}.json: {what}")
    }
    let names = |value: &Value, what: &str| -> Vec<String> {
        let mut names: Vec<String> = value
            .as_object()
            .unwrap_or_else(|| shape(group, &format!("{what} is not an object")))
            .keys()
            .filter(|name| name.as_str() != "warnings")
            .cloned()
            .collect();
        names.sort();
        names
    };
    assert!(fixture["group"] == group, "{group}.json is about another group");
    assert!(
        fixture["generated_by"]["php"].is_string(),
        "{group}.json: no PHP version in the provenance"
    );
    let cases = fixture["cases"]
        .as_array()
        .unwrap_or_else(|| shape(group, "cases is not an array"));
    let expected = CASE_COUNTS
        .iter()
        .find(|&&(name, _)| name == group)
        .map_or_else(|| shape(group, "has no expected count"), |(_, count)| *count);
    assert_eq!(cases.len(), expected, "{group}.json: case count");

    let mut ids: Vec<&str> = Vec::new();
    let mut checked = Vec::new();
    for entry in cases {
        assert!(
            names(entry, "a case") == ["id", "input", "out"],
            "{group}.json: a case is not exactly id, input and out"
        );
        let id = entry["id"]
            .as_str()
            .unwrap_or_else(|| shape(group, "a case has no id"));
        // An id is echoed in failure messages, so it must not be able to carry a number, and it must
        // start with the group. Until both are known, the message gives the case's place and not its id.
        assert!(
            id.starts_with(&format!("{group}-")) && plain_id(id),
            "{group}.json: case number {} does not start with the group, or is not a plain id",
            ids.len()
        );
        assert!(!ids.contains(&id), "{group}.json: case {id} appears twice");
        ids.push(id);
        assert!(
            entry.get("input").is_some(),
            "case {id}: no input; write null when PHP takes none"
        );
        let input = &entry["input"];
        let out = &entry["out"];
        // What each group takes. An input is written out, as null when PHP takes none.
        match group {
            "clean" => {
                exact_keys(input, id, "input", &["mode", "value"]);
                assert!(
                    input["mode"].is_string() && (input["value"].is_string() || input["value"].is_null()),
                    "case {id}: input is not a mode and a string or null"
                );
            }
            "format" => {
                assert!(
                    input.is_string() || input.is_null(),
                    "case {id}: input is not a string or null"
                )
            }
            "validate" => assert!(input.is_string(), "case {id}: input is not a string"),
            "inspect" => assert!(
                input.is_string() || (names(input, "input") == ["value"] && input["value"].is_string()),
                "case {id}: input is not a string or a value"
            ),
            "create" => {
                let names = names(input, "input");
                assert!(
                    names == ["birthday", "sequence"] || names == ["birthday", "sequence", "type"],
                    "case {id}: input is not a birthday, a sequence and an optional type"
                );
                assert!(
                    input["birthday"].is_string()
                        && input["sequence"].is_i64()
                        && input.get("type").is_none_or(Value::is_i64),
                    "case {id}: the input's fields are not a birthday, a sequence and a type"
                );
            }
            "construct" => {
                let value = input
                    .get("value")
                    .is_some_and(|value| value.is_string() || value.is_null());
                assert!(
                    input.is_string()
                        || input.is_null()
                        || (names(input, "input") == ["value"] && value)
                        || (names(input, "input") == ["pattern", "value"]
                            && value
                            && input["pattern"].is_string()),
                    "case {id}: input is not a string, null, a value, or a value and a pattern"
                );
            }
            other => panic!("{other}: no input schema"),
        }
        if group == "create" {
            assert!(
                names(out, "out") == ["checkDigits", "helper", "object"],
                "case {id}: out is not helper, object and checkDigits"
            );
            for name in ["object", "checkDigits"] {
                outcome(&out[name], id, name);
            }
            // The helper's value is followed by what PHP's isValid() says of it. A helper that threw
            // has no isValid().
            let helper = names(&out["helper"], "helper");
            if out["helper"].get("value").is_some() {
                assert!(
                    helper == ["isValid", "value"],
                    "case {id}: the helper's value is not followed by isValid"
                );
                outcome(&out["helper"]["isValid"], id, "isValid");
            } else {
                assert!(
                    helper == ["error", "message"],
                    "case {id}: the helper is not one recorded outcome"
                );
            }
        } else if group == "inspect" {
            assert!(
                names(out, "out") == INSPECT_GETTERS,
                "case {id}: out is not the fifteen getters"
            );
            // `machineFormat` is the value itself; every other getter is a recorded outcome.
            assert!(
                out["machineFormat"].is_string(),
                "case {id}: machineFormat is not a string"
            );
            for (getter, recorded) in out.as_object().expect("an object") {
                if getter != "machineFormat" {
                    outcome(recorded, id, getter);
                }
            }
        } else {
            outcome(out, id, "out");
        }
        checked.push((id.to_owned(), entry["input"].clone(), out.clone()));
    }

    checked
}

/// Whether `value` is one recorded outcome: `{ value }` or `{ error, message }`, with `warnings` allowed.
fn outcome(value: &Value, id: &str, at: &str) {
    let Some(object) = value.as_object() else {
        panic!("case {id}: {at} is not an object")
    };
    let mut names: Vec<&str> = object
        .keys()
        .map(String::as_str)
        .filter(|name| *name != "warnings")
        .collect();
    names.sort();
    assert!(
        names == ["error", "message"] || names == ["value"],
        "case {id}: {at} is not one recorded outcome"
    );
}

/// Whether an id is plain enough to be echoed in a failure message: at most 64 characters, lowercase
/// letters, digits and dashes, and no run of seven digits, so it cannot carry a register number.
fn plain_id(id: &str) -> bool {
    id.len() <= 64
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !id
            .as_bytes()
            .windows(7)
            .any(|run| run.iter().all(u8::is_ascii_digit))
}

/// Whether `value` is an object with exactly these keys, each written out, a null included.
fn exact_keys(value: &Value, id: &str, at: &str, keys: &[&str]) {
    let object = value
        .as_object()
        .unwrap_or_else(|| panic!("case {id}: {at} is not an object"));
    let mut names: Vec<&str> = object.keys().map(String::as_str).collect();
    names.sort();
    assert!(
        names == keys,
        "case {id}: {at} is not exactly {}",
        keys.join(", ")
    );
}

/// The string PHP returned, which must be a success.
fn php_value<'a>(out: &'a Value, id: &str) -> &'a str {
    out["value"]
        .as_str()
        .unwrap_or_else(|| panic!("case {id}: PHP returned no value"))
}

/// Whether a port must never build this birthday. A number made from a date that has passed, or from an
/// unknown year (month `00` with year digits `00`), is unassignable only because of its sequence number.
fn passed_or_unknown(year: u16, month: u8, day: u8) -> bool {
    if month == 0 {
        return year.is_multiple_of(100) || ((1900..=2099).contains(&year) && year < 2090 && day <= 99);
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
        && year < 2090
}

/// Reads a birthday the way PHP's `create()` reads one: `YYYY-MM-DD`. Garbage is rejected here, where
/// PHP reads it as zeros.
///
/// A birthday from a date that has passed, or from an unknown year, is never built: the guard fails and
/// names the case. Such numbers are raw in the fixtures and have no create case.
fn birthday_from_fixture(id: &str, text: &str) -> Result<Birthday, RrnError> {
    let bytes = text.as_bytes();
    let shaped = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit());
    if !shaped {
        return Err(RrnError::InvalidDateFormat);
    }
    let pair = |start: usize| u16::from((bytes[start] - b'0') * 10 + (bytes[start + 1] - b'0'));
    let (year, month, day) = (pair(0) * 100 + pair(2), pair(5) as u8, pair(8) as u8);
    assert!(
        !passed_or_unknown(year, month, day),
        "case {id}: a fixture birthday must not be a date that has passed or an unknown year"
    );

    Birthday::new(year, month, day)
}

fn mode_of(input: &Value) -> CleanMode {
    match input["mode"].as_str().expect("mode") {
        "separators" => CleanMode::Separators,
        "non_digits" => CleanMode::NonDigits,
        other => panic!("not a Rust mode: {other}"),
    }
}

#[test]
fn clean_matches_php() {
    let mut checked = 0;
    for (id, input, out) in fixtures("clean") {
        match input["mode"].as_str().expect("mode") {
            "separators" | "non_digits" => {
                // PHP cleans null to an empty string; Rust has no null, so the empty string stands in.
                let value = input["value"].as_str().unwrap_or("");
                assert_same!(clean(value, mode_of(&input)), php_value(&out, &id), "case {id}");
            }
            // PHP takes any regular expression. The port has the two modes above only.
            _ => match id.as_str() {
                // A pattern that removes only dots and dashes keeps the spaces `Separators` removes.
                "clean-custom-pattern" => {
                    let value = input["value"].as_str().expect("value");
                    assert_same!(php_value(&out, &id), value, "case {id}");
                    assert!(
                        clean(value, CleanMode::Separators) != php_value(&out, &id),
                        "case {id}"
                    );
                }
                // A malformed pattern makes PHP warn and clean to an empty string.
                "clean-malformed-pattern" => {
                    assert_same!(php_value(&out, &id), "", "case {id}");
                    assert_php_warned(&id, &out);
                }
                other => panic!("case {other}: give it its own assertion"),
            },
        }
        checked += 1;
    }
    assert_eq!(checked, 18, "clean cases");
}

fn assert_php_warned(id: &str, out: &Value) {
    assert!(
        out["warnings"]
            .as_array()
            .is_some_and(|warnings| !warnings.is_empty()),
        "case {id}: PHP warns about the pattern"
    );
}

#[test]
fn format_matches_php() {
    let mut checked = 0;
    for (id, input, out) in fixtures("format") {
        match (input.as_str(), out["value"].as_str()) {
            // PHP returns null for null; the port has no null. Both nulls are written out: the loader
            // refuses a case without an input.
            (None, None) if input.is_null() && out["value"].is_null() => assert_eq!(format(""), ""),
            // PHP's `$` anchor accepts one trailing newline and drops it; the port returns the input.
            (Some(input), Some(php)) if id == "format-trailing-newline" => {
                assert_same!(php, "93.09.17-003.77", "case {id}");
                assert_same!(format(input), input, "case {id}");
            }
            (Some(input), Some(php)) => assert_same!(format(input), *php, "case {id}"),
            _ => panic!("case {id}: unexpected fixture shape"),
        }
        checked += 1;
    }
    assert_eq!(checked, 12, "format cases");
}

#[test]
fn is_valid_matches_php() {
    let mut valid = 0;
    for (id, input, out) in fixtures("validate") {
        let digits = input.as_str().expect("digits");
        let rust = is_valid(digits);
        if out.get("error").is_some() {
            // PHP throws for valid check digits with an impossible month; the port says false.
            assert_same!(out["error"], FALLEN, "case {id}");
            assert!(!rust, "case {id}");
            assert_eq!(
                Rijksregisternummer::from_machine(digits).unwrap_err(),
                RrnError::InvalidMonth { month: 13 },
                "case {id}"
            );
        } else if id == "validate-trailing-newline" {
            assert_same!(out["value"], true, "case {id}: PHP accepts one LF");
            assert!(!rust, "case {id}: the port is strict");
        } else {
            assert_eq!(rust, out["value"].as_bool().expect("a bool"), "case {id}");
        }
        valid += usize::from(rust);
    }
    assert_eq!(valid, 20, "valid numbers in the validate group");
}

#[test]
fn getters_match_php_for_every_valid_number() {
    let mut valid = 0;
    for (id, input, out) in fixtures("inspect") {
        let value = match input.as_str() {
            Some(value) => value.to_owned(),
            None => input["value"].as_str().expect("value").to_owned(),
        };
        let machine = clean(&value, CleanMode::Separators);
        match Rijksregisternummer::from_machine(&machine) {
            Ok(number) => {
                let actual = serde_json::json!({
                    "machineFormat": number.machine_format(),
                    "isValid": { "value": true },
                    "birthday": { "value": number.birthday().map(|date| date.to_string()) },
                    "birthYear": { "value": number.birth_year() },
                    "birthMonth": { "value": number.birth_month() },
                    "birthDayOfMonth": { "value": number.birth_day_of_month() },
                    "checkDigits": { "value": number.check_digits() },
                    "gender": { "value": number.gender().as_str() },
                    "sequenceNumber": { "value": number.sequence_number() },
                    "type": { "value": number.kind().as_i64() },
                    "isBis": { "value": number.is_bis() },
                    "isKnownBirthday": { "value": number.is_known_birthday() },
                    "isRijksregisternummer": { "value": number.is_rijksregisternummer() },
                    "isSelfAssigned": { "value": number.is_self_assigned() },
                    "humanFormat": { "value": number.human_format() },
                });
                // Compared getter by getter, so that a failure names the getter and never a value.
                for (getter, mine) in actual.as_object().expect("an object") {
                    assert_same!(mine, &out[getter], "case {id}: {getter}");
                }
                assert_same!(
                    out.as_object().map(|o| o.len()),
                    Some(15),
                    "case {id}: getter count"
                );
                valid += 1;
            }
            Err(error) => match id.as_str() {
                "inspect-impossible-month-throws" => assert_impossible_month_getters(&id, &out, &error),
                "inspect-unknown-year-sequence-999" => assert_unknown_year_getters(&id, &out, &error),
                _ => {
                    // PHP's getters still answer for a number its isValid() rejects; the port has no value.
                    assert_same!(out["isValid"]["value"], false, "case {id}");
                    assert!(
                        matches!(
                            error,
                            RrnError::InvalidDate { .. } | RrnError::SequenceOutOfRange { .. }
                        ),
                        "case {id}: {error:?}"
                    );
                }
            },
        }
    }
    assert_eq!(valid, 22, "valid numbers inspected");
}

fn assert_impossible_month_getters(id: &str, out: &Value, error: &RrnError) {
    for getter in ["isValid", "birthday", "birthYear", "birthMonth", "type"] {
        assert_same!(out[getter]["error"], FALLEN, "case {id}: {getter}");
    }
    // These still answer in PHP.
    assert!(out["gender"]["value"].is_string(), "case {id}: gender");
    assert_same!(out["isBis"]["value"], false, "case {id}");
    assert_eq!(error, &RrnError::InvalidMonth { month: 13 }, "case {id}");
}

/// PHP's getters on a number with an unknown birth year. The port refuses this number because of its
/// sequence; its getters on the same digits are checked in `src/lib.rs`, in
/// `unknown_birth_year_getters_match_php`.
fn assert_unknown_year_getters(id: &str, out: &Value, error: &RrnError) {
    assert_eq!(error, &RrnError::SequenceOutOfRange { actual: 999 }, "case {id}");
    assert_same!(out["isValid"]["value"], false, "case {id}");
    for getter in ["birthday", "birthYear", "birthMonth", "birthDayOfMonth"] {
        assert_same!(out[getter]["value"], Value::Null, "case {id}: {getter}");
    }
    assert_same!(out["checkDigits"]["value"], 37, "case {id}");
    assert_same!(out["gender"]["value"], "M", "case {id}");
    assert_same!(out["sequenceNumber"]["value"], 999, "case {id}");
    assert_same!(out["type"]["value"], 1, "case {id}");
    assert_same!(out["isKnownBirthday"]["value"], false, "case {id}");
}

#[test]
fn create_matches_php_and_rejects_what_php_accepts() {
    let mut made = 0;
    for (id, input, out) in fixtures("create") {
        let birthday = input["birthday"].as_str().expect("birthday");
        // A type that is not one of the four PHP constants: the helper throws for it, before the object's
        // create() runs, and computeCheckDigits() throws too. The port has no value for it.
        let Some(kind) = Kind::from_i64(input["type"].as_i64().unwrap_or(1)) else {
            assert_same!(out["helper"]["error"], FALLEN, "case {id}");
            assert_same!(out["checkDigits"]["error"], FALLEN, "case {id}");
            assert_same!(out["object"]["error"], FALLEN, "case {id}");
            continue;
        };
        let sequence = input["sequence"].as_i64().expect("sequence");

        // A negative sequence number cannot be expressed: PHP builds a string with a minus sign.
        if sequence < 0 {
            assert_same!(out["helper"]["isValid"]["value"], false, "case {id}");
            assert!(php_value(&out["helper"], &id).contains('-'), "case {id}");
            assert_same!(out["object"]["error"], UNEXPECTED_VALUE, "case {id}");
            continue;
        }
        let sequence = u16::try_from(sequence).expect("sequence fits in a u16");

        match birthday_from_fixture(&id, birthday) {
            Ok(birthday) => match Rijksregisternummer::create(birthday, sequence, kind) {
                Ok(number) => {
                    assert_same!(
                        number.machine_format(),
                        php_value(&out["helper"], &id),
                        "case {id}"
                    );
                    assert_same!(number.human_format(), php_value(&out["object"], &id), "case {id}");
                    let check = compute_check_digits(birthday, sequence, kind).expect("check digits");
                    assert_same!(
                        format!("{check:02}"),
                        php_value(&out["checkDigits"], &id),
                        "case {id}"
                    );
                    made += 1;
                }
                Err(error) => {
                    // PHP returned a number its own isValid() rejects.
                    assert_same!(out["helper"]["isValid"]["value"], false, "case {id}");
                    assert_same!(out["object"]["error"], UNEXPECTED_VALUE, "case {id}");
                    let expected = match id.as_str() {
                        "create-sequence-zero" => RrnError::SequenceOutOfRange { actual: 0 },
                        "create-sequence-999" => RrnError::SequenceOutOfRange { actual: 999 },
                        "create-sequence-1000" => RrnError::SequenceOutOfRange { actual: 1000 },
                        _ => {
                            let text = input["birthday"].as_str().expect("birthday");
                            RrnError::InvalidDate {
                                year: text[0..4].parse::<u16>().expect("year"),
                                month: text[5..7].parse::<u8>().expect("month"),
                                day: text[8..10].parse::<u8>().expect("day"),
                            }
                        }
                    };
                    assert_eq!(error, expected, "case {id}");
                    // The check digits alone refuse the same input: create() must not be the only guard.
                    assert_eq!(
                        compute_check_digits(birthday, sequence, kind).unwrap_err(),
                        expected,
                        "case {id}: compute_check_digits"
                    );
                }
            },
            Err(error) => match id.as_str() {
                // PHP read the birthday that is not a date as year 0, month 0 and day 0, and returned a string.
                "create-birthday-garbage" | "create-birthday-empty" => {
                    assert_same!(php_value(&out["helper"], &id), "00000099968", "case {id}");
                    assert_same!(out["object"]["error"], UNEXPECTED_VALUE, "case {id}");
                    assert_eq!(error, RrnError::InvalidDateFormat, "case {id}");
                }
                // PHP takes the third and fourth byte of the year, so it made the number of
                // 2099-10-19: a valid number that reads with another century. The helper returns it as a
                // string and the object without an error.
                "create-year-2199" => {
                    assert_same!(out["helper"]["isValid"]["value"], true, "case {id}");
                    let made = php_value(&out["helper"], &id);
                    let object = php_value(&out["object"], &id);
                    assert_same!(object.replace(['.', '-'], ""), made, "case {id}: the object");
                    assert_eq!(error, RrnError::YearOutOfRange { actual: 2199 }, "case {id}");
                }
                // PHP made a number for a date that does not exist: isValid() rejects it, the object throws.
                "create-year-below-1900" => {
                    assert_same!(out["helper"]["isValid"]["value"], false, "case {id}");
                    assert_same!(out["object"]["error"], UNEXPECTED_VALUE, "case {id}");
                    assert_eq!(error, RrnError::YearOutOfRange { actual: 1899 }, "case {id}");
                }
                // PHP read the thirteenth month and returned a number isValid() throws on. So does the
                // object's constructor, with the same exception. The year is one nobody has been born in
                // yet: the month alone is not relied on.
                "create-invalid-month-13" => {
                    assert_same!(php_value(&out["checkDigits"], &id), "10", "case {id}");
                    assert_same!(out["helper"]["isValid"]["error"], FALLEN, "case {id}");
                    assert_same!(out["object"]["error"], FALLEN, "case {id}");
                    assert_eq!(
                        error,
                        RrnError::InvalidDate {
                            year: 2093,
                            month: 13,
                            day: 17
                        },
                        "case {id}"
                    );
                }
                // PHP made a number for a date that does not exist.
                "create-invalid-date-feb-30"
                | "create-invalid-date-feb-29"
                | "create-invalid-date-april-31" => {
                    assert_same!(out["helper"]["isValid"]["value"], false, "case {id}");
                    assert_same!(out["object"]["error"], UNEXPECTED_VALUE, "case {id}");
                    assert!(
                        matches!(error, RrnError::InvalidDate { .. }),
                        "case {id}: {error:?}"
                    );
                }
                other => panic!("case {other}: unexpected {error:?}"),
            },
        }
    }
    assert_eq!(made, 20, "numbers made on both sides");
}

#[test]
fn constructor_matches_php() {
    let mut built = 0;
    for (id, input, out) in fixtures("construct") {
        let (value, pattern): (Option<String>, Option<&str>) = match input.as_str() {
            Some(value) => (Some(value.to_owned()), None),
            None => (
                input["value"].as_str().map(str::to_owned),
                input["pattern"].as_str(),
            ),
        };

        // PHP takes any regular expression; the port has the default and the non-digit modes only.
        if let Some(other) = pattern
            && other != PHP_DEFAULT_PATTERN
            && other != "/\\D/"
        {
            match id.as_str() {
                // PHP removed every digit and then rejected the empty string.
                "construct-custom-pattern-removes-digits" => {
                    assert_same!(out["error"], UNEXPECTED_VALUE, "case {id}");
                    let number = Rijksregisternummer::from_machine(value.as_deref().expect("value"))
                        .expect("valid digits");
                    assert_same!(number.machine_format(), "93091700377", "case {id}");
                }
                // A malformed pattern makes PHP warn and clean to an empty string.
                "construct-malformed-pattern" => {
                    assert_same!(out["error"], UNEXPECTED_VALUE, "case {id}");
                    assert_php_warned(&id, &out);
                }
                unexpected => panic!("case {unexpected}: give it its own assertion"),
            }
            continue;
        }

        let rust = if pattern == Some("/\\D/") {
            value.as_deref().map_or_else(
                || Err(RrnError::InvalidLength { actual: 0 }),
                |value| Rijksregisternummer::parse_with(value, CleanMode::NonDigits),
            )
        } else {
            value.as_deref().map_or_else(
                || Err(RrnError::InvalidLength { actual: 0 }),
                Rijksregisternummer::parse,
            )
        };

        if id == "construct-trailing-newline" {
            // PHP's `$` anchor lets the newline through: machineFormat() keeps it. The port rejects it.
            let php = out["value"].as_object().expect("PHP built the object");
            assert_same!(php["machineFormat"], "93091700377\n", "case {id}");
            assert_same!(php["humanFormat"], "93.09.17-003.77", "case {id}");
            assert_eq!(rust.unwrap_err(), RrnError::InvalidCharacters, "case {id}");
        } else {
            match (rust, out.get("value")) {
                (Ok(number), Some(php)) => {
                    assert_same!(number.machine_format(), php["machineFormat"], "case {id}");
                    assert_same!(number.human_format(), php["humanFormat"], "case {id}");
                    assert_same!(number.human_format(), php["toString"], "case {id}");
                    built += 1;
                }
                (Ok(_), None) => panic!("case {id}: PHP failed and the port made a number"),
                (Err(_), Some(_)) => panic!("case {id}: PHP made a number and the port failed"),
                (Err(error), None) => {
                    if id != "construct-impossible-month" {
                        assert_same!(out["error"], UNEXPECTED_VALUE, "case {id}");
                    }
                    // The port's exact error, so that a change of what it reports cannot hide behind
                    // PHP's one exception for every failure.
                    let expected = match id.as_str() {
                        "construct-impossible-month" => {
                            assert_same!(out["error"], FALLEN, "case {id}");
                            RrnError::InvalidMonth { month: 13 }
                        }
                        // null has no Rust input; the test cleans it to an empty string, as PHP does.
                        "construct-custom-pattern-arabic-indic"
                        | "construct-not-a-number"
                        | "construct-null"
                        | "construct-empty" => RrnError::InvalidLength { actual: 0 },
                        "construct-ten-digits" => RrnError::InvalidLength { actual: 10 },
                        "construct-twelve-digits" => RrnError::InvalidLength { actual: 12 },
                        "construct-slash-kept"
                        | "construct-tab-kept"
                        | "construct-letters"
                        | "construct-trailing-crlf"
                        | "construct-leading-newline" => RrnError::InvalidCharacters,
                        "construct-wrong-check" => RrnError::InvalidChecksum,
                        "construct-invalid-date" => RrnError::InvalidDate {
                            year: 2004,
                            month: 2,
                            day: 30,
                        },
                        "construct-sequence-zero" => RrnError::SequenceOutOfRange { actual: 0 },
                        unexpected => panic!("case {unexpected}: give it its own assertion"),
                    };
                    assert_eq!(error, expected, "case {id}: the port's error");
                }
            }
        }
    }
    assert_eq!(built, 25, "objects built on both sides");
}
