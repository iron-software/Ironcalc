#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

use crate::{
    formatter::{
        dates::DateSystem,
        format::{format_number, format_text, format_text_number},
    },
    locale::{get_locale, Locale},
};

fn get_default_locale() -> &'static Locale {
    get_locale("en").unwrap()
}

#[test]
fn scientific_minus_negative() {
    let locale = get_default_locale();
    let b = format_number(0.000002, "0.00E-00", locale);
    assert_eq!(b.text, "2.00E-06");
}

#[test]
fn scientific_minus_positive() {
    let locale = get_default_locale();
    let b = format_number(2_000_000.0, "0.00E-00", locale);
    assert_eq!(b.text, "2.00E06");
}

#[test]
fn scientific_positive() {
    let locale = get_default_locale();
    let b = format_number(2_000_000.0, "0.00E+00", locale);
    assert_eq!(b.text, "2.00E+06");
}

#[test]
fn scientific_negative() {
    let locale = get_default_locale();
    let b = format_number(0.000002, "0.00E+00", locale);
    assert_eq!(b.text, "2.00E-06");
}

// IronXL: Excel 16 refuses a scientific code with no exponent digit placeholder after `E+` or
// `E-`, both as a cell number format and in `TEXT`. `TEXT` gives `#VALUE!` for each number with
// such a code, whichever section the number uses. The cell path keeps its text.

fn text_of(value: f64, code: &str) -> String {
    format_text_number(value, code, get_default_locale(), DateSystem::Date1900).text
}

#[test]
fn text_refuses_a_scientific_code_without_exponent_digits() {
    for &(value, code) in &[
        (12345.0, "0.0E+"),
        (12345.0, "0.0E-"),
        (0.00012345, "0.0E-"),
        (12345.0, "#E+"),
        (-12345.0, "0.0E+"),
        (0.0, "0.0E+"),
        (5E-324, "0.0E+"),
        (-12345.0, "0E+"),
        (12345.0, "0.0E+;0"),
        (-12345.0, "0;0.0E+"),
        (12345.0, "0;0.0E+"),
        (0.0, "0;0;0.0E-"),
        (12345.0, "[>100]0.0E+;0"),
        (12345.0, "0.0E+\"x\""),
        (12345.0, "0.0E+;0;0;@"),
    ] {
        let formatted = format_text_number(value, code, get_default_locale(), DateSystem::Date1900);
        assert_eq!(formatted.text, "#VALUE!", "TEXT of {value} with {code}");
        assert_eq!(
            formatted.error.as_deref(),
            Some("No exponent digit"),
            "TEXT of {value} with {code}"
        );
    }
}

#[test]
fn text_keeps_a_scientific_code_with_exponent_digits() {
    assert_eq!(text_of(12345.0, "0.0E+00"), "1.2E+04");
    assert_eq!(text_of(12345.0, "0.0E-0"), "1.2E4");
    assert_eq!(text_of(5E-324, "0.0E+0"), "4.9E-324");
    assert_eq!(text_of(12345.0, "0.0E+00;0"), "1.2E+04");
}

#[test]
fn text_keeps_a_quoted_exponent_mark() {
    assert_eq!(text_of(12345.0, "0\"E+\""), "12345E+");
    assert_eq!(text_of(12345.0, "0;0;0;@\"E+\""), "12345");
    assert_eq!(
        format_text("abc", "0;0;0;@\"E+\"").as_deref(),
        Some("abcE+")
    );
}

#[test]
fn the_cell_path_keeps_the_text_of_a_scientific_code_without_exponent_digits() {
    let locale = get_default_locale();
    let formatted = format_number(12345.0, "0.0E+", locale);
    assert_eq!(formatted.text, "1.2");
    assert_eq!(formatted.error, None);
}
