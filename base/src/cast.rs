use crate::{
    calc_result::{CalcResult, Range},
    expressions::{
        parser::{ArrayNode, Node},
        token::Error,
        types::CellReferenceIndex,
    },
    formatter::{
        dates::year_of_serial,
        format::{
            is_date_or_time_with_leading_white_space, parse_formatted_number_with_date_system,
            parse_number_in_parentheses,
        },
    },
    model::Model,
};

pub(crate) enum NumberOrArray {
    Number(f64),
    Array(Vec<Vec<ArrayNode>>),
}

/// A scalar CalcResult or a 2-D array, used for element-wise comparison.
pub(crate) enum ValueOrArray {
    Value(CalcResult),
    Array(Vec<Vec<ArrayNode>>),
}

/// A scalar string or a 2-D array, used for element-wise text operations.
pub(crate) enum StringOrArray {
    String(String),
    Array(Vec<Vec<ArrayNode>>),
}

/// Collapses a scalar [`CalcResult`] into a single array element.
/// Ranges, arrays and lambdas cannot be a single element, so they become `#VALUE!`.
pub(crate) fn calc_result_to_array_node(result: CalcResult) -> ArrayNode {
    match result {
        CalcResult::Number(n) => ArrayNode::Number(n),
        CalcResult::Boolean(b) => ArrayNode::Boolean(b),
        CalcResult::String(s) => ArrayNode::String(s),
        CalcResult::Error { error, .. } => ArrayNode::Error(error),
        CalcResult::EmptyCell | CalcResult::EmptyArg => ArrayNode::Empty,
        _ => ArrayNode::Error(Error::VALUE),
    }
}

/// Converts a single array element to a string using the same rules as
/// [`Model::cast_to_string`]. Errors propagate.
pub(crate) fn array_node_to_string(node: &ArrayNode) -> Result<String, Error> {
    match node {
        ArrayNode::Number(f) => Ok(format!("{f}")),
        ArrayNode::String(s) => Ok(s.clone()),
        ArrayNode::Boolean(b) => Ok(if *b {
            "TRUE".to_string()
        } else {
            "FALSE".to_string()
        }),
        ArrayNode::Empty => Ok("".to_string()),
        ArrayNode::Error(e) => Err(e.clone()),
    }
}

impl<'a> Model<'a> {
    /// IronXL: the year of the host clock at the time zone of the model, as `TODAY` reads it. The
    /// text-to-number parse reads a date text without a year, such as `2-Jan`, in this year.
    /// `None` when the clock is not a date.
    pub(crate) fn current_year(&self) -> Option<i32> {
        crate::tz::excel_serial_for_now(&self.tz).and_then(year_of_serial)
    }

    /// IronXL: the text-to-number cast of an operator, a number argument, and each text element
    /// of an array or a range. The value is inside the Excel number range, see
    /// [`number_text_in_excel_range`].
    pub(crate) fn cast_number(&self, s: &str) -> Option<f64> {
        let value = self.cast_number_without_range(s)?;
        self.number_text_in_locale_range(s, value)
    }

    /// IronXL: [`number_text_in_excel_range`] with the decimal and group separators of the locale.
    pub(crate) fn number_text_in_locale_range(&self, text: &str, value: f64) -> Option<f64> {
        let symbols = &self.locale.numbers.symbols;
        number_text_in_excel_range(
            text,
            value,
            symbols.decimal.chars().next().unwrap_or('.'),
            symbols.group.chars().next().unwrap_or(','),
        )
    }

    fn cast_number_without_range(&self, s: &str) -> Option<f64> {
        match s.trim().parse::<f64>() {
            // IronXL: Rust also reads `inf`, `NaN`, and `infinity`, with a sign and in any letter
            // case. Excel refuses these texts, as `VALUE` does, so a value that is not finite
            // goes to the shared parser, which refuses them.
            Ok(f) if f.is_finite() => Some(f),
            _ => {
                // IronXL: Excel refuses a date or time text with white space before it in this
                // cast. White space only after the text is read.
                let current_year = self.current_year();
                if is_date_or_time_with_leading_white_space(
                    s,
                    self.locale,
                    self.date_system,
                    current_year,
                ) {
                    return None;
                }
                let currency = &self.locale.currency.symbol;
                let mut currencies = vec!["$", "€"];
                if !currencies.iter().any(|e| *e == currency) {
                    currencies.push(currency);
                }
                // Try to parse as a formatted number (e.g., dates, currencies, percentages)
                if let Ok((v, _number_format)) = parse_formatted_number_with_date_system(
                    s,
                    &currencies,
                    self.locale,
                    self.date_system,
                    current_year,
                ) {
                    return Some(v);
                }
                // IronXL: a number text in one pair of parentheses is the negative number, as
                // Excel reads it: `="(5)"+0` gives -5.
                parse_number_in_parentheses(s, &currencies, self.locale).ok()
            }
        }
    }
    pub(crate) fn get_number_or_array(
        &mut self,
        node: &Node,
        cell: CellReferenceIndex,
    ) -> Result<NumberOrArray, CalcResult> {
        match self.evaluate_node_in_context(node, cell) {
            CalcResult::Number(f) => Ok(NumberOrArray::Number(f)),
            CalcResult::String(s) => match self.cast_number(&s) {
                Some(f) => Ok(NumberOrArray::Number(f)),
                None => Err(CalcResult::new_error(
                    Error::VALUE,
                    cell,
                    "Expecting number".to_string(),
                )),
            },
            CalcResult::Boolean(f) => {
                if f {
                    Ok(NumberOrArray::Number(1.0))
                } else {
                    Ok(NumberOrArray::Number(0.0))
                }
            }
            CalcResult::EmptyCell | CalcResult::EmptyArg => Ok(NumberOrArray::Number(0.0)),
            CalcResult::Range { left, right } => {
                let sheet = left.sheet;
                if sheet != right.sheet {
                    return Err(CalcResult::Error {
                        error: Error::ERROR,
                        origin: cell,
                        message: "3D ranges are not allowed".to_string(),
                    });
                }
                // we need to convert the range into an array
                let mut array = Vec::new();
                for row in left.row..=right.row {
                    let mut row_data = Vec::new();
                    for column in left.column..=right.column {
                        let value =
                            match self.evaluate_cell(CellReferenceIndex { sheet, column, row }) {
                                CalcResult::String(s) => ArrayNode::String(s),
                                CalcResult::Number(f) => ArrayNode::Number(f),
                                CalcResult::Boolean(b) => ArrayNode::Boolean(b),
                                CalcResult::Error { error, .. } => ArrayNode::Error(error),
                                CalcResult::Range { .. } => {
                                    // if we do things right this can never happen.
                                    // the evaluation of a cell should never return a range
                                    ArrayNode::Number(0.0)
                                }
                                CalcResult::EmptyCell => ArrayNode::Empty,
                                CalcResult::EmptyArg => ArrayNode::Empty,
                                CalcResult::Array(_) | CalcResult::Lambda(_) => {
                                    // if we do things right this can never happen.
                                    // the evaluation of a cell should never return an array or lambda
                                    ArrayNode::Number(0.0)
                                }
                            };
                        row_data.push(value);
                    }
                    array.push(row_data);
                }
                Ok(NumberOrArray::Array(array))
            }
            CalcResult::Array(s) => Ok(NumberOrArray::Array(s)),
            error @ CalcResult::Error { .. } => Err(error),
            CalcResult::Lambda(_) => Err(CalcResult::new_error(
                Error::VALUE,
                cell,
                "LAMBDA cannot be used as a number".to_string(),
            )),
        }
    }

    /// Like `get_number_or_array` but preserves the full CalcResult type (no coercion to f64).
    /// Used for element-wise comparison operators.
    pub(crate) fn get_value_or_array(
        &mut self,
        node: &Node,
        cell: CellReferenceIndex,
    ) -> Result<ValueOrArray, CalcResult> {
        match self.evaluate_node_in_context(node, cell) {
            error @ CalcResult::Error { .. } => Err(error),
            CalcResult::Range { left, right } => {
                Ok(ValueOrArray::Array(self.evaluate_range(left, right)))
            }
            CalcResult::Array(arr) => Ok(ValueOrArray::Array(arr)),
            other => Ok(ValueOrArray::Value(other)),
        }
    }

    /// Like `get_number_or_array` but for text: scalars are coerced to a `String`,
    /// ranges and arrays are returned as a 2-D array (to be processed element-wise).
    pub(crate) fn get_string_or_array(
        &mut self,
        node: &Node,
        cell: CellReferenceIndex,
    ) -> Result<StringOrArray, CalcResult> {
        match self.evaluate_node_in_context(node, cell) {
            error @ CalcResult::Error { .. } => Err(error),
            CalcResult::Range { left, right } => {
                Ok(StringOrArray::Array(self.evaluate_range(left, right)))
            }
            CalcResult::Array(arr) => Ok(StringOrArray::Array(arr)),
            other => Ok(StringOrArray::String(self.cast_to_string(other, cell)?)),
        }
    }

    /// Applies a scalar numeric transform element-wise over a node that may evaluate
    /// to a number, a range, or an array. Mirrors the `single_number_fn!` /
    /// `date_part_fn!` macros but accepts a closure, so callers can capture extra
    /// scalar arguments (e.g. WEEKDAY's `return_type`) or use non-arithmetic
    /// transforms (e.g. date helpers).
    ///
    /// Element coercion matches the rest of the array machinery: booleans → 0/1,
    /// empty → 0, strings are parsed with `cast_number` (`#VALUE!` if they don't
    /// parse), and errors propagate.
    pub(crate) fn apply_number_unary(
        &mut self,
        node: &Node,
        cell: CellReferenceIndex,
        op: impl Fn(f64) -> Result<f64, Error>,
    ) -> CalcResult {
        match self.get_number_or_array(node, cell) {
            Ok(NumberOrArray::Number(f)) => match op(f) {
                Ok(x) => CalcResult::Number(x),
                Err(e) => CalcResult::new_error(e, cell, String::new()),
            },
            Ok(NumberOrArray::Array(a)) => {
                let mut array = Vec::with_capacity(a.len());
                for row in a {
                    let mut data_row = Vec::with_capacity(row.len());
                    for value in row {
                        let n = match value {
                            ArrayNode::Number(n) => Some(n),
                            ArrayNode::Boolean(b) => Some(if b { 1.0 } else { 0.0 }),
                            ArrayNode::Empty => Some(0.0),
                            ArrayNode::String(s) => self.cast_number(&s),
                            ArrayNode::Error(e) => {
                                data_row.push(ArrayNode::Error(e));
                                continue;
                            }
                        };
                        let out = match n {
                            Some(f) => match op(f) {
                                Ok(x) => ArrayNode::Number(x),
                                Err(e) => ArrayNode::Error(e),
                            },
                            None => ArrayNode::Error(Error::VALUE),
                        };
                        data_row.push(out);
                    }
                    array.push(data_row);
                }
                CalcResult::Array(array)
            }
            Err(e) => e,
        }
    }

    pub(crate) fn get_number(
        &mut self,
        node: &Node,
        cell: CellReferenceIndex,
    ) -> Result<f64, CalcResult> {
        let result = self.evaluate_node_in_context(node, cell);
        self.cast_to_number(result, cell)
    }

    pub(crate) fn cast_to_number(
        &mut self,
        result: CalcResult,
        cell: CellReferenceIndex,
    ) -> Result<f64, CalcResult> {
        match result {
            CalcResult::Number(f) => Ok(f),
            CalcResult::String(s) => match self.cast_number(&s) {
                Some(f) => Ok(f),
                None => Err(CalcResult::new_error(
                    Error::VALUE,
                    cell,
                    "Expecting number".to_string(),
                )),
            },
            CalcResult::Boolean(f) => {
                if f {
                    Ok(1.0)
                } else {
                    Ok(0.0)
                }
            }
            CalcResult::EmptyCell | CalcResult::EmptyArg => Ok(0.0),
            error @ CalcResult::Error { .. } => Err(error),
            CalcResult::Range { .. } => Err(CalcResult::Error {
                error: Error::NIMPL,
                origin: cell,
                message: "Arrays not supported yet".to_string(),
            }),
            CalcResult::Array(_) | CalcResult::Lambda(_) => Err(CalcResult::Error {
                error: Error::NIMPL,
                origin: cell,
                message: "Arrays not supported yet".to_string(),
            }),
        }
    }

    pub(crate) fn get_number_no_bools(
        &mut self,
        node: &Node,
        cell: CellReferenceIndex,
    ) -> Result<f64, CalcResult> {
        let result = self.evaluate_node_in_context(node, cell);
        if matches!(result, CalcResult::Boolean(_)) {
            return Err(CalcResult::new_error(
                Error::VALUE,
                cell,
                "Expecting number".to_string(),
            ));
        }
        self.cast_to_number(result, cell)
    }

    pub(crate) fn get_string(
        &mut self,
        node: &Node,
        cell: CellReferenceIndex,
    ) -> Result<String, CalcResult> {
        let result = self.evaluate_node_in_context(node, cell);
        self.cast_to_string(result, cell)
    }

    pub(crate) fn cast_to_string(
        &mut self,
        result: CalcResult,
        cell: CellReferenceIndex,
    ) -> Result<String, CalcResult> {
        // FIXME: I think when casting a number we should convert it to_precision(x, 15)
        // See function Exact
        match result {
            CalcResult::Number(f) => Ok(format!("{f}")),
            CalcResult::String(s) => Ok(s),
            CalcResult::Boolean(f) => {
                if f {
                    Ok("TRUE".to_string())
                } else {
                    Ok("FALSE".to_string())
                }
            }
            CalcResult::EmptyCell | CalcResult::EmptyArg => Ok("".to_string()),
            error @ CalcResult::Error { .. } => Err(error),
            CalcResult::Range { .. } => Err(CalcResult::Error {
                error: Error::NIMPL,
                origin: cell,
                message: "Arrays not supported yet".to_string(),
            }),
            CalcResult::Array(_) | CalcResult::Lambda(_) => Err(CalcResult::Error {
                error: Error::NIMPL,
                origin: cell,
                message: "Arrays not supported yet".to_string(),
            }),
        }
    }

    pub(crate) fn get_boolean(
        &mut self,
        node: &Node,
        cell: CellReferenceIndex,
    ) -> Result<bool, CalcResult> {
        let result = self.evaluate_node_in_context(node, cell);
        self.cast_to_bool(result, cell)
    }

    pub(crate) fn cast_to_bool(
        &mut self,
        result: CalcResult,
        cell: CellReferenceIndex,
    ) -> Result<bool, CalcResult> {
        match result {
            CalcResult::Number(f) => {
                if f == 0.0 {
                    return Ok(false);
                }
                Ok(true)
            }
            CalcResult::String(s) => {
                if s.to_lowercase() == *"true" {
                    return Ok(true);
                } else if s.to_lowercase() == *"false" {
                    return Ok(false);
                }
                Err(CalcResult::Error {
                    error: Error::VALUE,
                    origin: cell,
                    message: "Expected boolean".to_string(),
                })
            }
            CalcResult::Boolean(b) => Ok(b),
            CalcResult::EmptyCell | CalcResult::EmptyArg => Ok(false),
            error @ CalcResult::Error { .. } => Err(error),
            CalcResult::Range { .. } => Err(CalcResult::Error {
                error: Error::NIMPL,
                origin: cell,
                message: "Arrays not supported yet".to_string(),
            }),
            CalcResult::Array(_) | CalcResult::Lambda(_) => Err(CalcResult::Error {
                error: Error::NIMPL,
                origin: cell,
                message: "Arrays not supported yet".to_string(),
            }),
        }
    }

    /// IronXL: gives the number of rows and columns of an argument that a function reads as an
    /// array or a reference, as `ROWS` and `COLUMNS` do in Excel. A reference gives the size of its
    /// range, an array gives its size, and each other value is an array of one element. An error
    /// argument gives its error. An error element of an array does not change the size.
    pub(crate) fn get_shape(
        &mut self,
        node: &Node,
        cell: CellReferenceIndex,
    ) -> Result<(i32, i32), CalcResult> {
        if let Node::ReferenceKind { .. } = node {
            return Ok((1, 1));
        }
        match self.evaluate_reference_argument(node, cell) {
            CalcResult::Range { left, right } => {
                Ok((right.row - left.row + 1, right.column - left.column + 1))
            }
            CalcResult::Array(array) => Ok((
                array.len() as i32,
                array.first().map(|row| row.len()).unwrap_or(0) as i32,
            )),
            error @ CalcResult::Error { .. } => Err(error),
            CalcResult::Lambda(_) => Err(CalcResult::Error {
                error: Error::VALUE,
                origin: cell,
                message: "Expected array or reference".to_string(),
            }),
            CalcResult::String(_)
            | CalcResult::Number(_)
            | CalcResult::Boolean(_)
            | CalcResult::EmptyCell
            | CalcResult::EmptyArg => Ok((1, 1)),
        }
    }

    // tries to return a reference. That is either a reference or a formula that evaluates to a range/reference
    pub(crate) fn get_reference(
        &mut self,
        node: &Node,
        cell: CellReferenceIndex,
    ) -> Result<Range, CalcResult> {
        match node {
            Node::ReferenceKind {
                column,
                absolute_column,
                row,
                absolute_row,
                sheet_index,
                sheet_name: _,
            } => {
                let left = CellReferenceIndex {
                    sheet: *sheet_index,
                    row: if *absolute_row { *row } else { *row + cell.row },
                    column: if *absolute_column {
                        *column
                    } else {
                        *column + cell.column
                    },
                };

                Ok(Range { left, right: left })
            }
            _ => {
                let value = self.evaluate_reference_argument(node, cell);
                if value.is_error() {
                    return Err(value);
                }
                if let CalcResult::Range { left, right } = value {
                    Ok(Range { left, right })
                } else {
                    Err(CalcResult::Error {
                        error: Error::VALUE,
                        origin: cell,
                        message: "Expected reference".to_string(),
                    })
                }
            }
        }
    }
}

/// IronXL: the largest magnitude that Excel reads from a number text is less than this value.
/// Excel 16.0 refuses `1e308` and reads `9.99999999999999e307`.
const EXCEL_TEXT_NUMBER_LIMIT: f64 = 1e308;

/// IronXL: the smallest magnitude that Excel reads from a number text. Excel 16.0 reads `1e-309`
/// as 0 and refuses `1e-310`.
const EXCEL_TEXT_NUMBER_FLOOR: f64 = 1e-309;

/// IronXL: the decimal exponent of [`EXCEL_TEXT_NUMBER_FLOOR`]. A scientific text whose first
/// digit that is not 0 has a lower decimal exponent is less than 1E-309. The check reads the
/// digits of the text, because a double near 1E-309 has fewer than 15 significant digits.
const EXCEL_TEXT_NUMBER_FLOOR_EXPONENT: i64 = -309;

/// IronXL: the largest exponent that a zero with an exponent can have, after Excel subtracts the
/// count of digits after the point. Excel 16.0 reads `0.0e309` as 0 and refuses `0e309`.
const EXCEL_ZERO_EXPONENT_LIMIT: i64 = 308;

/// IronXL: the count of significant digits that Excel keeps of a number. Excel 16.0 rounds
/// `2.2250738585072014e-308` to 2.22507385850720E-308 before the check of the smallest normal
/// double, so the text gives 0.
const EXCEL_SIGNIFICANT_DIGITS: usize = 15;

/// IronXL: `magnitude` rounded to [`EXCEL_SIGNIFICANT_DIGITS`] significant digits, with one decimal
/// format and one decimal parse.
fn rounded_to_excel_precision(magnitude: f64) -> f64 {
    format!(
        "{magnitude:.precision$e}",
        precision = EXCEL_SIGNIFICANT_DIGITS - 1
    )
    .parse::<f64>()
    .unwrap_or(magnitude)
}

/// IronXL: a number text in scientific notation, such as `-1,000.5e+3%`.
struct ScientificText {
    /// The sign, the digits, and a `.` point, with no group separator.
    mantissa: String,
    /// The decimal exponent. A trailing `%` subtracts 2.
    exponent: i64,
    /// The count of digits after the point of the mantissa.
    fraction_digits: i64,
    /// The decimal exponent of the first digit that is not 0, with the exponent and the `%`.
    /// `None` when each digit is 0.
    first_digit_exponent: Option<i64>,
}

impl ScientificText {
    /// The value of the text, with one decimal parse. A percent moves the decimal exponent, so the
    /// value does not overflow before the division by 100.
    fn value(&self) -> f64 {
        format!("{}e{}", self.mantissa, self.exponent)
            .parse::<f64>()
            .unwrap_or(f64::NAN)
    }
}

/// IronXL: the digits of `text` as an exponent, from a large positive value to a large negative
/// value. `None` when `text` is not an optional sign and one digit or more.
fn exponent_of(text: &str) -> Option<i64> {
    let (sign, digits) = match text.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let magnitude = digits.bytes().fold(0_i64, |total, byte| {
        total
            .saturating_mul(10)
            .saturating_add(i64::from(byte - b'0'))
    });
    Some(sign * magnitude)
}

/// IronXL: reads `text` as a number in scientific notation: an optional sign, digits with group
/// separators, an optional point and digits, `e` or `E`, an exponent, and an optional `%`. White
/// space can come before and after the text and before the `%`. `None` for any other text.
fn scientific_text(
    text: &str,
    decimal_separator: char,
    group_separator: char,
) -> Option<ScientificText> {
    let text = text.trim();
    let (text, percent_shift) = match text.strip_suffix('%') {
        Some(number) => (number.trim_end(), 2),
        None => (text, 0),
    };
    let (mantissa_text, exponent_text) = text.split_once(['e', 'E'])?;
    let exponent = exponent_of(exponent_text)?.saturating_sub(percent_shift);
    let (sign, unsigned) = match mantissa_text.strip_prefix('-') {
        Some(unsigned) => ("-", unsigned),
        None => ("", mantissa_text.strip_prefix('+').unwrap_or(mantissa_text)),
    };
    let (whole, fraction) = match unsigned.split_once(decimal_separator) {
        Some((whole, fraction)) => (whole, fraction),
        None => (unsigned, ""),
    };
    let whole: String = whole.chars().filter(|c| *c != group_separator).collect();
    let digits_only = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if whole.len() + fraction.len() == 0 || !digits_only(&whole) || !digits_only(fraction) {
        return None;
    }
    let first_digit_place = match whole.bytes().position(|byte| byte != b'0') {
        Some(index) => Some((whole.len() - 1 - index) as i64),
        None => fraction
            .bytes()
            .position(|byte| byte != b'0')
            .map(|index| -(index as i64) - 1),
    };
    Some(ScientificText {
        mantissa: format!("{sign}0{whole}.{fraction}0"),
        exponent,
        fraction_digits: fraction.len() as i64,
        first_digit_exponent: first_digit_place.map(|place| place.saturating_add(exponent)),
    })
}

/// IronXL: the value of a number text inside the Excel number range, as Excel 16.0 reads it.
/// `value` is the value that the parse of `text` gives. `None` means that Excel refuses the text
/// with `#VALUE!`.
///
/// 1. A trailing `%` applies first. For a scientific text it moves the decimal exponent, so
///    `1e309%` gives 1E+307.
/// 2. A zero with an exponent: the exponent minus the count of digits after the point must be from
///    -308 to 308. So `0.0e309` gives 0, and `0e309` and `0e-309` are refused.
/// 3. A magnitude of 1E+308 or more is refused, so `1e308` and `1e400` are refused.
/// 4. A magnitude that is not 0 and less than 1E-309 is refused, so `1e-310` is refused. For a
///    scientific text the check reads the digits of the text before any rounding, so
///    `9.999999999999995e-310` is refused, though its double is equal to the double of `1e-309`.
/// 5. A magnitude that, rounded to 15 significant digits, is less than the smallest normal double
///    gives 0. So `1e-309`, `2.2250738585072e-308`, and `2.2250738585072014e-308` give 0, and
///    `2.22507385850721e-308` stays.
/// 6. Other values stay.
pub(crate) fn number_text_in_excel_range(
    text: &str,
    value: f64,
    decimal_separator: char,
    group_separator: char,
) -> Option<f64> {
    let value = match scientific_text(text, decimal_separator, group_separator) {
        Some(scientific) => match scientific.first_digit_exponent {
            None => {
                let exponent = scientific
                    .exponent
                    .saturating_sub(scientific.fraction_digits);
                return (-EXCEL_ZERO_EXPONENT_LIMIT..=EXCEL_ZERO_EXPONENT_LIMIT)
                    .contains(&exponent)
                    .then_some(0.0);
            }
            Some(first_digit_exponent) => {
                if first_digit_exponent < EXCEL_TEXT_NUMBER_FLOOR_EXPONENT {
                    return None;
                }
                scientific.value()
            }
        },
        None => value,
    };
    let magnitude = value.abs();
    if value == 0.0 {
        Some(value)
    } else if !magnitude.is_finite()
        || magnitude >= EXCEL_TEXT_NUMBER_LIMIT
        || magnitude < EXCEL_TEXT_NUMBER_FLOOR
    {
        None
    } else if rounded_to_excel_precision(magnitude) < f64::MIN_POSITIVE {
        Some(0.0)
    } else {
        Some(value)
    }
}
