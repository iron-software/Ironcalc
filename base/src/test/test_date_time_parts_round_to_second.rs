#![allow(clippy::unwrap_used)]

// IronXL: YEAR, MONTH, DAY, WEEKDAY, HOUR, MINUTE and SECOND round a serial number to the nearest
// second before they take a part, as Excel 16.0 does (IronXL ADR 043). A rounded serial from 0 to
// below 1 is January 0, 1900 in the 1900 date system. A negative serial or a rounded serial after
// 31 December 9999 gives #NUM!. The expected values come from Excel 16.0 (1900 date system).

use crate::test::util::new_empty_model;

const FUNCTIONS: [&str; 7] = [
    "YEAR", "MONTH", "DAY", "WEEKDAY", "HOUR", "MINUTE", "SECOND",
];

const NUM: [&str; 7] = ["#NUM!"; 7];

/// Evaluates the 7 functions of each serial expression and compares the text of each result.
fn assert_parts(rows: &[(&str, [&str; 7])], date_1904: bool) {
    let mut model = new_empty_model();
    model.set_date_1904(date_1904);
    for (row, (serial, _)) in rows.iter().enumerate() {
        for (column, function) in FUNCTIONS.iter().enumerate() {
            let cell = format!("{}{}", (b'A' + column as u8) as char, row + 1);
            model._set(&cell, &format!("={function}({serial})"));
        }
    }
    model.evaluate();
    for (row, (serial, expected)) in rows.iter().enumerate() {
        let actual: Vec<String> = (0..FUNCTIONS.len())
            .map(|column| model._get_text(&format!("{}{}", (b'A' + column as u8) as char, row + 1)))
            .collect();
        assert_eq!(actual, expected.to_vec(), "{serial}");
    }
}

#[test]
fn a_serial_rounds_to_the_nearest_second() {
    assert_parts(
        &[
            ("43832+10/24", ["2020", "1", "2", "5", "10", "0", "0"]),
            ("43832.41666666666", ["2020", "1", "2", "5", "10", "0", "0"]),
            (
                "43831+(1/24)-0.4/86400",
                ["2020", "1", "1", "4", "1", "0", "0"],
            ),
            (
                "43832+(59+0.9994)/86400",
                ["2020", "1", "2", "5", "0", "1", "0"],
            ),
            // Just below and just above a half second.
            ("43832+0.4/86400", ["2020", "1", "2", "5", "0", "0", "0"]),
            ("43832+0.6/86400", ["2020", "1", "2", "5", "0", "0", "1"]),
            // In f64, 43832+0.5/86400 is a little below the half second.
            ("43832+0.5/86400", ["2020", "1", "2", "5", "0", "0", "0"]),
            ("0.5/86400", ["1900", "1", "0", "7", "0", "0", "1"]),
            ("1.5/86400", ["1900", "1", "0", "7", "0", "0", "2"]),
            ("43832+1/86400", ["2020", "1", "2", "5", "0", "0", "1"]),
            ("43832+1/24/60", ["2020", "1", "2", "5", "0", "1", "0"]),
        ],
        false,
    );
}

#[test]
fn a_serial_just_below_midnight_is_the_next_day() {
    assert_parts(
        &[
            ("43830.999999", ["2020", "1", "1", "4", "0", "0", "0"]),
            ("43832.9999999", ["2020", "1", "3", "6", "0", "0", "0"]),
            ("43830.99999", ["2019", "12", "31", "3", "23", "59", "59"]),
        ],
        false,
    );
}

#[test]
fn the_fictional_29_february_1900_is_a_date_part() {
    assert_parts(
        &[
            ("59.999999", ["1900", "2", "29", "4", "0", "0", "0"]),
            ("60", ["1900", "2", "29", "4", "0", "0", "0"]),
            ("60.999999", ["1900", "3", "1", "5", "0", "0", "0"]),
            (
                "\"2/29/1900 10:00\"",
                ["1900", "2", "29", "4", "10", "0", "0"],
            ),
        ],
        false,
    );
}

#[test]
fn the_upper_bound_is_31_december_9999() {
    assert_parts(
        &[
            (
                "2958465.999994",
                ["9999", "12", "31", "6", "23", "59", "59"],
            ),
            ("2958465.999995", NUM),
            ("2958466", NUM),
            ("1e15", NUM),
            ("-0.5", NUM),
            ("-0.0000001", NUM),
        ],
        false,
    );
}

#[test]
fn a_serial_below_1_is_january_0_1900() {
    assert_parts(
        &[
            ("0", ["1900", "1", "0", "7", "0", "0", "0"]),
            ("0.5", ["1900", "1", "0", "7", "12", "0", "0"]),
            ("0.999999", ["1900", "1", "1", "1", "0", "0", "0"]),
            ("TIME(10,0,0)", ["1900", "1", "0", "7", "10", "0", "0"]),
            ("\"10:00\"", ["1900", "1", "0", "7", "10", "0", "0"]),
            (
                "\"1/2/2020 10:00\"",
                ["2020", "1", "2", "5", "10", "0", "0"],
            ),
        ],
        false,
    );
}

#[test]
fn the_1904_date_system_rounds_to_the_nearest_second() {
    assert_parts(
        &[
            ("0", ["1904", "1", "1", "6", "0", "0", "0"]),
            ("0.5/86400", ["1904", "1", "1", "6", "0", "0", "1"]),
            ("0.999999", ["1904", "1", "2", "7", "0", "0", "0"]),
            (
                "2957003.999994",
                ["9999", "12", "31", "6", "23", "59", "59"],
            ),
            ("2957003.999995", NUM),
            ("2957004", NUM),
            ("-0.5", NUM),
        ],
        true,
    );
}

#[test]
fn other_date_functions_and_arrays_keep_their_rules() {
    let mut model = new_empty_model();
    model._set("A1", "=DATE(1900,1,0)");
    model._set("A2", "=SUM(DAY({0,60,60.999999}))");
    model._set("A3", "=WEEKDAY(0,2)");
    model._set("A4", "=WEEKDAY(0.999999,0)");
    model._set("A5", "=WEEKDAY(-1,0)");
    model.evaluate();
    assert_eq!(model._get_text("A1"), *"#NUM!");
    assert_eq!(model._get_text("A2"), *"30");
    assert_eq!(model._get_text("A3"), *"6");
    assert_eq!(model._get_text("A4"), *"#VALUE!");
    // The range error comes before the error of the return type.
    assert_eq!(model._get_text("A5"), *"#NUM!");
}
