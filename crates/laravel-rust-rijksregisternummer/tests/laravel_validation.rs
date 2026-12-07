//! Integration tests for `RijksregisternummerRule` with `laravel-rust`.
//!
//! Every number here is synthetic: it is listed in `conformance/fixtures/synthetic.json`.

#![cfg(feature = "laravel")]

use laravel::validation::{Rule, Rules, Validate};
use laravel_rust_rijksregisternummer::RijksregisternummerRule;
use serde::Serialize;

const FIELD: &str = "national_register_number";
const MESSAGE: &str = "This field must be a valid national register number.";

fn field(value: serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    let mut input = serde_json::Map::new();
    input.insert(FIELD.to_owned(), value);

    input
}

#[derive(Serialize, Validate)]
struct Person {
    #[validate(RijksregisternummerRule::new())]
    national_register_number: String,
}

/// The form the README and the guide show: `required` inside the attribute.
#[derive(Serialize, Validate)]
struct RequiredPerson {
    #[validate(required, RijksregisternummerRule::new())]
    national_register_number: String,
}

/// An optional field: no value is allowed, a value must be a valid number.
#[derive(Serialize, Validate)]
struct OptionalPerson {
    #[validate(RijksregisternummerRule::new())]
    national_register_number: Option<String>,
}

#[tokio::test]
async fn rule_accepts_valid_numbers_clean_or_dirty() {
    let rules = Rules::new().field(FIELD, [Rule::custom(RijksregisternummerRule::new())]);
    for valid in [
        "93091700377",
        "93.09.17-003.77",
        " 93091700377 ",
        "93 09 17 003 77",
        "94.06.30-002.76",
    ] {
        assert!(
            rules.validate(&field(valid.into())).await.is_ok(),
            "the rule accepts a valid number, clean or dirty"
        );
        let person = Person {
            national_register_number: valid.to_owned(),
        };
        assert!(
            person.validate().await.is_ok(),
            "the rule accepts a valid number, clean or dirty"
        );
    }
}

#[tokio::test]
async fn rule_rejects_invalid_numbers_with_a_fixed_message() {
    let rules = Rules::new().field(FIELD, [Rule::custom(RijksregisternummerRule::new())]);
    for invalid in [
        "93091700378",
        "93.09.17-003.78",
        "9309170037",
        "930917003777",
        "9309/1700377",
        "93091700377\n",
        "not a number",
    ] {
        let error = rules.validate(&field(invalid.into())).await.unwrap_err();
        assert!(
            error.to_string().contains(MESSAGE),
            "the message is not the fixed text"
        );
        let person = Person {
            national_register_number: invalid.to_owned(),
        };
        assert!(
            person.validate().await.is_err(),
            "the rule accepted an invalid number"
        );
    }
}

#[tokio::test]
async fn the_message_does_not_name_a_key_of_a_map() {
    use laravel::validation::ValidationError;

    // A field under a map has the submitted key in its name. Neither the key nor the value reaches the
    // message. The framework still keys its error map by that name, which a view reads it by: a view
    // must not print the key.
    let rules = Rules::new()
        .keyed("numbers")
        .each_value("numbers", [Rule::custom(RijksregisternummerRule::new())]);
    let mut numbers = serde_json::Map::new();
    numbers.insert(
        "93091700377".to_owned(),
        serde_json::Value::String("93091700378".to_owned()),
    );
    let mut input = serde_json::Map::new();
    input.insert("numbers".to_owned(), serde_json::Value::Object(numbers));

    let Err(ValidationError::Invalid(errors)) = rules.validate(&input).await else {
        unreachable!("the rule accepted an invalid number")
    };
    let messages: Vec<&str> = errors.errors().values().flatten().map(String::as_str).collect();
    assert!(!messages.is_empty(), "the rule accepted an invalid number");
    assert!(
        messages.iter().all(|message| *message == MESSAGE),
        "a message names the submitted key or the value"
    );
}

#[tokio::test]
async fn missing_empty_and_blank_pass_unless_required() {
    let rules = Rules::new().field(FIELD, [Rule::custom(RijksregisternummerRule::new())]);
    let required = Rules::new().field(
        FIELD,
        [Rule::required(), Rule::custom(RijksregisternummerRule::new())],
    );

    let mut missing = serde_json::Map::new();
    missing.insert("other".to_owned(), "93091700377".into());
    assert!(rules.validate(&missing).await.is_ok());
    assert!(required.validate(&missing).await.is_err());

    // The framework treats an empty or whitespace-only string as blank, as Laravel does.
    for blank in ["", "   ", " \t "] {
        assert!(
            rules.validate(&field(blank.into())).await.is_ok(),
            "the rule lets a blank pass"
        );
        assert!(
            required.validate(&field(blank.into())).await.is_err(),
            "a required field refuses a blank"
        );
    }
}

#[tokio::test]
async fn null_needs_nullable_and_other_types_fail() {
    let rules = Rules::new().field(FIELD, [Rule::custom(RijksregisternummerRule::new())]);
    let nullable = Rules::new()
        .nullable(FIELD)
        .field(FIELD, [Rule::custom(RijksregisternummerRule::new())]);

    assert!(rules.validate(&field(serde_json::Value::Null)).await.is_err());
    assert!(nullable.validate(&field(serde_json::Value::Null)).await.is_ok());
    assert!(nullable.validate(&field("93.09.17-003.77".into())).await.is_ok());

    // A JSON number is not a string of digits: it cannot keep a leading zero.
    assert!(rules.validate(&field(93091700377_u64.into())).await.is_err());
    assert!(
        rules
            .validate(&field(serde_json::json!(["93091700377"])))
            .await
            .is_err()
    );
    assert!(
        rules
            .validate(&field(serde_json::json!({ "number": "93091700377" })))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn the_derive_forms_shown_in_the_docs_behave_as_documented() {
    // `required` inside the attribute: an empty or blank field fails, a valid number passes.
    for invalid in ["", "   ", "93091700378"] {
        let person = RequiredPerson {
            national_register_number: invalid.to_owned(),
        };
        assert!(
            person.validate().await.is_err(),
            "a required field refuses an invalid number"
        );
    }
    for valid in ["93.09.17-003.77", "93091700377"] {
        let person = RequiredPerson {
            national_register_number: valid.to_owned(),
        };
        assert!(
            person.validate().await.is_ok(),
            "a required field accepts a valid number"
        );
    }

    // An Option<String> field is nullable: no value passes, a value is checked.
    let none = OptionalPerson {
        national_register_number: None,
    };
    assert!(none.validate().await.is_ok());
    let valid = OptionalPerson {
        national_register_number: Some("93.09.17-003.77".to_owned()),
    };
    assert!(valid.validate().await.is_ok());
    let invalid = OptionalPerson {
        national_register_number: Some("93.09.17-003.78".to_owned()),
    };
    assert!(invalid.validate().await.is_err());
}
