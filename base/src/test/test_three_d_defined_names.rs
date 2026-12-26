#![allow(clippy::unwrap_used)]

//! IronXL: a defined name whose formula is one 3-D reference, such as the name of
//! `Sheet1:Sheet2!$A$1`, is that 3-D reference in a function that takes a 3-D reference, as in
//! Excel. So `=SUM(ThreeD)` gives the sum over each sheet of the span. The name in every other
//! place gives `#VALUE!`, as the 3-D reference does, and an end that no sheet has gives `#REF!`.

use crate::cell::CellValue;
use crate::model::Model;
use crate::test::util::new_empty_model;

/// A model with the sheets `Sheet1`, `Sheet2`, and `Other`, with `A1` = 1, 100, and 1000, and
/// `B1` = 2, 200, and 2000. Then the `names` are added, the `inputs` are set, and the model is
/// evaluated.
fn model_with<'a>(names: &[(&str, Option<u32>, &str)], inputs: &[(&str, &str)]) -> Model<'a> {
    let mut model = new_empty_model();
    model.add_sheet("Sheet2").unwrap();
    model.add_sheet("Other").unwrap();
    for (sheet, (a1, b1)) in [("1", "2"), ("100", "200"), ("1000", "2000")]
        .iter()
        .enumerate()
    {
        model
            .set_user_input(sheet as u32, 1, 1, a1.to_string())
            .unwrap();
        model
            .set_user_input(sheet as u32, 1, 2, b1.to_string())
            .unwrap();
    }
    for result in model.add_defined_names(names) {
        result.unwrap();
    }
    for (reference, input) in inputs {
        model._set(reference, input);
    }
    model.evaluate();
    model
}

/// The value of a cell as a text: a number with its digits, an error with its code.
fn value(model: &Model, reference: &str) -> String {
    match model.get_cell_value_by_ref(reference).unwrap() {
        CellValue::Number(number) => format!("{number}"),
        CellValue::String(text) => text,
        CellValue::Boolean(boolean) => format!("{boolean}"),
        CellValue::None => String::new(),
    }
}

#[test]
fn a_workbook_name_of_a_3d_reference_is_a_3d_argument() {
    let model = model_with(
        &[
            ("ThreeD", None, "Sheet1:Sheet2!$A$1"),
            ("Quoted", None, "'Sheet1:Sheet2'!$A$1"),
            ("Equal", None, "=Sheet1:Sheet2!$A$1"),
            ("Area", None, "Sheet1:Other!$A$1:$B$1"),
            ("Reversed", None, "Sheet2:Sheet1!$A$1"),
        ],
        &[
            ("Other!C1", "=SUM(ThreeD)"),
            ("Other!C2", "=SUM(Sheet1:Sheet2!A1)"),
            ("Other!C3", "=SUM(Quoted)"),
            ("Other!C4", "=SUM(Equal)"),
            ("Other!C5", "=COUNT(ThreeD)"),
            ("Other!C6", "=AVERAGE(ThreeD)"),
            ("Other!C7", "=MAX(ThreeD)"),
            ("Other!C8", "=MIN(ThreeD)"),
            ("Other!C9", "=SUM(Area)"),
            ("Other!C10", "=SUM(Reversed)"),
            ("Other!C11", "=SUM(ThreeD,Sheet1!B1,10)"),
            ("Other!C12", "=PRODUCT(threed)"),
            ("Other!C13", "=COUNTA(ThreeD)"),
        ],
    );
    assert_eq!(value(&model, "Other!C1"), "101");
    assert_eq!(value(&model, "Other!C2"), "101");
    assert_eq!(value(&model, "Other!C3"), "101");
    assert_eq!(value(&model, "Other!C4"), "101");
    assert_eq!(value(&model, "Other!C5"), "2");
    assert_eq!(value(&model, "Other!C6"), "50.5");
    assert_eq!(value(&model, "Other!C7"), "100");
    assert_eq!(value(&model, "Other!C8"), "1");
    assert_eq!(value(&model, "Other!C9"), "3303");
    assert_eq!(value(&model, "Other!C10"), "101");
    assert_eq!(value(&model, "Other!C11"), "113");
    assert_eq!(value(&model, "Other!C12"), "100");
    assert_eq!(value(&model, "Other!C13"), "2");
}

#[test]
fn a_sheet_name_of_a_3d_reference_is_a_3d_argument() {
    let model = model_with(
        &[("Local", Some(0), "Sheet1:Sheet2!$A$1")],
        &[
            ("Sheet1!C1", "=SUM(Local)"),
            ("Other!C1", "=SUM(Sheet1!Local)"),
            ("Other!C2", "=AVERAGE(Sheet1!Local)"),
            ("Other!C3", "=SUM(Local)"),
        ],
    );
    assert_eq!(value(&model, "Sheet1!C1"), "101");
    assert_eq!(value(&model, "Other!C1"), "101");
    assert_eq!(value(&model, "Other!C2"), "50.5");
    // The name has the scope of Sheet1, so Other has no name Local.
    assert_eq!(value(&model, "Other!C3"), "#NAME?");
}

#[test]
fn a_3d_name_outside_a_3d_function_gives_value_error() {
    let model = model_with(
        &[("ThreeD", None, "Sheet1:Sheet2!$A$1")],
        &[
            ("Other!C1", "=ThreeD"),
            ("Other!C2", "=ThreeD+1"),
            ("Other!C3", "=Sheet1:Sheet2!A1"),
            ("Other!C4", "=ABS(ThreeD)"),
            ("Other!C5", "=SUMSQ(ThreeD)"),
        ],
    );
    assert_eq!(value(&model, "Other!C1"), "#VALUE!");
    assert_eq!(value(&model, "Other!C2"), "#VALUE!");
    assert_eq!(value(&model, "Other!C3"), "#VALUE!");
    assert_eq!(value(&model, "Other!C4"), "#VALUE!");
    assert_eq!(value(&model, "Other!C5"), "#VALUE!");
}

#[test]
fn a_3d_name_with_an_end_that_is_not_a_sheet_gives_ref_error() {
    let model = model_with(
        &[
            ("Gone", None, "Sheet1:Gone!$A$1"),
            ("ThreeD", None, "Sheet1:Sheet2!$A$1"),
        ],
        &[
            ("Other!C1", "=SUM(Gone)"),
            ("Other!C2", "=SUM(Sheet1:Gone!A1)"),
            ("Other!C3", "=SUM(ThreeD,Gone)"),
        ],
    );
    assert_eq!(value(&model, "Other!C1"), "#REF!");
    assert_eq!(value(&model, "Other!C2"), "#REF!");
    assert_eq!(value(&model, "Other!C3"), "#REF!");
}

#[test]
fn a_name_of_another_formula_keeps_its_value_in_a_3d_function() {
    let model = model_with(
        &[
            ("Cell", None, "Sheet2!$A$1"),
            ("Area", None, "Sheet1!$A$1:$B$1"),
            ("Rate", None, "0.5"),
            ("Sum", None, "SUM(Sheet1:Sheet2!$A$1)"),
            ("Remote", Some(0), "Sheet1!$B$1"),
        ],
        &[
            ("Other!C1", "=SUM(Cell,Area,Rate,Sum)"),
            ("Other!C2", "=SUM(Sheet1:Sheet2!A1,Cell)"),
            ("Sheet1!C1", "=SUM(Remote:Sheet2!$A$2)"),
            ("Other!C3", "=SUM(Missing)"),
        ],
    );
    assert_eq!(value(&model, "Other!C1"), "204.5");
    assert_eq!(value(&model, "Other!C2"), "201");
    // `Remote:Sheet2!$A$2` is the name `Remote`, the range operator, and `Sheet2!$A$2`, as before.
    assert_eq!(value(&model, "Sheet1!C1"), "#VALUE!");
    assert_eq!(value(&model, "Other!C3"), "#NAME?");
}

#[test]
fn a_3d_name_follows_its_cells_and_its_span() {
    let mut model = model_with(
        &[("ThreeD", None, "Sheet1:Sheet2!$A$1")],
        &[("Other!C1", "=SUM(ThreeD)")],
    );
    assert_eq!(value(&model, "Other!C1"), "101");
    model.set_user_input(1, 1, 1, "350".to_string()).unwrap();
    model.evaluate();
    assert_eq!(value(&model, "Other!C1"), "351");
    // A new sheet between the ends joins the span.
    model.insert_sheet("Middle", 1, None).unwrap();
    model.set_user_input(1, 1, 1, "5".to_string()).unwrap();
    model.evaluate();
    assert_eq!(value(&model, "Other!C1"), "356");
}
