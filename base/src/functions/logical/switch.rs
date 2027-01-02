use crate::{
    calc_result::CalcResult,
    expressions::{
        parser::{ArrayNode, Node},
        token::Error,
        types::CellReferenceIndex,
    },
    functions::{lookup_and_reference::array_node_to_calc_result, util::compare_values},
    model::Model,
};

use super::{if_arg_at, if_args_dims, IfArg};

impl<'a> Model<'a> {
    /// =SWITCH(expression, case1, value1, [case, value]*, [default])
    /// IronXL: a range or an array expression runs SWITCH once for each element, as in Excel. See
    /// [`Model::switch_element_wise`].
    pub(crate) fn fn_switch(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        let args_count = args.len();
        if args_count < 3 {
            return CalcResult::new_args_number_error(cell);
        }
        let expr = self.evaluate_node_in_context(&args[0], cell);
        if expr.is_error() {
            return expr;
        }
        if matches!(expr, CalcResult::Range { .. } | CalcResult::Array(_)) {
            return self.switch_element_wise(expr, args, cell);
        }

        // How many cases we have?
        // 3, 4 args -> 1 case
        let case_count = (args_count - 1) / 2;
        for case_index in 0..case_count {
            let case = self.evaluate_node_in_context(&args[2 * case_index + 1], cell);
            if case.is_error() {
                return case;
            }
            if compare_values(&expr, &case) == 0 {
                return self.evaluate_node_in_context(&args[2 * case_index + 2], cell);
            }
        }
        // None of the cases matched so we return the default
        // If there is an even number of args is the last one otherwise is #N/A
        if args_count.is_multiple_of(2) {
            return self.evaluate_node_in_context(&args[args_count - 1], cell);
        }
        CalcResult::Error {
            error: Error::NA,
            origin: cell,
            message: "Did not find a match".to_string(),
        }
    }

    /// IronXL: the element-wise path of SWITCH. Each position compares the element of the
    /// expression with the element of each case, with the broadcast of IF, and takes the value of
    /// the first equal case, else the default, else #N/A. An error element of the expression or
    /// of a case before the match gives its error. A range gives 0 for an empty cell
    /// (`element_wise_arg`).
    fn switch_element_wise(
        &mut self,
        expr: CalcResult,
        args: &[Node],
        cell: CellReferenceIndex,
    ) -> CalcResult {
        let expr_arg = self.element_wise_arg(expr);
        let mut cases: Vec<(IfArg, IfArg)> = Vec::with_capacity(args.len() / 2);
        for [case, value] in args[1..].as_chunks::<2>().0 {
            let case = self.evaluate_node_in_context(case, cell);
            let case_arg = self.element_wise_arg(case);
            let value = self.evaluate_node_in_context(value, cell);
            cases.push((case_arg, self.element_wise_arg(value)));
        }
        let default_arg = if args.len().is_multiple_of(2) {
            let default = self.evaluate_node_in_context(&args[args.len() - 1], cell);
            self.element_wise_arg(default)
        } else {
            IfArg::Scalar(ArrayNode::Error(Error::NA))
        };
        let all_args = std::iter::once(&expr_arg)
            .chain(cases.iter().flat_map(|(case, value)| [case, value]))
            .chain(std::iter::once(&default_arg));
        let (rows, cols) = if_args_dims(all_args);
        let output = (0..rows)
            .map(|r| {
                (0..cols)
                    .map(|c| {
                        let expr_node = if_arg_at(&expr_arg, r, c);
                        if matches!(expr_node, ArrayNode::Error(_)) {
                            return expr_node;
                        }
                        let expr_value = array_node_to_calc_result(&expr_node, cell);
                        for (case, value) in &cases {
                            let case_node = if_arg_at(case, r, c);
                            if matches!(case_node, ArrayNode::Error(_)) {
                                return case_node;
                            }
                            let case_value = array_node_to_calc_result(&case_node, cell);
                            if compare_values(&expr_value, &case_value) == 0 {
                                return if_arg_at(value, r, c);
                            }
                        }
                        if_arg_at(&default_arg, r, c)
                    })
                    .collect()
            })
            .collect();
        CalcResult::Array(output)
    }
}
