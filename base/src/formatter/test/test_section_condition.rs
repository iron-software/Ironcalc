#![allow(clippy::unwrap_used)]

use crate::{
    formatter::{
        dates::DateSystem,
        format::{format_number, format_text_number},
    },
    locale::{get_locale, Locale},
};

fn get_default_locale() -> &'static Locale {
    get_locale("en").unwrap()
}

// IronXL: each case is a value, a code, and the text that Excel shows. `TEXT` and the cell format
// give the same text.
fn assert_texts(cases: &[(f64, &str, &str)]) {
    let locale = get_default_locale();
    for &(value, code, expected) in cases {
        let text = format_text_number(value, code, locale, DateSystem::default());
        assert_eq!(text.text, expected, "TEXT of {value} with {code}");
        assert_eq!(text.error, None, "TEXT of {value} with {code}");
        let cell = format_number(value, code, locale);
        assert_eq!(cell.text, expected, "{value} with {code}");
        assert_eq!(cell.error, None, "{value} with {code}");
    }
}

#[test]
fn a_condition_picks_the_number_section() {
    assert_texts(&[
        (5.0, r#"[<0]"n"0;0"#, "5"),
        (-5.0, r#"[<0]"n"0;0"#, "n5"),
        (5.0, r#"[>3]"big"0;"small"0"#, "big5"),
        (2.0, r#"[>3]"big"0;"small"0"#, "small2"),
        // The second section follows a `>` condition with a limit above zero, so it keeps the
        // sign, as Excel 16.0 shows -6 with `[>5]0;0` as `-6`.
        (-5.0, r#"[>3]"big"0;"small"0"#, "-small5"),
        (5.0, r#"[>=1000]0.0,"K";0"#, "5"),
        (1500.0, r#"[>=1000]0.0,"K";0"#, "1.5K"),
        (-5.0, r#"[>=0]0;[<0]"n"0"#, "n5"),
        (5.0, r#"[Red][<0]"n"0;0"#, "5"),
        (3.0, "[=3]0.0;0", "3.0"),
        (3.0, "[<=3]0.0;0", "3.0"),
        (4.0, "[<=3]0.0;0", "4"),
    ]);
}

#[test]
fn a_condition_picks_the_third_section_when_no_condition_holds() {
    assert_texts(&[
        (50.0, r#"[>100]"big"0;[<10]"small"0;"mid"0"#, "mid50"),
        (500.0, r#"[>100]"big"0;[<10]"small"0;"mid"0"#, "big500"),
        (5.0, r#"[>100]"big"0;[<10]"small"0;"mid"0"#, "small5"),
        // `[<10]` holds for values of zero or above too, so its section keeps the sign, as Excel
        // 16.0 shows -6 with `[>5]0;[<1]0` as `-6`.
        (-5.0, r#"[>100]"big"0;[<10]"small"0;"mid"0"#, "-small5"),
        (-50.0, r#"[>100]"big"0;[<-100]"small"0;"mid"0"#, "-mid50"),
    ]);
}

#[test]
fn a_condition_picks_a_general_section_and_shows_the_absolute_value() {
    assert_texts(&[
        (5.0, r#"[<0]"n"General;General"#, "5"),
        (-5.0, r#"[<0]"n"General;General"#, "n5"),
        (2.5, r#"[<0]"n"General;General"#, "2.5"),
    ]);
}

// IronXL: the rows of the review of this pull request, from Excel 16.0. In a code with a condition,
// the first and the second section show the absolute value, also with one section, and the third
// section shows the value with its sign.
#[test]
fn a_code_with_a_condition_shows_the_sign_as_excel_does() {
    assert_texts(&[
        (5.0, r#"[<0]"n"0;0"#, "5"),
        (-5.0, r#"[<0]"n"0;0"#, "n5"),
        (-5.0, r#"[<0]"neg";"pos""#, "neg"),
        (5.0, r#"[<0]"neg";"pos""#, "pos"),
        (5.0, r#"[=5]"five";0"#, "five"),
        (-3.0, r#"[<-2]"lo";[>2]"hi";0"#, "lo"),
        (3.0, r#"[<-2]"lo";[>2]"hi";0"#, "hi"),
        (0.0, r#"[<-2]"lo";[>2]"hi";0"#, "0"),
        (-1.0, r#"[<-2]"lo";[>2]"hi";0"#, "-1"),
        (-5.0, "[<0]0;0", "5"),
        (-5.0, "[>=0]0;0", "5"),
        (-5.0, "[<-10]0;0", "5"),
        (-5.0, "[>0]0;0", "5"),
        (-5.0, "[Red][<0]0;0", "5"),
        (-5.0, r#"[<0]"neg"0"#, "neg5"),
        (-5.0, "[<0]0", "5"),
        (50.0, "[>10]0.0;0", "50.0"),
    ]);
}

#[test]
fn a_condition_picks_a_date_section() {
    assert_texts(&[
        (0.5, "[<1]h:mm;m/d/yyyy", "12:00"),
        (2.0, "[<1]h:mm;m/d/yyyy", "1/2/1900"),
    ]);
}

#[test]
fn no_section_for_the_value_gives_an_error() {
    let locale = get_default_locale();
    for formatted in [
        format_text_number(2.0, "[>3]0;[>10]0", locale, DateSystem::default()),
        format_number(2.0, "[>3]0;[>10]0", locale),
    ] {
        assert_eq!(formatted.text, "#VALUE!");
        assert!(formatted.error.is_some());
    }
}

#[test]
fn the_only_section_without_a_digit_placeholder_shows_the_sign() {
    assert_texts(&[
        (-1.0, r#""Yes""#, "-Yes"),
        (1.0, r#""Yes""#, "Yes"),
        (-1.0, r#"[$€]"x""#, "-€x"),
        (-1.0, r#""Yes";"No""#, "No"),
        // A section that a condition picks is not the only section, as the IronXL display text
        // reads it.
        (-5.0, r#"[<0]"neg";"pos""#, "neg"),
        // `@` shows the General text with its sign.
        (-1.0, "@", "-1"),
    ]);
}

#[test]
fn a_code_without_a_condition_keeps_its_text() {
    assert_texts(&[
        (5.0, "0;0", "5"),
        (-5.0, r#"0;"m"0"#, "m5"),
        (-5.0, r#""n"0"#, "-n5"),
        (0.0, r#"0;0;"z""#, "z"),
        (0.0, "0;0", "0"),
        (-0.0, "0;0;0.0", "0.0"),
    ]);
}

// IronXL: the Excel 16.0 facts of `<>`. A section that `<>` picks shows the value with its sign,
// so -3 with `[=5]"five";[<>5]0` gives `-3`. A section that another condition picks keeps the
// absolute value.
#[test]
fn a_not_equal_condition_picks_the_section_and_keeps_the_sign() {
    assert_texts(&[
        (6.0, r#"[=5]"five";[<>5]0"#, "6"),
        (5.0, r#"[=5]"five";[<>5]0"#, "five"),
        (-3.0, r#"[=5]"five";[<>5]0"#, "-3"),
        (5.0, r#"[<>5]0;"other""#, "other"),
        (7.0, r#"[<>5]0;"other""#, "7"),
        (-7.0, r#"[<>5]0;"other""#, "-7"),
        (-3.0, "[<>5]0", "-3"),
        (-5.0, "[<0]0;0", "5"),
        (-5.0, r#"[>=0]0;[<0]"n"0"#, "n5"),
        // The second section follows an `=` condition, so it keeps the sign, as Excel 16.0 shows
        // -6 with `[=0]"z";0` as `-6`.
        (-3.0, r#"[=5]"five";0"#, "-3"),
    ]);
}

// IronXL: the Excel 16.0 facts of a code with one number section whose condition does not hold.
// The code shows the General text of the value with its sign, for every comparator, `<>` too.
#[test]
fn one_section_whose_condition_does_not_hold_shows_the_general_text() {
    assert_texts(&[
        (5.0, r#"[<>5]"x"0"#, "5"),
        (5.0, "[<>5]#,##0.00", "5"),
        (2.0, r#"[>3]"x"0"#, "2"),
        (2.0, "[>3]#,##0.00", "2"),
        (-2.0, r#"[>3]"x"0"#, "-2"),
        (4.0, r#"[<3]"x"0"#, "4"),
        (2.5, "[=3]0.0", "2.5"),
        (-2.5, "[>=3]0.0", "-2.5"),
        (0.0, "[<=-1]0.0", "0"),
        (1234.5, "[<0]#,##0", "1234.5"),
        // A condition that holds keeps its section.
        (5.0, r#"[>3]"x"0"#, "x5"),
        (2.0, r#"[<3]"x"0"#, "x2"),
    ]);
}

// IronXL: the Excel 16.0 rows of `<>` codes for 6, 5, -3, 0, -1, and 1234.5.
#[test]
fn not_equal_codes_show_the_excel_text_for_each_value() {
    let values = [6.0, 5.0, -3.0, 0.0, -1.0, 1234.5];
    let rows: [(&str, [&str; 6]); 9] = [
        (
            r#"[=5]"five";[<>5]0"#,
            ["6", "five", "-3", "0", "-1", "1235"],
        ),
        ("[<>5]0", ["6", "5", "-3", "0", "-1", "1235"]),
        ("[<>5]0;0", ["6", "5", "-3", "0", "-1", "1235"]),
        (r#"[<>5]0;"neg""#, ["6", "neg", "-3", "0", "-1", "1235"]),
        (
            r#"[<>0]0.0;"zero""#,
            ["6.0", "5.0", "-3.0", "zero", "-1.0", "1234.5"],
        ),
        (r#"[<>-1]0;[=-1]"m""#, ["6", "5", "-3", "0", "m", "1235"]),
        (
            r#"[=5]"five";[<>5]0;"z""#,
            ["6", "five", "-3", "0", "-1", "1235"],
        ),
        (r#"[<>5]0;[=5]"f""#, ["6", "f", "-3", "0", "-1", "1235"]),
        (
            "[<>5]#,##0.00",
            ["6.00", "5", "-3.00", "0.00", "-1.00", "1,234.50"],
        ),
    ];
    for (code, texts) in rows {
        let cases: Vec<(f64, &str, &str)> = values
            .iter()
            .zip(texts)
            .map(|(&value, text)| (value, code, text))
            .collect();
        assert_texts(&cases);
    }
    assert_texts(&[
        (6.0, r#"[<>5]"x"0"#, "x6"),
        (-3.0, r#"[<>5]"x"0"#, "-x3"),
        (0.0, r#"[<>5]"x"0"#, "x0"),
        (-1.0, r#"[<>5]"x"0"#, "-x1"),
        (1234.5, r#"[<>5]"x"0"#, "x1235"),
    ]);
}
