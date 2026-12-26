#![allow(clippy::unwrap_used)]

//! IronXL: `FIND` and `FINDB` of an array or a range give one position for each element, in the
//! broadcast shape of their arguments, as `SEARCH` does. Excel does the same. Each element uses the
//! scalar `FIND` rule: case sensitive and without wildcards. Scalar arguments keep their results.

use crate::calc_result::CalcResult;
use crate::model::Model;
use crate::test::util::new_empty_model;

/// A model with `Sheet1!G1:G4` = a, 1, TRUE, empty. Column A is empty.
fn model<'a>() -> Model<'a> {
    let mut model = new_empty_model();
    model._set("G1", "a");
    model._set("G2", "1");
    model._set("G3", "TRUE");
    model
}

/// Checks that each formula gives its expected text, evaluated in one model. Each formula gives
/// one value, so no result spills into the next formula.
fn assert_results(cases: &[(&str, &str)]) {
    let mut model = model();
    for (index, (formula, _)) in cases.iter().enumerate() {
        model._set(&format!("Z{}", index + 1), formula);
    }
    model.evaluate();
    for (index, (formula, expected)) in cases.iter().enumerate() {
        assert_eq!(
            model._get_text(&format!("Z{}", index + 1)),
            *expected,
            "{formula}"
        );
    }
}

#[test]
fn the_count_idioms_count_the_matching_elements() {
    assert_results(&[
        ("=SUMPRODUCT(--ISNUMBER(FIND(\"a\",G1:G4)))", "1"),
        (
            "=SUMPRODUCT(--ISNUMBER(FIND(\"a\",{\"a\",\"b\",\"ca\"})))",
            "2",
        ),
        ("=ROWS(FIND(\"a\",G1:G4))", "4"),
        (
            "=SUMPRODUCT(--ISNUMBER(FINDB(\"a\",{\"a\",\"b\",\"ca\"})))",
            "2",
        ),
        ("=ROWS(FINDB(\"a\",G1:G4))", "4"),
    ]);
}

#[test]
fn find_keeps_the_shape_of_its_arguments() {
    assert_results(&[
        ("=ROWS(FIND(\"a\",G1:G4))", "4"),
        ("=COLUMNS(FIND(\"a\",G1:G4))", "1"),
        ("=ROWS(FIND(\"a\",{\"a\",\"b\",\"ca\"}))", "1"),
        ("=COLUMNS(FIND(\"a\",{\"a\",\"b\",\"ca\"}))", "3"),
        ("=ROWS(FIND({\"a\";\"b\"},{\"ab\",\"ba\",\"c\"}))", "2"),
        ("=COLUMNS(FIND({\"a\";\"b\"},{\"ab\",\"ba\",\"c\"}))", "3"),
        ("=COLUMNS(FINDB(\"a\",{\"a\",\"b\",\"ca\"}))", "3"),
    ]);
}

#[test]
fn find_gives_one_result_for_each_element() {
    assert_results(&[
        ("=INDEX(FIND(\"a\",{\"a\",\"b\",\"ca\"}),1,1)", "1"),
        ("=INDEX(FIND(\"a\",{\"a\",\"b\",\"ca\"}),1,2)", "#VALUE!"),
        ("=INDEX(FIND(\"a\",{\"a\",\"b\",\"ca\"}),1,3)", "2"),
        // A number or a Boolean element is read as its text.
        ("=INDEX(FIND(\"1\",G1:G4),2,1)", "1"),
        ("=INDEX(FIND(\"U\",G1:G4),3,1)", "3"),
        ("=INDEX(FIND(\"2\",{12,TRUE}),1,1)", "2"),
        ("=INDEX(FIND(\"E\",{12,TRUE}),1,2)", "4"),
        // An empty element has no text.
        ("=INDEX(FIND(\"a\",G1:G4),4,1)", "#VALUE!"),
        // An error element keeps its error.
        ("=INDEX(FIND(\"a\",{\"a\",#DIV/0!}),1,2)", "#DIV/0!"),
        ("=INDEX(FIND(\"a\",1/{1,0}),1,2)", "#DIV/0!"),
        ("=INDEX(FIND({\"a\",#REF!},\"abc\"),1,2)", "#REF!"),
    ]);
}

#[test]
fn find_lifts_find_text_and_start_num() {
    assert_results(&[
        ("=INDEX(FIND({\"a\",\"c\"},\"abc\"),1,1)", "1"),
        ("=INDEX(FIND({\"a\",\"c\"},\"abc\"),1,2)", "3"),
        ("=INDEX(FIND(\"a\",\"aXa\",{1,2}),1,1)", "1"),
        ("=INDEX(FIND(\"a\",\"aXa\",{1,2}),1,2)", "3"),
        ("=INDEX(FIND(\"a\",\"aXa\",{1,0}),1,2)", "#VALUE!"),
        ("=INDEX(FIND(\"a\",\"aXa\",{1,9}),1,2)", "#VALUE!"),
        ("=INDEX(FIND(\"a\",\"aXa\",{\"2\",TRUE}),1,1)", "3"),
        ("=INDEX(FIND(\"a\",\"aXa\",{\"2\",TRUE}),1,2)", "1"),
        ("=INDEX(FIND(\"a\",\"aXa\",{\"x\",1}),1,1)", "#VALUE!"),
        ("=INDEX(FIND(\"a\",\"aXa\",{1,#NUM!}),1,2)", "#NUM!"),
        ("=INDEX(FIND(\"a\",\"aXa\",A1:A2),1,1)", "#VALUE!"),
        ("=INDEX(FIND({\"\",\"\"},\"abc\",{2,3}),1,2)", "3"),
    ]);
}

#[test]
fn find_matches_each_element_with_case_and_without_wildcards() {
    assert_results(&[
        ("=INDEX(FIND(\"A\",{\"a\",\"A\"}),1,1)", "#VALUE!"),
        ("=INDEX(FIND(\"A\",{\"a\",\"A\"}),1,2)", "1"),
        ("=INDEX(FIND(\"a\",{\"xA\",\"Xa\"}),1,1)", "#VALUE!"),
        ("=INDEX(FIND(\"a\",{\"xA\",\"Xa\"}),1,2)", "2"),
        ("=INDEX(FIND(\"?\",{\"a?\"}),1,1)", "2"),
        ("=INDEX(FIND(\"b?d\",{\"abcd\",\"b?d\"}),1,1)", "#VALUE!"),
        ("=INDEX(FIND(\"b?d\",{\"abcd\",\"b?d\"}),1,2)", "1"),
        ("=INDEX(FIND(\"*\",{\"ab\",\"a*\"}),1,1)", "#VALUE!"),
        ("=INDEX(FIND(\"*\",{\"ab\",\"a*\"}),1,2)", "2"),
        ("=INDEX(FIND(\"~?\",{\"a~?\",\"a?\"}),1,1)", "2"),
        ("=INDEX(FIND(\"~?\",{\"a~?\",\"a?\"}),1,2)", "#VALUE!"),
        ("=INDEX(FINDB(\"A\",{\"a\",\"A\"}),1,1)", "#VALUE!"),
        ("=INDEX(FINDB(\"A\",{\"a\",\"A\"}),1,2)", "1"),
    ]);
}

#[test]
fn find_gives_na_outside_a_smaller_argument() {
    assert_results(&[
        (
            "=INDEX(FIND({\"a\",\"b\",\"c\"},{\"abc\",\"cab\"}),1,2)",
            "3",
        ),
        (
            "=INDEX(FIND({\"a\",\"b\",\"c\"},{\"abc\",\"cab\"}),1,3)",
            "#N/A",
        ),
    ]);
}

#[test]
fn a_one_element_array_gives_an_array_of_one_element() {
    assert_results(&[
        ("=INDEX(FIND(\"a\",{\"ba\"}),1,1)", "2"),
        ("=INDEX(FINDB(\"a\",{\"ba\"}),1,1)", "2"),
        ("=INDEX(FIND({\"b\"},\"ab\"),1,1)", "2"),
        ("=INDEX(FIND(\"a\",\"aXa\",{2}),1,1)", "3"),
        ("=INDEX(SEARCH(\"A\",{\"ba\"}),1,1)", "2"),
    ]);
}

#[test]
fn find_of_an_array_in_one_cell_gives_the_top_left_value_and_spills() {
    let mut model = model();
    model._set("Z1", "=FIND(\"a\",{\"ba\",\"a\",\"A\"})");
    model._set("Z3", "=FIND(\"a\",G1:G2)");
    model._set("Z6", "=FINDB(\"a\",{\"ba\",\"a\"})");
    model.evaluate();
    assert_eq!(model._get_text("Z1"), "2");
    assert_eq!(model._get_text("AA1"), "1");
    assert_eq!(model._get_text("AB1"), "#VALUE!");
    assert_eq!(model._get_text("Z3"), "1");
    assert_eq!(model._get_text("Z4"), "#VALUE!");
    assert_eq!(model._get_text("Z6"), "2");
    assert_eq!(model._get_text("AA6"), "1");
}

#[test]
fn the_scalar_results_and_the_argument_errors_do_not_change() {
    assert_results(&[
        ("=FIND(\"A\",\"abA\")", "3"),
        ("=FIND(\"a\",\"bcd\")", "#VALUE!"),
        ("=FIND(\"a\",\"abc\",0)", "#VALUE!"),
        ("=FIND(\"a\",\"abc\",9)", "#VALUE!"),
        ("=FIND(\"\",\"abc\",2)", "2"),
        ("=FIND(\"?\",\"abc\")", "#VALUE!"),
        ("=FIND(\"c\",\"abc\",\"2\")", "3"),
        ("=FIND(\"a\",\"abc\",TRUE)", "1"),
        ("=FIND(\"a\",\"abc\",\"x\")", "#VALUE!"),
        ("=FIND(\"T\",G3)", "1"),
        ("=FIND(\"A\",G1)", "#VALUE!"),
        ("=FIND(\"a\",G1)", "1"),
        ("=FIND(\"a\",A1)", "#VALUE!"),
        ("=FIND(\"a\",1/0)", "#DIV/0!"),
        ("=FIND(1/0,\"a\")", "#DIV/0!"),
        ("=FIND(\"a\",\"abc\",1/0)", "#DIV/0!"),
        ("=FIND(\"a\")", "#ERROR!"),
        ("=FIND(\"a\",\"b\",1,2)", "#ERROR!"),
        ("=FINDB(\"A\",\"abA\")", "3"),
        ("=FINDB(\"a\",\"bcd\")", "#VALUE!"),
        ("=FINDB(\"a\")", "#ERROR!"),
        ("=SEARCH(\"B\",\"abc\")", "2"),
        ("=SEARCH(\"b?\",\"abc\")", "2"),
    ]);
}

#[test]
fn the_scalar_errors_keep_their_messages() {
    let mut model = model();
    model._set("Z1", "=FIND(\"a\",\"abc\",0)");
    model._set("Z2", "=FIND(\"a\",\"abc\",9)");
    model._set("Z3", "=FIND(\"z\",\"abc\")");
    model._set("Z4", "=FIND(\"a\",\"abc\",\"x\")");
    model.evaluate();
    for (cell, message) in [
        ("Z1", "Start num must be >= 1"),
        ("Z2", "Start num greater than length"),
        ("Z3", "Text not found"),
        ("Z4", "Expecting number"),
    ] {
        let reference = model._parse_reference(cell);
        let actual = match model.evaluate_cell(reference) {
            CalcResult::Error { message, .. } => message,
            _ => "not an error".to_string(),
        };
        assert_eq!(actual, message, "{cell}");
    }
}

#[test]
fn find_of_a_range_follows_a_change_of_the_range() {
    let mut model = model();
    model._set("Z1", "=SUMPRODUCT(--ISNUMBER(FIND(\"a\",G1:G4)))");
    model.evaluate();
    assert_eq!(model._get_text("Z1"), "1");
    model._set("G1", "b");
    model.evaluate();
    assert_eq!(model._get_text("Z1"), "0");
    model._set("G2", "ba");
    model.evaluate();
    assert_eq!(model._get_text("Z1"), "1");
}
