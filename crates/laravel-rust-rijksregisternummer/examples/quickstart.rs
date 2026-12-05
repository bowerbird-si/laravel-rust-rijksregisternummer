//! Quick start: parse, inspect and create a Belgian national register number.
//! Every number in this example is synthetic: it was generated from a made-up date and sequence.

use laravel_rust_rijksregisternummer::{Birthday, Kind, Rijksregisternummer};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Dirty input is cleaned: dots, dashes and spaces are removed.
    let number = Rijksregisternummer::parse("83.09.17-997.08")?;
    println!("Machine format: {}", number.machine_format());
    println!("Human format:   {}", number.human_format());
    println!(
        "Born: {}",
        number
            .birthday()
            .map_or_else(|| "unknown".to_owned(), |date| date.to_string())
    );
    println!(
        "Gender: {} ({}), kind: {}",
        number.gender(),
        number.sequence_number(),
        number.kind().as_i64()
    );

    // A bisnummer with unknown gender has no gender.
    let bis = Rijksregisternummer::create(Birthday::new(1983, 9, 17)?, 998, Kind::BisUnknownGender)?;
    println!("Bisnummer: {}, gender: {:?}", bis.human_format(), bis.gender());

    // Creating rejects what PHP's create() accepts: a date that does not exist.
    assert!(Birthday::new(2001, 2, 29).is_err());

    Ok(())
}
