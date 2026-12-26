#![allow(clippy::unwrap_used)]

//! IronXL: in a 1900 workbook, each reader of a date text reads a date from 1 January 1900 to
//! 31 December 9999, as Excel does. A date text before 1 January 1900 gives `#VALUE!`, and
//! 29 February 1900, the fictional day of Excel, is serial 60 in each date text form.

use crate::cell::CellValue;
use crate::test::util::new_empty_model;

/// Evaluates each formula in its own cell of one 1900 model, and compares the text of its result.
/// `B1` holds 0, `B2` the text `12/31/1899`, and `B3` holds 60.
fn assert_results(cases: &[(&str, &str)]) {
    let mut model = new_empty_model();
    model._set("B1", "0");
    model._set("B2", "'12/31/1899");
    model._set("B3", "60");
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
fn datevalue_of_a_date_text_before_1900_gives_value_error() {
    assert_results(&[
        ("=DATEVALUE(\"12/31/1899\")", "#VALUE!"),
        ("=DATEVALUE(\"1/1/1800\")", "#VALUE!"),
        ("=DATEVALUE(\"Dec 31, 1899\")", "#VALUE!"),
        ("=DATEVALUE(\"31-Dec-1899\")", "#VALUE!"),
        ("=DATEVALUE(\"1899-12-31\")", "#VALUE!"),
        ("=DATEVALUE(\"12/31/1899 12:00\")", "#VALUE!"),
        ("=DATEVALUE(\"31 Dec 1899\")", "#VALUE!"),
        // A month name and a year, without a day.
        ("=DATEVALUE(\"Dec-1899\")", "#VALUE!"),
        ("=YEAR(\"12/31/1899\")", "#VALUE!"),
    ]);
}

#[test]
fn cast_of_a_date_text_before_1900_gives_value_error() {
    assert_results(&[
        ("=VALUE(\"Dec 30, 1899\")", "#VALUE!"),
        ("=VALUE(\"12/31/1899\")", "#VALUE!"),
        ("=\"12/31/1899\"+0", "#VALUE!"),
        ("=VALUE(\"12/31/1899 12:00\")", "#VALUE!"),
        ("=SUM(VALUE({\"12/31/1899\"}))", "#VALUE!"),
        ("=\"1899-12-31\"+0", "#VALUE!"),
        ("=VALUE(\"31-Dec-1899\")", "#VALUE!"),
        // A month name and a year, without a day.
        ("=VALUE(\"Jan 1899\")", "#VALUE!"),
        // The criterion is not a date, so it does not match the number 0. It matches the text.
        ("=COUNTIF(B1,\"12/31/1899\")", "0"),
        ("=COUNTIF(B2,\"12/31/1899\")", "1"),
        ("=TEXT(\"12/31/1899\",\"0\")", "12/31/1899"),
    ]);
}

#[test]
fn february_29_1900_is_serial_60_in_each_date_text_form() {
    let mut cases = Vec::new();
    let texts = [
        "2/29/1900",
        "29-Feb-1900",
        "Feb 29, 1900",
        "29 Feb 1900",
        "1900-02-29",
    ];
    let formulas: Vec<[String; 3]> = texts
        .iter()
        .map(|text| {
            [
                format!("=DATEVALUE(\"{text}\")"),
                format!("=VALUE(\"{text}\")"),
                format!("=\"{text}\"+0"),
            ]
        })
        .collect();
    for formula in formulas.iter().flatten() {
        cases.push((formula.as_str(), "60"));
    }
    cases.push(("=VALUE(\"2/29/1900 12:00\")", "60.5"));
    cases.push(("=COUNTIF(B3,\"Feb 29, 1900\")", "1"));
    cases.push(("=COUNTIF(B3,\"2/29/1900\")", "1"));
    assert_results(&cases);
}

#[test]
fn dates_near_the_bounds_and_the_date_functions_keep_their_results() {
    assert_results(&[
        ("=DATEVALUE(\"1/1/1900\")", "1"),
        ("=VALUE(\"1/1/1900\")", "1"),
        ("=DATEVALUE(\"Jan 1, 1900\")", "1"),
        ("=VALUE(\"Jan 1, 1900\")", "1"),
        ("=DATEVALUE(\"2/28/1900\")", "59"),
        ("=VALUE(\"2/28/1900\")", "59"),
        ("=DATEVALUE(\"3/1/1900\")", "61"),
        ("=VALUE(\"3/1/1900\")", "61"),
        ("=VALUE(\"Jan 1900\")", "1"),
        ("=VALUE(\"Feb 1900\")", "32"),
        ("=DATEVALUE(\"12/31/9999\")", "2958465"),
        ("=VALUE(\"12/31/9999\")", "2958465"),
        ("=DATEVALUE(\"Feb 29, 1901\")", "#VALUE!"),
        ("=VALUE(\"Feb 29, 1901\")", "#VALUE!"),
        ("=DATEVALUE(\"2/30/1900\")", "#VALUE!"),
        ("=VALUE(\"2/30/1900\")", "#VALUE!"),
        ("=DATEVALUE(\"Jan 1, 100\")", "#VALUE!"),
        ("=VALUE(\"Jan 1, 100\")", "#VALUE!"),
        ("=DATE(1900,2,29)", "3/1/1900"),
        ("=TEXT(DATE(1900,2,29),\"0\")", "61"),
        ("=EOMONTH(1,-1)", "0"),
    ]);
}

#[test]
fn date_text_in_a_1904_workbook_keeps_its_results() {
    let mut model = new_empty_model();
    model.set_date_1904(true);
    let cases = [
        ("=DATEVALUE(\"1903-12-31\")", "#VALUE!"),
        ("=VALUE(\"1903-12-31\")", "#VALUE!"),
        ("=DATEVALUE(\"2/29/1900\")", "#VALUE!"),
        ("=VALUE(\"2/29/1900\")", "#VALUE!"),
        ("=DATEVALUE(\"Feb 29, 1900\")", "#VALUE!"),
        ("=VALUE(\"Feb 29, 1900\")", "#VALUE!"),
        ("=DATEVALUE(\"1/1/1904\")", "0"),
        ("=VALUE(\"1/1/1904\")", "0"),
    ];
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
fn typed_date_text_before_1900_stays_text() {
    let mut model = new_empty_model();
    model._set("A1", "12/31/1899");
    model.evaluate();
    assert_eq!(
        model.get_cell_value_by_ref("Sheet1!A1"),
        Ok(CellValue::String("12/31/1899".to_string()))
    );
}
