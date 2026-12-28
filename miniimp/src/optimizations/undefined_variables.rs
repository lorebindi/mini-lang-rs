//! This module implements an analysis to identify variables that may be used
//! before being assigned a value.
//!
//! It uses defined variables analysis to determine which variables have been
//! assigned at each program point, collecting those used before definition
//! across all CFG blocks. It also checks that the program output variable is
//! assigned on every possible execution path.

use std::collections::HashSet;
use std::fmt;
use crate::ast::Prog;
use crate::cf_graph::{BasicStmt, BlockId, CfGraph};
use crate::dataflow::{collect_arith_vars, collect_bool_vars};
use crate::dataflow::defined_variables::defined_variable_analysis;

/// Compile-time error: variables that may be undefined, in alphabetical order.
#[derive(Debug, PartialEq, Eq)]
pub struct UndefinedVariables(pub Vec<String>);

impl fmt::Display for UndefinedVariables {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "error: use of possibly undefined variables: {}", self.0.join(", "))
    }
}

impl std::error::Error for UndefinedVariables {}

/// Collects variables used before definition across all CFG blocks, plus 'prog.output'
/// if it is missing from the exit block's output set.
pub fn get_undefined_variables(prog: &Prog, cf_graph: &CfGraph) -> HashSet<String> {
    let facts = defined_variable_analysis(prog, cf_graph);
    let mut undefined = HashSet::new();

    for b in (0..cf_graph.num_blocks()).map(BlockId) {
        // Variables defined at the current point inside the block
        let mut defined = facts[b.0].input.clone();

        for stmt in &cf_graph.block(b).stmts {
            let mut used = HashSet::new();
            match stmt {
                BasicStmt::Skip => {}
                BasicStmt::Assign(_, expr) => collect_arith_vars(expr, &mut used),
                BasicStmt::Condition(cond) => collect_bool_vars(cond, &mut used),
            }
            undefined.extend(used.difference(&defined).cloned());

            // The assigned variable is defined only after its right-hand side
            if let BasicStmt::Assign(var, _) = stmt {
                defined.insert(var.clone());
            }
        }


    }

    // The output variable must be defined at the end of the program
    if !facts[cf_graph.exit().0].output.contains(&prog.output) {
        undefined.insert(prog.output.clone());
    }

    undefined
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{BoolExpr, Cmd};
    use crate::test_utils::*;

    // ---------- helpers ----------

    /// Runs the check on both the minimal and the maximal CFG, requires them to
    /// agree and returns the common result. The program input is "in".
    fn undefined(output: &str, body: Cmd) -> HashSet<String> {
        let minimal = CfGraph::from_ast_minimal(&body);
        let maximal = minimal.to_maximal_blocks();
        let program = prog(output, body);

        let from_minimal = get_undefined_variables(&program, &minimal);
        let from_maximal = get_undefined_variables(&program, &maximal);
        assert_eq!(from_minimal, from_maximal, "minimal and maximal CFG disagree");
        from_minimal
    }

    /// 'if true then c1 else c2'
    fn branch(c1: Cmd, c2: Cmd) -> Cmd {
        if_(BoolExpr::True, c1, c2)
    }

    /// 'while true do body'
    fn repeat(body: Cmd) -> Cmd {
        while_(BoolExpr::True, body)
    }

    // ---------- output variable ----------

    #[test]
    fn input_as_output_needs_no_assignment() {
        assert_eq!(undefined("in", Cmd::Skip), set(&[]));
    }

    #[test]
    fn output_never_assigned_is_reported() {
        assert_eq!(undefined("out", Cmd::Skip), set(&["out"]));
    }

    #[test]
    fn output_assigned_from_input_is_fine() {
        assert_eq!(undefined("out", assign("out", var("in"))), set(&[]));
    }

    // ---------- straight-line code ----------

    #[test]
    fn use_of_a_never_assigned_variable_is_reported() {
        assert_eq!(undefined("out", assign("out", var("x"))), set(&["x"]));
    }

    #[test]
    fn use_after_definition_is_fine() {
        let body = seq(assign("x", num(1)), assign("out", var("x")));
        assert_eq!(undefined("out", body), set(&[]));
    }

    // With maximal blocks both statements share a block: order must matter
    #[test]
    fn use_before_definition_is_reported() {
        let body = seq(assign("out", var("x")), assign("x", num(1)));
        assert_eq!(undefined("out", body), set(&["x"]));
    }

    #[test]
    fn self_reference_is_a_use_before_definition() {
        let body = assign("out", add(var("out"), num(1)));
        assert_eq!(undefined("out", body), set(&["out"]));
    }

    #[test]
    fn all_variables_in_a_nested_expression_are_collected() {
        let expr = add(var("a"), mul(var("b"), sub(var("c"), var("in"))));
        assert_eq!(undefined("out", assign("out", expr)), set(&["a", "b", "c"]));
    }

    // ---------- conditions ----------

    #[test]
    fn variables_in_an_if_guard_are_checked() {
        let guard = and(not(lt(var("x"), num(0))), lt(var("y"), var("in")));
        let body = if_(guard, assign("out", num(1)), assign("out", num(2)));
        assert_eq!(undefined("out", body), set(&["x", "y"]));
    }

    #[test]
    fn variables_in_a_while_guard_are_checked() {
        let body = seq(
            while_(lt(var("x"), num(10)), Cmd::Skip),
            assign("out", num(1)),
        );
        assert_eq!(undefined("out", body), set(&["x"]));
    }

    // ---------- if ----------

    #[test]
    fn definition_in_both_branches_is_enough() {
        let body = seq(
            branch(assign("x", num(1)), assign("x", num(2))),
            assign("out", var("x")),
        );
        assert_eq!(undefined("out", body), set(&[]));
    }

    #[test]
    fn definition_in_one_branch_is_not_enough() {
        let body = seq(
            branch(assign("x", num(1)), Cmd::Skip),
            assign("out", var("x")),
        );
        assert_eq!(undefined("out", body), set(&["x"]));
    }

    #[test]
    fn output_assigned_in_one_branch_is_reported() {
        let body = branch(assign("out", num(1)), Cmd::Skip);
        assert_eq!(undefined("out", body), set(&["out"]));
    }

    #[test]
    fn definition_in_a_branch_does_not_reach_the_other() {
        let body = branch(assign("x", num(1)), assign("out", var("x")));
        assert_eq!(undefined("out", body), set(&["out", "x"]));
    }

    // ---------- while ----------

    #[test]
    fn output_assigned_only_in_a_loop_is_reported() {
        let body = repeat(assign("out", num(1)));
        assert_eq!(undefined("out", body), set(&["out"]));
    }

    #[test]
    fn definition_before_a_loop_is_visible_inside_and_after_it() {
        let body = seq(
            assign("x", num(0)),
            seq(
                while_(lt(var("x"), var("in")), assign("x", add(var("x"), num(1)))),
                assign("out", var("x")),
            ),
        );
        assert_eq!(undefined("out", body), set(&[]));
    }

    // The back edge must not make 'x' look defined in the first iteration
    #[test]
    fn use_before_definition_inside_a_loop_is_reported() {
        let body = seq(
            assign("out", num(0)),
            repeat(seq(assign("out", var("x")), assign("x", num(1)))),
        );
        assert_eq!(undefined("out", body), set(&["x"]));
    }

    #[test]
    fn guard_defined_only_in_the_loop_body_is_reported() {
        let body = seq(
            while_(lt(var("x"), num(10)), assign("x", num(1))),
            assign("out", num(1)),
        );
        assert_eq!(undefined("out", body), set(&["x"]));
    }
}