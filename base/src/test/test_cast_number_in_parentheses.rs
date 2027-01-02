#![allow(clippy::unwrap_used)]

//! IronXL: `VALUE` and the text-to-number cast of an operator, a number argument and an array
//! element read a number text in one pair of parentheses as the negative number. Each expected
//! result is the Microsoft Excel 16.0 result. Typed cell input does not change: typed `(5)` stays a
//! text, and typed `-(5)` and `+(5)` stay formulas.

use crate::test::util::new_empty_model;

/// Evaluates each formula in its own cell of one model, and compares the text of its result.
fn assert_results(cases: &[(&str, &str)]) {
    let mut model = new_empty_model();
    // A text cell for the cast of a range cell.
    model._set("Z1", "'(5)");
    for (row, (formula, _)) in cases.iter().enumerate() {
        model._set(&format!("A{}", row + 1), formula);
    }
    model.evaluate();
    for (row, (formula, expected)) in cases.iter().enumerate() {
        assert_eq!(
            model._get_text(&format!("A{}", row + 1)),
            *expected,
            "{formula}"
        );
    }
}

#[test]
fn a_number_in_parentheses_gives_the_negative_number() {
    assert_results(&[
        ("=VALUE(\"(5)\")", "-5"),
        ("=\"(5)\"+0", "-5"),
        ("=INT(\"(5)\")", "-5"),
        ("=SUM(\"(5)\"+0)", "-5"),
        ("=SUM({\"(5)\"}+0)", "-5"),
    ]);
}

#[test]
fn each_number_form_in_parentheses_gives_the_negative_number() {
    assert_results(&[
        ("=VALUE(\"(1,234.5)\")", "-1234.5"),
        ("=VALUE(\"($5)\")", "-5"),
        ("=VALUE(\"(5%)\")", "-0.05"),
        ("=VALUE(\" (5) \")", "-5"),
        ("=VALUE(\"(1E3)\")", "-1000"),
        ("=\"(1,234.5)\"+0", "-1234.5"),
        ("=\"($5)\"+0", "-5"),
        ("=\"(5%)\"+0", "-0.05"),
        ("=\" (5) \"+0", "-5"),
        ("=\"(1E3)\"+0", "-1000"),
    ]);
}

#[test]
fn each_reader_of_the_cast_reads_a_number_in_parentheses() {
    assert_results(&[
        // The unary minus and the other operators.
        ("=-\"(5)\"", "5"),
        ("=\"(5)\"*2", "-10"),
        ("=1-\"(5)\"", "6"),
        // A number argument.
        ("=ABS(\"(5)\")", "5"),
        // An array element.
        ("=SUM({\"(5)\",\"(1,234.5)\"}+0)", "-1239.5"),
        ("=SUM(VALUE({\"(5)\",\"($5)\"}))", "-10"),
        // A range cell.
        ("=Z1+0", "-5"),
        ("=VALUE(Z1)", "-5"),
        ("=SUM(VALUE(Z1:Z1))", "-5"),
    ]);
}

#[test]
fn other_texts_with_parentheses_give_value_error() {
    assert_results(&[
        ("=VALUE(\"-(5)\")", "#VALUE!"),
        ("=VALUE(\"(-5)\")", "#VALUE!"),
        ("=VALUE(\"(5\")", "#VALUE!"),
        ("=VALUE(\"(2024-01-10)\")", "#VALUE!"),
        ("=\"-(5)\"+0", "#VALUE!"),
        ("=\"(-5)\"+0", "#VALUE!"),
        ("=\"(5\"+0", "#VALUE!"),
        ("=\"(2024-01-10)\"+0", "#VALUE!"),
        ("=SUM({\"(-5)\"}+0)", "#VALUE!"),
    ]);
}

#[test]
fn typed_input_with_parentheses_does_not_change() {
    let mut model = new_empty_model();
    model._set("A1", "-(5)");
    model._set("A2", "+(5)");
    model._set("A3", "(5)");
    model.evaluate();
    assert_eq!(model._get_formula("A1"), "=-5");
    assert_eq!(model._get_text("A1"), "-5");
    assert_eq!(model._get_formula("A2"), "=5");
    assert_eq!(model._get_text("A2"), "5");
    assert_eq!(model._get_formula("A3"), "");
    assert_eq!(model._get_text("A3"), "(5)");
}
