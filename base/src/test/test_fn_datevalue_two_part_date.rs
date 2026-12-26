#![allow(clippy::unwrap_used)]
// A test helper fails the test with a clear message when a cell is not a number.
#![allow(clippy::panic)]

// IronXL: DATEVALUE reads a date text of two parts with a month name, as Excel (en-US) does and as
// VALUE reads it. A day without a year is in the year of the clock, as TODAY reads it.

use crate::cell::CellValue;
use crate::mock_time;
use crate::model::Model;
use crate::test::util::new_empty_model;

// 2022-11-08T11:13:28.578Z, the clock of the tests.
const TIMESTAMP_2022: i64 = 1_667_906_008_578;
// 2024-01-02T03:04:05.678Z.
const TIMESTAMP_2024: i64 = 1_704_164_645_678;

fn number(model: &Model, cell: &str) -> f64 {
    match model
        .get_cell_value_by_ref(&format!("Sheet1!{cell}"))
        .unwrap()
    {
        CellValue::Number(f) => f,
        other => panic!("{cell} is not a number: {other:?}"),
    }
}

fn model_at(timestamp: i64) -> Model<'static> {
    mock_time::set_mock_time(timestamp);
    new_empty_model()
}

// Puts DATEVALUE of each text in column A and VALUE of the same text in column B.
fn set_datevalue_and_value(model: &mut Model, texts: &[&str]) {
    for (row, text) in texts.iter().enumerate() {
        model._set(&format!("A{}", row + 1), &format!("=DATEVALUE(\"{text}\")"));
        model._set(&format!("B{}", row + 1), &format!("=VALUE(\"{text}\")"));
    }
}

#[test]
fn datevalue_of_a_month_name_and_a_year_is_the_first_day_of_the_month() {
    let mut model = model_at(TIMESTAMP_2022);
    let texts = [
        "Jan 2020",
        "Jan-2020",
        "Jan/2020",
        "January 2020",
        "jan 2020",
        "JANUARY 2020",
        " Jan 2020 ",
        "Jan   2020",
    ];
    set_datevalue_and_value(&mut model, &texts);
    model.evaluate();
    for (row, text) in texts.iter().enumerate() {
        assert_eq!(number(&model, &format!("A{}", row + 1)), 43831.0, "{text}");
        assert_eq!(number(&model, &format!("B{}", row + 1)), 43831.0, "{text}");
    }
}

#[test]
fn datevalue_of_a_month_name_and_a_year_in_a_1904_workbook() {
    let mut model = model_at(TIMESTAMP_2022);
    model.set_date_1904(true);
    model._set("A1", "=DATEVALUE(\"Jan 2020\")");
    model._set("A2", "=DATEVALUE(\"2-Jan\")");
    model.evaluate();
    assert_eq!(number(&model, "A1"), 42369.0);
    assert_eq!(number(&model, "A2"), 43101.0);
}

#[test]
fn datevalue_of_a_day_and_a_month_name_is_that_day_in_the_year_of_the_clock() {
    let mut model = model_at(TIMESTAMP_2022);
    let texts = [
        "2-Jan",
        "2 Jan",
        "2/Jan",
        "02-Jan",
        "2-January",
        "Jan 2",
        "Jan-2",
        "Jan/2",
        " 2-Jan ",
    ];
    set_datevalue_and_value(&mut model, &texts);
    for row in 1..=texts.len() {
        model._set(
            &format!("C{row}"),
            &format!("=A{row}=DATE(YEAR(TODAY()),1,2)"),
        );
    }
    model.evaluate();
    for (row, text) in texts.iter().enumerate() {
        let row = row + 1;
        assert_eq!(number(&model, &format!("A{row}")), 44563.0, "{text}");
        assert_eq!(number(&model, &format!("B{row}")), 44563.0, "{text}");
        assert_eq!(model._get_text(&format!("C{row}")), "TRUE", "{text}");
    }
}

#[test]
fn the_year_of_a_datevalue_day_and_month_name_follows_the_clock() {
    let mut model = model_at(TIMESTAMP_2024);
    model._set("A1", "=DATEVALUE(\"2-Jan\")");
    model._set("A2", "=DATEVALUE(\"Feb 29\")");
    model.evaluate();
    assert_eq!(number(&model, "A1"), 45293.0);
    // 2024 is a leap year, so 29 February is a day of the year of the clock.
    assert_eq!(number(&model, "A2"), 45351.0);
}

#[test]
fn datevalue_of_a_month_name_and_a_number_that_is_not_a_day_is_a_two_digit_year() {
    let mut model = model_at(TIMESTAMP_2022);
    let texts = ["Jan-32", "Feb 30", "Feb 29", "Jan 15"];
    set_datevalue_and_value(&mut model, &texts);
    model.evaluate();
    let expected = [11689.0, 10990.0, 47150.0, 44576.0];
    for (row, (text, serial)) in texts.iter().zip(expected).enumerate() {
        assert_eq!(number(&model, &format!("A{}", row + 1)), serial, "{text}");
        assert_eq!(number(&model, &format!("B{}", row + 1)), serial, "{text}");
    }
}

#[test]
fn datevalue_of_a_two_part_date_text_with_an_invalid_part_is_a_value_error() {
    let mut model = model_at(TIMESTAMP_2022);
    let texts = [
        "Foo 2020",
        "2-Foo",
        "Jan 20200",
        "Jan 2020x",
        "0-Jan",
        "32-Jan",
        "Jan",
        "Jan-2020-",
        "Jan 1899",
        "Jan.2020",
        "Jan 123",
        "Jan 2020 12:00",
        "2-Jan 12:00",
        "1/2",
    ];
    for (row, text) in texts.iter().enumerate() {
        model._set(&format!("A{}", row + 1), &format!("=DATEVALUE(\"{text}\")"));
    }
    model.evaluate();
    for (row, text) in texts.iter().enumerate() {
        assert_eq!(
            model._get_text(&format!("A{}", row + 1)),
            "#VALUE!",
            "{text}"
        );
    }
}

#[test]
fn datevalue_of_earlier_texts_and_other_arguments_keeps_its_results() {
    let mut model = model_at(TIMESTAMP_2022);
    model._set("A1", "=DATEVALUE(\"1/2/2020\")");
    model._set("A2", "=DATEVALUE(\"2020-01-02\")");
    model._set("A3", "=DATEVALUE(\"2-Jan-2020\")");
    model._set("A4", "=DATEVALUE(\"Jan 2, 2020\")");
    model._set("A5", "=DATEVALUE(\" 1/2/2020 \")");
    model._set("A6", "=DATEVALUE(\"1/2/2020 12:00\")");
    model._set("A7", "=DATEVALUE(\"Jan 2, 2020 12:00\")");
    model._set("A8", "=DATEVALUE(\"Jan 32, 2020\")");
    model._set("A9", "=DATEVALUE(43832.7)");
    model._set("A10", "=DATEVALUE(TRUE)");
    model._set("A11", "=DATEVALUE(Z1)");
    model._set("A12", "=DATEVALUE(1/0)");
    model.evaluate();
    for row in 1..=6 {
        assert_eq!(number(&model, &format!("A{row}")), 43832.0, "A{row}");
    }
    assert_eq!(model._get_text("A7"), "#VALUE!");
    assert_eq!(model._get_text("A8"), "#VALUE!");
    assert_eq!(number(&model, "A9"), 43832.0);
    assert_eq!(number(&model, "A10"), 1.0);
    assert_eq!(number(&model, "A11"), 0.0);
    assert_eq!(model._get_text("A12"), "#DIV/0!");
}
