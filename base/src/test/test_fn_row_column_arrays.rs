#![allow(clippy::unwrap_used)]

//! IronXL: `ROW` and `COLUMN` of a range of more than one row or column give an array, as in
//! Excel 16.0: one row number for each row (a column), and one column number for each column (a
//! row). A function that reads an array reads each element, and a cell formula spills the array.
//! No argument, one cell, and a range of one row or column keep one number.

use std::collections::HashMap;

use crate::expressions::parser::static_analysis::{run_static_analysis_on_node, StaticResult};
use crate::expressions::parser::{new_parser_english, Node};
use crate::expressions::types::CellReferenceRC;
use crate::model::Model;
use crate::test::util::new_empty_model;

/// A model with 1 in `Sheet1!B1:B5`.
fn model<'a>() -> Model<'a> {
    let mut model = new_empty_model();
    for row in 1..=5 {
        model._set(&format!("B{row}"), "1");
    }
    model
}

/// Checks that each formula gives its expected text in `H7`, each in a new model.
fn assert_results(cases: &[(&str, &str)]) {
    for (formula, expected) in cases {
        let mut model = model();
        model._set("H7", formula);
        model.evaluate();
        assert_eq!(model._get_text("H7"), *expected, "{formula}");
    }
}

/// The static result of a formula, parsed in `Sheet1!H7`.
fn static_result(formula: &str) -> StaticResult {
    let mut parser = new_parser_english(vec!["Sheet1".to_string()], vec![], HashMap::new());
    let cell = CellReferenceRC {
        sheet: "Sheet1".to_string(),
        row: 7,
        column: 8,
    };
    let node: Node = parser.parse(formula.trim_start_matches('='), &cell);
    run_static_analysis_on_node(&node)
}

#[test]
fn row_of_a_column_range_gives_each_row() {
    assert_results(&[
        ("=SUMPRODUCT(ROW(B1:B5))", "15"),
        ("=SUM(ROW(B1:B5))", "15"),
        ("=COUNT(ROW(B1:B5))", "5"),
        ("=MAX(ROW(B1:B5))", "5"),
        ("=SUM((ROW(B1:B5)>2)*1)", "3"),
        ("=COUNT(ROW(B1:B5)*{1,1})", "10"),
        ("=INDEX(ROW(B3:B7),2)", "4"),
        ("=ROWS(ROW(B3:B7))", "5"),
        ("=COLUMNS(ROW(B3:B7))", "1"),
    ]);
}

#[test]
fn column_of_a_row_range_gives_each_column() {
    assert_results(&[
        ("=SUMPRODUCT(COLUMN(B1:F1))", "20"),
        ("=SUM(COLUMN(B1:F1))", "20"),
        ("=INDEX(COLUMN(B1:F1),1,3)", "4"),
        ("=ROWS(COLUMN(B1:F1))", "1"),
        ("=COLUMNS(COLUMN(B1:F1))", "5"),
    ]);
}

#[test]
fn row_and_column_of_a_two_dimensional_range_give_one_vector() {
    assert_results(&[
        ("=SUM(ROW(B2:D4))", "9"),
        ("=SUM(COLUMN(B2:D4))", "9"),
        ("=COLUMNS(ROW(B2:D4))", "1"),
        ("=ROWS(COLUMN(B2:D4))", "1"),
        // A range of one row gives one row number, and a range of one column one column number.
        ("=ROW(B2:D2)", "2"),
        ("=COLUMN(C2:C9)", "3"),
    ]);
}

#[test]
fn row_of_a_whole_column_and_column_of_a_whole_row() {
    assert_results(&[
        ("=SUM(ROW(A:A)*0)+1", "1"),
        ("=COUNT(ROW(A:A))", "1048576"),
        ("=MAX(COLUMN(1:1))", "16384"),
    ]);
}

#[test]
fn row_of_a_range_on_a_sheet_and_from_offset() {
    let mut model = model();
    model.new_sheet();
    model._set("Sheet2!H7", "=SUMPRODUCT(ROW(Sheet1!C2:C4))");
    model._set("H7", "=SUMPRODUCT(ROW(Sheet1!C2:C4))");
    model._set("H8", "=SUM(ROW(OFFSET(A1,1,0,3,1)))");
    model._set("H9", "=SUM(COLUMN(OFFSET(A1,0,1,1,3)))");
    model.evaluate();
    assert_eq!(model._get_text("Sheet2!H7"), "9");
    assert_eq!(model._get_text("H7"), "9");
    assert_eq!(model._get_text("H8"), "9");
    assert_eq!(model._get_text("H9"), "9");
}

#[test]
fn a_cell_formula_spills_the_rows_and_the_columns() {
    let mut model = model();
    model._set("J1", "=ROW(B2:B4)+0");
    model._set("K1", "=COLUMN(B1:D1)&\"\"");
    model._set("J6", "=ROW(OFFSET(A1,1,0,3,1))");
    model.evaluate();
    assert_eq!(model._get_text("J1"), "2");
    assert_eq!(model._get_text("J2"), "3");
    assert_eq!(model._get_text("J3"), "4");
    assert_eq!(model._get_text("J4"), "");
    assert_eq!(model._get_text("K1"), "2");
    assert_eq!(model._get_text("L1"), "3");
    assert_eq!(model._get_text("M1"), "4");
    assert_eq!(model._get_text("N1"), "");
    assert_eq!(model._get_text("J6"), "2");
    assert_eq!(model._get_text("J7"), "3");
    assert_eq!(model._get_text("J8"), "4");
}

#[test]
fn one_cell_and_no_argument_keep_one_number() {
    assert_results(&[
        ("=ROWS(B1:B5)", "5"),
        ("=ROW()", "7"),
        ("=COLUMN()", "8"),
        ("=ROW(B3)", "3"),
        ("=COLUMN(C1)", "3"),
        ("=ROW(B3:B3)", "3"),
        ("=COLUMN(C1:C1)", "3"),
        ("=ROW(B1,B2)", "#ERROR!"),
    ]);
    // A formula of one cell gives the first row of the range in its cell.
    let mut model = model();
    model._set("H7", "=ROW(B2:B4)");
    model.evaluate();
    assert_eq!(model._get_text("H7"), "2");
}

#[test]
fn the_static_shape_of_row_and_column() {
    assert_eq!(static_result("=ROW(B1:B5)"), StaticResult::Array(5, 1));
    assert_eq!(static_result("=ROW($B$5:$B$1)"), StaticResult::Array(5, 1));
    assert_eq!(static_result("=COLUMN(B1:F1)"), StaticResult::Array(1, 5));
    assert_eq!(static_result("=ROW(B2:D4)"), StaticResult::Array(3, 1));
    assert_eq!(static_result("=COLUMN(B2:D4)"), StaticResult::Array(1, 3));
    assert_eq!(static_result("=ROW(B2:D2)"), StaticResult::Scalar);
    assert_eq!(static_result("=COLUMN(B2:B9)"), StaticResult::Scalar);
    assert_eq!(static_result("=ROW()"), StaticResult::Scalar);
    assert_eq!(static_result("=COLUMN(C1)"), StaticResult::Scalar);
    assert_eq!(static_result("=ROW(B1,B2)"), StaticResult::Scalar);
    assert_eq!(static_result("=ROW(B$1:B5)"), StaticResult::Unknown);
    assert_eq!(static_result("=COLUMN($B1:D1)"), StaticResult::Unknown);
    assert_eq!(
        static_result("=ROW(OFFSET(A1,1,0,3,1))"),
        StaticResult::Unknown
    );
    assert_eq!(static_result("=SUM(ROW(B1:B5))"), StaticResult::Scalar);
}
