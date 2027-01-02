#![allow(clippy::unwrap_used)]
// The literals are written with more digits than an f64 keeps, as a user writes them in a formula.
#![allow(clippy::excessive_precision)]

use std::collections::HashMap;

// IronXL: the internal R1C1 text of a formula keeps the full value of each number. Two formulas
// whose numbers differ only in the 16th or 17th significant digit never share one parsed formula.

use crate::cell::CellValue;
use crate::expressions::parser::new_parser_english;
use crate::expressions::parser::stringify::{to_english_string, to_rc_format};
use crate::expressions::types::CellReferenceRC;
use crate::model::Model;
use crate::number_format::to_round_trip_str;
use crate::test::util::new_empty_model;

fn formula_count(model: &Model, sheet: u32) -> usize {
    model
        .workbook
        .worksheet(sheet)
        .unwrap()
        .shared_formulas
        .len()
}

#[test]
fn two_numbers_equal_at_fifteen_digits_give_two_formulas() {
    // Each write order: the second formula does not take the parsed formula of the first.
    for cells in [["A1", "A2"], ["A2", "A1"]] {
        let mut model = new_empty_model();
        for cell in cells {
            let formula = if cell == "A1" {
                "=1234567890123435"
            } else {
                "=1234567890123445"
            };
            model._set(cell, formula);
        }
        model.evaluate();
        assert_eq!(formula_count(&model, 0), 2);
        let value = |row| model.get_cell_value_by_index(0, row, 1).unwrap();
        assert_eq!(value(1), CellValue::Number(1234567890123435.0));
        assert_eq!(value(2), CellValue::Number(1234567890123445.0));
    }
}

#[test]
fn an_array_constant_keeps_the_full_value_in_the_key() {
    let mut model = new_empty_model();
    model._set("A1", "=SUM({1234567890123435})");
    model._set("A2", "=SUM({1234567890123445})");
    model._set("A3", "=SUM({-1234567890123445})");
    model.evaluate();
    assert_eq!(formula_count(&model, 0), 3);
    assert_eq!(
        model.get_cell_value_by_index(0, 1, 1).unwrap(),
        CellValue::Number(1234567890123435.0)
    );
    assert_eq!(
        model.get_cell_value_by_index(0, 2, 1).unwrap(),
        CellValue::Number(1234567890123445.0)
    );
    assert_eq!(
        model.get_cell_value_by_index(0, 3, 1).unwrap(),
        CellValue::Number(-1234567890123445.0)
    );
}

#[test]
fn equal_numbers_still_share_one_formula() {
    let mut model = new_empty_model();
    model._set("A1", "=0.1+A9*2");
    model._set("A2", "=0.1+A10*2");
    model._set("B1", "=1234567890123445");
    model._set("B2", "=1234567890123445");
    assert_eq!(formula_count(&model, 0), 2);
}

#[test]
fn a_model_rebuilt_from_its_bytes_keeps_the_full_value() {
    let mut model = new_empty_model();
    model._set("A1", "=1234567890123435");
    model._set("A2", "=1234567890123445");
    model._set("A3", "=1.2345678901234567E+20");
    model._set("A4", "=1.2345678901234567E-20");
    let bytes = model.to_bytes();
    let mut model = Model::from_bytes(&bytes, "en").unwrap();
    model.evaluate();
    let value = |row| model.get_cell_value_by_index(0, row, 1).unwrap();
    assert_eq!(value(1), CellValue::Number(1234567890123435.0));
    assert_eq!(value(2), CellValue::Number(1234567890123445.0));
    assert_eq!(value(3), CellValue::Number(1.2345678901234567E+20));
    assert_eq!(value(4), CellValue::Number(1.2345678901234567E-20));
    // A new formula after the rebuild finds the right index.
    model._set("B1", "=1234567890123445");
    model.evaluate();
    assert_eq!(formula_count(&model, 0), 4);
    assert_eq!(
        model.get_cell_value_by_index(0, 1, 2).unwrap(),
        CellValue::Number(1234567890123445.0)
    );
}

#[test]
fn the_round_trip_text_reads_back_as_the_same_number() {
    // A number that the 15-digit text keeps has that text.
    assert_eq!(to_round_trip_str(0.1), "0.1");
    assert_eq!(to_round_trip_str(2.0), "2");
    assert_eq!(to_round_trip_str(1E+20), "1e20");
    assert_eq!(to_round_trip_str(1234567890123440.0), "1234567890123440");
    // Else the 17-digit text, which reads back.
    assert_eq!(to_round_trip_str(1234567890123445.0), "1234567890123445");
    assert_eq!(to_round_trip_str(0.1 + 0.2), "0.30000000000000004");
    for value in [
        1234567890123445.0,
        -1234567890123445.0,
        0.123456789012345678,
        1.23456789012345678E+20,
        1.2345678901234567E-20,
        1.7976931348623157E+308,
        5E-324,
    ] {
        assert_eq!(to_round_trip_str(value).parse::<f64>().unwrap(), value);
    }
}

#[test]
fn the_display_text_keeps_fifteen_digits() {
    let context = CellReferenceRC {
        sheet: "Sheet1".to_string(),
        row: 1,
        column: 1,
    };
    let mut parser = new_parser_english(vec!["Sheet1".to_string()], vec![], HashMap::new());
    let node = parser.parse("1234567890123445+{1234567890123445}", &context);
    assert_eq!(to_rc_format(&node), "1234567890123445+{1234567890123445}");
    assert_eq!(
        to_english_string(&node, &context),
        "1234567890123440+{1234567890123440}"
    );
}
