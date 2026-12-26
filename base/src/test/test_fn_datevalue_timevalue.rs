#![allow(clippy::unwrap_used)]

use crate::test::util::new_empty_model;

#[test]
fn datevalue_timevalue_arguments() {
    let mut model = new_empty_model();
    model._set("A1", "=DATEVALUE()");
    model._set("A2", "=TIMEVALUE()");
    model._set("A3", "=DATEVALUE(\"2000-01-01\")");
    model._set("A4", "=TIMEVALUE(\"12:00:00\")");
    model._set("A5", "=DATEVALUE(1,2)");
    model._set("A6", "=TIMEVALUE(1,2)");
    model.evaluate();

    assert_eq!(model._get_text("A1"), *"#ERROR!");
    assert_eq!(model._get_text("A2"), *"#ERROR!");
    assert_eq!(model._get_text("A3"), *"36526");
    assert_eq!(model._get_text("A4"), *"0.5");
    assert_eq!(model._get_text("A5"), *"#ERROR!");
    assert_eq!(model._get_text("A6"), *"#ERROR!");
}

// IronXL: DATEVALUE reads a long date text with a month name through the shared grammar of the
// text-to-number cast.
#[test]
fn datevalue_long_date_text() {
    let mut model = new_empty_model();
    let texts = [
        "Jan 2, 2020",
        "January 2, 2020",
        "Jan 2 2020",
        "2 Jan 2020",
        "2 January 2020",
        "jan 2, 2020",
        " Jan 2, 2020 ",
    ];
    for (row, text) in texts.iter().enumerate() {
        model._set(&format!("A{}", row + 1), &format!("=DATEVALUE(\"{text}\")"));
    }
    model.evaluate();

    for (row, text) in texts.iter().enumerate() {
        assert_eq!(
            model._get_text(&format!("A{}", row + 1)),
            *"43832",
            "{text}"
        );
    }
}

// IronXL: a long date text reads in the date system of the workbook.
#[test]
fn datevalue_long_date_text_1904() {
    let mut model = new_empty_model();
    model.set_date_1904(true);
    model._set("A1", "=DATEVALUE(\"Jan 2, 2020\")");
    model._set("A2", "=DATEVALUE(\"2 Jan 2020\")");
    model.evaluate();

    assert_eq!(model._get_text("A1"), *"42370");
    assert_eq!(model._get_text("A2"), *"42370");
}

// IronXL: an invalid long date text gives #VALUE!.
#[test]
fn datevalue_invalid_long_date_text() {
    let mut model = new_empty_model();
    let texts = [
        "Jan 32, 2020",
        "Feb 30, 2020",
        "Jan 2,, 2020",
        "Foo 2, 2020",
        "Jan 2, 2020 12:00",
        "2 Foo 2020",
    ];
    for (row, text) in texts.iter().enumerate() {
        model._set(&format!("A{}", row + 1), &format!("=DATEVALUE(\"{text}\")"));
    }
    model.evaluate();

    for (row, text) in texts.iter().enumerate() {
        assert_eq!(
            model._get_text(&format!("A{}", row + 1)),
            *"#VALUE!",
            "{text}"
        );
    }
}

// IronXL: the texts that DATEVALUE read before the long date keep their results.
#[test]
fn datevalue_earlier_texts_keep_their_results() {
    let mut model = new_empty_model();
    model._set("A1", "=DATEVALUE(\"2-Jan-2020\")");
    model._set("A2", "=DATEVALUE(\" 1/2/2020 \")");
    model._set("A3", "=DATEVALUE(\"1/2/2020 12:00\")");
    model._set("A4", "=DATEVALUE(\"2020-01-02\")");
    model._set("A5", "=DATEVALUE(\"abc\")");
    model._set("A6", "=DATEVALUE(\"2.1.2020\")");
    model._set("A7", "=DATEVALUE(\"29-Feb-1900\")");
    model.evaluate();

    assert_eq!(model._get_text("A1"), *"43832");
    assert_eq!(model._get_text("A2"), *"43832");
    assert_eq!(model._get_text("A3"), *"43832");
    assert_eq!(model._get_text("A4"), *"43832");
    assert_eq!(model._get_text("A5"), *"#VALUE!");
    assert_eq!(model._get_text("A6"), *"#VALUE!");
    assert_eq!(model._get_text("A7"), *"60");
}
