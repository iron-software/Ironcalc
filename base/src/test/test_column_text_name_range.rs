#![allow(clippy::unwrap_used)]

//! IronXL: a defined name in scope whose text is also a column, such as `PC`, is the name side of
//! the range operator before a cell reference, with or without a sheet: `PC:Sheet2!A2` and
//! `PC:A2`. Two names that refer to each other through the range operator, such as
//! `PA = PB:Sheet2!$A$2` and `PB = PA:Sheet2!$A$3`, give `#CIRC!`. A text without such a name,
//! and two column texts such as `PC:PC`, keep their results.

use crate::expressions::lexer::{Lexer, LexerMode};
use crate::language::get_language;
use crate::locale::get_locale;
use crate::model::{Model, ParsedDefinedName};
use crate::test::util::new_empty_model;

/// The workbook names of the model, in one call.
const NAMES: [(&str, Option<u32>, &str); 13] = [
    ("PA", None, "PB:Sheet2!$A$2"),
    ("PB", None, "PA:Sheet2!$A$3"),
    ("PZ", None, "PZ:Sheet2!$A$2"),
    ("Loop", None, "Loop:Sheet2!$A$2"),
    ("NameA", None, "NameB:Sheet2!$A$2"),
    ("NameB", None, "NameA:Sheet2!$A$3"),
    ("QA", None, "QB+1"),
    ("QB", None, "QA+1"),
    ("PC", None, "Sheet2!$A$1"),
    ("PD", None, "PC:Sheet2!$A$2"),
    ("PE", None, "Sheet1!$A$1"),
    ("Remote", None, "Sheet2!$A$1"),
    ("Span", None, "Sheet2!$A$1:Sheet2!$A$3"),
];

/// A model with `Sheet1` and `Sheet2`. `Sheet1!A1:A2` is 1, 2 and `Sheet2!A1:A3` is 100, 200,
/// 300. The workbook names are [`NAMES`]. The name `PF` of `Sheet2` is `Sheet2!$A$1`.
fn model<'a>() -> Model<'a> {
    let mut model = new_empty_model();
    model.add_sheet("Sheet2").unwrap();
    for (reference, input) in [
        ("Sheet1!A1", "1"),
        ("Sheet1!A2", "2"),
        ("Sheet2!A1", "100"),
        ("Sheet2!A2", "200"),
        ("Sheet2!A3", "300"),
    ] {
        model._set(reference, input);
    }
    for result in model.add_defined_names(&NAMES) {
        result.unwrap();
    }
    model
        .add_defined_name("PF", Some(1), "Sheet2!$A$1")
        .unwrap();
    model
}

/// Checks that each formula, in column `P` of `sheet`, gives its expected text.
fn assert_results(model: &mut Model, sheet: &str, cases: &[(&str, &str)]) {
    for (index, (formula, _)) in cases.iter().enumerate() {
        model._set(&format!("{sheet}!P{}", index + 1), formula);
    }
    model.evaluate();
    for (index, (formula, expected)) in cases.iter().enumerate() {
        assert_eq!(
            model._get_text(&format!("{sheet}!P{}", index + 1)),
            *expected,
            "{sheet}: {formula}"
        );
    }
}

/// What `consume_column_name_side` reads at the start of `formula`, and the text after it.
fn name_side(formula: &str, mode: LexerMode) -> (Option<String>, String) {
    let locale = get_locale("en").unwrap();
    let language = get_language("en").unwrap();
    let mut lexer = Lexer::new(formula, mode, locale, language);
    let found = lexer.consume_column_name_side();
    let rest = formula
        .chars()
        .skip(lexer.get_position() as usize)
        .collect();
    (found, rest)
}

#[test]
fn two_column_names_that_refer_to_each_other_give_a_circular_reference() {
    assert_results(
        &mut model(),
        "Sheet1",
        &[
            ("=SUM(PA)", "#CIRC!"),
            ("=SUM(PB)", "#CIRC!"),
            ("=PA", "#CIRC!"),
        ],
    );
}

#[test]
fn two_column_names_added_one_at_a_time_give_a_circular_reference() {
    // `PB` is not a name when `PA` is added, so the text of `PA` parses as a 3-D reference then.
    let mut model = new_empty_model();
    model.add_sheet("Sheet2").unwrap();
    model._set("Sheet2!A1", "100");
    model
        .add_defined_name("PA", None, "PB:Sheet2!$A$2")
        .unwrap();
    model
        .add_defined_name("PB", None, "PA:Sheet2!$A$3")
        .unwrap();
    assert_results(
        &mut model,
        "Sheet1",
        &[("=SUM(PA)", "#CIRC!"), ("=SUM(PB)", "#CIRC!")],
    );
}

#[test]
fn a_column_name_that_refers_to_itself_gives_a_circular_reference() {
    assert_results(
        &mut model(),
        "Sheet1",
        &[("=SUM(PZ)", "#CIRC!"), ("=SUM(Loop)", "#CIRC!")],
    );
}

#[test]
fn the_formula_of_a_column_name_side_parses() {
    let model = model();
    for name in ["pa", "pb", "pz", "pd"] {
        let parsed = model.parsed_defined_names.get(&(None, name.to_string()));
        assert!(
            matches!(parsed, Some(ParsedDefinedName::Formula(_))),
            "{name}"
        );
    }
}

#[test]
fn a_column_name_before_a_reference_gives_the_range() {
    assert_results(
        &mut model(),
        "Sheet1",
        &[
            ("=SUM(PD)", "300"),
            ("=SUM(PC:Sheet2!A2)", "300"),
            ("=SUM(PC:Sheet2!$A$2)", "300"),
            ("=SUM(pc:Sheet2!A2)", "300"),
            ("=SUM(Pc:Sheet2!A3)", "600"),
            ("=SUM(PC:'Sheet2'!A2)", "300"),
            ("=ROWS(PC:Sheet2!A3)", "3"),
            ("=ISREF(PC:Sheet2!A2)", "TRUE"),
            ("=SUM( PC:Sheet2!A2 , 1)", "301"),
            ("=SUM(PE:A2)", "3"),
            ("=SUM(PE:$A$2)", "3"),
            ("=SUM(PC:A2)", "#VALUE!"),
        ],
    );
}

#[test]
fn a_column_name_of_a_sheet_is_a_name_side_on_its_sheet_only() {
    let mut model = model();
    assert_results(&mut model, "Sheet2", &[("=SUM(PF:A2)", "300")]);
    // On `Sheet1` no name `PF` is in scope, so the text stays a column range that does not parse.
    model._set("Sheet1!P1", "=SUM(PF:A2)");
    model.evaluate();
    assert_eq!(model._get_text("Sheet1!P1"), "#ERROR!");
}

#[test]
fn other_texts_keep_their_results() {
    assert_results(
        &mut model(),
        "Sheet1",
        &[
            ("=SUM(PC)", "100"),
            ("=SUM(PC:PC)", "0"),
            ("=SUM(Sheet2!PC:PC)", "0"),
            ("=COLUMNS(PC:PD)", "2"),
            ("=SUM(NameA)", "#CIRC!"),
            ("=QA", "#CIRC!"),
            ("=SUM(Span)", "600"),
            ("=SUM(Remote:Sheet2!A2)", "300"),
            ("=SUM(Remote:A2)", "#VALUE!"),
            ("=SUM(PQ:Sheet2!A2)", "#REF!"),
            ("=SUM(PQ:A2)", "#ERROR!"),
            ("=SUM(PC:Sheet2!PC)", "#ERROR!"),
        ],
    );
}

#[test]
fn the_text_of_a_column_name_range_parses_again_with_the_same_result() {
    let mut model = model();
    model._set("P1", "=SUM(PC:Sheet2!A2)");
    model.evaluate();
    let text = model._get_formula("P1");
    assert_eq!(text, "=SUM(PC:Sheet2!A2)");
    model._set("P2", &text);
    model.evaluate();
    assert_eq!(model._get_text("P2"), "300");
}

#[test]
fn the_lexer_reads_a_column_text_before_a_cell_reference() {
    for (formula, name, rest) in [
        ("PC:Sheet2!A2", "PC", ":Sheet2!A2"),
        ("pc:A2", "pc", ":A2"),
        ("  XFD:$A$2)", "XFD", ":$A$2)"),
        ("A:'My Sheet'!B3", "A", ":'My Sheet'!B3"),
    ] {
        assert_eq!(
            name_side(formula, LexerMode::A1),
            (Some(name.to_string()), rest.to_string()),
            "{formula}"
        );
    }
}

#[test]
fn the_lexer_moves_nothing_for_other_texts() {
    for formula in [
        "PC:PC",
        "PC:Sheet2!PC",
        "PC:A2:A3",
        "PC",
        "PC A2",
        "XFE:A2",
        "Remote:A2",
        "A1:A2",
        "$PC:A2",
        "PC:",
        "",
    ] {
        assert_eq!(
            name_side(formula, LexerMode::A1),
            (None, formula.to_string()),
            "{formula}"
        );
    }
    assert_eq!(
        name_side("PC:R1C1", LexerMode::R1C1),
        (None, "PC:R1C1".to_string())
    );
}

#[test]
fn the_lexer_reads_no_name_side_after_a_bracket() {
    let locale = get_locale("en").unwrap();
    let language = get_language("en").unwrap();
    let mut lexer = Lexer::new("[1]PC:A2", LexerMode::A1, locale, language);
    for _ in 0..3 {
        lexer.next_token();
    }
    assert_eq!(lexer.consume_column_name_side(), None);
    assert_eq!(lexer.get_position(), 3);
}
