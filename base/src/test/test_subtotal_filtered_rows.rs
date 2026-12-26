#![allow(clippy::unwrap_used)]

//! IronXL: a row that a filter of a sheet hides is filtered. `SUBTOTAL` skips a filtered row with every function number,
//! from 1 to 11 and from 101 to 111, in each column of the row. A row that is hidden but not filtered still counts for
//! 1 to 11. See `Model::set_row_filtered`.

use crate::model::Model;
use crate::test::util::new_empty_model;

/// The function numbers that this file reads, in the cells D1 to D6, over A1:A3 and B1:B3.
const FORMULAS: [(&str, &str); 6] = [
    ("D1", "=SUBTOTAL(9,A1:A3)"),
    ("D2", "=SUBTOTAL(109,A1:A3)"),
    ("D3", "=SUBTOTAL(2,A1:A3)"),
    ("D4", "=SUBTOTAL(4,A1:A3)"),
    ("D5", "=SUBTOTAL(9,B1:B3)"),
    ("D6", "=SUBTOTAL(109,B1:B3)"),
];

/// A1:A3 = 1, 2, 3, B1:B3 = 10, 20, 30, and the SUBTOTAL formulas of `FORMULAS`.
fn model_with_values<'a>() -> Model<'a> {
    let mut model = new_empty_model();
    for (reference, value) in [
        ("A1", "1"),
        ("A2", "2"),
        ("A3", "3"),
        ("B1", "10"),
        ("B2", "20"),
        ("B3", "30"),
    ] {
        model._set(reference, value);
    }
    for (reference, formula) in FORMULAS {
        model._set(reference, formula);
    }
    model
}

/// The texts of D1 to D6 after an evaluation.
fn results(model: &mut Model) -> Vec<String> {
    model.evaluate();
    FORMULAS
        .iter()
        .map(|(reference, _)| model._get_text(reference))
        .collect()
}

#[test]
fn a_filtered_row_is_skipped_by_every_function_number_in_each_column() {
    let mut model = model_with_values();
    model.set_row_hidden(0, 3, true).unwrap();
    model.set_row_filtered(0, 3).unwrap();
    assert_eq!(results(&mut model), ["3", "3", "2", "2", "30", "30"]);
}

#[test]
fn a_hidden_row_that_is_not_filtered_counts_for_1_to_11() {
    let mut model = model_with_values();
    model.set_row_hidden(0, 3, true).unwrap();
    model.set_row_filtered(0, 2).unwrap();
    assert_eq!(results(&mut model), ["6", "3", "3", "3", "60", "30"]);
}

#[test]
fn a_filtered_row_that_is_not_hidden_counts() {
    let mut model = model_with_values();
    model.set_row_filtered(0, 3).unwrap();
    assert_eq!(results(&mut model), ["6", "6", "3", "3", "60", "60"]);
}

#[test]
fn a_filtered_row_of_another_sheet_changes_nothing() {
    let mut model = model_with_values();
    model.new_sheet();
    model.set_row_hidden(0, 3, true).unwrap();
    model.set_row_filtered(1, 3).unwrap();
    assert_eq!(results(&mut model), ["6", "3", "3", "3", "60", "30"]);
}

#[test]
fn set_row_filtered_refuses_a_sheet_or_a_row_that_is_not_valid() {
    let mut model = model_with_values();
    assert!(model.set_row_filtered(5, 3).is_err());
    assert_eq!(
        model.set_row_filtered(0, 0),
        Err("Row number '0' is not valid.".to_string())
    );
    assert!(model.set_row_filtered(0, 1_048_577).is_err());
}
