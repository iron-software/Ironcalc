#![allow(clippy::panic)]

// IronXL: a token that cannot start an operand gives a parse error at the position of its first character, after the
// white space before it. The position is 0-based and counts characters.

use std::collections::HashMap;

use crate::expressions::parser::tests::utils::new_parser;
use crate::expressions::parser::Node;
use crate::expressions::types::CellReferenceRC;

fn parse_error(formula: &str) -> (usize, String) {
    let cell_reference = CellReferenceRC {
        sheet: "Sheet1".to_string(),
        row: 1,
        column: 1,
    };
    let mut parser = new_parser(vec!["Sheet1".to_string()], vec![], HashMap::new());
    match parser.parse(formula, &cell_reference) {
        Node::ParseErrorKind {
            position, message, ..
        } => (position, message),
        node => panic!("{formula} parses: {node:?}"),
    }
}

fn assert_parse_errors(cases: &[(&str, usize, &str)]) {
    for (formula, position, message) in cases {
        assert_eq!(
            parse_error(formula),
            (*position, message.to_string()),
            "{formula}"
        );
    }
}

#[test]
fn an_unexpected_token_after_an_operator_gives_its_position() {
    assert_parse_errors(&[
        ("A2+B2+C2+)", 9, "Unexpected token: 'RightParenthesis'"),
        ("A2+)", 3, "Unexpected token: 'RightParenthesis'"),
        ("1+)", 2, "Unexpected token: 'RightParenthesis'"),
        ("SUM(1)+)", 7, "Unexpected token: 'RightParenthesis'"),
        ("#REF!+)", 6, "Unexpected token: 'RightParenthesis'"),
        ("(1+))", 3, "Unexpected token: 'RightParenthesis'"),
        ("SUM(1+)", 6, "Unexpected token: 'RightParenthesis'"),
    ]);
}

#[test]
fn each_unexpected_token_kind_gives_its_position() {
    assert_parse_errors(&[
        ("1+=2", 2, "Unexpected token: 'COMPARE'"),
        ("1+<>2", 2, "Unexpected token: 'COMPARE'"),
        ("1+*2", 2, "Unexpected token: 'PRODUCT'"),
        ("1+/2", 2, "Unexpected token: 'PRODUCT'"),
        ("1+^2", 2, "Unexpected token: 'POWER'"),
        ("1+%", 2, "Unexpected token: 'Percent'"),
        ("1+,", 2, "Unexpected token: 'Comma'"),
        ("1+;", 2, "Unexpected token: 'Semicolon'"),
        ("1+\\", 2, "Unexpected token: 'Backslash'"),
        ("1+}", 2, "Unexpected token: 'RightBrace'"),
        ("1+]", 2, "Unexpected token: 'RightBracket'"),
        ("1+:", 2, "Unexpected token: 'Colon'"),
        ("1+!", 2, "Unexpected token: 'Bang'"),
        ("1+&", 2, "Unexpected token: 'And'"),
        ("1+#", 2, "Unexpected token: 'Spill'"),
        ("1+[", 2, "Unexpected token: '['"),
    ]);
}

#[test]
fn white_space_before_an_unexpected_token_does_not_count() {
    assert_parse_errors(&[
        ("1+  )", 4, "Unexpected token: 'RightParenthesis'"),
        ("1+\t)", 3, "Unexpected token: 'RightParenthesis'"),
        (" )", 1, "Unexpected token: 'RightParenthesis'"),
    ]);
}

#[test]
fn the_position_counts_characters_not_bytes() {
    assert_parse_errors(&[("\"é\"+)", 4, "Unexpected token: 'RightParenthesis'")]);
}

#[test]
fn an_unexpected_token_at_the_start_gives_position_zero() {
    assert_parse_errors(&[
        (")", 0, "Unexpected token: 'RightParenthesis'"),
        ("=1", 0, "Unexpected token: 'COMPARE'"),
        ("*5", 0, "Unexpected token: 'PRODUCT'"),
    ]);
}
