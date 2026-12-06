//! Laravel for Rust validation rule for Belgian national register numbers.

use laravel::validation::{Field, InputValue, RuleError, ValidationRule};

use crate::Rijksregisternummer;

/// Laravel for Rust validation rule that accepts a Belgian national register number.
///
/// Rust-only: the PHP package has no Laravel integration. The value is cleaned like
/// [`Rijksregisternummer::parse`]: dots, dashes and spaces are removed, then the 11 digits are validated.
/// Following Laravel's own rules, a missing field or an empty string passes unless the field is also
/// `required`; any other invalid string and a non-string value fail. A null value needs `nullable`.
///
/// The error message names the field, never the number: a register number is personal data. When old
/// input is flashed back to a form, leave this field out, as Laravel's `dontFlash` does.
///
/// # Example
///
/// ```
/// use laravel_rust_rijksregisternummer::RijksregisternummerRule;
///
/// let rule = RijksregisternummerRule::new();
/// assert!(rule.check("93.09.17-003.77"));
/// assert!(rule.check(" 93091700377 "));
/// assert!(!rule.check("93.09.17-003.78"));
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RijksregisternummerRule;

impl RijksregisternummerRule {
    /// Creates the rule.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Checks a string value directly, without a validator.
    ///
    /// Rust-only: PHP has no equivalent.
    ///
    /// # Example
    ///
    /// ```
    /// use laravel_rust_rijksregisternummer::RijksregisternummerRule;
    ///
    /// assert!(RijksregisternummerRule::new().check("94.06.30-002.76"));
    /// assert!(!RijksregisternummerRule::new().check("93.09.17-003.78"));
    /// ```
    #[must_use]
    pub fn check(&self, value: &str) -> bool {
        Rijksregisternummer::parse(value).is_ok()
    }
}

impl ValidationRule for RijksregisternummerRule {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        if field
            .value
            .and_then(InputValue::as_str)
            .is_some_and(|value| self.check(value))
        {
            Ok(())
        } else {
            Err(RuleError::invalid(format!(
                "The {} field must be a valid national register number.",
                field.name
            )))
        }
    }
}
