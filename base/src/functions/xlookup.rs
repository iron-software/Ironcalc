use crate::constants::{LAST_COLUMN, LAST_ROW};
use crate::expressions::parser::ArrayNode;
use crate::expressions::types::CellReferenceIndex;
use crate::worksheet::WorksheetDimension;
use crate::{
    calc_result::CalcResult, expressions::parser::Node, expressions::token::Error, model::Model,
};

use crate::cast::calc_result_to_array_node;
use crate::functions::logical::{if_arg_at, IfArg};

use super::{
    binary_search::{
        binary_search_descending_or_greater, binary_search_descending_or_smaller,
        binary_search_or_greater, binary_search_or_smaller,
    },
    lookup_and_reference::array_node_to_calc_result,
    util::{compare_values, from_wildcard_to_regex, result_matches_regex},
};

#[derive(PartialEq, Clone, Copy)]
enum SearchMode {
    StartAtFirstItem = 1,
    StartAtLastItem = -1,
    BinarySearchDescending = -2,
    BinarySearchAscending = 2,
}

#[derive(PartialEq, Clone, Copy)]
enum MatchMode {
    ExactMatchSmaller = -1,
    ExactMatch = 0,
    ExactMatchLarger = 1,
    WildcardMatch = 2,
}

// lookup_value in array, match_mode search_mode
fn linear_search(
    lookup_value: &CalcResult,
    array: &[CalcResult],
    search_mode: SearchMode,
    match_mode: MatchMode,
) -> Option<usize> {
    let length = array.len();

    match match_mode {
        MatchMode::ExactMatch => {
            // exact match
            for l in 0..length {
                let index = if search_mode == SearchMode::StartAtFirstItem {
                    l
                } else {
                    length - l - 1
                };

                let value = &array[index];
                if compare_values(value, lookup_value) == 0 {
                    return Some(index);
                }
            }
            return None;
        }
        MatchMode::ExactMatchSmaller | MatchMode::ExactMatchLarger => {
            // exact match, if none found return the next smaller/larger item
            let mut found_index = 0;
            let mut approx = None;
            let m_mode = match_mode as i32;
            for l in 0..length {
                let index = if search_mode == SearchMode::StartAtFirstItem {
                    l
                } else {
                    length - l - 1
                };

                let value = &array[index];
                let c = compare_values(value, lookup_value);
                if c == 0 {
                    return Some(index);
                } else if c == m_mode {
                    match approx {
                        None => {
                            approx = Some(value.clone());
                            found_index = index;
                        }
                        Some(ref p) => {
                            if compare_values(p, value) == m_mode {
                                approx = Some(value.clone());
                                found_index = index;
                            }
                        }
                    }
                }
            }
            if approx.is_none() {
                return None;
            } else {
                return Some(found_index);
            }
        }
        MatchMode::WildcardMatch => {
            let result_matches: Box<dyn Fn(&CalcResult) -> bool> =
                if let CalcResult::String(s) = &lookup_value {
                    if let Ok(reg) = from_wildcard_to_regex(&s.to_lowercase(), true) {
                        Box::new(move |x| result_matches_regex(x, &reg))
                    } else {
                        Box::new(move |_| false)
                    }
                } else {
                    Box::new(move |x| compare_values(x, lookup_value) == 0)
                };
            for l in 0..length {
                let index = if search_mode == SearchMode::StartAtFirstItem {
                    l
                } else {
                    length - l - 1
                };
                let value = &array[index];
                if result_matches(value) {
                    return Some(index);
                }
            }
        }
    }
    None
}

/// How XLOOKUP reads the return array: by rows for a lookup column, by columns for a lookup row.
#[derive(Clone, Copy, PartialEq)]
enum Direction {
    Vertical,
    Horizontal,
}

/// The direction in which a return array of shape `result` matches a lookup array of shape `lookup`.
/// A lookup column needs the same number of rows; a lookup row needs the same number of columns.
/// A lookup array of one cell is both: vertical comes first.
fn lookup_direction(lookup: (i32, i32), result: (i32, i32)) -> Option<Direction> {
    if lookup.1 == 1 && result.0 == lookup.0 {
        Some(Direction::Vertical)
    } else if lookup.0 == 1 && result.1 == lookup.1 {
        Some(Direction::Horizontal)
    } else {
        None
    }
}

/// A row or a column that XLOOKUP reads: a range reference or an array value.
enum LookupVector {
    Range {
        left: CellReferenceIndex,
        right: CellReferenceIndex,
    },
    Array(Vec<Vec<ArrayNode>>),
}

impl LookupVector {
    /// The number of rows and the number of columns, before a whole column or row is clamped.
    fn shape(&self) -> (i32, i32) {
        match self {
            LookupVector::Range { left, right } => {
                ((right.row - left.row) + 1, (right.column - left.column) + 1)
            }
            LookupVector::Array(rows) => array_shape(rows),
        }
    }
}

fn array_shape(rows: &[Vec<ArrayNode>]) -> (i32, i32) {
    (
        rows.len() as i32,
        rows.first().map(|row| row.len()).unwrap_or(0) as i32,
    )
}

/// The 0-based position of the match of `lookup_value` in `array`, with the match mode and the
/// search mode of XLOOKUP, or `None` when no item matches. A wildcard match with a binary search
/// gives #VALUE!.
fn xlookup_index(
    lookup_value: &CalcResult,
    array: &[CalcResult],
    match_mode: MatchMode,
    search_mode: SearchMode,
    cell: CellReferenceIndex,
) -> Result<Option<usize>, CalcResult> {
    match search_mode {
        SearchMode::StartAtFirstItem | SearchMode::StartAtLastItem => {
            Ok(linear_search(lookup_value, array, search_mode, match_mode))
        }
        SearchMode::BinarySearchAscending | SearchMode::BinarySearchDescending => {
            let index = if match_mode == MatchMode::ExactMatchLarger {
                if search_mode == SearchMode::BinarySearchAscending {
                    binary_search_or_greater(lookup_value, array)
                } else {
                    binary_search_descending_or_greater(lookup_value, array)
                }
            } else if search_mode == SearchMode::BinarySearchAscending {
                binary_search_or_smaller(lookup_value, array)
            } else {
                binary_search_descending_or_smaller(lookup_value, array)
            };
            match index {
                Some(_) if match_mode == MatchMode::WildcardMatch => Err(CalcResult::Error {
                    error: Error::VALUE,
                    origin: cell,
                    message: "Cannot use wildcard in binary search".to_string(),
                }),
                Some(l) => Ok(Some(l as usize).filter(|&l| {
                    match_mode != MatchMode::ExactMatch
                        || compare_values(&array[l], lookup_value) == 0
                })),
                None => Ok(None),
            }
        }
    }
}

impl<'a> Model<'a> {
    /// The XLOOKUP function searches a range or an array, and then returns the item corresponding
    /// to the first match it finds. If no match exists, then XLOOKUP can return the closest (approximate) match.
    /// =XLOOKUP(lookup_value, lookup_array, return_array, [if_not_found], [match_mode], [search_mode])
    ///
    /// lookup_array must be a column or a row array. return_array must have the same number of rows
    /// (for a column) or of columns (for a row). Otherwise #VALUE! is returned.
    /// A return_array with more columns (or rows) gives the whole matching row (or column), which spills.
    /// [if_not_found]
    /// Where a valid match is not found, return the [if_not_found] text you supply.
    /// If a valid match is not found, and [if_not_found] is missing, #N/A is returned.
    ///
    /// [match_mode]
    /// Specify the match type:
    ///   *  0 - Exact match. If none found, return #N/A. This is the default.
    ///   * -1 - Exact match. If none found, return the next smaller item.
    ///   *  1 - Exact match. If none found, return the next larger item.
    ///   *  2 - A wildcard match where *, ?, and ~ have special meaning.
    ///
    /// [search_mode]
    /// Specify the search mode to use:
    ///   *  1 - Perform a search starting at the first item. This is the default.
    ///   * -1 - Perform a reverse search starting at the last item.
    ///   *  2 - Perform a binary search that relies on lookup_array being sorted
    ///      in ascending order. If not sorted, invalid results will be returned.
    ///   * -2 - Perform a binary search that relies on lookup_array being sorted
    ///     in descending order. If not sorted, invalid results will be returned.
    pub(crate) fn fn_xlookup(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.len() < 3 || args.len() > 6 {
            return CalcResult::new_args_number_error(cell);
        }
        let lookup_value = self.evaluate_node_in_context(&args[0], cell);
        if lookup_value.is_error() {
            return lookup_value;
        }
        // Get optional arguments
        let if_not_found = if args.len() >= 4 {
            let v = self.evaluate_node_in_context(&args[3], cell);
            match v {
                CalcResult::EmptyArg => CalcResult::Error {
                    error: Error::NA,
                    origin: cell,
                    message: "Not found".to_string(),
                },
                _ => v,
            }
        } else {
            // default
            CalcResult::Error {
                error: Error::NA,
                origin: cell,
                message: "Not found".to_string(),
            }
        };
        let match_mode = if args.len() >= 5 {
            match self.get_number(&args[4], cell) {
                Ok(c) => match c.floor() as i32 {
                    -1 => MatchMode::ExactMatchSmaller,
                    1 => MatchMode::ExactMatchLarger,
                    0 => MatchMode::ExactMatch,
                    2 => MatchMode::WildcardMatch,
                    _ => {
                        return CalcResult::Error {
                            error: Error::VALUE,
                            origin: cell,
                            message: "Unexpected number".to_string(),
                        };
                    }
                },
                Err(s) => return s,
            }
        } else {
            // default
            MatchMode::ExactMatch
        };
        let search_mode = if args.len() == 6 {
            match self.get_number(&args[5], cell) {
                Ok(c) => match c.floor() as i32 {
                    1 => SearchMode::StartAtFirstItem,
                    -1 => SearchMode::StartAtLastItem,
                    -2 => SearchMode::BinarySearchDescending,
                    2 => SearchMode::BinarySearchAscending,
                    _ => {
                        return CalcResult::Error {
                            error: Error::VALUE,
                            origin: cell,
                            message: "Unexpected number".to_string(),
                        };
                    }
                },
                Err(s) => return s,
            }
        } else {
            // default
            SearchMode::StartAtFirstItem
        };
        // lookup_array: a range or an array value, as one row or one column
        let lookup = match self.evaluate_lookup_vector_node(&args[1], cell) {
            CalcResult::Range { left, right } => {
                if left.row != right.row && left.column != right.column {
                    // second argument must be a vector
                    return CalcResult::Error {
                        error: Error::VALUE,
                        origin: cell,
                        message: "Second argument must be a vector".to_string(),
                    };
                }
                LookupVector::Range { left, right }
            }
            CalcResult::Array(rows) => {
                let shape = array_shape(&rows);
                if shape.0 == 0 || shape.1 == 0 || (shape.0 != 1 && shape.1 != 1) {
                    return CalcResult::Error {
                        error: Error::VALUE,
                        origin: cell,
                        message: "Second argument must be a vector".to_string(),
                    };
                }
                LookupVector::Array(rows)
            }
            error @ CalcResult::Error { .. } => return error,
            _ => {
                return CalcResult::Error {
                    error: Error::NA,
                    origin: cell,
                    message: "Range expected".to_string(),
                }
            }
        };
        // return array: a range or an array value with the length of lookup_array
        let result = match self.evaluate_lookup_vector_node(&args[2], cell) {
            CalcResult::Range { left, right } => LookupVector::Range { left, right },
            CalcResult::Array(rows) => LookupVector::Array(rows),
            error @ CalcResult::Error { .. } => return error,
            _ => {
                return CalcResult::Error {
                    error: Error::VALUE,
                    origin: cell,
                    message: "Range expected".to_string(),
                }
            }
        };
        let direction = match lookup_direction(lookup.shape(), result.shape()) {
            Some(direction) => direction,
            None => {
                return CalcResult::Error {
                    error: Error::VALUE,
                    origin: cell,
                    message: "Arrays must be of the same size".to_string(),
                };
            }
        };
        let array = match self.lookup_vector_values(lookup, cell) {
            Ok(array) => array,
            Err(error) => return error,
        };
        // IronXL: a range or an array lookup_value gives one result for each element, as in Excel.
        let lookup_values = match lookup_value {
            CalcResult::Range { left, right } => self.evaluate_range(left, right),
            CalcResult::Array(values) => values,
            lookup_value => {
                return match xlookup_index(&lookup_value, &array, match_mode, search_mode, cell) {
                    Ok(Some(index)) => self.lookup_vector_item(&result, direction, index, cell),
                    Ok(None) => if_not_found,
                    Err(error) => error,
                };
            }
        };
        let if_not_found = self.element_wise_arg_keep_empty(if_not_found);
        let mut output = Vec::with_capacity(lookup_values.len());
        for (r, row) in lookup_values.iter().enumerate() {
            let mut output_row = Vec::with_capacity(row.len());
            for (c, node) in row.iter().enumerate() {
                let item = match node {
                    ArrayNode::Error(error) => ArrayNode::Error(error.clone()),
                    node => {
                        let value = array_node_to_calc_result(node, cell);
                        match xlookup_index(&value, &array, match_mode, search_mode, cell) {
                            Ok(Some(index)) => calc_result_to_array_node(
                                self.lookup_vector_item(&result, direction, index, cell),
                            ),
                            Ok(None) => if_arg_at(&if_not_found, r, c),
                            Err(error) => calc_result_to_array_node(error),
                        }
                    }
                };
                output_row.push(item);
            }
            output.push(output_row);
        }
        CalcResult::Array(output)
    }

    /// IronXL: an if_not_found argument of an array lookup_value. A range gives the value of each
    /// cell, and an empty cell stays an empty element.
    fn element_wise_arg_keep_empty(&mut self, result: CalcResult) -> IfArg {
        match result {
            CalcResult::Range { left, right } => IfArg::Array(self.evaluate_range(left, right)),
            other => self.element_wise_arg(other),
        }
    }

    /// Reads all the values of a lookup vector, in order.
    /// A range of a whole column or a whole row stops at the used range of its sheet.
    fn lookup_vector_values(
        &mut self,
        vector: LookupVector,
        cell: CellReferenceIndex,
    ) -> Result<Vec<CalcResult>, CalcResult> {
        match vector {
            LookupVector::Range { left, right } => {
                let is_column = left.row != right.row;
                let mut row2 = right.row;
                let mut column2 = right.column;
                if left.row == 1 && row2 == LAST_ROW {
                    row2 = self.sheet_dimension(left.sheet, cell)?.max_row;
                }
                if left.column == 1 && column2 == LAST_COLUMN {
                    column2 = self.sheet_dimension(left.sheet, cell)?.max_column;
                }
                let right = CellReferenceIndex {
                    sheet: left.sheet,
                    column: column2,
                    row: row2,
                };
                Ok(self.prepare_array(&left, &right, is_column))
            }
            LookupVector::Array(rows) => Ok(rows
                .iter()
                .flatten()
                .map(|node| array_node_to_calc_result(node, cell))
                .collect()),
        }
    }

    /// Reads the row (vertical) or the column (horizontal) at `index` of a return array.
    /// One cell gives its value. More cells give a range or an array, which spills.
    fn lookup_vector_item(
        &mut self,
        vector: &LookupVector,
        direction: Direction,
        index: usize,
        cell: CellReferenceIndex,
    ) -> CalcResult {
        let offset = index as i32;
        match vector {
            LookupVector::Range { left, right } => {
                let (left, right) = (*left, *right);
                let (left, right) = if direction == Direction::Vertical {
                    let row = left.row + offset;
                    (
                        CellReferenceIndex { row, ..left },
                        CellReferenceIndex { row, ..right },
                    )
                } else {
                    let column = left.column + offset;
                    (
                        CellReferenceIndex { column, ..left },
                        CellReferenceIndex { column, ..right },
                    )
                };
                if left == right {
                    self.evaluate_cell(left)
                } else {
                    CalcResult::Range { left, right }
                }
            }
            LookupVector::Array(rows) => {
                // The direction check makes `index` valid for each row or each column.
                let items: Vec<Vec<ArrayNode>> = if direction == Direction::Vertical {
                    vec![rows[index].clone()]
                } else {
                    rows.iter().map(|row| vec![row[index].clone()]).collect()
                };
                if items.len() == 1 && items[0].len() == 1 {
                    array_node_to_calc_result(&items[0][0], cell)
                } else {
                    CalcResult::Array(items)
                }
            }
        }
    }

    fn sheet_dimension(
        &self,
        sheet: u32,
        cell: CellReferenceIndex,
    ) -> Result<WorksheetDimension, CalcResult> {
        match self.workbook.worksheet(sheet) {
            Ok(s) => Ok(s.dimension()),
            Err(_) => Err(CalcResult::new_error(
                Error::ERROR,
                cell,
                format!("Invalid worksheet index: '{sheet}'"),
            )),
        }
    }
}
