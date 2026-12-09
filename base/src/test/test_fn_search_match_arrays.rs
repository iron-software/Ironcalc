#![allow(clippy::unwrap_used)]

//! IronXL: `SEARCH` of an array or a range gives one position for each element, in the broadcast
//! shape of its arguments. `MATCH` with an array or a range lookup_value gives one position for
//! each element, in the shape of lookup_value. Excel does the same. Scalar arguments keep their
//! results.

use crate::model::Model;
use crate::test::util::new_empty_model;

/// A model with `Sheet1!L1:L4` = 2, 1, 2, 1 and `G1:G4` = a, 1, TRUE, empty. Column A is empty.
fn model<'a>() -> Model<'a> {
    let mut model = new_empty_model();
    for (index, number) in ["2", "1", "2", "1"].iter().enumerate() {
        model._set(&format!("L{}", index + 1), number);
    }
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
        ("=SUMPRODUCT(--ISNUMBER(SEARCH(\"a\",G1:G4)))", "1"),
        (
            "=SUMPRODUCT(--ISNUMBER(SEARCH(\"a\",{\"a\",\"b\",\"ca\"})))",
            "2",
        ),
        ("=ROWS(SEARCH(\"a\",G1:G4))", "4"),
        ("=SUMPRODUCT(--ISNUMBER(MATCH(L1:L4,{1},0)))", "2"),
        ("=ROWS(MATCH(L1:L4,{1},0))", "4"),
    ]);
}

#[test]
fn search_keeps_the_shape_of_its_arguments() {
    assert_results(&[
        ("=ROWS(SEARCH(\"a\",G1:G4))", "4"),
        ("=COLUMNS(SEARCH(\"a\",G1:G4))", "1"),
        ("=ROWS(SEARCH(\"a\",{\"a\",\"b\",\"ca\"}))", "1"),
        ("=COLUMNS(SEARCH(\"a\",{\"a\",\"b\",\"ca\"}))", "3"),
        ("=ROWS(SEARCH({\"a\";\"b\"},{\"ab\",\"ba\",\"c\"}))", "2"),
        ("=COLUMNS(SEARCH({\"a\";\"b\"},{\"ab\",\"ba\",\"c\"}))", "3"),
    ]);
}

#[test]
fn search_gives_one_result_for_each_element() {
    assert_results(&[
        ("=INDEX(SEARCH(\"a\",{\"a\",\"b\",\"ca\"}),1,1)", "1"),
        ("=INDEX(SEARCH(\"a\",{\"a\",\"b\",\"ca\"}),1,2)", "#VALUE!"),
        ("=INDEX(SEARCH(\"a\",{\"a\",\"b\",\"ca\"}),1,3)", "2"),
        // A number or a Boolean element is read as its text.
        ("=INDEX(SEARCH(\"1\",G1:G4),2,1)", "1"),
        ("=INDEX(SEARCH(\"ru\",G1:G4),3,1)", "2"),
        ("=INDEX(SEARCH(\"2\",{12,TRUE}),1,1)", "2"),
        ("=INDEX(SEARCH(\"e\",{12,TRUE}),1,2)", "4"),
        // An empty element has no text.
        ("=INDEX(SEARCH(\"a\",G1:G4),4,1)", "#VALUE!"),
        // An error element keeps its error.
        ("=INDEX(SEARCH(\"a\",{\"a\",#N/A}),1,2)", "#N/A"),
        ("=INDEX(SEARCH(\"a\",1/{1,0}),1,2)", "#DIV/0!"),
        ("=INDEX(SEARCH({\"a\",#REF!},\"abc\"),1,2)", "#REF!"),
    ]);
}

#[test]
fn search_lifts_find_text_and_start_num() {
    assert_results(&[
        ("=INDEX(SEARCH({\"a\",\"c\"},\"abc\"),1,1)", "1"),
        ("=INDEX(SEARCH({\"a\",\"c\"},\"abc\"),1,2)", "3"),
        ("=INDEX(SEARCH(\"a\",\"aXa\",{1,2}),1,1)", "1"),
        ("=INDEX(SEARCH(\"a\",\"aXa\",{1,2}),1,2)", "3"),
        ("=INDEX(SEARCH(\"a\",\"aXa\",{1,0}),1,2)", "#VALUE!"),
        ("=INDEX(SEARCH(\"a\",\"aXa\",{1,9}),1,2)", "#VALUE!"),
        ("=INDEX(SEARCH(\"a\",\"aXa\",{\"2\",TRUE}),1,1)", "3"),
        ("=INDEX(SEARCH(\"a\",\"aXa\",{\"2\",TRUE}),1,2)", "1"),
        ("=INDEX(SEARCH(\"a\",\"aXa\",{\"x\",1}),1,1)", "#VALUE!"),
        ("=INDEX(SEARCH(\"a\",\"aXa\",{1,#NUM!}),1,2)", "#NUM!"),
        ("=INDEX(SEARCH(\"a\",\"aXa\",A1:A2),1,1)", "#VALUE!"),
    ]);
}

#[test]
fn search_matches_each_element_with_wildcards_and_without_case() {
    assert_results(&[
        ("=INDEX(SEARCH(\"b?d\",{\"abcd\",\"xbzd\"}),1,1)", "2"),
        ("=INDEX(SEARCH(\"b?d\",{\"abcd\",\"xbzd\"}),1,2)", "2"),
        ("=INDEX(SEARCH(\"a*c\",{\"xabc\",\"cba\"}),1,1)", "2"),
        ("=INDEX(SEARCH(\"a*c\",{\"xabc\",\"cba\"}),1,2)", "#VALUE!"),
        ("=INDEX(SEARCH(\"~?\",{\"a?\",\"ab\"}),1,1)", "2"),
        ("=INDEX(SEARCH(\"~?\",{\"a?\",\"ab\"}),1,2)", "#VALUE!"),
        ("=INDEX(SEARCH(\"A\",{\"xa\",\"XA\"}),1,1)", "2"),
        ("=INDEX(SEARCH(\"a\",{\"xa\",\"XA\"}),1,2)", "2"),
    ]);
}

#[test]
fn search_gives_na_outside_a_smaller_argument() {
    assert_results(&[
        (
            "=INDEX(SEARCH({\"a\",\"b\",\"c\"},{\"abc\",\"cab\"}),1,2)",
            "3",
        ),
        (
            "=INDEX(SEARCH({\"a\",\"b\",\"c\"},{\"abc\",\"cab\"}),1,3)",
            "#N/A",
        ),
    ]);
}

#[test]
fn search_of_an_array_in_one_cell_gives_the_top_left_value_and_spills() {
    let mut model = model();
    model._set("Z1", "=SEARCH(\"a\",{\"ba\",\"xa\",\"a\"})");
    model._set("Z3", "=SEARCH(\"a\",G1:G2)");
    model.evaluate();
    assert_eq!(model._get_text("Z1"), "2");
    assert_eq!(model._get_text("AA1"), "2");
    assert_eq!(model._get_text("AB1"), "1");
    assert_eq!(model._get_text("Z3"), "1");
    assert_eq!(model._get_text("Z4"), "#VALUE!");
}

#[test]
fn match_keeps_the_shape_of_lookup_value() {
    assert_results(&[
        ("=ROWS(MATCH(L1:L4,{1},0))", "4"),
        ("=COLUMNS(MATCH(L1:L4,{1},0))", "1"),
        ("=ROWS(MATCH({1,2,3},L1:L4,0))", "1"),
        ("=COLUMNS(MATCH({1,2,3},L1:L4,0))", "3"),
        ("=ROWS(MATCH({1;2},L1:L4,0))", "2"),
    ]);
}

#[test]
fn match_gives_one_position_for_each_element() {
    assert_results(&[
        ("=INDEX(MATCH(L1:L4,{1},0),1,1)", "#N/A"),
        ("=INDEX(MATCH(L1:L4,{1},0),2,1)", "1"),
        ("=SUMPRODUCT(MATCH({1,2},{1,2,3},1))", "3"),
        ("=INDEX(MATCH({1.5,2.5},{1,2,3},1),1,2)", "2"),
        ("=INDEX(MATCH({1.5,0.5},{1,2,3},1),1,2)", "#N/A"),
        ("=SUMPRODUCT(MATCH({3,2},{3,2,1},-1))", "3"),
        ("=INDEX(MATCH({2.5,0.5},{3,2,1},-1),1,1)", "1"),
        ("=INDEX(MATCH({2.5,0.5},{3,2,1},-1),1,2)", "3"),
        ("=INDEX(MATCH({2.5,9},{3,2,1},-1),1,2)", "#N/A"),
        ("=SUMPRODUCT(MATCH({2.5,1},{1,2,3}))", "3"),
    ]);
}

#[test]
fn match_reads_empty_error_and_text_elements() {
    assert_results(&[
        ("=INDEX(MATCH(G1:G4,G1:G4,0),1,1)", "1"),
        ("=INDEX(MATCH(G1:G4,G1:G4,0),2,1)", "2"),
        ("=INDEX(MATCH(G1:G4,G1:G4,0),3,1)", "3"),
        // An empty element gives #N/A.
        ("=INDEX(MATCH(G1:G4,G1:G4,0),4,1)", "#N/A"),
        // An error element keeps its error.
        ("=INDEX(MATCH({1,#DIV/0!},{1},0),1,2)", "#DIV/0!"),
        ("=INDEX(MATCH(1/{1,0},{1},0),1,2)", "#DIV/0!"),
        // A text element with a wildcard matches as a scalar text does.
        ("=INDEX(MATCH({\"b*\",\"?a\"},{\"xa\",\"bc\"},0),1,1)", "2"),
        ("=INDEX(MATCH({\"b*\",\"?a\"},{\"xa\",\"bc\"},0),1,2)", "1"),
        (
            "=INDEX(MATCH({\"B*\",\"z*\"},{\"xa\",\"bc\"},0),1,2)",
            "#N/A",
        ),
        // A one-element array gives one value.
        ("=MATCH({\"A\"},G1:G4,0)", "1"),
    ]);
}

#[test]
fn match_of_an_array_in_one_cell_gives_the_top_left_value_and_spills() {
    let mut model = model();
    model._set("Z1", "=MATCH({2,1},L1:L4,0)");
    model._set("Z3", "=MATCH(L1:L2,{1,2},0)");
    model.evaluate();
    assert_eq!(model._get_text("Z1"), "1");
    assert_eq!(model._get_text("AA1"), "2");
    assert_eq!(model._get_text("Z3"), "2");
    assert_eq!(model._get_text("Z4"), "1");
}

#[test]
fn the_scalar_results_and_the_argument_errors_do_not_change() {
    assert_results(&[
        ("=SEARCH(\"b\",\"abc\")", "2"),
        ("=SEARCH(\"z\",\"abc\")", "#VALUE!"),
        ("=SEARCH(\"a\",\"abc\",0)", "#VALUE!"),
        ("=SEARCH(\"a\",\"abc\",9)", "#VALUE!"),
        ("=SEARCH(\"c\",\"abc\",\"2\")", "3"),
        ("=SEARCH(\"a\",\"abc\",TRUE)", "1"),
        ("=SEARCH(\"a\",\"abc\",\"x\")", "#VALUE!"),
        ("=SEARCH(\"B\",G1)", "#VALUE!"),
        ("=SEARCH(\"a\",G1)", "1"),
        ("=SEARCH(\"a\",A1)", "#VALUE!"),
        ("=SEARCH(\"a\",1/0)", "#DIV/0!"),
        ("=SEARCH(1/0,\"a\")", "#DIV/0!"),
        ("=SEARCH(\"a\",\"abc\",1/0)", "#DIV/0!"),
        ("=SEARCH(\"a\")", "#ERROR!"),
        ("=SEARCH(\"a\",\"b\",1,2)", "#ERROR!"),
        ("=MATCH(2,L1:L4,0)", "1"),
        ("=MATCH(9,L1:L4,0)", "#N/A"),
        ("=MATCH(A1,L1:L4,0)", "#N/A"),
        ("=MATCH(1/0,L1:L4,0)", "#DIV/0!"),
        ("=MATCH(2,L1:L4,\"x\")", "#VALUE!"),
        ("=MATCH(1.5,{1,2,3})", "1"),
        ("=MATCH(2.5,{3,2,1},-1)", "1"),
        ("=MATCH(\"A\",G1:G4,0)", "1"),
        ("=MATCH(2)", "#ERROR!"),
        ("=MATCH(2,L1:L4,0,1)", "#ERROR!"),
    ]);
}

#[test]
fn search_and_match_of_a_range_follow_a_change_of_the_range() {
    let mut model = model();
    model._set("Z1", "=SUMPRODUCT(--ISNUMBER(SEARCH(\"a\",G1:G4)))");
    model._set("Z2", "=SUMPRODUCT(--ISNUMBER(MATCH(L1:L4,{1},0)))");
    model.evaluate();
    assert_eq!(model._get_text("Z1"), "1");
    assert_eq!(model._get_text("Z2"), "2");
    model._set("G2", "ba");
    model._set("L1", "1");
    model.evaluate();
    assert_eq!(model._get_text("Z1"), "2");
    assert_eq!(model._get_text("Z2"), "3");
}
