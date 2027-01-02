#![allow(clippy::unwrap_used)]

//! IronXL: the rule for a number text in one pair of parentheses. The text-to-number cast and
//! `VALUE` read such a text as the negative number, as Microsoft Excel 16.0 does.

use crate::{
    formatter::format::{is_in_parentheses, parse_number_in_parentheses},
    locale::get_default_locale,
};

fn parse(input: &str) -> Result<f64, String> {
    parse_number_in_parentheses(input, &["$", "€"], get_default_locale())
}

#[test]
fn each_number_form_in_parentheses_gives_the_negative_number() {
    assert_eq!(parse("(5)"), Ok(-5.0));
    assert_eq!(parse("(1,234.5)"), Ok(-1234.5));
    assert_eq!(parse("($5)"), Ok(-5.0));
    assert_eq!(parse("(5%)"), Ok(-0.05));
    assert_eq!(parse(" (5) "), Ok(-5.0));
    assert_eq!(parse("(1E3)"), Ok(-1000.0));
}

#[test]
fn a_sign_a_missing_parenthesis_or_a_date_gives_an_error() {
    let error = Err("Not a number in parentheses".to_string());
    assert_eq!(parse("-(5)"), error);
    assert_eq!(parse("(5"), error);
    assert_eq!(parse("5)"), error);
    assert_eq!(parse("5"), error);
    assert_eq!(parse("(-5)"), error);
    assert_eq!(parse("(+5)"), error);
    assert_eq!(parse("($-5)"), error);
    assert!(parse("(2024-01-10)").is_err());
    assert!(parse("(1/10/2024)").is_err());
    assert!(parse("(12:00)").is_err());
    assert!(parse("()").is_err());
}

#[test]
fn a_bad_percent_currency_or_number_in_parentheses_gives_an_error() {
    assert!(parse("(abc%)").is_err());
    assert!(parse("($abc)").is_err());
    assert!(parse("(abc)").is_err());
    assert!(parse("(1,23)").is_err());
}

#[test]
fn is_in_parentheses_reads_the_trimmed_text() {
    assert!(is_in_parentheses("(5)"));
    assert!(is_in_parentheses(" (abc) "));
    assert!(!is_in_parentheses("(5"));
    assert!(!is_in_parentheses("5)"));
    assert!(!is_in_parentheses("-(5)"));
}
