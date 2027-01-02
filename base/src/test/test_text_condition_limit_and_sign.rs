#![allow(clippy::unwrap_used)]

// IronXL: TEXT reads a condition with no number, or with only white space, as the limit 0, and
// shows the sign of a negative value in a code with a condition as Excel 16.0 does.

use crate::test::util::new_empty_model;

fn assert_results(cases: &[(&str, &str)]) {
    let mut model = new_empty_model();
    for (index, (formula, _)) in cases.iter().enumerate() {
        model._set(&format!("A{}", index + 1), formula);
    }
    model.evaluate();
    for (index, (formula, expected)) in cases.iter().enumerate() {
        assert_eq!(
            model._get_text(&format!("A{}", index + 1)),
            *expected,
            "{formula}"
        );
    }
}

#[test]
fn text_reads_a_condition_with_no_number_as_the_limit_zero() {
    assert_results(&[
        ("=TEXT(-6,\"[<]\"\"x\"\"0\")", "x6"),
        ("=TEXT(-6,\"[< ]0\")", "6"),
        ("=TEXT(0.4,\"[< ]0\")", "0.4"),
        ("=TEXT(-6,\"[>]0\")", "6"),
        ("=TEXT(-6,\"[<=]0\")", "-6"),
        ("=TEXT(-6,\"[=]\"\"z\"\";0\")", "-6"),
        ("=TEXT(-6,\"[<]\")", "-6"),
        ("=TEXT(6,\"[<]\")", "#VALUE!"),
        ("=TEXT(0,\"[<]\")", "#VALUE!"),
    ]);
}

#[test]
fn text_shows_the_sign_of_a_negative_value_as_excel_does() {
    assert_results(&[
        ("=TEXT(-6,\"[<0.5]0\")", "-6"),
        ("=TEXT(-0.4,\"[<-0.5]0\")", "0.4"),
        ("=TEXT(-0.4,\"[<=0]0\")", "0.4"),
        ("=TEXT(-6,\"[<>-6]0\")", "6"),
        ("=TEXT(-6,\"[>5]0;0\")", "-6"),
        ("=TEXT(-6,\"[>5]0;[<1]0\")", "-6"),
        ("=TEXT(-6,\"[=-6]0\")", "6"),
        ("=TEXT(-0.4,\"[>5]0;[<-1]0\")", "#VALUE!"),
    ]);
}
