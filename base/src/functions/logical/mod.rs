mod and_or_xor_not;
mod bycol_byrow;
mod lambda;
mod r#let;
mod map_reduce;
mod scan;
mod switch;

use crate::{
    arithmetic::bcast_idx,
    calc_result::CalcResult,
    expressions::{
        parser::{ArrayNode, Node},
        token::Error,
        types::CellReferenceIndex,
    },
    model::Model,
};

// ── IF array helpers ──────────────────────────────────────────────────────────

/// A branch argument to IF/IFERROR/IFNA: either a scalar (broadcast to all
/// positions) or a 2-D array (indexed by position with size-1 broadcasting; a
/// ragged out-of-range position → #N/A). See [`if_arg_at`].
/// IronXL: CHOOSE, IFS and SWITCH use it too, for their element-wise path.
pub(crate) enum IfArg {
    Scalar(ArrayNode),
    Array(Vec<Vec<ArrayNode>>),
}

fn if_arg_dims(arg: &IfArg) -> (usize, usize) {
    match arg {
        IfArg::Scalar(_) => (1, 1),
        IfArg::Array(arr) => (arr.len(), arr.first().map_or(0, |r| r.len())),
    }
}

/// Index a branch argument at output position (row, col), applying Excel's
/// size-1 broadcasting rule: a scalar covers every position, a length-1
/// dimension repeats its only element to cover the whole output extent, and a
/// ragged mismatch (e.g. length 2 against an extent of 3) yields `#N/A`.
pub(crate) fn if_arg_at(arg: &IfArg, row: usize, col: usize) -> ArrayNode {
    match arg {
        IfArg::Scalar(node) => node.clone(),
        IfArg::Array(arr) => {
            let rows = arr.len();
            let cols = arr.first().map_or(0, |r| r.len());
            match bcast_idx(rows, row)
                .and_then(|r| arr.get(r))
                .and_then(|r| bcast_idx(cols, col).and_then(|c| r.get(c)))
            {
                Some(n) => n.clone(),
                None => ArrayNode::Error(Error::NA),
            }
        }
    }
}

fn calc_result_to_array_node(result: CalcResult) -> ArrayNode {
    match result {
        CalcResult::Number(n) => ArrayNode::Number(n),
        CalcResult::Boolean(b) => ArrayNode::Boolean(b),
        CalcResult::String(s) => ArrayNode::String(s),
        CalcResult::Error { error, .. } => ArrayNode::Error(error),
        CalcResult::EmptyCell | CalcResult::EmptyArg => ArrayNode::Empty,
        CalcResult::Lambda(_) | CalcResult::Range { .. } | CalcResult::Array(_) => {
            ArrayNode::Error(Error::VALUE)
        }
    }
}

/// IronXL: the size of the output of an element-wise function: the largest number of rows and
/// the largest number of columns of its arguments.
pub(crate) fn if_args_dims<'x>(args: impl Iterator<Item = &'x IfArg>) -> (usize, usize) {
    args.map(if_arg_dims)
        .fold((1, 1), |(rows, cols), (r, c)| (rows.max(r), cols.max(c)))
}

/// Cast one element of a cond array to bool. Returns Err with the error node to
/// place in the output when the element is itself an error or unparseable string.
pub(crate) fn array_node_to_bool(node: &ArrayNode) -> Result<bool, ArrayNode> {
    match node {
        ArrayNode::Boolean(b) => Ok(*b),
        ArrayNode::Number(n) => Ok(*n != 0.0),
        ArrayNode::String(s) => {
            let lower = s.to_lowercase();
            if lower == "true" {
                Ok(true)
            } else if lower == "false" {
                Ok(false)
            } else {
                Err(ArrayNode::Error(Error::VALUE))
            }
        }
        ArrayNode::Empty => Ok(false),
        ArrayNode::Error(e) => Err(ArrayNode::Error(e.clone())),
    }
}

// ─────────────────────────────────────────────────────────────────────────────

impl<'a> Model<'a> {
    /// IronXL: the value of an argument of the element-wise path of IF, IFERROR, IFNA, CHOOSE,
    /// IFS and SWITCH. A range gives the value of each cell, and an empty cell gives the number 0,
    /// as in Excel: `=ISNUMBER(INDEX(IF({1;1},G1:G2),2,1))` is TRUE for an empty `G2`. An array
    /// keeps its elements, also an empty element. Each other value is a scalar.
    /// Spec: docs/adr/043-spreadsheet-processor-formula-evaluation.md#element-wise-if-choose-ifs-and-switch-of-a-range
    pub(crate) fn element_wise_arg(&mut self, result: CalcResult) -> IfArg {
        match result {
            CalcResult::Range { left, right } => IfArg::Array(self.element_wise_range(left, right)),
            CalcResult::Array(a) => IfArg::Array(a),
            other => IfArg::Scalar(calc_result_to_array_node(other)),
        }
    }

    /// IronXL: the cells of a range for the element-wise path, with an empty cell as the number 0.
    fn element_wise_range(
        &mut self,
        left: CellReferenceIndex,
        right: CellReferenceIndex,
    ) -> Vec<Vec<ArrayNode>> {
        let mut values = self.evaluate_range(left, right);
        for node in values.iter_mut().flatten() {
            if matches!(node, ArrayNode::Empty) {
                *node = ArrayNode::Number(0.0);
            }
        }
        values
    }

    pub(crate) fn fn_true(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            CalcResult::Boolean(true)
        } else {
            CalcResult::new_args_number_error(cell)
        }
    }

    pub(crate) fn fn_false(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            CalcResult::Boolean(false)
        } else {
            CalcResult::new_args_number_error(cell)
        }
    }

    pub(crate) fn fn_if(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        self.evaluate_if(args, cell, Self::evaluate_node_in_context)
    }

    /// IronXL: evaluates IF as a reference, as in Excel. With a scalar condition, IF gives the
    /// reference of its chosen argument, also a range of one cell. A function that reads a
    /// reference argument uses this result, so it reads `IF(TRUE,B1)` as it reads `B1`. An array
    /// condition gives the array of `fn_if`.
    pub(crate) fn if_reference(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        // A direct reference in the chosen argument gives a range of one cell. `INDEX` and `IF`
        // give their reference. Each other node gives its value.
        self.evaluate_if(args, cell, Self::evaluate_lookup_vector_node)
    }

    /// Evaluates IF. `branch` evaluates the chosen argument of a scalar condition.
    fn evaluate_if(
        &mut self,
        args: &[Node],
        cell: CellReferenceIndex,
        branch: fn(&mut Self, &Node, CellReferenceIndex) -> CalcResult,
    ) -> CalcResult {
        if args.len() != 2 && args.len() != 3 {
            return CalcResult::new_args_number_error(cell);
        }
        let has_else = args.len() == 3;
        let cond_result = self.evaluate_node_in_context(&args[0], cell);

        // Normalize cond to a 2-D array, or take the scalar early-return path.
        let cond_array: Vec<Vec<ArrayNode>> = match cond_result {
            error @ CalcResult::Error { .. } => return error,
            CalcResult::Range { left, right } => self.element_wise_range(left, right),
            CalcResult::Array(a) => a,
            other => {
                // Scalar cond: cast to bool and evaluate the chosen branch directly.
                // The branch result may itself be an array (it will spill).
                let b = match self.cast_to_bool(other, cell) {
                    Ok(b) => b,
                    Err(e) => return e,
                };
                return if b {
                    branch(self, &args[1], cell)
                } else if has_else {
                    branch(self, &args[2], cell)
                } else {
                    CalcResult::Boolean(false)
                };
            }
        };

        // Evaluate branches once and normalise each to a scalar or 2-D array.
        // IronXL: a range branch gives 0 for an empty cell (`element_wise_arg`).
        let true_result = self.evaluate_node_in_context(&args[1], cell);
        let true_arg = self.element_wise_arg(true_result);

        let false_arg: Option<IfArg> = if has_else {
            let r = self.evaluate_node_in_context(&args[2], cell);
            Some(self.element_wise_arg(r))
        } else {
            None
        };

        // Output size = largest extent across all array arguments.
        let cond_rows = cond_array.len();
        let cond_cols = cond_array.first().map_or(0, |r| r.len());
        let (true_rows, true_cols) = if_arg_dims(&true_arg);
        let (false_rows, false_cols) = false_arg.as_ref().map_or((1, 1), if_arg_dims);
        let max_rows = cond_rows.max(true_rows).max(false_rows);
        let max_cols = cond_cols.max(true_cols).max(false_cols);

        let mut output: Vec<Vec<ArrayNode>> = Vec::with_capacity(max_rows);
        for r in 0..max_rows {
            let mut row: Vec<ArrayNode> = Vec::with_capacity(max_cols);
            for c in 0..max_cols {
                // Index cond with size-1 broadcasting; a ragged out-of-range
                // position yields #N/A.
                let cond_node = bcast_idx(cond_rows, r)
                    .and_then(|cr| cond_array.get(cr))
                    .and_then(|crow| bcast_idx(cond_cols, c).and_then(|cc| crow.get(cc)));
                let node = match cond_node {
                    None => ArrayNode::Error(Error::NA),
                    Some(cond_node) => match array_node_to_bool(cond_node) {
                        Err(err_node) => err_node,
                        Ok(true) => if_arg_at(&true_arg, r, c),
                        Ok(false) => match &false_arg {
                            Some(fa) => if_arg_at(fa, r, c),
                            None => ArrayNode::Boolean(false),
                        },
                    },
                };
                row.push(node);
            }
            output.push(row);
        }

        CalcResult::Array(output)
    }

    pub(crate) fn fn_iferror(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        // IFERROR replaces every kind of error with the fallback.
        self.if_error_like(args, cell, |_| true)
    }

    pub(crate) fn fn_ifna(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        // IFNA replaces only #N/A; every other error passes through.
        self.if_error_like(args, cell, |error| error == &Error::NA)
    }

    /// Shared implementation for IFERROR and IFNA.
    ///
    /// `is_handled` selects which errors are swapped for the fallback: any error
    /// for IFERROR, only `#N/A` for IFNA. Both functions support dynamic arrays:
    /// when `value` is an array/range, each handled error element is replaced by
    /// the corresponding (broadcast) element of the fallback; everything else
    /// passes through. A position out of bounds in `value` is treated as `#N/A`,
    /// which both functions handle, so it takes the fallback.
    fn if_error_like(
        &mut self,
        args: &[Node],
        cell: CellReferenceIndex,
        is_handled: impl Fn(&Error) -> bool,
    ) -> CalcResult {
        if args.len() != 2 {
            return CalcResult::new_args_number_error(cell);
        }
        let value = self.evaluate_node_in_context(&args[0], cell);

        // Normalize value to a 2-D array, or take the scalar early-return path.
        // IronXL: a range value gives 0 for an empty cell (`element_wise_range`).
        let value_array: Vec<Vec<ArrayNode>> = match value {
            CalcResult::Range { left, right } => self.element_wise_range(left, right),
            CalcResult::Array(a) => a,
            CalcResult::Error { ref error, .. } if is_handled(error) => {
                // Scalar handled error: evaluate the fallback branch directly.
                // The branch result may itself be an array (it will spill).
                return self.evaluate_node_in_context(&args[1], cell);
            }
            // A non-error scalar (or an error this function does not handle)
            // passes through unchanged.
            other => return other,
        };

        // value is an array: replace each handled error element with the
        // fallback, broadcasting the fallback across positions.
        let fallback_result = self.evaluate_node_in_context(&args[1], cell);
        let fallback_arg = self.element_wise_arg(fallback_result);

        // Output size = largest extent across value and the fallback.
        let value_rows = value_array.len();
        let value_cols = value_array.first().map_or(0, |r| r.len());
        let (fb_rows, fb_cols) = if_arg_dims(&fallback_arg);
        let max_rows = value_rows.max(fb_rows);
        let max_cols = value_cols.max(fb_cols);

        let mut output: Vec<Vec<ArrayNode>> = Vec::with_capacity(max_rows);
        for r in 0..max_rows {
            let mut row: Vec<ArrayNode> = Vec::with_capacity(max_cols);
            for c in 0..max_cols {
                // Index value with size-1 broadcasting; a ragged out-of-range
                // position is treated as #N/A.
                let value_node = bcast_idx(value_rows, r)
                    .and_then(|vr| value_array.get(vr))
                    .and_then(|vrow| bcast_idx(value_cols, c).and_then(|vc| vrow.get(vc)));
                let node = match value_node {
                    // A handled error element → use the (broadcast) fallback.
                    Some(ArrayNode::Error(e)) if is_handled(e) => if_arg_at(&fallback_arg, r, c),
                    // Anything else (including an unhandled error) passes through.
                    Some(n) => n.clone(),
                    // Out of range → #N/A. Both IFERROR and IFNA handle #N/A, so
                    // it takes the fallback; guard with the predicate for clarity.
                    None if is_handled(&Error::NA) => if_arg_at(&fallback_arg, r, c),
                    None => ArrayNode::Error(Error::NA),
                };
                row.push(node);
            }
            output.push(row);
        }

        CalcResult::Array(output)
    }

    /// =IFS(condition1, value, [condition, value]*)
    /// IronXL: a range or an array condition runs IFS once for each element, as in Excel. See
    /// [`Model::ifs_element_wise`].
    pub(crate) fn fn_ifs(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        let args_count = args.len();
        if args_count < 2 {
            return CalcResult::new_args_number_error(cell);
        }
        if !args_count.is_multiple_of(2) {
            // Missing value for last condition
            return CalcResult::new_args_number_error(cell);
        }
        let case_count = args_count / 2;
        for case_index in 0..case_count {
            let condition = self.evaluate_node_in_context(&args[2 * case_index], cell);
            if matches!(condition, CalcResult::Range { .. } | CalcResult::Array(_)) {
                return self.ifs_element_wise(condition, &args[2 * case_index..], cell);
            }
            match self.cast_to_bool(condition, cell) {
                Ok(true) => return self.evaluate_node_in_context(&args[2 * case_index + 1], cell),
                Ok(false) => {}
                Err(s) => return s,
            }
        }
        CalcResult::Error {
            error: Error::NA,
            origin: cell,
            message: "Did not find a match".to_string(),
        }
    }

    /// IronXL: the element-wise path of IFS, from the first condition that is a range or an array.
    /// `args` starts at that condition; the conditions before it are FALSE. Each position takes
    /// the value of the first TRUE condition at that position, with the broadcast of IF. An error
    /// condition gives its error, and no TRUE condition gives #N/A. A range gives 0 for an empty
    /// cell (`element_wise_arg`).
    fn ifs_element_wise(
        &mut self,
        first_condition: CalcResult,
        args: &[Node],
        cell: CellReferenceIndex,
    ) -> CalcResult {
        let mut cases: Vec<(IfArg, IfArg)> = Vec::with_capacity(args.len() / 2);
        let mut first = Some(first_condition);
        for pair in args.chunks(2) {
            let condition = match first.take() {
                Some(condition) => condition,
                None => self.evaluate_node_in_context(&pair[0], cell),
            };
            let condition_arg = self.element_wise_arg(condition);
            let value = self.evaluate_node_in_context(&pair[1], cell);
            cases.push((condition_arg, self.element_wise_arg(value)));
        }
        let (rows, cols) = if_args_dims(cases.iter().flat_map(|(c, v)| [c, v]));
        let output = (0..rows)
            .map(|r| {
                (0..cols)
                    .map(|c| {
                        for (condition, value) in &cases {
                            match array_node_to_bool(&if_arg_at(condition, r, c)) {
                                Ok(true) => return if_arg_at(value, r, c),
                                Ok(false) => {}
                                Err(error) => return error,
                            }
                        }
                        ArrayNode::Error(Error::NA)
                    })
                    .collect()
            })
            .collect();
        CalcResult::Array(output)
    }
}
