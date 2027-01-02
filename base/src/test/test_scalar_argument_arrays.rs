#![allow(clippy::unwrap_used)]

//! IronXL: a function runs once for each element when an argument that it reads as one value is
//! an array or a multi-cell range, as in Excel 16.0. The expected values come from Excel 16.0 COM
//! (`Formula2`).

use crate::expressions::parser::static_analysis::scalar_argument_positions;
use crate::functions::Function;
use crate::language::get_default_language;
use crate::model::Model;
use crate::test::util::new_empty_model;

/// A model with `D1:D2` = 1.5, 2.5, `E1:E2` = 0, 1 and `G1` = `a"b`. `F1:F2` is empty.
fn model<'a>() -> Model<'a> {
    let mut model = new_empty_model();
    model._set("D1", "1.5");
    model._set("D2", "2.5");
    model._set("E1", "0");
    model._set("E2", "1");
    model._set("G1", "a\"b");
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
fn each_function_of_the_issue_table_lifts_its_scalar_argument() {
    assert_results(&[
        ("=INDEX(ROUND({1.5,2.5},0),1,2)", "3"),
        ("=INDEX(ROUNDUP({1.2,2.2},0),1,2)", "3"),
        ("=INDEX(ROUNDDOWN({1.8,2.8},0),1,2)", "2"),
        ("=INDEX(TRUNC({1.5,2.5}),1,2)", "2"),
        ("=INDEX(LOG({8,4},2),1,2)", "2"),
        ("=INDEX(POWER({2,3},2),1,2)", "9"),
        ("=INDEX(MOD({5,7},3),1,2)", "1"),
        ("=INDEX(QUOTIENT({5,7},2),1,2)", "3"),
        ("=INDEX(CEILING({1.5,2.5},1),1,2)", "3"),
        ("=INDEX(FLOOR({1.5,2.5},1),1,2)", "2"),
        ("=INDEX(MROUND({1.4,2.6},1),1,2)", "3"),
        ("=INDEX(COMBIN({4,5},2),1,2)", "10"),
        ("=INDEX(TRIM({\" a\",\"b \"}),1,2)", "b"),
        ("=INDEX(N({1,2}),1,2)", "2"),
        ("=INDEX(NOT({TRUE,FALSE}),1,2)", "TRUE"),
        ("=INDEX(DEC2BIN({1,2}),1,2)", "10"),
        ("=INDEX(CHAR({65,66}),1,2)", "B"),
        ("=INDEX(CODE({\"A\",\"B\"}),1,2)", "66"),
        ("=INDEX(REPT({\"a\",\"b\"},2),1,2)", "bb"),
        ("=INDEX(SUBSTITUTE({\"ab\",\"cb\"},\"b\",\"x\"),1,2)", "cx"),
        ("=INDEX(FIXED({1,2},1),1,2)", "2.0"),
        ("=INDEX(DOLLAR({1,2}),1,2)", "$2.00"),
        ("=INDEX(ROMAN({1,2}),1,2)", "II"),
        ("=INDEX(BASE({1,2},2),1,2)", "10"),
    ]);
}

#[test]
fn the_other_forms_of_the_issue_give_the_excel_result() {
    assert_results(&[
        ("=SUM(ROUND({1.5,2.5},0))", "5"),
        ("=COUNT(ROUND({1.5,2.5},0))", "2"),
        ("=SUM(ROUND(D1:D2,0))", "5"),
        ("=INDEX(ROUND({1.25,2.5},{0;1}),2,1)", "1.3"),
        (
            "=ROWS(ROUND({1.25,2.5},{0;1}))*10+COLUMNS(ROUND({1.25,2.5},{0;1}))",
            "22",
        ),
        ("=INDEX(ROUND({1.25,2.5},{0,1,2}),1,3)", "#N/A"),
        ("=INDEX(ROUND({1.5,\"x\"},0),1,2)", "#VALUE!"),
        ("=INDEX(ROUND({1.5,2.5},{\"a\",0}),1,1)", "#VALUE!"),
        ("=SUMPRODUCT(ISNUMBER(ROUND({1.5,2.5},0))*1)", "2"),
    ]);
}

#[test]
fn the_functions_that_already_match_keep_their_results() {
    assert_results(&[
        ("=ROUND(1.5,0)", "2"),
        ("=INDEX(INT({1.5,2.5}),1,2)", "2"),
        ("=INDEX(ABS({-1,-2}),1,2)", "2"),
        ("=INDEX(SIGN({-1,2}),1,2)", "1"),
        ("=INDEX(SQRT({1,4}),1,2)", "2"),
        ("=INDEX(EXP({0,0}),1,2)", "1"),
        ("=INDEX(LN({1,1}),1,2)", "0"),
        ("=INDEX(LOG10({10,100}),1,2)", "2"),
        ("=INDEX(EVEN({1,3}),1,2)", "4"),
        ("=INDEX(ODD({2,4}),1,2)", "5"),
        ("=INDEX(FACT({2,3}),1,2)", "6"),
        ("=INDEX(SIN({0,0}),1,2)", "0"),
        ("=INDEX(DEGREES({0,0}),1,2)", "0"),
        ("=INDEX(LEN({\"a\",\"bb\"}),1,2)", "2"),
        ("=INDEX(UPPER({\"a\",\"b\"}),1,2)", "B"),
        ("=INDEX(LEFT({\"ab\",\"cd\"},1),1,2)", "c"),
        ("=INDEX(VALUE({\"1\",\"2\"}),1,2)", "2"),
        ("=INDEX(TEXT({1,2},\"0.0\"),1,2)", "2.0"),
        ("=INDEX(DATE({2020,2021},1,1),1,2)", "44197"),
        ("=INDEX(YEAR({43831,44197}),1,2)", "2021"),
        ("=INDEX(MONTH({43831,43862}),1,2)", "2"),
        ("=INDEX(ISNUMBER({1,\"a\"}),1,2)", "FALSE"),
        ("=INDEX(IF({1,0},1,2),1,2)", "2"),
        ("=INDEX(CHOOSE({1,2},5,6),1,2)", "6"),
        ("=SUM(INT({1.5,2.5}))", "3"),
    ]);
}

#[test]
fn a_row_and_a_column_broadcast_to_the_larger_size() {
    assert_results(&[
        ("=INDEX(ROUND({1.25,2.5},{0;1}),1,1)", "1"),
        ("=INDEX(ROUND({1.25,2.5},{0;1}),1,2)", "3"),
        ("=INDEX(ROUND({1.25,2.5},{0;1}),2,1)", "1.3"),
        ("=INDEX(ROUND({1.25,2.5},{0;1}),2,2)", "2.5"),
        ("=ROWS(ROUND({1.25,2.5},{0;1}))", "2"),
        ("=COLUMNS(ROUND({1.25,2.5},{0;1}))", "2"),
        ("=ROWS(ROUND({1.25;2.5},0))", "2"),
        ("=COLUMNS(ROUND({1.25;2.5},0))", "1"),
    ]);
}

#[test]
fn a_position_outside_an_array_gives_not_available() {
    assert_results(&[
        ("=INDEX(ROUND({1.25,2.5},{0,1,2}),1,1)", "1"),
        ("=INDEX(ROUND({1.25,2.5},{0,1,2}),1,2)", "2.5"),
        ("=INDEX(ROUND({1.25,2.5},{0,1,2}),1,3)", "#N/A"),
        ("=COLUMNS(ROUND({1.25,2.5},{0,1,2}))", "3"),
        ("=INDEX(ROUND({1.25;2.5;3},{0;1}),3,1)", "#N/A"),
        ("=INDEX(ROUND({1,2;3,4},{0,1,2}),2,3)", "#N/A"),
    ]);
}

#[test]
fn a_range_argument_lifts_with_a_reference_for_each_cell() {
    assert_results(&[
        ("=SUM(ROUND(D1:D2,0))", "5"),
        ("=INDEX(ROUND(D1:D2,0),2,1)", "3"),
        ("=INDEX(ROUND(D1:D2,E1:E2),2,1)", "2.5"),
        ("=ROWS(ROUND(D1:D2,0))", "2"),
        // An empty cell of a range is an empty cell for the function.
        ("=INDEX(ISBLANK(F1:F2),1,1)", "TRUE"),
        ("=INDEX(ROUND(F1:F2,0),1,1)", "0"),
        // An empty element of an array is an empty argument for the function.
        ("=INDEX(LEN(VSTACK(F1:F2)),1,1)", "0"),
        ("=INDEX(ROUND(VSTACK(F1:F2),0),2,1)", "0"),
        // A range of one cell is one value.
        ("=ROUND(D2:D2,0)", "3"),
    ]);
}

#[test]
fn an_element_that_cannot_be_read_gives_its_own_error() {
    assert_results(&[
        ("=INDEX(ROUND({1.5,\"x\"},0),1,1)", "2"),
        ("=INDEX(ROUND({1.5,\"x\"},0),1,2)", "#VALUE!"),
        ("=INDEX(ROUND({1.5,2.5},{\"a\",0}),1,1)", "#VALUE!"),
        ("=INDEX(ROUND({1.5,2.5},{\"a\",0}),1,2)", "3"),
        ("=INDEX(ROUND({1.5,#DIV/0!},0),1,2)", "#DIV/0!"),
        ("=INDEX(ROUND({1.5,#DIV/0!},0),1,1)", "2"),
        // A text element with a quote keeps the quote.
        ("=INDEX(LEN(G1:G2),1,1)", "3"),
        ("=INDEX(TRIM(G1:G2&\"\"),1,1)", "a\"b"),
        ("=INDEX(LEN(G1:G2&\"\"),1,1)", "3"),
    ]);
}

#[test]
fn a_scalar_argument_that_is_not_an_array_keeps_its_result() {
    assert_results(&[
        // A function with an unknown static result that gives one value.
        ("=ROUND(INDEX({1.25,2.5},1,2),0)", "3"),
        ("=TRIM(INDEX({\" a \",\"b\"},1,1))", "a"),
        ("=NOT(INDEX({TRUE,FALSE},1,2))", "TRUE"),
        ("=ROUND(INDEX(D1:D2,2,1),0)", "3"),
        ("=ROUND(INDEX({1,2},1,3),0)", "#REF!"),
        ("=ROUND(INDEX(F1:F2,1,1),0)", "0"),
        // An empty argument.
        ("=ROUND(D1,IF(INDEX({1},1,1),))", "2"),
        // A reference that INDEX or a defined name gives stays a reference.
        ("=ISFORMULA(INDEX(Z1:Z2,1))", "TRUE"),
        ("=ISBLANK(INDEX(F1:F2,1))", "TRUE"),
    ]);
}

#[test]
fn an_element_call_that_gives_an_array_gives_its_first_element() {
    assert_results(&[
        ("=INDEX(SEQUENCE({2,3}),1,2)", "1"),
        ("=COLUMNS(SEQUENCE({2,3}))", "2"),
    ]);
}

#[test]
fn a_list_or_a_reference_argument_does_not_lift() {
    assert_results(&[
        // The holidays of WORKDAY are a list.
        ("=WORKDAY(44560,1,{44561,44564})", "44565"),
        ("=WORKDAY.INTL(44560,1,1,{44561,44564})", "44565"),
        // The reference of CELL gives its first cell.
        ("=CELL(\"address\",D1:D2)", "$D$1"),
        // The lift applies to the scalar arguments only.
        (
            "=INDEX(WORKDAY({44560,44561},1,{44561,44564}),1,2)",
            "44565",
        ),
    ]);
}

#[test]
fn a_volatile_argument_runs_one_time() {
    let mut model = model();
    // Each element of the lift reads the same value of RAND().
    model._set(
        "A1",
        "=LET(r,ROUND(RAND()+{0,0},9),INDEX(r,1,1)=INDEX(r,1,2))",
    );
    model._set("A2", "=ROUND(RAND()*0+INDEX({1.5,2.5},1,2),0)");
    model.evaluate();
    assert_eq!(model._get_text("A1"), "TRUE");
    assert_eq!(model._get_text("A2"), "3");
}

#[test]
fn the_result_spills_from_one_cell() {
    let mut model = model();
    model._set("A1", "=ROUND({1.5,2.5},0)");
    model._set("A3", "=ROUND(D1:D2,0)");
    model.evaluate();
    assert_eq!(model._get_text("A1"), "2");
    assert_eq!(model._get_text("B1"), "3");
    assert_eq!(model._get_text("A3"), "2");
    assert_eq!(model._get_text("A4"), "3");
}

#[test]
fn an_element_call_that_gives_a_reference_or_an_array_gives_one_value() {
    assert_results(&[
        // OFFSET gives a reference to one cell for each element.
        ("=INDEX(OFFSET(D1,{0,1},0),1,2)", "2.5"),
        ("=SUM(OFFSET(D1,{0,1},0))", "4"),
    ]);
}

/// The smallest argument count with a valid signature and a scalar argument, and the scalar
/// positions for that count.
fn scalar_positions(function: &Function) -> Option<(usize, Vec<usize>)> {
    (0..=8).find_map(|arg_count| {
        let positions = scalar_argument_positions(function, arg_count);
        let scalars: Vec<usize> = positions
            .iter()
            .enumerate()
            .filter(|(_, &scalar)| scalar)
            .map(|(index, _)| index)
            .collect();
        if scalars.is_empty() {
            None
        } else {
            Some((arg_count, scalars))
        }
    })
}

#[test]
fn no_function_with_a_scalar_argument_gives_not_implemented_for_an_array() {
    let language = get_default_language();
    let mut checked = 0;
    for function in Function::into_iter() {
        let Some((arg_count, scalars)) = scalar_positions(&function) else {
            continue;
        };
        let name = function.to_localized_name(language);
        for position in scalars {
            let args: Vec<&str> = (0..arg_count)
                .map(|index| if index == position { "{1,2}" } else { "1" })
                .collect();
            let formula = format!("={name}({})", args.join(","));
            let mut model = new_empty_model();
            model._set("A1", &formula);
            model.evaluate();
            for cell in ["A1", "B1"] {
                assert_ne!(model._get_text(cell), "#N/IMPL!", "{formula} in {cell}");
            }
            checked += 1;
        }
    }
    // The signature table has scalar arguments for most of the functions.
    assert!(checked > 300, "{checked}");
}
