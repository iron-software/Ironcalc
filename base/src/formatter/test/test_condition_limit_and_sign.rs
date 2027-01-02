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

// IronXL: `TEXT` and the cell format of `value` with `code`.
fn texts(value: f64, code: &str) -> [(String, Option<String>); 2] {
    let locale = get_default_locale();
    let text = format_text_number(value, code, locale, DateSystem::default());
    let cell = format_number(value, code, locale);
    [(text.text, text.error), (cell.text, cell.error)]
}

// IronXL: each row is a code and the Excel 16.0 text of each value of `values`, in `TEXT` and in
// the cell. `#VALUE!` is an error.
fn assert_rows<const N: usize>(values: [f64; N], rows: &[(&str, [&str; N])]) {
    for (code, expected) in rows {
        for (value, expected) in values.iter().zip(expected) {
            for (text, error) in texts(*value, code) {
                assert_eq!(text, *expected, "{value} with {code}");
                assert_eq!(
                    error.is_some(),
                    *expected == "#VALUE!",
                    "{value} with {code}"
                );
            }
        }
    }
}

// IronXL: the Excel 16.0 rows of a condition with no number, or with only white space, for -6, 6,
// 0, and 0.4. The limit is 0.
#[test]
fn a_condition_with_no_number_has_the_limit_zero() {
    assert_rows(
        [-6.0, 6.0, 0.0, 0.4],
        &[
            ("[<]0", ["6", "6", "0", "0.4"]),
            (r#"[<]"x"0"#, ["x6", "6", "0", "0.4"]),
            (r#"[<>]"x"0"#, ["-x6", "x6", "0", "x0"]),
            ("[=]0", ["-6", "6", "0", "0.4"]),
            ("[<0]0", ["6", "6", "0", "0.4"]),
            ("[<-1]0", ["6", "6", "0", "0.4"]),
            ("[<]0;0", ["6", "6", "0", "0"]),
            ("[>]0", ["6", "6", "0", "0"]),
            ("[>=]0", ["6", "6", "0", "0"]),
            ("[<=]0", ["-6", "6", "0", "0.4"]),
            (r#"[=]"z";0"#, ["-6", "6", "z", "0"]),
            ("[<0.5]0;0", ["-6", "6", "0", "0"]),
            ("[<] 0", [" 6", "6", "0", "0.4"]),
            ("[< ]0", ["6", "6", "0", "0.4"]),
            ("[<  ]0", ["6", "6", "0", "0.4"]),
            ("[<]", ["-6", "#VALUE!", "#VALUE!", "#VALUE!"]),
        ],
    );
}

// IronXL: the Excel 16.0 rows of the sign of a negative value in a code with a condition, for -6
// and -0.4.
#[test]
fn a_code_with_a_condition_shows_the_sign_of_a_negative_value_as_excel_does() {
    assert_rows(
        [-6.0, -0.4],
        &[
            ("[<0.5]0", ["-6", "0"]),
            ("[<-0.5]0", ["6", "0.4"]),
            ("[<=0]0", ["-6", "0.4"]),
            ("[<=-1]0", ["6", "0.4"]),
            ("[<=1]0", ["-6", "0"]),
            ("[>-10]0", ["-6", "0"]),
            ("[>=-10]0", ["-6", "0"]),
            ("[<>-6]0", ["6", "0"]),
            ("[>5]0;0", ["-6", "0"]),
            ("[<5]0;0", ["-6", "0"]),
            ("[>5]0;[<1]0", ["-6", "0"]),
            ("[>1]0", ["-6", "-0.4"]),
            ("[=-6]0", ["6", "-0.4"]),
            ("[<>5]0", ["-6", "0"]),
            ("[<0]0;0", ["6", "0"]),
            ("[<-1]0;0", ["6", "0"]),
            ("[=-6]0;0", ["6", "0"]),
            ("[>5]0;[<0]0", ["6", "0"]),
            ("0;[<0]0", ["6", "0"]),
            ("[<0]0;[<-1]0;0", ["6", "0"]),
            ("[>5]0;[<-1]0", ["6", "#VALUE!"]),
        ],
    );
}

// IronXL: each comparator with and without a number, for -6. A section that its condition picks
// drops the sign only when the condition holds for negative values alone. After a condition that
// does not hold, the sign drops for a limit of zero or below, except with `=`.
#[test]
fn each_comparator_with_and_without_a_number_gives_the_sign_rule() {
    assert_rows(
        [-6.0],
        &[
            ("[<]0", ["6"]),
            ("[<=]0", ["-6"]),
            ("[>]0", ["6"]),
            ("[>=]0", ["6"]),
            ("[=]0", ["-6"]),
            ("[<>]0", ["-6"]),
            ("[<-6]0", ["6"]),
            ("[<=-6]0", ["6"]),
            ("[>-6]0", ["6"]),
            ("[>=-6]0", ["-6"]),
            ("[=-6]0", ["6"]),
            ("[<>-6]0", ["6"]),
            ("[>-7]0", ["-6"]),
            ("[>=-7]0", ["-6"]),
            ("[=5]0", ["-6"]),
            ("[>0]0;0", ["6"]),
            ("[=0]0;0", ["-6"]),
            ("[<>0]0;0", ["-6"]),
            ("[<>-6]0;0", ["6"]),
        ],
    );
}

// IronXL: `[<=0]` does not hold for a negative value that its section shows as zero, also with
// decimals and with a next section. A value that the section does not show as zero keeps it.
#[test]
fn a_less_or_equal_zero_condition_skips_a_negative_value_shown_as_zero() {
    assert_rows(
        [-0.4, -0.04, -0.6, -6.0],
        &[
            ("[<=0]0", ["0.4", "0.04", "-1", "-6"]),
            ("[<=0]0.0", ["-0.4", "0.04", "-0.6", "-6.0"]),
            (r#"[<=0]0;"n""#, ["n", "n", "-1", "-6"]),
            ("[<=0]0%", ["-40%", "-4%", "-60%", "-600%"]),
            (r#"[<=0]"x""#, ["x", "x", "x", "x"]),
            ("[<=0]0.0E+0", ["-4.0E-1", "-4.0E-2", "-6.0E-1", "-6.0E+0"]),
        ],
    );
}

// IronXL: white space and then a number does not parse, nor a text after white space.
#[test]
fn white_space_before_a_number_does_not_parse() {
    for code in ["[< 5]0", "[< x]0", "[<5 ]0"] {
        for (text, error) in texts(1.0, code) {
            assert_eq!(text, "#VALUE!", "{code}");
            assert!(error.is_some(), "{code}");
        }
    }
}

// IronXL: the only section with a condition and a color but no other part follows `[<]`.
#[test]
fn an_empty_section_with_a_color_shows_the_general_text_when_its_condition_holds() {
    assert_rows(
        [-6.0, 6.0],
        &[("[Red][<]", ["-6", "#VALUE!"]), ("[>]", ["#VALUE!", "6"])],
    );
}
