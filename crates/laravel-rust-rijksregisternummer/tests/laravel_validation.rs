//! Integration tests for `RijksregisternummerRule` with `laravel-rust`.
//!
//! Every number here is synthetic: it is listed in `conformance/fixtures/synthetic.json`.

#![cfg(feature = "laravel")]

use laravel::validation::{Rule, Rules, Validate};
use laravel_rust_rijksregisternummer::RijksregisternummerRule;
use serde::Serialize;

const FIELD: &str = "national_register_number";
const MESSAGE: &str = "The national_register_number field must be a valid national register number.";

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

#[tokio::test]
async fn rule_accepts_valid_numbers_clean_or_dirty() {
    let rules = Rules::new().field(FIELD, [Rule::custom(RijksregisternummerRule::new())]);
    for valid in [
        "83091799708",
        "83.09.17-997.08",
        " 83091799708 ",
        "83 09 17 997 08",
        "04.06.30-998.03",
    ] {
        assert!(
            rules.validate(&field(valid.into())).await.is_ok(),
            "expected valid for {valid:?}"
        );
        let person = Person {
            national_register_number: valid.to_owned(),
        };
        assert!(person.validate().await.is_ok(), "expected valid for {valid:?}");
    }
}

#[tokio::test]
async fn rule_rejects_invalid_numbers_with_a_message_naming_the_field() {
    let rules = Rules::new().field(FIELD, [Rule::custom(RijksregisternummerRule::new())]);
    for invalid in [
        "83091799709",
        "83.09.17-997.09",
        "8309179970",
        "830917997087",
        "8309/1799708",
        "83091799708\n",
        "not a number",
    ] {
        let error = rules.validate(&field(invalid.into())).await.unwrap_err();
        assert!(
            error.to_string().contains(MESSAGE),
            "unexpected message for {invalid:?}: {error}"
        );
        let person = Person {
            national_register_number: invalid.to_owned(),
        };
        assert!(
            person.validate().await.is_err(),
            "expected invalid for {invalid:?}"
        );
    }
}

#[tokio::test]
async fn missing_empty_and_blank_pass_unless_required() {
    let rules = Rules::new().field(FIELD, [Rule::custom(RijksregisternummerRule::new())]);
    let required = Rules::new().field(
        FIELD,
        [Rule::required(), Rule::custom(RijksregisternummerRule::new())],
    );

    let mut missing = serde_json::Map::new();
    missing.insert("other".to_owned(), "83091799708".into());
    assert!(rules.validate(&missing).await.is_ok());
    assert!(required.validate(&missing).await.is_err());

    // The framework treats an empty or whitespace-only string as blank, as Laravel does.
    for blank in ["", "   ", " \t "] {
        assert!(rules.validate(&field(blank.into())).await.is_ok(), "{blank:?}");
        assert!(
            required.validate(&field(blank.into())).await.is_err(),
            "{blank:?}"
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
    assert!(nullable.validate(&field("83.09.17-997.08".into())).await.is_ok());

    // A JSON number is not a string of digits: it cannot keep a leading zero.
    assert!(rules.validate(&field(83091799708_u64.into())).await.is_err());
    assert!(
        rules
            .validate(&field(serde_json::json!(["83091799708"])))
            .await
            .is_err()
    );
    assert!(
        rules
            .validate(&field(serde_json::json!({ "number": "83091799708" })))
            .await
            .is_err()
    );
}
