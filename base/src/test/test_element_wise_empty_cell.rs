#![allow(clippy::unwrap_used)]

//! IronXL: `IF`, `IFERROR`, `IFNA`, `CHOOSE`, `IFS` and `SWITCH` run once for each element of an
//! array argument. An element that they take from an empty cell of a range is the number 0, as in
//! Excel 16.0. `INDEX` and `XLOOKUP` with an array of positions give the cells of the range, so an
//! empty cell stays an empty element. A function that gives the range as one value keeps the
//! empty cell.

use crate::model::Model;
use crate::test::util::new_empty_model;

/// A model with `Sheet1!G1:G4` = a, empty, 1, TRUE and `H2` = 5.
fn model<'a>() -> Model<'a> {
    let mut model = new_empty_model();
    model._set("G1", "a");
    model._set("G3", "1");
    model._set("G4", "TRUE");
    model._set("H2", "5");
    model
}

/// The text that describes one element: `empty`, `n:` and the number, or the text of the value.
fn describe(element: &str) -> String {
    format!("=IF(ISBLANK({element}),\"empty\",IF(ISNUMBER({element}),\"n:\",\"\")&{element})")
}

/// Checks that each formula gives its expected text, evaluated in one model.
fn assert_results(cases: &[(String, &str)]) {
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

/// Checks the elements of the first column of the array that `x` gives.
fn assert_column(x: &str, expected: &[&str]) {
    let cases: Vec<(String, &str)> = expected
        .iter()
        .enumerate()
        .map(|(index, e)| (describe(&format!("INDEX({x},{},1)", index + 1)), *e))
        .collect();
    assert_results(&cases);
}

/// Checks the elements of the first row of the array that `x` gives.
fn assert_row(x: &str, expected: &[&str]) {
    let cases: Vec<(String, &str)> = expected
        .iter()
        .enumerate()
        .map(|(index, e)| (describe(&format!("INDEX({x},1,{})", index + 1)), *e))
        .collect();
    assert_results(&cases);
}

/// The rows of the Excel 16.0 comparison: ISNUMBER and ISBLANK of `INDEX(x,2,1)`.
#[test]
fn the_excel_rows_of_an_empty_cell_in_an_array() {
    let rows = [
        ("IF({1;1},G1:G2)", "TRUE", "FALSE"),
        ("IF({0;0},1,G1:G2)", "TRUE", "FALSE"),
        ("IF({1;1},G1:H2)", "TRUE", "FALSE"),
        ("IF(G1:G2=\"\",G1:G2,G1:G2)", "TRUE", "FALSE"),
        ("IFERROR(G1:G2,0)", "TRUE", "FALSE"),
        ("IFNA(G1:G2,0)", "TRUE", "FALSE"),
        ("CHOOSE({1},G1:G2)", "TRUE", "FALSE"),
        ("IFS({TRUE;TRUE},G1:G2)", "TRUE", "FALSE"),
        ("SWITCH({1;1},1,G1:G2)", "TRUE", "FALSE"),
        ("XLOOKUP({1;2},{1;2},G1:G2)", "FALSE", "TRUE"),
        ("INDEX(G1:G2,{1;2})", "FALSE", "TRUE"),
        ("TOCOL(G1:G2)", "FALSE", "TRUE"),
        ("SORT(G1:G2)", "FALSE", "TRUE"),
        ("IF(TRUE,G1:G2)", "FALSE", "TRUE"),
        ("CHOOSE(1,G1:G2)", "FALSE", "TRUE"),
        ("LET(x,G1:G2,x)", "FALSE", "TRUE"),
        ("LET(x,G1:G2,IF(1,x))", "FALSE", "TRUE"),
        ("MAP(G1:G2,LAMBDA(v,v))", "FALSE", "TRUE"),
        ("IF({1;0},G1:G2,H1:H2)", "TRUE", "FALSE"),
    ];
    let mut cases = Vec::new();
    for (x, is_number, is_blank) in rows {
        cases.push((format!("=ISNUMBER(INDEX({x},2,1))"), is_number));
        cases.push((format!("=ISBLANK(INDEX({x},2,1))"), is_blank));
    }
    cases.push((
        "=ISNUMBER(INDEX(TRANSPOSE(G1:G2),1,2))".to_string(),
        "FALSE",
    ));
    cases.push(("=ISBLANK(INDEX(TRANSPOSE(G1:G2),1,2))".to_string(), "TRUE"));
    cases.push(("=TYPE(INDEX(TRANSPOSE(G1:G2),1,2))".to_string(), "1"));
    cases.push(("=COUNT(IF({1;1;1;1},G1:G4))".to_string(), "2"));
    cases.push(("=COUNT(IFERROR(G1:G4,0))".to_string(), "2"));
    cases.push(("=COUNT(TRANSPOSE(G1:G4))".to_string(), "1"));
    assert_results(&cases);
}

#[test]
fn if_gives_0_for_an_empty_cell_of_a_range_branch() {
    let all = ["a", "n:0", "n:1", "TRUE"];
    assert_column("IF({1;1;1;1},G1:G4)", &all);
    assert_column("IF({0;0;0;0},1,G1:G4)", &all);
    assert_column("IF(G1:G4=\"\",G1:G4,G1:G4)", &all);
    assert_column("IF({1;0;1;0},G1:G4,H1:H4)", &["a", "n:5", "n:1", "n:0"]);
    // A range condition: an empty cell is FALSE.
    assert_column("IF(G3:G4,\"y\",\"n\")", &["y", "y"]);
    assert_column("IF({1;1},{1;\"\"})", &["n:1", ""]);
}

#[test]
fn iferror_and_ifna_give_0_for_an_empty_cell_of_a_range() {
    let all = ["a", "n:0", "n:1", "TRUE"];
    assert_column("IFERROR(G1:G4,0)", &all);
    assert_column("IFNA(G1:G4,0)", &all);
    assert_column("IFERROR(1/{0;0},G1:G2)", &["a", "n:0"]);
    assert_column("IFNA({#N/A;#N/A},G1:G2)", &["a", "n:0"]);
    assert_column("IFNA({#DIV/0!;1},G1:G2)", &["#DIV/0!", "n:1"]);
}

#[test]
fn choose_of_an_array_index_gives_the_element_of_the_chosen_value() {
    assert_column("CHOOSE({1},G1:G4)", &["a", "n:0", "n:1", "TRUE"]);
    assert_column("CHOOSE({1;2;1;2},G1:G4,{\"x\"})", &["a", "x", "n:1", "x"]);
    assert_column("CHOOSE({2;1},G1:G2,H1:H2)", &["n:0", "n:0"]);
    assert_column("CHOOSE(G3:G4,\"p\",\"q\")", &["p", "p"]);
    assert_column("CHOOSE({3;0},1,2)", &["#VALUE!", "#VALUE!"]);
    assert_column("CHOOSE({\"b\";\"2\"},1,2)", &["#VALUE!", "n:2"]);
    assert_column("CHOOSE({#N/A;TRUE},1,2)", &["#N/A", "n:1"]);
    assert_column("CHOOSE({1;1;1},{1;2})", &["n:1", "n:2", "#N/A"]);
}

#[test]
fn ifs_of_an_array_condition_runs_once_for_each_element() {
    assert_column(
        "IFS({TRUE;TRUE;TRUE;TRUE},G1:G4)",
        &["a", "n:0", "n:1", "TRUE"],
    );
    assert_column("IFS({FALSE;TRUE},\"x\",{TRUE;FALSE},G1:G2)", &["a", "x"]);
    assert_column("IFS(FALSE,1,{TRUE;FALSE},G1:G2)", &["a", "#N/A"]);
    assert_column("IFS(G3:G4,\"y\")", &["y", "y"]);
    assert_column("IFS(G1:G2,\"y\")", &["#VALUE!", "#N/A"]);
    assert_column("IFS({#N/A;TRUE},1)", &["#N/A", "n:1"]);
    assert_column("IFS({\"x\";\"true\"},1)", &["#VALUE!", "n:1"]);
    assert_column("IFS({FALSE;FALSE},1)", &["#N/A", "#N/A"]);
    // A scalar condition keeps the scalar path: the chosen range keeps its empty cell.
    assert_column("IFS(TRUE,G1:G2)", &["a", "empty"]);
    assert_results(&[
        ("=IFS(FALSE,1,TRUE,2)".to_string(), "2"),
        ("=IFS(FALSE,1)".to_string(), "#N/A"),
        ("=IFS(1/0,1)".to_string(), "#DIV/0!"),
        ("=IFS(TRUE)".to_string(), "#ERROR!"),
        ("=IFS(TRUE,1,FALSE)".to_string(), "#ERROR!"),
    ]);
}

#[test]
fn switch_of_an_array_expression_runs_once_for_each_element() {
    assert_column("SWITCH({1;1;1;1},1,G1:G4)", &["a", "n:0", "n:1", "TRUE"]);
    assert_column(
        "SWITCH(G1:G4,\"a\",\"x\",1,\"one\",\"other\")",
        &["x", "other", "one", "other"],
    );
    assert_column(
        "SWITCH(G1:G4,0,\"zero\")",
        &["#N/A", "zero", "#N/A", "#N/A"],
    );
    assert_column("SWITCH({1;#N/A},1,\"x\")", &["x", "#N/A"]);
    assert_column("SWITCH({1;2},{#N/A},\"x\",\"d\")", &["#N/A", "#N/A"]);
    assert_column("SWITCH({2;1},1,G1:G2,\"d\")", &["d", "n:0"]);
    assert_column("SWITCH({2;1},{2;3},\"x\",G1:G2)", &["x", "n:0"]);
    assert_column("SWITCH({1;2},1/0,\"x\")", &["#DIV/0!", "#DIV/0!"]);
    assert_results(&[
        ("=SWITCH(2,1,\"x\",2,\"y\")".to_string(), "y"),
        ("=SWITCH(3,1,\"x\",\"d\")".to_string(), "d"),
        ("=SWITCH(3,1,\"x\")".to_string(), "#N/A"),
        ("=SWITCH(1/0,1,\"x\")".to_string(), "#DIV/0!"),
        ("=SWITCH(1,1/0,\"x\")".to_string(), "#DIV/0!"),
        ("=SWITCH(1,1)".to_string(), "#ERROR!"),
    ]);
}

#[test]
fn index_with_an_array_of_positions_keeps_an_empty_cell() {
    assert_column("INDEX(G1:G4,{1;2;3;4})", &["a", "empty", "n:1", "TRUE"]);
    assert_column("INDEX(G1:G4,{1;2;3;4},1)", &["a", "empty", "n:1", "TRUE"]);
    assert_column("INDEX(G1:H4,{2;2},{1;2})", &["empty", "n:5"]);
    assert_column("INDEX(G1:H4,2,{1;2})", &["empty", "n:5"]);
    assert_column("INDEX(G1:G4,G3:G4)", &["a", "a"]);
    assert_row("INDEX(G1:H1,{2,1})", &["empty", "a"]);
    assert_column("INDEX(G1:G4,{1;5})", &["a", "#REF!"]);
    // An empty cell of a range of positions is the position 0: the whole side of one cell.
    assert_column("INDEX(G1:G1,H1:H2)", &["a", "#REF!"]);
    assert_column("INDEX(G1:H4,{1;2})", &["#VALUE!", "#VALUE!"]);
    assert_column("INDEX(G1:G4,{-1;1})", &["#VALUE!", "a"]);
    assert_column("INDEX(G1:G4,{\"x\";\"2\"})", &["#VALUE!", "empty"]);
    assert_column("INDEX(G1:G4,{#N/A;1},{1;#DIV/0!})", &["#N/A", "#DIV/0!"]);
    assert_column("INDEX(G1:G4,{TRUE;FALSE})", &["a", "#VALUE!"]);
    assert_column("INDEX({\"p\";\"q\"},{2;1})", &["q", "p"]);
    assert_column("INDEX({\"p\";\"q\"},{1;2;3},{1;1;1})", &["p", "q", "#REF!"]);
    assert_results(&[
        (describe("INDEX(G1:G4,{1})"), "a"),
        (describe("INDEX(G1:G4,{2})"), "empty"),
        ("=INDEX(G1:G4,{\"x\"})".to_string(), "#VALUE!"),
        ("=INDEX(G1:G4,-1)".to_string(), "#VALUE!"),
        ("=INDEX(G1:G4,1,-1)".to_string(), "#VALUE!"),
        ("=INDEX(G1:G4,1/0)".to_string(), "#DIV/0!"),
        ("=INDEX(G1:G4,1,1/0)".to_string(), "#DIV/0!"),
        ("=INDEX(INDEX(1/0,{1;2}),2,1)".to_string(), "#DIV/0!"),
        ("=INDEX(INDEX(\"x\",{1;2}),2,1)".to_string(), "#VALUE!"),
        ("=ISFORMULA(INDEX(G1:G4,{1}))".to_string(), "FALSE"),
    ]);
}

/// A defined name of a range of positions is a scalar for the static analysis, so the lift of a scalar argument
/// does not see it: INDEX reads the array of positions itself.
#[test]
fn index_with_a_defined_name_of_positions_keeps_an_empty_cell() {
    let mut model = model();
    for (cell, value) in [
        ("K1", "1"),
        ("K2", "2"),
        ("K3", "3"),
        ("K4", "4"),
        ("L1", "-1"),
        ("L2", "9"),
    ] {
        model._set(cell, value);
    }
    model
        .new_defined_name("positions", None, "Sheet1!$K$1:$K$4")
        .unwrap();
    model
        .new_defined_name("bad", None, "Sheet1!$L$1:$L$2")
        .unwrap();
    let cases = [
        (describe("INDEX(INDEX(G1:G4,positions),1,1)"), "a"),
        (describe("INDEX(INDEX(G1:G4,positions),2,1)"), "empty"),
        (describe("INDEX(INDEX(G1:G4,positions),3,1)"), "n:1"),
        (describe("INDEX(INDEX(G1:G4,positions),4,1)"), "TRUE"),
        ("=INDEX(INDEX(G1:G4,bad),1,1)".to_string(), "#VALUE!"),
        ("=INDEX(INDEX(G1:G4,bad),2,1)".to_string(), "#REF!"),
    ];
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
fn xlookup_with_an_array_lookup_value_keeps_an_empty_cell() {
    assert_column(
        "XLOOKUP({1;2;3;4},{1;2;3;4},G1:G4)",
        &["a", "empty", "n:1", "TRUE"],
    );
    assert_column(
        "XLOOKUP({\"b\";\"c\"},{\"a\";\"b\"},G1:G2)",
        &["empty", "#N/A"],
    );
    assert_column(
        "XLOOKUP({\"b\";\"c\"},{\"a\";\"b\"},G1:G2,\"nf\")",
        &["empty", "nf"],
    );
    assert_column("XLOOKUP({9;8},{1;2},G1:G2,G1:G2)", &["a", "empty"]);
    assert_column("XLOOKUP({9;8},{1;2},G1:G2,{\"p\";\"q\"})", &["p", "q"]);
    assert_column("XLOOKUP({1;#N/A},{1;2},G1:G2)", &["a", "#N/A"]);
    assert_column("XLOOKUP(G3:G4,{1;TRUE},{\"n\";\"b\"})", &["n", "b"]);
    assert_column("XLOOKUP({1},{1;2},G1:H2)", &["#VALUE!"]);
    assert_column("XLOOKUP({1;3},{1;2;3},G1:G3,,0,2)", &["a", "n:1"]);
    assert_column(
        "XLOOKUP({2;4},{1;3},{\"p\";\"q\"},\"nf\",1,2)",
        &["q", "nf"],
    );
    assert_column(
        "XLOOKUP({2;0},{3;1},{\"p\";\"q\"},\"nf\",-1,-2)",
        &["q", "nf"],
    );
    assert_column(
        "XLOOKUP({2;4},{3;1},{\"p\";\"q\"},\"nf\",1,-2)",
        &["p", "nf"],
    );
    assert_column("XLOOKUP({\"b*\"},{\"abc\"},{\"x\"},,2,2)", &["#VALUE!"]);
    assert_column("XLOOKUP({2},{1;2},{\"p\",\"r\";\"q\",\"s\"})", &["#VALUE!"]);
    assert_row("XLOOKUP({2,1},{1,2},G1:H1)", &["empty", "a"]);
    assert_results(&[
        (describe("XLOOKUP(2,{1;2},G1:G2)"), "empty"),
        ("=XLOOKUP(3,{1;2},G1:G2,\"nf\")".to_string(), "nf"),
        (
            "=XLOOKUP(\"b*\",{\"abc\"},{\"x\"},,2,2)".to_string(),
            "#VALUE!",
        ),
        ("=XLOOKUP(1/0,{1;2},G1:G2)".to_string(), "#DIV/0!"),
    ]);
}

/// A formula of the changed functions with an array result spills.
#[test]
fn an_array_result_of_ifs_switch_and_xlookup_spills() {
    let mut model = model();
    model._set("J1", "=IFS({TRUE;TRUE},G1:G2)");
    model._set("K1", "=SWITCH({1;1},1,G1:G2)");
    model._set("L1", "=XLOOKUP({1;2},{1;2},G1:G2)");
    model._set("M1", "=CHOOSE({1},G1:G2)");
    model._set("N1", "=ISBLANK(L2)");
    model._set("P1", "=XLOOKUP(INDEX({1;2},0,1),{1;2},G1:G2)");
    model._set("Q1", "=XLOOKUP(G3:G4,{1;TRUE},{\"n\";\"b\"})");
    model.evaluate();
    assert_eq!(model._get_text("J1"), "a");
    assert_eq!(model._get_text("J2"), "0");
    assert_eq!(model._get_text("K2"), "0");
    assert_eq!(model._get_text("L1"), "a");
    assert_eq!(model._get_text("M2"), "0");
    assert_eq!(model._get_text("N1"), "FALSE");
    assert_eq!(model._get_text("P1"), "a");
    assert_eq!(model._get_text("Q2"), "b");
}
