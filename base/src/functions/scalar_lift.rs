//! IronXL: a function runs once for each element when an argument that it reads as one value (a
//! scalar argument) is an array or a multi-cell range, as in Excel 16.0. The result is an array.
//!
//! - The static analysis gives the scalar arguments of each function:
//!   [`scalar_argument_positions`].
//! - Two array arguments broadcast: a 1-row or 1-column array repeats along the other, and the
//!   result has the larger size in each direction. A position outside one array gives `#N/A`.
//! - The function reads each element as a scalar argument, so an element that it cannot read
//!   gives the error of that element only.
//! - Each argument is evaluated one time. A volatile argument, such as `RAND()`, does not run
//!   again for each element.

use crate::{
    arithmetic::bcast_idx,
    calc_result::CalcResult,
    cast::calc_result_to_array_node,
    expressions::{
        parser::{
            static_analysis::{has_own_array_rule, is_static_scalar, scalar_argument_positions},
            ArrayNode, Node,
        },
        token::Error,
        types::CellReferenceIndex,
    },
    functions::Function,
    model::Model,
};

/// One argument of a function call, after the lift has looked at it.
enum LiftArgument {
    /// The function reads the node of the formula, as without the lift.
    Formula,
    /// A scalar argument that the lift evaluated to one value: the node of that value.
    Value(Node),
    /// A scalar argument that the lift evaluated to an array or a multi-cell range: the node of
    /// each element, row by row.
    Elements(Vec<Vec<Node>>),
}

/// The node that evaluates to the array element `value`. An empty element is an empty argument.
fn element_node(value: ArrayNode) -> Node {
    match value {
        ArrayNode::Number(number) => Node::NumberKind(number),
        ArrayNode::Boolean(boolean) => Node::BooleanKind(boolean),
        // The evaluation of a string node reads `""` as `"`.
        ArrayNode::String(text) => Node::StringKind(text.replace('"', "\"\"")),
        ArrayNode::Error(error) => Node::ErrorKind(error),
        ArrayNode::Empty => Node::EmptyArgKind,
    }
}

/// The node of the cell at `row` and `column` of the sheet `sheet`, with absolute coordinates.
fn cell_node(sheet: u32, row: i32, column: i32) -> Node {
    Node::ReferenceKind {
        sheet_name: None,
        sheet_index: sheet,
        absolute_row: true,
        absolute_column: true,
        row,
        column,
    }
}

/// The number of rows and columns of the result: the largest of the element arguments.
fn lift_shape(arguments: &[LiftArgument]) -> (usize, usize) {
    let mut rows = 1;
    let mut columns = 1;
    for argument in arguments {
        if let LiftArgument::Elements(elements) = argument {
            rows = rows.max(elements.len());
            columns = columns.max(elements.first().map_or(0, Vec::len));
        }
    }
    (rows, columns)
}

/// The arguments of the call at `row` and `column` of the result, or `None` when the position is
/// outside one of the element arguments.
fn element_arguments(
    args: &[Node],
    arguments: &[LiftArgument],
    row: usize,
    column: usize,
) -> Option<Vec<Node>> {
    let mut nodes = Vec::with_capacity(args.len());
    for (arg, argument) in args.iter().zip(arguments) {
        let node = match argument {
            LiftArgument::Formula => arg.clone(),
            LiftArgument::Value(node) => node.clone(),
            LiftArgument::Elements(elements) => {
                let row_index = bcast_idx(elements.len(), row)?;
                let elements_row = &elements[row_index];
                elements_row[bcast_idx(elements_row.len(), column)?].clone()
            }
        };
        nodes.push(node);
    }
    Some(nodes)
}

impl<'a> Model<'a> {
    /// The result of `kind` when a scalar argument is an array or a multi-cell range: an array
    /// with one call of the function for each position. `None` when no scalar argument can be an
    /// array, so the caller calls the function as usual.
    pub(crate) fn lift_scalar_arguments(
        &mut self,
        kind: &Function,
        args: &[Node],
        cell: CellReferenceIndex,
    ) -> Option<CalcResult> {
        if has_own_array_rule(kind) {
            return None;
        }
        let positions = scalar_argument_positions(kind, args.len());
        if !args
            .iter()
            .zip(&positions)
            .any(|(arg, &scalar)| scalar && !is_static_scalar(arg))
        {
            return None;
        }
        let mut arguments = Vec::with_capacity(args.len());
        for (arg, scalar) in args.iter().zip(positions) {
            if scalar && !is_static_scalar(arg) {
                arguments.push(self.lift_argument(arg, cell));
            } else {
                arguments.push(LiftArgument::Formula);
            }
        }
        if !arguments
            .iter()
            .any(|argument| matches!(argument, LiftArgument::Elements(_)))
        {
            // No array: one call with the values that the lift evaluated, so that each argument
            // is evaluated one time. With no element argument, each position is inside.
            let nodes = element_arguments(args, &arguments, 0, 0).unwrap_or_default();
            return Some(self.call_function(kind, &nodes, cell));
        }
        let (rows, columns) = lift_shape(&arguments);
        let mut result = Vec::with_capacity(rows);
        for row in 0..rows {
            let mut result_row = Vec::with_capacity(columns);
            for column in 0..columns {
                let element = match element_arguments(args, &arguments, row, column) {
                    Some(nodes) => {
                        let value = self.call_function(kind, &nodes, cell);
                        self.lift_element(value)
                    }
                    None => ArrayNode::Error(Error::NA),
                };
                result_row.push(element);
            }
            result.push(result_row);
        }
        Some(CalcResult::Array(result))
    }

    /// Evaluates the scalar argument `arg` one time. `INDEX`, `IF` and a defined name give their
    /// reference, so that a function that reads a reference, such as `ISFORMULA`, reads the cell.
    fn lift_argument(&mut self, arg: &Node, cell: CellReferenceIndex) -> LiftArgument {
        match self.evaluate_reference_node(arg, cell) {
            CalcResult::Array(array) => LiftArgument::Elements(
                array
                    .into_iter()
                    .map(|row| row.into_iter().map(element_node).collect())
                    .collect(),
            ),
            CalcResult::Range { left, right }
                if left.sheet == right.sheet
                    && (left.row, left.column) != (right.row, right.column) =>
            {
                LiftArgument::Elements(
                    (left.row..=right.row)
                        .map(|row| {
                            (left.column..=right.column)
                                .map(|column| cell_node(left.sheet, row, column))
                                .collect()
                        })
                        .collect(),
                )
            }
            // A range of one cell is a reference to that cell.
            CalcResult::Range { left, right } if left == right => {
                LiftArgument::Value(cell_node(left.sheet, left.row, left.column))
            }
            CalcResult::Number(number) => LiftArgument::Value(Node::NumberKind(number)),
            CalcResult::Boolean(boolean) => LiftArgument::Value(Node::BooleanKind(boolean)),
            CalcResult::String(text) => LiftArgument::Value(element_node(ArrayNode::String(text))),
            CalcResult::EmptyArg => LiftArgument::Value(Node::EmptyArgKind),
            // A reference across sheets, an empty cell, an error and a
            // lambda: the function reads the node of the formula.
            _ => LiftArgument::Formula,
        }
    }

    /// The array element of the result `value` of one call. A reference to one cell gives the
    /// value of the cell, and an array gives its first element.
    fn lift_element(&mut self, value: CalcResult) -> ArrayNode {
        match value {
            CalcResult::Range { left, right } if left == right => {
                let value = self.evaluate_cell(left);
                calc_result_to_array_node(value)
            }
            CalcResult::Array(array) => array
                .into_iter()
                .next()
                .and_then(|row| row.into_iter().next())
                .unwrap_or(ArrayNode::Error(Error::VALUE)),
            value => calc_result_to_array_node(value),
        }
    }
}
