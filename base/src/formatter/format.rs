use chrono::Datelike;

use crate::{locale::Locale, number_format::to_precision};

use super::{
    dates::{
        date_of_serial, date_text_serial, weekday_of_serial, DateSystem, DATE_OUT_OF_RANGE_MESSAGE,
    },
    lexer::{Compare, Lexer, Token},
    parser::{FractionPart, ParsePart, Parser, TextToken},
};

const SECONDS_PER_DAY: i64 = 86_400;

/// IronXL: the serial `value` as a count of units, rounded to the nearest unit. A day has
/// `units_per_day` units.
fn whole_units(value: f64, units_per_day: i64) -> i64 {
    (value * units_per_day as f64).round() as i64
}

/// IronXL: true when a date or time section can show the serial `value` with the rounded `day`:
/// the value is not negative, and the value and the day are not after 31 December 9999.
fn is_shown_serial(value: f64, day: i64, date_system: DateSystem) -> bool {
    let end = date_system.maximum_serial() as i64 + 1;
    (0.0..end as f64).contains(&value) && day < end
}

/// IronXL: true for a token that shows a part of the time of day or an elapsed time.
fn is_time_token(token: &TextToken) -> bool {
    matches!(
        token,
        TextToken::Hour
            | TextToken::HourPadded
            | TextToken::Minute
            | TextToken::MinutePadded
            | TextToken::Second
            | TextToken::SecondPadded
            | TextToken::ElapsedHour
            | TextToken::ElapsedHourPadded
            | TextToken::ElapsedMinute
            | TextToken::ElapsedMinutePadded
            | TextToken::ElapsedSecond
            | TextToken::ElapsedSecondPadded
            | TextToken::AMPM
            | TextToken::AP(_)
    )
}

pub struct Formatted {
    pub color: Option<i32>,
    pub text: String,
    pub error: Option<String>,
}

/// Returns the vector of chars of the fractional part of a *positive* number:
/// 3.1415926 ==> ['1', '4', '1', '5', '9', '2', '6']
fn get_fract_part(value: f64, precision: i32, int_len: usize) -> Vec<char> {
    let b = format!("{:.1$}", value.fract(), precision as usize)
        .chars()
        .collect::<Vec<char>>();
    let l = b.len() - 1;
    let mut last_non_zero = b.len() - 1;
    for i in 0..l {
        if b[l - i] != '0' {
            last_non_zero = l - i + 1;
            break;
        }
    }
    if last_non_zero < 2 {
        return vec![];
    }
    let max_len = if int_len > 15 {
        2_usize
    } else {
        15_usize - int_len + 1
    };
    let last_non_zero = usize::min(last_non_zero, max_len + 1);
    b[2..last_non_zero].to_vec()
}

/// IronXL: `value` rounded to `decimals` digits after the point, half away from zero. The
/// rounding reads the 15 significant digits of the value, as Excel does, so 1.005 rounds to 1.01.
/// A value with 15 or more digits up to that place does not change. A section with no exponent
/// takes its digits from `shifted_digits`; this value only serves `@` in a section with digits.
fn rounded(value: f64, decimals: i32) -> f64 {
    let scale = 10.0_f64.powi(decimals);
    let scaled = to_precision(value * scale, 15);
    if scaled.abs() >= 1.0e15 {
        return value;
    }
    to_precision(scaled.round() / scale, 15)
}

/// IronXL: the significant digits of `text`, a `{:e}` text, and its exponent.
fn exponent_digits(text: &str) -> (Vec<u8>, i32) {
    let (mantissa, exponent) = text.split_once('e').unwrap_or((text, "0"));
    let digits = mantissa
        .bytes()
        .filter(u8::is_ascii_digit)
        .map(|digit| digit - b'0')
        .collect();
    (digits, exponent.parse().unwrap_or_default())
}

// IronXL: more digits than the exact decimal text of any double has (at most 767), so `{:.800e}`
// gives the exact value, then zeros.
const EXACT_DIGITS: usize = 800;

/// IronXL: the 15 significant digits of `size`, a positive finite value, as Excel reads them, and
/// the exponent of the first digit. A value above the half rounds up. An exact tie at the 16th
/// significant digit rounds toward zero, as Excel 16 does: the exact double 1234567890123445 gives
/// 1.23456789012344e15 and 1234567890123435 gives 1.23456789012343e15. Rust `{:.14e}` rounds an
/// exact tie half to even, so it gives 1.23456789012344e15 for the second. Only a 16th digit of 5
/// can be such a tie, so only then the exact digits are read.
fn fifteen_digits(size: f64) -> (Vec<u8>, i32) {
    let rounded = exponent_digits(&format!("{size:.14e}"));
    let (sixteen, _) = exponent_digits(&format!("{size:.15e}"));
    if sixteen.len() != 16 || sixteen[15] != 5 {
        return rounded;
    }
    let (mut exact, exponent) = exponent_digits(&format!("{size:.EXACT_DIGITS$e}"));
    if exact.len() < 16 || exact[15] != 5 || exact[16..].iter().any(|digit| *digit != 0) {
        return rounded;
    }
    // An exact tie: keep the 15 digits.
    exact.truncate(15);
    (exact, exponent)
}

/// IronXL: the whole digits and the digits after the point of the size of `value` times 10 to the
/// `shift`, rounded to `decimals` digits after the point, half away from zero. The digits are the
/// 15 significant digits of the value, as Excel reads them, then zeros, and the shift only moves
/// the point. Every number section with no exponent reads its digits here, also with a shift of 0,
/// so 12345678901234567 with `0` shows `12345678901234600`. A percent or a comma scale adds no
/// digit noise and never gives inf: 1.7976931348623157E308 with `0%` shows `179769313486232`, then
/// 296 zeros, and with `0` it shows `179769313486232`, then 294 zeros. A zero whole part gives no whole digit, and
/// the digits after the point lose their trailing zeros, as `get_fract_part` gives them.
fn shifted_digits(value: f64, shift: i32, decimals: i32) -> (Vec<char>, Vec<char>) {
    let size = value.abs();
    if size == 0.0 {
        return (vec![], vec![]);
    }
    let (mut digits, exponent) = fifteen_digits(size);
    // The count of the digits before the point.
    let mut point = exponent + shift + 1;
    let kept = point + decimals;
    if kept < digits.len() as i32 {
        if kept < 0 {
            return (vec![], vec![]);
        }
        let round_up = digits[kept as usize] >= 5;
        digits.truncate(kept as usize);
        if round_up {
            let mut at = digits.len();
            loop {
                if at == 0 {
                    digits.insert(0, 1);
                    point += 1;
                    break;
                }
                at -= 1;
                if digits[at] == 9 {
                    digits[at] = 0;
                } else {
                    digits[at] += 1;
                    break;
                }
            }
        }
    }
    let digit = |d: &u8| char::from(b'0' + d);
    let length = digits.len() as i32;
    let mut whole: Vec<char> = vec![];
    if point > 0 {
        whole.extend(digits[..point.min(length) as usize].iter().map(digit));
        whole.extend(std::iter::repeat_n('0', (point - length).max(0) as usize));
    }
    let mut fraction: Vec<char> = std::iter::repeat_n('0', (-point).max(0) as usize).collect();
    if point < length {
        fraction.extend(digits[point.max(0) as usize..].iter().map(digit));
    }
    while fraction.last() == Some(&'0') {
        fraction.pop();
    }
    if whole.iter().all(|c| *c == '0') {
        whole.clear();
    }
    (whole, fraction)
}

/// IronXL: the mantissa of `value` for a scientific section, with its sign, and the exponent.
/// `whole` and `decimals` are the counts of the digit placeholders before and after the point.
/// The exponent is a multiple of `whole`, as Excel shows `##0.0E+0`. With no digit placeholder
/// before the point, the mantissa is from 0.1 to below 1, as Excel shows `.0E+0`. The mantissa
/// and the exponent come from the 15 significant digits of the value, as the display text of
/// IronXL reads them, so -9.25E-310 (stored as 9.24999999999998E-310) with `0.0E+0` shows
/// `-9.2E-310`. The mantissa rounds to `decimals` digits, and a carry moves the exponent, so
/// 9.999 with `0.00E+00` shows `1.00E+01`. Zero has the exponent 0.
fn scientific(value: f64, whole: i32, decimals: i32) -> (f64, i32) {
    let size = value.abs();
    if size == 0.0 {
        return (0.0, 0);
    }
    let whole = whole.max(i32::from(decimals == 0));
    let step = whole.max(1);
    let form = format!("{size:.14e}");
    let (_, exponent) = form.split_once('e').unwrap_or_default();
    let mut exponent: i32 = exponent.parse().unwrap_or_default();
    exponent -= exponent.rem_euclid(step);
    if whole == 0 {
        exponent += 1;
    }
    let mut mantissa = rounded(scaled(&form, exponent), decimals);
    if mantissa >= 10.0_f64.powi(whole) {
        exponent += step;
        mantissa = rounded(scaled(&form, exponent), decimals);
    }
    (mantissa.copysign(value), exponent)
}

/// IronXL: the value of `form`, the `{:.14e}` text of a value, divided by 10 to the `exponent`. The
/// power is only the small difference of the two exponents, so a value below 1E-308 or near
/// 1.8E+308 gives a finite mantissa, as Excel shows 1E-310 with `0.0E+0` as `1.0E-310`.
fn scaled(form: &str, exponent: i32) -> f64 {
    let (digits, own) = form.split_once('e').unwrap_or((form, "0"));
    let digits: f64 = digits.parse().unwrap_or_default();
    let own: i32 = own.parse().unwrap_or_default();
    digits * 10.0_f64.powi(own - exponent)
}

/// IronXL: the General text of `value` for `TEXT`, as Excel gives it, with at most 11 characters
/// without the sign. A value from 1E-8 to below 1E+11 shows the most decimals that fit: 9 below
/// 1, so 12.123456789123 shows 12.12345679 and 1234567890.5 shows 1234567891. Each other value,
/// and a value that rounds to 12 whole digits, shows a mantissa with at most 5 decimals and the
/// exponent, so 123456789012 shows 1.23457E+11 and 999999999999 shows 1E+12. An exponent of 99
/// or more, with either sign, leaves 4 decimals, as Excel 16 does: 1.234567E+99 shows 1.2346E+99,
/// 1.23456789E+100 shows 1.2346E+100 and 5E-324 shows 4.9407E-324. The exponent after the rounding
/// decides it, so 9.99995E-100 shows 1E-99 and 9.999996E+98 shows 1E+99. The rounding is half away
/// from zero, and the trailing zeros go.
fn text_general(value: f64) -> String {
    let size = value.abs();
    if size == 0.0 {
        return "0".to_string();
    }
    if (1.0e-8..1.0e+11).contains(&size) {
        let whole = if size < 1.0 {
            1
        } else {
            format!("{:.0}", size.trunc()).len() as i32
        };
        let decimals = (10 - whole).max(0);
        let fixed = rounded(value, decimals);
        if fixed.abs() < 1.0e+11 {
            return without_trailing_zeros(format!("{fixed:.0$}", decimals as usize));
        }
    }
    let (_, exponent) = scientific(value, 1, 5);
    let decimals = if exponent.abs() >= 99 { 4 } else { 5 };
    let (mantissa, exponent) = scientific(value, 1, decimals);
    let sign = if exponent < 0 { '-' } else { '+' };
    format!(
        "{}E{sign}{:02}",
        without_trailing_zeros(format!("{mantissa:.0$}", decimals as usize)),
        exponent.abs()
    )
}

/// IronXL: the General text of `value` for a cell, as the engine gave it before `text_general`.
fn cell_general(value: f64) -> String {
    let value_abs = value.abs();
    if (1.0e-8..1.0e+11).contains(&value_abs) {
        let text = format!("{value:.9}");
        return text.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if value_abs == 0.0 {
        return "0".to_string();
    }
    let exponent = value_abs.log10().floor();
    let mantissa = value / 10.0_f64.powf(exponent);
    let sign = if exponent < 0.0 { '-' } else { '+' };
    let s = format!("{mantissa:.5}");
    format!(
        "{}E{}{:02}",
        s.trim_end_matches('0').trim_end_matches('.'),
        sign,
        exponent.abs()
    )
}

/// IronXL: the text of the literal parts of a General section. A space of `_x` gives one space,
/// and a fill `*x` gives nothing, as in Excel `TEXT`.
fn literal_text(tokens: &[TextToken]) -> String {
    tokens
        .iter()
        .map(|token| match token {
            TextToken::Literal(c) => c.to_string(),
            TextToken::Text(t) => t.clone(),
            TextToken::Spacer(_) => String::new(),
            _ => " ".to_string(),
        })
        .collect()
}

// IronXL: the text of the literal parts of a fraction section. `_x` gives one space and `*x` gives
// nothing, as Excel `TEXT` does. So `TEXT` gives the IronXL display text of a fraction section.
fn fraction_literal_text(tokens: &[TextToken]) -> String {
    tokens
        .iter()
        .map(|token| match token {
            TextToken::Literal(c) => c.to_string(),
            TextToken::Text(t) => t.clone(),
            TextToken::Spacer(_) => String::new(),
            _ => " ".to_string(),
        })
        .collect()
}

// IronXL: the most digits of a denominator without a fixed value, as `????/????`.
const MAX_DENOMINATOR_DIGITS: usize = 4;

/// IronXL: `digits` in the places of `places`, as Excel shows a numerator or a whole part: each place without a digit
/// gives a space for `?`, `0` for `0`, and nothing for `#`, before the digits.
fn in_places(digits: &str, places: &[char]) -> String {
    let fill: String = places
        .iter()
        .take(places.len().saturating_sub(digits.len()))
        .filter_map(|place| match place {
            '?' => Some(' '),
            '0' => Some('0'),
            _ => None,
        })
        .collect();
    fill + digits
}

/// IronXL: `digits` in the places of a denominator, as Excel shows it: each place without a digit gives `0` for `0`
/// before the digits, a space for `?` after the digits, and nothing for `#`. So `# 0/00` of 1.5 gives `1 1/02`, and
/// `# ??/??` of 1.3333333 gives `1  1/3 `.
fn in_denominator_places(digits: &str, places: &[char]) -> String {
    let missing = &places[..places.len().saturating_sub(digits.len())];
    let zeros: String = missing.iter().filter(|place| **place == '0').collect();
    let spaces: String = missing
        .iter()
        .filter(|place| **place == '?')
        .map(|_| ' ')
        .collect();
    zeros + digits + &spaces
}

/// IronXL: the numerator and the denominator of the closest fraction to `part` with a denominator
/// from 1 to `largest`. The smaller denominator wins a tie.
fn closest_fraction(part: f64, largest: u32) -> (f64, f64) {
    let mut best = (part.round(), 1.0);
    let mut best_error = (part - best.0).abs();
    for denominator in 2..=largest {
        let denominator = f64::from(denominator);
        let numerator = (part * denominator).round();
        let error = (part - numerator / denominator).abs();
        if error < best_error {
            best = (numerator, denominator);
            best_error = error;
        }
    }
    best
}

/// IronXL: the text of `value` with the fraction section `p`, as Excel 16 shows it: `# ?/?` of 1.75 gives `1 3/4`. A
/// fixed denominator such as `?/8` keeps its denominator. The other denominators are the closest fraction with at most
/// as many digits as the code, up to 4. With a whole part, a whole number gives spaces in place of the fraction, and a
/// fraction that rounds to 1 carries to the whole part. A zero whole part before a fraction gives its places only, so
/// `#` gives no digit: `# ?/?` of 0.75 gives ` 3/4`. The text between the whole part and the fraction stays when it is
/// spaces only, also in quotes: `"x"# "y"?/?` of 0.5 gives `x1/2`. Without a whole part, the numerator holds the
/// whole value. A negative value shows `-` at the start: `# ?/?` of -0.75 gives `- 3/4`, and of -0.01 gives `-0    `.
/// See docs/adr/078-spreadsheet-processor-display-text-with-number-formats.md in IronXL.
fn fraction_text(p: &FractionPart, value: f64) -> String {
    let fixed: Option<f64> = match p.denominator.first() {
        Some('1'..='9') => p.denominator.iter().collect::<String>().parse().ok(),
        _ => None,
    };
    let size = value.abs();
    let (mut whole, part) = match p.whole {
        Some(_) => (size.trunc(), size.fract()),
        None => (0.0, size),
    };
    let (mut numerator, denominator) = match fixed {
        Some(denominator) => ((part * denominator).round(), denominator),
        None => closest_fraction(
            part,
            10_u32.pow(p.denominator.len().min(MAX_DENOMINATOR_DIGITS) as u32) - 1,
        ),
    };
    if p.whole.is_some() && numerator == denominator {
        whole += 1.0;
        numerator = 0.0;
    }
    let blank = p.whole.is_some() && numerator == 0.0;
    let mut text = String::new();
    if value < 0.0 {
        text.push('-');
    }
    text.push_str(&fraction_literal_text(&p.before));
    if let Some(places) = &p.whole {
        // A zero whole part before a fraction gives its places only. A whole number shows its digits, also 0.
        if whole != 0.0 || blank {
            text.push_str(&in_places(&format!("{whole}"), places));
            text.push_str(&fraction_literal_text(&p.between));
        } else {
            let zero = in_places("", places);
            let spaces_only = p.between.iter().all(|token| match token {
                TextToken::Literal(c) => *c == ' ',
                TextToken::Text(t) => t.chars().all(|c| c == ' '),
                _ => false,
            });
            if !zero.is_empty() || spaces_only {
                text.push_str(&zero);
                text.push_str(&fraction_literal_text(&p.between));
            }
        }
    }
    if blank {
        text.push_str(&" ".repeat(p.numerator.len() + 1 + p.denominator.len()));
    } else {
        text.push_str(&in_places(&format!("{numerator}"), &p.numerator));
        text.push('/');
        text.push_str(&in_denominator_places(
            &format!("{denominator}"),
            &p.denominator,
        ));
    }
    text.push_str(&fraction_literal_text(&p.after));
    text
}

/// IronXL: `text` without the zeros at the end of its decimals, and without a point at the end.
fn without_trailing_zeros(text: String) -> String {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}

/// Return true if we need to add a separator in position digit_index
/// It normally happens if if digit_index -1 is 3, 6, 9,... digit_index ≡ 1 mod 3
fn use_group_separator(use_thousands: bool, digit_index: i32, group_sizes: &str) -> bool {
    if use_thousands {
        if group_sizes == "#,##0.###" {
            if digit_index > 1 && (digit_index - 1) % 3 == 0 {
                return true;
            }
        } else if group_sizes == "#,##,##0.###"
            && (digit_index == 3 || (digit_index > 3 && digit_index % 2 == 0))
        {
            return true;
        }
    }
    false
}

/// IronXL: the en-US code of the long date of the system, for the tag `[$-F800]`.
const SYSTEM_LONG_DATE: &str = "dddd, mmmm d, yyyy";
/// IronXL: the en-US code of the long time of the system, for the tag `[$-F400]`.
const SYSTEM_LONG_TIME: &str = "h:mm:ss AM/PM";

/// IronXL: `code` without each locale tag without a currency symbol, such as `[$-409]`, and the
/// text of each tag after `[$-`. A tag in quoted text or after `\` stays. A tag before a `.`
/// becomes the empty text `""`, so `ss[$-409].0` becomes `ss"".0`, which the parser refuses, as
/// Excel does.
fn split_locale_tags(code: &str) -> (String, Vec<&str>) {
    let mut kept = String::with_capacity(code.len());
    let mut tags = Vec::new();
    let mut rest = code;
    let mut quoted = false;
    while let Some(c) = rest.chars().next() {
        if !quoted && rest.starts_with("[$-") {
            if let Some(end) = rest.find(']') {
                tags.push(&rest[3..end]);
                rest = &rest[end + 1..];
                if rest.starts_with('.') {
                    kept.push_str(r#""""#);
                }
                continue;
            }
        }
        let width = match c {
            // An escaped character is one unit with its `\`.
            '\\' if !quoted => 1 + rest[1..].chars().next().map_or(0, char::len_utf8),
            _ => c.len_utf8(),
        };
        kept.push_str(&rest[..width]);
        quoted ^= c == '"';
        rest = &rest[width..];
    }
    (kept, tags)
}

/// IronXL: a copy of the number format `code` for the parser: each locale tag without a currency
/// symbol goes, as `split_locale_tags` tells. The parser reads a currency symbol after `[$` and
/// refuses a tag without one, but Excel accepts it. The engine does not use the locale of a tag.
pub fn without_locale_tags(code: &str) -> String {
    split_locale_tags(code).0
}

/// IronXL: the en-US code of a system tag, the text after `[$-` in any letter case: the long date
/// for `F800` and `x-sysdate`, the long time for `F400` and `x-systime`. None for another tag.
pub fn system_code(tag: &str) -> Option<&'static str> {
    if tag.eq_ignore_ascii_case("f800") || tag.eq_ignore_ascii_case("x-sysdate") {
        Some(SYSTEM_LONG_DATE)
    } else if tag.eq_ignore_ascii_case("f400") || tag.eq_ignore_ascii_case("x-systime") {
        Some(SYSTEM_LONG_TIME)
    } else {
        None
    }
}

/// IronXL: the code that `TEXT` formats with. A system tag in any section replaces the whole code
/// with its en-US code, as Excel shows it in the en-US locale. Else the locale tags go, as
/// `without_locale_tags` tells.
pub fn text_function_code(code: &str) -> String {
    let (kept, tags) = split_locale_tags(code);
    match tags.into_iter().find_map(system_code) {
        Some(system) => system.to_string(),
        None => kept,
    }
}

/// IronXL: the text that the code `format` shows for the text `value`, as Excel shows it. The text
/// section is the fourth section, or the only section when it holds `@`. Quoted text and literals
/// show as they are, `@` shows `value`, `_x` shows one space, and a fill `*x` shows nothing, as for
/// a number. A color shows nothing, and an empty fourth section shows an empty text. None when the
/// code has no text section, or the section holds a token for a number or a date, such as `0`.
pub fn format_text(value: &str, format: &str) -> Option<String> {
    let mut parser = Parser::new(format);
    parser.parse();
    let part = match parser.parts.as_slice() {
        [part] => part,
        [_, _, _, part] => part,
        // The parser keeps no part after a final `;`, as in `0;0;0;` and `;;;`.
        [_, _, _] if section_count(format) == 4 => return Some(String::new()),
        _ => return None,
    };
    let ParsePart::Number(p) = part else {
        return None;
    };
    if parser.parts.len() == 1 && !p.tokens.iter().any(|t| matches!(t, TextToken::Raw)) {
        return None;
    }
    let mut text = String::new();
    for token in &p.tokens {
        match token {
            TextToken::Literal(c) => text.push(*c),
            TextToken::Text(t) => text.push_str(t),
            TextToken::Ghost(_) => text.push(' '),
            // IronXL: a fill `*x` gives nothing, as in Excel `TEXT`.
            TextToken::Spacer(_) => {}
            TextToken::Raw => text.push_str(value),
            _ => return None,
        }
    }
    Some(text)
}

/// IronXL: the number of sections of the code `format`: one more than the count of the `;` that
/// are not quoted or escaped. A final `;` counts, so `0;0;0;0;` has 5 sections.
pub fn section_count(format: &str) -> usize {
    let mut lexer = Lexer::new(format);
    let mut count = 1;
    loop {
        match lexer.next_token() {
            Token::EOF => return count,
            Token::Separator => count += 1,
            _ => {}
        }
    }
}

pub fn format_number(value_original: f64, format: &str, locale: &Locale) -> Formatted {
    format_number_with_date_system(value_original, format, locale, DateSystem::Date1900)
}

/// IronXL: formats a number like `format_number`. A date format reads the value as a serial
/// number of `date_system`.
pub fn format_number_with_date_system(
    value_original: f64,
    format: &str,
    locale: &Locale,
    date_system: DateSystem,
) -> Formatted {
    format_number_with_general(
        value_original,
        format,
        locale,
        date_system,
        cell_general,
        false,
    )
}

// IronXL: the most sections in a code: positive, negative, zero, and text.
const MAX_SECTIONS: usize = 4;

/// IronXL: whether Excel refuses the whole code `format` in `TEXT`, for each value: a number, a
/// text, a logical value, and an empty value. Excel 16.0 refuses a code with more than 4 sections,
/// as `0;0;0;@;`, and a code with `@` in a place that the parser refuses, as `0 @`, `yyyy@`, and
/// `@;0` (`ParsePart::is_misplaced_text_placeholder`). The parser reads each section, so `0;@;0`
/// is refused for 1.5 too. Other invalid sections stay lazy: a value refuses them only when it
/// uses them.
pub fn is_refused_text_function_code(format: &str) -> bool {
    if section_count(format) > MAX_SECTIONS {
        return true;
    }
    let mut parser = Parser::new(format);
    parser.parse();
    parser
        .parts
        .iter()
        .any(ParsePart::is_misplaced_text_placeholder)
}

// IronXL: the most UTF-16 code units in a text that `TEXT` gives, as in Excel 16.0.
const TEXT_MAX_LENGTH: usize = 255;

/// IronXL: whether `text` is too long to be a result of `TEXT`: it has more than 255 UTF-16 code
/// units, as in Excel 16.0. The number path (`format_text_number`) and the text path of `TEXT`
/// use this one check: `TEXT(1E+300,"0")` and `TEXT(REPT("a",256),"@")` give `#VALUE!`.
pub fn is_text_too_long(text: &str) -> bool {
    text.encode_utf16().count() > TEXT_MAX_LENGTH
}

/// IronXL: formats a number for `TEXT` like `format_number_with_date_system`. A General section
/// gives the `TEXT` text of Excel, with at most 11 characters (`text_general`). A code that
/// `is_refused_text_function_code` refuses gives `#VALUE!`, as in Excel: `TEXT(1.5,"0 @")`. A
/// scientific code with no exponent digit placeholder gives `#VALUE!`, as in Excel:
/// `TEXT(12345,"0.0E+")`. A text of more than 255 UTF-16 code units gives `#VALUE!`, as in Excel:
/// `TEXT(1E+300,"0")`. The display text (`format_number`) keeps the whole text.
pub fn format_text_number(
    value: f64,
    format: &str,
    locale: &Locale,
    date_system: DateSystem,
) -> Formatted {
    let formatted =
        format_number_with_general(value, format, locale, date_system, text_general, true);
    if formatted.error.is_none() && is_text_too_long(&formatted.text) {
        return Formatted {
            text: "#VALUE!".to_owned(),
            color: None,
            error: Some("Text too long".to_owned()),
        };
    }
    formatted
}

// IronXL: whether `part` is a number section with `E+` or `E-` and no digit placeholder after it.
// A section with `@` serves text values, so this rule does not apply to it.
fn is_scientific_without_exponent_digits(part: &ParsePart) -> bool {
    match part {
        ParsePart::Number(p) => p.is_scientific && p.exponent_digit_count == 0 && !has_raw(part),
        ParsePart::Date(..)
        | ParsePart::Error(..)
        | ParsePart::General(..)
        | ParsePart::Fraction(..) => false,
    }
}

// IronXL: whether the section `part` holds `@`, the text of a text value. A section with `@` in a
// place that Excel refuses holds `@` too, so the cell path does not use it for a number.
fn has_raw(part: &ParsePart) -> bool {
    let tokens = match part {
        ParsePart::Number(p) => &p.tokens,
        ParsePart::Date(p) => &p.tokens,
        ParsePart::Error(..) => return part.is_misplaced_text_placeholder(),
        ParsePart::General(..) | ParsePart::Fraction(..) => return false,
    };
    tokens.iter().any(|t| matches!(t, TextToken::Raw))
}

/// IronXL: the section of `number_section` for a value.
enum NumberSection<'a> {
    /// The section, the value that it shows, and true when it is the only section for a number.
    Part(&'a ParsePart, f64, bool),
    /// The code shows the General text of this value: the value with its sign, or its absolute
    /// value.
    General(f64),
    /// No section applies to the value.
    Missing,
}

/// IronXL: the section of `parts` for `value`, the value that the section shows, and true when the
/// section is the only section for a number, as Excel picks them. A number does not use a section
/// with `@`, nor the fourth section, so the only number section of `0.00;@` serves every number and
/// keeps the sign. General for a code with no number section, so -1.5 with `@;@` shows `-1.5` on
/// the cell path. General also for a code with one number section whose condition does not hold,
/// for every comparator, as Excel 16.0 shows 2 with `[>3]#,##0.00` as `2`, -2 with `[>3]"x"0` as
/// `-2`, and 5 with `[<>5]"x"0` as `5`. With no condition, a positive number uses the first
/// section, a negative number the second with its absolute value, and zero the third; with two
/// sections, zero uses the first. A condition such as `[>=1000]` picks the first or the second
/// section when it holds, else the next section. A first or second section without a condition
/// holds for a value of zero or above, and for a negative value; the second holds for every value
/// when no section follows. Missing when no section applies, as for 2 with `[>3]0;[>10]0`.
///
/// The sign in a code with a condition, as Excel 16.0 shows it:
/// - A section that its condition picks shows the absolute value when the condition holds for no
///   value of zero or above (`Compare::holds_for_negative_values_only`), else the value with its
///   sign. So -6 shows `6` with `[<0]0` and `[=-6]0`, and `-6` with `[<=0]0`, `[<0.5]0`, and
///   `[<>5]0`.
/// - The General text of a code with one number section whose condition does not hold, and a
///   first or second section without a condition after a condition that does not hold, show the
///   absolute value when that condition has a limit of zero or below and is not `=`
///   (`Compare::drops_the_sign_when_not_met`), else the value with its sign. So -6 shows `6` with
///   `[>0]0` and `[<>-6]0`, -5 shows `5` with `[>=0]0;0`, and -6 shows `-6` with `[>1]0`,
///   `[=0]0`, `[=0]"z";0`, and `[>5]0;0`.
/// - The third section shows the value with its sign, as -1 with `[<-2]"lo";[>2]"hi";0` shows `-1`.
/// - A `[<=0]` condition does not hold for a negative value that its section shows as zero, as
///   Excel 16.0 shows -0.4 with `[<=0]0` as `0.4`.
/// - The only number section with a condition and no other part, as `[<]`, shows the General text
///   of the value with its sign when the condition holds, and applies to no other value, as Excel
///   16.0 shows -6 with `[<]` as `-6` and gives `#VALUE!` for 6.
fn number_section(parts: &[ParsePart], value: f64) -> NumberSection<'_> {
    let numbers: Vec<&ParsePart> = parts.iter().take(3).filter(|p| !has_raw(p)).collect();
    let holds = |part: &ParsePart| {
        part.condition().map(|(compare, limit)| {
            compare.holds(value, *limit)
                && !(*compare == Compare::LessOrEqualThan
                    && *limit == 0.0
                    && value < 0.0
                    && shows_zero(part, value))
        })
    };
    let shown = |part: &ParsePart| match part.condition() {
        Some((compare, limit)) if compare.holds_for_negative_values_only(*limit) => value.abs(),
        _ => value,
    };
    // The value of a section or of the General text after the condition of `part` does not hold.
    let after = |part: &ParsePart| match part.condition() {
        Some((compare, limit)) if compare.drops_the_sign_when_not_met(*limit) => value.abs(),
        _ => value,
    };
    match numbers[..] {
        [first, second, ref rest @ ..] => match (holds(first), holds(second)) {
            (None, None) if value > 0.0 || (value == 0.0 && rest.is_empty()) => {
                NumberSection::Part(first, value, false)
            }
            (None, None) if value < 0.0 => NumberSection::Part(second, -value, false),
            (None, None) => third_section(rest, 0.0),
            (first_holds, second_holds) => {
                if first_holds.unwrap_or(value >= 0.0) {
                    NumberSection::Part(first, shown(first), false)
                } else if second_holds == Some(true) {
                    NumberSection::Part(second, shown(second), false)
                } else if second_holds.is_none() && (rest.is_empty() || value < 0.0) {
                    // The first section has a condition that does not hold.
                    NumberSection::Part(second, after(first), false)
                } else {
                    third_section(rest, value)
                }
            }
        },
        [only] => match holds(only) {
            // The only section with a condition and no other part: the General text of the value
            // with its sign, as Excel 16.0 shows -6 with `[<]` as `-6`.
            Some(true) if is_empty_number_part(only) => NumberSection::General(value),
            Some(false) if is_empty_number_part(only) => NumberSection::Missing,
            Some(true) => NumberSection::Part(only, shown(only), false),
            // A condition that does not hold: the General text.
            Some(false) => NumberSection::General(after(only)),
            // One section without a condition serves every number.
            None => NumberSection::Part(only, value, true),
        },
        // No number section: the General text.
        [] => NumberSection::General(value),
    }
}

// IronXL: true when `part` is a number section with no part except its condition and its color,
// as `[<]`.
fn is_empty_number_part(part: &ParsePart) -> bool {
    matches!(part, ParsePart::Number(p) if p.tokens.is_empty())
}

// IronXL: true when the number section `part` shows `value` as zero after the rounding to its
// last digit, as `0` shows -0.4. A section with no digit placeholder, a scientific section, and a
// section that is not a number section do not round to zero.
fn shows_zero(part: &ParsePart, value: f64) -> bool {
    match part {
        ParsePart::Number(p) if !p.is_scientific && (p.digit_count > 0 || p.precision > 0) => {
            let (whole, fraction) = shifted_digits(value, 2 * p.percent - 3 * p.comma, p.precision);
            whole.is_empty() && fraction.is_empty()
        }
        _ => false,
    }
}

// IronXL: the third section of a code, in `rest`, with the value `shown`; Missing with no third.
fn third_section<'a>(rest: &[&'a ParsePart], shown: f64) -> NumberSection<'a> {
    match rest.first() {
        Some(third) => NumberSection::Part(third, shown, false),
        None => NumberSection::Missing,
    }
}

// IronXL: the General text `text` with the decimal separator of `locale`.
fn general_with_decimal(text: String, locale: &Locale) -> String {
    if locale.numbers.symbols.decimal != "." {
        text.replace('.', &locale.numbers.symbols.decimal.to_string())
    } else {
        text
    }
}

/// IronXL: formats a number; `general` gives the text of a General section. With
/// `refuse_text_function_codes`, a code that `is_refused_text_function_code` refuses gives
/// `#VALUE!`, and a code with a scientific number section that has no exponent digit placeholder
/// after `E+` or `E-` gives `#VALUE!`. Else a code with no number section gives the General text
/// of the number, without the literal text of the section: 0.5 with `"a"@` gives `0.5`.
fn format_number_with_general(
    value_original: f64,
    format: &str,
    locale: &Locale,
    date_system: DateSystem,
    general: fn(f64) -> String,
    refuse_text_function_codes: bool,
) -> Formatted {
    let mut parser = Parser::new(format);
    parser.parse();
    let parts = parser.parts;
    // There are four parts:
    // 1) Positive numbers
    // 2) Negative numbers
    // 3) Zero
    // 4) Text
    // If you specify only one section of format code, the code in that section is used for all numbers.
    // If you specify two sections of format code, the first section of code is used
    // for positive numbers and zeros, and the second section of code is used for negative numbers.
    // When you skip code sections in your number format,
    // you must include a semicolon for each of the missing sections of code.
    // You can use the ampersand (&) text operator to join, or concatenate, two values.
    // IronXL: an empty code has no section and shows the empty text, as Excel does.
    if parts.is_empty() {
        return Formatted {
            text: String::new(),
            color: None,
            error: None,
        };
    }
    if parts.len() > 4 {
        return Formatted {
            text: "#VALUE!".to_owned(),
            color: None,
            error: Some("Too many parts".to_owned()),
        };
    }
    // IronXL: Excel refuses a code with `@` in a wrong place, such as `0 @`, `yyyy@`, and `@;0`,
    // or with more than 4 sections, so `TEXT` gives `#VALUE!` for each number with it. The cell
    // path does not use a section with `@` for a number, and shows the General text when no
    // other section is left.
    if refuse_text_function_codes && is_refused_text_function_code(format) {
        return Formatted {
            text: "#VALUE!".to_owned(),
            color: None,
            error: Some("Text placeholder in a wrong place".to_owned()),
        };
    }
    // IronXL: Excel refuses a code with a scientific number section that has no exponent digit
    // placeholder after `E+` or `E-`, such as `0.0E+`, `0.0E-`, or `#E+`, so `TEXT` gives
    // `#VALUE!` for each number with it, whichever section the number uses: `0.0E+;0` of 12345
    // and `0;0.0E+` of -12345. A quoted `"E+"` is text, not an exponent.
    if refuse_text_function_codes && parts.iter().any(is_scientific_without_exponent_digits) {
        return Formatted {
            text: "#VALUE!".to_owned(),
            color: None,
            error: Some("No exponent digit".to_owned()),
        };
    }
    // IronXL: a condition picks the section, as `number_section` tells. A number does not use a
    // section with `@`, nor the fourth section. With no number section left, or with one number
    // section whose condition does not hold, a number shows its General text, with the sign that
    // `number_section` gives, and the literal text of the section is not shown, as Excel 16.0 shows 0.5 with `"a"@` as `0.5`
    // and 2 with `[>3]"x"0` as `2` in the cell and in `TEXT`. When no section applies to the
    // value, the code cannot show it.
    let (part, shown, only) = match number_section(&parts, value_original) {
        NumberSection::Part(part, shown, only) => (part, shown, only),
        NumberSection::General(shown) => {
            return Formatted {
                text: general_with_decimal(general(shown), locale),
                color: None,
                error: None,
            }
        }
        NumberSection::Missing => {
            return Formatted {
                text: "#VALUE!".to_owned(),
                color: None,
                error: Some("No section for the value".to_owned()),
            }
        }
    };
    let mut value = shown;
    match part {
        ParsePart::Error(..) => Formatted {
            text: "#VALUE!".to_owned(),
            color: None,
            error: Some("Problem parsing format string".to_owned()),
        },
        ParsePart::Fraction(p) => Formatted {
            text: fraction_text(p, value),
            color: p.color,
            error: None,
        },
        ParsePart::General(p) => {
            let general_text = general_with_decimal(general(value), locale);
            // IronXL: the literal parts of the section go before and after the General text, as
            // Excel shows 5 with `"x"General` as `x5`. The General text keeps the sign of a value
            // of a code with one section.
            let text = format!(
                "{}{general_text}{}",
                literal_text(&p.before),
                literal_text(&p.after)
            );
            Formatted {
                text,
                color: None,
                error: None,
            }
        }
        ParsePart::Date(p) => {
            let tokens = &p.tokens;
            let mut text = "".to_string();
            // IronXL: a section with a time part rounds the value once to the smallest unit
            // that it shows: a second, or the digits after the seconds (the largest count).
            // Each part reads this count, so a carry goes to the second, the minute, the hour,
            // and the day, and `:60` does not occur. An elapsed code counts in i64, so it does
            // not clamp.
            let decimals = tokens
                .iter()
                .map(|token| match token {
                    TextToken::SecondDecimals(count) => *count,
                    _ => 0,
                })
                .max()
                .unwrap_or(0);
            let units_per_second = 10_i64.pow(decimals as u32);
            let units_per_day = SECONDS_PER_DAY * units_per_second;
            let (day, units) = if tokens.iter().any(is_time_token) {
                let units = whole_units(value, units_per_day);
                (units.div_euclid(units_per_day), units)
            } else {
                (value as i64, 0)
            };
            // IronXL: a negative serial, and a serial after 31 December 9999 also after the
            // rounding, give #VALUE!, as Excel gives. The display text shows the General text.
            if !is_shown_serial(value, day, date_system) {
                return Formatted {
                    text: "#VALUE!".to_owned(),
                    color: None,
                    error: Some(format!("Invalid date value: '{value}'")),
                };
            }
            let elapsed_seconds = units.div_euclid(units_per_second);
            let second_of_day = elapsed_seconds.rem_euclid(SECONDS_PER_DAY);
            let hours = second_of_day / 3600;
            let minutes = second_of_day / 60 % 60;
            let seconds = second_of_day % 60;
            let date = date_of_serial(day, date_system);
            for token in tokens {
                match token {
                    TextToken::Literal(c) => {
                        text = format!("{text}{c}");
                    }
                    TextToken::Text(t) => {
                        text = format!("{text}{t}");
                    }
                    TextToken::Ghost(_) => {
                        // we just leave a whitespace
                        // This is what the TEXT function does
                        text = format!("{text} ");
                    }
                    TextToken::Spacer(_) => {
                        // IronXL: a fill `*x` gives nothing, as in Excel `TEXT`. The text has
                        // no column width to fill.
                    }
                    TextToken::Raw => {
                        text = format!("{text}{value}");
                    }
                    TextToken::Digit(_) => {}
                    TextToken::Period => {}
                    // A digit of a fixed denominator is only in a fraction section.
                    TextToken::Denominator(_) => {}
                    TextToken::Day => match date {
                        Some(date) => {
                            let day = date.day() as usize;
                            text = format!("{text}{day}");
                        }
                        None => {
                            return Formatted {
                                text: "#VALUE!".to_owned(),
                                color: None,
                                error: Some(format!("Invalid date value: '{value}'")),
                            }
                        }
                    },
                    TextToken::DayPadded => {
                        let date = match date {
                            Some(d) => d,
                            None => {
                                return Formatted {
                                    text: "#VALUE!".to_owned(),
                                    color: None,
                                    error: Some(format!("Invalid date value: '{value}'")),
                                }
                            }
                        };
                        let day = date.day() as usize;
                        text = format!("{text}{day:02}");
                    }
                    TextToken::DayNameShort => {
                        if date.is_none() {
                            return Formatted {
                                text: "#VALUE!".to_owned(),
                                color: None,
                                error: Some(format!("Invalid date value: '{value}'")),
                            };
                        }
                        let day =
                            weekday_of_serial(day, date_system).num_days_from_sunday() as usize;
                        text = format!("{}{}", text, locale.dates.day_names_short[day]);
                    }
                    TextToken::DayName => {
                        if date.is_none() {
                            return Formatted {
                                text: "#VALUE!".to_owned(),
                                color: None,
                                error: Some(format!("Invalid date value: '{value}'")),
                            };
                        }
                        let day =
                            weekday_of_serial(day, date_system).num_days_from_sunday() as usize;
                        text = format!("{}{}", text, locale.dates.day_names[day]);
                    }
                    TextToken::Month => {
                        let date = match date {
                            Some(d) => d,
                            None => {
                                return Formatted {
                                    text: "#VALUE!".to_owned(),
                                    color: None,
                                    error: Some(format!("Invalid date value: '{value}'")),
                                }
                            }
                        };
                        let month = date.month() as usize;
                        text = format!("{text}{month}");
                    }
                    TextToken::MonthPadded => {
                        let date = match date {
                            Some(d) => d,
                            None => {
                                return Formatted {
                                    text: "#VALUE!".to_owned(),
                                    color: None,
                                    error: Some(format!("Invalid date value: '{value}'")),
                                }
                            }
                        };
                        let month = date.month() as usize;
                        text = format!("{text}{month:02}");
                    }
                    TextToken::MonthNameShort => {
                        let date = match date {
                            Some(d) => d,
                            None => {
                                return Formatted {
                                    text: "#VALUE!".to_owned(),
                                    color: None,
                                    error: Some(format!("Invalid date value: '{value}'")),
                                }
                            }
                        };
                        let month = date.month() as usize;
                        text = format!("{}{}", text, locale.dates.months_short[month - 1]);
                    }
                    TextToken::MonthName => {
                        let date = match date {
                            Some(d) => d,
                            None => {
                                return Formatted {
                                    text: "#VALUE!".to_owned(),
                                    color: None,
                                    error: Some(format!("Invalid date value: '{value}'")),
                                }
                            }
                        };
                        let month = date.month() as usize;
                        text = format!("{}{}", text, locale.dates.months[month - 1]);
                    }
                    TextToken::MonthLetter => {
                        let date = match date {
                            Some(d) => d,
                            None => {
                                return Formatted {
                                    text: "#VALUE!".to_owned(),
                                    color: None,
                                    error: Some(format!("Invalid date value: '{value}'")),
                                }
                            }
                        };
                        let month = date.month() as usize;
                        let months_letter = &locale.dates.months_letter[month - 1];
                        text = format!("{text}{months_letter}");
                    }
                    TextToken::YearShort => {
                        let date = match date {
                            Some(d) => d,
                            None => {
                                return Formatted {
                                    text: "#VALUE!".to_owned(),
                                    color: None,
                                    error: Some(format!("Invalid date value: '{value}'")),
                                }
                            }
                        };
                        text = format!("{}{}", text, date.format("%y"));
                    }
                    TextToken::Year => {
                        let date = match date {
                            Some(d) => d,
                            None => {
                                return Formatted {
                                    text: "#VALUE!".to_owned(),
                                    color: None,
                                    error: Some(format!("Invalid date value: '{value}'")),
                                }
                            }
                        };
                        text = format!("{}{}", text, date.year());
                    }
                    TextToken::Hour => {
                        let mut hour = hours;
                        if p.use_ampm {
                            if hour == 0 {
                                hour = 12;
                            } else if hour > 12 {
                                hour -= 12;
                            }
                        }
                        text = format!("{text}{hour}");
                    }
                    TextToken::HourPadded => {
                        let mut hour = hours;
                        if p.use_ampm {
                            if hour == 0 {
                                hour = 12;
                            } else if hour > 12 {
                                hour -= 12;
                            }
                        }
                        text = format!("{text}{hour:02}");
                    }
                    TextToken::Second => {
                        let second = seconds;
                        text = format!("{text}{second}");
                    }
                    TextToken::SecondPadded => {
                        let second = seconds;
                        text = format!("{text}{second:02}");
                    }
                    TextToken::SecondDecimals(count) => {
                        let shown = units.rem_euclid(units_per_second)
                            / 10_i64.pow((decimals - count) as u32);
                        text = format!("{text}.{shown:0count$}");
                    }
                    TextToken::AMPM => {
                        let ampm = if hours < 12 { "AM" } else { "PM" };
                        text = format!("{text}{ampm}");
                    }
                    TextToken::AP(lower) => {
                        let ap = match (hours < 12, lower) {
                            (true, false) => "A",
                            (false, false) => "P",
                            (true, true) => "a",
                            (false, true) => "p",
                        };
                        text = format!("{text}{ap}");
                    }
                    TextToken::Minute => {
                        let minute = minutes;
                        text = format!("{text}{minute}");
                    }
                    TextToken::MinutePadded => {
                        let minute = minutes;
                        text = format!("{text}{minute:02}");
                    }
                    TextToken::ElapsedHour => {
                        let hour = elapsed_seconds / 3600;
                        text = format!("{text}{hour}");
                    }
                    TextToken::ElapsedHourPadded => {
                        let hour = elapsed_seconds / 3600;
                        text = format!("{text}{hour:02}");
                    }
                    TextToken::ElapsedMinute => {
                        let minute = elapsed_seconds / 60;
                        text = format!("{text}{minute}");
                    }
                    TextToken::ElapsedMinutePadded => {
                        let minute = elapsed_seconds / 60;
                        text = format!("{text}{minute:02}");
                    }
                    TextToken::ElapsedSecond => {
                        let second = elapsed_seconds;
                        text = format!("{text}{second}");
                    }
                    TextToken::ElapsedSecondPadded => {
                        let second = elapsed_seconds;
                        text = format!("{text}{second:02}");
                    }
                }
            }
            Formatted {
                text,
                color: p.color,
                error: None,
            }
        }
        ParsePart::Number(p) => {
            let mut text = "".to_string();
            let tokens = &p.tokens;
            // IronXL: a section with no digit placeholder, such as `@`, does not round the value.
            let has_digits = p.digit_count > 0 || p.precision > 0 || p.is_scientific;
            // IronXL: each `%` moves the point two places to the right, and each scaling comma
            // three places to the left. In a scientific section, a `%` is only text and does not
            // scale the value, as Excel shows 1234 with `0.00E+00%` as `1.23E+03%`.
            let percent = if p.is_scientific { 0 } else { p.percent };
            let shift = 2 * percent - 3 * p.comma;
            let unscaled = value;
            value = value * 100.0_f64.powi(percent) / (1000.0_f64.powi(p.comma));
            let mut exponent_part: Vec<char> = vec![];
            let mut exponent_is_negative = false;
            if p.is_scientific {
                // IronXL: the mantissa and the exponent, as Excel shows them.
                let (mantissa, exponent) = scientific(value, p.digit_count, p.precision);
                exponent_part = format!("{}", exponent.abs()).chars().collect();
                exponent_is_negative = exponent < 0;
                value = mantissa;
            } else if has_digits {
                // p.precision is the number of digits _after_ the decimal point
                value = rounded(value, p.precision);
            }
            let value_abs = value.abs();
            let l_exp = exponent_part.len() as i32;
            // IronXL: a section with a digit placeholder and no exponent reads the 15 significant
            // digits of the value, not the scaled f64, also with no scale, as Excel does. So
            // 12345678901234567 with `0` shows 12345678901234600, not the 17 digits of the f64,
            // and a value above 1.8E+308 after the scale shows its digits, not inf.
            let digit_path = has_digits && !p.is_scientific;
            let (int_part, fract_part) = if digit_path {
                shifted_digits(unscaled, shift, p.precision)
            } else {
                let int_number = if p.precision == 0 {
                    value_abs.round()
                } else {
                    value_abs.floor()
                };
                let mut int_part: Vec<char> = format!("{}", int_number).chars().collect();
                if int_number as i64 == 0 {
                    int_part = vec![];
                }
                let fract_part = get_fract_part(value_abs, p.precision, int_part.len());
                (int_part, fract_part)
            };
            // ln is the number of digits of the integer part of the value
            let ln = int_part.len() as i32;
            // digit count is the number of digit tokens ('0', '?' and '#') to the left of the decimal point
            let digit_count = p.digit_count;
            // digit_index points to the digit index in value that we have already formatted
            let mut digit_index = 0;

            let symbols = &locale.numbers.symbols;
            let group_sizes = locale.numbers.decimal_formats.standard.to_owned();
            let group_separator = symbols.group.to_owned();
            let decimal_separator = symbols.decimal.to_owned();
            // IronXL: the value is rounded to its last digit here, so it shows `-` when it is below
            // zero, as Excel shows -1 for -1 with 0. A value that rounds to zero is -0 and shows no
            // sign. A scientific mantissa is not zero for a value that is not zero.
            let is_negative = if digit_path {
                unscaled < 0.0 && !(int_part.is_empty() && fract_part.is_empty())
            } else {
                value < 0.0
            };
            let mut needs_period = false;
            // IronXL: a zero in a scientific section shows `0` for each `#` and each `?` before
            // the point, with the thousands separator, as Excel shows 0 with `##0.0E+0` as
            // `000.0E+0`, with `#E+0` as `0E+0`, and with `#,##0.0E+0` as `0,000.0E+0`.
            let zero_scientific = p.is_scientific && value == 0.0;

            for token in tokens {
                match token {
                    TextToken::Literal(c) => {
                        text = format!("{text}{c}");
                    }
                    TextToken::Text(t) => {
                        text = format!("{text}{t}");
                    }
                    TextToken::Ghost(_) => {
                        // we just leave a whitespace
                        // This is what the TEXT function does
                        text = format!("{text} ");
                    }
                    TextToken::Spacer(_) => {
                        // IronXL: a fill `*x` gives nothing, as in Excel `TEXT`. The text has
                        // no column width to fill.
                    }
                    TextToken::Raw => {
                        // IronXL: `@` in a section with no digit placeholder shows the General text
                        // of the number, as Excel shows 0.5 with `@` as `0.5`.
                        if has_digits {
                            text = format!("{text}{value}");
                        } else {
                            text = format!("{text}{}", general(value));
                        }
                    }
                    TextToken::Period => {
                        // IronXL: with no digit placeholder before the point, the sign and the
                        // whole part of the value come before the point, as Excel shows `.0`. A
                        // zero whole part shows no digit.
                        if digit_count == 0 {
                            if is_negative {
                                text = format!("-{text}");
                            }
                            text.extend(&int_part);
                        }
                        // IronXL: with no digit placeholder after it, the point shows here, as
                        // Excel shows `0.`.
                        if p.precision == 0 {
                            text = format!("{text}{decimal_separator}");
                        } else {
                            needs_period = true;
                        }
                    }
                    TextToken::Digit(digit) => {
                        if digit.number.is_integer() {
                            // 1. Integer part
                            let index = digit.index;
                            let number_index = ln - digit_count + index;
                            if index == 0 && is_negative {
                                text = format!("-{text}");
                            }
                            if ln <= digit_count {
                                // The number of digits is less or equal than the number of digit tokens
                                // i.e. the value is 123 and the format_code is ##### (ln = 3 and digit_count = 5)
                                let kind = if zero_scientific { '0' } else { digit.kind };
                                if !(number_index < 0 && kind == '#') {
                                    let c = if number_index < 0 {
                                        if kind == '0' {
                                            '0'
                                        } else {
                                            // digit.kind = '?'
                                            ' '
                                        }
                                    } else {
                                        int_part[number_index as usize]
                                    };
                                    // IronXL: a value with no whole digit shows `0` for each
                                    // `0` placeholder, so the groups count the placeholders, as
                                    // Excel shows 0 with `#,##0.0E+0` and `0,000.0` as
                                    // `0,000.0E+0` and `0,000.0`.
                                    let digits_left = if ln == 0 && c == '0' {
                                        digit_count - digit_index
                                    } else {
                                        ln - digit_index
                                    };
                                    let sep = if use_group_separator(
                                        p.use_thousands,
                                        digits_left,
                                        &group_sizes,
                                    ) {
                                        &group_separator
                                    } else {
                                        ""
                                    };
                                    text = format!("{text}{c}{sep}");
                                }
                                digit_index += 1;
                            } else {
                                // The number is larger than the formatting code 12345 and 0##
                                // We just hit the first formatting digit (0 in the example above) so we write as many digits as we can (123 in the example)
                                for i in digit_index..number_index + 1 {
                                    let sep = if use_group_separator(
                                        p.use_thousands,
                                        ln - i,
                                        &group_sizes,
                                    ) {
                                        &group_separator
                                    } else {
                                        ""
                                    };
                                    text = format!("{}{}{}", text, int_part[i as usize], sep);
                                }
                                digit_index = number_index + 1;
                            }
                        } else if digit.number.is_decimal() {
                            // 2. After the decimal point
                            let index = digit.index as usize;
                            if index < fract_part.len() {
                                if needs_period {
                                    text = format!(
                                        "{}{}{}",
                                        text, decimal_separator, fract_part[index]
                                    );
                                } else {
                                    text = format!("{}{}", text, fract_part[index]);
                                }
                            } else if digit.kind == '0' {
                                if needs_period {
                                    text = format!("{text}{}0", decimal_separator);
                                } else {
                                    text = format!("{text}0");
                                }
                            } else if digit.kind == '?' {
                                // IronXL: the point shows before the space of the first '?' with no
                                // digit, as Excel shows 5 with `0.?` as `5. `.
                                if needs_period {
                                    text = format!("{text}{} ", decimal_separator);
                                } else {
                                    text = format!("{text} ");
                                }
                            } else if digit.kind == '#' && needs_period {
                                // FIXME: This is what Excel does, but it transforms "3" into "3."
                                text = format!("{text}{}", decimal_separator);
                            }
                            needs_period = false;
                        } else if digit.number.is_exponent() {
                            // 3. Exponent part
                            let index = digit.index;
                            if index == 0 {
                                if exponent_is_negative {
                                    text = format!("{text}E-");
                                } else if p.scientific_minus {
                                    text = format!("{text}E");
                                } else {
                                    text = format!("{text}E+");
                                }
                            }
                            let number_index = l_exp - (p.exponent_digit_count - index);
                            if l_exp <= p.exponent_digit_count {
                                if !(number_index < 0 && digit.kind == '#') {
                                    let c = if number_index < 0 {
                                        if digit.kind == '?' {
                                            ' '
                                        } else {
                                            '0'
                                        }
                                    } else {
                                        exponent_part[number_index as usize]
                                    };

                                    text = format!("{text}{c}");
                                }
                            } else if index == 0 {
                                // IronXL: the exponent has more digits than the code. The first
                                // placeholder shows the extra leading digits and its own digit.
                                for i in 0..number_index + 1 {
                                    text = format!("{}{}", text, exponent_part[i as usize]);
                                }
                                digit_index += number_index + 1;
                            } else {
                                // IronXL: each later placeholder shows one digit.
                                text = format!("{text}{}", exponent_part[number_index as usize]);
                            }
                        }
                    }
                    // Date tokens should not be present
                    TextToken::Day => {}
                    TextToken::DayPadded => {}
                    TextToken::DayNameShort => {}
                    TextToken::DayName => {}
                    TextToken::Month => {}
                    TextToken::MonthPadded => {}
                    TextToken::MonthNameShort => {}
                    TextToken::MonthName => {}
                    TextToken::MonthLetter => {}
                    TextToken::YearShort => {}
                    TextToken::Year => {}
                    TextToken::Hour => {}
                    TextToken::HourPadded => {}
                    TextToken::Minute => {}
                    TextToken::MinutePadded => {}
                    TextToken::Second => {}
                    TextToken::SecondPadded => {}
                    TextToken::AMPM => {}
                    TextToken::AP(_) => {}
                    TextToken::ElapsedHour => {}
                    TextToken::ElapsedHourPadded => {}
                    TextToken::ElapsedMinute => {}
                    TextToken::ElapsedMinutePadded => {}
                    TextToken::ElapsedSecond => {}
                    TextToken::ElapsedSecondPadded => {}
                    TextToken::SecondDecimals(_) => {}
                    // A digit of a fixed denominator is only in a fraction section.
                    TextToken::Denominator(_) => {}
                }
            }
            // IronXL: the only section of a code serves every number. A negative value shows `-`
            // before the text of that section when it has no digit placeholder and no `@`, as
            // Excel shows -1 with `"Yes"` as `-Yes`.
            let has_raw = tokens.iter().any(|t| matches!(t, TextToken::Raw));
            if only && !has_digits && !has_raw && unscaled < 0.0 {
                text = format!("-{text}");
            }
            Formatted {
                text,
                color: p.color,
                error: None,
            }
        }
    }
}

fn parse_day(day_str: &str) -> Result<(u32, String), String> {
    let bytes = day_str.bytes();
    let bytes_len = bytes.len();
    if bytes_len <= 2 {
        match day_str.parse::<u32>() {
            Ok(y) => {
                if bytes_len == 2 {
                    return Ok((y, "dd".to_string()));
                } else {
                    return Ok((y, "d".to_string()));
                }
            }
            Err(_) => return Err("Not a valid day".to_string()),
        }
    }
    Err("Not a valid day".to_string())
}

fn parse_month(month_str: &str, locale: &Locale) -> Result<(u32, String), String> {
    let bytes = month_str.bytes();
    let bytes_len = bytes.len();
    if bytes_len <= 2 {
        match month_str.parse::<u32>() {
            Ok(y) => {
                if bytes_len == 2 {
                    return Ok((y, "mm".to_string()));
                } else {
                    return Ok((y, "m".to_string()));
                }
            }
            Err(_) => return Err("Not a valid month".to_string()),
        }
    }

    parse_month_name(month_str, locale).ok_or_else(|| "Not a valid month".to_string())
}

/// IronXL: reads a short or a full month name of `locale` in any letter case, such as `jan` or
/// `JANUARY`. Gives the month and its format, `mmm` or `mmmm`.
fn parse_month_name(month_str: &str, locale: &Locale) -> Option<(u32, String)> {
    let month_str = month_str.to_lowercase();
    let position = |names: &[String]| names.iter().position(|r| r.to_lowercase() == month_str);
    if let Some(m) = position(&locale.dates.months_short) {
        return Some((m as u32 + 1, "mmm".to_string()));
    }
    position(&locale.dates.months).map(|m| (m as u32 + 1, "mmmm".to_string()))
}

fn parse_year(year_str: &str) -> Result<(i32, String), String> {
    // year is either 2 digits or 4 digits
    // 23 -> 2023
    // 75 -> 1975
    // 30 is the split number (yeah, that's not going to be a problem any time soon)
    // 30 => 1930
    // 29 => 2029
    let bytes = year_str.bytes();
    let bytes_len = bytes.len();
    if bytes_len != 2 && bytes_len != 4 {
        return Err("Not a valid year".to_string());
    }
    match year_str.parse::<i32>() {
        Ok(y) => {
            if y < 100 {
                Ok((two_digit_year(y), "yy".to_string()))
            } else {
                Ok((y, "yyyy".to_string()))
            }
        }
        Err(_) => Err("Not a valid year".to_string()),
    }
}

/// IronXL: the year of a year number below 100, as Excel reads a 2-digit year: 0 to 29 is 2000 to
/// 2029, and 30 to 99 is 1930 to 1999.
fn two_digit_year(year: i32) -> i32 {
    if year < 30 {
        2000 + year
    } else {
        1900 + year
    }
}

/// IronXL: true when `text` has 1 or more ASCII digits and nothing else.
fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// IronXL: reads a date text of two parts with a month name, as Excel (en-US) does. Gives the date
/// serial number and the date format.
///
/// The grammar is:
///
/// two_part_date -> name_month separator long_year | name_month separator number
///                | day separator name_month
/// separator -> "/" | "-" | one or more white space characters
/// long_year -> 4 digits
/// number -> 1 or 2 digits
///
/// - A month name and a 4-digit year is the first day of that month, such as `Jan 2020`.
/// - A day and a month name is that day in `current_year`, such as `2-Jan`.
/// - A month name and a number is that day in `current_year`, such as `Jan 2`. When the number is
///   not a day of that month in `current_year`, it is a 2-digit year (see `two_digit_year`), and
///   the date is the first day of that month, such as `Jan-32` for 1 January 1932.
///
/// `current_year` is the year of the host clock, as `TODAY` reads it. Without it (`None`), a text
/// that needs the current year does not read as a date. `parse_two_part_date_text` gives each part.
fn parse_two_part_date(
    first: &str,
    second: &str,
    locale: &Locale,
    date_system: DateSystem,
    current_year: Option<i32>,
) -> Result<(i32, String), String> {
    let error = || "Not a valid date".to_string();
    // A date outside the dates of the date system, such as `Jan 1899`, is not a date.
    let serial = |day: u32, month: u32, year: i32| {
        date_text_serial(day, month, year, date_system).map_err(|_| error())
    };
    if !is_digits(second) {
        // A day and a month name, such as `2-Jan`.
        let (month, _) = parse_month_name(second, locale).ok_or_else(error)?;
        if !is_digits(first) {
            return Err(error());
        }
        let (day, _) = parse_day(first)?;
        let year = current_year.ok_or_else(error)?;
        return Ok((serial(day, month, year)?, "d-mmm".to_string()));
    }
    let (month, _) = parse_month_name(first, locale).ok_or_else(error)?;
    parse_month_and_number(month, second, date_system, current_year)
}

/// IronXL: reads the number after a month, as Excel (en-US) reads `Jan 2020`, `Jan 2`, `1/2020`,
/// and `1/2`. `number` has ASCII digits only. Gives the date serial number and the date format.
///
/// - A 4-digit number is a year. The date is the first day of `month`, such as `Jan 2020` or
///   `1/2020` for 1 January 2020.
/// - A number of 1 or 2 digits is that day in `current_year`, such as `Jan 2` or `1/2`. When the
///   number is not a day of `month` in `current_year`, it is a 2-digit year (see
///   `two_digit_year`), and the date is the first day of `month`, such as `Jan-32` or `1/32` for
///   1 January 1932.
/// - A number of other length is not a date.
///
/// `date_text_serial` refuses a date outside the dates of the date system, such as `1/1899`.
/// `parse_two_part_date` (a month name) and `parse_month_and_day` (a month number) use this rule.
fn parse_month_and_number(
    month: u32,
    number: &str,
    date_system: DateSystem,
    current_year: Option<i32>,
) -> Result<(i32, String), String> {
    let error = || "Not a valid date".to_string();
    let serial = |day: u32, month: u32, year: i32| {
        date_text_serial(day, month, year, date_system).map_err(|_| error())
    };
    let value = number.parse::<u32>().map_err(|_| error())?;
    match number.len() {
        // A month and a year, such as `Jan 2020`.
        4 => Ok((serial(1, month, value as i32)?, "mmm-yy".to_string())),
        1 | 2 => {
            let year = current_year.ok_or_else(error)?;
            match serial(value, month, year) {
                // A month and a day, such as `Jan 2`.
                Ok(day) => Ok((day, "d-mmm".to_string())),
                // A month and a 2-digit year, such as `Jan-32`.
                Err(_) => Ok((
                    serial(1, month, two_digit_year(value as i32))?,
                    "mmm-yy".to_string(),
                )),
            }
        }
        _ => Err(error()),
    }
}

/// IronXL: reads a date text of two parts with a month name, such as `Jan 2020` or `2-Jan`, as
/// `parse_two_part_date` says. The text can have white space before and after it. The separator
/// is `/` when the text has one, else `-`, else the first white space. A text with `.` and no `/`
/// or `-` is not a two-part date. `parse_date` (for `VALUE` and the cast) and `DATEVALUE` read a
/// two-part date text with this function, so both read the same texts.
pub(crate) fn parse_two_part_date_text(
    value: &str,
    locale: &Locale,
    date_system: DateSystem,
    current_year: Option<i32>,
) -> Result<(i32, String), String> {
    let value = value.trim();
    let parts = if value.contains('/') {
        value.split_once('/')
    } else if value.contains('-') {
        value.split_once('-')
    } else if value.contains('.') {
        None
    } else {
        value
            .split_once(char::is_whitespace)
            .map(|(first, second)| (first, second.trim_start()))
    };
    let (first, second) = parts.ok_or_else(|| "Not a valid date".to_string())?;
    parse_two_part_date(first, second, locale, date_system, current_year)
}

/// IronXL: reads two number parts with `/`, such as `1/2`, `1/2020`, or `2/30`, as Excel (en-US)
/// does. Gives the date serial number and the date format.
///
/// - A locale with the month first (en-US) reads a month number of 1 or 2 digits, then the number
///   after it as `parse_month_and_number` says. So `=INT("1/2 ")` gives 2 January of the current
///   year, `=INT("1/2020")` gives 1 January 2020, and `=INT("2/30")` gives 1 February 1930.
/// - A locale with the day first reads a day and a month number, each of 1 or 2 digits, as that day
///   in `current_year`.
///
/// `current_year` is the year of the host clock; without it (`None`), a text that needs the
/// current year does not read as a date.
fn parse_month_and_day(
    first: &str,
    second: &str,
    locale: &Locale,
    date_system: DateSystem,
    current_year: Option<i32>,
) -> Result<(i32, String), String> {
    let error = || "Not a valid date".to_string();
    if !locale.dates.date_formats.short.starts_with('d') {
        let (month, _) = parse_month(first, locale)?;
        return parse_month_and_number(month, second, date_system, current_year);
    }
    let (day, _) = parse_day(first)?;
    let (month, _) = parse_month(second, locale)?;
    let year = current_year.ok_or_else(error)?;
    let serial = date_text_serial(day, month, year, date_system).map_err(|_| error())?;
    Ok((serial, "d-mmm".to_string()))
}

// Check if it is a date. Other spreadsheet engines support a wide variety of dates formats
// Here we support a small subset of them.
//
// The grammar is:
//
// date -> long_date | short_date | iso-date
// short_date -> month separator year
// long_date -> day separator month separator year
// iso_date -> long_year separator number_month separator number_day
// separator -> "/" | "-" | "."
// day -> number | padded number
// month -> number_month | name_month
// number_month -> number | padded number |
// name_month -> short name | full name
// year -> short_year | long year
//
// NOTE 1: The separator has to be the same
// NOTE 2: In some engines "2/3" is implemented ad "2/March of the present year". IronXL: "1/2" reads
// as 2 January of the present year, "1/2020" as 1 January 2020, and "2/30" as 1 February 1930
// (see `parse_month_and_day`).
// NOTE 3: I did not implement the "short date"
//
// IronXL: the date text can have white space before and after it. A month name in the first or the
// second part is the month, and the other part is the day, so "2-Jan-2020" and "Jan-2-2020" both
// read. Number parts keep the order of the locale. A text without a separator reads as a long date
// (see `parse_long_date`). A text of two parts with a month name, with `/`, `-`, or white space
// between them, reads as `parse_two_part_date` says, such as "Jan 2020" or "2-Jan". Two number
// parts with `/` read as `parse_month_and_day` says, such as "1/2" or "1/2020". `current_year` is
// the year of the host clock, as `TODAY` reads it.
pub(crate) fn parse_date(
    value: &str,
    locale: &Locale,
    date_system: DateSystem,
    current_year: Option<i32>,
) -> Result<(i32, String), String> {
    let value = value.trim();
    let separator = if value.contains('/') {
        '/'
    } else if value.contains('-') {
        '-'
    } else if value.contains('.') {
        '.'
    } else {
        return parse_long_date(value, locale, date_system)
            .or_else(|_| parse_two_part_date_text(value, locale, date_system, current_year));
    };

    let parts: Vec<&str> = value.split(separator).collect();
    let mut is_iso_date = false;
    let mut day_first = true;
    let (day_str, month_str, year_str) = if parts.len() == 3 {
        if parts[0].len() == 4 && parts[0].bytes().all(|b| b.is_ascii_digit()) {
            // ISO date  yyyy-mm-dd
            if !parts[1].chars().all(char::is_numeric) {
                return Err("Not a valid date".to_string());
            }
            if !parts[2].chars().all(char::is_numeric) {
                return Err("Not a valid date".to_string());
            }
            is_iso_date = true;
            (parts[2], parts[1], parts[0])
        } else if parse_month_name(parts[0], locale).is_some() {
            day_first = false;
            (parts[1], parts[0], parts[2])
        } else if parse_month_name(parts[1], locale).is_some() {
            (parts[0], parts[1], parts[2])
        } else {
            //  localized date dd-mm-yyyy or mm-dd-yyyy
            // TODO: A bit hacky, but works for now
            if locale.dates.date_formats.short.starts_with('d') {
                (parts[0], parts[1], parts[2])
            } else {
                day_first = false;
                (parts[1], parts[0], parts[2])
            }
        }
    } else if parts.len() == 2 && separator == '/' && is_digits(parts[0]) && is_digits(parts[1]) {
        return parse_month_and_day(parts[0], parts[1], locale, date_system, current_year);
    } else if parts.len() == 2 && separator != '.' {
        return parse_two_part_date_text(value, locale, date_system, current_year);
    } else {
        return Err("Not a valid date".to_string());
    };
    let (day, day_format) = parse_day(day_str)?;
    let (month, month_format) = parse_month(month_str, locale)?;
    let (year, year_format) = parse_year(year_str)?;
    let serial_number = match date_text_serial(day, month, year, date_system) {
        Ok(n) => n,
        Err(_) => return Err("Not a valid date".to_string()),
    };
    if is_iso_date {
        Ok((
            serial_number,
            format!("yyyy{separator}{month_format}{separator}{day_format}"),
        ))
    } else if !day_first {
        Ok((
            serial_number,
            format!("{month_format}{separator}{day_format}{separator}{year_format}"),
        ))
    } else {
        Ok((
            serial_number,
            format!("{day_format}{separator}{month_format}{separator}{year_format}"),
        ))
    }
}

/// IronXL: tells whether `value` is a date or time text with white space before it, such as
/// `" 2024-01-10"`, `" 1/10/2024"`, `" 1/2"`, `" Jan 10, 2024"` or `" 12:00"`. The text-to-number
/// cast of an operator or a number argument refuses such a text, as Excel does:
/// `=INT(" 2024-01-10")` gives `#VALUE!`. White space only after the text is not white space before
/// it, so `=INT("2024-01-10 ")` gives `45301`. A number text is not a date or time text, so
/// `=INT(" 12 ")` gives `12`. `VALUE`, `DATEVALUE` and the criteria do not call this function, so
/// `=VALUE(" 2024-01-10 ")` reads the text.
///
/// A day and a month name with no year (the `d-mmm` form, such as `" 1-Jan"`) is not refused:
/// Excel reads `=INT(" 1-Jan")` as 1 January of the current year.
pub(crate) fn is_date_or_time_with_leading_white_space(
    value: &str,
    locale: &Locale,
    date_system: DateSystem,
    current_year: Option<i32>,
) -> bool {
    let text = value.trim();
    value.starts_with(char::is_whitespace)
        && !is_day_and_month_name(text, locale)
        && (parse_date(text, locale, date_system, current_year).is_ok()
            || parse_time(text).is_ok()
            || parse_date_time(text, locale, date_system, current_year).is_ok())
}

/// IronXL: true when `text` is a day number, a separator (`/`, `-` or white space) and a month
/// name, with nothing after it, such as `1-Jan`.
fn is_day_and_month_name(text: &str, locale: &Locale) -> bool {
    let parts = match text.split_once(['/', '-']) {
        Some(parts) => Some(parts),
        None => text
            .split_once(char::is_whitespace)
            .map(|(day, month)| (day, month.trim_start())),
    };
    matches!(parts, Some((day, month)) if is_digits(day) && parse_month_name(month, locale).is_some())
}

/// IronXL: reads a long date text with a month name, as Excel does, such as `Jan 2, 2020` or
/// `2 January 2020`. Gives the date serial number and the date format.
///
/// The grammar is:
///
/// long_date -> name_month space day ("," [space] | space) year | day space name_month space year
/// space -> one or more white space characters
///
/// `parse_date` and `DATEVALUE` use this grammar. The text has no white space before or after it.
pub(crate) fn parse_long_date(
    value: &str,
    locale: &Locale,
    date_system: DateSystem,
) -> Result<(i32, String), String> {
    let error = || "Not a valid date".to_string();
    let (first, rest) = value.split_once(char::is_whitespace).ok_or_else(error)?;
    let rest = rest.trim_start();
    // The separator after the day: None for a day first, else a comma or a space.
    let (day_str, month, month_format, year_str, day_separator) =
        if let Some((month, month_format)) = parse_month_name(first, locale) {
            let day_end = rest
                .find(|c: char| c == ',' || c.is_whitespace())
                .ok_or_else(error)?;
            let (day_str, tail) = rest.split_at(day_end);
            match tail.strip_prefix(',') {
                Some(year_str) => (
                    day_str,
                    month,
                    month_format,
                    year_str.trim_start(),
                    Some(","),
                ),
                None => (day_str, month, month_format, tail.trim_start(), Some("")),
            }
        } else {
            let (month_str, year_str) = rest.split_once(char::is_whitespace).ok_or_else(error)?;
            let (month, month_format) = parse_month_name(month_str, locale).ok_or_else(error)?;
            (first, month, month_format, year_str.trim_start(), None)
        };
    let (day, day_format) = parse_day(day_str)?;
    let (year, year_format) = parse_year(year_str)?;
    let serial_number = date_text_serial(day, month, year, date_system).map_err(|_| error())?;
    let format = match day_separator {
        Some(day_separator) => format!("{month_format} {day_format}{day_separator} {year_format}"),
        None => format!("{day_format} {month_format} {year_format}"),
    };
    Ok((serial_number, format))
}

/// IronXL: the value of a time component of 1 or 2 digits from 0 to `maximum`.
fn parse_time_component(text: &str, maximum: u32) -> Option<u32> {
    if text.is_empty() || text.len() > 2 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<u32>().ok().filter(|v| *v <= maximum)
}

/// IronXL: the milliseconds of 1 to 3 digits after the seconds, such as `25` in `12:00:00.25`.
fn parse_time_milliseconds(digits: &str) -> Option<u32> {
    if digits.is_empty() || digits.len() > 3 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let value = digits.parse::<u32>().ok()?;
    Some(value * 10_u32.pow(3 - digits.len() as u32))
}

/// IronXL: reads a time text as Excel does, and gives the fraction of a day and a time format.
///
/// The grammar is:
///
/// time -> hour ":" minute [":" second ["." digits]] [space] [am_pm]
/// hour -> 0 to 23, or 1 to 12 with am_pm; 1 or 2 digits
/// minute, second -> 0 to 59; 1 or 2 digits
/// digits -> 1 to 3 digits after the seconds
/// am_pm -> "AM" | "PM", in any case
///
/// TIMEVALUE and the text-to-number cast (VALUE, an operator, a number argument) use this parser.
pub(crate) fn parse_time(value: &str) -> Result<(f64, String), String> {
    let error = || "Not a valid time".to_string();
    let value = value.trim();
    let upper = value.to_ascii_uppercase();
    let (clock, is_pm) = if let Some(clock) = upper.strip_suffix("AM") {
        (clock.trim_end(), Some(false))
    } else if let Some(clock) = upper.strip_suffix("PM") {
        (clock.trim_end(), Some(true))
    } else {
        (upper.as_str(), None)
    };
    let parts: Vec<&str> = clock.split(':').collect();
    let (hour, minute, second) = match parts.as_slice() {
        [hour, minute] => (*hour, *minute, None),
        [hour, minute, second] => (*hour, *minute, Some(*second)),
        _ => return Err(error()),
    };
    let (second, digits) = match second {
        Some(second) => match second.split_once('.') {
            Some((second, digits)) => (second, Some(digits)),
            None => (second, None),
        },
        None => ("0", None),
    };
    let hour = parse_time_component(hour, 23).ok_or_else(error)?;
    let minute = parse_time_component(minute, 59).ok_or_else(error)?;
    let second = parse_time_component(second, 59).ok_or_else(error)?;
    let milliseconds = match digits {
        Some(digits) => parse_time_milliseconds(digits).ok_or_else(error)?,
        None => 0,
    };
    let hour = match is_pm {
        Some(_) if !(1..=12).contains(&hour) => return Err(error()),
        Some(is_pm) => hour % 12 + if is_pm { 12 } else { 0 },
        None => hour,
    };
    let total_milliseconds = ((hour * 60 + minute) * 60 + second) * 1000 + milliseconds;
    let mut format = match (parts.len(), digits) {
        (2, _) => "h:mm".to_string(),
        (_, Some(digits)) => format!("h:mm:ss.{}", "0".repeat(digits.len())),
        _ => "h:mm:ss".to_string(),
    };
    if is_pm.is_some() {
        format.push_str(" AM/PM");
    }
    Ok((total_milliseconds as f64 / 86_400_000.0, format))
}

/// IronXL: splits a date-time text at the white space before its last word, or before its last two
/// words, such as `6:30 PM`. `parse_date_part` reads the date part and `parse_time_part` reads the
/// time part. Gives both results for the first split that both read.
fn parse_date_and_time<D, T>(
    value: &str,
    parse_date_part: impl Fn(&str) -> Result<D, String>,
    parse_time_part: impl Fn(&str) -> Result<T, String>,
) -> Result<(D, T), String> {
    let value = value.trim();
    let mut date = value;
    for _ in 0..2 {
        let Some(split) = date.trim_end().rfind(char::is_whitespace) else {
            break;
        };
        date = &value[..split];
        if let (Ok(date_part), Ok(time_part)) =
            (parse_date_part(date), parse_time_part(&value[split..]))
        {
            return Ok((date_part, time_part));
        }
    }
    Err("Not a valid date and time".to_string())
}

/// IronXL: reads a date text, then white space, then a time text, as Excel does, such as
/// `1/2/2020 12:00` or `Jan 2, 2020 6:30 PM`. Gives the date serial number plus the fraction of
/// the day, and the date format then the time format.
///
/// The time part is the last word, or the last two words, such as `6:30 PM`. `parse_date` reads
/// the date part, also a date of two parts such as `Jan 2020`, and `parse_time` reads the time part.
pub(crate) fn parse_date_time(
    value: &str,
    locale: &Locale,
    date_system: DateSystem,
    current_year: Option<i32>,
) -> Result<(f64, String), String> {
    let ((serial_number, date_format), (fraction, time_format)) = parse_date_and_time(
        value,
        |date| parse_date(date, locale, date_system, current_year),
        parse_time,
    )?;
    Ok((
        serial_number as f64 + fraction,
        format!("{date_format} {time_format}"),
    ))
}

/// IronXL: reads a date and time text as `parse_date_time` does, and gives only the fraction of the
/// day of its time part. `TIMEVALUE` uses it, because Excel ignores the date part of the text. The
/// date part must be a date that `parse_date` reads, so `2/29/1900 10:00` gives the fraction of
/// `10:00` in a 1900 workbook. The time part comes from `parse_time` directly, not from the serial
/// number minus its integer part, so it is equal to the fraction of the time text alone.
pub(crate) fn parse_date_time_fraction(
    value: &str,
    locale: &Locale,
    date_system: DateSystem,
    current_year: Option<i32>,
) -> Result<f64, String> {
    let (_, (fraction, _)) = parse_date_and_time(
        value,
        |date| parse_date(date, locale, date_system, current_year),
        parse_time,
    )?;
    Ok(fraction)
}

/// IronXL: the whole days that the time text of a `DATEVALUE` text adds to its date, as Excel
/// (en-US) does: `DATEVALUE("Jan 2020 25:00")` gives 2 January 2020. The grammar is:
///
/// time -> clock | hour [space] am_pm | long_hour ":" minute [":" second ["." digits]]
/// clock -> a time that `parse_time` reads; it adds no day
/// hour -> 1 to 12; 1 or 2 digits; it adds no day
/// long_hour -> 24 to 9999, the largest hour of an Excel time entry; it adds long_hour / 24 days
///
/// `minute`, `second`, `digits`, and `am_pm` are as `parse_time` says. A long hour has no am_pm.
pub(crate) fn parse_time_days(value: &str) -> Result<i32, String> {
    let error = || "Not a valid time".to_string();
    let value = value.trim();
    let upper = value.to_ascii_uppercase();
    let hour_of_am_pm = upper
        .strip_suffix("AM")
        .or_else(|| upper.strip_suffix("PM"))
        .map(str::trim_end);
    if parse_time(value).is_ok()
        || hour_of_am_pm
            .and_then(|hour| parse_time_component(hour, 12))
            .is_some_and(|hour| hour >= 1)
    {
        return Ok(0);
    }
    let (hour, clock) = value.split_once(':').ok_or_else(error)?;
    if hour.len() > 4
        || !hour.bytes().all(|b| b.is_ascii_digit())
        || clock.bytes().any(|b| b.is_ascii_alphabetic())
    {
        return Err(error());
    }
    let hour = hour
        .bytes()
        .fold(0, |hour, b| hour * 10 + i32::from(b - b'0'));
    if hour < 24 {
        return Err(error());
    }
    parse_time(&format!("{}:{clock}", hour % 24))?;
    Ok(hour / 24)
}

/// IronXL: reads a date text of two parts with a month name, then white space, then a time text,
/// such as `Jan 2020 12:00` or `2-Jan 6 PM`, as `DATEVALUE` reads it in Excel (en-US).
/// `parse_two_part_date_text` reads the date part and `parse_time_days` reads the time part. Gives
/// the date serial number plus the whole days of the time, so `DATEVALUE` drops the time of the
/// day. A date outside the dates of `date_system` does not read.
pub(crate) fn parse_two_part_date_time_days(
    value: &str,
    locale: &Locale,
    date_system: DateSystem,
    current_year: Option<i32>,
) -> Result<i32, String> {
    let ((serial_number, _), days) = parse_date_and_time(
        value,
        |date| parse_two_part_date_text(date, locale, date_system, current_year),
        parse_time_days,
    )?;
    let serial_number = serial_number + days;
    if serial_number > date_system.maximum_serial() {
        return Err(DATE_OUT_OF_RANGE_MESSAGE.to_string());
    }
    Ok(serial_number)
}

/// IronXL: reads a percent text, a number of `locale` then `%`, such as `50%` or `12.5 %`. Gives the number
/// divided by 100, and its format.
///
/// The text-to-number cast and the criteria grammar use this parser.
pub(crate) fn parse_percent(value: &str, locale: &Locale) -> Result<(f64, String), String> {
    let number = value
        .trim()
        .strip_suffix('%')
        .ok_or_else(|| "Not a percent".to_string())?;
    let symbols = &locale.numbers.symbols;
    let decimal_separator = symbols.decimal.chars().next().unwrap_or('.');
    let group_separator = symbols.group.chars().next().unwrap_or(',');
    let (f, options) = parse_number(number.trim(), decimal_separator, group_separator)?;
    let format = if options.is_scientific {
        "0.00E+00"
    } else if options.decimal_digits > 0 {
        // We ignore the separator. Percentage format with decimals
        "#,##0.00%"
    } else {
        // Percentage format standard
        "#,##0%"
    };
    Ok((f / 100.0, format.to_string()))
}

/// Parses a formatted number, returning the numeric value together with the format
/// Uses heuristics to guess the format string
/// "$ 123,345.678" => (123345.678, "$#,##0.00")
/// "30.34%" => (0.3034, "0.00%")
/// 100€ => (100, "100€")
#[cfg(test)]
pub(crate) fn parse_formatted_number(
    original: &str,
    currencies: &[&str],
    locale: &Locale,
) -> Result<(f64, Option<String>), String> {
    parse_formatted_number_with_date_system(
        original,
        currencies,
        locale,
        DateSystem::Date1900,
        Some(2022),
    )
}

/// IronXL: parses a number like `parse_formatted_number`. A date gives a serial number of
/// `date_system`. A date text without a year, such as `2-Jan`, is in `current_year`, the year of
/// the host clock (see `parse_date`).
pub(crate) fn parse_formatted_number_with_date_system(
    original: &str,
    currencies: &[&str],
    locale: &Locale,
    date_system: DateSystem,
    current_year: Option<i32>,
) -> Result<(f64, Option<String>), String> {
    let value = original.trim();

    // IronXL: a percent or a currency, then a date, a time, a date and a time, and lastly a
    // number. The rule for a number in parentheses reads the same percent, currency and number.
    if let Some(result) = parse_percent_or_currency(value, currencies, locale) {
        return result;
    }

    // check if it is a date. IronXL: read the date from the trimmed value, as Excel does
    if let Ok((serial_number, format)) = parse_date(value, locale, date_system, current_year) {
        return Ok((serial_number as f64, Some(format)));
    }

    // IronXL: check if it is a time, such as 12:00:00.25
    if let Ok((fraction, format)) = parse_time(value) {
        return Ok((fraction, Some(format)));
    }

    // IronXL: check if it is a date and a time, such as 1/2/2020 12:00
    if let Ok((serial_number, format)) = parse_date_time(value, locale, date_system, current_year) {
        return Ok((serial_number, Some(format)));
    }

    // Lastly we check if it is a number
    parse_plain_number(value, locale)
}

/// IronXL: reads a number text in one pair of parentheses as the negative number, as Excel 16.0
/// does: `(5)` gives -5. White space before and after the parentheses is read. The text in the
/// parentheses is a percent, a currency or a number of `parse_formatted_number_with_date_system`,
/// with group separators, a decimal point and an exponent: `(1,234.5)`, `($5)`, `(5%)` and `(1E3)`.
/// A sign before the first digit, a missing parenthesis, and a date or a time in the parentheses
/// give an error: `(-5)`, `-(5)`, `(5` and `(2024-01-10)`.
///
/// The text-to-number cast of an operator, a number argument and an array element, and `VALUE`,
/// use this rule after the shared parse fails. Typed cell input and the criteria do not use it.
pub(crate) fn parse_number_in_parentheses(
    original: &str,
    currencies: &[&str],
    locale: &Locale,
) -> Result<f64, String> {
    let error = || "Not a number in parentheses".to_string();
    let inner = text_in_parentheses(original).ok_or_else(error)?;
    if inner
        .chars()
        .take_while(|c| !c.is_ascii_digit())
        .any(|c| c == '-' || c == '+')
    {
        return Err(error());
    }
    let (f, _) = match parse_percent_or_currency(inner, currencies, locale) {
        Some(result) => result?,
        None => parse_plain_number(inner, locale)?,
    };
    // 0.0 - f, not -f, so (0) gives 0 and not -0.
    Ok(0.0 - f)
}

/// IronXL: true when `value`, without the white space before and after it, starts with `(` and
/// ends with `)`, such as `(5)` or ` (abc) `.
pub(crate) fn is_in_parentheses(value: &str) -> bool {
    text_in_parentheses(value).is_some()
}

/// IronXL: the text between `(` at the start and `)` at the end of `value`, without the white space
/// before and after `value`. `None` when a parenthesis is missing.
fn text_in_parentheses(value: &str) -> Option<&str> {
    value
        .trim()
        .strip_prefix('(')
        .and_then(|text| text.strip_suffix(')'))
}

/// IronXL: reads a percent text or a currency text of `currencies`, as
/// `parse_formatted_number_with_date_system` does. `None` when the text has no `%` at its end and
/// no currency symbol at its start or end.
fn parse_percent_or_currency(
    value: &str,
    currencies: &[&str],
    locale: &Locale,
) -> Option<Result<(f64, Option<String>), String>> {
    let scientific_format = "0.00E+00";

    let symbols = &locale.numbers.symbols;
    let decimal_separator = symbols.decimal.chars().next().unwrap_or('.');
    let group_separator = symbols.group.chars().next().unwrap_or(',');

    // Check if it is a percentage
    if value.ends_with('%') {
        return Some(parse_percent(value, locale).map(|(f, format)| (f, Some(format))));
    }

    // check if it is a currency in currencies
    let parse = |p: &str| parse_number(p.trim(), decimal_separator, group_separator);
    for currency in currencies {
        if let Some(p) = value.strip_prefix(&format!("-{currency}")) {
            return Some(parse(p).map(|(f, options)| {
                if options.is_scientific {
                    return (f, Some(scientific_format.to_string()));
                }
                if options.decimal_digits > 0 {
                    return (-f, Some(format!("{currency}#,##0.00")));
                }
                (-f, Some(format!("{currency}#,##0")))
            }));
        } else if let Some(p) = value.strip_prefix(currency) {
            return Some(parse(p).map(|(f, options)| {
                if options.is_scientific {
                    return (f, Some(scientific_format.to_string()));
                }
                if options.decimal_digits > 0 {
                    return (f, Some(format!("{currency}#,##0.00")));
                }
                (f, Some(format!("{currency}#,##0")))
            }));
        } else if let Some(p) = value.strip_suffix(currency) {
            return Some(parse(p).map(|(f, options)| {
                if options.is_scientific {
                    return (f, Some(scientific_format.to_string()));
                }
                if options.decimal_digits > 0 {
                    let currency_format = &format!("#,##0.00{currency}");
                    return (f, Some(currency_format.to_string()));
                }
                let currency_format = &format!("#,##0{currency}");
                (f, Some(currency_format.to_string()))
            }));
        }
    }
    None
}

/// IronXL: reads a number text with group separators, a decimal point and an exponent of `locale`,
/// as `parse_formatted_number_with_date_system` does, and guesses its format.
fn parse_plain_number(value: &str, locale: &Locale) -> Result<(f64, Option<String>), String> {
    let symbols = &locale.numbers.symbols;
    let decimal_separator = symbols.decimal.chars().next().unwrap_or('.');
    let group_separator = symbols.group.chars().next().unwrap_or(',');
    let (f, options) = parse_number(value, decimal_separator, group_separator)?;
    if options.is_scientific {
        return Ok((f, Some("0.00E+00".to_string())));
    }
    if options.has_commas {
        if options.decimal_digits > 0 {
            // group separator and two decimal points
            return Ok((f, Some("#,##0.00".to_string())));
        }
        // Group separator and no decimal points
        return Ok((f, Some("#,##0".to_string())));
    }
    Ok((f, None))
}

struct NumberOptions {
    has_commas: bool,
    is_scientific: bool,
    decimal_digits: usize,
}

// tries to parse 'value' as a number.
// If it is a number it either uses commas as thousands separator or it does not
fn parse_number(
    value: &str,
    decimal_separator: char,
    group_separator: char,
) -> Result<(f64, NumberOptions), String> {
    let mut position = 0;
    let characters: Vec<char> = value.chars().collect();
    let len = characters.len();
    if len == 0 {
        return Err("Cannot parse number".to_string());
    }
    let mut chars = String::from("");
    let mut group_separator_index = Vec::new();
    // get the sign
    let sign = if characters[0] == '-' {
        position += 1;
        -1.0
    } else if characters[0] == '+' {
        position += 1;
        1.0
    } else {
        1.0
    };

    if position >= len {
        return Err("Cannot parse number".to_string());
    }

    if characters[position] == group_separator {
        return Err("Cannot parse number".to_string());
    }

    // numbers before the decimal point
    while position < len {
        let x = characters[position];
        if x.is_ascii_digit() {
            chars.push(x);
        } else if x == group_separator {
            group_separator_index.push(chars.len());
        } else {
            break;
        }
        position += 1;
    }
    // Check the group separator is in multiples of three
    for index in &group_separator_index {
        if (chars.len() - index) % 3 != 0 {
            return Err("Cannot parse number".to_string());
        }
    }
    let mut decimal_digits = 0;
    if position < len && characters[position] == decimal_separator {
        // numbers after the decimal point
        chars.push('.');
        position += 1;
        let start_position = 0;
        while position < len {
            let x = characters[position];
            if x.is_ascii_digit() {
                chars.push(x);
            } else {
                break;
            }
            position += 1;
        }
        decimal_digits = position - start_position;
    }
    let mut is_scientific = false;
    if position + 1 < len && (characters[position] == 'e' || characters[position] == 'E') {
        // exponential side
        is_scientific = true;
        let x = characters[position + 1];
        if x == '-' || x == '+' || x.is_ascii_digit() {
            chars.push('e');
            chars.push(x);
            position += 2;
            while position < len {
                let x = characters[position];
                if x.is_ascii_digit() {
                    chars.push(x);
                } else {
                    break;
                }
                position += 1;
            }
        }
    }
    if position != len {
        return Err("Could not parse number".to_string());
    };
    match chars.parse::<f64>() {
        Err(_) => Err("Failed to parse to double".to_string()),
        Ok(v) => Ok((
            sign * v,
            NumberOptions {
                has_commas: !group_separator_index.is_empty(),
                is_scientific,
                decimal_digits,
            },
        )),
    }
}
