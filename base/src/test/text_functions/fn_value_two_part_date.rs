#![allow(clippy::unwrap_used)]
// A test helper fails the test with a clear message when a cell is not a number.
#![allow(clippy::panic)]

// IronXL: VALUE and the text-to-number cast read a date text of two parts with a month name, as
// Excel (en-US) does. A day without a year is in the year of the clock, as TODAY reads it.

use crate::cell::CellValue;
use crate::mock_time;
use crate::model::Model;
use crate::test::util::new_empty_model;

// 2022-11-08T11:13:28.578Z, the clock of the tests.
const TIMESTAMP_2022: i64 = 1_667_906_008_578;
// 2023-12-31T23:30:00Z.
const TIMESTAMP_2023_END: i64 = 1_704_065_400_000;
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

#[test]
fn value_of_a_month_name_and_a_year_is_the_first_day_of_the_month() {
    let mut model = model_at(TIMESTAMP_2022);
    let texts = [
        "Jan 2020",
        "Jan-2020",
        "Jan/2020",
        "January 2020",
        "jan 2020",
        " Jan 2020 ",
    ];
    for (row, text) in texts.iter().enumerate() {
        model._set(&format!("A{}", row + 1), &format!("=VALUE(\"{text}\")"));
    }
    model._set("B1", "=\"Jan 2020\"+0");
    model.evaluate();
    for row in 1..=texts.len() {
        assert_eq!(number(&model, &format!("A{row}")), 43831.0, "A{row}");
    }
    assert_eq!(number(&model, "B1"), 43831.0);
}

#[test]
fn value_of_a_month_name_and_a_year_in_a_1904_workbook() {
    let mut model = model_at(TIMESTAMP_2022);
    model.set_date_1904(true);
    model._set("A1", "=VALUE(\"Jan 2020\")");
    model.evaluate();
    assert_eq!(number(&model, "A1"), 42369.0);
}

#[test]
fn value_of_a_day_and_a_month_name_is_that_day_in_the_year_of_the_clock() {
    let mut model = model_at(TIMESTAMP_2022);
    let texts = [
        "2-Jan",
        "2 Jan",
        "2/Jan",
        "02-Jan",
        "2-January",
        "Jan 2",
        "Jan-2",
    ];
    for (row, text) in texts.iter().enumerate() {
        model._set(&format!("A{}", row + 1), &format!("=VALUE(\"{text}\")"));
        model._set(
            &format!("B{}", row + 1),
            &format!("=VALUE(\"{text}\")=DATE(YEAR(TODAY()),1,2)"),
        );
    }
    model.evaluate();
    for row in 1..=texts.len() {
        assert_eq!(number(&model, &format!("A{row}")), 44563.0, "A{row}");
        assert_eq!(model._get_text(&format!("B{row}")), "TRUE", "B{row}");
    }
}

#[test]
fn the_year_of_a_day_and_a_month_name_follows_the_clock() {
    let mut model = model_at(TIMESTAMP_2024);
    model._set("A1", "=VALUE(\"2-Jan\")");
    model.evaluate();
    assert_eq!(number(&model, "A1"), 45293.0);

    // 2023-12-31T23:30Z is still 2023 in UTC, the time zone of the model.
    let mut model = model_at(TIMESTAMP_2023_END);
    model._set("A1", "=VALUE(\"2-Jan\")");
    model._set("A2", "=YEAR(TODAY())");
    model.evaluate();
    assert_eq!(number(&model, "A1"), 44928.0);
    assert_eq!(number(&model, "A2"), 2023.0);
}

#[test]
fn value_of_a_month_name_and_a_number_that_is_not_a_day_is_a_two_digit_year() {
    let mut model = model_at(TIMESTAMP_2022);
    model._set("A1", "=VALUE(\"Jan-32\")");
    model._set("A2", "=VALUE(\"Feb 30\")");
    model._set("A3", "=VALUE(\"Jan 15\")");
    model.evaluate();
    assert_eq!(number(&model, "A1"), 11689.0);
    assert_eq!(number(&model, "A2"), 10990.0);
    assert_eq!(number(&model, "A3"), 44576.0);
}

#[test]
fn every_reader_of_the_text_to_number_parse_reads_a_two_part_date() {
    let mut model = model_at(TIMESTAMP_2022);
    model._set("A1", "43831");
    model._set("A2", "44563");
    model._set("B1", "=SUM(VALUE({\"Jan 2020\"}))");
    model._set("B2", "=COUNTIF(A1,\"Jan 2020\")");
    model._set("B3", "=TEXT(\"Jan 2020\",\"yyyy-mm-dd\")");
    model._set("B4", "=VALUE(\"Jan 2020 12:00\")");
    model._set("B5", "=VALUE(\"2-Jan 12:00\")");
    model._set("B6", "=COUNTIF(A1:A2,\">=2-Jan\")");
    model._set("B7", "=COUNTIFS(A1:A2,\"<Feb 2020\")");
    model._set("B8", "=SUMIF(A1:A2,\"2-Jan\")");
    model._set("B9", "=SUM(\"Jan 2020\",1)");
    model._set("D1", "Date");
    model._set("D2", "=A1");
    model._set("D3", "=A2");
    model._set("E1", "Date");
    model._set("E2", "=\">Jan 2020\"");
    model._set("B10", "=DCOUNT(D1:D3,\"Date\",E1:E2)");
    model.evaluate();
    assert_eq!(number(&model, "B1"), 43831.0);
    assert_eq!(number(&model, "B2"), 1.0);
    assert_eq!(model._get_text("B3"), "2020-01-01");
    assert_eq!(number(&model, "B4"), 43831.5);
    assert_eq!(number(&model, "B5"), 44563.5);
    assert_eq!(number(&model, "B6"), 1.0);
    assert_eq!(number(&model, "B7"), 1.0);
    assert_eq!(number(&model, "B8"), 44563.0);
    assert_eq!(number(&model, "B9"), 43832.0);
    assert_eq!(number(&model, "B10"), 1.0);
}

#[test]
fn value_of_a_two_part_date_text_with_an_invalid_part_is_a_value_error() {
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
    ];
    for (row, text) in texts.iter().enumerate() {
        model._set(&format!("A{}", row + 1), &format!("=VALUE(\"{text}\")"));
    }
    model.evaluate();
    for row in 1..=texts.len() {
        assert_eq!(model._get_text(&format!("A{row}")), "#VALUE!", "A{row}");
    }
}

#[test]
fn earlier_date_and_time_texts_keep_their_numbers() {
    let mut model = model_at(TIMESTAMP_2022);
    model._set("A1", "=VALUE(\"2-Jan-2020\")");
    model._set("A2", "=VALUE(\"Jan 2, 2020\")");
    model._set("A3", "=VALUE(\"1/2/2020\")");
    model._set("A4", "=VALUE(\"12:00\")");
    model._set("A5", "=VALUE(\"1/2\")");
    model._set("A6", "=VALUE(\"1.5\")");
    model.evaluate();
    assert_eq!(number(&model, "A1"), 43832.0);
    assert_eq!(number(&model, "A2"), 43832.0);
    assert_eq!(number(&model, "A3"), 43832.0);
    assert_eq!(number(&model, "A4"), 0.5);
    assert_eq!(number(&model, "A5"), 44563.0);
    assert_eq!(number(&model, "A6"), 1.5);
}

// The public criterion reads a date text without a year in the year that its caller gives.
#[test]
fn the_public_criterion_reads_a_two_part_date_in_the_given_year() {
    use crate::criteria::{CriteriaValue, Criterion};
    use crate::formatter::dates::DateSystem;
    use crate::locale::get_locale;
    let en = get_locale("en").unwrap();
    let month = Criterion::new("Jan 2020", en, DateSystem::Date1900, None);
    assert!(month.matches(&CriteriaValue::Number(43831.0)));
    assert!(!month.matches(&CriteriaValue::Text("Jan 2020x")));
    let day = Criterion::new(">=2-Jan", en, DateSystem::Date1900, Some(2024));
    assert!(day.matches(&CriteriaValue::Number(45293.0)));
    assert!(!day.matches(&CriteriaValue::Number(45292.0)));
    let day_1904 = Criterion::new("2-Jan", en, DateSystem::Date1904, Some(2024));
    assert!(day_1904.matches(&CriteriaValue::Number(43831.0)));
    // Without a year, a day and a month name compares as text.
    let text = Criterion::new("2-Jan", en, DateSystem::Date1900, None);
    assert!(text.matches(&CriteriaValue::Text("2-jan")));
    assert!(!text.matches(&CriteriaValue::Number(44563.0)));
}
