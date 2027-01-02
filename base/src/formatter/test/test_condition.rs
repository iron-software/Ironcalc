#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

use crate::formatter::lexer::{Compare, Lexer, Token};

#[test]
fn condition() {
    let mut lexer = Lexer::new("[<100]");
    let token = lexer.next_token();
    assert!(matches!(token, Token::Condition(Compare::LessThan, 100.0)));
}

#[test]
fn condition_negative() {
    let mut lexer = Lexer::new("[>-100]");
    let token = lexer.next_token();
    assert!(matches!(
        token,
        Token::Condition(Compare::GreaterThan, -100.0)
    ));
    assert!(matches!(lexer.next_token(), Token::EOF));
}

#[test]
fn condition_period() {
    let mut lexer = Lexer::new("[<=.5]");
    let token = lexer.next_token();
    assert!(matches!(
        token,
        Token::Condition(Compare::LessOrEqualThan, 0.5)
    ));
    assert!(matches!(lexer.next_token(), Token::EOF));
}

#[test]
fn condition_scientific() {
    let mut lexer = Lexer::new("[<=-1.5E2]");
    let token = lexer.next_token();
    assert!(matches!(
        token,
        Token::Condition(Compare::LessOrEqualThan, -150.0)
    ));
    assert!(matches!(lexer.next_token(), Token::EOF));
}

#[test]
fn condition_invalid() {
    let mut lexer = Lexer::new("[<abc]");
    let token = lexer.next_token();
    assert!(matches!(token, Token::ILLEGAL));
    assert!(matches!(lexer.next_token(), Token::EOF));
}

// IronXL: Excel reads `<>` (not equal) in a condition.
#[test]
fn condition_not_equal() {
    let mut lexer = Lexer::new("[<>5]");
    let token = lexer.next_token();
    assert!(matches!(token, Token::Condition(Compare::NotEqual, 5.0)));
    assert!(matches!(lexer.next_token(), Token::EOF));
    let mut lexer = Lexer::new("[<>-2.5]");
    assert!(matches!(
        lexer.next_token(),
        Token::Condition(Compare::NotEqual, -2.5)
    ));
}

#[test]
fn condition_not_equal_holds_for_each_other_value() {
    assert!(Compare::NotEqual.holds(6.0, 5.0));
    assert!(Compare::NotEqual.holds(-3.0, 5.0));
    assert!(!Compare::NotEqual.holds(5.0, 5.0));
}

#[test]
fn condition_not_equal_invalid() {
    for code in ["[<>abc]", "[><5]", "[<<5]", "[<>5"] {
        let mut lexer = Lexer::new(code);
        assert!(matches!(lexer.next_token(), Token::ILLEGAL), "{code}");
    }
    // `<=` and `<` keep their meaning.
    let mut lexer = Lexer::new("[<=5]");
    assert!(matches!(
        lexer.next_token(),
        Token::Condition(Compare::LessOrEqualThan, 5.0)
    ));
    let mut lexer = Lexer::new("[<5]");
    assert!(matches!(
        lexer.next_token(),
        Token::Condition(Compare::LessThan, 5.0)
    ));
}

#[test]
fn elapsed_time() {
    let mut lexer = Lexer::new("[hh]:mm:ss");
    let token = lexer.next_token();
    assert!(matches!(token, Token::ElapsedHourPadded));
    let token = lexer.next_token();
    assert!(matches!(token, Token::Literal(':')));
    let token = lexer.next_token();
    // We can't distinguish between minute and month here
    assert!(matches!(token, Token::MonthPadded));
    let token = lexer.next_token();
    assert!(matches!(token, Token::Literal(':')));
    let token = lexer.next_token();
    assert!(matches!(token, Token::SecondPadded));
    assert!(matches!(lexer.next_token(), Token::EOF));
}

#[test]
fn elapsed_hour() {
    let mut lexer = Lexer::new("[H]");
    let token = lexer.next_token();
    assert!(matches!(token, Token::ElapsedHour));
    assert!(matches!(lexer.next_token(), Token::EOF));
}

#[test]
fn elapsed_minute() {
    let mut lexer = Lexer::new("[M]");
    let token = lexer.next_token();
    assert!(matches!(token, Token::ElapsedMinute));
    assert!(matches!(lexer.next_token(), Token::EOF));
}

#[test]
fn elapsed_second() {
    let mut lexer = Lexer::new("[S]");
    let token = lexer.next_token();
    assert!(matches!(token, Token::ElapsedSecond));
    assert!(matches!(lexer.next_token(), Token::EOF));
}

#[test]
fn elapsed_minute_padded() {
    let mut lexer = Lexer::new("[MM]");
    let token = lexer.next_token();
    assert!(matches!(token, Token::ElapsedMinutePadded));
    assert!(matches!(lexer.next_token(), Token::EOF));
}

#[test]
fn elapsed_second_padded() {
    let mut lexer = Lexer::new("[SS]");
    let token = lexer.next_token();
    assert!(matches!(token, Token::ElapsedSecondPadded));
    assert!(matches!(lexer.next_token(), Token::EOF));
}

#[test]
fn too_many_h() {
    let mut lexer = Lexer::new("[HHH]");
    let token = lexer.next_token();
    assert!(matches!(token, Token::ILLEGAL));
    assert!(matches!(lexer.next_token(), Token::EOF));
}

// IronXL: a condition with no number, or with only white space after the comparator, has the
// limit 0, as Excel 16.0 reads `[<]0` and `[< ]0`.
#[test]
fn condition_without_a_number_has_the_limit_zero() {
    let cases = [
        ("[<]", Compare::LessThan),
        ("[<=]", Compare::LessOrEqualThan),
        ("[>]", Compare::GreaterThan),
        ("[>=]", Compare::GreaterOrEqualThan),
        ("[=]", Compare::Equal),
        ("[<>]", Compare::NotEqual),
        ("[< ]", Compare::LessThan),
        ("[<=  ]", Compare::LessOrEqualThan),
        ("[<> ]", Compare::NotEqual),
    ];
    for (code, compare) in cases {
        let mut lexer = Lexer::new(code);
        let token = lexer.next_token();
        assert!(
            matches!(token, Token::Condition(found, limit) if found == compare && limit == 0.0),
            "{code}"
        );
        assert!(matches!(lexer.next_token(), Token::EOF), "{code}");
    }
}

#[test]
fn condition_with_white_space_before_a_number_is_invalid() {
    for code in ["[< 5]", "[<= -1]", "[< x]", "[<5 ]"] {
        let mut lexer = Lexer::new(code);
        assert!(matches!(lexer.next_token(), Token::ILLEGAL), "{code}");
    }
}

#[test]
fn condition_holds_for_negative_values_only() {
    assert!(Compare::LessThan.holds_for_negative_values_only(0.0));
    assert!(Compare::LessThan.holds_for_negative_values_only(-1.0));
    assert!(!Compare::LessThan.holds_for_negative_values_only(0.5));
    assert!(!Compare::LessOrEqualThan.holds_for_negative_values_only(0.0));
    assert!(Compare::LessOrEqualThan.holds_for_negative_values_only(-1.0));
    assert!(Compare::Equal.holds_for_negative_values_only(-6.0));
    assert!(!Compare::Equal.holds_for_negative_values_only(0.0));
    assert!(!Compare::GreaterThan.holds_for_negative_values_only(-10.0));
    assert!(!Compare::GreaterOrEqualThan.holds_for_negative_values_only(-10.0));
    assert!(!Compare::NotEqual.holds_for_negative_values_only(-6.0));
}

#[test]
fn condition_drops_the_sign_when_not_met() {
    assert!(Compare::GreaterThan.drops_the_sign_when_not_met(0.0));
    assert!(Compare::GreaterOrEqualThan.drops_the_sign_when_not_met(0.0));
    assert!(Compare::LessThan.drops_the_sign_when_not_met(-10.0));
    assert!(Compare::LessOrEqualThan.drops_the_sign_when_not_met(-1.0));
    assert!(Compare::NotEqual.drops_the_sign_when_not_met(-6.0));
    assert!(!Compare::Equal.drops_the_sign_when_not_met(0.0));
    assert!(!Compare::GreaterThan.drops_the_sign_when_not_met(1.0));
    assert!(!Compare::LessThan.drops_the_sign_when_not_met(5.0));
}
